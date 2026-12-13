use crate::{
    catalog,
    models::User,
    web::{fail, limited, page},
};
use anyhow::Result;
use laravel::{
    auth::{Auth, Authenticated},
    hash::Password,
    inertia::Page,
    prelude::*,
};
use serde_json::{Value, json};

pub async fn initialize() -> Result<()> {
    let username = anyhow::Context::context(std::env::var("ADMIN_USERNAME"), "ADMIN_USERNAME required")?;
    anyhow::ensure!(
        (3..=48).contains(&username.len())
            && username
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')),
        "invalid admin username"
    );
    let path = anyhow::Context::context(std::env::var("ADMIN_PASSWORD_FILE"), "ADMIN_PASSWORD_FILE required")?;
    use tokio::io::AsyncReadExt;
    let mut bytes = Vec::new();
    AsyncReadExt::take(tokio::fs::File::open(path).await?, 128)
        .read_to_end(&mut bytes)
        .await?;
    let password = std::str::from_utf8(&bytes)?.trim_end_matches(['\r', '\n']);
    anyhow::ensure!(
        (16..=72).contains(&password.len()) && !password.contains('\0'),
        "password must contain 16 to 72 UTF-8 bytes"
    );
    let hash = bcrypt::hash(password, 12)?;
    let email = format!("{}@admin.invalid", username.to_lowercase());
    let result=sqlx::query("INSERT INTO users(name,email,password,created_at,updated_at) VALUES($1,$2,$3,now(),now()) ON CONFLICT(email) DO NOTHING")
        .bind(username).bind(email).bind(hash).execute(catalog::pool()?).await?;
    anyhow::ensure!(
        result.rows_affected() == 1,
        "admin already exists; initialization does not replace credentials"
    );
    println!("Administrator initialized");
    Ok(())
}

#[laravel::auth::page(login)]
pub async fn login_page() -> Page {
    page("login", "Admin sign in", json!({}))
}

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[validate(required, max_length(48))]
    username: String,
    #[validate(required)]
    password: Password,
}

pub async fn login(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    limited(&request, "login", 5).await?;
    let form: Login = request.validate().await?;
    let email = format!("{}@admin.invalid", form.username.to_lowercase());
    auth.attempt(&email, &form.password).await?;
    Ok(Redirect::to("/admin"))
}

pub async fn logout(auth: Auth<User>, _: Authenticated<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to("/admin/login"))
}

fn resident_memory_label(status: &str) -> Option<String> {
    let rss = status.lines().find_map(|line| line.strip_prefix("VmRSS:"))?;
    let mut fields = rss.split_whitespace();
    let kib = fields.next()?.parse::<u64>().ok()?;
    if fields.next()? != "kB" {
        return None;
    }
    let mb = kib.saturating_mul(1024).saturating_add(500_000) / 1_000_000;
    Some(format!("{mb} MB"))
}

fn scheduler_label(providers: &[Value]) -> &'static str {
    if providers.iter().any(|provider| provider["due"] == true) {
        "Due"
    } else if providers.iter().any(|provider| provider["enabled"] == true) {
        "Idle"
    } else {
        "Paused"
    }
}

const ADMIN_SECTIONS: &[&str] = &[
    "overview",
    "providers",
    "jobs",
    "pending",
    "published",
    "reports",
    "models",
    "audit",
];

fn admin_section(query: Option<&str>) -> &'static str {
    url::form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .find(|(key, _)| key == "section")
        .and_then(|(_, value)| ADMIN_SECTIONS.iter().copied().find(|section| *section == value))
        .unwrap_or("overview")
}

fn action_section(action: &str) -> &'static str {
    match action {
        "approve" | "reject" => "pending",
        "remove" => "published",
        "resolve_report" => "reports",
        "retry" => "jobs",
        "configure_provider" | "add_repository" => "providers",
        "update_model" => "models",
        _ => "overview",
    }
}

pub async fn dashboard(_: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let section = admin_section(request.uri().query());
    let pg = catalog::pool().map_err(fail)?;
    let admin = if section == "overview" {
        let (counts, providers) = tokio::try_join!(
            sqlx::query_scalar::<_, Value>("SELECT jsonb_build_object('models',(SELECT greatest(reltuples,0)::bigint FROM pg_class WHERE oid='model_catalog'::regclass),'pending',(SELECT count(*) FROM torrent_submissions WHERE state='pending'),'reports',(SELECT count(*) FROM torrent_reports WHERE NOT resolved),'providers',(SELECT count(*) FROM provider_state WHERE enabled))").fetch_one(pg),
            sqlx::query_scalar::<_, Value>("SELECT jsonb_build_object('enabled',enabled,'due',enabled AND next_run_at<=now()) FROM provider_state").fetch_all(pg)
        ).map_err(fail)?;
        let scheduler = scheduler_label(&providers);
        let memory = tokio::fs::read_to_string("/proc/self/status")
            .await
            .ok()
            .and_then(|status| resident_memory_label(&status));
        json!({"section": section, "counts": counts, "health": {"database": "Healthy", "scheduler": scheduler, "memory": memory}})
    } else {
        let query = match section {
            "providers" | "jobs" => {
                "SELECT jsonb_build_object('id',provider,'name',provider,'frequency',frequency_seconds,'enabled',enabled,'due',enabled AND next_run_at<=now(),'status',CASE WHEN last_error IS NOT NULL THEN 'attention' WHEN enabled THEN 'enabled' ELSE 'paused' END,'detail',last_error,'created_at',last_success_at) FROM provider_state ORDER BY provider"
            }
            "pending" => {
                "SELECT jsonb_build_object('id',t.id::text,'title',t.name,'source_url',t.source_url,'license',t.license,'revision',r.revision,'state',t.state,'evidence',CASE WHEN t.metadata_matched THEN 'Names and sizes matched upstream metadata' ELSE 'No full names and sizes match confirmed' END,'created_at',t.created_at) FROM torrent_submissions t JOIN model_revisions r ON r.id=t.revision_id WHERE t.state='pending' ORDER BY t.id DESC LIMIT 100"
            }
            "published" => {
                "SELECT jsonb_build_object('id',id::text,'title',name,'url',source_url,'state',state,'created_at',created_at) FROM torrent_submissions WHERE state='approved' ORDER BY id DESC LIMIT 100"
            }
            "reports" => {
                "SELECT jsonb_build_object('id',id::text,'title','Torrent #'||torrent_id,'reason',reason,'created_at',created_at) FROM torrent_reports WHERE NOT resolved ORDER BY id DESC LIMIT 100"
            }
            "models" => {
                "SELECT jsonb_build_object('id',id::text,'title',name,'description',description,'license',license,'url','/models/'||id) FROM model_catalog ORDER BY id DESC LIMIT 30"
            }
            "audit" => {
                "SELECT jsonb_build_object('id',id::text,'title',action,'detail',target,'reason',reason,'created_at',created_at) FROM admin_audit ORDER BY id DESC LIMIT 100"
            }
            _ => unreachable!("admin sections are allowlisted"),
        };
        let mut records: Vec<Value> = sqlx::query_scalar(query).fetch_all(pg).await.map_err(fail)?;
        if section == "jobs" {
            records.retain(|row| row["status"] == "attention");
        }
        json!({"section": section, (section): records})
    };
    Ok(page("admin", "Administration", json!({"admin": admin})))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Action {
    #[validate(required, max_length(32))]
    action: String,
    #[validate(required, max_length(220))]
    id: String,
    #[validate(max_length(1024))]
    reason: Option<String>,
    frequency: Option<i32>,
    enabled: Option<String>,
    #[validate(max_length(256))]
    title: Option<String>,
    #[validate(max_length(4000))]
    description: Option<String>,
    #[validate(max_length(160))]
    license: Option<String>,
    #[validate(max_length(200))]
    repository: Option<String>,
}

fn number(s: &str) -> laravel::Result<i64> {
    s.parse::<i64>()
        .ok()
        .filter(|i| *i > 0)
        .ok_or_else(|| laravel::abort(422))
}

pub async fn action(Authenticated(user): Authenticated<User>, Valid(form): Valid<Action>) -> laravel::Result<Redirect> {
    let pg = catalog::pool().map_err(fail)?;
    let mut tx = pg.begin().await.map_err(fail)?;
    let section = action_section(&form.action);
    let n=match form.action.as_str() {
        "approve"|"reject"|"remove"=>{
            let id=number(&form.id)?;
            let state=match form.action.as_str(){"approve"=>"approved","reject"=>"rejected",_=>"removed"};
            let row=sqlx::query_as::<_,(i64,Option<String>,String)>("SELECT model_id,license,state FROM torrent_submissions WHERE id=$1 FOR UPDATE").bind(id).fetch_optional(&mut *tx).await.map_err(fail)?.ok_or_else(||laravel::abort(404))?;
            if state=="approved" && (!row.1.as_deref().is_some_and(catalog::redistributable)||row.2!="pending"){
                return Ok(Redirect::to("/admin?section=pending").with("error","Approval requires a pending torrent with a supported redistribution license."));
            }
            if state=="rejected" && row.2!="pending" || state=="removed" && row.2!="approved" {return Err(laravel::abort(409));}
            sqlx::query("SELECT id FROM model_catalog WHERE id=$1 FOR UPDATE").bind(row.0).execute(&mut *tx).await.map_err(fail)?;
            sqlx::query("UPDATE torrent_submissions SET state=$1,reason=$2 WHERE id=$3").bind(state).bind(&form.reason).bind(id).execute(&mut *tx).await.map_err(fail)?;
            sqlx::query("UPDATE model_catalog SET has_torrents=EXISTS(SELECT 1 FROM torrent_submissions WHERE model_id=$1 AND state='approved') WHERE id=$1")
                .bind(row.0).execute(&mut *tx).await.map_err(fail)?.rows_affected()
        },
        "resolve_report"=>sqlx::query("UPDATE torrent_reports SET resolved=true WHERE id=$1 AND NOT resolved").bind(number(&form.id)?).execute(&mut *tx).await.map_err(fail)?.rows_affected(),
        "retry"=>sqlx::query("UPDATE provider_state SET next_run_at=now(),failure_count=0,last_error=NULL WHERE provider=$1").bind(&form.id).execute(&mut *tx).await.map_err(fail)?.rows_affected(),
        "configure_provider"=>{
            let frequency=form.frequency.filter(|v|(60..=1_209_600).contains(v)).ok_or_else(||laravel::abort(422))?;
            let enabled=matches!(form.enabled.as_deref(),Some("true"|"1"|"on"));
            sqlx::query("UPDATE provider_state SET frequency_seconds=$1,enabled=$2,next_run_at=now() WHERE provider=$3").bind(frequency).bind(enabled).bind(&form.id).execute(&mut *tx).await.map_err(fail)?.rows_affected()
        },
        "add_repository"=>{
            let repo=form.repository.as_deref().unwrap_or_default();
            let safe=repo.split('/').collect::<Vec<_>>();
            let expected=match form.id.as_str(){"github"=>2,"model-scope"=>1,_=>return Err(laravel::abort(422))};
            if safe.len()!=expected||safe.iter().any(|s|s.is_empty()||*s=="."||*s==".."||!s.bytes().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'-'|b'_'|b'.'))){return Err(laravel::abort(422));}
            sqlx::query("INSERT INTO provider_repositories(provider,repository) VALUES($1,$2) ON CONFLICT DO NOTHING")
                .bind(&form.id).bind(repo.to_lowercase()).execute(&mut *tx).await.map_err(fail)?.rows_affected()
        },
        "update_model"=>sqlx::query("UPDATE model_catalog SET name=coalesce(nullif($1,''),name),description=coalesce($2,description),license=coalesce(nullif($3,''),license) WHERE id=$4")
            .bind(&form.title).bind(&form.description).bind(&form.license).bind(number(&form.id)?).execute(&mut *tx).await.map_err(fail)?.rows_affected(),
        _=>return Err(laravel::abort(422))
    };
    if n == 0 {
        return Err(laravel::abort(404));
    }
    sqlx::query("INSERT INTO admin_audit(actor,action,target,reason) VALUES($1,$2,$3,$4)")
        .bind(user.id as i64)
        .bind(form.action)
        .bind(form.id)
        .bind(form.reason)
        .execute(&mut *tx)
        .await
        .map_err(fail)?;
    tx.commit().await.map_err(fail)?;
    Ok(Redirect::to("/admin")
        .with_query([("section", section)])
        .with("notice", "Change saved."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_selection_defaults_to_overview_and_allowlists_keys() {
        assert_eq!(admin_section(None), "overview");
        assert_eq!(admin_section(Some("section=invalid")), "overview");
        assert_eq!(admin_section(Some("section=https%3A%2F%2Fexample.org")), "overview");
        for section in ADMIN_SECTIONS {
            assert_eq!(admin_section(Some(&format!("section={section}"))), *section);
        }
    }

    #[test]
    fn actions_return_to_their_own_section() {
        assert_eq!(action_section("approve"), "pending");
        assert_eq!(action_section("reject"), "pending");
        assert_eq!(action_section("remove"), "published");
        assert_eq!(action_section("resolve_report"), "reports");
        assert_eq!(action_section("retry"), "jobs");
        assert_eq!(action_section("configure_provider"), "providers");
        assert_eq!(action_section("add_repository"), "providers");
        assert_eq!(action_section("update_model"), "models");
    }

    #[test]
    fn memory_uses_resident_usage_and_does_not_guess() {
        assert_eq!(
            resident_memory_label("VmSize: 99001 kB\nVmRSS: 80078 kB\n").as_deref(),
            Some("82 MB")
        );
        assert_eq!(resident_memory_label("VmSize: 99001 kB\n"), None);
        assert_eq!(resident_memory_label("VmRSS: 82 MB\n"), None);
    }

    #[test]
    fn scheduler_reports_due_idle_and_paused_from_provider_schedules() {
        assert_eq!(scheduler_label(&[json!({"enabled":true,"due":true})]), "Due");
        assert_eq!(scheduler_label(&[json!({"enabled":true,"due":false})]), "Idle");
        assert_eq!(scheduler_label(&[json!({"enabled":false,"due":false})]), "Paused");
    }
}

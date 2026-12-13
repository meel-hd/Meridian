use model_index_providers::{Provider, ProviderClient};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let c = ProviderClient::new()?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            for (p, repo) in [
                (Provider::HuggingFace, None),
                (Provider::ModelScope, None),
                (Provider::Github, Some("ultralytics/assets")),
            ] {
                match c.page(p, None, repo).await {
                    Ok(page) => println!(
                        "{p}: {} model rows; next page: {}; catalog capped: {}",
                        page.models.len(),
                        page.next_cursor.is_some(),
                        page.incomplete
                    ),
                    Err(e) => eprintln!("{p}: {e}"),
                }
            }
            for (url, revision) in [
                ("https://huggingface.co/Qwen/Qwen3-8B", "main"),
                (
                    "https://modelscope.cn/models/Qwen/Qwen3-8B",
                    "26028140be3ee69b82b1d1450179ab71bb1121b9",
                ),
            ] {
                match c.revision(url, revision).await {
                    Ok(m) => println!(
                        "{} revision {}: {} file metadata rows, complete={}",
                        m.id,
                        m.revision.as_deref().unwrap_or("?"),
                        m.files.len(),
                        m.files_complete
                    ),
                    Err(e) => eprintln!("{url}: {e}"),
                }
            }
            Ok(())
        })
}

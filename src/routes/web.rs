use crate::{admin, torrents, web};
use laravel::prelude::*;
use laravel::{
    auth::Authenticate,
    http::middleware::{LimitBody, LimitUploads},
};

pub fn routes(route: &mut Router) {
    route.get("/", web::home);
    route.get("/search", web::browse);
    route.get("/models/{id}", web::model);
    route.get("/publishers/{publisher}", web::publisher);
    route.get("/trending", web::trending);
    route.get("/recent", web::recent);
    route.get("/about", web::about);
    route.get("/docs", web::docs);
    route.get("/docs/{guide}", web::docs_guide);
    route.get("/privacy", web::privacy);
    route.get("/terms", web::terms);
    route.get("/submit", torrents::submit_page);
    route
        .post("/submit", torrents::submit)
        .middleware(LimitUploads::megabytes(3));
    route.get("/report", torrents::report_page);
    route
        .post("/report", torrents::report)
        .middleware(LimitBody::megabytes(1));
    route.get("/torrents/{file}", torrents::download);
    route.get("/robots.txt", web::robots);
    route.get("/sitemap.xml", web::sitemap);
    route.get("/sitemaps/{file}", web::sitemap_page);
    route.get("/healthz", web::health);
    route.get("/admin/login", admin::login_page);
    route.post("/admin/login", admin::login);
    route.get("/admin", admin::dashboard).middleware(Authenticate);
    route.post("/admin/logout", admin::logout).middleware(Authenticate);
    route.post("/admin/actions", admin::action).middleware(Authenticate);
    route.fallback(async || laravel::abort(404));
}

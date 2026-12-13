use crate::web;
use laravel::prelude::*;
pub fn routes(route: &mut Router) {
    route.get("/v1/search", web::api_search);
    route.get("/v1/models/{id}", web::api_model);
    route.get("/v1/models/{id}/revisions", web::api_revisions);
    route.get("/v1/models/{id}/torrents", web::api_torrents);
    route.get("/v1/models/{id}/variants", web::api_variants);
    route.get("/v1/models/{id}/revisions/{revision}/files", web::api_files);
    route.get("/v1/publishers", web::api_publishers);
    route.get("/v1/trending", web::api_trending);
    route.get("/v1/recent", web::api_recent);
    route.get("/v1/providers", web::api_providers);
    route.get("/v1/autocomplete", web::api_autocomplete);
}

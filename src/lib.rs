pub mod file_store;
mod jwt_middleware;
mod web_app;

use actix_web::web;
use actix_web_httpauth::middleware::HttpAuthentication;

pub fn configure_routes(config: &mut web::ServiceConfig) {
    config
        .service(
            web::resource("/api/sync")
                .wrap(HttpAuthentication::bearer(jwt_middleware::jwt_middleware))
                .route(web::put().to(file_store::write))
                .route(web::get().to(file_store::read))
                .route(web::post().to(file_store::test)),
        )
        .service(web::resource("/test").route(web::get().to(web_app::test)));
}

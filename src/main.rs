use actix_web::{middleware::Logger, web, App, HttpServer};
use dotenv::dotenv;
use electerm_sync_rust_server::{configure_routes, file_store::S3Store};
use env_logger::{Builder, Env};
use std::{env, io};

#[actix_web::main]
async fn main() -> io::Result<()> {
    dotenv().ok();
    let port = env::var("PORT").unwrap_or_else(|_| "7837".into());
    let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let workers = env::var("WORKERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or_else(num_cpus::get);
    Builder::from_env(Env::default().filter_or("MY_LOG_LEVEL", "info")).init();
    for key in ["JWT_SECRET", "JWT_USERS"] {
        if env::var(key).unwrap_or_default().trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{key} is required"),
            ));
        }
    }
    let store = web::Data::new(S3Store::from_env().await?);
    log::info!("S3 storage configured; workers: {workers}");
    log::info!("Electerm sync API: http://{host}:{port}/api/sync");

    HttpServer::new(move || {
        App::new()
            .app_data(store.clone())
            .wrap(Logger::default())
            .configure(configure_routes)
    })
    .workers(workers)
    .bind(format!("{host}:{port}"))?
    .run()
    .await
}

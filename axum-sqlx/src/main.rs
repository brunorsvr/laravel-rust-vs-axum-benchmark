//! The Chirper benchmark API written directly on Axum + Tokio + SQLx, with no
//! framework on top. It returns the same JSON as the Laravel Rust app.
//!
//! QUERY_MODE=same (default) sends the same SQL statements Laravel Rust sends
//! (count + page + authors IN (...)). QUERY_MODE=join does what most people
//! would write: one JOIN instead of the separate authors query.

mod db;
mod error;
mod handlers;
mod models;
mod pagination;

use std::{env, sync::Arc};

use axum::{Router, http::StatusCode, routing::get};
use sqlx::{MySqlPool, mysql::MySqlPoolOptions};

/// State shared by every handler.
struct App {
    pool: MySqlPool,
    /// Absolute URL of the chirps index, the base of every pagination link.
    path: String,
    /// QUERY_MODE=join.
    join: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database_url = env::var("DATABASE_URL")?;
    let base = env::var("APP_URL").unwrap_or_else(|_| "http://localhost:8000".into());
    let port: u16 = env::var("PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(8000);
    let max_connections = env::var("DB_MAX_CONNECTIONS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);

    let pool = MySqlPoolOptions::new()
        .max_connections(max_connections)
        .connect(&database_url)
        .await?;

    let app = Arc::new(App {
        pool,
        path: format!("{base}/api/v1/chirps"),
        join: env::var("QUERY_MODE").is_ok_and(|mode| mode == "join"),
    });

    let router = Router::new()
        .route("/up", get(|| async { StatusCode::OK }))
        .route("/api/v1/chirps", get(handlers::index))
        .route("/api/v1/chirps/{id}", get(handlers::show))
        .fallback(error::not_found)
        .with_state(app);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

//! Error responses, with the same bodies Laravel returns in production.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

/// A failed query: logged, then answered as 500 "Server Error".
pub struct Error(sqlx::Error);

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self(error)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        eprintln!("database error: {}", self.0);
        message(StatusCode::INTERNAL_SERVER_ERROR, "Server Error")
    }
}

#[derive(Serialize)]
struct Message {
    message: &'static str,
}

fn message(status: StatusCode, message: &'static str) -> Response {
    (status, Json(Message { message })).into_response()
}

pub async fn not_found() -> Response {
    message(StatusCode::NOT_FOUND, "Not Found")
}

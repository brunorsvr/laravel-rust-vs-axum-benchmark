//! The two API routes.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::{
    App, db,
    error::{Error, not_found},
    pagination::{self, Page},
};

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<String>,
}

pub async fn index(
    State(app): State<Arc<App>>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page>, Error> {
    // Like Laravel: a missing or invalid page is page 1.
    let page = query
        .page
        .and_then(|page| page.parse::<u64>().ok())
        .filter(|page| *page >= 1)
        .unwrap_or(1);

    let total = db::count_chirps(&app.pool).await?;
    let data = db::page(
        &app.pool,
        app.join,
        pagination::PER_PAGE,
        pagination::offset(page),
    )
    .await?;
    Ok(Json(Page::new(&app.path, page, total, data)))
}

pub async fn show(State(app): State<Arc<App>>, Path(id): Path<String>) -> Result<Response, Error> {
    let Ok(id) = id.parse::<u64>() else {
        return Ok(not_found().await);
    };

    Ok(match db::find(&app.pool, app.join, id).await? {
        Some(chirp) => Json(chirp).into_response(),
        None => not_found().await,
    })
}

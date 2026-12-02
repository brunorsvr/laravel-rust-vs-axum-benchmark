//! The Chirper benchmark API written by hand on Axum + Tokio + SQLx, with no
//! framework on top. It returns the same JSON as the Laravel Rust app.
//!
//! QUERY_MODE=same (default) sends the same SQL statements Laravel Rust sends
//! (count + page + authors IN (...)). QUERY_MODE=join does what most people
//! would write by hand: one JOIN instead of the separate authors query.

use std::{collections::HashMap, env, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize, Serializer};
use sqlx::{FromRow, MySql, MySqlPool, QueryBuilder, mysql::MySqlPoolOptions};
use time::{
    PrimitiveDateTime, format_description::BorrowedFormatItem, macros::format_description,
};

const PER_PAGE: u64 = 50;
const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");

struct App {
    pool: MySqlPool,
    path: String,
    join: bool,
}

fn timestamp<S: Serializer>(value: &Option<PrimitiveDateTime>, s: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => s.serialize_str(&value.format(TIMESTAMP).map_err(serde::ser::Error::custom)?),
        None => s.serialize_none(),
    }
}

#[derive(Clone, Serialize, FromRow)]
struct Author {
    id: u64,
    username: String,
    #[serde(serialize_with = "timestamp")]
    created_at: Option<PrimitiveDateTime>,
    #[serde(serialize_with = "timestamp")]
    updated_at: Option<PrimitiveDateTime>,
}

#[derive(FromRow)]
struct ChirpRow {
    id: u64,
    text: String,
    author_id: u64,
    created_at: Option<PrimitiveDateTime>,
    updated_at: Option<PrimitiveDateTime>,
}

#[derive(FromRow)]
struct JoinedRow {
    id: u64,
    text: String,
    author_id: u64,
    created_at: Option<PrimitiveDateTime>,
    updated_at: Option<PrimitiveDateTime>,
    author_username: String,
    author_created_at: Option<PrimitiveDateTime>,
    author_updated_at: Option<PrimitiveDateTime>,
}

#[derive(Serialize)]
struct Chirp {
    id: u64,
    text: String,
    author_id: u64,
    #[serde(serialize_with = "timestamp")]
    created_at: Option<PrimitiveDateTime>,
    #[serde(serialize_with = "timestamp")]
    updated_at: Option<PrimitiveDateTime>,
    author: Author,
}

impl Chirp {
    fn new(row: ChirpRow, author: Author) -> Self {
        Self {
            id: row.id,
            text: row.text,
            author_id: row.author_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            author,
        }
    }
}

impl From<JoinedRow> for Chirp {
    fn from(row: JoinedRow) -> Self {
        Self {
            id: row.id,
            text: row.text,
            author_id: row.author_id,
            created_at: row.created_at,
            updated_at: row.updated_at,
            author: Author {
                id: row.author_id,
                username: row.author_username,
                created_at: row.author_created_at,
                updated_at: row.author_updated_at,
            },
        }
    }
}

#[derive(Serialize)]
struct Link {
    url: Option<String>,
    label: String,
    page: Option<u64>,
    active: bool,
}

/// Same fields, in the same order, as Laravel's length-aware paginator.
#[derive(Serialize)]
struct Page {
    current_page: u64,
    data: Vec<Chirp>,
    first_page_url: String,
    from: Option<u64>,
    last_page: u64,
    last_page_url: String,
    links: Vec<Link>,
    next_page_url: Option<String>,
    path: String,
    per_page: u64,
    prev_page_url: Option<String>,
    to: Option<u64>,
    total: u64,
}

struct Error(sqlx::Error);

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

async fn not_found() -> Response {
    message(StatusCode::NOT_FOUND, "Not Found")
}

/// `select ... where id in (?, ?, ...)` for the distinct authors of a page.
async fn authors(pool: &MySqlPool, ids: &[u64]) -> Result<HashMap<u64, Author>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut query =
        QueryBuilder::<MySql>::new("select `authors`.* from `authors` where `authors`.`id` in (");
    let mut list = query.separated(", ");
    for id in ids {
        list.push_bind(*id);
    }
    query.push(")");
    let rows: Vec<Author> = query.build_query_as().fetch_all(pool).await?;
    Ok(rows.into_iter().map(|author| (author.id, author)).collect())
}

fn distinct(ids: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut seen = Vec::new();
    for id in ids {
        if !seen.contains(&id) {
            seen.push(id);
        }
    }
    seen
}

#[derive(Deserialize)]
struct PageQuery {
    page: Option<String>,
}

async fn index(
    State(app): State<Arc<App>>,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page>, Error> {
    // Like Laravel: a missing or invalid page is page 1.
    let page = query
        .page
        .and_then(|page| page.parse::<u64>().ok())
        .filter(|page| *page >= 1)
        .unwrap_or(1);
    let offset = (page - 1).saturating_mul(PER_PAGE);

    let total: i64 = sqlx::query_scalar("select count(*) as `aggregate` from `chirps`")
        .fetch_one(&app.pool)
        .await?;
    let total = total as u64;

    let data: Vec<Chirp> = if app.join {
        sqlx::query_as::<_, JoinedRow>(
            "select c.id, c.text, c.author_id, c.created_at, c.updated_at, \
             a.username as author_username, a.created_at as author_created_at, \
             a.updated_at as author_updated_at \
             from chirps c join authors a on a.id = c.author_id \
             order by c.id desc limit ? offset ?",
        )
        .bind(PER_PAGE)
        .bind(offset)
        .fetch_all(&app.pool)
        .await?
        .into_iter()
        .map(Chirp::from)
        .collect()
    } else {
        let rows: Vec<ChirpRow> = sqlx::query_as(
            "select `chirps`.* from `chirps` order by `chirps`.`id` desc limit ? offset ?",
        )
        .bind(PER_PAGE)
        .bind(offset)
        .fetch_all(&app.pool)
        .await?;
        let authors = authors(&app.pool, &distinct(rows.iter().map(|row| row.author_id))).await?;
        rows.into_iter()
            .filter_map(|row| {
                let author = authors.get(&row.author_id)?.clone();
                Some(Chirp::new(row, author))
            })
            .collect()
    };

    let url = |page: u64| format!("{}?page={page}", app.path);
    let last_page = total.div_ceil(PER_PAGE).max(1);
    let previous = (page > 1).then(|| page - 1);
    let next = (page < last_page).then(|| page + 1);
    let count = data.len() as u64;

    // The dataset has four pages, so every page gets a link (Laravel only
    // starts collapsing them into "..." on much longer lists).
    let mut links = Vec::with_capacity(last_page as usize + 2);
    links.push(Link {
        url: previous.map(url),
        label: "&laquo; Previous".into(),
        page: previous,
        active: false,
    });
    for number in 1..=last_page {
        links.push(Link {
            url: Some(url(number)),
            label: number.to_string(),
            page: Some(number),
            active: number == page,
        });
    }
    links.push(Link {
        url: next.map(url),
        label: "Next &raquo;".into(),
        page: next,
        active: false,
    });

    Ok(Json(Page {
        current_page: page,
        first_page_url: url(1),
        from: (count > 0).then(|| offset + 1),
        last_page,
        last_page_url: url(last_page),
        links,
        next_page_url: next.map(url),
        path: app.path.clone(),
        per_page: PER_PAGE,
        prev_page_url: previous.map(url),
        to: (count > 0).then(|| offset + count),
        total,
        data,
    }))
}

async fn show(State(app): State<Arc<App>>, Path(id): Path<String>) -> Result<Response, Error> {
    let Ok(id) = id.parse::<u64>() else {
        return Ok(not_found().await);
    };

    let chirp = if app.join {
        sqlx::query_as::<_, JoinedRow>(
            "select c.id, c.text, c.author_id, c.created_at, c.updated_at, \
             a.username as author_username, a.created_at as author_created_at, \
             a.updated_at as author_updated_at \
             from chirps c join authors a on a.id = c.author_id where c.id = ? limit 1",
        )
        .bind(id)
        .fetch_optional(&app.pool)
        .await?
        .map(Chirp::from)
    } else {
        let row: Option<ChirpRow> =
            sqlx::query_as("select `chirps`.* from `chirps` where `chirps`.`id` = ? limit 1")
                .bind(id)
                .fetch_optional(&app.pool)
                .await?;
        match row {
            Some(row) => {
                let mut authors = authors(&app.pool, &[row.author_id]).await?;
                authors.remove(&row.author_id).map(|author| Chirp::new(row, author))
            }
            None => None,
        }
    };

    Ok(match chirp {
        Some(chirp) => Json(chirp).into_response(),
        None => not_found().await,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database_url = env::var("DATABASE_URL")?;
    let base = env::var("APP_URL").unwrap_or_else(|_| "http://localhost:8000".into());
    let port: u16 = env::var("PORT").ok().and_then(|port| port.parse().ok()).unwrap_or(8000);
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
        .route("/api/v1/chirps", get(index))
        .route("/api/v1/chirps/{id}", get(show))
        .fallback(not_found)
        .with_state(app);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    axum::serve(listener, router).await?;
    Ok(())
}

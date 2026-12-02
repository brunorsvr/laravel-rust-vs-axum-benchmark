//! Every SQL statement the app sends. Without QUERY_MODE=join these are the
//! statements Laravel Rust sends: the page, then its authors with `IN (...)`.

use std::collections::HashMap;

use sqlx::{MySql, MySqlPool, QueryBuilder};

use crate::models::{Author, Chirp, ChirpRow, JoinedRow};

pub async fn count_chirps(pool: &MySqlPool) -> Result<u64, sqlx::Error> {
    let total: i64 = sqlx::query_scalar("select count(*) as `aggregate` from `chirps`")
        .fetch_one(pool)
        .await?;
    Ok(total as u64)
}

/// Newest first.
pub async fn page(
    pool: &MySqlPool,
    join: bool,
    limit: u64,
    offset: u64,
) -> Result<Vec<Chirp>, sqlx::Error> {
    if join {
        return Ok(sqlx::query_as::<_, JoinedRow>(
            "select c.id, c.text, c.author_id, c.created_at, c.updated_at, \
             a.username as author_username, a.created_at as author_created_at, \
             a.updated_at as author_updated_at \
             from chirps c join authors a on a.id = c.author_id \
             order by c.id desc limit ? offset ?",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(Chirp::from)
        .collect());
    }

    let rows: Vec<ChirpRow> = sqlx::query_as(
        "select `chirps`.* from `chirps` order by `chirps`.`id` desc limit ? offset ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let authors = authors(pool, &distinct(rows.iter().map(|row| row.author_id))).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let author = authors.get(&row.author_id)?.clone();
            Some(Chirp::new(row, author))
        })
        .collect())
}

pub async fn find(pool: &MySqlPool, join: bool, id: u64) -> Result<Option<Chirp>, sqlx::Error> {
    if join {
        return Ok(sqlx::query_as::<_, JoinedRow>(
            "select c.id, c.text, c.author_id, c.created_at, c.updated_at, \
             a.username as author_username, a.created_at as author_created_at, \
             a.updated_at as author_updated_at \
             from chirps c join authors a on a.id = c.author_id where c.id = ? limit 1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await?
        .map(Chirp::from));
    }

    let row: Option<ChirpRow> =
        sqlx::query_as("select `chirps`.* from `chirps` where `chirps`.`id` = ? limit 1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let mut authors = authors(pool, &[row.author_id]).await?;
    Ok(authors
        .remove(&row.author_id)
        .map(|author| Chirp::new(row, author)))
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

/// Keeps first-seen order, like Laravel's eager loader.
fn distinct(ids: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut seen = Vec::new();
    for id in ids {
        if !seen.contains(&id) {
            seen.push(id);
        }
    }
    seen
}

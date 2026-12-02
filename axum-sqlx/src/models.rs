//! Rows as SQLx reads them, and the JSON shapes Laravel Rust returns.

use serde::{Serialize, Serializer};
use sqlx::FromRow;
use time::{PrimitiveDateTime, format_description::BorrowedFormatItem, macros::format_description};

const TIMESTAMP: &[BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");

fn timestamp<S: Serializer>(value: &Option<PrimitiveDateTime>, s: S) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => {
            s.serialize_str(&value.format(TIMESTAMP).map_err(serde::ser::Error::custom)?)
        }
        None => s.serialize_none(),
    }
}

#[derive(Clone, Serialize, FromRow)]
pub struct Author {
    pub id: u64,
    pub username: String,
    #[serde(serialize_with = "timestamp")]
    pub created_at: Option<PrimitiveDateTime>,
    #[serde(serialize_with = "timestamp")]
    pub updated_at: Option<PrimitiveDateTime>,
}

/// `select chirps.*`, before its author is attached.
#[derive(FromRow)]
pub struct ChirpRow {
    pub id: u64,
    pub text: String,
    pub author_id: u64,
    pub created_at: Option<PrimitiveDateTime>,
    pub updated_at: Option<PrimitiveDateTime>,
}

/// One row of the chirps JOIN authors query.
#[derive(FromRow)]
pub struct JoinedRow {
    pub id: u64,
    pub text: String,
    pub author_id: u64,
    pub created_at: Option<PrimitiveDateTime>,
    pub updated_at: Option<PrimitiveDateTime>,
    pub author_username: String,
    pub author_created_at: Option<PrimitiveDateTime>,
    pub author_updated_at: Option<PrimitiveDateTime>,
}

#[derive(Serialize)]
pub struct Chirp {
    pub id: u64,
    pub text: String,
    pub author_id: u64,
    #[serde(serialize_with = "timestamp")]
    pub created_at: Option<PrimitiveDateTime>,
    #[serde(serialize_with = "timestamp")]
    pub updated_at: Option<PrimitiveDateTime>,
    pub author: Author,
}

impl Chirp {
    pub fn new(row: ChirpRow, author: Author) -> Self {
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

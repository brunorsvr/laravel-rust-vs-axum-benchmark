//! Laravel's length-aware paginator, field for field.

use serde::Serialize;

use crate::models::Chirp;

pub const PER_PAGE: u64 = 50;

/// Rows to skip before `page` (1-based).
pub fn offset(page: u64) -> u64 {
    (page - 1).saturating_mul(PER_PAGE)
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
pub struct Page {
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

impl Page {
    /// `path` is the absolute URL of the index that every link points to.
    pub fn new(path: &str, page: u64, total: u64, data: Vec<Chirp>) -> Self {
        let url = |page: u64| format!("{path}?page={page}");
        let offset = offset(page);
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

        Self {
            current_page: page,
            first_page_url: url(1),
            from: (count > 0).then(|| offset + 1),
            last_page,
            last_page_url: url(last_page),
            links,
            next_page_url: next.map(url),
            path: path.to_owned(),
            per_page: PER_PAGE,
            prev_page_url: previous.map(url),
            to: (count > 0).then(|| offset + count),
            total,
            data,
        }
    }
}

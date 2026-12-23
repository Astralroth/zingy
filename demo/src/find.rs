//! The search that opens with Ctrl+K: pages, requests and customers.

use crate::{
    AppState,
    data::{CustomerOrder, RequestFilter, Role, User},
};
use axum::{
    Extension,
    extract::{Query, State},
};
use serde::Deserialize;
use zingy::prelude::*;

/// How many of each kind.
const MAX: usize = 5;

/// The menu of each role.
pub fn pages(role: Role) -> Vec<(&'static str, &'static str)> {
    let mut pages = vec![("Requests", "/requests")];
    if role >= Role::Editor {
        pages.push(("Summary", "/summary"));
    }
    pages.extend([("Customers", "/customers"), ("Components", "/components")]);
    if role == Role::Admin {
        pages.extend([
            ("Categories", "/categories"),
            ("Users", "/users"),
            ("Activity", "/activity"),
        ]);
    }
    pages
}

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
}

pub async fn options(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Query(Search { q }): Query<Search>,
) -> Result<Html, WebError> {
    let text = q.trim().to_lowercase();
    let mut options = Options::new();
    if text.is_empty() {
        return Ok(options.to_html());
    }
    let mut pages = pages(user.role);
    pages.extend([
        ("Board", "/requests/board"),
        ("Calendar", "/requests/calendar"),
        ("My account", "/account"),
    ]);
    for (name, url) in pages {
        if name.to_lowercase().contains(&text) {
            options = options.option(url, name);
        }
    }

    // Each person finds what they could see in the list.
    let sees_all = user.role >= Role::Editor;
    let number = text.trim_start_matches('#').parse();
    let by_number = match number {
        Ok(id) => match state.db.get_request(id).await {
            Ok(request) => Some(request).filter(|r| sees_all || r.created_by == user.id),
            Err(WebError::NotFound) => None,
            Err(error) => return Err(error),
        },
        Err(_) => None,
    };
    let filter = RequestFilter {
        text: text.clone(),
        created_by: (!sees_all).then_some(user.id),
        ..RequestFilter::default()
    };
    let found = state.db.all_requests(&filter, MAX).await?;
    let same = by_number.as_ref().map(|r| r.id);
    let found = found.into_iter().filter(|r| Some(r.id) != same);
    for r in by_number.into_iter().chain(found) {
        let name = format!("#{} {}", r.id, r.title);
        options = options.option(format!("/requests/{}", r.id), name);
    }

    let order = CustomerOrder::default();
    let customers = state.db.search_customers(&text, order, 1).await?;
    for c in customers.rows.into_iter().take(MAX) {
        let query = serde_urlencoded::to_string([("q", &c.name)]);
        let url = format!("/customers?{}", query.expect("text always encodes"));
        options = options.option(url, format!("Customer: {}", c.name));
    }
    Ok(options.to_html())
}

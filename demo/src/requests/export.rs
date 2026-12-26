//! The list as an Excel file, with the same filters.

use super::{Filter, today};
use crate::{
    AppState,
    data::{User, WorkRequest},
};
use axum::{
    Extension,
    extract::{Query, State},
    response::Response,
};
use chrono::{Local, NaiveDateTime, TimeZone};
use zingy::{Cell, Excel, WebError};

/// So that one file doesn't use up the memory.
const MAX_ROWS: usize = 20_000;

pub async fn export(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Query(filter): Query<Filter>,
) -> Result<Response, WebError> {
    // One more, to know if there are too many.
    let requests = state
        .db
        .all_requests(&filter.wanted(&user), MAX_ROWS + 1)
        .await?;
    file(requests).download().await
}

fn file(requests: Vec<WorkRequest>) -> Excel {
    let today = today();
    Excel::new(format!("requests-{today}"))
        .sheet("Requests")
        .max_rows(MAX_ROWS)
        .too_many_text("There are too many requests for one file. Go back and filter them first.")
        .column("Number", 9)
        .column("Request", 40)
        .column("Details", 60)
        .column("Status", 12)
        .column("Priority", 10)
        .column("Category", 18)
        .column("Needed by", 12)
        .column("Overdue", 9)
        .column("Requested by", 22)
        .column("Assigned to", 22)
        .column("Created", 17)
        .rows(requests.into_iter().map(|r| {
            let overdue = if r.is_overdue(today) { "Yes" } else { "" };
            [
                Cell::integer(r.id),
                Cell::long_text(r.title),
                Cell::long_text(r.description),
                Cell::text(r.status.label()),
                Cell::text(r.priority.label()),
                Cell::text(r.category.unwrap_or_default()),
                r.due.map(Cell::date).unwrap_or_default(),
                Cell::text(overdue),
                Cell::text(r.requester),
                Cell::text(r.assignee.unwrap_or_default()),
                local(&r.created_at)
                    .map(Cell::date_time)
                    .unwrap_or_default(),
            ]
        }))
}

/// From UTC to the time zone of the server: Excel has none.
fn local(utc: &str) -> Option<NaiveDateTime> {
    let utc = NaiveDateTime::parse_from_str(utc, "%Y-%m-%dT%H:%M:%SZ").ok()?;
    Some(Local.from_utc_datetime(&utc).naive_local())
}

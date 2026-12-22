//! What is pending, on the day it is needed.

use super::{Filter, LIST_CHANGED, today};
use crate::{
    AppState,
    data::{Priority, RequestFilter, User},
};
use axum::{
    Extension,
    extract::{Query, State},
};
use chrono::{Datelike, Days, Months, NaiveDate};
use serde::Deserialize;
use zingy::prelude::*;

/// More wouldn't fit on the screen. The list has them all.
const MAX: usize = 300;

#[derive(Deserialize)]
pub struct Month {
    /// Such as `2026-12`. This one, if it isn't valid.
    #[serde(default)]
    month: String,
}

impl Month {
    fn first(&self) -> NaiveDate {
        let first = NaiveDate::parse_from_str(&format!("{}-01", self.month), "%Y-%m-%d").ok();
        let first = first.filter(|date| (2000..2100).contains(&date.year()));
        first.unwrap_or_else(|| today().with_day(1).expect("every month has a first day"))
    }
}

pub async fn calendar(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(month): Query<Month>,
) -> Result<Html, WebError> {
    let first = month.first();
    let last = first + Months::new(1) - Days::new(1);
    let filter = RequestFilter {
        due_between: Some((first, last)),
        ..Filter::default().wanted(&user)
    };
    let mut requests = state.db.all_requests(&filter, MAX + 1).await?;
    let more = requests.len() > MAX;
    requests.truncate(MAX);
    let now = today();
    let this_month = (now.year(), now.month()) == (first.year(), first.month());
    let mut calendar = Calendar::new(first.year(), first.month())
        .today(this_month.then(|| now.day()))
        .links("#calendar", |year, month| {
            format!("/requests/calendar?month={year}-{month:02}")
        });
    for r in &requests {
        let Some(due) = r.due else { continue };
        let item = html! {
            a id={ "request-" (r.id) } href={ "/requests/" (r.id) } { (r.title) }
            @if r.is_overdue(now) { " " (Badge::new("Overdue", Tone::Danger)) }
            @else if r.priority == Priority::Urgent { " " (Badge::new("Urgent", Tone::Danger)) }
        };
        calendar = calendar.item(due.day(), item);
    }
    let url = format!("/requests/calendar?month={}", first.format("%Y-%m"));
    let view = html! {
        div id="calendar" hx-get=(url) hx-trigger={ (LIST_CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            @if more { (Alert::new(format!("Only the {MAX} most urgent are shown."), Tone::Warning)) }
            (calendar)
        }
    };
    if fragment {
        return Ok(view);
    }
    Ok(state.site(&user).page(
        "Calendar",
        "/requests",
        html! {
            (Breadcrumbs::new("Calendar").link("Requests", "/requests"))
            (view)
        },
    ))
}

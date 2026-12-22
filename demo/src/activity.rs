//! What people have done, for administrators. Requests have their own history.

use crate::{
    AppState,
    data::{Activity, ActivityFilter, Page, User},
};
use axum::{
    Extension, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime, TimeDelta};
use serde::{Deserialize, Serialize};
use zingy::prelude::*;

pub fn routes() -> Router<AppState> {
    Router::new().route("/activity", get(list))
}

impl AppState {
    /// Notes down something that is already done. If it can't, that isn't undone: the
    /// problem goes to the log.
    pub async fn record(&self, user: &User, text: &str) {
        if let Err(error) = self.db.record_activity(user.id, text).await {
            tracing::error!("activity of {} not recorded: {error}", user.actor().0);
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct Filter {
    q: String,
    from: String,
    to: String,
    page: usize,
}

impl Filter {
    fn for_data(&self) -> ActivityFilter {
        let day = |text: &str| {
            let day: NaiveDate = text.parse().ok()?;
            (2000..2100).contains(&day.year()).then_some(day)
        };
        ActivityFilter {
            text: self.q.trim().into(),
            since: day(&self.from).map(start),
            until: day(&self.to).map(|day| start(day + Days::new(1))),
        }
    }
}

/// When a day starts here, in UTC. Where the clocks change at midnight, it may not exist.
fn start(day: NaiveDate) -> NaiveDateTime {
    let midnight = day.and_time(Default::default());
    let start = |time: NaiveDateTime| time.and_local_timezone(Local).earliest();
    let start = start(midnight).or_else(|| start(midnight + TimeDelta::hours(1)));
    start.map_or(midnight, |time| time.naive_utc())
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(filter): Query<Filter>,
) -> Result<Html, WebError> {
    let page = state
        .db
        .list_activity(&filter.for_data(), filter.page)
        .await?;
    let list = list_view(&filter, &page);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page(
        "Activity",
        "/activity",
        html! {
            form."row filters" action="/activity" hx-get="/activity" hx-target="#list" hx-swap="outerHTML"
                hx-trigger="input delay:300ms, submit" hx-sync="this:replace" hx-push-url="true"
            {
                input.search type="search" name="q" value=(filter.q) autocomplete="off"
                    placeholder="Search by person or action" aria-label="Search by person or action";
                (DateRange::new("from", "to", "Days").values(&filter.from, &filter.to))
            }
            (list)
        },
    ))
}

fn list_view(filter: &Filter, page: &Page<Activity>) -> Html {
    let mut table = Table::new(["When", "Who", "What"]).empty_text("Nothing to show.");
    for a in &page.rows {
        table = table.row([
            LocalTime::new(&a.created_at).to_html(),
            html! { (a.author) },
            html! { (a.text) },
        ]);
    }
    let url = |page| {
        let query = serde_urlencoded::to_string(Filter {
            page,
            ..filter.clone()
        });
        format!("/activity?{}", query.expect("text always encodes"))
    };
    html! {
        div id="list" {
            (table)
            (Pagination::new(page.current, page.total, "#list", url))
        }
    }
}

//! What people have done, for administrators. Requests have their own history.

use crate::{
    AppState,
    data::{Activity, Page, User},
};
use axum::{
    Extension, Router,
    extract::{Query, State},
    routing::get,
};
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

#[derive(Deserialize, Serialize)]
struct Filter {
    #[serde(default)]
    q: String,
    #[serde(default)]
    page: usize,
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(Filter { q, page }): Query<Filter>,
) -> Result<Html, WebError> {
    let list = list_view(&q, &state.db.list_activity(&q, page).await?);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page(
        "Activity",
        "/activity",
        html! {
            div."row toolbar" {
                (SearchBox::new("/activity", "#list").value(&q).label("Search by person or action"))
            }
            (list)
        },
    ))
}

fn list_view(q: &str, page: &Page<Activity>) -> Html {
    let mut table = Table::new(["When", "Who", "What"]).empty_text("Nothing to show.");
    for a in &page.rows {
        table = table.row([
            LocalTime::new(&a.created_at).to_html(),
            html! { (a.author) },
            html! { (a.text) },
        ]);
    }
    let url = |page| {
        let query = serde_urlencoded::to_string(Filter { q: q.into(), page });
        format!("/activity?{}", query.expect("text always encodes"))
    };
    html! {
        div id="list" {
            (table)
            (Pagination::new(page.current, page.total, "#list", url))
        }
    }
}

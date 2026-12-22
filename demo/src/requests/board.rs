//! Requests in a column for each state, where editors can move them.

use super::{CHANGED, Filter, LIST_CHANGED, changes, due_view, find, notices, priority_badge};
use crate::{
    AppState,
    data::{RequestFilter, Role, Status, User, WorkRequest},
};
use axum::{
    Extension,
    extract::{Path, Query, State},
    response::IntoResponse,
};
use serde::Deserialize;
use zingy::prelude::*;

/// In each column. The list has them all.
const MAX: usize = 30;

#[derive(Deserialize)]
pub struct Shown {
    /// Only what whoever asks has assigned.
    #[serde(default)]
    mine: bool,
}

pub async fn board(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(shown): Query<Shown>,
) -> Result<Html, WebError> {
    let handles = user.role >= Role::Editor;
    let mine = shown.mine && handles;
    let url = |mine| {
        if mine {
            "/requests/board?mine=true"
        } else {
            "/requests/board"
        }
    };
    let mut board = Board::new();
    for status in Status::ALL {
        let filter = Filter {
            view: status.name().into(),
            // Of the finished ones, the last ones matter most.
            sort: match status {
                Status::Open | Status::InProgress => String::new(),
                Status::Done | Status::Rejected => "-number".into(),
            },
            ..Filter::default()
        };
        let wanted = RequestFilter {
            assigned_to: mine.then_some(user.id),
            ..filter.wanted(&user)
        };
        let requests = state.db.all_requests(&wanted, MAX + 1).await?;
        let cards = requests.iter().take(MAX).map(|r| card(r, handles));
        board = board.column(status.label(), cards);
        if requests.len() > MAX {
            // The list has no filter for the rest of someone's in one state.
            let rest = html! {
                @if mine { "Only " (MAX) " are shown." }
                @else { a href=(filter.url()) { "See all" } }
            };
            board = board.more(format!("{MAX}+"), rest);
        }
    }
    let view = html! {
        div id="board" hx-get=(url(mine)) hx-trigger={ (LIST_CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            @if handles {
                nav.views aria-label="Filter" {
                    @for (text, only) in [("Everyone's", false), ("Assigned to me", true)] {
                        a id={ "mine-" (only) } href=(url(only)) hx-get=(url(only)) hx-target="#board"
                            hx-swap="outerHTML" hx-push-url="true"
                            aria-current=[(mine == only).then_some("true")] { (text) }
                    }
                }
            }
            (board)
        }
    };
    if fragment {
        return Ok(view);
    }
    Ok(state.site(&user).page(
        "Board",
        "/requests",
        html! {
            (Breadcrumbs::new("Board").link("Requests", "/requests"))
            (view)
        },
    ))
}

fn card(r: &WorkRequest, handles: bool) -> Html {
    let mut menu = Menu::new(format!("move-{}", r.id), "Move").label(format!("Move #{}", r.id));
    for status in Status::ALL.into_iter().filter(|s| *s != r.status) {
        let (id, name, version) = (r.id, status.name(), r.version);
        let hx = Hx::put(format!("/requests/{id}/status/{name}?version={version}")).swap("none");
        menu = menu.button(Button::new(status.label()).hx(hx));
    }
    html! {
        a id={ "request-" (r.id) } href={ "/requests/" (r.id) } { "#" (r.id) " " (r.title) }
        div.row {
            (priority_badge(r.priority))
            @if let Some(category) = &r.category { (Badge::new(category, Tone::Neutral)) }
        }
        @if r.due.is_some() { div { "Needed by " (due_view(r)) } }
        div.muted { (r.assignee.as_deref().unwrap_or("Nobody assigned")) }
        @if handles { div { (menu) } }
    }
}

#[derive(Deserialize)]
pub struct Seen {
    /// The one on the screen, to notice if someone else changed it meanwhile.
    version: i32,
}

pub async fn change_status(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path((id, status)): Path<(i32, String)>,
    Query(seen): Query<Seen>,
) -> Result<impl IntoResponse, WebError> {
    let status = Status::from_name(&status).ok_or(WebError::NotFound)?;
    let before = find(&state, &user, id).await?;
    let after = WorkRequest {
        status,
        version: seen.version,
        ..before.clone()
    };
    let changes = changes(&before, &after);
    let reload = Actions::new().event(LIST_CHANGED);
    if changes.is_empty() {
        return Ok((reload, ""));
    }
    if seen.version != before.version || !state.db.save_request(&after, user.id, &changes).await? {
        let text = format!("Someone else changed #{id}. Look at it again before moving it.");
        return Ok((reload.toast(Tone::Warning, text), ""));
    }
    notices::updated(&state, &user, id, "Updated", &changes).await;
    let text = format!("#{id} is now in “{}”.", status.label());
    Ok((reload.announce(CHANGED).toast(Tone::Success, text), ""))
}

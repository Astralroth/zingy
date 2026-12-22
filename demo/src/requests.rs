//! Requests: everyone makes and follows theirs, and editors handle them all.

use crate::{
    AppState,
    account::{only, own_form},
    data::{Entry, Page, RequestFilter, Role, Status, User, WorkRequest},
};
use axum::{
    Extension, Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use zingy::prelude::*;

/// Event that makes the details reload.
const CHANGED: &str = "request-changed";

pub fn routes() -> Router<AppState> {
    let handling = Router::new().route("/requests/{id}", put(handle));
    Router::new()
        .route("/requests", get(list).post(create))
        .route("/requests/new", get(new))
        .route("/requests/{id}", get(details))
        .route("/requests/{id}/comments", post(comment))
        .merge(only(Role::Editor, handling))
}

fn badge(status: Status) -> Badge {
    let tone = match status {
        Status::Open => Tone::Warning,
        Status::InProgress => Tone::Primary,
        Status::Done => Tone::Success,
        Status::Rejected => Tone::Neutral,
    };
    Badge::new(status.label(), tone)
}

#[derive(Clone, Deserialize, Serialize)]
struct Filter {
    #[serde(default)]
    q: String,
    #[serde(default)]
    status: String,
    /// Only the ones assigned to whoever is looking.
    #[serde(default)]
    mine: bool,
    #[serde(default = "first_page")]
    page: usize,
}

fn first_page() -> usize {
    1
}

impl Filter {
    fn url(&self) -> String {
        let query = serde_urlencoded::to_string(self);
        format!(
            "/requests?{}",
            query.expect("text and numbers always encode")
        )
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(filter): Query<Filter>,
) -> Result<Html, WebError> {
    let sees_all = user.role >= Role::Editor;
    let wanted = RequestFilter {
        text: filter.q.trim().into(),
        status: Status::from_name(&filter.status),
        created_by: (!sees_all).then_some(user.id),
        assigned_to: (sees_all && filter.mine).then_some(user.id),
    };
    let page = state.db.list_requests(&wanted, filter.page).await?;
    let list = list_view(&filter, &page, sees_all);
    if fragment {
        return Ok(list);
    }
    // The box adds its own text to the address.
    let search = format!(
        "/requests?status={}&mine={}",
        wanted.status.map_or("", Status::name),
        filter.mine
    );
    Ok(state.site(&user).page("Requests", "/requests", html! {
        div."row toolbar" {
            (SearchBox::new(search, "#list").value(&filter.q).label("Search requests"))
            (Button::new("New request").tone(Tone::Primary).hx(Hx::get("/requests/new").target("#modal")))
        }
        (list)
    }))
}

fn list_view(filter: &Filter, page: &Page<WorkRequest>, sees_all: bool) -> Html {
    let with = |status: &str, mine| {
        Filter {
            status: status.into(),
            mine,
            page: 1,
            ..filter.clone()
        }
        .url()
    };
    let mut views = vec![(
        "All",
        with("", false),
        filter.status.is_empty() && !filter.mine,
    )];
    for s in Status::ALL {
        views.push((
            s.label(),
            with(s.name(), false),
            filter.status == s.name() && !filter.mine,
        ));
    }
    if sees_all {
        views.push(("Assigned to me", with("", true), filter.mine));
    }
    let mut table = Table::new([
        "Request",
        "Status",
        "Requested by",
        "Assigned to",
        "Created",
    ])
    .empty_text("There are no requests here.");
    for r in &page.rows {
        table = table.row([
            html! { a href={ "/requests/" (r.id) } { "#" (r.id) " " (r.title) } },
            badge(r.status).to_html(),
            html! { (r.requester) },
            html! { (r.assignee.as_deref().unwrap_or("—")) },
            LocalTime::new(&r.created_at).to_html(),
        ]);
    }
    let url = |page| {
        Filter {
            page,
            ..filter.clone()
        }
        .url()
    };
    html! {
        div id="list" {
            nav.views aria-label="Filter" {
                @for (text, url, current) in views {
                    a href=(url) aria-current=[current.then_some("true")] { (text) }
                }
            }
            (table)
            (Pagination::new(page.current, page.total, "#list", url))
        }
    }
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
}

/// Fails if the text is empty or longer than `max` characters.
fn length_error(text: &str, max: usize, error: &'static str) -> Option<&'static str> {
    (!(1..=max).contains(&text.chars().count())).then_some(error)
}

fn form_view(input: &Input, title: Option<&str>, description: Option<&str>) -> Html {
    let fields = html! {
        (Field::new("title", "What do you need?").value(&input.title).required().max_length(120).error(title))
        (TextArea::new("description", "Details").value(&input.description).error(description))
    };
    let form = HxForm::new(Hx::post("/requests").target("#modal"), fields).save_text("Send");
    Modal::new("New request", form.to_html()).to_html()
}

async fn new() -> Html {
    form_view(&Input::default(), None, None)
}

async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Form(input): Form<Input>,
) -> Result<Response, WebError> {
    let (title, description) = (input.title.trim(), lines(&input.description));
    let title_error = length_error(title, 120, "Write something, up to 120 characters.");
    let description_error = length_error(
        &description,
        2000,
        "Write something, up to 2000 characters.",
    );
    if title_error.is_some() || description_error.is_some() {
        let form = form_view(&input, title_error, description_error);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    let id = state
        .db
        .create_request(user.id, title, &description)
        .await?;
    Ok([("hx-redirect", format!("/requests/{id}"))].into_response())
}

/// Browsers send line breaks as two characters.
fn lines(text: &str) -> String {
    text.trim().replace("\r\n", "\n")
}

/// The request, if the user can see it. If not, it is as if it didn't exist.
async fn find(state: &AppState, user: &User, id: i32) -> Result<WorkRequest, WebError> {
    let request = state.db.get_request(id).await?;
    let visible = user.role >= Role::Editor || request.created_by == user.id;
    if visible {
        Ok(request)
    } else {
        Err(WebError::NotFound)
    }
}

/// Who can handle requests.
async fn handlers(state: &AppState) -> Result<Vec<User>, WebError> {
    let mut users = state.db.list_users().await?;
    users.retain(|u| u.active && u.role >= Role::Editor);
    Ok(users)
}

async fn details(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Path(id): Path<i32>,
) -> Result<Html, WebError> {
    let request = find(&state, &user, id).await?;
    let title = format!("#{id} {}", request.title);
    let details = details_view(&state, &user, request, None).await?;
    if fragment {
        return Ok(details);
    }
    Ok(state.site(&user).page(
        &title,
        "/requests",
        html! {
            (details)
            (Card::new(comment_view(id, "", None)))
        },
    ))
}

async fn details_view(
    state: &AppState,
    user: &User,
    r: WorkRequest,
    warning: Option<&str>,
) -> Result<Html, WebError> {
    let entries = state.db.request_entries(r.id).await?;
    let handling = if user.role >= Role::Editor {
        Some(handle_view(&r, &handlers(state).await?))
    } else {
        None
    };
    let url = format!("/requests/{}", r.id);
    Ok(html! {
        div id="request" hx-get=(url) hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            @if let Some(warning) = warning { (Alert::new(warning, Tone::Warning)) }
            (Card::new(html! {
                div.row {
                    (badge(r.status))
                    span.muted { (r.requester) " · " (LocalTime::new(&r.created_at)) }
                    span.muted { "Assigned to " (r.assignee.as_deref().unwrap_or("nobody")) }
                }
                p.text { (r.description) }
            }))
            @if let Some(form) = handling { (Card::new(form).title("Handle")) }
            @if !entries.is_empty() { (Card::new(history_view(&entries)).title("History")) }
        }
    })
}

fn history_view(entries: &[Entry]) -> Html {
    html! {
        ol.history {
            @for e in entries {
                li {
                    div.muted { (e.author) " · " (LocalTime::new(&e.created_at)) }
                    @if e.comment { div.text { (e.text) } } @else { div.muted { (e.text) } }
                }
            }
        }
    }
}

fn handle_view(r: &WorkRequest, handlers: &[User]) -> Html {
    let mut status = Select::new("status", "Status").value(r.status.name());
    for s in Status::ALL {
        status = status.option(s.name(), s.label());
    }
    let current = r.assigned_to.map(|id| id.to_string()).unwrap_or_default();
    let mut assigned = Select::new("assigned_to", "Assigned to")
        .value(current)
        .option("", "Nobody");
    // Whoever has it may no longer be able to handle others.
    if let (Some(id), Some(name)) = (r.assigned_to, &r.assignee)
        && handlers.iter().all(|u| u.id != id)
    {
        assigned = assigned.option(id.to_string(), name);
    }
    for u in handlers {
        assigned = assigned.option(u.id.to_string(), &u.name);
    }
    let hx = Hx::put(format!("/requests/{}", r.id))
        .target("#request")
        .swap("outerHTML");
    HxForm::new(
        hx,
        html! {
            input type="hidden" name="version" value=(r.version);
            (status)
            (assigned)
        },
    )
    .without_cancel()
    .to_html()
}

#[derive(Deserialize)]
struct Handling {
    #[serde(default)]
    status: String,
    /// Number of the user, or nothing.
    #[serde(default)]
    assigned_to: String,
    #[serde(default)]
    version: i32,
}

async fn handle(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
    Form(input): Form<Handling>,
) -> Result<Response, WebError> {
    let before = find(&state, &user, id).await?;
    let failed = async |request, warning| {
        let view = details_view(&state, &user, request, Some(warning)).await?;
        Ok((StatusCode::UNPROCESSABLE_ENTITY, view).into_response())
    };
    const CHANGED_MEANWHILE: &str =
        "Someone else changed this request. This is how it is now: nothing of yours was saved.";
    if input.version != before.version {
        return failed(before, CHANGED_MEANWHILE).await;
    }
    let assignee = if input.assigned_to
        == before
            .assigned_to
            .map(|id| id.to_string())
            .unwrap_or_default()
    {
        before.assigned_to.zip(before.assignee.clone())
    } else if input.assigned_to.is_empty() {
        None
    } else {
        let handler = handlers(&state)
            .await?
            .into_iter()
            .find(|u| u.id.to_string() == input.assigned_to);
        let Some(handler) = handler else {
            return failed(before, "That person can't handle requests.").await;
        };
        Some((handler.id, handler.name))
    };
    let Some(status) = Status::from_name(&input.status) else {
        return failed(before, "Choose a status.").await;
    };

    let (assigned_to, assignee) = assignee.unzip();
    let mut changes = Vec::new();
    if status != before.status {
        changes.push(format!(
            "Status: {} → {}",
            before.status.label(),
            status.label()
        ));
    }
    if assigned_to != before.assigned_to {
        changes.push(format!(
            "Assigned to: {}",
            assignee.as_deref().unwrap_or("nobody")
        ));
    }
    if changes.is_empty() {
        return Ok(details_view(&state, &user, before, None)
            .await?
            .into_response());
    }
    let after = WorkRequest {
        status,
        assigned_to,
        ..before
    };
    if !state
        .db
        .handle_request(&after, user.id, &changes.join(". "))
        .await?
    {
        return failed(find(&state, &user, id).await?, CHANGED_MEANWHILE).await;
    }
    let request = find(&state, &user, id).await?;
    let view = details_view(&state, &user, request, None).await?;
    Ok((
        Actions::new().toast(Tone::Success, "The request was updated."),
        view,
    )
        .into_response())
}

#[derive(Deserialize)]
struct Comment {
    #[serde(default)]
    comment: String,
}

fn comment_view(id: i32, text: &str, error: Option<&str>) -> Html {
    let field = TextArea::new("comment", "Add a comment")
        .value(text)
        .error(error);
    own_form(
        &format!("/requests/{id}/comments"),
        "Comment",
        field.to_html(),
    )
}

async fn comment(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
    Form(input): Form<Comment>,
) -> Result<Response, WebError> {
    find(&state, &user, id).await?;
    let text = lines(&input.comment);
    if let Some(error) = length_error(&text, 2000, "Write something, up to 2000 characters.") {
        let form = comment_view(id, &input.comment, Some(error));
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    state.db.comment_request(id, user.id, &text).await?;
    Ok((Actions::new().event(CHANGED), comment_view(id, "", None)).into_response())
}

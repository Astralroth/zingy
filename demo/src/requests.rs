//! Requests: everyone makes and follows theirs, and editors handle them all.

mod board;
mod calendar;
mod export;
mod files;
mod notices;
pub mod reminders;
mod summary;

use crate::{
    AppState,
    account::{only, own_form},
    data::{
        Category, Entry, NewRequest, Page, Priority, RequestFilter, RequestOrder, Role, Status,
        User, WorkRequest,
    },
};
use axum::{
    Extension, Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use chrono::{Datelike, Days, NaiveDate};
use serde::{Deserialize, Serialize};
use zingy::prelude::*;

/// Event that makes the details reload.
const CHANGED: &str = "request-changed";
/// Characters of the details and of each comment.
const MAX_TEXT: usize = 2000;
/// Event that makes the list reload.
const LIST_CHANGED: &str = "requests-changed";

pub fn routes() -> Router<AppState> {
    let handling = Router::new()
        .route("/requests/{id}", put(handle))
        .route("/requests/{id}/status/{status}", put(board::change_status))
        .route("/summary", get(summary::summary));
    Router::new()
        .route("/requests", get(list).post(create))
        .route("/requests/new", get(new))
        .route("/requests/board", get(board::board))
        .route("/requests/calendar", get(calendar::calendar))
        .route("/requests/export", get(export::export))
        .route("/requests/{id}", get(details).delete(delete))
        .route("/requests/{id}/edit", get(edit).put(update))
        .route("/requests/{id}/comments", post(comment))
        .merge(files::routes())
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

fn priority_badge(priority: Priority) -> Badge {
    let tone = match priority {
        Priority::Low | Priority::Normal => Tone::Neutral,
        Priority::High => Tone::Warning,
        Priority::Urgent => Tone::Danger,
    };
    Badge::new(priority.label(), tone)
}

/// When it is needed, and whether that day has passed.
fn due_view(r: &WorkRequest) -> Html {
    html! {
        @if let Some(due) = r.due {
            (LocalTime::new(due.to_string()))
            @if r.is_overdue(today()) { " " (Badge::new("Overdue", Tone::Danger)) }
        } @else { "—" }
    }
}

/// In the time zone of the server.
fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

#[derive(Clone, Default, Deserialize, Serialize)]
struct Filter {
    #[serde(default)]
    q: String,
    /// Name of a status or of another of the views in the list. Empty for all.
    #[serde(default)]
    view: String,
    #[serde(default)]
    priority: String,
    /// Number of the category, or nothing.
    #[serde(default)]
    category: String,
    /// See [`RequestOrder::from_name`]. Empty for what is most urgent first.
    #[serde(default)]
    sort: String,
    #[serde(default)]
    page: usize,
}

impl Filter {
    fn url(&self) -> String {
        format!("/requests?{}", self.query())
    }

    fn query(&self) -> String {
        serde_urlencoded::to_string(self).expect("text and numbers always encode")
    }

    /// What to look for: people who don't handle requests only see their own.
    fn wanted(&self, user: &User) -> RequestFilter {
        let sees_all = user.role >= Role::Editor;
        let view = self.view.as_str();
        RequestFilter {
            text: self.q.trim().into(),
            status: Status::from_name(view),
            priority: Priority::from_name(&self.priority),
            category_id: self.category.parse().ok(),
            created_by: (!sees_all).then_some(user.id),
            assigned_to: (sees_all && view == "mine").then_some(user.id),
            pending: view == "pending" || view == "mine",
            unassigned: view == "unassigned",
            due_between: (view == "soon").then(|| (today(), today() + Days::new(7))),
            overdue_on: (view == "overdue").then(today),
            order: RequestOrder::from_name(&self.sort),
        }
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(filter): Query<Filter>,
) -> Result<Html, WebError> {
    let sees_all = user.role >= Role::Editor;
    let page = state
        .db
        .list_requests(&filter.wanted(&user), filter.page)
        .await?;
    let categories = state.db.list_categories().await?;
    let list = list_view(&filter, &page, &categories, sees_all);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Requests", "/requests", html! {
        div."row toolbar" {
            (filter_view(&filter, &categories))
            a.button.neutral href="/requests/board" { "Board" }
            a.button.neutral href="/requests/calendar" { "Calendar" }
            (Button::new("New request").id("new-request").tone(Tone::Primary).hx(Hx::get("/requests/new").target("#modal")))
            (Shortcuts::new()
                .click("n", "New request", "#new-request")
                .focus("/", "Search requests", "#filters [name=q]")
                .link("b", "Board", "/requests/board")
                .link("c", "Calendar", "/requests/calendar"))
        }
        (list)
    }))
}

/// Updates the list as it changes.
fn filter_view(filter: &Filter, categories: &[Category]) -> Html {
    html! {
        form."row filters" id="filters" action="/requests" hx-get="/requests" hx-target="#list" hx-swap="outerHTML"
            hx-trigger="input delay:300ms, submit" hx-sync="this:replace" hx-push-url="true" hx-include="#list [type=hidden]"
        {
            input.search type="search" name="q" value=(filter.q) autocomplete="off"
                placeholder="Search requests" aria-label="Search requests";
            select name="priority" aria-label="Priority" {
                option value="" { "Any priority" }
                @for p in Priority::ALL.into_iter().rev() {
                    option value=(p.name()) selected[filter.priority == p.name()] { (p.label()) }
                }
            }
            @if !categories.is_empty() {
                select name="category" aria-label="Category" {
                    option value="" { "Any category" }
                    @for c in categories {
                        option value=(c.id) selected[filter.category == c.id.to_string()] { (c.name) }
                    }
                }
            }
        }
    }
}

fn list_view(
    filter: &Filter,
    page: &Page<WorkRequest>,
    categories: &[Category],
    sees_all: bool,
) -> Html {
    let search = filter.q.trim();
    let priority = Priority::from_name(&filter.priority);
    let category = categories
        .iter()
        .find(|c| c.id.to_string() == filter.category);
    let active = ActiveFilters::new("#filters")
        .filter(
            "q",
            if search.is_empty() {
                String::new()
            } else {
                format!("“{search}”")
            },
        )
        .filter("priority", priority.map_or("", |p| p.label()))
        .filter("category", category.map_or("", |c| &c.name));
    let mut views = vec![("All", ""), ("Pending", "pending")];
    views.extend(Status::ALL.map(|s| (s.label(), s.name())));
    views.extend([("Overdue", "overdue"), ("Next 7 days", "soon")]);
    if sees_all {
        views.push(("Unassigned", "unassigned"));
        views.push(("Assigned to me", "mine"));
    }
    let view_url = |view: &str| {
        Filter {
            view: view.into(),
            page: 1,
            ..filter.clone()
        }
        .url()
    };
    let page_url = |page| {
        Filter {
            page,
            ..filter.clone()
        }
        .url()
    };
    let mut table = Table::new([
        "Request",
        "Status",
        "Priority",
        "Needed by",
        "Requested by",
        "Assigned to",
    ])
    .empty_text("There are no requests here.")
    .column_choice("requests", "Columns")
    .sortable(
        [
            "number",
            "status",
            "priority",
            "due",
            "requester",
            "assignee",
        ],
        &filter.sort,
        "#list",
        |sort| {
            Filter {
                sort: sort.into(),
                page: 1,
                ..filter.clone()
            }
            .url()
        },
    );
    for r in &page.rows {
        table = table.row([
            html! {
                a id={ "request-" (r.id) } href={ "/requests/" (r.id) } { "#" (r.id) " " (r.title) }
                @if let Some(category) = &r.category { div.muted { (category) } }
            },
            badge(r.status).to_html(),
            priority_badge(r.priority).to_html(),
            due_view(r),
            html! { (r.requester) },
            html! { (r.assignee.as_deref().unwrap_or("—")) },
        ]);
    }
    html! {
        div id="list" hx-get=(filter.url()) hx-trigger={ (LIST_CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            // The search sends them too. They are here because they change with the list.
            input type="hidden" name="view" value=(filter.view);
            input type="hidden" name="sort" value=(filter.sort);
            nav.views aria-label="Filter" {
                @for (text, view) in views {
                    @let url = view_url(view);
                    a id={ "view-" (view) } href=(url) hx-get=(url) hx-target="#list" hx-swap="outerHTML"
                        hx-push-url="true" aria-current=[(filter.view == view).then_some("true")] { (text) }
                }
            }
            (active)
            (table)
            (Pagination::new(page.current, page.total, "#list", page_url))
            @if !page.rows.is_empty() {
                p { a href={ "/requests/export?" (filter.query()) } { "Export to Excel" } }
            }
        }
    }
}

#[derive(Default, Deserialize)]
struct Input {
    /// The one being edited, to notice if someone else changes it meanwhile.
    #[serde(default)]
    version: i32,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    due: String,
}

#[derive(Default, PartialEq)]
struct Errors {
    /// The title and the details that someone else saved meanwhile.
    theirs: Option<Box<(String, String)>>,
    title: Option<&'static str>,
    description: Option<&'static str>,
    priority: Option<&'static str>,
    category: Option<&'static str>,
    due: Option<&'static str>,
}

/// Fails if the text is empty or longer than `max` characters.
fn length_error(text: &str, max: usize, error: &'static str) -> Option<&'static str> {
    (!(1..=max).contains(&text.chars().count())).then_some(error)
}

/// Reads an optional date. Fails if it is not valid or makes no sense.
fn parse_due(text: &str) -> Result<Option<NaiveDate>, &'static str> {
    if text.is_empty() {
        return Ok(None);
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok();
    let date = date.filter(|date| (2000..2100).contains(&date.year()));
    date.map(Some).ok_or("Enter a valid date.")
}

/// Something with a number and a name.
type Named = (i32, String);

async fn categories(state: &AppState) -> Result<Vec<Named>, WebError> {
    let categories = state.db.list_categories().await?.into_iter();
    Ok(categories
        .filter(|c| c.active)
        .map(|c| (c.id, c.name))
        .collect())
}

/// Who can handle requests.
async fn handlers(state: &AppState) -> Result<Vec<Named>, WebError> {
    let users = state.db.list_users().await?.into_iter();
    Ok(users
        .filter(|u| u.active && u.role >= Role::Editor)
        .map(|u| (u.id, u.name))
        .collect())
}

/// List with what can be chosen, or nothing. It keeps the current value even if
/// it is no longer offered.
fn select(
    name: &str,
    label: &str,
    none: &str,
    current: Option<Named>,
    options: &[Named],
) -> Select {
    let value = current
        .as_ref()
        .map(|(id, _)| id.to_string())
        .unwrap_or_default();
    let mut select = Select::new(name, label).value(value).option("", none);
    if let Some((id, name)) = current.filter(|current| !options.contains(current)) {
        select = select.option(id.to_string(), name);
    }
    for (id, name) in options {
        select = select.option(id.to_string(), name);
    }
    select
}

/// Reads what was chosen in [`select`]. Returns `None` if it wasn't offered.
fn chosen(input: &str, current: Option<Named>, options: Vec<Named>) -> Option<Option<Named>> {
    if input.is_empty() {
        return Some(None);
    }
    current
        .into_iter()
        .chain(options)
        .find(|(id, _)| id.to_string() == input)
        .map(Some)
}

fn priority_select(value: &str) -> Select {
    let select = Select::new("priority", "Priority").value(value);
    Priority::ALL
        .into_iter()
        .fold(select, |select, p| select.option(p.name(), p.label()))
}

fn form_view(
    existing: Option<&WorkRequest>,
    input: &Input,
    offered: &[Named],
    errors: &Errors,
) -> Html {
    let (title, hx, save) = match existing {
        Some(r) => (
            "Edit request",
            Hx::put(format!("/requests/{}/edit", r.id)),
            "Save",
        ),
        None => ("New request", Hx::post("/requests"), "Send"),
    };
    let current = existing.and_then(WorkRequest::categorized);
    let category = chosen(&input.category, current, offered.to_vec()).flatten();
    let fields = html! {
        @if let Some((title, details)) = errors.theirs.as_deref() {
            (Alert::new(format!("Someone else changed this request. It is now called “{title}”.\nSave again to replace it with yours."), Tone::Warning))
            @let mine = lines(&input.description);
            @if *details != mine {
                p.muted { "From their details to yours:" }
                (Diff::new(details, mine))
            }
        }
        input type="hidden" name="version" value=(input.version);
        (Field::new("title", "What do you need?").value(&input.title).required().max_length(120).error(errors.title))
        (TextArea::new("description", "Details").value(&input.description).max_length(MAX_TEXT).error(errors.description))
        (priority_select(&input.priority).error(errors.priority))
        @if !offered.is_empty() || category.is_some() || errors.category.is_some() {
            (select("category", "Category", "None", category, offered).error(errors.category))
        }
        (Field::new("due", "Needed by (optional)").kind("date").value(&input.due).error(errors.due))
    };
    let form = HxForm::new(hx.target("#modal"), fields).save_text(save);
    Modal::new(title, form.to_html()).to_html()
}

impl Input {
    /// What was asked for and its category, or what is wrong with it.
    fn check(
        &self,
        existing: Option<&WorkRequest>,
        offered: &[Named],
    ) -> Result<(NewRequest, Option<Named>), Errors> {
        let (title, description) = (self.title.trim(), lines(&self.description));
        let priority = Priority::from_name(&self.priority);
        let current = existing.and_then(WorkRequest::categorized);
        let category = chosen(&self.category, current, offered.to_vec());
        let before = existing.and_then(|r| r.due);
        let due = parse_due(&self.due).and_then(|due| match due {
            Some(date) if date < today() && due != before => Err("Choose today or a later day."),
            due => Ok(due),
        });
        let errors = Errors {
            theirs: None,
            title: length_error(title, 120, "Write something, up to 120 characters."),
            description: length_error(
                &description,
                MAX_TEXT,
                "Write something, up to 2000 characters.",
            ),
            priority: priority.is_none().then_some("Choose a priority."),
            category: category.is_none().then_some("Choose another category."),
            due: due.err(),
        };
        match (priority, category, due) {
            (Some(priority), Some(category), Ok(due)) if errors == Errors::default() => {
                let category_id = category.as_ref().map(|(id, _)| *id);
                let title = title.into();
                Ok((
                    NewRequest {
                        title,
                        description,
                        priority,
                        category_id,
                        due,
                    },
                    category,
                ))
            }
            _ => Err(errors),
        }
    }
}

async fn new(State(state): State<AppState>) -> Result<Html, WebError> {
    let input = Input {
        priority: Priority::Normal.name().into(),
        ..Input::default()
    };
    Ok(form_view(
        None,
        &input,
        &categories(&state).await?,
        &Errors::default(),
    ))
}

async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Form(input): Form<Input>,
) -> Result<Response, WebError> {
    let offered = categories(&state).await?;
    let request = match input.check(None, &offered) {
        Ok((request, _)) => request,
        Err(errors) => {
            let form = form_view(None, &input, &offered, &errors);
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
        }
    };
    let id = state.db.create_request(user.id, &request).await?;
    notices::created(&state, &user, id).await;
    Ok(changed_and_go_to(&format!("/requests/{id}")))
}

/// Makes the browser open a page.
fn go_to(url: &str) -> Response {
    [("hx-redirect", url)].into_response()
}

/// The same, after a change that the pages of other people should show.
fn changed_and_go_to(url: &str) -> Response {
    let changed = Actions::new().announce(CHANGED).announce(LIST_CHANGED);
    (changed, go_to(url)).into_response()
}

/// Whoever made it can correct it until someone starts handling it.
fn can_edit(user: &User, r: &WorkRequest) -> bool {
    user.role >= Role::Editor || is_untouched(user, r)
}

fn can_delete(user: &User, r: &WorkRequest) -> bool {
    user.role >= Role::Admin || is_untouched(user, r)
}

fn is_untouched(user: &User, r: &WorkRequest) -> bool {
    r.created_by == user.id && r.status == Status::Open
}

async fn edit(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
) -> Result<Html, WebError> {
    let r = find(&state, &user, id).await?;
    if !can_edit(&user, &r) {
        return Err(WebError::Forbidden);
    }
    let input = Input {
        version: r.version,
        title: r.title.clone(),
        description: r.description.clone(),
        priority: r.priority.name().into(),
        category: r.category_id.map(|id| id.to_string()).unwrap_or_default(),
        due: r.due.map(|due| due.to_string()).unwrap_or_default(),
    };
    Ok(form_view(
        Some(&r),
        &input,
        &categories(&state).await?,
        &Errors::default(),
    ))
}

async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    let before = find(&state, &user, id).await?;
    if !can_edit(&user, &before) {
        return Err(WebError::Forbidden);
    }
    let offered = categories(&state).await?;
    let failed = |before: &WorkRequest, input: &Input, errors| {
        let form = form_view(Some(before), input, &offered, &errors);
        Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response())
    };
    let (new, category) = match input.check(Some(&before), &offered) {
        Ok(checked) => checked,
        Err(errors) => return failed(&before, &input, errors),
    };
    let after = WorkRequest {
        version: input.version,
        title: new.title,
        description: new.description,
        priority: new.priority,
        category_id: new.category_id,
        category: category.map(|(_, name)| name),
        due: new.due,
        ..before.clone()
    };
    let changes = changes(&before, &after);
    if !changes.is_empty() && !state.db.save_request(&after, user.id, &changes).await? {
        let current = find(&state, &user, id).await?;
        input.version = current.version;
        let theirs = Box::new((current.title.clone(), current.description.clone()));
        return failed(
            &current,
            &input,
            Errors {
                theirs: Some(theirs),
                ..Errors::default()
            },
        );
    }
    if !changes.is_empty() {
        notices::updated(&state, &user, id, "Updated", &changes).await;
    }
    Ok(changed_and_go_to(&format!("/requests/{id}")))
}

async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(id): Path<i32>,
) -> Result<Response, WebError> {
    let request = find(&state, &user, id).await?;
    if !can_delete(&user, &request) {
        return Err(WebError::Forbidden);
    }
    // Someone may start handling it at this very moment.
    if !state.db.delete_request(id, user.role < Role::Admin).await? {
        let request = find(&state, &user, id).await?;
        let warning = Some("It wasn't deleted: someone is already handling it.");
        let view = details_view(&state, &user, request, warning).await?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, view).into_response());
    }
    let text = format!("Deleted the request #{id}, {}", request.title);
    state.record(&user, &text).await;
    Ok(changed_and_go_to("/requests"))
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
            (Breadcrumbs::new(format!("#{id}")).link("Requests", "/requests"))
            (details)
            (Card::new(comment_view(id, "", None)))
            (Card::new(files::form_view(id, None)))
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
    let files = state.db.list_attachments(r.id).await?;
    let handling = if user.role >= Role::Editor {
        Some(handle_view(state, &r).await?)
    } else {
        None
    };
    let url = format!("/requests/{}", r.id);
    let step = match r.status {
        Status::Open => Some(0),
        Status::InProgress => Some(1),
        Status::Done => Some(3),
        Status::Rejected => None,
    };
    let assignee = r.assignee.as_deref().unwrap_or("Nobody");
    let mut facts = DescriptionList::new()
        .item("Requested by", html! { (r.requester) })
        .item("Requested on", LocalTime::new(&r.created_at).to_html())
        .item("Assigned to", html! { (assignee) });
    if r.due.is_some() {
        facts = facts.item("Needed by", due_view(&r));
    }
    Ok(html! {
        div id="request" hx-get=(url) hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            @if let Some(warning) = warning { (Alert::new(warning, Tone::Warning)) }
            (Card::new(html! {
                div.row {
                    (badge(r.status))
                    (priority_badge(r.priority))
                    @if let Some(category) = &r.category { (Badge::new(category, Tone::Neutral)) }
                }
                @if let Some(step) = step { (Steps::new([Status::Open, Status::InProgress, Status::Done].map(Status::label), step)) }
                (facts)
                p.text { (LinkedText::new(&r.description)) }
                @if can_edit(user, &r) || can_delete(user, &r) {
                    div.actions {
                        @if can_delete(user, &r) {
                            (Button::new("Delete").tone(Tone::Danger).hx(
                                Hx::delete(&url).target("#request").swap("outerHTML")
                                    .confirm("Delete this request with its history and files? It can't be undone.")))
                        }
                        @if can_edit(user, &r) {
                            (Button::new("Edit").hx(Hx::get(format!("{url}/edit")).target("#modal")))
                        }
                    }
                }
            }))
            @if !files.is_empty() { (Card::new(files::list_view(r.id, user, &files)).title("Files")) }
            @if let Some(form) = handling { (Card::new(form).title("Handle")) }
            @if !entries.is_empty() { (Card::new(history_view(user, &entries)).title("History")) }
        }
    })
}

fn history_view(user: &User, entries: &[Entry]) -> Html {
    let entry = |all: Conversation, e: &Entry| {
        let text = if e.comment { &e.text } else { "" };
        let mut message = Message::new(&e.author, &e.created_at, text).mine(e.user_id == user.id);
        // Nobody said it: it is what they changed.
        if !e.comment {
            message = message.extra(html! { div.muted { (LinkedText::new(&e.text)) } });
        }
        all.message(message)
    };
    entries.iter().fold(Conversation::new(), entry).to_html()
}

async fn handle_view(state: &AppState, r: &WorkRequest) -> Result<Html, WebError> {
    let (handlers, categories) = (handlers(state).await?, categories(state).await?);
    let mut status = Select::new("status", "Status").value(r.status.name());
    for s in Status::ALL {
        status = status.option(s.name(), s.label());
    }
    let due = r.due.map(|due| due.to_string()).unwrap_or_default();
    let hx = Hx::put(format!("/requests/{}", r.id))
        .target("#request")
        .swap("outerHTML");
    Ok(HxForm::new(
        hx,
        html! {
            input type="hidden" name="version" value=(r.version);
            // The form to edit it, in a modal, has some of the same fields.
            div.columns {
                (status)
                (select("assigned_to", "Assigned to", "Nobody", r.assigned(), &handlers))
                (priority_select(r.priority.name()).id("handle-priority"))
                (Field::new("due", "Needed by").id("handle-due").kind("date").value(due))
                @if !categories.is_empty() || r.category.is_some() {
                    (select("category", "Category", "None", r.categorized(), &categories).id("handle-category"))
                }
            }
        },
    )
    .without_cancel()
    .to_html())
}

#[derive(Deserialize)]
struct Handling {
    #[serde(default)]
    status: String,
    /// Number of the user, or nothing.
    #[serde(default)]
    assigned_to: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    due: String,
    #[serde(default)]
    version: i32,
}

impl Handling {
    /// The request with these changes, or what is wrong with them.
    fn apply(
        &self,
        r: &WorkRequest,
        handlers: Vec<Named>,
        categories: Vec<Named>,
    ) -> Result<WorkRequest, &'static str> {
        let assigned = chosen(&self.assigned_to, r.assigned(), handlers)
            .ok_or("That person can't handle requests.")?;
        let category = chosen(&self.category, r.categorized(), categories)
            .ok_or("That category is no longer offered.")?;
        let (assigned_to, assignee) = assigned.unzip();
        let (category_id, category) = category.unzip();
        Ok(WorkRequest {
            status: Status::from_name(&self.status).ok_or("Choose a status.")?,
            priority: Priority::from_name(&self.priority).ok_or("Choose a priority.")?,
            due: parse_due(&self.due)?,
            assigned_to,
            assignee,
            category_id,
            category,
            ..r.clone()
        })
    }
}

/// What changed, for the history. Empty if nothing did.
fn changes(before: &WorkRequest, after: &WorkRequest) -> String {
    let mut changes = Vec::new();
    if after.title != before.title {
        changes.push(format!("Title: “{}” → “{}”", before.title, after.title));
    }
    if after.description != before.description {
        changes.push("Details edited".into());
    }
    if after.status != before.status {
        changes.push(format!(
            "Status: {} → {}",
            before.status.label(),
            after.status.label()
        ));
    }
    if after.assigned_to != before.assigned_to {
        changes.push(format!(
            "Assigned to: {}",
            after.assignee.as_deref().unwrap_or("nobody")
        ));
    }
    if after.priority != before.priority {
        let (old, new) = (before.priority.label(), after.priority.label());
        changes.push(format!("Priority: {old} → {new}"));
    }
    if after.category_id != before.category_id {
        changes.push(format!(
            "Category: {}",
            after.category.as_deref().unwrap_or("none")
        ));
    }
    if after.due != before.due {
        let due = after.due.map_or("no date".into(), |due| due.to_string());
        changes.push(format!("Needed by: {due}"));
    }
    changes.join(". ")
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
    let after = match input.apply(&before, handlers(&state).await?, categories(&state).await?) {
        Ok(after) => after,
        Err(error) => return failed(before, error).await,
    };
    let changes = changes(&before, &after);
    if changes.is_empty() {
        return Ok(details_view(&state, &user, before, None)
            .await?
            .into_response());
    }
    if !state.db.save_request(&after, user.id, &changes).await? {
        return failed(find(&state, &user, id).await?, CHANGED_MEANWHILE).await;
    }
    notices::updated(&state, &user, id, "Updated", &changes).await;
    let request = find(&state, &user, id).await?;
    let view = details_view(&state, &user, request, None).await?;
    Ok((
        Actions::new()
            .toast(Tone::Success, "The request was updated.")
            .announce(CHANGED)
            .announce(LIST_CHANGED),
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
        .max_length(MAX_TEXT)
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
    if let Some(error) = length_error(&text, MAX_TEXT, "Write something, up to 2000 characters.") {
        let form = comment_view(id, &input.comment, Some(error));
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    state.db.comment_request(id, user.id, &text).await?;
    notices::updated(&state, &user, id, "Comment", &text).await;
    Ok((Actions::new().event(CHANGED), comment_view(id, "", None)).into_response())
}

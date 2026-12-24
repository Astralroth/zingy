//! What the examples ask for. Nothing is saved: this site is the same for everybody.

use crate::{page, snippets};
use axum::{
    Form, Router,
    extract::{Path, Query},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::Deserialize;
use std::{collections::HashMap, time::Duration};
use zingy::prelude::*;

type Sent = HashMap<String, String>;

pub fn routes() -> Router {
    Router::new()
        .route("/stock/lamp", get(snippets::check_stock))
        .route("/tasks", post(snippets::add_task))
        .route(
            "/tasks/{id}",
            put(StatusCode::NO_CONTENT).delete(StatusCode::NO_CONTENT),
        )
        .route("/votes/useful", post(vote_useful))
        .route("/votes/like", post(vote_like))
        .route("/notices", get(notices))
        .route("/items/{id}", get(item))
        .route("/items/{id}/name", put(rename))
        .route("/messages", post(message))
        .route("/customers/options", get(customers))
        .route("/calendar", get(calendar))
        .route("/pages", get(pages))
        .route("/numbers", get(numbers))
        .route("/reports/sales", get(sales))
        .route("/orders", get(orders))
        .route("/orders/{id}", get(order))
        .route("/pictures/{name}", get(picture))
}

/// The address of the page stays: the one of the example has no page of its own.
const STAY: [(&str, &str); 1] = [("hx-push-url", "false")];

/// What nothing else answers: the examples ask for things that only a real application has.
pub async fn other(HtmxRequest(fragment): HtmxRequest) -> Response {
    if !fragment {
        return (StatusCode::NOT_FOUND, page::missing()).into_response();
    }
    let text = "It works, but this is only an example: nothing was saved.";
    let toast = Actions::new().toast(Tone::Primary, text);
    (toast, STAY, [("hx-reswap", "none")], "").into_response()
}

fn wrong(html: Html) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, html).into_response()
}

fn text(sent: &Sent, name: &str) -> String {
    sent.get(name).map_or("", |text| text.trim()).to_string()
}

async fn vote_useful(Form(sent): Form<Sent>) -> Html {
    let own = Vote::read(&text(&sent, "vote"));
    let count = |vote| u64::from(own == Some(vote));
    let (yes, no) = (12 + count(Vote::Yes), 3 + count(Vote::No));
    VoteButtons::new("useful", "Was this useful?", "/votes/useful", yes, no)
        .chosen(own)
        .to_html()
}

async fn vote_like(Form(sent): Form<Sent>) -> Html {
    let own = Vote::read(&text(&sent, "vote")).filter(|vote| *vote == Vote::Yes);
    VoteButtons::like(
        "like-7",
        "Like",
        "/votes/like",
        41 + u64::from(own.is_some()),
    )
    .chosen(own)
    .to_html()
}

async fn notices() -> Html {
    NotificationBell::new("notices", "/notices", 2).answer([
        Notice::new("Ana assigned you a request", "2026-12-22T15:04:05Z").unread(true),
        Notice::new("Order 7 has arrived", "2026-12-22T12:30:00Z").unread(true),
        Notice::new("Your password was changed", "2026-12-20T09:30:00Z"),
    ])
}

async fn item(Query(sent): Query<Sent>) -> Html {
    let details = DescriptionList::new()
        .item("Name", html! { "Desk lamp" })
        .item("Stock", html! { "108" });
    let modal = Modal::new("Desk lamp", details.to_html());
    match sent.contains_key("side") {
        true => modal.side().to_html(),
        false => modal.to_html(),
    }
}

async fn rename(Path(id): Path<u32>, Form(sent): Form<Sent>) -> Response {
    let name = text(&sent, "name");
    let (key, url) = (format!("item-{id}"), format!("/items/{id}/name"));
    let edit = |value: &str| InlineEdit::new(&key, &url, "name", "Change the name").value(value);
    if name.is_empty() {
        let form = edit("Desk lamp").rejected(name, "Enter a name.");
        return wrong(form.to_html());
    }
    edit(&name).to_html().into_response()
}

async fn message(Form(sent): Form<Sent>) -> Response {
    let (name, message) = (text(&sent, "name"), text(&sent, "text"));
    let form = |name: &str, message: &str, error: Option<&str>| {
        let fields = html! {
            (Field::new("name", "Name").value(name).required())
            (TextArea::new("text", "Message").value(message).max_length(200).error(error))
        };
        let hx = Hx::post("/messages").target("this").swap("outerHTML");
        HxForm::new(hx, fields)
            .save_text("Send")
            .without_cancel()
            .to_html()
    };
    if message.is_empty() {
        return wrong(form(&name, "", Some("Write something first.")));
    }
    let toast = Actions::new().toast(Tone::Success, format!("Thank you, {name}."));
    (toast, form("", "", None)).into_response()
}

async fn customers(Query(sent): Query<Sent>) -> Html {
    let q = text(&sent, "q").to_lowercase();
    let names = [
        "Ana Rojas",
        "Eva Díaz",
        "Inés Mora",
        "Luis Soto",
        "Nora Gil",
        "Pedro Vera",
        "Zoé Paz",
    ];
    // Ana is number 7 in the examples.
    let found = [7, 1, 2, 3, 4, 5, 6].into_iter().zip(names);
    found
        .filter(|(_, name)| name.to_lowercase().contains(&q))
        .fold(Options::new(), |all, (id, name)| all.option(id, name))
        .to_html()
}

async fn calendar(Query(sent): Query<Sent>) -> Result<Response, WebError> {
    let month = text(&sent, "month");
    let (year, month) = month.split_once('-').ok_or(WebError::NotFound)?;
    let (Ok(year), Ok(month)) = (year.parse::<i32>(), month.parse::<u32>()) else {
        return Err(WebError::NotFound);
    };
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return Err(WebError::NotFound);
    }
    let calendar = Calendar::new(year, month).links("#calendar", |year, month| {
        format!("/calendar?month={year}-{month:02}")
    });
    // With what holds it, because it is replaced too.
    let html = html! { div id="calendar" { (calendar) } };
    Ok((STAY, html).into_response())
}

#[derive(Deserialize)]
struct Page {
    page: usize,
}

async fn pages(Query(Page { page }): Query<Page>) -> Response {
    let pages = Pagination::new(page.clamp(1, 12), 12, "#pages", |page| {
        format!("/pages?page={page}")
    });
    (STAY, html! { div id="pages" { (pages) } }).into_response()
}

#[derive(Deserialize)]
struct From {
    from: u32,
}

async fn numbers(Query(From { from }): Query<From>) -> Html {
    let from = from.min(9);
    html! {
        @for n in from + 1..=from + 3 { p { "Item " (n) } }
        @if from < 9 { (LoadMore::new(format!("/numbers?from={}", from + 3))) }
    }
}

async fn sales() -> Html {
    tokio::time::sleep(Duration::from_secs(1)).await;
    html! { p { "$ 48,200. This arrived a second after the rest." } }
}

fn order_view() -> SplitView {
    SplitView::new("orders", "Orders", "/orders")
        .item("/orders/7", html! { "Order 7" })
        .item("/orders/8", html! { "Order 8" })
}

fn order_page(fragment: bool, view: SplitView) -> Html {
    match fragment {
        true => view.detail(),
        false => page::site().page("Orders", "", Card::new(view.to_html()).to_html()),
    }
}

async fn orders(HtmxRequest(fragment): HtmxRequest) -> Html {
    order_page(fragment, order_view())
}

async fn order(HtmxRequest(fragment): HtmxRequest, Path(id): Path<u32>) -> Response {
    let text = match id {
        7 => "Two laptops, for Friday.",
        8 => "An office chair.",
        _ => return other(HtmxRequest(fragment)).await,
    };
    let title = format!("Order {id}");
    let view = order_view().chosen(format!("/orders/{id}"), title, html! { p { (text) } });
    order_page(fragment, view).into_response()
}

async fn picture(Path(name): Path<String>) -> Result<(HeaderMap, &'static str), WebError> {
    let svg = match name.as_str() {
        "lamp.svg" => include_str!("../assets/lamp.svg"),
        "chair.svg" => include_str!("../assets/chair.svg"),
        "desk.svg" => include_str!("../assets/desk.svg"),
        _ => return Err(WebError::NotFound),
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        "image/svg+xml".parse().expect("it is valid"),
    );
    Ok((headers, svg))
}

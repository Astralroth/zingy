//! A list that can be saved as an Excel file. It needs no database:
//!
//! ```sh
//! cargo run -p examples --bin excel
//! ```

use axum::{Router, response::Response, routing::get};
use zingy::{Cell, Excel, prelude::*};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    println!("Open http://localhost:3000");
    zingy::serve(routes(), "127.0.0.1:3000").await
}

fn routes() -> Router {
    Router::new()
        .route("/", get(page))
        .route("/orders.xlsx", get(export))
}

struct Order {
    id: i64,
    customer: &'static str,
    notes: &'static str,
    /// In cents.
    total: i64,
    /// The day, such as `2026-12-22`. With chrono, it would be a `NaiveDate`.
    sent: Option<&'static str>,
}

/// Yours come from the database.
fn orders() -> Vec<Order> {
    vec![
        Order {
            id: 1,
            customer: "Ana Rojas",
            notes: "Leave it at the door.\nThe bell doesn't work.",
            total: 123_450,
            sent: Some("2026-12-22"),
        },
        Order {
            id: 2,
            customer: "Ñandú & Sons",
            notes: "=1+1",
            total: 9_900,
            sent: None,
        },
    ]
}

async fn page() -> Html {
    let mut table = Table::new(["Order", "Customer"]);
    for order in orders() {
        table = table.row([html! { (order.id) }, html! { (order.customer) }]);
    }
    let content = html! {
        (table)
        p { a href="/orders.xlsx" { "Export to Excel" } }
    };
    Site::new("Orders").page("Orders", "/", content)
}

async fn export() -> Result<Response, WebError> {
    let rows = orders().into_iter().map(|order| {
        [
            Cell::integer(order.id),
            Cell::text(order.customer),
            Cell::long_text(order.notes),
            Cell::money(order.total, 2),
            order.sent.map(Cell::date).unwrap_or_default(),
        ]
    });
    Excel::new("orders")
        .sheet("Orders")
        .column("Number", 9)
        .column("Customer", 25)
        .column("Notes", 50)
        .column("Total (USD)", 14)
        .column("Sent", 12)
        .rows(rows)
        .download()
        .await
}

#[tokio::test]
async fn downloads_it() {
    let app = zingy::testing::TestApp::new(routes());
    app.get("/").await.assert_html("href=\"/orders.xlsx\"");
    let file = app.get("/orders.xlsx").await;
    let name = "attachment; filename=\"orders.xlsx\"";
    file.assert_status(200)
        .assert_header("content-disposition", name);
    assert!(file.bytes().starts_with(b"PK"));
}

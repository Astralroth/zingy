//! What is the same in every database.

use super::{CustomerColumn, CustomerOrder, RequestColumn, RequestOrder};
use std::time::Duration;

/// How long a query can take.
pub const QUERY_TIME: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });

/// The same for the ones that send or receive a file.
pub const FILE_TIME: Duration = Duration::from_secs(120);

/// Always up to the number: without it, two pages could repeat someone.
pub fn customer_order(order: CustomerOrder) -> &'static str {
    match (order.by, order.reverse) {
        (CustomerColumn::Name, false) => "name, id",
        (CustomerColumn::Name, true) => "name DESC, id DESC",
        (CustomerColumn::Email, false) => "email, name, id",
        (CustomerColumn::Email, true) => "email DESC, name DESC, id DESC",
        (CustomerColumn::Status, false) => "active DESC, name, id",
        (CustomerColumn::Status, true) => "active, name DESC, id DESC",
    }
}

/// What is left to do first, then the most urgent and then the closest date.
const URGENT_FIRST: &str = "
    CASE WHEN r.status IN ('open', 'in_progress') THEN 0 ELSE 1 END, r.priority DESC,
             CASE WHEN r.due IS NULL THEN 1 ELSE 0 END, r.due, r.id DESC";

/// What goes after `ORDER BY`. Always up to the number, so that no page repeats another's.
pub fn request_order(order: Option<RequestOrder>) -> String {
    let Some(RequestOrder { by, reverse }) = order else {
        return URGENT_FIRST.into();
    };
    let way = if reverse { "DESC" } else { "ASC" };
    match by {
        RequestColumn::Number => format!("r.id {way}"),
        RequestColumn::Status => format!(
            "CASE r.status WHEN 'open' THEN 0 WHEN 'in_progress' THEN 1 WHEN 'done' THEN 2
                           ELSE 3 END {way}, r.id DESC"
        ),
        RequestColumn::Priority => format!("r.priority {way}, r.id DESC"),
        RequestColumn::Due => {
            format!("CASE WHEN r.due IS NULL THEN 1 ELSE 0 END, r.due {way}, r.id DESC")
        }
        RequestColumn::Requester => format!("c.name {way}, r.id DESC"),
        RequestColumn::Assignee => {
            format!("CASE WHEN a.name IS NULL THEN 1 ELSE 0 END, a.name {way}, r.id DESC")
        }
    }
}

/// Searches for the text as it is: `%`, `_` and `[` lose their special meaning.
pub fn like_pattern(text: &str) -> String {
    let mut pattern = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '[' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

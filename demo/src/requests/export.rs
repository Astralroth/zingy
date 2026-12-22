//! The list as an Excel file, with the same filters.

use super::{Filter, today};
use crate::{
    AppState,
    data::{User, WorkRequest},
};
use axum::{
    Extension,
    extract::{Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use chrono::{Local, NaiveDateTime, TimeZone};
use rust_xlsxwriter::{Format, FormatAlign, Workbook, XlsxError};
use zingy::WebError;

/// So that one file doesn't use up the memory.
const MAX_ROWS: usize = 20_000;

pub async fn export(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Query(filter): Query<Filter>,
) -> Result<Response, WebError> {
    let requests = state
        .db
        .all_requests(&filter.wanted(&user), MAX_ROWS + 1)
        .await?;
    if requests.len() > MAX_ROWS {
        let text = "There are too many requests for one file. Go back and filter them first.";
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, text).into_response());
    }
    let internal = |error: String| WebError::Internal(format!("can't export: {error}"));
    let file = tokio::task::spawn_blocking(move || workbook(&requests)).await;
    let file = file
        .map_err(|e| internal(e.to_string()))?
        .map_err(|e| internal(e.to_string()))?;
    let name = format!("attachment; filename=\"requests-{}.xlsx\"", today());
    let kind = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (header::CONTENT_DISPOSITION, name),
    ];
    Ok((headers, file).into_response())
}

/// Text is always written as text: what someone typed never becomes a formula.
fn workbook(requests: &[WorkRequest]) -> Result<Vec<u8>, XlsxError> {
    let columns = [
        ("Number", 9),
        ("Request", 40),
        ("Details", 60),
        ("Status", 12),
        ("Priority", 10),
        ("Category", 18),
        ("Needed by", 12),
        ("Overdue", 9),
        ("Requested by", 22),
        ("Assigned to", 22),
        ("Created", 17),
    ];
    let bold = Format::new().set_bold();
    let top = Format::new().set_align(FormatAlign::Top);
    let wrapped = top.clone().set_text_wrap();
    let date = top.clone().set_num_format("yyyy-mm-dd");
    let time = top.clone().set_num_format("yyyy-mm-dd hh:mm");
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet.set_name("Requests")?.set_freeze_panes(1, 0)?;
    for (column, (title, width)) in (0..).zip(columns) {
        sheet.set_column_width(column, width)?;
        sheet.write_string_with_format(0, column, title, &bold)?;
    }
    for (row, r) in (1..).zip(requests) {
        let overdue = if r.is_overdue(today()) { "Yes" } else { "" };
        sheet.write_number_with_format(row, 0, r.id, &top)?;
        for (column, text) in [
            (1, r.title.as_str()),
            (2, &r.description),
            (3, r.status.label()),
            (4, r.priority.label()),
            (5, r.category.as_deref().unwrap_or_default()),
            (7, overdue),
            (8, &r.requester),
            (9, r.assignee.as_deref().unwrap_or_default()),
        ] {
            let format = if column == 1 || column == 2 {
                &wrapped
            } else {
                &top
            };
            sheet.write_string_with_format(row, column, text, format)?;
        }
        if let Some(due) = &r.due {
            sheet.write_datetime_with_format(row, 6, due, &date)?;
        }
        if let Some(created) = local(&r.created_at) {
            sheet.write_datetime_with_format(row, 10, created, &time)?;
        }
    }
    sheet.autofilter(0, 0, requests.len() as u32, columns.len() as u16 - 1)?;
    book.save_to_buffer()
}

/// From UTC to the time zone of the server: Excel has none.
fn local(utc: &str) -> Option<NaiveDateTime> {
    let utc = NaiveDateTime::parse_from_str(utc, "%Y-%m-%dT%H:%M:%SZ").ok()?;
    Some(Local.from_utc_datetime(&utc).naive_local())
}

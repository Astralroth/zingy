//! What is left to do, at a glance. Only for whoever handles requests.

use super::{Filter, LIST_CHANGED, today};
use crate::{
    AppState,
    data::{Priority, RequestFilter, Status, User, WorkRequest},
};
use axum::{Extension, extract::State};
use chrono::{Datelike, Days, Local, Timelike};
use std::collections::BTreeMap;
use zingy::prelude::*;

pub async fn summary(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
) -> Result<Html, WebError> {
    let pending = RequestFilter {
        pending: true,
        ..RequestFilter::default()
    };
    let requests = state.db.all_requests(&pending, i32::MAX as usize).await?;
    let (today, week) = (today(), today() + Days::new(7));
    let count =
        |matches: &dyn Fn(&WorkRequest) -> bool| requests.iter().filter(|r| matches(r)).count();
    let soon = |r: &WorkRequest| r.due.is_some_and(|due| (today..=week).contains(&due));
    let stats = [
        ("Open", "open", count(&|r| r.status == Status::Open)),
        (
            "In progress",
            "in_progress",
            count(&|r| r.status == Status::InProgress),
        ),
        ("Overdue", "overdue", count(&|r| r.is_overdue(today))),
        ("Needed within 7 days", "soon", count(&soon)),
        (
            "Unassigned",
            "unassigned",
            count(&|r| r.assigned_to.is_none()),
        ),
        (
            "Assigned to me",
            "mine",
            count(&|r| r.assigned_to == Some(user.id)),
        ),
    ];
    let stats = stats
        .into_iter()
        .fold(Stats::new(), |all, (text, view, count)| {
            let view = view.into();
            let filter = Filter {
                view,
                ..Filter::default()
            };
            all.link(text, count, filter.url())
        });
    let link = |filter: Filter, text: &str| html! { a href=(filter.url()) { (text) } };
    let pending = || Filter {
        view: "pending".into(),
        ..Filter::default()
    };

    let by_priority = Priority::ALL.into_iter().rev().map(|p| {
        let filter = Filter {
            priority: p.name().into(),
            ..pending()
        };
        (
            link(filter, p.label()),
            requests.iter().filter(|r| r.priority == p).collect(),
        )
    });
    let by_category = group(&requests, |r| r.categorized())
        .into_iter()
        .map(|(key, found)| {
            let name = match key {
                Some((name, id)) => link(
                    Filter {
                        category: id.to_string(),
                        ..pending()
                    },
                    &name,
                ),
                None => html! { "None" },
            };
            (name, found)
        });
    let none = "None";
    let entries = requests.iter().map(|r| {
        let category = r.category.as_deref().unwrap_or(none);
        (category, r.priority.label(), 1)
    });
    let categories = group(&requests, |r| r.categorized()).into_keys();
    let categories: Vec<_> = categories.flatten().collect();
    let crossed = PivotTable::new("Pending requests by category and priority", entries)
        .rows(categories.iter().map(|(name, _)| name))
        .columns(Priority::ALL.into_iter().rev().map(Priority::label))
        .shaded()
        .empty_text("Nothing is pending.")
        .links(|category, priority| {
            // The list can't look for the ones without a category.
            let (_, id) = categories.iter().find(|(name, _)| name == category)?;
            let priority = Priority::ALL.into_iter().find(|p| p.label() == priority)?;
            let filter = Filter {
                category: id.to_string(),
                priority: priority.name().into(),
                ..pending()
            };
            Some(filter.url())
        });
    let states = [Status::InProgress, Status::Open];
    let load = StackedBars::new("Pending requests by person", states.map(Status::label));
    let load = group(&requests, |r| r.assigned())
        .into_iter()
        .fold(load, |all, (key, found)| {
            let name = key.map_or("Nobody".into(), |(name, _)| name);
            let count = |state| found.iter().filter(|r| r.status == state).count() as u64;
            all.row(name, states.map(count))
        });
    let by_person = group(&requests, |r| r.assigned())
        .into_iter()
        .map(|(key, found)| {
            (
                html! { (key.map_or("Nobody".into(), |(name, _)| name)) },
                found,
            )
        });
    let Weeks {
        columns: weeks,
        this,
        last,
        hours,
    } = weeks(&state).await?;
    let stats = stats
        .stat("Requested this week", this)
        .note(format!("{last} in all of last week"), Tone::Neutral);
    let view = html! {
        div id="summary" hx-get="/summary" hx-trigger={ (LIST_CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            (stats)
            (Card::new(html! {
                (weeks)
                div.row {
                    span.muted { "The last 8 weeks" }
                    (Help::new("about-weeks", "About the weeks", html! {
                        p { "Every request made, also the ones already finished. Weeks start on Monday, so this one isn't over yet." }
                    }))
                }
            }).title("Requested each week"))
            (Card::new(hours.to_html()).title("When they are requested"))
            (Card::new(table("Priority", by_priority)).title("By priority"))
            (Card::new(table("Category", by_category)).title("By category"))
            (Card::new(crossed.to_html()).title("By category and priority"))
            (Card::new(html! { (load) (table("Person", by_person)) }).title("By person"))
        }
    };
    if fragment {
        return Ok(view);
    }
    Ok(state.site(&user).page("Summary", "/summary", view))
}

/// What was requested in the last weeks, which start on Monday.
struct Weeks {
    columns: Columns,
    /// How many this week, and how many the one before.
    this: u64,
    last: u64,
    /// By day of the week and hour.
    hours: Heatmap,
}

async fn weeks(state: &AppState) -> Result<Weeks, WebError> {
    const WEEKS: usize = 8;
    let monday = today() - Days::new(today().weekday().num_days_from_monday().into());
    let first = monday - Days::new(7 * (WEEKS as u64 - 1));
    let mut counts = [0; WEEKS];
    let mut by_hour = [[0; 24]; 7];
    // Since a day before, because the hours are in UTC and the weeks are not.
    for (hour, n) in state.db.requests_by_hour(first - Days::new(1)).await? {
        let time = hour.and_utc().with_timezone(&Local);
        let day = time.date_naive();
        let week = (day - first).num_days().div_euclid(7);
        if let Some(count) = usize::try_from(week)
            .ok()
            .and_then(|week| counts.get_mut(week))
        {
            *count += n;
            by_hour[day.weekday().num_days_from_monday() as usize][time.hour() as usize] += n;
        }
    }
    let all = Columns::new("Requests made in each of the last 8 weeks");
    let (this, last) = (counts[WEEKS - 1], counts[WEEKS - 2]);
    let columns = counts.into_iter().enumerate().fold(all, |all, (i, count)| {
        let name = match WEEKS - 1 - i {
            0 => "This week".into(),
            _ => (first + Days::new(7 * i as u64))
                .format("%b %-d")
                .to_string(),
        };
        all.column(name, count)
    });
    let names = (0..24).map(|hour| format!("{hour}h"));
    let map = Heatmap::new(
        "Requests by day of the week and hour, in the last 8 weeks",
        names,
    );
    let days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let hours = days.into_iter().zip(by_hour);
    Ok(Weeks {
        columns,
        this,
        last,
        hours: hours.fold(map, |map, (day, counts)| map.row(day, counts)),
    })
}

/// Requests by name and number, in alphabetical order. The ones without go first.
fn group(
    requests: &[WorkRequest],
    key: impl Fn(&WorkRequest) -> Option<(i32, String)>,
) -> BTreeMap<Option<(String, i32)>, Vec<&WorkRequest>> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for r in requests {
        groups
            .entry(key(r).map(|(id, name)| (name, id)))
            .or_default()
            .push(r);
    }
    groups
}

fn table<'a>(title: &str, rows: impl Iterator<Item = (Html, Vec<&'a WorkRequest>)>) -> Html {
    let mut table = Table::new([title, "Pending", "Overdue"])
        .empty_text("Nothing is pending.")
        .numeric([1, 2]);
    let mut totals = [0; 2];
    for (name, requests) in rows {
        let overdue = requests.iter().filter(|r| r.is_overdue(today())).count();
        totals[0] += requests.len();
        totals[1] += overdue;
        table = table.row([name, html! { (requests.len()) }, html! { (overdue) }]);
    }
    let [pending, overdue] = totals;
    let totals = [html! { "Total" }, html! { (pending) }, html! { (overdue) }];
    table.footer(totals).to_html()
}

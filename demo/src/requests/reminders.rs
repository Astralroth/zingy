//! Emails about deadlines: one the day before, or as soon as possible after that.

use super::today;
use crate::{
    AppState,
    data::{Role, User, WorkRequest},
};
use chrono::{Days, NaiveDate, Timelike};
use std::time::Duration;
use zingy::WebError;

/// Checks several times a day, but doesn't wake anyone up.
pub async fn keep_sending(state: AppState) {
    loop {
        if (8..20).contains(&chrono::Local::now().hour())
            && let Err(error) = send(&state, today()).await
        {
            tracing::error!("reminders not sent: {error}");
        }
        tokio::time::sleep(Duration::from_secs(30 * 60)).await;
    }
}

/// Sends each person a single email with everything that is due.
pub async fn send(state: &AppState, today: NaiveDate) -> Result<(), WebError> {
    let Some(mailer) = &state.mailer else {
        return Ok(());
    };
    let users = state.db.list_users().await?;
    let requests = state.db.take_due_requests(today + Days::new(1)).await?;
    for user in users.iter().filter(|user| user.emails.due) {
        let theirs: Vec<_> = requests
            .iter()
            .filter(|r| is_for(r, user, &users))
            .collect();
        if theirs.is_empty() {
            continue;
        }
        let subject = match theirs.len() {
            1 => "1 request needs attention".to_owned(),
            n => format!("{n} requests need attention"),
        };
        let lines = theirs.iter().map(|r| {
            let due = r.due.map(|due| due.to_string()).unwrap_or_default();
            let overdue = if r.is_overdue(today) { ", overdue" } else { "" };
            let url = &state.public_url;
            format!(
                "#{} {}\nNeeded by {due}{overdue}\n{url}/requests/{}\n\n",
                r.id, r.title, r.id
            )
        });
        mailer.send(&user.email, &subject, &lines.collect::<String>());
    }
    Ok(())
}

/// For whoever has it or, if nobody who can handle it does, for everyone who can.
fn is_for(r: &WorkRequest, user: &User, users: &[User]) -> bool {
    let handles = |user: &User| user.active && user.role >= Role::Editor;
    let owner = users
        .iter()
        .find(|u| Some(u.id) == r.assigned_to && handles(u));
    owner.map_or_else(|| handles(user), |owner| owner.id == user.id)
}

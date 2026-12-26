//! Emails about requests. Nobody receives one about what they did themselves.

use crate::{
    AppState,
    data::{Role, User, WorkRequest},
};
use zingy::{Email, WebError};

/// Tells whoever can handle it that there is a new request.
pub async fn created(state: &AppState, actor: &User, id: i32) {
    notify(
        state,
        actor,
        id,
        "New request",
        |r| {
            let due = r
                .due
                .map(|due| format!("\nNeeded by: {due}"))
                .unwrap_or_default();
            format!("{}\n\nPriority: {}{due}", r.description, r.priority.label())
        },
        |user, _| user.emails.new && user.role >= Role::Editor,
    )
    .await;
}

/// Tells whoever made it and whoever has it what changed or was said.
pub async fn updated(state: &AppState, actor: &User, id: i32, what: &str, text: &str) {
    let involved = |user: &User, r: &WorkRequest| {
        let has_it = Some(user.id) == r.assigned_to && user.role >= Role::Editor;
        user.emails.changes && (user.id == r.created_by || has_it)
    };
    notify(state, actor, id, what, |_| text.into(), involved).await;
}

/// The action is already done: if this fails, only the log says so.
async fn notify(
    state: &AppState,
    actor: &User,
    id: i32,
    what: &str,
    text: impl Fn(&WorkRequest) -> String,
    to: impl Fn(&User, &WorkRequest) -> bool,
) {
    let Some(outbox) = &state.outbox else { return };
    let added = async {
        let r = state.db.get_request(id).await?;
        let users = state.db.list_users().await?;
        let subject = format!("#{id} {}: {what}", r.title);
        let text = format!(
            "{what} by {}\n\n{}\n\n{}/requests/{id}\n",
            actor.name,
            text(&r),
            state.public_url
        );
        for user in users
            .iter()
            .filter(|u| u.active && u.id != actor.id && to(u, &r))
        {
            outbox.add(Email::new(&user.email, &subject, &text)).await?;
        }
        Ok::<_, WebError>(())
    };
    if let Err(error) = added.await {
        tracing::error!("emails about request {id} not sent: {error}");
    }
}

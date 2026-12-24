//! Who can sign in. Only administrators get here: see `routes` in `main.rs`.

use crate::App;
use axum::{
    Form,
    extract::{Path, State},
    response::{IntoResponse, Response},
};
use zingy::{Account, accounts::Saved, prelude::*};

/// Your roles: the name that is kept, and what people read. The first account is `admin`.
const ROLES: [(&str, &str); 2] = [("member", "Member"), ("admin", "Administrator")];

fn fields(f: &mut Fields) -> [String; 3] {
    let name = Field::new("name", "Name").required().max_length(80);
    let email = Field::new("email", "Email").kind("email").required();
    let roles = ROLES.map(|(role, label)| (role, role, label));
    // They appear in this order.
    [
        f.add(name, ""),
        f.add(email, ""),
        f.choose(Select::new("role", "Role"), "member", roles)
            .into(),
    ]
}

fn form(fields: &Fields) -> Html {
    let add = Hx::post("/people").target("this").swap("outerHTML");
    HxForm::new(add, fields.to_html())
        .save_text("Add")
        .without_cancel()
        .to_html()
}

/// The list asks for itself again when someone changes.
async fn list(app: &App) -> Result<Html, WebError> {
    let mut table = Table::new(["Name", "Email", "Role", "Can sign in", ""]);
    for person in app.accounts.list().await? {
        let url = format!("/people/{}", person.id);
        let role = ROLES.iter().find(|(role, _)| *role == person.role);
        let link = Hx::post(format!("{url}/link")).target("#link");
        let (active, change) = match person.active {
            true => ("Yes", "Deactivate"),
            false => ("No", "Activate"),
        };
        let change = Button::new(change)
            .label(format!("{change} {}", person.name))
            .hx(Hx::post(format!("{url}/active/{}", !person.active)).swap("none"));
        table = table.row([
            html! { (person.name) },
            html! { (person.email) },
            html! { (role.map_or(person.role.as_str(), |(_, label)| label)) },
            html! { (active) },
            html! {
                div.row {
                    @if person.active {
                        (Button::new("Password link").label(format!("Password link for {}", person.name)).hx(link))
                    }
                    (change)
                }
            },
        ]);
    }
    Ok(html! {
        div id="people" hx-get="/people" hx-trigger="people-changed from:body" hx-swap="outerHTML" {
            (table)
        }
    })
}

pub async fn page(
    State(app): State<App>,
    HtmxRequest(only_list): HtmxRequest,
    me: Account,
) -> Result<Html, WebError> {
    let list = list(&app).await?;
    if only_list {
        return Ok(list);
    }
    let content = html! {
        (Card::new(list))
        div id="link" aria-live="polite" {}
        (Card::new(form(&Fields::new(fields))).title("Add someone"))
    };
    Ok(app.accounts.site(&me).page("People", "/people", content))
}

/// Sends the link by email. Without a mail server in `.env`, it is shown, to deliver it.
async fn link_for(app: &App, person: &Account) -> Result<(Actions, Html), WebError> {
    if app.accounts.sends_emails() {
        app.accounts.send_password_link(person.id).await?;
        let text = format!("We have sent a link to {}.", person.email);
        return Ok((Actions::new().toast(Tone::Success, text), html! {}));
    }
    let link = app.accounts.password_link(person.id).await?;
    let content = html! {
        p { "Give this link to " (person.name) ", to choose their password. It works once, for 24 hours." }
        (CopyText::new(link))
    };
    let card = Card::new(content).title("Password link").to_html();
    Ok((Actions::new(), card))
}

pub async fn add(
    State(app): State<App>,
    Form(sent): Form<Vec<(String, String)>>,
) -> Result<Response, WebError> {
    let ([name, email, role], mut wrong) = match Fields::read(sent, fields) {
        Ok(read) => read,
        Err(wrong) => return Ok((wrong.status(), form(&wrong)).into_response()),
    };
    let Some(person) = app.accounts.create(&name, &email, &role).await? else {
        wrong.error("email", "Someone already has this email.");
        return Ok((wrong.status(), form(&wrong)).into_response());
    };
    let (actions, link) = link_for(&app, &person).await?;
    // The form is empty again, and the link goes to its place in the page.
    let answer = html! {
        (form(&Fields::new(fields)))
        div id="link" aria-live="polite" hx-swap-oob="true" { (link) }
    };
    Ok((actions.event("people-changed"), answer).into_response())
}

/// For whoever has forgotten their password, or has lost the first link.
pub async fn link(
    State(app): State<App>,
    Path(id): Path<i64>,
) -> Result<(Actions, Html), WebError> {
    let person = app.accounts.get(id).await?;
    link_for(&app, &person).await
}

/// Lets someone sign in, or stops letting them and closes their sessions. The address says which,
/// because the page can be older than what someone else has just changed.
pub async fn set_active(
    State(app): State<App>,
    Path((id, active)): Path<(i64, bool)>,
) -> Result<(Actions, ()), WebError> {
    let mut person = app.accounts.get(id).await?;
    person.active = active;
    let (tone, text) = match app.accounts.update(&person).await? {
        Saved::Yes => (Tone::Success, "It was saved."),
        Saved::LastManager => (Tone::Danger, "There must be another active administrator."),
        Saved::Outdated | Saved::EmailTaken => (Tone::Danger, "Someone else has just changed it."),
    };
    let actions = Actions::new().toast(tone, text).event("people-changed");
    // Nothing to put in the page: the list asks for itself again.
    Ok((actions, ()))
}

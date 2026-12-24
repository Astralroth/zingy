//! People who sign in, with roles, in PostgreSQL. MySQL and SQL Server only change the pool:
//!
//! ```sh
//! DATABASE_URL=postgres://user:password@127.0.0.1/tasks cargo run -p examples --bin accounts
//! ```
//!
//! Open the link that it writes, and create the first account.

use axum::{
    Form, Router,
    extract::State,
    response::{IntoResponse, Response},
    routing::get,
};
use zingy::{Account, Accounts, Database, prelude::*};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("DATABASE_URL")?;
    let db = Database::from(sqlx::PgPool::connect(&url).await?);
    let accounts = accounts(db);
    accounts.prepare().await?;
    if let Some(link) = accounts.setup_link().await? {
        println!("Create the first account at {link}");
    }
    zingy::serve(routes(accounts), "127.0.0.1:3000").await?;
    Ok(())
}

fn accounts(db: Database) -> Accounts {
    let site = Site::new("Tasks").link("Home", "/");
    // The address that people write, for the links.
    Accounts::new(db, site, "http://localhost:3000").adapt(|site, me| match me.role.as_str() {
        "admin" => site.link("People", "/people"),
        _ => site,
    })
}

fn routes(accounts: Accounts) -> Router {
    let people = Router::new().route("/people", get(people).post(add_person));
    let own = Router::new()
        .route("/", get(home))
        .merge(accounts.only(["admin"], people));
    accounts
        .protect(own)
        .merge(accounts.routes())
        .with_state(accounts)
}

async fn home(State(accounts): State<Accounts>, me: Account) -> Html {
    let content = html! { p { "Hello, " (me.name) "." } };
    accounts.site(&me).page("Home", "/", content)
}

async fn people(State(accounts): State<Accounts>, me: Account) -> Result<Html, WebError> {
    let mut table = Table::new(["Name", "Email", "Role"]);
    for person in accounts.list().await? {
        table = table.row([
            html! { (person.name) },
            html! { (person.email) },
            html! { (person.role) },
        ]);
    }
    let form = person_form(&Fields::new(person_fields));
    let content = html! { (Card::new(table.to_html())) (Card::new(form).title("Add someone")) };
    Ok(accounts.site(&me).page("People", "/people", content))
}

fn person_fields(f: &mut Fields) -> [String; 3] {
    let name = Field::new("name", "Name").required().max_length(80);
    let email = Field::new("email", "Email").kind("email").required();
    let roles = [("editor", "Editor"), ("admin", "Administrator")];
    let roles = roles.map(|(role, label)| (role, role, label));
    [
        f.add(name, ""),
        f.add(email, ""),
        f.choose(Select::new("role", "Role"), "editor", roles)
            .into(),
    ]
}

fn person_form(form: &Fields) -> Html {
    let hx = Hx::post("/people").target("this").swap("outerHTML");
    HxForm::new(hx, form.to_html()).without_cancel().to_html()
}

async fn add_person(
    State(accounts): State<Accounts>,
    Form(sent): Form<Vec<(String, String)>>,
) -> Result<Response, WebError> {
    let ([name, email, role], mut form) = match Fields::read(sent, person_fields) {
        Ok(read) => read,
        Err(form) => return Ok((form.status(), person_form(&form)).into_response()),
    };
    let Some(person) = accounts.create(&name, &email, &role).await? else {
        form.error("email", "Someone already has this email.");
        return Ok((form.status(), person_form(&form)).into_response());
    };
    // With a mail server, `Accounts::emails` and `send_password_link` send it by email.
    let link = accounts.password_link(person.id).await?;
    let content = html! {
        p { "Give this link to " (person.name) ", to choose their password. It works once, for 24 hours." }
        (CopyText::new(link))
    };
    Ok(content.into_response())
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn works() {
    use zingy::testing::TestApp;
    let url = std::env::var("DATABASE_URL").unwrap();
    let db = Database::from(sqlx::PgPool::connect(&url).await.unwrap());
    let accounts = accounts(db);
    accounts.prepare().await.unwrap();
    let app = TestApp::new(routes(accounts.clone()));
    app.get("/people")
        .await
        .assert_redirect("/login?next=/people");

    // Without a password: what matters here is what each role can do.
    let email = format!("ana-{}@example.com", std::process::id());
    let person = accounts.create("Ana", &email, "admin").await.unwrap();
    let mut ana = person.unwrap();
    app.set_cookie(accounts.start_session(&ana).await.unwrap());
    let page = app.get("/people").await;
    page.assert_status(200).assert_text(&email);
    let same = [("name", "Eva"), ("email", &email), ("role", "editor")];
    let same = app.post("/people").hx().form(same).await;
    same.assert_status(422)
        .assert_text("already has this email");

    // Whoever is the last one can't stop being it.
    accounts
        .create("Eva", &format!("eva-{email}"), "admin")
        .await
        .unwrap();
    ana.role = "editor".into();
    accounts.update(&ana).await.unwrap();
    app.get("/")
        .await
        .assert_text("Hello, Ana.")
        .assert_no_text("People");
    app.get("/people").await.assert_status(403);
}

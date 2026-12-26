# Creating a screen

This adds a *Notes* screen to the demo: a list, a form to add notes and a button to delete
them. Everyone who signs in sees the notes, and only editors change them.

How the pieces fit together:

```text
browser ──htmx──> notes.rs (routes and HTML) ──> data/mod.rs ──> memory.rs, sqlserver.rs,
                                                                 postgres.rs or mysql.rs
```

A handler answers with the whole page the first time and, afterwards, only with the piece of
HTML that changes. There is no JavaScript to write.

The demo works with several databases, so it asks for the queries of each one. In your own
application, keep the one you use and delete the others.

## 1. The table

Create `demo/migrations/013_notes.sql`:

```sql
CREATE TABLE notes (
    id   INT IDENTITY PRIMARY KEY,
    -- Twice the 200 characters: some, such as emoji, take two units.
    text NVARCHAR(400) NOT NULL
);
```

Add it at the end of `MIGRATIONS` in `demo/src/data/sqlserver.rs`, and change its size from 12
to 13:

```rust
    ("013_notes", include_str!("../../migrations/013_notes.sql")),
```

For PostgreSQL, create `demo/migrations/postgres/003_notes.sql`:

```sql
CREATE TABLE notes (
    id   INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    text TEXT NOT NULL
);
```

It goes at the end of `MIGRATIONS` in `demo/src/data/postgres.rs`, with its size from 2 to 3:

```rust
    ("003_notes", include_str!("../../migrations/postgres/003_notes.sql")),
```

For MySQL, `demo/migrations/mysql/012_notes.sql`:

```sql
CREATE TABLE notes (
    id   INT AUTO_INCREMENT PRIMARY KEY,
    text VARCHAR(200) NOT NULL
) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci;
```

It goes at the end of `MIGRATIONS` in `demo/src/data/mysql.rs`:

```rust
    ("012_notes", include_str!("../../migrations/mysql/012_notes.sql")),
```

There, each `CREATE` or `ALTER` needs its own migration: MySQL can't undo half of one.

They are applied on the next start. Once one has run anywhere, don't edit it: add another.

## 2. The data

In `demo/src/data/mod.rs`, the type:

```rust
#[derive(Clone, Debug)]
pub struct Note {
    pub id: i32,
    pub text: String,
}
```

And, inside `impl Database`, what can be done with it:

```rust
    pub async fn list_notes(&self) -> Result<Vec<Note>, WebError> {
        forward!(self.list_notes())
    }
    pub async fn create_note(&self, text: &str) -> Result<(), WebError> {
        forward!(self.create_note(text))
    }
    pub async fn delete_note(&self, id: i32) -> Result<(), WebError> {
        forward!(self.delete_note(id))
    }
```

In `demo/src/data/sqlserver.rs`, add `Note` to `use super::{…}` and, inside `impl Store`:

```rust
    pub async fn list_notes(&self) -> Result<Vec<Note>, WebError> {
        let rows = self.rows("SELECT id, text FROM notes ORDER BY id DESC", &[]).await?;
        let note = |row| Ok(Note { id: column(row, "id")?, text: column(row, "text")? });
        rows.iter().map(note).collect()
    }

    pub async fn create_note(&self, text: &str) -> Result<(), WebError> {
        self.change("INSERT INTO notes (text) VALUES (@P1)", &[&text]).await
    }

    pub async fn delete_note(&self, id: i32) -> Result<(), WebError> {
        self.change("DELETE FROM notes WHERE id = @P1", &[&id]).await
    }
```

In `demo/src/data/postgres.rs`, also with `Note` in `use super::{…}`:

```rust
    pub async fn list_notes(&self) -> Result<Vec<Note>, WebError> {
        let rows = self.rows("SELECT id, text FROM notes ORDER BY id DESC", &[]).await?;
        let note = |row| Ok(Note { id: column(row, "id")?, text: column(row, "text")? });
        rows.iter().map(note).collect()
    }

    pub async fn create_note(&self, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO notes (text) VALUES ($1) RETURNING id";
        self.change(sql, &[text.into()]).await
    }

    pub async fn delete_note(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM notes WHERE id = $1 RETURNING id";
        self.change(sql, &[id.into()]).await
    }
```

There, `change` counts the rows that `RETURNING` gives back.

In `demo/src/data/mysql.rs`, also with `Note` in `use super::{…}`, `list_notes` is the same as in
PostgreSQL. The others don't have `RETURNING`:

```rust
    pub async fn create_note(&self, text: &str) -> Result<(), WebError> {
        self.change("INSERT INTO notes (text) VALUES (?)", &[text.into()]).await
    }

    pub async fn delete_note(&self, id: i32) -> Result<(), WebError> {
        self.change("DELETE FROM notes WHERE id = ?", &[id.into()]).await
    }
```

Always pass values as `@P1`, `$1` or `?`, never inside the text of the query: that is what stops
SQL injection.

In `demo/src/data/memory.rs`, add `Note` to `use super::{…}`, this field to `struct Data`:

```rust
    notes: Vec<Note>,
```

And, inside `impl Store`:

```rust
    pub fn list_notes(&self) -> Result<Vec<Note>, WebError> {
        Ok(self.data()?.notes.iter().rev().cloned().collect())
    }

    pub fn create_note(&self, text: &str) -> Result<(), WebError> {
        let notes = &mut self.data()?.notes;
        let id = notes.last().map_or(1, |note| note.id + 1);
        notes.push(Note { id, text: text.into() });
        Ok(())
    }

    pub fn delete_note(&self, id: i32) -> Result<(), WebError> {
        let notes = &mut self.data()?.notes;
        let position = notes.iter().position(|note| note.id == id);
        notes.remove(position.ok_or(WebError::NotFound)?);
        Ok(())
    }
```

## 3. The screen

Create `demo/src/notes.rs`:

```rust
//! Notes that everyone sees.

use crate::{
    AppState,
    account::only,
    data::{Note, Role, User},
};
use axum::{
    Extension, Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Deserialize;
use zingy::prelude::*;

/// Event that makes the list reload.
const CHANGED: &str = "notes-changed";

pub fn routes() -> Router<AppState> {
    let editing = Router::new()
        .route("/notes", post(create))
        .route("/notes/{id}", delete(remove));
    Router::new()
        .route("/notes", get(list))
        .merge(only(Role::Editor, editing))
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
) -> Result<Html, WebError> {
    let can_edit = user.role >= Role::Editor;
    let list = list_view(&state.db.list_notes().await?, can_edit);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Notes", "/notes", html! {
        @if can_edit { (Card::new(form_view("", None))) }
        (list)
    }))
}

fn list_view(notes: &[Note], can_edit: bool) -> Html {
    let mut table = Table::new(["Note", ""]);
    for note in notes {
        table = table.row([
            html! { (note.text) },
            html! {
                @if can_edit {
                    (Button::new("Delete").tone(Tone::Danger)
                        .label(format!("Delete {}", note.text))
                        .hx(Hx::delete(format!("/notes/{}", note.id)).swap("none")
                            .confirm("Delete this note?")))
                }
            },
        ]);
    }
    html! {
        div id="list" hx-get="/notes" hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        { (table) }
    }
}

fn form_view(text: &str, error: Option<&str>) -> Html {
    let field = Field::new("text", "New note").value(text).required().max_length(200).error(error);
    let hx = Hx::post("/notes").target("this").swap("outerHTML");
    HxForm::new(hx, field.to_html()).save_text("Add").without_cancel().to_html()
}

#[derive(Deserialize)]
struct Input {
    #[serde(default)]
    text: String,
}

async fn create(
    State(state): State<AppState>,
    Form(input): Form<Input>,
) -> Result<Response, WebError> {
    let text = input.text.trim();
    if !(1..=200).contains(&text.chars().count()) {
        let form = form_view(text, Some("Write up to 200 characters."));
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    state.db.create_note(text).await?;
    Ok((Actions::new().event(CHANGED), form_view("", None)).into_response())
}

async fn remove(
    State(state): State<AppState>,
    Path(id): Path<i32>,
) -> Result<(Actions, Html), WebError> {
    state.db.delete_note(id).await?;
    let actions = Actions::new().toast(Tone::Success, "The note was deleted.").event(CHANGED);
    Ok((actions, html! {}))
}
```

What to notice:

- `html!` escapes whatever you insert with `(…)`, so a note can't contain HTML that runs.
- `only(Role::Editor, …)` is what protects the changes. Hiding the buttons is only a courtesy.
- The browser's checks can be skipped, so the handler always validates.
- After a change, the response carries the `notes-changed` event, and the list reloads itself.

## 4. Connect it

In `demo/src/main.rs`, add `mod notes;`, the menu link in `site`:

```rust
            .link("Notes", "/notes")
```

And the routes, above the line that requires signing in:

```rust
        .merge(notes::routes())
```

## 5. Test it

In `demo/src/tests.rs`, add the test:

```rust
async fn keeps_notes(app: &App) {
    let r = submit(app, "POST", "/notes", &app.cookie, "text=%3Cb%3EHello").await;
    assert_eq!(header(&r, "hx-trigger"), r#"{"notes-changed":true}"#);
    let r = submit(app, "POST", "/notes", &app.cookie, "text=+").await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);

    let notes = app.db.list_notes().await.unwrap();
    assert_eq!(notes[0].text, "<b>Hello");
    let url = format!("/notes/{}", notes[0].id);
    assert_eq!(submit(app, "DELETE", &url, "", "").await.status(), StatusCode::SEE_OTHER);
    assert_eq!(submit(app, "DELETE", &url, &app.cookie, "").await.status(), StatusCode::OK);
    assert_eq!(submit(app, "DELETE", &url, &app.cookie, "").await.status(), StatusCode::NOT_FOUND);
}
```

Then add `keeps_notes,` to the `in_memory!` list, and `keeps_notes(app).await;` to
`passes_everything` to check it against the databases too:

```sh
cargo test -p demo
cargo test -p demo -- --ignored sql_server
cargo test -p demo -- --ignored postgres    # with TEST_PG_PASSWORD
cargo test -p demo -- --ignored mysql       # with TEST_MYSQL_PASSWORD
```

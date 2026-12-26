# Zingy

Server-rendered web components with [Axum](https://docs.rs/axum), [Maud](https://maud.lambda.xyz)
and [htmx](https://htmx.org). No WebAssembly, and no JavaScript of your own.

Zingy draws every page on the server and changes only the part that needs it. It has more than a
hundred components, from a button to a chart, a calendar or a form in steps, in light and dark.

**[See them working](https://astralroth.github.io/zingy/)**, each one with its code.

![The list of requests of an application made with Zingy](https://raw.githubusercontent.com/Astralroth/zingy/main/docs/images/requests.png)

## Start

For an application that is ready to run, `cargo install cargo-zingy` and `cargo zingy new tasks`.
In one that you already have:

```sh
cargo add zingy
cargo add axum
cargo add maud --features axum
cargo add tokio --features macros,rt-multi-thread
```

```rust,no_run
use axum::{Router, routing::get};
use zingy::prelude::*;

async fn home() -> Html {
    let content = html! {
        (Card::new(html! { p { "Drawn on the server." } }).title("Welcome"))
        (Button::new("What time is it?")
            .tone(Tone::Primary)
            .hx(Hx::get("/time").target("#answer")))
        p id="answer" {}
    };
    Site::new("My application").page("Home", "/", content)
}

/// Only this piece travels, and the button puts it in its place.
async fn time() -> Html {
    html! { "Time to try Zingy." }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let routes = Router::new()
        .route("/", get(home))
        .route("/time", get(time));
    zingy::serve(routes, "127.0.0.1:3000").await
}
```

[A list of tasks](https://github.com/Astralroth/zingy/blob/main/zingy/examples/tasks.rs), with its
form and its errors, is the next step.

## What it has

- **Components**: forms, tables, charts, calendars, menus and messages. Each one is a type that goes
  in `html!` with `(component)`. [The guide](https://github.com/Astralroth/zingy/blob/main/docs/components.md)
  puts them to work.
- **Forms declared once**: `Fields` gives the form to fill in, the typed values sent and the form
  with its errors.
- **Migrations**: with the feature `postgres`, `mysql` or `sqlserver`, your tables are created in
  steps when the application starts.
- **Accounts**: with the feature `accounts`, `Accounts` has the pages to sign in, the links to choose
  a password, the sessions, the roles of each page and, if you ask for it, a second step with an
  authenticator app.
- **Work in the background**: with the feature `jobs`, `Jobs` does emails, reports or what is repeated
  every day, and keeps it in your database until it is done.
- **Emails**: with the feature `mail`, `Mailer` sends them through your mail server. `Accounts` can use it
  for the links to choose a password, and `Jobs` tries again when the server fails.
- **Excel files**: with the feature `excel`, `Excel` makes one with your rows for people to download, with
  dates, amounts and texts that are never formulas.
- **Tests**: with the feature `testing`, `zingy::testing` asks your application as a browser would.
- **Typed htmx**: `Hx` for the requests, and `Actions` for the messages and events of the answers.
- **The page around them**: `Site` has the menu, the search, the errors and light and dark.
- **Live updates**: with `Live`, what someone changes appears in the pages that others have open.
  With `Live::shared`, also between several copies of the application.
- **Security**: escaped texts, a strict content policy, protection against requests from other
  sites, passwords with Argon2id and session cookies.

It works without a database and with any one: you make the connection and write the queries. There
are [examples](https://github.com/Astralroth/zingy/tree/main/examples) with SQL Server, PostgreSQL
and MySQL, and for those three it can also apply your migrations and keep accounts and jobs. It is
not an ORM. On Linux, those databases and the emails need the headers of OpenSSL: `libssl-dev` and
`pkg-config` in Debian and Ubuntu.

Zingy is young: what is public may still change between versions 0.x.

## License

Under the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT),
whichever you prefer. `assets/htmx.min.js` is htmx, under its own license, 0BSD.

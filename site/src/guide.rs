//! The guide: how to begin, and how the pieces fit together.

use crate::{
    api::{inline, slug},
    catalog, code, page, snippets,
};
use zingy::prelude::*;

pub const REPOSITORY: &str = "https://github.com/Astralroth/zingy";

pub struct Chapter {
    pub title: &'static str,
    pub url: &'static str,
    pub summary: &'static str,
    content: fn() -> Html,
}

pub const CHAPTERS: [Chapter; 9] = [
    Chapter {
        title: "What Zingy is",
        url: "/docs",
        summary: "What it does, what it leaves to you and when it fits.",
        content: introduction,
    },
    Chapter {
        title: "Your first application",
        url: "/docs/start",
        summary: "A list of tasks, in a single file.",
        content: start,
    },
    Chapter {
        title: "Pages",
        url: "/docs/pages",
        summary: "The menu, the title and what every page has in common.",
        content: pages,
    },
    Chapter {
        title: "Changing part of a page",
        url: "/docs/changes",
        summary: "Buttons, forms with errors, messages and lists that reload.",
        content: changes,
    },
    Chapter {
        title: "Live updates",
        url: "/docs/live",
        summary: "What someone changes, in the pages that other people have open.",
        content: live,
    },
    Chapter {
        title: "Databases",
        url: "/docs/databases",
        summary: "The same application in SQL Server, PostgreSQL and MySQL.",
        content: databases,
    },
    Chapter {
        title: "Tests",
        url: "/docs/tests",
        summary: "Your application, asked as a browser would, without a network.",
        content: tests,
    },
    Chapter {
        title: "Colors and languages",
        url: "/docs/appearance",
        summary: "Your colors, your styles and texts in your language.",
        content: appearance,
    },
    Chapter {
        title: "Security",
        url: "/docs/security",
        summary: "What is already done, and what your application must do.",
        content: security,
    },
];

/// A chapter, next to the menu.
pub fn show(chapter: &Chapter) -> Html {
    let at = CHAPTERS.iter().position(|c| c.url == chapter.url);
    let near = |step: isize| at.and_then(|at| CHAPTERS.get(at.checked_add_signed(step)?));
    let link = |c: &Chapter| (c.title.to_string(), c.url.to_string());
    page::with_menu(
        chapter.title,
        "/docs",
        chapter.url,
        None,
        chapter.summary,
        html! {
            (PageIndex::new("On this page"))
            div.prose { ((chapter.content)()) }
            (page::near(near(-1).map(link), near(1).map(link)))
        },
    )
}

fn snippet(start: &str) -> Html {
    code::rust(&code::item(snippets::SOURCE, start).expect("it is in snippets.rs"))
}

/// Paragraphs, with their `code` and their [`Types`].
fn text(paragraphs: &str) -> Html {
    html! { @for p in paragraphs.split("\n\n") { p { (inline(&p.replace('\n', " "))) } } }
}

fn introduction() -> Html {
    let count = catalog::all().count();
    html! {
        (text("Zingy is a Rust library to make web applications whose pages are drawn on the server. \
            Each component is a type: you create it, adjust it and put it in your page. When something \
            changes, the server sends that piece of HTML and the browser puts it in its place."))
        h2 { "What it has" }
        ul {
            li { a href="/components" { (count) " components" } ", from a button to a chart, a calendar or a form in steps." }
            li { (inline("Typed attributes for htmx, with [`Hx`], and messages and events from the server, with [`Actions`].")) }
            li { (inline("The page around them, with [`Site`]: menu, search, light and dark, and errors.")) }
            li { "Passwords, session cookies, and protection against requests from other sites." }
        }
        h2 { "What it is made of" }
        (text("Axum receives the requests, Maud writes the HTML and htmx changes the page. Zingy doesn't \
            hide them: your handlers are the ones of Axum, and `html!` is the one of Maud."))
        h2 { "When it fits" }
        (text("Internal tools, administration, shops, portals: pages with forms, lists and figures, where \
            the data is on the server anyway.\n\nIt doesn't fit an application that must work without \
            a connection, or one where everything moves at every moment, such as a drawing editor or a game."))
        (Alert::new("Zingy is young: what is public may still change between versions 0.x.", Tone::Warning))
    }
}

fn start() -> Html {
    let tasks = include_str!("../../zingy/examples/tasks.rs");
    // Its first lines say how to run it here.
    let (_, tasks) = tasks.split_once("\n\n").unwrap_or(("", tasks));
    html! {
        h2 { "Create it" }
        (text("You need Rust, from rustup.rs. The first line is only for the first time:"))
        (code::plain("cargo install cargo-zingy\ncargo zingy new tasks\ncd tasks\ncargo run", "Terminal"))
        (text("Go to `http://localhost:3000` and add a task. Only the list changes.\n\n\
            Try to add an empty one. The server answers 422 with the same form and its error, and it \
            replaces the one on screen."))
        h2 { "With a database" }
        (text("To keep the tasks, say which one. It can be `postgres`, `mysql` or `sqlserver`:"))
        (code::plain("cargo zingy new tasks --database postgres", "Terminal"))
        (text("Create an empty database, and write how to reach it in the file `.env` of the project. The \
            table creates itself, and the queries are together in `src/tasks.rs`."))
        h2 { "What it has created" }
        (text("Without a database, a usual Rust project. This is what it uses:"))
        (code::plain(
            "[dependencies]\naxum = \"0.8\"\nmaud = { version = \"0.28\", features = [\"axum\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }\nzingy = \"0.1\"",
            "Cargo.toml",
        ))
        (text("And this is the whole application, in `src/main.rs`. `page` answers with the whole page, and \
            `add` and `finish` with the part that has the id `tasks`:"))
        (code::rust(tasks))
        h2 { "A bigger one" }
        p {
            "The " a href={ (REPOSITORY) "/tree/main/demo" } { "demo" }
            " is a complete application, with people who sign in, roles, files, emails and a database. "
            a href={ (REPOSITORY) "/blob/main/docs/new-screen.md" } { "This guide" }
            " adds a screen to it, from the table to the tests."
        }
    }
}

fn pages() -> Html {
    html! {
        (text("[`Site`] has what every page shares. Create it once and ask it for each page: it puts the \
            title, the menu and your content."))
        (snippet("fn site()"))
        (snippet("async fn orders()"))
        (text("The second value of `page` is the link of the menu marked as the current one."))
        h2 { "The whole page, or a part" }
        (text("An address can be opened from a link, and also be asked for by htmx to replace something. \
            [`HtmxRequest`] says which one it is:"))
        (snippet("async fn order("))
        h2 { "Search from anywhere" }
        (text("With `Site::quick_search`, Ctrl+K opens a search on every page. This site has it: try it. \
            The address receives the text as `q` and answers with [`Options`]."))
        h2 { "Serve it" }
        (text("[`serve`] starts everything: your routes, the styles, the scripts and the protections. If \
            you start Axum on your own, [`mount`] adds the same to your routes."))
    }
}

fn changes() -> Html {
    html! {
        (text("A component with an [`Hx`] sends a request without leaving the page. `target` is what the \
            answer replaces, as a CSS selector."))
        (snippet("pub fn click()"))
        (snippet("pub async fn check_stock()"))
        (page::example(snippets::click()))
        h2 { "Forms and their errors" }
        (text("The server always decides. If something is wrong, answer 422 with the same form, what was \
            typed and the error next to its field:"))
        (snippet("fn customer_form("))
        (snippet("async fn create_customer("))
        h3 { "Declared once" }
        (text("With [`Fields`], a function declares the form. From there come the form to fill in, what was \
            sent with its type, and the same form with its errors. The rules are those of each component, \
            and [`FormTexts`] has what it says when one isn't met."))
        (snippet("struct Contact"))
        (snippet("fn contact_fields("))
        (snippet("fn contact_form("))
        (snippet("pub async fn add_contact("))
        h2 { "Saying what happened" }
        (text("[`Actions`] travels with the answer. `toast` shows a message for a few seconds, and `event` \
            tells the rest of the page that something changed."))
        h2 { "Lists that reload" }
        (text("Whatever listens to the event asks for itself again:"))
        (snippet("fn customer_list("))
        h2 { "Asking first" }
        (text("`Hx::confirm` asks before sending. The button to accept repeats the text of the one that \
            was pressed, so nobody has to guess what \"OK\" does."))
        (code::rust("Button::new(\"Delete\")\n    .tone(Tone::Danger)\n    .hx(Hx::delete(\"/items/7\").confirm(\"Delete the lamp?\"))"))
    }
}

fn live() -> Html {
    html! {
        (text("With [`Live`], the events of [`Actions`] also reach the pages that other people have open. \
            Only the name of the event travels, and each page asks again for what it shows, so nobody \
            sees more than they should."))
        (snippet("fn live_routes("))
        (snippet("fn live_site("))
        (text("There is nothing else to do: the lists that already reload with an event now do it for \
            everybody. They wait while someone is typing or choosing rows, and the tabs that are hidden \
            catch up when they are shown."))
        h2 { "What someone already sees" }
        (text("`Actions::announce` tells only the others, for when the page that made the change is \
            already up to date."))
        h2 { "With several copies" }
        (text("Each process tells its own pages. If you run several copies of the application behind a \
            proxy, a change in one doesn't reach the pages of another until they reload."))
    }
}

/// How each database lists the tasks, from the examples.
pub fn queries() -> Tabs {
    [
        (
            "SQL Server",
            include_str!("../../examples/src/bin/sqlserver.rs"),
        ),
        (
            "PostgreSQL",
            include_str!("../../examples/src/bin/postgres.rs"),
        ),
        ("MySQL", include_str!("../../examples/src/bin/mysql.rs")),
    ]
    .into_iter()
    .fold(Tabs::new("databases"), |tabs, (name, source)| {
        let list = code::item(source, "async fn list(").expect("it is in the example");
        let add = code::item(source, "async fn add(").expect("it is in the example");
        tabs.panel(name, code::rust(&format!("{list}\n\n{add}")))
    })
}

fn databases() -> Html {
    let example = |name: &str, library: &str, file: &str| {
        let url = format!("{REPOSITORY}/blob/main/examples/src/bin/{file}");
        [
            html! { (name) },
            html! { code { (library) } },
            html! { a href=(url) { (file) } },
        ]
    };
    html! {
        (text("Zingy works without a database and with any one: you make the connection and write the queries, \
            with the Rust library you prefer. It is not an ORM.\n\nThis is the same list of tasks in three of them. The page, the form \
            and the answers don't change, only the queries:"))
        (queries())
        h2 { "Begin with one" }
        (code::plain("cargo zingy new tasks --database postgres", "Terminal"))
        (text("It can also be `mysql` or `sqlserver`. It creates the project with its queries in \
            `src/tasks.rs`, and what to fill in to reach the database in `.env`."))
        h2 { "The whole examples" }
        (Table::new(["Database", "Library", "Example"])
            .row(example("SQL Server", "mssql-rs", "sqlserver.rs"))
            .row(example("PostgreSQL", "sqlx", "postgres.rs"))
            .row(example("MySQL", "sqlx", "mysql.rs")))
        p {}
        (text("GitHub runs the three against their real databases after each change."))
        h2 { "Tables that create themselves" }
        (text("For these three, [`Migrations`] applies the changes to your tables in order and once each. Turn \
            on the feature of yours, `postgres`, `mysql` or `sqlserver`, give [`Database`] the pool that you \
            already have and run them when the application starts, before serving:"))
        (code::rust("const MIGRATIONS: &[(&str, &str)] = &[\n    (\"001_tasks\", include_str!(\"../migrations/001_tasks.sql\")),\n    (\"002_done\", include_str!(\"../migrations/002_done.sql\")),\n];\n\nasync fn prepare(pool: sqlx::PgPool) -> Result<(), WebError> {\n    Migrations::new(MIGRATIONS).run(&Database::from(pool)).await\n}"))
        (text("Never edit one that has already run: add another at the end of the list. If several copies of the \
            application start at once, one applies them and the others wait.\n\nEach one goes in a \
            transaction. MySQL saves everything so far on each `CREATE`, `ALTER` or `DROP`, so there give \
            each of those statements its own migration."))
        h2 { "When it fails" }
        (text("Return a [`WebError`]. With `Internal`, the reason goes to the log of the server and whoever \
            is looking only knows that something failed. `Busy` is for when it doesn't answer in time."))
    }
}

fn tests() -> Html {
    let test = code::item(include_str!("tests.rs"), "async fn adds_a_contact(");
    html! {
        (text("[`TestApp`] asks your application as a browser would, without a network or a port. Turn on the \
            feature `testing` of Zingy only in `[dev-dependencies]`."))
        (text("Give it the same routes that you give to [`serve`]. This one checks the form of contacts:"))
        (code::rust(&test.expect("it is in tests.rs")))
        p { "The form is the one of " a href="/docs/changes" { "Changing part of a page" } "." }
        h2 { "Asking" }
        (text("`get`, `post`, `put` and `delete` begin a request, and `.await` sends it. `form` adds fields, \
            `file` a file and `hx` asks as htmx does. Cookies are kept, and `another_person` is someone else \
            using the application at once."))
        h2 { "Checking" }
        (text("The answer has checks for the status, the text, the HTML, the toast, the events and where it \
            sends the browser, since redirects aren't followed. When one fails, the message has the request, \
            the status and the body."))
    }
}

fn appearance() -> Html {
    html! {
        h2 { "Your colors" }
        (text("The colors are CSS variables, each with its value for light and for dark. Write the ones you \
            want to change in a style sheet of yours, and add it:"))
        (code::plain(":root {\n  --primary: light-dark(#7a2e8e, #d9a3ea);\n  --on-primary: light-dark(#fff, #2c0f35);\n  --radius: 4px;\n}", "app.css"))
        (snippet("fn own_look("))
        (Table::new(["Variable", "What it is for"])
            .row([html! { code { "--background" } " " code { "--surface" } }, html! { "The page, and the cards on it" }])
            .row([html! { code { "--text" } " " code { "--muted" } }, html! { "What is read, and what matters less" }])
            .row([html! { code { "--border" } " " code { "--field-border" } }, html! { "Lines, and the edge of the fields" }])
            .row([html! { code { "--primary" } " " code { "--on-primary" } }, html! { "Links and the main button, and the text on it" }])
            .row([html! { code { "--success" } " " code { "--warning" } " " code { "--danger" } }, html! { "The tones" }])
            .row([html! { code { "--series-1" } " … " code { "--series-5" } }, html! { "The parts of the charts" }])
            .row([html! { code { "--radius" } }, html! { "How round the corners are" }]))
        p {}
        (text("If you change the ones of the charts, check that they can still be told apart with color blindness."))
        h2 { "Your styles" }
        (text("The page doesn't accept styles or scripts written inside the HTML, so `style=\"…\"` does \
            nothing. Add a class and write it in your style sheet."))
        h2 { "Light and dark" }
        (text("The page follows the system. With [`ThemeButton`], each person can choose."))
        h2 { "Your language" }
        (text("The texts are in English unless you change them. Those of the page are in [`Site`], and each \
            component has its own, such as `Table::empty_text`:"))
        (snippet("fn in_spanish("))
        (text("Dates, times and amounts of money are shown in the format of whoever is looking."))
    }
}

fn security() -> Html {
    html! {
        h2 { "What is already done" }
        ul {
            li { (inline("Every text is escaped, because `html!` does it.")) }
            li { "Requests that change something are rejected if they come from another site." }
            li { "The page only runs the scripts of its own server, never those written inside the HTML." }
            li { "The reason of an error goes to the log, never to the browser." }
        }
        h2 { "People who sign in" }
        (text("The module `auth` has the pieces: passwords with Argon2id, random tokens, session cookies and \
            a limit on attempts. Where accounts and sessions are kept is up to you."))
        ul {
            @for name in ["hash_password", "verify_password", "random_token", "token_digest"] {
                @if crate::api::find(name).is_some() { li { a href={ "/api/" (slug(name)) } { code { "auth::" (name) } } } }
            }
        }
        p { a href={ (REPOSITORY) "/blob/main/demo/src/account.rs" } { "account.rs, in the demo" } ", puts them together." }
        h2 { "What your application must do" }
        ul {
            li { "Check who is asking in every address, also in those that only answer a part of a page." }
            li { "Check everything that arrives. A field with a maximum in the browser can be sent without it." }
            li { "Pass values to the database as parameters, never inside the text of the query." }
            li { "Be behind a proxy with HTTPS. " a href={ (REPOSITORY) "/tree/main/deploy" } { "There are settings for IIS, nginx and Caddy." } }
        }
    }
}

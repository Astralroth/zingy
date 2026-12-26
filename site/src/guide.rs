//! The guide: how to begin, and how the pieces fit together.

use crate::{
    api::{inline, slug},
    catalog, code, page, snippets, themes,
};
use zingy::prelude::*;

pub const REPOSITORY: &str = "https://github.com/Astralroth/zingy";

pub struct Chapter {
    pub title: &'static str,
    pub url: &'static str,
    pub summary: &'static str,
    content: fn() -> Html,
}

pub const CHAPTERS: [Chapter; 17] = [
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
        title: "Accounts",
        url: "/docs/accounts",
        summary: "People who sign in, their sessions and what each role can do.",
        content: accounts,
    },
    Chapter {
        title: "Work in the background",
        url: "/docs/jobs",
        summary: "Emails, reports and what is repeated, even if the application restarts.",
        content: jobs,
    },
    Chapter {
        title: "Emails",
        url: "/docs/emails",
        summary: "Through your mail server, kept until they are sent.",
        content: emails,
    },
    Chapter {
        title: "Excel files",
        url: "/docs/excel",
        summary: "A list that people can save and open in Excel.",
        content: excel,
    },
    Chapter {
        title: "Tests",
        url: "/docs/tests",
        summary: "Your application, asked as a browser would, without a network.",
        content: tests,
    },
    Chapter {
        title: "Colors and typeface",
        url: "/docs/theme",
        summary: "Your colors, letters and spacing, in one short file.",
        content: theme,
    },
    Chapter {
        title: "Styles and light or dark",
        url: "/docs/appearance",
        summary: "Your own styles, and light and dark.",
        content: appearance,
    },
    Chapter {
        title: "Language",
        url: "/docs/language",
        summary: "What Zingy says, in Spanish or in words of your own.",
        content: language,
    },
    Chapter {
        title: "Deploying",
        url: "/docs/deploying",
        summary: "From your computer to a Linux server, with HTTPS, updates and backups.",
        content: deploying,
    },
    Chapter {
        title: "Security",
        url: "/docs/security",
        summary: "What is already done, and what your application must do.",
        content: security,
    },
    Chapter {
        title: "Several copies",
        url: "/docs/copies",
        summary: "More than one copy of the application at once, and how to update them without a pause.",
        content: copies,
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
        h2 { "With people who sign in" }
        (text("Add `--accounts`, which also needs the database:"))
        (code::plain("cargo zingy new tasks --database postgres --accounts", "Terminal"))
        (text("Open the link that it writes in the terminal, and create the first account. It is an \
            administrator, and has the page `/people` to add the others. Everybody shares the tasks.\n\n\
            Each one chooses a password with a link. To send it by email, fill in the `SMTP_*` settings in \
            `.env`. Without them, the page shows it for you to deliver."))
        h2 { "What it has created" }
        (text("Without a database, a usual Rust project. This is what it uses:"))
        (code::plain(
            "[dependencies]\naxum = \"0.8\"\nmaud = { version = \"0.28\", features = [\"axum\"] }\nserde = { version = \"1\", features = [\"derive\"] }\ntokio = { version = \"1\", features = [\"macros\", \"rt-multi-thread\"] }\nzingy = \"0.4\"",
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
        (text("`Live::new` tells the pages of its own process. With `Live::shared`, a change also reaches \
            the ones that are open in the other copies, through the database."))
        p { "See " a href="/docs/copies" { "Several copies" } "." }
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
        p { "With " code { "--accounts" } ", it also has people who sign in: see " a href="/docs/accounts" { "Accounts" } "." }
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

fn accounts() -> Html {
    let example = include_str!("../../examples/src/bin/accounts.rs");
    let part = |start| code::rust(&code::item(example, start).expect("it is in the example"));
    html! {
        (text("[`Accounts`] keeps in your database who can sign in, and has the pages for it. Turn on the \
            feature `accounts`, and `postgres`, `mysql` or `sqlserver`."))
        h2 { "Begin with them" }
        (code::plain("cargo zingy new tasks --database postgres --accounts", "Terminal"))
        (text("It creates a project that already has them, with a page in `src/people.rs` where administrators \
            add people, give them their links and deactivate them. In `.env`, `ADDRESS` is where people open the \
            application, for the links to choose a password, and the `SMTP_*` settings are your mail server, to \
            send them by email."))
        h2 { "In your application" }
        (text("These are parts of an example that you can run:"))
        (part("async fn main("))
        (text("`prepare` creates its tables. While there are no accounts, `setup_link` gives a link to create \
            the first one, which has the role `admin`. It is for you: show it only in the console."))
        h2 { "Your site, for each person" }
        (part("fn accounts("))
        (text("The pages to sign in use your [`Site`], without its menu. `adapt` adds what only some people \
            can see."))
        h2 { "Which pages need a session" }
        (part("fn routes("))
        (text("`protect` lets a request through only if whoever makes it has signed in, and `only`, only with \
            those roles. The roles are texts of yours. In those pages, an [`Account`] as an argument is \
            whoever is asking, and `site` has their name and the button to sign out:"))
        (part("async fn home("))
        (Alert::new("The routes that you add after calling protect aren't protected.", Tone::Warning))
        h2 { "Adding people" }
        (text("You decide how. `create` adds someone without a password, and `password_link` gives the link to \
            choose it, which is also the way back for whoever has forgotten theirs:"))
        (part("async fn add_person("))
        h2 { "Sending the links by email" }
        (text("With `emails`, whoever has forgotten their password asks for a link in `/forgot`, without waiting \
            for anybody. It needs the features `mail` and `jobs`:"))
        (code::rust("let jobs = Jobs::new(db.clone());\nlet accounts = accounts(db).emails(&jobs, Mailer::new(&settings)?);\njobs.prepare().await?;\nlet running = jobs.start();\n// … serve your application, and at the end:\nrunning.stop().await;"))
        p {
            (inline("Call `emails` before `start`. When you add someone, `send_password_link` sends theirs, instead of \
                showing the one of `password_link`. "))
            a href="/docs/emails" { "Emails" } " explains the settings."
        }
        h2 { "A second step to sign in" }
        (text("With `second_step`, signing in also asks for the code of an authenticator app. Whoever wants it \
            sets it up in the page of their account, and those roles have to, before opening anything else:"))
        (code::rust("let accounts = accounts(db).second_step(SecondStep::required([\"admin\"]).key(key));"))
        (text("Call it before `protect`, `only` and `routes`. `SecondStep::optional()` leaves it up to each \
            person. Each one receives ten recovery codes, for when they don't have the app. If they lose those \
            too, `remove_second_step` takes it away: make sure first that it is them who ask.\n\nWith `emails`, \
            each person is told when theirs is turned on, turned off or removed, and when someone signs in with a \
            recovery code, in case it wasn't them. Also when their password changes, even without a second step."))
        (Alert::new("The server has to be able to read the secret of each app. Without a key, whoever copies the \
            database has them all, and only the passwords are left.", Tone::Warning))
        p {}
        (text("The key encrypts them. It is a random text, such as the one that `openssl rand -hex 32` writes, that \
            you keep out of the database, like in a variable of the environment. Don't lose it: without it, \
            only the recovery codes work. [`SecondStep`] explains the limits."))
        (text("In your tests, `start_session` signs someone in without a code."))
        h2 { "Changing an account" }
        (text("`update` changes the name, the email, the role or whether they can sign in. It doesn't leave \
            the application without anybody who manages it, and [`Saved`] says what happened."))
        h2 { "Its pages" }
        (Table::new(["Address", "What it does"])
            .row([html! { code { "/login" } " " code { "/logout" } }, html! { "Sign in and out" }])
            .row([html! { code { "/setup" } }, html! { "Create the first account, with its link" }])
            .row([html! { code { "/password" } }, html! { "Choose a password, with its link" }])
            .row([html! { code { "/forgot" } }, html! { "Ask for that link by email, only with " code { "emails" } }])
            .row([html! { code { "/account" } }, html! { "Change the password, and close the other sessions" }])
            .row([html! { code { "/login/code" } }, html! { "Ask for the code, only with " code { "second_step" } }])
            .row([html! { code { "/account/second-step" } }, html! { "Set up the second step, or turn it off" }]))
        p {}
        (text("Their texts are in [`AccountTexts`] and [`SecondStepTexts`], to have them in your language."))
        h2 { "Your own data about them" }
        (text("Make a table of yours that refers to `zingy_accounts (id)`, a `BIGINT`, and call `prepare` \
            before your migrations. Accounts are deactivated, not deleted, so that what they did still \
            has an author."))
        p { a href={ (REPOSITORY) "/blob/main/examples/src/bin/accounts.rs" } { "The whole example" } "." }
    }
}

fn jobs() -> Html {
    html! {
        (text("[`Jobs`] does what doesn't have to be ready when the page answers, such as sending an email. Each \
            job is kept in your database until it is done, so closing the application doesn't lose it. \
            Turn on the feature `jobs`, and `postgres`, `mysql` or `sqlserver`."))
        (code::rust("let jobs = Jobs::new(db.clone())\n    .on(\"welcome\", send)\n    .every(\"clean\", Duration::from_secs(60 * 60), clean);\njobs.prepare().await?;\nlet running = jobs.start();\nzingy::serve(routes(jobs), \"127.0.0.1:3000\").await?;\n// The ones being done finish, and the others wait in the database.\nrunning.stop().await;"))
        (text("`on` says which function does the jobs with that name, and `every` repeats one. To add a job, \
            give what the function needs:"))
        (code::rust("jobs.add(\"welcome\", &Welcome { email }).await?;\njobs.add(\"welcome\", &Welcome { email }).after(Duration::from_secs(60 * 60)).await?;"))
        h2 { "When it fails" }
        (text("It is tried again after 10 seconds, 1 minute, 10 minutes, 1 hour and 6 hours. After that it is \
            kept as failed: `failed` lists them, and `retry` and `discard` decide what to do with each one."))
        h2 { "It can be done twice" }
        (text("If the application closes in the middle, the job is done again from the start. Write each one so \
            that doing it twice does no harm: \"set the state to paid\" instead of \"add 10 to the balance\"."))
    }
}

fn emails() -> Html {
    let example = include_str!("../../examples/src/bin/emails.rs");
    let part = |start| code::rust(&code::item(example, start).expect("it is in the example"));
    html! {
        (text("[`Mailer`] sends emails through your mail server: the one of your company or of your provider. Turn \
            on the feature `mail`. On Linux, it needs the headers of OpenSSL: `libssl-dev` and `pkg-config` in \
            Debian and Ubuntu. These are parts of an example that sends one, to check the settings:"))
        (part("async fn main("))
        (part("fn welcome("))
        (text("An [`Email`] always has a text. With `html`, it also has format, for the programs that show it. There \
            are no style sheets in an email, so keep it simple."))
        h2 { "The settings" }
        (text("[`MailSettings`] reads them from the environment, and it is `None` without `SMTP_HOST`: that way, the \
            application can also work without emails."))
        (Table::new(["Variable", "What it is"])
            .row([html! { code { "SMTP_HOST" } }, html! { "The address of the server" }])
            .row([html! { code { "SMTP_SECURITY" } }, html! { code { "starttls" } ", if it isn't set; " code { "tls" } "; or " code { "none" } ", only for this computer or a trusted network" }])
            .row([html! { code { "SMTP_PORT" } }, html! { "If it isn't the usual one: 587, 465 or 25" }])
            .row([html! { code { "SMTP_USER" } " " code { "SMTP_PASSWORD" } }, html! { "If the server asks for them. They need encryption" }])
            .row([html! { code { "SMTP_FROM" } }, html! { "Who they come from, such as " code { "Tasks <tasks@example.com>" } }]))
        p {}
        h2 { "In the background" }
        (text("`send` waits for the server and tries only once. In a page, it is better to add the email to your \
            [`Jobs`], which keep it in your database and try again if the server fails:"))
        (code::rust("let jobs = Jobs::new(db).on(\"email\", mailer.job());\n\n// And in a page:\njobs.add(\"email\", &welcome(&person.email, &person.name, address)).await?;"))
        p { "The chapter " a href="/docs/jobs" { "Work in the background" } " has the rest. Rarely, an email can arrive twice." }
        h2 { "Testing them" }
        (text("Never with the real server. In a test, a small one of your own shows what would have been sent. It \
            needs `tokio` with the feature `io-util`, in `[dev-dependencies]`:"))
        (part("async fn sends_it("))
        (part("async fn mail_server("))
        h2 { "What not to put in them" }
        ul {
            li { "Passwords. Send a link that works once, as " a href="/docs/accounts" { "Accounts" } " does." }
            li { "Private data. Emails are copied and forwarded: say that there is something new, with a link to a page that asks who they are." }
            li { "What other people write, in emails to anybody: someone would use yours to send theirs." }
        }
        p { a href={ (REPOSITORY) "/blob/main/examples/src/bin/emails.rs" } { "The whole example" } "." }
    }
}

fn excel() -> Html {
    let example = include_str!("../../examples/src/bin/excel.rs");
    let part = |start| code::rust(&code::item(example, start).expect("it is in the example"));
    html! {
        (text("[`Excel`] makes a file with a table, and answers with it. Turn on the feature `excel`. These are \
            parts of an example that you can run:"))
        (part("fn routes("))
        (part("async fn export("))
        (text("Each [`Cell`] says what it has, so that in Excel the dates are dates and the amounts can be added \
            up. Go to it with a plain link, not with [`Hx`]: htmx can't download files."))
        h2 { "What people write" }
        (text("A text is always a text, never a formula, even if it starts with `=`. What Excel doesn't accept in \
            a cell, in the name of the sheet or in the one of the file is changed or left out."))
        h2 { "Dates" }
        (text("They are given as in the rest of Zingy: a text such as `2026-12-22`, or a date of chrono. Excel has \
            no time zones, so give the time in the one of whoever is going to read it."))
        h2 { "When there are many rows" }
        (text("The whole file is in memory until it is sent, so it can have up to 20,000 rows, or as many as \
            `max_rows` says. With more, the answer is a text that asks to filter them first. Ask the database for \
            one more than the limit: that way, it doesn't bring them all."))
        p { a href={ (REPOSITORY) "/blob/main/examples/src/bin/excel.rs" } { "The whole example" } "." }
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

fn theme() -> Html {
    html! {
        (text("The look is in about thirty CSS variables. To change it, write other values in a style sheet \
            of yours. Try these two:"))
        (page::example(themes::chooser()))
        h2 { "Your file" }
        (text("Projects made with `cargo zingy new` already have it, in `src/theme.css`. In another one, copy \
            the one at the end of this page and add it to your [`Site`]:"))
        (snippet("fn own_look("))
        (snippet("fn own_theme("))
        (text("It goes after the styles of Zingy, so it always wins, also in the pages of [`Accounts`]. Its \
            address must be open to whoever hasn't signed in: add its route after `protect`."))
        h2 { "Light and dark" }
        (text("Give each color its two values with `light-dark()`: the page follows the system, or what each \
            person chooses with [`ThemeButton`]. With only one value, it is the same in both."))
        h2 { "Letters" }
        (text("`--font-text`, `--font-headings` and `--font-code` are lists of typefaces, as in `font-family`. \
            A typeface of your own must come from your server, with `@font-face`: the page loads nothing \
            from others."))
        h2 { "Two examples" }
        (code::plain(themes::WARM, "Warm"))
        (code::plain(themes::COMPACT, "Compact"))
        h2 { "Check that it can be read" }
        (text("The colors of Zingy, and the ones of these two, meet WCAG AA in light and in dark: 4.5 for \
            texts, and 3 for the edge of the fields and the focus. After changing them, check yours. The \
            ones of the charts must also be told apart with color blindness."))
        h2 { "All of them" }
        (code::plain(include_str!("../../zingy/examples/theme.css"), "theme.css"))
    }
}

fn appearance() -> Html {
    html! {
        p { "To change the colors, the letters and the spacing, see " a href="/docs/theme" { "Colors and typeface" } "." }
        h2 { "Your styles" }
        (text("The page doesn't accept styles or scripts written inside the HTML, so `style=\"…\"` does \
            nothing. Add a class and write it in your style sheet."))
        h2 { "Light and dark" }
        (text("The page follows the system. With [`ThemeButton`], each person can choose."))
    }
}

fn language() -> Html {
    html! {
        (text("What Zingy says by itself is in English: the button to save, a table without rows, what is wrong \
            with a form, the page to sign in. [`set_language`] changes all of it to Spanish. Call it once, first \
            of all in `main`, because what was created before keeps its texts:"))
        (code::rust("#[tokio::main]\nasync fn main() -> std::io::Result<()> {\n    zingy::set_language(Language::Spanish);\n    let routes = Router::new().route(\"/\", get(home));\n    zingy::serve(routes, \"127.0.0.1:3000\").await\n}"))
        h2 { "What changes" }
        ul {
            li { (inline("The texts of every component, also those that only screen readers say.")) }
            li { (inline("The page: `lang`, the menu, what is asked before losing changes and what appears when an action fails.")) }
            li { (inline("The errors of [`Fields`] and of [`WebError`], and the pages and the emails of [`Accounts`].")) }
            li { (inline("In an [`Excel`] file, the name of the sheet, `Yes` and `No`, and what is said if there are too many rows.")) }
            li { "The names of the months and of the days, and the decimals of the numbers that a component writes: 1,5 MB." }
        }
        (text("What you write is yours, and stays as it is: the titles, the labels, and any text that you change \
            in a component. The log stays in English, and so do the errors for whoever programs."))
        h2 { "Dates and amounts" }
        (text("In English, dates, times and how long is left are shown in the language of whoever is looking, \
            with their format. If you choose Spanish, they are in Spanish for everybody, and as they are written \
            in the country of whoever has their browser in Spanish."))
        (text("The separators of a [`MoneyField`] are always the ones of their browser, because they aren't the \
            same in Chile and in Mexico. The browser also has its own words, which a page can't change: the \
            button to choose a file, the calendar of a date and what it says about a field that is required."))
        h2 { "In words of your own" }
        (text("Each component has methods for its texts, such as `Table::empty_text`. They also win over the \
            language. For the rest there are [`ErrorTexts`], [`FormTexts`] and [`AccountTexts`]. With all of \
            them, a page can be in a language that Zingy doesn't know:"))
        (snippet("fn in_french("))
    }
}

/// The one of the demo, in `deploy/`, has more limits.
const SERVICE: &str = "\
[Unit]
Description=Tasks
After=network-online.target postgresql.service
Wants=network-online.target

[Service]
ExecStart=/opt/tasks/tasks
EnvironmentFile=/etc/tasks.env
Restart=always
RestartSec=5
# Each page that listens for changes keeps a connection. The usual limit is 1024.
LimitNOFILE=65536
# A user of its own, which can't write in any folder.
DynamicUser=yes
ProtectSystem=strict
ProtectHome=yes
PrivateDevices=yes
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
SystemCallFilter=@system-service

[Install]
WantedBy=multi-user.target";

fn deploying() -> Html {
    html! {
        (text("Your application is a single program, with the styles and the scripts inside. It only listens on \
            its own computer, and a proxy in front receives everybody with HTTPS. Without HTTPS, browsers don't \
            keep the session, so nobody could sign in.\n\nThese steps are for what this creates, on a server with \
            Ubuntu 24.04:"))
        (code::plain("cargo zingy new tasks --database postgres --accounts", "Terminal"))
        (text("With another name, change `tasks` in all of them."))
        h2 { "Build it" }
        (text("On the same system as the server, or on an older one. The headers of OpenSSL and the compiler are only \
            for this. The server doesn't need them, and it doesn't need Rust:"))
        (code::plain("sudo apt install build-essential pkg-config libssl-dev\ncargo build --release", "Terminal"))
        (text("Take `target/release/tasks` to the server, with your `.env`. What follows is done there."))
        h2 { "The database" }
        (text("With a user that is only for this application. The first line asks for its password:"))
        (code::plain("sudo apt install postgresql\nsudo -u postgres createuser --pwprompt tasks\nsudo -u postgres createdb --owner=tasks --encoding=UTF8 --template=template0 tasks", "Terminal"))
        h2 { "The settings" }
        (text("Only the administrator of the server can read them:"))
        (code::plain("sudo install -D tasks /opt/tasks/tasks\nsudo install -m 600 .env /etc/tasks.env\nsudo nano /etc/tasks.env", "Terminal"))
        (Table::new(["Variable", "What it is there"])
            .row([html! { code { "DATABASE_URL" } }, html! { "The new user and password: " code { "'postgres://tasks:password@127.0.0.1:5432/tasks'" } }])
            .row([html! { code { "ADDRESS" } }, html! { "Where people open it, such as " code { "'https://tasks.example.com'" } }])
            .row([html! { code { "SMTP_*" } }, html! { "Your mail server. " a href="/docs/emails" { "Emails" } " explains them" }]))
        p {}
        (text("If the database is on another computer, add `?sslmode=verify-full` to its address. Otherwise, the \
            connection may not be encrypted, and nobody checks who answers."))
        h2 { "The service" }
        (text("It starts with the server, and starts again if it fails. Write it in \
            `/etc/systemd/system/tasks.service`:"))
        (code::plain(SERVICE, "tasks.service"))
        (code::plain("sudo systemctl daemon-reload\nsudo systemctl enable --now tasks\nsudo journalctl -u tasks", "Terminal"))
        (text("The last one shows the log. It has the link to create the first account, which works once the proxy \
            is ready. It is for 24 hours, and each time that the application starts there is another."))
        h2 { "The proxy" }
        (text("Caddy gets the certificate and renews it on its own. The name must already lead to the server, \
            with ports 80 and 443 open. After `sudo apt install caddy`, write this in `/etc/caddy/Caddyfile`, in \
            place of what it has, and run `sudo systemctl reload caddy`:"))
        (code::plain("tasks.example.com {\n\tencode zstd gzip {\n\t\tmatch header Content-Type text/html*\n\t}\n\treverse_proxy 127.0.0.1:3000\n}", "Caddyfile"))
        p {
            "The " a href={ (REPOSITORY) "/tree/main/deploy" } { "files of the demo" } " have the ones for nginx and IIS, for a \
            server that can't be reached from the internet, and how to keep the links to choose a password out of the log of the proxy."
        }
        (text("Never open port 3000 to others. The application only believes the address of each person, which limits \
            the attempts to sign in, when a proxy on its same computer says it."))
        h2 { "A new version" }
        (code::plain("sudo cp /opt/tasks/tasks /opt/tasks/tasks.before\nsudo install tasks /opt/tasks/tasks\nsudo systemctl restart tasks", "Terminal"))
        (text("The requests in progress finish first, and nobody has to sign in again. To go back, put the other one \
            in its place and restart it. The tables stay as the new one left them, so in a new version only add \
            columns and tables, and remove the old ones in a later version."))
        h2 { "Backups" }
        (text("Everything is in the database: the tasks, the accounts and the emails that wait. Make a copy every \
            night, take it to another computer and try to restore it before you need it:"))
        (code::plain("sudo -u postgres pg_dump --format=custom tasks > tasks.dump\n\n# On another computer, with the same user and an empty database:\nsudo -u postgres pg_restore --exit-on-error --dbname=tasks < tasks.dump", "Terminal"))
        (text("Keep `/etc/tasks.env` too, somewhere safe. And start the copy without `SMTP_HOST`, or it will send \
            again the emails that were waiting."))
        h2 { "Watching it" }
        (text("[`Metrics`] says how many requests there are, how long they take, how many fail and how many \
            connections of the database are in use. They are in `/metrics`, for Prometheus or whatever reads \
            its format, and only for whoever has the token:"))
        (code::rust("let metrics = Metrics::new(std::env::var(\"METRICS_TOKEN\")?).database(&db);\nlet routes = metrics.measuring(routes).merge(metrics.routes());"))
        (text("The token is a random text, such as the one of `openssl rand -hex 32`. Add yours with `gauge`, such \
            as how many orders wait. With several copies, ask each one, and not the proxy."))
        h2 { "Several on the same server" }
        (text("Each one needs its own port. It is in `src/main.rs`, in the call to `zingy::serve`, and in the Caddyfile."))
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
            li { "The connections that say nothing are closed, so that they don't take the place of others." }
        }
        h2 { "People who sign in" }
        p { "The chapter " a href="/docs/accounts" { "Accounts" } " has them ready, with their pages." }
        (text("If you prefer to keep them your own way, the module `auth` has the pieces: passwords with \
            Argon2id, random tokens, session cookies and a limit on attempts."))
        ul {
            @for name in ["hash_password", "verify_password", "random_token", "token_digest"] {
                @if crate::api::find(name).is_some() { li { a href={ "/api/" (slug(name)) } { code { "auth::" (name) } } } }
            }
        }
        p { a href={ (REPOSITORY) "/blob/main/demo/src/account.rs" } { "account.rs, in the demo" } ", puts them together." }
        h2 { "Files that people send" }
        (text("[`Antivirus`] looks for viruses in them, with the ClamAV of your server. In Ubuntu, install it with \
            `sudo apt install clamav-daemon`. Ask it before keeping each file:"))
        (code::rust("let antivirus = Antivirus::new(\"/run/clamav/clamd.ctl\");\nif let Scan::Virus(name) = antivirus.scan(&file).await? {\n    // Tell them, and don't keep it.\n}"))
        (text("It only finds what it knows. So send files back always as a download, with `Content-Disposition: \
            attachment`: opened as a page of yours, one could act as whoever opens it."))
        h2 { "What your application must do" }
        ul {
            li { "Check who is asking in every address, also in those that only answer a part of a page." }
            li { "Check everything that arrives. A field with a maximum in the browser can be sent without it." }
            li { "Pass values to the database as parameters, never inside the text of the query." }
            li { "Be behind a proxy with HTTPS. " a href="/docs/deploying" { "Deploying" } " has the steps." }
        }
    }
}

fn copies() -> Html {
    let shared = |what: &str, how: &str| [html! { (inline(what)) }, html! { (inline(how)) }];
    html! {
        (text("One copy is enough for most applications. With two, on one computer or on several, one goes on \
            while the other is updated or fails. They need the same database, and a proxy in front that shares \
            the requests out between them."))
        h2 { "What to turn on" }
        (text("Two things are kept in the memory of each copy unless you ask for them in the database, where all \
            the copies find them. Each one makes its own table when you call its `prepare`:"))
        (code::rust("let accounts = Accounts::new(db.clone(), site, address).share_limits();\naccounts.prepare().await?;\nlet live = Live::shared(db);\nlive.prepare().await?;"))
        ul {
            li { (inline("[`Live`]: what someone changes reaches the pages of the other copies in about a \
                second. While a copy has pages open, it asks the database one small question each second, \
                the same for one page as for a thousand.")) }
            li { (inline("The limits on attempts of [`Accounts`]. Without it, whoever is guessing a password has \
                as many attempts in each copy. For your own limits, use `SharedAttempts` instead of \
                [`Attempts`]. If the database doesn't answer, nobody can try.")) }
        }
        p { a href={ (REPOSITORY) "/blob/main/examples/src/bin/copies.rs" } { "copies.rs, in the examples" } ", has both in a whole application." }
        h2 { "What is shared, and what isn't" }
        (Table::new(["What", "With several copies"])
            .row(shared("Accounts, sessions and links", "In the database. Whoever signs in with one copy has signed in with all."))
            .row(shared("The link of the first account", "Each copy that starts makes a new one, and only the last one works. Start one first, or use the last one that they write."))
            .row(shared("[`Jobs`] and the emails they send", "In the database. Each job is done by one copy, and what is repeated isn't repeated in each one."))
            .row(shared("[`Migrations`]", "One copy applies them while the others wait."))
            .row(shared("`Live::new` and `Attempts::new`", "In the memory of each copy."))
            .row(shared("How many passwords are checked at once", "Four in each copy: it protects the memory of its own process."))
            .row(shared("What your application keeps in a `static`, in its state or in a file", "Only in that copy. Keep it in the database, or in a folder that all of them can reach."))
            .row(shared("Tasks of yours with `tokio::spawn` and a pause", "Each copy does them. Use `Jobs::every`, or mark in the database what is already done."))
        )
        p {}
        h2 { "The proxy" }
        (text("Each request can go to any copy, also the ones of the same person: they don't need to be sticky. \
            The page that listens for changes keeps one request open. If its copy closes, the browser asks \
            again, reaches another one, and reloads only what has changed meanwhile.\n\nIf a \
            copy is closed, the proxy has to try another. nginx does it by itself with the servers of an \
            `upstream`. Caddy only with `lb_try_duration 5s` inside its `reverse_proxy`: without it, some \
            requests fail, and the pages take a minute to listen again. Neither repeats what changes \
            something if a copy had already received it.\n\nThe limits on attempts count the address of whoever asks, and [`ClientIp`] only \
            believes a proxy on the same computer. With the proxy on another one, everybody has its address and \
            shares the limit: put a proxy on each computer, next to its copies, that receives the address."))
        h2 { "Updating without a pause" }
        ol {
            li { "Close one copy, as systemd or Docker do: it finishes what it is answering, and the pages that listened go to another one." }
            li { "Start its new version. It applies its migrations before it answers." }
            li { "When it answers, do the same with the next one." }
        }
        p {}
        (text("Meanwhile, the previous version works with the tables of the new one. So a migration can add a \
            table, or a column that can be empty or has a default value, but not remove or rename what the \
            previous version uses. Do that in the next update, when nobody uses it. The same goes for what a \
            job keeps: a copy leaves alone the jobs whose name it doesn't know, but one that it knows and can't \
            read fails at once."))
    }
}

# Zingy

[![Check](https://github.com/Astralroth/zingy/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/Astralroth/zingy/actions/workflows/check.yml)
[![Databases](https://github.com/Astralroth/zingy/actions/workflows/databases.yml/badge.svg?branch=main)](https://github.com/Astralroth/zingy/actions/workflows/databases.yml)
[![crates.io](https://img.shields.io/crates/v/zingy)](https://crates.io/crates/zingy)

Server-rendered web components with Axum, Maud and htmx. No WebAssembly, and with
[the database you want](#works-with-your-database).

**[See it working](https://astralroth.github.io/zingy/)**: the guide, every component with its code, and the API.

![The list of requests of the demo](docs/images/requests.png)

<details>
<summary>More pictures: a board in dark mode, and some components</summary>

![The board of the demo, in dark mode](docs/images/board.png)
![Key figures and an organization chart](docs/images/components.png)

</details>

To begin an application of your own, ready to run:

```sh
cargo install cargo-zingy
cargo zingy new tasks                        # everything in memory
cargo zingy new tasks --database postgres    # or mysql, or sqlserver
cargo zingy new tasks --database postgres --accounts    # and people who sign in
```

In one that you already have, `cargo add zingy`. [docs.rs](https://docs.rs/zingy) has the reference. In
this repository:

- `zingy/`: the library.
- `cargo-zingy/`: the command that creates a project.
- `site/`: the site that presents Zingy, with its guide, an example of each component and the API.
- `load/`: how many people the demo can attend at once.
- `dev/`: `cargo dev`, to see each change as soon as it is saved.
- `demo/`: where to try everything together: an application to handle requests and customers, with its data in memory, in
  SQL Server, in PostgreSQL or in MySQL.
- `examples/`: the same small application in SQL Server, PostgreSQL and MySQL, and others with accounts and emails.

```sh
cargo run -p site          # http://127.0.0.1:3001
cargo run -p demo          # http://127.0.0.1:3000 (change the port with PORT)
cargo dev                  # the same, and starts again after each change
cargo dev site             # so does the site
cargo test --workspace
```

With `cargo dev`, the pages that are open reload on their own. If something doesn't build,
the previous version goes on. With the data in memory, every restart begins from scratch,
accounts included: use a database to stay signed in.

If this folder is synced (OneDrive, Dropbox) or Windows reports `LNK1104` because the
path is too long, set `CARGO_TARGET_DIR` to a short folder outside it.

[ROADMAP.md](ROADMAP.md) has what comes next. To take part, see
[CONTRIBUTING.md](CONTRIBUTING.md); for a security problem, [SECURITY.md](SECURITY.md).

## Usage

```rust
use zingy::prelude::*;

html! {
    (Field::new("email", "Email").kind("email").required())
    (Button::new("New").tone(Tone::Primary).hx(Hx::get("/customers/new").target("#modal")))
}
```

## Works with your database

Zingy works without a database and with any one: you make the connection and write the queries, with
the Rust library you prefer. It is not an ORM. For PostgreSQL, MySQL and SQL Server it can also apply
your migrations when the application starts, with `Migrations` and the feature `postgres`, `mysql` or
`sqlserver`.

These examples are the same list of tasks. The page, the form and the answers are in
[one file](examples/src/lib.rs) that they share; only the queries change:

| Database | Library | Example | Tested with |
|---|---|---|---|
| SQL Server | `mssql-rs` | [sqlserver.rs](examples/src/bin/sqlserver.rs) | 2022 |
| PostgreSQL | `sqlx` | [postgres.rs](examples/src/bin/postgres.rs) | 18 |
| MySQL | `sqlx` | [mysql.rs](examples/src/bin/mysql.rs) | 8.4 |

To try one, with an empty database:

```sh
DATABASE_URL=postgres://user:password@127.0.0.1/tasks cargo run -p examples --bin postgres
DATABASE_URL=mysql://user:password@127.0.0.1/tasks cargo run -p examples --bin mysql
```

Two parts of Zingy keep something in those three databases, in tables of their own: `Accounts` (who can
sign in, their sessions and their pages) with the feature `accounts`, and `Jobs` (work in the
background that survives a restart) with the feature `jobs`. [An example](examples/src/bin/accounts.rs)
has people who sign in, with roles:

```sh
DATABASE_URL=postgres://user:password@127.0.0.1/tasks cargo run -p examples --bin accounts
```

In PowerShell, set the variable first: `$env:DATABASE_URL = 'postgres://…'`. SQL Server has its own
variables, which its file explains. After each push to `main`, GitHub runs the three.

`Mailer`, with the feature `mail`, sends emails through your mail server and needs no database.
[Its example](examples/src/bin/emails.rs) sends one, to check the settings:

```sh
SMTP_HOST=smtp.example.com SMTP_FROM=tasks@example.com cargo run -p examples --bin emails -- ana@example.com
```

Your colors, typeface and spacing go in one short file: copy [theme.css](zingy/examples/theme.css), or
try two themes in [the guide](https://astralroth.github.io/zingy/docs/theme).

[docs/performance.md](docs/performance.md) says how many people it can attend at once, and how to measure
it.

Excel files need the feature `excel`. [Their example](examples/src/bin/excel.rs) needs no database:
`cargo run -p examples --bin excel`.

## Testing your application

With the feature `testing`, only in `[dev-dependencies]`, `zingy::testing::TestApp` asks your routes
as a browser would, without a network, and checks what they answer.

## Database of the demo

The demo works with SQL Server, through Microsoft's `mssql-rs` driver, and with PostgreSQL and
MySQL, through `sqlx`, checked with versions 18 and 8.4. MariaDB doesn't work. Copy `.env.example` to `.env`, adjust it and
run `cargo run -p demo` from this folder. The tables are created on startup, from
`demo/migrations/` for SQL Server, `demo/migrations/postgres/` for PostgreSQL and
`demo/migrations/mysql/` for MySQL.

| Variable | Use | Default |
|---|---|---|
| `DB_ENGINE` | `sqlserver`, `postgres` or `mysql` | `sqlserver` |
| `DB_HOST` | `server` or, in SQL Server, also `server\Instance`, `.\Instance` (this computer, by shared memory; its name works too) or `(localdb)\Instance` | None: data in memory |
| `DB_PORT` | TCP port. On this computer, setting it makes SQL Server use the network | `1433`, `5432` or `3306` |
| `DB_NAME` | Database. Created automatically only on this computer (for SQL Server, with shared memory or LocalDB) | `zingy_demo` |
| `DB_USER`, `DB_PASSWORD` | Login. PostgreSQL and MySQL always need it | In SQL Server, the Windows account |
| `SAMPLE_DATA` | `true` adds made-up customers to a new database | `false` |
| `DB_TRUST_CERT` | `true` accepts an unverified certificate. Development only | `false` |

These run the same checks in a temporary database of each one:

- `cargo test -p demo -- --ignored sql_server`: on LocalDB or on the server in `TEST_DB_HOST`.
  With `TEST_DB_PASSWORD`, they sign in as `sa` instead of with the Windows account.
- `cargo test -p demo -- --ignored postgres`: on this computer, as `postgres` with
  `TEST_PG_PASSWORD`, and on port `TEST_PG_PORT` if it isn't 5432.
- `cargo test -p demo -- --ignored mysql`: on this computer, as `root` with `TEST_MYSQL_PASSWORD`,
  and on port `TEST_MYSQL_PORT` if it isn't 3306.

After each push to `main`, GitHub runs every check on Linux, with the three databases, and the tests on
Windows too: `.github/workflows/check.yml`.

If the build runs out of memory, limit it with `cargo build -j 2`.

## Signing in

When there are no accounts, the demo prints a link to create the first one. It only works
once and changes every time the application starts.

The demo began before `Accounts`, and keeps its own tables. `zingy::auth` has the building blocks: Argon2id passwords, session cookies and a limit on
attempts. `demo/src/account.rs` puts them together. Sessions last 12 hours, and the database
only keeps a digest of each one. In their account, each person can close the ones they have open
elsewhere.

Administrators add people in *Users* and send them a link to choose their password. It works
once, for 24 hours. There are three roles, and each includes the previous one: viewers
make requests and follow their own, editors handle everyone's and change customers, and
administrators manage users and the categories of the requests, and see in *Activity* who
changed customers, categories, users and passwords, or deleted requests.

*Summary* shows editors what is pending. The calendar has what is
pending on the day it is needed, and the board has a column for each state, where editors can
move requests. The list of requests can be saved as an Excel file, with
the filters in use and only what each person can see.

If no administrator can sign in, whoever manages the server can create a link with
`cargo run -p demo -- reset-password EMAIL`. Set `PUBLIC_URL` so that links have the right
address.

The cookie is only sent over HTTPS, except on `localhost`. In development, open the
application at `http://localhost:3000`. In production, put it behind a proxy with HTTPS.

## Emails

With a mail server in the `SMTP_*` variables of `.env.example`, editors and administrators
get an email for each new request, and whoever made or has a request gets one when it is
changed or commented on. Nobody gets one about what they did themselves. The day before a
request is needed, whoever has it gets a reminder; if nobody does, every editor. Each person
chooses in their account which of these they want.

`cargo run -p demo -- test-email ADDRESS` sends one to check the settings. They are sent in
the background with `zingy::Mailer`. With a database, `zingy::Jobs` keeps the ones that are
waiting in the table `zingy_jobs`, so they survive a restart. If the mail server fails, each one
is tried up to six times in some seven hours. After that it stays in the table as failed, and
the log says why. Rarely, one can arrive twice: if the application closes just while sending it.

With the sample data in memory, each one is tried up to three times, and closing the application
discards what is left after a few seconds. Password links are never sent by email:
administrators deliver them.

## Attached files

Requests can have up to 20 files of 10 MB. They are kept in the database, so backups include
them: consider how much it can grow (SQL Server Express has a limit per database). Browsers
always download them instead of opening them. They are not scanned for viruses.

## Deployment

See [deploy/README.md](deploy/README.md) to run it on an internal network, on the internet or
both. The guide has a chapter, [Deploying](https://astralroth.github.io/zingy/docs/deploying), for the
projects that `cargo zingy new` creates.

## Operation

`/health` returns 200, or 503 if the database doesn't respond. Requests and errors are logged
to the standard error output or, with `LOG_DIR`, to a file per day that is deleted after 30
days, without what follows `?` in the address, since it can hold
secrets. A proxy in front of the application should leave it out of its logs too.

With `METRICS_TOKEN`, `/metrics` has figures for Prometheus: requests, how long they take, errors and
connections of the database.

With `CLAMAV`, the files that people attach go through [ClamAV](https://www.clamav.net) before
they are kept.

## Live updates

What someone changes appears in the lists that other people have open. `Live` sends the names of
the events in `Actions` to every page, and each one asks again for what it shows, so nobody sees
more than they should. It waits while someone is typing or choosing rows, and pages in hidden
tabs catch up when they are shown again. `Live::new` only reaches people who use the same process.
With `Live::shared`, as in the demo when it has a database, it also reaches the other copies of the
application.

## Creating a project

`cargo run -p zingy --example tasks` starts the smallest application, in a single file.
[docs/new-project.md](docs/new-project.md) uses it to begin your own.

## Creating a screen

[docs/new-screen.md](docs/new-screen.md) adds one to the demo step by step, from the table to
the tests.

## Components

| For | Components |
|---|---|
| Forms | `HxForm`, `Wizard` (a form in steps), `Field` (with hint and suggestions), `TextArea` (with a counter), `NumberField`, `MoneyField`, `Slider`, `Rating`, `DateRange`, `TimeRange`, `DateTimeField`, `DurationField`, `CodeField`, `MaskedField` (phones, codes and the Chilean RUT), `TagsField`, `SignatureField`, `PasswordStrength`, `RepeatedFields`, `InlineEdit`, `EditableTable` (many rows at once), `Select`, `Autocomplete` (of one or several), `RadioGroup` (also as buttons), `ColorChoice`, `CheckboxGroup`, `ChoiceGrid`, `TransferList`, `SortableList`, `Checkbox` (also as a switch), `FileField`, `SearchBox` |
| Data | `Table` (sortable, with groups, totals and columns to choose), `Pagination`, `ActiveFilters`, `Facets` (filters with how many there are of each), `LoadMore`, `Comparison` (plans or products side by side), `PivotTable` (amounts crossed by two fields), `TreeTable` (rows inside rows), `KeyFigures` (with their change and their target), `DescriptionList`, `Stats`, `Bars`, `Columns`, `LineChart`, `Sparkline`, `Donut`, `StackedBars`, `StackedColumns`, `Funnel`, `ScatterChart`, `Treemap`, `OrgChart` (who depends on whom), `Flow` (the steps of a process), `Heatmap`, `Gauge`, `Calendar`, `Schedule`, `Gantt`, `Board`, `Timeline`, `Diff`, `LinkedText`, `FormattedText` (a small part of Markdown), `ReadMore`, `FileList`, `FaqList` (questions with a search), `Conversation`, `CodeBlock`, `PictureLink`, `Gallery`, `BeforeAfter`, `Carousel`, `PrintSheet` (an order or a receipt), `Steps`, `Progress`, `Badge`, `StatusDot`, `Avatar`, `AvatarGroup`, `PersonCard`, `LocalTime` (also as "3 hours ago"), `Countdown`, `EmptyState` |
| Structure | `Card`, `Tabs`, `Details`, `Accordion`, `Tree`, `SideNav`, `SplitView`, `Modal` (also at the side), `Breadcrumbs`, `PageIndex`, `BackToTop`, `Lazy`, `Site::quick_search` (Ctrl+K) |
| Actions and messages | `Button`, `SplitButton`, `Menu`, `Shortcuts`, `Help`, `CopyText`, `Hx::confirm`, `ThemeButton`, `Alert` (also closable), `Banner`, `NotificationBell`, `Tour`, `Checklist`, `TodoList` (tasks to tick), `VoteButtons` (yes or no, or a like), `Actions::toast` |

With `Fields`, a form is declared once: from there come the form to fill in, what was sent with its
type, and the same form with its errors.

[The site](https://astralroth.github.io/zingy/components) has a page for each one, and [docs/components.md](docs/components.md) puts them to work
together. The demo has them all on one page, `/components`, to try them out. `Lazy` requests a slow part of a page once the rest
is on screen:

```rust
html! { (Card::new(Lazy::new("/reports/sales").to_html()).title("Sales")) }
```

## Creating a component

Implement `ToHtml` and you can insert it in `html!` with `(Greeting("Ana".into()))`:

```rust
struct Greeting(String);

impl maud::ToHtml for Greeting {
    fn append_html_to(&self, output: &mut maud::Output) {
        output.push(html! { p.greeting { "Hello, " (self.0) } });
    }
}
```

## Other languages

Zingy speaks English. For Spanish, call `zingy::set_language(zingy::Language::Spanish)` first of all
in `main`. For another language, or other words, change them one by one:

- What `Fields` says about what is wrong: `FormTexts`, with `Fields::texts`.
- `Site`: `lang`, `menu_text`, `skip_text`, `quick_search_text`, `cancel_text`, `discard_texts` and `error_texts`.
- Forms: `Field::reveal_texts`, `NumberField::texts`, `MoneyField::invalid_text`, `Rating::texts`, `DateRange::texts`, `TimeRange::texts`, `TimeRange::notes`, `DurationField::texts`, `MaskedField::hint`, `TagsField::hint`, `TagsField::texts`, `SignatureField::texts`, `RepeatedFields::texts`, `EditableTable::texts`, `EditableTable::empty_text`, `SortableList::texts`, `ChoiceGrid::all_text`, `TransferList::titles`, `TransferList::texts`, `Wizard::texts`, `PasswordStrength::texts`, `InlineEdit::save_text`, `HxForm::save_text`, `HxForm::cancel_text`, `HxForm::sending_text`,
  `Autocomplete::remove_text`, `Options::empty_text` and `SearchBox::label`.
- Lists: `Table::empty_text`, `ActiveFilters::texts`, `Facets::label`, `Facets::texts`, `Comparison::texts`, `PivotTable::total_text`, `PivotTable::empty_text`, `TreeTable::level_text`, `TreeTable::empty_text`, `KeyFigures::texts`, `LoadMore::text`, `Selection::texts`, `Pagination::texts` and `Pagination::label`.
- Charts: `LineChart::texts`, `Heatmap::texts`, `Donut::other_text`, `Sparkline::texts`, `StackedBars::texts`, `StackedColumns::texts`, `StackedColumns::other_text`, `Funnel::texts`, `ScatterChart::texts`, `ScatterChart::other_text`, `Treemap::texts`, `Treemap::other_text`, `OrgChart::depends_text`, `Flow::texts` and `Gauge::texts`.
- `Calendar`: `title`, `weekdays`, `texts` and `empty_text`.
- `Schedule::empty_text`, and `Gantt`: `today_text`, `months` and `empty_text`.
- The rest: `Modal::close_label`, `Alert::close_label`, `Banner::close_label`, `SplitView::texts`, `PictureLink::close_label`, `Gallery::texts`, `Gallery::close_label`, `BeforeAfter::texts`, `Carousel::texts`, `PrintSheet::columns`, `PrintSheet::print_text`, `CodeBlock::texts`, `ReadMore::texts`, `Conversation::you_text`, `Breadcrumbs::label`, `Lazy::texts`, `CopyText::texts`, `Countdown::over`,
  `ThemeButton::label`, `SplitButton::label`, `BackToTop::label`, `Shortcuts::texts`, `Shortcuts::close_label`,
  `NotificationBell::texts`, `NotificationBell::loading_texts`, `Notice::unread_text`, `Tour::label`, `Tour::texts`, `Tour::close_label`, `Checklist::texts`, `Checklist::close_label`,
  `TodoList::texts`, `TodoList::add_texts`, `TodoItem::delete_text`, `FaqList::texts` and `VoteButtons::texts`.

## Security

`zingy::serve` and `zingy::mount` block write requests coming from other sites (CSRF) and
add a CSP that forbids inline scripts and styles. Behind a proxy, keep the original `Host`
header.

Not included: HTTPS, which the proxy in `deploy/` adds.

## License

Under the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT),
whichever you prefer. `zingy/assets/htmx.min.js` is [htmx](https://htmx.org), under its own
license, 0BSD.

Unless you say otherwise, whatever you contribute to Zingy on purpose is under both licenses, as
the Apache one defines it, without other terms or conditions.

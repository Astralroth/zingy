mod account;
mod activity;
mod categories;
mod customers;
mod data;
mod find;
mod outbox;
mod requests;
#[cfg(test)]
mod tests;
mod users;

use axum::{
    Extension, Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post, put},
};
use data::{Database, Role, Settings, User};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tracing::level_filters::LevelFilter;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{filter::Targets, prelude::*};
use zingy::{Antivirus, Email, Live, Mailer, Metrics, mail::MailSettings, prelude::*};

#[derive(Clone)]
struct AppState {
    db: Database,
    limits: account::Limits,
    /// Keeps the lists of other people up to date.
    live: Live,
    /// Address people use to open the application, for the links sent to them.
    public_url: Arc<str>,
    /// Looks at the files before keeping them. `None` if there isn't one.
    antivirus: Option<Antivirus>,
    /// `None` if there is no mail server.
    outbox: Option<outbox::Outbox>,
}

impl AppState {
    /// Menu and sign-out button for whoever has signed in.
    fn site(&self, user: &User) -> Site {
        let site = Site::new("Zingy").live("/live").quick_search("/find");
        let links = find::pages(user.role).into_iter();
        let site = links.fold(site, |site, (text, url)| site.link(text, url));
        site.account(html! {
            (ThemeButton::new())
            a href="/account" { (user.name) }
            (Button::new("Sign out").hx(Hx::post("/logout")))
        })
    }
}

impl AppState {
    /// Creates the tables that the limits and the live updates need.
    async fn prepare(&self) -> Result<(), WebError> {
        self.limits.prepare().await?;
        self.live.prepare().await
    }

    /// With a database, the limits and the live updates are the ones of all the copies of the
    /// application that use it.
    fn new(db: Database, public_url: &str) -> Self {
        let shared = db.for_zingy();
        Self {
            db,
            limits: account::Limits::new(shared.clone()),
            live: shared.map_or_else(Live::new, Live::shared),
            public_url: public_url.trim_end_matches('/').into(),
            antivirus: None,
            outbox: None,
        }
    }
}

fn routes(state: AppState) -> Router {
    let live = state.live.clone();
    let login = middleware::from_fn_with_state(state.clone(), account::require_login);
    let routes = Router::new()
        .route("/", get(async || Redirect::to("/requests")))
        .route(
            "/live",
            get(async |State(state): State<AppState>| state.live.listen()),
        )
        .route("/find", get(find::options))
        .route("/components", get(components))
        .route("/components/slow", get(slow_component))
        .route("/components/more", get(more_component))
        .route("/components/side", get(side_component))
        .route("/components/party", post(party))
        .route("/components/regions", get(regions))
        .route("/components/notices", get(notices).post(add_notice))
        .route("/components/orders", get(orders))
        .route("/components/prices", post(prices))
        .route("/components/facets", get(facets))
        .route("/components/tasks", post(add_task))
        .route(
            "/components/tasks/{number}",
            put(tick_task).delete(delete_task),
        )
        .route("/components/useful", post(vote_useful))
        .route("/components/like", post(vote_like))
        .merge(account::routes())
        .merge(account::only(
            Role::Admin,
            users::routes()
                .merge(categories::routes())
                .merge(activity::routes()),
        ))
        .merge(customers::routes())
        .merge(requests::routes())
        // Only the routes above this line require signing in.
        .route_layer(login)
        .merge(account::public_routes())
        .route("/health", get(health))
        .with_state(state);
    live.announcing(routes)
}

/// Logs to the standard error output or, with `LOG_DIR`, to a file per day in
/// that folder. The libraries only log errors: the database driver is very detailed.
fn start_log() -> Result<(), Box<dyn std::error::Error>> {
    let ours = Targets::new()
        .with_default(LevelFilter::ERROR)
        .with_targets([("zingy", LevelFilter::INFO), ("demo", LevelFilter::INFO)]);
    let layer = tracing_subscriber::fmt::layer().with_target(false);
    let log = tracing_subscriber::registry().with(ours);
    match std::env::var("LOG_DIR").ok().filter(|v| !v.is_empty()) {
        Some(folder) => {
            std::fs::create_dir_all(&folder).map_err(|e| format!("can't create {folder}: {e}"))?;
            let files = RollingFileAppender::builder()
                .rotation(Rotation::DAILY)
                .filename_prefix("zingy")
                .filename_suffix("log")
                .max_log_files(30)
                .build(&folder)
                .map_err(|e| format!("can't log to {folder}: {e}"))?;
            log.with(layer.with_ansi(false).with_writer(files)).init();
        }
        None => log.with(layer.with_writer(std::io::stderr)).init(),
    }
    // By default they only go to the console, which a service doesn't have.
    std::panic::set_hook(Box::new(|panic| tracing::error!("{panic}")));
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let env_file = dotenvy::dotenv();
    start_log()?;
    let result = run(env_file).await;
    if let Err(error) = &result {
        // Without a console, the log is the only place to see it.
        tracing::error!("{error}");
    }
    result
}

async fn run(env_file: dotenvy::Result<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
    // The file is optional, but one with mistakes must not be ignored.
    if let Err(error) = env_file
        && !error.not_found()
    {
        return Err(format!("can't read .env: {error}").into());
    }
    let db = match Settings::from_env()? {
        Some(settings) => {
            tracing::info!(
                "Using {}: {} on {}",
                settings.engine.label(),
                settings.database,
                settings.host
            );
            Database::connect(&settings).await?
        }
        None => {
            tracing::info!("Using sample data in memory. Set DB_HOST to use a database.");
            Database::in_memory()
        }
    };
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let public_url =
        std::env::var("PUBLIC_URL").unwrap_or_else(|_| format!("http://localhost:{port}"));
    let mut state = AppState::new(db, &public_url);
    let mail = MailSettings::from_env()?;

    // For whoever manages the server, if no administrator can sign in.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["reset-password", email] => {
            let (user, _) = state
                .db
                .find_login(email)
                .await?
                .ok_or("no user has that email")?;
            println!("{}", account::password_link(&state, user.id).await?);
            return Ok(());
        }
        ["test-email", address] => {
            let email = Email::new(
                address,
                "Zingy: test email",
                "Zingy can send emails with these settings.",
            );
            let settings = mail.ok_or("set SMTP_HOST first")?;
            Mailer::new(&settings)?.send(&email).await?;
            println!("The mail server accepted the email for {address}.");
            return Ok(());
        }
        _ => return Err("usage: demo [reset-password EMAIL | test-email ADDRESS]".into()),
    }

    state.prepare().await?;
    if !state.db.has_users().await? {
        let link = account::setup_link(&state).await?;
        tracing::info!("Create the first account at {link}");
    }
    let mut sending = None;
    if let Some(settings) = &mail {
        tracing::info!("Sending emails through {}", settings.host);
        let outbox = outbox::Outbox::new(&state.db, Mailer::new(settings)?).await?;
        sending = Some(outbox.start());
        state.outbox = Some(outbox);
    }
    if let Some(address) = std::env::var("CLAMAV").ok().filter(|v| !v.is_empty()) {
        let antivirus = Antivirus::new(&address);
        match antivirus.check().await {
            Ok(()) => tracing::info!("Looking for viruses with {address}"),
            // After a restart of the server, it takes a while to be ready.
            Err(error) => tracing::error!("until it answers, no files can be added: {error}"),
        }
        state.antivirus = Some(antivirus);
    }
    // Without a token, nobody can ask for them.
    let token = std::env::var("METRICS_TOKEN").unwrap_or_default();
    let metrics = match token.as_str() {
        "" => None,
        token if token.len() >= 16 && token.bytes().all(|b| b.is_ascii_graphic()) => {
            Some(Metrics::new(token))
        }
        _ => return Err("METRICS_TOKEN needs 16 characters or more, without spaces".into()),
    };
    let reminders = tokio::spawn(requests::reminders::keep_sending(state.clone()));
    let live = state.live.clone();
    let mut routes = routes(state.clone());
    if let Some(mut metrics) = metrics {
        if let Some(db) = state.db.for_zingy() {
            metrics = metrics.database(&db);
        }
        routes = metrics.measuring(routes).merge(metrics.routes());
    }
    let served = zingy::serve(routes, &format!("{host}:{port}")).await;
    reminders.abort();
    live.finish().await;
    if let Some(sending) = sending {
        sending.stop().await;
    }
    Ok(served?)
}

/// For whatever watches the application: fails if the database doesn't respond.
async fn health(State(state): State<AppState>) -> (StatusCode, &'static str) {
    match state.db.ping().await {
        Ok(()) => (StatusCode::OK, "ok"),
        Err(error) => {
            tracing::error!("health check: {error}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

/// Showcase of every component.
fn accounts() -> TreeTable {
    let row = |name, now: u32, before: u32| TreeRow::new(name, [now, before].map(|n| n.to_html()));
    TreeTable::new("Accounts", ["Account", "This year", "Last year"])
        .numeric([1, 2])
        .row(
            row("Assets", 1840, 1615)
                .row(
                    row("Current", 640, 515)
                        .row(
                            row("Cash", 210, 180)
                                .row(row("Santiago office", 150, 130))
                                .row(row("Valparaíso office", 60, 50)),
                        )
                        .row(row("Customers", 430, 335)),
                )
                .row(row("Fixed", 1200, 1100).row(row("Buildings", 1200, 1100)))
                .open(),
        )
        .row(row("Debts", 720, 790).row(row("Suppliers", 720, 790)))
        .row(row("Equity", 1120, 825))
}

async fn components(State(state): State<AppState>, Extension(user): Extension<User>) -> Html {
    let tones = [
        ("Neutral", Tone::Neutral),
        ("Primary", Tone::Primary),
        ("Success", Tone::Success),
        ("Warning", Tone::Warning),
        ("Danger", Tone::Danger),
    ];
    let banner = Banner::new(
        "This is a banner. It goes above the title of the page.",
        Tone::Primary,
    )
    .closable("example-banner");
    state.site(&user).banner(banner).page("Components", "/components", html! {
        (PageIndex::new("On this page"))
        (Card::new(html! {
            div.row {
                @for (text, tone) in tones { (Button::new(text).tone(tone)) }
                (Button::new("Disabled").disabled(true))
            }
        }).title("Buttons"))
        (Card::new(html! {
            div.row { @for (text, tone) in tones { (Badge::new(text, tone)) } }
        }).title("Badges"))
        (Card::new(html! {
            (Alert::new("Your changes were saved.", Tone::Success))
            (Alert::new("Your session expires in 5 minutes.", Tone::Warning))
            (Alert::new("This one can be closed, and it doesn't come back.", Tone::Primary).closable("example"))
        }).title("Alerts"))
        (Card::new(html! {
            (Field::new("example", "Field with an error").value("abc").error(Some("Enter a number.")))
            (Select::new("region", "Region").option("rm", "Metropolitana").option("an", "Antofagasta").value("an"))
            (TextArea::new("notes", "Notes").value("Text on\nseveral lines").max_length(200))
            (Field::new("city", "City").hint("Type one or choose a suggestion.").suggestions(["Antofagasta", "Iquique", "Santiago"]))
            (Field::new("secret", "Password").kind("password").autocomplete("off"))
            (FileField::new("document", "Document").drop_area("Choose it or drop it here."))
            (NumberField::new("copies", "Copies").value(5).range(0..=20).step(5).unit("pages"))
            (Slider::new("volume", "Volume", 0..=100).value(40).step(5).unit("%"))
            (Rating::new("stars", "How was it?").value(4))
            (DateRange::new("first", "last", "Holidays").values("2026-12-24", ""))
            (Autocomplete::new("birthplace", "Region of birth", "/components/regions"))
            (Autocomplete::new("offices", "Regions with an office", "/components/regions").several([(12, "Metropolitana")]))
            (RadioGroup::new("size", "Size").option("s", "Small").option("m", "Medium").option("l", "Large").value("m"))
            (RadioGroup::new("view", "View").option("day", "Day").option("week", "Week").option("month", "Month").value("week").as_buttons())
            (CheckboxGroup::new("day", "Days").option("mon", "Monday", true).option("wed", "Wednesday", false).option("fri", "Friday", true))
            (Checkbox::new("news", "Receive news").checked(true))
            (Checkbox::new("dark", "Quiet hours").switch().checked(true))
        }).title("Fields"))
        (Card::new(Tabs::new("info")
            .panel("Summary", html! { p { "Summary content." } })
            .panel("History", html! { p { "History content." } })
            .to_html()).title("Tabs"))
        (Stats::new().stat("Visits", 1280).note("↑ 12% more than last month", Tone::Success).stat("Sales", "$ 4.2 M").note("↓ 3% less than last month", Tone::Danger).link("Customers", 36, "/customers"))
        (Card::new(html! {
            (Steps::new(["Order", "Payment", "Delivery"], 1))
            (Progress::new("Files used", 7, 20))
        }).title("Steps and progress"))
        (Card::new(Bars::new().bar("Santiago", 42).bar("Antofagasta", 17).link("Iquique", 8, "/customers").to_html())
            .title("Bars"))
        (Card::new(Columns::new("Orders by month").column("Sep", 12).column("Oct", 31).column("Nov", 0).column("Dec", 24).to_html())
            .title("Columns"))
        (Card::new(Heatmap::new("Visits by day and time", ["Morning", "Afternoon", "Night"])
            .row("Fri", [12, 30, 44]).row("Sat", [5, 21, 60]).row("Sun", [0, 9, 14]).to_html()).title("Heatmap"))
        (Card::new((1..=30).fold(LineChart::new("Visits in November"), |chart, day: u64| {
            chart.point(format!("Nov {day}"), 40 + day * 3 + (day * day * 7) % 45)
        }).to_html()).title("Line"))
        (Card::new(Tree::new()
            .branch(html! { "Company" }, Tree::new()
                .branch(html! { "Systems" }, Tree::new()
                    .leaf(html! { a href="/customers" { "Support" } })
                    .leaf(html! { "Development" }), true)
                .branch(html! { "People" }, Tree::new().leaf(html! { "Hiring" }), false)
                .leaf(html! { "Legal" }), true)
            .to_html()).title("Tree"))
        (Card::new(Diff::new("Order two laptops for the new office.", "Order three laptops for the office in Iquique.").to_html())
            .title("What changed"))
        (Card::new(html! {
            p.text { (LinkedText::new("Written by someone: see https://htmx.org/docs/ (or https://maud.lambda.xyz).")) }
        }).title("Links in a text"))
        (Card::new(Donut::new("Orders by area").part("North", 42).part("Center", 31).part("South", 17)
            .part("Islands", 4).part("Abroad", 3).part("Unknown", 2).to_html()).title("Donut"))
        (Card::new(Table::new(["Product", "Last 8 weeks", "This week"])
            .row([html! { "Laptops" }, Sparkline::new("Laptops sold", [4, 6, 5, 9, 8, 12, 11, 15]).to_html(), html! { "15" }])
            .row([html! { "Screens" }, Sparkline::new("Screens sold", [9, 9, 7, 8, 4, 5, 2, 3]).to_html(), html! { "3" }])
            .to_html()).title("Sparklines in a table"))
        (Card::new(StackedBars::new("Orders by area and state", ["Delivered", "On the way", "Late"])
            .row("North", [24, 12, 6]).row("Center", [20, 11, 0]).row("South", [9, 5, 3]).to_html())
            .title("Stacked bars"))
        (Card::new(Table::new(["Item", "Area", "Stock", "Price"])
            .column_choice("components", "Columns")
            .numeric([2, 3])
            .selectable(Selection::new("item").button(Button::new("Order")))
            .group("Furniture")
            .selectable_row(1, "Select the desk", [html! { "Desk" }, html! { "Systems" }, html! { "4" }, html! { "$ 120" }])
            .selectable_row(2, "Select the chair", [html! { "Chair" }, html! { "People" }, html! { "11" }, html! { "$ 45" }])
            .group("Lighting")
            .selectable_row(3, "Select the lamp", [html! { "Lamp" }, html! { "Legal" }, html! { "108" }, html! { "$ 9" }])
            .footer([html! { "Total" }, html! {}, html! { "123" }, html! { "$ 174" }])
            .to_html()).title("Table with groups and totals"))
        (Card::new(RepeatedFields::new("lines", "Products", [("Laptop", "2"), ("Mouse", "5")], |row, (product, quantity)| html! {
            (Field::new("product", "Product").id(format!("{row}-product")).value(product))
            (Field::new("quantity", "Quantity").id(format!("{row}-quantity")).kind("number").value(quantity))
        }).minimum(1).maximum(5).texts("Product", "Add a product", "Remove").to_html()).title("Repeated fields"))
        (Card::new(CodeField::new("code", "Code from your phone").to_html()).title("One-time code"))
        (Card::new(DurationField::new("hours", "minutes", "How long did it take?").value(135).to_html()).title("Duration"))
        (Card::new(html! {
            (AvatarGroup::new(["Ana Rojas", "Luis Soto"]))
            br;
            (AvatarGroup::new(["Ana Rojas", "Luis Soto", "Eva Díaz", "Pedro Vera", "Zoé Paz", "Inés Mora"]).max(3))
        }).title("Several people"))
        (Card::new(html! {
            div.row {
                (StatusDot::new("Offline", Tone::Neutral))
                (StatusDot::new("In a meeting", Tone::Primary))
                (StatusDot::new("Online", Tone::Success))
                (StatusDot::new("Away", Tone::Warning))
                (StatusDot::new("Out of service", Tone::Danger))
            }
            p { "Only the mark: " (StatusDot::new("Online", Tone::Success).compact()) (StatusDot::new("Away", Tone::Warning).compact()) }
        }).title("States"))
        (Card::new(html! {
            p { "This example ends in: " (Countdown::new(after(90)).over("it has ended").event("example-over")) }
            p { "The offer ends in: " (Countdown::new(after(2 * 3600 + 5 * 60))) }
            p { "The next one starts in: " (Countdown::new(after(30 * 86400))) }
        }).title("Time left"))
        (Card::new(html! {
            (PersonCard::new("Ana Rojas").detail("Systems").email("ana@example.com"))
            br;
            (PersonCard::new("Luis Soto").detail("On holiday"))
        }).title("People"))
        (Card::new(SplitButton::new("example-split", Button::new("Save").tone(Tone::Primary))
            .button(Button::new("Save as a draft"))
            .link("See customers", "/customers")
            .to_html()).title("Button with alternatives"))
        (Card::new(html! {
            p { "After going down a screen and a half, a button in the corner comes back up." }
        }).title("Back to top"))
        (Card::new(Shortcuts::new()
            .link("r", "Requests", "/requests")
            .click("t", "Light or dark", ".theme")
            .focus("c", "City", "[name=city]")
            .to_html()).title("Keyboard shortcuts"))
        (Card::new(Gallery::new()
            .picture(drawing("teal"), "A teal circle", drawing("teal"))
            .picture(drawing("orange"), "An orange circle", drawing("orange"))
            .picture(drawing("purple"), "A purple circle", drawing("purple"))
            .picture("/components/missing.png", "One that fails", "/components/missing.png")
            .to_html()).title("Gallery"))
        (Card::new(CodeBlock::new("[server]\nport = 3000\naddress = \"0.0.0.0\"\n\n[mail]\nfrom = \"Zingy, the application that writes to everybody <zingy@example.com>\"")
            .title("settings.toml").highlight(2..=3).to_html()).title("Code"))
        (Card::new(Conversation::new()
            .message(Message::new("Ana Rojas", after(-7200), "The new laptop doesn't turn on."))
            .message(Message::new("Ana Rojas", after(-7100), "The manual is at https://example.com/manual.")
                .extra(html! { a href="/customers" { "invoice.pdf" } }))
            .message(Message::new(&user.name, after(-600), "Did you charge it?").mine(true))
            .message(Message::new("Luis Soto", after(-60), "It was that."))
            .to_html()).title("Conversation"))
        (Card::new(Accordion::new("example-accordion")
            .open_item("When does it arrive?", html! { "Within two days." })
            .item("Can it be returned?", html! { "During the first month." })
            .item("Who pays for sending it back?", html! { "We do." })
            .to_html()).title("Accordion"))
        (Card::new(SideNav::new("Settings")
            .link("Summary", "/components")
            .group("People")
            .counted_link("Customers", "/customers", 36)
            .link("My account", "/account")
            .group("Work")
            .counted_link("Requests", "/requests", 8)
            .current("/components")
            .content(html! { p { "The content of the page goes here. On a narrow screen, the menu goes above it." } })
            .to_html()).title("Menu at the side"))
        (Card::new(orders_view().to_html()).title("List and detail"))
        (Card::new(Banner::new("Maintenance starts in", Tone::Warning)
            .countdown(Countdown::new(after(45 * 60)).over("a moment"))
            .link("What will change?", "/components")
            .to_html()).title("Banner"))
        (Card::new(HxForm::new(Hx::get("/components/side").target("#modal"), SortableList::new("step", "Steps of an order")
            .item(1, "Ask for prices").item(2, "Approve the expense").item(3, "Order it").item(4, "Receive it").to_html())
            .without_cancel().to_html()).title("Items in order"))
        (Card::new(ChoiceGrid::new("permission", "What each role can do", [("admin", "Administrator"), ("editor", "Editor"), ("guest", "Guest")])
            .row("read", "Read").row("edit", "Edit").row("delete", "Delete")
            .chosen([("read", "admin"), ("edit", "admin"), ("delete", "admin"), ("read", "editor"), ("edit", "editor"), ("read", "guest")])
            .disabled([("read", "admin"), ("edit", "admin"), ("delete", "admin")])
            .to_html()).title("Checkboxes by rows and columns"))
        (Card::new(["Ana Rojas", "Eva Díaz", "Inés Mora", "Luis Soto", "Pedro Vera", "Zoé Paz"].iter().zip(1..)
            .fold(TransferList::new("member", "Members of the team"), |list, (name, id)| list.option(id, *name, id % 3 == 0))
            .to_html()).title("Two lists"))
        (Card::new(party_form(&Party::default(), [None; 2])).title("Form in steps"))
        (Card::new(DateTimeField::new("meeting", "Meeting").value(after(86400)).min(after(0)).max(after(30 * 86400)).to_html())
            .title("Date and time"))
        (Card::new(html! {
            // Without a window to close, Enter does nothing.
            form method="dialog" {
                (Field::new("account", "Email").value("ana.rojas@example.com").id("strength-account"))
                (Field::new("new-secret", "New password").kind("password").autocomplete("off"))
                (PasswordStrength::new("new-secret").avoid(["account"]))
            }
        }).title("Password strength"))
        (Card::new(Schedule::new("Week of December 21", ["Mon 21", "Tue 22", "Wed 23", "Thu 24", "Fri 25"])
            .event(ScheduleEvent::new(0, 9 * 60, 10 * 60 + 30, "Planning").link("/requests"))
            .event(ScheduleEvent::new(0, 10 * 60, 12 * 60, "Interviews"))
            .event(ScheduleEvent::new(0, 11 * 60, 11 * 60 + 15, "Call the supplier").tone(Tone::Neutral))
            .event(ScheduleEvent::new(1, 7 * 60, 9 * 60, "Backup, from before the first hour").tone(Tone::Warning))
            .event(ScheduleEvent::new(2, 14 * 60, 16 * 60, "Training").tone(Tone::Success))
            .event(ScheduleEvent::new(3, 20 * 60, 23 * 60, "Dinner, after the last hour"))
            .event(ScheduleEvent::new(4, 0, 24 * 60, "Closed: holiday").tone(Tone::Danger))
            .to_html()).title("Schedule"))
        (Card::new({
            let today = chrono::Local::now().date_naive();
            let day = |n: i64| today + chrono::Duration::days(n);
            html! {
                (Gantt::new("Move to the new office").today(today)
                    .task("Find a place", day(-12), day(-5), Some(100))
                    .task("Paint and install the network", day(-4), day(6), Some(40))
                    .task("Move", day(7), day(7), Some(0))
                    .task("Training", day(5), day(14), None))
                br;
                (Gantt::new("Projects of the year").today(today)
                    .task("Website", day(-200), day(-60), Some(100))
                    .task("Mobile application", day(-90), day(150), Some(35)))
            }
        }).title("Tasks over time"))
        (Card::new(html! {
            div.row {
                (Gauge::new("Memory", 45).unit("%").warning_from(70).danger_from(90))
                (Gauge::new("Disk", 78.5).unit("%").warning_from(70).danger_from(90))
                (Gauge::new("Requests per minute", 1240).range(0, 1000).warning_from(700).danger_from(900))
                (Gauge::new("Temperature", 21).range(-10, 40).unit(" °C"))
            }
        }).title("Gauges"))
        (Card::new(html! {
            (MoneyField::new("price", "Price", "USD", 2).value(123450).min(0).max(100_000_000))
            (MoneyField::new("salary", "Salary", "CLP", 0))
        }).title("Amounts of money"))
        (Card::new(html! {
            (TimeRange::new("opens", "closes", "Opening hours").values("09:00", "18:30"))
            (TimeRange::new("shift-start", "shift-end", "Night shift").values("22:00", "06:00").overnight())
        }).title("Hours"))
        (Card::new(ColorChoice::new("label-color", "Color of the label").value("#1a5fb4")
            .color("#1a5fb4", "Blue").color("#17693a", "Green").color("#f0bf6a", "Sand")
            .color("#b3261e", "Red").color("#1b2028", "Black").color("#ffffff", "White")
            .to_html()).title("Colors"))
        (Card::new(html! {
            div.row {
                (notices_bell(NOTICES.load(Ordering::Relaxed)))
                (Button::new("Add a notice").hx(Hx::post("/components/notices").swap("none")))
                span.muted { "One that fails:" }
                (NotificationBell::new("failing-bell", "/components/missing", 12))
            }
        }).title("Notifications"))
        (Card::new(Tour::new("example-tour")
            .step(".open-search", "Search", "It opens any page. Ctrl+K does it too.")
            .step("#nothing", "Not here", "This step is skipped.")
            .step(".theme", "Light or dark", "At first, it is the one of your system.")
            .step(".page-index", "On this page", "Goes straight to a component.")
            .to_html()).title("Guided visit"))
        (Card::new(html! {
            (Checklist::new("First steps")
                .item("Create your account", true)
                .item("Create your first customer", false).text("Only the name and the email are needed.").link("/customers")
                .item("Ask for something", false).link("/requests")
                .item("Choose light or dark", true)
                .closable("example-checklist"))
            (Checklist::new("Before leaving").item("Save", true).item("Turn off the lights", true))
        }).title("First steps"))
        (Card::new((1..=24).fold(StackedColumns::new("Orders by day", ["Delivered", "On the way", "Late"]), |chart, day: u64| {
            chart.column(format!("Dec {day}"), [20 + day * 7 % 13, 4 + day * 5 % 9, day * 3 % 5])
        }).to_html()).title("Stacked columns"))
        (Card::new(Funnel::new("From visit to order")
            .step("Visits", 1840).step("Product seen", 1210).step("Cart", 415).step("Payment", 198).step("Order", 183)
            .to_html()).title("Funnel"))
        (Card::new((0..40).fold(ScatterChart::new("Deliveries", "Distance (km)", "Minutes against the plan"), |chart, i: u32| {
            let distance = 1.0 + f64::from(i * 37 % 40) / 4.0;
            let late = distance * 2.0 - 12.0 + f64::from(i * 13 % 17);
            let chart = match i { 0 => chart.group("Car"), 14 => chart.group("Motorcycle"), 27 => chart.group("Bike"), _ => chart };
            chart.named_point(format!("Order {}", 100 + i), distance, late)
        }).to_html()).title("Scatter"))
        (Card::new(FormattedText::new("Thanks! It works in **both** offices, *almost* always:\n\n- The `F5` key\n- [The manual](https://htmx.org/docs/)\n\n> Does it work without a network?\n\nNo. To see it:\n\n```\nping office\n```").to_html())
            .title("Text with format"))
        (Card::new(FileList::new()
            .file(FileItem::new("Plan of the office.png", "#", 1_258_291).author("Ana Rojas").added("2026-12-22T15:04:05Z").actions(Button::new("Delete").label("Delete Plan of the office.png").tone(Tone::Danger).to_html()))
            .file(FileItem::new("Contract.pdf", "#", 348_160).author("Luis Soto"))
            .file(FileItem::new("Prices.xlsx", "#", 20_480))
            .file(FileItem::new("Photos.zip", "#", 3 << 30))
            .file(FileItem::new("backup", "#", 512))
            .to_html()).title("Files"))
        (Card::new(ReadMore::new(html! {
            p { "The new office opens in January. Everybody moves on the same day, so please leave your things in boxes with your name on them the evening before. The boxes will be next to the elevators, and there are more in reception." }
            p { "Screens and chairs are moved by the company, and nobody has to carry them. Laptops go with each person. The network will be off from six in the evening until the next morning, and the phones will only ring in the new office." }
            p { "Any doubt, ask in reception or look at " a href="/customers" { "the list of contacts" } "." }
        }).lines(3).to_html()).title("Long text"))
        (Card::new(prices_form(&[])).title("Table to edit"))
        (Card::new(Comparison::new("Plans", ["Free", "Team", "Company"])
            .highlight(1, "Recommended")
            .row("Price", ["$ 0", "$ 12 a month", "$ 40 a month"])
            .row("People", ["1", "Up to 20", "Without a limit"])
            .group("Help")
            .row("By email", [true, true, true])
            .row("By phone", [false, true, true])
            .row("Visits to your office", [ComparedValue::from(false), ComparedValue::from(false), ComparedValue::from("Once a year")])
            .actions(["Free", "Team", "Company"].map(|plan| {
                let tone = if plan == "Team" { Tone::Primary } else { Tone::Neutral };
                Button::new("Choose").label(format!("Choose {plan}")).tone(tone).to_html()
            }))
            .to_html()).title("Side by side"))
        (Card::new(products_view(&[])).title("Filters at the side"))
        (Card::new(PivotTable::new("Orders by area and month", [
                ("Systems", "Oct", 14), ("Sales", "Oct", 32), ("Systems", "Nov", 9), ("Sales", "Dec", 41),
                ("People", "Nov", 3), ("Sales", "Oct", 6), ("Systems", "Dec", 21), ("People", "Dec", 0),
            ])
            .rows(["People", "Sales", "Systems"])
            .columns(["Oct", "Nov", "Dec"])
            .shaded()
            .links(|area, _| (area == "Sales").then(|| "/components".into()))
            .to_html()).title("Crossed by two fields"))
        (Card::new(accounts().to_html()).title("Rows inside rows"))
        (Card::new(KeyFigures::new("against November")
            .figure(KeyFigure::new("Sales", "$ 48,200").change(12.5, "%", GoodWhen::Up)
                .line(Sparkline::new("Sales by month", [31, 35, 33, 40, 43, 48]))
                .target("Target: $ 60,000", 48_200, 60_000))
            .figure(KeyFigure::new("Complaints", 17).change(4, "", GoodWhen::Down)
                .line(Sparkline::new("Complaints by month", [9, 12, 8, 11, 13, 17])))
            .figure(KeyFigure::new("Time to answer", "3.5 h").change(-0.8, " h", GoodWhen::Down)
                .target("Answered within a day", 132, 120))
            .figure(KeyFigure::new("People", 86).change(0, "", GoodWhen::Neither))
            .to_html()).title("Key figures"))
        (Card::new([
            ("ana", None, "Ana Rojas", "Director"),
            ("luis", Some("ana"), "Luis Soto", "Sales"),
            ("eva", Some("ana"), "Eva Muñoz", "Systems"),
            ("leo", Some("ana"), "Leo Díaz", "People"),
            ("sara", Some("luis"), "Sara Vega", "Shops"),
            ("ivan", Some("luis"), "Iván Paz", "Online"),
            ("nora", Some("eva"), "Nora Gil", "Support"),
        ].into_iter().fold(OrgChart::new("Who depends on whom"), |chart, (id, parent, name, role)| {
            chart.node(OrgNode::new(id, parent, name, role).avatar().link("/customers"))
        }).to_html()).title("Who depends on whom"))
        (Card::new([("Photos", 420), ("Videos", 310), ("Documents", 120), ("Mail", 95), ("Backups", 60), ("Music", 22), ("Notes", 3), ("Trash", 0)]
            .into_iter().fold(Treemap::new("Space used, in GB"), |map, (name, size)| map.part(name, size))
            .to_html()).title("Parts by size"))
        (Card::new(Flow::new("How a purchase is approved")
            .step("Request", "Anyone says what they need and why.").condition("Sent")
            .step("Review", "Their boss looks at it within two days.").condition("Approved").exit("Rejected", "End")
            .step("Purchase", "The office orders it.").condition("Arrives").exit("Out of stock", "Back to the request")
            .step("Delivery", "It is left on their desk.")
            .current(1)
            .to_html()).title("A process"))
        (Card::new(Carousel::new("What is new")
            .slide(html! { strong { "Orders by phone" } p { "Call the store and they write it down for you." } })
            .slide(html! { strong { "Longer hours" } p { "We are open until eight. " a href="/customers" { "See the customers" } "." } })
            .slide(html! { strong { "Your opinion" } (Field::new("opinion", "What should we improve?")) })
            .to_html()).title("Slides"))
        (Card::new(BeforeAfter::new("How much is seen of each circle",
                (drawing("teal"), "A teal circle"), (drawing("orange"), "The same circle, in orange"))
            .to_html()).title("Before and after"))
        (Card::new(PrintSheet::new("Zingy Furniture", "Order 1042")
            .sender_details("12 Main Street\nSpringfield")
            .block("For", html! { "Ana Rojas" br; "ana@example.com" })
            .block("Delivery", html! { "December 28, in the morning" })
            .line("Desk lamp", 2, "$ 40.00", "$ 80.00")
            .line("Standing desk, with a drawer and a tray for the cables", 1, "$ 1,250.00", "$ 1,250.00")
            .total("Delivery", "$ 20.00")
            .total("Total", "$ 1,350.00")
            .notes("It can be returned within 30 days, with this sheet.")
            .to_html()).title("Sheet to print"))
        (Card::new(html! {
            (task_list())
            (TodoList::new("failing-tasks", "One that fails", "/components/missing")
                .item(TodoItem::new("It can't be saved", "/components/missing")))
        }).title("Tasks"))
        (Card::new(FaqList::new()
            .question("change-password", "How do I change my password?", html! { p { "In " a href="/account" { "your account" } ". The other sessions are closed." } })
            .question("ask-for-something", "Who can ask for something?", html! { p { "Everybody. Go to Requests and press New." } })
            .question("regions", "Which regions have an office?", html! { p { "Tarapacá, Valparaíso and Ñuble." } })
            .question("phones", "Does it work on phones?", html! { p { "Yes, from 360 pixels wide." } })
            .to_html()).title("Questions"))
        (Card::new(html! {
            (useful_votes(&examples(), user.id))
            p.muted { "With a single button:" }
            (like_votes(&examples(), user.id))
            p.muted { "One that fails:" }
            (VoteButtons::like("failing-like", "Like", "/components/missing", 7))
        }).title("Votes"))
        (Card::new(html! {
            (MaskedField::new("mobile", "Mobile phone", "+56 9 #### ####"))
            (MaskedField::new("product_code", "Product code", "@@-####").value("AB1234"))
            (MaskedField::chilean_rut("rut", "RUT"))
        }).title("Texts with a fixed form"))
        (Card::new(TagsField::new("label", "Labels").values(["Fragile", "Office"]).suggestions(["Fragile", "Heavy", "Office", "Urgent"]).maximum(5).to_html())
            .title("Labels to type"))
        (Card::new(SignatureField::new("signature", "signer", "Your signature").to_html()).title("Signature"))
        (Card::new(numbers(0)).title("Load more"))
        (Card::new(Board::new()
            .column("To do", [html! { "Order the laptops" }, html! { "Renew the licenses" }])
            .column("Doing", [html! { "Move the archive" }])
            .column("Done", [])
            .to_html()).title("Board"))
        (Card::new(Calendar::new(2026, 12)
            .item(18, html! { "Holiday" })
            .item(25, html! { "Christmas" })
            .to_html()))
        (Card::new(html! {
            div.row {
                (Menu::new("example-menu", "Actions")
                    .link("See customers", "/customers")
                    .button(Button::new("Does nothing"))
                    .button(Button::new("Delete").tone(Tone::Danger)))
                (Help::new("example-help", "About this menu", html! { p { "It explains something without taking up room." } }))
            }
            (Breadcrumbs::new("This page").link("Start", "/").link("Customers", "/customers"))
        }).title("Menu and breadcrumbs"))
        (Card::new(html! {
            div.row {
                (Button::new("Open at the side").hx(Hx::get("/components/side").target("#modal")))
                (Button::new("Ask first").tone(Tone::Danger)
                    .hx(Hx::get("/components/side").target("#modal").confirm("Do you want to go on?")))
            }
            (CopyText::new("https://example.com/a-link"))
        }).title("Side panel, confirmation and copying"))
        (Card::new(html! {
            (Details::new("What is Zingy?", html! { "Web pages in Rust, without WebAssembly." }).group("faq").open())
            (Details::new("Does it need JavaScript?", html! { "Only what it already includes." }).group("faq"))
        }).title("Details"))
        (Card::new(DescriptionList::new()
            .item("Name", html! { "Ana Rojas" })
            .item("Registered", LocalTime::new("2026-12-22").to_html())
            .item("Status", Badge::new("Active", Tone::Success).to_html())
            .to_html()).title("Description list"))
        (Card::new(Timeline::new()
            .entry("Ana Rojas", LocalTime::new("2026-12-22T15:04:05Z").to_html(), html! { "Asked for a laptop." })
            .entry("Luis Soto", LocalTime::new(chrono::Utc::now().format("%FT%TZ").to_string()).relative().to_html(), html! { "Delivered it." })
            .to_html()).title("Timeline"))
        (Card::new(EmptyState::new("There are no orders yet").text("They will appear here.")
            .action(Button::new("New order").tone(Tone::Primary).to_html()).to_html()).title("Empty state"))
        (Card::new(Lazy::new("/components/slow").when_visible().lines(2).to_html()).title("Loaded afterwards"))
        (BackToTop::new())
    })
}

#[derive(serde::Deserialize)]
struct From {
    from: u32,
}

/// Example of a list that brings what follows, for [`LoadMore`].
async fn more_component(Query(From { from }): Query<From>) -> Html {
    numbers(from.min(12))
}

const ORDERS: [(&str, &str); 3] = [
    ("Two laptops", "They arrive on Friday."),
    ("Office chair", "Waiting for the supplier."),
    ("Desk lamp", "Delivered to Ana Rojas."),
];

fn order_url(number: usize) -> String {
    format!("/components/orders?number={number}")
}

fn orders_view() -> SplitView {
    let view = SplitView::new("example-orders", "Orders", "/components/orders");
    (1..).zip(ORDERS).fold(view, |view, (number, (title, _))| {
        view.item(order_url(number), html! { (title) })
    })
}

#[derive(serde::Deserialize)]
struct ChosenOrder {
    number: Option<usize>,
}

/// Example of a list with the detail of each one, for [`SplitView`].
async fn orders(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(ChosenOrder { number }): Query<ChosenOrder>,
) -> Result<Html, WebError> {
    let mut view = orders_view();
    if let Some(number) = number {
        let order = number.checked_sub(1).and_then(|i| ORDERS.get(i));
        let (title, text) = order.ok_or(WebError::NotFound)?;
        view = view.chosen(order_url(number), *title, html! { p { (text) } });
    }
    if fragment {
        return Ok(view.detail());
    }
    let page = Card::new(view.to_html()).to_html();
    Ok(state.site(&user).page("Orders", "/components", page))
}

/// Number, name, how many there are and price.
const ARTICLES: [(u32, &str, u32, u32); 4] = [
    (11, "Office chair", 11, 45),
    (12, "Standing desk", 4, 320),
    (13, "Desk lamp", 108, 9),
    (14, "Bookcase", 0, 85),
];

fn price_error(row: &EditedRow) -> Option<&'static str> {
    let price = row.get("price").trim().parse::<u32>();
    price.is_err().then_some("Enter a whole number.")
}

/// `sent` has what couldn't be saved.
fn prices_form(sent: &[EditedRow]) -> Html {
    let table = EditableTable::new("prices", "Prices", "Product")
        .number("price", "Price")
        .select(
            "state",
            "State",
            [("sale", "On sale"), ("hidden", "Hidden")],
        )
        .text("note", "Note")
        .read_only("stock", "Stock");
    let table = ARTICLES
        .iter()
        .fold(table, |table, (id, name, stock, price)| {
            let row = EditableRow::new(id, *name)
                .version(1)
                .value("price", price)
                .value("state", "sale")
                .value("stock", stock);
            let sent = sent.iter().find(|sent| sent.id == id.to_string());
            table.row(match sent {
                Some(sent) => row.typed(sent).error("price", price_error(sent)),
                None => row,
            })
        });
    account::own_form("/components/prices", "Save", table.to_html())
}

/// Example of what receives an [`EditableTable`]. It doesn't save anything.
async fn prices(Form(fields): Form<Vec<(String, String)>>) -> Response {
    let rows = EditableTable::read(&fields);
    if rows.iter().any(|row| price_error(row).is_some()) {
        return (StatusCode::UNPROCESSABLE_ENTITY, prices_form(&rows)).into_response();
    }
    let text = format!("Rows that the server received: {}.", rows.len());
    let toast = Actions::new().toast(Tone::Success, text);
    (toast, prices_form(&[])).into_response()
}

/// Name, kind and price.
const PRODUCTS: [(&str, &str, u32); 9] = [
    ("Office chair", "Chairs", 45),
    ("Folding chair", "Chairs", 20),
    ("Standing desk", "Desks", 320),
    ("Desk lamp", "Lamps", 9),
    ("Floor lamp", "Lamps", 60),
    ("Bookcase", "Shelves", 85),
    ("Whiteboard", "Boards", 70),
    ("Laptop stand", "Stands", 25),
    ("Filing cabinet", "Cabinets", 130),
];
const KINDS: [&str; 7] = [
    "Chairs", "Desks", "Lamps", "Shelves", "Boards", "Stands", "Cabinets",
];
/// Value, text, and from which price to which one.
const PRICES: [(&str, &str, u32, u32); 3] = [
    ("", "Any", 0, u32::MAX),
    ("low", "Up to $ 50", 0, 50),
    ("high", "More than $ 50", 51, u32::MAX),
];

/// List with its filters. `fields` has what they send.
fn products(fields: &[(String, String)]) -> Html {
    let all = |name: &str| -> Vec<&str> {
        let sent = fields.iter().filter(|(field, _)| field == name);
        sent.map(|(_, value)| value.trim())
            .filter(|value| !value.is_empty())
            .collect()
    };
    let q = all("q").first().copied().unwrap_or_default();
    let kinds = all("kind");
    let price = all("price").first().copied().unwrap_or_default();
    let price = PRICES.iter().find(|p| p.0 == price).unwrap_or(&PRICES[0]);
    let find = |kinds: &[&str], (_, _, from, to): &(&str, &str, u32, u32)| {
        let found = PRODUCTS.iter().filter(|(name, kind, cost)| {
            name.to_lowercase().contains(&q.to_lowercase())
                && (kinds.is_empty() || kinds.contains(kind))
                && (from..=to).contains(&cost)
        });
        found.collect::<Vec<_>>()
    };
    let url = |price: &str| {
        let mut query = vec![("q", q), ("price", price)];
        query.extend(kinds.iter().map(|kind| ("kind", *kind)));
        let query = serde_urlencoded::to_string(query).expect("text always encodes");
        format!("/components/facets?{query}")
    };
    // How many there would be of each one, with the other filters.
    let by_kind = KINDS
        .iter()
        .fold(Facet::new("kind", "Kind"), |facet, kind| {
            facet.option(kind, *kind, find(&[*kind], price).len() as u64)
        });
    let by_price = PRICES
        .iter()
        .fold(Facet::new("price", "Price"), |facet, p| {
            facet.link(p.0, p.1, find(&kinds, p).len() as u64, url(p.0))
        });
    let active = ActiveFilters::new("#product-filters").filter("q", q);
    let active = kinds.iter().fold(active, |active, kind| {
        active.filter_value("kind", kind, *kind)
    });
    let active = active.filter("price", if price.0.is_empty() { "" } else { price.1 });
    let table = find(&kinds, price).into_iter().fold(
        Table::new(["Product", "Price"]).numeric([1]),
        |table, (name, _, cost)| table.row([html! { (name) }, html! { "$ " (cost) }]),
    );
    html! {
        div id="products" {
            (Facets::new("#product-filters", "#products")
                .facet(by_kind.chosen(&kinds))
                .facet(by_price.chosen([price.0]))
                .content(html! { (active) (table) }))
        }
    }
}

fn products_view(fields: &[(String, String)]) -> Html {
    let q = fields.iter().find(|(name, _)| name == "q");
    html! {
        form."row toolbar" id="product-filters" action="/components/facets" hx-get="/components/facets"
            hx-target="#products" hx-swap="outerHTML" hx-trigger="input delay:300ms, submit"
            hx-sync="this:replace" hx-push-url="true"
        {
            input.search type="search" name="q" value=(q.map_or("", |(_, q)| q)) autocomplete="off"
                placeholder="Search products" aria-label="Search products";
        }
        (products(fields))
    }
}

/// Example of a list with [`Facets`].
async fn facets(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(fields): Query<Vec<(String, String)>>,
) -> Html {
    if fragment {
        return products(&fields);
    }
    let page = Card::new(products_view(&fields)).to_html();
    state.site(&user).page("Products", "/components", page)
}

#[derive(Default, serde::Deserialize)]
struct Party {
    name: String,
    starts: String,
    notes: String,
}

fn party_form(party: &Party, [name, starts]: [Option<&str>; 2]) -> Html {
    let steps = Wizard::new()
        .step(
            "What",
            Field::new("name", "Name of the party")
                .id("party-name")
                .value(&party.name)
                .required()
                .error(name)
                .to_html(),
        )
        .step(
            "When",
            DateTimeField::new("starts", "It starts")
                .value(&party.starts)
                .error(starts)
                .to_html(),
        )
        .step(
            "Anything else",
            TextArea::new("notes", "Notes")
                .id("party-notes")
                .value(&party.notes)
                .to_html(),
        );
    account::own_form("/components/party", "Send", steps.to_html())
}

/// Example of what receives a [`Wizard`]. It doesn't save anything.
async fn party(Form(party): Form<Party>) -> Response {
    let starts = DateTimeField::utc(&party.starts);
    let errors = [
        party.name.trim().is_empty().then_some("Enter a name."),
        starts.is_none().then_some("Choose a date and time."),
    ];
    let Some(starts) = starts.filter(|_| errors == [None; 2]) else {
        let form = party_form(&party, errors);
        return (StatusCode::UNPROCESSABLE_ENTITY, form).into_response();
    };
    let toast = Actions::new().toast(Tone::Success, format!("The server received {starts}."));
    (toast, party_form(&Party::default(), [None; 2])).into_response()
}

/// How many new ones the example of [`NotificationBell`] has. For everybody, until it restarts.
static NOTICES: AtomicU64 = AtomicU64::new(2);

fn notices_bell(new: u64) -> NotificationBell {
    NotificationBell::new("example-bell", "/components/notices", new).refresh_on("example-notices")
}

/// Example of what a [`NotificationBell`] asks for: the last ones, and one already seen.
async fn notices() -> Html {
    let new = NOTICES.load(Ordering::Relaxed);
    let last = (1..=new).rev().take(12).zip(1..).map(|(number, ago)| {
        Notice::new(format!("Order {number} has arrived"), after(-ago * 60))
            .link("/requests")
            .unread(true)
    });
    let seen = Notice::new("Welcome to Zingy", after(-3 * 86400));
    notices_bell(new).answer(last.chain([seen]))
}

async fn add_notice() -> (Actions, ()) {
    NOTICES.fetch_add(1, Ordering::Relaxed);
    (Actions::new().event("example-notices"), ())
}

/// What the examples of [`TodoList`] and [`VoteButtons`] save. The tasks are for everybody and
/// the votes are of each person, until it restarts.
struct Examples {
    tasks: Vec<Task>,
    last_task: u32,
    useful: HashMap<i32, Vote>,
    likes: HashMap<i32, Vote>,
}

struct Task {
    number: u32,
    text: String,
    done: bool,
}

impl Task {
    fn item(&self) -> TodoItem {
        let url = format!("/components/tasks/{}", self.number);
        TodoItem::new(&self.text, url).done(self.done)
    }
}

static EXAMPLES: LazyLock<Mutex<Examples>> = LazyLock::new(|| {
    let tasks = [
        ("Order the laptops", true),
        ("Call the supplier", false),
        ("Water the plants", false),
    ];
    let tasks = (1..).zip(tasks).map(|(number, (text, done))| Task {
        number,
        text: text.into(),
        done,
    });
    Mutex::new(Examples {
        tasks: tasks.collect(),
        last_task: 3,
        useful: HashMap::new(),
        likes: HashMap::new(),
    })
});

fn examples() -> MutexGuard<'static, Examples> {
    EXAMPLES.lock().unwrap_or_else(PoisonError::into_inner)
}

const TASK_LENGTH: u32 = 100;

fn task_list() -> TodoList {
    let list = TodoList::new("example-tasks", "Before Friday", "/components/tasks");
    let list = list.max_length(TASK_LENGTH);
    let examples = examples();
    examples
        .tasks
        .iter()
        .fold(list, |list, task| list.item(task.item()))
}

#[derive(serde::Deserialize)]
struct NewTask {
    #[serde(default)]
    text: String,
}

async fn add_task(Form(NewTask { text }): Form<NewTask>) -> Response {
    let wrong = |text: &str| (StatusCode::UNPROCESSABLE_ENTITY, html! { (text) }).into_response();
    let text = text.trim();
    if text.is_empty() {
        return wrong("Enter what has to be done.");
    }
    // Like browsers count.
    if text.encode_utf16().count() > TASK_LENGTH as usize {
        return wrong("It is too long.");
    }
    let mut examples = examples();
    if examples.tasks.len() >= 30 {
        return wrong("There are too many. Delete one first.");
    }
    examples.last_task += 1;
    let task = Task {
        number: examples.last_task,
        text: text.into(),
        done: false,
    };
    let item = task.item().to_html();
    examples.tasks.push(task);
    item.into_response()
}

#[derive(serde::Deserialize)]
struct Tick {
    #[serde(default)]
    done: bool,
}

async fn tick_task(Path(number): Path<u32>, Form(Tick { done }): Form<Tick>) -> StatusCode {
    let mut examples = examples();
    let Some(task) = examples.tasks.iter_mut().find(|t| t.number == number) else {
        return StatusCode::NOT_FOUND;
    };
    task.done = done;
    StatusCode::NO_CONTENT
}

/// If someone else has already deleted it, it is just as well.
async fn delete_task(Path(number): Path<u32>) -> StatusCode {
    examples().tasks.retain(|task| task.number != number);
    StatusCode::NO_CONTENT
}

/// How many there are of one, besides those that the example starts with.
fn count_votes(votes: &HashMap<i32, Vote>, vote: Vote) -> u64 {
    votes.values().filter(|other| **other == vote).count() as u64
}

fn useful_votes(examples: &Examples, user: i32) -> VoteButtons {
    let votes = &examples.useful;
    let [yes, no] = [Vote::Yes, Vote::No].map(|vote| count_votes(votes, vote));
    let url = "/components/useful";
    VoteButtons::new("example-useful", "Was this useful?", url, 12 + yes, 3 + no)
        .chosen(votes.get(&user).copied())
}

fn like_votes(examples: &Examples, user: i32) -> VoteButtons {
    let votes = &examples.likes;
    let count = 41 + count_votes(votes, Vote::Yes);
    VoteButtons::like("example-like", "Like", "/components/like", count)
        .chosen(votes.get(&user).copied())
}

#[derive(serde::Deserialize)]
struct SentVote {
    #[serde(default)]
    vote: String,
}

/// Leaves it as it was sent, so that sending it twice is the same as once.
fn save_vote(votes: &mut HashMap<i32, Vote>, user: i32, vote: Option<Vote>) {
    match vote {
        Some(vote) => votes.insert(user, vote),
        None => votes.remove(&user),
    };
}

async fn vote_useful(Extension(user): Extension<User>, Form(sent): Form<SentVote>) -> Html {
    let mut examples = examples();
    save_vote(&mut examples.useful, user.id, Vote::read(&sent.vote));
    useful_votes(&examples, user.id).to_html()
}

async fn vote_like(Extension(user): Extension<User>, Form(sent): Form<SentVote>) -> Html {
    // There is no other button.
    let vote = Vote::read(&sent.vote).filter(|vote| *vote == Vote::Yes);
    let mut examples = examples();
    save_vote(&mut examples.likes, user.id, vote);
    like_votes(&examples, user.id).to_html()
}

/// In how many seconds from now, for the examples.
fn after(seconds: i64) -> String {
    let moment = chrono::Utc::now() + chrono::Duration::seconds(seconds);
    moment.format("%FT%TZ").to_string()
}

/// A picture that needs no file.
fn drawing(color: &str) -> String {
    format!(
        "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='800' height='600'%3E\
         %3Ccircle cx='400' cy='300' r='250' fill='{color}'/%3E%3C/svg%3E"
    )
}

fn numbers(from: u32) -> Html {
    html! {
        @for n in from + 1..=from + 4 { p { "Item " (n) } }
        @if from < 12 { (LoadMore::new(format!("/components/more?from={}", from + 4))) }
    }
}

/// Example of something that takes long, for [`Lazy`].
async fn slow_component() -> Html {
    tokio::time::sleep(Duration::from_secs(1)).await;
    html! { p { "This arrived after the rest of the page." } }
}

async fn side_component() -> Html {
    Modal::new(
        "Side panel",
        html! { p { "For longer content, such as the details of an item." } },
    )
    .side()
    .to_html()
}

#[derive(serde::Deserialize)]
struct Search {
    #[serde(default)]
    q: String,
}

/// Example of a search for [`Autocomplete`].
async fn regions(Query(Search { q }): Query<Search>) -> Html {
    const REGIONS: [&str; 16] = [
        "Antofagasta",
        "Araucanía",
        "Arica y Parinacota",
        "Atacama",
        "Aysén",
        "Biobío",
        "Coquimbo",
        "Los Lagos",
        "Los Ríos",
        "Magallanes",
        "Maule",
        "Metropolitana",
        "Ñuble",
        "O'Higgins",
        "Tarapacá",
        "Valparaíso",
    ];
    let q = q.trim().to_lowercase();
    let found = REGIONS
        .iter()
        .enumerate()
        .filter(|(_, name)| name.to_lowercase().contains(&q));
    found
        .take(8)
        .fold(Options::new(), |all, (id, name)| all.option(id + 1, *name))
        .to_html()
}

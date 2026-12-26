# Components

Create them with `new`, adjust them by chaining methods and insert them in `html!` with
`(component)`. [The site](https://astralroth.github.io/zingy/components) has a page for each one. Every text is escaped.

```rust
use zingy::prelude::*;

fn page() -> Html {
    html! {
        (Card::new(html! { p { "Hello." } }).title("Welcome"))
        (Button::new("New").tone(Tone::Primary).hx(Hx::get("/items/new").target("#modal")))
    }
}
```

## Forms

`HxForm` sends its fields without reloading. The server always decides: if something is wrong,
answer 422 with the same form and its errors, and it replaces the one on screen.

```rust
use zingy::prelude::*;

fn form(name: &str, error: Option<&str>) -> Html {
    let fields = html! {
        (Field::new("name", "Name").value(name).required().max_length(80).error(error))
        (Field::new("city", "City").hint("Any city.").suggestions(["Arica", "Iquique"]))
        (Select::new("area", "Area").option("it", "IT").option("hr", "People").value("it"))
        (RadioGroup::new("view", "View").option("day", "Day").option("week", "Week").as_buttons())
        (RadioGroup::new("size", "Size").option("s", "Small").option("l", "Large").value("s"))
        (CheckboxGroup::new("day", "Days").option("mon", "Monday", true).option("fri", "Friday", false))
        (NumberField::new("copies", "Copies").value(1).range(1..=20).unit("pages"))
        (Slider::new("volume", "Volume", 0..=100).value(40).unit("%"))
        (Rating::new("stars", "How was it?"))
        (DateRange::new("from", "to", "Holidays"))
        (Checkbox::new("active", "Active").checked(true))
        (Checkbox::new("alerts", "Alerts").switch())
        (TextArea::new("notes", "Notes").max_length(500))
    };
    let hx = Hx::post("/items").target("this").swap("outerHTML");
    HxForm::new(hx, fields).without_cancel().to_html()
}
```

- A browser doesn't send a checkbox that is off: read it with `#[serde(default)]`.
- If two forms on the same page have a field with the same name, give one of them an `id`, so
  that each label leads to its own.
- For files, `FileField` and `HxForm::with_files`. With `drop_area`, they can be dropped on it.
- `Field` with `kind("password")` has a button to see what was typed.

### Declared once

With `Fields`, a function declares the form, and from there come the form to fill in, what was sent
with its type, and the same form with its errors. The rules are those of each component.

```rust
use axum::{Form, response::{IntoResponse, Response}};
use zingy::prelude::*;

struct Item { name: String, active: bool }

fn fields(f: &mut Fields, item: &Item) -> Item {
    Item {
        name: f.add(Field::new("name", "Name").required().max_length(80), &item.name),
        active: f.add(Checkbox::new("active", "Active"), item.active),
    }
}

fn view(form: Fields) -> Response {
    let hx = Hx::post("/items").target("this").swap("outerHTML");
    let body = HxForm::new(hx, form.to_html()).without_cancel();
    (form.status(), body.to_html()).into_response()
}

async fn new() -> Response {
    let blank = Item { name: String::new(), active: true };
    view(Fields::new(|f| fields(f, &blank)))
}

async fn create(Form(sent): Form<Vec<(String, String)>>) -> Response {
    let blank = Item { name: String::new(), active: true };
    match Fields::read(sent, |f| fields(f, &blank)) {
        // Save `item` here.
        Ok((item, _)) => html! { p { (item.name) " was saved." } }.into_response(),
        Err(form) => view(form),
    }
}
```

`Fields::read` also gives the form when all is right, to add with `error` what only the database
knows.

### Changing a text in place

`InlineEdit` turns into a field with a click. The server answers with another one:

```rust
use zingy::prelude::*;

/// Also what `PUT /items/7/name` answers, with a 422 if there is an error.
fn name(saved: &str, rejected: Option<(&str, &str)>) -> Html {
    let edit = InlineEdit::new("item-7", "/items/7/name", "name", "Change the name").value(saved);
    match rejected {
        Some((typed, error)) => edit.rejected(typed, error).to_html(),
        None => edit.to_html(),
    }
}
```

### Choosing among many

`Autocomplete` searches in the server while typing. The form sends the value of the option
chosen, or nothing if none was.

```rust
use zingy::prelude::*;

fn field() -> Html {
    Autocomplete::new("customer", "Customer", "/customers/options").value(7, "Ana Rojas").to_html()
}

/// What `/customers/options?q=…` answers. Send only the first ones.
fn options(found: &[(i32, String)]) -> Html {
    let add = |all: Options, (id, name): &(i32, String)| all.option(id, name);
    found.iter().fold(Options::new(), add).to_html()
}
```

With `several`, more than one can be chosen, and the form sends the name once for each. Read
them with `Form<Vec<(String, String)>>`:

```rust
use zingy::prelude::*;

let people = Autocomplete::new("person", "People", "/people/options").several([(7, "Ana Rojas")]);
```

Someone can send any value without going through the list, so check that it exists and that
they can use it.

### Going anywhere with Ctrl+K

`Site::quick_search("/find")` adds a search to every page. It works like an `Autocomplete`, but
the value of each option is the address it opens. Offer only what each person can see: see
`find.rs` in the demo.

## Lists

```rust
use zingy::prelude::*;

fn list(rows: &[(String, u32)], sort: &str, page: usize, pages: usize) -> Html {
    let url = move |sort: &str, page: usize| format!("/items?sort={sort}&page={page}");
    let mut table = Table::new(["Name", "Stock", ""])
        .empty_text("There are no items.")
        .sortable(["name", "stock", ""], sort, "#list", |sort| url(sort, 1));
    for (name, stock) in rows {
        let delete = Button::new("Delete").tone(Tone::Danger).label(format!("Delete {name}"));
        table = table.row([html! { (name) }, html! { (stock) }, delete.to_html()]);
    }
    html! {
        div id="list" {
            (table)
            (Pagination::new(page, pages, "#list", |page| url(sort, page)))
        }
    }
}
```

`sortable` only draws the headers. Each one goes through the key, the key with a `-` in front
and nothing, for the usual order. Compare what arrives with the ones you know, and never put
it in a query: see `CustomerOrder` in the demo.

To do something with several rows at once, add a box to each one:

```rust
use zingy::prelude::*;

let delete = Hx::post("/items/delete").swap("none").confirm("Delete {count} items?");
let selection = Selection::new("id").button(Button::new("Delete").tone(Tone::Danger).hx(delete));
let table = Table::new(["Name"])
    .selectable(selection)
    .selectable_row(7, "Select the lamp", [html! { "Lamp" }]);
```

The request brings an `id` for each one. Read them with `Form<Vec<(String, String)>>`: see
`delete_several` in the demo.

`ActiveFilters` goes in the list and shows what it is filtered by. Each one is a button that
empties its field in the form, which updates the list as when someone changes it. `LoadMore`
goes at the end, and the response replaces it with the next items:

```rust
use zingy::prelude::*;

let active = ActiveFilters::new("#filters").filter("q", "lamp").filter("area", "IT");
let more = LoadMore::new("/items/more?from=20");
```

`Tree` is for things inside other things, and `Diff` for what changes from one text to another:

```rust
use zingy::prelude::*;

let systems = Tree::new().leaf(html! { "Support" }).leaf(html! { "Development" });
let company = Tree::new().branch(html! { "Systems" }, systems, true).leaf(html! { "Legal" });
let changes = Diff::new("Order two laptops.", "Order three laptops.");
```

`LinkedText` is for what someone else wrote: it escapes the text and turns its web addresses into
links. `PictureLink` opens a picture over the page. If people upload them, don't trust the name:
see `picture_type` in the demo.

```rust
use zingy::prelude::*;

let comment = html! { p.text { (LinkedText::new("See https://example.com.")) } };
let photo = PictureLink::new("/items/7/photo", "The lamp, turned on", html! { "See the photo" });
```

`Donut` shows the parts of a whole, and `StackedBars` compares totals and what they are made of.
Both say each number next to the drawing or in a table, and have colors for 5 series, which are the
variables `--series-1` to `--series-5`. `Donut` puts the smallest parts together when there are more.
`Sparkline` is a tiny line that fits in a table cell: it shows the shape, not the size.

```rust
use zingy::prelude::*;

let areas = Donut::new("Orders by area").part("North", 42).part("Center", 31).part("South", 17);
let states = StackedBars::new("Orders by area and state", ["Delivered", "Late"])
    .row("North", [36, 6])
    .row("Center", [31, 0]);
let products = Table::new(["Product", "Last weeks"])
    .row([html! { "Laptops" }, Sparkline::new("Laptops sold", [4, 6, 5, 9]).to_html()]);
```

A `Table` can also have groups of rows, totals and numbers aligned to the right. With
`column_choice`, each person hides the columns they don't need, and their browser remembers it by
the key:

```rust
use zingy::prelude::*;

let table = Table::new(["Name", "Area", "Stock"])
    .column_choice("items", "Columns")
    .numeric([2])
    .group("Lamps")
    .row([html! { "Red lamp" }, html! { "IT" }, html! { "12" }])
    .group("Desks")
    .row([html! { "Oak desk" }, html! { "Legal" }, html! { "3" }])
    .footer([html! { "Total" }, html! {}, html! { "15" }]);
```

`RepeatedFields` is for rows with the same fields, which can be added and removed. The function
draws one, and gives each field an `id` of its own. The names are repeated:

```rust
use zingy::prelude::*;

#[derive(Default)]
struct Line {
    product: String,
    quantity: String,
}

fn fields(lines: Vec<Line>) -> Html {
    let lines = RepeatedFields::new("lines", "Products", lines, |row, line: Line| {
        html! {
            (Field::new("product", "Product").id(format!("{row}-product")).value(line.product))
            (Field::new("quantity", "Quantity").id(format!("{row}-quantity")).value(line.quantity))
        }
    });
    lines.minimum(1).maximum(20).to_html()
}

/// From `Form<Vec<(String, String)>>`. The first field of each row starts another one.
fn read(form: Vec<(String, String)>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for (name, value) in form {
        match (name.as_str(), lines.last_mut()) {
            ("product", _) => lines.push(Line { product: value, ..Line::default() }),
            ("quantity", Some(line)) => line.quantity = value,
            _ => {}
        }
    }
    lines
}
```

`CodeField` is for a code that arrives by phone or email, and `DurationField` for hours and
minutes, which `total_minutes` adds up:

```rust
use zingy::prelude::*;

let code = CodeField::new("code", "Code").error(Some("It isn't that one."));
let duration = DurationField::new("hours", "minutes", "Duration").value(135);
assert_eq!(DurationField::total_minutes("2", "15"), Some(135));
assert_eq!(DurationField::total_minutes("2", "75"), None);
```

`PersonCard` shows someone in a list, and `AvatarGroup` several in little room. `StatusDot` always
has a text: with `compact`, on hover. `Countdown` receives UTC and says how much time is left. When
it runs out, it can fire an event to reload something:

```rust
use zingy::prelude::*;

fn auction() -> Html {
    html! {
        (PersonCard::new("Ana Rojas").detail("Seller").email("ana@example.com"))
        (StatusDot::new("Online", Tone::Success))
        (AvatarGroup::new(["Luis Soto", "Eva Díaz", "Zoé Paz"]).max(2))
        div hx-get="/auction" hx-trigger="auction-over from:body" {
            (Countdown::new("2026-12-22T15:04:05Z").over("Closed").event("auction-over"))
        }
    }
}
```

`SplitButton` joins the usual action to a menu with its alternatives, `BackToTop` goes at the end of
long pages, and `Shortcuts` gives a page keys of its own. The "?" key, or its button, shows them all
and lets people turn them off:

```rust
use zingy::prelude::*;

let save = SplitButton::new("save-more", Button::new("Save").tone(Tone::Primary).submit())
    .link("Print", "/orders/7/print");
let top = BackToTop::new();
let shortcuts = Shortcuts::new()
    .link("n", "New order", "/orders/new")
    .click("e", "Edit", "#edit")
    .focus("/", "Search", "[name=q]");
```

`Gallery` receives for each picture its address, its name and the address of a small copy, and lets
people go from one to the next. `CodeBlock` numbers the lines, and copies them without the numbers.
`Conversation` puts together the messages in a row with the same author, and says which ones are of
whoever is looking:

```rust
use zingy::prelude::*;

let photos = Gallery::new()
    .picture("/photos/1", "The lamp", "/photos/1/small")
    .picture("/photos/2", "The desk", "/photos/2/small");
let code = CodeBlock::new("[server]\nport = 3000").title("settings.toml").highlight(2..=2);
let comments = Conversation::new()
    .message(Message::new("Ana Rojas", "2026-12-22T15:04:05Z", "It doesn't turn on."))
    .message(Message::new("Luis Soto", "2026-12-22T15:10:00Z", "Here is the manual.")
        .mine(true)
        .extra(html! { a href="/files/7" { "manual.pdf" } }));
```

`Accordion` opens one thing at a time, and `SideNav` is the menu of a section, next to its content:

```rust
use zingy::prelude::*;

let questions = Accordion::new("faq")
    .open_item("When does it arrive?", html! { "Within two days." })
    .item("Can it be returned?", html! { "During the first month." });
let settings = SideNav::new("Settings")
    .link("Summary", "/settings")
    .group("People")
    .counted_link("Users", "/settings/users", 12)
    .current("/settings/users")
    .content(html! { p { "…" } });
```

`SplitView` has a list and the detail of the one chosen. Each address answers the whole page, or
only the detail to htmx:

```rust
use zingy::prelude::*;

fn order(HtmxRequest(fragment): HtmxRequest, site: Site) -> Html {
    let view = SplitView::new("orders", "Orders", "/orders")
        .item("/orders/7", html! { "Order 7" })
        .item("/orders/8", html! { "Order 8" })
        .chosen("/orders/7", "Order 7", html! { p { "Two laptops." } });
    if fragment {
        return view.detail();
    }
    site.page("Orders", "/orders", view.to_html())
}
```

`Banner` is a notice above the title of every page. When closed, each browser remembers its key:

```rust
use zingy::prelude::*;

let notice = Banner::new("Maintenance starts in", Tone::Warning)
    .countdown(Countdown::new("2026-12-22T15:04:05Z").over("a moment"))
    .link("Know more", "/status")
    .closable("maintenance-december");
let site = Site::new("Orders").banner(notice);
```

`SortableList` puts items in order, by dragging or with buttons. In a form it is one more field, and
with `save` it sends the order after each change. `ChoiceGrid` is a table of checkboxes, and
`TransferList` two lists to choose among many. All of them repeat their name for each value:

```rust
use zingy::prelude::*;

let steps = SortableList::new("step", "Steps")
    .item(7, "Design")
    .item(3, "Build")
    .save(Hx::put("/steps/order"));
let permissions = ChoiceGrid::new("can", "Permissions", [("admin", "Administrator"), ("guest", "Guest")])
    .row("read", "Read")
    .row("edit", "Edit")
    .chosen([("read", "admin"), ("edit", "admin"), ("read", "guest")])
    .disabled([("read", "admin")]);
let members = TransferList::new("member", "Members")
    .option(1, "Ana Rojas", true)
    .option(2, "Luis Soto", false);

/// What `ChoiceGrid` sends, from `Form<Vec<(String, String)>>`: the row and the column.
fn allowed(form: &[(String, String)]) -> Vec<(&str, &str)> {
    let cells = form.iter().filter(|(name, _)| name == "can");
    cells.filter_map(|(_, cell)| cell.split_once(':')).collect()
}
```

Browsers don't send the disabled cells, so the server must leave them as they were.

`Wizard` splits a long form in steps, and goes in an `HxForm`: it is sent once, at the end. If the
server answers with errors, it opens on the first step that has one. `DateTimeField` is shown in the
time zone of whoever is looking and sent in UTC. `PasswordStrength` goes below the field of a new
password, and is only advice:

```rust
use zingy::prelude::*;

fn sign_up() -> Html {
    let steps = Wizard::new()
        .step("Your account", html! {
            (Field::new("email", "Email").kind("email").required())
            (Field::new("password", "Password").kind("password").required())
            (PasswordStrength::new("password").avoid(["email"]))
        })
        .step("Your first day", DateTimeField::new("starts", "It starts")
            .min("2026-12-22T15:04Z")
            .to_html());
    HxForm::new(Hx::post("/sign-up").target("this").swap("outerHTML"), steps.to_html())
        .without_cancel()
        .to_html()
}

assert_eq!(DateTimeField::utc("2026-12-22T15:04:05Z").as_deref(), Some("2026-12-22T15:04Z"));
assert_eq!(DateTimeField::utc("tomorrow"), None);
```

`Schedule` puts events on the hours of a week, `Gantt` puts tasks on the days they take, and
`Gauge` says how close a number is to its limits:

```rust
use zingy::prelude::*;

// Minutes from midnight. Those at the same time go side by side.
let week = Schedule::new("This week", ["Mon 21", "Tue 22", "Wed 23"])
    .hours(8, 20)
    .event(ScheduleEvent::new(0, 9 * 60, 10 * 60 + 30, "Planning").link("/meetings/7"))
    .event(ScheduleEvent::new(0, 10 * 60, 11 * 60, "Late order").tone(Tone::Danger));

// Also with the `NaiveDate` of chrono. The last number is how much is done.
let plan = Gantt::new("Move to the new office")
    .today("2026-12-22")
    .task("Paint", "2026-12-14", "2026-12-23", Some(80))
    .task("Move", "2026-12-28", "2026-12-28", None);

let disk = Gauge::new("Disk", 78.5).unit("%").warning_from(70).danger_from(90);
```

`MoneyField` is typed with the separators of whoever is looking and sent as a plain number,
`TimeRange` says how long it is from one hour to another, and `ColorChoice` offers a few colors:

```rust
use zingy::prelude::*;

fn shift_fields() -> Html {
    html! {
        // In the smallest unit: cents for USD, and pesos for CLP, which has no decimals.
        (MoneyField::new("pay", "Pay", "USD", 2).value(123450).min(0))
        (TimeRange::new("starts", "ends", "Hours").values("22:00", "06:00").overnight())
        (ColorChoice::new("color", "Color").color("#1a5fb4", "Blue").color("#17693a", "Green"))
    }
}

// What the form sends, without going through decimal numbers, which would round it.
assert_eq!(MoneyField::units("1234.50", 2), Some(123450));
assert_eq!(MoneyField::units("1,234.50", 2), None);
// Minutes from midnight. The next day goes on from 1440.
assert_eq!(TimeRange::minutes("22:00", "06:00", true), Some((1320, 1800)));
assert_eq!(TimeRange::minutes("22:00", "06:00", false), None);
```

If an amount is rejected, `MoneyField::typed` shows it again as it was sent. The server must check
the limits, and that the color is one of those offered.

`NotificationBell` says how many notices are new and asks for them when it opens, `Tour` shows
the parts of a page one by one, and `Checklist` guides the first steps:

```rust
use zingy::prelude::*;

// The same one for the page and for the answer. `Site::account` is a good place for it.
fn bell(new: u64) -> NotificationBell {
    NotificationBell::new("notices", "/notices", new).refresh_on("notices-changed")
}

// What "/notices" answers, also when it only needs the number.
fn notices() -> Html {
    bell(1).answer([
        Notice::new("Ana assigned you a request", "2026-12-22T15:04:05Z").link("/requests/7").unread(true),
        Notice::new("Your password was changed", "2026-12-20T09:30:00Z"),
    ])
}

// It starts by itself the first time. Steps that can't be seen are skipped.
let tour = Tour::new("customers-2026")
    .step("#list", "Your customers", "Press a title to sort them.")
    .step("[type=search]", "Search", "By name or email.");

let first_steps = Checklist::new("First steps")
    .item("Create your account", true)
    .item("Create your first customer", false).text("Only the name is needed.").link("/customers")
    .closable("first-steps");
```

`StackedColumns` shows how an amount and its parts change over time, `Funnel` how many go on from
each step of a process, and `ScatterChart` whether two numbers have to do with each other:

```rust
use zingy::prelude::*;

// With more than 5 series, the smallest ones go together.
let months = StackedColumns::new("Orders by month", ["Delivered", "Late"])
    .column("Nov", [36, 6])
    .column("Dec", [31, 0]);

let sales = Funnel::new("From visit to order")
    .step("Visits", 1200)
    .step("Cart", 300)
    .step("Orders", 240);

// Up to 3 groups. With thousands of points, those in the same place are drawn as one.
let trips = [(2.5, 18.0), (7.0, 41.5)];
let deliveries = trips.into_iter().fold(
    ScatterChart::new("Deliveries", "Distance (km)", "Minutes").group("By car"),
    |chart, (distance, minutes)| chart.point(distance, minutes),
);
let deliveries = deliveries.group("By bike").named_point("Order 118", 1.2, 9.0);
```

`FormattedText` draws a small part of Markdown from what someone wrote: bold, italics, code, lists,
quotes and links. Everything else, HTML included, is shown as it was written. `FileList` has files to
download, with their size and what can be done with them. `ReadMore` cuts long content, only if it
doesn't fit:

```rust
use zingy::prelude::*;

let answer = FormattedText::new("It is **ready**. See [the manual](https://example.com):\n\n- One\n- Two");
let files = FileList::new()
    .file(FileItem::new("Contract.pdf", "/files/7", 348_160).author("Ana Rojas").added("2026-12-22T15:04:05Z"))
    .file(FileItem::new("Photos.zip", "/files/8", 1_258_291)
        .actions(Button::new("Delete").label("Delete Photos.zip").hx(Hx::delete("/files/8")).to_html()));
let description = ReadMore::new(answer.to_html()).lines(8);
```

`EditableTable` changes many rows at once. It only sends the rows with some change, and
`EditableTable::read` finds them in what arrives:

```rust
use zingy::prelude::*;

/// Each product has its number, its name, its version and its price. With errors, `sent` has
/// what was typed.
fn prices(products: &[(u32, &str, i32, u32)], sent: &[EditedRow]) -> Html {
    let table = EditableTable::new("prices", "Prices", "Product").number("price", "Price");
    let table = products.iter().fold(table, |table, (id, name, version, price)| {
        let row = EditableRow::new(id, *name).version(version).value("price", price);
        table.row(match sent.iter().find(|sent| sent.id == id.to_string()) {
            Some(sent) => row.typed(sent).error("price", price_error(sent)),
            None => row,
        })
    });
    HxForm::new(Hx::post("/prices").target("this").swap("outerHTML"), table.to_html())
        .without_cancel()
        .to_html()
}

fn price_error(row: &EditedRow) -> Option<&'static str> {
    row.get("price").parse::<u32>().is_err().then_some("Enter a whole number.")
}

// What `Form<Vec<(String, String)>>` receives.
let sent = [("version[12]".into(), "3".into()), ("price[12]".into(), "150".into())];
let rows = EditableTable::read(&sent);
assert_eq!((rows[0].id.as_str(), rows[0].version.as_deref()), ("12", Some("3")));
assert_eq!(rows[0].get("price"), "150");
```

`Comparison` puts things side by side, and `Facets` filters a list from its side. Its
checkboxes are sent with the form of the list, wherever it is, so that form needs an `id` and
`submit` in its `hx-trigger`:

```rust
use zingy::prelude::*;

let plans = Comparison::new("Plans", ["Free", "Team"])
    .highlight(1, "Recommended")
    .row("Space", ["1 GB", "100 GB"])
    .group("Help")
    .row("By phone", [false, true])
    .row("Visits", [ComparedValue::from(false), ComparedValue::from("Once a year")])
    .actions([
        Button::new("Choose").label("Choose Free").to_html(),
        Button::new("Choose").label("Choose Team").tone(Tone::Primary).to_html(),
    ]);

// Inside what the form replaces, so that the numbers are up to date.
let filters = Facets::new("#filters", "#list")
    .facet(Facet::new("area", "Area")
        .option("it", "Systems", 12)
        .option("hr", "People", 4)
        .chosen(["it"]))
    .facet(Facet::new("price", "Price")
        .link("", "Any", 16, "/products?area=it")
        .link("low", "Up to $ 50", 7, "/products?area=it&price=low")
        .chosen([""]))
    .content(html! {
        (ActiveFilters::new("#filters").filter_value("area", "it", "Systems"))
        p { "The list" }
    });
```

`PivotTable` crosses amounts by two fields and adds them up, `TreeTable` has rows inside its
rows, and `KeyFigures` says how the few numbers that matter most are going:

```rust
use zingy::prelude::*;

let orders = [("Sales", "Nov", 32), ("Systems", "Nov", 9), ("Sales", "Dec", 41), ("Sales", "Nov", 6)];
let by_area = PivotTable::new("Orders by area and month", orders)
    .columns(["Oct", "Nov", "Dec"]) // Also the ones with nothing, and in this order.
    .shaded()
    .links(|area, month| Some(format!("/orders?area={area}&month={month}")));

let accounts = TreeTable::new("Accounts", ["Account", "Amount"])
    .numeric([1])
    .row(TreeRow::new("Assets", [html! { "1840" }])
        .row(TreeRow::new("Cash", [html! { "640" }]))
        .row(TreeRow::new("Buildings", [html! { "1200" }]))
        .open());

let month = KeyFigures::new("against November")
    .figure(KeyFigure::new("Sales", "$ 48,200")
        .change(12.5, "%", GoodWhen::Up)
        .line(Sparkline::new("Sales by month", [31, 35, 40, 48]))
        .target("Target: $ 60,000", 48_200, 60_000))
    .figure(KeyFigure::new("Complaints", 17).change(4, "", GoodWhen::Down));
```

`OrgChart` draws who depends on whom, from nodes in any order, `Treemap` the parts of a whole when
there are too many for a `Donut`, and `Flow` explains the steps of a process. Each step has at most
one other way out, which ends there:

```rust
use zingy::prelude::*;

let people = [(1, None, "Ana Rojas", "Director"), (2, Some(1), "Luis Soto", "Sales")];
let team = people.into_iter().fold(OrgChart::new("The team"), |chart, (id, boss, name, role)| {
    chart.node(OrgNode::new(id, boss, name, role).avatar().link(format!("/people/{id}")))
});
let space = Treemap::new("Space used, in GB").part("Photos", 420).part("Mail", 95);
let approval = Flow::new("How a purchase is approved")
    .step("Request", "Anyone says what they need.")
    .step("Review", "Their boss looks at it.")
    .condition("Approved")
    .exit("Rejected", "End")
    .step("Purchase", "The office orders it.")
    // From 0. Without it, no step has a state.
    .current(1);
```

`Carousel` shows any content one slide at a time, and never moves by itself. `BeforeAfter` puts a
picture over another of the same size, with a divider between them. `PrintSheet` is an order or a
receipt, with a button that prints only the sheet. On a page that is only about it, `alone` leaves
the rest out of what the menu of the browser prints too:

```rust
use zingy::prelude::*;

let news = Carousel::new("What is new")
    .slide(html! { p { "Orders by phone" } })
    .slide(html! { p { "Longer hours" } });
let works = BeforeAfter::new(
    "How much is seen of each picture",
    ("/photos/1", "The office with boxes"),
    ("/photos/2", "The office, tidy"),
)
.texts("2025", "2026");
let order = PrintSheet::new("Zingy Furniture", "Order 1042")
    .sender_details("12 Main Street\nSpringfield")
    .block("For", html! { "Ana Rojas" })
    .line("Desk lamp", 2, "$ 40.00", "$ 80.00")
    .total("Total", "$ 80.00")
    .notes("It can be returned within 30 days.")
    .alone();
```

`TodoList` saves each task as it is ticked. Its URL receives `text` for a new one and answers with
its `TodoItem`, or with status 422 and what is wrong. The URL of each task receives a PUT, with
`done=true` or without it, and a DELETE. `VoteButtons` sends the `vote` as it must be, so keep one for each
person, and answers with itself. `FaqList` finds questions by their words, and `#change-password`
at the end of the address opens that one:

```rust
use zingy::prelude::*;

let tasks = TodoList::new("tasks", "Before Friday", "/tasks")
    .item(TodoItem::new("Order the laptops", "/tasks/1").done(true))
    .item(TodoItem::new("Call the supplier", "/tasks/2"));

/// `sent` is the `vote` that arrives. Saving it goes in between.
fn vote(sent: &str) -> Html {
    let own = Vote::read(sent);
    VoteButtons::new("useful", "Was this useful?", "/votes", 12, 3).chosen(own).to_html()
}
let like = VoteButtons::like("like-7", "Like", "/posts/7/like", 41);

let questions = FaqList::new()
    .question("change-password", "How do I change my password?", html! { p { "In your account." } })
    .question("phones", "Does it work on phones?", html! { p { "Yes." } });
```

`MaskedField` puts the separators of a phone or a code while it is typed: in its pattern, `#` is a
digit and `@` a letter. `TagsField` is for free texts, and `SignatureField` for a drawing or, for
whoever can't make it, a name. Each one has a function that reads what the form sends:

```rust
use zingy::prelude::*;

fn fields() -> Html {
    html! {
        (MaskedField::new("phone", "Phone", "+56 9 #### ####").value("12345678"))
        (MaskedField::chilean_rut("rut", "RUT"))
        (TagsField::new("tag", "Labels").values(["Fragile"]).suggestions(["Urgent"]).maximum(5))
        (SignatureField::new("signature", "signer", "Signature"))
    }
}

/// From `Form<Vec<(String, String)>>`, since the labels arrive with the same name many times.
fn labels(form: &[(String, String)]) -> Vec<String> {
    TagsField::read(form, "tag")
}

/// The image, to save it. The name typed is in `signer`.
fn signature(sent: &str) -> Option<Vec<u8>> {
    SignatureField::png(sent, SignatureField::MAX_SIZE)
}

assert_eq!(MaskedField::read("+56 9 #### ####", "+56 9 1234 5678").as_deref(), Some("12345678"));
assert_eq!(MaskedField::read("+56 9 #### ####", "+56 9 1234"), None);
assert_eq!(MaskedField::valid_chilean_rut("12.345.678-5").as_deref(), Some("123456785"));
assert_eq!(MaskedField::valid_chilean_rut("12.345.678-9"), None);
```

`Calendar` puts things on the days of a month, with links to the previous and the next one:

```rust
use zingy::prelude::*;

let calendar = Calendar::new(2026, 12)
    .item(18, html! { a href="/orders/7" { "Order 7" } })
    .links("#calendar", |year, month| format!("/calendar?month={year}-{month:02}"));
```

`Board` has a column for each state, with cards in them:

```rust
use zingy::prelude::*;

let board = Board::new()
    .column("To do", [html! { "Order the laptops" }])
    .column("Done", [html! { "Renew the licenses" }])
    .more("50+", html! { a href="/tasks?state=done" { "See all" } });
```

## Actions

| To | Use |
|---|---|
| Ask first | `Hx::confirm("Delete it?")`. The button to accept repeats the text of the one pressed |
| Group several | `Menu::new("id", "Actions").button(…).link(…)` |
| Explain something | `Help::new("id", "About sizes", html! { p { "…" } })`, a button with a question mark |
| Open a window | Answer a `Modal` to a request with `target("#modal")`. With `.side()`, at the side |
| Say what happened | `Actions::new().toast(Tone::Success, "Saved.")`, next to the content |
| Announce something | `Alert::new("…", Tone::Primary).closable("key")`, which each browser can close for good |
| Make a list reload | `Actions::new().event("items-changed")`, and `hx-trigger="items-changed from:body"` in it |

With `Live`, `event` reaches the pages that other people have open too. For something that this
page already shows, `announce` tells only the others. Give an `id` to the links and buttons of
what reloads: that way, whoever uses the keyboard stays where they were.

## Long pages

`PageIndex::new("On this page")` links to each part of the page: the titles of the cards and any
other `h2`. It finds them on its own, and their addresses can be shared.

## What takes long

`Lazy` requests a part of the page once the rest is on screen, and offers to try again if it
fails. With `lines`, it shows the outline of what is coming. With `when_visible`, it waits until someone scrolls to it.

```rust
use zingy::prelude::*;

fn report() -> Html {
    Card::new(Lazy::new("/reports/sales").when_visible().to_html()).title("Sales").to_html()
}
```

What `/reports/sales` answers replaces it. Protect that address as much as the page.

## Showing data

```rust
use zingy::prelude::*;

fn order() -> Html {
    html! {
        (Breadcrumbs::new("#7").link("Orders", "/orders"))
        (Stats::new().stat("Items", 3).link("Pending", 1, "/orders?view=pending"))
        (Columns::new("Orders by month").column("Nov", 9).column("Dec", 17))
        (LineChart::new("Visits by day").point("Dec 1", 40).point("Dec 2", 65).point("Dec 3", 52))
        (Heatmap::new("Visits", ["Morning", "Night"]).row("Sat", [5, 60]).row("Sun", [0, 14]))
        (Bars::new().bar("North", 12).link("South", 5, "/orders?area=south"))
        // From 0. With 3, the three of them are done.
        (Steps::new(["Order", "Payment", "Delivery"], 1))
        (Progress::new("Delivered", 1, 3))
        (DescriptionList::new()
            .item("Customer", html! { "Ana Rojas" })
            .item("Date", LocalTime::new("2026-12-22T15:04:05Z").to_html()))
        (Timeline::new().entry("Ana Rojas", html! { "today" }, html! { "Paid." }))
        (Details::new("Conditions", html! { p { "None." } }))
    }
}
```

`LocalTime` receives UTC, and shows it in the time zone and format of whoever is looking, or in
Spanish if it is the [language](#language) of the application. With
`relative`, it says how long ago it was during the first week.

## Appearance

The colors, the typeface and the spacing are variables. `zingy/examples/theme.css` has them all,
ready to copy: serve it from your application and add it with `Site::stylesheet("/theme.css")`.
`ThemeButton` lets people choose light or dark; otherwise, the page follows the system.

The CSP forbids inline scripts and styles, so `style="…"` does nothing: add a class, and serve
its style sheet from your application with `Site::stylesheet("/app.css")`. It can also give other
values to those variables.

## Language

Zingy speaks English unless you choose Spanish, for the whole application. Do it first of all in
`main`: what was created before keeps its texts.

```rust
use zingy::{Language, prelude::*};

fn main() {
    zingy::set_language(Language::Spanish);
    let table = Table::new(["Nombre", "Área"]).to_html().into_string();
    assert!(table.contains("Sin datos"));
    // What you write always wins.
    let table = Table::new(["Nombre"]).empty_text("Todavía no hay clientes.");
    assert!(table.to_html().into_string().contains("Todavía no hay clientes."));
}
```

- It changes the texts of every component, `Site`, `ErrorTexts`, `FormTexts`, `WebError`, `Excel`, and
  the pages and emails of `Accounts`. The log stays in English.
- Dates and how long is left are in Spanish for everybody. In English they are in the language of
  whoever is looking.
- The separators of a `MoneyField` are always those of the browser. So are its own words, such as the
  button to choose a file.

use zingy::prelude::*;

pub fn table() -> Html {
    Table::new(["Product", "Area", "Stock"])
        .column_choice("products", "Columns")
        .numeric([2])
        .selectable(Selection::new("id").button(Button::new("Order")))
        .group("Furniture")
        .selectable_row(
            1,
            "Select the desk",
            [html! { "Desk" }, html! { "Systems" }, html! { "4" }],
        )
        .selectable_row(
            2,
            "Select the chair",
            [html! { "Chair" }, html! { "People" }, html! { "11" }],
        )
        .group("Lighting")
        .selectable_row(
            3,
            "Select the lamp",
            [html! { "Lamp" }, html! { "Legal" }, html! { "108" }],
        )
        .footer([html! { "Total" }, html! {}, html! { "123" }])
        .to_html()
}

pub fn pagination() -> Html {
    html! {
        div id="pages" {
            (Pagination::new(3, 12, "#pages", |page| format!("/pages?page={page}")))
        }
    }
}

pub fn active_filters() -> Html {
    html! {
        form id="filters" {
            input type="hidden" name="q" value="lamp";
            input type="hidden" name="area" value="it";
        }
        (ActiveFilters::new("#filters").filter("q", "lamp").filter("area", "Systems"))
    }
}

pub fn facets() -> Html {
    html! {
        form id="facet-form" hx-get="/products" hx-swap="none" hx-trigger="submit, input" {}
        (Facets::new("#facet-form", "#product-list")
            .facet(Facet::new("area", "Area")
                .option("it", "Systems", 12)
                .option("hr", "People", 4)
                .chosen(["it"]))
            .facet(Facet::new("price", "Price")
                .link("", "Any", 16, "/products?area=it")
                .link("low", "Up to $ 50", 7, "/products?area=it&price=low")
                .chosen([""]))
            .content(html! { p id="product-list" { "The list goes here." } }))
    }
}

pub fn load_more() -> Html {
    // "/numbers" answers with the ones that follow, and another LoadMore if there are more.
    html! {
        @for n in 1..=3 { p { "Item " (n) } }
        (LoadMore::new("/numbers?from=3"))
    }
}

pub fn comparison() -> Html {
    Comparison::new("Plans", ["Free", "Team"])
        .highlight(1, "Recommended")
        .row("Space", ["1 GB", "100 GB"])
        .group("Help")
        .row("By email", [true, true])
        .row("By phone", [false, true])
        .actions([
            Button::new("Choose").label("Choose Free").to_html(),
            Button::new("Choose")
                .label("Choose Team")
                .tone(Tone::Primary)
                .to_html(),
        ])
        .to_html()
}

pub fn pivot_table() -> Html {
    let orders = [
        ("Sales", "Oct", 32),
        ("Systems", "Oct", 14),
        ("Systems", "Nov", 9),
        ("Sales", "Dec", 41),
        ("Sales", "Oct", 6),
    ];
    PivotTable::new("Orders by area and month", orders)
        .columns(["Oct", "Nov", "Dec"])
        .shaded()
        .to_html()
}

pub fn tree_table() -> Html {
    TreeTable::new("Accounts", ["Account", "Amount"])
        .numeric([1])
        .row(
            TreeRow::new("Assets", [html! { "1840" }])
                .row(TreeRow::new("Cash", [html! { "640" }]))
                .row(TreeRow::new("Buildings", [html! { "1200" }]))
                .open(),
        )
        .row(TreeRow::new("Debts", [html! { "720" }]))
        .to_html()
}

pub fn description_list() -> Html {
    DescriptionList::new()
        .item("Name", html! { "Ana Rojas" })
        .item("Since", LocalTime::new("2026-12-22").to_html())
        .item("State", Badge::new("Active", Tone::Success).to_html())
        .to_html()
}

pub fn file_list() -> Html {
    FileList::new()
        .file(
            FileItem::new("Contract.pdf", "/files/7", 348_160)
                .author("Ana Rojas")
                .added("2026-12-22T15:04:05Z"),
        )
        .file(FileItem::new("Photos.zip", "/files/8", 1_258_291))
        .to_html()
}

pub fn faq_list() -> Html {
    FaqList::new()
        .question(
            "change-password",
            "How do I change my password?",
            html! { p { "In your account." } },
        )
        .question(
            "phones",
            "Does it work on phones?",
            html! { p { "Yes, from 360 pixels wide." } },
        )
        .to_html()
}

pub fn todo_list() -> Html {
    TodoList::new("tasks", "Before Friday", "/tasks")
        .item(TodoItem::new("Order the laptops", "/tasks/1").done(true))
        .item(TodoItem::new("Call the supplier", "/tasks/2"))
        .to_html()
}

pub fn timeline() -> Html {
    Timeline::new()
        .entry(
            "Ana Rojas",
            LocalTime::new("2026-12-22T15:04:05Z").to_html(),
            html! { "Asked for a laptop." },
        )
        .entry(
            "Luis Soto",
            LocalTime::new("2026-12-23T09:30:00Z").to_html(),
            html! { "Delivered it." },
        )
        .to_html()
}

pub fn board() -> Html {
    Board::new()
        .column(
            "To do",
            [
                html! { "Order the laptops" },
                html! { "Renew the licenses" },
            ],
        )
        .column("Doing", [html! { "Move the archive" }])
        .column("Done", [])
        .to_html()
}

pub fn tree() -> Html {
    let systems = Tree::new()
        .leaf(html! { "Support" })
        .leaf(html! { "Development" });
    Tree::new()
        .branch(html! { "Systems" }, systems, true)
        .leaf(html! { "Legal" })
        .to_html()
}

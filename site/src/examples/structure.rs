use zingy::prelude::*;

pub fn card() -> Html {
    Card::new(html! { p { "Anything goes inside." } })
        .title("Welcome")
        .to_html()
}

pub fn tabs() -> Html {
    Tabs::new("order")
        .panel(
            "Summary",
            html! { p { "Two laptops, for the new office." } },
        )
        .panel(
            "History",
            html! { p { "Ana Rojas asked for them on Monday." } },
        )
        .to_html()
}

pub fn accordion() -> Html {
    Accordion::new("faq")
        .open_item("When does it arrive?", html! { "Within two days." })
        .item("Can it be returned?", html! { "During the first month." })
        .to_html()
}

pub fn details() -> Html {
    Details::new(
        "Conditions",
        html! { p { "It can be returned during the first month." } },
    )
    .to_html()
}

pub fn side_nav() -> Html {
    SideNav::new("Settings")
        .link("Summary", "/settings")
        .group("People")
        .counted_link("Users", "/settings/users", 12)
        .current("/settings")
        .content(html! { p { "The content of the page goes here." } })
        .to_html()
}

pub fn split_view() -> Html {
    // Each address answers the whole page or, to htmx, only the detail.
    SplitView::new("orders", "Orders", "/orders")
        .item("/orders/7", html! { "Order 7" })
        .item("/orders/8", html! { "Order 8" })
        .to_html()
}

pub fn breadcrumbs() -> Html {
    Breadcrumbs::new("Order 7")
        .link("Start", "/")
        .link("Orders", "/orders")
        .to_html()
}

pub fn page_index() -> Html {
    // It finds the titles of the page on its own.
    PageIndex::new("On this page").to_html()
}

pub fn lazy() -> Html {
    // It asks for "/reports/sales" once the rest is on screen.
    Card::new(Lazy::new("/reports/sales").lines(2).to_html())
        .title("Sales")
        .to_html()
}

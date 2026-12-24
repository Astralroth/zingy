use zingy::prelude::*;

pub fn badge() -> Html {
    html! {
        div.row {
            (Badge::new("Draft", Tone::Neutral))
            (Badge::new("New", Tone::Primary))
            (Badge::new("Paid", Tone::Success))
            (Badge::new("Late", Tone::Warning))
            (Badge::new("Rejected", Tone::Danger))
        }
    }
}

pub fn status_dot() -> Html {
    html! {
        div.row {
            (StatusDot::new("Online", Tone::Success))
            (StatusDot::new("Away", Tone::Warning))
            (StatusDot::new("Offline", Tone::Neutral))
        }
    }
}

pub fn avatar() -> Html {
    html! { div.row { (Avatar::new("Ana Rojas")) (Avatar::new("Luis Soto")) } }
}

pub fn avatar_group() -> Html {
    AvatarGroup::new(["Ana Rojas", "Luis Soto", "Eva Díaz", "Zoé Paz"])
        .max(3)
        .to_html()
}

pub fn person_card() -> Html {
    PersonCard::new("Ana Rojas")
        .detail("Systems")
        .email("ana@example.com")
        .to_html()
}

pub fn conversation() -> Html {
    Conversation::new()
        .message(Message::new(
            "Ana Rojas",
            "2026-12-22T15:04:05Z",
            "The laptop doesn't turn on.",
        ))
        .message(Message::new("Luis Soto", "2026-12-22T15:10:00Z", "Did you charge it?").mine(true))
        .to_html()
}

pub fn code_block() -> Html {
    CodeBlock::new("[server]\nport = 3000\naddress = \"127.0.0.1\"")
        .title("settings.toml")
        .highlight(2..=2)
        .to_html()
}

pub fn diff() -> Html {
    Diff::new(
        "Order two laptops for the office.",
        "Order three laptops for the new office.",
    )
    .to_html()
}

pub fn linked_text() -> Html {
    html! { p.text { (LinkedText::new("Written by someone: see https://htmx.org/docs/.")) } }
}

pub fn formatted_text() -> Html {
    FormattedText::new("It is **ready**. See [the manual](https://htmx.org/docs/):\n\n- One\n- Two")
        .to_html()
}

pub fn read_more() -> Html {
    ReadMore::new(html! {
        p { "The new office opens in January. Everybody moves on the same day, so please leave your things in boxes with your name on them the evening before. The boxes will be next to the elevators, and there are more in reception." }
        p { "Screens and chairs are moved by the company, and nobody has to carry them. Laptops go with each person. The network will be off from six in the evening until the next morning." }
    })
    .lines(3)
    .to_html()
}

pub fn picture_link() -> Html {
    PictureLink::new(
        "/pictures/lamp.svg",
        "A desk lamp",
        html! { "See the lamp" },
    )
    .to_html()
}

pub fn gallery() -> Html {
    Gallery::new()
        .picture("/pictures/lamp.svg", "A desk lamp", "/pictures/lamp.svg")
        .picture(
            "/pictures/chair.svg",
            "An office chair",
            "/pictures/chair.svg",
        )
        .picture("/pictures/desk.svg", "A desk", "/pictures/desk.svg")
        .to_html()
}

pub fn before_after() -> Html {
    BeforeAfter::new(
        "How much is seen of each picture",
        ("/pictures/desk.svg", "The desk, empty"),
        ("/pictures/lamp.svg", "The desk lamp"),
    )
    .to_html()
}

pub fn carousel() -> Html {
    Carousel::new("What is new")
        .slide(
            html! { strong { "Orders by phone" } p { "Call the store and they write it down." } },
        )
        .slide(html! { strong { "Longer hours" } p { "We are open until eight." } })
        .to_html()
}

pub fn print_sheet() -> Html {
    PrintSheet::new("Zingy Furniture", "Order 1042")
        .sender_details("12 Main Street\nSpringfield")
        .block("For", html! { "Ana Rojas" })
        .line("Desk lamp", 2, "$ 40.00", "$ 80.00")
        .total("Total", "$ 80.00")
        .notes("It can be returned within 30 days.")
        .to_html()
}

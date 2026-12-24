use zingy::prelude::*;

pub fn alert() -> Html {
    html! {
        (Alert::new("Your changes were saved.", Tone::Success))
        (Alert::new("Your session ends in 5 minutes.", Tone::Warning))
        (Alert::new("The office closes on Friday.", Tone::Primary).closable("office-friday"))
    }
}

pub fn banner() -> Html {
    // To have it on every page: Site::new("Orders").banner(…)
    Banner::new("Maintenance starts in", Tone::Warning)
        .countdown(Countdown::new("2030-01-01T00:00:00Z").over("a moment"))
        .link("Know more", "/status")
        .to_html()
}

pub fn modal() -> Html {
    // "/items/7" answers a Modal, with its title and its content.
    html! {
        div.row {
            (Button::new("Open").tone(Tone::Primary).hx(Hx::get("/items/7").target("#modal")))
            (Button::new("Open at the side").hx(Hx::get("/items/7?side=true").target("#modal")))
        }
    }
}

pub fn notification_bell() -> Html {
    // "/notices" answers with `bell.answer(…)` and a Notice for each one.
    NotificationBell::new("notices", "/notices", 2).to_html()
}

pub fn tour() -> Html {
    Tour::new("site-2026")
        .step(
            ".open-search",
            "Search",
            "It opens any page. Ctrl+K does it too.",
        )
        .step(
            ".theme",
            "Light or dark",
            "At first, it is the one of your system.",
        )
        .to_html()
}

pub fn checklist() -> Html {
    Checklist::new("First steps")
        .item("Create your account", true)
        .item("Create your first customer", false)
        .text("Only the name is needed.")
        .link("/customers")
        .item("Invite someone", false)
        .to_html()
}

pub fn empty_state() -> Html {
    EmptyState::new("There are no orders yet")
        .text("They will appear here.")
        .action(Button::new("New order").tone(Tone::Primary).to_html())
        .to_html()
}

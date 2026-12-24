use zingy::prelude::*;

pub fn button() -> Html {
    html! {
        div.row {
            (Button::new("Save").tone(Tone::Primary))
            (Button::new("Cancel"))
            (Button::new("Delete").tone(Tone::Danger).hx(Hx::delete("/items/7").swap("none").confirm("Delete the lamp?")))
            (Button::new("Not yet").disabled(true))
        }
    }
}

pub fn split_button() -> Html {
    SplitButton::new("save-more", Button::new("Save").tone(Tone::Primary))
        .button(Button::new("Save as a draft"))
        .link("Print", "/orders/7/print")
        .to_html()
}

pub fn menu() -> Html {
    Menu::new("order-menu", "Actions")
        .link("Print", "/orders/7/print")
        .button(Button::new("Duplicate"))
        .button(Button::new("Delete").tone(Tone::Danger))
        .to_html()
}

pub fn shortcuts() -> Html {
    html! {
        (Shortcuts::new()
            .link("g", "All the components", "/components")
            .click("t", "Light or dark", ".theme")
            .focus("c", "City", "#shortcut-city"))
        (Field::new("city", "City").id("shortcut-city").hint("Press C to come here."))
    }
}

pub fn help() -> Html {
    html! {
        div.row {
            span { "Delivery: 2 days" }
            (Help::new("delivery-help", "About the delivery", html! { p { "Working days, from the next one." } }))
        }
    }
}

pub fn copy_text() -> Html {
    CopyText::new("https://example.com/invitation/7f3a").to_html()
}

pub fn theme_button() -> Html {
    ThemeButton::new().to_html()
}

pub fn vote_buttons() -> Html {
    html! {
        (VoteButtons::new("useful", "Was this useful?", "/votes/useful", 12, 3))
        (VoteButtons::like("like-7", "Like", "/votes/like", 41))
    }
}

pub fn back_to_top() -> Html {
    html! {
        p { "Go down a screen and a half, and a button appears in the corner." }
        (BackToTop::new())
    }
}

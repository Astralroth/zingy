//! The themes that can be tried in the guide. Each one is a style sheet like the one that an
//! application would have.

use std::sync::LazyLock;
use zingy::prelude::*;

pub const WARM: &str = include_str!("../assets/themes/warm.css");
pub const COMPACT: &str = include_str!("../assets/themes/compact.css");

/// The styles of this site, and the themes. Each one only applies while its option is chosen, so
/// they need no script and also work in the site as files.
pub static CSS: LazyLock<String> = LazyLock::new(|| {
    let chosen = |name: &str, theme: &str| {
        let root = format!(":root:has([name=look][value={name}]:checked) {{");
        theme.replace(":root {", &root)
    };
    [
        include_str!("../assets/site.css"),
        &chosen("warm", WARM),
        &chosen("compact", COMPACT),
    ]
    .join("\n")
});

/// Changes the page where it is, with something to look at.
pub fn chooser() -> Html {
    let table = Table::new(["Order", "State", ""])
        .row([
            html! { "Desk lamp" },
            Badge::new("Sent", Tone::Success).to_html(),
            html! { div.row { (Button::new("Open")) } },
        ])
        .row([
            html! { "Office chair" },
            Badge::new("Late", Tone::Danger).to_html(),
            html! { div.row { (Button::new("Open")) } },
        ]);
    html! {
        (RadioGroup::new("look", "Theme")
            .option("zingy", "Zingy")
            .option("warm", "Warm")
            .option("compact", "Compact")
            .value("zingy")
            .as_buttons())
        (Alert::new("The office closes on Friday.", Tone::Warning))
        (Card::new(html! {
            h3 { "An order" }
            (Field::new("customer", "Customer"))
            (Checkbox::new("gift", "It is a gift").checked(true))
            div.actions { (Button::new("Cancel")) (Button::new("Save").tone(Tone::Primary)) }
        }))
        (table)
    }
}

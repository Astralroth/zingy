use super::{Button, Checkbox, Menu};
use crate::language::say;
use maud::{Html, html};

/// Button for what is done most often, joined to a menu with the alternatives. The `id`,
/// that of the menu, must be unique on the page.
#[derive(Clone, Debug)]
pub struct SplitButton {
    button: Button,
    menu: Menu,
}

impl SplitButton {
    pub fn new(id: impl Into<String>, button: Button) -> Self {
        Self {
            button,
            menu: Menu::new(id, "").label(say("More options", "Más opciones")),
        }
    }
    /// Adds an alternative to the menu.
    pub fn button(mut self, button: Button) -> Self {
        self.menu = self.menu.button(button);
        self
    }
    /// Adds an alternative to the menu.
    pub fn link(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
        self.menu = self.menu.link(text, url);
        self
    }
    /// What screen readers say of the button that opens the menu, which only has an arrow.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.menu = self.menu.label(text);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! { div.split { (self.button) (self.menu) } }
    }
}

/// Button to go back to the top, for long pages of a [`Site`](crate::Site). It appears in a
/// corner after going down about a screen and a half. Best at the end of the page, so that
/// the keyboard gets to it there.
#[derive(Clone, Debug)]
pub struct BackToTop(String);

impl Default for BackToTop {
    fn default() -> Self {
        Self::new()
    }
}

impl BackToTop {
    pub fn new() -> Self {
        Self(say("Back to top", "Volver arriba").into())
    }
    /// What it does, for screen readers and on hover.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.0 = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        // Shown by zingy.js.
        html! {
            button.button.neutral.back-to-top type="button" title=(self.0) aria-label=(self.0) hidden { "↑" }
        }
    }
}

/// Keyboard shortcuts of a page, each with a single key, and a small button that shows them,
/// as does the "?" key. They do nothing while someone types or has a window or a menu open.
/// Whoever is bothered by them can turn them off there, and the browser remembers it. Only
/// one per page, outside of any form.
#[derive(Clone, Debug)]
pub struct Shortcuts {
    items: Vec<Shortcut>,
    texts: [String; 3],
    close_label: String,
}

#[derive(Clone, Debug)]
struct Shortcut {
    key: String,
    text: String,
    /// As zingy.js knows it.
    action: &'static str,
    /// Address or CSS selector.
    to: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self::new()
    }
}

impl Shortcuts {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            texts: [
                say("Keyboard shortcuts", "Atajos de teclado").into(),
                say("Show the shortcuts", "Ver los atajos").into(),
                say("Use the shortcuts", "Usar los atajos").into(),
            ],
            close_label: say("Close", "Cerrar").into(),
        }
    }
    /// Goes to another page.
    pub fn link(
        self,
        key: impl Into<String>,
        text: impl Into<String>,
        url: impl Into<String>,
    ) -> Self {
        self.add(key.into(), text.into(), "link", url.into())
    }
    /// Presses what has that CSS selector. If it isn't there, it does nothing.
    pub fn click(
        self,
        key: impl Into<String>,
        text: impl Into<String>,
        selector: impl Into<String>,
    ) -> Self {
        self.add(key.into(), text.into(), "click", selector.into())
    }
    /// Goes to the field with that CSS selector. If it isn't there, it does nothing.
    pub fn focus(
        self,
        key: impl Into<String>,
        text: impl Into<String>,
        selector: impl Into<String>,
    ) -> Self {
        self.add(key.into(), text.into(), "focus", selector.into())
    }
    fn add(mut self, key: String, text: String, action: &'static str, to: String) -> Self {
        self.items.push(Shortcut {
            key,
            text,
            action,
            to,
        });
        self
    }
    /// The title, also of the button, what "?" does, and the switch to turn them off.
    pub fn texts(
        mut self,
        title: impl Into<String>,
        show: impl Into<String>,
        switch: impl Into<String>,
    ) -> Self {
        self.texts = [title.into(), show.into(), switch.into()];
        self
    }
    /// Text of the close button for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close_label = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let [title, show, switch] = &self.texts;
        html! {
            div.shortcuts {
                button.help type="button" title=(title) aria-label=(title) aria-haspopup="dialog" { "?" }
                dialog aria-labelledby="shortcuts-title" {
                    header {
                        h2 id="shortcuts-title" { (title) }
                        (Button::new("×").label(&self.close_label).close_modal())
                    }
                    ul {
                        @for item in &self.items {
                            li data-key=(item.key) data-action=(item.action) data-to=(item.to) {
                                kbd { (item.key) } span { (item.text) }
                            }
                        }
                        li { kbd { "?" } span { (show) } }
                    }
                    // zingy.js turns it off if the browser remembers so.
                    (Checkbox::new("shortcuts", switch).switch().checked(true))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Hx, components::Tone};

    #[test]
    fn joins_a_button_to_its_menu() {
        let main = Button::new("Save")
            .tone(Tone::Primary)
            .hx(Hx::post("/save"));
        let split = SplitButton::new("save-more", main)
            .link("<Print>", "/print?a=1&b=2")
            .button(Button::new("Delete"));
        let html = split.html().into_string();
        assert!(html.contains("hx-post=\"/save\"") && html.contains("popovertarget=\"save-more\""));
        assert!(html.contains("aria-label=\"More options\""));
        assert!(html.contains("&lt;Print&gt;") && html.contains("/print?a=1&amp;b=2"));
        assert_eq!(html.matches("<li>").count(), 2);
        let html = split.label("Más opciones").html().into_string();
        assert!(html.contains("aria-label=\"Más opciones\"") && !html.contains("More options"));
    }

    #[test]
    fn starts_hidden_at_the_top() {
        let html = BackToTop::new().label("\"Up\"").html().into_string();
        assert!(html.contains("aria-label=\"&quot;Up&quot;\" hidden>"));
    }

    #[test]
    fn lists_each_shortcut() {
        let html = Shortcuts::new()
            .link("n", "New <b>", "/new?a=1&b=2")
            .click("e", "Edit", "#edit")
            .focus("/", "Search", "[name=\"q\"]")
            .html()
            .into_string();
        for expected in [
            "data-key=\"n\" data-action=\"link\" data-to=\"/new?a=1&amp;b=2\"",
            "<kbd>n</kbd><span>New &lt;b&gt;</span>",
            "data-key=\"e\" data-action=\"click\" data-to=\"#edit\"",
            "data-key=\"/\" data-action=\"focus\" data-to=\"[name=&quot;q&quot;]\"",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        assert_eq!(html.matches("<kbd>").count(), 4);
    }

    #[test]
    fn without_shortcuts_only_shows_the_list() {
        let shortcuts = Shortcuts::new()
            .texts("Atajos", "Ver los atajos", "Usar los atajos")
            .close_label("Cerrar");
        let html = shortcuts.html().into_string();
        assert!(!html.contains("data-key") && html.contains("<kbd>?</kbd>"));
        for text in ["Atajos", "Ver los atajos", "Usar los atajos", "Cerrar"] {
            assert!(html.contains(text), "{text}");
        }
        assert!(!html.contains("shortcuts</") && !html.contains("Close"));
    }
}

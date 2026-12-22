use crate::Hx;
use maud::{Html, html};

/// Visual intent of a component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Primary,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub(crate) fn class(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
        }
    }
}

/// Button. Without `hx` or `submit` it does nothing on its own.
#[derive(Clone, Debug)]
pub struct Button {
    text: String,
    id: Option<String>,
    tone: Tone,
    hx: Hx,
    submit: bool,
    close: bool,
    disabled: bool,
    label: Option<String>,
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            id: None,
            tone: Tone::Neutral,
            hx: Hx::default(),
            submit: false,
            close: false,
            disabled: false,
            label: None,
        }
    }
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
    pub fn hx(mut self, hx: Hx) -> Self {
        self.hx = hx;
        self
    }
    /// Submits the form that contains it.
    pub fn submit(mut self) -> Self {
        self.submit = true;
        self
    }
    /// Closes the modal that contains it.
    pub fn close_modal(mut self) -> Self {
        self.close = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Without repeating it in the page. If it is in something that reloads, that way it
    /// keeps the focus.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// Text for screen readers when the visible one is ambiguous ("Edit").
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = Some(text.into());
        self
    }

    /// Sends the fields inside `selector` too, unless it already says which ones.
    pub(super) fn including(mut self, selector: &str) -> Self {
        self.hx.include.get_or_insert_with(|| selector.into());
        self
    }

    pub(super) fn html(&self) -> Html {
        let hx = &self.hx;
        html! {
            button id=[&self.id] class={ "button " (self.tone.class()) }
                type=(if self.submit { "submit" } else { "button" })
                disabled[self.disabled]
                data-close-modal[self.close]
                aria-label=[&self.label]
                hx-get=[&hx.get] hx-post=[&hx.post] hx-put=[&hx.put] hx-delete=[&hx.delete]
                hx-target=[&hx.target] hx-swap=[&hx.swap]
                hx-include=[&hx.include] hx-confirm=[&hx.confirm] hx-push-url=[hx.push_url]
            { (self.text) }
        }
    }
}

/// Short status label.
#[derive(Clone, Debug)]
pub struct Badge(String, Tone);

impl Badge {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self(text.into(), tone)
    }

    pub(super) fn html(&self) -> Html {
        html! { span class={ "badge " (self.1.class()) } { (self.0) } }
    }
}

/// Message that stays on the page. For temporary ones, use `Actions::toast`.
#[derive(Clone, Debug)]
pub struct Alert(String, Tone);

impl Alert {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self(text.into(), tone)
    }

    pub(super) fn html(&self) -> Html {
        let role = if self.1 == Tone::Danger {
            "alert"
        } else {
            "note"
        };
        html! { div class={ "alert " (self.1.class()) } role=(role) { (self.0) } }
    }
}

/// Box with an optional title.
#[derive(Clone, Debug)]
pub struct Card {
    title: Option<String>,
    body: Html,
}

impl Card {
    pub fn new(body: Html) -> Self {
        Self { title: None, body }
    }
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            section.card {
                @if let Some(title) = &self.title { h2 { (title) } }
                (self.body)
            }
        }
    }
}

/// Text to take somewhere else, such as a link, with a button to copy it.
#[derive(Clone, Debug)]
pub struct CopyText {
    text: String,
    button: String,
    copied: String,
}

impl CopyText {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            button: "Copy".into(),
            copied: "Copied.".into(),
        }
    }
    /// Text of the button, and of the message once copied.
    pub fn texts(mut self, button: impl Into<String>, copied: impl Into<String>) -> Self {
        self.button = button.into();
        self.copied = copied.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.copy {
                code { (self.text) }
                button.button.neutral type="button" data-copied=(self.copied) { (self.button) }
            }
        }
    }
}

/// Modal window. Opens by itself when it arrives as a response targeting `#modal`.
#[derive(Clone, Debug)]
pub struct Modal {
    title: String,
    body: Html,
    close_label: String,
    side: bool,
}

impl Modal {
    pub fn new(title: impl Into<String>, body: Html) -> Self {
        Self {
            title: title.into(),
            body,
            close_label: "Close".into(),
            side: false,
        }
    }
    /// Takes one side of the screen, from top to bottom, for longer content.
    pub fn side(mut self) -> Self {
        self.side = true;
        self
    }
    /// Text of the close button for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close_label = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            dialog.side[self.side] aria-labelledby="modal-title" {
                header {
                    h2 id="modal-title" { (self.title) }
                    (Button::new("×").label(&self.close_label).close_modal())
                }
                (self.body)
            }
        }
    }
}

/// Tabs whose content is already loaded, with [`panel`](Self::panel), or that ask for it when
/// chosen, with [`link`](Self::link). The `id` must be unique on the page.
///
/// With links, each one has its own address, and only `target` changes. Put the tabs inside
/// it, so that the answer brings them with the new one marked:
///
/// ```
/// use zingy::prelude::*;
///
/// fn list(state: &str) -> Html {
///     html! {
///         div id="list" {
///             (Tabs::new("states").label("State").target("#list")
///                 .link("All", "/orders", state.is_empty())
///                 .link("Sent", "/orders?state=sent", state == "sent"))
///             p { "The orders" }
///         }
///     }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Tabs {
    id: String,
    panels: Vec<(String, Html)>,
    links: Vec<(String, String, bool)>,
    target: Option<String>,
    label: Option<String>,
}

impl Tabs {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            panels: Vec::new(),
            links: Vec::new(),
            target: None,
            label: None,
        }
    }
    /// Adds a tab that asks for its content. If there are any, the panels aren't shown.
    pub fn link(mut self, title: impl Into<String>, url: impl Into<String>, current: bool) -> Self {
        self.links.push((title.into(), url.into(), current));
        self
    }
    /// CSS selector of what the links replace. Without it, they load the whole page.
    pub fn target(mut self, selector: impl Into<String>) -> Self {
        self.target = Some(selector.into());
        self
    }
    /// What the tabs are for, for screen readers.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = Some(text.into());
        self
    }
    pub fn panel(mut self, title: impl Into<String>, content: Html) -> Self {
        self.panels.push((title.into(), content));
        self
    }

    /// They change the address, so for screen readers they are links and not tabs.
    fn links_html(&self) -> Html {
        let swap = self.target.as_ref().map(|_| "outerHTML");
        let push = self.target.as_ref().map(|_| "true");
        html! {
            nav.views aria-label=[&self.label] {
                @for (i, (title, url, current)) in self.links.iter().enumerate() {
                    // With an id, htmx gives it back the focus.
                    a id={ (self.id) "-tab-" (i) } href=(url)
                        hx-get=[self.target.as_ref().map(|_| url)] hx-target=[&self.target]
                        hx-swap=[swap] hx-push-url=[push]
                        aria-current=[current.then_some("true")]
                    { (title) }
                }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        if !self.links.is_empty() {
            return self.links_html();
        }
        html! {
            div.tabs {
                div role="tablist" aria-label=[&self.label] {
                    @for (i, (title, _)) in self.panels.iter().enumerate() {
                        button type="button" role="tab"
                            id={ (self.id) "-tab-" (i) } aria-controls={ (self.id) "-panel-" (i) }
                            aria-selected=(i == 0) tabindex=(if i == 0 { "0" } else { "-1" })
                        { (title) }
                    }
                }
                @for (i, (_, content)) in self.panels.iter().enumerate() {
                    div role="tabpanel" id={ (self.id) "-panel-" (i) }
                        aria-labelledby={ (self.id) "-tab-" (i) } hidden[i != 0]
                    { (content) }
                }
            }
        }
    }
}

/// Button to change between light and dark. Until it is used, the page follows the system.
/// The choice is kept in that browser.
#[derive(Clone, Debug)]
pub struct ThemeButton(String);

impl Default for ThemeButton {
    fn default() -> Self {
        Self::new()
    }
}

impl ThemeButton {
    pub fn new() -> Self {
        Self("Change between light and dark".into())
    }
    /// What it does, for screen readers and on hover.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.0 = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! { button.button.neutral.theme type="button" title=(self.0) aria-label=(self.0) { "◐" } }
    }
}

/// Date, with or without time, shown in the format of whoever is looking. The time
/// is shown in their time zone.
#[derive(Clone, Debug)]
pub struct LocalTime(String);

impl LocalTime {
    /// Receives it in UTC, such as `2026-12-22T15:04:05Z`, or a day, such as `2026-12-22`.
    pub fn new(utc: impl Into<String>) -> Self {
        Self(utc.into())
    }

    pub(super) fn html(&self) -> Html {
        // Without JavaScript, it stays like this.
        html! { time datetime=(self.0) { (self.0.replace('T', " ").replace('Z', " UTC")) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_can_be_links() {
        let tabs = Tabs::new("t")
            .link("All", "/a", false)
            .link("Some", "/a?b=1&c=2", true);
        let whole = tabs.html().into_string();
        assert!(!whole.contains("hx-") && !whole.contains("role=\"tab\""));
        let html = tabs.target("#list").label("Filter").html().into_string();
        assert!(html.contains("<nav class=\"views\" aria-label=\"Filter\">"));
        assert!(html.contains("id=\"t-tab-0\" href=\"/a\" hx-get=\"/a\" hx-target=\"#list\""));
        assert!(html.contains("hx-push-url=\"true\" aria-current=\"true\">Some</a>"));
        assert_eq!(html.matches("aria-current").count(), 1);

        let html = Tabs::new("t").panel("One", html! { "1" }).html();
        assert!(html.into_string().contains("role=\"tabpanel\""));
    }
}

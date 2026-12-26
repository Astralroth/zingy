use crate::{Hx, language::say};
use maud::{Html, html};

/// Visual intent of a component.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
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

/// Does something when pressed. Without `hx` or `submit` it does nothing on its own.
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
pub struct Alert {
    text: String,
    tone: Tone,
    closable: Option<String>,
    close: String,
}

impl Alert {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            closable: None,
            close: say("Close", "Cerrar").into(),
        }
    }
    /// Adds a button to close it. This browser remembers the `key` and doesn't show it
    /// again: use another one for each new message.
    pub fn closable(mut self, key: impl Into<String>) -> Self {
        self.closable = Some(key.into());
        self
    }
    /// The button of [`Self::closable`], for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let role = if self.tone == Tone::Danger {
            "alert"
        } else {
            "note"
        };
        html! {
            // zingy.js shows it, unless someone closed it before.
            div class={ "alert " (self.tone.class()) } role=(role) data-key=[&self.closable] hidden[self.closable.is_some()] {
                (self.text)
                @if self.closable.is_some() {
                    button.close-alert type="button" aria-label=(self.close) { "×" }
                }
            }
        }
    }
}

/// Link to a picture that opens it over the page, without leaving it. It isn't requested
/// until then, unless `content` is a small copy of it.
#[derive(Clone, Debug)]
pub struct PictureLink {
    url: String,
    description: String,
    content: Html,
    close: String,
}

impl PictureLink {
    /// `description` is for whoever can't see it.
    pub fn new(url: impl Into<String>, description: impl Into<String>, content: Html) -> Self {
        Self {
            url: url.into(),
            description: description.into(),
            content,
            close: say("Close", "Cerrar").into(),
        }
    }
    /// The button that closes it, for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            a href=(self.url) data-picture=(self.description) data-close-label=(self.close) aria-haspopup="dialog" { (self.content) }
        }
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
            button: say("Copy", "Copiar").into(),
            copied: say("Copied.", "Copiado.").into(),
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
            close_label: say("Close", "Cerrar").into(),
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

/// Tabs whose content is already loaded. The `id` must be unique on the page.
#[derive(Clone, Debug)]
pub struct Tabs {
    id: String,
    panels: Vec<(String, Html)>,
}

impl Tabs {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            panels: Vec::new(),
        }
    }
    pub fn panel(mut self, title: impl Into<String>, content: Html) -> Self {
        self.panels.push((title.into(), content));
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.tabs {
                div role="tablist" {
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
        Self(
            say(
                "Change between light and dark",
                "Cambiar entre claro y oscuro",
            )
            .into(),
        )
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
/// is shown in their time zone. If the application has chosen its language with
/// [`set_language`](crate::set_language), it is in that one.
#[derive(Clone, Debug)]
pub struct LocalTime {
    utc: String,
    relative: bool,
}

impl LocalTime {
    /// Receives it in UTC, such as `2026-12-22T15:04:05Z`, or a day, such as `2026-12-22`.
    pub fn new(utc: impl Into<String>) -> Self {
        Self {
            utc: utc.into(),
            relative: false,
        }
    }

    pub(super) fn html(&self) -> Html {
        // Without JavaScript, it stays like this.
        let text = self.utc.replace('T', " ").replace('Z', " UTC");
        html! { time datetime=(self.utc) data-relative[self.relative] { (text) } }
    }

    /// During the first week, says how long ago it was, such as "3 hours ago". The date is
    /// seen on hover.
    pub fn relative(mut self) -> Self {
        self.relative = true;
        self
    }
}

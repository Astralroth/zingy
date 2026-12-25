//! Components to move around, and to show things only when needed.

use super::{Button, Tone};
use crate::Hx;
use crate::language::say;
use maud::{Html, html};

/// Where this page is. The last one, without a link, is the page itself.
#[derive(Clone, Debug)]
pub struct Breadcrumbs {
    links: Vec<(String, String)>,
    current: String,
    label: String,
}

impl Breadcrumbs {
    pub fn new(current: impl Into<String>) -> Self {
        Self {
            links: Vec::new(),
            current: current.into(),
            label: say("Breadcrumbs", "Ruta de navegación").into(),
        }
    }
    /// Adds a page above this one, starting with the one furthest up.
    pub fn link(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
        self.links.push((text.into(), url.into()));
        self
    }
    /// Name of this navigation for screen readers.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            nav.breadcrumbs aria-label=(self.label) {
                ol {
                    @for (text, url) in &self.links { li { a href=(url) { (text) } } }
                    li { span aria-current="page" { (self.current) } }
                }
            }
        }
    }
}

/// Links to each part of a long page. It finds them on its own: they are the titles of the
/// cards and any other `h2`.
#[derive(Clone, Debug)]
pub struct PageIndex(String);

impl PageIndex {
    /// `title` goes before the links, such as "On this page".
    pub fn new(title: impl Into<String>) -> Self {
        Self(title.into())
    }

    pub(super) fn html(&self) -> Html {
        html! {
            // Filled and shown by zingy.js.
            nav.page-index aria-label=(self.0) hidden { strong { (self.0) } ul {} }
        }
    }
}

/// Button with a question mark that explains something next to it. It also works by touch
/// and with the keyboard, unlike what only appears on hover. The `id` must be unique on
/// the page.
#[derive(Clone, Debug)]
pub struct Help {
    id: String,
    label: String,
    content: Html,
}

impl Help {
    /// `label` is what screen readers say, such as "About priorities".
    pub fn new(id: impl Into<String>, label: impl Into<String>, content: Html) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            content,
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            button.help id={ "button-" (self.id) } type="button" popovertarget=(self.id) aria-label=(self.label) { "?" }
            div."menu explanation" id=(self.id) popover { (self.content) }
        }
    }
}

/// Content that opens and closes. Works without JavaScript.
#[derive(Clone, Debug)]
pub struct Details {
    title: String,
    body: Html,
    open: bool,
    group: Option<String>,
    id: Option<String>,
}

impl Details {
    pub fn new(title: impl Into<String>, body: Html) -> Self {
        Self {
            title: title.into(),
            body,
            open: false,
            group: None,
            id: None,
        }
    }
    pub fn open(mut self) -> Self {
        self.open = true;
        self
    }
    /// Opening one closes the others in the same group.
    pub fn group(mut self, name: impl Into<String>) -> Self {
        self.group = Some(name.into());
        self
    }
    /// For [`FaqList`](super::FaqList), where a link to it opens it.
    pub(super) fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            details id=[&self.id] open[self.open] name=[&self.group] {
                summary { (self.title) }
                div { (self.body) }
            }
        }
    }
}

/// Things inside other things, such as folders or departments. Works without JavaScript.
#[derive(Clone, Debug, Default)]
pub struct Tree(Vec<(Html, Option<(Tree, bool)>)>);

impl Tree {
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds something with nothing inside.
    pub fn leaf(mut self, content: Html) -> Self {
        self.0.push((content, None));
        self
    }
    /// Adds something with others inside, which may start in sight.
    pub fn branch(mut self, content: Html, inside: Tree, open: bool) -> Self {
        self.0.push((content, Some((inside, open))));
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            ul.tree {
                @for (content, inside) in &self.0 {
                    li {
                        @if let Some((inside, open)) = inside {
                            details open[*open] { summary { (content) } (inside.html()) }
                        } @else { (content) }
                    }
                }
            }
        }
    }
}

/// Part of the page that is requested once the rest is on screen, for whatever takes
/// long. The response to `url` replaces it.
#[derive(Clone, Debug)]
pub struct Lazy {
    url: String,
    trigger: &'static str,
    lines: usize,
    texts: [String; 3],
}

impl Lazy {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            trigger: "load",
            lines: 0,
            texts: [
                say("Loading…", "Cargando…").into(),
                say("It could not be loaded.", "No se pudo cargar.").into(),
                say("Try again", "Reintentar").into(),
            ],
        }
    }
    /// Waits until it comes into view.
    pub fn when_visible(mut self) -> Self {
        self.trigger = "revealed";
        self
    }
    /// Shows the outline of this many lines meanwhile, instead of the text. The closer to
    /// what arrives, the less the page moves.
    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines;
        self
    }
    /// Text while it loads, if it fails and of the button to try again.
    pub fn texts(
        mut self,
        loading: impl Into<String>,
        failed: impl Into<String>,
        retry: impl Into<String>,
    ) -> Self {
        self.texts = [loading.into(), failed.into(), retry.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let [loading, failed, retry] = &self.texts;
        let again = Hx::get(&self.url).target("closest .lazy").swap("outerHTML");
        html! {
            div.lazy hx-get=(self.url) hx-trigger=(self.trigger) hx-target="this" hx-swap="outerHTML" {
                div.loading role="status" {
                    @if self.lines == 0 { span.spinner aria-hidden="true" {} (loading) } @else {
                        span.unseen { (loading) }
                        @for _ in 0..self.lines { div.outline {} }
                    }
                }
                // Shown by zingy.js.
                div.failed hidden { p { (failed) } (Button::new(retry).hx(again)) }
            }
        }
    }
}

/// Button that opens a list of actions. The `id` must be unique on the page.
#[derive(Clone, Debug)]
pub struct Menu {
    id: String,
    text: String,
    label: Option<String>,
    items: Vec<Html>,
}

impl Menu {
    pub fn new(id: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            label: None,
            items: Vec::new(),
        }
    }
    /// Text for screen readers when the visible one is ambiguous ("Actions").
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = Some(text.into());
        self
    }
    pub fn button(mut self, button: Button) -> Self {
        self.items.push(button.html());
        self
    }
    pub fn link(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
        let (text, url) = (text.into(), url.into());
        self.items
            .push(html! { a class={ "button " (Tone::Neutral.class()) } href=(url) { (text) } });
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            // With an id, htmx gives it back the focus if what surrounds it reloads.
            button.button.neutral.menu-button id={ "button-" (self.id) } type="button" popovertarget=(self.id) aria-label=[&self.label] { (self.text) }
            ul.menu id=(self.id) popover { @for item in &self.items { li { (item) } } }
        }
    }
}

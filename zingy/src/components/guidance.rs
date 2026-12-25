use super::{Badge, Button, Lazy, LocalTime, Progress, Tone};
use crate::language::say;
use maud::{Html, html};

/// Bell with how many notices are new. Pressing it opens a panel and asks `url` for them, which
/// answers with [`Self::answer`] of the same bell. That also updates the number. The `id` must
/// be unique on the page.
#[derive(Clone, Debug)]
pub struct NotificationBell {
    id: String,
    url: String,
    count: u64,
    event: Option<String>,
    lazy: Lazy,
    texts: [String; 3],
}

impl NotificationBell {
    /// `count` is how many are new.
    pub fn new(id: impl Into<String>, url: impl Into<String>, count: u64) -> Self {
        let url = url.into();
        Self {
            id: id.into(),
            lazy: Lazy::new(&url),
            url,
            count,
            event: None,
            texts: [
                say("Notifications", "Notificaciones").into(),
                say("{count} new", "Nuevas: {count}").into(),
                say("There are no notifications.", "No hay notificaciones.").into(),
            ],
        }
    }
    /// Updates the number with this event of [`Actions`](crate::Actions) or
    /// [`Live`](crate::Live). If the panel is open, it stays as it is.
    pub fn refresh_on(mut self, event: impl Into<String>) -> Self {
        self.event = Some(event.into());
        self
    }
    /// The title, how many are new, for screen readers and with `{count}` in its place, and
    /// what the panel says without any notices.
    pub fn texts(
        mut self,
        title: impl Into<String>,
        new: impl Into<String>,
        empty: impl Into<String>,
    ) -> Self {
        self.texts = [title.into(), new.into(), empty.into()];
        self
    }
    /// Text while the notices load, if they fail and of the button to try again.
    pub fn loading_texts(
        mut self,
        loading: impl Into<String>,
        failed: impl Into<String>,
        retry: impl Into<String>,
    ) -> Self {
        self.lazy = self.lazy.texts(loading, failed, retry);
        self
    }

    /// What `url` answers: the notices, and the number for the bell.
    pub fn answer(&self, notices: impl IntoIterator<Item = Notice>) -> Html {
        let mut notices = notices.into_iter().peekable();
        html! {
            div {
                @if notices.peek().is_none() { p.empty { (self.texts[2]) } } @else {
                    ul.notices { @for notice in notices { (notice.html()) } }
                }
            }
            (self.number(true))
        }
    }

    /// `apart` is for an answer, where htmx takes it to the bell.
    fn number(&self, apart: bool) -> Html {
        let [title, new, _] = &self.texts;
        html! {
            span id={ (self.id) "-count" } hx-swap-oob=[apart.then_some("true")] {
                span.unseen {
                    (title)
                    @if self.count > 0 { ": " (new.replace("{count}", &self.count.to_string())) }
                }
                @if self.count > 0 {
                    span.bell-count aria-hidden="true" {
                        @if self.count > 9 { "9+" } @else { (self.count) }
                    }
                }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        let event = self.event.as_ref();
        html! {
            div.bell {
                button.button.neutral id={ "button-" (self.id) } type="button" popovertarget=(self.id) title=(self.texts[0]) {
                    svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" {
                        path d="M8 1.5v1M3 11.5c1-1 1.2-2.3 1.2-4.5a3.8 3.8 0 0 1 7.6 0c0 2.2.2 3.5 1.2 4.5zM6.5 14a1.7 1.7 0 0 0 3 0" {}
                    }
                    // Only the number of the answer is used: the button keeps the focus.
                    span hx-get=[event.map(|_| &self.url)] hx-trigger=[event.map(|event| format!("{event} from:body"))] hx-swap=[event.map(|_| "none")] {
                        (self.number(false))
                    }
                }
                div.menu.bell-panel id=(self.id) popover role="group" aria-labelledby={ (self.id) "-title" } {
                    p id={ (self.id) "-title" } { strong { (self.texts[0]) } }
                    // Each time it opens, zingy.js puts a copy of the template here.
                    div.bell-content {}
                    template { (self.lazy) }
                }
            }
        }
    }
}

/// One of the notices of a [`NotificationBell`].
#[derive(Clone, Debug)]
pub struct Notice {
    text: String,
    time: LocalTime,
    url: Option<String>,
    unread: bool,
    label: String,
}

impl Notice {
    /// `utc` is when it happened, as in [`LocalTime::new`].
    pub fn new(text: impl Into<String>, utc: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            time: LocalTime::new(utc).relative(),
            url: None,
            unread: false,
            label: say("New", "Nueva").into(),
        }
    }
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
    /// Marks it as new.
    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }
    /// What the mark of the new ones says.
    pub fn unread_text(mut self, text: impl Into<String>) -> Self {
        self.label = text.into();
        self
    }

    fn html(&self) -> Html {
        html! {
            li.unread[self.unread] {
                @if let Some(url) = &self.url { a href=(url) { (self.text) } } @else { span { (self.text) } }
                div.row {
                    span.muted { (self.time) }
                    @if self.unread { (Badge::new(&self.label, Tone::Primary)) }
                }
            }
        }
    }
}

/// Guided visit of a page, and the button that starts it. The first time, it starts by itself:
/// the browser remembers the `key` once it is closed. Only one per page, outside of any form.
#[derive(Clone, Debug)]
pub struct Tour {
    key: String,
    steps: Vec<[String; 3]>,
    label: String,
    texts: [String; 4],
    close: String,
}

impl Tour {
    /// With another `key`, it starts by itself again, such as after changing it.
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            steps: Vec::new(),
            label: say("Take the tour", "Ver el recorrido").into(),
            texts: [
                say("Back", "Atrás").into(),
                say("Next", "Siguiente").into(),
                say("Done", "Listo").into(),
                say("{number} of {total}", "{number} de {total}").into(),
            ],
            close: say("Close", "Cerrar").into(),
        }
    }
    /// Shows what has that CSS selector. If it isn't there or can't be seen, such as a menu
    /// that is closed on small screens, this step is skipped.
    pub fn step(
        mut self,
        selector: impl Into<String>,
        title: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        self.steps
            .push([selector.into(), title.into(), text.into()]);
        self
    }
    /// The button that starts it, and its name for screen readers.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = text.into();
        self
    }
    /// The buttons to go back, to go on and to end, and which step it is, with `{number}` and
    /// `{total}` in their place.
    pub fn texts(
        mut self,
        back: impl Into<String>,
        next: impl Into<String>,
        done: impl Into<String>,
        position: impl Into<String>,
    ) -> Self {
        self.texts = [back.into(), next.into(), done.into(), position.into()];
        self
    }
    /// Text of the close button for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let [back, next, done, position] = &self.texts;
        html! {
            @if !self.steps.is_empty() {
                div.tour data-key=(self.key) {
                    button.button.neutral.tour-start type="button" aria-haspopup="dialog" { (self.label) }
                    // It takes the whole screen, to darken all but what is being shown.
                    dialog aria-label=(self.label) aria-describedby="tour-steps" {
                        div.tour-mark {}
                        div.tour-box {
                            (Button::new("×").label(&self.close).close_modal())
                            div id="tour-steps" aria-live="polite" {
                                @for [selector, title, text] in &self.steps {
                                    div.tour-step data-selector=(selector) hidden {
                                        p { strong { (title) } }
                                        p { (text) }
                                    }
                                }
                            }
                            div.row {
                                span.muted.tour-position data-text=(position) {}
                                button.button.neutral.tour-back type="button" { (back) }
                                button.button.primary.tour-next type="button" data-next=(next) data-done=(done) { (next) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// First steps for someone who starts, such as "Create your first customer". The server says
/// which ones are done.
#[derive(Clone, Debug)]
pub struct Checklist {
    label: String,
    items: Vec<ChecklistItem>,
    closable: Option<String>,
    texts: [String; 3],
    close: String,
}

#[derive(Clone, Debug)]
struct ChecklistItem {
    title: String,
    done: bool,
    text: Option<String>,
    url: Option<String>,
}

impl Checklist {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            items: Vec::new(),
            closable: None,
            texts: [
                say("Done", "Listo").into(),
                say("To do", "Por hacer").into(),
                say(
                    "That's all: everything is ready.",
                    "Eso es todo: ya está listo.",
                )
                .into(),
            ],
            close: say("Close", "Cerrar").into(),
        }
    }
    pub fn item(mut self, title: impl Into<String>, done: bool) -> Self {
        self.items.push(ChecklistItem {
            title: title.into(),
            done,
            text: None,
            url: None,
        });
        self
    }
    /// Explains the last one added.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.text = Some(text.into());
        }
        self
    }
    /// Where the last one added is done.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        if let Some(last) = self.items.last_mut() {
            last.url = Some(url.into());
        }
        self
    }
    /// Adds a button to close it. This browser remembers the `key` and doesn't show it again.
    pub fn closable(mut self, key: impl Into<String>) -> Self {
        self.closable = Some(key.into());
        self
    }
    /// What screen readers say of the ones that are done and of the others, and what appears
    /// when all of them are done.
    pub fn texts(
        mut self,
        done: impl Into<String>,
        pending: impl Into<String>,
        all_done: impl Into<String>,
    ) -> Self {
        self.texts = [done.into(), pending.into(), all_done.into()];
        self
    }
    /// The button of [`Self::closable`], for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let [done, pending, all_done] = &self.texts;
        let total = self.items.len();
        let count = self.items.iter().filter(|item| item.done).count();
        html! {
            @if total > 0 {
                // zingy.js shows it, unless someone closed it before.
                section.checklist aria-label=(self.label) data-key=[&self.closable] hidden[self.closable.is_some()] {
                    (Progress::new(&self.label, count as u64, total as u64))
                    @if count == total { p.all-done { (all_done) } }
                    ul {
                        @for item in &self.items {
                            li.done[item.done] {
                                span.check aria-hidden="true" { @if item.done { "✓" } }
                                div {
                                    span.unseen { (if item.done { done } else { pending }) ": " }
                                    @if let Some(url) = &item.url { a href=(url) { (item.title) } } @else { (item.title) }
                                    @if let Some(text) = &item.text { p.muted { (text) } }
                                }
                            }
                        }
                    }
                    @if self.closable.is_some() {
                        button.close-alert type="button" aria-label=(self.close) { "×" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bell_says_how_many_are_new() {
        let bell = |count| {
            let bell = NotificationBell::new("bell", "/notices", count);
            bell.html().into_string()
        };
        let none = bell(0);
        assert!(none.contains("<span class=\"unseen\">Notifications</span>"));
        assert!(!none.contains("class=\"bell-count\""));
        for (count, shown) in [(1, "1"), (9, "9"), (10, "9+"), (u64::MAX, "9+")] {
            let html = bell(count);
            assert!(html.contains(&format!("Notifications: {count} new</span>")));
            assert!(html.contains(&format!("aria-hidden=\"true\">{shown}</span>")));
        }
    }

    #[test]
    fn the_bell_asks_for_its_number_only_with_an_event() {
        let bell = NotificationBell::new("bell", "/notices?a=1&b=2", 1);
        // The one of the panel.
        assert_eq!(bell.html().into_string().matches("hx-trigger").count(), 1);
        let html = bell.refresh_on("notices").html().into_string();
        assert!(html.contains(
            "hx-get=\"/notices?a=1&amp;b=2\" hx-trigger=\"notices from:body\" hx-swap=\"none\""
        ));
        // In a page, htmx would take it out of its place.
        assert!(!html.contains("hx-swap-oob"));
    }

    #[test]
    fn answers_the_notices_and_the_number() {
        let bell = NotificationBell::new("bell", "/notices", 1);
        let html = bell
            .answer([
                Notice::new("Order <1>", "2026-12-22T15:04:05Z")
                    .link("/orders?a=1&b=2")
                    .unread(true),
                Notice::new("Old", "2026-12-20"),
            ])
            .into_string();
        for expected in [
            "<li class=\"unread\"><a href=\"/orders?a=1&amp;b=2\">Order &lt;1&gt;</a>",
            "datetime=\"2026-12-22T15:04:05Z\" data-relative",
            "<span>Old</span>",
            "<span id=\"bell-count\" hx-swap-oob=\"true\">",
            "Notifications: 1 new",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        assert_eq!(html.matches(">New</span>").count(), 1);
        let none = bell.answer([]).into_string();
        assert!(none.contains("There are no notifications.") && !none.contains("<ul"));
    }

    #[test]
    fn translates_the_bell() {
        let bell = NotificationBell::new("bell", "/", 2)
            .texts("Avisos", "{count} nuevos", "No hay avisos.")
            .loading_texts("Cargando…", "No se pudo.", "Reintentar");
        let html = bell.html().into_string();
        for text in ["Avisos: 2 nuevos", "Cargando…", "No se pudo.", "Reintentar"] {
            assert!(html.contains(text), "{text}");
        }
        let notice = Notice::new("a", "2026-12-22")
            .unread(true)
            .unread_text("Nuevo");
        let answer = bell.answer([notice]).into_string();
        assert!(answer.contains(">Nuevo</span>"));
        assert!(bell.answer([]).into_string().contains("No hay avisos."));
    }

    #[test]
    fn the_tour_has_every_step_hidden() {
        assert_eq!(Tour::new("a").html().into_string(), "");
        let html = Tour::new("start")
            .step("[name=\"q\"]", "Search <b>", "By name & city.")
            .step("#list", "List", "")
            .label("Visita")
            .texts("Atrás", "Seguir", "Listo", "{number} de {total}")
            .close_label("Cerrar")
            .html()
            .into_string();
        for expected in [
            "data-key=\"start\"",
            "data-selector=\"[name=&quot;q&quot;]\" hidden>",
            "Search &lt;b&gt;",
            "By name &amp; city.",
            "data-text=\"{number} de {total}\"",
            "data-next=\"Seguir\" data-done=\"Listo\"",
            ">Atrás<",
            "aria-label=\"Cerrar\"",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        assert_eq!(html.matches("tour-step\"").count(), 2);
    }

    #[test]
    fn the_checklist_says_what_is_done() {
        let nothing = Checklist::new("Start").text("lost").link("/lost");
        assert_eq!(nothing.html().into_string(), "");
        let list = nothing
            .item("Create <one>", true)
            .item("Invite", false)
            .text("Your & team")
            .link("/users?a=1&b=2");
        let html = list.html().into_string();
        for expected in [
            "1 / 2",
            "Done: </span>Create &lt;one&gt;",
            "To do: </span><a href=\"/users?a=1&amp;b=2\">Invite</a>",
            "Your &amp; team",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        for missing in ["all-done", "close-alert", "data-key", " hidden", "lost"] {
            assert!(!html.contains(missing), "{missing}");
        }
    }

    #[test]
    fn the_checklist_ends_and_can_be_closed() {
        let list = Checklist::new("Inicio")
            .item("Uno", true)
            .texts("Hecho", "Pendiente", "Todo listo.")
            .closable("start")
            .close_label("Cerrar");
        let html = list.html().into_string();
        for expected in [
            "Todo listo.",
            "Hecho: ",
            "data-key=\"start\" hidden",
            "aria-label=\"Cerrar\"",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
    }
}

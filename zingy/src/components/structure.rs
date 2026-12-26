//! Components that lay out a page: its notices, its menus and its parts.

use super::{Countdown, Details, Tone};
use crate::language::say;
use maud::{Html, html};

/// Several things of which only one is open at a time, such as frequent questions. Works
/// without JavaScript. The `name` must be unique on the page.
#[derive(Clone, Debug)]
pub struct Accordion {
    name: String,
    items: Vec<(String, Html)>,
    open: Option<usize>,
}

impl Accordion {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
            open: None,
        }
    }
    pub fn item(mut self, title: impl Into<String>, body: Html) -> Self {
        self.items.push((title.into(), body));
        self
    }
    /// Adds the one that starts open. With several, it is the last of them.
    pub fn open_item(mut self, title: impl Into<String>, body: Html) -> Self {
        self.open = Some(self.items.len());
        self.item(title, body)
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.accordion {
                @for (i, (title, body)) in self.items.iter().enumerate() {
                    @let item = Details::new(title, body.clone()).group(&self.name);
                    @if self.open == Some(i) { (item.open()) } @else { (item) }
                }
            }
        }
    }
}

/// Menu of a section with many pages, next to their content. On narrow screens it goes above,
/// closed.
#[derive(Clone, Debug)]
pub struct SideNav {
    label: String,
    groups: Vec<(Option<String>, Vec<SideLink>)>,
    current: String,
    content: Html,
}

#[derive(Clone, Debug)]
struct SideLink {
    text: String,
    url: String,
    count: Option<u64>,
}

impl SideNav {
    /// `label` is its name for screen readers, and what opens it on narrow screens.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            groups: Vec::new(),
            current: String::new(),
            content: html! {},
        }
    }
    /// Starts a group: the links that follow go in it.
    pub fn group(mut self, title: impl Into<String>) -> Self {
        self.groups.push((Some(title.into()), Vec::new()));
        self
    }
    pub fn link(self, text: impl Into<String>, url: impl Into<String>) -> Self {
        self.add(text.into(), url.into(), None)
    }
    /// Adds a link with a number next to it, such as how many are pending.
    pub fn counted_link(self, text: impl Into<String>, url: impl Into<String>, count: u64) -> Self {
        self.add(text.into(), url.into(), Some(count))
    }
    fn add(mut self, text: String, url: String, count: Option<u64>) -> Self {
        if self.groups.is_empty() {
            self.groups.push((None, Vec::new()));
        }
        if let Some((_, links)) = self.groups.last_mut() {
            links.push(SideLink { text, url, count });
        }
        self
    }
    /// URL of the link marked as the page being seen.
    pub fn current(mut self, url: impl Into<String>) -> Self {
        self.current = url.into();
        self
    }
    /// What goes next to the menu.
    pub fn content(mut self, content: Html) -> Self {
        self.content = content;
        self
    }

    pub(super) fn html(&self) -> Html {
        let links = |links: &[SideLink]| {
            html! {
                ul {
                    @for SideLink { text, url, count } in links {
                        li {
                            a href=(url) aria-current=[(*url == self.current).then_some("page")] {
                                span { (text) }
                                @if let Some(count) = count { " " span.count { (count) } }
                            }
                        }
                    }
                }
            }
        };
        let menu = html! {
            @for (title, inside) in &self.groups {
                // A list in another, so that screen readers say which group each link is in.
                @if let Some(title) = title {
                    ul { li { span.group-title { (title) } (links(inside)) } }
                } @else { (links(inside)) }
            }
        };
        html! {
            div.with-side-nav {
                // On wide screens, zingy.css shows what is inside even though it is closed.
                nav.side-nav aria-label=(self.label) { (Details::new(&self.label, menu)) }
                div { (self.content) }
            }
        }
    }
}

/// List with the detail of the one chosen next to it. On narrow screens only one of them is
/// seen. Each one has its own address, which must answer the whole page or, if
/// [`HtmxRequest`](crate::HtmxRequest) says so, only [`Self::detail`]. With nothing to list,
/// an [`EmptyState`](super::EmptyState) is better. The `id` must be unique on the page.
#[derive(Clone, Debug)]
pub struct SplitView {
    id: String,
    label: String,
    url: String,
    items: Vec<(String, Html)>,
    chosen: Option<Chosen>,
    texts: [String; 2],
}

#[derive(Clone, Debug)]
struct Chosen {
    url: String,
    title: String,
    content: Html,
}

impl SplitView {
    /// `label` is the name of the list for screen readers, and `url` its address with
    /// nothing chosen.
    pub fn new(id: impl Into<String>, label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: url.into(),
            items: Vec::new(),
            chosen: None,
            texts: [
                say("← Back", "← Volver").into(),
                say("Choose one to see it here.", "Elige uno para verlo aquí.").into(),
            ],
        }
    }
    /// Adds one to the list. The whole of it is a link: it can't have others inside.
    pub fn item(mut self, url: impl Into<String>, content: Html) -> Self {
        self.items.push((url.into(), content));
        self
    }
    /// The one being seen, with the same `url` as in the list.
    pub fn chosen(
        mut self,
        url: impl Into<String>,
        title: impl Into<String>,
        content: Html,
    ) -> Self {
        self.chosen = Some(Chosen {
            url: url.into(),
            title: title.into(),
            content,
        });
        self
    }
    /// Text of the link that goes back to the list on narrow screens, and what is said
    /// while nothing is chosen.
    pub fn texts(mut self, back: impl Into<String>, nothing: impl Into<String>) -> Self {
        self.texts = [back.into(), nothing.into()];
        self
    }

    /// Only the detail, to answer htmx with. The list isn't needed for it.
    pub fn detail(&self) -> Html {
        let [back, nothing] = &self.texts;
        let title_id = format!("{}-title", self.id);
        html! {
            // zingy.js moves the focus here, and marks in the list the one with this address.
            section.split-detail id={ (self.id) "-detail" } tabindex="-1"
                data-url=[self.chosen.as_ref().map(|c| &c.url)]
                aria-labelledby=[self.chosen.as_ref().map(|_| &title_id)] {
                @if let Some(Chosen { title, content, .. }) = &self.chosen {
                    p.split-back { (self.link(&self.url, false, &html! { (back) })) }
                    h2 id=(title_id) { (title) }
                    (content)
                } @else { p.muted { (nothing) } }
            }
        }
    }

    fn link(&self, url: &str, current: bool, content: &Html) -> Html {
        html! {
            // Of two in a row, the last one is what counts, even if it answers first.
            a href=(url) hx-get=(url) hx-target={ "#" (self.id) "-detail" } hx-swap="outerHTML"
                hx-push-url="true" hx-sync={ "#" (self.id) ":replace" }
                aria-current=[current.then_some("true")] { (content) }
        }
    }

    pub(super) fn html(&self) -> Html {
        let chosen = self.chosen.as_ref().map(|c| &c.url);
        html! {
            div.split-view id=(self.id) {
                nav aria-label=(self.label) {
                    ul {
                        @for (url, content) in &self.items {
                            li { (self.link(url, chosen == Some(url), content)) }
                        }
                    }
                }
                (self.detail())
            }
        }
    }
}

/// Notice across the whole page, such as maintenance. [`Site::banner`](crate::Site::banner)
/// puts it above the title.
#[derive(Clone, Debug)]
pub struct Banner {
    text: String,
    tone: Tone,
    countdown: Option<Countdown>,
    link: Option<(String, String)>,
    closable: Option<String>,
    close: String,
}

impl Banner {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            countdown: None,
            link: None,
            closable: None,
            close: say("Close", "Cerrar").into(),
        }
    }
    /// Adds the time left after the text.
    pub fn countdown(mut self, countdown: Countdown) -> Self {
        self.countdown = Some(countdown);
        self
    }
    /// Adds a link at the end, such as to know more.
    pub fn link(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
        self.link = Some((text.into(), url.into()));
        self
    }
    /// Adds a button to close it. This browser remembers the `key` and doesn't show it
    /// again: use another one for each new notice.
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
            // Closed and shown by zingy.js, like any other alert.
            div class={ "alert banner " (self.tone.class()) } role=(role) data-key=[&self.closable] hidden[self.closable.is_some()] {
                (self.text)
                @if let Some(countdown) = &self.countdown { " " (countdown) }
                @if let Some((text, url)) = &self.link { " " a href=(url) { (text) } }
                @if self.closable.is_some() {
                    button.close-alert type="button" aria-label=(self.close) { "×" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_one() {
        let html = |accordion: Accordion| accordion.html().into_string();
        let body = || html! { "Yes." };
        assert!(!html(Accordion::new("faq")).contains("<details"));
        let closed = html(Accordion::new("faq").item("<b>One</b>", body()));
        assert!(closed.contains("name=\"faq\"") && !closed.contains(" open"));
        assert!(closed.contains("&lt;b&gt;One"));
        let two = Accordion::new("faq")
            .open_item("One", body())
            .item("Two", body())
            .open_item("Three", body());
        let two = html(two);
        assert_eq!(two.matches("name=\"faq\"").count(), 3);
        assert_eq!(two.matches("<details open").count(), 1);
        let last = two.rfind("<details").unwrap();
        assert!(two[last..].starts_with("<details open"));
    }

    #[test]
    fn marks_the_current_page_once() {
        let html = SideNav::new("Settings \"all\"")
            .link("Summary", "/s")
            .group("People & teams")
            .counted_link("Users", "/s/users?a=1&b=2", 0)
            .counted_link("Invited", "/s/invited", u64::MAX)
            .group("Nothing yet")
            .current("/s/users?a=1&b=2")
            .content(html! { p { "Here." } })
            .html()
            .into_string();
        assert_eq!(html.matches("aria-current=\"page\"").count(), 1);
        assert!(html.contains(
            "href=\"/s/users?a=1&amp;b=2\" aria-current=\"page\"><span>Users</span> <span class=\"count\">0</span>"
        ));
        assert!(html.contains("18446744073709551615"));
        assert!(html.contains("aria-label=\"Settings &quot;all&quot;\""));
        assert!(html.contains("<span class=\"group-title\">People &amp; teams</span>"));
        // Without copies for other sizes of screen, and without a number, nothing.
        assert_eq!(html.matches("<a ").count(), 3);
        assert_eq!(html.matches("class=\"count\"").count(), 2);
        assert!(html.contains("<p>Here.</p>"));
    }

    #[test]
    fn a_side_nav_can_be_empty() {
        let html = SideNav::new("Menu").html().into_string();
        assert!(!html.contains("<a ") && !html.contains("aria-current"));
    }

    fn orders() -> SplitView {
        SplitView::new("orders", "Orders", "/orders")
            .item("/orders?id=1&all=1", html! { "One" })
            .item("/orders?id=2", html! { "Two" })
    }

    #[test]
    fn shows_the_one_chosen() {
        let view = orders().chosen("/orders?id=1&all=1", "<One>", html! { p { "Paid." } });
        let html = view.html().into_string();
        assert_eq!(html.matches("aria-current=\"true\"").count(), 1);
        assert!(html.contains("aria-current=\"true\">One</a>"));
        assert!(html.contains("data-url=\"/orders?id=1&amp;all=1\""));
        assert!(html.contains("<h2 id=\"orders-title\">&lt;One&gt;</h2><p>Paid.</p>"));
        assert!(html.contains("aria-labelledby=\"orders-title\""));
        // The two of the list and the one to go back.
        assert_eq!(html.matches("hx-target=\"#orders-detail\"").count(), 3);
        assert_eq!(html.matches("hx-push-url=\"true\"").count(), 3);
        let detail = view.detail().into_string();
        assert!(detail.starts_with("<section") && html.contains(&detail));
        assert!(!detail.contains("Two"));
    }

    #[test]
    fn asks_to_choose_one() {
        let view = orders().texts("Volver", "Elija <uno>");
        let html = view.html().into_string();
        assert!(html.contains("Elija &lt;uno&gt;"));
        // What tells zingy.css and zingy.js that the list is what is being seen.
        for missing in ["split-back", "data-url", "aria-current", "aria-labelledby"] {
            assert!(!html.contains(missing), "{missing}");
        }
        let chosen = view.chosen("/orders?id=2", "Two", html! {}).detail();
        assert!(chosen.into_string().contains(">Volver</a>"));
        // Without any, or with one that isn't in the list.
        let empty = SplitView::new("a", "A", "/a").chosen("/a/9", "Nine", html! {});
        assert!(!empty.html().into_string().contains("aria-current"));
    }

    #[test]
    fn a_banner_only_has_what_it_needs() {
        let html = Banner::new("Down <soon>", Tone::Warning)
            .html()
            .into_string();
        assert_eq!(
            html,
            "<div class=\"alert banner warning\" role=\"note\">Down &lt;soon&gt;</div>"
        );
        let html = Banner::new("Down in", Tone::Danger)
            .countdown(Countdown::new("2026-12-22T15:04:05Z").over("now"))
            .link("Why?", "/status?a=1&b=2")
            .closable("down-1")
            .close_label("Cerrar")
            .html()
            .into_string();
        assert!(html.contains("role=\"alert\" data-key=\"down-1\" hidden>"));
        assert!(html.contains("Down in <time") && html.contains("data-over=\"now\""));
        assert!(html.contains("</time> <a href=\"/status?a=1&amp;b=2\">Why?</a>"));
        assert!(html.contains("aria-label=\"Cerrar\""));
    }
}

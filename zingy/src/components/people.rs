use super::{Avatar, Tone};
use crate::language::say;
use maud::{Html, html};

/// Circles with the initials of several people, one over another. Each name appears on
/// hover, and screen readers read them all.
#[derive(Clone, Debug)]
pub struct AvatarGroup {
    names: Vec<String>,
    max: usize,
}

impl AvatarGroup {
    pub fn new<T: Into<String>>(names: impl IntoIterator<Item = T>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            max: 4,
        }
    }
    /// How many are shown before "+3", which has the names of the rest. By default, 4.
    pub fn max(mut self, max: usize) -> Self {
        self.max = max;
        self
    }

    pub(super) fn html(&self) -> Html {
        let (shown, rest) = self.names.split_at(self.max.min(self.names.len()));
        let others = rest.join(", ");
        html! {
            @if !self.names.is_empty() {
                ul.avatars {
                    @for name in shown {
                        li title=(name) { (Avatar::new(name).html()) span.unseen { (name) } }
                    }
                    @if !rest.is_empty() {
                        li title=(others) {
                            span."avatar more" aria-hidden="true" { "+" (rest.len()) }
                            span.unseen { (others) }
                        }
                    }
                }
            }
        }
    }
}

/// Small mark with its text, such as "Online". Each tone has its own shape, so that it
/// doesn't depend on the color.
#[derive(Clone, Debug)]
pub struct StatusDot {
    text: String,
    tone: Tone,
    compact: bool,
}

impl StatusDot {
    pub fn new(text: impl Into<String>, tone: Tone) -> Self {
        Self {
            text: text.into(),
            tone,
            compact: false,
        }
    }
    /// Shows only the mark. The text is seen on hover, and screen readers still read it.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            span class={ "status-dot " (self.tone.class()) } title=[self.compact.then_some(&self.text)] {
                svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" { (shape(self.tone)) }
                span.unseen[self.compact] { (self.text) }
            }
        }
    }
}

fn shape(tone: Tone) -> Html {
    html! {
        @match tone {
            Tone::Neutral => circle.hollow cx="6" cy="6" r="4" {},
            Tone::Primary => rect x="1.5" y="1.5" width="9" height="9" rx="1" {},
            Tone::Success => circle cx="6" cy="6" r="5" {},
            Tone::Warning => path d="M6 .5 12 11.5H0Z" {},
            Tone::Danger => path.hollow d="M2 2 10 10M10 2 2 10" {},
        }
    }
}

/// Time left until a moment, such as "2 hr 05 min", in the language of whoever is looking.
/// If the application has chosen its own with [`set_language`](crate::set_language), in that one.
/// The date is seen on hover. It goes by the clock of their computer.
#[derive(Clone, Debug)]
pub struct Countdown {
    utc: String,
    over: String,
    event: Option<String>,
}

impl Countdown {
    /// Receives it in UTC, such as `2026-12-22T15:04:05Z`.
    pub fn new(utc: impl Into<String>) -> Self {
        Self {
            utc: utc.into(),
            over: say("Time is up", "Se acabó el tiempo").into(),
            event: None,
        }
    }
    /// What it says from that moment on.
    pub fn over(mut self, text: impl Into<String>) -> Self {
        self.over = text.into();
        self
    }
    /// Fires an event when the time runs out, to reload something with
    /// `hx-trigger="name from:body"`. Not if it had already run out when it arrived:
    /// reloading itself would never end.
    pub fn event(mut self, name: impl Into<String>) -> Self {
        self.event = Some(name.into());
        self
    }

    pub(super) fn html(&self) -> Html {
        // Without JavaScript, it stays like this.
        let text = self.utc.replace('T', " ").replace('Z', " UTC");
        html! {
            // Screen readers don't announce the changes of a timer.
            time.countdown role="timer" datetime=(self.utc) data-over=(self.over) data-event=[&self.event] { (text) }
        }
    }
}

/// Someone, with their initials, in little room: for lists and tables.
#[derive(Clone, Debug)]
pub struct PersonCard {
    name: String,
    detail: Option<String>,
    email: Option<String>,
}

impl PersonCard {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            detail: None,
            email: None,
        }
    }
    /// Below the name, such as what they do.
    pub fn detail(mut self, text: impl Into<String>) -> Self {
        self.detail = Some(text.into());
        self
    }
    /// Below the name, with a link to write to them.
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.person {
                (Avatar::new(&self.name).html())
                div {
                    div { (self.name) }
                    @if self.detail.is_some() || self.email.is_some() {
                        div.muted {
                            @if let Some(detail) = &self.detail { (detail) }
                            @if self.detail.is_some() && self.email.is_some() { " · " }
                            @if let Some(email) = &self.email { a href=(mailto(email)) { (email) } }
                        }
                    }
                }
            }
        }
    }
}

/// Encoded, so that an address can't add a subject, a text or more people.
fn mailto(email: &str) -> String {
    let mut link = String::from("mailto:");
    for byte in email.bytes() {
        if byte.is_ascii_alphanumeric() || b"@.-_+".contains(&byte) {
            link.push(byte.into());
        } else {
            link.push_str(&format!("%{byte:02X}"));
        }
    }
    link
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_the_people_who_dont_fit() {
        let group = |names: &[&str], max| {
            let group = AvatarGroup::new(names.iter().copied()).max(max);
            group.html().into_string()
        };
        assert_eq!(group(&[], 3), "");
        let names = ["Ana Rojas", "<Luis>", "Eva", "Zoé"];
        let all = group(&names, 4);
        assert!(all.matches("<li").count() == 4 && !all.contains('+'));
        assert!(all.contains("title=\"&lt;Luis&gt;\"") && !all.contains("<Luis>"));
        let some = group(&names, 1);
        assert!(some.matches("<li").count() == 2 && some.contains(">+3<"));
        assert!(some.contains("title=\"&lt;Luis&gt;, Eva, Zoé\""));
        assert!(group(&names, 0).contains(">+4<"));
        assert!(!group(&names, usize::MAX).contains('+'));
    }

    #[test]
    fn a_status_always_has_its_text_and_a_shape() {
        let tones = [
            Tone::Neutral,
            Tone::Primary,
            Tone::Success,
            Tone::Warning,
            Tone::Danger,
        ];
        let shapes: std::collections::HashSet<_> =
            tones.map(|tone| shape(tone).into_string()).into();
        assert_eq!(shapes.len(), tones.len());
        let dot = StatusDot::new("<Online>", Tone::Success);
        let html = dot.html().into_string();
        assert!(
            html.contains(">&lt;Online&gt;<")
                && !html.contains("title")
                && !html.contains("unseen")
        );
        let html = dot.compact().html().into_string();
        assert!(html.contains("title=\"&lt;Online&gt;\""));
        assert!(html.contains("<span class=\"unseen\">&lt;Online&gt;</span>"));
    }

    #[test]
    fn a_countdown_says_the_date_without_javascript() {
        let countdown = Countdown::new("2026-12-22T15:04:05Z");
        let html = countdown.html().into_string();
        assert!(html.contains(">2026-12-22 15:04:05 UTC<") && !html.contains("data-event"));
        assert!(html.contains("data-over=\"Time is up\""));
        let html = countdown.over("\"Closed\"").event("closed").html();
        let html = html.into_string();
        assert!(html.contains("data-over=\"&quot;Closed&quot;\""));
        assert!(html.contains("data-event=\"closed\""));
    }

    #[test]
    fn writes_only_to_that_person() {
        let person = PersonCard::new("<Ana>");
        let html = person.html().into_string();
        assert!(html.contains("&lt;Ana&gt;") && !html.contains("muted"));
        let html = person.detail("Sales").email("a+b@example.com").html();
        let html = html.into_string();
        assert!(html.contains("Sales · <a href=\"mailto:a+b@example.com\">a+b@example.com</a>"));
        for (email, expected) in [
            ("a@x.com?bcc=b@x.com", "mailto:a@x.com%3Fbcc%3Db@x.com"),
            ("a@x.com,b@x.com", "mailto:a@x.com%2Cb@x.com"),
            ("50%@x.com", "mailto:50%25@x.com"),
            ("ñ@x.com", "mailto:%C3%B1@x.com"),
        ] {
            assert_eq!(mailto(email), expected);
        }
    }
}

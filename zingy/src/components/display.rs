//! Components that show data.

use super::Tone;
use maud::{Html, html};

/// Circle with the initials of a name. Show the name next to it: screen readers skip it.
#[derive(Clone, Debug)]
pub struct Avatar(String);

impl Avatar {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    fn initials(&self) -> String {
        let mut words = self.0.split_whitespace();
        let ends = [words.next(), words.next_back()];
        let letters = ends.into_iter().flatten().filter_map(|w| w.chars().next());
        letters.flat_map(char::to_uppercase).collect()
    }

    pub(super) fn html(&self) -> Html {
        html! { span.avatar aria-hidden="true" { (self.initials()) } }
    }
}

/// Horizontal bars to compare a few amounts. Each one says its number, so it is also
/// read without seeing the bars.
#[derive(Clone, Debug, Default)]
pub struct Bars(Vec<(String, u64, Option<String>)>);

impl Bars {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn bar(mut self, label: impl Into<String>, value: u64) -> Self {
        self.0.push((label.into(), value, None));
        self
    }
    pub fn link(mut self, label: impl Into<String>, value: u64, url: impl Into<String>) -> Self {
        self.0.push((label.into(), value, Some(url.into())));
        self
    }

    pub(super) fn html(&self) -> Html {
        let max = self.0.iter().map(|(_, value, _)| *value).max();
        let max = max.unwrap_or(0).max(1) as f64;
        html! {
            ul.bars {
                @for (label, value, url) in &self.0 {
                    li {
                        @if let Some(url) = url { a href=(url) { (label) } } @else { span { (label) } }
                        // The CSP doesn't allow a width in `style`.
                        svg aria-hidden="true" {
                            rect width=(format!("{:.1}%", *value as f64 * 100.0 / max)) height="100%" {}
                        }
                        span.value { (value) }
                    }
                }
            }
        }
    }
}

/// Columns for how an amount changes over a few periods, such as weeks. Each one says its
/// number. To compare things with a name, [`Bars`] leaves more room for it.
#[derive(Clone, Debug)]
pub struct Columns {
    label: String,
    columns: Vec<(String, u64)>,
}

impl Columns {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            columns: Vec::new(),
        }
    }
    /// Adds one on the right, with a short name.
    pub fn column(mut self, name: impl Into<String>, value: u64) -> Self {
        self.columns.push((name.into(), value));
        self
    }

    pub(super) fn html(&self) -> Html {
        let max = self.columns.iter().map(|(_, value)| *value).max();
        let max = max.unwrap_or(0).max(1) as f64;
        // The number of the highest one goes above it.
        let top = |value: u64| format!("{:.1}%", 100.0 - value as f64 * 85.0 / max);
        html! {
            ol.columns-chart aria-label=(self.label) {
                @for (name, value) in &self.columns {
                    li {
                        svg {
                            // It ends below what is seen, so that only the top is round.
                            rect y=(top(*value)) width="100%" height="100%" {}
                            text x="50%" y=(top(*value)) dy="-6" { (value) }
                        }
                        span { (name) }
                    }
                }
            }
        }
    }
}

/// Names and values, such as the details of an item.
#[derive(Clone, Debug, Default)]
pub struct DescriptionList(Vec<(String, Html)>);

impl DescriptionList {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn item(mut self, name: impl Into<String>, value: Html) -> Self {
        self.0.push((name.into(), value));
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            dl.description {
                @for (name, value) in &self.0 { div { dt { (name) } dd { (value) } } }
            }
        }
    }
}

/// What to show instead of a list with nothing in it, and what to do about it.
#[derive(Clone, Debug)]
pub struct EmptyState {
    title: String,
    text: Option<String>,
    action: Option<Html>,
}

impl EmptyState {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            text: None,
            action: None,
        }
    }
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }
    /// Usually a [`Button`](super::Button).
    pub fn action(mut self, action: Html) -> Self {
        self.action = Some(action);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.empty {
                p { strong { (self.title) } }
                @if let Some(text) = &self.text { p { (text) } }
                @if let Some(action) = &self.action { (action) }
            }
        }
    }
}

/// How much of something is done or used.
#[derive(Clone, Debug)]
pub struct Progress {
    label: String,
    value: u64,
    max: u64,
}

impl Progress {
    pub fn new(label: impl Into<String>, value: u64, max: u64) -> Self {
        Self {
            label: label.into(),
            value,
            max,
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            label.progress {
                span { (self.label) }
                span.muted { (self.value) " / " (self.max) }
                // The browser doesn't accept a maximum of 0.
                progress value=(self.value.min(self.max)) max=(self.max.max(1)) {}
            }
        }
    }
}

/// Numbers at a glance. Each one can lead to its details.
#[derive(Clone, Debug, Default)]
pub struct Stats(Vec<Stat>);

#[derive(Clone, Debug)]
struct Stat {
    label: String,
    value: String,
    url: Option<String>,
    note: Option<(String, Tone)>,
}

impl Stats {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn stat(self, label: impl Into<String>, value: impl ToString) -> Self {
        self.add(label.into(), value.to_string(), None)
    }
    pub fn link(
        self,
        label: impl Into<String>,
        value: impl ToString,
        url: impl Into<String>,
    ) -> Self {
        self.add(label.into(), value.to_string(), Some(url.into()))
    }
    /// Something about the last one added, such as "↑ 12 more than last month". Say it with
    /// words too: not everyone tells the colors apart.
    pub fn note(mut self, text: impl Into<String>, tone: Tone) -> Self {
        if let Some(last) = self.0.last_mut() {
            last.note = Some((text.into(), tone));
        }
        self
    }

    fn add(mut self, label: String, value: String, url: Option<String>) -> Self {
        self.0.push(Stat {
            label,
            value,
            url,
            note: None,
        });
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.stats {
                @for stat in &self.0 {
                    @let content = html! {
                        strong { (stat.value) } (stat.label)
                        @if let Some((text, tone)) = &stat.note { span class={ "note " (tone.class()) } { (text) } }
                    };
                    @if let Some(url) = &stat.url { a href=(url) { (content) } } @else { div { (content) } }
                }
            }
        }
    }
}

/// Stages of a process and which one it is at.
#[derive(Clone, Debug)]
pub struct Steps {
    names: Vec<String>,
    current: usize,
}

impl Steps {
    /// `current` starts at 0. With the number of steps, all of them are done.
    pub fn new<T: Into<String>>(names: impl IntoIterator<Item = T>, current: usize) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            current,
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            ol.steps {
                @for (i, name) in self.names.iter().enumerate() {
                    li.done[i < self.current] aria-current=[(i == self.current).then_some("step")] { (name) }
                }
            }
        }
    }
}

/// What happened, in order, and who did it.
#[derive(Clone, Debug, Default)]
pub struct Timeline(Vec<(String, Html, Html)>);

impl Timeline {
    pub fn new() -> Self {
        Self::default()
    }
    /// `when` is usually a [`LocalTime`](super::LocalTime).
    pub fn entry(mut self, who: impl Into<String>, when: Html, what: Html) -> Self {
        self.0.push((who.into(), when, what));
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            ol.timeline {
                @for (who, when, what) in &self.0 {
                    li {
                        (Avatar::new(who).html())
                        div { div.muted { (who) " · " (when) } (what) }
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
    fn takes_initials_from_any_name() {
        for (name, initials) in [
            ("Ana", "A"),
            ("ana maría de la fuente", "AF"),
            ("  Ñandú  élite ", "ÑÉ"),
            ("ßeta", "SS"),
            ("", ""),
        ] {
            assert_eq!(Avatar::new(name).initials(), initials, "{name}");
        }
    }

    #[test]
    fn draws_columns_from_the_bottom() {
        let columns = Columns::new("Sales").column("May", 0).column("<June>", 8);
        let html = columns.column("July", 2).html().into_string();
        for y in ["100.0%", "15.0%", "78.8%"] {
            assert_eq!(html.matches(&format!("y=\"{y}\"")).count(), 2, "{y}");
        }
        assert!(html.contains("&lt;June&gt;") && html.contains(">8</text>"));
        // Without anything to compare with, it doesn't divide by zero.
        let html = Columns::new("Sales").column("May", 0).html().into_string();
        assert!(html.contains("y=\"100.0%\""));
    }

    #[test]
    fn compares_with_the_largest() {
        let html = Bars::new()
            .bar("A", 4)
            .bar("B", 1)
            .bar("C", 0)
            .html()
            .into_string();
        for width in ["100.0%", "25.0%", "0.0%"] {
            assert!(html.contains(&format!("width=\"{width}\"")), "{width}");
        }
        assert!(
            Bars::new()
                .bar("A", 0)
                .html()
                .into_string()
                .contains("\"0.0%\"")
        );
    }

    #[test]
    fn marks_the_current_step() {
        let html = |current| Steps::new(["A", "<b>"], current).html().into_string();
        let escaped = "&lt;b&gt;</li></ol>";
        let first = "<ol class=\"steps\"><li aria-current=\"step\">A</li><li>";
        assert_eq!(
            html(0).replace(" class=\"\"", ""),
            format!("{first}{escaped}")
        );
        assert!(html(1).contains("<li class=\"done\">A</li>"));
        assert!(!html(2).contains("aria-current"));
    }

    #[test]
    fn keeps_progress_within_its_limits() {
        let html = Progress::new("Files", 7, 5).html().into_string();
        assert!(html.contains("value=\"5\" max=\"5\""));
        let html = Progress::new("Files", 0, 0).html().into_string();
        assert!(html.contains("value=\"0\" max=\"1\""));
    }
}

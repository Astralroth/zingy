use super::{Button, Tone};
use crate::language::say;
use maud::{Html, html};
use std::ops::RangeInclusive;

/// Whole number, with buttons for one less and one more.
#[derive(Clone, Debug)]
pub struct NumberField {
    pub(crate) name: String,
    id: Option<String>,
    label: String,
    /// As it was typed, to show it again if it is wrong.
    pub(crate) value: Option<String>,
    pub(crate) required: bool,
    pub(crate) range: Option<(i64, i64)>,
    step: u32,
    unit: Option<String>,
    texts: [String; 2],
    error: Option<String>,
}

impl NumberField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            value: None,
            required: false,
            range: None,
            step: 1,
            unit: None,
            texts: [say("Less", "Menos").into(), say("More", "Más").into()],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn value(mut self, value: i64) -> Self {
        self.value = Some(value.to_string());
        self
    }
    /// Where the buttons stop. Anyone can type another number: the server must check it.
    pub fn range(mut self, range: RangeInclusive<i64>) -> Self {
        self.range = Some((*range.start(), *range.end()));
        self
    }
    /// How much each button adds or takes away.
    pub fn step(mut self, step: u32) -> Self {
        self.step = step.max(1);
        self
    }
    /// What it counts, after the number: `days`, `kg`…
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }
    /// The buttons, for screen readers.
    pub fn texts(mut self, less: impl Into<String>, more: impl Into<String>) -> Self {
        self.texts = [less.into(), more.into()];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let unit = self.unit.as_ref().map(|_| format!("unit-{id}"));
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let described: Vec<_> = unit.iter().chain(&error).cloned().collect();
        let [less, more] = &self.texts;
        // With the keyboard, the arrows do the same, so the buttons aren't in the way.
        let button = |step: &str, label: &str, sign: &str| {
            html! {
                button.button.neutral type="button" tabindex="-1" data-step=(step) aria-label=(label) { (sign) }
            }
        };
        html! {
            div.field {
                label for={ "field-" (id) } { (self.label) }
                div.number {
                    (button("-1", less, "−"))
                    input id={ "field-" (id) } type="number" name=(self.name) value=[&self.value] step=(self.step)
                        required[self.required]
                        min=[self.range.map(|(min, _)| min)] max=[self.range.map(|(_, max)| max)]
                        aria-invalid=[self.error.as_ref().map(|_| "true")]
                        aria-describedby=[(!described.is_empty()).then(|| described.join(" "))];
                    (button("1", more, "+"))
                    @if let Some(text) = &self.unit { span.muted id=[&unit] { (text) } }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Number that is chosen by dragging, for when the exact one matters little. If it does, use
/// a [`NumberField`].
#[derive(Clone, Debug)]
pub struct Slider {
    name: String,
    label: String,
    range: (i64, i64),
    value: i64,
    step: u32,
    unit: String,
}

impl Slider {
    /// It starts at the lowest one.
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        range: RangeInclusive<i64>,
    ) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            range: (*range.start(), *range.end()),
            value: *range.start(),
            step: 1,
            unit: String::new(),
        }
    }
    pub fn value(mut self, value: i64) -> Self {
        self.value = value;
        self
    }
    pub fn step(mut self, step: u32) -> Self {
        self.step = step.max(1);
        self
    }
    /// What goes right after the number, such as `%` or `" km"`.
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = unit.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        // Browsers do the same with the ones out of range.
        let value = self.value.min(self.range.1).max(self.range.0);
        let text = format!("{value}{}", self.unit);
        html! {
            div.field.slider {
                label for={ "field-" (self.name) } { (self.label) }
                output for={ "field-" (self.name) } { (text) }
                input id={ "field-" (self.name) } type="range" name=(self.name) min=(self.range.0) max=(self.range.1)
                    step=(self.step) value=(value) data-unit=(self.unit) aria-valuetext=(text);
            }
        }
    }
}

/// From 1 to 5 stars. The form sends the number, or nothing if none was chosen.
#[derive(Clone, Debug)]
pub struct Rating {
    name: String,
    label: String,
    value: u8,
    texts: [String; 5],
    error: Option<String>,
}

impl Rating {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            value: 0,
            texts: [
                say("Very bad", "Muy malo"),
                say("Bad", "Malo"),
                say("Fair", "Regular"),
                say("Good", "Bueno"),
                say("Very good", "Muy bueno"),
            ]
            .map(Into::into),
            error: None,
        }
    }
    pub fn value(mut self, stars: u8) -> Self {
        self.value = stars;
        self
    }
    /// What each number of stars means, for screen readers and on hover.
    pub fn texts(mut self, texts: [&str; 5]) -> Self {
        self.texts = texts.map(Into::into);
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let error = self.error.as_ref().map(|_| format!("error-{}", self.name));
        html! {
            fieldset.field role="radiogroup" aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=[&error] {
                legend { (self.label) }
                div.rating {
                    @for (stars, text) in (1..).zip(&self.texts) {
                        label title=(text) {
                            input type="radio" name=(self.name) value=(stars) aria-label=(text) checked[self.value == stars];
                            span aria-hidden="true" { "★" }
                        }
                    }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Two days, the first and the last one. Neither calendar offers days on the wrong side of
/// the other, but the server must check them.
#[derive(Clone, Debug)]
pub struct DateRange {
    names: [String; 2],
    label: String,
    values: [String; 2],
    texts: [String; 2],
    error: Option<String>,
}

impl DateRange {
    /// `from` and `to` are the names of the fields.
    pub fn new(from: impl Into<String>, to: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            names: [from.into(), to.into()],
            label: label.into(),
            values: Default::default(),
            texts: [say("From", "Desde").into(), say("To", "Hasta").into()],
            error: None,
        }
    }
    /// Days such as `2026-12-22`, or nothing.
    pub fn values(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.values = [from.into(), to.into()];
        self
    }
    pub fn texts(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.texts = [from.into(), to.into()];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let [from, to] = &self.values;
        let limit = |day: &str| (!day.is_empty()).then(|| day.to_owned());
        let limits = [(None, limit(to)), (limit(from), None)];
        let error = self
            .error
            .as_ref()
            .map(|_| format!("error-{}", self.names[0]));
        html! {
            fieldset."field range" aria-describedby=[&error] {
                legend { (self.label) }
                div.row {
                    @for (i, (min, max)) in limits.iter().enumerate() {
                        label {
                            span { (self.texts[i]) }
                            input type="date" name=(self.names[i]) value=(self.values[i]) min=[min] max=[max]
                                aria-invalid=[self.error.as_ref().map(|_| "true")];
                        }
                    }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Text that is changed right where it is read: a click turns it into a field. Enter saves
/// it, and Escape leaves it as it was.
///
/// `url` receives it by PUT, and answers with another one that replaces it: with the new
/// text or, if something is wrong, with a 422 and the error.
#[derive(Clone, Debug)]
pub struct InlineEdit {
    id: String,
    url: String,
    name: String,
    value: String,
    label: String,
    save: String,
    max_length: Option<usize>,
    rejected: Option<(String, String)>,
}

impl InlineEdit {
    /// The `id` must be unique on the page, and the same in the answer. `name` is the one
    /// of the field, and `label` says what it does, such as "Change the name".
    pub fn new(
        id: impl Into<String>,
        url: impl Into<String>,
        name: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            name: name.into(),
            value: String::new(),
            label: label.into(),
            save: say("Save", "Guardar").into(),
            max_length: None,
            rejected: None,
        }
    }
    /// The text saved.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn save_text(mut self, text: impl Into<String>) -> Self {
        self.save = text.into();
        self
    }
    pub fn max_length(mut self, characters: usize) -> Self {
        self.max_length = Some(characters);
        self
    }
    /// What was typed and why it can't be saved. The field is already open.
    pub fn rejected(mut self, typed: impl Into<String>, error: impl Into<String>) -> Self {
        self.rejected = Some((typed.into(), error.into()));
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = &self.id;
        let open = self.rejected.is_some();
        let typed = self
            .rejected
            .as_ref()
            .map_or(&self.value, |(typed, _)| typed);
        let error = open.then(|| format!("error-{id}"));
        html! {
            form.inline-edit id=(id) method="post" novalidate hx-put=(self.url) hx-target="this" hx-swap="outerHTML"
                hx-disabled-elt="find button[type=submit]"
            {
                button.value id={ "open-" (id) } type="button" title=(self.label) hidden[open] { (self.value) }
                div.row hidden[!open] {
                    input id={ "field-" (id) } name=(self.name) value=(typed) maxlength=[self.max_length]
                        autocomplete="off" aria-label=(self.label)
                        aria-invalid=[open.then_some("true")] aria-describedby=[&error];
                    (Button::new(&self.save).tone(Tone::Primary).submit())
                    @if let Some((_, text)) = &self.rejected { p.error id=[&error] { (text) } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_number() {
        let field = NumberField::new("n", "N")
            .value(-2)
            .range(-5..=5)
            .unit("kg");
        let html = field.clone().html().into_string();
        for part in [
            "value=\"-2\"",
            "min=\"-5\"",
            "max=\"5\"",
            "aria-describedby=\"unit-n\"",
        ] {
            assert!(html.contains(part), "{part}");
        }
        let html = field.error(Some("No")).html().into_string();
        assert!(html.contains("aria-describedby=\"unit-n error-n\""));
        // Without a value or limits, it doesn't invent them.
        let html = NumberField::new("n", "N").html().into_string();
        assert!(
            !html.contains("value=") && !html.contains("min=") && !html.contains("describedby")
        );
    }

    #[test]
    fn slides_within_its_range() {
        let slider = Slider::new("s", "S", 10..=90).unit("%");
        for (value, shown) in [(5, "10%"), (50, "50%"), (99, "90%")] {
            let html = slider.clone().value(value).html().into_string();
            assert!(html.contains(&format!(">{shown}</output>")), "{value}");
        }
    }

    #[test]
    fn rates_with_stars() {
        let html = Rating::new("r", "R").value(4).html().into_string();
        assert_eq!(html.matches("type=\"radio\"").count(), 5);
        assert!(html.contains("value=\"4\" aria-label=\"Good\" checked"));
        assert!(
            !Rating::new("r", "R")
                .html()
                .into_string()
                .contains("checked")
        );
    }

    #[test]
    fn limits_each_day_with_the_other() {
        let range = DateRange::new("a", "b", "Days");
        assert!(!range.clone().html().into_string().contains("min="));
        let html = range
            .values("2026-12-01", "2026-12-22")
            .html()
            .into_string();
        assert!(html.contains("name=\"a\" value=\"2026-12-01\" max=\"2026-12-22\""));
        assert!(html.contains("name=\"b\" value=\"2026-12-22\" min=\"2026-12-01\""));
    }

    #[test]
    fn opens_with_an_error() {
        let edit = InlineEdit::new("e", "/e", "name", "Change").value("<Ana>");
        let html = edit.clone().html().into_string();
        assert!(html.contains("title=\"Change\">&lt;Ana&gt;") && html.contains("row\" hidden"));
        // What is saved is still there, for when it is left as it was.
        let html = edit.rejected("Eva", "No").html().into_string();
        assert!(
            html.contains("title=\"Change\" hidden>&lt;Ana&gt;") && !html.contains("row\" hidden")
        );
        assert!(html.contains("value=\"Eva\""));
    }
}

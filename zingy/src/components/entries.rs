use crate::language::say;
use maud::{Html, html};

/// Rows with the same fields, such as the lines of an order, with buttons to add and remove
/// them.
///
/// Each name is sent once per row, in the order of the page: read them with
/// `Form<Vec<(String, String)>>`. That is why it isn't for checkboxes, which send nothing
/// when they are off, nor for `RadioGroup` or `Rating`, which would be one for all the rows.
#[derive(Clone, Debug)]
pub struct RepeatedFields {
    id: String,
    label: String,
    rows: Vec<Html>,
    blank: Html,
    minimum: usize,
    maximum: Option<usize>,
    texts: [String; 3],
    error: Option<String>,
}

impl RepeatedFields {
    /// `fields` draws a row. It receives a text that is different in each one, for the `id`
    /// of its fields, and what the row has. With `T::default()`, it draws the blank one.
    pub fn new<T: Default>(
        id: impl Into<String>,
        label: impl Into<String>,
        rows: impl IntoIterator<Item = T>,
        fields: impl Fn(&str, T) -> Html,
    ) -> Self {
        let id = id.into();
        let rows = rows.into_iter().enumerate();
        Self {
            rows: rows
                .map(|(i, row)| fields(&format!("{id}-{i}"), row))
                .collect(),
            blank: fields(&format!("{id}-new"), T::default()),
            id,
            label: label.into(),
            minimum: 0,
            maximum: None,
            texts: [
                say("Row", "Fila").into(),
                say("Add", "Agregar").into(),
                say("Remove", "Quitar").into(),
            ],
            error: None,
        }
    }
    /// With this many rows, none can be removed. It doesn't add them: a new form must bring
    /// the blank ones. The server must check it too.
    pub fn minimum(mut self, rows: usize) -> Self {
        self.minimum = rows;
        self
    }
    /// With this many rows, no more can be added. The server must check it too.
    pub fn maximum(mut self, rows: usize) -> Self {
        self.maximum = Some(rows);
        self
    }
    /// What each row is, which screen readers say with its number, and the buttons.
    pub fn texts(
        mut self,
        row: impl Into<String>,
        add: impl Into<String>,
        remove: impl Into<String>,
    ) -> Self {
        self.texts = [row.into(), add.into(), remove.into()];
        self
    }
    /// About all of them, such as that there are none. Those of a field go in it.
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let error = self.error.as_ref().map(|_| format!("error-{}", self.id));
        let [text, add, remove] = &self.texts;
        let count = self.rows.len();
        // zingy.js numbers them again when one is added or removed.
        let row = |number: usize, fields: &Html| {
            let name = format!("{text} {number}");
            html! {
                div.repeated-row role="group" aria-label=(name) {
                    (fields)
                    button."button neutral remove-row" type="button" aria-label={ (remove) ": " (name) }
                        disabled[count <= self.minimum] { (remove) }
                }
            }
        };
        html! {
            fieldset."field repeated" data-row=(text) data-min=(self.minimum) data-max=[self.maximum] aria-describedby=[&error] {
                legend { (self.label) }
                div.repeated-rows { @for (i, fields) in (1..).zip(&self.rows) { (row(i, fields)) } }
                template { (row(count + 1, &self.blank)) }
                button."button neutral add-row" type="button" disabled[self.maximum.is_some_and(|max| count >= max)] { (add) }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Code that someone receives and types once, such as the one to sign in. Phones offer the
/// one that has just arrived.
///
/// Only digits stay, even when pasting `123 456`. The server must check it, of course.
#[derive(Clone, Debug)]
pub struct CodeField {
    name: String,
    label: String,
    digits: usize,
    error: Option<String>,
}

impl CodeField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            digits: 6,
            error: None,
        }
    }
    /// How many it has, if not 6.
    pub fn digits(mut self, digits: usize) -> Self {
        self.digits = digits.max(1);
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let error = self.error.as_ref().map(|_| format!("error-{}", self.name));
        html! {
            div.field {
                label for={ "field-" (self.name) } { (self.label) }
                // Without `maxlength`, which would cut "123 456" before zingy.js removes the
                // space. The size leaves room for the spacing.
                input.one-time-code id={ "field-" (self.name) } name=(self.name) type="text" inputmode="numeric"
                    autocomplete="one-time-code" size=(self.digits.saturating_mul(2)) data-digits=(self.digits)
                    aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=[&error];
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// How long something takes, in hours and minutes. Read both texts with
/// [`DurationField::total_minutes`].
#[derive(Clone, Debug)]
pub struct DurationField {
    names: [String; 2],
    id: Option<String>,
    label: String,
    value: Option<u32>,
    texts: [String; 2],
    error: Option<String>,
}

impl DurationField {
    /// `hours` and `minutes` are the names of the fields.
    pub fn new(
        hours: impl Into<String>,
        minutes: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            names: [hours.into(), minutes.into()],
            id: None,
            label: label.into(),
            value: None,
            texts: [
                say("hours", "horas").into(),
                say("minutes", "minutos").into(),
            ],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as in
    /// [`RepeatedFields`].
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// In minutes: 135 is 2 hours and 15 minutes.
    pub fn value(mut self, minutes: u32) -> Self {
        self.value = Some(minutes);
        self
    }
    /// What goes after each number.
    pub fn texts(mut self, hours: impl Into<String>, minutes: impl Into<String>) -> Self {
        self.texts = [hours.into(), minutes.into()];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// From what the form sends to minutes. One of them can be empty, but not both. `None`
    /// if they aren't whole numbers, or if there are more than 59 minutes.
    pub fn total_minutes(hours: &str, minutes: &str) -> Option<u32> {
        let (hours, minutes) = (hours.trim(), minutes.trim());
        if hours.is_empty() && minutes.is_empty() {
            return None;
        }
        let number = |text: &str| match text {
            "" => Some(0),
            // `parse` would accept "+5".
            _ if text.starts_with('+') => None,
            _ => text.parse::<u32>().ok(),
        };
        let minutes = number(minutes).filter(|minutes| *minutes < 60)?;
        number(hours)?.checked_mul(60)?.checked_add(minutes)
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.names[0]);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let values = [self.value.map(|v| v / 60), self.value.map(|v| v % 60)];
        html! {
            fieldset."field duration" aria-describedby=[&error] {
                legend { (self.label) }
                div.row {
                    @for (i, max) in [None, Some(59)].into_iter().enumerate() {
                        label {
                            input type="number" name=(self.names[i]) value=[values[i]] min="0" max=[max]
                                aria-invalid=[self.error.as_ref().map(|_| "true")];
                            span { (self.texts[i]) }
                        }
                    }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Field;

    fn lines(names: &[&str]) -> RepeatedFields {
        let names = names.iter().map(|name| name.to_string());
        RepeatedFields::new("lines", "Lines", names, |row, name: String| {
            Field::new("name", "Name").id(row).value(name).html()
        })
    }

    #[test]
    fn repeats_the_fields_and_adds_a_blank_one() {
        let html = lines(&["Lamp", "<b>"]).html().into_string();
        let (rows, blank) = html.split_once("<template>").unwrap();
        assert_eq!(rows.matches("name=\"name\"").count(), 2);
        for part in [
            "id=\"field-lines-0\"",
            "id=\"field-lines-1\"",
            "value=\"&lt;b&gt;\"",
            "aria-label=\"Row 2\"",
            "aria-label=\"Remove: Row 2\"",
        ] {
            assert!(rows.contains(part), "{part}");
        }
        assert_eq!(blank.matches("name=\"name\"").count(), 1);
        assert!(blank.contains("id=\"field-lines-new\"") && blank.contains("value=\"\""));
        assert!(!html.contains("disabled") && !html.contains("data-max"));
        // Without rows, there is still one to add.
        let html = lines(&[]).html().into_string();
        assert!(html.contains("<div class=\"repeated-rows\"></div><template>"));
        assert_eq!(html.matches("name=\"name\"").count(), 1);
    }

    #[test]
    fn stops_at_its_limits() {
        // How many buttons are off: the one of each row, also of the blank one, and "Add".
        for (rows, off) in [
            (&["a"][..], 2),
            (&["a", "b"], 0),
            (&["a", "b", "c"], 1),
            (&["a", "b", "c", "d"], 1),
        ] {
            let html = lines(rows).minimum(1).maximum(3).html().into_string();
            assert_eq!(html.matches(" disabled").count(), off, "{rows:?}");
        }
    }

    #[test]
    fn says_what_is_wrong_with_the_rows() {
        let html = lines(&[]).texts("<Line>", "More", "Less");
        let html = html.error(Some("<None>")).html().into_string();
        assert!(html.contains("aria-describedby=\"error-lines\""));
        assert!(html.contains("id=\"error-lines\">&lt;None&gt;"));
        assert!(html.contains("data-row=\"&lt;Line&gt;\"") && html.contains(">More</button>"));
    }

    #[test]
    fn asks_for_a_code() {
        let html = CodeField::new("code", "<Code>").html().into_string();
        assert!(html.contains("&lt;Code&gt;") && html.contains("data-digits=\"6\""));
        assert!(html.contains("inputmode=\"numeric\" autocomplete=\"one-time-code\""));
        assert!(!html.contains("maxlength") && !html.contains("describedby"));
        let code = CodeField::new("code", "Code").digits(0).error(Some("No"));
        let html = code.html().into_string();
        assert!(html.contains("data-digits=\"1\""));
        assert!(html.contains("aria-describedby=\"error-code\""));
    }

    #[test]
    fn splits_a_duration() {
        let field = DurationField::new("h", "m", "Duration");
        assert!(!field.clone().html().into_string().contains("value="));
        for (value, hours, minutes) in [(0, 0, 0), (59, 0, 59), (60, 1, 0), (135, 2, 15)] {
            let html = field.clone().value(value).html().into_string();
            assert!(html.contains(&format!("name=\"h\" value=\"{hours}\" min=\"0\">")));
            assert!(html.contains(&format!(
                "name=\"m\" value=\"{minutes}\" min=\"0\" max=\"59\""
            )));
        }
        let html = field.id("row-1").error(Some("No")).html().into_string();
        assert!(html.contains("aria-describedby=\"error-row-1\""));
    }

    #[test]
    fn adds_up_a_duration() {
        for (hours, minutes, total) in [
            ("2", "15", Some(135)),
            ("0", "0", Some(0)),
            ("", "45", Some(45)),
            ("3", "", Some(180)),
            (" 1 ", "05", Some(65)),
            ("0", "59", Some(59)),
            ("71582788", "15", Some(u32::MAX)),
            // One more minute, or one more hour, than what fits.
            ("71582788", "16", None),
            ("71582789", "0", None),
            ("99999999999999999999", "0", None),
            ("", "", None),
            (" ", "", None),
            ("0", "60", None),
            ("-1", "0", None),
            ("1", "-1", None),
            ("+1", "0", None),
            ("1.5", "0", None),
            ("1e2", "0", None),
            ("1 2", "0", None),
            ("two", "0", None),
            ("1", "x", None),
        ] {
            assert_eq!(
                DurationField::total_minutes(hours, minutes),
                total,
                "{hours:?} {minutes:?}"
            );
        }
    }
}

use super::{Steps, calendar::days_in};
use crate::language::say;
use maud::{Html, html};

/// A long form in steps, one at a time, which is sent once at the end. It goes in an
/// [`HxForm`](super::HxForm), whose save button appears in the last step.
///
/// "Next" only checks what the browser can, such as `required`: the server must check
/// everything. If it answers with errors, it opens on the first step that has one. Without
/// JavaScript, all the steps are in sight.
#[derive(Clone, Debug)]
pub struct Wizard {
    steps: Vec<(String, Html)>,
    texts: [String; 2],
}

impl Default for Wizard {
    fn default() -> Self {
        Self::new()
    }
}

impl Wizard {
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            texts: [say("Back", "Atrás").into(), say("Next", "Siguiente").into()],
        }
    }
    pub fn step(mut self, title: impl Into<String>, fields: Html) -> Self {
        self.steps.push((title.into(), fields));
        self
    }
    /// The two buttons.
    pub fn texts(mut self, back: impl Into<String>, next: impl Into<String>) -> Self {
        self.texts = [back.into(), next.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let titles = self.steps.iter().map(|(title, _)| title);
        let [back, next] = &self.texts;
        html! {
            @if !self.steps.is_empty() {
                div.wizard {
                    // Shown by zingy.js, which also takes the buttons next to the one that sends.
                    div.wizard-steps hidden { (Steps::new(titles, 0).html()) }
                    @for (title, fields) in &self.steps {
                        fieldset {
                            legend tabindex="-1" { (title) }
                            (fields)
                        }
                    }
                    div.wizard-buttons hidden {
                        button."button neutral wizard-back" type="button" { (back) }
                        button."button primary wizard-next" type="button" { (next) }
                    }
                }
            }
        }
    }
}

/// Date and time, in the time zone of whoever is looking. The form sends it in UTC, such as
/// `2026-12-22T15:04Z`: read it with [`DateTimeField::utc`].
///
/// Without JavaScript, it is shown and typed in UTC, and says so.
#[derive(Clone, Debug)]
pub struct DateTimeField {
    name: String,
    id: Option<String>,
    label: String,
    value: Option<String>,
    limits: [Option<String>; 2],
    error: Option<String>,
}

impl DateTimeField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            value: None,
            limits: [None, None],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as in
    /// [`RepeatedFields`](super::RepeatedFields).
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// In UTC, such as `2026-12-22T15:04:05Z`. Nothing, or something else, leaves it empty.
    pub fn value(mut self, utc: impl AsRef<str>) -> Self {
        self.value = Self::minute(utc.as_ref());
        self
    }
    /// The first moment that can be chosen, in UTC. The server must check it too.
    pub fn min(mut self, utc: impl AsRef<str>) -> Self {
        self.limits[0] = Self::minute(utc.as_ref());
        self
    }
    /// The last moment that can be chosen, in UTC. The server must check it too.
    pub fn max(mut self, utc: impl AsRef<str>) -> Self {
        self.limits[1] = Self::minute(utc.as_ref());
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// From what the form sends to `2026-12-22T15:04Z`, always written the same way. Without
    /// JavaScript it comes without the `Z`, but it is UTC too. `None` if it isn't a moment.
    pub fn utc(text: &str) -> Option<String> {
        Self::minute(text).map(|minute| minute + "Z")
    }

    /// The way browsers write it: without seconds or time zone.
    fn minute(text: &str) -> Option<String> {
        let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        let number = |text: &str, length: usize| {
            let valid = text.len() == length && digits(text);
            valid.then(|| text.parse::<u32>().ok()).flatten()
        };
        let text = text.trim();
        let (day, time) = text.strip_suffix('Z').unwrap_or(text).split_once('T')?;

        let [year, month, day]: [&str; 3] = day.split('-').collect::<Vec<_>>().try_into().ok()?;
        let (year, month, day) = (number(year, 4)?, number(month, 2)?, number(day, 2)?);

        let mut time = time.splitn(3, ':');
        let (hour, minute) = (number(time.next()?, 2)?, number(time.next()?, 2)?);
        let (second, fraction) = time.next().map_or(("00", "0"), |seconds| {
            seconds.split_once('.').unwrap_or((seconds, "0"))
        });
        let valid = year > 0
            && (1..=12).contains(&month)
            && (1..=days_in(year as i32, month)).contains(&day)
            && hour < 24
            && minute < 60
            && number(second, 2)? < 60
            && digits(fraction);
        valid.then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}"))
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let zone = format!("zone-{id}");
        let described = match &error {
            Some(error) => format!("{zone} {error}"),
            None => zone.clone(),
        };
        let [min, max] = &self.limits;
        html! {
            div."field date-time" {
                label for={ "field-" (id) } { (self.label) }
                div.row {
                    // zingy.js moves the name to a hidden field, with the time in UTC. Browsers
                    // must not recall what was typed: it could be from another time zone.
                    input id={ "field-" (id) } name=(self.name) type="datetime-local" autocomplete="off"
                        value=(self.value.as_deref().unwrap_or_default()) min=[min] max=[max]
                        aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=(described);
                    span.hint id=(zone) { "UTC" }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// How hard to guess a new password is, while it is typed. It goes right below its
/// [`Field`](super::Field), in the same form.
///
/// It is only advice, and never leaves the browser: the server decides which ones it
/// accepts. It asks for length and not for symbols, because a long phrase is better.
#[derive(Clone, Debug)]
pub struct PasswordStrength {
    field: String,
    avoid: Vec<String>,
    texts: [String; 4],
}

impl PasswordStrength {
    /// `field` is the name of the one with the password.
    pub fn new(field: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            avoid: Vec::new(),
            texts: [
                say(
                    "Very easy to guess: try several words",
                    "Muy fácil de adivinar: prueba con varias palabras",
                )
                .into(),
                say(
                    "Easy to guess: add more words",
                    "Fácil de adivinar: agrega más palabras",
                )
                .into(),
                say("Hard to guess", "Difícil de adivinar").into(),
                say("Very hard to guess", "Muy difícil de adivinar").into(),
            ],
        }
    }
    /// Names of other fields of the form, such as the email: what they have doesn't count if
    /// it is in the password. Those that aren't there are ignored.
    pub fn avoid<T: Into<String>>(mut self, fields: impl IntoIterator<Item = T>) -> Self {
        self.avoid = fields.into_iter().map(Into::into).collect();
        self
    }
    /// From the easiest to guess to the hardest.
    pub fn texts(mut self, texts: [impl Into<String>; 4]) -> Self {
        self.texts = texts.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.password-strength data-field=(self.field) data-avoid=(self.avoid.join(" ")) {
                // Screen readers have the text below, which waits until nothing is being typed.
                div aria-hidden="true" hidden {
                    meter min="0" max="4" low="2" high="3" optimum="4" value="0" {}
                    p.hint { @for text in &self.texts { span hidden { (text) } } }
                }
                span.unseen role="status" {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Hx;
    use crate::components::{Field, HxForm};

    #[test]
    fn splits_a_form_in_steps() {
        let wizard = Wizard::new()
            .step("Who", Field::new("name", "Name").html())
            .step("<When>", DateTimeField::new("at", "At").html())
            .texts("<Before>", "After");
        let html = HxForm::new(Hx::post("/x"), wizard.html()).html();
        let html = html.into_string();
        // Everything is there without JavaScript, except what doesn't work without it.
        assert_eq!(
            html.matches("<fieldset><legend tabindex=\"-1\">").count(),
            2
        );
        assert_eq!(html.matches("<form").count(), 1);
        assert_eq!(html.matches("type=\"submit\"").count(), 1);
        assert_eq!(html.matches(" hidden>").count(), 2);
        assert_eq!(html.matches("&lt;When&gt;").count(), 2);
        assert_eq!(html.matches("aria-current=\"step\"").count(), 1);
        assert!(html.contains("type=\"button\">&lt;Before&gt;</button>"));
        assert!(html.contains("type=\"button\">After</button>"));
    }

    #[test]
    fn a_wizard_can_have_few_steps() {
        assert_eq!(Wizard::new().html().into_string(), "");
        let html = Wizard::new().step("Only", html! {}).html().into_string();
        assert_eq!(html.matches("<fieldset>").count(), 1);
    }

    #[test]
    fn asks_for_a_moment() {
        let html = DateTimeField::new("at", "<At>").html().into_string();
        assert!(html.contains("&lt;At&gt;") && html.contains(">UTC</span>"));
        assert!(html.contains("name=\"at\"") && html.contains("value=\"\""));
        assert!(html.contains("aria-describedby=\"zone-at\""));
        assert!(!html.contains(" min=") && !html.contains(" max="));

        let html = DateTimeField::new("at", "At")
            .id("row-1")
            .value("2026-12-22T15:04:59Z")
            .min("2026-12-01T00:00Z")
            .max("2027-01-01T00:00:00.000Z")
            .error(Some("<No>"))
            .html()
            .into_string();
        for part in [
            "id=\"field-row-1\" name=\"at\"",
            "value=\"2026-12-22T15:04\"",
            "min=\"2026-12-01T00:00\"",
            "max=\"2027-01-01T00:00\"",
            "aria-invalid=\"true\"",
            "aria-describedby=\"zone-row-1 error-row-1\"",
            "id=\"error-row-1\">&lt;No&gt;",
        ] {
            assert!(html.contains(part), "{part}");
        }
        // What was wrong isn't shown as if it were a moment.
        let html = DateTimeField::new("at", "At").value("<tomorrow>").html();
        assert!(html.into_string().contains("value=\"\""));
    }

    #[test]
    fn reads_a_moment() {
        for (text, utc) in [
            ("2026-12-22T15:04Z", Some("2026-12-22T15:04Z")),
            // Without JavaScript.
            ("2026-12-22T15:04", Some("2026-12-22T15:04Z")),
            (" 2026-12-22T15:04:59Z ", Some("2026-12-22T15:04Z")),
            ("2026-12-22T15:04:59.123Z", Some("2026-12-22T15:04Z")),
            ("2028-02-29T00:00Z", Some("2028-02-29T00:00Z")),
            ("2000-02-29T23:59Z", Some("2000-02-29T23:59Z")),
            ("0001-01-01T00:00Z", Some("0001-01-01T00:00Z")),
            ("9999-12-31T23:59Z", Some("9999-12-31T23:59Z")),
            ("", None),
            ("T", None),
            ("Z", None),
            ("2026-12-22", None),
            ("2026-02-29T00:00Z", None),
            ("2100-02-29T00:00Z", None),
            ("2026-04-31T00:00Z", None),
            ("2026-13-01T00:00Z", None),
            ("2026-00-01T00:00Z", None),
            ("2026-01-00T00:00Z", None),
            ("0000-01-01T00:00Z", None),
            ("2026-12-22T24:00Z", None),
            ("2026-12-22T15:60Z", None),
            ("2026-12-22T15:04:60Z", None),
            ("2026-12-22T15:04:05:06Z", None),
            ("2026-12-22T15:04:05.xZ", None),
            ("2026-12-22T15:04+03:00", None),
            ("2026-12-22T15:04ZZ", None),
            ("2026-12-22-01T15:04Z", None),
            ("2026-1-2T3:04Z", None),
            ("+026-12-22T15:04Z", None),
            ("+020261-12-22T15:04Z", None),
            ("２026-12-22T15:04Z", None),
        ] {
            assert_eq!(DateTimeField::utc(text).as_deref(), utc, "{text}");
        }
    }

    #[test]
    fn rates_a_password() {
        let strength = PasswordStrength::new("new\"").avoid(["email", "name"]);
        let html = strength.html().into_string();
        assert!(html.contains("data-field=\"new&quot;\" data-avoid=\"email name\""));
        // Nothing is said until something is typed.
        assert!(html.contains("<div aria-hidden=\"true\" hidden>"));
        assert!(html.contains("role=\"status\"></span>"));
        assert_eq!(html.matches("<span hidden>").count(), 4);
        let html = PasswordStrength::new("p").texts(["<1>", "2", "3", "4"]);
        let html = html.html().into_string();
        assert!(html.contains("&lt;1&gt;") && html.contains("data-avoid=\"\""));
    }
}

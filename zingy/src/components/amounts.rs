use crate::language::say;
use maud::{Html, html};

/// An amount of money. It is typed and shown with the separators of whoever is looking, and
/// sent as a plain number, such as `1234.50`: read it with [`MoneyField::units`].
///
/// Amounts are always whole numbers of the smallest unit, such as cents, so that nothing is
/// lost in rounding. Without JavaScript, it is a plain number field.
#[derive(Clone, Debug)]
pub struct MoneyField {
    name: String,
    id: Option<String>,
    label: String,
    currency: String,
    decimals: u8,
    value: String,
    limits: [Option<i64>; 2],
    invalid: String,
    error: Option<String>,
}

impl MoneyField {
    /// `currency` is its code, which goes after the field. `decimals` is how many it has: 2
    /// for `USD`, and 0 for `CLP`.
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        currency: impl Into<String>,
        decimals: u8,
    ) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            currency: currency.into(),
            decimals,
            value: String::new(),
            limits: [None, None],
            invalid: say("This isn't a valid amount", "No es un monto válido").into(),
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as in
    /// [`RepeatedFields`](super::RepeatedFields).
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// In the smallest unit: 123450 is `1234.50` with two decimals.
    pub fn value(mut self, units: i64) -> Self {
        self.value = Self::plain(units, self.decimals);
        self
    }
    /// What the form sent, to show it again next to the error, even if it isn't an amount.
    pub fn typed(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.value = match Self::units(&text, self.decimals) {
            Some(units) => Self::plain(units, self.decimals),
            None => text,
        };
        self
    }
    /// The lowest amount, in the smallest unit. The server must check it too.
    pub fn min(mut self, units: i64) -> Self {
        self.limits[0] = Some(units);
        self
    }
    /// The highest amount, in the smallest unit. The server must check it too.
    pub fn max(mut self, units: i64) -> Self {
        self.limits[1] = Some(units);
        self
    }
    /// What the browser says about something that can't be understood.
    pub fn invalid_text(mut self, text: impl Into<String>) -> Self {
        self.invalid = text.into();
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// From what the form sends to the smallest unit: `1234.50` is 123450 with two decimals.
    /// `None` if it is empty, isn't a plain number, has more decimals or doesn't fit.
    pub fn units(text: &str, decimals: u8) -> Option<i64> {
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let text = text.trim();
        let (sign, number) = match text.strip_prefix('-') {
            Some(number) => ("-", number),
            None => ("", text),
        };
        let (whole, fraction) = match number.split_once('.') {
            Some((whole, fraction)) if digits(fraction) => (whole, fraction),
            Some(_) => return None,
            None => (number, ""),
        };
        // Browsers take ".5" as a number.
        let valid = digits(whole) || (whole.is_empty() && !fraction.is_empty());
        let decimals = usize::from(decimals);
        if !valid || fraction.len() > decimals {
            return None;
        }
        format!("{sign}{whole}{fraction:0<decimals$}").parse().ok()
    }

    fn plain(units: i64, decimals: u8) -> String {
        let decimals = usize::from(decimals);
        let sign = if units < 0 { "-" } else { "" };
        // At least a zero before the point.
        let digits = format!("{:0>1$}", units.unsigned_abs(), decimals + 1);
        let (whole, fraction) = digits.split_at(digits.len() - decimals);
        let point = if decimals > 0 { "." } else { "" };
        format!("{sign}{whole}{point}{fraction}")
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let currency = format!("currency-{id}");
        let described = match &error {
            Some(error) => format!("{currency} {error}"),
            None => currency.clone(),
        };
        let [min, max] = self
            .limits
            .map(|limit| limit.map(|units| Self::plain(units, self.decimals)));
        html! {
            div."field money" {
                label for={ "field-" (id) } { (self.label) }
                div.row {
                    // zingy.js turns it into text and moves the name to a hidden field, with the
                    // plain number. Browsers must not recall what was typed without it.
                    input id={ "field-" (id) } name=(self.name) type="number" autocomplete="off"
                        value=(self.value) step=(Self::plain(1, self.decimals)) min=[min] max=[max]
                        data-currency=(self.currency) data-decimals=(self.decimals) data-invalid=(self.invalid)
                        aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=(described);
                    span.hint id=(currency) { (self.currency) }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Two hours, when something starts and when it ends, and how long that is. Read them with
/// [`TimeRange::minutes`].
#[derive(Clone, Debug)]
pub struct TimeRange {
    names: [String; 2],
    id: Option<String>,
    label: String,
    values: [String; 2],
    overnight: bool,
    texts: [String; 2],
    notes: [String; 2],
    error: Option<String>,
}

impl TimeRange {
    /// `from` and `to` are the names of the fields.
    pub fn new(from: impl Into<String>, to: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            names: [from.into(), to.into()],
            id: None,
            label: label.into(),
            values: Default::default(),
            overnight: false,
            texts: [say("From", "Desde").into(), say("To", "Hasta").into()],
            notes: [
                say("the next day", "hasta el día siguiente").into(),
                say(
                    "It must end after it starts",
                    "Debe terminar después de empezar",
                )
                .into(),
            ],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as in
    /// [`RepeatedFields`](super::RepeatedFields).
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// Hours such as `09:30`. Nothing, or something else, leaves it empty.
    pub fn values(mut self, from: impl AsRef<str>, to: impl AsRef<str>) -> Self {
        self.values = [from.as_ref(), to.as_ref()].map(|text| {
            Self::minute(text).map_or_else(String::new, |minute| {
                format!("{:02}:{:02}", minute / 60, minute % 60)
            })
        });
        self
    }
    /// It can end the next day: from 22:00 to 06:00 are 8 hours.
    pub fn overnight(mut self) -> Self {
        self.overnight = true;
        self
    }
    pub fn texts(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.texts = [from.into(), to.into()];
        self
    }
    /// What it says when it ends the next day, and when it can't end at that hour.
    pub fn notes(mut self, next_day: impl Into<String>, wrong: impl Into<String>) -> Self {
        self.notes = [next_day.into(), wrong.into()];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// From what the form sends to minutes from midnight, like the ones of
    /// [`ScheduleEvent`](super::ScheduleEvent). If it can end the next day, `overnight`, the
    /// second one goes on from 1440: `22:00` and `06:00` are 1320 and 1800.
    ///
    /// `None` if they aren't hours, if they are the same one or if it ends before it starts.
    pub fn minutes(from: &str, to: &str, overnight: bool) -> Option<(u32, u32)> {
        let (from, to) = (Self::minute(from)?, Self::minute(to)?);
        match to {
            _ if to > from => Some((from, to)),
            _ if to < from && overnight => Some((from, to + 24 * 60)),
            _ => None,
        }
    }

    /// Databases write seconds too, which don't count.
    fn minute(text: &str) -> Option<u32> {
        let number = |text: &str, end: u32| {
            let valid = text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit());
            let number = valid.then(|| text.parse::<u32>().ok()).flatten();
            number.filter(|number| *number < end)
        };
        let mut parts = text.trim().splitn(3, ':');
        let minute = number(parts.next()?, 24)? * 60 + number(parts.next()?, 60)?;
        if let Some(seconds) = parts.next() {
            let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
            number(whole, 60)?;
            if !fraction.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        Some(minute)
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.names[0]);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let [next_day, wrong] = &self.notes;
        html! {
            fieldset."field range time-range" aria-describedby=[&error]
                data-overnight[self.overnight] data-next-day=(next_day) data-wrong=(wrong)
            {
                legend { (self.label) }
                div.row {
                    @for i in 0..2 {
                        label {
                            span { (self.texts[i]) }
                            input type="time" name=(self.names[i]) value=(self.values[i])
                                aria-invalid=[self.error.as_ref().map(|_| "true")];
                        }
                    }
                    // zingy.js writes here how long it is.
                    span.hint role="status" {}
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// One of a few colors, each with its name, which is in sight for the chosen one and on
/// hover. The form sends the color, such as `#1a5fb4`, or nothing if none was chosen: the
/// server must check that it is one of them.
#[derive(Clone, Debug)]
pub struct ColorChoice {
    name: String,
    label: String,
    colors: Vec<(String, String)>,
    value: String,
    error: Option<String>,
}

impl ColorChoice {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            colors: Vec::new(),
            value: String::new(),
            error: None,
        }
    }
    /// Written as `#rrggbb`, and sent in lowercase. Anything else is left out, since it
    /// couldn't be drawn.
    pub fn color(mut self, color: impl AsRef<str>, name: impl Into<String>) -> Self {
        let color = color.as_ref();
        let valid = color.strip_prefix('#').is_some_and(|digits| {
            digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())
        });
        if valid {
            self.colors.push((color.to_ascii_lowercase(), name.into()));
        }
        self
    }
    /// The chosen one.
    pub fn value(mut self, color: impl AsRef<str>) -> Self {
        self.value = color.as_ref().to_ascii_lowercase();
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
                div.color-choice {
                    @for (color, name) in &self.colors {
                        label {
                            span.swatch {
                                input type="radio" name=(self.name) value=(color) aria-label=(name) checked[self.value == *color];
                                svg viewBox="0 0 24 24" aria-hidden="true" {
                                    circle cx="12" cy="12" r="11" fill=(color) {}
                                }
                            }
                            span.color-name aria-hidden="true" { (name) }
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

    #[test]
    fn reads_an_amount_without_rounding() {
        for (text, decimals, units) in [
            ("1234.50", 2, Some(123450)),
            (" 1234.5 ", 2, Some(123450)),
            ("1234", 2, Some(123400)),
            ("1234", 0, Some(1234)),
            ("0", 0, Some(0)),
            ("-0.00", 2, Some(0)),
            ("-0.05", 2, Some(-5)),
            (".5", 2, Some(50)),
            ("007", 0, Some(7)),
            ("1.234", 3, Some(1234)),
            ("92233720368547758.07", 2, Some(i64::MAX)),
            ("-92233720368547758.08", 2, Some(i64::MIN)),
            ("92233720368547758.08", 2, None),
            ("9223372036854775807", 2, None),
            ("99999999999999999999", 0, None),
            ("1", 255, None),
            // It could be a thousand.
            ("1.000", 0, None),
            ("1.000", 2, None),
            ("1,234.50", 2, None),
            ("1.234,50", 2, None),
            ("1234,50", 2, None),
            ("1.2.3", 2, None),
            ("1.234?", 3, None),
            ("", 2, None),
            (" ", 2, None),
            (".", 2, None),
            ("5.", 2, None),
            ("-", 2, None),
            ("-.", 2, None),
            ("--5", 2, None),
            ("- 5", 2, None),
            ("+5", 2, None),
            ("5.-5", 2, None),
            ("1e3", 2, None),
            ("$5", 2, None),
            ("１２", 2, None),
        ] {
            assert_eq!(MoneyField::units(text, decimals), units, "{text}");
        }
    }

    #[test]
    fn writes_an_amount_that_can_be_read() {
        for (units, decimals, text) in [
            (0, 0, "0"),
            (0, 2, "0.00"),
            (5, 2, "0.05"),
            (-5, 2, "-0.05"),
            (123450, 2, "1234.50"),
            (1234, 0, "1234"),
            (i64::MIN, 2, "-92233720368547758.08"),
        ] {
            assert_eq!(MoneyField::plain(units, decimals), text);
            assert_eq!(MoneyField::units(text, decimals), Some(units));
        }
    }

    #[test]
    fn asks_for_an_amount() {
        let html = MoneyField::new("price", "<Price>", "CLP", 0).html();
        let html = html.into_string();
        for part in [
            "&lt;Price&gt;",
            "name=\"price\" type=\"number\"",
            "value=\"\" step=\"1\"",
            "aria-describedby=\"currency-price\"",
            "id=\"currency-price\">CLP</span>",
        ] {
            assert!(html.contains(part), "{part}");
        }
        assert!(!html.contains(" min=") && !html.contains(" max="));

        let field = MoneyField::new("price", "Price", "USD", 2)
            .id("row-1")
            .min(-50)
            .max(100000)
            .invalid_text("<What?>")
            .error(Some("<No>"));
        let html = field.clone().value(123450).html().into_string();
        for part in [
            "id=\"field-row-1\" name=\"price\"",
            "value=\"1234.50\" step=\"0.01\" min=\"-0.50\" max=\"1000.00\"",
            "data-decimals=\"2\" data-invalid=\"&lt;What?&gt;\"",
            "aria-invalid=\"true\" aria-describedby=\"currency-row-1 error-row-1\"",
            "id=\"error-row-1\">&lt;No&gt;",
        ] {
            assert!(html.contains(part), "{part}");
        }
        // What was typed comes back, written the usual way if it is an amount.
        for (typed, value) in [("7.5", "7.50"), ("<b>", "&lt;b&gt;"), ("", "")] {
            let html = field.clone().typed(typed).html().into_string();
            assert!(html.contains(&format!("value=\"{value}\"")), "{typed}");
        }
    }

    #[test]
    fn reads_two_hours() {
        for (from, to, same_day, overnight) in [
            ("09:00", "11:30", Some((540, 690)), Some((540, 690))),
            ("00:00", "23:59", Some((0, 1439)), Some((0, 1439))),
            (
                " 09:00:59 ",
                "09:01:00.000",
                Some((540, 541)),
                Some((540, 541)),
            ),
            ("22:00", "06:00", None, Some((1320, 1800))),
            ("00:01", "00:00", None, Some((1, 1440))),
            // Nothing or a whole day: it can't be known.
            ("08:00", "08:00", None, None),
            ("", "08:00", None, None),
            ("08:00", "", None, None),
            ("08:00", "24:00", None, None),
            ("08:00", "09:60", None, None),
            ("08:00", "09:00:60", None, None),
            ("08:00", "09:00:00.x", None, None),
            ("08:00", "09:00:00:00", None, None),
            ("8:00", "09:00", None, None),
            ("+8:00", "09:00", None, None),
            ("08", "09", None, None),
            ("08:00", "09:00 pm", None, None),
            ("０8:00", "09:00", None, None),
        ] {
            assert_eq!(TimeRange::minutes(from, to, false), same_day, "{from} {to}");
            assert_eq!(TimeRange::minutes(from, to, true), overnight, "{from} {to}");
        }
    }

    #[test]
    fn asks_for_two_hours() {
        let range = TimeRange::new("a", "b", "<Shift>");
        let html = range.clone().html().into_string();
        assert!(html.contains("&lt;Shift&gt;") && !html.contains("data-overnight"));
        assert_eq!(html.matches("value=\"\"").count(), 2);

        let html = range
            .id("row-1")
            .values("22:00:00", "<b>")
            .overnight()
            .texts("<Start>", "End")
            .notes("<tomorrow>", "Wrong")
            .error(Some("<No>"))
            .html()
            .into_string();
        for part in [
            "name=\"a\" value=\"22:00\" aria-invalid=\"true\"",
            "name=\"b\" value=\"\"",
            "aria-describedby=\"error-row-1\" data-overnight",
            "data-next-day=\"&lt;tomorrow&gt;\" data-wrong=\"Wrong\"",
            "&lt;Start&gt;",
            "id=\"error-row-1\">&lt;No&gt;",
        ] {
            assert!(html.contains(part), "{part}");
        }
    }

    #[test]
    fn chooses_a_color() {
        let choice = ColorChoice::new("c", "<Color>")
            .color("#1A5FB4", "<Blue>")
            .color("#17693a", "Green");
        let html = choice.clone().value("#1a5fB4").html().into_string();
        assert!(html.contains("&lt;Color&gt;") && html.contains("fill=\"#1a5fb4\""));
        assert!(html.contains("value=\"#1a5fb4\" aria-label=\"&lt;Blue&gt;\" checked"));
        assert_eq!(html.matches(" checked").count(), 1);

        let html = choice.error(Some("<No>")).html().into_string();
        assert!(!html.contains(" checked"));
        assert!(html.contains("aria-invalid=\"true\" aria-describedby=\"error-c\""));
        assert!(html.contains("id=\"error-c\">&lt;No&gt;"));
    }

    #[test]
    fn leaves_out_what_is_not_a_color() {
        let bad = [
            "",
            "#",
            "red",
            "#fff",
            "1a5fb4",
            "#1a5fbg",
            "#1a5fb4\"",
            "#1a5fb4ff",
            "##a5fb4",
            "#ñññ",
        ];
        let choice = ColorChoice::new("c", "C");
        let html = bad
            .iter()
            .fold(choice, |choice, color| choice.color(color, "Bad"));
        assert!(!html.html().into_string().contains("<label"));
    }
}

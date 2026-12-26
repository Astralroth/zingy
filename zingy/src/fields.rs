use crate::components::{
    Alert, Checkbox, CheckboxGroup, Field, NumberField, RadioGroup, Select, TextArea, Tone,
};
use crate::language::say;
use axum::http::StatusCode;
use maud::{Html, Output, ToHtml, html};
use std::{fmt, str::FromStr};

/// The fields of a form, declared once: from there come the form to fill in, what was sent
/// with its type, and the same form with its errors.
///
/// Declare them in a function that receives the initial values and returns the ones of the
/// form. The rules are those of each component: `required`, `max_length`, the options…
///
/// ```
/// use zingy::prelude::*;
///
/// #[derive(Debug)]
/// struct Customer { name: String, email: String, active: bool }
///
/// fn fields(f: &mut Fields, c: &Customer) -> Customer {
///     Customer {
///         name: f.add(Field::new("name", "Name").required().max_length(80), &c.name),
///         email: f.add(Field::new("email", "Email").kind("email").required(), &c.email),
///         active: f.add(Checkbox::new("active", "Active customer"), c.active),
///     }
/// }
///
/// let blank = Customer { name: String::new(), email: String::new(), active: true };
/// // To fill it in: insert it in an `HxForm`.
/// let form = Fields::new(|f| fields(f, &blank));
/// assert!(form.to_html().into_string().contains("maxlength=\"80\""));
///
/// // What arrives, with `Form(sent): Form<Vec<(String, String)>>` of Axum.
/// let sent = [("name", " Ana "), ("email", "ana@example.com")];
/// let (customer, mut form) = Fields::read(sent, |f| fields(f, &blank)).unwrap();
/// assert!(customer.name == "Ana" && !customer.active);
/// // What only the database knows.
/// form.error("email", "There is already a customer with this email.");
/// assert_eq!(form.status(), 422);
///
/// let form = Fields::read([("name", "Ana")], |f| fields(f, &blank)).unwrap_err();
/// assert_eq!(form.errors().next(), Some(("email", "Enter a valid email, like ana@example.com.")));
/// ```
///
/// Texts arrive trimmed and without control characters, except passwords, which arrive as
/// they were typed. Fields that weren't declared are ignored, and of a repeated one, the
/// first counts.
pub struct Fields {
    /// `None` when it isn't being read.
    sent: Option<Vec<(String, String)>>,
    texts: Box<FormTexts>,
    alerts: Vec<Alert>,
    parts: Vec<Part>,
}

struct Part {
    /// Empty for what isn't a field.
    name: String,
    draw: Draw,
    error: Option<String>,
}

type Draw = Box<dyn Fn(Option<&str>) -> Html + Send + Sync>;

/// What [`Fields`] says about what is wrong. Change them with [`Fields::texts`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FormTexts {
    /// Emails say [`Self::email`], which has an example.
    pub required: String,
    /// `{min}` is the number of characters.
    pub too_short: String,
    /// `{max}` is the number of characters.
    pub too_long: String,
    pub email: String,
    /// It isn't a whole number, or it is missing.
    pub number: String,
    /// With `{min}` and `{max}`.
    pub range: String,
    /// It isn't one of the options, or none was chosen.
    pub choose: String,
}

impl Default for FormTexts {
    fn default() -> Self {
        Self {
            required: say("Fill in this field.", "Completa este campo.").into(),
            too_short: say(
                "Use {min} characters or more.",
                "Usa {min} caracteres o más.",
            )
            .into(),
            too_long: say(
                "Use {max} characters or fewer.",
                "Usa {max} caracteres o menos.",
            )
            .into(),
            email: say(
                "Enter a valid email, like ana@example.com.",
                "Escribe un correo válido, como ana@example.com.",
            )
            .into(),
            number: say("Enter a whole number.", "Escribe un número entero.").into(),
            range: say(
                "Enter a number from {min} to {max}.",
                "Escribe un número entre {min} y {max}.",
            )
            .into(),
            choose: say("Choose one of the options.", "Elige una de las opciones.").into(),
        }
    }
}

impl Fields {
    /// The form to fill in, with the initial values. Nothing is checked.
    pub fn new<T>(declare: impl FnOnce(&mut Self) -> T) -> Self {
        let mut fields = Self::declared(None, declare).1;
        // Those of the rules between fields, which `declare` checks also here.
        fields.alerts.clear();
        for part in &mut fields.parts {
            part.error = None;
        }
        fields
    }

    /// What was sent, if it is all right, with the form in case the database finds something
    /// wrong. Otherwise, the form with what was typed and its errors.
    pub fn read<T>(
        sent: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
        declare: impl FnOnce(&mut Self) -> T,
    ) -> Result<(T, Self), Self> {
        let sent = sent.into_iter().map(|(k, v)| (k.into(), v.into()));
        let (value, mut fields) = Self::declared(Some(sent.collect()), declare);
        // From here on, only the form is needed.
        fields.sent = None;
        if fields.is_wrong() {
            Err(fields)
        } else {
            Ok((value, fields))
        }
    }

    fn declared<T>(
        sent: Option<Vec<(String, String)>>,
        declare: impl FnOnce(&mut Self) -> T,
    ) -> (T, Self) {
        let mut fields = Self {
            sent,
            texts: Box::default(),
            alerts: Vec::new(),
            parts: Vec::new(),
        };
        let value = declare(&mut fields);
        (value, fields)
    }

    /// What the fields that come after say when they are wrong, in words of your own. Keep them
    /// in a function of the application and call this first in each form. To change only the
    /// language, there is [`set_language`](crate::set_language).
    pub fn texts(&mut self, texts: FormTexts) {
        *self.texts = texts;
    }

    /// A field, which shows `initial` until something is sent. Returns its value: a text, a
    /// number (`i64`, always required) or a `bool`, according to the component.
    ///
    /// If what was sent is wrong it returns `initial`, only so that `declare` can go on:
    /// [`Self::read`] doesn't give it to anyone.
    pub fn add<I: Input>(&mut self, component: I, initial: impl Into<I::Value>) -> I::Value {
        self.place(component, Some(initial.into()), true)
            .expect("with an initial value there is always one")
    }

    /// A field that can be left empty, which is `None`.
    pub fn optional<I: Input>(
        &mut self,
        component: I,
        initial: Option<I::Value>,
    ) -> Option<I::Value> {
        self.place(component, initial, false)
    }

    /// A field with a rule of its own, after those of the component. `wrong` returns what to
    /// say, if anything.
    ///
    /// ```
    /// # use zingy::prelude::*;
    /// # let form = Fields::read([("code", "x")], |f| {
    /// let code = Field::new("code", "Code").required();
    /// f.check(code, "", |code| (!code.starts_with("ZN-")).then_some("It begins with ZN-."))
    /// # }).unwrap_err();
    /// # assert_eq!(form.errors().next(), Some(("code", "It begins with ZN-.")));
    /// ```
    pub fn check<I: Input, E: Into<String>>(
        &mut self,
        component: I,
        initial: impl Into<I::Value>,
        wrong: impl FnOnce(&I::Value) -> Option<E>,
    ) -> I::Value {
        let value = self.add(component, initial);
        if self.sent.is_some()
            && let Some(part) = self.parts.last_mut()
            && part.error.is_none()
        {
            part.error = wrong(&value).map(Into::into);
        }
        value
    }

    /// A [`Select`] or a [`RadioGroup`] of values of any type. Each option has its value, how
    /// it is sent and its text. What isn't among them is rejected.
    ///
    /// ```
    /// # use zingy::prelude::*;
    /// #[derive(Clone, Copy, Debug, PartialEq)]
    /// enum Size { Small, Large }
    ///
    /// let fields = |f: &mut Fields| {
    ///     let sizes = [(Size::Small, "s", "Small"), (Size::Large, "l", "Large")];
    ///     f.choose(Select::new("size", "Size"), Size::Small, sizes)
    /// };
    /// assert_eq!(Fields::read([("size", "l")], fields).unwrap().0, Size::Large);
    /// assert!(Fields::read([("size", "huge")], fields).is_err());
    /// ```
    pub fn choose<T: PartialEq, V: Into<String>, L: Into<String>>(
        &mut self,
        mut component: impl Choice,
        initial: T,
        options: impl IntoIterator<Item = (T, V, L)>,
    ) -> T {
        let (mut values, mut current) = (Vec::new(), String::new());
        for (value, sent, text) in options {
            let sent = sent.into();
            if value == initial {
                current.clone_from(&sent);
            }
            component = component.offer(sent.clone(), text.into());
            values.push((sent, value));
        }
        let chosen = self.add(component, current);
        let found = values.into_iter().find(|(sent, _)| *sent == chosen);
        found.map_or(initial, |(_, value)| value)
    }

    /// Something that travels without being seen, such as the version being edited. Anyone
    /// can change it. If it is missing or wrong, it is the one by default.
    pub fn hidden<T: FromStr + fmt::Display + Default>(&mut self, name: &str, initial: T) -> T {
        let value = match &self.sent {
            None => initial,
            Some(sent) => first(sent, name).parse().unwrap_or_default(),
        };
        let (own, text) = (name.to_owned(), value.to_string());
        self.push(
            name,
            None,
            Box::new(move |error| {
                html! {
                    // Nobody sees the field, but its error has to be seen.
                    @if let Some(error) = error { (Alert::new(error, Tone::Danger)) }
                    input type="hidden" name=(own) value=(text);
                }
            }),
        );
        value
    }

    /// Any other component, or HTML of your own, for a text. `draw` receives its value and
    /// what is wrong with it. Check it with [`Self::error`].
    ///
    /// ```
    /// # use zingy::prelude::*;
    /// # Fields::new(|f| {
    /// let starts = f.custom("starts", "", |value, error| {
    ///     DateTimeField::new("starts", "Starts").value(value).error(error).to_html()
    /// });
    /// if starts.is_empty() {
    ///     f.error("starts", "Choose when it starts.");
    /// }
    /// # });
    /// ```
    pub fn custom(
        &mut self,
        name: &str,
        initial: impl Into<String>,
        draw: impl Fn(&str, Option<&str>) -> Html + Send + Sync + 'static,
    ) -> String {
        let value = match &self.sent {
            None => initial.into(),
            Some(sent) => clean(first(sent, name), true),
        };
        let shown = value.clone();
        self.push(name, None, Box::new(move |error| draw(&shown, error)));
        value
    }

    /// HTML between the fields.
    pub fn html(&mut self, content: Html) {
        self.push("", None, Box::new(move |_| content.clone()));
    }

    /// Says what is wrong with a field: from `declare`, for rules between several, or later,
    /// for what only the database knows. The first error of each one stays.
    ///
    /// # Panics
    ///
    /// If there is no such field, only in debug builds. In the others, it is shown above the
    /// form.
    pub fn error(&mut self, name: &str, text: impl Into<String>) {
        let part = self
            .parts
            .iter_mut()
            .find(|p| !name.is_empty() && p.name == name);
        debug_assert!(part.is_some(), "the form has no field `{name}`");
        match part {
            Some(part) => {
                part.error.get_or_insert_with(|| text.into());
            }
            None => self.alert(Alert::new(text, Tone::Danger)),
        }
    }

    /// Says above the fields what is wrong with the whole form.
    pub fn alert(&mut self, alert: Alert) {
        self.alerts.push(alert);
    }

    /// The name of each field that is wrong, and why.
    pub fn errors(&self) -> impl Iterator<Item = (&str, &str)> {
        let parts = self.parts.iter();
        parts.filter_map(|p| Some((p.name.as_str(), p.error.as_deref()?)))
    }

    /// For the response with this form: 422 if something is wrong, or else 200.
    pub fn status(&self) -> StatusCode {
        if self.is_wrong() {
            StatusCode::UNPROCESSABLE_ENTITY
        } else {
            StatusCode::OK
        }
    }

    fn is_wrong(&self) -> bool {
        !self.alerts.is_empty() || self.errors().next().is_some()
    }

    fn place<I: Input>(
        &mut self,
        mut component: I,
        initial: Option<I::Value>,
        required: bool,
    ) -> Option<I::Value> {
        component.demand(required);
        let name = component.name().to_owned();
        let (value, error) = match &self.sent {
            None => {
                if let Some(value) = &initial {
                    component.show(value);
                }
                (initial, None)
            }
            Some(sent) => {
                let sent: Vec<_> = sent.iter().filter(|(n, _)| *n == name).collect();
                let sent: Vec<_> = sent.iter().map(|(_, v)| v.as_str()).collect();
                let read = component.read(&sent, &self.texts);
                if !required && sent.iter().all(|v| v.trim().is_empty()) {
                    (None, None)
                } else {
                    match read {
                        Ok(value) => (Some(value), None),
                        Err(error) => (initial, Some(error)),
                    }
                }
            }
        };
        self.push(&name, error, Box::new(move |error| component.draw(error)));
        value
    }

    fn push(&mut self, name: &str, error: Option<String>, draw: Draw) {
        debug_assert!(
            name.is_empty() || self.parts.iter().all(|p| p.name != name),
            "the form has the field `{name}` twice"
        );
        self.parts.push(Part {
            name: name.into(),
            draw,
            error,
        });
    }
}

impl ToHtml for Fields {
    fn append_html_to(&self, output: &mut Output) {
        output.push(html! {
            @for alert in &self.alerts { (alert) }
            @for part in &self.parts {
                ((part.draw)(part.error.as_deref()))
            }
        });
    }
}

/// Without the values, which can be private.
impl fmt::Debug for Fields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.parts.iter().map(|p| &p.name);
        f.debug_struct("Fields")
            .field(
                "names",
                &names.filter(|n| !n.is_empty()).collect::<Vec<_>>(),
            )
            .field("errors", &self.errors().collect::<Vec<_>>())
            .field("alerts", &self.alerts)
            .finish()
    }
}

fn first<'a>(sent: &'a [(String, String)], name: &str) -> &'a str {
    let found = sent.iter().find(|(n, _)| n == name);
    found.map_or("", |(_, value)| value)
}

/// Trimmed and without control characters: databases reject some, and nobody sees them.
fn clean(text: &str, multiline: bool) -> String {
    // Browsers count each line break as one character, but send two.
    let text = text.replace("\r\n", "\n");
    let chars = text.chars().filter_map(|c| match c {
        '\n' | '\t' if multiline => Some(c),
        '\r' if multiline => Some('\n'),
        '\n' | '\t' | '\r' => Some(' '),
        c => (!c.is_control()).then_some(c),
    });
    chars.collect::<String>().trim().to_owned()
}

/// Whether it looks like an email. That it exists is only known by sending something to it.
pub fn valid_email(email: &str) -> bool {
    email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(user, domain)| !user.is_empty() && domain.contains('.'))
}

struct Length<'a> {
    required: bool,
    required_text: Option<&'a String>,
    min: Option<usize>,
    max: Option<usize>,
}

impl Length<'_> {
    fn check(&self, text: &str, texts: &FormTexts) -> Result<(), String> {
        let count = text.chars().count();
        if count == 0 {
            return if self.required {
                Err(self.required_text.unwrap_or(&texts.required).clone())
            } else {
                Ok(())
            };
        }
        if let Some(min) = self.min.filter(|min| count < *min) {
            return Err(texts.too_short.replace("{min}", &min.to_string()));
        }
        if let Some(max) = self.max.filter(|max| count > *max) {
            return Err(texts.too_long.replace("{max}", &max.to_string()));
        }
        Ok(())
    }
}

mod sealed {
    use super::{FormTexts, Html};

    pub trait Sealed: Send + Sync + 'static {
        type Read;
        fn name(&self) -> &str;
        /// Whether it can be left empty, for the ones that care.
        fn demand(&mut self, _required: bool) {}
        fn show(&mut self, value: &Self::Read);
        /// Also shows what was sent, right or wrong.
        fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<Self::Read, String>;
        fn draw(&self, error: Option<&str>) -> Html;
    }
}
use sealed::Sealed;

/// The components that [`Fields::add`] knows: [`Field`], [`TextArea`], [`NumberField`],
/// [`Checkbox`], [`Select`], [`RadioGroup`] and [`CheckboxGroup`]. For any other, there is
/// [`Fields::custom`].
pub trait Input: Sealed<Read = Self::Value> {
    type Value;
}

/// The components that [`Fields::choose`] knows: [`Select`] and [`RadioGroup`].
pub trait Choice: Input<Value = String> {
    #[doc(hidden)]
    fn offer(self, value: String, text: String) -> Self;
}

impl Input for Field {
    type Value = String;
}

impl Sealed for Field {
    type Read = String;

    fn name(&self) -> &str {
        &self.name
    }
    fn demand(&mut self, required: bool) {
        self.required &= required;
    }
    fn show(&mut self, value: &String) {
        *self = self.clone().value(value);
    }
    fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<String, String> {
        let sent = sent.first().copied().unwrap_or_default();
        let value = if self.kind == "password" {
            sent.to_owned()
        } else {
            clean(sent, false)
        };
        self.show(&value);
        let email = self.kind == "email";
        let length = Length {
            required: self.required,
            required_text: self
                .required_text
                .as_ref()
                .or(email.then_some(&texts.email)),
            min: self.min_length,
            max: self.max_length,
        };
        length.check(&value, texts)?;
        if email && !value.is_empty() && !valid_email(&value) {
            return Err(texts.email.clone());
        }
        Ok(value)
    }
    fn draw(&self, error: Option<&str>) -> Html {
        self.clone().error(error).to_html()
    }
}

impl Input for TextArea {
    type Value = String;
}

impl Sealed for TextArea {
    type Read = String;

    fn name(&self) -> &str {
        &self.name
    }
    fn demand(&mut self, required: bool) {
        self.required &= required;
    }
    fn show(&mut self, value: &String) {
        *self = self.clone().value(value);
    }
    fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<String, String> {
        let value = clean(sent.first().copied().unwrap_or_default(), true);
        self.show(&value);
        let length = Length {
            required: self.required,
            required_text: self.required_text.as_ref(),
            min: self.min_length,
            max: self.max_length,
        };
        length.check(&value, texts)?;
        Ok(value)
    }
    fn draw(&self, error: Option<&str>) -> Html {
        self.clone().error(error).to_html()
    }
}

impl Input for NumberField {
    type Value = i64;
}

impl Sealed for NumberField {
    type Read = i64;

    fn name(&self) -> &str {
        &self.name
    }
    fn demand(&mut self, required: bool) {
        self.required = required;
    }
    fn show(&mut self, value: &i64) {
        *self = self.clone().value(*value);
    }
    fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<i64, String> {
        let typed = clean(sent.first().copied().unwrap_or_default(), false);
        let number = typed.parse::<i64>();
        self.value = Some(typed);
        let number = number.map_err(|_| texts.number.clone())?;
        match self.range {
            Some((min, max)) if !(min..=max).contains(&number) => Err(texts
                .range
                .replace("{min}", &min.to_string())
                .replace("{max}", &max.to_string())),
            _ => Ok(number),
        }
    }
    fn draw(&self, error: Option<&str>) -> Html {
        self.clone().error(error).to_html()
    }
}

impl Input for Checkbox {
    type Value = bool;
}

impl Sealed for Checkbox {
    type Read = bool;

    fn name(&self) -> &str {
        &self.name
    }
    fn show(&mut self, value: &bool) {
        *self = self.clone().checked(*value);
    }
    fn read(&mut self, sent: &[&str], _: &FormTexts) -> Result<bool, String> {
        let value = sent.first() == Some(&"true");
        self.show(&value);
        Ok(value)
    }
    fn draw(&self, error: Option<&str>) -> Html {
        self.clone().error(error).to_html()
    }
}

/// `Select` and `RadioGroup` have the same methods.
macro_rules! choice {
    ($($component:ty),*) => {$(
        impl Input for $component {
            type Value = String;
        }

        impl Choice for $component {
            fn offer(self, value: String, text: String) -> Self {
                self.option(value, text)
            }
        }

        impl Sealed for $component {
            type Read = String;

            fn name(&self) -> &str {
                &self.name
            }
            fn show(&mut self, value: &String) {
                *self = self.clone().value(value);
            }
            fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<String, String> {
                let value = sent.first().copied().unwrap_or_default().to_owned();
                self.show(&value);
                // Also without anything sent: an empty option says that it can be so.
                if self.options.iter().any(|(offered, _)| *offered == value) {
                    Ok(value)
                } else {
                    Err(texts.choose.clone())
                }
            }
            fn draw(&self, error: Option<&str>) -> Html {
                self.clone().error(error).to_html()
            }
        }
    )*};
}

choice!(Select, RadioGroup);

impl Input for CheckboxGroup {
    type Value = Vec<String>;
}

impl Sealed for CheckboxGroup {
    type Read = Vec<String>;

    fn name(&self) -> &str {
        &self.name
    }
    fn show(&mut self, chosen: &Vec<String>) {
        for (value, _, checked) in &mut self.options {
            *checked = chosen.contains(value);
        }
    }
    /// In the order of the options, and each one once.
    fn read(&mut self, sent: &[&str], texts: &FormTexts) -> Result<Vec<String>, String> {
        for (value, _, checked) in &mut self.options {
            *checked = sent.contains(&value.as_str());
        }
        let offered = |sent: &&str| self.options.iter().any(|(value, ..)| value == sent);
        if !sent.iter().all(offered) {
            return Err(texts.choose.clone());
        }
        let chosen = self.options.iter().filter(|(.., checked)| *checked);
        Ok(chosen.map(|(value, ..)| value.clone()).collect())
    }
    fn draw(&self, error: Option<&str>) -> Html {
        self.clone().error(error).to_html()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of<T: fmt::Debug>(form: Result<(T, Fields), Fields>) -> String {
        let form = form.unwrap_err();
        assert_eq!(form.status(), 422);
        form.errors().next().unwrap().1.to_owned()
    }

    #[test]
    fn checks_the_length_in_characters() {
        let name = |f: &mut Fields| f.add(Field::new("a", "A").min_length(2).max_length(3), "");
        let read = |text: &str| Fields::read([("a", text)], name);
        for right in ["", "  ", "ñé", "🎉🎉🎉", " abc \r\n"] {
            assert_eq!(read(right).unwrap().0, right.trim(), "{right:?}");
        }
        assert_eq!(text_of(read(" a ")), "Use 2 characters or more.");
        assert_eq!(text_of(read("abcd")), "Use 3 characters or fewer.");
        let html = Fields::new(name).to_html().into_string();
        assert!(html.contains(r#"minlength="2" maxlength="3""#) && !html.contains("required"));

        // A line break counts as one, as in the counter that the browser shows.
        let area = |f: &mut Fields| f.add(TextArea::new("a", "A").required().max_length(3), "");
        assert_eq!(Fields::read([("a", "a\r\nb")], area).unwrap().0, "a\nb");
        assert_eq!(
            text_of(Fields::read([("a", " \r\n")], area)),
            "Fill in this field."
        );
        assert!(
            Fields::new(area)
                .to_html()
                .into_string()
                .contains(" required")
        );
    }

    #[test]
    fn survives_whatever_is_sent() {
        let all = |f: &mut Fields| {
            let choice = |c: Select| c.option("x", "X");
            (
                f.add(Field::new("text", "T"), "initial"),
                f.optional(NumberField::new("number", "N"), Some(3)),
                f.optional(choice(Select::new("one", "O")), None),
                f.add(CheckboxGroup::new("some", "S").option("x", "X", true), []),
                f.add(Checkbox::new("on", "C"), true),
                f.hidden("version", 7),
                f.custom("own", "", |_, _| html! {}),
            )
        };
        let nothing = (String::new(), None, None, vec![], false, 0, String::new());
        let none: [(&str, &str); 0] = [];
        assert_eq!(Fields::read(none, all).unwrap().0, nothing);

        let huge = "é\0".repeat(1_000_000);
        let sent = [
            ("text", "a\0\u{1b}\u{85}\tb"),
            ("text", "second"),
            ("number", " -5 "),
            ("some", "x"),
            ("some", "x"),
            ("on", "maybe"),
            ("version", "99999999999"),
            ("own", "a\r\nb\0"),
            ("", "nameless"),
            ("other", huge.as_str()),
        ];
        let expected = (
            "a b".into(),
            Some(-5),
            None,
            vec!["x".into()],
            false,
            0,
            "a\nb".into(),
        );
        assert_eq!(Fields::read(sent, all).unwrap().0, expected);

        for (name, value) in [
            ("number", "99999999999999999999"),
            ("number", "1.5"),
            ("number", "\0x"),
            ("one", "y"),
            ("one", "x\0"),
            ("some", "y"),
        ] {
            let form = Fields::read([(name, value)], all).unwrap_err();
            assert_eq!(
                form.errors().map(|e| e.0).collect::<Vec<_>>(),
                [name],
                "{value:?}"
            );
        }
        let long = |f: &mut Fields| f.add(Field::new("a", "A").max_length(9), "");
        assert_eq!(
            text_of(Fields::read([("a", huge)], long)),
            "Use 9 characters or fewer."
        );
    }

    #[test]
    fn shows_what_was_typed_with_its_errors() {
        let fields = |f: &mut Fields| {
            f.html(html! { p { "Before" } });
            f.add(
                Field::new("name", "Name").required_text("Enter a name."),
                "Initial",
            );
            f.add(Field::new("key", "Key").kind("password").min_length(9), "");
            f.add(NumberField::new("n", "N").range(1..=5), 3);
            f.html(html! { p { "After" } });
        };
        let html = Fields::new(fields).to_html().into_string();
        assert!(html.contains("value=\"Initial\"") && html.contains("value=\"3\""));
        assert!(html.starts_with("<p>Before") && html.ends_with("After</p>"));
        assert!(!html.contains("aria-invalid"));

        let sent = [("name", " "), ("key", " s<cret"), ("n", "\"6")];
        let html = Fields::read(sent, fields)
            .unwrap_err()
            .to_html()
            .into_string();
        assert!(html.contains("id=\"error-name\">Enter a name.</p>") && html.contains("&quot;6"));
        assert!(!html.contains("cret") && !html.contains("Initial"));
        assert_eq!(html.matches("aria-invalid").count(), 3);
        let sent = [("name", "A"), ("key", ""), ("n", "6")];
        assert_eq!(
            text_of(Fields::read(sent, fields)),
            "Enter a number from 1 to 5."
        );
    }

    #[test]
    fn keeps_passwords_as_they_were_typed() {
        let key = |f: &mut Fields| f.add(Field::new("a", "A").kind("password").required(), "");
        assert_eq!(Fields::read([("a", " x ")], key).unwrap().0, " x ");
    }

    #[test]
    fn only_checks_emails_with_something() {
        let email = |f: &mut Fields| f.add(Field::new("a", "A").kind("email"), "");
        assert_eq!(Fields::read([("a", " ")], email).unwrap().0, "");
        assert!(Fields::read([("a", "ana@example.com")], email).is_ok());
        for wrong in ["ana", "@example.com", "ana@localhost", "a b@example.com"] {
            assert!(Fields::read([("a", wrong)], email).is_err(), "{wrong}");
        }
    }

    #[test]
    fn chooses_among_what_is_offered() {
        let choice = |f: &mut Fields| {
            let options = [
                (None, "", "None yet"),
                (Some(1), "a", "One"),
                (Some(2), "b", "Two"),
            ];
            f.choose(RadioGroup::new("c", "C"), Some(2), options)
        };
        let html = Fields::new(choice).to_html().into_string();
        assert!(html.contains("value=\"b\" checked"));
        assert_eq!(Fields::read([("c", "a")], choice).unwrap().0, Some(1));
        assert_eq!(Fields::read([("c", "")], choice).unwrap().0, None);
        assert_eq!(
            text_of(Fields::read([("c", "z")], choice)),
            "Choose one of the options."
        );
    }

    #[test]
    fn checks_rules_between_fields_only_when_reading() {
        let range = |f: &mut Fields| {
            let from = f.add(NumberField::new("from", "From"), 9);
            let to = f.add(NumberField::new("to", "To"), 1);
            if from > to {
                f.error("to", "It is before the other.");
                f.alert(Alert::new("Look again.", Tone::Danger));
            }
        };
        assert_eq!(Fields::new(range).status(), 200);
        let form = Fields::read([("from", "2"), ("to", "1")], range).unwrap_err();
        assert!(
            form.to_html()
                .into_string()
                .starts_with("<div class=\"alert danger\"")
        );
        assert!(Fields::read([("from", "1"), ("to", "2")], range).is_ok());
    }

    #[test]
    fn accepts_later_errors() {
        let terms = |f: &mut Fields| {
            let accept = Checkbox::new("terms", "I accept");
            f.check(accept, false, |yes| (!yes).then_some("Accept them."))
        };
        assert_eq!(text_of(Fields::read([("x", "")], terms)), "Accept them.");
        let (_, mut form) = Fields::read([("terms", "true")], terms).unwrap();
        assert_eq!(form.status(), 200);
        form.error("terms", "They have changed.");
        form.error("terms", "Not this one.");
        assert_eq!(form.status(), 422);
        let html = form.to_html().into_string();
        assert!(html.contains("id=\"error-terms\">They have changed.") && html.contains("checked"));
    }

    #[test]
    fn speaks_other_languages() {
        let form = Fields::read([("a", "abc")], |f| {
            f.texts(FormTexts {
                too_long: "Máximo: {max}.".into(),
                ..FormTexts::default()
            });
            f.add(Field::new("a", "A").max_length(2), "")
        });
        assert_eq!(text_of(form), "Máximo: 2.");
    }

    #[test]
    #[should_panic(expected = "the form has no field `mail`")]
    fn notices_errors_of_unknown_fields() {
        Fields::new(|f| f.add(Field::new("email", "Email"), "")).error("mail", "Taken.");
    }

    #[test]
    #[should_panic(expected = "the form has the field `a` twice")]
    fn notices_repeated_names() {
        Fields::new(|f| (f.hidden("a", 1), f.hidden("a", 2)));
    }
}

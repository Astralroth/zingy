use crate::language::say;
use maud::{Html, html};
use std::collections::HashSet;

/// A text with a fixed form, such as a phone or a product code. While it is typed or pasted,
/// zingy.js puts what is always there; the form sends it as it is shown.
///
/// Anyone can send another text: read it with [`MaskedField::read`] or, for a RUT, with
/// [`MaskedField::valid_chilean_rut`]. Without JavaScript, it is a field like any other, and
/// they also accept it without its separators.
#[derive(Clone, Debug)]
pub struct MaskedField {
    name: String,
    id: Option<String>,
    label: String,
    /// `None` for a RUT, which grows from the right.
    pattern: Option<String>,
    value: String,
    hint: String,
    required: bool,
    error: Option<String>,
}

impl MaskedField {
    /// In `pattern`, each `#` is a digit and each `@` a letter from A to Z. The rest is always
    /// there: `+56 9 #### ####`, `@@-####`.
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        pattern: impl Into<String>,
    ) -> Self {
        let pattern = pattern.into();
        let (mut digits, mut letters) = (('1'..='9').chain(['0']).cycle(), ('A'..='Z').cycle());
        let example = pattern.chars().filter_map(|c| match c {
            '#' => digits.next(),
            '@' => letters.next(),
            _ => Some(c),
        });
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            hint: format!(
                "{} {}",
                say("Such as", "Por ejemplo,"),
                example.collect::<String>()
            ),
            pattern: Some(pattern),
            value: String::new(),
            required: false,
            error: None,
        }
    }
    /// The number that identifies people and companies in Chile, such as `12.345.678-5`. The
    /// last one, which can be a K, comes from the others: check it with
    /// [`MaskedField::valid_chilean_rut`].
    pub fn chilean_rut(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            pattern: None,
            hint: say("Such as 12.345.678-5", "Por ejemplo, 12.345.678-5").into(),
            ..Self::new(name, label, "")
        }
    }
    /// Needed when another field on the page has the same name, such as in
    /// [`RepeatedFields`](super::RepeatedFields).
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// With its separators or without them. What doesn't have the form stays as it is, to
    /// show it again next to the error.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        let value = value.into();
        self.value = match &self.pattern {
            Some(pattern) => Self::read(pattern, &value).map(|typed| fill(pattern, &typed)),
            None => rut(&value).map(|(body, check)| {
                let mut text = String::new();
                for (i, digit) in body.chars().enumerate() {
                    if i > 0 && (body.len() - i).is_multiple_of(3) {
                        text.push('.');
                    }
                    text.push(digit);
                }
                format!("{text}-{check}")
            }),
        }
        .unwrap_or(value);
        self
    }
    /// Help below the field, instead of an example.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = text.into();
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Only what was typed: `12345678` from `+56 9 1234 5678`. It can also come without the
    /// separators, or without what goes before the first mark. `None` if it isn't complete.
    pub fn read(pattern: &str, text: &str) -> Option<String> {
        let is_mark = |c: &char| matches!(c, '#' | '@');
        let typed: Vec<char> = text.chars().filter(|c| c.is_alphanumeric()).collect();
        let form: Vec<char> = pattern
            .chars()
            .filter(|c| is_mark(c) || c.is_alphanumeric())
            .collect();
        let before = form.iter().position(is_mark)?;
        let only_marks: Vec<char> = form.iter().copied().filter(|c| is_mark(c)).collect();
        // With all that is fixed, with only the end of what goes before, or with nothing.
        let mut forms = (0..=before)
            .map(|from| &form[from..])
            .chain([&only_marks[..]]);
        let form = forms.find(|form| {
            form.len() == typed.len()
                && form.iter().zip(&typed).all(|(mark, c)| match mark {
                    '#' => c.is_ascii_digit(),
                    '@' => c.is_ascii_alphabetic(),
                    _ => mark.eq_ignore_ascii_case(c),
                })
        })?;
        let marked = form.iter().zip(&typed).filter(|(mark, _)| is_mark(mark));
        Some(marked.map(|(_, c)| c).collect())
    }

    /// A Chilean RUT without separators, such as `123456785`, if its check digit is right.
    /// It says nothing about who has it, or if anyone does.
    pub fn valid_chilean_rut(text: &str) -> Option<String> {
        let (body, check) = rut(text)?;
        let digits = body.bytes().rev().map(|b| u32::from(b - b'0'));
        // Each one by 2, 3, 4, 5, 6, 7 and again by 2, from the right.
        let sum: u32 = digits.zip((2..=7).cycle()).map(|(d, by)| d * by).sum();
        let expected = match 11 - sum % 11 {
            11 => '0',
            10 => 'K',
            digit => char::from_digit(digit, 10)?,
        };
        (check == expected).then(|| format!("{body}{check}"))
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let described = [Some(format!("hint-{id}")), error.clone()];
        let described: Vec<_> = described.into_iter().flatten().collect();
        let only_digits = self.pattern.as_ref().is_some_and(|p| !p.contains('@'));
        html! {
            div.field {
                label for={ "field-" (id) } { (self.label) }
                // Without `maxlength`, which would cut what is pasted in another form.
                input.masked id={ "field-" (id) } name=(self.name) type="text" value=(self.value)
                    required[self.required] data-pattern=[&self.pattern] spellcheck="false"
                    inputmode=[only_digits.then_some("numeric")]
                    aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=(described.join(" "));
                p.hint id={ "hint-" (id) } { (self.hint) }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// Puts what was typed in the marks of its pattern.
fn fill(pattern: &str, typed: &str) -> String {
    let mut typed = typed.chars();
    let chars = pattern.chars();
    chars
        .filter_map(|c| match c {
            '#' | '@' => typed.next(),
            _ => Some(c),
        })
        .collect()
}

/// The digits of a RUT, without zeros before them, and the one that checks them.
fn rut(text: &str) -> Option<(String, char)> {
    let mut chars: Vec<char> = text
        .chars()
        .filter(|c| !matches!(c, '.' | '-') && !c.is_whitespace())
        .collect();
    let check = chars.pop()?.to_ascii_uppercase();
    let is_valid = chars.iter().all(char::is_ascii_digit) && matches!(check, '0'..='9' | 'K');
    let body: String = chars.into_iter().skip_while(|c| *c == '0').collect();
    (is_valid && (1..=8).contains(&body.len())).then_some((body, check))
}

/// Short free texts, such as the labels of a product. Enter or a comma adds each one, and
/// several can be pasted at once. To choose among what the server has, use
/// [`Autocomplete`](super::Autocomplete).
///
/// The form sends the name once for each and, without JavaScript, all of them in a text with
/// commas: [`TagsField::read`] understands both.
#[derive(Clone, Debug)]
pub struct TagsField {
    name: String,
    id: Option<String>,
    label: String,
    values: Vec<String>,
    maximum: Option<usize>,
    suggestions: Vec<String>,
    hint: String,
    texts: [String; 3],
    error: Option<String>,
}

impl TagsField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            values: Vec::new(),
            maximum: None,
            suggestions: Vec::new(),
            hint: say("Separate them with commas.", "Sepáralas con comas.").into(),
            texts: [
                say("Remove", "Quitar").into(),
                say("“{tag}” is already there.", "“{tag}” ya está.").into(),
                say(
                    "There can't be more than {max}.",
                    "No puede haber más de {max}.",
                )
                .into(),
            ],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// The ones it already has. One with a comma becomes two.
    pub fn values<T: AsRef<str>>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.values = split_tags(values);
        self
    }
    /// With this many, no more can be added. The server must check it too.
    pub fn maximum(mut self, tags: usize) -> Self {
        self.maximum = Some(tags);
        self
    }
    /// Offers these while typing, but accepts any other.
    pub fn suggestions<T: Into<String>>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.suggestions = values.into_iter().map(Into::into).collect();
        self
    }
    /// Help below the field, which says how to write several.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = text.into();
        self
    }
    /// What the button of each one does, for screen readers, and why one wasn't added:
    /// because it is repeated, with `{tag}`, or because there are too many, with `{max}`.
    pub fn texts(
        mut self,
        remove: impl Into<String>,
        repeated: impl Into<String>,
        full: impl Into<String>,
    ) -> Self {
        self.texts = [remove.into(), repeated.into(), full.into()];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// The ones that arrived in `Form<Vec<(String, String)>>` with that name, in order and
    /// without repeated ones: `Red` and `red` are the same. How many there are, and how long
    /// each one is, is up to you.
    pub fn read(form: &[(String, String)], name: &str) -> Vec<String> {
        let sent = form.iter().filter(|(other, _)| other == name);
        split_tags(sent.map(|(_, value)| value))
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let described = [Some(format!("hint-{id}")), error.clone()];
        let described: Vec<_> = described.into_iter().flatten().collect();
        let list = (!self.suggestions.is_empty()).then(|| format!("suggestions-{id}"));
        let [remove, repeated, full] = &self.texts;
        html! {
            div."field tags" data-max=[self.maximum] data-repeated=(repeated) data-full=(full) {
                label for={ "field-" (id) } { (self.label) }
                // zingy.js moves here what the text has.
                ul.chosen data-name=(self.name) data-remove=(remove) aria-live="polite" {}
                // It keeps its name, so that what is left in it is sent too.
                input.tag-text id={ "field-" (id) } type="text" name=(self.name) value=(self.values.join(", "))
                    autocomplete="off" enterkeyhint="enter" list=[&list]
                    aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=(described.join(" "));
                @if let Some(list) = &list {
                    datalist id=(list) { @for value in &self.suggestions { option value=(value) {} } }
                }
                p.hint id={ "hint-" (id) } { (self.hint) }
                p.hint role="status" {}
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

fn split_tags<T: AsRef<str>>(texts: impl IntoIterator<Item = T>) -> Vec<String> {
    let mut tags = Vec::new();
    // Comparing each one with all the others would take long with many thousands.
    let mut seen = HashSet::new();
    for text in texts {
        for tag in text.as_ref().split([',', '\n', '\r']).map(str::trim) {
            if !tag.is_empty() && seen.insert(tag.to_lowercase()) {
                tags.push(tag.to_owned());
            }
        }
    }
    tags
}

/// A signature, drawn with the mouse, a finger or a pen. Whoever can't draw it types their
/// name, which is sent in another field: accept either of them.
///
/// The drawing is sent as the address of a PNG image, or nothing if there isn't one. Read it
/// with [`SignatureField::png`]. Without JavaScript, only the name can be sent.
#[derive(Clone, Debug)]
pub struct SignatureField {
    names: [String; 2],
    id: Option<String>,
    label: String,
    drawn: String,
    typed: String,
    max_size: usize,
    texts: [String; 4],
    error: Option<String>,
}

impl SignatureField {
    /// In bytes, unless [`SignatureField::max_size`] changes it. A usual one has some 20,000.
    pub const MAX_SIZE: usize = 200 * 1024;

    /// `drawn` and `typed` are the names of the fields.
    pub fn new(
        drawn: impl Into<String>,
        typed: impl Into<String>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            names: [drawn.into(), typed.into()],
            id: None,
            label: label.into(),
            drawn: String::new(),
            typed: String::new(),
            max_size: Self::MAX_SIZE,
            texts: [
                say(
                    "Draw it with the mouse, a finger or a pen.",
                    "Firma con el mouse, un dedo o un lápiz.",
                )
                .into(),
                say("Clear", "Borrar").into(),
                say("Or type your full name", "O escribe tu nombre completo").into(),
                say(
                    "This drawing is too large to be sent. Clear it and draw a simpler one.",
                    "Este dibujo es demasiado grande para enviarlo. Bórralo y haz uno más simple.",
                )
                .into(),
            ],
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    /// What the form sent, to show it again next to an error. A drawing that isn't valid is
    /// left out.
    pub fn values(mut self, drawn: impl Into<String>, typed: impl Into<String>) -> Self {
        self.drawn = drawn.into();
        self.typed = typed.into();
        self
    }
    /// A larger drawing isn't sent. Give the same number to [`SignatureField::png`], and
    /// remember that a text takes a third more than its image.
    pub fn max_size(mut self, bytes: usize) -> Self {
        self.max_size = bytes;
        self
    }
    /// How to draw it, the button to start again, what the field for the name is, and what to
    /// do when the drawing is too large.
    pub fn texts(
        mut self,
        draw: impl Into<String>,
        clear: impl Into<String>,
        type_name: impl Into<String>,
        too_large: impl Into<String>,
    ) -> Self {
        self.texts = [
            draw.into(),
            clear.into(),
            type_name.into(),
            too_large.into(),
        ];
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// The bytes of the PNG that the form sent. `None` if there isn't one, if it has more
    /// than `max_size` bytes or if it is something else. It only looks at how the file
    /// starts, so always serve it as `image/png`.
    pub fn png(text: &str, max_size: usize) -> Option<Vec<u8>> {
        let text = text.strip_prefix("data:image/png;base64,")?;
        let padding = text.bytes().rev().take_while(|b| *b == b'=').count();
        let is_whole = text.len().is_multiple_of(4) && padding <= 2;
        if !is_whole || text.len() / 4 * 3 - padding > max_size {
            return None;
        }
        let bytes = decode(&text[..text.len() - padding])?;
        bytes.starts_with(b"\x89PNG\r\n\x1a\n").then_some(bytes)
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.names[0]);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        let is_valid = Self::png(&self.drawn, self.max_size).is_some();
        let drawn = if is_valid { &self.drawn } else { "" };
        let [draw, clear, type_name, too_large] = &self.texts;
        html! {
            fieldset."field signature" data-max=(self.max_size) data-too-large=(too_large) aria-describedby=[&error] {
                legend { (self.label) }
                div.signature-pad {
                    input type="hidden" name=(self.names[0]) value=(drawn);
                    // Always of this size, whatever it takes on the screen: it stays sharp, and
                    // nothing is lost when the window changes.
                    canvas width="1200" height="480" role="img" aria-labelledby={ "draw-" (id) } {}
                    div.row {
                        p.hint id={ "draw-" (id) } { (draw) }
                        button."button neutral clear-signature" type="button" { (clear) }
                    }
                    p.error role="status" {}
                }
                label for={ "field-" (id) } { (type_name) }
                input id={ "field-" (id) } type="text" name=(self.names[1]) value=(self.typed) autocomplete="name"
                    aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=[&error];
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// From base64, without the `=` at the end.
fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    let (mut pending, mut bits) = (0u32, 0);
    for b in text.bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        pending = pending << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((pending >> bits) as u8);
            pending &= (1 << bits) - 1;
        }
    }
    // What is left over is always zero.
    (pending == 0).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHONE: &str = "+56 9 #### ####";
    const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    #[test]
    fn reads_only_what_was_typed() {
        for (pattern, text, typed) in [
            (PHONE, "+56 9 1234 5678", Some("12345678")),
            (PHONE, "56912345678", Some("12345678")),
            (PHONE, "9 1234-5678", Some("12345678")),
            (PHONE, "12345678", Some("12345678")),
            (PHONE, "+56 9 1234 567", None),
            (PHONE, "+56 9 1234 56789", None),
            (PHONE, "+57 9 1234 5678", None),
            (PHONE, "+56 9 1234 567x", None),
            (PHONE, "", None),
            ("@@-###", "ab-123", Some("ab123")),
            ("@@-###", "AB123", Some("AB123")),
            ("@@-###", "A1-123", None),
            ("@@-###", "ñb-123", None),
            ("@@-###", "AB-١٢٣", None),
            // What is fixed in the middle comes whole or not at all.
            ("SKU-##-X-#", "sku-12-x-3", Some("123")),
            ("SKU-##-X-#", "123", Some("123")),
            ("SKU-##-X-#", "SKU-123", None),
            ("(##) %", "(12) %", Some("12")),
            ("", "", None),
            ("abc", "abc", None),
        ] {
            let read = MaskedField::read(pattern, text);
            assert_eq!(read.as_deref(), typed, "{pattern} {text}");
        }
    }

    #[test]
    fn checks_a_chilean_rut() {
        for (text, valid) in [
            ("12.345.678-5", Some("123456785")),
            ("12345678-5", Some("123456785")),
            (" 0123456785 ", Some("123456785")),
            ("10.000.013-K", Some("10000013K")),
            ("10000013k", Some("10000013K")),
            ("10.000.004-0", Some("100000040")),
            ("1-9", Some("19")),
            ("12.345.678-4", None),
            ("12.345.678-K", None),
            ("1K.345.678-5", None),
            ("123.456.789-2", None),
            ("12.345.678/5", None),
            ("0-0", None),
            ("5", None),
            ("K", None),
            ("", None),
            ("ñ", None),
        ] {
            let read = MaskedField::valid_chilean_rut(text);
            assert_eq!(read.as_deref(), valid, "{text}");
        }
        assert!(MaskedField::valid_chilean_rut(&"9".repeat(100_000)).is_none());
    }

    #[test]
    fn shows_the_value_with_its_form() {
        let phone = MaskedField::new("phone", "Phone", PHONE);
        let rut = MaskedField::chilean_rut("rut", "RUT");
        for (field, value, shown) in [
            (&phone, "12345678", "+56 9 1234 5678"),
            (&phone, "+56 9 1234 5678", "+56 9 1234 5678"),
            (&phone, "\"12", "&quot;12"),
            (&phone, "", ""),
            (&rut, "123456785", "12.345.678-5"),
            (&rut, "1234567k", "1.234.567-K"),
            (&rut, "19", "1-9"),
            (&rut, "1234", "123-4"),
            (&rut, "1", "1"),
        ] {
            let html = field.clone().value(value).html().into_string();
            assert!(html.contains(&format!(" value=\"{shown}\"")), "{html}");
        }
    }

    #[test]
    fn says_what_form_it_has() {
        let html = MaskedField::new("p", "<P>", PHONE).html().into_string();
        for part in [
            "&lt;P&gt;",
            ">Such as +56 9 1234 5678<",
            "data-pattern=\"+56 9 #### ####\"",
            "inputmode=\"numeric\"",
            "aria-describedby=\"hint-p\"",
        ] {
            assert!(html.contains(part), "{part}");
        }
        let html = MaskedField::new("p", "P", "@@-##").error(Some("No"));
        let html = html.id("other").html().into_string();
        assert!(html.contains("Such as AB-12") && !html.contains("inputmode"));
        assert!(html.contains("aria-describedby=\"hint-other error-other\""));
        // A K has to be typed too.
        let html = MaskedField::chilean_rut("r", "R").html().into_string();
        assert!(!html.contains("inputmode") && !html.contains("data-pattern"));
    }

    #[test]
    fn reads_tags_in_both_ways() {
        let form = |values: &[(&str, &str)]| -> Vec<(String, String)> {
            let values = values.iter();
            values
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect()
        };
        let sent = form(&[("tag", "Red"), ("other", "x"), ("tag", "Blue"), ("tag", "")]);
        assert_eq!(TagsField::read(&sent, "tag"), ["Red", "Blue"]);
        let sent = form(&[("tag", " Red, blue ,,red\nDark green\r\nÑandú,ñandú")]);
        assert_eq!(
            TagsField::read(&sent, "tag"),
            ["Red", "blue", "Dark green", "Ñandú"]
        );
        assert!(TagsField::read(&[], "tag").is_empty());
        let many = (0..100_000).map(|i| i.to_string()).collect::<Vec<_>>();
        let sent = form(&[("tag", &many.join(","))]);
        assert_eq!(TagsField::read(&sent, "tag").len(), 100_000);
    }

    #[test]
    fn shows_tags_as_a_text() {
        let html = TagsField::new("tag", "Tags").html().into_string();
        assert!(html.contains("name=\"tag\" value=\"\""));
        assert!(!html.contains("datalist") && !html.contains("data-max"));
        let field = TagsField::new("tag", "Tags").values(["<a>", "b, c", "B"]);
        let field = field.maximum(3).suggestions(["\"d\""]).error(Some("No"));
        let html = field.html().into_string();
        for part in [
            "value=\"&lt;a&gt;, b, c\"",
            "data-max=\"3\"",
            "list=\"suggestions-tag\"",
            "<option value=\"&quot;d&quot;\">",
            "aria-describedby=\"hint-tag error-tag\"",
        ] {
            assert!(html.contains(part), "{part}");
        }
    }

    #[test]
    fn decodes_a_signature() {
        let png = SignatureField::png(PNG, 70).unwrap();
        assert_eq!((png.len(), &png[12..16]), (70, &b"IHDR"[..]));
        assert!(SignatureField::png(PNG, 69).is_none());
        for text in [
            "",
            "data:image/png;base64,",
            "data:image/png;base64,====",
            "data:image/svg+xml;base64,PHN2Zz4=",
            // Another file with the type of a PNG.
            "data:image/png;base64,PHN2Zz4=",
            "data:image/png;base64,iVBORw0KGg",
            "data:image/png;base64,ñóñó",
            &PNG["data:".len()..],
            &PNG.replace("gg==", "gh=="),
            &PNG.replace("AAAA", "AA A"),
            &PNG.replace("AAAA", "A=AA"),
        ] {
            assert!(SignatureField::png(text, 1000).is_none(), "{text}");
        }
    }

    #[test]
    fn decodes_base64() {
        for (text, bytes) in [
            ("", Some(&b""[..])),
            ("TQ", Some(b"M")),
            ("TWE", Some(b"Ma")),
            ("TWFu", Some(b"Man")),
            ("+/+/", Some(b"\xfb\xff\xbf")),
            ("TR", None),
            ("T-", None),
        ] {
            assert_eq!(decode(text).as_deref(), bytes, "{text}");
        }
    }

    #[test]
    fn shows_a_signature_again() {
        let field = SignatureField::new("signature", "signer", "<Sign>");
        let html = field.clone().values(PNG, "<Ana>").html().into_string();
        assert!(html.contains(&format!("name=\"signature\" value=\"{PNG}\"")));
        assert!(html.contains("name=\"signer\" value=\"&lt;Ana&gt;\""));
        assert!(html.contains("&lt;Sign&gt;"));
        // Neither what isn't one, nor one that is too large.
        for field in [
            field.clone().values("javascript:x", ""),
            field.values(PNG, "").max_size(10),
        ] {
            let html = field.error(Some("No")).html().into_string();
            assert!(html.contains("name=\"signature\" value=\"\""));
            assert!(html.contains("aria-invalid=\"true\" aria-describedby=\"error-signature\""));
        }
    }
}

use super::{Button, Tone};
use crate::{Hx, language::say};
use maud::{Html, html};

/// Label + control + error, with the ids that link them.
fn wrap(id: &str, label: &str, error: Option<&str>, control: Html) -> Html {
    html! {
        div.field {
            label id={ "label-" (id) } for={ "field-" (id) } { (label) }
            (control)
            @if let Some(error) = error {
                p.error id={ "error-" (id) } { (error) }
            }
        }
    }
}

fn error_id(id: &str, error: &Option<String>) -> Option<String> {
    error.as_ref().map(|_| format!("error-{id}"))
}

/// Single-line field.
#[derive(Clone, Debug)]
pub struct Field {
    pub(crate) name: String,
    id: Option<String>,
    label: String,
    pub(crate) kind: &'static str,
    value: String,
    pub(crate) required: bool,
    pub(crate) required_text: Option<String>,
    pub(crate) min_length: Option<usize>,
    pub(crate) max_length: Option<usize>,
    autocomplete: Option<&'static str>,
    hint: Option<String>,
    suggestions: Vec<String>,
    reveal: [String; 2],
    error: Option<String>,
}

impl Field {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            kind: "text",
            value: String::new(),
            required: false,
            required_text: None,
            min_length: None,
            max_length: None,
            autocomplete: None,
            hint: None,
            suggestions: Vec::new(),
            reveal: [say("Show", "Mostrar").into(), say("Hide", "Ocultar").into()],
            error: None,
        }
    }
    /// HTML type: `email`, `password`, `number`, `date`… Passwords have a button to see them.
    pub fn kind(mut self, kind: &'static str) -> Self {
        self.kind = kind;
        self
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal. Otherwise, clicking the label could go to the wrong one.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    /// The same, and [`Fields`](crate::Fields) says this when it is empty.
    pub fn required_text(mut self, text: impl Into<String>) -> Self {
        self.required = true;
        self.required_text = Some(text.into());
        self
    }
    /// What browsers and password managers fill in: `username`, `new-password`…
    pub fn autocomplete(mut self, purpose: &'static str) -> Self {
        self.autocomplete = Some(purpose);
        self
    }
    /// Help that is always visible, below the field.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.hint = Some(text.into());
        self
    }
    /// Offers these values while typing, but accepts any other.
    pub fn suggestions<T: Into<String>>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.suggestions = values.into_iter().map(Into::into).collect();
        self
    }
    /// The button of passwords, when it shows them and when it hides them.
    pub fn reveal_texts(mut self, show: impl Into<String>, hide: impl Into<String>) -> Self {
        self.reveal = [show.into(), hide.into()];
        self
    }
    /// If something is typed. The server must check it too, as [`Fields`](crate::Fields) does.
    pub fn min_length(mut self, characters: usize) -> Self {
        self.min_length = Some(characters);
        self
    }
    pub fn max_length(mut self, characters: usize) -> Self {
        self.max_length = Some(characters);
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        // A password is never sent back to the browser.
        let value = (self.kind != "password").then_some(&self.value);
        let list = (!self.suggestions.is_empty()).then(|| format!("suggestions-{id}"));
        let hint = self.hint.as_ref().map(|_| format!("hint-{id}"));
        let described: Vec<_> = hint
            .clone()
            .into_iter()
            .chain(error_id(id, &self.error))
            .collect();
        let described = (!described.is_empty()).then(|| described.join(" "));
        let input = html! {
            input id={ "field-" (id) } name=(self.name) type=(self.kind)
                value=[value] required[self.required]
                minlength=[self.min_length] maxlength=[self.max_length] autocomplete=[self.autocomplete]
                list=[&list] aria-invalid=[self.error.as_ref().map(|_| "true")]
                aria-describedby=[described];
        };
        let [show, hide] = &self.reveal;
        wrap(
            id,
            &self.label,
            self.error.as_deref(),
            html! {
                @if self.kind == "password" {
                    div.password {
                        (input)
                        button.button.neutral type="button" data-reveal=(hide)
                            aria-describedby={ "label-" (id) } { (show) }
                    }
                } @else { (input) }
                @if let Some(list) = &list {
                    datalist id=(list) { @for value in &self.suggestions { option value=(value) {} } }
                }
                @if let Some(text) = &self.hint { p.hint id=[&hint] { (text) } }
            },
        )
    }
}

/// Multi-line field.
#[derive(Clone, Debug)]
pub struct TextArea {
    pub(crate) name: String,
    id: Option<String>,
    label: String,
    value: String,
    pub(crate) required: bool,
    pub(crate) required_text: Option<String>,
    pub(crate) min_length: Option<usize>,
    pub(crate) max_length: Option<usize>,
    error: Option<String>,
}

impl TextArea {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            value: String::new(),
            required: false,
            required_text: None,
            min_length: None,
            max_length: None,
            error: None,
        }
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal. Otherwise, clicking the label could go to the wrong one.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    /// The same, and [`Fields`](crate::Fields) says this when it is empty.
    pub fn required_text(mut self, text: impl Into<String>) -> Self {
        self.required = true;
        self.required_text = Some(text.into());
        self
    }
    /// If something is typed. The server must check it too, as [`Fields`](crate::Fields) does.
    pub fn min_length(mut self, characters: usize) -> Self {
        self.min_length = Some(characters);
        self
    }
    /// Doesn't let anyone write more, and says how much has been used. Browsers count some
    /// characters, such as emoji, as two. The server must check it too.
    pub fn max_length(mut self, characters: usize) -> Self {
        self.max_length = Some(characters);
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let counter = self.max_length.map(|_| format!("counter-{id}"));
        let described = counter.iter().cloned().chain(error_id(id, &self.error));
        let described: Vec<_> = described.collect();
        // The same as browsers, which count each line break once.
        let used = self.value.replace("\r\n", "\n").encode_utf16().count();
        wrap(
            id,
            &self.label,
            self.error.as_deref(),
            html! {
                textarea id={ "field-" (id) } name=(self.name) rows="4" required[self.required]
                    minlength=[self.min_length] maxlength=[self.max_length]
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[(!described.is_empty()).then(|| described.join(" "))]
                // Browsers drop the first line break: this one protects the value's own.
                { "\n" (self.value) }
                @if let Some(max) = self.max_length {
                    p."hint counter" id=[&counter] { (used) " / " (max) }
                }
            },
        )
    }
}

/// Field to choose a file. Its form needs [`HxForm::with_files`].
#[derive(Clone, Debug)]
pub struct FileField {
    name: String,
    label: String,
    max_size: Option<(usize, String)>,
    drop_text: Option<String>,
    error: Option<String>,
}

impl FileField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            max_size: None,
            drop_text: None,
            error: None,
        }
    }
    /// Makes it larger, to drop a file on it, and says so with `text`.
    pub fn drop_area(mut self, text: impl Into<String>) -> Self {
        self.drop_text = Some(text.into());
        self
    }
    /// Warns with `text` when choosing a file with more bytes, before sending it.
    /// The server must check it too.
    pub fn max_size(mut self, bytes: usize, text: impl Into<String>) -> Self {
        self.max_size = Some((bytes, text.into()));
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let max_size = self.max_size.as_ref();
        let hint = self
            .drop_text
            .as_ref()
            .map(|_| format!("hint-{}", self.name));
        let described: Vec<_> = hint
            .iter()
            .cloned()
            .chain(error_id(&self.name, &self.error))
            .collect();
        let described = (!described.is_empty()).then(|| described.join(" "));
        wrap(
            &self.name,
            &self.label,
            self.error.as_deref(),
            html! {
                input.drop[self.drop_text.is_some()] type="file" id={ "field-" (self.name) } name=(self.name)
                    data-max-size=[max_size.map(|(bytes, _)| bytes)]
                    data-too-large=[max_size.map(|(_, text)| text)]
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[described];
                @if let Some(text) = &self.drop_text { p.hint id=[&hint] { (text) } }
            },
        )
    }
}

/// Drop-down list.
#[derive(Clone, Debug)]
pub struct Select {
    pub(crate) name: String,
    id: Option<String>,
    label: String,
    pub(crate) options: Vec<(String, String)>,
    value: String,
    error: Option<String>,
}

impl Select {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            options: Vec::new(),
            value: String::new(),
            error: None,
        }
    }
    pub fn option(mut self, value: impl Into<String>, text: impl Into<String>) -> Self {
        self.options.push((value.into(), text.into()));
        self
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal. Otherwise, clicking the label could go to the wrong one.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        wrap(
            id,
            &self.label,
            self.error.as_deref(),
            html! {
                select id={ "field-" (id) } name=(self.name)
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[error_id(id, &self.error)]
                {
                    @for (value, text) in &self.options {
                        option value=(value) selected[*value == self.value] { (text) }
                    }
                }
            },
        )
    }
}

/// Checkbox. When unchecked, the browser doesn't send the field.
#[derive(Clone, Debug)]
pub struct Checkbox {
    pub(crate) name: String,
    label: String,
    checked: bool,
    switch: bool,
    error: Option<String>,
}

impl Checkbox {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            checked: false,
            switch: false,
            error: None,
        }
    }
    /// Looks like a switch, for something that is on or off.
    pub fn switch(mut self) -> Self {
        self.switch = true;
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let checkbox = html! {
            label.checkbox {
                input type="checkbox" role=[self.switch.then_some("switch")] name=(self.name) value="true" checked[self.checked]
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[error_id(&self.name, &self.error)];
                (self.label)
            }
        };
        html! {
            @if let Some(error) = &self.error {
                div.field { (checkbox) p.error id={ "error-" (self.name) } { (error) } }
            } @else { (checkbox) }
        }
    }
}

/// A few options, all of them visible. With many, use [`Select`].
#[derive(Clone, Debug)]
pub struct RadioGroup {
    pub(crate) name: String,
    label: String,
    pub(crate) options: Vec<(String, String)>,
    value: String,
    buttons: bool,
    error: Option<String>,
}

impl RadioGroup {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            options: Vec::new(),
            value: String::new(),
            buttons: false,
            error: None,
        }
    }
    pub fn option(mut self, value: impl Into<String>, text: impl Into<String>) -> Self {
        self.options.push((value.into(), text.into()));
        self
    }
    /// Shows them as buttons side by side, for a few options with short texts.
    pub fn as_buttons(mut self) -> Self {
        self.buttons = true;
        self
    }
    /// The one chosen. If it isn't among the options, none is.
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            fieldset.field role="radiogroup"
                aria-invalid=[self.error.as_ref().map(|_| "true")]
                aria-describedby=[error_id(&self.name, &self.error)]
            {
                legend { (self.label) }
                div.joined[self.buttons] {
                    @for (value, text) in &self.options {
                        label.checkbox {
                            input type="radio" name=(self.name) value=(value) checked[*value == self.value];
                            (text)
                        }
                    }
                }
                @if let Some(error) = &self.error {
                    p.error id={ "error-" (self.name) } { (error) }
                }
            }
        }
    }
}

/// Several options that can be chosen at once. The request brings the name once for each one
/// chosen: read them with `Form<Vec<(String, String)>>`.
#[derive(Clone, Debug)]
pub struct CheckboxGroup {
    pub(crate) name: String,
    label: String,
    pub(crate) options: Vec<(String, String, bool)>,
    error: Option<String>,
}

impl CheckboxGroup {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            options: Vec::new(),
            error: None,
        }
    }
    pub fn option(
        mut self,
        value: impl Into<String>,
        text: impl Into<String>,
        checked: bool,
    ) -> Self {
        self.options.push((value.into(), text.into(), checked));
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            fieldset.field aria-describedby=[error_id(&self.name, &self.error)] {
                legend { (self.label) }
                @for (value, text, checked) in &self.options {
                    label.checkbox {
                        input type="checkbox" name=(self.name) value=(value) checked[*checked]
                            aria-invalid=[self.error.as_ref().map(|_| "true")];
                        (text)
                    }
                }
                @if let Some(error) = &self.error {
                    p.error id={ "error-" (self.name) } { (error) }
                }
            }
        }
    }
}

/// Form sent by htmx, with its save and cancel buttons.
///
/// It isn't called `Form` so that it doesn't clash with `axum::Form`.
#[derive(Clone, Debug)]
pub struct HxForm {
    hx: Hx,
    fields: Html,
    save: String,
    cancel: Option<String>,
    encoding: Option<&'static str>,
    sending: String,
}

impl HxForm {
    pub fn new(hx: Hx, fields: Html) -> Self {
        Self {
            hx,
            fields,
            save: say("Save", "Guardar").into(),
            cancel: Some(say("Cancel", "Cancelar").into()),
            encoding: None,
            sending: say("Sending", "Enviando").into(),
        }
    }
    pub fn save_text(mut self, text: impl Into<String>) -> Self {
        self.save = text.into();
        self
    }
    pub fn cancel_text(mut self, text: impl Into<String>) -> Self {
        self.cancel = Some(text.into());
        self
    }
    /// For forms with a [`FileField`]. Shows how much has been sent.
    pub fn with_files(mut self) -> Self {
        self.encoding = Some("multipart/form-data");
        self
    }
    /// Name of the progress bar of [`Self::with_files`] for screen readers.
    pub fn sending_text(mut self, text: impl Into<String>) -> Self {
        self.sending = text.into();
        self
    }
    /// For forms that are not in a modal.
    pub fn without_cancel(mut self) -> Self {
        self.cancel = None;
        self
    }

    pub(super) fn html(&self) -> Html {
        let hx = &self.hx;
        html! {
            // `novalidate`: the server decides and displays the errors.
            form method="post" novalidate enctype=[self.encoding] hx-encoding=[self.encoding]
                hx-get=[&hx.get] hx-post=[&hx.post] hx-put=[&hx.put] hx-delete=[&hx.delete]
                hx-target=[&hx.target] hx-swap=[&hx.swap]
                hx-include=[&hx.include] hx-confirm=[&hx.confirm] hx-push-url=[hx.push_url]
                hx-disabled-elt="find button[type=submit]"
            {
                (self.fields)
                // Shown by zingy.js while it sends.
                @if self.encoding.is_some() { progress.upload max="1" aria-label=(self.sending) hidden {} }
                div.actions {
                    @if let Some(cancel) = &self.cancel { (Button::new(cancel).close_modal()) }
                    (Button::new(&self.save).tone(Tone::Primary).submit())
                }
            }
        }
    }
}

/// Search that updates as you type. Sends the text as `q`.
#[derive(Clone, Debug)]
pub struct SearchBox {
    url: String,
    target: String,
    value: String,
    label: String,
    include: Option<String>,
}

impl SearchBox {
    pub fn new(url: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            target: target.into(),
            value: String::new(),
            label: say("Search", "Buscar").into(),
            include: None,
        }
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    /// CSS selector of other fields to send too, such as the current order.
    pub fn include(mut self, selector: impl Into<String>) -> Self {
        self.include = Some(selector.into());
        self
    }
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            input.search type="search" name="q" value=(self.value)
                placeholder=(self.label) aria-label=(self.label) autocomplete="off"
                hx-get=(self.url) hx-include=[&self.include] hx-target=(self.target) hx-swap="outerHTML"
                hx-trigger="input changed delay:300ms" hx-sync="this:replace" hx-push-url="true";
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_like_browsers() {
        let area = TextArea::new("a", "A").value("é\r\n😀").max_length(9);
        let html = area.error(Some("No")).html().into_string();
        assert!(html.contains(">4 / 9</p>") && html.contains("maxlength=\"9\""));
        assert!(html.contains("aria-describedby=\"counter-a error-a\""));
        let plain = TextArea::new("a", "A").html().into_string();
        assert!(!plain.contains("counter") && !plain.contains("describedby"));
    }

    #[test]
    fn describes_a_field_with_its_hint_and_error() {
        let field = Field::new("city", "City").hint("Where you live.");
        let html = field.clone().html().into_string();
        assert!(html.contains("aria-describedby=\"hint-city\""));
        assert!(!html.contains("list="));
        let field = field.error(Some("Too long.")).suggestions(["\"Iquique\""]);
        let html = field.html().into_string();
        assert!(html.contains("aria-describedby=\"hint-city error-city\""));
        assert!(html.contains("list=\"suggestions-city\""));
        assert!(
            html.contains(
                "<datalist id=\"suggestions-city\"><option value=\"&quot;Iquique&quot;\">"
            )
        );
    }
}

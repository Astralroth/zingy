use super::{Button, Tone};
use crate::Hx;
use maud::{Html, html};

/// Label + control + error, with the ids that link them.
fn wrap(id: &str, label: &str, error: Option<&str>, control: Html) -> Html {
    html! {
        div.field {
            label for={ "field-" (id) } { (label) }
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
    name: String,
    id: Option<String>,
    label: String,
    kind: &'static str,
    value: String,
    required: bool,
    max_length: Option<usize>,
    autocomplete: Option<&'static str>,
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
            max_length: None,
            autocomplete: None,
            error: None,
        }
    }
    /// HTML type: `email`, `password`, `number`, `date`…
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
    /// What browsers and password managers fill in: `username`, `new-password`…
    pub fn autocomplete(mut self, purpose: &'static str) -> Self {
        self.autocomplete = Some(purpose);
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
        wrap(
            id,
            &self.label,
            self.error.as_deref(),
            html! {
                input id={ "field-" (id) } name=(self.name) type=(self.kind)
                    value=[value] required[self.required] maxlength=[self.max_length] autocomplete=[self.autocomplete]
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[error_id(id, &self.error)];
            },
        )
    }
}

/// Multi-line field.
#[derive(Clone, Debug)]
pub struct TextArea {
    name: String,
    id: Option<String>,
    label: String,
    value: String,
    error: Option<String>,
}

impl TextArea {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            id: None,
            label: label.into(),
            value: String::new(),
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
                textarea id={ "field-" (id) } name=(self.name) rows="4"
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[error_id(id, &self.error)]
                // Browsers drop the first line break: this one protects the value's own.
                { "\n" (self.value) }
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
    error: Option<String>,
}

impl FileField {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            max_size: None,
            error: None,
        }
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
        wrap(
            &self.name,
            &self.label,
            self.error.as_deref(),
            html! {
                input type="file" id={ "field-" (self.name) } name=(self.name)
                    data-max-size=[max_size.map(|(bytes, _)| bytes)]
                    data-too-large=[max_size.map(|(_, text)| text)]
                    aria-invalid=[self.error.as_ref().map(|_| "true")]
                    aria-describedby=[error_id(&self.name, &self.error)];
            },
        )
    }
}

/// Drop-down list.
#[derive(Clone, Debug)]
pub struct Select {
    name: String,
    id: Option<String>,
    label: String,
    options: Vec<(String, String)>,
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
    name: String,
    label: String,
    checked: bool,
}

impl Checkbox {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            checked: false,
        }
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            label.checkbox {
                input type="checkbox" name=(self.name) value="true" checked[self.checked];
                (self.label)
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
}

impl HxForm {
    pub fn new(hx: Hx, fields: Html) -> Self {
        Self {
            hx,
            fields,
            save: "Save".into(),
            cancel: Some("Cancel".into()),
            encoding: None,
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
    /// For forms with a [`FileField`].
    pub fn with_files(mut self) -> Self {
        self.encoding = Some("multipart/form-data");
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
                hx-confirm=[&hx.confirm] hx-push-url=[hx.push_url]
                hx-disabled-elt="find button[type=submit]"
            {
                (self.fields)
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
}

impl SearchBox {
    pub fn new(url: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            target: target.into(),
            value: String::new(),
            label: "Search".into(),
        }
    }
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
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
                hx-get=(self.url) hx-target=(self.target) hx-swap="outerHTML"
                hx-trigger="input changed delay:300ms" hx-sync="this:replace" hx-push-url="true";
        }
    }
}

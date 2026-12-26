use crate::language::say;
use maud::{Html, html};

/// Field to choose among many options, which the server searches while typing.
///
/// `url` receives the text as `q` and answers with [`Options`]. The form sends the value
/// of the option chosen, or nothing: always check it, like any other field.
#[derive(Clone, Debug)]
pub struct Autocomplete {
    name: String,
    label: String,
    url: String,
    value: String,
    text: String,
    id: Option<String>,
    several: Option<Vec<(String, String)>>,
    remove: String,
    error: Option<String>,
}

impl Autocomplete {
    pub fn new(name: impl Into<String>, label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            url: url.into(),
            value: String::new(),
            text: String::new(),
            id: None,
            several: None,
            remove: say("Remove", "Quitar").into(),
            error: None,
        }
    }
    /// The option already chosen, with its visible text.
    pub fn value(mut self, value: impl ToString, text: impl Into<String>) -> Self {
        self.value = value.to_string();
        self.text = text.into();
        self
    }
    /// To choose more than one. The form sends the name once for each. Receives the ones
    /// already chosen, with their visible text, and replaces [`Self::value`].
    pub fn several<V: ToString, T: Into<String>>(
        mut self,
        chosen: impl IntoIterator<Item = (V, T)>,
    ) -> Self {
        let chosen = chosen.into_iter();
        self.several = Some(
            chosen
                .map(|(v, text)| (v.to_string(), text.into()))
                .collect(),
        );
        self
    }
    /// What the button of each one chosen with [`Self::several`] does, for screen readers.
    pub fn remove_text(mut self, text: impl Into<String>) -> Self {
        self.remove = text.into();
        self
    }
    /// Needed when another field on the page has the same name, such as one behind a
    /// modal.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = self.id.as_ref().unwrap_or(&self.name);
        let error = self.error.as_ref().map(|_| format!("error-{id}"));
        html! {
            div.field.autocomplete {
                label for={ "field-" (id) } { (self.label) }
                @if let Some(chosen) = &self.several {
                    ul.chosen data-name=(self.name) data-remove=(self.remove) aria-live="polite" {
                        @for (value, text) in chosen {
                            li {
                                span { (text) }
                                input type="hidden" name=(self.name) value=(value);
                                button type="button" aria-label={ (self.remove) " " (text) } { "×" }
                            }
                        }
                    }
                    // Without a name, it isn't sent.
                    input type="hidden" autocomplete="off";
                } @else {
                    // Or else, after reloading, Firefox and Safari fill it in without its text.
                    input type="hidden" name=(self.name) value=(self.value) autocomplete="off";
                }
                input id={ "field-" (id) } type="text" name="q" value=(if self.several.is_none() { &self.text } else { "" }) autocomplete="off"
                    role="combobox" aria-autocomplete="list" aria-expanded="false"
                    aria-controls={ "options-" (id) }
                    aria-invalid=[self.error.as_ref().map(|_| "true")] aria-describedby=[&error]
                    hx-get=(self.url) hx-target={ "#options-" (id) } hx-swap="innerHTML"
                    hx-trigger="input changed delay:250ms" hx-sync="this:replace";
                div.options id={ "options-" (id) } role="listbox" aria-label=(self.label) hidden {}
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

/// What the server answers to an [`Autocomplete`]. Send only the first ones.
#[derive(Clone, Debug)]
pub struct Options {
    options: Vec<(String, String)>,
    empty: String,
}

impl Default for Options {
    fn default() -> Self {
        Self::new()
    }
}

impl Options {
    pub fn new() -> Self {
        Self {
            options: Vec::new(),
            empty: say("No matches", "Sin resultados").into(),
        }
    }
    pub fn option(mut self, value: impl ToString, text: impl Into<String>) -> Self {
        self.options.push((value.to_string(), text.into()));
        self
    }
    /// Text displayed when there are no options.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            @for (value, text) in &self.options {
                div role="option" aria-selected="false" data-value=(value) { (text) }
            }
            @if self.options.is_empty() {
                div.muted role="option" aria-disabled="true" { (self.empty) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_each_one_chosen() {
        let field = Autocomplete::new("who", "Who", "/who").several([(1, "Ana"), (2, "<Luis>")]);
        let html = field.html().into_string();
        assert_eq!(html.matches("name=\"who\"").count(), 2 + 1);
        assert!(html.contains("aria-label=\"Remove &lt;Luis&gt;\""));
        // Without any, nothing is sent with that name.
        let none: [(i32, &str); 0] = [];
        let field = Autocomplete::new("who", "Who", "/who").several(none);
        assert!(!field.html().into_string().contains(" name=\"who\""));
    }

    #[test]
    fn escapes_what_the_server_finds() {
        let html = Options::new().option("\"1", "<b>Ana").html().into_string();
        assert!(html.contains("data-value=\"&quot;1\""));
        assert!(html.contains("&lt;b&gt;Ana") && !html.contains("No matches"));
        // Without a value, it can't be chosen.
        let html = Options::new().html().into_string();
        assert!(html.contains("No matches") && !html.contains("data-value"));
    }
}

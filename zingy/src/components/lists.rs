use super::Button;
use maud::{Html, html};

/// Lets several rows of a [`Table`] be chosen, to do something with all of them.
///
/// The buttons send the value of each one, all with the same name. Read them with
/// `Form<Vec<(String, String)>>`: other types only accept one.
#[derive(Clone, Debug)]
pub struct Selection {
    name: String,
    buttons: Vec<Button>,
    texts: [String; 2],
}

impl Selection {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            buttons: Vec::new(),
            texts: ["Select all".into(), "Selected:".into()],
        }
    }
    /// Appears when something is chosen. In what it asks before going on, `{count}` is
    /// replaced with how many there are.
    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button.including("closest .selectable"));
        self
    }
    /// Name of the box that chooses every row, and what goes before how many there are.
    pub fn texts(mut self, all: impl Into<String>, selected: impl Into<String>) -> Self {
        self.texts = [all.into(), selected.into()];
        self
    }

    /// Without `autocomplete="off"`, reloading the page could leave some chosen.
    fn all(&self) -> Html {
        html! { input type="checkbox" data-select-all aria-label=(self.texts[0]) autocomplete="off"; }
    }

    fn one(&self, value: &str, label: &str) -> Html {
        html! { input type="checkbox" name=(self.name) value=(value) aria-label=(label) autocomplete="off"; }
    }
}

/// Table with a header. Each row is a list of cells.
#[derive(Clone, Debug)]
pub struct Table {
    columns: Vec<String>,
    rows: Vec<Vec<Html>>,
    empty: String,
    /// Of each column: its key and the address that sorts by it, if it can.
    sort: Vec<Option<(String, String)>>,
    sorted: String,
    target: String,
    selection: Option<Selection>,
    /// Of each row, if it can be chosen: its value and its name.
    choices: Vec<Option<(String, String)>>,
}

impl Table {
    pub fn new<T: Into<String>>(columns: impl IntoIterator<Item = T>) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
            empty: "No data".into(),
            sort: Vec::new(),
            sorted: String::new(),
            target: String::new(),
            selection: None,
            choices: Vec::new(),
        }
    }
    pub fn row(mut self, cells: impl IntoIterator<Item = Html>) -> Self {
        self.rows.push(cells.into_iter().collect());
        self.choices.push(None);
        self
    }
    /// Adds a box to choose each [`Self::selectable_row`].
    pub fn selectable(mut self, selection: Selection) -> Self {
        self.selection = Some(selection);
        self
    }
    /// Row that can be chosen. `label` is what its box says to screen readers, such as
    /// "Select Ana".
    pub fn selectable_row(
        mut self,
        value: impl ToString,
        label: impl Into<String>,
        cells: impl IntoIterator<Item = Html>,
    ) -> Self {
        self = self.row(cells);
        self.choices.pop();
        self.choices.push(Some((value.to_string(), label.into())));
        self
    }
    /// Turns the headers into links that sort. `keys` has one per column, empty if it
    /// can't be sorted, and `current` is the one in use, with a `-` in front if it is
    /// in reverse. `url` receives the next one and returns its address: the key, then in
    /// reverse and then empty, for the usual order. It only draws the headers: whoever
    /// provides the rows sorts them, and must check the key.
    pub fn sortable(
        mut self,
        keys: impl IntoIterator<Item = &'static str>,
        current: &str,
        target: impl Into<String>,
        url: impl Fn(&str) -> String,
    ) -> Self {
        let link = |key: &str| {
            let next = match current.strip_prefix('-') {
                None if key == current => format!("-{key}"),
                Some(reversed) if key == reversed => String::new(),
                _ => key.into(),
            };
            (key.to_owned(), url(&next))
        };
        let keys = keys.into_iter();
        self.sort = keys
            .map(|key| (!key.is_empty()).then(|| link(key)))
            .collect();
        self.sorted = current.into();
        self.target = target.into();
        self
    }
    /// Text displayed when there are no rows.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    fn header(&self, i: usize, text: &str) -> Html {
        let Some(Some((key, url))) = self.sort.get(i) else {
            return html! { th scope="col" { (text) } };
        };
        // Another table on the page can have the same keys.
        let list: String = self
            .target
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        let sorted = match self.sorted.strip_prefix('-') {
            Some(current) if current == key => Some("descending"),
            None if self.sorted == *key => Some("ascending"),
            _ => None,
        };
        html! {
            th scope="col" aria-sort=[sorted] {
                // With an id, htmx gives it back the focus.
                a id={ (list) "-sort-" (key) } href=(url) hx-get=(url) hx-target=(self.target)
                    hx-swap="outerHTML" hx-push-url="true" { (text) }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        let Some(selection) = &self.selection else {
            return self.table();
        };
        html! {
            div.selectable {
                (self.table())
                // Below, so that choosing one doesn't move the others.
                div."row selection" hidden {
                    span role="status" { (selection.texts[1]) " " strong {} }
                    @for button in &selection.buttons { (button) }
                }
            }
        }
    }

    fn table(&self) -> Html {
        let selection = self.selection.as_ref();
        html! {
            div.table {
                table {
                    thead { tr {
                        @if let Some(selection) = selection {
                            td.choice { @if !self.rows.is_empty() { (selection.all()) } }
                        }
                        @for (i, c) in self.columns.iter().enumerate() {
                            // An empty header would only confuse screen readers.
                            @if c.is_empty() { td {} } @else { (self.header(i, c)) }
                        }
                    } }
                    tbody {
                        @for (row, choice) in self.rows.iter().zip(&self.choices) {
                            tr {
                                @if let Some(selection) = selection {
                                    td.choice { @if let Some((value, label)) = choice { (selection.one(value, label)) } }
                                }
                                @for cell in row { td { (cell) } }
                            }
                        }
                        @if self.rows.is_empty() {
                            tr { td.empty colspan=(self.columns.len() + usize::from(selection.is_some())) { (self.empty) } }
                        }
                    }
                }
            }
        }
    }
}

/// Previous/next links. Displays nothing when there is a single page.
#[derive(Clone, Debug)]
pub struct Pagination {
    current: usize,
    total: usize,
    previous: Option<String>,
    next: Option<String>,
    target: String,
    texts: [String; 2],
    label: String,
}

impl Pagination {
    /// `url` receives a page number, starting at 1, and returns its address.
    pub fn new(
        current: usize,
        total: usize,
        target: impl Into<String>,
        url: impl Fn(usize) -> String,
    ) -> Self {
        Self {
            current,
            total,
            previous: (current > 1).then(|| url(current - 1)),
            next: (current < total).then(|| url(current + 1)),
            target: target.into(),
            texts: ["Previous".into(), "Next".into()],
            label: "Pages".into(),
        }
    }
    pub fn texts(mut self, previous: impl Into<String>, next: impl Into<String>) -> Self {
        self.texts = [previous.into(), next.into()];
        self
    }

    /// Name of this navigation for screen readers.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = text.into();
        self
    }

    fn link(&self, text: &str, url: &Option<String>) -> Html {
        html! {
            @if let Some(url) = url {
                a.button.neutral href=(url) hx-get=(url) hx-target=(self.target)
                    hx-swap="outerHTML" hx-push-url="true" { (text) }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            @if self.total > 1 {
                nav.pagination aria-label=(self.label) {
                    (self.link(&self.texts[0], &self.previous))
                    span { (self.current) " / " (self.total) }
                    (self.link(&self.texts[1], &self.next))
                }
            }
        }
    }
}

/// What a list is being filtered by. Each one is a button that stops filtering by it, by
/// emptying its field in the form with the filters, which then updates the list.
#[derive(Clone, Debug)]
pub struct ActiveFilters {
    form: String,
    filters: Vec<(String, String)>,
    texts: [String; 2],
}

impl ActiveFilters {
    /// `form` is the CSS selector of the one with the filters, which updates the list as it
    /// changes.
    pub fn new(form: impl Into<String>) -> Self {
        Self {
            form: form.into(),
            filters: Vec::new(),
            texts: ["Remove the filter".into(), "Clear all".into()],
        }
    }
    /// Adds one, unless its text is empty. `field` is the name of the one it empties.
    pub fn filter(mut self, field: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        if !text.is_empty() {
            self.filters.push((field.into(), text));
        }
        self
    }
    /// What each one does, for screen readers, and the button that removes them all.
    pub fn texts(mut self, remove: impl Into<String>, clear: impl Into<String>) -> Self {
        self.texts = [remove.into(), clear.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let [remove, clear] = &self.texts;
        let all: Vec<_> = self
            .filters
            .iter()
            .map(|(field, _)| field.as_str())
            .collect();
        html! {
            @if !self.filters.is_empty() {
                div."row active-filters" data-form=(self.form) {
                    @for (field, text) in &self.filters {
                        button type="button" data-clear=(field) aria-label={ (remove) ": " (text) } {
                            span { (text) } span aria-hidden="true" { "×" }
                        }
                    }
                    @if all.len() > 1 { button.all type="button" data-clear=(all.join(" ")) { (clear) } }
                }
            }
        }
    }
}

/// Button at the end of a list that brings what follows. The response to `url` replaces
/// it: the next items and, if there are still more, another one.
#[derive(Clone, Debug)]
pub struct LoadMore {
    url: String,
    text: String,
    trigger: &'static str,
}

impl LoadMore {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            text: "Show more".into(),
            trigger: "click",
        }
    }
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }
    /// Also without a click, when someone gets to the end. What goes after the list becomes
    /// hard to reach.
    pub fn when_visible(mut self) -> Self {
        self.trigger = "click, revealed";
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.load-more {
                button.button.neutral type="button" hx-get=(self.url) hx-trigger=(self.trigger)
                    hx-target="closest .load-more" hx-swap="outerHTML" hx-sync="this:drop" { (self.text) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_only_active_filters() {
        let none = ActiveFilters::new("#f").filter("q", "");
        assert_eq!(none.clone().html().into_string(), "");
        let one = none.filter("q", "\"<lamp>\"");
        let html = one.clone().html().into_string();
        assert!(html.contains("Remove the filter: &quot;&lt;lamp&gt;"));
        assert!(!html.contains("Clear all"));
        let html = one.filter("area", "IT").html().into_string();
        assert!(html.contains("data-clear=\"q area\">Clear all"));
    }

    #[test]
    fn chooses_rows() {
        let selection = Selection::new("ids").button(Button::new("Delete"));
        let table = Table::new(["Name"]).selectable(selection);
        let empty = table.clone().html().into_string();
        assert!(empty.contains("colspan=\"2\"") && !empty.contains("data-select-all"));
        let table = table.selectable_row(7, "Select \"Ana\"", [html! { "Ana" }]);
        let html = table.row([html! { "Total" }]).html().into_string();
        assert!(html.contains("name=\"ids\" value=\"7\" aria-label=\"Select &quot;Ana&quot;\""));
        assert_eq!(html.matches("name=\"ids\"").count(), 1);
        assert!(html.contains("hx-include=\"closest .selectable\""));
        let plain = Table::new(["Name"]).row([html! { "Ana" }]).html();
        assert!(!plain.into_string().contains("select"));
    }

    #[test]
    fn sorts_in_both_directions() {
        let html = |current| {
            let table = Table::new(["Name", "Email", "Notes"]);
            let table = table.sortable(["name", "email", ""], current, "#list", |s| {
                format!("/x?s={s}")
            });
            table.html().into_string()
        };
        let up = html("name");
        assert!(
            up.contains("aria-sort=\"ascending\"><a id=\"list-sort-name\" href=\"/x?s=-name\"")
        );
        assert!(up.contains("<th scope=\"col\"><a id=\"list-sort-email\" href=\"/x?s=email\""));
        assert!(up.contains("<th scope=\"col\">Notes</th>"));
        let down = html("-name");
        assert!(down.contains("aria-sort=\"descending\"><a id=\"list-sort-name\" href=\"/x?s=\""));
    }
}

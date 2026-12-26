use crate::language::say;
use maud::{Html, html};
use std::collections::HashMap;

/// Table whose cells are fields, to change many rows at once and save them together, such as
/// prices. It goes in an [`HxForm`](super::HxForm), whose button says how many cells have
/// changed, and the response must bring the whole form again.
///
/// Each cell is sent with the name of its column and the `id` of its row, such as `price[12]`,
/// and the version of the row as `version[12]`. Read them with [`Self::read`]. Only the rows
/// with some change are sent, so that saving doesn't undo what others did in the rest.
#[derive(Clone, Debug)]
pub struct EditableTable {
    id: String,
    label: String,
    name_title: String,
    columns: Vec<EditableColumn>,
    rows: Vec<EditableRow>,
    empty: String,
    texts: [String; 2],
}

#[derive(Clone, Debug)]
struct EditableColumn {
    name: String,
    title: String,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Text,
    Number,
    Select(Vec<(String, String)>),
    ReadOnly,
}

impl EditableTable {
    /// `id` must be unique on the page, `label` is its name for screen readers, and
    /// `name_title` goes above the names of the rows, which are the first column.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        name_title: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            name_title: name_title.into(),
            columns: Vec::new(),
            rows: Vec::new(),
            empty: say("No data", "Sin datos").into(),
            texts: [
                say("Changed, not saved", "Con cambios sin guardar").into(),
                say("{button} ({count} changed)", "{button} (cambios: {count})").into(),
            ],
        }
    }
    /// Adds a column. No `name` can have a `[`, nor be `version`.
    pub fn text(self, name: impl Into<String>, title: impl Into<String>) -> Self {
        self.column(name.into(), title.into(), Kind::Text)
    }
    /// It is a text that opens the keyboard for numbers, because the arrows go to other rows
    /// instead of changing it. The server receives it as it was typed, and must check it.
    pub fn number(self, name: impl Into<String>, title: impl Into<String>) -> Self {
        self.column(name.into(), title.into(), Kind::Number)
    }
    /// `options` has the value and the text of each one. If a row has another value, it is
    /// offered too, because choosing one for it would change it without anyone noticing.
    pub fn select<V: Into<String>, T: Into<String>>(
        self,
        name: impl Into<String>,
        title: impl Into<String>,
        options: impl IntoIterator<Item = (V, T)>,
    ) -> Self {
        let options = options.into_iter().map(|(v, t)| (v.into(), t.into()));
        let kind = Kind::Select(options.collect());
        self.column(name.into(), title.into(), kind)
    }
    /// Only to be seen: it isn't sent.
    pub fn read_only(self, name: impl Into<String>, title: impl Into<String>) -> Self {
        self.column(name.into(), title.into(), Kind::ReadOnly)
    }
    fn column(mut self, name: String, title: String, kind: Kind) -> Self {
        self.columns.push(EditableColumn { name, title, kind });
        self
    }
    pub fn row(mut self, row: EditableRow) -> Self {
        self.rows.push(row);
        self
    }
    /// Text displayed when there are no rows.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }
    /// What screen readers say of a changed cell, and the button of the form when there are
    /// some: `{button}` is its text, and `{count}` how many.
    pub fn texts(mut self, changed: impl Into<String>, save: impl Into<String>) -> Self {
        self.texts = [changed.into(), save.into()];
        self
    }

    /// The rows in what the form sent, which arrives as `Form<Vec<(String, String)>>`. It
    /// skips the other fields. The `id` of each one must be checked, as anything that arrives.
    pub fn read(fields: &[(String, String)]) -> Vec<EditedRow> {
        let mut rows: Vec<EditedRow> = Vec::new();
        let mut positions = HashMap::new();
        for (name, value) in fields {
            let Some((column, id)) = name
                .strip_suffix(']')
                .and_then(|name| name.split_once('['))
                .filter(|(column, _)| !column.is_empty())
            else {
                continue;
            };
            let position = *positions.entry(id).or_insert_with(|| {
                rows.push(EditedRow {
                    id: id.into(),
                    version: None,
                    values: Vec::new(),
                });
                rows.len() - 1
            });
            if column == "version" {
                rows[position].version = Some(value.clone());
            } else {
                rows[position].values.push((column.into(), value.clone()));
            }
        }
        rows
    }

    fn cell(&self, number: usize, row: &EditableRow, column: &EditableColumn) -> Html {
        let saved = find(&row.values, &column.name).unwrap_or_default();
        let typed = row.typed.as_ref();
        let value = typed.and_then(|typed| find(&typed.values, &column.name));
        let value = value.unwrap_or(saved);
        let error = find(&row.errors, &column.name);
        // By number: the id of a row could have spaces, which separate ids there.
        let error_id = error.map(|_| format!("error-{}-{number}-{}", self.id, column.name));
        let id = format!("{}-{}-{}", self.id, column.name, row.id);
        let name = format!("{}[{}]", column.name, row.id);
        let label = format!("{}: {}", column.title, row.name);
        let invalid = error.map(|_| "true");
        // zingy.js marks what differs from it.
        let saved = (value != saved).then_some(saved);
        html! {
            td class=[matches!(column.kind, Kind::Number).then_some("numeric")] {
                @match &column.kind {
                    Kind::ReadOnly => (value),
                    Kind::Select(options) => {
                        @let others = [Some(value), saved.filter(|saved| *saved != value)];
                        select id=(id) name=(name) aria-label=(label) autocomplete="off" data-saved=[saved]
                            aria-invalid=[invalid] aria-describedby=[&error_id]
                        {
                            @for other in others.into_iter().flatten() {
                                @if !options.iter().any(|(option, _)| option == other) {
                                    option value=(other) selected[other == value] { (other) }
                                }
                            }
                            @for (option, text) in options {
                                option value=(option) selected[option == value] { (text) }
                            }
                        }
                    }
                    Kind::Text | Kind::Number => {
                        input id=(id) name=(name) type="text" value=(value) aria-label=(label) autocomplete="off"
                            inputmode=[matches!(column.kind, Kind::Number).then_some("decimal")]
                            data-saved=[saved] aria-invalid=[invalid] aria-describedby=[&error_id];
                    }
                }
                @if let Some(text) = error { p.error id=[&error_id] { (text) } }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        let [changed, save] = &self.texts;
        html! {
            div.editable data-save=(save) {
                span id={ (self.id) "-changed" } hidden { (changed) }
                div."table sticky-first" {
                    table aria-label=(self.label) {
                        thead { tr {
                            th scope="col" { (self.name_title) }
                            @for column in &self.columns {
                                th scope="col" class=[matches!(column.kind, Kind::Number).then_some("numeric")] { (column.title) }
                            }
                        } }
                        tbody {
                            @if self.rows.is_empty() {
                                tr { td.empty colspan=(self.columns.len() + 1) { (self.empty) } }
                            }
                            @for (number, row) in self.rows.iter().enumerate() {
                                tr {
                                    th scope="row" {
                                        (row.name)
                                        @if let Some(version) = &row.version {
                                            input type="hidden" name={ "version[" (row.id) "]" } value=(version);
                                        }
                                    }
                                    @for column in &self.columns { (self.cell(number, row, column)) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn find<'a>(values: &'a [(String, String)], column: &str) -> Option<&'a str> {
    let found = values.iter().find(|(name, _)| name == column);
    found.map(|(_, value)| value.as_str())
}

/// Row of an [`EditableTable`].
#[derive(Clone, Debug)]
pub struct EditableRow {
    id: String,
    name: String,
    version: Option<String>,
    values: Vec<(String, String)>,
    typed: Option<EditedRow>,
    errors: Vec<(String, String)>,
}

impl EditableRow {
    /// `id` must be unique in the form. `name` says which one it is, and can't be changed.
    pub fn new(id: impl ToString, name: impl Into<String>) -> Self {
        Self {
            id: id.to_string(),
            name: name.into(),
            version: None,
            values: Vec::new(),
            typed: None,
            errors: Vec::new(),
        }
    }
    /// Sent with the row, to notice if someone else saves it meanwhile.
    pub fn version(mut self, version: impl ToString) -> Self {
        self.version = Some(version.to_string());
        self
    }
    /// What is saved in a column.
    pub fn value(mut self, column: impl Into<String>, value: impl ToString) -> Self {
        self.values.push((column.into(), value.to_string()));
        self
    }
    /// What someone sent and couldn't be saved, to go on from there. It doesn't change the
    /// version of the row.
    pub fn typed(mut self, row: &EditedRow) -> Self {
        self.typed = Some(row.clone());
        self
    }
    pub fn error(mut self, column: impl Into<String>, error: Option<impl Into<String>>) -> Self {
        if let Some(error) = error {
            self.errors.push((column.into(), error.into()));
        }
        self
    }
}

/// Row that someone changed. See [`EditableTable::read`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditedRow {
    pub id: String,
    /// The one it had when the page was opened, if it had any.
    pub version: Option<String>,
    values: Vec<(String, String)>,
}

impl EditedRow {
    /// What was sent for a column, or an empty text if there was nothing.
    pub fn get(&self, column: &str) -> &str {
        find(&self.values, column).unwrap_or_default()
    }
}

/// Things side by side, such as plans or products: a column each, and a row for each feature.
/// On narrow screens it scrolls to the side, with the names of the features always in sight.
#[derive(Clone, Debug)]
pub struct Comparison {
    label: String,
    titles: Vec<String>,
    highlight: Option<(usize, String)>,
    groups: Vec<(Option<String>, Vec<ComparedRow>)>,
    actions: Vec<Html>,
    texts: [String; 2],
}

type ComparedRow = (String, Vec<ComparedValue>);

/// What one of the things in a [`Comparison`] has of a feature. A `bool` or a text become
/// one; for a row with both, use `ComparedValue::from`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ComparedValue {
    Has(bool),
    Text(String),
}

impl From<bool> for ComparedValue {
    fn from(has: bool) -> Self {
        Self::Has(has)
    }
}

impl From<&str> for ComparedValue {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<String> for ComparedValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl Comparison {
    /// `label` is its name for screen readers, and `titles` has one per column.
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        titles: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            label: label.into(),
            titles: titles.into_iter().map(Into::into).collect(),
            highlight: None,
            groups: vec![(None, Vec::new())],
            actions: Vec::new(),
            texts: [say("Yes", "Sí").into(), say("No", "No").into()],
        }
    }
    /// Makes a column stand out, counting from 0, and says why, such as "Recommended".
    pub fn highlight(mut self, column: usize, text: impl Into<String>) -> Self {
        self.highlight = Some((column, text.into()));
        self
    }
    /// Starts a group: the rows added from here on go under this title.
    pub fn group(mut self, title: impl Into<String>) -> Self {
        self.groups.push((Some(title.into()), Vec::new()));
        self
    }
    /// Adds a feature, with whether each column has it or a text, such as "10 GB".
    pub fn row<V: Into<ComparedValue>>(
        mut self,
        feature: impl Into<String>,
        values: impl IntoIterator<Item = V>,
    ) -> Self {
        let values = values.into_iter().map(Into::into).collect();
        if let Some((_, rows)) = self.groups.last_mut() {
            rows.push((feature.into(), values));
        }
        self
    }
    /// What goes at the end of each column, such as a button. If they all say the same, give
    /// each one a [`Button::label`](super::Button::label).
    pub fn actions(mut self, actions: impl IntoIterator<Item = Html>) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }
    /// What screen readers say instead of the icons.
    pub fn texts(mut self, yes: impl Into<String>, no: impl Into<String>) -> Self {
        self.texts = [yes.into(), no.into()];
        self
    }

    fn class(&self, column: usize) -> Option<&'static str> {
        let highlighted = self.highlight.as_ref().is_some_and(|h| h.0 == column);
        highlighted.then_some("highlighted")
    }

    fn value(&self, value: Option<&ComparedValue>) -> Html {
        let [yes, no] = &self.texts;
        html! {
            @match value {
                Some(ComparedValue::Has(true)) => {
                    span.yes aria-hidden="true" { "✓" } span.unseen { (yes) }
                }
                Some(ComparedValue::Has(false)) => {
                    span.muted aria-hidden="true" { "✕" } span.unseen { (no) }
                }
                Some(ComparedValue::Text(text)) => (text),
                None => {}
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        let columns = self.titles.len();
        html! {
            div."table sticky-first comparison" {
                table aria-label=(self.label) {
                    thead { tr {
                        td {}
                        @for (i, title) in self.titles.iter().enumerate() {
                            th scope="col" class=[self.class(i)] {
                                (title)
                                @if let Some((_, text)) = self.highlight.as_ref().filter(|h| h.0 == i) {
                                    " " span."badge primary" { (text) }
                                }
                            }
                        }
                    } }
                    @for (title, rows) in self.groups.iter().filter(|group| !group.1.is_empty()) {
                        tbody {
                            @if let Some(title) = title {
                                tr { th scope="rowgroup" colspan=(columns + 1) { span { (title) } } }
                            }
                            @for (feature, values) in rows {
                                tr {
                                    th scope="row" { (feature) }
                                    @for i in 0..columns { td class=[self.class(i)] { (self.value(values.get(i))) } }
                                }
                            }
                        }
                    }
                    @if !self.actions.is_empty() {
                        tfoot { tr {
                            td {}
                            @for i in 0..columns {
                                td class=[self.class(i)] { @if let Some(action) = self.actions.get(i) { (action) } }
                            }
                        } }
                    }
                }
            }
        }
    }
}

/// Filters at the side of a list, with how many there are of each. On narrow screens they go
/// above it, closed.
///
/// They go inside what the form of the list replaces, so that the numbers are up to date, but
/// they are sent with that form, as soon as one changes. For that, its `hx-trigger` must have
/// `submit`. [`ActiveFilters`](super::ActiveFilters) can remove them.
#[derive(Clone, Debug)]
pub struct Facets {
    form: String,
    target: String,
    label: String,
    facets: Vec<Facet>,
    texts: [String; 2],
    content: Option<Html>,
}

impl Facets {
    /// `form` is the `id` of the one with the filters, such as `#filters`, and `target`, the
    /// CSS selector of the list that the links replace.
    pub fn new(form: impl Into<String>, target: impl Into<String>) -> Self {
        Self {
            form: form.into(),
            target: target.into(),
            label: say("Filters", "Filtros").into(),
            facets: Vec::new(),
            texts: [
                say("Show more", "Ver más").into(),
                say("Show less", "Ver menos").into(),
            ],
            content: None,
        }
    }
    pub fn facet(mut self, facet: Facet) -> Self {
        self.facets.push(facet);
        self
    }
    /// Its name for screen readers, and what opens it on narrow screens.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = text.into();
        self
    }
    /// The button that shows the options that don't fit at first, and that hides them.
    pub fn texts(mut self, more: impl Into<String>, less: impl Into<String>) -> Self {
        self.texts = [more.into(), less.into()];
        self
    }
    /// The list, which goes next to them.
    pub fn content(mut self, content: Html) -> Self {
        self.content = Some(content);
        self
    }

    fn options(&self, form: &str, facet: &Facet, options: &[FacetOption]) -> Html {
        html! {
            ul {
                @for FacetOption { value, text, count, url } in options {
                    // With an id, htmx gives it back the focus.
                    @let id = format!("{form}-{}={value}", facet.name);
                    @let chosen = facet.chosen.contains(value);
                    li {
                        @if let Some(url) = url {
                            a id=(id) href=(url) hx-get=(url) hx-target=(self.target) hx-swap="outerHTML"
                                hx-push-url="true" aria-current=[chosen.then_some("true")]
                            { span { (text) } " " span.count { (count) } }
                        } @else {
                            label {
                                input id=(id) type="checkbox" name=(facet.name) value=(value) form=(form)
                                    checked[chosen] autocomplete="off";
                                span { (text) } " " span.count { (count) }
                            }
                        }
                    }
                }
            }
        }
    }

    fn group(&self, form: &str, facet: &Facet) -> Html {
        let (first, rest) = facet.options.split_at(facet.shown.min(facet.options.len()));
        let id = format!("{form}-more-{}", facet.name);
        let open = rest.iter().any(|o| facet.chosen.contains(&o.value));
        let links = facet.options.iter().any(|o| o.url.is_some());
        let [more, less] = &self.texts;
        html! {
            fieldset {
                legend { (facet.title) }
                // The form sends the link chosen too.
                @if links {
                    input type="hidden" name=(facet.name) form=(form) autocomplete="off"
                        value=(facet.chosen.first().map_or("", |value| value));
                }
                (self.options(form, facet, first))
                @if !rest.is_empty() {
                    details id=(id) open[open] {
                        summary id={ (id) "-button" } {
                            span.more { (more) } span.less { (less) }
                            span.unseen { ": " (facet.title) }
                        }
                        div { (self.options(form, facet, rest)) }
                    }
                }
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        let form = self.form.trim_start_matches('#');
        // On wide screens, zingy.css shows what is inside even though it is closed.
        let filters = html! {
            section."side-nav facets" aria-label=(self.label) {
                details id={ (form) "-facets" } {
                    summary id={ (form) "-facets-button" } { (self.label) }
                    div { @for facet in &self.facets { (self.group(form, facet)) } }
                }
            }
        };
        html! {
            @if let Some(content) = &self.content {
                div.with-side-nav { (filters) div { (content) } }
            } @else { (filters) }
        }
    }
}

/// Group of filters in [`Facets`]: checkboxes to choose several, or links to choose one. Its
/// numbers should count what there would be without the filter of the group itself.
///
/// Several with the same name only arrive all with `Query<Vec<(String, String)>>`.
#[derive(Clone, Debug)]
pub struct Facet {
    name: String,
    title: String,
    options: Vec<FacetOption>,
    chosen: Vec<String>,
    shown: usize,
}

#[derive(Clone, Debug)]
struct FacetOption {
    value: String,
    text: String,
    count: u64,
    url: Option<String>,
}

impl Facet {
    /// `name` is the one it is sent with.
    pub fn new(name: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            options: Vec::new(),
            chosen: Vec::new(),
            shown: 5,
        }
    }
    /// Adds a checkbox.
    pub fn option(self, value: impl ToString, text: impl Into<String>, count: u64) -> Self {
        self.add(value.to_string(), text.into(), count, None)
    }
    /// Adds a link to the list with this one chosen and the rest of its filters as they are.
    /// For the one that removes the filter, such as "Any", the value is empty.
    pub fn link(
        self,
        value: impl ToString,
        text: impl Into<String>,
        count: u64,
        url: impl Into<String>,
    ) -> Self {
        self.add(value.to_string(), text.into(), count, Some(url.into()))
    }
    fn add(mut self, value: String, text: String, count: u64, url: Option<String>) -> Self {
        self.options.push(FacetOption {
            value,
            text,
            count,
            url,
        });
        self
    }
    /// The values chosen now.
    pub fn chosen<T: ToString>(mut self, values: impl IntoIterator<Item = T>) -> Self {
        self.chosen = values.into_iter().map(|value| value.to_string()).collect();
        self
    }
    /// How many are seen at first, if not 5. The rest go behind a button.
    pub fn shown(mut self, count: usize) -> Self {
        self.shown = count;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(fields: &[(&str, &str)]) -> Vec<EditedRow> {
        let fields = fields.iter().map(|(n, v)| (n.to_string(), v.to_string()));
        EditableTable::read(&fields.collect::<Vec<_>>())
    }

    fn prices() -> EditableTable {
        EditableTable::new("prices", "Prices", "Product")
            .number("price", "Price")
            .select("state", "State", [("on", "On sale"), ("off", "Hidden")])
            .text("note", "Note")
            .read_only("stock", "Stock")
    }

    fn lamp() -> EditableRow {
        let row = EditableRow::new(12, "<Lamp>").version(3);
        row.value("price", 9)
            .value("state", "off")
            .value("stock", 4)
    }

    #[test]
    fn edits_in_a_table() {
        let html = prices().row(lamp()).html().into_string();
        for part in [
            "<th scope=\"row\">&lt;Lamp&gt;<input type=\"hidden\" name=\"version[12]\" value=\"3\">",
            "name=\"price[12]\" type=\"text\" value=\"9\" aria-label=\"Price: &lt;Lamp&gt;\"",
            "inputmode=\"decimal\"",
            "<option value=\"off\" selected>Hidden</option>",
            "name=\"note[12]\" type=\"text\" value=\"\"",
            "<td>4</td>",
        ] {
            assert!(html.contains(part), "{part}\n{html}");
        }
        for part in [
            "data-saved",
            "aria-invalid",
            "describedby",
            "stock[12]",
            "No data",
        ] {
            assert!(!html.contains(part), "{part}");
        }
        let html = prices().html().into_string();
        assert!(html.contains("colspan=\"5\">No data</td>"));
    }

    #[test]
    fn goes_on_from_what_was_typed() {
        let typed = sent(&[("price[12]", "\"x\""), ("state[12]", "off")]);
        let row = lamp()
            .typed(&typed[0])
            .error("price", Some("<Enter> a number."))
            .error("note", None::<&str>);
        let html = prices().row(row).html().into_string();
        assert!(html.contains("value=\"&quot;x&quot;\"") && html.contains("data-saved=\"9\""));
        assert_eq!(html.matches("data-saved").count(), 1);
        assert_eq!(html.matches("aria-invalid=\"true\"").count(), 1);
        assert!(html.contains("aria-describedby=\"error-prices-0-price\""));
        assert!(html.contains("id=\"error-prices-0-price\">&lt;Enter&gt; a number.</p>"));
    }

    #[test]
    fn offers_the_value_a_row_already_has() {
        let options = |row| {
            let html = prices().row(row).html().into_string();
            let (_, select) = html.split_once("<select").unwrap();
            select.split_once("</select>").unwrap().0.to_owned()
        };
        let old = EditableRow::new(1, "Old").value("state", "gone");
        let html = options(old.clone());
        assert!(html.contains("<option value=\"gone\" selected>gone</option>"));
        assert_eq!(html.matches("<option").count(), 3);
        // Without a value, it says so instead of choosing the first one.
        let html = options(EditableRow::new(1, "None"));
        assert!(html.contains("<option value=\"\" selected></option>"));
        // Going back to what was saved must be possible.
        let html = options(old.typed(&sent(&[("state[1]", "on")])[0]));
        assert!(html.contains("<option value=\"gone\">gone</option>"));
        assert!(html.contains("data-saved=\"gone\"") && html.contains("\"on\" selected>"));
    }

    #[test]
    fn reads_the_rows() {
        let rows = sent(&[
            ("q", "other"),
            ("version[12]", "3"),
            ("price[12]", "9.5"),
            ("price[a]b[c]", ""),
            ("[7]", "x"),
            ("price[7", "x"),
            ("price7]", "x"),
            ("state[12]", "on"),
        ]);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].id.as_str(), rows[0].version.as_deref()),
            ("12", Some("3"))
        );
        assert_eq!((rows[0].get("price"), rows[0].get("state")), ("9.5", "on"));
        assert_eq!((rows[0].get("version"), rows[0].get("note")), ("", ""));
        assert_eq!((rows[1].id.as_str(), &rows[1].version), ("a]b[c", &None));
        assert!(sent(&[]).is_empty());
        let many: Vec<_> = (0..20_000)
            .map(|i| (format!("price[{i}]"), i.to_string()))
            .collect();
        let rows = EditableTable::read(&many);
        assert_eq!((rows.len(), rows[19_999].get("price")), (20_000, "19999"));
    }

    #[test]
    fn compares() {
        let plans = Comparison::new("<Plans>", ["Free", "Team"]);
        let html = plans.clone().html().into_string();
        assert!(html.contains("aria-label=\"&lt;Plans&gt;\""));
        assert!(!html.contains("<tbody") && !html.contains("<tfoot"));
        let html = plans
            .highlight(1, "Recommended")
            .row("Space", ["<1 GB>", "10 GB"])
            .group("Empty")
            .group("Help")
            .row("Phone", [false, true])
            // One is missing, and another one is left over.
            .row("Email", [true])
            .row(
                "Visits",
                [
                    ComparedValue::from(false),
                    "Two".into(),
                    "Three".to_owned().into(),
                ],
            )
            .actions([html! { "Choose" }])
            .html()
            .into_string();
        assert!(html.contains(
            "class=\"highlighted\">Team <span class=\"badge primary\">Recommended</span>"
        ));
        // The title, the four rows and the last one.
        assert_eq!(html.matches("class=\"highlighted\"").count(), 6);
        assert!(html.contains("<td>&lt;1 GB&gt;</td>"));
        assert!(html.contains("scope=\"rowgroup\" colspan=\"3\"><span>Help</span>"));
        assert!(!html.contains("Empty") && !html.contains("Three"));
        assert_eq!(html.matches("<span class=\"unseen\">Yes</span>").count(), 2);
        assert_eq!(html.matches("<span class=\"unseen\">No</span>").count(), 2);
        assert!(html.contains("<td>Choose</td><td class=\"highlighted\"></td>"));
    }

    #[test]
    fn filters_by_several() {
        let areas = |count: usize, chosen: &[usize]| {
            let facet = (0..count).fold(Facet::new("area", "Area"), |facet, i| {
                facet.option(i, format!("<{i}>"), i as u64)
            });
            let facets = Facets::new("#filters", "#list").facet(facet.chosen(chosen));
            facets.html().into_string()
        };
        assert!(!areas(0, &[]).contains("<input"));
        let html = areas(5, &[1]);
        assert!(html.contains("name=\"area\" value=\"1\" form=\"filters\" checked"));
        assert_eq!(html.matches(" checked").count(), 1);
        assert!(html.contains("<span>&lt;1&gt;</span> <span class=\"count\">1</span>"));
        assert!(!html.contains("Show more") && !html.contains("type=\"hidden\""));
        let html = areas(6, &[1]);
        let (first, rest) = html.split_once("id=\"filters-more-area\">").unwrap();
        assert_eq!(first.matches("<input").count(), 5);
        assert_eq!(rest.matches("<input").count(), 1);
        // One of those behind the button is chosen.
        assert!(areas(6, &[5]).contains("id=\"filters-more-area\" open>"));
    }

    #[test]
    fn filters_by_one() {
        let facet = Facet::new("price", "Price")
            .link("", "Any", 9, "/list?q=a&b")
            .link("low", "Low", 4, "/list?price=low")
            .shown(0);
        let facets = Facets::new("filters", "#list").content(html! { "The list" });
        let html = facets.clone().facet(facet.clone()).html().into_string();
        assert!(html.contains("name=\"price\" form=\"filters\" autocomplete=\"off\" value=\"\""));
        assert!(html.contains("href=\"/list?q=a&amp;b\" hx-get=\"/list?q=a&amp;b\""));
        assert!(!html.contains("aria-current"));
        assert!(html.ends_with("<div>The list</div></div>"));
        let html = facets.facet(facet.chosen(["low"])).html().into_string();
        assert!(html.contains("autocomplete=\"off\" value=\"low\""));
        assert!(html.contains("aria-current=\"true\"><span>Low</span>"));
    }
}

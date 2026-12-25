use super::{Badge, Tone};
use crate::{Hx, language::say};
use maud::{Html, html};
use std::collections::HashSet;

/// Items that are put in order by dragging them, or with buttons to move them up and down.
///
/// The form sends the name once for each one, with its id and in order: read them with
/// `Form<Vec<(String, String)>>`. The server must check that they are the ones it had.
/// Without JavaScript the order can't be changed.
#[derive(Clone, Debug)]
pub struct SortableList {
    name: String,
    label: String,
    items: Vec<(String, String)>,
    save: Option<Hx>,
    texts: [String; 3],
}

impl SortableList {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            items: Vec::new(),
            save: None,
            texts: [
                say("Up", "Subir"),
                say("Down", "Bajar"),
                say(
                    "{item}: {position} of {count}",
                    "{item}: {position} de {count}",
                ),
            ]
            .map(Into::into),
        }
    }
    pub fn item(mut self, id: impl ToString, text: impl Into<String>) -> Self {
        self.items.push((id.to_string(), text.into()));
        self
    }
    /// Sends the order after each change, for lists outside a form. Without a target, the
    /// page stays as it is. It never asks, so [`Hx::confirm`] does nothing here.
    pub fn save(mut self, hx: Hx) -> Self {
        self.save = Some(hx);
        self
    }
    /// The buttons, and what screen readers say after moving one, with `{item}`,
    /// `{position}` and `{count}` where they go.
    pub fn texts(
        mut self,
        up: impl Into<String>,
        down: impl Into<String>,
        moved: impl Into<String>,
    ) -> Self {
        self.texts = [up.into(), down.into(), moved.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let saves = self.save.is_some();
        let hx = self.save.clone().unwrap_or_default();
        let swap = match (&hx.swap, &hx.target) {
            // Otherwise, the answer would take the place of the items.
            (None, None) => saves.then(|| "none".to_owned()),
            (swap, _) => swap.clone(),
        };
        let include = saves.then(|| match &hx.include {
            Some(others) => format!("find ol, {others}"),
            None => "find ol".to_owned(),
        });
        let [up, down, moved] = &self.texts;
        // The one at the end isn't `disabled`, because it would lose the focus on getting there.
        // With an id, htmx gives the focus back if the answer replaces the list.
        let button = |step: &str,
                      sign: &str,
                      label: &str,
                      (id, text): &(String, String),
                      end: bool| {
            html! {
                button.button.neutral id={ (self.name) "-" (step) "-" (id) } type="button" data-move=(step)
                    title=(label) aria-label={ (label) ": " (text) } aria-disabled=[end.then_some("true")] { (sign) }
            }
        };
        html! {
            fieldset.field.sortable data-moved=(moved)
                hx-get=[&hx.get] hx-post=[&hx.post] hx-put=[&hx.put] hx-delete=[&hx.delete]
                hx-target=[&hx.target] hx-swap=[swap] hx-include=[include] hx-trigger=[saves.then_some("change")]
            {
                legend { (self.label) }
                ol {
                    @for (i, item) in self.items.iter().enumerate() {
                        li {
                            span.handle aria-hidden="true" { "⠿" }
                            span.name { (item.1) }
                            input type="hidden" name=(self.name) value=(item.0);
                            (button("up", "↑", up, item, i == 0))
                            (button("down", "↓", down, item, i + 1 == self.items.len()))
                        }
                    }
                }
                p.unseen role="status" {}
            }
        }
    }
}

/// Table of checkboxes, such as what each role can do. The box of a row or a column
/// chooses all of its own.
///
/// The form sends the name once for each one chosen, as `row:column`: read them with
/// `Form<Vec<(String, String)>>` and `split_once(':')`.
#[derive(Clone, Debug)]
pub struct ChoiceGrid {
    name: String,
    label: String,
    columns: Vec<(String, String)>,
    rows: Vec<(String, String)>,
    chosen: HashSet<String>,
    disabled: HashSet<String>,
    all: String,
    error: Option<String>,
}

impl ChoiceGrid {
    /// `columns` are ids with their text. No id can have a `:`.
    pub fn new<C: ToString, T: Into<String>>(
        name: impl Into<String>,
        label: impl Into<String>,
        columns: impl IntoIterator<Item = (C, T)>,
    ) -> Self {
        let columns = columns.into_iter();
        Self {
            name: name.into(),
            label: label.into(),
            columns: columns
                .map(|(id, text)| (id.to_string(), text.into()))
                .collect(),
            rows: Vec::new(),
            chosen: HashSet::new(),
            disabled: HashSet::new(),
            all: say("All", "Todo").into(),
            error: None,
        }
    }
    pub fn row(mut self, id: impl ToString, text: impl Into<String>) -> Self {
        self.rows.push((id.to_string(), text.into()));
        self
    }
    /// The ones already chosen: the id of the row and the one of the column.
    pub fn chosen<R: ToString, C: ToString>(
        mut self,
        cells: impl IntoIterator<Item = (R, C)>,
    ) -> Self {
        self.chosen = cells.into_iter().map(|(r, c)| key(r, c)).collect();
        self
    }
    /// The ones that can't be changed. Browsers don't send them, not even if they are
    /// chosen: the server must leave them as they were.
    pub fn disabled<R: ToString, C: ToString>(
        mut self,
        cells: impl IntoIterator<Item = (R, C)>,
    ) -> Self {
        self.disabled = cells.into_iter().map(|(r, c)| key(r, c)).collect();
        self
    }
    /// The box of each row and column, for screen readers, which also say its name.
    pub fn all_text(mut self, text: impl Into<String>) -> Self {
        self.all = text.into();
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let error = self.error.as_ref().map(|_| format!("error-{}", self.name));
        let state = |row: &str, column: &str| {
            let key = key(row, column);
            (self.chosen.contains(&key), self.disabled.contains(&key))
        };
        let all = |text: &str, cells: Vec<(bool, bool)>| {
            let (chosen, disabled) = all_of(&cells);
            html! {
                label {
                    input type="checkbox" aria-label={ (self.all) ": " (text) } checked[chosen] disabled[disabled];
                    (text)
                }
            }
        };
        html! {
            fieldset.field.choice-grid aria-describedby=[&error] {
                legend { (self.label) }
                div.table {
                    table aria-label=(self.label) {
                        thead { tr {
                            td {}
                            @for (column, text) in &self.columns {
                                th scope="col" { (all(text, self.rows.iter().map(|(row, _)| state(row, column)).collect())) }
                            }
                        } }
                        tbody {
                            @for (row, row_text) in &self.rows {
                                tr {
                                    th scope="row" { (all(row_text, self.columns.iter().map(|(column, _)| state(row, column)).collect())) }
                                    @for (column, text) in &self.columns {
                                        @let (chosen, disabled) = state(row, column);
                                        td { label {
                                            input type="checkbox" name=(self.name) value=(key(row, column))
                                                aria-label={ (row_text) ", " (text) } checked[chosen] disabled[disabled]
                                                aria-invalid=[(error.is_some() && !disabled).then_some("true")];
                                        } }
                                    }
                                }
                            }
                        }
                    }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
            }
        }
    }
}

fn key(row: impl ToString, column: impl ToString) -> String {
    format!("{}:{}", row.to_string(), column.to_string())
}

/// Whether the box for all of these is on, and whether it is disabled, from the same of each
/// one. Only the ones that can change count, if there are any: zingy.js does the same.
fn all_of(cells: &[(bool, bool)]) -> (bool, bool) {
    let fixed = cells.iter().all(|&(_, disabled)| disabled);
    let mut counted = cells.iter().filter(|&&(_, disabled)| fixed || !disabled);
    let chosen = !cells.is_empty() && counted.all(|&(chosen, _)| chosen);
    (chosen, fixed)
}

/// Two lists, the available ones and the chosen ones, with a search in each. For when there
/// are too many for a [`CheckboxGroup`](super::CheckboxGroup).
///
/// The form sends the name once for each one chosen: read them with
/// `Form<Vec<(String, String)>>`. Without JavaScript, they are lists of checkboxes.
#[derive(Clone, Debug)]
pub struct TransferList {
    name: String,
    label: String,
    options: Vec<(String, String, bool)>,
    titles: [String; 2],
    buttons: [String; 2],
    search: String,
    moved: String,
    error: Option<String>,
}

impl TransferList {
    pub fn new(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            options: Vec::new(),
            titles: [say("Available", "Disponibles"), say("Chosen", "Elegidos")].map(Into::into),
            buttons: [say("Choose", "Elegir"), say("Remove", "Quitar")].map(Into::into),
            search: say("Search", "Buscar").into(),
            moved: say("{count} moved to {list}", "Pasaron a {list}: {count}").into(),
            error: None,
        }
    }
    /// Both lists keep the order in which they are added.
    pub fn option(mut self, value: impl ToString, text: impl Into<String>, chosen: bool) -> Self {
        self.options.push((value.to_string(), text.into(), chosen));
        self
    }
    /// The title of each list.
    pub fn titles(mut self, available: impl Into<String>, chosen: impl Into<String>) -> Self {
        self.titles = [available.into(), chosen.into()];
        self
    }
    /// The button of each list, the search, and what screen readers say after moving some,
    /// with `{count}` and `{list}` where they go.
    pub fn texts(
        mut self,
        choose: impl Into<String>,
        remove: impl Into<String>,
        search: impl Into<String>,
        moved: impl Into<String>,
    ) -> Self {
        self.buttons = [choose.into(), remove.into()];
        self.search = search.into();
        self.moved = moved.into();
        self
    }
    pub fn error(mut self, error: Option<impl Into<String>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    pub(super) fn html(&self) -> Html {
        let error = self.error.as_ref().map(|_| format!("error-{}", self.name));
        html! {
            fieldset.field.transfer data-moved=(self.moved) aria-describedby=[&error] {
                legend { (self.label) }
                div.transfer-sides {
                    @for (side, title) in self.titles.iter().enumerate() {
                        @let options: Vec<_> = self.options.iter().enumerate()
                            .filter(|(_, (_, _, chosen))| *chosen == (side == 1)).collect();
                        div.transfer-side role="group" aria-label=(title) data-chosen[side == 1] {
                            p { (title) " " (Badge::new(options.len().to_string(), Tone::Neutral)) }
                            input type="search" autocomplete="off" placeholder=(self.search)
                                aria-label={ (self.search) ": " (title) };
                            ul {
                                // zingy.js turns these into marks of what to move.
                                @for (i, (value, text, chosen)) in options {
                                    li data-order=(i) { label {
                                        input type="checkbox" name=(self.name) value=(value) checked[*chosen]
                                            aria-invalid=[error.as_ref().map(|_| "true")];
                                        (text)
                                    } }
                                }
                            }
                            button.button.neutral type="button" disabled { (self.buttons[side]) }
                        }
                    }
                }
                @if let Some(text) = &self.error { p.error id=[&error] { (text) } }
                p.unseen role="status" {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_the_items_in_order() {
        let list = SortableList::new("step", "Steps")
            .item(7, "<Design>")
            .item(3, "Build");
        let html = list.html().into_string();
        let place = |part: &str| html.find(part).expect(part);
        assert!(
            place("name=\"step\" value=\"7\"") < place("name=\"step\" value=\"3\""),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Up: &lt;Design&gt;\" aria-disabled=\"true\""));
        assert!(html.contains("aria-label=\"Down: Build\" aria-disabled=\"true\""));
        assert_eq!(html.matches("aria-disabled").count(), 2);
        // In a form, it is the form that saves.
        assert!(!html.contains("hx-"));
    }

    #[test]
    fn sorts_nothing_and_one() {
        let list = SortableList::new("s", "S");
        assert!(list.html().into_string().contains("<ol></ol>"));
        let html = list.item(1, "One").html().into_string();
        assert_eq!(html.matches("aria-disabled=\"true\"").count(), 2);
    }

    #[test]
    fn saves_the_order_by_itself() {
        let save = |hx| {
            let list = SortableList::new("s", "S").item(1, "One");
            list.save(hx).html().into_string()
        };
        let html = save(Hx::put("/order"));
        for part in [
            "hx-put=\"/order\"",
            "hx-swap=\"none\"",
            "hx-include=\"find ol\"",
            "hx-trigger=\"change\"",
        ] {
            assert!(html.contains(part), "{part}");
        }
        let html = save(Hx::post("/order").target("#steps").include("#area"));
        assert!(!html.contains("hx-swap") && html.contains("hx-include=\"find ol, #area\""));
    }

    #[test]
    fn chooses_all_of_the_ones_that_can_change() {
        let (on, off, fixed_on, fixed_off) =
            ((true, false), (false, false), (true, true), (false, true));
        for (cells, expected) in [
            (vec![], (false, true)),
            (vec![on, on], (true, false)),
            (vec![on, off], (false, false)),
            (vec![on, fixed_off], (true, false)),
            (vec![off, fixed_on], (false, false)),
            (vec![fixed_on, fixed_on], (true, true)),
            (vec![fixed_on, fixed_off], (false, true)),
        ] {
            assert_eq!(all_of(&cells), expected, "{cells:?}");
        }
    }

    #[test]
    fn names_each_cell() {
        let grid = ChoiceGrid::new("can", "Permissions", [(1, "Administrator"), (2, "<Guest>")])
            .row("edit", "Edit")
            .chosen([("edit", 1), ("gone", 9)])
            .disabled([("edit", 1)]);
        let html = grid.clone().html().into_string();
        assert!(html.contains(
            "name=\"can\" value=\"edit:1\" aria-label=\"Edit, Administrator\" checked disabled>"
        ));
        assert!(html.contains("value=\"edit:2\" aria-label=\"Edit, &lt;Guest&gt;\">"));
        assert!(html.contains("aria-label=\"All: Administrator\" checked disabled>"));
        assert!(html.contains("aria-label=\"All: Edit\">") && !html.contains("gone"));
        // The error is for what can be corrected.
        let html = grid.error(Some("Choose one.")).html().into_string();
        assert_eq!(html.matches("aria-invalid").count(), 1);
        assert!(html.contains("aria-describedby=\"error-can\""));
        // Without rows or columns, there is nothing to choose.
        let html = ChoiceGrid::new("can", "None", [("a", "A")]).html();
        assert!(!html.into_string().contains("name="));
    }

    #[test]
    fn splits_the_options() {
        let list = TransferList::new("who", "People")
            .option(1, "Ana", false)
            .option(2, "<Luis>", true)
            .option(3, "Eva", false);
        let html = list.clone().html().into_string();
        let (available, chosen) = html.split_once("data-chosen").unwrap();
        assert!(available.contains("value=\"1\"") && available.contains("value=\"3\""));
        assert!(available.contains(">2</span>") && !available.contains("checked"));
        assert!(chosen.contains("data-order=\"1\"") && chosen.contains(">1</span>"));
        assert!(chosen.contains("name=\"who\" value=\"2\" checked>&lt;Luis&gt;"));
        let html = list.error(Some("Choose more.")).html().into_string();
        assert!(html.contains("aria-describedby=\"error-who\"") && html.contains("aria-invalid"));
        let html = TransferList::new("who", "Nobody").html().into_string();
        assert_eq!(html.matches("<ul></ul>").count(), 2);
    }
}

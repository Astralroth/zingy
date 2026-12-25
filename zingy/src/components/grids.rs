use super::{
    Sparkline, Tone,
    more_charts::{number, percentage},
};
use crate::language::say;
use maud::{Html, html};
use std::collections::HashMap;

/// Amounts crossed by two fields, such as the orders of each area by month, with totals. It
/// adds up by itself the entries of the same row and column.
#[derive(Clone, Debug)]
pub struct PivotTable {
    label: String,
    rows: Vec<String>,
    columns: Vec<String>,
    /// By row and then by column. Only the ones with some entry.
    cells: HashMap<String, HashMap<String, Cell>>,
    shaded: bool,
    total: String,
    empty: String,
}

#[derive(Clone, Debug, Default)]
struct Cell {
    amount: i128,
    url: Option<String>,
}

impl PivotTable {
    /// `label` is its name for screen readers. Each entry has a row, a column and an amount,
    /// and they appear in the order they come. Amounts are whole numbers, displayed as they
    /// are.
    pub fn new<R: Into<String>, C: Into<String>, A: Into<i128>>(
        label: impl Into<String>,
        entries: impl IntoIterator<Item = (R, C, A)>,
    ) -> Self {
        let mut table = Self {
            label: label.into(),
            rows: Vec::new(),
            columns: Vec::new(),
            cells: HashMap::new(),
            shaded: false,
            total: say("Total", "Total").into(),
            empty: say("No data", "Sin datos").into(),
        };
        for (row, column, amount) in entries {
            let (row, column) = (row.into(), column.into());
            if !table.cells.contains_key(&row) {
                table.rows.push(row.clone());
            }
            if !table.columns.contains(&column) {
                table.columns.push(column.clone());
            }
            let cell = table.cells.entry(row).or_default().entry(column);
            let cell = cell.or_default();
            cell.amount = cell.amount.saturating_add(amount.into());
        }
        table
    }
    /// Which rows go first, in this order, even if they have nothing. Any others go after.
    pub fn rows<T: Into<String>>(mut self, names: impl IntoIterator<Item = T>) -> Self {
        self.rows = in_order(names, self.rows);
        self
    }
    /// Which columns go first, in this order, even if they have nothing. Any others go after.
    pub fn columns<T: Into<String>>(mut self, names: impl IntoIterator<Item = T>) -> Self {
        self.columns = in_order(names, self.columns);
        self
    }
    /// Gives a stronger background to the largest amounts.
    pub fn shaded(mut self) -> Self {
        self.shaded = true;
        self
    }
    /// Where each cell leads, if somewhere. `url` receives its row and its column, and isn't
    /// called for the empty ones.
    pub fn links(mut self, url: impl Fn(&str, &str) -> Option<String>) -> Self {
        for (row, cells) in &mut self.cells {
            for (column, cell) in cells {
                cell.url = url(row, column);
            }
        }
        self
    }
    /// Name of the last row and of the last column.
    pub fn total_text(mut self, text: impl Into<String>) -> Self {
        self.total = text.into();
        self
    }
    /// Text displayed when there are no rows or no columns.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    fn cell(&self, row: &str, column: &str) -> Option<&Cell> {
        self.cells.get(row)?.get(column)
    }

    /// The total of a row, of a column or, with neither, of everything.
    fn sum(&self, row: Option<&str>, column: Option<&str>) -> i128 {
        let rows = self.rows.iter().filter(|r| row.is_none_or(|row| row == *r));
        let cells = rows.filter_map(|row| self.cells.get(row)).flatten();
        cells
            .filter(|(name, _)| column.is_none_or(|column| column == *name))
            .fold(0, |sum, (_, cell)| sum.saturating_add(cell.amount))
    }

    pub(super) fn html(&self) -> Html {
        let max = self.cells.values().flat_map(HashMap::values);
        let max = max.map(|cell| cell.amount).max().unwrap_or(0);
        let shade = |amount| match shade(amount, max) {
            Some(shade) if self.shaded => format!("numeric {shade}"),
            _ => "numeric".into(),
        };
        html! {
            div."table sticky-first pivot" {
                table aria-label=(self.label) {
                    @if self.rows.is_empty() || self.columns.is_empty() {
                        tbody { tr { td.empty colspan="1" { (self.empty) } } }
                    } @else {
                        thead { tr {
                            td {}
                            @for column in &self.columns { th.numeric scope="col" { (column) } }
                            th.numeric scope="col" { (self.total) }
                        } }
                        tbody {
                            @for row in &self.rows {
                                tr {
                                    th scope="row" { (row) }
                                    @for column in &self.columns {
                                        @if let Some(Cell { amount, url }) = self.cell(row, column) {
                                            td class=(shade(*amount)) {
                                                @if let Some(url) = url {
                                                    // On its own, the number wouldn't say of what.
                                                    a href=(url) aria-label={ (row) ", " (column) ": " (amount) } { (amount) }
                                                } @else { (amount) }
                                            }
                                        } @else {
                                            td.numeric { span.muted aria-hidden="true" { "–" } }
                                        }
                                    }
                                    td."numeric total" { (self.sum(Some(row), None)) }
                                }
                            }
                        }
                        tfoot { tr {
                            th scope="row" { (self.total) }
                            @for column in &self.columns { td.numeric { (self.sum(None, Some(column))) } }
                            td.numeric { (self.sum(None, None)) }
                        } }
                    }
                }
            }
        }
    }
}

/// The ones given and then the rest, each one once.
fn in_order<T: Into<String>>(
    given: impl IntoIterator<Item = T>,
    names: Vec<String>,
) -> Vec<String> {
    let mut all = Vec::new();
    for name in given.into_iter().map(Into::into).chain(names) {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all
}

/// Nothing for what isn't above 0.
fn shade(amount: i128, max: i128) -> Option<&'static str> {
    if amount <= 0 {
        return None;
    }
    Some(match amount as f64 / max as f64 {
        ..=0.25 => "shade-1",
        ..=0.5 => "shade-2",
        ..=0.75 => "shade-3",
        _ => "shade-4",
    })
}

/// How many levels are told apart by their indentation. Beyond that the names wouldn't fit.
const LEVELS: usize = 6;

/// Table whose rows have others inside, such as accounts or folders, that open and close.
/// Without JavaScript they are all in sight. From the seventh level on, rows aren't indented
/// any further.
#[derive(Clone, Debug)]
pub struct TreeTable {
    label: String,
    columns: Vec<String>,
    rows: Vec<TreeRow>,
    numeric: Vec<usize>,
    level: String,
    empty: String,
}

impl TreeTable {
    /// `label` is its name for screen readers. The first column is for the names of the rows.
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        columns: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            label: label.into(),
            columns: columns.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
            numeric: Vec::new(),
            level: say("level", "nivel").into(),
            empty: say("No data", "Sin datos").into(),
        }
    }
    pub fn row(mut self, row: TreeRow) -> Self {
        self.rows.push(row);
        self
    }
    /// Columns with numbers, counting from 0, which is the one with the names.
    pub fn numeric(mut self, columns: impl IntoIterator<Item = usize>) -> Self {
        self.numeric = columns.into_iter().collect();
        self
    }
    /// What screen readers say before the number of the level of each row that is inside another.
    pub fn level_text(mut self, text: impl Into<String>) -> Self {
        self.level = text.into();
        self
    }
    /// Text displayed when there are no rows.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    fn class(&self, column: usize) -> Option<&'static str> {
        self.numeric.contains(&column).then_some("numeric")
    }

    /// These rows, each one followed by what it has inside.
    fn body(&self, rows: &[TreeRow], depth: usize) -> Html {
        html! {
            @for row in rows {
                tr data-depth=(depth) {
                    th scope="row" {
                        div class={ "depth-" (depth.min(LEVELS - 1)) } {
                            @if row.inside.is_empty() {
                                span.leaf { (row.name) }
                            } @else {
                                // zingy.js closes it: without it, nothing could open it.
                                button type="button" aria-expanded="true" data-closed[!row.open] { (row.name) }
                            }
                            @if depth > 0 { span.unseen { ", " (self.level) " " (depth + 1) } }
                        }
                    }
                    @for i in 1..self.columns.len() {
                        td class=[self.class(i)] { @if let Some(cell) = row.cells.get(i - 1) { (cell) } }
                    }
                }
                (self.body(&row.inside, depth + 1))
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div."table sticky-first tree-table" {
                table aria-label=(self.label) {
                    thead { tr {
                        @for (i, name) in self.columns.iter().enumerate() {
                            th scope="col" class=[self.class(i)] { (name) }
                        }
                    } }
                    tbody {
                        @if self.rows.is_empty() {
                            tr { td.empty colspan=(self.columns.len().max(1)) { (self.empty) } }
                        } @else { (self.body(&self.rows, 0)) }
                    }
                }
            }
        }
    }
}

/// Row of a [`TreeTable`]. It starts closed.
#[derive(Clone, Debug)]
pub struct TreeRow {
    name: String,
    cells: Vec<Html>,
    inside: Vec<TreeRow>,
    open: bool,
}

impl TreeRow {
    /// `cells` has one for each column after the first.
    pub fn new(name: impl Into<String>, cells: impl IntoIterator<Item = Html>) -> Self {
        Self {
            name: name.into(),
            cells: cells.into_iter().collect(),
            inside: Vec::new(),
            open: false,
        }
    }
    /// Adds one inside this one.
    pub fn row(mut self, row: TreeRow) -> Self {
        self.inside.push(row);
        self
    }
    /// Starts with what it has inside in sight.
    pub fn open(mut self) -> Self {
        self.open = true;
        self
    }
}

/// The few figures that matter most, each one with how it changed, its line and its target.
/// For simple counts that lead to a list, [`Stats`](super::Stats).
#[derive(Clone, Debug)]
pub struct KeyFigures {
    period: String,
    figures: Vec<KeyFigure>,
    texts: [String; 3],
}

impl KeyFigures {
    /// `period` goes after each change and says what it is compared with, such as "against
    /// November".
    pub fn new(period: impl Into<String>) -> Self {
        Self {
            period: period.into(),
            figures: Vec::new(),
            texts: [
                say("Better", "Mejor"),
                say("Worse", "Peor"),
                say("No change", "Sin cambios"),
            ]
            .map(Into::into),
        }
    }
    pub fn figure(mut self, figure: KeyFigure) -> Self {
        self.figures.push(figure);
        self
    }
    /// What it says of a change for good, of one for bad, and when there is none.
    pub fn texts(
        mut self,
        better: impl Into<String>,
        worse: impl Into<String>,
        same: impl Into<String>,
    ) -> Self {
        self.texts = [better.into(), worse.into(), same.into()];
        self
    }

    fn change(&self, value: f64, unit: &str, good: GoodWhen) -> Html {
        let [better, worse, same] = &self.texts;
        if value == 0.0 {
            return html! { p.muted { (same) " " (self.period) } };
        }
        let up = value > 0.0;
        let (tone, text) = match good {
            GoodWhen::Neither => (Tone::Neutral, None),
            GoodWhen::Up if up => (Tone::Success, Some(better)),
            GoodWhen::Down if !up => (Tone::Success, Some(better)),
            _ => (Tone::Danger, Some(worse)),
        };
        html! {
            p.muted {
                strong class=(tone.class()) {
                    span aria-hidden="true" { @if up { "↑ " } @else { "↓ " } }
                    @if up { "+" } @else { "−" } (number(value.abs())) (unit)
                    @if let Some(text) = text { " · " (text) }
                }
                " " (self.period)
            }
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            ul.key-figures {
                @for figure in &self.figures {
                    li {
                        p { (figure.name) }
                        p.figure-value { (figure.value) }
                        // Without anything before to compare with, a division gives no number.
                        @if let Some((value, unit, good)) = figure.change.as_ref().filter(|c| c.0.is_finite()) {
                            (self.change(*value, unit, *good))
                        }
                        @if let Some(line) = &figure.line { (line) }
                        @if let Some((text, value, target)) = &figure.target {
                            label.progress {
                                span { (text) }
                                span.muted { (percentage(*value, *target)) }
                                // The browser doesn't accept a maximum of 0.
                                progress value=(value.min(target)) max=(target.max(&1)) {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One of the [`KeyFigures`].
#[derive(Clone, Debug)]
pub struct KeyFigure {
    name: String,
    value: String,
    change: Option<(f64, String, GoodWhen)>,
    line: Option<Sparkline>,
    target: Option<(String, u64, u64)>,
}

/// Which changes of a [`KeyFigure`] are good: sales should go up, and complaints down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoodWhen {
    Up,
    Down,
    /// It only says how much it changed.
    Neither,
}

impl KeyFigure {
    /// `value` is what it shows, already with its unit, such as "$ 48,200".
    pub fn new(name: impl Into<String>, value: impl ToString) -> Self {
        Self {
            name: name.into(),
            value: value.to_string(),
            change: None,
            line: None,
            target: None,
        }
    }
    /// How much it went up, or down if below 0. `unit` goes right after the number, such as
    /// "%" or " days". Not displayed if it isn't a number, such as the result of dividing by 0.
    pub fn change(
        mut self,
        value: impl Into<f64>,
        unit: impl Into<String>,
        good: GoodWhen,
    ) -> Self {
        self.change = Some((value.into(), unit.into(), good));
        self
    }
    pub fn line(mut self, line: Sparkline) -> Self {
        self.line = Some(line);
        self
    }
    /// How close `value` is to `target`. `text` says which one it is, such as "Target: $ 60,000".
    pub fn target(mut self, text: impl Into<String>, value: u64, target: u64) -> Self {
        self.target = Some((text.into(), value, target));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crosses_and_adds_up() {
        let table = PivotTable::new(
            "Orders",
            [
                ("South", "Feb", 3),
                ("<North>", "Jan", 5),
                ("South", "Feb", 4),
                ("South", "Mar", 0),
                ("<North>", "Mar", -2),
            ],
        );
        assert_eq!(table.rows, ["South", "<North>"]);
        assert_eq!(table.columns, ["Feb", "Jan", "Mar"]);
        assert_eq!(table.sum(Some("South"), None), 7);
        assert_eq!(table.sum(None, Some("Mar")), -2);
        assert_eq!(table.sum(None, None), 10);
        let table = table
            .columns(["Jan", "Feb", "Jan", "Apr"])
            .rows(["East", "<North>"])
            .shaded()
            .links(|row, column| (row == "South").then(|| format!("/?a={row}&b={column}")));
        assert_eq!(table.rows, ["East", "<North>", "South"]);
        assert_eq!(table.columns, ["Jan", "Feb", "Apr", "Mar"]);
        let html = table.html().into_string();
        assert!(html.contains("<th scope=\"row\">&lt;North&gt;</th>") && !html.contains("<North>"));
        // 0 is an amount, and nothing isn't.
        assert_eq!(html.matches("–").count(), 8);
        assert!(
            html.contains("<a href=\"/?a=South&amp;b=Mar\" aria-label=\"South, Mar: 0\">0</a>")
        );
        assert_eq!(html.matches("<a ").count(), 2);
        // Neither what is 0 nor what is below.
        assert_eq!(html.matches("shade-").count(), 2);
        assert!(html.contains("shade-3\">5<"), "{html}");
        assert!(html.ends_with(
            "<td class=\"numeric\">5</td><td class=\"numeric\">7</td>\
             <td class=\"numeric\">0</td><td class=\"numeric\">-2</td>\
             <td class=\"numeric\">10</td></tr></tfoot></table></div>"
        ));
    }

    #[test]
    fn crosses_nothing_and_too_much() {
        let nothing = PivotTable::new("", [("", "", 0_u8); 0]);
        let html = nothing.clone().html().into_string();
        assert!(html.contains("No data") && !html.contains("<tfoot>"));
        // With only rows there is nothing to cross yet.
        let html = nothing.clone().rows(["A"]).empty_text("<None>").html();
        assert!(html.into_string().contains("&lt;None&gt;"));
        let html = nothing.rows(["A"]).columns(["B"]).total_text("Sum").html();
        let html = html.into_string();
        assert!(html.contains("–") && html.contains(">Sum</th><td class=\"numeric\">0</td>"));

        let huge = PivotTable::new("", [("A", "B", u64::MAX); 2]);
        assert_eq!(huge.sum(None, None), i128::from(u64::MAX) * 2);
        let limit = PivotTable::new("", [("A", "B", i128::MAX), ("A", "C", 1), ("A", "B", 1)]);
        assert_eq!(limit.sum(None, None), i128::MAX);
        assert!(limit.shaded().html().into_string().contains("shade-4"));
    }

    #[test]
    fn shades_by_quarters() {
        for (amount, expected) in [
            (-1, None),
            (0, None),
            (1, Some("shade-1")),
            (25, Some("shade-1")),
            (26, Some("shade-2")),
            (75, Some("shade-3")),
            (100, Some("shade-4")),
        ] {
            assert_eq!(shade(amount, 100), expected, "{amount}");
        }
    }

    #[test]
    fn puts_rows_inside_rows() {
        let table = TreeTable::new("Plan", ["Account", "Amount", "Note"]).numeric([1]);
        assert!(table.html().into_string().contains("colspan=\"3\""));
        let inside = TreeRow::new("<Cash>", [html! { "7" }]);
        let html = table
            .row(
                TreeRow::new("Assets", [html! { "9" }, html! { "x" }, html! { "extra" }])
                    .row(TreeRow::new("Current", []).row(inside))
                    .open(),
            )
            .row(TreeRow::new("Debts", []))
            .html()
            .into_string();
        let depths: Vec<_> = html
            .split("data-depth=\"")
            .skip(1)
            .map(|row| &row[..1])
            .collect();
        assert_eq!(depths, ["0", "1", "2", "0"]);
        // Only the ones with something inside have a button, and nothing is hidden yet.
        assert!(html.contains("aria-expanded=\"true\">Assets</button>"));
        assert!(html.contains("aria-expanded=\"true\" data-closed>Current</button>"));
        assert_eq!(html.matches("<button").count(), 2);
        assert!(!html.contains("hidden"));
        assert!(html.contains("&lt;Cash&gt;</span><span class=\"unseen\">, level 3</span>"));
        assert!(html.contains("<td class=\"numeric\">7</td><td></td>"));
        assert!(!html.contains("extra"));
    }

    #[test]
    fn stops_indenting() {
        let row = (0..20).fold(TreeRow::new("Last", []), |row, i| {
            TreeRow::new(i.to_string(), []).row(row)
        });
        let html = TreeTable::new("", ["Name"]).row(row).html().into_string();
        assert_eq!(html.matches("\"depth-5\"").count(), 16);
        assert!(!html.contains("\"depth-6\"") && html.contains("data-depth=\"20\""));
    }

    #[test]
    fn says_if_a_change_is_good() {
        let draw = |change: f64, good| {
            let figure = KeyFigure::new("<Sales>", 5).change(change, "%", good);
            let html = KeyFigures::new("against <May>").figure(figure).html();
            html.into_string()
        };
        for (change, good, expected) in [
            (
                12.5,
                GoodWhen::Up,
                "success\"><span aria-hidden=\"true\">↑ </span>+12.5% · Better<",
            ),
            (
                12.5,
                GoodWhen::Down,
                "danger\"><span aria-hidden=\"true\">↑ </span>+12.5% · Worse<",
            ),
            (
                -3.0,
                GoodWhen::Down,
                "success\"><span aria-hidden=\"true\">↓ </span>−3% · Better<",
            ),
            (
                -3.0,
                GoodWhen::Up,
                "danger\"><span aria-hidden=\"true\">↓ </span>−3% · Worse<",
            ),
            (
                0.1 + 0.2,
                GoodWhen::Neither,
                "neutral\"><span aria-hidden=\"true\">↑ </span>+0.3%<",
            ),
            (
                -0.0,
                GoodWhen::Up,
                "<p class=\"muted\">No change against &lt;May&gt;</p>",
            ),
        ] {
            let html = draw(change, good);
            assert!(html.contains(expected), "{html}");
            assert!(html.contains("&lt;Sales&gt;") && html.contains("against &lt;May&gt;"));
        }
        for change in [f64::NAN, f64::INFINITY] {
            assert!(!draw(change, GoodWhen::Up).contains("May"));
        }
    }

    #[test]
    fn measures_a_target() {
        for (value, target, percent, bar) in [
            (30, 60, "50%", "value=\"30\" max=\"60\""),
            (90, 60, "150%", "value=\"60\" max=\"60\""),
            (0, 0, "–", "value=\"0\" max=\"1\""),
            (
                u64::MAX,
                1,
                "1844674407370955161500%",
                "value=\"1\" max=\"1\"",
            ),
        ] {
            let figure = KeyFigure::new("Sales", value).target("Target", value, target);
            let html = KeyFigures::new("").figure(figure).html().into_string();
            assert!(html.contains(&format!(">{percent}</span>")), "{html}");
            assert!(html.contains(bar), "{html}");
        }
        let line = KeyFigure::new("Sales", 1).line(Sparkline::new("By month", [1, 2]));
        let html = KeyFigures::new("").figure(line).html().into_string();
        assert!(html.contains("By month: first 1") && !html.contains("<progress"));
    }
}

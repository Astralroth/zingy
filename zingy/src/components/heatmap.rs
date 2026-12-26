use crate::language::say;
use maud::{Html, html};

/// Table that shows with a stronger color where there is more, such as the hours of each
/// day of the week. Each number appears on hover, and screen readers read it as a table.
#[derive(Clone, Debug)]
pub struct Heatmap {
    label: String,
    columns: Vec<String>,
    rows: Vec<(String, Vec<u64>)>,
    texts: [String; 2],
}

impl Heatmap {
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        columns: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            label: label.into(),
            columns: columns.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
            texts: [say("Less", "Menos").into(), say("More", "Más").into()],
        }
    }
    /// Adds a row, with a number for each column. The ones missing count as 0.
    pub fn row(mut self, name: impl Into<String>, values: impl IntoIterator<Item = u64>) -> Self {
        self.rows.push((name.into(), values.into_iter().collect()));
        self
    }
    /// The ends of the scale of colors.
    pub fn texts(mut self, less: impl Into<String>, more: impl Into<String>) -> Self {
        self.texts = [less.into(), more.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let max = self.rows.iter().flat_map(|(_, values)| values).max();
        let max = max.copied().unwrap_or(0);
        // With many columns, only one in three has room for its name.
        let every = if self.columns.len() > 12 { 3 } else { 1 };
        html! {
            div.heatmap {
                table aria-label=(self.label) {
                    thead { tr {
                        td {}
                        @for (i, name) in self.columns.iter().enumerate() {
                            th scope="col" { span.unseen[i % every != 0] { (name) } }
                        }
                    } }
                    tbody {
                        @for (name, values) in &self.rows {
                            tr {
                                th scope="row" { (name) }
                                @for (i, column) in self.columns.iter().enumerate() {
                                    @let value = values.get(i).copied().unwrap_or(0);
                                    td class={ "level-" (level(value, max)) } title={ (name) ", " (column) ": " (value) } {
                                        span.unseen { (value) }
                                    }
                                }
                            }
                        }
                    }
                }
                p.muted aria-hidden="true" {
                    (self.texts[0]) @for n in 0..=4 { i class={ "level-" (n) } {} } (self.texts[1])
                }
            }
        }
    }
}

/// From 0, only for nothing, to 4.
fn level(value: u64, max: u64) -> u64 {
    if value == 0 {
        return 0;
    }
    (value as f64 * 4.0 / max as f64).ceil() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_stands_out_from_nothing() {
        for (value, expected) in [(0, 0), (1, 1), (25, 1), (26, 2), (99, 4), (100, 4)] {
            assert_eq!(level(value, 100), expected, "{value}");
        }
        assert_eq!((level(0, 0), level(u64::MAX, u64::MAX)), (0, 4));
    }

    #[test]
    fn fills_every_column() {
        let map = Heatmap::new("Visits", ["<9>", "10"])
            .row("Mon", [3])
            .row("Tue", [0, 1, 8]);
        let html = map.html().into_string();
        // One without a number, and one number without a column.
        assert_eq!(html.matches("<td class").count(), 4);
        assert!(
            html.contains("title=\"Mon, &lt;9&gt;: 3\"") && html.contains("title=\"Mon, 10: 0\"")
        );
    }
}

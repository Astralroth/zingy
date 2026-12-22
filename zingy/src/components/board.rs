use super::{Badge, Tone};
use maud::{Html, html};

/// Columns side by side with cards in them, such as what is in each state. On small screens
/// they go one under the other.
#[derive(Clone, Debug, Default)]
pub struct Board {
    columns: Vec<Column>,
}

#[derive(Clone, Debug)]
struct Column {
    title: String,
    count: String,
    cards: Vec<Html>,
    footer: Option<Html>,
}

impl Board {
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds a column. It says how many cards it has.
    pub fn column(
        mut self,
        title: impl Into<String>,
        cards: impl IntoIterator<Item = Html>,
    ) -> Self {
        let cards: Vec<_> = cards.into_iter().collect();
        self.columns.push(Column {
            title: title.into(),
            count: cards.len().to_string(),
            cards,
            footer: None,
        });
        self
    }
    /// For when the last column doesn't show everything it has: how many there are, such as
    /// "50+", and what goes under the cards, such as a link to the rest.
    pub fn more(mut self, count: impl Into<String>, footer: Html) -> Self {
        if let Some(column) = self.columns.last_mut() {
            column.count = count.into();
            column.footer = Some(footer);
        }
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.board {
                @for column in &self.columns {
                    section {
                        h2 { (column.title) " " (Badge::new(&column.count, Tone::Neutral)) }
                        @if !column.cards.is_empty() {
                            ul { @for card in &column.cards { li { (card) } } }
                        }
                        @if let Some(footer) = &column.footer { p { (footer) } }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_cards() {
        let html = Board::new()
            .more("9", html! { "Ignored" })
            .column("Open", [html! { "One" }, html! { "Two" }])
            .column("Done", [html! { "Three" }])
            .more("50+", html! { "The rest" })
            .column("Rejected", [])
            .html()
            .into_string();
        assert!(html.contains("<ul><li>One</li><li>Two</li></ul>") && !html.contains("Ignored"));
        assert!(html.contains(">2</span>") && html.contains(">50+</span>"));
        assert!(html.contains(">0</span></h2></section>") && html.contains("<p>The rest</p>"));
    }
}

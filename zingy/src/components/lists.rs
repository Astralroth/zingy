use maud::{Html, html};

/// Table with a header. Each row is a list of cells.
#[derive(Clone, Debug)]
pub struct Table {
    columns: Vec<String>,
    rows: Vec<Vec<Html>>,
    empty: String,
}

impl Table {
    pub fn new<T: Into<String>>(columns: impl IntoIterator<Item = T>) -> Self {
        Self {
            columns: columns.into_iter().map(Into::into).collect(),
            rows: Vec::new(),
            empty: "No data".into(),
        }
    }
    pub fn row(mut self, cells: impl IntoIterator<Item = Html>) -> Self {
        self.rows.push(cells.into_iter().collect());
        self
    }
    /// Text displayed when there are no rows.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.table {
                table {
                    thead { tr { @for c in &self.columns {
                        // An empty header would only confuse screen readers.
                        @if c.is_empty() { td {} } @else { th scope="col" { (c) } }
                    } } }
                    tbody {
                        @for row in &self.rows {
                            tr { @for cell in row { td { (cell) } } }
                        }
                        @if self.rows.is_empty() {
                            tr { td.empty colspan=(self.columns.len()) { (self.empty) } }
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

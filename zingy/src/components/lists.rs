use maud::{Html, html};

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
        }
    }
    pub fn row(mut self, cells: impl IntoIterator<Item = Html>) -> Self {
        self.rows.push(cells.into_iter().collect());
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
        html! {
            div.table {
                table {
                    thead { tr { @for (i, c) in self.columns.iter().enumerate() {
                        // An empty header would only confuse screen readers.
                        @if c.is_empty() { td {} } @else { (self.header(i, c)) }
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

#[cfg(test)]
mod tests {
    use super::*;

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

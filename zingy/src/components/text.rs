use maud::{Html, html};

/// Text that someone wrote, with its web addresses as links. They open in another tab,
/// and don't tell where they come from.
#[derive(Clone, Debug)]
pub struct LinkedText(String);

impl LinkedText {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    pub(super) fn html(&self) -> Html {
        html! {
            @for (text, is_link) in split(&self.0) {
                @if is_link {
                    (outside_link(text, html! { (text) }))
                } @else { (text) }
            }
        }
    }
}

/// A link to an address that someone wrote.
pub(super) fn outside_link(url: &str, content: Html) -> Html {
    html! { a href=(url) target="_blank" rel="noopener noreferrer nofollow" { (content) } }
}

/// The parts of the text, and whether each one is an address.
fn split(text: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    // Where what hasn't been added yet starts, and where to go on looking.
    let (mut start, mut from) = (0, 0);
    while let Some(found) = text[from..].find("http") {
        let at = from + found;
        let Some(url) = address(text, at, false) else {
            from = at + "http".len();
            continue;
        };
        parts.extend([(&text[start..at], false), (url, true)]);
        start = at + url.len();
        from = start;
    }
    parts.push((&text[start..], false));
    parts.retain(|(part, _)| !part.is_empty());
    parts
}

/// The address that starts there, if there is one. In the text of a link with the form
/// `[text](address)`, it doesn't go past that text.
pub(super) fn address(text: &str, at: usize, in_label: bool) -> Option<&str> {
    let rest = &text[at..];
    let after = ["https://", "http://"]
        .into_iter()
        .find_map(|scheme| rest.strip_prefix(scheme))?;
    // Before looking for its end, which could be far.
    if !after.starts_with(char::is_alphanumeric) || text[..at].ends_with(char::is_alphanumeric) {
        return None;
    }
    let ends = |(i, c): &(usize, char)| {
        c.is_whitespace()
            || c.is_control()
            || "<>\"“”«»".contains(*c)
            || (in_label && rest[*i..].starts_with("]("))
    };
    let end = rest.char_indices().find(ends).map(|(i, _)| i);
    Some(without_punctuation(&rest[..end.unwrap_or(rest.len())]))
}

/// What closes a sentence is not of the address, except for a parenthesis opened in it.
fn without_punctuation(mut url: &str) -> &str {
    let extra = |open, close| {
        let count = |c: char| url.matches(c).count();
        count(close).saturating_sub(count(open))
    };
    let (mut round, mut square) = (extra('(', ')'), extra('[', ']'));
    while let Some(last) = url.chars().next_back() {
        match last {
            ')' if round > 0 => round -= 1,
            ']' if square > 0 => square -= 1,
            _ if ".,;:!?'*_…".contains(last) => {}
            _ => break,
        }
        url = &url[..url.len() - last.len_utf8()];
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_addresses() {
        for (text, links) in [
            (
                "See https://a.cl/b?c=1&d=2.",
                &["https://a.cl/b?c=1&d=2"][..],
            ),
            (
                "(http://a.cl) and https://ñ.cl/ñandú, ok",
                &["http://a.cl", "https://ñ.cl/ñandú"],
            ),
            ("https://a.cl/x_(y)", &["https://a.cl/x_(y)"]),
            (
                "<https://a.cl>\nhttps://b.cl…",
                &["https://a.cl", "https://b.cl"],
            ),
            // None of these is one.
            ("https:// http://. http:/a xhttp://a.cl https", &[]),
            ("javascript:alert(1) ftp://a.cl", &[]),
            ("", &[]),
        ] {
            let parts = split(text);
            let found: Vec<_> = parts
                .iter()
                .filter(|(_, link)| *link)
                .map(|(t, _)| *t)
                .collect();
            assert_eq!(found, links, "{text}");
            let all: String = parts.iter().map(|(text, _)| *text).collect();
            assert_eq!(all, text);
        }
    }

    #[test]
    fn escapes_everything() {
        let html = LinkedText::new("<b> https://a.cl/?a=1&b='\"x")
            .html()
            .into_string();
        assert!(
            html.starts_with("&lt;b&gt; <a href=\"https://a.cl/?a=1&amp;b=\""),
            "{html}"
        );
        assert!(html.ends_with("&quot;x"));
    }

    /// It would take minutes if the time grew with the square of the length.
    #[test]
    fn long_texts_take_little() {
        let start = std::time::Instant::now();
        split(&format!("https://a{}", ")".repeat(300_000)));
        split(&"http://.".repeat(40_000));
        assert!(start.elapsed().as_secs() < 30);
    }
}

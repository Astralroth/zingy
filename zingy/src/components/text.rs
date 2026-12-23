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
                    a href=(text) target="_blank" rel="noopener noreferrer nofollow" { (text) }
                } @else { (text) }
            }
        }
    }
}

/// The parts of the text, and whether each one is an address.
fn split(text: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    // Where what hasn't been added yet starts, and where to go on looking.
    let (mut start, mut from) = (0, 0);
    while let Some(found) = text[from..].find("http") {
        let at = from + found;
        from = at + "http".len();
        let rest = &text[at..];
        let Some(scheme) = ["https://", "http://"]
            .into_iter()
            .find(|s| rest.starts_with(s))
        else {
            continue;
        };
        if text[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        let end =
            rest.find(|c: char| c.is_whitespace() || c.is_control() || "<>\"“”«»".contains(c));
        let url = without_punctuation(&rest[..end.unwrap_or(rest.len())]);
        if !url[scheme.len().min(url.len())..].starts_with(char::is_alphanumeric) {
            continue;
        }
        parts.extend([(&text[start..at], false), (url, true)]);
        start = at + url.len();
        from = start;
    }
    parts.push((&text[start..], false));
    parts.retain(|(part, _)| !part.is_empty());
    parts
}

/// What closes a sentence is not of the address, except for a parenthesis opened in it.
fn without_punctuation(mut url: &str) -> &str {
    while let Some(last) = url.chars().next_back() {
        let count = |c| url.matches(c).count();
        let extra = match last {
            ')' => count(')') > count('('),
            ']' => count(']') > count('['),
            _ => ".,;:!?'*_…".contains(last),
        };
        if !extra {
            break;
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
}

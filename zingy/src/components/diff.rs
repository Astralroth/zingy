use maud::{Html, html};
use std::iter::repeat_n;

/// Beyond this, comparing word by word would take too long.
const MAX_CELLS: usize = 4_000_000;

/// What changes from one text to another, word by word: what is no longer there is crossed
/// out, and what is new is underlined.
#[derive(Clone, Debug)]
pub struct Diff {
    before: String,
    after: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Same,
    Removed,
    Added,
}

impl Diff {
    pub fn new(before: impl Into<String>, after: impl Into<String>) -> Self {
        Self {
            before: before.into(),
            after: after.into(),
        }
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.diff {
                @for (change, text) in changes(&self.before, &self.after) {
                    @match change {
                        Change::Same => (text),
                        Change::Removed => del { (text) },
                        Change::Added => ins { (text) },
                    }
                }
            }
        }
    }
}

/// Words and what separates them, so that together they are the text.
fn words(text: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = 0;
    let mut previous = None;
    for (i, c) in text.char_indices() {
        // Each line break on its own: otherwise, an empty line would be another word.
        let kind = (c.is_whitespace(), c == '\n');
        if previous.is_some_and(|previous| previous != kind || c == '\n') {
            words.push(&text[start..i]);
            start = i;
        }
        previous = Some(kind);
    }
    if start < text.len() {
        words.push(&text[start..]);
    }
    words
}

fn changes(before: &str, after: &str) -> Vec<(Change, String)> {
    let (a, b) = (words(before), words(after));
    let start = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let (a_rest, b_rest) = (&a[start..], &b[start..]);
    let ends = a_rest.iter().rev().zip(b_rest.iter().rev());
    let end = ends.take_while(|(a, b)| a == b).count();
    let (a_middle, b_middle) = (&a_rest[..a_rest.len() - end], &b_rest[..b_rest.len() - end]);

    let mut all: Vec<_> = repeat_n(Change::Same, start)
        .zip(a.iter().copied())
        .collect();
    all.extend(compare(a_middle, b_middle));
    all.extend(repeat_n(Change::Same, end).zip(a[a.len() - end..].iter().copied()));

    let mut joined: Vec<(Change, String)> = Vec::new();
    let (mut removed, mut added) = (String::new(), String::new());
    for (i, (change, word)) in all.iter().enumerate() {
        match change {
            Change::Removed => removed.push_str(word),
            Change::Added => added.push_str(word),
            // Several words in a row are easier to read together than one by one.
            Change::Same
                if word.trim().is_empty()
                    && !(removed.is_empty() && added.is_empty())
                    && all
                        .get(i + 1)
                        .is_some_and(|(next, _)| *next != Change::Same) =>
            {
                removed.push_str(word);
                added.push_str(word);
            }
            Change::Same => {
                flush(&mut joined, &mut removed, &mut added);
                match joined.last_mut() {
                    Some((Change::Same, text)) => text.push_str(word),
                    _ => joined.push((Change::Same, (*word).into())),
                }
            }
        }
    }
    flush(&mut joined, &mut removed, &mut added);
    joined
}

/// Adds what has changed so far, and starts again.
fn flush(joined: &mut Vec<(Change, String)>, removed: &mut String, added: &mut String) {
    for (change, text) in [(Change::Removed, removed), (Change::Added, added)] {
        if !text.is_empty() {
            joined.push((change, std::mem::take(text)));
        }
    }
}

/// Keeps as many words as possible (longest common subsequence).
fn compare<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(Change, &'a str)> {
    let mut all = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    if a.len().saturating_mul(b.len()) <= MAX_CELLS {
        // How many words the texts have in common from each pair of positions on.
        let width = b.len() + 1;
        let mut common = vec![0u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * width + j] = if a[i] == b[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
        while i < a.len() && j < b.len() {
            if a[i] == b[j] {
                all.push((Change::Same, a[i]));
                (i, j) = (i + 1, j + 1);
            } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
                all.push((Change::Removed, a[i]));
                i += 1;
            } else {
                all.push((Change::Added, b[j]));
                j += 1;
            }
        }
    }
    all.extend(a[i..].iter().map(|word| (Change::Removed, *word)));
    all.extend(b[j..].iter().map(|word| (Change::Added, *word)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(before: &str, after: &str) -> String {
        let html = Diff::new(before, after).html().into_string();
        let html = html.strip_prefix("<div class=\"diff\">").unwrap();
        html.strip_suffix("</div>").unwrap().into()
    }

    #[test]
    fn marks_only_what_changes() {
        for (before, after, expected) in [
            ("", "", ""),
            ("same", "same", "same"),
            ("", "new", "<ins>new</ins>"),
            ("old", "", "<del>old</del>"),
            (
                "a red lamp",
                "a blue lamp",
                "a <del>red</del><ins>blue</ins> lamp",
            ),
            ("one three", "one two three", "one <ins>two </ins>three"),
            (
                "a red lamp",
                "a big desk",
                "a <del>red lamp</del><ins>big desk</ins>",
            ),
            ("<b>", "ñandú", "<del>&lt;b&gt;</del><ins>ñandú</ins>"),
        ] {
            assert_eq!(written(before, after), expected);
        }
    }

    #[test]
    fn both_texts_can_be_read_in_it() {
        let texts = ["a b\n\nc a", "b a  c\nd", " a\tb c c ", "", "\n"];
        for before in texts {
            for after in texts {
                let without = |change| {
                    let all = changes(before, after).into_iter();
                    let kept = all.filter(|(c, _)| *c != change).map(|(_, text)| text);
                    kept.collect::<String>()
                };
                assert_eq!(without(Change::Added), before);
                assert_eq!(without(Change::Removed), after);
            }
        }
        // Long texts too, although without so much detail.
        let (before, after) = ("a ".repeat(3000) + "x", "b ".repeat(3000) + "y");
        assert_eq!(changes(&before, &after).len(), 2);
    }
}

//! Code to read: where it comes from and its colors.

use zingy::prelude::*;

/// The function or type that starts with `start`, as it is written in the source. Its comments
/// come with it.
pub fn item(source: &str, start: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.trim_start().starts_with(start))?;
    let indent = lines[at].len() - lines[at].trim_start().len();
    let comment =
        |line: &&&str| line.trim_start().starts_with("//") || line.trim().starts_with('#');
    let first = at - lines[..at].iter().rev().take_while(comment).count();
    let close = format!("{}}}", " ".repeat(indent));
    let last = at + lines[at..].iter().position(|line| *line == close)?;
    Some(unindent(&lines[first..=last], indent))
}

/// What is inside a function.
pub fn body(source: &str, name: &str) -> Option<String> {
    let whole = item(source, &format!("pub fn {name}("))?;
    // Without the comments before it.
    let first = whole.lines().position(|line| line.starts_with("pub fn"))?;
    let lines: Vec<&str> = whole.lines().skip(first + 1).collect();
    Some(unindent(&lines[..lines.len() - 1], 4))
}

fn unindent(lines: &[&str], spaces: usize) -> String {
    let lines: Vec<_> = lines
        .iter()
        .map(|line| line.get(spaces..).unwrap_or(line.trim_start()))
        .collect();
    lines.join("\n")
}

pub fn rust(code: &str) -> Html {
    block(code, None, true)
}

pub fn plain(code: &str, title: &str) -> Html {
    block(code, Some(title), false)
}

/// Like a `CodeBlock`, whose button to copy works here too, but with colors and without
/// numbers.
fn block(code: &str, title: Option<&str>, colors: bool) -> Html {
    html! {
        figure."code-block source" {
            @if let Some(title) = title { figcaption { (title) } }
            button.button.neutral type="button" data-copied="Copied." { "Copy" }
            pre tabindex="0" role="region" aria-label=(title.unwrap_or("Code")) {
                code {
                    @if colors { @for (kind, text) in parts(code) {
                        @if kind.is_empty() { (text) } @else { span class=(kind) { (text) } }
                    } } @else { (code) }
                }
            }
        }
    }
}

/// How a method is called, with its name standing out.
pub fn signature(text: &str, name: &str) -> Html {
    let parts = parts(text.trim_start_matches("pub "));
    let named = parts.iter().position(|(_, part)| *part == name);
    html! {
        code.signature {
            @for (i, (kind, part)) in parts.iter().enumerate() {
                @if Some(i) == named { strong { (part) } } @else { span class=(kind) { (part) } }
            }
        }
    }
}

const KEYWORDS: [&str; 30] = [
    "as", "async", "await", "const", "else", "enum", "false", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static",
    "struct", "trait", "true", "c-type", "use", "while",
];

/// Cuts Rust into pieces, each with the class that colors it. It only has to look right.
fn parts(code: &str) -> Vec<(&'static str, &str)> {
    let mut parts = Vec::new();
    let mut rest = code;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while let Some(first) = rest.chars().next() {
        let (kind, length) = if rest.starts_with("//") {
            ("c-comment", rest.find('\n').unwrap_or(rest.len()))
        } else if first == '"' {
            ("c-string", string(rest))
        } else if word(first) {
            let length = rest.find(|c| !word(c)).unwrap_or(rest.len());
            let text = &rest[..length];
            let kind = if KEYWORDS.contains(&text) {
                "c-keyword"
            } else if first.is_ascii_digit() {
                "c-number"
            } else if rest[length..].starts_with('!') {
                "c-macro"
            } else if first.is_uppercase() {
                "c-type"
            } else {
                ""
            };
            (kind, length)
        } else {
            let next = |c: char| word(c) || c == '"' || c == '/';
            let skipped = first.len_utf8();
            let length = rest[skipped..].find(next).map(|at| at + skipped);
            ("", length.unwrap_or(rest.len()))
        };
        let (text, others) = rest.split_at(length);
        parts.push((kind, text));
        rest = others;
    }
    parts
}

/// Where the string at the beginning ends.
fn string(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_without_losing_anything() {
        let code = "// é\nlet a = f(\"\\\"x\", 1.5) / 2; html! { (Ñ::new()) }";
        let found = parts(code);
        assert_eq!(
            found.iter().map(|(_, text)| *text).collect::<String>(),
            code
        );
        for part in [
            ("c-comment", "// é"),
            ("c-keyword", "let"),
            ("c-string", "\"\\\"x\""),
            ("c-macro", "html"),
            ("c-type", "Ñ"),
        ] {
            assert!(found.contains(&part), "{part:?}");
        }
    }

    #[test]
    fn takes_a_function_out_of_its_file() {
        let source = "use a;\n\n/// Says hi.\npub fn hi() {\n    if a {\n        b()\n    }\n}\n";
        assert_eq!(body(source, "hi").unwrap(), "if a {\n    b()\n}");
        assert!(item(source, "pub fn hi(").unwrap().starts_with("/// Says"));
        assert_eq!(body(source, "h"), None);
    }
}

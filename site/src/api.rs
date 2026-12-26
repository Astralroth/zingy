//! The reference, read from the source of Zingy: it can't say anything else than the code.

use crate::code;
use std::sync::LazyLock;
use zingy::prelude::*;

/// Something public of Zingy.
pub struct Entry {
    pub name: String,
    /// `auth::` for what is in that module.
    pub path: &'static str,
    /// The feature of Zingy that it needs, if any.
    pub needs: Option<&'static str>,
    pub docs: String,
    /// How it is written, if it says something: an `enum`, a function or public fields.
    pub definition: Option<String>,
    pub methods: Vec<Method>,
}

pub struct Method {
    pub signature: String,
    pub docs: String,
}

impl Method {
    pub fn name(&self) -> &str {
        let rest = self
            .signature
            .split("fn ")
            .nth(1)
            .unwrap_or(&self.signature);
        rest.split(['(', '<']).next().unwrap_or(rest)
    }
}

macro_rules! sources {
    ($($file:literal),* $(,)?) => {
        [$(($file, include_str!(concat!("../../zingy/src/", $file, ".rs")))),*]
    };
}

const SOURCES: [(&str, &str); 53] = sources![
    "lib",
    "site",
    "hx",
    "live",
    "error",
    "language",
    "auth",
    "auth/shared",
    "client",
    "log",
    "fields",
    "database",
    "migrations",
    "testing",
    "accounts",
    "accounts/pages",
    "accounts/second_step",
    "jobs",
    "statements",
    "mail",
    "excel",
    "components/amounts",
    "components/autocomplete",
    "components/basics",
    "components/board",
    "components/calendar",
    "components/charts",
    "components/choosing",
    "components/content",
    "components/diagrams",
    "components/diff",
    "components/display",
    "components/entries",
    "components/exploring",
    "components/forms",
    "components/grids",
    "components/guidance",
    "components/guided",
    "components/heatmap",
    "components/inputs",
    "components/line_chart",
    "components/lists",
    "components/more_charts",
    "components/navigation",
    "components/people",
    "components/planning",
    "components/showing",
    "components/structure",
    "components/text",
    "components/typing",
    "components/wayfinding",
    "components/working",
    "components/writing",
];

/// In alphabetical order.
pub static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut all: Vec<_> = SOURCES
        .iter()
        .flat_map(|(file, source)| {
            let functions = matches!(*file, "lib" | "auth" | "fields" | "language");
            let path = match *file {
                "auth" | "auth/shared" => "auth::",
                "testing" => "testing::",
                _ => "",
            };
            let needs = match *file {
                "auth/shared" | "database" | "migrations" => {
                    Some("Needs the feature `postgres`, `mysql` or `sqlserver`.")
                }
                "accounts" | "accounts/pages" | "accounts/second_step" => {
                    Some("Needs the feature `accounts`, and `postgres`, `mysql` or `sqlserver`.")
                }
                "jobs" | "statements" => {
                    Some("Needs the feature `jobs`, and `postgres`, `mysql` or `sqlserver`.")
                }
                "mail" => Some("Needs the feature `mail`."),
                "excel" => Some("Needs the feature `excel`."),
                "testing" => Some("Needs the feature `testing`, only in `[dev-dependencies]`."),
                _ => None,
            };
            let mut entries = read(source, path, functions);
            entries.iter_mut().for_each(|entry| entry.needs = needs);
            entries
        })
        .collect();
    all.sort_by_key(|entry| entry.name.to_lowercase());
    all
});

pub fn find(name: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|entry| entry.name == name)
}

/// `KeyFigures` as `key-figures`.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_uppercase() && !slug.is_empty() {
            slug.push('-');
        }
        slug.push(if c == '_' {
            '-'
        } else {
            c.to_ascii_lowercase()
        });
    }
    slug
}

/// It relies on the format that `cargo fmt` leaves: what is public starts at the beginning of
/// the line, and the methods four spaces after it.
fn read(source: &str, path: &'static str, functions: bool) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut docs = Vec::new();
    // The one whose methods are being read.
    let mut current = None;
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        let text = line.trim_start();
        let method = line.starts_with("    pub ") && current.is_some();
        let kind = ["pub struct ", "pub enum ", "pub fn ", "pub async fn "]
            .into_iter()
            .find(|kind| line.starts_with(kind));
        if let Some(doc) = text.strip_prefix("///") {
            docs.push(doc.strip_prefix(' ').unwrap_or(doc));
            continue;
        } else if text.starts_with("#[") {
            let mut attribute = text.to_owned();
            while !attribute.ends_with(']')
                && let Some(line) = lines.next()
            {
                attribute.push_str(line.trim_start());
            }
            // The code of an example that needs a feature starts here, with another one for when
            // the feature is off.
            let doc = attribute.split_once("doc = \"").map(|(_, doc)| doc);
            if !attribute.starts_with("#[cfg_attr(not(")
                && doc.is_some_and(|doc| doc.starts_with("```"))
            {
                docs.push("```");
            }
            continue;
        } else if let Some(kind) = kind {
            let function = kind.ends_with("fn ");
            let name = line[kind.len()..]
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or_default();
            if !function || functions {
                let definition = match function {
                    true => Some(signature(line, &mut lines)),
                    false => definition(line, &mut lines),
                };
                entries.push(Entry {
                    name: name.into(),
                    path,
                    needs: None,
                    docs: docs.join("\n"),
                    definition,
                    methods: Vec::new(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("impl") {
            // Without the generics of `impl<'a>`.
            let generics = rest.strip_prefix('<').and_then(|r| r.split_once("> "));
            let name = generics
                .map_or(rest, |(_, after)| after)
                .trim_start()
                .split([' ', '<'])
                .next()
                .unwrap_or_default();
            current = entries.iter().position(|entry| entry.name == name);
            if line.contains(" for ") {
                current = None;
            }
        } else if line == "}" {
            current = None;
        } else if let Some(entry) = current.filter(|_| method) {
            entries[entry].methods.push(Method {
                signature: signature(text, &mut lines),
                docs: docs.join("\n"),
            });
        }
        docs.clear();
    }
    entries
}

/// Up to where the code starts.
fn signature<'a>(first: &'a str, lines: &mut impl Iterator<Item = &'a str>) -> String {
    let mut all = vec![first];
    while !all
        .last()
        .is_some_and(|line| line.ends_with(['{', ';', '}']))
    {
        let Some(line) = lines.next() else { break };
        all.push(line);
    }
    // Those that take several lines are inside something, except the first.
    let spaces = |line: &str| line.len() - line.trim_start().len();
    let extra = all.last().map_or(0, |last| spaces(last));
    let all: Vec<_> = all
        .iter()
        .map(|line| line.get(extra.min(spaces(line))..).unwrap_or(line))
        .collect();
    let all = all.join("\n");
    all.trim_end_matches(['{', ';']).trim_end().into()
}

/// The enums as they are, and the structs only if something in them is public.
fn definition<'a>(first: &'a str, lines: &mut impl Iterator<Item = &'a str>) -> Option<String> {
    if first.ends_with(';') || first.ends_with('}') {
        return first.contains("(pub ").then(|| first.into());
    }
    let inside: Vec<_> = lines.take_while(|line| *line != "}").collect();
    let is_enum = first.starts_with("pub enum");
    if !is_enum && !inside.iter().any(|line| line.starts_with("    pub ")) {
        return None;
    }
    let shown = inside.iter().filter(|line| {
        let text = line.trim_start();
        is_enum || text.starts_with("pub ") || text.starts_with("///")
    });
    let shown: Vec<_> = shown
        .filter(|line| !line.trim_start().starts_with("#["))
        .copied()
        .collect();
    Some(format!("{first}\n{}\n}}", shown.join("\n")))
}

/// The first sentence of some documentation.
pub fn summary(docs: &str) -> String {
    let first = docs
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .replace('\n', " ");
    match first.split_once(". ") {
        Some((sentence, _)) => format!("{sentence}."),
        None => first,
    }
}

/// Documentation of the source, with its paragraphs, lists, code and links.
pub fn docs(text: &str) -> Html {
    let mut blocks = Vec::new();
    // The code goes between lines of backticks.
    for (i, piece) in text.split("```").enumerate() {
        if i % 2 == 1 {
            // The first line says the kind of code. The ones that start with `#` are hidden, as
            // in Rustdoc.
            let lines = piece.lines().skip(1).filter(|line| {
                let line = line.trim_start();
                line != "#" && !line.starts_with("# ")
            });
            blocks.push(code::rust(lines.collect::<Vec<_>>().join("\n").trim()));
            continue;
        }
        for paragraph in piece.split("\n\n").map(str::trim).filter(|p| !p.is_empty()) {
            let paragraph = without_bold(paragraph);
            // A list can follow the sentence that presents it.
            let (before, items) = match paragraph.strip_prefix("- ") {
                Some(items) => ("", Some(items)),
                None => match paragraph.split_once("\n- ") {
                    Some((before, items)) => (before, Some(items)),
                    None => (paragraph.as_str(), None),
                },
            };
            blocks.push(html! {
                @if let Some(title) = before.strip_prefix("# ") {
                    p { strong { (title) } }
                } @else if !before.is_empty() {
                    p { (inline(before)) }
                }
                @if let Some(items) = items {
                    ul { @for item in items.split("\n- ") { li { (inline(item)) } } }
                }
            });
        }
    }
    html! { @for block in blocks { (block) } }
}

/// Without the `**` of what stands out, but with the ones that are inside `code`.
fn without_bold(text: &str) -> String {
    let pieces = text.split('`').enumerate();
    let pieces: Vec<_> = pieces
        .map(|(i, piece)| match i % 2 {
            0 => piece.replace("**", ""),
            _ => piece.into(),
        })
        .collect();
    pieces.join("`")
}

/// `code`, and [`Name`] or [`Name`](path) as a link to its reference.
pub fn inline(text: &str) -> Html {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('`') {
        let Some((name, after)) = after.split_once('`') else {
            break;
        };
        let linked = before.ends_with('[') && after.starts_with(']');
        let before = if linked {
            &before[..before.len() - 1]
        } else {
            before
        };
        pieces.push(html! { (before) });
        rest = after;
        if linked {
            rest = &rest[1..];
            if let Some(path) = rest.strip_prefix('(') {
                rest = path.split_once(')').map_or("", |(_, others)| others);
            }
        }
        let owner = name.split("::").next().unwrap_or(name);
        pieces.push(match find(owner).filter(|_| linked) {
            Some(entry) => html! { a href={ "/api/" (slug(&entry.name)) } { code { (name) } } },
            None => html! { code { (name) } },
        });
    }
    html! { @for piece in pieces { (piece) } (rest) }
}

/// Everything that an entry has. `docs` is `false` if the page already has them.
pub fn reference(entry: &Entry, with_docs: bool) -> Html {
    html! {
        section.api {
            // An example in the same page can have the plain name.
            h2 id={ "api-" (slug(&entry.name)) } { code { (entry.path) (entry.name) } }
            @if with_docs { (docs(&entry.docs)) }
            @if let Some(needs) = entry.needs { p { (inline(needs)) } }
            @if let Some(definition) = &entry.definition { (code::rust(definition)) }
            @if !entry.methods.is_empty() {
                dl {
                    @for method in &entry.methods {
                        dt { (code::signature(&method.signature, method.name())) }
                        dd { (docs(&method.docs)) }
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
    fn reads_what_is_public() {
        let source = "/// A lamp.\n///\n/// See [`Tone`](x).\n#[derive(Clone)]\npub struct Lamp {\n    on: bool,\n}\n\n\
                      impl Lamp {\n    pub fn new(\n        on: bool,\n    ) -> Self {\n        x\n    }\n    \
                      /// Turns it on.\n    pub fn on(mut self) -> Self {\n        self\n    }\n    \
                      pub(super) fn html(&self) {}\n    fn hidden() {}\n}\n\nimpl Default for Lamp {\n    pub fn no() {}\n}\n\
                      pub enum State {\n    /// Off.\n    Off,\n}\npub fn free() {}\n";
        let found = read(source, "", false);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].docs, "A lamp.\n\nSee [`Tone`](x).");
        assert!(found[0].definition.is_none());
        let methods: Vec<_> = found[0]
            .methods
            .iter()
            .map(|m| m.signature.as_str())
            .collect();
        assert_eq!(
            methods,
            [
                "pub fn new(\n    on: bool,\n) -> Self",
                "pub fn on(mut self) -> Self"
            ]
        );
        assert_eq!(found[0].methods[1].docs, "Turns it on.");
        assert!(found[1].definition.as_ref().unwrap().contains("Off,\n}"));
        assert_eq!(read(source, "", true).len(), 3);
    }

    #[test]
    fn shows_documentation_as_rustdoc() {
        let text = "Some **bold** and `**`:\n- one\n- two\n\n# Panics\n\n```no_run\n# hidden\n#[derive]\n```";
        let html = docs(text).into_string();
        assert!(html.starts_with("<p>Some bold and <code>**</code>:</p><ul><li>one</li>"));
        assert!(html.contains("<p><strong>Panics</strong></p>"));
        assert!(!html.contains("no_run") && !html.contains("hidden") && html.contains("derive"));
        let source = "pub struct Ask<'a> {}\nimpl<'a> Ask<'a> {\n    pub fn send(self) {}\n}\n";
        assert_eq!(read(source, "", false)[0].methods.len(), 1);
    }

    #[test]
    fn links_to_other_types() {
        let html = inline("A [`Tone`](super::Tone), a [`Self::x`] and `[a]`.").into_string();
        assert!(
            html.contains(
                "A <a href=\"/api/tone\"><code>Tone</code></a>, a <code>Self::x</code> and"
            )
        );
        assert!(html.ends_with("<code>[a]</code>."));
    }

    /// Otherwise, the page shows the code as text, and the text as code.
    #[test]
    fn closes_the_code_of_every_example() {
        for entry in ENTRIES.iter() {
            let methods = entry.methods.iter().map(|method| &method.docs);
            for docs in methods.chain([&entry.docs]) {
                assert_eq!(docs.matches("```").count() % 2, 0, "{}: {docs}", entry.name);
            }
        }
        let accounts = docs(&find("Accounts").unwrap().docs).into_string();
        assert!(!accounts.contains("# use zingy"), "{accounts}");
    }

    /// If a file is added, it must be here too.
    #[test]
    fn reads_every_file() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../zingy/src/components");
        for file in std::fs::read_dir(folder).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            let name = format!("components/{}", name.trim_end_matches(".rs"));
            let known = SOURCES.iter().any(|(file, _)| *file == name);
            assert!(known || name == "components/mod", "{name}");
        }
    }
}

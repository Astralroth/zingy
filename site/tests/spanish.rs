//! Every component in Spanish. It has a file of its own because the language is one for the whole
//! process, and there is only one test in it.

// A program has no library: these are its own files.
#[allow(dead_code)]
#[path = "../src/api.rs"]
mod api;
#[allow(dead_code)]
#[path = "../src/catalog.rs"]
mod catalog;
#[allow(dead_code)]
#[path = "../src/code.rs"]
mod code;
#[path = "../src/examples/mod.rs"]
mod examples;

use std::collections::BTreeSet;
use zingy::{Language, set_language};

/// What people read or hear: the texts, and the attributes with some words.
fn said(html: &str) -> BTreeSet<String> {
    let clean = |text: &str| text.trim().replace("&quot;", "\"").replace("&amp;", "&");
    let mut found = BTreeSet::new();
    for piece in html.split('<').skip(1) {
        let (tag, text) = piece.split_once('>').expect("a tag has an end");
        found.insert(clean(text));
        // In a tag, what is between quotes comes after each odd one.
        let mut parts = tag.split('"');
        while let (Some(name), Some(value)) = (parts.next(), parts.next()) {
            let name = name.trim().trim_end_matches('=');
            let of_a_text = [
                "aria-label",
                "title",
                "placeholder",
                "alt",
                "aria-valuetext",
            ];
            // zingy.js takes its texts from `data-`, except this one, with names of fields.
            let of_a_script = name.starts_with("data-") && name != "data-clear";
            if of_a_text.contains(&name) || of_a_script {
                found.insert(clean(value));
            }
        }
    }
    found.retain(|text| text.contains(|c: char| c.is_alphabetic()));
    found
}

/// The texts that are the same in both languages have to come from the example. If one doesn't,
/// the component has it only in English.
#[test]
fn every_component_speaks_spanish() {
    let same = ["Normal", "Total", "UTC"];
    let source = [
        include_str!("../src/examples/actions.rs"),
        include_str!("../src/examples/charts.rs"),
        include_str!("../src/examples/choosing.rs"),
        include_str!("../src/examples/content.rs"),
        include_str!("../src/examples/dates.rs"),
        include_str!("../src/examples/fields.rs"),
        include_str!("../src/examples/forms.rs"),
        include_str!("../src/examples/lists.rs"),
        include_str!("../src/examples/messages.rs"),
        include_str!("../src/examples/structure.rs"),
    ]
    .concat();
    let (mut missing, mut changed) = (Vec::new(), 0);
    for (_, component) in catalog::all() {
        let draw = |language| {
            set_language(language);
            said(&(component.example)().into_string())
        };
        let (english, spanish) = (draw(Language::English), draw(Language::Spanish));
        changed += english.difference(&spanish).count();
        for text in english.intersection(&spanish) {
            // A component joins texts, such as "North: 42 (47%)". Two letters are initials.
            let pieces = text.split(|c: char| !c.is_alphabetic() && c != ' ' && c != '\'');
            let mut pieces = pieces.map(str::trim).filter(|piece| piece.len() > 2);
            if pieces.any(|piece| !same.contains(&piece) && !source.contains(piece)) {
                missing.push(format!("{}: {text}", component.name));
            }
        }
    }
    set_language(Language::English);
    assert!(
        missing.is_empty(),
        "only in English:\n{}",
        missing.join("\n")
    );
    assert!(changed > 100, "{changed}");
}

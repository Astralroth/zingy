use std::sync::atomic::{AtomicBool, Ordering};

/// The one of the texts that Zingy writes. See [`set_language`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Language {
    #[default]
    English,
    Spanish,
}

/// Only two for now, so that one bit is enough.
static SPANISH: AtomicBool = AtomicBool::new(false);

/// Chooses the language of everything that Zingy says: the texts that each component has by
/// default, the errors of the forms, the pages of the accounts and their emails, and the dates.
/// It is one for the whole application.
///
/// Call it once, first of all in `main`: what was created before keeps its texts.
///
/// ```
/// use zingy::{Language, Site, prelude::*};
///
/// zingy::set_language(Language::Spanish);
/// let page = Site::new("Tareas").page("Hoy", "/", SearchBox::new("/find", "#list").to_html());
/// let page = page.into_string();
/// assert!(page.contains("<html lang=\"es\"") && page.contains("placeholder=\"Buscar\""));
/// ```
///
/// What you give to a component is always yours: neither its texts nor
/// [`Site::lang`](crate::Site::lang) change. The log, and the errors for whoever programs, stay
/// in English.
pub fn set_language(language: Language) {
    SPANISH.store(language == Language::Spanish, Ordering::Relaxed);
}

/// The one of the application. If some day each request has its own, only this changes.
pub(crate) fn language() -> Language {
    #[cfg(test)]
    if let Some(language) = tests::HERE.get() {
        return language;
    }
    if SPANISH.load(Ordering::Relaxed) {
        Language::Spanish
    } else {
        Language::English
    }
}

/// Every text that Zingy says goes through here, with its two versions together.
pub(crate) fn say<T>(english: T, spanish: T) -> T {
    match language() {
        Language::English => english,
        Language::Spanish => spanish,
    }
}

/// A number with its decimals, as it is written in the language.
pub(crate) fn decimal(number: String) -> String {
    say(number.clone(), number.replace('.', ","))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::components::{Calendar, FileItem, FileList, Gantt, Gauge, MaskedField};
    use maud::{ToHtml, html};
    use std::cell::Cell;

    thread_local! {
        pub(super) static HERE: Cell<Option<Language>> = const { Cell::new(None) };
    }

    /// Another language only for this test, since the others run at the same time. It ends when
    /// it is dropped. Each `#[tokio::test]` stays in its thread.
    #[must_use]
    pub(crate) struct Here(());

    pub(crate) fn in_spanish() -> Here {
        HERE.set(Some(Language::Spanish));
        Here(())
    }

    impl Drop for Here {
        fn drop(&mut self) {
            HERE.set(None);
        }
    }

    /// The end of a text between quotes, given what follows the first one.
    fn end_of_text(code: &str) -> usize {
        let mut escaped = false;
        let end = code.find(|c| {
            let end = c == '"' && !escaped;
            escaped = c == '\\' && !escaped;
            end
        });
        end.expect("the text has an end")
    }

    /// The texts of some code for people, as far as it can be seen, that aren't inside a `say`.
    fn without_translation(code: &str) -> Vec<&str> {
        let (mut found, mut at, mut inside) = (Vec::new(), 0, None);
        while let Some(next) = code[at..].find(['"', '(', ')', '\'']) {
            let before = &code[..at + next];
            at += next + 1;
            match (&code[at - 1..at], &mut inside) {
                ("'", _) => {
                    // A letter, such as '"' or '('. Otherwise, it is a lifetime.
                    let letter = code[at..].char_indices().nth(1);
                    if let Some((end, '\'')) = letter {
                        at += end + 1;
                    }
                }
                ("(", Some(depth)) => *depth += 1,
                ("(", None) if before.ends_with("say") => inside = Some(1),
                (")", Some(1)) => inside = None,
                (")", Some(depth)) => *depth -= 1,
                ("\"", _) => {
                    let text = &code[at..at + end_of_text(&code[at..])];
                    at += text.len() + 1;
                    let mut letters = text.chars().skip_while(|c| !c.is_alphabetic());
                    let is_sentence = letters.next().is_some_and(char::is_uppercase)
                        && letters.next().is_some_and(char::is_lowercase);
                    // By where it is: a default, or an attribute that is read.
                    let after = [
                        ".into()",
                        ".to_owned()",
                        ".to_string()",
                        "].map(Into::into)",
                    ];
                    let is_default = after.iter().any(|end| code[at..].starts_with(end));
                    let read = ["aria-label=", "title=", "placeholder=", "alt="];
                    let is_read = read.iter().any(|name| before.ends_with(name));
                    let words = text.contains(|c: char| c.is_alphabetic());
                    if inside.is_none() && words && (is_sentence || is_default || is_read) {
                        found.push(text);
                    }
                }
                _ => {}
            }
        }
        found
    }

    #[test]
    fn finds_what_has_no_translation() {
        let code = r#"a: say("One", "Uno").into(), b: "(two)".into(), c: say(["Three"], ["Tres"]),
            d: ["four", "five"].map(Into::into), e: '"', f: "Six \"6\"", p.muted title="seven" { "x" }"#;
        let expected = ["(two)", "five", "Six \\\"6\\\"", "seven"];
        assert_eq!(without_translation(code), expected);
    }

    /// Whoever adds a text has to say it in both languages. The site checks it too, with what
    /// each component draws.
    #[test]
    fn every_text_has_its_translation() {
        // What isn't for people.
        let others = [
            // Names for CSS, htmx and the browser.
            "numeric",
            "none",
            "find ol",
            "Control+K",
            " (Ctrl+K)",
            // Formats of Excel, which it writes in this way in every language.
            "yyyy-mm-dd",
            "yyyy-mm-dd hh:mm",
            // For the log, and for whoever programs.
            "unknown account",
            "Fields",
            "Excel",
        ];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let components = std::fs::read_dir(folder.join("components")).unwrap();
        let mut files: Vec<_> = components.map(|file| file.unwrap().path()).collect();
        let more = [
            "site.rs",
            "error.rs",
            "fields.rs",
            "accounts/pages.rs",
            "excel.rs",
        ];
        files.extend(more.map(|file| folder.join(file)));
        assert!(files.len() > 30);
        let mut missing = Vec::new();
        for file in files {
            let code = std::fs::read_to_string(&file).unwrap().replace('\r', "");
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
            let lines = code.lines().filter(|l| !l.trim_start().starts_with("//"));
            let code = lines.collect::<Vec<_>>().join("\n");
            let found = without_translation(&code).into_iter();
            let found = found.filter(|text| !others.contains(text));
            missing.extend(found.map(|text| format!("{}: {text}", file.display())));
        }
        assert!(missing.is_empty(), "without `say`:\n{}", missing.join("\n"));
    }

    #[test]
    fn writes_dates_and_numbers() {
        let draw = || {
            let month = Calendar::new(2026, 12).to_html().into_string();
            let plan = Gantt::new("P").task("A", "2026-12-22", "2027-01-02", Some(50));
            let files = FileList::new().file(FileItem::new("a", "/a", 1_300_000));
            let gauge = Gauge::new("G", 1.5).range(0.5, 9.5);
            let more = html! { (plan) (files) (gauge) (MaskedField::new("m", "M", "##-@")) };
            month + &more.into_string()
        };
        let english = draw();
        for text in [
            "<h2 aria-live=\"polite\">December 2026</h2>",
            "<th scope=\"col\">Mon</th>",
            "22 Dec 2026 – 2 Jan 2027, 50%",
            "1.2 MB",
            ">1.5</text>",
            "Such as 12-A",
        ] {
            assert!(english.contains(text), "{text}");
        }
        {
            let _spanish = in_spanish();
            let spanish = draw();
            for text in [
                "<h2 aria-live=\"polite\">Diciembre de 2026</h2>",
                "<th scope=\"col\">Lun</th>",
                "22 dic 2026 – 2 ene 2027, 50%",
                "1,2 MB",
                ">1,5</text>",
                // For the browser, numbers always have a point.
                "aria-valuenow=\"1.5\"",
                "Por ejemplo, 12-A",
            ] {
                assert!(spanish.contains(text), "{text}");
            }
        }
        assert_eq!(draw(), english);
    }
}

//! The first page.

use crate::{
    catalog, code, examples,
    guide::{self, REPOSITORY},
    page, snippets,
};
use zingy::prelude::*;

pub fn landing() -> Html {
    let count = catalog::all().count();
    let site = page::site().description(
        "A Rust library to make web applications drawn on the server, with Axum, Maud and htmx.",
    );
    let hero = format!(
        "{}\n\n{}",
        code::item(snippets::SOURCE, "pub fn tasks()").expect("it is in snippets.rs"),
        code::item(snippets::SOURCE, "pub async fn add_task(").expect("it is in snippets.rs"),
    );
    let piece = snippets::stock(11).into_string();
    let snippet = |start| code::item(snippets::SOURCE, start).expect("it is in snippets.rs");
    let content = html! {
        div.landing {
            section.hero {
                p { "Zingy draws every page on the server and changes only the part that needs it. You write Rust: " (count) " components, typed htmx and no JavaScript of your own." }
                div.row {
                    a.button href="/docs/start" { "Start" }
                    a.button href="/components" { "See the components" }
                }
                div.show {
                    (code::rust(&hero))
                    div.result aria-label="What the code draws" role="group" { (snippets::tasks()) }
                }
            }
            section.how {
                h2 { "What happens in a click" }
                p.lead { "There is no state to keep in the browser, and nothing to keep in step with the server." }
                ol {
                    li { h3 { "The page says what to ask for" } (code::rust(&snippet("pub fn click()"))) }
                    li { h3 { "A function answers with HTML" } (code::rust(&format!("{}\n\n{}", snippet("pub async fn check_stock()"), snippet("pub fn stock(")))) }
                    li {
                        h3 { "Only that piece changes" }
                        (code::plain(&piece, "All that travels"))
                        (page::example(snippets::click()))
                    }
                }
            }
            section {
                h2 { "The pieces that every application ends up needing" }
                p.lead { "Everything here works: press it. With the keyboard, on a phone, in light and in dark." }
                div.pieces {
                    (piece_of("KeyFigures", "wide", examples::charts::key_figures()))
                    div.stack {
                        (piece_of("TagsField", "", examples::fields::tags_field()))
                        (piece_of("Slider", "", examples::choosing::slider()))
                    }
                    div.stack {
                        (piece_of("Donut", "", examples::charts::donut()))
                        (piece_of("Rating", "", examples::choosing::rating()))
                    }
                    (piece_of("Schedule", "wide", examples::dates::schedule()))
                    (piece_of("ScatterChart", "wide", examples::charts::scatter_chart()))
                    div.stack {
                        (piece_of("SortableList", "", examples::choosing::sortable_list()))
                        (piece_of("AvatarGroup", "", examples::content::avatar_group()))
                    }
                }
                p { a href="/components" { "See all " (count) } }
            }
            section {
                h2 { "Your database, not ours" }
                p.lead { "Zingy works with any one, and the queries are yours. This is the same application in three: only the queries change, and all of them are tested against the real database." }
                (guide::queries())
                p { a href="/docs/databases" { "How the examples are made" } }
            }
            section {
                h2 { "Already taken care of" }
                dl.care {
                    div { dt { "Errors in forms" } dd { "They come back next to their field, with what was typed." } }
                    div { dt { "Other people's changes" } dd { "Lists reload by themselves in every page that is open." } }
                    div { dt { "Requests from other sites" } dd { "Rejected, along with any script written inside the page." } }
                    div { dt { "Your language" } dd { "Every text can be changed. Dates and money follow whoever is looking." } }
                }
            }
            section.closing {
                h2 { "Start with a single file" }
                p { "A list of tasks, with its form and its errors, in about a hundred lines. One command creates it." }
                div.row {
                    a.button href="/docs/start" { "Write your first application" }
                    a href=(REPOSITORY) { "See the source" }
                }
            }
            (page::footer())
        }
    };
    site.page(
        "Web applications in Rust, without WebAssembly",
        "/",
        content,
    )
}

fn piece_of(name: &str, class: &str, content: Html) -> Html {
    let url = format!("/components/{}", crate::api::slug(name));
    html! {
        article class={ "piece " (class) } {
            h3 { a href=(url) { (name) } }
            (content)
        }
    }
}

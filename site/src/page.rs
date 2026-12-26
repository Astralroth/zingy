//! What the pages of this site share.

use crate::{
    api,
    catalog::{self, Component, Group},
    code,
    guide::{CHAPTERS, REPOSITORY},
};
use zingy::prelude::*;

pub fn site() -> Site {
    Site::new("Zingy")
        .link("Guide", "/docs")
        .link("Components", "/components")
        .link("API", "/api")
        .quick_search("/find")
        .stylesheet("/site.css")
        .account(html! {
            a href=(REPOSITORY) { "GitHub" }
            (ThemeButton::new())
        })
}

pub fn footer() -> Html {
    html! {
        footer.foot {
            p { "This site is made with Zingy. What you read about each component comes from its source." }
            p {
                a href=(REPOSITORY) { "GitHub" } " · "
                a href="https://crates.io/crates/zingy" { "crates.io" } " · "
                a href={ (REPOSITORY) "/blob/main/ROADMAP.md" } { "What comes next" } " · "
                a href={ (REPOSITORY) "/blob/main/CONTRIBUTING.md" } { "Take part" } " · "
                "MIT or Apache 2.0"
            }
        }
    }
}

/// `current` is what the menu marks, and `open` the group whose components it lists.
pub fn with_menu(
    title: &str,
    section: &str,
    current: &str,
    open: Option<&Group>,
    description: &str,
    content: Html,
) -> Html {
    let guide = |nav: SideNav| {
        let nav = nav.group("Guide");
        CHAPTERS.iter().fold(nav, |nav, c| nav.link(c.title, c.url))
    };
    let groups = |nav: SideNav| {
        let nav = nav.group("Components");
        catalog::GROUPS.iter().fold(nav, |nav, group| {
            let count = group.components.len() as u64;
            nav.counted_link(group.title, group.url(), count)
        })
    };
    // What is being read goes first.
    let nav = open
        .into_iter()
        .fold(SideNav::new("Documentation"), |nav, group| {
            let nav = nav.group(group.title);
            let link = |nav: SideNav, c: &Component| nav.link(c.name, c.url());
            group.components.iter().fold(nav, link)
        });
    let nav = match section {
        "/docs" => groups(guide(nav)),
        _ => guide(groups(nav)),
    };
    let nav = nav.current(current).content(html! { (content) (footer()) });
    let site = site().description(description);
    site.page(title, section, nav.to_html())
}

/// Something that works, in a frame.
pub fn example(content: Html) -> Html {
    html! { div.example { (content) } }
}

/// Links to what comes before and after.
pub fn near(before: Option<(String, String)>, after: Option<(String, String)>) -> Html {
    html! {
        nav.near aria-label="Before and after" {
            @if let Some((title, url)) = before { a href=(url) { span.muted { "Before" } " " (title) } }
            @if let Some((title, url)) = after { a.after href=(url) { span.muted { "Next" } " " (title) } }
        }
    }
}

/// The components of a group, with what each one is.
fn cards(components: &[Component]) -> Html {
    html! {
        ul.catalog {
            @for c in components {
                li { a href=(c.url()) { strong { (c.name) } span { (plain(&c.summary())) } } }
            }
        }
    }
}

/// Without the marks of code and links.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("`](") {
        out.push_str(before);
        rest = after.split_once(')').map_or("", |(_, others)| others);
    }
    (out + rest).replace(['`', '[', ']'], "")
}

pub fn components() -> Html {
    let count = catalog::all().count();
    let summary = format!("The {count} components of Zingy, each with an example that works.");
    with_menu(
        "Components",
        "/components",
        "/components",
        None,
        &summary,
        html! {
            p.lead { "All " (count) " of them, each with an example that works, its code and everything it can do. Ctrl+K finds one by its name." }
            @for group in catalog::GROUPS.iter() { h2 id=(group.slug) { (group.title) } (cards(&group.components)) }
        },
    )
}

pub fn group(group: &Group) -> Html {
    let url = group.url();
    let summary = format!("Components of Zingy: {}.", group.title.to_lowercase());
    with_menu(
        group.title,
        "/components",
        &url,
        Some(group),
        &summary,
        cards(&group.components),
    )
}

pub fn component(group: &Group, component: &Component) -> Html {
    let all: Vec<_> = catalog::all().collect();
    let at = all.iter().position(|(_, c)| c.name == component.name);
    let near_one = |step: isize| {
        let (_, c) = all.get(at?.checked_add_signed(step)?)?;
        Some((c.name.to_string(), c.url()))
    };
    let summary = plain(&component.summary());
    let own = api::find(component.name);
    with_menu(
        component.name,
        "/components",
        &component.url(),
        Some(group),
        &summary,
        html! {
            div.lead { @if let Some(entry) = own { (api::docs(&entry.docs)) } }
            section aria-labelledby="example" { h2.unseen id="example" { "Example" } (example((component.example)())) (code::rust(&component.code)) }
            @if let Some(entry) = own { (api::reference(entry, false)) }
            @for name in component.related {
                @if let Some(entry) = api::find(name) { (api::reference(entry, true)) }
            }
            (near(near_one(-1), near_one(1)))
        },
    )
}

pub fn api_index() -> Html {
    with_menu(
        "API",
        "/api",
        "/api",
        None,
        "Everything public in Zingy, in alphabetical order.",
        html! {
            p.lead { "Everything public, in alphabetical order. It is read from the source, so it always says what the code does." }
            ul.index {
                @for entry in api::ENTRIES.iter() {
                    li {
                        a href={ "/api/" (api::slug(&entry.name)) } { code { (entry.path) (entry.name) } }
                        " " span.muted { (plain(&api::summary(&entry.docs))) }
                    }
                }
            }
        },
    )
}

pub fn api_entry(entry: &api::Entry) -> Html {
    let example = catalog::all()
        .find(|(_, c)| c.name == entry.name || c.related.contains(&entry.name.as_str()));
    let summary = plain(&api::summary(&entry.docs));
    with_menu(
        &entry.name,
        "/api",
        "/api",
        None,
        &summary,
        html! {
            @if let Some((_, c)) = example {
                p.lead { "See it working in " a href=(c.url()) { (c.name) } "." }
            }
            (api::reference(entry, true))
        },
    )
}

pub fn missing() -> Html {
    site().page(
        "There is nothing here",
        "",
        html! {
            p { "The links inside the examples go to pages that your application would have. This site doesn't." }
            p { a href="/components" { "See the components" } }
        },
    )
}

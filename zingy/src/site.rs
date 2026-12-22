use crate::assets::{STARTED, VERSION};
use maud::{DOCTYPE, Html, html};

// No `eval`, no attribute inheritance, and 422 and 429 display the form with its errors.
const HTMX_CONFIG: &str = r#"{"allowEval":false,"includeIndicatorStyles":false,"disableInheritance":true,"historyCacheSize":0,"refreshOnHistoryMiss":true,"responseHandling":[{"code":"204","swap":false},{"code":"[23]..","swap":true},{"code":"422|429","swap":true},{"code":"[45]..","swap":false,"error":true}]}"#;

/// Application name and menu, shared by every page.
#[derive(Clone, Debug)]
pub struct Site {
    name: String,
    lang: String,
    links: Vec<(String, String)>,
    account: Option<Html>,
    cancel: String,
    menu: String,
}

impl Site {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            lang: "en".into(),
            links: Vec::new(),
            account: None,
            cancel: "Cancel".into(),
            menu: "Menu".into(),
        }
    }

    /// Language of the content, such as `es`. Defaults to `en`.
    pub fn lang(mut self, code: impl Into<String>) -> Self {
        self.lang = code.into();
        self
    }

    pub fn link(mut self, text: impl Into<String>, url: impl Into<String>) -> Self {
        self.links.push((text.into(), url.into()));
        self
    }

    /// Content at the end of the top bar, such as the user's name and a sign-out button.
    pub fn account(mut self, content: Html) -> Self {
        self.account = Some(content);
        self
    }

    /// Text of the button that opens the menu on small screens.
    pub fn menu_text(mut self, text: impl Into<String>) -> Self {
        self.menu = text.into();
        self
    }

    /// Text of the button that cancels what [`Hx::confirm`](crate::Hx::confirm) asks.
    pub fn cancel_text(mut self, text: impl Into<String>) -> Self {
        self.cancel = text.into();
        self
    }

    /// Whole page. `active` is the menu URL marked as current.
    pub fn page(&self, title: &str, active: &str, content: Html) -> Html {
        let v = VERSION.as_str();
        html! {
            (DOCTYPE)
            html lang=(self.lang) {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    meta name="htmx-config" content=(HTMX_CONFIG);
                    title { (title) " · " (self.name) }
                    link rel="icon" href="data:,";
                    // Without `defer`: it goes before anything is drawn.
                    script src={ "/_zingy/theme.js?v=" (v) } {}
                    link rel="stylesheet" href={ "/_zingy/zingy.css?v=" (v) };
                    script src={ "/_zingy/htmx.js?v=" (v) } defer {}
                    script src={ "/_zingy/zingy.js?v=" (v) } defer {}
                    @if STARTED.is_some() { script src={ "/_zingy/reload.js?v=" (v) } defer {} }
                }
                body {
                    header.topbar {
                        a.brand href="/" { (self.name) }
                        @if !self.links.is_empty() {
                            button.button.neutral.open-menu type="button" aria-controls="main-menu" aria-expanded="false" { (self.menu) }
                        }
                        div id="main-menu" {
                            nav aria-label="Main" {
                                @for (text, url) in &self.links {
                                    a href=(url) aria-current=[(url == active).then_some("page")] { (text) }
                                }
                            }
                            @if let Some(account) = &self.account { div.account { (account) } }
                        }
                    }
                    main { h1 { (title) } (content) }
                    div id="modal" {}
                    dialog id="confirm" role="alertdialog" aria-labelledby="confirm-question" {
                        p id="confirm-question" {}
                        form.actions method="dialog" {
                            button.button.neutral value="" { (self.cancel) }
                            button value="ok" {}
                        }
                    }
                    div id="toasts" popover="manual" role="status" aria-live="polite" {}
                }
            }
        }
    }
}

use crate::assets::{STARTED, VERSION};
use crate::components::{Autocomplete, Banner};
use crate::language::{Language, language, say};
use maud::{DOCTYPE, Html, html};

// No `eval`, no attribute inheritance, no `style` copied from what is replaced, such as an open menu
// (the security policy blocks it), and 422 and 429 display the form with its errors.
const HTMX_CONFIG: &str = r#"{"allowEval":false,"includeIndicatorStyles":false,"disableInheritance":true,"historyCacheSize":0,"refreshOnHistoryMiss":true,"attributesToSettle":["class","width","height"],"responseHandling":[{"code":"204","swap":false},{"code":"[23]..","swap":true},{"code":"422|429","swap":true},{"code":"[45]..","swap":false,"error":true}]}"#;

/// What appears when an action fails.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ErrorTexts {
    pub forbidden: String,
    /// What it acts on isn't there any more.
    pub missing: String,
    /// It may have been done, only too late to answer.
    pub busy: String,
    /// Any other error of the server.
    pub failed: String,
    /// The server can't be reached.
    pub offline: String,
}

impl Default for ErrorTexts {
    fn default() -> Self {
        Self {
            forbidden: say(
                "You don't have permission to do that.",
                "No tienes permiso para hacer eso.",
            )
            .into(),
            missing: say("That item no longer exists.", "Ese elemento ya no existe.").into(),
            busy: say(
                "The server is taking too long. Check whether it was done before trying again.",
                "El servidor está tardando demasiado. Comprueba si se hizo antes de volver a \
                 intentarlo.",
            )
            .into(),
            failed: say(
                "The action could not be completed.",
                "No se pudo completar la acción.",
            )
            .into(),
            offline: say(
                "Can't reach the server.",
                "No hay conexión con el servidor.",
            )
            .into(),
        }
    }
}

/// Application name and menu, shared by every page.
#[derive(Clone, Debug)]
pub struct Site {
    name: String,
    lang: String,
    links: Vec<(String, String)>,
    account: Option<Html>,
    banner: Option<Banner>,
    description: Option<String>,
    styles: Vec<String>,
    cancel: String,
    discard: [String; 2],
    menu: String,
    live: Option<String>,
    search: Option<String>,
    search_text: String,
    skip: String,
    errors: ErrorTexts,
}

impl Site {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            lang: say("en", "es").into(),
            links: Vec::new(),
            account: None,
            banner: None,
            description: None,
            styles: Vec::new(),
            cancel: say("Cancel", "Cancelar").into(),
            discard: [
                say(
                    "What you typed will be lost.",
                    "Se perderá lo que escribiste.",
                )
                .into(),
                say("Close without saving", "Cerrar sin guardar").into(),
            ],
            menu: say("Menu", "Menú").into(),
            live: None,
            search: None,
            search_text: say("Go to…", "Ir a…").into(),
            skip: say("Skip to the content", "Saltar al contenido").into(),
            errors: ErrorTexts::default(),
        }
    }

    /// Language of the content, such as `es`. Defaults to the one of
    /// [`set_language`](crate::set_language), which is `en` if it isn't called.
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

    /// Notice above the title of every page.
    pub fn banner(mut self, banner: Banner) -> Self {
        self.banner = Some(banner);
        self
    }

    /// What search engines and shared links say about the page.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Address of a style sheet of your own. It goes after the one of Zingy, so it can change
    /// its colors, typeface and spacing: they are variables, such as `--primary`, and
    /// `examples/theme.css` has them all. It can be called several times.
    pub fn stylesheet(mut self, url: impl Into<String>) -> Self {
        self.styles.push(url.into());
        self
    }

    /// Address that answers [`Live::listen`](crate::Live::listen).
    pub fn live(mut self, url: impl Into<String>) -> Self {
        self.live = Some(url.into());
        self
    }

    /// Adds a search that opens with Ctrl+K from any page. Like the one of an
    /// [`Autocomplete`](crate::components::Autocomplete), `url` receives the text as `q` and answers with
    /// [`Options`](crate::components::Options), whose value is the address to open.
    pub fn quick_search(mut self, url: impl Into<String>) -> Self {
        self.search = Some(url.into());
        self
    }

    /// Name of [`Self::quick_search`].
    pub fn quick_search_text(mut self, text: impl Into<String>) -> Self {
        self.search_text = text.into();
        self
    }

    /// Text of the button that opens the menu on small screens.
    pub fn menu_text(mut self, text: impl Into<String>) -> Self {
        self.menu = text.into();
        self
    }

    /// Text of the link that lets the keyboard skip the menu.
    pub fn skip_text(mut self, text: impl Into<String>) -> Self {
        self.skip = text.into();
        self
    }

    /// Text of the button that cancels what [`Hx::confirm`](crate::Hx::confirm) asks.
    pub fn cancel_text(mut self, text: impl Into<String>) -> Self {
        self.cancel = text.into();
        self
    }

    /// What is asked before closing a modal with changes, and the button to go on.
    pub fn discard_texts(mut self, text: impl Into<String>, button: impl Into<String>) -> Self {
        self.discard = [text.into(), button.into()];
        self
    }

    /// What appears when an action fails.
    pub fn error_texts(mut self, texts: ErrorTexts) -> Self {
        self.errors = texts;
        self
    }

    /// For the emails of the accounts.
    #[cfg(feature = "accounts")]
    // Without emails, nobody uses it.
    #[allow(dead_code)]
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// The same one for whoever hasn't signed in: without what only the others can use.
    #[cfg(feature = "accounts")]
    // Without a database, nobody uses it.
    #[allow(dead_code)]
    pub(crate) fn for_visitors(&self) -> Self {
        Self {
            links: Vec::new(),
            account: None,
            live: None,
            search: None,
            ..self.clone()
        }
    }

    /// Whole page. `active` is the menu URL marked as current.
    pub fn page(&self, title: &str, active: &str, content: Html) -> Html {
        let v = VERSION.as_str();
        html! {
            (DOCTYPE)
            // zingy.js writes the dates in it. Without it, in the language of whoever is looking.
            html lang=(self.lang) data-language=[(language() == Language::Spanish).then_some("es")] {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width, initial-scale=1";
                    meta name="htmx-config" content=(HTMX_CONFIG);
                    @if let Some(url) = &self.live { meta name="zingy-live" content=(url); }
                    title { (title) " · " (self.name) }
                    @if let Some(text) = &self.description {
                        meta name="description" content=(text);
                    }
                    link rel="icon" href="data:,";
                    // Without `defer`: it goes before anything is drawn.
                    script src={ "/_zingy/theme.js?v=" (v) } {}
                    link rel="stylesheet" href={ "/_zingy/zingy.css?v=" (v) };
                    @for url in &self.styles { link rel="stylesheet" href=(url); }
                    script src={ "/_zingy/htmx.js?v=" (v) } defer {}
                    script src={ "/_zingy/zingy.js?v=" (v) } defer {}
                    @if STARTED.is_some() { script src={ "/_zingy/reload.js?v=" (v) } defer {} }
                }
                body {
                    a."button neutral skip" href="#content" { (self.skip) }
                    header.topbar {
                        a.brand href="/" { (self.name) }
                        @if !self.links.is_empty() || self.account.is_some() || self.search.is_some() {
                            button.button.neutral.open-menu type="button" aria-controls="main-menu" aria-expanded="false" { (self.menu) }
                        }
                        div id="main-menu" {
                            nav aria-label=(say("Main", "Principal")) {
                                @for (text, url) in &self.links {
                                    a href=(url) aria-current=[(url == active).then_some("page")] { (text) }
                                }
                            }
                            @if self.search.is_some() {
                                button.button.neutral.open-search type="button" aria-label=(self.search_text)
                                    title={ (self.search_text) " (Ctrl+K)" } aria-keyshortcuts="Control+K" {
                                    svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" {
                                        path d="M11 11l4 4M12.5 7a5.5 5.5 0 1 1-11 0a5.5 5.5 0 0 1 11 0" {}
                                    }
                                }
                            }
                            @if let Some(account) = &self.account { div.account { (account) } }
                        }
                    }
                    @if let Some(banner) = &self.banner { (banner) }
                    main id="content" tabindex="-1" { h1 { (title) } (content) }
                    div id="modal" {}
                    @if let Some(url) = &self.search {
                        dialog id="quick-search" aria-label=(self.search_text) {
                            (Autocomplete::new("go", &self.search_text, url).id("quick-search"))
                        }
                    }
                    dialog id="confirm" role="alertdialog" aria-labelledby="confirm-question"
                        data-discard=(self.discard[0]) data-discard-button=(self.discard[1]) {
                        p id="confirm-question" {}
                        form.actions method="dialog" {
                            button.button.neutral value="" { (self.cancel) }
                            button value="ok" {}
                        }
                    }
                    div id="toasts" popover="manual" role="status" aria-live="polite"
                        data-forbidden=(self.errors.forbidden) data-missing=(self.errors.missing)
                        data-busy=(self.errors.busy) data-failed=(self.errors.failed)
                        data-offline=(self.errors.offline) {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Tone;

    #[test]
    fn small_screens_always_reach_the_account() {
        let page = |site: Site| site.page("T", "/", html! {}).into_string();
        assert!(!page(Site::new("A")).contains("open-menu"));
        assert!(page(Site::new("A").link("B", "/b")).contains("open-menu"));
        assert!(page(Site::new("A").account(html! { "Ana" })).contains("open-menu"));
    }

    #[test]
    fn the_banner_goes_above_the_title() {
        let banner = Banner::new("Closed tomorrow", Tone::Warning);
        let page = Site::new("A").banner(banner).page("T", "/", html! {});
        let page = page.into_string();
        assert!(page.find("Closed tomorrow").unwrap() < page.find("<main").unwrap());
    }

    #[test]
    fn own_styles_go_after_the_ones_of_zingy() {
        let site = Site::new("A").stylesheet("/own.css").description("\"Hi\"");
        let page = site.page("T", "/", html! {}).into_string();
        assert!(page.find("zingy.css").unwrap() < page.find("href=\"/own.css\"").unwrap());
        assert!(page.contains("name=\"description\" content=\"&quot;Hi&quot;\""));
    }

    #[test]
    fn translates_the_errors() {
        let texts = ErrorTexts {
            offline: "Sin conexión".into(),
            ..ErrorTexts::default()
        };
        let page = Site::new("A").error_texts(texts).page("T", "/", html! {});
        assert!(page.into_string().contains("data-offline=\"Sin conexión\""));
    }
}

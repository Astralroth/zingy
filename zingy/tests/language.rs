//! It has a file of its own because the language is one for the whole process, and the tests of
//! a file share it. For the same reason, there is only one test.

use axum::{body::to_bytes, response::IntoResponse};
use zingy::{Language, prelude::*, set_language};

#[tokio::test]
async fn speaks_the_language_of_the_application() {
    let page = |site: Site| site.page("T", "/", html! {}).into_string();
    let table = || Table::new(["A"]).to_html().into_string();
    let error = async || {
        let body = WebError::NotFound.into_response().into_body();
        String::from_utf8(to_bytes(body, 1000).await.unwrap().into()).unwrap()
    };
    let wrong = || {
        let fields = |f: &mut Fields| f.add(Field::new("n", "N").required(), "");
        let form = Fields::read([("n", "")], fields).unwrap_err();
        form.errors().next().unwrap().1.to_owned()
    };

    // As always, if nobody chooses.
    let own = Site::new("A").lang("pt").menu_text("Cardápio");
    let before = page(Site::new("A"));
    assert!(before.contains("<html lang=\"en\">") && before.contains("aria-label=\"Main\""));
    assert!(table().contains("No data") && wrong() == "Fill in this field.");
    assert_eq!(error().await, "Not found");

    set_language(Language::Spanish);
    let spanish = page(Site::new("A").link("B", "/b"));
    assert!(spanish.contains("<html lang=\"es\" data-language=\"es\">"));
    for text in ["Principal", "Menú", "Saltar al contenido", "Cancelar"] {
        assert!(spanish.contains(text), "{text}");
    }
    assert!(spanish.contains("data-offline=\"No hay conexión con el servidor.\""));
    assert!(table().contains("Sin datos") && wrong() == "Completa este campo.");
    assert_eq!(error().await, "No encontrado");

    // What the application gives is the same, given before or after.
    let after = Site::new("A").lang("pt").menu_text("Cardápio");
    for site in [own, after] {
        let page = page(site.link("B", "/b"));
        assert!(page.contains("lang=\"pt\"") && page.contains(">Cardápio<"));
    }
    let table = Table::new(["A"]).empty_text("Nothing yet").to_html();
    assert!(table.into_string().contains("Nothing yet"));

    set_language(Language::English);
    assert_eq!(page(Site::new("A")), before);
}

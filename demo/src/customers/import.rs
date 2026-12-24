//! Adding many customers at once, pasted from a spreadsheet.

use super::{done, fields};
use crate::{
    AppState,
    data::{Customer, User},
};
use axum::{
    Extension, Form,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use std::collections::HashSet;
use zingy::prelude::*;

const MAX_LINES: usize = 500;
/// With more, whoever reads them would get lost.
const MAX_ERRORS: usize = 8;

#[derive(Deserialize)]
pub struct Pasted {
    #[serde(default)]
    text: String,
}

fn form_view(text: &str, error: Option<String>) -> Html {
    let hx = Hx::post("/customers/import").target("#modal");
    let fields = html! {
        p { "Copy two columns from Excel, the name and the email, and paste them here. Up to " (MAX_LINES) " at once." }
        (TextArea::new("text", "Customers").value(text).error(error))
        p.muted { "The ones whose email is already in the list are left out." }
    };
    let form = HxForm::new(hx, fields).save_text("Import");
    Modal::new("Import customers", form.to_html()).to_html()
}

pub async fn new() -> Html {
    form_view("", None)
}

/// Name and email of each line, without repeated emails, or what is wrong with them.
fn read(text: &str) -> Result<Vec<(String, String)>, String> {
    let lines: Vec<_> = (1..)
        .zip(text.lines())
        .filter(|(_, line)| !line.trim().is_empty())
        .collect();
    let (mut customers, mut errors) = (Vec::new(), Vec::new());
    let mut emails = HashSet::new();
    for (i, (number, line)) in lines.into_iter().enumerate() {
        // Excel copies with tabs. The rest, for what comes from a CSV file.
        let separator = ['\t', ';', ','].into_iter().find(|c| line.contains(*c));
        // From the end: a name can have commas.
        let parts = separator.and_then(|c| line.rsplit_once(c));
        let Some((name, email)) = parts else {
            errors.push(format!("Line {number}: it needs a name and an email."));
            continue;
        };
        let clean = |part: &str| part.trim().trim_matches('"').to_owned();
        let (name, email) = (clean(name), clean(email));
        let title = ["email", "e-mail", "mail", "correo"];
        if i == 0 && title.contains(&email.to_lowercase().as_str()) {
            continue;
        }
        if name.contains('\t') {
            errors.push(format!("Line {number}: it has more than two columns."));
            continue;
        }
        let sent = [("name", name), ("email", email)];
        match Fields::read(sent, |f| fields(f, &Customer::default())) {
            Err(form) => {
                let wrong = form.errors().next().map_or("", |(_, text)| text);
                errors.push(format!("Line {number}: {wrong}"));
            }
            Ok((c, _)) => {
                if emails.insert(c.email.to_lowercase()) {
                    customers.push((c.name, c.email));
                }
            }
        }
    }
    if errors.len() > MAX_ERRORS {
        let more = errors.len() - MAX_ERRORS;
        errors.truncate(MAX_ERRORS);
        errors.push(format!("And {more} more."));
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    match customers.len() {
        0 => Err("Paste at least one customer.".into()),
        1..=MAX_LINES => Ok(customers),
        n => Err(format!("There are {n}. Import up to {MAX_LINES} at once.")),
    }
}

/// All or none: with an error, nothing is saved.
pub async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Form(Pasted { text }): Form<Pasted>,
) -> Result<Response, WebError> {
    let customers = match read(&text) {
        Ok(customers) => customers,
        Err(error) => {
            let form = form_view(&text, Some(error));
            return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
        }
    };
    let added = state.db.import_customers(&customers).await?;
    let skipped = customers.len() - added;
    if added > 0 {
        let text = format!("Imported customers: {added}");
        state.record(&me, &text).await;
    }
    let mut text = format!("Customers added: {added}.");
    if skipped > 0 {
        text += &format!(" Already in the list: {skipped}.");
    }
    Ok(done(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_spreadsheets_copy() {
        let ana = ("Ana".to_owned(), "ana@example.com".to_owned());
        for text in [
            "Ana\tana@example.com",
            "Name\tEmail\r\nAna\tana@example.com\r\n\r\n",
            "\"Ana\";\"ana@example.com\"",
            "Ana, ana@example.com\nAnother Ana, ANA@example.com",
        ] {
            assert_eq!(read(text).unwrap(), std::slice::from_ref(&ana), "{text}");
        }
        let commas = read("Rojas, Ana,ana@example.com").unwrap();
        assert_eq!(commas[0].0, "Rojas, Ana");
    }

    #[test]
    fn says_which_lines_are_wrong() {
        let errors = read("Ana\tana@example.com\n\nLuis\nEva\tx\nA\tB\tc@example.com").unwrap_err();
        let lines: Vec<_> = errors.lines().map(|l| &l[..7]).collect();
        assert_eq!(lines, ["Line 3:", "Line 4:", "Line 5:"]);
        assert!(
            read(&"x\n".repeat(20))
                .unwrap_err()
                .ends_with("And 12 more.")
        );
        assert!(read(" \n").is_err());
        let many = (0..501).map(|n| format!("A\t{n}@example.com\n"));
        assert!(read(&many.collect::<String>()).unwrap_err().contains("501"));
    }
}

# Changes

## Next

- The scripts and styles are sent compressed to the browsers that accept it, without needing a proxy: 62 KB instead of 234.
- Everything that Zingy says in Spanish, with `zingy::set_language(Language::Spanish)` at the start of `main`: components, errors, the pages and emails of the accounts, Excel files and dates. Without it, nothing changes.
- Colors, typeface, text size, spacing, page width and corners change from one short file: copy `examples/theme.css` and add it with `Site::stylesheet`. Without it, everything looks as before.
- With high contrast, the charts keep the colors of the system even if the application has its own.
- Excel files, with the feature `excel`: `Excel` makes one with typed columns (`Cell`) and answers with it as a download. What people write is never a formula, and there is a limit of rows.

## 0.3.0

To upgrade, write `zingy = "0.3"` in `Cargo.toml`. Nothing has been removed or has changed its signature, but `AccountTexts` has new texts: end yours with `..Default::default()`.

- Emails through your mail server, with `Mailer` and the feature `mail`. `Mailer::job` sends them with `Jobs`, which tries again if the server fails.
- `Accounts::emails` sends the links to choose a password by email, and adds the page `/forgot` for whoever has forgotten theirs. Without it, `Accounts` works as before.
- After sending a form with its button, the keyboard goes on from there instead of going back to the start of the page.
- A link pressed in a list, such as the one of another page, also works if the list reloads by itself at that moment.

## 0.2.0

To upgrade, write `zingy = "0.2"` in `Cargo.toml`. Nothing has been removed or has changed its signature.

- Links to the site, where every component can be tried, and to the command that creates a project.
- Forms declared once, with `Fields` and `FormTexts`, which are also in the prelude, and `valid_email`.
- Migrations for PostgreSQL, MySQL and SQL Server, with the features `postgres`, `mysql` and `sqlserver`.
- Accounts, sessions and the pages to sign in, with `Accounts` and the feature `accounts`.
- Work in the background that survives a restart, with `Jobs` and the feature `jobs`.
- On Linux and macOS, `serve` also closes in order when systemd or Docker ask it to, and not only with Ctrl+C. The requests being answered finish first.
- Tests of your own application, with `zingy::testing` and the feature `testing`.
- A cookie of another program with accents no longer hides the one of the session.
- `required_text` and `min_length` in `Field` and `TextArea`, `TextArea::required` and `Checkbox::error`.

## 0.1.0

The first version.

# Changes

## 0.6.0

To upgrade, write `zingy = "0.6"` in `Cargo.toml`. No name has been removed. Two things can need a change of yours, both below: if you write the texts or `MailSettings` with braces, and if you have a `match` on `WebError`, `Tone` or `ComparedValue`. The database stays the same.

- The types with texts (`AccountTexts`, `SecondStepTexts`, `FormTexts` and `ErrorTexts`) and `MailSettings` can no longer be written with braces. Begin with the usual ones and change yours, and from now on a new text won't need a change of yours: `let mut texts = AccountTexts::default(); texts.sign_in = "Log in".into();`. For `MailSettings`, `from_env` or `read`.
- A `match` on `WebError`, `Tone` or `ComparedValue` needs a `_`, for the ones that may come.
- What the versions 1.x will promise is written in `docs/versions.md`.

## 0.5.0

To upgrade, write `zingy = "0.5"` in `Cargo.toml`. Nothing has been removed or has changed its signature. Two things can need a change of yours: if you write all the texts of `AccountTexts` or `SecondStepTexts`, and if you use HTTP/2 without a proxy. Both are below. While you update several copies one by one, an older one leaves the new emails for the others.

- With `Accounts::emails`, each person is told by email, in case it wasn't them, when their password changes, when their second step is turned on, turned off or removed, and when someone signs in with one of their recovery codes. `AccountTexts` has two more texts and `SecondStepTexts` eight: if you write all of them, finish with `..AccountTexts::default()` and `..SecondStepTexts::default()`.
- Figures for whatever watches the application, such as Prometheus: `Metrics` counts the requests, how long they take, the errors and the connections of the database, and `gauge` adds yours. Only whoever has the token can read them.
- `serve` closes the connections that say nothing: 30 seconds for the first request, 3 minutes between one and the next, and one without anything new in the middle of a file. Before, they stayed open forever, and closing the application waited for them. It only speaks HTTP/1.1, also if your application turns on the feature `http2` of Axum.

## 0.4.0

To upgrade, write `zingy = "0.4"` in `Cargo.toml`. Nothing has been removed or has changed its signature. With `Accounts`, `prepare` updates its tables: see the second step.

- Everything that Zingy says in Spanish, with `zingy::set_language(Language::Spanish)` at the start of `main`: components, errors, the pages and emails of the accounts, Excel files and dates. Without it, nothing changes.
- Colors, typeface, text size, spacing, page width and corners change from one short file: copy `examples/theme.css` and add it with `Site::stylesheet`. Without it, everything looks as before.
- Excel files, with the feature `excel`: `Excel` makes one with typed columns (`Cell`) and answers with it as a download. What people write is never a formula, and there is a limit of rows.
- A second step to sign in, with an authenticator app: `Accounts::second_step(SecondStep::optional())`, or `SecondStep::required(["admin"])` for some roles. With recovery codes, and `Accounts::remove_second_step` for whoever loses everything. Without it, `Accounts` works as before, but `prepare` creates three tables and adds the column `verified` to `zingy_sessions`.
- Several copies of the application at once: `Live::shared` takes what someone changes to the pages open in the others, through PostgreSQL, MySQL or SQL Server, and `Accounts::share_limits` counts the attempts to sign in of all of them together. For your own limits, `auth::SharedAttempts`. Without them, nothing changes.
- The scripts and styles are sent compressed to the browsers that accept it, without needing a proxy: 62 KB instead of 234.
- With the high contrast of Windows, the current page, the selected tab, the option chosen with the arrows, unread notices and what is loading can be told apart.
- With high contrast, the charts keep the colors of the system even if the application has its own.
- Screen readers also get the messages that appear while a window is open.
- Closing a window that came back with errors gives the focus back to the button that opened it, and closing an `Alert` no longer loses it.
- Whoever asks the browser for larger letters gets them in all the text. If your application sets a size above 16px on `html`, its text grows too.
- The switch doesn't slide for whoever asks for less movement, and the hours of `Schedule` aren't cut with more space between letters.
- While the copies are updated one by one, browsers no longer keep the scripts and styles of one version as if they were of another.
- Fixed: a menu left open closes when a phone is turned.
- Fixed: a slider, the counter of a text and the limits of two dates agree with what the browser fills in after going back or reloading.
- Fixed: with a finger, the page behind a window no longer moves.
- Fixed: replacing a list whose menu had been opened no longer breaks the security policy.
- Fixed: on paper, heatmaps and chosen options keep their colors, charts aren't cut between pages, and the lines of `Schedule` no longer appear over the first page.
- Fixed: with high contrast, the current step of `Steps` is told apart in every typeface.
- Fixed: in Firefox and Safari, reloading a page no longer leaves an `Autocomplete` empty but sending what had been chosen before.
- Fixed: in Firefox, the next step of a `Wizard` gets the focus, and what `TagsField` says after adding several at once isn't deleted.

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

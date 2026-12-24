# Changes

## 0.2.0

- Links to the site, where every component can be tried, and to the command that creates a project.
- Forms declared once, with `Fields` and `FormTexts`.
- Migrations for PostgreSQL, MySQL and SQL Server, with the features `postgres`, `mysql` and `sqlserver`.
- Accounts, sessions and the pages to sign in, with `Accounts` and the feature `accounts`.
- Work in the background that survives a restart, with `Jobs` and the feature `jobs`.
- On Linux, `serve` also closes in order when systemd or Docker ask it to, and not only with Ctrl+C.
- Tests of your own application, with `zingy::testing` and the feature `testing`.
- `required_text` and `min_length` in `Field` and `TextArea`, `TextArea::required` and `Checkbox::error`.

## 0.1.0

The first version.

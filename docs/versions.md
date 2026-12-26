# What each version promises

## Until 1.0

A version 0.x can break something of the one before. [Its list of changes](../zingy/CHANGELOG.md) says
what, and how to change yours. One that only changes the last number, such as 0.5.1, breaks nothing.

## From 1.0

It is already decided, and it counts once 1.0 is published.

An application that compiles and works with a version 1.x goes on doing so with the next ones, without
changing it. That includes:

- Every public name, what it receives and what it returns.
- What is kept in the database: `prepare` updates the tables without losing anything, and the
  version before goes on working with them, so that copies can be updated one by one.
- The variables of `MailSettings::from_env`, and the addresses of the pages of `Accounts`.

These can change in any version, and aren't a break:

- How something looks, its texts, and the HTML and the classes inside of a component. To change how it
  looks, use the variables of [theme.css](../zingy/examples/theme.css).
- Something new, such as a component, an option, a text or a kind of `WebError`.
- What was a mistake or a security problem. The list of changes says so.
- The oldest Rust that works, up to a version of six months before.

Something that is going to be removed is first marked as `deprecated`, with what to use instead, and it isn't
removed until 2.0.

`cargo semver-checks` compares the public names with those of the last version before publishing, and
stops it if something breaks and the number doesn't say so. It doesn't see what a change does, only
the names: the rest is up to the tests.

## The packages that Zingy uses

Some appear in the code of the applications: if they change in an incompatible way, so does Zingy.

| Package | Where it appears | When it changes |
|---|---|---|
| axum | Routes, requests and answers | A new main version of Zingy |
| Maud | `Html` and `html!` | A new main version of Zingy |
| sqlx, for PostgreSQL and MySQL | The pool in `Database::from` | Another feature next to the one there is, without removing it |
| mssql-rs, for SQL Server | The pool in `Database::from` | The same |
| htmx | Inside of Zingy, and in the attributes that someone writes by hand | 1.x stays in htmx 2 |

The rest, such as those of passwords, emails or Excel, don't appear: they change without anybody noticing.

`chrono` has had no maintenance since September 2026. Zingy doesn't use it: it comes with `mssql-rs`, only
for SQL Server, and the demo uses it for its dates. It has no known problem of security, so the
library waits for what `mssql-rs` does.

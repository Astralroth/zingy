# Contributing

Problems and ideas are welcome as issues. For a security problem, see
[SECURITY.md](SECURITY.md).

Before writing something large, open an issue to agree on it. [ROADMAP.md](ROADMAP.md) has what
comes next and what isn't planned. New components need a screen that uses them.

## Preparing it

You need a stable Rust, 1.100 or later to match what is checked, and nothing else: without a
database, the demo keeps its data in memory. On Linux, also the OpenSSL headers (`libssl-dev` on
Debian and Ubuntu) and `pkg-config`.

```sh
cargo dev                  # http://127.0.0.1:3000, and starts again after each change
```

## Before sending a change

```sh
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p demo -- --ignored    # only if it touches the data: needs the three databases
```

If it changes something public of the library, this says what breaks for whoever already uses it. Avoid it, or
write it in `zingy/CHANGELOG.md` with what they have to change:

```sh
cargo install --locked cargo-semver-checks
cargo semver-checks check-release -p zingy --all-features --release-type minor
```

[docs/versions.md](docs/versions.md) explains what counts. GitHub runs the tests all again on Linux, databases included, and the tests on Windows. If you only
have one of the databases, add `sql_server`, `postgres` or `mysql` at the end to run its own.

What the scripts do is checked in a real browser, with Node 20 or later. The first time,
`npm ci` and `npx playwright install chromium`, in the folder `browser/`. Then:

```sh
cd browser
npm test                           # builds the site and the demo, and starts them by itself
npm test -- site/lists.js          # only one file
npm test -- --headed --workers 1   # to see it
```

It uses the ports 3040, 3041 and 3043, and the data only exists in memory. With another Chromium, put
its path in `BROWSER_PATH`. With `BROWSER_NAME=firefox` or `webkit`, after
`npx playwright install firefox webkit`, the same tests run in the others.

With `TEST_PG_PASSWORD`, it also checks the pages of `zingy::Accounts`, on port 3042 and in a
PostgreSQL on this computer: it deletes and creates the database `zingy_browser_accounts`. Without
it, they aren't checked.

Every component page goes through axe in light and dark. Don't exclude a rule: fix the component, or
prove that axe is wrong and write why. What only a color, a background or a shadow says needs
something else in `@media (forced-colors: active)`, and its line in `browser/site/seeing.js`. This
doesn't replace a screen reader.

A new component needs an example in `site/src/examples/` and its line in `site/src/catalog.rs`. The
site takes the rest from the comments of its source, and a test fails if one is missing. If the
example asks for something, `site/src/answers.rs` answers it, and its line in `answers` of
`site/src/export.rs` makes it work in the published site too, which is only files.

`cargo-zingy/template/main.rs` is a copy of `zingy/examples/tasks.rs`: a test fails if they differ.

What changes in one database changes in the others: each has its queries in `demo/src/data/` and
its migrations in `demo/migrations/`, and all of them pass the same checks.

## How it is written

- Code, comments, interface and documentation are in English, in plain words.
- The simplest thing that works. A new dependency needs a good reason.
- No WebAssembly, and no inline scripts or styles: the security policy blocks them.
- What the server can do, it does. The scripts in `zingy.js` only add to a page that already
  makes sense.
- Everything can be used with the keyboard and on a phone 360 pixels wide, in light and dark.
- Built-in texts can be changed, so that they can be translated.
- A migration that has already run is never edited: add another.
- Comments say why, not what.

## A new component

1. Its file or its place in `zingy/src/components/`, and its lines in `mod.rs`.
2. Tests next to it, including that it escapes what people write.
3. An example in the demo, at `/components`, and another in `docs/components.md`, which is
   built with the tests.
4. Its name in the tables of `README.md`.

[docs/new-screen.md](docs/new-screen.md) explains how to add a screen to the demo.

## License

What you contribute is under the same terms as Zingy: MIT or Apache 2.0, as
[README.md](README.md#license) says.

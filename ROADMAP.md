# Roadmap

What comes next, in order. There are no dates: each stage is finished when everything under
"Done when" is true. New components are no longer the priority: there are over a hundred, and
what is missing is proof that they work everywhere and an easy way for others to use them.

Zingy is public, and its applications will be able to use SQL Server, MySQL or PostgreSQL.

## Today

- The library: components, typed htmx attributes, forms declared once, live updates, accounts
  and sessions, security headers, migrations and work in the background for the three databases, emails, Excel
  files, Spanish and English, and tools to test an application, without WebAssembly.
- The demo: requests, customers, users with three roles, emails, attached files, calendar, board
  and summary, with its data in memory, in SQL Server, in PostgreSQL or in MySQL.
- `cargo dev`, guides to start a project and to add a screen, and files to deploy behind Caddy,
  nginx or IIS.

## 1. Proven (0.1)

What is already written, tested where it will be used.

- [x] Run every check on GitHub after each push: format, Clippy, tests on Windows and Linux, and
      the SQL Server tests.
- [x] A license, before making the repository public: MIT or Apache 2.0.
- [x] How to report a security problem, and how to contribute.
- [ ] Install it from scratch on a real server, Windows or Linux, following only
      `deploy/README.md`, and correct whatever it doesn't say. Rehearsed in containers with Ubuntu
      24.04, systemd, PostgreSQL, Caddy and nginx.
- [x] Live updates through a proxy, with two people at once: nginx and Caddy. IIS is missing.
- [x] Compress what is sent: the library its scripts and styles, and the proxy the pages. IIS is
      missing.
- [ ] Emails through a real mail server.
- [ ] Restore a backup on another computer. Done with PostgreSQL, between containers.
- [ ] Firefox, Safari and a real phone: signing with a finger, dragging and printing.
      Tried with an emulated phone, and the browser tests also pass with Playwright's Firefox and
      WebKit, which aren't the ones that people have.
- [ ] Say which versions of each browser it needs, after checking them.
- [x] What a machine can check of accessibility: axe on the components and main pages, only the
      keyboard, emulated high contrast, less movement, zoom and text spacing. What a screen
      reader is given, only with Chromium.
- [ ] A person with a screen reader and with the high contrast of a real Windows, starting with
      forms, tables, menus and dialogs.
- [x] Browser tests for what the scripts do, in `browser/`, also with a finger, on paper and with the
      exported site. Only Chromium is required so far.

**Done when** the demo runs on a server, someone else has used it for a week and every push is
checked without anybody remembering to.

## 2. Easy to adopt (0.2)

So that a second application doesn't begin by copying the demo.

- [x] A command that creates a project: `cargo zingy new`.
- [x] In that command, the database you choose.
- [x] In that command, sign-in.
- [x] PostgreSQL in the demo, besides SQL Server, with the same tests.
- [x] The same small application in SQL Server, PostgreSQL and MySQL, in `examples/`.
- [x] A site with the guide, an example of each component and the API, in `site/`.
- [x] Put the site on the internet, in GitHub Pages.
- [x] MySQL in the whole demo, with its own migrations and the same tests.
- [x] Accounts and sessions in the library, for the three databases.
- [x] Emails in the library, optional, also for the links to choose a password.
- [x] Move from the demo to the library the Excel files, also optional.
- [x] Texts in Spanish and English chosen in a single place, instead of one by one in each
      component.
- [x] A page per component, with its example, its code and its options.
- [x] Colors, spacing and typeface that can be changed from one short file.
- [ ] A list of changes per version, and the oldest version of Rust that works.

**Done when** a second real application is built on Zingy without copying files from the demo.

## 3. Safer and larger (0.3)

- [x] A second step to sign in, with an authenticator app, optional or required for some roles.
- [x] Tell people by email when their password changes, their second step is turned on, turned off or
      removed, or a recovery code is used.
- [ ] Permissions finer than the three roles, if a real application needs them.
- [x] Several copies of the application at once: live updates and the limit on attempts can be shared
      through the database.
- [x] The demo with several copies: its link of the first account, its limits and its live updates
      are in the database.
- [x] Emails that survive a restart: in a database, they wait there until they are sent.
- [x] Load tests, with the numbers published in `docs/performance.md`. The tool is in `load/`.
- [x] Close the connections that say nothing, for whoever uses Zingy without a proxy in front.
- [x] Figures for monitoring, besides `/health`: response times, errors and connections in use.
- [ ] Scripts and styles by parts, so that a page only loads those of its components. Measured: all of
      them are 63 KB compressed, downloaded once per version. On a slow phone, without them the first page
      would come 0.3 seconds sooner, and the next ones no sooner. It isn't worth it for now.
- [ ] A security review by someone who hasn't written the code. `docs/security-review.md` is their map.

**Done when** it holds the expected load on two copies, and the review has nothing serious left.

## 4. Stable (1.0)

- [x] Go through every public name. All the components stay, also the ones that no screen of the demo uses
      yet: from 1.0, all of them are part of the promise.
- [x] Promise that a 1.x version never breaks what already works. It is in `docs/versions.md`, it counts
      from 1.0, and nothing is published if its number doesn't say that it breaks something.
- [x] Publish it on crates.io.
- [x] Decide what to do about `mssql-rs`, axum, Maud and htmx when they change version, and about
      `chrono`, which is no longer maintained. It is in `docs/versions.md` too.

**Done when** two applications have been in use for months and updating them takes minutes.

## Not planned

- WebAssembly. Interaction is htmx and a little JavaScript.
- Pages drawn in the browser, or that work offline.
- More components without a screen that needs them.
- Scanning attached files for viruses. They are always sent as a download, except pictures.

## To decide

| Question | What it changes |
|---|---|
| Windows or Linux for the first server, and which proxy? | What stage 1 tests first |

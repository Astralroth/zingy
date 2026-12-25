# cargo-zingy

Creates web applications made with [Zingy](https://astralroth.github.io/zingy/): pages drawn on the
server with Axum, Maud and htmx, without WebAssembly.

```sh
cargo install cargo-zingy
cargo zingy new tasks
cd tasks
cargo run
```

Open http://localhost:3000. It is a list of tasks in a hundred lines, with its form and its errors,
for you to change into what you need. There is no database: the tasks are gone when it closes.

Your colors, typeface and spacing go in `src/theme.css`, which has a line for each thing that can be
changed.

## With a database

```sh
cargo zingy new tasks --database postgres    # or mysql, or sqlserver
```

Create an empty database, and write how to reach it in the file `.env` of the project, which Git
ignores. The table creates itself. The queries are together in `src/tasks.rs`, and use `sqlx` for
PostgreSQL and MySQL, and Microsoft's `mssql-rs` for SQL Server. On Linux they need the headers of
OpenSSL: `libssl-dev` and `pkg-config` in Debian and Ubuntu.

It is tested with PostgreSQL 18, MySQL 8.4 and SQL Server 2022.

## With people who sign in

```sh
cargo zingy new tasks --database postgres --accounts
```

It also needs the database, to keep the accounts. The first time, it writes a link in the terminal
to create yours, which is an administrator. In the page *People*, administrators add the others,
give them a link to choose their password and decide who can sign in. Everybody who signs in shares
the tasks.

In `.env`, `ADDRESS` is where people open the application, for those links. With a mail server in the
`SMTP_*` settings, they are sent by email; without it, the page shows them.

## How it does it

It creates the project with `cargo new`, so the name follows the same rules, and it never writes in
a folder that already exists.

## License

Under the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT),
whichever you prefer. What it creates is yours, without conditions.

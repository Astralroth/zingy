# Starting a project

To try things out, or for an application that has little to do with the demo. If it needs
attached files, it is quicker to copy the demo and remove what is left over.

```sh
cargo install cargo-zingy    # only the first time
cargo zingy new tasks
cd tasks
cargo run
```

It is a list of tasks in a hundred lines:

- `page` answers with the whole page, inside `Site`.
- `add` and `finish` answer only with the part that changes, `#tasks`, which is the `target` of
  the form and of the buttons.
- With an error, `add` answers 422 and the form, with the message next to the field.
- `zingy::serve` adds the styles, the scripts, the protection against requests from other sites
  and the log. To see the log, start `tracing_subscriber`, as the demo does.

## Your colors and typeface

`src/theme.css` has the variables that give the look, each with its value inside a comment. Take out
of it the ones that you want to change, write yours and start it again. The guide has
[two examples](https://astralroth.github.io/zingy/docs/theme).

## With a database

```sh
cargo zingy new tasks --database postgres    # or mysql, or sqlserver
```

Create an empty database and write how to reach it in `.env`, which Git ignores. The table creates
itself. The page is the same, and the queries are in `src/tasks.rs`.

## With people who sign in

```sh
cargo zingy new tasks --database postgres --accounts
```

It needs a database, to keep the accounts. When it starts, it writes a link to create the first one,
which is an administrator. The page to add the others is in `src/people.rs`, and what each role can
open, in `routes`, in `src/main.rs`. Before others use it, write in `ADDRESS`, in `.env`, where they
open it: the links to choose a password begin with it.

Those links go by email if the `SMTP_*` settings of `.env` have a mail server. Otherwise, the page
shows each one to the administrator, who delivers it.

## Without the command

1. Create it:

   ```sh
   cargo new tasks
   ```

2. In its `Cargo.toml`:

   ```toml
   [dependencies]
   axum = "0.8"
   maud = { version = "0.28", features = ["axum"] }
   serde = { version = "1", features = ["derive"] }
   tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
   zingy = "0.3"
   ```

3. Replace its `src/main.rs` with
   [zingy/examples/tasks.rs](../zingy/examples/tasks.rs), put
   [theme.css](../zingy/examples/theme.css) next to it, and run it with `cargo run`.

[components.md](components.md) has the rest of the pieces.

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

It creates the project with `cargo new`, so the name follows the same rules, and it never writes in
a folder that already exists.

## License

Under the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT),
whichever you prefer. What it creates is yours, without conditions.

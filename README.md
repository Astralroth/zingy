# Zingy

Server-rendered web components with Axum, Maud and htmx. No WebAssembly.

- `zingy/`: the library.
- `demo/`: a sample customer manager that keeps its data in memory.

```sh
cargo run -p demo          # http://127.0.0.1:3000 (change the port with PORT)
cargo test --workspace
```

If this folder is synced (OneDrive, Dropbox) or Windows reports `LNK1104` because the
path is too long, set `CARGO_TARGET_DIR` to a short folder outside it.

## Usage

```rust
use zingy::prelude::*;

html! {
    (Field::new("email", "Email").kind("email").required())
    (Button::new("New").tone(Tone::Primary).hx(Hx::get("/customers/new").target("#modal")))
}
```

## Creating a component

Implement `ToHtml` and you can insert it in `html!` with `(Greeting("Ana".into()))`:

```rust
struct Greeting(String);

impl maud::ToHtml for Greeting {
    fn append_html_to(&self, output: &mut maud::Output) {
        output.push(html! { p.greeting { "Hello, " (self.0) } });
    }
}
```

## Other languages

Built-in texts default to English. Change them with `Site::lang`, `HxForm::save_text`,
`HxForm::cancel_text`, `Modal::close_label`, `Pagination::texts`, `Table::empty_text` and
`SearchBox::label`. The connection error messages are in `zingy/assets/zingy.js`.

## Security

`zingy::serve` and `zingy::mount` block write requests coming from other sites (CSRF) and
add a CSP that forbids inline scripts and styles. Behind a proxy, keep the original `Host`
header.

Users, permissions, HTTPS and rate limiting are not included.

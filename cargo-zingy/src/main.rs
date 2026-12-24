//! `cargo zingy new tasks` creates an application made with Zingy, ready to run.

use std::{env, fs, io, path::Path, process::Command, process::ExitCode};

/// The same as `zingy/examples/tasks.rs`. A copy, because a package only takes its own files.
const APPLICATION: &str = include_str!("../template/main.rs");

const DEPENDENCIES: &str = r#"axum = "0.8"
maud = { version = "0.28", features = ["axum"] }
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
zingy = "0.1"
"#;

const HELP: &str = "\
Creates web applications made with Zingy.

  cargo zingy new <folder>

The folder is also the name of the application, such as `tasks`.
Guide: https://astralroth.github.io/zingy/docs/start";

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    // As `cargo zingy`, the first one is `zingy`.
    if args.first().is_some_and(|first| first == "zingy") {
        args.remove(0);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["new", folder] if !folder.starts_with('-') => match create(folder) {
            Ok(true) => ExitCode::SUCCESS,
            // Cargo has already said why.
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
        [] | ["help" | "-h" | "--help"] | ["new", "-h" | "--help"] => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        ["-V" | "--version"] => {
            println!("cargo-zingy {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::FAILURE
        }
    }
}

/// `false` if Cargo refused, such as when the folder already exists.
fn create(folder: &str) -> io::Result<bool> {
    // Cargo says which one it is, to use the same.
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo)
        .args(["new", "--quiet", "--bin", "--", folder])
        .status()
        .map_err(|error| io::Error::other(format!("cargo can't be started: {error}")))?;
    if !status.success() {
        return Ok(false);
    }
    let path = Path::new(folder);
    let manifest = path.join("Cargo.toml");
    let content = fs::read_to_string(&manifest)?;
    fs::write(manifest, with_dependencies(&content))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    fs::write(path.join("src/main.rs"), application(&name))?;

    // In quotes only if they are needed: every terminal understands them.
    let quote = if folder.contains(' ') { "\"" } else { "" };
    println!("Created {folder}, a list of tasks to begin with. Next:\n");
    println!("  cd {quote}{folder}{quote}\n  cargo run\n");
    println!("And open http://localhost:3000. The first time takes a few minutes.");
    Ok(true)
}

/// `cargo new` ends the file with an empty `[dependencies]`.
fn with_dependencies(manifest: &str) -> String {
    let manifest = manifest.trim_end();
    let title = match manifest.ends_with("[dependencies]") {
        true => "",
        false => "\n[dependencies]\n",
    };
    format!("{manifest}\n{title}{DEPENDENCIES}")
}

/// Its first lines say how to run it in the repository of Zingy.
fn application(name: &str) -> String {
    let source = APPLICATION.replace("\r\n", "\n");
    let (_, code) = source.split_once("\n\n").expect("it has a comment first");
    let site = format!("Site::new(\"{}\")", title(name));
    format!(
        "//! A list of tasks made with Zingy: https://astralroth.github.io/zingy/docs\n//!\n\
         //! There is no database: the tasks are gone when it closes, and everybody shares them.\n\n{}",
        code.replace("Site::new(\"Tasks\")", &site)
    )
}

/// `my-shop` is "My shop".
fn title(name: &str) -> String {
    let name = name.replace(['-', '_'], " ");
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_what_it_uses() {
        let new = with_dependencies("[package]\nname = \"a\"\n\n[dependencies]\n");
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
        let new = with_dependencies("[package]\nname = \"a\"\n");
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
    }

    #[test]
    fn puts_the_name_in_the_page() {
        let code = application("my-shop");
        assert!(code.starts_with("//! A list") && code.contains("\n\nuse axum::{"));
        assert!(code.contains("Site::new(\"My shop\").page(\"Tasks\""));
    }

    /// What it creates is the example that is built and tested with the library.
    #[test]
    fn is_up_to_date() {
        let lines = |text: &str| text.replace("\r\n", "\n");
        let example = include_str!("../../zingy/examples/tasks.rs");
        assert_eq!(
            lines(APPLICATION),
            lines(example),
            "copy zingy/examples/tasks.rs to template/main.rs"
        );
        let library = include_str!("../../zingy/Cargo.toml");
        let version = library.split("version = \"").nth(1).unwrap();
        let (version, _) = version.split_once('"').unwrap();
        let (minor, _) = version.rsplit_once('.').unwrap();
        assert!(DEPENDENCIES.contains(&format!("zingy = \"{minor}\"")));
    }
}

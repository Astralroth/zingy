//! `cargo zingy new tasks` creates an application made with Zingy, ready to run.

use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::{Command, ExitCode},
};

/// The same as `zingy/examples/tasks.rs`. A copy, because a package only takes its own files.
const APPLICATION: &str = include_str!("../template/main.rs");

const DEPENDENCIES: &str = r#"axum = "0.8"
maud = { version = "0.28", features = ["axum"] }
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
zingy = "0.2"
"#;

/// Where the tasks are kept.
struct Database {
    name: &'static str,
    title: &'static str,
    dependency: &'static str,
    queries: &'static str,
    settings: &'static str,
}

macro_rules! database {
    ($name:literal, $title:literal, $dependency:literal) => {
        Database {
            name: $name,
            title: $title,
            dependency: $dependency,
            queries: include_str!(concat!("../template/database/", $name, ".rs")),
            settings: include_str!(concat!("../template/database/", $name, ".env")),
        }
    };
}

const DATABASES: [Database; 3] = [
    database!(
        "postgres",
        "PostgreSQL",
        r#"sqlx = { version = "0.9", default-features = false, features = ["postgres", "runtime-tokio", "tls-native-tls"] }"#
    ),
    database!(
        "mysql",
        "MySQL",
        r#"sqlx = { version = "0.9", default-features = false, features = ["mysql", "runtime-tokio", "tls-native-tls"] }"#
    ),
    database!("sqlserver", "SQL Server", r#"mssql-rs = "0.5""#),
];

/// The same page for the three. Each one only changes its queries.
const WITH_DATABASE: &str = include_str!("../template/database/main.rs");

const HELP: &str = "\
Creates web applications made with Zingy.

  cargo zingy new <folder>
  cargo zingy new <folder> --database <postgres|mysql|sqlserver>

The folder is also the name of the application, such as `tasks`. Without a database, what it
keeps is gone when it closes.
Guide: https://astralroth.github.io/zingy/docs/start";

fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    // As `cargo zingy`, the first one is `zingy`.
    if args.first().is_some_and(|first| first == "zingy") {
        args.remove(0);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] | ["help" | "-h" | "--help"] | ["new", "-h" | "--help"] => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        ["-V" | "--version"] => {
            println!("cargo-zingy {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["new", ref rest @ ..] => {
            match wanted(rest).and_then(|(folder, database)| create(folder, database)) {
                Ok(true) => ExitCode::SUCCESS,
                // Cargo has already said why.
                Ok(false) => ExitCode::FAILURE,
                Err(error) => {
                    eprintln!("error: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::FAILURE
        }
    }
}

/// The folder and the database, in any order.
fn wanted<'a>(args: &[&'a str]) -> io::Result<(&'a str, Option<&'static Database>)> {
    let (mut folder, mut database) = (None, None);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let name = match arg.strip_prefix("--database") {
            Some("") => args.next().copied().unwrap_or_default(),
            Some(value) if value.starts_with('=') => &value[1..],
            _ if arg.starts_with('-') || folder.is_some() => {
                return Err(io::Error::other(format!("{arg} isn't expected\n\n{HELP}")));
            }
            _ => {
                folder = Some(*arg);
                continue;
            }
        };
        let found = DATABASES.iter().find(|database| database.name == name);
        database =
            Some(found.ok_or_else(|| {
                io::Error::other("--database is one of: postgres, mysql, sqlserver")
            })?);
    }
    let folder =
        folder.ok_or_else(|| io::Error::other(format!("the folder is missing\n\n{HELP}")))?;
    Ok((folder, database))
}

/// `false` if Cargo refused, such as when the folder already exists.
fn create(folder: &str, database: Option<&Database>) -> io::Result<bool> {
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
    fs::write(manifest, with_dependencies(&content, database))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    fs::write(path.join("src/main.rs"), application(&name, database))?;
    if let Some(database) = database {
        fs::write(path.join("src/tasks.rs"), lines(database.queries))?;
        let settings = settings(&name, database);
        fs::write(path.join(".env"), &settings)?;
        // The one to share, because the other holds the password.
        fs::write(path.join(".env.example"), settings)?;
        let ignored = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path.join(".gitignore"));
        writeln!(ignored?, "/.env")?;
    }

    // In quotes only if they are needed: every terminal understands them.
    let quote = if folder.contains(' ') { "\"" } else { "" };
    println!("Created {folder}, a list of tasks to begin with. Next:\n");
    if let Some(database) = database {
        let (title, name) = (database.title, database_name(&name));
        println!("  1. Create an empty database in {title}, such as {name}.");
        println!(
            "  2. Write how to reach it in {quote}{folder}/.env{quote}. The table creates itself."
        );
        println!("  3. Start it:\n");
    }
    println!("  cd {quote}{folder}{quote}\n  cargo run\n");
    println!("And open http://localhost:3000. The first time takes a few minutes.");
    Ok(true)
}

/// `cargo new` ends the file with an empty `[dependencies]`.
fn with_dependencies(manifest: &str, database: Option<&Database>) -> String {
    let manifest = manifest.trim_end();
    let title = match manifest.ends_with("[dependencies]") {
        true => "",
        false => "\n[dependencies]\n",
    };
    let mut all: Vec<&str> = DEPENDENCIES.lines().collect();
    if let Some(database) = database {
        all.extend([
            database.dependency,
            "dotenvy = \"0.15\"",
            "tracing = \"0.1\"",
            "tracing-subscriber = \"0.3\"",
        ]);
        all.sort();
    }
    format!("{manifest}\n{title}{}\n", all.join("\n"))
}

fn application(name: &str, database: Option<&Database>) -> String {
    let code = match database {
        Some(_) => lines(WITH_DATABASE),
        None => {
            // Its first lines say how to run it in the repository of Zingy.
            let source = lines(APPLICATION);
            let (_, code) = source.split_once("\n\n").expect("it has a comment first");
            format!(
                "//! A list of tasks made with Zingy: https://astralroth.github.io/zingy/docs\n//!\n\
                 //! There is no database: the tasks are gone when it closes, and everybody shares them.\n\n{code}"
            )
        }
    };
    let site = format!("Site::new(\"{}\")", title(name));
    code.replace("Site::new(\"Tasks\")", &site)
}

fn settings(name: &str, database: &Database) -> String {
    let name = database_name(name);
    lines(database.settings)
        .replace("/tasks'", &format!("/{name}'"))
        .replace("DB_NAME='tasks'", &format!("DB_NAME='{name}'"))
}

/// `my-shop` is `my_shop`, which needs no quotes in SQL.
fn database_name(name: &str) -> String {
    match name.is_ascii() {
        true => name.replace('-', "_").to_lowercase(),
        false => "tasks".into(),
    }
}

/// Git may have changed the ends of the lines in Windows.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n")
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
        let new = with_dependencies("[package]\nname = \"a\"\n\n[dependencies]\n", None);
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
        let new = with_dependencies("[package]\nname = \"a\"\n", None);
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
    }

    #[test]
    fn puts_the_name_in_the_page() {
        let code = application("my-shop", None);
        assert!(code.starts_with("//! A list") && code.contains("\n\nuse axum::{"));
        assert!(code.contains("Site::new(\"My shop\").page(\"Tasks\""));
    }

    /// What it creates is the example that is built and tested with the library.
    #[test]
    fn is_up_to_date() {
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

    #[test]
    fn each_database_has_its_own_files() {
        for database in &DATABASES {
            let code = application("my-shop", Some(database));
            assert!(code.contains("Site::new(\"My shop\")"));
            let settings = settings("my-shop", database);
            assert_eq!(settings.matches("my_shop'").count(), 1, "{settings}");
            let new = with_dependencies("[package]\n\n[dependencies]\n", Some(database));
            assert!(new.contains(database.dependency) && new.contains("\ndotenvy = "));
        }
    }

    #[test]
    fn understands_what_is_asked() {
        let read = |args: &[&'static str]| {
            let (folder, database) = wanted(args).ok()?;
            Some((folder, database.map(|database| database.name)))
        };
        assert_eq!(read(&["a"]), Some(("a", None)));
        let expected = Some(("a", Some("mysql")));
        assert_eq!(read(&["a", "--database", "mysql"]), expected);
        assert_eq!(read(&["--database=mysql", "a"]), expected);
        for wrong in [
            &["a", "b"][..],
            &["a", "--database"],
            &["a", "--database=oracle"],
            &["a", "--databases=mysql"],
            &["--database", "mysql"],
        ] {
            assert_eq!(read(wrong), None, "{wrong:?}");
        }
    }
}

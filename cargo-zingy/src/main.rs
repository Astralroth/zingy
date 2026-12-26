//! `cargo zingy new tasks` creates an application made with Zingy, ready to run.

use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::{Command, ExitCode},
};

/// The same as `zingy/examples/tasks.rs`. A copy, because a package only takes its own files.
const APPLICATION: &str = include_str!("../template/main.rs");

/// The look, for all of them. A copy of `zingy/examples/theme.css`.
const THEME: &str = include_str!("../template/theme.css");

const DEPENDENCIES: &str = r#"axum = "0.8"
maud = { version = "0.28", features = ["axum"] }
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
zingy = "0.4"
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

/// With people who sign in, and the page to manage them.
const WITH_ACCOUNTS: &str = include_str!("../template/accounts/main.rs");
const PEOPLE: &str = include_str!("../template/accounts/people.rs");

const ZINGY: &str = "zingy = \"0.4\"";

/// What accounts add to the settings of the database.
const ACCOUNTS_SETTINGS: &str = include_str!("../template/accounts/settings.env");

const HELP: &str = "\
Creates web applications made with Zingy.

  cargo zingy new <folder>
  cargo zingy new <folder> --database <postgres|mysql|sqlserver>
  cargo zingy new <folder> --database <postgres|mysql|sqlserver> --accounts

The folder is also the name of the application, such as `tasks`. Without a database, what it
keeps is gone when it closes. With --accounts, people have to sign in.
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
            match wanted(rest).and_then(create) {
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

/// What was asked for.
#[derive(Clone, Copy)]
struct Wanted<'a> {
    folder: &'a str,
    database: Option<&'static Database>,
    accounts: bool,
}

/// Reads it, in any order.
fn wanted<'a>(args: &[&'a str]) -> io::Result<Wanted<'a>> {
    let (mut folder, mut database, mut accounts) = (None, None, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if *arg == "--accounts" {
            accounts = true;
            continue;
        }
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
    if accounts && database.is_none() {
        return Err(io::Error::other(
            "--accounts also needs --database, to keep them",
        ));
    }
    Ok(Wanted {
        folder,
        database,
        accounts,
    })
}

/// `false` if Cargo refused, such as when the folder already exists.
fn create(wanted: Wanted) -> io::Result<bool> {
    let Wanted {
        folder,
        database,
        accounts,
    } = wanted;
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
    fs::write(manifest, with_dependencies(&content, wanted))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    fs::write(path.join("src/main.rs"), application(&name, wanted))?;
    fs::write(path.join("src/theme.css"), lines(THEME))?;
    if let Some(database) = database {
        fs::write(path.join("src/tasks.rs"), lines(database.queries))?;
        let settings = settings(&name, database, accounts);
        if accounts {
            fs::write(path.join("src/people.rs"), lines(PEOPLE))?;
        }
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
        let creates = match accounts {
            true => "The tables create themselves",
            false => "The table creates itself",
        };
        println!("  1. Create an empty database in {title}, such as {name}.");
        println!("  2. Write how to reach it in {quote}{folder}/.env{quote}. {creates}.");
        println!("  3. Start it:\n");
    }
    println!("  cd {quote}{folder}{quote}\n  cargo run\n");
    let open = match accounts {
        true => "the link that it writes, to create the first account",
        false => "http://localhost:3000",
    };
    println!("And open {open}. The first time takes a few minutes.");
    Ok(true)
}

/// `cargo new` ends the file with an empty `[dependencies]`.
fn with_dependencies(manifest: &str, wanted: Wanted) -> String {
    let manifest = manifest.trim_end();
    let title = match manifest.ends_with("[dependencies]") {
        true => "",
        false => "\n[dependencies]\n",
    };
    let mut all: Vec<&str> = DEPENDENCIES.lines().collect();
    let zingy;
    if let Some(database) = wanted.database {
        all.extend([
            database.dependency,
            "dotenvy = \"0.15\"",
            "tracing = \"0.1\"",
            "tracing-subscriber = \"0.3\"",
        ]);
        if wanted.accounts {
            let version = ZINGY.trim_start_matches("zingy = ");
            zingy = format!(
                "zingy = {{ version = {version}, features = [\"accounts\", \"jobs\", \"mail\", \"{}\"] }}",
                database.name
            );
            all.retain(|line| *line != ZINGY);
            all.push(&zingy);
        }
        all.sort();
    }
    format!("{manifest}\n{title}{}\n", all.join("\n"))
}

fn application(name: &str, wanted: Wanted) -> String {
    let code = match wanted.database {
        Some(_) if wanted.accounts => lines(WITH_ACCOUNTS),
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

fn settings(name: &str, database: &Database, accounts: bool) -> String {
    let name = database_name(name);
    let more = if accounts { ACCOUNTS_SETTINGS } else { "" };
    (lines(database.settings) + &lines(more))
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

    fn with(database: Option<&'static Database>, accounts: bool) -> Wanted<'static> {
        Wanted {
            folder: "my-shop",
            database,
            accounts,
        }
    }

    #[test]
    fn adds_what_it_uses() {
        let new = with_dependencies(
            "[package]\nname = \"a\"\n\n[dependencies]\n",
            with(None, false),
        );
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
        let new = with_dependencies("[package]\nname = \"a\"\n", with(None, false));
        assert_eq!(new.matches("[dependencies]\naxum").count(), 1);
    }

    #[test]
    fn puts_the_name_in_the_page() {
        let code = application("my-shop", with(None, false));
        assert!(code.starts_with("//! A list") && code.contains("\n\nuse axum::{"));
        assert!(code.contains("Site::new(\"My shop\")\n        .stylesheet(\"/theme.css\""));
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
        assert_eq!(
            lines(THEME),
            lines(include_str!("../../zingy/examples/theme.css")),
            "copy zingy/examples/theme.css to template/theme.css"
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
            let code = application("my-shop", with(Some(database), false));
            assert!(code.contains("Site::new(\"My shop\")"));
            let settings = settings("my-shop", database, false);
            assert_eq!(settings.matches("my_shop'").count(), 1, "{settings}");
            let new =
                with_dependencies("[package]\n\n[dependencies]\n", with(Some(database), false));
            assert!(new.contains(database.dependency) && new.contains("\ndotenvy = "));
        }
    }

    #[test]
    fn accounts_have_their_files() {
        for database in &DATABASES {
            let wanted = with(Some(database), true);
            let code = application("my-shop", wanted);
            assert!(code.contains("Site::new(\"My shop\")") && code.contains("mod people;"));
            let settings = settings("my-shop", database, true);
            assert!(settings.contains("\nADDRESS='"), "{settings}");
            // Without a mail server until someone writes theirs.
            assert_eq!(settings.matches("\n#SMTP_").count(), 6, "{settings}");
            assert!(!settings.contains("\nSMTP_"), "{settings}");
            let new = with_dependencies("[package]\n\n[dependencies]\n", wanted);
            let features = format!("[\"accounts\", \"jobs\", \"mail\", \"{}\"]", database.name);
            assert!(new.contains(&format!("features = {features}")), "{new}");
            assert_eq!(new.matches("\nzingy = ").count(), 1, "{new}");
        }
        assert!(DEPENDENCIES.lines().any(|line| line == ZINGY));
        // The tasks are the same with and without people.
        let same = |code: &str| {
            let code = lines(code);
            let start = code.find("#[derive(serde::Deserialize)]").unwrap();
            code[start..code.find("async fn page(").unwrap()].to_owned()
        };
        assert_eq!(same(WITH_ACCOUNTS), same(WITH_DATABASE));
    }

    #[test]
    fn understands_what_is_asked() {
        let read = |args: &[&'static str]| {
            let wanted = wanted(args).ok()?;
            assert_eq!(wanted.accounts, args.contains(&"--accounts"));
            Some((wanted.folder, wanted.database.map(|database| database.name)))
        };
        assert_eq!(read(&["a"]), Some(("a", None)));
        let expected = Some(("a", Some("mysql")));
        assert_eq!(read(&["a", "--database", "mysql"]), expected);
        assert_eq!(read(&["--database=mysql", "a"]), expected);
        assert_eq!(read(&["--accounts", "a", "--database=mysql"]), expected);
        for wrong in [
            &["a", "b"][..],
            &["a", "--accounts"],
            &["a", "--database"],
            &["a", "--database=oracle"],
            &["a", "--databases=mysql"],
            &["--database", "mysql"],
        ] {
            assert_eq!(read(wrong), None, "{wrong:?}");
        }
    }
}

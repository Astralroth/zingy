//! The program as it is used.

use std::{fs, path::PathBuf, process::Command, process::Output};

fn run(folder: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-zingy"))
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap()
}

#[test]
fn creates_an_application_once() {
    let folder = std::env::temp_dir().join(format!("cargo-zingy-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();

    let created = run(&folder, &["zingy", "new", "my-shop"]);
    assert!(created.status.success(), "{created:?}");
    assert!(String::from_utf8_lossy(&created.stdout).contains("cd my-shop"));
    let read = |file: &str| fs::read_to_string(folder.join("my-shop").join(file)).unwrap();
    assert!(read("Cargo.toml").contains("name = \"my-shop\""));
    assert!(read("Cargo.toml").contains("zingy = "));
    assert!(read("src/main.rs").contains("My shop"));
    assert!(read("src/theme.css").contains("--primary: "));

    // What is already there stays as it is.
    fs::write(folder.join("my-shop/src/main.rs"), "mine").unwrap();
    assert!(!run(&folder, &["new", "my-shop"]).status.success());
    assert_eq!(read("src/main.rs"), "mine");

    // Names that Cargo doesn't accept, and words that aren't there, leave nothing behind.
    for args in [
        &["new", "1a"][..],
        &["new", "--lib"],
        &["new"],
        &["old", "b"],
        &["new", "b", "--database", "oracle"],
        &["new", "b", "--accounts"],
        &["new", "b", "--database", "--accounts"],
        &["new", "b", "--database=mysql", "--accounts=yes"],
    ] {
        assert!(!run(&folder, args).status.success(), "{args:?}");
    }
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

    let created = run(&folder, &["new", "kept", "--database", "postgres"]);
    assert!(created.status.success(), "{created:?}");
    let read = |file: &str| fs::read_to_string(folder.join("kept").join(file)).unwrap();
    assert!(read("src/main.rs").contains("mod tasks;") && read("src/tasks.rs").contains("PgPool"));
    assert!(read(".env").contains("/kept'"));
    assert!(read("src/theme.css").contains("--primary: "));
    // The password never goes to Git.
    assert!(read(".gitignore").lines().any(|line| line == "/.env"));
    assert!(!folder.join("kept/src/people.rs").exists() && !read(".env").contains("ADDRESS"));

    let args = ["new", "--accounts", "--database=mysql", "shared"];
    let created = run(&folder, &args);
    assert!(created.status.success(), "{created:?}");
    let said = String::from_utf8_lossy(&created.stdout);
    assert!(said.contains("The tables create themselves") && said.contains("open the link"));
    let read = |file: &str| fs::read_to_string(folder.join("shared").join(file)).unwrap();
    assert!(read("src/main.rs").contains("mod people;") && read("src/main.rs").contains("Shared"));
    assert!(read("src/people.rs").contains("pub async fn page("));
    assert!(read("src/theme.css").contains("--primary: "));
    assert!(read("src/tasks.rs").contains("pub struct Tasks(pub MySqlPool)"));
    assert!(
        read("Cargo.toml").contains("features = [\"accounts\", \"jobs\", \"mail\", \"mysql\"]")
    );
    assert!(read(".env").contains("/shared'") && read(".env").contains("\nADDRESS='"));
    assert!(read("src/main.rs").contains("MailSettings::from_env()"));
    assert!(read(".env").contains("\n#SMTP_HOST='"));
    assert_eq!(read(".env"), read(".env.example"));
    assert!(read(".gitignore").lines().any(|line| line == "/.env"));
    fs::remove_dir_all(folder).unwrap();
}

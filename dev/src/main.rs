//! `cargo dev`: builds and starts the demo, and does it again when a file changes. The
//! pages that are open reload on their own. `cargo dev site` does it with the site.
//!
//! What follows goes to `cargo build`, such as `cargo dev -j 2`.

use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread::sleep,
    time::{Duration, SystemTime},
};

const WATCHED: [&str; 7] = [
    "zingy",
    "demo",
    "site",
    "examples",
    "Cargo.toml",
    "Cargo.lock",
    ".env",
];
const PAUSE: Duration = Duration::from_millis(400);

type Files = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

fn main() -> io::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("it is in a workspace");
    env::set_current_dir(root)?;
    let mut options: Vec<String> = env::args().skip(1).collect();
    let package = match options.first().is_some_and(|first| first == "site") {
        true => options.remove(0),
        false => "demo".into(),
    };
    // They leave the program in another folder, and an old one would start.
    let elsewhere = ["--release", "-r", "--profile", "--target"];
    if let Some(option) = options
        .iter()
        .find(|o| elsewhere.contains(&o.split('=').next().unwrap_or(o)))
    {
        return Err(io::Error::other(format!(
            "{option} doesn't work with cargo dev"
        )));
    }
    // Cargo leaves every program of the workspace in the same folder.
    let folder = env::current_exe()?.with_file_name("");
    let built = folder.join(format!("{package}{}", env::consts::EXE_SUFFIX));
    // A copy, because Windows doesn't let anyone replace a program that is running.
    let copy = folder.join(format!("{package}-dev{}", env::consts::EXE_SUFFIX));

    let mut running: Option<Child> = None;
    loop {
        // Before building: what changes meanwhile counts for the next time.
        let files = settled();
        let build = Command::new(env!("CARGO"))
            .args(["build", "-q", "-p", &package])
            .args(&options)
            .status()?;
        if build.success() {
            stop(&mut running)?;
            fs::copy(&built, &copy)?;
            running = Some(Command::new(&copy).env("ZINGY_RELOAD", "1").spawn()?);
        } else {
            eprintln!("It doesn't build: the previous version goes on. Waiting for changes.");
        }
        while list() == files {
            sleep(PAUSE);
            if let Some(child) = &mut running
                && let Some(status) = child.try_wait()?
            {
                eprintln!("The application stopped ({status}). Waiting for changes.");
                running = None;
            }
        }
    }
}

fn stop(running: &mut Option<Child>) -> io::Result<()> {
    if let Some(mut child) = running.take() {
        // It may have just stopped on its own.
        let _ = child.kill();
        child.wait()?;
    }
    Ok(())
}

/// The files, once nobody is saving more of them.
fn settled() -> Files {
    let mut files = list();
    loop {
        sleep(PAUSE / 4);
        let now = list();
        if now == files {
            return files;
        }
        files = now;
    }
}

/// Every file watched, with its date and size.
fn list() -> Files {
    let mut files = Files::new();
    let mut pending: Vec<PathBuf> = WATCHED.iter().map(PathBuf::from).collect();
    while let Some(path) = pending.pop() {
        // Some editors delete a file for a moment while saving it.
        let Ok(data) = fs::metadata(&path) else {
            continue;
        };
        if data.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            pending.extend(entries.map(|entry| entry.path()));
        } else {
            files.insert(path, (data.modified().ok(), data.len()));
        }
    }
    files
}

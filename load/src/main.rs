//! `cargo run --release -p load`: how many people the demo can attend at once, how long it
//! takes and how much memory it uses. See `docs/performance.md`.

mod client;
mod demo;
mod live;
mod measure;

use client::{Ask, Connection, Result, Target};
use demo::Application;
use live::People;
use measure::{Times, Usage, usage};
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::task::JoinSet;

const HELP: &str = "\
cargo run --release -p load [-- OPTIONS]
  (nothing)             builds the demo and starts it, with its data in memory
  http://127.0.0.1:3000 uses a demo that is already running, with the account in
                        LOAD_EMAIL and LOAD_PASSWORD. It adds customers and deletes them.
                        With several addresses, the connections are shared out between them
  --program FILE        starts this demo instead, without building anything
  --pid 123             its process, to know its memory. For several, 123,124
  --seconds 5           how long each kind of request lasts
  --people 1,100,1000   how many have a page open
  --elsewhere           lets the address be another computer";

/// How many ask at once, without a pause between one request and the next.
const ASKING: usize = 50;
/// How many sign in at once. The limit is 50 for each account.
const SIGNING_IN: usize = 40;

struct Options {
    urls: Vec<String>,
    program: Option<PathBuf>,
    processes: Vec<u32>,
    seconds: u64,
    people: Vec<usize>,
    elsewhere: bool,
}

impl Options {
    fn read(mut args: impl Iterator<Item = String>) -> Option<Self> {
        let mut options = Self {
            urls: Vec::new(),
            program: None,
            processes: Vec::new(),
            seconds: 5,
            people: vec![1, 100, 1000],
            elsewhere: false,
        };
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--elsewhere" => options.elsewhere = true,
                "--program" => options.program = Some(args.next()?.into()),
                "--pid" => options.processes = numbers(&args.next()?)?,
                "--seconds" => options.seconds = args.next()?.parse().ok()?,
                "--people" => options.people = numbers(&args.next()?)?,
                url if url.starts_with("http") => options.urls.push(arg),
                _ => return None,
            }
        }
        Some(options)
    }
}

/// Several, separated by commas.
fn numbers<T: std::str::FromStr>(text: &str) -> Option<Vec<T>> {
    text.split(',').map(|n| n.parse().ok()).collect()
}

#[tokio::main]
async fn main() -> Result<()> {
    let Some(options) = Options::read(std::env::args().skip(1)) else {
        return Err(HELP.into());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let folder = &root.ok_or("it is in a workspace")?.join("target/load");
    fs::create_dir_all(folder)?;
    let most = options.people.iter().max().copied().unwrap_or_default();
    enough_files(most)?;

    let application = if options.urls.is_empty() {
        let program = match options.program {
            Some(program) => program,
            None => demo::build().await?,
        };
        Application::demo(&program, folder).await?
    } else {
        Application::running(&options.urls, options.elsewhere, options.processes).await?
    };
    let mut report = String::new();
    let mut say = |text: String| {
        println!("{text}");
        // In memory, it can't fail.
        let _ = writeln!(report, "{text}");
    };
    say(computer());
    requests(&application, options.seconds, &mut say).await?;
    open_pages(&application, &options.people, &mut say).await?;
    let file = folder.join("results.md");
    fs::write(&file, report)?;
    eprintln!("\nIt is also in {}", file.display());
    Ok(())
}

/// The same requests over and over.
async fn requests(app: &Application, seconds: u64, say: &mut impl FnMut(String)) -> Result<()> {
    let target = &app.target;
    let time = Duration::from_secs(seconds);
    // What is only done once.
    ask(target, Duration::from_millis(500), ASKING, |_| {
        Ask::get("/_zingy/zingy.js")
    })
    .await;
    say("| Requests | At once | Per second | p50 | p95 | p99 | Errors | Memory | Files |".into());
    say("|---|---|---|---|---|---|---|---|---|".into());
    let mut row = |name: &str, people: usize, mut times: Times| {
        let rate = times.len() as f64 / time.as_secs_f64();
        let columns = times.columns();
        let used = usage(Usage::of(&app.processes));
        say(format!(
            "| {name} | {people} | {rate:.0} | {columns} | {used} |"
        ));
    };
    for (name, path) in [
        ("A script, compressed", "/_zingy/zingy.js"),
        ("A page with a table", "/customers"),
        ("A search", "/customers?q=an&sort=email&page=1"),
    ] {
        let times = ask(target, time, ASKING, |_| Ask::get(path)).await;
        row(name, ASKING, times);
    }
    // Passwords are slow on purpose. The others shouldn't notice.
    let few = 5;
    let page = |_| Ask::get("/customers");
    row(
        "The page, for a few",
        few,
        ask(target, time, few, page).await,
    );
    let (signing, pages) = tokio::join!(
        ask(target, time, SIGNING_IN, |n| app.sign_in(n)),
        ask(target, time, few, page)
    );
    row("Signing in", SIGNING_IN, signing);
    row("The page, meanwhile", few, pages);
    Ok(())
}

/// Each one asks again as soon as it has the answer, until `time` ends.
async fn ask(target: &Target, time: Duration, people: usize, what: impl Fn(usize) -> Ask) -> Times {
    let end = Instant::now() + time;
    let next = Arc::new(AtomicUsize::new(0));
    // Enough of them to not repeat an address too often.
    let asks: Arc<Vec<Ask>> = Arc::new((0..5000).map(what).collect());
    let mut all = JoinSet::new();
    for _ in 0..people {
        let (target, asks, next) = (target.clone(), asks.clone(), next.clone());
        all.spawn(async move {
            let mut times = Times::default();
            let mut connection = None;
            while Instant::now() < end {
                let open = match connection.take() {
                    Some(open) => Ok(open),
                    None => Connection::open(&target).await,
                };
                let Ok(mut open) = open else {
                    times.add(Duration::ZERO, false);
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                };
                let ask = asks[next.fetch_add(1, Ordering::Relaxed) % asks.len()].clone();
                let start = Instant::now();
                let answer = open.ask(ask).await;
                times.add(
                    start.elapsed(),
                    answer.as_ref().is_ok_and(|a| a.status == 200),
                );
                connection = answer.is_ok().then_some(open);
            }
            times
        });
    }
    let mut times = Times::default();
    while let Some(one) = all.join_next().await {
        times.join(one.unwrap_or_default());
    }
    times
}

async fn open_pages(
    app: &Application,
    people: &[usize],
    say: &mut impl FnMut(String),
) -> Result<()> {
    say("\n| Pages open | What | p50 | p95 | p99 | Errors | Memory | Files |".into());
    say("|---|---|---|---|---|---|---|---|".into());
    let used = || usage(Usage::of(&app.processes));
    say(format!("| 0 | Before | - | - | - | - | {} |", used()));
    // The last ones, again: what was used the first time must be enough.
    for &count in people.iter().chain(people.last()) {
        let mut open = People::open(&app.target, count).await;
        let ready = format!(
            "| {count} | Open | - | - | - | {} | {} |",
            open.closed,
            used()
        );
        say(ready);
        match open.watch(&app.target, 2).await {
            Ok(mut seen) => {
                for (what, times) in [
                    ("Saving", &mut seen.saves),
                    ("Everybody knows", &mut seen.heard),
                    ("Their lists load", &mut seen.loaded),
                ] {
                    say(format!("| | {what} | {} | {} |", times.columns(), used()));
                }
            }
            Err(error) => say(format!(
                "| | Nobody else can come in: {error} | - | - | - | - | {} |",
                used()
            )),
        }
        open.close().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        say(format!(
            "| 0 | After closing them | - | - | - | - | {} |",
            used()
        ));
    }
    Ok(())
}

/// Each person has two connections, both here and in the application.
fn enough_files(people: usize) -> Result<()> {
    let needed = people * 2 + 200;
    let limits = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    let line = limits
        .lines()
        .find_map(|l| l.strip_prefix("Max open files"));
    let limit = line.and_then(|l| l.split_whitespace().next()?.parse::<usize>().ok());
    match limit {
        Some(limit) if limit < needed => Err(format!(
            "each program can only open {limit} files here, and {needed} are needed. \
             First: ulimit -n {needed}"
        )
        .into()),
        _ => Ok(()),
    }
}

/// Which computer the numbers are from, and whether it was doing something else.
fn computer() -> String {
    let read = |path| fs::read_to_string(path).unwrap_or_default();
    let info = read("/proc/cpuinfo");
    let model = info.lines().find_map(|l| l.strip_prefix("model name"));
    let model = model.map_or("unknown processor", |m| {
        m.trim_start_matches([' ', '\t', ':'])
    });
    let cores = std::thread::available_parallelism().map_or(0, usize::from);
    let load = read("/proc/loadavg");
    let load = load.split(' ').next().unwrap_or_default();
    format!("{cores} cores, {model}. Load before starting: {load}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_options() {
        let read = |text: &str| Options::read(text.split_whitespace().map(String::from));
        let options =
            read("http://127.0.0.1:3000 http://127.0.0.1:3001 --pid 7,8 --people 1,20 --seconds 2")
                .unwrap();
        assert_eq!(
            options.urls,
            ["http://127.0.0.1:3000", "http://127.0.0.1:3001"]
        );
        assert_eq!((options.processes, options.seconds), (vec![7, 8], 2));
        assert_eq!(options.people, [1, 20]);
        assert!(!options.elsewhere && read("--elsewhere").unwrap().elsewhere);
        assert!(read("--people many").is_none() && read("--help").is_none());
    }
}

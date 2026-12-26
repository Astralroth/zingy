//! People with a page open, who see what somebody else saves.

use crate::{
    client::{Ask, Connection, Result, Target},
    demo::encode,
    measure::Times,
};
use http_body_util::BodyExt;
use hyper::Method;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
use tokio::{sync::mpsc, task::JoinSet, time::sleep};

/// Between one change and the next, so that everybody has loaded the first.
const PAUSE: Duration = Duration::from_millis(1500);
const LIST: &str = "/customers?q=&sort=&page=1";

enum News {
    /// This person has the page open.
    Ready,
    /// The server said that something has changed.
    Heard(usize, Instant),
    /// And this is how long its list took to load.
    Loaded(Duration, bool),
    Closed,
}

pub struct People {
    all: JoinSet<()>,
    news: mpsc::UnboundedReceiver<News>,
    count: usize,
    /// How many aren't listening any more, or never did.
    pub closed: usize,
}

#[derive(Default)]
pub struct Seen {
    pub saves: Times,
    pub heard: Times,
    pub loaded: Times,
}

impl People {
    pub async fn open(target: &Target, count: usize) -> Self {
        let (send, news) = mpsc::unbounded_channel();
        let mut all = JoinSet::new();
        for person in 0..count {
            let (target, send) = (target.clone(), send.clone());
            all.spawn(async move {
                // They don't all arrive at the same moment.
                sleep(Duration::from_millis(person as u64)).await;
                let _ = listen(&target, person, &send).await;
                let _ = send.send(News::Closed);
            });
        }
        let mut people = Self {
            all,
            news,
            count,
            closed: 0,
        };
        let mut ready = 0;
        let limit = sleep(Duration::from_secs(10) + Duration::from_millis(count as u64));
        tokio::pin!(limit);
        while ready + people.closed < count {
            tokio::select! {
                news = people.news.recv() => match news {
                    Some(News::Ready) => ready += 1,
                    Some(News::Closed) => people.closed += 1,
                    _ => {}
                },
                () = &mut limit => {
                    people.closed = count - ready;
                    break;
                }
            }
        }
        people
    }

    /// Adds a customer and deletes it, `rounds` times, and waits for everybody to know.
    pub async fn watch(&mut self, target: &Target, rounds: usize) -> Result<Seen> {
        let mut seen = Seen::default();
        let mut connection = Connection::open(target).await?;
        for round in 0..rounds {
            let name = format!("Load test {round} {}", std::process::id());
            let form = format!("name={}&email=load{round}@example.com", encode(&name));
            let add = Ask::new(Method::POST, "/customers", form);
            self.save(&mut connection, add, &mut seen).await?;

            let search = Ask::get(format!("/customers?q={}", encode(&name)));
            let list = connection.ask(search).await?.body;
            let list = String::from_utf8_lossy(&list);
            let id = list.split_once("id=\"delete-").and_then(|(_, rest)| {
                let id = rest.split('"').next()?;
                id.parse::<u32>().ok()
            });
            let id = id.ok_or("the customer that was added isn't in the list")?;
            let delete = Ask::new(Method::DELETE, format!("/customers/{id}"), "");
            self.save(&mut connection, delete, &mut seen).await?;
        }
        Ok(seen)
    }

    async fn save(&mut self, saver: &mut Connection, ask: Ask, seen: &mut Seen) -> Result<()> {
        let start = Instant::now();
        let answer = saver.ask(ask).await?;
        seen.saves.add(start.elapsed(), answer.status == 200);
        let mut heard = HashSet::new();
        let end = sleep(PAUSE);
        tokio::pin!(end);
        loop {
            tokio::select! {
                () = &mut end => break,
                news = self.news.recv() => match news {
                    Some(News::Heard(person, at)) if heard.insert(person) => {
                        seen.heard.add(at.saturating_duration_since(start), true);
                    }
                    Some(News::Loaded(time, ok)) => seen.loaded.add(time, ok),
                    Some(News::Closed) => self.closed += 1,
                    Some(_) => {}
                    None => break,
                },
            }
        }
        // Whoever didn't hear about it in time.
        seen.heard.errors += self.count - heard.len();
        Ok(())
    }

    /// All of them close the page at once.
    pub async fn close(mut self) {
        self.all.shutdown().await;
    }
}

/// What `zingy.js` does.
async fn listen(target: &Target, person: usize, send: &mpsc::UnboundedSender<News>) -> Result<()> {
    let mut connection = Connection::open(target).await?;
    // The browser keeps it open, for whatever they do next.
    let mut other = Connection::open(target).await?;
    let mut answer = connection.start(Ask::get("/live")).await?;
    if answer.status() != 200 {
        return Err("it doesn't let me listen".into());
    }
    let mut first = true;
    while let Some(frame) = answer.frame().await {
        // Now and then there is an empty comment, so that nobody closes the connection.
        if !frame?.data_ref().is_some_and(|d| d.starts_with(b"data:")) {
            continue;
        }
        if std::mem::take(&mut first) {
            send.send(News::Ready)?;
            continue;
        }
        send.send(News::Heard(person, Instant::now()))?;
        // Not everybody at the same time.
        sleep(Duration::from_millis(300 + person as u64 * 337 % 700)).await;
        let start = Instant::now();
        let answer = other.ask(Ask::get(LIST)).await;
        let ok = answer.is_ok_and(|answer| answer.status == 200);
        send.send(News::Loaded(start.elapsed(), ok))?;
    }
    Ok(())
}

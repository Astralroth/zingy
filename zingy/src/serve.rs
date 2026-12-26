//! Attends the connections, and closes the ones that say nothing.

use axum::{Router, body::Body, extract::ConnectInfo};
use hyper::{
    Request,
    body::{Body as HttpBody, Bytes, Frame, Incoming, SizeHint},
    server::conn::http1,
    service::{Service, service_fn},
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{
    io::{self, ErrorKind},
    net::SocketAddr,
    pin::{Pin, pin},
    sync::Arc,
    task::{Context, Poll, ready},
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{Notify, watch},
    time::{Sleep, sleep},
};

/// How long a silent connection is kept.
#[derive(Clone, Copy)]
pub(crate) struct Waits {
    /// Since it opens until its first request is whole, without its content.
    first: Duration,
    /// The same for the next ones. Longer than what a proxy keeps the ones that it doesn't use
    /// (Caddy, 2 minutes): otherwise, a request could be sent just when this closes.
    next: Duration,
    /// In the middle of what a request brings, such as a file, without anything new.
    content: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(30),
            next: Duration::from_secs(3 * 60),
            content: Duration::from_secs(60),
        }
    }
}

/// Answers until `closing` ends, and then waits for the requests being answered.
pub(crate) async fn run(
    listener: TcpListener,
    app: Router,
    waits: Waits,
    closing: impl Future<Output = ()>,
) {
    // Each connection has a receiver, so when there are none left, all of them have ended.
    let connections = watch::Sender::new(false);
    let mut closing = pin!(closing);
    loop {
        let (stream, address) = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    cannot_accept(&error).await;
                    continue;
                }
            },
            () = &mut closing => break,
        };
        let closing = connections.subscribe();
        tokio::spawn(attend(stream, address, app.clone(), waits, closing));
    }
    // Nobody else comes in.
    drop(listener);
    connections.send_replace(true);
    connections.closed().await;
}

async fn cannot_accept(error: &io::Error) {
    // Of whoever was calling, who has already gone.
    if matches!(
        error.kind(),
        ErrorKind::ConnectionRefused | ErrorKind::ConnectionAborted | ErrorKind::ConnectionReset
    ) {
        return;
    }
    // Such as too many open files. Trying again at once would only use the processor.
    tracing::error!("can't accept connections: {error}");
    sleep(Duration::from_secs(1)).await;
}

async fn attend(
    stream: TcpStream,
    address: SocketAddr,
    app: Router,
    waits: Waits,
    mut closing: watch::Receiver<bool>,
) {
    let asked = Arc::new(Notify::new());
    let app = TowerToHyperService::new(app);
    let service = {
        let asked = asked.clone();
        service_fn(move |request: Request<Incoming>| {
            asked.notify_one();
            let mut request =
                request.map(|content| Body::new(Content::new(content, waits.content)));
            request.extensions_mut().insert(ConnectInfo(address));
            app.call(request)
        })
    };
    let connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(waits.next)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    let mut connection = pin!(connection);
    let mut silent = pin!(async {
        tokio::select! {
            () = asked.notified() => std::future::pending().await,
            () = sleep(waits.first) => {}
        }
    });
    let mut finishing = false;
    loop {
        tokio::select! {
            // How it ends doesn't matter: people close their browser at any moment.
            _ = connection.as_mut() => break,
            () = &mut silent => break,
            _ = closing.wait_for(|closing| *closing), if !finishing => {
                // After the request that it is answering, if there is one.
                connection.as_mut().graceful_shutdown();
                finishing = true;
            }
        }
    }
}

/// What a request brings, which fails if it stops coming.
struct Content {
    content: Incoming,
    wait: Duration,
    /// Only while someone waits for more.
    limit: Option<Pin<Box<Sleep>>>,
}

impl Content {
    fn new(content: Incoming, wait: Duration) -> Self {
        Self {
            content,
            wait,
            limit: None,
        }
    }
}

impl HttpBody for Content {
    type Data = Bytes;
    type Error = axum::BoxError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if let Poll::Ready(frame) = Pin::new(&mut self.content).poll_frame(cx) {
            self.limit = None;
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }
        let wait = self.wait;
        let limit = self.limit.get_or_insert_with(|| Box::pin(sleep(wait)));
        ready!(limit.as_mut().poll(cx));
        self.limit = None;
        Poll::Ready(Some(Err("the content stopped coming".into())))
    }

    fn is_end_stream(&self) -> bool {
        self.content.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.content.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClientIp, Live};
    use axum::routing::{get, post};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        sync::oneshot,
        task::JoinHandle,
        time::{Instant, timeout},
    };

    const LONG: Duration = Duration::from_secs(20);
    const WAITS: Waits = Waits {
        first: Duration::from_millis(400),
        next: Duration::from_millis(1200),
        content: Duration::from_millis(400),
    };

    struct Server {
        address: SocketAddr,
        close: oneshot::Sender<()>,
        running: JoinHandle<()>,
    }

    async fn server() -> Server {
        let live = Live::new();
        live.announce("before");
        let app = Router::new()
            .route("/", get(async |ClientIp(ip): ClientIp| format!("{ip:?}")))
            .route("/slow", get(async || sleep(WAITS.next * 2).await))
            .route("/live", get(async move || live.listen()))
            .route("/file", post(async |content: String| content));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (close, closing) = oneshot::channel();
        let closing = async { closing.await.unwrap() };
        Server {
            address,
            close,
            running: tokio::spawn(run(listener, app, WAITS, closing)),
        }
    }

    impl Server {
        async fn connect(&self) -> TcpStream {
            TcpStream::connect(self.address).await.unwrap()
        }
    }

    async fn write(stream: &mut TcpStream, text: &str) {
        stream.write_all(text.as_bytes()).await.unwrap();
    }

    async fn ask(stream: &mut TcpStream, url: &str) {
        write(stream, &format!("GET {url} HTTP/1.1\r\nhost: a\r\n\r\n")).await;
    }

    /// What arrives until there is this text.
    async fn read_until(stream: &mut TcpStream, text: &str) -> String {
        let mut read = Vec::new();
        let all = async {
            while !String::from_utf8_lossy(&read).contains(text) {
                let count = stream.read_buf(&mut read).await.unwrap();
                assert!(count > 0, "closed after {read:?}");
            }
        };
        timeout(LONG, all).await.expect(text);
        String::from_utf8(read).unwrap()
    }

    /// How long it takes to close, and what it says before.
    async fn closed(stream: &mut TcpStream) -> (Duration, String) {
        let (start, mut read) = (Instant::now(), Vec::new());
        // On Windows, it can be an error.
        let _ = timeout(LONG, stream.read_to_end(&mut read))
            .await
            .expect("it is still open");
        (start.elapsed(), String::from_utf8(read).unwrap())
    }

    #[tokio::test]
    async fn closes_the_ones_that_say_nothing() {
        let server = server().await;
        let (mut silent, mut slow) = (server.connect().await, server.connect().await);
        // A request that never ends, little by little.
        write(&mut slow, "GET / HTTP/1.1\r\n").await;
        let (mut reading, mut writing) = slow.split();
        let drip = async {
            for n in 0.. {
                sleep(WAITS.first / 8).await;
                let line = format!("x-{n}: a\r\n");
                if writing.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        };
        let mut all = Vec::new();
        let end = timeout(LONG, async {
            tokio::select! {
                end = reading.read_to_end(&mut all) => drop(end),
                () = drip => {}
            }
        });
        let ((after, said), end) = tokio::join!(closed(&mut silent), end);
        end.expect("it is still open");
        assert!(after >= WAITS.first / 2 && said.is_empty(), "{after:?}");
        assert!(all.is_empty());
    }

    #[tokio::test]
    async fn keeps_the_ones_that_are_used() {
        let server = server().await;
        let mut stream = server.connect().await;
        // Longer than for the first one, as a proxy needs.
        for _ in 0..3 {
            ask(&mut stream, "/").await;
            let answer = read_until(&mut stream, "Some(127.0.0.1)").await;
            assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
            sleep(WAITS.first * 3 / 2).await;
        }
        ask(&mut stream, "/slow").await;
        read_until(&mut stream, "200 OK").await;
        let (after, _) = closed(&mut stream).await;
        assert!(after >= WAITS.next / 2, "{after:?}");
    }

    #[tokio::test]
    async fn keeps_the_pages_that_listen() {
        let server = server().await;
        let mut stream = server.connect().await;
        ask(&mut stream, "/live").await;
        read_until(&mut stream, "before").await;
        let end = timeout(WAITS.next * 2, stream.read_u8()).await;
        assert!(end.is_err(), "{end:?}");
    }

    #[tokio::test]
    async fn waits_for_a_slow_content_but_not_forever() {
        let server = server().await;
        let start = "POST /file HTTP/1.1\r\nhost: a\r\ncontent-length: 6\r\n\r\n";
        let mut stream = server.connect().await;
        write(&mut stream, start).await;
        for part in ["a", "b", "c", "d", "e", "f"] {
            sleep(WAITS.content / 2).await;
            write(&mut stream, part).await;
        }
        read_until(&mut stream, "abcdef").await;

        let mut stream = server.connect().await;
        write(&mut stream, &format!("{start}abc")).await;
        let (_, said) = closed(&mut stream).await;
        assert!(said.starts_with("HTTP/1.1 400"), "{said}");
    }

    #[tokio::test]
    async fn finishes_what_it_was_answering() {
        let server = server().await;
        let [mut slow, mut idle, _silent] = [
            server.connect().await,
            server.connect().await,
            server.connect().await,
        ];
        ask(&mut idle, "/").await;
        read_until(&mut idle, "Some").await;
        ask(&mut slow, "/slow").await;
        sleep(Duration::from_millis(100)).await;
        server.close.send(()).unwrap();
        let (answer, (after, _)) = tokio::join!(read_until(&mut slow, "200 OK"), closed(&mut idle));
        assert!(answer.contains("connection: close"), "{answer}");
        assert!(after < WAITS.next / 2, "{after:?}");
        timeout(LONG, server.running).await.unwrap().unwrap();
        assert!(TcpStream::connect(server.address).await.is_err());
    }
}

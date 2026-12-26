//! What a browser does, without drawing anything: its connection, its cookie and its requests.

use http_body_util::{BodyExt, Full};
use hyper::{
    HeaderMap, Method, Request, Response,
    body::{Bytes, Incoming},
    client::conn::http1::{self, SendRequest},
};
use hyper_util::rt::TokioIo;
use std::{
    error::Error,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpStream, time::timeout};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// Nobody waits longer than this for a page.
const PATIENCE: Duration = Duration::from_secs(15);

/// Which application, and the session to use there.
#[derive(Clone)]
pub struct Target {
    /// The one of each copy of the application.
    pub addresses: Arc<[SocketAddr]>,
    /// Which of them is next: each connection goes to another, as with a proxy.
    pub next: Arc<AtomicUsize>,
    pub host: Arc<str>,
    pub cookie: Arc<str>,
}

/// One request. The rest of its headers are always the same.
#[derive(Clone)]
pub struct Ask {
    pub method: Method,
    pub path: String,
    pub form: String,
    /// The address it says to come from, as a proxy would. The limit on attempts counts by it.
    pub from: Option<String>,
}

impl Ask {
    pub fn get(path: impl Into<String>) -> Self {
        Self::new(Method::GET, path, "")
    }

    pub fn new(method: Method, path: impl Into<String>, form: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            form: form.into(),
            from: None,
        }
    }
}

pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Bytes,
}

pub struct Connection {
    target: Target,
    sender: SendRequest<Full<Bytes>>,
}

impl Connection {
    pub async fn open(target: &Target) -> Result<Self> {
        let next = target.next.fetch_add(1, Ordering::Relaxed);
        let address = target.addresses[next % target.addresses.len()];
        let stream = timeout(PATIENCE, TcpStream::connect(address)).await??;
        stream.set_nodelay(true)?;
        let (sender, connection) = http1::handshake(TokioIo::new(stream)).await?;
        // It ends when `sender` and the last answer are dropped.
        tokio::spawn(connection);
        Ok(Self {
            target: target.clone(),
            sender,
        })
    }

    /// The answer as soon as its headers arrive.
    pub async fn start(&mut self, ask: Ask) -> Result<Response<Incoming>> {
        let mut request = Request::builder()
            .method(ask.method)
            .uri(ask.path)
            .header("host", &*self.target.host)
            .header("cookie", &*self.target.cookie)
            .header("accept-encoding", "gzip, deflate, br, zstd")
            .header("content-type", "application/x-www-form-urlencoded");
        if let Some(from) = ask.from {
            request = request.header("x-forwarded-for", from);
        }
        self.sender.ready().await?;
        let request = request.body(Full::from(ask.form))?;
        let late = |_| "it takes too long to answer";
        Ok(timeout(PATIENCE, self.sender.send_request(request))
            .await
            .map_err(late)??)
    }

    pub async fn ask(&mut self, ask: Ask) -> Result<Answer> {
        let (parts, body) = self.start(ask).await?.into_parts();
        Ok(Answer {
            status: parts.status.as_u16(),
            headers: parts.headers,
            body: body.collect().await?.to_bytes(),
        })
    }
}

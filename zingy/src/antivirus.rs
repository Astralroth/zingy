use crate::WebError;
use std::{io, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

/// How long to wait for the antivirus to be there.
const CONNECT: Duration = Duration::from_secs(5);
/// And for its answer. Large files, or several at once, take their time.
const ANSWER: Duration = Duration::from_secs(60);
const PIECE: usize = 64 * 1024;

/// Looks for viruses in the files that people send, with [ClamAV](https://www.clamav.net) on your
/// server. Ask it before keeping a file:
///
/// ```no_run
/// use zingy::{Antivirus, Scan, WebError};
///
/// async fn keep(antivirus: &Antivirus, file: &[u8]) -> Result<(), WebError> {
///     match antivirus.scan(file).await? {
///         Scan::Clean => { /* … keep it … */ }
///         Scan::Virus(name) => { /* … tell them, and don't keep it … */ }
///     }
///     Ok(())
/// }
/// ```
///
/// It needs its service, `clamd`, listening. In Ubuntu it is the package `clamav-daemon`, which
/// listens on the file `/run/clamav/clamd.ctl`, and `freshclam` keeps it up to date. It uses
/// more than 1 GB of memory.
///
/// # What to know
///
/// - If it can't look at a file, it is an error and never [`Scan::Clean`].
/// - The file travels as it is, without encryption: have it on the same computer, or in a network
///   that is only yours. And don't let others reach its port, because it has no password.
/// - Its `StreamMaxLength` says how large a file can be: 25 MB in Ubuntu. Over it, it is an error.
/// - It finds what it knows. A new virus, or one in a file with a password, goes through: files
///   also need to be sent as a download, and never opened as a page of yours.
#[derive(Clone, Debug)]
pub struct Antivirus {
    address: Arc<str>,
    answer: Duration,
}

/// What [`Antivirus::scan`] says about a file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "a file with a virus must not be kept"]
pub enum Scan {
    Clean,
    /// With the name that ClamAV gives it.
    Virus(String),
}

impl Antivirus {
    /// `address` is where `clamd` listens: `127.0.0.1:3310` or, in Linux, a file such as
    /// `/run/clamav/clamd.ctl`. It isn't used until it is asked for something.
    pub fn new(address: &str) -> Self {
        Self {
            address: address.into(),
            answer: ANSWER,
        }
    }

    /// Whether it is there and answers. Call it when your application starts, to know about a
    /// wrong address before the first file.
    pub async fn check(&self) -> Result<(), WebError> {
        match self.ask("PING", None).await?.as_str() {
            "PONG" => Ok(()),
            other => Err(self.strange(other)),
        }
    }

    /// Looks for viruses in a file. If the antivirus doesn't answer it is [`WebError::Busy`], and
    /// [`WebError::Internal`] if it can't look at it, for example because it is too large.
    pub async fn scan(&self, content: &[u8]) -> Result<Scan, WebError> {
        let answer = self.ask("INSTREAM", Some(content)).await?;
        let said = answer.strip_prefix("stream: ").unwrap_or(&answer);
        if said == "OK" {
            return Ok(Scan::Clean);
        }
        match said.strip_suffix(" FOUND") {
            Some(name) => Ok(Scan::Virus(name.into())),
            None => Err(self.strange(said)),
        }
    }

    fn strange(&self, answer: &str) -> WebError {
        let address = &self.address;
        WebError::Internal(format!("the antivirus at {address} answered: {answer:?}"))
    }

    async fn ask(&self, command: &str, content: Option<&[u8]>) -> Result<String, WebError> {
        let failed = |error: io::Error| {
            WebError::Busy(format!("the antivirus at {}: {error}", self.address))
        };
        #[cfg(unix)]
        if self.address.starts_with('/') {
            let stream = tokio::net::UnixStream::connect(&*self.address);
            let stream = within(CONNECT, stream).await.map_err(failed)?;
            let answer = within(self.answer, talk(stream, command, content)).await;
            return answer.map_err(failed);
        }
        let stream = TcpStream::connect(&*self.address);
        let stream = within(CONNECT, stream).await.map_err(failed)?;
        let answer = within(self.answer, talk(stream, command, content)).await;
        answer.map_err(failed)
    }
}

async fn within<T>(limit: Duration, what: impl Future<Output = io::Result<T>>) -> io::Result<T> {
    let late = |_| io::Error::new(io::ErrorKind::TimedOut, "it takes too long to answer");
    timeout(limit, what).await.map_err(late)?
}

/// One command, with its answer.
async fn talk(
    stream: impl AsyncRead + AsyncWrite,
    command: &str,
    content: Option<&[u8]>,
) -> io::Result<String> {
    let (mut read, mut write) = tokio::io::split(Box::pin(stream));
    let send = async {
        // With `z`, both the command and the answer end with a zero.
        write.write_all(format!("z{command}\0").as_bytes()).await?;
        if let Some(content) = content {
            for piece in content.chunks(PIECE) {
                let size = piece.len() as u32;
                write.write_all(&size.to_be_bytes()).await?;
                write.write_all(piece).await?;
            }
            write.write_all(&[0; 4]).await?;
        }
        write.flush().await
    };
    let mut answer = Vec::new();
    // Its answers are short. It doesn't close the connection until it is asked for something else.
    let mut read = async || -> io::Result<()> {
        while !answer.contains(&0) && answer.len() < 4096 {
            if read.read_buf(&mut answer).await? == 0 {
                break;
            }
        }
        Ok(())
    };
    // If the file is too large, it says so without waiting for the rest.
    let (sent, received) = tokio::join!(send, read());
    let end = answer.iter().position(|byte| *byte == 0);
    let Some(end) = end else {
        // Without the zero, it was cut: "OK" could be the start of something else.
        received.and(sent)?;
        let error = "it closed the connection without answering";
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, error));
    };
    Ok(String::from_utf8_lossy(&answer[..end]).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// A `clamd` that receives what it is sent, answers this and closes. Returns also what it
    /// received.
    async fn clamd(answer: &'static [u8]) -> (Antivirus, tokio::task::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let received = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut received = Vec::new();
            while !received.ends_with(&[0; 4]) && received != b"zPING\0" {
                assert!(stream.read_buf(&mut received).await.unwrap() > 0);
            }
            stream.write_all(answer).await.unwrap();
            received
        });
        (Antivirus::new(&address), received)
    }

    async fn says(answer: &'static [u8]) -> Result<Scan, WebError> {
        clamd(answer).await.0.scan(b"a file").await
    }

    #[tokio::test]
    async fn understands_what_it_says() {
        assert_eq!(says(b"stream: OK\0").await.unwrap(), Scan::Clean);
        let virus = says(b"stream: Win.Test.EICAR_HDB-1 FOUND\0").await;
        assert_eq!(virus.unwrap(), Scan::Virus("Win.Test.EICAR_HDB-1".into()));
        for strange in [
            &b"INSTREAM size limit exceeded. ERROR\0"[..],
            b"stream: Can't allocate memory ERROR\0",
            b"NOT OK\0",
            b"\0",
        ] {
            let error = says(strange).await;
            assert!(matches!(error, Err(WebError::Internal(_))), "{error:?}");
        }
        // Cut.
        for cut in [&b""[..], b"stream: OK"] {
            let error = says(cut).await;
            assert!(matches!(error, Err(WebError::Busy(_))), "{error:?}");
        }
        assert!(clamd(b"PONG\0").await.0.check().await.is_ok());
        assert!(clamd(b"HTTP/1.1 400\0").await.0.check().await.is_err());
    }

    #[tokio::test]
    async fn sends_the_file_in_pieces() {
        let content = vec![7; PIECE + 3];
        let (antivirus, received) = clamd(b"stream: OK\0").await;
        assert_eq!(antivirus.scan(&content).await.unwrap(), Scan::Clean);
        let mut expected = b"zINSTREAM\0\0\x01\0\0".to_vec();
        expected.extend(&content[..PIECE]);
        expected.extend([0, 0, 0, 3, 7, 7, 7, 0, 0, 0, 0]);
        assert!(received.await.unwrap() == expected);
    }

    #[tokio::test]
    async fn is_never_clean_without_an_answer() {
        // Nobody listens there any more.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let mut antivirus = Antivirus::new(&address);
        // It accepts the connection, and says nothing.
        antivirus.answer = Duration::from_millis(50);
        let late = antivirus.scan(b"a").await;
        assert!(matches!(late, Err(WebError::Busy(_))), "{late:?}");
        drop(listener);
        for address in [address.as_str(), "/there/is/nothing", "wrong"] {
            let error = Antivirus::new(address).scan(b"a").await;
            assert!(matches!(error, Err(WebError::Busy(_))), "{error:?}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn listens_on_a_file_too() {
        let path = std::env::temp_dir().join(format!("zingy-clamd-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = tokio::net::UnixListener::bind(&path).unwrap();
        let antivirus = Antivirus::new(path.to_str().unwrap());
        let server = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            stream.write_all(b"PONG\0").await.unwrap();
            stream
        };
        let (answer, _) = tokio::join!(antivirus.check(), server);
        std::fs::remove_file(&path).unwrap();
        answer.unwrap();
    }

    /// The test file that every antivirus knows, which does nothing. In two parts, so that they
    /// don't take this one for it.
    fn harmless() -> String {
        let start = r"X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR";
        format!("{start}-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*")
    }

    /// `TEST_CLAMAV` is its address.
    #[tokio::test]
    #[ignore = "needs ClamAV"]
    async fn clamav() {
        let address = std::env::var("TEST_CLAMAV").expect("TEST_CLAMAV");
        let antivirus = Antivirus::new(&address);
        antivirus.check().await.unwrap();
        let large = vec![7; 10 * 1024 * 1024];
        for clean in [&b""[..], b"hello", &large] {
            assert_eq!(antivirus.scan(clean).await.unwrap(), Scan::Clean);
        }
        let virus = antivirus.scan(harmless().as_bytes()).await.unwrap();
        assert!(
            matches!(&virus, Scan::Virus(name) if name.contains("Eicar")),
            "{virus:?}"
        );
        // Over its limit.
        let huge = vec![7; 120 * 1024 * 1024];
        let error = antivirus.scan(&huge).await;
        assert!(error.is_err(), "{error:?}");
    }
}

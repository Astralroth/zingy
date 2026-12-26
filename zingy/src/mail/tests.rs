use super::*;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

const TO: &str = "ana@example.com";

/// What it answers to a line, instead of accepting it. Without any, it closes the connection.
type Answer = Option<Option<&'static str>>;

/// A mail server that keeps what it receives.
struct Server {
    port: u16,
    /// The commands and the emails, each line with its end.
    received: Arc<Mutex<Vec<String>>>,
    /// Only the emails that it accepted.
    emails: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// `answer` receives the number of the connection, from 0, and the line, which is empty when
    /// it connects.
    fn new(answer: impl Fn(usize, &str) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            port: listener.local_addr().unwrap().port(),
            received: Arc::default(),
            emails: Arc::default(),
        };
        let answer = Arc::new(answer);
        let (received, emails) = (server.received.clone(), server.emails.clone());
        thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let (answer, stream) = (answer.clone(), stream.unwrap());
                let (received, emails) = (received.clone(), emails.clone());
                thread::spawn(move || {
                    // An error is only that the other side has closed.
                    let _ = attend(stream, &received, &emails, |line| answer(n, line));
                });
            }
        });
        server
    }

    fn accepting() -> Self {
        Self::new(|_, _| None)
    }

    fn settings(&self) -> MailSettings {
        MailSettings {
            host: "127.0.0.1".into(),
            port: self.port,
            security: Security::None,
            login: None,
            from: "Tasks <tasks@example.com>".into(),
        }
    }

    fn mailer(&self) -> Mailer {
        Mailer::new(&self.settings()).unwrap()
    }

    fn received(&self) -> String {
        self.received.lock().unwrap().concat()
    }

    fn emails(&self) -> Vec<String> {
        self.emails.lock().unwrap().clone()
    }

    /// The only one that it accepted.
    fn email(&self) -> String {
        let emails = self.emails();
        assert_eq!(emails.len(), 1);
        emails.into_iter().next().unwrap()
    }
}

fn attend(
    mut stream: TcpStream,
    received: &Mutex<Vec<String>>,
    emails: &Mutex<Vec<String>>,
    answer: impl Fn(&str) -> Answer,
) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?);
    let mut email: Option<String> = None;
    let mut line = String::new();
    loop {
        let command = line.trim_end().to_owned();
        let usual = match (&mut email, command.as_str()) {
            (Some(_), ".") => "250 ok",
            (Some(content), _) => {
                content.push_str(&line);
                ""
            }
            (None, "") => "220 test",
            (None, "DATA") => "354 go on",
            (None, _) => "250 ok",
        };
        if !usual.is_empty() {
            let answer = answer(&command).unwrap_or(Some(usual));
            let Some(answer) = answer else {
                return Ok(());
            };
            if answer.starts_with('2')
                && command == "."
                && let Some(email) = email.take()
            {
                emails.lock().unwrap().push(email);
            } else if command == "." {
                email = None;
            } else if answer.starts_with("354") {
                email = Some(String::new());
            }
            stream.write_all(format!("{answer}\r\n").as_bytes())?;
        }
        line.clear();
        if lines.read_line(&mut line)? == 0 {
            return Ok(());
        }
        // Anything else could be read as two lines.
        assert!(line.ends_with("\r\n") && !line[..line.len() - 2].contains(['\r', '\n']));
        assert!(line.len() <= 1000, "{} bytes", line.len());
        received.lock().unwrap().push(line.clone());
    }
}

fn email() -> Email {
    Email::new(TO, "Hello", "How are you?")
}

async fn fails(server: &Server, email: &Email) -> String {
    server.mailer().send(email).await.unwrap_err().to_string()
}

/// The part of an email after its headers, without quoted-printable.
fn content(part: &str) -> String {
    let (headers, body) = part.split_once("\r\n\r\n").unwrap();
    if !headers.contains("Content-Transfer-Encoding: quoted-printable") {
        return body.into();
    }
    let body = body.replace("=\r\n", "");
    let mut pieces = body.split('=');
    let mut bytes = pieces.next().unwrap().as_bytes().to_vec();
    for piece in pieces {
        bytes.push(u8::from_str_radix(&piece[..2], 16).unwrap());
        bytes.extend(piece[2..].bytes());
    }
    String::from_utf8(bytes).unwrap()
}

#[tokio::test]
async fn sends() {
    let server = Server::accepting();
    let mailer = server.mailer();
    mailer.send(&email()).await.unwrap();
    mailer.send(&email()).await.unwrap();
    let received = server.received();
    assert!(received.contains("MAIL FROM:<tasks@example.com>\r\n"));
    assert!(received.contains("RCPT TO:<ana@example.com>\r\n"));
    let emails = server.emails();
    assert_eq!(emails.len(), 2);
    for part in [
        "From: Tasks <tasks@example.com>\r\n",
        "To: ana@example.com\r\n",
        "Subject: Hello\r\n",
        "Date: ",
        "Content-Type: text/plain; charset=utf-8\r\n",
        "\r\n\r\nHow are you?\r\n",
    ] {
        assert!(emails[0].contains(part), "{part} {}", emails[0]);
    }
    let id = |email: &str| {
        let line = email.lines().find(|line| line.starts_with("Message-ID: <"));
        line.unwrap().to_owned()
    };
    assert!(id(&emails[0]).ends_with("@example.com>"));
    assert_ne!(id(&emails[0]), id(&emails[1]));
}

#[tokio::test]
async fn sends_with_format() {
    let server = Server::accepting();
    let words = "Tu contraseña está lista y puedes usarla desde este momento";
    let html = html! { p style="color: red" { (words) " <now>" } };
    let email = Email::new(TO, "A <b> & c", words).html(html);
    server.mailer().send(&email).await.unwrap();
    let sent = server.email();
    let (headers, _) = sent.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("Content-Type: multipart/alternative;"));
    let boundary = headers.split("boundary=\"").nth(1).unwrap();
    let boundary = format!("--{}", boundary.split('"').next().unwrap());
    let parts: Vec<&str> = sent.split(&boundary).collect();
    assert_eq!(parts.len(), 4, "{sent}");
    // The last one is the preferred.
    assert!(parts[1].contains("Content-Type: text/plain; charset=utf-8"));
    assert_eq!(content(parts[1]).trim_end(), words);
    assert!(parts[2].contains("Content-Type: text/html; charset=utf-8"));
    let page = content(parts[2]);
    assert!(page.starts_with("<!DOCTYPE html><html><head><meta charset=\"utf-8\">"));
    assert!(page.contains("<title>A &lt;b&gt; &amp; c</title>"));
    let body = format!("<body><p style=\"color: red\">{words} &lt;now&gt;</p></body></html>");
    assert!(page.trim_end().ends_with(&body), "{page}");
}

#[test]
fn a_whole_page_is_left_as_it_is() {
    for page in [
        "<!DOCTYPE html><p>a",
        " \n<!doctype html><p>a",
        "<HTML><p>a",
    ] {
        assert_eq!(document("Hello", page), page);
    }
    for piece in ["", "<", "<p>ñ</p>", "ñandúñandú", "text"] {
        let page = document("Hello", piece);
        assert!(page.contains(&format!("<body>{piece}</body>")), "{page}");
    }
}

#[tokio::test]
async fn keeps_any_text() {
    let long = "a".repeat(5000);
    let lines = "ñandú ".repeat(1000);
    for text in [
        "",
        ".",
        "a\n.\nb",
        ".\r\n..\r\n.a",
        "a\n.\nMAIL FROM:<x@example.com>\n",
        "¿Cómo estás? Aquí todo sigue bien, y esperamos verte pronto en la oficina",
        "a\tb \nc ",
        &long,
        &lines,
    ] {
        let server = Server::accepting();
        let email = Email::new(TO, "Hello", text);
        server.mailer().send(&email).await.unwrap();
        // The dots at the start travel twice.
        let sent = server.email().replace("\r\n..", "\r\n.");
        let expected = text.replace("\r\n", "\n").replace('\n', "\r\n");
        let received = if sent.contains("Encoding: base64") {
            let lines = sent.split_once("\r\n\r\n").unwrap().1;
            assert_eq!(lines.replace("\r\n", ""), base64(text));
            expected.clone() + "\r\n"
        } else {
            content(&sent)
        };
        // The last line needs an end.
        let end = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\r\n"
        };
        let expected = expected + end;
        let short: String = text.chars().take(20).collect();
        assert!(received == expected, "{short:?} {sent}");
        assert_eq!(server.received().matches("MAIL FROM:<tasks@").count(), 1);
    }
    for text in ["🦀🦀🦀", "a\0b\x07\x1b", "a\rb", "\u{2028}\u{85}"] {
        let server = Server::accepting();
        let email = Email::new(TO, "Hello", text).html(html! { (text) });
        server.mailer().send(&email).await.unwrap();
        let sent = server.email();
        assert!(!sent.contains(['\0', '\x07', '\x1b']), "{sent}");
    }
}

#[tokio::test]
async fn nothing_else_goes_in_the_headers() {
    let long = "word ".repeat(1000);
    let unbroken = "a".repeat(5000);
    for (subject, line) in [
        ("", "Subject: \r\n"),
        (" \r\n ", "Subject: \r\n"),
        (
            "Hi\r\nBcc: eve@example.com",
            "Subject: Hi  Bcc: eve@example.com\r\n",
        ),
        (
            "Hi\nBcc: eve@example.com\n\nText",
            "Subject: Hi Bcc: eve@example.com  Text\r\n",
        ),
        ("a\0b\x7fc\rd", "Subject: a b c d\r\n"),
        // "Contraseña".
        ("Contraseña", "Subject: =?utf-8?b?Q29udHJhc2XDsWE=?=\r\n"),
        ("ñ\r\nBcc: eve@example.com", "Subject: =?utf-8?b?"),
        ("ñ\u{2028}Bcc: eve@example.com", "Subject: =?utf-8?b?"),
        (&long, "Subject: word word"),
        (&unbroken, "Subject: =?utf-8?b?YWFh"),
    ] {
        let server = Server::accepting();
        let email = Email::new(TO, subject, "Text");
        server.mailer().send(&email).await.unwrap();
        let sent = server.email();
        let short: String = subject.chars().take(20).collect();
        assert!(sent.contains(line), "{short:?} {sent}");
        assert!(!sent.contains("\nBcc:") && sent.is_ascii(), "{sent}");
        assert_eq!(server.received().matches("RCPT TO:").count(), 1);
    }
}

#[tokio::test]
async fn refuses_wrong_addresses() {
    let server = Server::accepting();
    let long = format!("{}@example.com", "a".repeat(5000));
    for to in [
        "",
        " ",
        "ana",
        "@",
        "ana@",
        "@example.com",
        " ana@example.com",
        "ana@example.com ",
        "ana@example.com\r\n",
        "ana@example.com\r\nRCPT TO:<eve@example.com>",
        "ana@example.com>\r\nDATA",
        "\"a\r\nb\"@example.com",
        "ana@example.com, eve@example.com",
        "ana@example.com,eve@example.com",
        "Ana <ana@example.com>",
        "<ana@example.com>",
        "ana@exam ple.com",
        "a\0na@example.com",
        "ana@example.com> SIZE=1",
        &long,
    ] {
        let error = fails(&server, &Email::new(to, "Hello", "Text")).await;
        assert_eq!(error, "the address is not valid", "{to:?}");
    }
    assert_eq!(server.received(), "");
}

#[tokio::test]
async fn sends_to_any_valid_address() {
    // As they are, or not at all: never to someone else.
    let server = Server::new(|_, line| {
        let extensions = "250-test\r\n250-8BITMIME\r\n250 SMTPUTF8";
        line.starts_with("EHLO").then_some(Some(extensions))
    });
    for to in [
        "ana.perez+tag@example.com",
        "o'hara@example.com",
        "\"ana, eve\"@example.com",
        "\"ana@home\"@example.com",
        "ñandú@example.com",
        "ana@ñandú.example.com",
    ] {
        server
            .mailer()
            .send(&Email::new(to, "Hello", "Text"))
            .await
            .unwrap();
        let received = server.received();
        assert!(received.contains(&format!("RCPT TO:<{to}>")), "{received}");
    }
    assert_eq!(server.received().matches("RCPT TO:").count(), 6);

    // It isn't sent to a server that would not understand it.
    let server = Server::accepting();
    let error = fails(&server, &Email::new("ñandú@example.com", "Hello", "Text")).await;
    assert!(
        error.contains("SMTPUTF8") && !error.contains("ñandú"),
        "{error}"
    );
    assert!(!server.received().contains("MAIL"));
}

#[tokio::test]
async fn the_sender_can_have_any_name() {
    for (from, line) in [
        ("tasks@example.com", "From: tasks@example.com\r\n"),
        (
            "\"Tasks, Inc.\" <tasks@example.com>",
            "From: =?utf-8?b?VGFza3MsIEluYy4=?= <tasks@example.com>\r\n",
        ),
        (
            "Peña <tasks@example.com>",
            "From: =?utf-8?b?UGXDsWE=?= <tasks@example.com>\r\n",
        ),
    ] {
        let server = Server::accepting();
        let settings = MailSettings {
            from: from.into(),
            ..server.settings()
        };
        let mailer = Mailer::new(&settings).unwrap();
        mailer.send(&email()).await.unwrap();
        assert!(server.email().contains(line), "{}", server.email());
    }
}

#[tokio::test]
async fn says_why_without_personal_data() {
    // What it answers to the address, and what is told.
    for (answer, told) in [
        (
            "550 5.1.1 <ANA@example.com>: no such user ana",
            "answered 550: 5.1.1 <…>: no such user …",
        ),
        (
            "550-5.1.1 The account ana@example.com\r\n550 5.1.1 does not exist",
            "answered 550: 5.1.1 The account … does not exist",
        ),
        (
            "451 4.7.1 Greylisted, try again later",
            "answered 451: 4.7.1 Greylisted, try again later",
        ),
        ("550 bounce+ana=example.com@x.example", "answered 550: …"),
        (
            "554 blocked: url=https://example.com/password?token=0123456789abcdef.",
            "answered 554: blocked: url=….",
        ),
        (
            "554 the subject \"Your password\" is not allowed",
            "answered 554: the subject \"…\" is not allowed",
        ),
    ] {
        let server = Server::new(move |_, line| line.starts_with("RCPT").then_some(Some(answer)));
        let link = "https://example.com/password?token=0123456789abcdef";
        let email = Email::new(TO, "Your password", format!("Open {link}"));
        let error = server.mailer().send(&email).await.unwrap_err();
        assert!(error.to_string().ends_with(told), "{error}");
        assert!(!format!("{error:?}").contains("example.com"), "{error:?}");
        assert!(matches!(WebError::from(error), WebError::Internal(text) if text.ends_with(told)));
        assert!(server.emails().is_empty());
    }
}

#[test]
fn hides_only_what_it_must() {
    for (text, whole, shown) in [
        ("banana ana Ana. anab", "ana", "banana … …. anab"),
        ("5.1.1 1 user", "", "5.1.1 1 user"),
        ("a\r\nb\0c", "", "a  b c"),
        ("ÑANDÚ x", "ñandú", "… x"),
        ("aa", "aaa", "aa"),
        ("x@y", "", "…"),
        ("", "a", ""),
    ] {
        assert_eq!(without(text, &[whole], ""), shown);
    }
    // Also if the server cuts it.
    let link = "https://example.com/reset?token=0123456789";
    let text = "bad https://example.com/reset?tok… and authentication";
    assert_eq!(without(text, &[], link), "bad …… and authentication");
    assert_eq!(without(&"ñ ".repeat(5000), &[], "").chars().count(), 500);
}

#[test]
fn a_long_answer_does_not_stop_everything() {
    let link = "https://example.com/password?token=0123456789abcdef";
    let text = format!("{link} no {}", "x".repeat(100_000));
    let email = format!("{link} {}", "y".repeat(1_000_000));
    let start = std::time::Instant::now();
    let shown = without(&text, &[TO, link], &email);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert!(shown.starts_with("… no xxx"), "{shown}");
}

#[tokio::test]
async fn never_tells_the_password() {
    let (user, password) = ("tasks", "pass word ñ");
    let both = base64(&format!("\0{user}\0{password}"));
    for text in [password, &base64(password), &both, &both[..20]] {
        let answer: &'static str = format!("535 unknown: AUTH PLAIN {text}").leak();
        let server = Server::new(move |_, line| {
            if line.starts_with("EHLO") {
                Some(Some("250-test\r\n250 AUTH PLAIN"))
            } else {
                line.starts_with("AUTH").then_some(Some(answer))
            }
        });
        let settings = MailSettings {
            login: Some((user.into(), password.into())),
            ..server.settings()
        };
        let mut mailer = Mailer::new(&MailSettings {
            security: Security::Tls,
            ..settings.clone()
        })
        .unwrap();
        // Only here, where nobody else listens.
        (mailer.security, mailer.tls) = (Security::None, None);
        let error = mailer.send(&email()).await.unwrap_err();
        let expected = "the mail server answered 535: unknown: AUTH PLAIN …";
        assert_eq!(error.to_string(), expected);
        assert!(server.received().contains(&both), "{}", server.received());

        for debug in [format!("{settings:?}"), format!("{mailer:?}")] {
            assert!(!debug.contains(password) && !debug.contains(&both));
            assert!(debug.contains("tasks@example.com"), "{debug}");
        }
    }
    let email = email();
    assert_eq!(format!("{email:?}"), "Email { .. }");
}

#[test]
fn encodes_the_login() {
    for (text, expected) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("ñ🦀", "w7Hwn6aA"),
    ] {
        assert_eq!(base64(text), expected);
    }
}

#[tokio::test]
async fn fails_if_the_server_does() {
    // At each moment, with an error or closing.
    for moment in ["", "EHLO", "MAIL", "RCPT", "DATA", "."] {
        for answer in [
            Some("421 4.3.2 closing"),
            Some("554 no"),
            Some("what?"),
            None,
        ] {
            let server = Server::new(move |_, line| {
                let now = line.starts_with(moment) && line.is_empty() == moment.is_empty();
                now.then_some(answer)
            });
            let error = fails(&server, &email()).await;
            let code = answer.and_then(|answer| answer.split(' ').next());
            if let Some(code @ ("421" | "554")) = code {
                assert!(error.contains(&format!("answered {code}: ")), "{error}");
            }
            assert!(!error.is_empty() && server.emails().is_empty(), "{moment}");
        }
    }

    // Nobody listens there.
    let mut settings = Server::accepting().settings();
    settings.port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let error = Mailer::new(&settings).unwrap().send(&email()).await;
    assert!(error.unwrap_err().to_string().contains("onnection"));
}

#[tokio::test]
async fn sends_nothing_without_the_encryption_it_asks_for() {
    for security in [Security::StartTls, Security::Tls] {
        // One that doesn't offer it, and another that lies.
        for offers in [false, true] {
            let server = Server::new(move |_, line| {
                let offer = offers && line.starts_with("EHLO");
                offer.then_some(Some("250-test\r\n250-STARTTLS\r\n250 AUTH PLAIN"))
            });
            if security == Security::Tls && offers {
                continue;
            }
            let settings = MailSettings {
                security,
                login: Some(("tasks".into(), "secret".into())),
                ..server.settings()
            };
            let mut mailer = Mailer::new(&settings).unwrap();
            // The other one waits for a greeting.
            mailer.accept = Duration::from_millis(500);
            let error = mailer.send(&email()).await.unwrap_err().to_string();
            if security == Security::StartTls && !offers {
                assert_eq!(error, "STARTTLS is not supported on this server");
            }
            let received = server.received();
            for never in ["AUTH", "MAIL", "RCPT", "DATA"] {
                assert!(!received.contains(never), "{received}");
            }
        }
    }
}

#[tokio::test]
async fn does_not_wait_forever() {
    let start = std::time::Instant::now();
    for moment in ["EHLO", "."] {
        let server = Server::new(move |_, line| {
            if line.starts_with(moment) {
                thread::sleep(Duration::from_secs(20));
            }
            None
        });
        let mut mailer = server.mailer();
        mailer.accept = Duration::from_millis(300);
        let error = mailer.send(&email()).await.unwrap_err();
        assert_eq!(error.to_string(), "the mail server took too long");
    }

    // Once it is accepted, it isn't an error that would send it again.
    for goodbye in [None, Some("421 no"), Some("wait")] {
        let server = Server::new(move |_, line| {
            let now = line == "QUIT";
            if now && goodbye == Some("wait") {
                thread::sleep(Duration::from_secs(20));
            }
            now.then_some(goodbye)
        });
        server.mailer().send(&email()).await.unwrap();
        assert_eq!(server.emails().len(), 1);
    }
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn works_with_any_runtime() {
    let server = Server::accepting();
    // Made where there is none.
    let mailer = server.mailer();
    for _ in 0..2 {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(mailer.send(&email())).unwrap();
    }
    assert_eq!(server.emails().len(), 2);
}

fn read(vars: &[(&str, &str)]) -> Result<Option<MailSettings>, MailError> {
    let vars: HashMap<_, _> = vars.iter().copied().collect();
    MailSettings::read(|name| vars.get(name).map(ToString::to_string))
}

#[test]
fn reads_settings() {
    assert!(read(&[]).unwrap().is_none());
    assert!(
        read(&[("SMTP_HOST", ""), ("SMTP_PORT", "x")])
            .unwrap()
            .is_none()
    );
    let (host, from) = (("SMTP_HOST", "a"), ("SMTP_FROM", "Tasks <a@example.com>"));
    let login = [("SMTP_USER", "u"), ("SMTP_PASSWORD", "secret")];
    let settings = read(&[host, from, login[0], login[1]]).unwrap().unwrap();
    assert_eq!((settings.host.as_str(), settings.port), ("a", 587));
    assert_eq!(settings.security, Security::StartTls);
    assert_eq!(settings.login, Some(("u".into(), "secret".into())));
    assert_eq!(settings.from, "Tasks <a@example.com>");
    for (security, port, expected) in [
        ("tls", "", (Security::Tls, 465)),
        ("tls", "2465", (Security::Tls, 2465)),
        ("none", "", (Security::None, 25)),
        ("", "", (Security::StartTls, 587)),
    ] {
        let vars = [host, from, ("SMTP_SECURITY", security), ("SMTP_PORT", port)];
        let settings = read(&vars).unwrap().unwrap();
        assert_eq!((settings.security, settings.port), expected);
        assert!(settings.login.is_none());
    }
    for (vars, named) in [
        (&[host][..], "SMTP_FROM"),
        (&[host, ("SMTP_FROM", "Tasks")], "SMTP_FROM"),
        (
            &[host, ("SMTP_FROM", "a@example.com, b@example.com")],
            "SMTP_FROM",
        ),
        (
            &[host, ("SMTP_FROM", "a\r\nBcc: b <a@example.com>")],
            "SMTP_FROM",
        ),
        (&[host, ("SMTP_FROM", "a@example.com\n")], "SMTP_FROM"),
        (&[host, from, login[0]], "SMTP_PASSWORD"),
        (&[host, from, login[1]], "SMTP_USER"),
        (&[host, from, ("SMTP_SECURITY", "ssl")], "SMTP_SECURITY"),
        (&[host, from, ("SMTP_PORT", "x")], "SMTP_PORT"),
        (&[host, from, ("SMTP_PORT", "0")], "SMTP_PORT"),
        (&[host, from, ("SMTP_PORT", "65536")], "SMTP_PORT"),
        // The password would travel without encryption.
        (
            &[host, from, login[0], login[1], ("SMTP_SECURITY", "none")],
            "SMTP_SECURITY",
        ),
    ] {
        let error = read(vars).unwrap_err().to_string();
        assert!(
            error.contains(named) && !error.contains("secret"),
            "{error}"
        );
    }

    // The same for whoever writes them in the code.
    let right = read(&[host, from, login[0], login[1]]).unwrap().unwrap();
    assert!(Mailer::new(&right).is_ok());
    let security = Security::None;
    let error = Mailer::new(&MailSettings {
        security,
        ..right.clone()
    });
    assert!(error.unwrap_err().to_string().contains("SMTP_SECURITY"));
    let from = "x\n<a@example.com>".into();
    let error = Mailer::new(&MailSettings { from, ..right });
    assert!(error.unwrap_err().to_string().contains("SMTP_FROM"));
}

#[test]
fn reads_the_ones_of_other_versions() {
    let text = r#"{"to":"ana@example.com","subject":"Hello","text":"How are you?"}"#;
    assert_eq!(serde_json::to_string(&email()).unwrap(), text);
    let newer = r#"{"to":"a","subject":"b","text":"c","html":"<p>d","reply_to":["e"]}"#;
    let newer: Email = serde_json::from_str(newer).unwrap();
    assert_eq!(newer.html.as_deref(), Some("<p>d"));
    let older: Email = serde_json::from_str(text).unwrap();
    assert!(older.html.is_none() && older.text == "How are you?");
}

#[cfg(all(
    feature = "jobs",
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
mod with_jobs {
    use super::*;
    use crate::{
        Database, Jobs,
        jobs::Timing,
        test_database::{self, count},
    };

    const SOON: Duration = Duration::from_millis(50);

    fn jobs(db: &Database, server: &Server) -> Jobs {
        let quick = Timing {
            look: SOON,
            lease: Duration::from_secs(30),
            waits: [SOON; 5],
        };
        let jobs = Jobs::new(db.clone()).timing(quick);
        jobs.on("email", server.mailer().job())
    }

    async fn until_empty(db: &Database) {
        let empty = async {
            while count(db, "zingy_jobs").await > 0 {
                tokio::time::sleep(SOON).await;
            }
        };
        let limit = Duration::from_secs(30);
        tokio::time::timeout(limit, empty).await.expect("not sent");
    }

    async fn passes_everything(db: Database) {
        jobs(&db, &Server::accepting()).prepare().await.unwrap();
        tries_again(&db).await;
        survives_a_restart(&db).await;
        gives_up(&db).await;
    }

    async fn tries_again(db: &Database) {
        let server = Server::new(|n, line| match n {
            0 => line.starts_with("RCPT").then_some(Some("451 later")),
            1 => Some(None),
            _ => None,
        });
        let jobs = jobs(db, &server);
        let running = jobs.start();
        let text = "Ñandú 🦀 'x' \"y\"";
        let email = Email::new(TO, "Hello", text).html(html! { p { (text) } });
        jobs.add("email", &email).await.unwrap();
        until_empty(db).await;
        assert!(server.email().contains("multipart/alternative"));
        running.stop().await;
    }

    async fn survives_a_restart(db: &Database) {
        let server = Server::accepting();
        let before = jobs(db, &server);
        before.start().stop().await;
        before.add("email", &email()).await.unwrap();
        drop(before);
        assert_eq!(
            (count(db, "zingy_jobs").await, server.emails().len()),
            (1, 0)
        );
        let running = jobs(db, &server).start();
        until_empty(db).await;
        assert!(server.email().contains("How are you?"));
        running.stop().await;
    }

    async fn gives_up(db: &Database) {
        let answer = "550 5.1.1 no such user ana@example.com";
        let server = Server::new(move |_, line| line.starts_with("RCPT").then_some(Some(answer)));
        let jobs = jobs(db, &server);
        let running = jobs.start();
        jobs.add("email", &email()).await.unwrap();
        let limit = std::time::Instant::now() + Duration::from_secs(30);
        let failed = loop {
            if let Some(failed) = jobs.failed().await.unwrap().pop() {
                break failed;
            }
            assert!(std::time::Instant::now() < limit, "it doesn't give up");
            tokio::time::sleep(SOON).await;
        };
        let expected = "the mail server answered 550: 5.1.1 no such user …";
        assert_eq!(failed.error, expected);
        assert_eq!(server.received().matches("RCPT").count(), 6);
        running.stop().await;
    }

    #[cfg(feature = "postgres")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs PostgreSQL"]
    async fn postgres() {
        test_database::postgres("mail", passes_everything).await;
    }

    #[cfg(feature = "mysql")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs MySQL"]
    async fn mysql() {
        test_database::mysql("mail", passes_everything).await;
    }

    #[cfg(feature = "sqlserver")]
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs SQL Server"]
    async fn sql_server() {
        test_database::sql_server("mail", passes_everything).await;
    }
}

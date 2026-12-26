//! Sends an email through your mail server, to check its settings. It needs no database:
//!
//! ```sh
//! SMTP_HOST=smtp.example.com SMTP_FROM=tasks@example.com cargo run -p examples --bin emails -- ana@example.com
//! ```
//!
//! With the server's user and password in `SMTP_USER` and `SMTP_PASSWORD`, if it asks for them.

use zingy::{Email, Mailer, mail::MailSettings, prelude::*};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let to = std::env::args().nth(1).ok_or("write who it is for")?;
    let settings = MailSettings::from_env()?.ok_or("set SMTP_HOST, the mail server")?;
    let mailer = Mailer::new(&settings)?;
    let email = welcome(&to, "Ana", "http://localhost:3000");
    mailer.send(&email).await?;
    println!("The mail server has accepted it.");
    Ok(())
}

fn welcome(to: &str, name: &str, address: &str) -> Email {
    let text = format!("Hello, {name}.\n\nYour tasks are at {address}");
    Email::new(to, "Welcome", text).html(html! {
        p { "Hello, " (name) "." }
        p { a href=(address) { "See your tasks" } }
    })
}

#[tokio::test]
async fn sends_it() {
    let (port, received) = mail_server().await;
    let settings = [
        ("SMTP_HOST", "127.0.0.1".to_owned()),
        ("SMTP_PORT", port.to_string()),
        ("SMTP_SECURITY", "none".to_owned()),
        ("SMTP_FROM", "tasks@example.com".to_owned()),
    ];
    let var = |name: &str| {
        let found = settings.iter().find(|(key, _)| *key == name);
        found.map(|(_, value)| value.clone())
    };
    let mailer = Mailer::new(&MailSettings::read(var).unwrap().unwrap()).unwrap();
    let email = welcome("ana@example.com", "<Ana>", "http://localhost:3000");
    mailer.send(&email).await.unwrap();

    let received = received.await.unwrap();
    assert!(received.contains("RCPT TO:<ana@example.com>"), "{received}");
    assert!(received.contains("Subject: Welcome"), "{received}");
    assert!(received.contains("Hello, <Ana>."), "{received}");
    assert!(received.contains("Hello, &lt;Ana&gt;."), "{received}");
}

/// A mail server for one email, which goes nowhere: its port, and what it receives.
#[cfg(test)]
async fn mail_server() -> (u16, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received = tokio::spawn(async move {
        let (socket, _) = listener.accept().await.unwrap();
        let mut socket = BufReader::new(socket);
        let (mut all, mut answer, mut in_email) = (String::new(), "220 Hello\r\n", false);
        loop {
            socket.write_all(answer.as_bytes()).await.unwrap();
            let start = all.len();
            socket.read_line(&mut all).await.unwrap();
            // The email ends with a line that only has a dot.
            while in_email && !all.ends_with("\r\n.\r\n") {
                assert_ne!(socket.read_line(&mut all).await.unwrap(), 0);
            }
            answer = match &all[start..] {
                "" | "QUIT\r\n" => return all,
                "DATA\r\n" => "354 Go on\r\n",
                _ => "250 Yes\r\n",
            };
            in_email = answer.starts_with("354");
        }
    });
    (port, received)
}

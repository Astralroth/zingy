//! The application being measured: the demo, started here, or another that is already running.

use crate::client::{Ask, Connection, Result, Target};
use hyper::Method;
use std::{
    env, fs,
    net::{SocketAddr, ToSocketAddrs},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::process::{Child, Command};

const EMAIL: &str = "load@example.com";
const PASSWORD: &str = "only for the load test";

pub struct Application {
    pub target: Target,
    pub email: String,
    pub password: String,
    /// To know its memory.
    pub processes: Vec<u32>,
    /// Closes with this program.
    _child: Option<Child>,
}

impl Application {
    /// Starts the demo with its data in memory, and creates its first account.
    pub async fn demo(program: &Path, folder: &Path) -> Result<Self> {
        let logs = folder.join("logs");
        if logs.exists() {
            fs::remove_dir_all(&logs)?;
        }
        // An empty value counts as none, and hides the one of a `.env`: this never uses a real
        // database nor a mail server.
        let mut command = Command::new(program);
        for name in ["DB_HOST", "SMTP_HOST", "PUBLIC_URL"] {
            command.env(name, "");
        }
        let child = command
            .env_remove("ZINGY_RELOAD")
            .env("HOST", "127.0.0.1")
            .env("PORT", "0")
            // As in a server: a console would be slower than the application.
            .env("LOG_DIR", &logs)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()?;
        let mut log = String::new();
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            for file in fs::read_dir(&logs).into_iter().flatten().flatten() {
                log = fs::read_to_string(file.path())?;
            }
            if log.contains("Listening on") {
                break;
            }
        }
        let after = |text: &str| {
            let rest = log.split_once(text)?.1;
            rest.split_whitespace().next().map(str::to_owned)
        };
        let host = after("Listening on http://").ok_or("the demo doesn't start")?;
        let token = after("/setup?token=").ok_or("the demo already has accounts")?;
        let target = Target {
            addresses: [host.parse()?].into(),
            next: Arc::default(),
            host: host.as_str().into(),
            cookie: "".into(),
        };
        let form = format!(
            "token={token}&name=Load&email={EMAIL}&password={0}&repeat={0}",
            encode(PASSWORD)
        );
        let setup = Ask::new(Method::POST, "/setup", form);
        let answer = Connection::open(&target).await?.ask(setup).await?;
        if answer.status != 200 {
            return Err(format!("the first account can't be created: {}", answer.status).into());
        }
        let processes = child.id().into_iter().collect();
        Self {
            target,
            email: EMAIL.into(),
            password: PASSWORD.into(),
            processes,
            _child: Some(child),
        }
        .signed_in()
        .await
    }

    /// One that somebody else started, with all its copies.
    pub async fn running(urls: &[String], elsewhere: bool, processes: Vec<u32>) -> Result<Self> {
        let copies = urls.iter().map(|url| find(url, elsewhere));
        let copies = copies.collect::<Result<Vec<_>>>()?;
        let host = copies.first().ok_or("which one?")?.0.as_str().into();
        let variable = |name: &str| env::var(name).map_err(|_| format!("set {name}"));
        Self {
            target: Target {
                addresses: copies.iter().map(|(_, address)| *address).collect(),
                next: Arc::default(),
                host,
                cookie: "".into(),
            },
            email: variable("LOAD_EMAIL")?,
            password: variable("LOAD_PASSWORD")?,
            processes,
            _child: None,
        }
        .signed_in()
        .await
    }

    async fn signed_in(mut self) -> Result<Self> {
        let mut connection = Connection::open(&self.target).await?;
        let answer = connection.ask(self.sign_in(0)).await?;
        let cookie = answer.headers.get("set-cookie").ok_or("it can't sign in")?;
        let cookie = cookie.to_str()?.split(';').next().unwrap_or_default();
        self.target.cookie = cookie.into();
        Ok(self)
    }

    /// Each `person` says to be in another place, or the limit on attempts would stop them.
    pub fn sign_in(&self, person: usize) -> Ask {
        let form = format!(
            "email={}&password={}",
            encode(&self.email),
            encode(&self.password)
        );
        let mut ask = Ask::new(Method::POST, "/login", form);
        ask.from = Some(format!("10.{}.{}.1", person / 256 % 256, person % 256));
        ask
    }
}

/// The demo as it goes to a server.
pub async fn build() -> Result<PathBuf> {
    let build = Command::new(env!("CARGO"))
        .args(["build", "-q", "--release", "--locked", "-p", "demo"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .await?;
    if !build.success() {
        return Err("the demo doesn't build".into());
    }
    // Cargo leaves every program of the workspace in the same folder.
    let name = format!("demo{}", env::consts::EXE_SUFFIX);
    Ok(env::current_exe()?.with_file_name(name))
}

/// As a form sends it.
pub fn encode(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    text.bytes()
        .map(|b| match plain(b) {
            true => char::from(b).to_string(),
            false => format!("%{b:02X}"),
        })
        .collect()
}

/// The server's name and address. Only this computer, unless `elsewhere`: this can leave a
/// server without answering anybody else.
fn find(url: &str, elsewhere: bool) -> Result<(String, SocketAddr)> {
    let host = url
        .strip_prefix("http://")
        .ok_or("the address must begin with http://")?;
    let host = host.trim_end_matches('/');
    let with_port = match host.rsplit_once(':') {
        Some((_, port)) if port.parse::<u16>().is_ok() => host.to_owned(),
        _ => format!("{host}:80"),
    };
    let address = with_port
        .to_socket_addrs()?
        .next()
        .ok_or("unknown server")?;
    if !address.ip().is_loopback() && !elsewhere {
        let error = format!("{host} is another computer. If it is yours, add --elsewhere");
        return Err(error.into());
    }
    Ok((host.into(), address))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer() {
        let port = |url| find(url, false).map(|(_, address)| address.port()).ok();
        assert_eq!(port("http://127.0.0.1:3000"), Some(3000));
        assert_eq!(port("http://127.0.0.1/"), Some(80));
        assert_eq!(port("http://192.0.2.1:3000"), None);
        assert_eq!(port("https://127.0.0.1"), None);
        assert!(find("http://192.0.2.1:3000", true).is_ok());
    }

    #[test]
    fn encodes_forms() {
        assert_eq!(encode("a+b @ñ.c"), "a%2Bb%20%40%C3%B1.c");
    }
}

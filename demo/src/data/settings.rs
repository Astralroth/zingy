//! Where the data is, from the `DB_*` variables.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    SqlServer,
    Postgres,
    MySql,
}

impl Engine {
    pub fn label(self) -> &'static str {
        match self {
            Self::SqlServer => "SQL Server",
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL",
        }
    }
}

/// Where the database is and how to sign in.
pub struct Settings {
    pub engine: Engine,
    /// In SQL Server, also `server\Instance`, `.\Instance` for this computer without using
    /// the network, or `(localdb)\Instance`.
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    /// User and password. Without them, SQL Server uses the Windows account.
    pub login: Option<(String, String)>,
    /// Accepts a certificate that can't be verified. Only for development.
    pub trust_cert: bool,
    /// Adds made-up customers to a new database.
    pub sample_data: bool,
}

impl Settings {
    /// Whether the server is on this computer.
    pub(super) fn is_here(&self) -> bool {
        ["localhost", "127.0.0.1", "::1"].contains(&self.host.as_str())
    }

    /// Reads the `DB_*` variables. Returns `None` when `DB_HOST` is not set.
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::read(|name| std::env::var(name).ok())
    }

    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let var = |name| var(name).filter(|v| !v.is_empty());
        let Some(host) = var("DB_HOST") else {
            return Ok(None);
        };
        let engine = match var("DB_ENGINE").as_deref() {
            None | Some("sqlserver") => Engine::SqlServer,
            Some("postgres") => Engine::Postgres,
            Some("mysql") => Engine::MySql,
            Some(_) => return Err("DB_ENGINE must be sqlserver, postgres or mysql".into()),
        };
        let login = match (var("DB_USER"), var("DB_PASSWORD")) {
            (Some(user), Some(password)) => Some((user, password)),
            (None, None) if engine == Engine::SqlServer => None,
            (None, None) => {
                return Err(format!("{} needs DB_USER and DB_PASSWORD", engine.label()));
            }
            _ => return Err("set both DB_USER and DB_PASSWORD, or neither".into()),
        };
        let port = var("DB_PORT").map(|p| p.parse()).transpose();
        Ok(Some(Self {
            engine,
            host,
            port: port.map_err(|_| "DB_PORT is not a valid port")?,
            database: var("DB_NAME").unwrap_or_else(|| "zingy_demo".into()),
            login,
            trust_cert: var("DB_TRUST_CERT").is_some_and(|v| v == "true"),
            sample_data: var("SAMPLE_DATA").is_some_and(|v| v == "true"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_engine() {
        let read = |vars: &[(&str, &str)]| {
            let found = |name: &str| vars.iter().find(|(n, _)| *n == name);
            Settings::read(|name| found(name).map(|(_, value)| (*value).to_owned()))
        };
        let login = [("DB_USER", "zingy"), ("DB_PASSWORD", "x")];
        let host = ("DB_HOST", "db");
        let postgres = ("DB_ENGINE", "postgres");
        let mysql = ("DB_ENGINE", "mysql");

        assert!(read(&[postgres]).unwrap().is_none());
        let settings = read(&[host]).unwrap().unwrap();
        assert_eq!(settings.engine, Engine::SqlServer);
        let settings = read(&[host, postgres, login[0], login[1]]).unwrap();
        assert_eq!(settings.unwrap().engine, Engine::Postgres);
        let settings = read(&[host, mysql, login[0], login[1]]).unwrap();
        assert_eq!(settings.unwrap().engine, Engine::MySql);

        assert!(read(&[host, postgres]).is_err());
        assert!(read(&[host, mysql]).is_err());
        assert!(read(&[host, login[0]]).is_err());
        assert!(read(&[host, ("DB_ENGINE", "oracle")]).is_err());
    }
}

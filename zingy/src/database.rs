/// The database of your application, for the parts of Zingy that keep something in it.
///
/// It is the pool that you already have: `Database::from(pool)`. Each kind is a feature of the
/// package: `postgres`, `mysql` and `sqlserver`.
#[derive(Clone)]
#[non_exhaustive]
pub enum Database {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::PgPool),
    #[cfg(feature = "mysql")]
    MySql(sqlx::MySqlPool),
    #[cfg(feature = "sqlserver")]
    SqlServer(mssql_rs::Pool),
}

/// How many connections a pool has now.
pub(crate) struct Connections {
    pub in_use: usize,
    pub idle: usize,
    pub max: usize,
}

impl Database {
    pub(crate) fn connections(&self) -> Connections {
        let (open, idle, max) = match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(pool) => (
                pool.size() as usize,
                pool.num_idle(),
                pool.options().get_max_connections() as usize,
            ),
            #[cfg(feature = "mysql")]
            Self::MySql(pool) => (
                pool.size() as usize,
                pool.num_idle(),
                pool.options().get_max_connections() as usize,
            ),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(pool) => {
                let status = pool.status();
                (status.size, status.available, status.max_size)
            }
        };
        Connections {
            // They aren't read at the same time.
            in_use: open.saturating_sub(idle),
            idle,
            max,
        }
    }
}

#[cfg(feature = "postgres")]
impl From<sqlx::PgPool> for Database {
    fn from(pool: sqlx::PgPool) -> Self {
        Self::Postgres(pool)
    }
}

#[cfg(feature = "mysql")]
impl From<sqlx::MySqlPool> for Database {
    fn from(pool: sqlx::MySqlPool) -> Self {
        Self::MySql(pool)
    }
}

#[cfg(feature = "sqlserver")]
impl From<mssql_rs::Pool> for Database {
    fn from(pool: mssql_rs::Pool) -> Self {
        Self::SqlServer(pool)
    }
}

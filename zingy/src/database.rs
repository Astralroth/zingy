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

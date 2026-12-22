//! Data access. The rest of the application only knows [`Database`], which
//! keeps its data in memory or in SQL Server.

mod memory;
mod sql;

pub use sql::Settings;
use std::time::Duration;
use zingy::WebError;

pub const PER_PAGE: usize = 8;

#[derive(Clone, Debug)]
pub struct Customer {
    pub id: i32,
    pub name: String,
    pub email: String,
    pub active: bool,
}

pub struct Page {
    pub customers: Vec<Customer>,
    pub current: usize,
    pub total: usize,
}

/// Someone who can sign in.
#[derive(Clone, Debug)]
pub struct User {
    pub id: i32,
    pub name: String,
}

impl Page {
    /// Page that is displayed and number of pages. One out of range becomes
    /// the last existing one.
    fn bounds(rows: usize, requested: usize) -> (usize, usize) {
        let total = rows.div_ceil(PER_PAGE).max(1);
        (requested.clamp(1, total), total)
    }
}

#[derive(Clone)]
pub enum Database {
    Memory(memory::Store),
    Sql(sql::Store),
}

/// Calls the same method on whichever store is in use.
macro_rules! forward {
    ($self:ident.$method:ident($($arg:expr),*)) => {
        match $self {
            Self::Memory(store) => store.$method($($arg),*),
            Self::Sql(store) => store.$method($($arg),*).await,
        }
    };
}

impl Database {
    pub fn in_memory() -> Self {
        Self::Memory(memory::Store::sample())
    }

    /// Connects to SQL Server and brings its tables up to date.
    pub async fn connect(settings: &Settings) -> Result<Self, String> {
        sql::Store::connect(settings).await.map(Self::Sql)
    }

    #[cfg(test)]
    pub async fn drop_test_database(settings: &Settings) -> Result<(), String> {
        sql::Store::drop_database(settings).await
    }

    pub async fn search_customers(&self, text: &str, page: usize) -> Result<Page, WebError> {
        forward!(self.search(text.trim(), page))
    }
    pub async fn get_customer(&self, id: i32) -> Result<Customer, WebError> {
        forward!(self.get(id))
    }
    pub async fn create_customer(
        &self,
        name: &str,
        email: &str,
        active: bool,
    ) -> Result<(), WebError> {
        forward!(self.create(name, email, active))
    }
    pub async fn update_customer(&self, customer: Customer) -> Result<(), WebError> {
        forward!(self.update(customer))
    }
    pub async fn delete_customer(&self, id: i32) -> Result<(), WebError> {
        forward!(self.delete(id))
    }

    pub async fn has_users(&self) -> Result<bool, WebError> {
        forward!(self.has_users())
    }
    /// Returns `false`, without creating it, if there was already a user.
    pub async fn create_first_user(
        &self,
        name: &str,
        email: &str,
        password_hash: &str,
    ) -> Result<bool, WebError> {
        forward!(self.create_first_user(name, email, password_hash))
    }
    /// Finds a user by email, along with their password hash.
    pub async fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        forward!(self.find_login(email))
    }
    pub async fn create_session(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        forward!(self.create_session(digest, user_id, duration))
    }
    /// User of a session, unless it has expired.
    pub async fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        forward!(self.session_user(digest))
    }
    pub async fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        forward!(self.delete_session(digest))
    }
}

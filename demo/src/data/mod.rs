//! Data access. The rest of the application only knows [`Customers`], which
//! keeps its data in memory or in SQL Server.

mod memory;
mod sql;

pub use sql::Settings;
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

impl Page {
    /// Page that is displayed and number of pages. One out of range becomes
    /// the last existing one.
    fn bounds(rows: usize, requested: usize) -> (usize, usize) {
        let total = rows.div_ceil(PER_PAGE).max(1);
        (requested.clamp(1, total), total)
    }
}

#[derive(Clone)]
pub enum Customers {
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

impl Customers {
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

    pub async fn search(&self, text: &str, page: usize) -> Result<Page, WebError> {
        forward!(self.search(text.trim(), page))
    }
    pub async fn get(&self, id: i32) -> Result<Customer, WebError> {
        forward!(self.get(id))
    }
    pub async fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        forward!(self.create(name, email, active))
    }
    pub async fn update(&self, customer: Customer) -> Result<(), WebError> {
        forward!(self.update(customer))
    }
    pub async fn delete(&self, id: i32) -> Result<(), WebError> {
        forward!(self.delete(id))
    }
}

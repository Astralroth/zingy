//! Data access. The rest of the application only knows [`Database`], which
//! keeps its data in memory, in SQL Server, in PostgreSQL or in MySQL.

mod common;
mod memory;
mod mysql;
mod postgres;
mod requests;
mod settings;
mod sqlserver;

use crate::outbox::Outbox;
use chrono::{NaiveDate, NaiveDateTime};
pub use requests::{
    Attachment, Category, Entry, MAX_ATTACHMENTS, NewAttachment, NewRequest, Priority,
    RequestColumn, RequestFilter, RequestOrder, Status, WorkRequest,
};
pub use settings::{Engine, Settings};
use std::time::Duration;
use zingy::{Actor, Email, WebError};

pub const PER_PAGE: usize = 8;

#[derive(Clone, Debug, Default)]
pub struct Customer {
    pub id: i32,
    pub name: String,
    pub email: String,
    pub active: bool,
    /// Goes up with every change.
    pub version: i32,
}

/// Which activity to list.
#[derive(Default)]
pub struct ActivityFilter {
    /// In the action or in the name of who did it.
    pub text: String,
    /// In UTC, and included.
    pub since: Option<NaiveDateTime>,
    /// In UTC, and not included.
    pub until: Option<NaiveDateTime>,
}

/// Part of a list.
pub struct Page<T> {
    pub rows: Vec<T>,
    pub current: usize,
    pub total: usize,
}

/// Something that someone did.
#[derive(Clone, Debug)]
pub struct Activity {
    pub author: String,
    pub text: String,
    /// In UTC, such as `2026-12-22T15:04:05Z`.
    pub created_at: String,
}

/// Someone who can sign in.
#[derive(Clone, Debug)]
pub struct User {
    pub id: i32,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub active: bool,
    pub emails: Emails,
    /// Goes up with every change by an administrator.
    pub version: i32,
}

/// What someone wants emails about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emails {
    /// Changes and comments in the requests they made or have.
    pub changes: bool,
    /// New requests, for those who handle them.
    pub new: bool,
    /// Requests about to be due, for the same people.
    pub due: bool,
}

impl Emails {
    pub const ALL: Self = Self {
        changes: true,
        new: true,
        due: true,
    };
}

/// What customers are sorted by, and whether in reverse.
#[derive(Clone, Copy, Debug, Default)]
pub struct CustomerOrder {
    pub by: CustomerColumn,
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum CustomerColumn {
    #[default]
    Name,
    Email,
    Status,
}

impl CustomerOrder {
    /// Reads `name`, `email` or `status`, with a `-` in front if in reverse.
    pub fn from_name(name: &str) -> Option<Self> {
        let column = name.strip_prefix('-');
        let by = match column.unwrap_or(name) {
            "name" => CustomerColumn::Name,
            "email" => CustomerColumn::Email,
            "status" => CustomerColumn::Status,
            _ => return None,
        };
        let reverse = column.is_some();
        Some(Self { by, reverse })
    }
}

/// What happened when saving a user. Only the first one saves anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserSaved {
    Yes,
    /// Someone else changed it since that version.
    Outdated,
    EmailTaken,
    /// It would leave no active administrator.
    LastAdmin,
}

impl User {
    /// How it appears in the logs.
    pub fn actor(&self) -> Actor {
        Actor(format!("user:{}", self.id))
    }
}

/// What a user can do. Each role includes the previous ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Viewer,
    Editor,
    Admin,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Viewer, Self::Editor, Self::Admin];

    /// Name used in the database and in forms.
    pub fn name(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Editor => "editor",
            Self::Admin => "admin",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Viewer => "Viewer",
            Self::Editor => "Editor",
            Self::Admin => "Administrator",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Viewer => "makes requests and sees customers",
            Self::Editor => "also handles requests and changes customers",
            Self::Admin => "also manages users",
        }
    }
}

/// Page that is displayed and number of pages. One out of range becomes the last
/// existing one.
fn bounds(rows: usize, requested: usize) -> (usize, usize) {
    let total = rows.div_ceil(PER_PAGE).max(1);
    (requested.clamp(1, total), total)
}

#[derive(Clone)]
pub enum Database {
    Memory(memory::Store),
    SqlServer(sqlserver::Store),
    Postgres(postgres::Store),
    MySql(mysql::Store),
}

/// Calls the same method on whichever store is in use.
macro_rules! forward {
    ($self:ident.$method:ident($($arg:expr),*)) => {
        match $self {
            Self::Memory(store) => store.$method($($arg),*),
            Self::SqlServer(store) => store.$method($($arg),*).await,
            Self::Postgres(store) => store.$method($($arg),*).await,
            Self::MySql(store) => store.$method($($arg),*).await,
        }
    };
}

impl Database {
    pub fn in_memory() -> Self {
        Self::Memory(memory::Store::sample())
    }

    /// Connects to the database and brings its tables up to date.
    pub async fn connect(settings: &Settings) -> Result<Self, String> {
        match settings.engine {
            Engine::SqlServer => sqlserver::Store::connect(settings)
                .await
                .map(Self::SqlServer),
            Engine::Postgres => postgres::Store::connect(settings).await.map(Self::Postgres),
            Engine::MySql => mysql::Store::connect(settings).await.map(Self::MySql),
        }
    }

    /// The same database, for the parts of Zingy that keep something in it.
    pub fn for_zingy(&self) -> Option<zingy::Database> {
        match self {
            Self::Memory(_) => None,
            Self::SqlServer(store) => Some(store.for_zingy()),
            Self::Postgres(store) => Some(store.for_zingy()),
            Self::MySql(store) => Some(store.for_zingy()),
        }
    }

    #[cfg(test)]
    pub async fn drop_test_database(settings: &Settings) -> Result<(), String> {
        match settings.engine {
            Engine::SqlServer => sqlserver::Store::drop_database(settings).await,
            Engine::Postgres => postgres::Store::drop_database(settings).await,
            Engine::MySql => mysql::Store::drop_database(settings).await,
        }
    }

    #[cfg(test)]
    pub async fn slow_query(&self) -> Result<(), WebError> {
        match self {
            Self::SqlServer(store) => store.slow_query().await,
            Self::Postgres(store) => store.slow_query().await,
            Self::MySql(store) => store.slow_query().await,
            Self::Memory(_) => Ok(()),
        }
    }

    #[cfg(test)]
    pub async fn lock_in_order(&self, first: i32, second: i32) -> Result<(), WebError> {
        match self {
            Self::SqlServer(store) => store.lock_in_order(first, second).await,
            Self::Postgres(store) => store.lock_in_order(first, second).await,
            Self::MySql(store) => store.lock_in_order(first, second).await,
            Self::Memory(_) => Ok(()),
        }
    }

    #[cfg(test)]
    pub async fn cut_connections(settings: &Settings) -> Result<(), String> {
        match settings.engine {
            Engine::SqlServer => sqlserver::Store::cut_connections(settings).await,
            Engine::Postgres => postgres::Store::cut_connections(settings).await,
            Engine::MySql => mysql::Store::cut_connections(settings).await,
        }
    }

    /// Checks that the data is available.
    pub async fn ping(&self) -> Result<(), WebError> {
        forward!(self.ping())
    }

    pub async fn search_customers(
        &self,
        text: &str,
        order: CustomerOrder,
        page: usize,
    ) -> Result<Page<Customer>, WebError> {
        forward!(self.search(text.trim(), order, page))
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
    /// Adds these, with their name and email, except the ones whose email is already there.
    /// Returns how many. There can be up to 1000.
    pub async fn import_customers(&self, all: &[(String, String)]) -> Result<usize, WebError> {
        forward!(self.import(all))
    }
    /// Returns `false`, without saving, if it no longer has the same version:
    /// someone else changed it or deleted it.
    pub async fn update_customer(&self, customer: Customer) -> Result<bool, WebError> {
        forward!(self.update(customer))
    }
    pub async fn delete_customer(&self, id: i32) -> Result<(), WebError> {
        forward!(self.delete(id))
    }
    /// Returns the names of the ones that were still there.
    pub async fn delete_customers(&self, ids: &[i32]) -> Result<Vec<String>, WebError> {
        forward!(self.delete_several(ids))
    }

    pub async fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        forward!(self.list_requests(filter, page))
    }
    pub async fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        forward!(self.get_request(id))
    }
    /// Returns its number.
    pub async fn create_request(
        &self,
        user_id: i32,
        request: &NewRequest,
    ) -> Result<i32, WebError> {
        forward!(self.create_request(user_id, request))
    }
    /// Saves what can change, and adds `change` to the
    /// history. Returns `false`, without saving, if it no longer has the same version.
    pub async fn save_request(
        &self,
        request: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        forward!(self.save_request(request, user_id, change))
    }
    /// Also deletes its history and files. With `only_open`, returns `false`, without deleting
    /// it, if someone is already handling it.
    pub async fn delete_request(&self, id: i32, only_open: bool) -> Result<bool, WebError> {
        forward!(self.delete_request(id, only_open))
    }
    pub async fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        forward!(self.comment_request(id, user_id, text))
    }
    pub async fn list_categories(&self) -> Result<Vec<Category>, WebError> {
        forward!(self.list_categories())
    }
    /// Returns `false`, without creating it, if the name is taken.
    pub async fn create_category(&self, name: &str) -> Result<bool, WebError> {
        forward!(self.create_category(name))
    }
    /// Returns `false`, without saving, if the name is taken.
    pub async fn update_category(&self, category: &Category) -> Result<bool, WebError> {
        forward!(self.update_category(category))
    }
    /// The first ones of the list, without pages.
    pub async fn all_requests(
        &self,
        filter: &RequestFilter,
        max: usize,
    ) -> Result<Vec<WorkRequest>, WebError> {
        forward!(self.all_requests(filter, max))
    }
    /// How many were made in each hour, in UTC, from a day on. Only hours with any.
    pub async fn requests_by_hour(
        &self,
        from: NaiveDate,
    ) -> Result<Vec<(NaiveDateTime, u64)>, WebError> {
        forward!(self.requests_by_hour(from))
    }
    /// Returns `false`, without adding it, if the request has as many as it can.
    pub async fn add_attachment(&self, file: NewAttachment) -> Result<bool, WebError> {
        forward!(self.add_attachment(file))
    }
    pub async fn list_attachments(&self, request: i32) -> Result<Vec<Attachment>, WebError> {
        forward!(self.list_attachments(request))
    }
    /// Its name and content.
    pub async fn get_attachment(
        &self,
        request: i32,
        id: i32,
    ) -> Result<(String, Vec<u8>), WebError> {
        forward!(self.get_attachment(request, id))
    }
    pub async fn delete_attachment(
        &self,
        request: i32,
        id: i32,
        user_id: i32,
    ) -> Result<(), WebError> {
        forward!(self.delete_attachment(request, id, user_id))
    }
    /// Adds the emails made from the requests not finished that are needed by a day, only the
    /// first time for each deadline. It is all or nothing: if it fails, the next time finds the
    /// same ones.
    pub async fn remind(
        &self,
        by: NaiveDate,
        outbox: &Outbox,
        emails: impl FnOnce(&[WorkRequest]) -> Vec<Email> + Send,
    ) -> Result<(), WebError> {
        match self {
            Self::Memory(store) => {
                for email in emails(&store.take_due_requests(by)?) {
                    outbox.add(email).await?;
                }
                Ok(())
            }
            Self::SqlServer(store) => store.remind(by, outbox, emails).await,
            Self::Postgres(store) => store.remind(by, outbox, emails).await,
            Self::MySql(store) => store.remind(by, outbox, emails).await,
        }
    }
    pub async fn set_emails(&self, user_id: i32, emails: Emails) -> Result<(), WebError> {
        forward!(self.set_emails(user_id, emails))
    }
    /// Comments and changes, oldest first.
    pub async fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        forward!(self.request_entries(id))
    }
    pub async fn record_activity(&self, user_id: i32, text: &str) -> Result<(), WebError> {
        forward!(self.record_activity(user_id, text))
    }
    /// The latest first.
    pub async fn list_activity(
        &self,
        filter: &ActivityFilter,
        page: usize,
    ) -> Result<Page<Activity>, WebError> {
        forward!(self.list_activity(filter, page))
    }
    pub async fn has_users(&self) -> Result<bool, WebError> {
        forward!(self.has_users())
    }
    /// Any copy of the application accepts it.
    pub async fn create_setup_link(
        &self,
        digest: &[u8],
        duration: Duration,
    ) -> Result<(), WebError> {
        forward!(self.create_setup_link(digest, duration))
    }
    pub async fn is_setup_link(&self, digest: &[u8]) -> Result<bool, WebError> {
        forward!(self.is_setup_link(digest))
    }
    /// Creates an administrator. Returns `false`, without creating it, if there
    /// was already a user.
    pub async fn create_first_user(
        &self,
        name: &str,
        email: &str,
        password_hash: &str,
    ) -> Result<bool, WebError> {
        forward!(self.create_first_user(name, email, password_hash))
    }
    /// Creates a user without a password. Returns `None` if the email is taken.
    pub async fn create_user(
        &self,
        name: &str,
        email: &str,
        role: Role,
    ) -> Result<Option<i32>, WebError> {
        forward!(self.create_user(name, email, role))
    }
    pub async fn list_users(&self) -> Result<Vec<User>, WebError> {
        forward!(self.list_users())
    }
    pub async fn get_user(&self, id: i32) -> Result<User, WebError> {
        forward!(self.get_user(id))
    }
    /// Saves what administrators can change. Deactivating closes their sessions.
    pub async fn update_user(&self, user: &User) -> Result<UserSaved, WebError> {
        forward!(self.update_user(user))
    }
    /// Finds a user by email, active or not, along with their password hash. It
    /// is empty if they haven't chosen a password.
    pub async fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        forward!(self.find_login(email))
    }
    /// Changes the password and closes every session except `keep`.
    pub async fn set_password(
        &self,
        user_id: i32,
        hash: &str,
        keep: Option<&[u8]>,
    ) -> Result<(), WebError> {
        forward!(self.set_password(user_id, hash, keep.unwrap_or(&[0])))
    }
    /// Replaces the user's previous link, if any.
    pub async fn create_password_link(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        forward!(self.create_password_link(digest, user_id, duration))
    }
    pub async fn password_link_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        forward!(self.password_link_user(digest))
    }
    /// Like `password_link_user`, but the link stops working.
    pub async fn use_password_link(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        forward!(self.use_password_link(digest))
    }
    pub async fn create_session(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        forward!(self.create_session(digest, user_id, duration))
    }
    /// User of a session, unless it has expired or they were deactivated.
    pub async fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        forward!(self.session_user(digest))
    }
    /// How many other sessions this person has open.
    pub async fn count_other_sessions(&self, user: i32, this: &[u8]) -> Result<usize, WebError> {
        forward!(self.count_other_sessions(user, this))
    }
    pub async fn delete_other_sessions(&self, user: i32, this: &[u8]) -> Result<(), WebError> {
        forward!(self.delete_other_sessions(user, this))
    }
    pub async fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        forward!(self.delete_session(digest))
    }
}

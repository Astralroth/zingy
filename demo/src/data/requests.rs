//! Types of what people ask for.

use chrono::{NaiveDate, NaiveDateTime};

/// Something someone asks for. `Request` would be confused with HTTP ones.
#[derive(Clone, Debug)]
pub struct WorkRequest {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub priority: Priority,
    pub category_id: Option<i32>,
    pub category: Option<String>,
    /// Day it is needed by.
    pub due: Option<NaiveDate>,
    pub created_by: i32,
    pub requester: String,
    pub assigned_to: Option<i32>,
    pub assignee: Option<String>,
    /// In UTC, such as `2026-12-22T15:04:05Z`.
    pub created_at: String,
    /// Goes up with every change.
    pub version: i32,
}

impl WorkRequest {
    /// Number and name of whoever has it.
    pub fn assigned(&self) -> Option<(i32, String)> {
        self.assigned_to.zip(self.assignee.clone())
    }
    /// Number and name of its category.
    pub fn categorized(&self) -> Option<(i32, String)> {
        self.category_id.zip(self.category.clone())
    }
    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        !self.status.is_closed() && self.due.is_some_and(|due| due < today)
    }
}

/// What someone fills in to ask for something.
#[derive(Clone, Debug)]
pub struct NewRequest {
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub category_id: Option<i32>,
    pub due: Option<NaiveDate>,
}

#[derive(Clone, Debug)]
pub struct Category {
    pub id: i32,
    pub name: String,
    /// Whether new requests can have it.
    pub active: bool,
}

/// A file of a request, without its content.
#[derive(Clone, Debug)]
pub struct Attachment {
    pub id: i32,
    pub name: String,
    /// In bytes.
    pub size: i32,
    pub user_id: i32,
    pub author: String,
    pub created_at: String,
}

pub struct NewAttachment {
    pub request_id: i32,
    pub user_id: i32,
    pub name: String,
    pub content: Vec<u8>,
}

/// How many files a request can have.
pub const MAX_ATTACHMENTS: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low = 1,
    Normal,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Normal, Self::High, Self::Urgent];

    /// Name used in forms and in addresses. The database keeps the number.
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|priority| priority.name() == name)
    }
    pub fn from_number(number: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|priority| *priority as i32 == number)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Urgent => "Urgent",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Open,
    InProgress,
    Done,
    Rejected,
}

impl Status {
    pub const ALL: [Self; 4] = [Self::Open, Self::InProgress, Self::Done, Self::Rejected];

    /// Name used in the database, in forms and in addresses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Rejected => "rejected",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.name() == name)
    }
    /// Whether there is nothing left to do.
    pub fn is_closed(self) -> bool {
        matches!(self, Self::Done | Self::Rejected)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::InProgress => "In progress",
            Self::Done => "Done",
            Self::Rejected => "Rejected",
        }
    }
}

/// Which requests to list. What is empty doesn't filter.
#[derive(Clone, Debug, Default)]
pub struct RequestFilter {
    pub text: String,
    pub status: Option<Status>,
    pub priority: Option<Priority>,
    pub category_id: Option<i32>,
    pub created_by: Option<i32>,
    pub assigned_to: Option<i32>,
    /// Only the ones with something left to do.
    pub pending: bool,
    /// Only pending ones that nobody has.
    pub unassigned: bool,
    /// Only pending ones needed between these days, both included.
    pub due_between: Option<(NaiveDate, NaiveDate)>,
    /// Only the ones that are overdue on this day.
    pub overdue_on: Option<NaiveDate>,
    /// `None` puts first what is most urgent.
    pub order: Option<RequestOrder>,
}

/// What requests are sorted by, and whether in reverse.
#[derive(Clone, Copy, Debug)]
pub struct RequestOrder {
    pub by: RequestColumn,
    pub reverse: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum RequestColumn {
    Number,
    Status,
    Priority,
    /// Without a date, always at the end.
    Due,
    Requester,
    /// Without anyone, always at the end.
    Assignee,
}

/// Reads the hour of a moment, such as `2026-12-22T15:04:05Z`.
pub fn hour(text: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(&format!("{}:00", text.get(..13)?), "%Y-%m-%dT%H:%M").ok()
}

impl RequestOrder {
    /// Reads the name of a column, with a `-` in front if in reverse.
    pub fn from_name(name: &str) -> Option<Self> {
        let column = name.strip_prefix('-');
        let by = match column.unwrap_or(name) {
            "number" => RequestColumn::Number,
            "status" => RequestColumn::Status,
            "priority" => RequestColumn::Priority,
            "due" => RequestColumn::Due,
            "requester" => RequestColumn::Requester,
            "assignee" => RequestColumn::Assignee,
            _ => return None,
        };
        let reverse = column.is_some();
        Some(Self { by, reverse })
    }
}

/// A comment or a change in the history of a request.
#[derive(Clone, Debug)]
pub struct Entry {
    pub user_id: i32,
    pub author: String,
    pub comment: bool,
    pub text: String,
    pub created_at: String,
}

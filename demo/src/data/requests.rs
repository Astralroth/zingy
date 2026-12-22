//! Types of what people ask for.

/// Something someone asks for. `Request` would be confused with HTTP ones.
#[derive(Clone, Debug)]
pub struct WorkRequest {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub created_by: i32,
    pub requester: String,
    pub assigned_to: Option<i32>,
    pub assignee: Option<String>,
    /// In UTC, such as `2026-12-22T15:04:05Z`.
    pub created_at: String,
    /// Goes up with every change.
    pub version: i32,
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
    pub created_by: Option<i32>,
    pub assigned_to: Option<i32>,
}

/// A comment or a change in the history of a request.
#[derive(Clone, Debug)]
pub struct Entry {
    pub author: String,
    pub comment: bool,
    pub text: String,
    pub created_at: String,
}

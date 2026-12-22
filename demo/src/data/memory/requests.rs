use super::{Data, Store};
use crate::data::{Entry, PER_PAGE, Page, RequestFilter, Status, WorkRequest, bounds};
use std::time::SystemTime;
use zingy::WebError;

impl Store {
    pub fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let data = self.data()?;
        let text = filter.text.to_lowercase();
        let matches = |r: &&WorkRequest| {
            (r.title.to_lowercase().contains(&text) || r.description.to_lowercase().contains(&text))
                && filter.status.is_none_or(|status| r.status == status)
                && filter.created_by.is_none_or(|id| r.created_by == id)
                && filter
                    .assigned_to
                    .is_none_or(|id| r.assigned_to == Some(id))
        };
        let found: Vec<_> = data.requests.iter().rev().filter(matches).collect();
        let (current, total) = bounds(found.len(), page);
        let rows = found
            .into_iter()
            .skip((current - 1) * PER_PAGE)
            .take(PER_PAGE);
        Ok(Page {
            rows: rows.map(|r| data.with_names(r)).collect(),
            current,
            total,
        })
    }

    pub fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        let data = self.data()?;
        let request = data.requests.iter().find(|r| r.id == id);
        Ok(data.with_names(request.ok_or(WebError::NotFound)?))
    }

    pub fn create_request(
        &self,
        user_id: i32,
        title: &str,
        description: &str,
    ) -> Result<i32, WebError> {
        let mut data = self.data()?;
        // Requests are never deleted, so the number can't repeat.
        let id = data.requests.len() as i32 + 1;
        data.requests.push(WorkRequest {
            id,
            title: title.into(),
            description: description.into(),
            status: Status::Open,
            created_by: user_id,
            requester: String::new(),
            assigned_to: None,
            assignee: None,
            created_at: now(),
            version: 1,
        });
        Ok(id)
    }

    pub fn handle_request(
        &self,
        request: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        let mut data = self.data()?;
        let same = |r: &&mut WorkRequest| r.id == request.id && r.version == request.version;
        let Some(row) = data.requests.iter_mut().find(same) else {
            return Ok(false);
        };
        (row.status, row.assigned_to) = (request.status, request.assigned_to);
        row.version += 1;
        data.add_entry(request.id, user_id, false, change);
        Ok(true)
    }

    pub fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        self.data()?.add_entry(id, user_id, true, text);
        Ok(())
    }

    pub fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        let data = self.data()?;
        let entries = data.entries.iter().filter(|(request, _, _)| *request == id);
        let with_author = |(_, user, entry): &(i32, i32, Entry)| Entry {
            author: data.name(*user),
            ..entry.clone()
        };
        Ok(entries.map(with_author).collect())
    }
}

impl Data {
    fn name(&self, user_id: i32) -> String {
        self.user(user_id)
            .map_or_else(String::new, |u| u.name.clone())
    }

    fn with_names(&self, r: &WorkRequest) -> WorkRequest {
        WorkRequest {
            requester: self.name(r.created_by),
            assignee: r.assigned_to.map(|id| self.name(id)),
            ..r.clone()
        }
    }

    fn add_entry(&mut self, request: i32, user: i32, comment: bool, text: &str) {
        let entry = Entry {
            author: String::new(),
            comment,
            text: text.into(),
            created_at: now(),
        };
        self.entries.push((request, user, entry));
    }
}

/// Current date and time in UTC, such as `2026-12-22T15:04:05Z`.
fn now() -> String {
    let since_1970 = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    format_time(since_1970.map_or(0, |time| time.as_secs()))
}

fn format_time(seconds: u64) -> String {
    // Days counted from March, so that the leap day is the last one of the year.
    let days = seconds / 86_400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    let time = seconds % 86_400;
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::format_time;

    #[test]
    fn formats_dates() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_709_251_199, "2024-02-29T23:59:59Z"),
            (1_735_689_599, "2024-12-31T23:59:59Z"),
            (1_740_787_200, "2025-03-01T00:00:00Z"),
        ] {
            assert_eq!(format_time(seconds), expected);
        }
    }
}

use super::super::{
    Category, Entry, NewRequest, PER_PAGE, Page, RequestFilter, Status, WorkRequest, bounds,
};
use super::{Data, Store, same};
use chrono::Utc;
use std::cmp::Reverse;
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
                && filter
                    .priority
                    .is_none_or(|priority| r.priority == priority)
                && filter
                    .category_id
                    .is_none_or(|id| r.category_id == Some(id))
                && filter.overdue_on.is_none_or(|day| r.is_overdue(day))
        };
        let mut found: Vec<_> = data.requests.iter().filter(matches).collect();
        found.sort_by_key(|r| {
            (
                r.status.is_closed(),
                Reverse(r.priority),
                r.due.is_none(),
                r.due,
                Reverse(r.id),
            )
        });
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

    pub fn create_request(&self, user_id: i32, new: &NewRequest) -> Result<i32, WebError> {
        let mut data = self.data()?;
        data.last_request += 1;
        let id = data.last_request;
        data.requests.push(WorkRequest {
            id,
            title: new.title.clone(),
            description: new.description.clone(),
            status: Status::Open,
            priority: new.priority,
            category_id: new.category_id,
            category: None,
            due: new.due,
            created_by: user_id,
            requester: String::new(),
            assigned_to: None,
            assignee: None,
            created_at: now(),
            version: 1,
        });
        Ok(id)
    }

    pub fn save_request(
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
        (row.priority, row.category_id) = (request.priority, request.category_id);
        row.due = request.due;
        row.title.clone_from(&request.title);
        row.description.clone_from(&request.description);
        row.version += 1;
        data.add_entry(request.id, user_id, false, change);
        Ok(true)
    }

    pub fn delete_request(&self, id: i32, only_open: bool) -> Result<bool, WebError> {
        let mut data = self.data()?;
        let position = data.requests.iter().position(|r| r.id == id);
        let position = position.ok_or(WebError::NotFound)?;
        if only_open && data.requests[position].status != Status::Open {
            return Ok(false);
        }
        data.requests.remove(position);
        data.entries.retain(|(request, _, _)| *request != id);
        Ok(true)
    }

    pub fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        self.data()?.add_entry(id, user_id, true, text);
        Ok(())
    }

    pub fn list_categories(&self) -> Result<Vec<Category>, WebError> {
        let mut categories = self.data()?.categories.clone();
        categories.sort_by_key(|c| c.name.to_lowercase());
        Ok(categories)
    }

    pub fn create_category(&self, name: &str) -> Result<bool, WebError> {
        let categories = &mut self.data()?.categories;
        if categories.iter().any(|c| same(&c.name, name)) {
            return Ok(false);
        }
        // Categories are never deleted, so the number can't repeat.
        let id = categories.len() as i32 + 1;
        categories.push(Category {
            id,
            name: name.into(),
            active: true,
        });
        Ok(true)
    }

    pub fn update_category(&self, category: &Category) -> Result<bool, WebError> {
        let categories = &mut self.data()?.categories;
        if categories
            .iter()
            .any(|c| c.id != category.id && same(&c.name, &category.name))
        {
            return Ok(false);
        }
        let row = categories.iter_mut().find(|c| c.id == category.id);
        *row.ok_or(WebError::NotFound)? = category.clone();
        Ok(true)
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
            category: r.category_id.and_then(|id| {
                self.categories
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.name.clone())
            }),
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
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

use super::{Data, Store, same};
use crate::data::requests::hour;
use crate::data::{
    Attachment, Category, Entry, MAX_ATTACHMENTS, NewAttachment, NewRequest, PER_PAGE, Page,
    RequestColumn, RequestFilter, RequestOrder, Status, WorkRequest, bounds,
};
use chrono::{NaiveDate, NaiveDateTime, Utc};
use std::{
    cmp::{Ordering, Reverse},
    collections::BTreeMap,
};
use zingy::WebError;

impl Store {
    pub fn requests_by_hour(&self, from: NaiveDate) -> Result<Vec<(NaiveDateTime, u64)>, WebError> {
        let data = self.data()?;
        let mut hours = BTreeMap::new();
        let all = data.requests.iter().filter_map(|r| hour(&r.created_at));
        for hour in all.filter(|hour| hour.date() >= from) {
            *hours.entry(hour).or_default() += 1;
        }
        Ok(hours.into_iter().collect())
    }

    pub fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let found = self.all_requests(filter, usize::MAX)?;
        let (current, total) = bounds(found.len(), page);
        let rows = found
            .into_iter()
            .skip((current - 1) * PER_PAGE)
            .take(PER_PAGE);
        Ok(Page {
            rows: rows.collect(),
            current,
            total,
        })
    }

    pub fn all_requests(
        &self,
        filter: &RequestFilter,
        max: usize,
    ) -> Result<Vec<WorkRequest>, WebError> {
        let data = self.data()?;
        let text = filter.text.to_lowercase();
        let contains = |value: &str| value.to_lowercase().contains(&text);
        let matches = |r: &&WorkRequest| {
            let pending = !r.status.is_closed();
            let needed =
                |(from, to)| pending && r.due.is_some_and(|due| (from..=to).contains(&due));
            (contains(&r.title) || contains(&r.description))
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
                && filter.due_between.is_none_or(needed)
                && (!filter.pending || pending)
                && (!filter.unassigned || pending && r.assigned_to.is_none())
        };
        let found = data.requests.iter().filter(matches);
        let mut found: Vec<_> = found.map(|r| data.with_names(r)).collect();
        found.sort_by_key(|r| {
            let due = (r.due.is_none(), r.due);
            (
                r.status.is_closed(),
                Reverse(r.priority),
                due,
                Reverse(r.id),
            )
        });
        if let Some(order) = filter.order {
            found.sort_by(|a, b| compare(order, a, b));
        }
        found.truncate(max);
        Ok(found)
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
        data.attachments.retain(|(request, _, _)| *request != id);
        data.entries.retain(|(request, _, _)| *request != id);
        Ok(true)
    }

    pub fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        let mut data = self.data()?;
        if !data.requests.iter().any(|r| r.id == id) {
            return Err(WebError::NotFound);
        }
        data.add_entry(id, user_id, true, text);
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

    pub fn add_attachment(&self, new: NewAttachment) -> Result<bool, WebError> {
        let mut data = self.data()?;
        if !data.requests.iter().any(|r| r.id == new.request_id) {
            return Err(WebError::NotFound);
        }
        let existing = data
            .attachments
            .iter()
            .filter(|(r, _, _)| *r == new.request_id);
        if existing.count() >= MAX_ATTACHMENTS {
            return Ok(false);
        }
        data.last_attachment += 1;
        let file = Attachment {
            id: data.last_attachment,
            name: new.name,
            size: new.content.len() as i32,
            user_id: new.user_id,
            author: String::new(),
            created_at: now(),
        };
        let change = format!("File added: {}", file.name);
        data.add_entry(new.request_id, new.user_id, false, &change);
        data.attachments.push((new.request_id, file, new.content));
        Ok(true)
    }

    pub fn list_attachments(&self, request: i32) -> Result<Vec<Attachment>, WebError> {
        let data = self.data()?;
        let files = data.attachments.iter().filter(|(r, _, _)| *r == request);
        let with_author = |(_, file, _): &(i32, Attachment, Vec<u8>)| Attachment {
            author: data.name(file.user_id),
            ..file.clone()
        };
        Ok(files.map(with_author).collect())
    }

    pub fn get_attachment(&self, request: i32, id: i32) -> Result<(String, Vec<u8>), WebError> {
        let data = self.data()?;
        let file = data
            .attachments
            .iter()
            .find(|(r, f, _)| *r == request && f.id == id);
        let (_, file, content) = file.ok_or(WebError::NotFound)?;
        Ok((file.name.clone(), content.clone()))
    }

    pub fn delete_attachment(&self, request: i32, id: i32, user_id: i32) -> Result<(), WebError> {
        let mut data = self.data()?;
        let position = data
            .attachments
            .iter()
            .position(|(r, f, _)| *r == request && f.id == id);
        let (_, file, _) = data.attachments.remove(position.ok_or(WebError::NotFound)?);
        data.add_entry(
            request,
            user_id,
            false,
            &format!("File deleted: {}", file.name),
        );
        Ok(())
    }

    pub fn take_due_requests(&self, by: NaiveDate) -> Result<Vec<WorkRequest>, WebError> {
        let mut data = self.data()?;
        let is_new = |r: &&WorkRequest| {
            let due = r.due.filter(|due| *due <= by);
            !r.status.is_closed() && due.is_some() && data.reminded.get(&r.id) != due.as_ref()
        };
        let found = data.requests.iter().filter(is_new);
        let mut found: Vec<_> = found.map(|r| data.with_names(r)).collect();
        found.sort_by_key(|r| (r.due, r.id));
        for r in &found {
            data.reminded.extend(r.due.map(|due| (r.id, due)));
        }
        Ok(found)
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
    pub(super) fn name(&self, user_id: i32) -> String {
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
            user_id: user,
            author: String::new(),
            comment,
            text: text.into(),
            created_at: now(),
        };
        self.entries.push((request, user, entry));
    }
}

/// Current date and time in UTC, such as `2026-12-22T15:04:05Z`.
pub(super) fn now() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn compare(
    RequestOrder { by, reverse }: RequestOrder,
    a: &WorkRequest,
    b: &WorkRequest,
) -> Ordering {
    let (first, second) = if reverse { (b, a) } else { (a, b) };
    let position = |r: &WorkRequest| Status::ALL.iter().position(|status| *status == r.status);
    let person = |r: &WorkRequest| r.assignee.as_ref().map(|name| name.to_lowercase());
    let order = match by {
        RequestColumn::Number => first.id.cmp(&second.id),
        RequestColumn::Status => position(first).cmp(&position(second)),
        RequestColumn::Priority => first.priority.cmp(&second.priority),
        RequestColumn::Due => {
            let nothing = a.due.is_none().cmp(&b.due.is_none());
            nothing.then(first.due.cmp(&second.due))
        }
        RequestColumn::Requester => {
            let name = |r: &WorkRequest| r.requester.to_lowercase();
            name(first).cmp(&name(second))
        }
        RequestColumn::Assignee => {
            let nobody = person(a).is_none().cmp(&person(b).is_none());
            nobody.then_with(|| person(first).cmp(&person(second)))
        }
    };
    order.then(b.id.cmp(&a.id))
}

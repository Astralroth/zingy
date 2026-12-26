//! Data kept in memory: it is lost when the application closes.

mod requests;

use super::{
    Activity, ActivityFilter, Attachment, Category, Customer, CustomerColumn, CustomerOrder,
    Emails, Entry, PER_PAGE, Page, Role, User, UserSaved, WorkRequest, bounds,
};
use chrono::NaiveDateTime;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use zingy::WebError;

#[derive(Default)]
struct Data {
    last_id: i32,
    rows: Vec<Customer>,
    /// The names of the people are filled in when reading them.
    requests: Vec<WorkRequest>,
    last_request: i32,
    categories: Vec<Category>,
    /// Deadline of the last reminder of each request.
    reminded: HashMap<i32, chrono::NaiveDate>,
    last_attachment: i32,
    /// Request and content of each file.
    attachments: Vec<(i32, Attachment, Vec<u8>)>,
    /// Request and author of each entry.
    entries: Vec<(i32, i32, Entry)>,
    /// Who did each thing. The name is filled in when reading it.
    activity: Vec<(i32, Activity)>,
    /// Users with their password hash.
    users: Vec<(User, String)>,
    /// User of each session and when it expires.
    sessions: HashMap<Vec<u8>, (i32, Instant)>,
    /// Password link of each user and when it expires.
    links: HashMap<i32, (Vec<u8>, Instant)>,
    /// Links to create the first account.
    setup: HashMap<Vec<u8>, Instant>,
}

#[derive(Clone)]
pub struct Store(Arc<Mutex<Data>>);

impl Store {
    pub fn sample() -> Self {
        let names = [
            "Ana Rojas",
            "Benjamín Soto",
            "Camila Núñez",
            "Diego Fuentes",
            "Elena Muñoz",
            "Felipe Castro",
            "Gabriela Pinto",
            "Hugo Vera",
            "Isidora Lagos",
            "Joaquín Reyes",
            "Karina Silva",
            "Lucas Peña",
            "Martina Díaz",
            "Nicolás Bravo",
            "Olivia Cáceres",
            "Pablo Ibáñez",
            "Rocío Salas",
            "Simón Tapia",
            "Teresa Molina",
            "Vicente Araya",
        ];
        let rows: Vec<_> = (1..)
            .zip(names)
            .map(|(id, name)| Customer {
                id,
                name: name.into(),
                email: format!("customer{id}@example.com"),
                active: id % 4 != 0,
                version: 1,
            })
            .collect();
        Self(Arc::new(Mutex::new(Data {
            last_id: rows.len() as i32,
            rows,
            ..Data::default()
        })))
    }

    fn data(&self) -> Result<MutexGuard<'_, Data>, WebError> {
        self.0.lock().map_err(|e| WebError::Internal(e.to_string()))
    }

    pub fn ping(&self) -> Result<(), WebError> {
        self.data().map(drop)
    }

    pub fn search(
        &self,
        text: &str,
        order: CustomerOrder,
        page: usize,
    ) -> Result<Page<Customer>, WebError> {
        let text = text.to_lowercase();
        let data = self.data()?;
        let mut rows: Vec<_> = data
            .rows
            .iter()
            .filter(|c| {
                c.name.to_lowercase().contains(&text) || c.email.to_lowercase().contains(&text)
            })
            .cloned()
            .collect();
        let key = |c: &Customer| match order.by {
            CustomerColumn::Name => String::new(),
            CustomerColumn::Email => c.email.to_lowercase(),
            CustomerColumn::Status => (!c.active).to_string(),
        };
        rows.sort_by_key(|c| (key(c), c.name.to_lowercase(), c.id));
        if order.reverse {
            rows.reverse();
        }
        let (current, total) = bounds(rows.len(), page);
        let rows = rows
            .into_iter()
            .skip((current - 1) * PER_PAGE)
            .take(PER_PAGE)
            .collect();
        Ok(Page {
            rows,
            current,
            total,
        })
    }

    pub fn record_activity(&self, user_id: i32, text: &str) -> Result<(), WebError> {
        let activity = Activity {
            author: String::new(),
            text: text.into(),
            created_at: requests::now(),
        };
        self.data()?.activity.push((user_id, activity));
        Ok(())
    }

    pub fn list_activity(
        &self,
        filter: &ActivityFilter,
        page: usize,
    ) -> Result<Page<Activity>, WebError> {
        let text = filter.text.to_lowercase();
        // They sort like the times they say.
        let time = |time: NaiveDateTime| time.format("%FT%TZ").to_string();
        let (since, until) = (filter.since.map(time), filter.until.map(time));
        let data = self.data()?;
        let with_author = |(user, activity): &(i32, Activity)| Activity {
            author: data.name(*user),
            ..activity.clone()
        };
        let all = data.activity.iter().rev().map(with_author);
        let found: Vec<_> = all
            .filter(|a| {
                (a.author.to_lowercase().contains(&text) || a.text.to_lowercase().contains(&text))
                    && since.as_ref().is_none_or(|since| a.created_at >= *since)
                    && until.as_ref().is_none_or(|until| a.created_at < *until)
            })
            .collect();
        let (current, total) = bounds(found.len(), page);
        let skipped = found.into_iter().skip((current - 1) * PER_PAGE);
        Ok(Page {
            rows: skipped.take(PER_PAGE).collect(),
            current,
            total,
        })
    }

    pub fn get(&self, id: i32) -> Result<Customer, WebError> {
        let data = self.data()?;
        let customer = data.rows.iter().find(|c| c.id == id);
        customer.cloned().ok_or(WebError::NotFound)
    }

    pub fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        let mut data = self.data()?;
        data.last_id += 1;
        let id = data.last_id;
        data.rows.push(Customer {
            id,
            name: name.into(),
            email: email.into(),
            active,
            version: 1,
        });
        Ok(())
    }

    pub fn update(&self, customer: Customer) -> Result<bool, WebError> {
        let mut data = self.data()?;
        let same = |c: &&mut Customer| c.id == customer.id && c.version == customer.version;
        let Some(row) = data.rows.iter_mut().find(same) else {
            return Ok(false);
        };
        *row = Customer {
            version: customer.version + 1,
            ..customer
        };
        Ok(true)
    }

    pub fn delete(&self, id: i32) -> Result<(), WebError> {
        let mut data = self.data()?;
        let before = data.rows.len();
        data.rows.retain(|c| c.id != id);
        if data.rows.len() == before {
            Err(WebError::NotFound)
        } else {
            Ok(())
        }
    }

    pub fn import(&self, all: &[(String, String)]) -> Result<usize, WebError> {
        let mut data = self.data()?;
        let mut added = 0;
        for (name, email) in all {
            if data.rows.iter().any(|c| same(&c.email, email)) {
                continue;
            }
            data.last_id += 1;
            let id = data.last_id;
            data.rows.push(Customer {
                id,
                name: name.clone(),
                email: email.clone(),
                active: true,
                version: 1,
            });
            added += 1;
        }
        Ok(added)
    }

    pub fn delete_several(&self, ids: &[i32]) -> Result<Vec<String>, WebError> {
        let mut data = self.data()?;
        let deleted = data.rows.extract_if(.., |c| ids.contains(&c.id));
        Ok(deleted.map(|c| c.name).collect())
    }

    pub fn has_users(&self) -> Result<bool, WebError> {
        Ok(!self.data()?.users.is_empty())
    }

    pub fn create_setup_link(&self, digest: &[u8], time: Duration) -> Result<(), WebError> {
        let mut data = self.data()?;
        data.setup.insert(digest.into(), Instant::now() + time);
        Ok(())
    }

    pub fn is_setup_link(&self, digest: &[u8]) -> Result<bool, WebError> {
        let data = self.data()?;
        let expires = data.setup.get(digest);
        Ok(expires.is_some_and(|expires| *expires > Instant::now()))
    }

    pub fn create_first_user(&self, name: &str, email: &str, hash: &str) -> Result<bool, WebError> {
        let mut data = self.data()?;
        if !data.users.is_empty() {
            return Ok(false);
        }
        let user = User {
            id: 1,
            name: name.into(),
            email: email.into(),
            role: Role::Admin,
            active: true,
            emails: Emails::ALL,
            version: 1,
        };
        data.users.push((user, hash.into()));
        Ok(true)
    }

    pub fn create_user(
        &self,
        name: &str,
        email: &str,
        role: Role,
    ) -> Result<Option<i32>, WebError> {
        let mut data = self.data()?;
        if data.users.iter().any(|(u, _)| same(&u.email, email)) {
            return Ok(None);
        }
        // Users are never deleted, so the number can't repeat.
        let id = data.users.len() as i32 + 1;
        let user = User {
            id,
            name: name.into(),
            email: email.into(),
            role,
            active: true,
            emails: Emails::ALL,
            version: 1,
        };
        data.users.push((user, String::new()));
        Ok(Some(id))
    }

    pub fn list_users(&self) -> Result<Vec<User>, WebError> {
        let mut users: Vec<_> = self.data()?.users.iter().map(|(u, _)| u.clone()).collect();
        users.sort_by_key(|u| u.name.to_lowercase());
        Ok(users)
    }

    pub fn get_user(&self, id: i32) -> Result<User, WebError> {
        self.data()?.user(id).cloned().ok_or(WebError::NotFound)
    }

    pub fn update_user(&self, user: &User) -> Result<UserSaved, WebError> {
        let mut data = self.data()?;
        let admin = |u: &User| u.role == Role::Admin && u.active;
        let current = data.user(user.id).ok_or(WebError::NotFound)?;
        if current.version != user.version {
            return Ok(UserSaved::Outdated);
        }
        let mut others = data.users.iter().filter(|(u, _)| u.id != user.id);
        if others.clone().any(|(u, _)| same(&u.email, &user.email)) {
            return Ok(UserSaved::EmailTaken);
        }
        if !admin(user) && !others.any(|(u, _)| admin(u)) {
            return Ok(UserSaved::LastAdmin);
        }
        let changed = User {
            emails: current.emails,
            version: user.version + 1,
            ..user.clone()
        };
        let row = data.users.iter_mut().find(|(u, _)| u.id == user.id);
        row.ok_or(WebError::NotFound)?.0 = changed;
        if !user.active {
            data.sessions.retain(|_, (id, _)| *id != user.id);
            data.links.remove(&user.id);
        }
        Ok(UserSaved::Yes)
    }

    pub fn set_emails(&self, user_id: i32, emails: Emails) -> Result<(), WebError> {
        let mut data = self.data()?;
        let row = data.users.iter_mut().find(|(u, _)| u.id == user_id);
        row.ok_or(WebError::NotFound)?.0.emails = emails;
        Ok(())
    }

    pub fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        Ok(self
            .data()?
            .users
            .iter()
            .find(|(u, _)| same(&u.email, email))
            .cloned())
    }

    pub fn set_password(&self, user_id: i32, hash: &str, keep: &[u8]) -> Result<(), WebError> {
        let mut data = self.data()?;
        let row = data.users.iter_mut().find(|(u, _)| u.id == user_id);
        row.ok_or(WebError::NotFound)?.1 = hash.into();
        data.sessions
            .retain(|digest, (id, _)| *id != user_id || digest == keep);
        data.links.remove(&user_id);
        Ok(())
    }

    pub fn create_password_link(
        &self,
        digest: &[u8],
        id: i32,
        time: Duration,
    ) -> Result<(), WebError> {
        self.data()?
            .links
            .insert(id, (digest.into(), Instant::now() + time));
        Ok(())
    }

    pub fn password_link_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let data = self.data()?;
        let valid = |(d, expires): &(Vec<u8>, Instant)| d == digest && *expires > Instant::now();
        let id = data
            .links
            .iter()
            .find(|(_, link)| valid(link))
            .map(|(id, _)| *id);
        Ok(id.and_then(|id| data.user(id)).cloned())
    }

    pub fn use_password_link(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let user = self.password_link_user(digest)?;
        let removed = user.and_then(|u| self.data().ok()?.links.remove(&u.id).map(|_| u));
        Ok(removed)
    }

    pub fn create_session(&self, digest: &[u8], id: i32, time: Duration) -> Result<(), WebError> {
        let mut data = self.data()?;
        data.sessions
            .retain(|_, (_, expires)| *expires > Instant::now());
        data.sessions
            .insert(digest.into(), (id, Instant::now() + time));
        Ok(())
    }

    pub fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let data = self.data()?;
        let session = data
            .sessions
            .get(digest)
            .filter(|(_, expires)| *expires > Instant::now());
        Ok(session
            .and_then(|(id, _)| data.user(*id))
            .filter(|u| u.active)
            .cloned())
    }

    pub fn count_other_sessions(&self, user: i32, this: &[u8]) -> Result<usize, WebError> {
        let (data, now) = (self.data()?, Instant::now());
        let others = data.sessions.iter().filter(|(digest, (id, expires))| {
            *id == user && digest.as_slice() != this && *expires > now
        });
        Ok(others.count())
    }

    pub fn delete_other_sessions(&self, user: i32, this: &[u8]) -> Result<(), WebError> {
        let mut data = self.data()?;
        data.sessions
            .retain(|digest, (id, _)| *id != user || digest == this);
        Ok(())
    }

    pub fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        self.data()?.sessions.remove(digest);
        Ok(())
    }
}

impl Data {
    fn user(&self, id: i32) -> Option<&User> {
        self.users.iter().find(|(u, _)| u.id == id).map(|(u, _)| u)
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

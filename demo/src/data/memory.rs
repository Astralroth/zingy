//! Data kept in memory: it is lost when the application closes.

use super::{Customer, PER_PAGE, Page, User};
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
    /// The only user, with their email and password hash.
    user: Option<(User, String, String)>,
    /// When each session expires.
    sessions: HashMap<Vec<u8>, Instant>,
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

    pub fn search(&self, text: &str, page: usize) -> Result<Page, WebError> {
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
        rows.sort_by_key(|c| c.name.to_lowercase());
        let (current, total) = Page::bounds(rows.len(), page);
        let customers = rows
            .into_iter()
            .skip((current - 1) * PER_PAGE)
            .take(PER_PAGE)
            .collect();
        Ok(Page {
            customers,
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
        });
        Ok(())
    }

    pub fn update(&self, customer: Customer) -> Result<(), WebError> {
        let mut data = self.data()?;
        let row = data.rows.iter_mut().find(|c| c.id == customer.id);
        *row.ok_or(WebError::NotFound)? = customer;
        Ok(())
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

    pub fn has_users(&self) -> Result<bool, WebError> {
        Ok(self.data()?.user.is_some())
    }

    pub fn create_first_user(&self, name: &str, email: &str, hash: &str) -> Result<bool, WebError> {
        let mut data = self.data()?;
        if data.user.is_some() {
            return Ok(false);
        }
        data.user = Some((
            User {
                id: 1,
                name: name.into(),
            },
            email.into(),
            hash.into(),
        ));
        Ok(true)
    }

    pub fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        let data = self.data()?;
        let user = data
            .user
            .as_ref()
            .filter(|(_, e, _)| e.to_lowercase() == email.to_lowercase());
        Ok(user.map(|(user, _, hash)| (user.clone(), hash.clone())))
    }

    pub fn create_session(&self, digest: &[u8], _: i32, time: Duration) -> Result<(), WebError> {
        let mut data = self.data()?;
        data.sessions.retain(|_, expires| *expires > Instant::now());
        data.sessions.insert(digest.into(), Instant::now() + time);
        Ok(())
    }

    pub fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let data = self.data()?;
        let valid = data
            .sessions
            .get(digest)
            .is_some_and(|expires| *expires > Instant::now());
        Ok(data
            .user
            .as_ref()
            .filter(|_| valid)
            .map(|(user, ..)| user.clone()))
    }

    pub fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        self.data()?.sessions.remove(digest);
        Ok(())
    }
}

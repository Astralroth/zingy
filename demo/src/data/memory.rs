//! Customers kept in memory: they are lost when the application closes.

use super::{Customer, PER_PAGE, Page};
use std::sync::{Arc, Mutex, MutexGuard};
use zingy::WebError;

#[derive(Default)]
struct Data {
    last_id: i32,
    rows: Vec<Customer>,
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
}

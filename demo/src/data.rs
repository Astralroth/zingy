//! Data access. The rest of the application only knows these methods: to use
//! SQL Server, replace their contents with Tiberius queries.

use std::sync::{Arc, Mutex, MutexGuard};
use zingy::WebError;

#[derive(Clone, Debug)]
pub struct Customer {
    pub id: u32,
    pub name: String,
    pub email: String,
    pub active: bool,
}

pub struct Page {
    pub customers: Vec<Customer>,
    pub current: usize,
    pub total: usize,
}

#[derive(Default)]
struct Store {
    last_id: u32,
    rows: Vec<Customer>,
}

#[derive(Clone)]
pub struct Customers(Arc<Mutex<Store>>);

impl Customers {
    pub const PER_PAGE: usize = 8;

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
        Self(Arc::new(Mutex::new(Store {
            last_id: rows.len() as u32,
            rows,
        })))
    }

    fn store(&self) -> Result<MutexGuard<'_, Store>, WebError> {
        self.0.lock().map_err(|e| WebError::Internal(e.to_string()))
    }

    /// A page out of range becomes the last existing one.
    pub async fn search(&self, text: &str, page: usize) -> Result<Page, WebError> {
        let text = text.trim().to_lowercase();
        let store = self.store()?;
        let mut rows: Vec<_> = store
            .rows
            .iter()
            .filter(|c| {
                c.name.to_lowercase().contains(&text) || c.email.to_lowercase().contains(&text)
            })
            .cloned()
            .collect();
        rows.sort_by_key(|c| c.name.to_lowercase());
        let total = rows.len().div_ceil(Self::PER_PAGE).max(1);
        let current = page.clamp(1, total);
        let customers = rows
            .into_iter()
            .skip((current - 1) * Self::PER_PAGE)
            .take(Self::PER_PAGE)
            .collect();
        Ok(Page {
            customers,
            current,
            total,
        })
    }

    pub async fn get(&self, id: u32) -> Result<Customer, WebError> {
        let store = self.store()?;
        let customer = store.rows.iter().find(|c| c.id == id);
        customer.cloned().ok_or(WebError::NotFound)
    }

    pub async fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        let mut store = self.store()?;
        store.last_id += 1;
        let id = store.last_id;
        store.rows.push(Customer {
            id,
            name: name.into(),
            email: email.into(),
            active,
        });
        Ok(())
    }

    pub async fn update(&self, customer: Customer) -> Result<(), WebError> {
        let mut store = self.store()?;
        let row = store.rows.iter_mut().find(|c| c.id == customer.id);
        *row.ok_or(WebError::NotFound)? = customer;
        Ok(())
    }

    pub async fn delete(&self, id: u32) -> Result<(), WebError> {
        let mut store = self.store()?;
        let before = store.rows.len();
        store.rows.retain(|c| c.id != id);
        if store.rows.len() == before {
            Err(WebError::NotFound)
        } else {
            Ok(())
        }
    }
}

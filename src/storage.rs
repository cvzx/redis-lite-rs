use chrono::{DateTime, Utc};
use std::collections::HashMap;

use crate::Bytes;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("Error")]
    Custom,
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Debug)]
pub struct Storage {
    kv: HashMap<Bytes, Bytes>,
    kexp: HashMap<Bytes, DateTime<Utc>>,
}

impl Default for Storage {
    fn default() -> Self {
        Self::new()
    }
}

impl Storage {
    pub fn new() -> Self {
        Self {
            kv: HashMap::new(),
            kexp: HashMap::new(),
        }
    }

    pub fn set_with_ex(
        &mut self,
        key: Bytes,
        value: Bytes,
        ex_at: Option<DateTime<Utc>>,
    ) -> Option<Bytes> {
        if let Some(ex) = ex_at {
            self.kexp.insert(key.clone(), ex);
        }

        self.set(key, value)
    }

    pub fn set(&mut self, key: Bytes, value: Bytes) -> Option<Bytes> {
        self.kv.insert(key, value)
    }

    pub fn get(&mut self, key: &Bytes) -> Option<Bytes> {
        match (self.kv.get(key), self.kexp.get(key)) {
            (_, Some(&exp)) if Utc::now() > exp => {
                self.delete(key);
                None
            }
            (value, _) => value.cloned(),
        }
    }

    pub fn exist(&self, key: &Bytes) -> bool {
        self.kv.contains_key(key)
    }

    pub fn delete(&mut self, key: &Bytes) -> Option<Bytes> {
        self.kexp.remove(key);

        self.kv.remove(key)
    }

    pub fn size(&self) -> usize {
        self.kv.len()
    }

    pub fn iter_exp(&self) -> impl Iterator<Item = (&Bytes, &DateTime<Utc>)> {
        self.kexp.iter()
    }
}

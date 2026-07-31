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
    inner: HashMap<Bytes, Bytes>,
}

impl Default for Storage {
    fn default() -> Self {
        Self::new()
    }
}

impl Storage {
    pub fn new() -> Self {
        Self {
            inner: HashMap::new(),
        }
    }

    pub fn set(&mut self, key: Bytes, value: Bytes) -> StorageResult<()> {
        self.inner.insert(key, value);

        Ok(())
    }

    pub fn get(&self, key: &Bytes) -> StorageResult<Option<Bytes>> {
        let value = self.inner.get(key).cloned();

        Ok(value)
    }
}

mod data_types;

use chrono::{DateTime, Utc};
use std::collections::HashMap;

use crate::{Bytes, Key};
use data_types::DataType;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("WRONGTYPE {0}")]
    WrongType(String),
    #[error("Index out of range")]
    Custom,
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Debug)]
pub struct Storage {
    kv: HashMap<Key, DataType>,
    kexp: HashMap<Key, DateTime<Utc>>,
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
        key: Key,
        value: Bytes,
        ex_at: Option<DateTime<Utc>>,
    ) -> Option<Bytes> {
        if let Some(ex) = ex_at {
            self.kexp.insert(key.clone(), ex);
        }

        self.set(key, value)
    }

    pub fn set(&mut self, key: Key, value: Bytes) -> Option<Bytes> {
        self.kv
            .insert(key, DataType::String(value.clone()))
            .map(|_| value)
    }

    pub fn get(&mut self, key: &Key) -> StorageResult<Option<Bytes>> {
        if let Some(&exp) = self.kexp.get(key)
            && Utc::now() > exp
        {
            self.delete(key);

            return Ok(None);
        }

        match self.kv.get(key) {
            Some(DataType::String(val)) => Ok(Some(val.to_vec())),
            Some(_) => Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            )),
            None => Ok(None),
        }
    }

    pub fn exist(&self, key: &Key) -> bool {
        self.kv.contains_key(key)
    }

    pub fn delete(&mut self, key: &Key) -> bool {
        self.kexp.remove(key);

        self.kv.remove(key).is_some()
    }

    pub fn lpush(&mut self, key: Key, values: Vec<Bytes>) -> StorageResult<usize> {
        let DataType::List(list) = self.kv.entry(key).or_insert(DataType::List(vec![])) else {
            return Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            ));
        };

        for val in values {
            list.insert(0, val);
        }

        Ok(list.len())
    }

    pub fn rpush(&mut self, key: Key, values: Vec<Bytes>) -> StorageResult<usize> {
        let DataType::List(list) = self.kv.entry(key).or_insert(DataType::List(vec![])) else {
            return Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            ));
        };

        for val in values {
            list.push(val);
        }

        Ok(list.len())
    }

    pub fn lrange(&self, key: &Bytes, i: i64, j: i64) -> StorageResult<Vec<Bytes>> {
        let Some(list) = self.kv.get(key) else {
            return Ok(vec![]);
        };

        let DataType::List(list) = list else {
            return Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            ));
        };

        if list.is_empty() {
            return Ok(vec![]);
        }

        let start = match normalize_index(i, list.len()) {
            IndexPosition::Within(i) => i,
            IndexPosition::BeforeStart => 0,
            IndexPosition::AfterEnd => return Ok(vec![]),
        };

        let stop = match normalize_index(j, list.len()) {
            IndexPosition::Within(j) => j,
            IndexPosition::BeforeStart => return Ok(vec![]),
            IndexPosition::AfterEnd => list.len() - 1,
        };

        let Some(list) = list.get(start..=stop) else {
            return Ok(vec![]);
        };

        Ok(list.to_vec())
    }

    pub fn size(&self) -> usize {
        self.kv.len()
    }

    pub fn iter_exp(&self) -> impl Iterator<Item = (&Key, &DateTime<Utc>)> {
        self.kexp.iter()
    }
}

#[derive(Debug)]
enum IndexPosition {
    BeforeStart,
    Within(usize),
    AfterEnd,
}

fn normalize_index(i: i64, len: usize) -> IndexPosition {
    if i < 0 {
        let Ok(i) = usize::try_from(i.unsigned_abs()) else {
            return IndexPosition::BeforeStart;
        };

        match len.checked_sub(i) {
            Some(i) => IndexPosition::Within(i),
            None => IndexPosition::BeforeStart,
        }
    } else {
        let Ok(i) = usize::try_from(i) else {
            return IndexPosition::AfterEnd;
        };

        if i >= len {
            return IndexPosition::AfterEnd;
        }

        IndexPosition::Within(i)
    }
}

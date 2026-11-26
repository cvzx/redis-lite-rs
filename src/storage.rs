mod data_types;
mod rdb;

use std::collections::{HashMap, TryReserveError};

use bytes::Bytes;
use chrono::{DateTime, Utc};
use data_types::DataType;
pub(crate) use rdb::{dump, load};

use crate::types::Key;

#[derive(thiserror::Error, Debug)]
pub enum StorageError {
    #[error("WRONGTYPE {0}")]
    WrongType(String),
    #[error("value is not an integer or out of range")]
    WrongInt,
    #[error("data store disconnected")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    TryReserve(#[from] TryReserveError),
    #[error("{0}")]
    Other(String),
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Debug, Default)]
pub struct StorageOpts {
    hash_table_size: Option<usize>,
    expire_hash_table_size: Option<usize>,
}

#[derive(Debug)]
pub struct Storage {
    kv: HashMap<Key, DataType>,
    kexp: HashMap<Key, DateTime<Utc>>,
}

impl Default for Storage {
    fn default() -> Self {
        Storage::new(StorageOpts::default())
    }
}

impl Storage {
    pub fn new(opts: StorageOpts) -> Self {
        Self {
            kv: HashMap::with_capacity(opts.hash_table_size.unwrap_or_default()),
            kexp: HashMap::with_capacity(opts.expire_hash_table_size.unwrap_or_default()),
        }
    }

    pub fn set(
        &mut self,
        key: impl Into<Key>,
        value: impl Into<Bytes>,
        expires_at: Option<DateTime<Utc>>,
    ) -> Option<Bytes> {
        let key = key.into();
        let value = value.into();

        match expires_at {
            Some(ex) => self.kexp.insert(key.clone(), ex),
            None => self.kexp.remove(&key),
        };

        self.kv.insert(key, DataType::String(value.clone())).map(|_| value)
    }

    pub fn get(&mut self, key: impl AsRef<[u8]>) -> StorageResult<Option<Bytes>> {
        let key = key.as_ref();

        if let Some(exp) = self.kexp.get(key)
            && Utc::now() > *exp
        {
            self.delete(key);

            return Ok(None);
        }

        match self.kv.get(key) {
            Some(DataType::String(val)) => Ok(Some(val.clone())),
            Some(_) => Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            )),
            None => Ok(None),
        }
    }

    pub fn expire_at(&self, key: impl AsRef<[u8]>) -> ExpiryStatus {
        let k = key.as_ref();

        if !self.kv.contains_key(k) {
            return ExpiryStatus::Missing;
        }

        match self.kexp.get(k) {
            Some(t) if Utc::now() > *t => ExpiryStatus::Missing,
            Some(t) => ExpiryStatus::ExpiresAt(*t),
            None => ExpiryStatus::Persistent,
        }
    }

    pub fn exist(&self, key: impl AsRef<[u8]>) -> bool {
        let key = key.as_ref();

        self.kv.contains_key(key)
    }

    pub fn delete(&mut self, key: impl AsRef<[u8]>) -> bool {
        let key = key.as_ref();

        self.kexp.remove(key);
        self.kv.remove(key).is_some()
    }

    pub fn lpush(
        &mut self,
        key: impl Into<Key>,
        values: impl IntoIterator<Item = impl Into<Bytes>>,
    ) -> StorageResult<usize> {
        let key = key.into();

        let DataType::List(list) = self.kv.entry(key).or_insert(DataType::List(vec![])) else {
            return Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            ));
        };

        for val in values {
            list.insert(0, val.into());
        }

        Ok(list.len())
    }

    pub fn rpush(
        &mut self,
        key: impl Into<Key>,
        values: impl IntoIterator<Item = impl Into<Bytes>>,
    ) -> StorageResult<usize> {
        let key = key.into();

        let DataType::List(list) = self.kv.entry(key).or_insert(DataType::List(vec![])) else {
            return Err(StorageError::WrongType(
                "Operation against a key holding the wrong kind of value".into(),
            ));
        };

        for val in values {
            list.push(val.into());
        }

        Ok(list.len())
    }

    pub fn expire(&mut self, key: impl Into<Key>, expires_at: DateTime<Utc>) -> bool {
        let k = key.into();
        if matches!(self.expire_at(&k), ExpiryStatus::Missing) {
            return false;
        };

        self.kexp.insert(k, expires_at);

        true
    }

    pub fn lrange(&self, key: impl AsRef<[u8]>, i: i64, j: i64) -> StorageResult<Vec<Bytes>> {
        let key = key.as_ref();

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

    pub(crate) fn exp_size(&self) -> usize {
        self.kexp.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Key, &DataType, Option<&DateTime<Utc>>)> {
        self.kv.iter().map(|(k, v)| (k, v, self.kexp.get(k)))
    }

    pub fn iter_exp(&self) -> impl Iterator<Item = (&Key, &DateTime<Utc>)> {
        self.kexp.iter()
    }

    pub(crate) fn reserve(
        &mut self,
        kv_size: Option<usize>,
        kexp_size: Option<usize>,
    ) -> StorageResult<()> {
        if let Some(kv_size) = kv_size {
            self.kv.try_reserve(kv_size)?;
        }

        if let Some(kexp_size) = kexp_size {
            self.kexp.try_reserve(kexp_size)?;
        }

        Ok(())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExpiryStatus {
    Persistent,
    Missing,
    ExpiresAt(DateTime<Utc>),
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

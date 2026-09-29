use anyhow::{Context, Result};
use std::str::FromStr;

pub type Bytes = Vec<u8>;
pub type Key = Bytes;

pub fn bytes_into<T: FromStr>(val: Bytes) -> Result<T> {
    String::from_utf8(val)
        .ok()
        .and_then(|v| v.parse::<T>().ok())
        .context("Cannot be converted from bytes")
}

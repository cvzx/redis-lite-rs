use std::str::FromStr;

use anyhow::{Context, Result};

pub use crate::types::*;

pub fn bytes_into<T: FromStr>(val: Bytes) -> Result<T> {
    String::from_utf8(val)
        .ok()
        .and_then(|v| v.parse::<T>().ok())
        .context("Cannot be converted from bytes")
}

use std::str::FromStr;

pub use crate::types::*;

pub fn bytes_into<T: FromStr>(val: impl AsRef<[u8]>) -> Option<T> {
    let val = val.as_ref();

    std::str::from_utf8(val).ok().and_then(|s| s.parse::<T>().ok())
}

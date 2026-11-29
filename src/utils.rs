use std::str::FromStr;

pub use crate::types::*;

pub fn parse_ascii_int<T>(val: impl AsRef<[u8]>) -> Option<T>
where
    T: FromStr + Integer,
{
    let val = val.as_ref();

    std::str::from_utf8(val).ok().and_then(|s| s.parse::<T>().ok())
}

use std::borrow::Borrow;
use std::fmt;
use std::num::NonZeroU64;

use bytes::Bytes;

#[derive(Clone, Eq, Hash, PartialEq)]

pub struct Key(Bytes);

impl From<Bytes> for Key {
    fn from(bytes: Bytes) -> Self {
        Key(bytes)
    }
}

impl From<&'static str> for Key {
    fn from(value: &'static str) -> Self {
        Key(Bytes::from_static(value.as_bytes()))
    }
}

impl AsRef<[u8]> for Key {
    fn as_ref(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl Borrow<[u8]> for Key {
    fn borrow(&self) -> &[u8] {
        self.0.as_ref()
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", String::from_utf8_lossy(&self.0))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

pub trait Integer: std::fmt::Display {}
impl<T> Integer for &T where T: Integer {}

impl Integer for usize {}
impl Integer for i64 {}
impl Integer for u64 {}
impl Integer for NonZeroU64 {}

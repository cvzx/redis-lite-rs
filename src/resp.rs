use bytes::{Bytes, TryGetError};

mod decode;
mod encode;

#[derive(thiserror::Error, Debug)]
pub enum RespError {
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("packet incomplete")]
    Incomplete,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid UTF-8")]
    InvalidUtf8(#[from] std::str::Utf8Error),
    #[error("internal decoder error: frame passed validation but failed to parse")]
    Internal,
}

impl From<TryGetError> for RespError {
    fn from(_err: TryGetError) -> Self {
        RespError::Incomplete
    }
}

pub type RespResult<T> = Result<T, RespError>;

#[derive(Debug, Clone, PartialEq)]
pub enum Resp {
    SimpleString(String),
    Error(String),
    Integer(i64),
    BulkString(Bytes),
    Array(Vec<Resp>),
    Null,
}

#[derive(Default, Clone)]
pub struct RespCodec;

impl RespCodec {
    pub fn new() -> RespCodec {
        RespCodec
    }
}

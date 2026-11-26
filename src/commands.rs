use std::iter::from_fn;
use std::num::NonZeroU64;
use std::str::FromStr;
use std::vec::IntoIter;

use bytes::Bytes;
use chrono::{DateTime, TimeDelta, Utc};

use crate::resp::Resp;
use crate::storage::StorageError;
use crate::utils::*;

#[derive(thiserror::Error, Debug)]
pub enum CmdError {
    #[error("empty command")]
    Empty,
    #[error("Unknown command: {}", .0.escape_ascii())]
    Unknown(Bytes),
    #[error("value is not an integer or out of range")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("value is not an integer or out of range")]
    ParseInt(#[from] std::num::ParseIntError),
    #[error("wrong number of arguments for '{}' command", .0.escape_ascii())]
    WrongNumArgs(Bytes),
    #[error("syntax error")]
    Syntax,
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

pub type CmdResult<T> = Result<T, CmdError>;

#[derive(Debug)]
pub enum Cmd {
    Ping(Option<Bytes>),
    Echo(Bytes),
    Set(Key, Bytes, Option<Expiry>),
    Get(Key),
    Lpush(Key, Vec<Bytes>),
    Rpush(Key, Vec<Bytes>),
    Lrange(Key, i64, i64),
    Exists(Vec<Key>),
    Del(Vec<Key>),
    Incr(Key),
    Decr(Key),
    Ttl(Key),
    Pttl(Key),
    Expire(Key, Expiry),
    DbSize,
    Save,
    Reload,
    Command,
    Client,
}

impl TryFrom<Resp> for Cmd {
    type Error = CmdError;

    fn try_from(resp: Resp) -> Result<Self, Self::Error> {
        let mut parse = Parse::from_resp(resp)?;

        match parse.cmd.as_ref() {
            b"PING" => {
                let arg = parse.next_bytes_opt()?;
                parse.finish()?;

                Ok(Cmd::Ping(arg))
            }
            b"ECHO" => {
                let arg = parse.next_bytes()?;
                parse.finish()?;

                Ok(Cmd::Echo(arg))
            }
            b"GET" => {
                let key = parse.next_bytes()?.into();
                parse.finish()?;

                Ok(Cmd::Get(key))
            }
            b"SET" => {
                let key = parse.next_bytes()?.into();
                let value = parse.next_bytes()?;
                let expiry_opt = parse.next_expiry_opt()?;
                parse.finish().map_err(|_| CmdError::Syntax)?;

                Ok(Cmd::Set(key, value, expiry_opt))
            }
            b"LPUSH" => {
                let key = parse.next_bytes()?.into();
                let values = parse.next_vec::<Bytes>()?;

                if values.is_empty() {
                    return Err(CmdError::WrongNumArgs(parse.cmd));
                }

                Ok(Cmd::Lpush(key, values))
            }
            b"RPUSH" => {
                let key = parse.next_bytes()?.into();
                let values = parse.next_vec::<Bytes>()?;

                if values.is_empty() {
                    return Err(CmdError::WrongNumArgs(parse.cmd));
                }

                Ok(Cmd::Rpush(key, values))
            }
            b"LRANGE" => {
                let key = parse.next_bytes()?.into();
                let start = parse.next_int()?;
                let end = parse.next_int()?;
                parse.finish()?;

                Ok(Cmd::Lrange(key, start, end))
            }
            b"EXISTS" => {
                let keys = parse.next_vec::<Key>()?;

                if keys.is_empty() {
                    return Err(CmdError::WrongNumArgs(parse.cmd));
                }

                Ok(Cmd::Exists(keys))
            }
            b"DEL" => {
                let keys = parse.next_vec::<Key>()?;

                Ok(Cmd::Del(keys))
            }
            b"INCR" => {
                let key = parse.next_bytes()?.into();
                parse.finish()?;

                Ok(Cmd::Incr(key))
            }
            b"DECR" => {
                let key = parse.next_bytes()?.into();
                parse.finish()?;

                Ok(Cmd::Decr(key))
            }
            b"TTL" => {
                let key = parse.next_bytes()?.into();
                parse.finish()?;

                Ok(Cmd::Ttl(key))
            }
            b"PTTL" => {
                let key = parse.next_bytes()?.into();
                parse.finish()?;

                Ok(Cmd::Pttl(key))
            }
            b"EXPIRE" => {
                let key = parse.next_bytes()?.into();
                let expiry = Expiry::Ex(parse.next_int()?);
                parse.finish()?;

                Ok(Cmd::Expire(key, expiry))
            }
            b"COMMAND" => Ok(Cmd::Command),
            b"CLIENT" => Ok(Cmd::Client),
            b"DBSIZE" => Ok(Cmd::DbSize),
            b"SAVE" => Ok(Cmd::Save),
            b"RELOAD" => Ok(Cmd::Reload),
            _ => Err(CmdError::Unknown(parse.cmd)),
        }
    }
}

#[derive(Debug)]
struct Parse {
    cmd: Bytes,
    args: IntoIter<Resp>,
}

impl Parse {
    fn from_resp(resp: Resp) -> CmdResult<Parse> {
        let Resp::Array(resps) = resp else {
            return Err(CmdError::Protocol("expected an array".into()));
        };

        let mut args = resps.into_iter();

        let cmd = match args.next() {
            Some(Resp::BulkString(arg)) => Ok(arg),
            Some(_) => Err(CmdError::Protocol("expected a bulk string".into())),
            None => Err(CmdError::Empty),
        }?;

        let cmd = cmd.to_ascii_uppercase().into();

        Ok(Parse { cmd, args })
    }

    fn next_expiry_opt(&mut self) -> CmdResult<Option<Expiry>> {
        let Some(name) = self.next_bytes_opt()? else {
            return Ok(None);
        };
        let value = self.next_bytes_opt()?.ok_or(CmdError::Syntax)?;
        let expiry = Expiry::from_bytes(name, value)?;

        Ok(Some(expiry))
    }

    fn next_int<T>(&mut self) -> CmdResult<T>
    where
        T: Integer + FromStr,
        CmdError: From<<T as FromStr>::Err>,
    {
        parse_int(self.next_bytes()?.as_ref())
    }

    fn next_vec<T: From<Bytes>>(&mut self) -> CmdResult<Vec<T>> {
        from_fn(|| self.next_bytes_opt().transpose()).map(|r| r.map(T::from)).collect()
    }

    fn next_bytes(&mut self) -> CmdResult<Bytes> {
        match self.next_bytes_opt()? {
            Some(arg) => Ok(arg),
            None => Err(CmdError::WrongNumArgs(self.cmd.clone())),
        }
    }

    fn next_bytes_opt(&mut self) -> CmdResult<Option<Bytes>> {
        match self.args.next() {
            Some(Resp::BulkString(arg)) => Ok(Some(arg)),
            Some(_) => Err(CmdError::Protocol("expected a bulk string".into())),
            None => Ok(None),
        }
    }

    fn finish(&mut self) -> CmdResult<()> {
        if self.args.next().is_some() {
            Err(CmdError::WrongNumArgs(self.cmd.clone()))
        } else {
            Ok(())
        }
    }
}

fn parse_int<T>(bytes: &[u8]) -> CmdResult<T>
where
    T: Integer + FromStr,
    CmdError: From<<T as FromStr>::Err>,
{
    let int_str = std::str::from_utf8(bytes)?;
    let int = int_str.parse::<T>()?;

    Ok(int)
}

#[derive(Debug, Clone, Copy)]
pub enum Expiry {
    Ex(NonZeroU64),
    Px(NonZeroU64),
    ExAt(NonZeroU64),
    PxAt(NonZeroU64),
}

impl Expiry {
    fn from_bytes(name: Bytes, value: Bytes) -> CmdResult<Expiry> {
        let name = &name.to_ascii_uppercase()[..];
        let value = value.as_ref();

        match name {
            b"EX" => Ok(Expiry::Ex(parse_int(value)?)),
            b"PX" => Ok(Expiry::Px(parse_int(value)?)),
            b"EXAT" => Ok(Expiry::ExAt(parse_int(value)?)),
            b"PXAT" => Ok(Expiry::PxAt(parse_int(value)?)),
            _ => Err(CmdError::Syntax),
        }
    }

    pub fn to_datetime(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Expiry::Ex(sec) => {
                now.checked_add_signed(TimeDelta::try_seconds(i64::try_from(sec.get()).ok()?)?)
            }
            Expiry::Px(millis) => now.checked_add_signed(TimeDelta::try_milliseconds(
                i64::try_from(millis.get()).ok()?,
            )?),
            Expiry::ExAt(timestamp_sec) => {
                DateTime::from_timestamp(i64::try_from(timestamp_sec.get()).ok()?, 0)
            }
            Expiry::PxAt(timestamp_millis) => {
                DateTime::from_timestamp_millis(i64::try_from(timestamp_millis.get()).ok()?)
            }
        }
    }
}

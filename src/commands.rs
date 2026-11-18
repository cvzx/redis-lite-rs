use bytes::Bytes;
use chrono::{DateTime, TimeDelta, Utc};

use crate::resp::Resp;
use crate::utils::*;

#[derive(thiserror::Error, Debug)]
pub enum CommandError {
    #[error("Malformed command: {0}")]
    Malformed(String),
    #[error("Unknown command: {0}")]
    Unknown(String),
}

pub type CommandResult<T> = Result<T, CommandError>;

#[derive(Debug, Clone, Copy)]
pub enum Expiry {
    EX(u64),
    PX(u64),
    ExAt(u64),
    PxAt(u64),
}

impl Expiry {
    pub fn to_datetime(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Expiry::EX(sec) => {
                now.checked_add_signed(TimeDelta::try_seconds(i64::try_from(sec).ok()?)?)
            }
            Expiry::PX(millis) => {
                now.checked_add_signed(TimeDelta::try_milliseconds(i64::try_from(millis).ok()?)?)
            }
            Expiry::ExAt(timestamp_sec) => {
                DateTime::from_timestamp(i64::try_from(timestamp_sec).ok()?, 0)
            }
            Expiry::PxAt(timestamp_millis) => {
                DateTime::from_timestamp_millis(i64::try_from(timestamp_millis).ok()?)
            }
        }
    }
}

#[derive(Debug)]
pub enum Command {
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

impl Command {
    pub fn from_resp(resp_packet: Resp) -> CommandResult<Command> {
        // Expected RESP Array of Bulk Strings
        let (cmd, args) = into_parts(resp_packet)?;

        match (&cmd[..], args) {
            (b"PING", args) => Command::ping(args),
            (b"ECHO", args) => Command::echo(args),
            (b"SET", args) => Command::set(args),
            (b"GET", args) => Command::get(args),
            (b"LPUSH", args) => Command::lpush(args),
            (b"RPUSH", args) => Command::rpush(args),
            (b"LRANGE", args) => Command::lrange(args),
            (b"EXISTS", args) => Command::exists(args),
            (b"DEL", args) => Command::del(args),
            (b"INCR", args) => Command::incr(args),
            (b"DECR", args) => Command::decr(args),
            (b"TTL", args) => Command::ttl(args),
            (b"PTTL", args) => Command::pttl(args),
            (b"EXPIRE", args) => Command::expire(args),
            (b"COMMAND", _) => Ok(Command::Command),
            (b"CLIENT", _) => Ok(Command::Client),
            (b"DBSIZE", _) => Ok(Command::DbSize),
            (b"SAVE", _) => Ok(Command::Save),
            (b"RELOAD", _) => Ok(Command::Reload),
            (cmd, _) => Err(CommandError::Unknown(format!("{cmd:?}"))),
        }
    }

    fn ping(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let arg = args.into_iter().next();

        match arg {
            Some(Resp::BulkString(arg)) => Ok(Command::Ping(Some(arg))),
            None => Ok(Command::Ping(None)),
            Some(_) => Err(CommandError::Malformed("Invalid PING argument".into())),
        }
    }

    fn echo(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let Some(Resp::BulkString(arg)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid ECHO argument".into()));
        };

        Ok(Command::Echo(arg))
    }

    fn set(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key_bytes)) = args.next() else {
            return Err(CommandError::Malformed("Invalid SET first arguments".into()));
        };
        let key = key_bytes.into();

        let Some(Resp::BulkString(value)) = args.next() else {
            return Err(CommandError::Malformed("Invalid SET second arguments".into()));
        };

        let Some(subcmd) = args.next() else {
            return Ok(Command::Set(key, value, None));
        };
        let Resp::BulkString(subcmd) = subcmd else {
            return Err(CommandError::Malformed("subcommand name must be BulkString".into()));
        };

        match subcmd.to_ascii_uppercase().as_slice() {
            b"EX" => {
                let exp_bytes = next_bulk_string(args, "EX")?;
                let exp = bytes_into(exp_bytes)
                    .ok_or_else(|| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::EX(exp))))
            }
            b"PX" => {
                let exp_bytes = next_bulk_string(args, "PX")?;
                let exp = bytes_into(exp_bytes)
                    .ok_or_else(|| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::PX(exp))))
            }
            b"EXAT" => {
                let exp_bytes = next_bulk_string(args, "EXAT")?;
                let exp = bytes_into(exp_bytes)
                    .ok_or_else(|| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::ExAt(exp))))
            }
            b"PXAT" => {
                let exp_bytes = next_bulk_string(args, "PXAT")?;
                let exp = bytes_into(exp_bytes)
                    .ok_or_else(|| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::PxAt(exp))))
            }
            _ => Err(CommandError::Malformed("Unsupported SET subcommand".into())),
        }
    }

    fn get(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid GET arguments".into()));
        };

        Ok(Command::Get(key.into()))
    }

    fn lpush(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LPUSH arguments".into()));
        };

        let values = extract_bulk_strings_arr(args)?;

        Ok(Command::Lpush(key.into(), values))
    }

    fn rpush(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid RPUSH arguments".into()));
        };

        let values = extract_bulk_strings_arr(args)?;

        Ok(Command::Rpush(key.into(), values))
    }

    fn lrange(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LRANGE arguments".into()));
        };

        let Some(Resp::BulkString(start_bytes)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LRANGE START argument".into()));
        };
        let start = bytes_into::<i64>(start_bytes)
            .ok_or_else(|| CommandError::Malformed("start index must be valid integer".into()))?;

        let Some(Resp::BulkString(end_bytes)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LRANGE STOP argument".into()));
        };
        let end = bytes_into::<i64>(end_bytes)
            .ok_or_else(|| CommandError::Malformed("end index must be valid integer".into()))?;

        Ok(Command::Lrange(key.into(), start, end))
    }

    fn exists(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut keys = vec![];

        for arg in args {
            match arg {
                Resp::BulkString(key) => keys.push(key.into()),
                _ => return Err(CommandError::Malformed("key must be bulk string".into())),
            }
        }

        Ok(Command::Exists(keys))
    }

    fn del(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut keys = vec![];

        for arg in args {
            match arg {
                Resp::BulkString(key) => keys.push(key.into()),
                _ => return Err(CommandError::Malformed("key must be bulk string".into())),
            }
        }

        Ok(Command::Del(keys))
    }

    fn incr(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let Some(Resp::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid GET argument".into()));
        };

        Ok(Command::Incr(key.into()))
    }

    fn decr(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let Some(Resp::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid GET argument".into()));
        };

        Ok(Command::Decr(key.into()))
    }

    fn ttl(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let Some(Resp::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid TTL argument".into()));
        };

        Ok(Command::Ttl(key.into()))
    }

    fn pttl(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let Some(Resp::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid TTL argument".into()));
        };

        Ok(Command::Pttl(key.into()))
    }

    fn expire(args: impl IntoIterator<Item = Resp>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(Resp::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid first EXPIRE argument".into()));
        };

        let Some(Resp::BulkString(exp_bytes)) = args.next() else {
            return Err(CommandError::Malformed("Invalid first EXPIRE argument".into()));
        };
        let exp = bytes_into(exp_bytes)
            .ok_or_else(|| CommandError::Malformed("Invalid EXPIRE argument value".into()))?;

        Ok(Command::Expire(key.into(), Expiry::EX(exp)))
    }
}

fn into_parts(resp: Resp) -> CommandResult<(Bytes, Vec<Resp>)> {
    let Resp::Array(mut cmd_vec) = resp else {
        return Err(CommandError::Malformed("command must be array".into()));
    };
    if cmd_vec.is_empty() {
        return Err(CommandError::Malformed("command array is empty".into()));
    }
    let Resp::BulkString(cmd) = cmd_vec.remove(0) else {
        return Err(CommandError::Malformed("command name must be BulkString".into()));
    };

    Ok((cmd, cmd_vec))
}

fn next_bulk_string(mut args: impl Iterator<Item = Resp>, subcmd: &str) -> CommandResult<Bytes> {
    let Some(exp) = args.next() else {
        return Err(CommandError::Malformed(format!("Missing {subcmd} arguments")));
    };
    let Resp::BulkString(exp) = exp else {
        return Err(CommandError::Malformed(format!("Invalid {subcmd} arguments")));
    };

    Ok(exp)
}

fn extract_bulk_strings_arr(args: impl Iterator<Item = Resp>) -> CommandResult<Vec<Bytes>> {
    let mut values = vec![];

    for arg in args {
        match arg {
            Resp::BulkString(val) => values.push(val),
            _ => return Err(CommandError::Malformed("value must be bulk string".into())),
        }
    }

    Ok(values)
}

use crate::utils;
use crate::{Bytes, Key, RESP};

#[derive(thiserror::Error, Debug)]
pub enum CommandError {
    #[error("Malformed command: {0}")]
    Malformed(String),
    #[error("Unknown command: {0}")]
    Unknown(String),
}

pub type CommandResult<T> = Result<T, CommandError>;

#[derive(Debug)]
pub enum Expiry {
    EX(u64),
    PX(u64),
    ExAt(u64),
    PxAt(u64),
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
    DbSize,
    Command,
    Client,
}

impl Command {
    pub fn from_resp(resp_packet: RESP) -> CommandResult<Command> {
        let (cmd, args) = into_parts(resp_packet)?;

        match (cmd.as_slice(), args) {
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
            (b"COMMAND", _) => Ok(Command::Command),
            (b"CLIENT", _) => Ok(Command::Client),
            (b"DBSIZE", _) => Ok(Command::DbSize),
            (cmd, _) => Err(CommandError::Unknown(format!("{cmd:?}"))),
        }
    }

    fn ping(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let arg = args.into_iter().next();

        match arg {
            Some(RESP::BulkString(arg)) => Ok(Command::Ping(Some(arg))),
            None => Ok(Command::Ping(None)),
            Some(_) => Err(CommandError::Malformed("Invalid PING argument".into())),
        }
    }

    fn echo(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let Some(RESP::BulkString(arg)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid ECHO argument".into()));
        };

        Ok(Command::Echo(arg))
    }

    fn set(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(RESP::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed(
                "Invalid SET first arguments".into(),
            ));
        };
        let Some(RESP::BulkString(value)) = args.next() else {
            return Err(CommandError::Malformed(
                "Invalid SET second arguments".into(),
            ));
        };

        let Some(subcmd) = args.next() else {
            return Ok(Command::Set(key, value, None));
        };
        let RESP::BulkString(subcmd) = subcmd else {
            return Err(CommandError::Malformed(
                "subcommand name must be BulkString".into(),
            ));
        };

        match subcmd.as_slice() {
            b"EX" => {
                let exp_bytes = next_bulk_string(args, "EX")?;
                let exp = utils::bytes_into(exp_bytes)
                    .map_err(|_| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::EX(exp))))
            }
            b"PX" => {
                let exp_bytes = next_bulk_string(args, "PX")?;
                let exp = utils::bytes_into(exp_bytes)
                    .map_err(|_| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::PX(exp))))
            }
            b"EXAT" => {
                let exp_bytes = next_bulk_string(args, "EXAT")?;
                let exp = utils::bytes_into(exp_bytes)
                    .map_err(|_| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::ExAt(exp))))
            }
            b"PXAT" => {
                let exp_bytes = next_bulk_string(args, "PXAT")?;
                let exp = utils::bytes_into(exp_bytes)
                    .map_err(|_| CommandError::Malformed("Invalid argument value".into()))?;

                Ok(Command::Set(key, value, Some(Expiry::PxAt(exp))))
            }
            _ => Err(CommandError::Malformed("Unsupported SET subcommand".into())),
        }
    }

    fn get(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(RESP::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid GET arguments".into()));
        };

        Ok(Command::Get(key))
    }

    fn lpush(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(RESP::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LPUSH arguments".into()));
        };

        let values = extract_bulk_strings_arr(args)?;

        Ok(Command::Lpush(key, values))
    }

    fn rpush(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(RESP::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid RPUSH arguments".into()));
        };

        let values = extract_bulk_strings_arr(args)?;

        Ok(Command::Rpush(key, values))
    }

    fn lrange(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut args = args.into_iter();

        let Some(RESP::BulkString(key)) = args.next() else {
            return Err(CommandError::Malformed("Invalid LRANGE arguments".into()));
        };

        let Some(RESP::BulkString(start_bytes)) = args.next() else {
            return Err(CommandError::Malformed(
                "Invalid LRANGE START argument".into(),
            ));
        };
        let start = utils::bytes_into::<i64>(start_bytes)
            .map_err(|_| CommandError::Malformed("start index must be valid integer".into()))?;

        let Some(RESP::BulkString(end_bytes)) = args.next() else {
            return Err(CommandError::Malformed(
                "Invalid LRANGE STOP argument".into(),
            ));
        };
        let end = utils::bytes_into::<i64>(end_bytes)
            .map_err(|_| CommandError::Malformed("end index must be valid integer".into()))?;

        Ok(Command::Lrange(key, start, end))
    }

    fn exists(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut keys = vec![];

        for arg in args {
            match arg {
                RESP::BulkString(key) => keys.push(key),
                _ => return Err(CommandError::Malformed("key must be bulk string".into())),
            }
        }

        Ok(Command::Exists(keys))
    }

    fn del(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let mut keys = vec![];

        for arg in args {
            match arg {
                RESP::BulkString(key) => keys.push(key),
                _ => return Err(CommandError::Malformed("key must be bulk string".into())),
            }
        }

        Ok(Command::Del(keys))
    }

    fn incr(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let Some(RESP::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid GET argumnt".into()));
        };

        Ok(Command::Incr(key))
    }

    fn decr(args: impl IntoIterator<Item = RESP>) -> CommandResult<Command> {
        let Some(RESP::BulkString(key)) = args.into_iter().next() else {
            return Err(CommandError::Malformed("Invalid GET argumnt".into()));
        };

        Ok(Command::Decr(key))
    }
}

fn into_parts(resp: RESP) -> CommandResult<(Bytes, Vec<RESP>)> {
    let RESP::Array(mut cmd_vec) = resp else {
        return Err(CommandError::Malformed("command must be array".into()));
    };
    if cmd_vec.is_empty() {
        return Err(CommandError::Malformed("command array is empty".into()));
    }
    let RESP::BulkString(cmd) = cmd_vec.remove(0) else {
        return Err(CommandError::Malformed(
            "command name must be BulkString".into(),
        ));
    };

    Ok((cmd, cmd_vec))
}

fn next_bulk_string(mut args: impl Iterator<Item = RESP>, subcmd: &str) -> CommandResult<Bytes> {
    let Some(exp) = args.next() else {
        return Err(CommandError::Malformed(format!(
            "Missing {subcmd} arguments"
        )));
    };
    let RESP::BulkString(exp) = exp else {
        return Err(CommandError::Malformed(format!(
            "Invalid {subcmd} arguments"
        )));
    };

    Ok(exp)
}

fn extract_bulk_strings_arr(args: impl Iterator<Item = RESP>) -> CommandResult<Vec<Bytes>> {
    let mut values = vec![];

    for arg in args {
        match arg {
            RESP::BulkString(val) => values.push(val),
            _ => return Err(CommandError::Malformed("value must be bulk string".into())),
        }
    }

    Ok(values)
}

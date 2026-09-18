use crate::{Bytes, RESP};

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
    Set(Bytes, Bytes, Option<Expiry>),
    Get(Bytes),
    Exists(Vec<Bytes>),
    Del(Vec<Bytes>),
    Incr(Bytes),
    Decr(Bytes),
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
                let exp = into_uint(exp_bytes)?;

                Ok(Command::Set(key, value, Some(Expiry::EX(exp))))
            }
            b"PX" => {
                let exp_bytes = next_bulk_string(args, "PX")?;
                let exp = into_uint(exp_bytes)?;

                Ok(Command::Set(key, value, Some(Expiry::PX(exp))))
            }
            b"EXAT" => {
                let exp_bytes = next_bulk_string(args, "EXAT")?;
                let exp = into_uint(exp_bytes)?;

                Ok(Command::Set(key, value, Some(Expiry::ExAt(exp))))
            }
            b"PXAT" => {
                let exp_bytes = next_bulk_string(args, "PXAT")?;
                let exp = into_uint(exp_bytes)?;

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

fn into_uint(val: Bytes) -> CommandResult<u64> {
    String::from_utf8(val)
        .ok()
        .and_then(|exp| exp.parse::<u64>().ok())
        .ok_or(CommandError::Malformed("Invalid argument value".into()))
}

use crate::{Bytes, RESP};

#[derive(thiserror::Error, Debug)]
pub enum CommandError {
    #[error("Malformed command: {0}")]
    Malformed(String),
    #[error("Unknown command: {0}")]
    Unknown(String),
}

pub type CommandResult<T> = Result<T, CommandError>;

// TODO: should it be better to use non-resp types here?
#[derive(Debug)]
pub enum Command {
    Ping(Option<Bytes>),
    Echo(Bytes),
    Set(Bytes, Bytes),
    Get(Bytes),
    Command,
    Client,
}

impl Command {
    pub fn from_resp(resp_packet: RESP) -> CommandResult<Command> {
        let RESP::Array(mut cmd_vec) = resp_packet else {
            return Err(CommandError::Malformed("command must be array".into()));
        };

        if cmd_vec.is_empty() {
            return Err(CommandError::Malformed("invalid array".into()));
        }

        let cmd = cmd_vec.remove(0);
        let args = cmd_vec;

        let RESP::BulkString(cmd) = cmd else {
            return Err(CommandError::Malformed("command must be BulkString".into()));
        };

        match (cmd.as_slice(), args) {
            (b"PING", args) => {
                let arg = args.into_iter().next();

                match arg {
                    Some(RESP::BulkString(arg)) => Ok(Command::Ping(Some(arg))),
                    None => Ok(Command::Ping(None)),
                    Some(_) => Err(CommandError::Malformed("Invalid PING argument".into())),
                }
            }
            (b"ECHO", args) => {
                let Some(RESP::BulkString(arg)) = args.into_iter().next() else {
                    return Err(CommandError::Malformed("Invalid ECHO argument".into()));
                };

                Ok(Command::Echo(arg))
            }
            (b"SET", args) => {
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

                Ok(Command::Set(key, value))
            }
            (b"GET", args) => {
                let mut args = args.into_iter();

                let Some(RESP::BulkString(key)) = args.next() else {
                    return Err(CommandError::Malformed("Invalid GET arguments".into()));
                };

                Ok(Command::Get(key))
            }
            (b"COMMAND", _) => Ok(Command::Command),
            (b"CLIENT", _) => Ok(Command::Client),
            (cmd, _) => Err(CommandError::Unknown(format!("{cmd:?}"))),
        }
    }
}

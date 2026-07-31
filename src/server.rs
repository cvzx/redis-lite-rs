use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWrite, BufReader};

use crate::{Command, Storage, RESP};

pub struct Server {
    storage: Mutex<Storage>,
}

impl Server {
    pub fn init() -> Server {
        Server {
            storage: Mutex::new(Storage::new()),
        }
    }

    pub async fn handle_connection<S>(&self, stream: S) -> anyhow::Result<()>
    where
        S: AsyncReadExt + AsyncWrite + Unpin,
    {
        let (inbound, mut outbound) = tokio::io::split(stream);
        let mut buff_inbound = BufReader::new(inbound);

        while let Ok(req) = RESP::read_packet(&mut buff_inbound).await {
            let cmd = Command::from_resp(req)?;
            let resp = self.execute(cmd)?;

            RESP::send(resp, &mut outbound).await?;
        }

        Ok(())
    }

    fn execute(&self, cmd: Command) -> anyhow::Result<RESP> {
        match cmd {
            Command::Ping(arg) => {
                if let Some(arg) = arg {
                    Ok(RESP::BulkString(arg))
                } else {
                    Ok(RESP::SimpleString("PONG".to_string()))
                }
            }
            Command::Set(key, value) => {
                // TODO: propagete panics
                self.storage.lock().unwrap().set(key, value)?;

                Ok(RESP::SimpleString("OK".into()))
            }
            // TODO: propagete panics
            Command::Get(key) => match self.storage.lock().unwrap().get(&key)? {
                Some(val) => Ok(RESP::BulkString(val)),
                None => Ok(RESP::Null),
            },
            Command::Echo(arg) => Ok(RESP::BulkString(arg)),
            Command::Command => Ok(RESP::Null),
            Command::Client => Ok(RESP::SimpleString("OK".into())),
        }
    }
}

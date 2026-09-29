use anyhow::{Context, Result};
use chrono::{DateTime, TimeDelta, Utc};
use std::sync::Mutex;
use tokio::io::{AsyncReadExt, AsyncWrite, BufReader};

use crate::utils;
use crate::{commands::Expiry, Bytes, Command, Storage, RESP};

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

            let resp = match self.execute(cmd) {
                Ok(resp) => resp,
                Err(e) => RESP::Error(format!("ERR {}", e)),
            };

            RESP::send(resp, &mut outbound).await?;
        }

        Ok(())
    }

    pub fn cleanup_expired(&self) -> anyhow::Result<()> {
        const KEYS_NUM: usize = 5;

        let now = Utc::now();

        let mut storage = self.storage.lock().unwrap();
        let expired_keys: Vec<Bytes> = storage
            .iter_exp()
            .take(KEYS_NUM)
            .filter(|&(_, &exp)| now > exp)
            .map(|(key, _)| key.clone())
            .collect();

        for key in expired_keys {
            storage.delete(&key);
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
            Command::Set(key, value, ex) => {
                // TODO: extract to From
                let ex = match ex {
                    Some(Expiry::EX(t)) => {
                        let ex_at = Utc::now() + TimeDelta::seconds(i64::try_from(t)?);

                        Some(ex_at)
                    }
                    Some(Expiry::PX(t)) => {
                        let ex_at = Utc::now() + TimeDelta::milliseconds(i64::try_from(t)?);

                        Some(ex_at)
                    }
                    Some(Expiry::ExAt(t)) => {
                        let ex_at = DateTime::from_timestamp(i64::try_from(t)?, 0)
                            .context("invalid timestamp")?;

                        Some(ex_at)
                    }
                    Some(Expiry::PxAt(t)) => {
                        let ex_at = DateTime::from_timestamp_millis(i64::try_from(t)?)
                            .context("invalid timestamp")?;

                        Some(ex_at)
                    }
                    None => None,
                };

                // TODO: propagete panics
                self.storage.lock().unwrap().set_with_ex(key, value, ex);

                Ok(RESP::SimpleString("OK".into()))
            }
            // TODO: propagete panics
            Command::Get(key) => match self.storage.lock().unwrap().get(&key)? {
                Some(val) => Ok(RESP::BulkString(val)),
                None => Ok(RESP::Null),
            },
            Command::Lpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.lpush(key, values)?;

                Ok(RESP::Integer(len as i64))
            }
            Command::Rpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.rpush(key, values)?;

                Ok(RESP::Integer(len as i64))
            }
            Command::Lrange(key, start, end) => {
                let storage = self.storage.lock().unwrap();
                let list = storage
                    .lrange(&key, start, end)?
                    .into_iter()
                    .map(RESP::BulkString)
                    .collect();

                Ok(RESP::Array(list))
            }
            Command::Echo(arg) => Ok(RESP::BulkString(arg)),
            Command::Exists(keys) => {
                let storage = self.storage.lock().unwrap();
                let num_exist_keys = keys.iter().filter(|k| storage.exist(k)).count();

                Ok(RESP::Integer(num_exist_keys as i64))
            }
            Command::Del(keys) => {
                let mut storage = self.storage.lock().unwrap();
                let num_deleted_keys = keys.iter().filter(|k| storage.delete(k)).count();

                Ok(RESP::Integer(num_deleted_keys as i64))
            }
            Command::Incr(key) => {
                let value = self.change_value(key, 1)?;

                Ok(RESP::Integer(value))
            }
            Command::Decr(key) => {
                let value = self.change_value(key, -1)?;

                Ok(RESP::Integer(value))
            }
            Command::DbSize => {
                let size = self.storage.lock().unwrap().size();

                Ok(RESP::SimpleString(format!("{size}")))
            }
            Command::Command => Ok(RESP::Null),
            Command::Client => Ok(RESP::SimpleString("OK".into())),
        }
    }

    fn change_value(&self, key: Bytes, delta: i64) -> Result<i64> {
        let mut storage = self.storage.lock().unwrap();

        let mut val_int = match storage.get(&key)? {
            Some(val) => {
                utils::bytes_into::<i64>(val).context("value is not an integer or out of range")?
            }
            None => 0,
        };
        val_int += delta;

        let value_bytes = val_int.to_string().into_bytes();
        storage.set(key, value_bytes.clone());

        Ok(val_int)
    }
}

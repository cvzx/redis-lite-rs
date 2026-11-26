use std::fs::File;
use std::io;
use std::sync::Mutex;

use anyhow::Result;
use bytes::BytesMut;
use chrono::{DateTime, Utc};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{debug, instrument, trace, warn};

use crate::commands::{Cmd, CmdError, CmdResult};
use crate::config::Config;
use crate::resp::{Resp, RespError};
use crate::storage::{self, ExpiryStatus, Storage, StorageError, StorageResult};
use crate::utils::*;

mod commands;

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("storage error: {0}")]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Other(String),
}

pub type ServerResult<T> = Result<T, ServerError>;

pub struct Server {
    config: Config,
    storage: Mutex<Storage>,
}

impl Server {
    pub fn init(config: Config) -> ServerResult<Server> {
        let mut storage = Storage::default();

        let path = config.db_path();
        match File::open(&path) {
            Ok(mut file) => storage::load(&mut file, &mut storage)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }

        Ok(Server { config, storage: Mutex::new(storage) })
    }
    // 1 check if we can read RESP packet from buff
    // if so, execute the command and write to outbound
    // if no, read from inbound to buf

    // TODO: need to distinguish errors like close connection by client/network error/incorrect
    // RESP protocol error

    #[instrument(skip_all, err)]
    pub async fn handle_connection<I, O>(
        &self,
        mut inbound: I,
        mut outbound: O,
    ) -> anyhow::Result<()>
    where
        I: AsyncRead + Unpin,
        O: AsyncWriteExt + Unpin,
    {
        let mut read_buf = BytesMut::with_capacity(8192);
        let mut write_buf = BytesMut::with_capacity(8192);

        loop {
            if read_buf.is_empty() {
                write(&mut write_buf, &mut outbound).await?;

                if inbound.read_buf(&mut read_buf).await? == 0 {
                    break;
                }
            }

            match Resp::decode(&mut read_buf) {
                Ok(resp) => {
                    let cmd_result = match self.run_cmd(resp) {
                        Ok(result) => {
                            trace!(?result, "sending");
                            result
                        }
                        Err(e @ CmdError::Protocol(_)) => {
                            warn!(error = ?e, "protocol error");
                            send_error(&mut write_buf, &mut outbound, &e.to_string()).await?;

                            break;
                        }
                        Err(e) => {
                            debug!(error = ?e, "command failed");
                            Resp::Error(format!("ERR {}", e))
                        }
                    };

                    cmd_result.encode_with(&mut write_buf);
                    buf_write(&mut write_buf, &mut outbound).await?;
                }
                Err(RespError::Incomplete) => {
                    trace!(buf_len = read_buf.len(), "incompleted frame");

                    write(&mut write_buf, &mut outbound).await?;
                    if inbound.read_buf(&mut read_buf).await? == 0 {
                        warn!(buf_len = read_buf.len(), "unexpected EOF in the middle of a frame");

                        break;
                    }
                }
                Err(e) => {
                    warn!(error = ?e, "protocol error");
                    send_error(&mut write_buf, &mut outbound, &e.to_string()).await?;

                    break;
                }
            };
        }

        Ok(())
    }

    fn run_cmd(&self, cmd: Resp) -> CmdResult<Resp> {
        let cmd = Cmd::try_from(cmd)?;
        debug!(?cmd, "command");
        let res = self.execute(cmd)?;

        Ok(res)
    }

    pub(crate) fn cleanup_expired(&self) -> anyhow::Result<()> {
        const KEYS_NUM: usize = 5;

        let now = Utc::now();

        let mut storage = self.storage.lock().unwrap();
        let expired_keys: Vec<Key> = storage
            .iter_exp()
            .take(KEYS_NUM)
            .filter(|&(_, exp)| now > *exp)
            .map(|(key, _)| key.clone())
            .collect();

        for key in expired_keys {
            storage.delete(&key);
        }

        Ok(())
    }

    // TODO: move to commands mod
    fn execute(&self, cmd: Cmd) -> CmdResult<Resp> {
        match cmd {
            Cmd::Ping(arg) => {
                if let Some(arg) = arg {
                    Ok(Resp::BulkString(arg))
                } else {
                    Ok(Resp::SimpleString("PONG".to_string()))
                }
            }
            Cmd::Set(key, value, ex) => {
                let exp_at = ex
                    .map(|t| {
                        t.to_datetime(Utc::now()).ok_or_else(|| {
                            CmdError::Other("invalid expire time in EXPIRE command".into())
                        })
                    })
                    .transpose()?;

                self.storage.lock().unwrap().set(key, value, exp_at);

                Ok(Resp::SimpleString("OK".into()))
            }
            Cmd::Get(key) => match self.storage.lock().unwrap().get(&key)? {
                Some(val) => Ok(Resp::BulkString(val)),
                None => Ok(Resp::Null),
            },
            Cmd::Lpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.lpush(key, values)?;

                Ok(Resp::Integer(len as i64))
            }
            Cmd::Rpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.rpush(key, values)?;

                Ok(Resp::Integer(len as i64))
            }
            Cmd::Lrange(key, start, end) => {
                let storage = self.storage.lock().unwrap();
                let list =
                    storage.lrange(&key, start, end)?.into_iter().map(Resp::BulkString).collect();

                Ok(Resp::Array(list))
            }
            Cmd::Echo(arg) => Ok(Resp::BulkString(arg)),
            Cmd::Exists(keys) => {
                let storage = self.storage.lock().unwrap();
                let num_exist_keys = keys.iter().filter(|k| storage.exist(k)).count();

                Ok(Resp::Integer(num_exist_keys as i64))
            }
            Cmd::Del(keys) => {
                let mut storage = self.storage.lock().unwrap();
                let num_deleted_keys = keys.iter().filter(|&k| storage.delete(k)).count();

                Ok(Resp::Integer(num_deleted_keys as i64))
            }
            Cmd::Incr(key) => {
                let value = self.change_value(key, 1)?;

                Ok(Resp::Integer(value))
            }
            Cmd::Decr(key) => {
                let value = self.change_value(key, -1)?;

                Ok(Resp::Integer(value))
            }
            Cmd::Ttl(key) => {
                let expiry = self.storage.lock().unwrap().expire_at(key);
                let ttl = expiry_to_int(expiry, |exp_at| (exp_at - Utc::now()).num_seconds());

                Ok(Resp::Integer(ttl))
            }
            Cmd::Pttl(key) => {
                let expiry = self.storage.lock().unwrap().expire_at(key);
                let ttl = expiry_to_int(expiry, |exp_at| (exp_at - Utc::now()).num_milliseconds());

                Ok(Resp::Integer(ttl))
            }
            Cmd::Expire(key, ex) => {
                let exp_at = ex.to_datetime(Utc::now()).ok_or_else(|| {
                    CmdError::Other("invalid expire time in EXPIRE command".into())
                })?;

                let mut storage = self.storage.lock().unwrap();
                let code = if storage.expire(key, exp_at) { 1 } else { 0 };

                Ok(Resp::Integer(code))
            }
            Cmd::DbSize => {
                let size = self.storage.lock().unwrap().size();

                Ok(Resp::SimpleString(format!("{size}")))
            }
            Cmd::Save => {
                let db_path = self.config.db_path();
                let mut file = std::io::BufWriter::new(std::fs::File::create(db_path)?);

                storage::dump(&mut file, &self.storage.lock().unwrap())?;

                Ok(Resp::SimpleString("OK".into()))
            }
            Cmd::Reload => {
                let db_path = self.config.db_path();
                let mut file = std::io::BufWriter::new(std::fs::File::create(&db_path)?);

                let mut storage = self.storage.lock().unwrap();
                storage::dump(&mut file, &storage)?;

                let mut file = std::io::BufReader::new(std::fs::File::open(&db_path)?);
                storage::load(&mut file, &mut storage)?;

                Ok(Resp::SimpleString("OK".into()))
            }
            Cmd::Command => Ok(Resp::Null),
            Cmd::Client => Ok(Resp::SimpleString("OK".into())),
        }
    }

    fn change_value(&self, key: Key, delta: i64) -> StorageResult<i64> {
        let mut storage = self.storage.lock().unwrap();

        let mut val_int = match storage.get(&key)? {
            Some(val) => bytes_into::<i64>(val).ok_or(StorageError::WrongInt)?,
            None => 0,
        };
        val_int += delta;

        let value_bytes = val_int.to_string().into_bytes();
        storage.set(key, value_bytes, None);

        Ok(val_int)
    }
}

async fn send_error<O>(buf: &mut BytesMut, outbound: &mut O, err_msg: &str) -> anyhow::Result<()>
where
    O: AsyncWrite + Unpin,
{
    Resp::Error(format!("ERR {}", err_msg)).encode_with(buf);
    write(buf, outbound).await
}

async fn buf_write<O: AsyncWrite + Unpin>(
    buf: &mut BytesMut,
    outbound: &mut O,
) -> anyhow::Result<()> {
    if buf.len() > 8192 {
        write(buf, outbound).await?;
    }

    Ok(())
}

async fn write<O: AsyncWrite + Unpin>(buf: &mut BytesMut, outbound: &mut O) -> anyhow::Result<()> {
    outbound.write_all(buf.as_ref()).await?;
    outbound.flush().await?;
    buf.clear();

    Ok(())
}

fn expiry_to_int(expiry: ExpiryStatus, f: impl FnOnce(DateTime<Utc>) -> i64) -> i64 {
    match expiry {
        ExpiryStatus::Missing => -2,
        ExpiryStatus::Persistent => -1,
        ExpiryStatus::ExpiresAt(exp_at) => f(exp_at),
    }
}

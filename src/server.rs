use std::fs::File;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result};
use bytes::BytesMut;
use chrono::{DateTime, Utc};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tracing::{debug, instrument, trace, warn};

use crate::commands::Command;
use crate::config::Config;
use crate::resp::{Resp, RespError};
use crate::storage::{self, DumpError, ExpiryStatus, LoadError, Storage};
use crate::utils::*;

mod commands;

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("failed to load RDB file: {}", path.display())]
    LoadRdb {
        path: PathBuf,
        #[source]
        source: LoadError,
    },
    #[error("failed to save RDB file")]
    SaveToRdb(#[source] DumpError),
    #[error(transparent)]
    Io(#[from] io::Error),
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
            Ok(mut file) => storage::load(&mut file, &mut storage)
                .map_err(|source| ServerError::LoadRdb { path, source })?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(ServerError::LoadRdb { path, source: e.into() }),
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

                    Resp::Error(format!("ERR {}", e)).encode_with(&mut write_buf);
                    write(&mut write_buf, &mut outbound).await?;

                    break;
                }
            };
        }

        Ok(())
    }

    fn run_cmd(&self, cmd: Resp) -> anyhow::Result<Resp> {
        let cmd = Command::from_resp(cmd)?;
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
    fn execute(&self, cmd: Command) -> anyhow::Result<Resp> {
        match cmd {
            Command::Ping(arg) => {
                if let Some(arg) = arg {
                    Ok(Resp::BulkString(arg))
                } else {
                    Ok(Resp::SimpleString("PONG".to_string()))
                }
            }
            Command::Set(key, value, ex) => {
                let exp_at = ex
                    .map(|t| {
                        t.to_datetime(Utc::now()).context("invalid expire time in SET command")
                    })
                    .transpose()?;

                self.storage.lock().unwrap().set(key, value, exp_at);

                Ok(Resp::SimpleString("OK".into()))
            }
            Command::Get(key) => match self.storage.lock().unwrap().get(&key)? {
                Some(val) => Ok(Resp::BulkString(val)),
                None => Ok(Resp::Null),
            },
            Command::Lpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.lpush(key, values)?;

                Ok(Resp::Integer(len as i64))
            }
            Command::Rpush(key, values) => {
                let mut storage = self.storage.lock().unwrap();
                let len = storage.rpush(key, values)?;

                Ok(Resp::Integer(len as i64))
            }
            Command::Lrange(key, start, end) => {
                let storage = self.storage.lock().unwrap();
                let list =
                    storage.lrange(&key, start, end)?.into_iter().map(Resp::BulkString).collect();

                Ok(Resp::Array(list))
            }
            Command::Echo(arg) => Ok(Resp::BulkString(arg)),
            Command::Exists(keys) => {
                let storage = self.storage.lock().unwrap();
                let num_exist_keys = keys.iter().filter(|k| storage.exist(k)).count();

                Ok(Resp::Integer(num_exist_keys as i64))
            }
            Command::Del(keys) => {
                let mut storage = self.storage.lock().unwrap();
                let num_deleted_keys = keys.iter().filter(|&k| storage.delete(k)).count();

                Ok(Resp::Integer(num_deleted_keys as i64))
            }
            Command::Incr(key) => {
                let value = self.change_value(key, 1)?;

                Ok(Resp::Integer(value))
            }
            Command::Decr(key) => {
                let value = self.change_value(key, -1)?;

                Ok(Resp::Integer(value))
            }
            Command::Ttl(key) => {
                let expiry = self.storage.lock().unwrap().expire_at(key);
                let ttl = expiry_to_int(expiry, |exp_at| (exp_at - Utc::now()).num_seconds());

                Ok(Resp::Integer(ttl))
            }
            Command::Pttl(key) => {
                let expiry = self.storage.lock().unwrap().expire_at(key);
                let ttl = expiry_to_int(expiry, |exp_at| (exp_at - Utc::now()).num_milliseconds());

                Ok(Resp::Integer(ttl))
            }
            Command::Expire(key, ex) => {
                let exp_at =
                    ex.to_datetime(Utc::now()).context("invalid expire time in EXPIRE command")?;

                let mut storage = self.storage.lock().unwrap();
                let code = if storage.expire(key, exp_at) { 1 } else { 0 };

                Ok(Resp::Integer(code))
            }
            Command::DbSize => {
                let size = self.storage.lock().unwrap().size();

                Ok(Resp::SimpleString(format!("{size}")))
            }
            Command::Save => {
                let db_path = self.config.db_path();
                let mut file = std::io::BufWriter::new(std::fs::File::create(db_path)?);

                storage::dump(&mut file, &self.storage.lock().unwrap())?;

                Ok(Resp::SimpleString("OK".into()))
            }
            Command::Reload => {
                let db_path = self.config.db_path();
                let mut file = std::io::BufWriter::new(std::fs::File::create(&db_path)?);

                let mut storage = self.storage.lock().unwrap();
                storage::dump(&mut file, &storage)?;

                let mut file = std::io::BufReader::new(std::fs::File::open(&db_path)?);
                storage::load(&mut file, &mut storage)?;

                Ok(Resp::SimpleString("OK".into()))
            }
            Command::Command => Ok(Resp::Null),
            Command::Client => Ok(Resp::SimpleString("OK".into())),
        }
    }

    fn change_value(&self, key: Key, delta: i64) -> Result<i64> {
        let mut storage = self.storage.lock().unwrap();

        let mut val_int = match storage.get(&key)? {
            Some(val) => {
                bytes_into::<i64>(val).context("value is not an integer or out of range")?
            }
            None => 0,
        };
        val_int += delta;

        let value_bytes = val_int.to_string().into_bytes();
        storage.set(key, value_bytes, None);

        Ok(val_int)
    }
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

use std::fs::File;
use std::io;
use std::sync::Mutex;

use anyhow::Result;
use bytes::BytesMut;
use chrono::Utc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{debug, instrument, trace, warn};

use crate::commands::{Cmd, CmdCtx, CmdError, CmdResult};
use crate::config::Config;
use crate::resp::{Resp, RespError};
use crate::storage::{self, Storage, StorageError};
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

        match File::open(config.db_path()) {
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

        cmd.run(&CmdCtx { store: &self.storage, config: &self.config })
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

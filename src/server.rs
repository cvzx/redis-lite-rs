use std::fs::File;
use std::io;
use std::sync::Mutex;

use anyhow::Result;
use chrono::Utc;
use futures::StreamExt;
use futures::sink::SinkExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::codec::{FramedRead, FramedWrite};
use tracing::{debug, instrument, trace, warn};

use crate::commands::{Cmd, CmdCtx, CmdError, CmdResult};
use crate::config::Config;
use crate::resp::{Resp, RespCodec, RespError};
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

    #[instrument(skip_all, err)]
    pub async fn handle_connection<I, O>(&self, inbound: I, outbound: O) -> anyhow::Result<()>
    where
        I: AsyncRead + Unpin,
        O: AsyncWrite + Unpin,
    {
        let codec = RespCodec::new();
        let mut reader = FramedRead::new(inbound, codec.clone());
        let mut writer = FramedWrite::new(outbound, codec);

        loop {
            if reader.read_buffer().is_empty() {
                writer.flush().await?;
            }

            match reader.next().await {
                Some(Ok(resp)) => {
                    let cmd_result = match self.run_cmd(resp) {
                        Ok(result) => {
                            trace!(?result, "sending");
                            result
                        }
                        Err(e @ CmdError::Protocol(_)) => {
                            warn!(error = ?e, "protocol error");
                            writer.send(Resp::Error(format!("ERR {e}"))).await?;

                            break;
                        }
                        Err(e) => {
                            debug!(error = ?e, "command failed");
                            Resp::Error(format!("ERR {}", e))
                        }
                    };

                    writer.feed(cmd_result).await?;
                }
                Some(Err(RespError::Io(e))) => {
                    warn!(error = ?e, "IO error");
                    writer.flush().await?;
                    break;
                }
                Some(Err(e)) => {
                    warn!(error = ?e, "failed to decode request");
                    writer.send(Resp::Error(format!("ERR {e}"))).await?;

                    break;
                }
                None => {
                    trace!("Client closed connection");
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

mod commands;
mod resp;
mod server;
mod storage;
mod utils;

use std::{sync::Arc, time::Duration};

pub use commands::{Command, CommandError, CommandResult};
pub use resp::RESP;
pub use server::Server;
pub use storage::{Storage, StorageError, StorageResult};
pub use utils::Bytes;

use tokio::net::{TcpListener, TcpStream};

pub async fn serve(listener: TcpListener, server: Server) -> anyhow::Result<()> {
    let server = Arc::new(server);

    loop {
        match accept_conn(&listener).await {
            Ok(stream) => {
                let server = Arc::clone(&server);

                tokio::spawn(async move {
                    if let Err(err) = server.handle_connection(stream).await {
                        eprintln!("{:#}", err);
                    }
                });
            }
            Err(err) => {
                eprintln!("accept connection error: {err:#}");
            }
        }
    }
}

async fn accept_conn(listener: &TcpListener) -> anyhow::Result<TcpStream> {
    let mut backoff = 1;

    loop {
        match listener.accept().await {
            Ok((stream, _)) => return Ok(stream),
            Err(err) => {
                if backoff > 32 {
                    return Err(err.into());
                }
            }
        }

        tokio::time::sleep(Duration::from_secs(backoff)).await;
        backoff *= 2;
    }
}

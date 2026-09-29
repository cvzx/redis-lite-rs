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
pub use utils::{Bytes, Key};

use tokio::{
    net::{TcpListener, TcpStream},
    time::interval,
};

const EX_CLEANUP_INTERVAL: u64 = 1;

pub async fn serve(listener: TcpListener, server: Server) -> anyhow::Result<()> {
    let server_arc = Arc::new(server);

    let server = Arc::clone(&server_arc);
    tokio::spawn(async move {
        let mut interval = interval(Duration::from_secs(EX_CLEANUP_INTERVAL));

        loop {
            interval.tick().await;

            if let Err(err) = server.cleanup_expired() {
                eprintln!("cleanup expired keys failed: {err:#}");
            }
        }
    });

    loop {
        match accept_conn(&listener).await {
            Ok(stream) => {
                let server = Arc::clone(&server_arc);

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

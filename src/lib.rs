mod commands;
mod config;
mod resp;
mod server;
mod storage;
mod types;
mod utils;

use std::sync::Arc;
use std::time::Duration;

pub use config::Config;
pub use server::Server;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::interval;
use tracing::error;

const EX_CLEANUP_INTERVAL: u64 = 1;

pub async fn serve(listener: TcpListener, server: Server) -> anyhow::Result<()> {
    let server = Arc::new(server);

    tokio::spawn({
        let server = Arc::clone(&server);

        async move {
            let mut interval = interval(Duration::from_secs(EX_CLEANUP_INTERVAL));

            loop {
                interval.tick().await;

                if let Err(err) = server.cleanup_expired() {
                    error!("cleanup expired keys failed: {err:#}");
                }
            }
        }
    });

    loop {
        match accept_conn(&listener).await {
            Ok(stream) => {
                tokio::spawn({
                    let server = Arc::clone(&server);
                    let (inbound, outbound) = stream.into_split();

                    async move {
                        if let Err(err) = server.handle_connection(inbound, outbound).await {
                            error!("error while handling connection: {err:#}");
                        }
                    }
                });
            }
            Err(err) => {
                error!("accept connection error: {err:#}");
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

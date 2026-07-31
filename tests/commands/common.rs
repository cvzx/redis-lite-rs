use anyhow::Result;
use std::{net::SocketAddr, sync::Arc};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use rust_server_rs::{serve, Server};

pub async fn run_test_server() -> Result<(SocketAddr, JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server = Server::init();
    let addr = listener.local_addr()?;

    let server_handle = tokio::spawn(async move { serve(listener, server).await });

    Ok((addr, server_handle))
}

use anyhow::Result;
use redis::aio::MultiplexedConnection;
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use rust_server_rs::{serve, Server};

pub async fn get_test_conn() -> Result<(MultiplexedConnection, JoinHandle<Result<()>>)> {
    let (addr, handle) = run_test_server().await?;
    let client = redis::Client::open(format!("redis://{}", addr))?;
    let conn = client.get_multiplexed_async_connection().await?;

    Ok((conn, handle))
}

async fn run_test_server() -> Result<(SocketAddr, JoinHandle<Result<()>>)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let server = Server::init();
    let addr = listener.local_addr()?;

    let server_handle = tokio::spawn(async move { serve(listener, server).await });

    Ok((addr, server_handle))
}

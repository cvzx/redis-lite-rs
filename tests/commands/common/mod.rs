use std::net::SocketAddr;

use anyhow::{Context, Result};
use redis::aio::MultiplexedConnection;
use rust_server_rs::{Config, Server, serve};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

pub const DB_FILENAME: &str = "dump.rb";

#[derive(Debug)]
pub struct TestServer {
    addr: SocketAddr,
    handle: JoinHandle<Result<()>>,
}

impl TestServer {
    pub async fn start() -> Result<TestServer> {
        init_tracing();

        let dir = tempfile::tempdir().context("cannot create tempdir for rdb")?;
        let server = Server::init(Config {
            dir: dir.path().to_path_buf(),
            db_filename: DB_FILENAME.into(),
        })?;

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;

        let handle = tokio::spawn(async move {
            // Move the temp directory into the task so it's deleted only when the server stops
            let _dir = dir;
            serve(listener, server).await
        });

        Ok(TestServer { addr, handle })
    }

    pub async fn connect(&self) -> Result<MultiplexedConnection> {
        let client = redis::Client::open(format!("redis://{}", self.addr))?;

        Ok(client.get_multiplexed_async_connection().await?)
    }

    pub async fn shutdown(&mut self) -> Result<()> {
        self.handle.abort();

        match (&mut self.handle).await {
            Err(e) if e.is_cancelled() => Ok(()),
            Err(e) => Err(e.into()),
            Ok(res) => res,
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_test_writer()
        .try_init();
}

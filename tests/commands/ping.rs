use redis::AsyncTypedCommands;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::common::run_test_server;

#[tokio::test]
async fn ping_without_args() -> anyhow::Result<()> {
    let (addr, handle) = run_test_server().await?;
    let client = redis::Client::open(format!("redis://{addr}"))?;
    let mut conn = client.get_multiplexed_async_connection().await?;

    let res: String = conn.ping().await?;

    assert_eq!(&res, "PONG");

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn ping_with_args() -> anyhow::Result<()> {
    let (addr, handle) = run_test_server().await?;
    let client = redis::Client::open(format!("redis://{addr}"))?;
    let mut conn = client.get_multiplexed_async_connection().await?;

    let res: String = conn.ping_message("ping test").await?;

    assert_eq!(&res, "ping test");

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

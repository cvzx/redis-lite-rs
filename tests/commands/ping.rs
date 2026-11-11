use redis::AsyncTypedCommands;

use crate::common::TestServer;

#[tokio::test]
async fn ping_without_args() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: String = conn.ping().await?;

    assert_eq!(&res, "PONG");

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn ping_with_args() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: String = conn.ping_message("ping test").await?;

    assert_eq!(&res, "ping test");

    server.shutdown().await?;

    Ok(())
}

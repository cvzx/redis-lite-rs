use redis::ServerErrorKind::ResponseError;
use redis::{AsyncTypedCommands, ErrorKind, RedisResult};

use crate::common::TestServer;

#[tokio::test]
async fn incr() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    conn.set("key1", "1").await?;
    let res: i64 = redis::cmd("INCR").arg("key1").query_async(&mut conn).await?;
    assert_eq!(res, 2);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn incr_non_existing_key() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("INCR").arg("key1").query_async(&mut conn).await?;
    assert_eq!(res, 1);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn incr_incorrect_number() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    conn.set("key1", "value").await?;
    let res: RedisResult<i64> = redis::cmd("INCR").arg("key1").query_async(&mut conn).await;
    let err = res.unwrap_err();

    assert_eq!(err.kind(), ErrorKind::Server(ResponseError));
    assert!(err.to_string().contains("value is not an integer or out of range"));

    server.shutdown().await?;

    Ok(())
}

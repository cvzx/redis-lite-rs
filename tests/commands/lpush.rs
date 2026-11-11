use redis::ServerErrorKind::ResponseError;
use redis::{AsyncTypedCommands, ErrorKind, RedisResult};

use crate::common::TestServer;

#[tokio::test]
async fn lpush_non_existing_key() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("LPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async(&mut conn)
        .await?;

    assert_eq!(res, 3);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn lpush_existing_key() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let _: i64 = redis::cmd("LPUSH").arg("mylist").arg("one").query_async(&mut conn).await?;

    let res: i64 = redis::cmd("LPUSH").arg("mylist").arg("two").query_async(&mut conn).await?;

    assert_eq!(res, 2);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn lpush_existing_string_key() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    conn.set("key1", "val1").await?;

    let res: RedisResult<i64> =
        redis::cmd("LPUSH").arg("key1").arg("two").query_async(&mut conn).await;
    let err = res.unwrap_err();

    assert_eq!(err.kind(), ErrorKind::Server(ResponseError));
    assert!(err.to_string().contains("Operation against a key holding the wrong kind of value"));

    server.shutdown().await?;

    Ok(())
}

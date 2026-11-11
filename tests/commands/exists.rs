use redis::AsyncTypedCommands;

use crate::common::TestServer;

#[tokio::test]
async fn exists() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 =
        redis::cmd("EXISTS").arg("key1").arg("key2").arg("key3").query_async(&mut conn).await?;
    assert_eq!(res, 0);

    conn.set("key1", "value").await?;
    let res: i64 =
        redis::cmd("EXISTS").arg("key1").arg("key2").arg("key3").query_async(&mut conn).await?;
    assert_eq!(res, 1);

    conn.set("key2", "value").await?;
    let res: i64 =
        redis::cmd("EXISTS").arg("key1").arg("key2").arg("key3").query_async(&mut conn).await?;
    assert_eq!(res, 2);

    server.shutdown().await?;

    Ok(())
}

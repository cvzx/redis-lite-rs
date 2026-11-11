use redis::AsyncTypedCommands;

use crate::common::TestServer;

#[tokio::test]
async fn del() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    conn.set("key1", "value").await?;
    conn.set("key2", "value").await?;
    let res: i64 =
        redis::cmd("DEL").arg("key1").arg("key2").arg("key3").query_async(&mut conn).await?;
    assert_eq!(res, 2);

    let key_count: usize = redis::cmd("DBSIZE").query_async(&mut conn).await?;
    assert_eq!(key_count, 0);

    server.shutdown().await?;

    Ok(())
}

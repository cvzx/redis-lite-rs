use crate::common::get_test_conn;

use redis::AsyncTypedCommands;

#[tokio::test]
async fn del() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    conn.set("key1", "value").await?;
    conn.set("key2", "value").await?;
    let res: i64 = redis::cmd("DEL")
        .arg("key1")
        .arg("key2")
        .arg("key3")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 2);

    let key_count: usize = redis::cmd("DBSIZE").query_async(&mut conn).await?;
    assert_eq!(key_count, 0);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

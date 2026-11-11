use redis::AsyncTypedCommands;

use crate::common::TestServer;

#[tokio::test]
async fn save_load() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::EX(100));
    conn.set_options("my_key", "my_value", set_options).await?;

    redis::cmd("RPUSH")
        .arg("my_list")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async::<i64>(&mut conn)
        .await?;
    conn.expire("my_list", 200).await?;

    redis::cmd("RELOAD").query_async::<()>(&mut conn).await?;
    assert_eq!(conn.get("my_key").await?, Some("my_value".into()));

    let ttl = redis::cmd("TTL").arg("my_key").query_async::<i64>(&mut conn).await?;
    assert!((99..=100).contains(&ttl), "unexpected ttl: {ttl}");

    let list = redis::cmd("LRANGE")
        .arg("my_list")
        .arg(0)
        .arg(-1)
        .query_async::<Vec<String>>(&mut conn)
        .await?;
    assert_eq!(list, vec!["one", "two", "three"]);

    let ttl: i64 = redis::cmd("TTL").arg("my_list").query_async::<i64>(&mut conn).await?;
    assert!((199..=200).contains(&ttl), "unexpected ttl: {ttl}");

    server.shutdown().await?;

    Ok(())
}

use crate::common::run_test_server;

use redis::AsyncTypedCommands;

#[tokio::test]
async fn get_set() -> anyhow::Result<()> {
    let (addr, handle) = run_test_server().await?;
    let client = redis::Client::open(format!("redis://{}", addr))?;

    let mut conn = client.get_multiplexed_async_connection().await?;
    conn.set("my_key", 42).await?;

    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

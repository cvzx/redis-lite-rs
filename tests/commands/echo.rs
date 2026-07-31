use crate::common::run_test_server;

#[tokio::test]
async fn echo() -> anyhow::Result<()> {
    let (addr, handle) = run_test_server().await?;

    let client = redis::Client::open(format!("redis://{}", addr))?;
    let mut conn = client.get_multiplexed_async_connection().await?;

    let res: String = redis::cmd("ECHO")
        .arg("echo test")
        .query_async(&mut conn)
        .await?;

    assert_eq!(&res, "echo test");

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

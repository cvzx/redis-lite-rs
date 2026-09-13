use crate::common::get_test_conn;

#[tokio::test]
async fn echo() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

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

use redis::AsyncTypedCommands;

use crate::common::get_test_conn;

#[tokio::test]
async fn ping_without_args() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: String = conn.ping().await?;

    assert_eq!(&res, "PONG");

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn ping_with_args() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: String = conn.ping_message("ping test").await?;

    assert_eq!(&res, "ping test");

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

use crate::common::get_test_conn;

use redis::{AsyncTypedCommands, ErrorKind, RedisResult, ServerErrorKind::ResponseError};

#[tokio::test]
async fn decr() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    conn.set("key1", "10").await?;
    let res: i64 = redis::cmd("DECR")
        .arg("key1")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 9);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn decr_non_existing_key() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("DECR")
        .arg("key1")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, -1);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn decr_incorrect_number() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    conn.set("key1", "value").await?;
    let res: RedisResult<i64> = redis::cmd("DECR").arg("key1").query_async(&mut conn).await;
    let err = res.unwrap_err();

    assert_eq!(err.kind(), ErrorKind::Server(ResponseError));
    assert!(
        err.to_string()
            .contains("value is not an integer or out of range")
    );

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn decr_out_of_range_number() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    conn.set("key1", "234293482390480948029348230948").await?;
    let res: RedisResult<i64> = redis::cmd("DECR").arg("key1").query_async(&mut conn).await;
    let err = res.unwrap_err();

    assert_eq!(err.kind(), ErrorKind::Server(ResponseError));
    assert!(
        err.to_string()
            .contains("value is not an integer or out of range")
    );

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

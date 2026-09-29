use crate::common::get_test_conn;

use redis::{AsyncTypedCommands, ErrorKind, RedisResult, ServerErrorKind::ResponseError};

#[tokio::test]
async fn rpush_non_existing_key() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("tree")
        .query_async(&mut conn)
        .await?;

    assert_eq!(res, 3);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn rpush_existing_key() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let _: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .query_async(&mut conn)
        .await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("two")
        .query_async(&mut conn)
        .await?;

    assert_eq!(res, 2);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn rpush_existing_string_key() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    conn.set("key1", "val1").await?;

    let res: RedisResult<i64> = redis::cmd("RPUSH")
        .arg("key1")
        .arg("val2")
        .query_async(&mut conn)
        .await;
    let err = res.unwrap_err();

    assert_eq!(err.kind(), ErrorKind::Server(ResponseError));
    assert!(err
        .to_string()
        .contains("Operation against a key holding the wrong kind of value"));

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

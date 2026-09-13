use crate::common::get_test_conn;

use anyhow::Result;
use chrono::Utc;
use redis::AsyncTypedCommands;
use std::time::Duration;

#[tokio::test]
async fn get_set() -> Result<()> {
    let (mut conn, handle) = get_test_conn().await?;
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

#[tokio::test]
async fn set_with_ex() -> Result<()> {
    let ex: u64 = 1;

    let (mut conn, handle) = get_test_conn().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::EX(ex));
    conn.set_options("my_key", 42, set_options).await?;

    // before EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    tokio::time::sleep(Duration::from_secs(ex)).await;

    // after EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, None);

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

#[tokio::test]
async fn set_with_ex_background_cleanup() -> Result<()> {
    let ex: u64 = 1;

    let (mut conn, handle) = get_test_conn().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::EX(ex));
    conn.set_options("my_key", 42, set_options).await?;

    // before EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    tokio::time::sleep(Duration::from_secs(ex)).await;

    // after EX expired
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

#[tokio::test]
async fn set_with_px() -> Result<()> {
    let ex: u64 = 100;

    let (mut conn, handle) = get_test_conn().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::PX(ex));
    conn.set_options("my_key", 42, set_options).await?;

    // before EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    tokio::time::sleep(Duration::from_millis(ex)).await;
    // after EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, None);

    //let key_count: usize = redis::cmd("DBSIZE").query_async(&mut conn).await?;
    //assert_eq!(key_count, 0);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn set_with_exat() -> Result<()> {
    let ex = Utc::now().timestamp() as u64 + 1;

    let (mut conn, handle) = get_test_conn().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::EXAT(ex));
    conn.set_options("my_key", 42, set_options).await?;

    // before EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    tokio::time::sleep(Duration::from_secs(1)).await;

    // after EX expired
    let key_count: usize = redis::cmd("DBSIZE").query_async(&mut conn).await?;
    assert_eq!(key_count, 0);

    let res = conn.get("my_key").await?;
    assert_eq!(res, None);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn set_with_pxat() -> Result<()> {
    let ex = Utc::now().timestamp_millis() as u64 + 100;

    let (mut conn, handle) = get_test_conn().await?;

    let set_options = redis::SetOptions::default().with_expiration(redis::SetExpiry::PXAT(ex));
    conn.set_options("my_key", 42, set_options).await?;

    // before EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, Some("42".into()));

    tokio::time::sleep(Duration::from_millis(100)).await;

    // after EX expired
    let res = conn.get("my_key").await?;
    assert_eq!(res, None);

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

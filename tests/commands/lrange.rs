use crate::common::get_test_conn;

#[tokio::test]
async fn lrange_first() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("LPUSH")
        .arg("mylist")
        .arg("three")
        .arg("two")
        .arg("one")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> = redis::cmd("LRANGE")
        .arg("mylist")
        .arg(0)
        .arg(0)
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, vec!["one"]);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn lrange_negative() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> = redis::cmd("LRANGE")
        .arg("mylist")
        .arg(-3)
        .arg(2)
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, vec!["one", "two", "three"]);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn lrange_extended_boundries() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("LPUSH")
        .arg("mylist")
        .arg("three")
        .arg("two")
        .arg("one")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> = redis::cmd("LRANGE")
        .arg("mylist")
        .arg(-100)
        .arg(100)
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, vec!["one", "two", "three"]);

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

#[tokio::test]
async fn lrange_out_of_boundries() -> anyhow::Result<()> {
    let (mut conn, handle) = get_test_conn().await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> = redis::cmd("LRANGE")
        .arg("mylist")
        .arg(5)
        .arg(10)
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, Vec::<String>::new());

    handle.abort();
    match handle.await {
        Err(e) if e.is_cancelled() => {}
        Err(e) => return Err(e.into()),
        Ok(res) => res?,
    }

    Ok(())
}

use crate::common::TestServer;

#[tokio::test]
async fn lrange_first() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("LPUSH")
        .arg("mylist")
        .arg("three")
        .arg("two")
        .arg("one")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> =
        redis::cmd("LRANGE").arg("mylist").arg(0).arg(0).query_async(&mut conn).await?;
    assert_eq!(res, vec!["one"]);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn lrange_negative() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> =
        redis::cmd("LRANGE").arg("mylist").arg(-3).arg(2).query_async(&mut conn).await?;
    assert_eq!(res, vec!["one", "two", "three"]);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn lrange_extended_boundaries() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("LPUSH")
        .arg("mylist")
        .arg("three")
        .arg("two")
        .arg("one")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> =
        redis::cmd("LRANGE").arg("mylist").arg(-100).arg(100).query_async(&mut conn).await?;
    assert_eq!(res, vec!["one", "two", "three"]);

    server.shutdown().await?;

    Ok(())
}

#[tokio::test]
async fn lrange_out_of_boundaries() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: i64 = redis::cmd("RPUSH")
        .arg("mylist")
        .arg("one")
        .arg("two")
        .arg("three")
        .query_async(&mut conn)
        .await?;
    assert_eq!(res, 3);

    let res: Vec<String> =
        redis::cmd("LRANGE").arg("mylist").arg(5).arg(10).query_async(&mut conn).await?;
    assert_eq!(res, Vec::<String>::new());

    server.shutdown().await?;

    Ok(())
}

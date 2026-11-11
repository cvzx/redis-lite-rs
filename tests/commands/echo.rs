use crate::common::TestServer;

#[tokio::test]
async fn echo() -> anyhow::Result<()> {
    let mut server = TestServer::start().await?;
    let mut conn = server.connect().await?;

    let res: String = redis::cmd("ECHO").arg("echo test").query_async(&mut conn).await?;

    assert_eq!(&res, "echo test");

    server.shutdown().await?;

    Ok(())
}

use bytes::{Bytes, TryGetError};
use tokio::io::{AsyncWrite, AsyncWriteExt, BufWriter};

mod decode;
mod encode;

#[derive(thiserror::Error, Debug)]
pub enum RespError {
    #[error("Protocol error: {0}")]
    Protocol(String),
    #[error("packet incomplete")]
    Incomplete,
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("incorrect ingeter")]
    Utf8(#[from] std::str::Utf8Error),
}

impl From<TryGetError> for RespError {
    fn from(_err: TryGetError) -> Self {
        RespError::Incomplete
    }
}

type RespResult<T> = Result<T, RespError>;

#[derive(Debug, Clone, PartialEq)]
pub enum Resp {
    SimpleString(String),
    Error(String),
    Integer(i64),
    BulkString(Bytes),
    Array(Vec<Resp>),
    Null,
}

// TODO: from helpers to io::Buf extension as in sqlx
// TODO: rewrite via Bytes/Framed for RESP protocol as in sqlx
impl Resp {
    pub async fn send<S>(resp: Resp, writer: &mut S) -> Result<(), RespError>
    where
        S: AsyncWrite + Unpin,
    {
        let mut writer = BufWriter::new(writer);
        write_to(resp, &mut writer).await?;

        writer.flush().await?;
        Ok(())
    }
}

async fn write_to<S>(resp: Resp, writer: &mut S) -> Result<(), RespError>
where
    S: AsyncWrite + Unpin,
{
    match resp {
        Resp::SimpleString(str) => {
            writer.write_u8(b'+').await?;
            writer.write_all(str.as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        Resp::Error(str) => {
            writer.write_u8(b'-').await?;
            writer.write_all(str.as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        Resp::Integer(int) => {
            writer.write_u8(b':').await?;
            writer.write_all(int.to_string().as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        Resp::BulkString(bin_string) => {
            writer.write_u8(b'$').await?;
            writer.write_all(bin_string.len().to_string().as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
            writer.write_all(&bin_string).await?;
            writer.write_all(b"\r\n").await?;
        }
        Resp::Array(commands) => {
            writer.write_u8(b'*').await?;
            writer.write_all(commands.len().to_string().as_bytes()).await?;
            writer.write_all(b"\r\n").await?;

            for cmd in commands {
                Box::pin(write_to(cmd, writer)).await?;
            }
        }
        Resp::Null => {
            writer.write_u8(b'_').await?;
            writer.write_all(b"\r\n").await?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;

    mod send {
        use super::*;

        #[tokio::test]
        async fn test_simple_string() -> anyhow::Result<()> {
            let resp = Resp::SimpleString("OK".to_string());
            let mut writer: Vec<u8> = vec![];

            Resp::send(resp, &mut writer).await?;

            assert_eq!(writer, b"+OK\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_error() -> anyhow::Result<()> {
            let resp = Resp::Error("Error".to_string());
            let mut writer: Vec<u8> = vec![];

            Resp::send(resp, &mut writer).await?;

            assert_eq!(writer, b"-Error\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_integer() -> anyhow::Result<()> {
            let resp = Resp::Integer(123);
            let mut writer: Vec<u8> = vec![];

            Resp::send(resp, &mut writer).await?;

            assert_eq!(writer, b":123\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_bulk_string() -> anyhow::Result<()> {
            let resp = Resp::BulkString(Bytes::from_static("test string".as_bytes()));
            let mut writer: Vec<u8> = vec![];

            Resp::send(resp, &mut writer).await?;

            assert_eq!(writer, b"$11\r\ntest string\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_array() -> anyhow::Result<()> {
            let bulk_string = Resp::BulkString(Bytes::from_static("bulk string".as_bytes()));
            let simple_string = Resp::SimpleString("OK".to_string());
            let int = Resp::Integer(123);
            let error = Resp::Error("Error".to_string());
            let null = Resp::Null;

            let resp = Resp::Array(vec![bulk_string, simple_string, int, error, null]);
            let mut writer: Vec<u8> = vec![];

            Resp::send(resp, &mut writer).await?;

            assert_eq!(writer, b"*5\r\n$11\r\nbulk string\r\n+OK\r\n:123\r\n-Error\r\n_\r\n");

            Ok(())
        }
    }
}

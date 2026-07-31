use std::num::ParseIntError;
use std::string::FromUtf8Error;

use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufWriter,
};

#[derive(thiserror::Error, Debug)]
pub enum RespError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("String is incorrect UTF8: {0}")]
    Utf8(#[from] FromUtf8Error),
    #[error("String is incorrect integer: {0}")]
    ParseInt(#[from] ParseIntError),
    #[error("Malformed input: {0}")]
    Malformed(String),
    #[error("Unexpected type byte: {0}")]
    UnexpectedType(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub enum RESP {
    SimpleString(String),
    Error(String),
    Integer(i64),
    BulkString(Vec<u8>),
    Array(Vec<RESP>),
    Null,
}

// TODO: rewrte via Bytes/Framed for RESP protocol as in sqlx
impl RESP {
    pub async fn read_packet<S>(reader: &mut S) -> Result<Self, RespError>
    where
        S: AsyncBufRead + Unpin,
    {
        match reader.read_u8().await.map_err(to_malformed)? {
            // SimpleString
            b'+' => {
                let bytes = read_until_terminator(reader).await?;
                let string = String::from_utf8(bytes)?;

                Ok(RESP::SimpleString(string))
            }
            // Error
            b'-' => {
                let bytes = read_until_terminator(reader).await?;
                let error = String::from_utf8(bytes)?;

                Ok(RESP::Error(error))
            }
            // Integer
            b':' => {
                let bytes = read_until_terminator(reader).await?;
                let int = String::from_utf8(bytes)?.parse::<i64>()?;

                Ok(RESP::Integer(int))
            }
            // BulkString
            b'$' => {
                let length_bytes = read_until_terminator(reader).await?;
                let length = String::from_utf8(length_bytes)?
                    .parse::<i64>()
                    .map_err(|_| RespError::Malformed("BulkString length incorrect".into()))?;

                if length == -1 {
                    return Ok(RESP::Null);
                }

                let length = usize::try_from(length)
                    .map_err(|_| RespError::Malformed("BulkString length incorrect".into()))?;

                let mut buf = vec![0; length];
                reader.read_exact(&mut buf).await.map_err(to_malformed)?;

                // consume \r\n terminator
                let mut term = [0u8; 2];
                reader.read_exact(&mut term).await.map_err(to_malformed)?;
                if term != *b"\r\n" {
                    return Err(RespError::Malformed("Expected \\r\\n terminator".into()));
                }

                Ok(RESP::BulkString(buf))
            }
            // Array
            b'*' => {
                let length_bytes = read_until_terminator(reader).await?;
                let length = String::from_utf8(length_bytes)?
                    .parse::<i64>()
                    .map_err(|_| RespError::Malformed("BulkString length incorrect".into()))?;

                if length == -1 {
                    return Ok(RESP::Null);
                }

                let mut elements = Vec::with_capacity(length as usize);
                for _ in 0..length {
                    let resp = Box::pin(RESP::read_packet(reader)).await?;
                    elements.push(resp);
                }

                Ok(RESP::Array(elements))
            }
            // Null type
            b'_' => {
                if read_until_terminator(reader).await?.is_empty() {
                    Ok(RESP::Null)
                } else {
                    Err(RespError::Malformed(
                        "Unexpected body for Null value".into(),
                    ))
                }
            }
            other => Err(RespError::UnexpectedType(other)),
        }
    }

    pub async fn send<S>(resp: RESP, writer: &mut S) -> Result<(), RespError>
    where
        S: AsyncWrite + Unpin,
    {
        let mut writer = BufWriter::new(writer);
        write_to(resp, &mut writer).await?;

        writer.flush().await?;
        Ok(())
    }
}

async fn write_to<S>(resp: RESP, writer: &mut S) -> Result<(), RespError>
where
    S: AsyncWrite + Unpin,
{
    match resp {
        RESP::SimpleString(str) => {
            writer.write_u8(b'+').await?;
            writer.write_all(str.as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        RESP::Error(str) => {
            writer.write_u8(b'-').await?;
            writer.write_all(str.as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        RESP::Integer(int) => {
            writer.write_u8(b':').await?;
            writer.write_all(int.to_string().as_bytes()).await?;
            writer.write_all(b"\r\n").await?;
        }
        RESP::BulkString(bin_string) => {
            writer.write_u8(b'$').await?;
            writer
                .write_all(bin_string.len().to_string().as_bytes())
                .await?;
            writer.write_all(b"\r\n").await?;
            writer.write_all(&bin_string).await?;
            writer.write_all(b"\r\n").await?;
        }
        RESP::Array(commands) => {
            writer.write_u8(b'*').await?;
            writer
                .write_all(commands.len().to_string().as_bytes())
                .await?;
            writer.write_all(b"\r\n").await?;

            for cmd in commands {
                Box::pin(write_to(cmd, writer)).await?;
            }
        }
        RESP::Null => {
            writer.write_u8(b'_').await?;
            writer.write_all(b"\r\n").await?;
        }
    }

    Ok(())
}

async fn read_until_terminator<S>(reader: &mut S) -> Result<Vec<u8>, RespError>
where
    S: AsyncBufRead + Unpin,
{
    let mut buf = vec![];
    reader
        .read_until(b'\r', &mut buf)
        .await
        .map_err(to_malformed)?;

    if reader.read_u8().await.map_err(to_malformed)? != b'\n' {
        return Err(RespError::Malformed(
            "Malformed input: expected \\r\\n terminator".into(),
        ));
    }

    // remove \r after .read_until
    buf.pop();
    Ok(buf)
}

fn to_malformed(err: std::io::Error) -> RespError {
    if err.kind() == std::io::ErrorKind::UnexpectedEof {
        RespError::Malformed("Unexpected EOF".into())
    } else {
        RespError::Io(err)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    mod receive {
        use super::*;
        use std::io::Cursor;
        use tokio::io::BufReader;

        #[tokio::test]
        async fn test_null_bulk_string() -> anyhow::Result<()> {
            let mut reader = BufReader::new(Cursor::new(b"$-1\r\n"));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::Null);

            Ok(())
        }

        #[tokio::test]
        async fn test_ping_packet() -> anyhow::Result<()> {
            let packet = b"*1\r\n$4\r\nping\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::Array(vec![RESP::BulkString(b"ping".to_vec())]));

            Ok(())
        }

        #[tokio::test]
        async fn test_echo_packet() -> anyhow::Result<()> {
            let packet = b"*2\r\n$4\r\necho\r\n$11\r\nhello world\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(
                resp,
                RESP::Array(vec![
                    RESP::BulkString(b"echo".to_vec()),
                    RESP::BulkString(b"hello world".to_vec()),
                ])
            );

            Ok(())
        }

        #[tokio::test]
        async fn test_get_key_packet() -> anyhow::Result<()> {
            let packet = b"*2\r\n$3\r\nget\r\n$3\r\nkey\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(
                resp,
                RESP::Array(vec![
                    RESP::BulkString(b"get".to_vec()),
                    RESP::BulkString(b"key".to_vec()),
                ])
            );

            Ok(())
        }

        #[tokio::test]
        async fn test_ok_packet() -> anyhow::Result<()> {
            let packet = b"+OK\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::SimpleString("OK".to_string()));

            Ok(())
        }
        #[tokio::test]
        async fn test_error_packet() -> anyhow::Result<()> {
            let packet = b"-Error message\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::Error("Error message".to_string()));

            Ok(())
        }

        #[tokio::test]
        async fn test_empty_bulk_string_packet() -> anyhow::Result<()> {
            let packet = b"$0\r\n\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::BulkString(vec![]));

            Ok(())
        }

        #[tokio::test]
        async fn test_simple_string_packet() -> anyhow::Result<()> {
            let packet = b"+hello world\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await?;

            assert_eq!(resp, RESP::SimpleString("hello world".to_string()));

            Ok(())
        }

        #[tokio::test]
        async fn test_error_invalid_length_bulk_string() -> anyhow::Result<()> {
            let packet = b"$5\r\nhel\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;

            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_incorrect_array_length() -> anyhow::Result<()> {
            let packet = b"*2\r\n$4\r\nping\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;

            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_incorrect_terminator() -> anyhow::Result<()> {
            let packet = b"$4\r\nping\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;
            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_unexpected_first_byte() -> anyhow::Result<()> {
            let packet = b"?ping\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;

            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::UnexpectedType(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_bulk_string_negative_lenth() -> anyhow::Result<()> {
            let packet = b"$-2\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;
            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_bulk_string_lenth_not_number() -> anyhow::Result<()> {
            let packet = b"$abc\r\n";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;
            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }

        #[tokio::test]
        async fn test_error_empty_input() -> anyhow::Result<()> {
            let packet = b"";
            let mut reader = BufReader::new(Cursor::new(packet));

            let resp = RESP::read_packet(&mut reader).await;
            let err = resp.unwrap_err();

            assert!(matches!(err, RespError::Malformed(_)), "{err}");

            Ok(())
        }
    }

    mod send {
        use super::*;

        #[tokio::test]
        async fn test_simple_string() -> anyhow::Result<()> {
            let resp = RESP::SimpleString("OK".to_string());
            let mut writer: Vec<u8> = vec![];

            RESP::send(resp, &mut writer).await?;

            assert_eq!(writer, b"+OK\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_error() -> anyhow::Result<()> {
            let resp = RESP::Error("Error".to_string());
            let mut writer: Vec<u8> = vec![];

            RESP::send(resp, &mut writer).await?;

            assert_eq!(writer, b"-Error\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_integer() -> anyhow::Result<()> {
            let resp = RESP::Integer(123);
            let mut writer: Vec<u8> = vec![];

            RESP::send(resp, &mut writer).await?;

            assert_eq!(writer, b":123\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_bulk_string() -> anyhow::Result<()> {
            let resp = RESP::BulkString("test string".as_bytes().to_owned());
            let mut writer: Vec<u8> = vec![];

            RESP::send(resp, &mut writer).await?;

            assert_eq!(writer, b"$11\r\ntest string\r\n");

            Ok(())
        }

        #[tokio::test]
        async fn test_array() -> anyhow::Result<()> {
            let bulk_string = RESP::BulkString("bulk string".as_bytes().to_owned());
            let simple_string = RESP::SimpleString("OK".to_string());
            let int = RESP::Integer(123);
            let error = RESP::Error("Error".to_string());
            let null = RESP::Null;

            let resp = RESP::Array(vec![bulk_string, simple_string, int, error, null]);
            let mut writer: Vec<u8> = vec![];

            RESP::send(resp, &mut writer).await?;

            assert_eq!(
                writer,
                b"*5\r\n$11\r\nbulk string\r\n+OK\r\n:123\r\n-Error\r\n_\r\n"
            );

            Ok(())
        }
    }
}

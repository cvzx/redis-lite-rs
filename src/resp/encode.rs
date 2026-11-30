use std::io::Write;

use bytes::{BufMut, BytesMut};
use tokio_util::codec::Encoder;

use crate::resp::{Resp, RespCodec};
use crate::types::Integer;

impl Encoder<Resp> for RespCodec {
    type Error = std::io::Error;

    fn encode(&mut self, item: Resp, dst: &mut BytesMut) -> Result<(), Self::Error> {
        match item {
            Resp::SimpleString(string) => {
                dst.put_u8(b'+');
                dst.put_slice(string.as_bytes());
                dst.put_slice(b"\r\n");
            }
            Resp::Error(string) => {
                dst.put_u8(b'-');
                dst.put_slice(string.as_bytes());
                dst.put_slice(b"\r\n");
            }
            Resp::Integer(int) => {
                dst.put_u8(b':');
                write_decimal(dst, int);
                dst.put_slice(b"\r\n");
            }
            Resp::BulkString(bytes) => {
                dst.put_u8(b'$');
                write_decimal(dst, bytes.len());
                dst.put_slice(b"\r\n");
                dst.put_slice(bytes.as_ref());
                dst.put_slice(b"\r\n");
            }
            Resp::Array(commands) => {
                dst.put_u8(b'*');
                write_decimal(dst, commands.len());
                dst.put_slice(b"\r\n");

                for cmd in commands {
                    cmd.encode_with(dst);
                }
            }
            Resp::Null => {
                dst.put_u8(b'_');
                dst.put_slice(b"\r\n");
            }
        }

        Ok(())
    }
}

// TODO: delete
impl Resp {
    pub fn encode_with(&self, dst: &mut BytesMut) {
        match self {
            Resp::SimpleString(string) => {
                dst.put_u8(b'+');
                dst.put_slice(string.as_bytes());
                dst.put_slice(b"\r\n");
            }
            Resp::Error(string) => {
                dst.put_u8(b'-');
                dst.put_slice(string.as_bytes());
                dst.put_slice(b"\r\n");
            }
            Resp::Integer(int) => {
                dst.put_u8(b':');
                write_decimal(dst, int);
                dst.put_slice(b"\r\n");
            }
            Resp::BulkString(bytes) => {
                dst.put_u8(b'$');
                write_decimal(dst, bytes.len());
                dst.put_slice(b"\r\n");
                dst.put_slice(bytes.as_ref());
                dst.put_slice(b"\r\n");
            }
            Resp::Array(commands) => {
                dst.put_u8(b'*');
                write_decimal(dst, commands.len());
                dst.put_slice(b"\r\n");

                for cmd in commands {
                    cmd.encode_with(dst);
                }
            }
            Resp::Null => {
                dst.put_u8(b'_');
                dst.put_slice(b"\r\n");
            }
        }
    }
}

fn write_decimal(buf: &mut BytesMut, decimal: impl Integer) {
    // 40 bytes buf will be enough for any integer types including u128/i128
    let mut digits = [0_u8; 40];
    let mut cursor = std::io::Cursor::new(&mut digits[..]);

    write!(cursor, "{}", decimal).expect("writing integers to [u8; 40] is infallible");

    let len = cursor.position() as usize;
    buf.put_slice(&digits[..len]);
}

#[cfg(test)]
mod test {
    use super::*;

    mod send {
        use bytes::Bytes;

        use super::*;

        #[test]
        fn encode_simple_string() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let resp = Resp::SimpleString("OK".to_string());
            let mut buf = BytesMut::new();

            codec.encode(resp, &mut buf)?;

            assert_eq!(&buf[..], b"+OK\r\n");

            Ok(())
        }

        #[test]
        fn test_error() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let resp = Resp::Error("Error".to_string());
            let mut buf = BytesMut::new();

            codec.encode(resp, &mut buf)?;

            assert_eq!(&buf[..], b"-Error\r\n");

            Ok(())
        }

        #[test]
        fn test_integer() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let resp = Resp::Integer(123);
            let mut buf = BytesMut::new();

            codec.encode(resp, &mut buf)?;
            assert_eq!(&buf[..], b":123\r\n");

            Ok(())
        }

        #[test]
        fn test_bulk_string() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let resp = Resp::BulkString(Bytes::from_static("test string".as_bytes()));
            let mut buf = BytesMut::new();

            codec.encode(resp, &mut buf)?;
            assert_eq!(&buf[..], b"$11\r\ntest string\r\n");

            Ok(())
        }

        #[test]
        fn test_array() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let resp = Resp::Array(vec![
                Resp::BulkString(Bytes::from_static("bulk string".as_bytes())),
                Resp::SimpleString("OK".to_string()),
                Resp::Integer(123),
                Resp::Error("Error".to_string()),
                Resp::Null,
            ]);
            let mut buf = BytesMut::new();

            codec.encode(resp, &mut buf)?;
            assert_eq!(&buf[..], b"*5\r\n$11\r\nbulk string\r\n+OK\r\n:123\r\n-Error\r\n_\r\n");

            Ok(())
        }
    }
}

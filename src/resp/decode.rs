use std::str::FromStr;

use bytes::{Buf, Bytes, BytesMut};
use tokio_util::codec::Decoder;

use crate::resp::{Resp, RespCodec, RespError, RespResult};
use crate::types::Integer;
use crate::utils;

const MAX_LEN_STRING: usize = 536_870_912;
const MAX_LEN_ARRAY: usize = 1024 * 1024;

impl Decoder for RespCodec {
    type Item = Resp;
    type Error = RespError;

    fn decode(&mut self, src: &mut BytesMut) -> Result<Option<Self::Item>, Self::Error> {
        match decode_resp(src) {
            Ok(resp) => Ok(Some(resp)),
            Err(RespError::Incomplete) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Decodes a single RESP frame from the start of `buf`.
///
/// On success, the bytes of the decoded frame are removed from `buf`;
/// any bytes following the frame are left in place for the next call.
/// On [`RespError::Incomplete`], `buf` is left unchanged. On other errors,
/// the bytes of the malformed frame may already have been removed from `buf`.
///
/// Null Bulk String (`$-1\r\n`), Null Array (`*-1\r\n`) and RESP3 Null (`_\r\n`)
/// are all returned as [`Resp::Null`].
///
/// # Errors
///
/// - [`RespError::Incomplete`] if `buf` does not yet contain a complete frame.
///   This is not fatal: the caller can read more data into `buf` and call
///   this function again.
/// - [`RespError::Protocol`] if the frame is malformed, for example an unknown
///   type prefix, an invalid length, a length exceeding the allowed maximum,
///   or a missing CRLF terminator.
/// - [`RespError::InvalidUtf8`] if a simple string, error or integer is not valid UTF-8.
/// - [`RespError::Internal`] if a frame passed validation but failed to parse after it.
fn decode_resp(buf: &mut BytesMut) -> RespResult<Resp> {
    let buf_slice = &mut &buf[..];

    let frame_len = check_frame(buf_slice)?;
    let mut frame_buf = buf.split_to(frame_len).freeze();
    let frame = read_frame(&mut frame_buf).map_err(|e| match e {
        RespError::Incomplete => RespError::Internal,
        e => e,
    })?;

    Ok(frame)
}

fn check_frame(buf: &mut &[u8]) -> RespResult<usize> {
    let start_len = buf.len();

    match buf.try_get_u8()? {
        b'+' => {
            skip_until_crlf(buf)?;
        }
        b'-' => {
            skip_until_crlf(buf)?;
        }
        b':' => {
            skip_until_crlf(buf)?;
        }
        b'$' => {
            if let Some(len) = read_len(buf, LenKind::BulkString)? {
                skip_bulk_string_exact(buf, len)?;
            }
        }
        b'*' => {
            if let Some(len) = read_len(buf, LenKind::Array)? {
                for _ in 0..len {
                    check_frame(buf)?;
                }
            }
        }
        b'_' => {
            expect_crlf(buf)?;
        }
        other => return Err(RespError::Protocol(format!("Unexpected type byte: {other}"))),
    }

    Ok(start_len - buf.len())
}

/// Parses a single RESP frame from the start of `buf`.
///
/// Advances `buf` past the parsed frame. On error, `buf` may be left
/// partially advanced.
fn read_frame(buf: &mut Bytes) -> RespResult<Resp> {
    match buf.try_get_u8()? {
        b'+' => Ok(Resp::SimpleString(read_string(buf)?)),
        b'-' => Ok(Resp::Error(read_string(buf)?)),
        b':' => Ok(Resp::Integer(read_int(buf)?)),
        b'$' => {
            let Some(len) = read_len(buf, LenKind::BulkString)? else {
                return Ok(Resp::Null);
            };

            Ok(Resp::BulkString(read_bulk_string_exact(buf, len)?))
        }
        b'*' => {
            let Some(len) = read_len(buf, LenKind::Array)? else {
                return Ok(Resp::Null);
            };

            let mut items = Vec::with_capacity(len);
            for _ in 0..len {
                items.push(read_frame(buf)?);
            }

            Ok(Resp::Array(items))
        }
        b'_' => {
            expect_crlf(buf)?;

            Ok(Resp::Null)
        }
        other => Err(RespError::Protocol(format!("Unexpected type byte: {other}"))),
    }
}

/// Reads a UTF-8 string up to the next CRLF from `buf`.
///
/// Advances `buf` past the string and the trailing CRLF.
fn read_string(buf: &mut Bytes) -> RespResult<String> {
    let buf = read_until_crlf(buf)?;
    let string = std::str::from_utf8(buf.as_ref())?;

    Ok(string.to_owned())
}

enum LenKind {
    BulkString,
    Array,
}

/// Reads length from `buf`.
///
/// Advances `buf` past the length digits and the trailing CRLF.
///
/// Returns `None` if the length is `-1`.
fn read_len<B>(buf: &mut B, kind: LenKind) -> RespResult<Option<usize>>
where
    B: Buf + AsRef<[u8]>,
{
    let len = read_int::<B, i64>(buf)?;

    if len == -1 {
        return Ok(None);
    }

    let len = usize::try_from(len).map_err(|_| RespError::Protocol("incorrect length".into()))?;
    let (max, kind_name) = match kind {
        LenKind::BulkString => (MAX_LEN_STRING, "bulk string"),
        LenKind::Array => (MAX_LEN_ARRAY, "array"),
    };

    if len > max {
        return Err(RespError::Protocol(format!("{kind_name} length is too long")));
    }

    Ok(Some(len))
}

/// Reads an integer from `buf`.
///
/// Advances `buf` past the integer digits and the trailing CRLF.
fn read_int<B, T>(buf: &mut B) -> RespResult<T>
where
    B: Buf + AsRef<[u8]>,
    T: FromStr + Integer,
{
    let crlf_pos = find_crlf(buf.as_ref())?;
    let int = utils::parse_ascii_int(&buf.as_ref()[..crlf_pos])
        .ok_or_else(|| RespError::Protocol("incorrect integer".into()))?;

    buf.advance(crlf_pos);
    expect_crlf(buf)?;

    Ok(int)
}

/// Reads bytes up to the next CRLF and returns them without the CRLF.
///
/// Advances `buf` past the CRLF.
fn read_until_crlf(buf: &mut Bytes) -> RespResult<Bytes> {
    let crlf_pos = find_crlf(buf.as_ref())?;
    let bytes = buf.copy_to_bytes(crlf_pos);
    expect_crlf(buf)?;

    Ok(bytes)
}

/// Advances `buf` past the next CRLF.
///
/// Returns `RespError::Incomplete` if no complete CRLF is present yet,
/// or `RespError::Protocol` if the first `\r` is not followed by `\n`.
fn skip_until_crlf<B>(buf: &mut B) -> RespResult<()>
where
    B: Buf + AsRef<[u8]>,
{
    let crlf_pos = find_crlf(buf.as_ref())?;
    buf.advance(crlf_pos);
    expect_crlf(buf)?;

    Ok(())
}

/// Reads exactly `len` bytes from `buf` and checks that they are followed by CRLF.
///
/// Returns the bytes without the trailing CRLF. Advances `buf` past the CRLF.
fn read_bulk_string_exact(buf: &mut Bytes, len: usize) -> RespResult<Bytes> {
    if len > buf.len() {
        return Err(RespError::Incomplete);
    }

    let bytes = buf.slice(..len);
    buf.advance(len);
    expect_crlf(buf)?;

    Ok(bytes)
}

/// Advances `buf` past `len` bytes of bulk string data and the trailing CRLF.
///
/// Returns `RespError::Incomplete` if `buf` holds fewer than `len` bytes
/// or the trailing CRLF has not arrived yet, or `RespError::Protocol`
/// if the two bytes after the data are not `\r\n`.
fn skip_bulk_string_exact(buf: &mut &[u8], len: usize) -> RespResult<()> {
    if len > buf.len() {
        return Err(RespError::Incomplete);
    }

    buf.advance(len);
    expect_crlf(buf)?;

    Ok(())
}

fn find_crlf(buf: &[u8]) -> RespResult<usize> {
    let Some(pos) = buf.iter().position(|&b| b == b'\r') else {
        return Err(RespError::Incomplete);
    };

    Ok(pos)
}

fn expect_crlf<B>(buf: &mut B) -> RespResult<()>
where
    B: Buf + AsRef<[u8]>,
{
    match buf.as_ref().get(..2) {
        Some(b"\r\n") => {
            buf.advance(2);
            Ok(())
        }
        Some(_) => Err(RespError::Protocol("expected '\\r\\n'".into())),
        None => Err(RespError::Incomplete),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    mod receive {
        use bytes::BufMut;

        use super::*;

        #[test]
        fn test_null_bulk_string() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$-1\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, Some(Resp::Null));

            Ok(())
        }

        #[test]
        fn test_ping_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*1\r\n$4\r\nping\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![Resp::BulkString(Bytes::from_static(b"ping"))]))
            );

            Ok(())
        }

        #[test]
        fn test_echo_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*2\r\n$4\r\necho\r\n$11\r\nhello world\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![
                    Resp::BulkString(Bytes::from_static(b"echo")),
                    Resp::BulkString(Bytes::from_static(b"hello world")),
                ]))
            );

            Ok(())
        }

        #[test]
        fn test_get_key_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*2\r\n$3\r\nget\r\n$3\r\nkey\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![
                    Resp::BulkString(Bytes::from_static(b"get")),
                    Resp::BulkString(Bytes::from_static(b"key")),
                ]))
            );

            Ok(())
        }

        #[test]
        fn test_ok_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"+OK\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, Some(Resp::SimpleString("OK".to_string())));

            Ok(())
        }

        #[test]
        fn test_error_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"-Error message\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, Some(Resp::Error("Error message".to_string())));

            Ok(())
        }

        #[test]
        fn test_empty_bulk_string_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$0\r\n\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, Some(Resp::BulkString(Bytes::from_static(b""))));

            Ok(())
        }

        #[test]
        fn test_simple_string_packet() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"+hello world\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::SimpleString("hello world".to_string()))
            );

            Ok(())
        }

        #[test]
        fn test_two_resps_in_buf() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*2\r\n$4\r\necho\r\n$11\r\nhello world\r\n"[..]);
            buf.put_slice(&b"*1\r\n$4\r\nping\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![
                    Resp::BulkString(Bytes::from_static(b"echo")),
                    Resp::BulkString(Bytes::from_static(b"hello world")),
                ]))
            );

            assert_eq!(buf.as_ref(), b"*1\r\n$4\r\nping\r\n");

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![Resp::BulkString(Bytes::from_static(b"ping"))]))
            );

            assert!(buf.is_empty());
            assert_eq!(codec.decode(&mut buf)?, None);

            Ok(())
        }

        #[test]
        fn test_incomplete_frames_in_buf() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*2\r\n$4\r\necho\r\n$1"[..]);

            assert_eq!(codec.decode(&mut buf)?, None);
            assert_eq!(buf.as_ref(), b"*2\r\n$4\r\necho\r\n$1");

            buf.put_slice(&b"1\r\nhello world\r\n"[..]);

            assert_eq!(
                codec.decode(&mut buf)?,
                Some(Resp::Array(vec![
                    Resp::BulkString(Bytes::from_static(b"echo")),
                    Resp::BulkString(Bytes::from_static(b"hello world")),
                ]))
            );
            assert!(buf.is_empty());

            Ok(())
        }

        #[test]
        fn test_incomplete_bulk_string() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$5\r\nhel\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, None);

            Ok(())
        }

        #[test]
        fn test_incorrect_array_length() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"*2\r\n$4\r\nping\r\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, None);

            Ok(())
        }

        #[test]
        fn test_incorrect_terminator() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$4\r\nping\n"[..]);

            assert_eq!(codec.decode(&mut buf)?, None);

            Ok(())
        }

        #[test]
        fn test_error_unexpected_first_byte() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"?ping\r\n"[..]);

            let err = codec.decode(&mut buf).unwrap_err();
            assert!(matches!(err, RespError::Protocol(_)), "{err}");

            Ok(())
        }

        #[test]
        fn test_error_bulk_string_negative_length() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$-2\r\n"[..]);

            let err = codec.decode(&mut buf).unwrap_err();
            assert!(matches!(err, RespError::Protocol(_)), "{err}");

            Ok(())
        }

        #[test]
        fn test_error_bulk_string_length_not_number() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b"$abc\r\n"[..]);

            let err = codec.decode(&mut buf).unwrap_err();
            assert!(matches!(err, RespError::Protocol(_)), "{err}");

            Ok(())
        }

        #[test]
        fn test_empty_input() -> anyhow::Result<()> {
            let mut codec = RespCodec::new();
            let mut buf = BytesMut::from(&b""[..]);

            assert_eq!(codec.decode(&mut buf)?, None);

            Ok(())
        }
    }
}

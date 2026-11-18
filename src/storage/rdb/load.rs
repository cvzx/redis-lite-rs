use std::io::{self, Read};
use std::str::from_utf8;

use bytes::Bytes;
use chrono::DateTime;
use crc::Digest;

use crate::storage::rdb::{
    CRC, EOF, MAGIC, RDB_6BITLEN, RDB_14BITLEN, RDB_32BITLEN, RDB_64BITLEN, RDB_OPCODE_EXPIRETIME,
    RDB_OPCODE_EXPIRETIME_MS, RDB_TYPE_LIST, RDB_TYPE_STRING, RDB_VERSION, RESIZEDB, SELECTDB,
};
use crate::storage::{Storage, StorageError};

#[derive(thiserror::Error, Debug)]
pub enum LoadError {
    #[error("data store disconnected")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error("{0}")]
    InvalidDBData(String),
    #[error("crc doesn't match")]
    CrcNotMatch,
}

type LoadResult<T> = Result<T, LoadError>;

pub fn load(reader: &mut impl Read, curr_storage: &mut Storage) -> LoadResult<()> {
    let mut new_storage = Storage::default();
    let mut r = CrcReader::new(reader);

    read_header(&mut r)?;
    read_db(&mut r, &mut new_storage)?;
    check_crc(r)?;

    let _ = std::mem::replace(curr_storage, new_storage);

    Ok(())
}

fn read_header(r: &mut impl Read) -> LoadResult<()> {
    if read_bytes::<5>(r)? != *MAGIC {
        return Err(LoadError::InvalidDBData("magic string missing".into()));
    }

    let rdb_version = from_utf8(&read_bytes::<4>(r)?).ok().and_then(|s| s.parse::<u16>().ok());
    if rdb_version != Some(RDB_VERSION) {
        return Err(LoadError::InvalidDBData(format!(
            "RDB_VERSION is incorrect, expected {RDB_VERSION}"
        )));
    };

    Ok(())
}

fn read_db(r: &mut impl Read, storage: &mut Storage) -> LoadResult<()> {
    let mut exp_at = None;

    loop {
        let opcode = read_u8(r)?;
        match opcode {
            SELECTDB => {
                // Not used since multiple DBs are not supported//
                let _ = read_len(r)?;
            }
            RESIZEDB => {
                let kv_size = Some(read_len(r)?);
                let kexp_size = Some(read_len(r)?);

                storage.reserve(kv_size, kexp_size)?;
            }
            RDB_OPCODE_EXPIRETIME => {
                let timestamp = read_i32_le(r)? as i64;
                let exp = DateTime::from_timestamp(timestamp, 0)
                    .ok_or_else(|| LoadError::InvalidDBData("invalid exp timestamp".into()))?;

                exp_at = Some(exp);
            }
            RDB_OPCODE_EXPIRETIME_MS => {
                let timestamp = read_i64_le(r)?;
                let exp = DateTime::from_timestamp_millis(timestamp)
                    .ok_or_else(|| LoadError::InvalidDBData("invalid exp timestamp".into()))?;

                exp_at = Some(exp);
            }
            RDB_TYPE_STRING => {
                let key = read_len_prefixed(r)?;
                let value = read_len_prefixed(r)?;

                storage.set(key, value, exp_at.take());
            }
            RDB_TYPE_LIST => {
                let key = read_len_prefixed(r)?;
                let values = read_list(r)?;

                storage.rpush(key.clone(), values)?;

                if let Some(exp_at) = exp_at.take() {
                    storage.expire(key, exp_at);
                }
            }
            EOF => break,
            _ => return Err(LoadError::InvalidDBData(format!("unknown opcode: {opcode}"))),
        }
    }

    Ok(())
}

fn check_crc(r: CrcReader<&mut impl Read>) -> LoadResult<()> {
    let (crc, mut r) = r.finalize();
    let actual_crc = read_u64_le(&mut r)?;

    if actual_crc != 0 && crc != actual_crc {
        return Err(LoadError::CrcNotMatch);
    }

    Ok(())
}
struct CrcReader<R: Read> {
    reader: R,
    digest: Digest<'static, u64>,
}

impl<R: Read> CrcReader<R> {
    pub fn new(reader: R) -> Self {
        Self { reader, digest: CRC.digest() }
    }

    pub fn finalize(self) -> (u64, R) {
        (self.digest.finalize(), self.reader)
    }
}

impl<R: Read> Read for CrcReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let size = self.reader.read(buf)?;
        self.digest.update(&buf[..size]);

        Ok(size)
    }
}

fn read_list(r: &mut impl Read) -> LoadResult<Vec<Bytes>> {
    (1..=read_len(r)?).map(|_| read_len_prefixed(r)).collect::<Result<_, _>>()
}

fn read_len_prefixed(r: &mut impl Read) -> LoadResult<Bytes> {
    let mut buf = vec![0_u8; read_len(r)?];
    r.read_exact(&mut buf)?;

    Ok(buf.into())
}

fn read_len(r: &mut impl Read) -> LoadResult<usize> {
    let mut buf = [0_u8; 9];
    r.read_exact(&mut buf[..1])?;

    let first_byte = buf[0];
    let len_bytes: usize = match first_byte {
        RDB_6BITLEN..=0x3F => 1,
        RDB_14BITLEN..=0x7F => 2,
        RDB_32BITLEN => 5,
        RDB_64BITLEN => 9,
        _ => return Err(LoadError::InvalidDBData("length prefix invalid".into())),
    };
    r.read_exact(&mut buf[1..len_bytes])?;

    decode_len(&buf[..len_bytes]).ok_or(LoadError::InvalidDBData("length prefix invalid".into()))
}

fn decode_len(len_bytes: &[u8]) -> Option<usize> {
    let (&first_byte, rest_bytes) = len_bytes.split_first()?;

    let len = match first_byte {
        RDB_6BITLEN..=0x3F => first_byte as usize,
        RDB_14BITLEN..=0x7F => ((first_byte & 0x3F) as usize) << 8 | *rest_bytes.first()? as usize,
        RDB_32BITLEN => u32::from_be_bytes(rest_bytes.try_into().ok()?) as usize,
        RDB_64BITLEN => u64::from_be_bytes(rest_bytes.try_into().ok()?) as usize,
        _ => return None,
    };

    Some(len)
}

fn read_u8(r: &mut impl Read) -> LoadResult<u8> {
    Ok(read_bytes::<1>(r)?[0])
}

fn read_i32_le(r: &mut impl Read) -> LoadResult<i32> {
    let i32_bytes = read_bytes::<4>(r)?;

    Ok(i32::from_le_bytes(i32_bytes))
}

fn read_i64_le(r: &mut impl Read) -> LoadResult<i64> {
    let i64_bytes = read_bytes::<8>(r)?;

    Ok(i64::from_le_bytes(i64_bytes))
}

fn read_u64_le(r: &mut impl Read) -> LoadResult<u64> {
    let u64_bytes = read_bytes::<8>(r)?;

    Ok(u64::from_le_bytes(u64_bytes))
}

fn read_bytes<const N: usize>(r: &mut impl Read) -> LoadResult<[u8; N]> {
    let mut buf = [0; N];
    r.read_exact(&mut buf)?;

    Ok(buf)
}

#[cfg(test)]
mod test {
    use std::io::{Cursor, Write};

    use chrono::SubsecRound;

    use super::*;
    use crate::storage::ExpiryStatus;
    use crate::storage::rdb::test_utils::*;

    #[test]
    fn load_entry_with_string() -> anyhow::Result<()> {
        let mut dump = vec![];
        write_headers(&mut dump, 1, 0)?;
        // string type flag
        dump.write_all(&[0])?;
        dump.write_all(b"\x05mykey")?;
        dump.write_all(b"\x07myvalue")?;
        write_footer(&mut dump)?;

        let mut storage = Storage::default();
        load(&mut &dump[..], &mut storage)?;

        assert_eq!(storage.size(), 1);
        assert_eq!(storage.get("mykey")?, Some("myvalue".into()));

        Ok(())
    }

    #[test]
    fn load_entry_with_list() -> anyhow::Result<()> {
        let mut dump = vec![];
        write_headers(&mut dump, 1, 0)?;
        // list type flag
        dump.write_all(&[1])?;
        dump.write_all(b"\x06mylist")?;
        dump.write_all(b"\x03\x03one\x03two\x05three")?;
        write_footer(&mut dump)?;

        let mut storage = Storage::default();
        load(&mut &dump[..], &mut storage)?;

        assert_eq!(storage.size(), 1);
        assert_eq!(storage.lrange("mylist", 0, -1)?, vec![&b"one"[..], &b"two"[..], &b"three"[..]]);

        Ok(())
    }

    #[test]
    fn load_entry_with_exp() -> anyhow::Result<()> {
        let exp = (chrono::Utc::now() + chrono::TimeDelta::seconds(5)).trunc_subsecs(3);

        let mut dump = vec![];
        write_headers(&mut dump, 1, 1)?;
        // Expiration time millis
        dump.write_all(&[0xFC])?;
        dump.write_all(&(exp.timestamp_millis() as u64).to_le_bytes())?;
        // string type flag
        dump.write_all(&[0])?;
        dump.write_all(b"\x05mykey")?;
        dump.write_all(b"\x07myvalue")?;
        write_footer(&mut dump)?;

        let mut storage = Storage::default();
        load(&mut &dump[..], &mut storage)?;

        assert_eq!(storage.size(), 1);
        assert_eq!(storage.get("mykey")?, Some("myvalue".into()));
        assert_eq!(storage.exp_size(), 1);

        let actual_exp = storage.expire_at("mykey");
        assert_eq!(actual_exp, ExpiryStatus::ExpiresAt(exp));

        Ok(())
    }

    #[test]
    fn load_incorrect_crc() -> anyhow::Result<()> {
        let mut dump = vec![];
        write_headers(&mut dump, 1, 0)?;
        // string type flag
        dump.write_all(&[0])?;
        dump.write_all(b"\x05mykey")?;
        dump.write_all(b"\x07myvalue")?;
        write_footer_with_incorrect_crc(&mut dump)?;

        let mut storage = Storage::default();
        let err = load(&mut &dump[..], &mut storage).unwrap_err();

        assert!(matches!(err, LoadError::CrcNotMatch));

        Ok(())
    }

    #[test]
    fn load_without_crc() -> anyhow::Result<()> {
        let mut dump = vec![];
        write_headers(&mut dump, 1, 0)?;
        // string type flag
        dump.write_all(&[0])?;
        dump.write_all(b"\x05mykey")?;
        dump.write_all(b"\x07myvalue")?;
        write_footer_without_crc(&mut dump)?;

        let mut storage = Storage::default();
        load(&mut &dump[..], &mut storage)?;

        assert_eq!(storage.size(), 1);
        assert_eq!(storage.get("mykey")?, Some("myvalue".into()));

        Ok(())
    }

    #[test]
    fn decode_len_test() {
        assert_eq!(decode_len(&[62_u8]).unwrap(), 62);
        assert_eq!(decode_len(&[64, 64]).unwrap(), 64);
        assert_eq!(decode_len(&[127, 255]).unwrap(), 16383);
        assert_eq!(decode_len(&[128, 0, 0, 64, 0]).unwrap(), 16384);
        assert_eq!(decode_len(&[128, 255, 255, 255, 255]).unwrap(), 4_294_967_295);
        assert_eq!(decode_len(&[129, 0, 0, 0, 1, 0, 0, 0, 0]).unwrap(), 4_294_967_296);
    }

    #[test]
    fn read_len_prefixed_test() -> anyhow::Result<()> {
        assert_eq!(read_len_prefixed(&mut Cursor::new([0x00]))?, Bytes::from_static(b""));
        assert_eq!(
            read_len_prefixed(&mut Cursor::new(b"\x05hello"))?,
            Bytes::from_static(b"hello")
        );

        let data = [&[0x3F], &[b'a'; 63][..]].concat();
        assert_eq!(read_len_prefixed(&mut Cursor::new(data))?, "a".repeat(63).as_bytes());

        let data = [&[0x7F, 0xFF], &[b'a'; 16383][..]].concat();
        assert_eq!(read_len_prefixed(&mut Cursor::new(data))?, "a".repeat(16383).as_bytes());

        let data = [&[0x80, 0x00, 0x00, 0x40, 0x00], &[b'a'; 16384][..]].concat();
        assert_eq!(read_len_prefixed(&mut Cursor::new(data))?, "a".repeat(16384).as_bytes());

        Ok(())
    }

    #[test]
    fn read_list_test() -> anyhow::Result<()> {
        assert_eq!(
            read_list(&mut Cursor::new(b"\x02\x05hello\x05world"))?,
            &[&b"hello"[..], &b"world"[..]]
        );
        assert_eq!(
            read_list(&mut Cursor::new(b"\x05\x03one\x03two\x05three\x04four\x04five"))?,
            &[&b"one"[..], &b"two"[..], &b"three"[..], &b"four"[..], &b"five"[..]]
        );

        Ok(())
    }
}

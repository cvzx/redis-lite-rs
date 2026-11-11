use std::io::{self, Write};

use chrono::{DateTime, Utc};
use crc::Digest;
use thiserror::Error;

use crate::storage::rdb::{
    CRC, DB_NUMBER, EOF, MAGIC, RDB_14BITLEN, RDB_32BITLEN, RDB_64BITLEN, RDB_OPCODE_EXPIRETIME_MS,
    RDB_TYPE_LIST, RDB_TYPE_STRING, RDB_VERSION, RESIZEDB, SELECTDB,
};
use crate::storage::{DataType, Storage};
use crate::types::Key;

#[derive(Error, Debug)]
pub enum DumpError {
    #[error("data store disconnected")]
    Io(#[from] io::Error),
    #[error("incorrect expiration date")]
    WrongDateTime,
}

type DumpResult<T> = Result<T, DumpError>;

pub fn dump(writer: &mut impl Write, storage: &Storage) -> DumpResult<()> {
    let mut w = CrcWriter::new(writer.by_ref());

    write_header(&mut w)?;
    write_db(&mut w, storage)?;
    write_u8(&mut w, EOF)?;
    write_crc(w)?;

    writer.flush()?;

    Ok(())
}

fn write_header(w: &mut impl Write) -> DumpResult<()> {
    write_bytes(w, MAGIC)?;
    write_str(w, &format!("{:0>4}", RDB_VERSION))?;

    Ok(())
}

fn write_db(w: &mut impl Write, storage: &Storage) -> DumpResult<()> {
    write_u8(w, SELECTDB)?;
    write_len(w, DB_NUMBER)?;

    write_u8(w, RESIZEDB)?;
    write_len(w, storage.size())?;
    write_len(w, storage.exp_size())?;

    for (k, v, exp) in storage.iter() {
        write_entry(w, k, v, exp)?;
    }

    Ok(())
}

fn write_crc(w: CrcWriter<&mut impl Write>) -> DumpResult<()> {
    let (crc, w) = w.finalize();
    write_u64_le(w, crc)?;

    Ok(())
}

fn write_entry(
    w: &mut impl Write,
    k: &Key,
    v: &DataType,
    exp: Option<&DateTime<Utc>>,
) -> DumpResult<()> {
    if let Some(t) = exp {
        write_exp_time(w, t)?;
    }

    match v {
        DataType::String(str) => {
            write_u8(w, RDB_TYPE_STRING)?;
            write_len_prefixed(w, k)?;
            write_len_prefixed(w, str)?;
        }
        DataType::List(list) => {
            write_u8(w, RDB_TYPE_LIST)?;
            write_len_prefixed(w, k)?;
            write_len(w, list.len())?;

            for str in list {
                write_len_prefixed(w, str)?;
            }
        }
    };

    Ok(())
}

fn write_exp_time(w: &mut impl Write, t: &DateTime<Utc>) -> DumpResult<()> {
    let t = u64::try_from(t.timestamp_millis()).map_err(|_| DumpError::WrongDateTime)?;

    write_u8(w, RDB_OPCODE_EXPIRETIME_MS)?;
    write_u64_le(w, t)
}

fn write_len_prefixed(w: &mut impl Write, data: impl AsRef<[u8]>) -> DumpResult<()> {
    let bytes = data.as_ref();

    write_len(w, bytes.len())?;
    write_bytes(w, bytes)
}

struct CrcWriter<'a, T: Write> {
    writer: T,
    digest: Digest<'a, u64>,
}

impl<'a, W: Write> CrcWriter<'a, W> {
    pub fn new(writer: W) -> Self {
        Self { writer, digest: CRC.digest() }
    }

    pub fn finalize(self) -> (u64, W) {
        (self.digest.finalize(), self.writer)
    }
}

impl<'a, T> Write for CrcWriter<'a, T>
where
    T: Write,
{
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let size = self.writer.write(buf)?;
        self.digest.update(&buf[..size]);

        Ok(size)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()?;
        self.digest = CRC.digest();

        Ok(())
    }
}

fn write_len(w: &mut impl Write, len: usize) -> DumpResult<()> {
    write_bytes(w, &encode_len(len))
}

fn write_str(w: &mut impl Write, s: &str) -> DumpResult<()> {
    write_bytes(w, s.as_bytes())
}

fn write_u64_le(w: &mut impl Write, n: u64) -> DumpResult<()> {
    write_bytes(w, &n.to_le_bytes())
}

fn write_u8(w: &mut impl Write, byte: u8) -> DumpResult<()> {
    w.write_all(&[byte])?;

    Ok(())
}

fn write_bytes(w: &mut impl Write, bytes: &[u8]) -> DumpResult<()> {
    w.write_all(bytes)?;

    Ok(())
}

fn encode_len(len: usize) -> Vec<u8> {
    if len < 64 {
        vec![len as u8]
    } else if len < 16384 {
        vec![RDB_14BITLEN | (len >> 8) as u8, (len & 0xFF) as u8]
    } else if let Ok(len) = u32::try_from(len) {
        let mut buff = vec![RDB_32BITLEN];
        buff.extend_from_slice(&len.to_be_bytes());
        buff
    } else {
        let mut buff = vec![RDB_64BITLEN];
        buff.extend_from_slice(&(len as u64).to_be_bytes());
        buff
    }
}

#[cfg(test)]
mod test {
    use std::io::Cursor;

    use chrono::TimeDelta;
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::storage::rdb::test_utils::*;

    #[test]
    fn dump_entry_with_string() -> anyhow::Result<()> {
        let mut buf = Cursor::new(Vec::<u8>::new());
        let mut storage = Storage::default();
        storage.set("mykey", "myvalue", None);

        dump(&mut buf, &storage)?;

        let mut expected_dump = vec![];
        write_headers(&mut expected_dump, 1, 0)?;
        // string type flag
        expected_dump.write_all(&[0])?;
        expected_dump.write_all(b"\x05mykey")?;
        expected_dump.write_all(b"\x07myvalue")?;
        write_footer(&mut expected_dump)?;

        assert_eq!(buf.get_ref(), &expected_dump);

        Ok(())
    }

    #[test]
    fn dump_entry_with_list() -> anyhow::Result<()> {
        let mut buf = Cursor::new(Vec::<u8>::new());
        let mut storage = Storage::default();
        storage.rpush("mylist", ["one", "two", "three"])?;

        dump(&mut buf, &storage)?;

        let mut expected_dump = vec![];
        write_headers(&mut expected_dump, 1, 0)?;
        // list type flag
        expected_dump.write_all(&[1])?;
        expected_dump.write_all(b"\x06mylist")?;
        expected_dump.write_all(b"\x03\x03one\x03two\x05three")?;
        write_footer(&mut expected_dump)?;

        assert_eq!(buf.get_ref(), &expected_dump);

        Ok(())
    }

    #[test]
    fn dump_entry_with_exp() -> anyhow::Result<()> {
        let mut buf = Cursor::new(Vec::<u8>::new());
        let mut storage = Storage::default();

        let ex = Utc::now() + TimeDelta::seconds(5);
        storage.set("mykey", "myvalue", Some(ex));

        dump(&mut buf, &storage)?;

        let mut expected_dump = vec![];
        write_headers(&mut expected_dump, 1, 1)?;
        // Expiration time
        expected_dump.write_all(&[0xFC])?;
        expected_dump.write_all(&(ex.timestamp_millis() as u64).to_le_bytes())?;
        // string type flag
        expected_dump.write_all(&[0])?;
        expected_dump.write_all(b"\x05mykey")?;
        expected_dump.write_all(b"\x07myvalue")?;
        write_footer(&mut expected_dump)?;

        assert_eq!(buf.get_ref(), &expected_dump);

        Ok(())
    }

    #[test]
    fn encode_length_test() {
        assert_eq!(encode_len(63), &[63]);
        // 01000000 -> 64
        // 01000000 01000000
        assert_eq!(encode_len(64), &[64, 64]);
        //00111111 11111111 -> 16383
        //01111111 11111111 -> 127 255
        assert_eq!(encode_len(16383), &[127, 255]);
        //01000000 00000000 -> 16384
        //10000000 00000000 00000000 01000000 00000000 -> 128 0 0 64 0
        assert_eq!(encode_len(16384), &[128, 0, 0, 64, 0]);

        //11111111 11111111 11111111 11111111 -> 4_294_967_295
        //10000000 11111111 11111111 11111111 11111111 -> 128 255 255 255 255
        assert_eq!(encode_len(4_294_967_295), &[128, 255, 255, 255, 255]);

        //00000001 00000000 00000000 00000000 00000000 -> 4_294_967_296
        //01000001 00000000 00000000 00000000 00000001 00000000 00000000 00000000 00000000 -> 129 0 0 0 1 0 0 0 0
        assert_eq!(encode_len(4_294_967_296), &[129, 0, 0, 0, 1, 0, 0, 0, 0]);
    }
}

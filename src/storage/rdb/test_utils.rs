use std::io::{self, Write};

use crc::{CRC_64_REDIS, Crc};

pub(crate) fn write_headers(
    w: &mut impl Write,
    hash_table_size: u8,
    expire_hash_table_size: u8,
) -> io::Result<()> {
    assert!(hash_table_size < 64 && expire_hash_table_size < 64);

    w.write_all(b"REDIS")?;
    // RDB Version Number as ASCII string
    w.write_all(b"0008")?;
    // Indicates database selector. db number = 00
    w.write_all(&[0xFE, 0])?;
    // Indicates a resizedb field
    w.write_all(&[0xFB])?;
    // Size of the corresponding hash table
    w.write_all(&[hash_table_size])?;
    // Size of the corresponding expire hash table
    w.write_all(&[expire_hash_table_size])
}

pub(crate) fn write_footer(rw: &mut Vec<u8>) -> io::Result<()> {
    // End of RDB file indicator
    rw.write_all(&[0xFF])?;

    // Checksum
    let crc = Crc::<u64>::new(&CRC_64_REDIS).checksum(rw);
    rw.write_all(&crc.to_le_bytes())
}

pub(crate) fn write_footer_with_incorrect_crc(rw: &mut Vec<u8>) -> io::Result<()> {
    // End of RDB file indicator
    rw.write_all(&[0xFF])?;

    // Checksum
    let crc = Crc::<u64>::new(&CRC_64_REDIS).checksum(&rw[..rw.len() - 1]);
    rw.write_all(&crc.to_le_bytes())
}

pub(crate) fn write_footer_without_crc(rw: &mut Vec<u8>) -> io::Result<()> {
    // End of RDB file indicator
    rw.write_all(&[0xFF])?;
    rw.write_all(&0_u64.to_le_bytes())
}

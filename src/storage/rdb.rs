mod dump;
mod load;
#[cfg(test)]
mod test_utils;

use crc::{CRC_64_REDIS, Crc};
pub use dump::{DumpError, dump};
pub use load::{LoadError, load};

pub(crate) const CRC: Crc<u64> = Crc::<u64>::new(&CRC_64_REDIS);

pub(crate) const MAGIC: &[u8; 5] = b"REDIS";
pub(crate) const RDB_VERSION: u16 = 8;

pub(crate) const DB_NUMBER: usize = 0;
pub(crate) const SELECTDB: u8 = 0xFE;
pub(crate) const RESIZEDB: u8 = 0xFB;

pub(crate) const RDB_6BITLEN: u8 = 0x00;
pub(crate) const RDB_14BITLEN: u8 = 0x40;
pub(crate) const RDB_32BITLEN: u8 = 0x80;
pub(crate) const RDB_64BITLEN: u8 = 0x81;

pub(crate) const RDB_OPCODE_EXPIRETIME: u8 = 0xFD;
pub(crate) const RDB_OPCODE_EXPIRETIME_MS: u8 = 0xFC;

pub(crate) const RDB_TYPE_STRING: u8 = 0;
pub(crate) const RDB_TYPE_LIST: u8 = 1;

pub(crate) const EOF: u8 = 0xFF;

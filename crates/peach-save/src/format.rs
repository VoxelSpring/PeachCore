//! All numeric fields are little-endian. CRC covers both header and payload.
use std::{
    fs::File,
    io::{self, Error, ErrorKind, Read, Write},
    path::Path,
};

use super::{MAX_BYTES, Save};

const MAGIC: &[u8; 7] = b"PEACHSV";
const FORMAT: u8 = 1;
const HEADER: usize = 24;
const CRC: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() {
        let mut v = i as u32;
        let mut n = 0;
        while n < 8 {
            v = (v >> 1) ^ if v & 1 == 0 { 0 } else { 0xedb8_8320 };
            n += 1;
        }
        table[i] = v;
        i += 1;
    }
    table
};

fn checksum(header: &[u8], data: &[u8]) -> [u8; 4] {
    let mut crc = u32::MAX;
    for &byte in header.iter().chain(data) {
        crc = CRC[(crc as u8 ^ byte) as usize] ^ (crc >> 8);
    }
    (!crc).to_le_bytes()
}

pub(super) fn write(file: &mut File, version: u32, sequence: u64, data: &[u8]) -> io::Result<()> {
    let mut header = [0; HEADER];
    header[..7].copy_from_slice(MAGIC);
    header[7] = FORMAT;
    header[8..12].copy_from_slice(&version.to_le_bytes());
    header[12..20].copy_from_slice(&sequence.to_le_bytes());
    header[20..].copy_from_slice(&(data.len() as u32).to_le_bytes());
    file.write_all(&header)?;
    file.write_all(data)?;
    file.write_all(&checksum(&header, data))
}

pub(super) fn read(path: &Path) -> io::Result<Save> {
    let mut file = File::open(path)?;
    let mut header = [0; HEADER];
    file.read_exact(&mut header)?;
    if &header[..7] != MAGIC {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "unrecognized save header",
        ));
    }
    if header[7] != FORMAT {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "unsupported save format",
        ));
    }
    let version = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let sequence = u64::from_le_bytes(header[12..20].try_into().unwrap());
    let len = u32::from_le_bytes(header[20..].try_into().unwrap()) as usize;
    if version == 0
        || sequence == 0
        || len > MAX_BYTES
        || file.metadata()?.len() != (HEADER + len + 4) as u64
    {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "invalid save header or length",
        ));
    }
    let mut data = vec![0; len];
    let mut crc = [0; 4];
    file.read_exact(&mut data)?;
    file.read_exact(&mut crc)?;
    if checksum(&header, &data) != crc {
        return Err(Error::new(ErrorKind::InvalidData, "save checksum mismatch"));
    }
    Ok(Save {
        version,
        sequence,
        data,
        recovered: false,
    })
}

#[test]
fn standard_crc32_check_value() {
    assert_eq!(checksum(b"123", b"456789"), 0xcbf4_3926_u32.to_le_bytes());
}

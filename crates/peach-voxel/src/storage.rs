//! Little-endian fixed-size records. The final checksum detects accidental corruption.
use super::{CHUNK_SIZE, CHUNK_VOLUME, Chunk, VoxelWorld};
use glam::IVec3;
use std::io::{self, ErrorKind};

const HEADER: &[u8; 8] = b"PEACHVX1";
const PAGE: &[u8; 8] = b"PEACHPG1";
const RECORD: usize = 12 + CHUNK_VOLUME * 2;
pub(super) const PAGE_SIZE: usize = 8 + RECORD + 4;

pub(super) fn invalid(message: &'static str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}

pub(super) fn validate_key(key: IVec3) -> io::Result<()> {
    if key
        .to_array()
        .iter()
        .any(|axis| axis.checked_mul(CHUNK_SIZE).is_none())
    {
        return Err(invalid("chunk outside i32 cell coordinates"));
    }
    Ok(())
}

fn checksum(data: &[u8]) -> u32 {
    data.iter().fold(0x811c9dc5, |hash, &byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x01000193)
    })
}

fn checked<'a>(data: &'a [u8], magic: &[u8; 8]) -> io::Result<&'a [u8]> {
    let Some((body, sum)) = data.split_last_chunk::<4>() else {
        return Err(invalid("truncated voxel data"));
    };
    if !body.starts_with(magic) {
        return Err(invalid("unknown voxel format or version"));
    }
    if checksum(body) != u32::from_le_bytes(*sum) {
        return Err(invalid("voxel checksum mismatch"));
    }
    Ok(&body[8..])
}

fn append(out: &mut Vec<u8>, key: [i32; 3], chunk: Option<&Chunk>) {
    for axis in key {
        out.extend_from_slice(&axis.to_le_bytes());
    }
    if let Some(chunk) = chunk {
        for block in chunk.blocks.iter() {
            out.extend_from_slice(&block.to_le_bytes());
        }
    } else {
        // An edited-to-air page must survive a return to generated terrain.
        out.resize(out.len() + CHUNK_VOLUME * 2, 0);
    }
}

fn decode(record: &[u8]) -> io::Result<([i32; 3], Chunk)> {
    if record.len() != RECORD {
        return Err(invalid("incorrect voxel record length"));
    }
    let axes = record[..12].as_chunks::<4>().0;
    let key = std::array::from_fn(|i| i32::from_le_bytes(axes[i]));
    validate_key(IVec3::from_array(key))?;
    let mut blocks = Box::new([0; CHUNK_VOLUME]);
    let mut occupied = 0;
    for (block, &bytes) in blocks.iter_mut().zip(record[12..].as_chunks::<2>().0) {
        *block = u16::from_le_bytes(bytes);
        occupied += usize::from(*block != 0);
    }
    Ok((
        key,
        Chunk {
            blocks: blocks.into(),
            occupied,
        },
    ))
}

pub(super) fn encode_page(key: IVec3, chunk: Option<&Chunk>) -> Vec<u8> {
    let mut data = Vec::with_capacity(PAGE_SIZE);
    data.extend_from_slice(PAGE);
    append(&mut data, key.to_array(), chunk);
    data.extend_from_slice(&checksum(&data).to_le_bytes());
    data
}

pub(super) fn decode_page(key: IVec3, data: &[u8]) -> io::Result<Chunk> {
    let (actual, chunk) = decode(checked(data, PAGE)?)?;
    if actual != key.to_array() {
        return Err(invalid("wrong chunk address"));
    }
    Ok(chunk)
}

impl VoxelWorld {
    /// Ordered by signed chunk coordinate. The same state yields identical bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut data = HEADER.to_vec();
        data.extend_from_slice(&self.version.to_le_bytes());
        for (&key, chunk) in &self.chunks {
            append(&mut data, key, Some(chunk));
        }
        data.extend_from_slice(&checksum(&data).to_le_bytes());
        data
    }

    /// Checks the complete snapshot before returning any world data to the caller.
    pub fn from_bytes(data: &[u8]) -> io::Result<Self> {
        let Some((version, records)) = checked(data, HEADER)?.split_first_chunk::<8>() else {
            return Err(invalid("missing voxel revision"));
        };
        let version = u64::from_le_bytes(*version);
        if version == u64::MAX || (version == 0 && !records.is_empty()) {
            return Err(invalid("invalid voxel revision"));
        }
        let (records, tail) = records.as_chunks::<RECORD>();
        if !tail.is_empty() {
            return Err(invalid("truncated voxel record"));
        }
        let mut world = Self {
            version,
            ..Self::default()
        };
        for record in records {
            let (key, chunk) = decode(record)?;
            if chunk.occupied == 0
                || world
                    .chunks
                    .last_key_value()
                    .is_some_and(|(last, _)| last >= &key)
            {
                return Err(invalid("empty, repeated or unordered voxel chunk"));
            }
            world.chunks.insert(key, chunk);
        }
        Ok(world)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_malformed_snapshots_even_with_a_recomputed_checksum() {
        let mut world = VoxelWorld::default();
        world.set(IVec3::ZERO, 3);
        world.set(-IVec3::X, 2);
        let bytes = world.to_bytes();
        for (offset, replacement) in [
            (7, vec![b'2']),
            (8, u64::MAX.to_le_bytes().to_vec()),
            (16, i32::MAX.to_le_bytes().to_vec()),
            (16, vec![0; 12]),
            (28, vec![0; CHUNK_VOLUME * 2]),
        ] {
            let mut bad = bytes[..bytes.len() - 4].to_vec();
            bad[offset..offset + replacement.len()].copy_from_slice(&replacement);
            bad.extend_from_slice(&checksum(&bad).to_le_bytes());
            assert!(VoxelWorld::from_bytes(&bad).is_err());
        }
    }
}

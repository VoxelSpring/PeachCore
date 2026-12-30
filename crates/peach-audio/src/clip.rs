use std::{fs, io, path::Path, sync::Arc};

/// Shared stereo PCM. Mono sources are copied into both channels at decode time.
#[derive(Clone, Debug)]
pub struct Clip {
    pub(crate) frames: Arc<[[i16; 2]]>,
    pub(crate) rate: u32,
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn uint(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

impl Clip {
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::from_wav(&fs::read(path)?)
    }

    /// RIFF WAVE, PCM format 1, mono or stereo, 8 or 16 bits per sample.
    pub fn from_wav(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(invalid("expected a RIFF WAVE header"));
        }
        let size = uint(&bytes[4..]) as usize;
        if size != bytes.len() - 8 {
            return Err(invalid("inconsistent RIFF size"));
        }
        let (mut format, mut data) = (None, None);
        let mut tail = &bytes[12..];
        while !tail.is_empty() {
            let (header, body) = tail
                .split_at_checked(8)
                .ok_or_else(|| invalid("partial chunk header"))?;
            let len = uint(&header[4..]) as usize;
            let (chunk, rest) = body
                .split_at_checked(len)
                .ok_or_else(|| invalid("partial chunk"))?;
            tail = rest
                .get(len % 2..)
                .ok_or_else(|| invalid("missing pad byte"))?;
            match &header[..4] {
                b"fmt " if format.is_none() => format = Some(chunk),
                b"data" if data.is_none() => data = Some(chunk),
                b"fmt " | b"data" => return Err(invalid("duplicate format or data")),
                _ => {}
            }
        }
        let fmt = format
            .filter(|f| f.len() >= 16)
            .ok_or_else(|| invalid("missing PCM format"))?;
        let data = data
            .filter(|d| !d.is_empty())
            .ok_or_else(|| invalid("empty PCM data"))?;
        let channels = u16::from_le_bytes([fmt[2], fmt[3]]);
        let bits = u16::from_le_bytes([fmt[14], fmt[15]]);
        let rate = uint(&fmt[4..]);
        if fmt[..2] != [1, 0]
            || !matches!(channels, 1 | 2)
            || !matches!(bits, 8 | 16)
            || !(1..=384_000).contains(&rate)
        {
            return Err(invalid(
                "unsupported PCM encoding, channels, sample size or rate",
            ));
        }
        let width = bits / 8;
        let stride = width * channels;
        if u16::from_le_bytes([fmt[12], fmt[13]]) != stride
            || uint(&fmt[8..]) != rate * u32::from(stride)
            || !data.len().is_multiple_of(usize::from(stride))
        {
            return Err(invalid("inconsistent PCM block alignment or byte rate"));
        }
        let decode = |sample: &[u8]| {
            if width == 1 {
                (i16::from(sample[0]) - 128) * 256
            } else {
                i16::from_le_bytes([sample[0], sample[1]])
            }
        };
        let right = usize::from(stride - width);
        let frames = data
            .chunks_exact(usize::from(stride))
            .map(|frame| [decode(frame), decode(&frame[right..])])
            .collect();
        Ok(Self { frames, rate })
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }
}

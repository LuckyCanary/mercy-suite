//! Reads WAV files. They come from anywhere, so nothing in them is taken for granted.

use crate::dsp::{Audio, Frame};

const PCM: u16 = 1;
const FLOAT: u16 = 3;
/// The real format follows in the extension.
const EXTENSIBLE: u16 = 0xFFFE;
const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

struct Format {
    kind: u16,
    channels: usize,
    sample_rate: u32,
    /// Bytes per sample.
    width: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn read_format(chunk: &[u8]) -> Option<Format> {
    let kind = match u16_at(chunk, 0)? {
        EXTENSIBLE => u16_at(chunk, 24)?,
        kind => kind,
    };
    Some(Format {
        kind,
        channels: u16_at(chunk, 2)?.into(),
        sample_rate: u32_at(chunk, 4)?,
        width: usize::from(u16_at(chunk, 14)?).div_ceil(8),
    })
}

/// How to read one sample of this format, given exactly its bytes.
fn reader(format: &Format) -> Option<fn(&[u8]) -> f32> {
    /// Whole numbers fill the upper end of 32 bits.
    fn whole(bytes: &[u8]) -> f32 {
        let mut all = [0; 4];
        all[4 - bytes.len()..].copy_from_slice(bytes);
        i32::from_le_bytes(all) as f32 / 2f32.powi(31)
    }
    match (format.kind, format.width) {
        // Only these have no sign.
        (PCM, 1) => Some(|bytes| (f32::from(bytes[0]) - 128.0) / 128.0),
        (PCM, 2..=4) => Some(whole),
        (FLOAT, 4) => Some(|bytes| bytes.try_into().map_or(0.0, f32::from_le_bytes)),
        (FLOAT, 8) => Some(|bytes| bytes.try_into().map_or(0.0, f64::from_le_bytes) as f32),
        _ => None,
    }
}

/// The first two channels, or one for both sides.
pub fn read(bytes: &[u8]) -> Result<Audio, String> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a WAV file".to_owned());
    }
    let mut format = None;
    let mut rest = &bytes[12..];
    while let (Some(name), Some(size)) = (rest.get(..4), u32_at(rest, 4)) {
        let body = &rest[8..];
        // A recording that was cut off promises more than there is.
        let chunk = &body[..body.len().min(size as usize)];
        match name {
            b"fmt " => format = read_format(chunk),
            b"data" => {
                let format = format.ok_or("a damaged WAV file")?;
                return read_samples(&format, chunk);
            }
            _ => {}
        }
        // Chunks start at even places.
        rest = body.get(chunk.len() + chunk.len() % 2..).unwrap_or_default();
    }
    Err("a WAV file without sound".to_owned())
}

fn read_samples(format: &Format, bytes: &[u8]) -> Result<Audio, String> {
    let sample = reader(format).ok_or("a WAV file of an unknown format")?;
    if format.channels == 0 || !RATES.contains(&format.sample_rate) {
        return Err("a damaged WAV file".to_owned());
    }
    let (width, right) = (format.width, format.channels.min(2) - 1);
    let frames: Vec<Frame> = bytes
        .chunks_exact(format.channels * width)
        .map(|frame| [0, right].map(|channel| sample(&frame[channel * width..][..width])))
        .collect();
    if frames.iter().flatten().any(|sample| !sample.is_finite()) {
        return Err("a damaged WAV file".to_owned());
    }
    Ok(Audio { sample_rate: format.sample_rate as f32, frames })
}

/// A stereo WAV file of 32-bit floats, which clip nothing.
pub fn write(sample_rate: u32, frames: &[Frame]) -> Vec<u8> {
    let size = (8 * frames.len()) as u32;
    let mut bytes = Vec::with_capacity(44 + 8 * frames.len());
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(FLOAT.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(sample_rate.to_le_bytes());
    bytes.extend((8 * sample_rate).to_le_bytes());
    bytes.extend(8u16.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    bytes.extend(frames.iter().flatten().flat_map(|sample| sample.to_le_bytes()));
    bytes
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A WAV file with these samples, given as the bytes of all channels in turn.
    pub fn file(kind: u16, bits: u16, channels: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let align = channels * bits / 8;
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        for value in [kind, channels] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * u32::from(align)).to_le_bytes());
        bytes.extend(align.to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        // A chunk of an odd length, which is padded.
        bytes.extend(b"note\x03\0\0\0abc\0data");
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
        bytes
    }

    pub fn mono(rate: u32, samples: &[f32]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        file(FLOAT, 32, 1, rate, &data)
    }

    pub fn stereo(rate: u32, [left, right]: [&[f32]; 2]) -> Vec<u8> {
        let frames = left.iter().zip(right);
        let data: Vec<u8> =
            frames.flat_map(|(left, right)| [left, right]).flat_map(|x| x.to_le_bytes()).collect();
        file(FLOAT, 32, 2, rate, &data)
    }

    #[test]
    fn reads_what_it_writes() {
        let frames = vec![[0.5, -0.25], [1.5, 0.0], [-0.125, 0.75]];
        let audio = read(&write(44_100, &frames)).unwrap();
        assert_eq!((audio.sample_rate, audio.frames), (44_100.0, frames));
    }

    #[test]
    fn reads_every_common_format() {
        let wanted = [0.5f32, -0.25, 0.75, -1.0];
        let whole = |bytes: usize| -> Vec<u8> {
            let bits = wanted.map(|x| (f64::from(x) * 2f64.powi(31)) as i32);
            bits.iter().flat_map(|x| x.to_le_bytes()[4 - bytes..].to_vec()).collect()
        };
        let eight = wanted.map(|x| (x * 128.0 + 128.0) as u8);
        let float: Vec<u8> = wanted.iter().flat_map(|x| x.to_le_bytes()).collect();
        let double: Vec<u8> = wanted.iter().flat_map(|x| f64::from(*x).to_le_bytes()).collect();
        for (kind, bits, data) in [
            (PCM, 8, eight.to_vec()),
            (PCM, 16, whole(2)),
            (PCM, 24, whole(3)),
            (PCM, 32, whole(4)),
            (FLOAT, 32, float.clone()),
            (FLOAT, 64, double),
        ] {
            let mono = read(&file(kind, bits, 1, 44_100, &data)).unwrap();
            assert_eq!(mono.frames, wanted.map(|x| [x, x]), "{bits} bits of kind {kind}");
            let stereo = read(&file(kind, bits, 2, 96_000, &data)).unwrap();
            assert_eq!(stereo.frames, [[0.5, -0.25], [0.75, -1.0]]);
            assert_eq!(stereo.sample_rate, 96_000.0);
        }
        // The long form of the format, as many programs write it for 24 bits and for float.
        let plain = file(FLOAT, 32, 1, 48_000, &float);
        let mut long = plain[..16].to_vec();
        long.extend(40u32.to_le_bytes());
        long.extend(EXTENSIBLE.to_le_bytes());
        long.extend(&plain[22..36]);
        long.extend([22, 0, 32, 0, 0, 0, 0, 0, FLOAT as u8, 0]);
        long.extend([0; 14]);
        long.extend(&plain[36..]);
        assert_eq!(read(&long).unwrap().frames, wanted.map(|x| [x, x]));
    }

    #[test]
    fn damaged_files_are_refused_without_a_panic() {
        let good = file(PCM, 24, 2, 48_000, &[7; 60]);
        assert!(read(&good).is_ok());
        for length in 0..good.len() {
            let _ = read(&good[..length]);
        }
        for at in 0..good.len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[at] = value;
                let _ = read(&bad);
            }
        }
        for (rate, channels, bits) in [(0, 1, 16), (48_000, 0, 16), (48_000, 1, 0), (48_000, 1, 40)]
        {
            assert!(read(&file(PCM, bits, channels, rate, &[1; 40])).is_err());
        }
        assert!(read(&mono(48_000, &[0.1, f32::NAN])).is_err());
    }
}

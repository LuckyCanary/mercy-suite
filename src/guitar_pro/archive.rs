//! Finds a file inside the two kinds of archives: a zip in versions 7 and 8, and in version 6 a
//! small file system with its own compression.

/// No score is anywhere near this large, but a hostile file could unpack to any size.
const LARGEST: usize = 256 << 20;
const DAMAGED: &str = "The archive of this file is damaged.";

fn number(bytes: &[u8], at: usize, size: usize) -> Result<usize, String> {
    let field = at.checked_add(size).and_then(|end| bytes.get(at..end)).ok_or(DAMAGED)?;
    Ok(field.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
}

/// The file of a zip whose path ends like this.
pub fn unzip(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let end = bytes.windows(4).rposition(|four| four == b"PK\x05\x06").ok_or(DAMAGED)?;
    let mut at = number(bytes, end + 16, 4)?;
    for _ in 0..number(bytes, end + 10, 2)? {
        if number(bytes, at, 4)? != 0x0201_4b50 {
            return Err(DAMAGED.to_owned());
        }
        let length = number(bytes, at + 28, 2)?;
        if bytes.get(at + 46..at + 46 + length).ok_or(DAMAGED)?.ends_with(name.as_bytes()) {
            return unpack(bytes, at);
        }
        at += 46 + length + number(bytes, at + 30, 2)? + number(bytes, at + 32, 2)?;
    }
    Err("There is no score in this file.".to_owned())
}

/// The file of an entry in the zip's list.
fn unpack(bytes: &[u8], entry: usize) -> Result<Vec<u8>, String> {
    let (packed, place) = (number(bytes, entry + 20, 4)?, number(bytes, entry + 42, 4)?);
    let from = place + 30 + number(bytes, place + 26, 2)? + number(bytes, place + 28, 2)?;
    let data = bytes.get(from..from + packed).ok_or(DAMAGED)?;
    match number(bytes, entry + 10, 2)? {
        0 => Ok(data.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, LARGEST)
            .map_err(|_| DAMAGED.to_owned()),
        _ => Err("This file is packed in a way that isn't known.".to_owned()),
    }
}

/// The file of a version 6 archive with this name.
pub fn from_gpx(bytes: &[u8], name: &str) -> Result<Vec<u8>, String> {
    const SECTOR: usize = 0x1000;
    let unpacked;
    let mut disk = bytes;
    if bytes.starts_with(b"BCFZ") {
        unpacked = expand(bytes.get(8..).ok_or(DAMAGED)?, number(bytes, 4, 4)?);
        disk = &unpacked;
    }
    // Sectors are counted from behind the name of the format.
    let disk = disk.strip_prefix(b"BCFS").ok_or(DAMAGED)?;
    let files = (SECTOR..disk.len().saturating_sub(0x98)).step_by(SECTOR);
    for file in files.filter(|at| disk[*at..*at + 4] == [2, 0, 0, 0]) {
        let field = &disk[file + 4..file + 4 + 127];
        if field.split(|byte| *byte == 0).next() != Some(name.as_bytes()) {
            continue;
        }
        let mut found = Vec::new();
        let size = number(disk, file + 0x8c, 4)?;
        let mut pointer = file + 0x94;
        while found.len() < size.min(LARGEST) {
            let from = number(disk, pointer, 4)?.saturating_mul(SECTOR);
            let sector =
                disk.get(from..).filter(|rest| from > 0 && !rest.is_empty()).ok_or(DAMAGED)?;
            found.extend(&sector[..sector.len().min(SECTOR)]);
            pointer += 4;
        }
        found.truncate(size);
        return Ok(found);
    }
    Err("There is no score in this file.".to_owned())
}

struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Bits<'_> {
    fn next(&mut self) -> Option<usize> {
        let byte = *self.bytes.get(self.at / 8)?;
        let bit = byte >> (7 - self.at % 8) & 1;
        self.at += 1;
        Some(usize::from(bit))
    }

    /// From the highest bit.
    fn number(&mut self, bits: usize) -> Option<usize> {
        (0..bits).try_fold(0, |sum, _| Some(sum << 1 | self.next()?))
    }

    /// From the lowest bit.
    fn backwards(&mut self, bits: usize) -> Option<usize> {
        (0..bits).try_fold(0, |sum, bit| Some(sum | self.next()? << bit))
    }
}

/// Undoes version 6's compression, as far as the data goes: single bytes, and copies of what came
/// before.
fn expand(bytes: &[u8], size: usize) -> Vec<u8> {
    let size = size.min(LARGEST);
    let (mut bits, mut out) = (Bits { bytes, at: 0 }, Vec::new());
    while out.len() < size && expand_one(&mut bits, &mut out).is_some() {}
    out
}

fn expand_one(bits: &mut Bits, out: &mut Vec<u8>) -> Option<()> {
    if bits.next()? == 1 {
        let width = bits.number(4)?;
        let (back, count) = (bits.backwards(width)?, bits.backwards(width)?);
        let from = out.len().checked_sub(back)?;
        out.extend_from_within(from..from + count.min(back));
    } else {
        for _ in 0..bits.backwards(2)? {
            out.push(bits.number(8)? as u8);
        }
    }
    Some(())
}

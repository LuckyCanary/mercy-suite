//! Numbers and texts out of the older files, which end with an error instead of a panic.

pub struct Bytes<'a> {
    all: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    pub fn new(all: &'a [u8]) -> Self {
        Self { all, at: 0 }
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let rest = &self.all[self.at..];
        let taken = rest.get(..count).ok_or("The file ends too early. It may be damaged.")?;
        self.at += count;
        Ok(taken)
    }

    pub fn skip(&mut self, count: usize) -> Result<(), String> {
        self.take(count).map(|_| ())
    }

    pub fn is_at_end(&self) -> bool {
        self.at == self.all.len()
    }

    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    pub fn i8(&mut self) -> Result<i32, String> {
        Ok(i32::from(self.u8()? as i8))
    }

    pub fn i32(&mut self) -> Result<i32, String> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// A number of things of which there can't be more than `most`.
    pub fn count(&mut self, most: usize) -> Result<usize, String> {
        let count = usize::try_from(self.i32()?).ok().filter(|count| *count <= most);
        count.ok_or_else(|| "This file is damaged, or no Guitar Pro file.".to_owned())
    }

    /// A text in a field of `size` bytes, after a byte with its length. Without a size the field is
    /// as long as the text.
    pub fn short_text(&mut self, size: usize) -> Result<String, String> {
        let length = usize::from(self.u8()?);
        let field = self.take(if size > 0 { size } else { length })?;
        Ok(decode(&field[..length.min(field.len())]))
    }

    /// The same after a number with the size of it all.
    pub fn text(&mut self) -> Result<String, String> {
        let size = self.i32()?.saturating_sub(1).max(0);
        self.short_text(size as usize)
    }

    pub fn skip_long_text(&mut self) -> Result<(), String> {
        let size = self.i32()?.max(0);
        self.skip(size as usize)
    }
}

/// Texts are in the code page of Windows, unless they happen to be valid UTF-8.
fn decode(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
    ];
    let one = |byte: &u8| match byte {
        0x80..=0x9f => HIGH[usize::from(byte - 0x80)],
        _ => char::from(*byte),
    };
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(one).collect(),
    }
}

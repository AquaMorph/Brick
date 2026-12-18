//! What the X-sheet's fuzz target (B12) reads its edits with.

/// Reads fuzz input a piece at a time, as zeros once it runs out.
pub struct Bytes<'a>(pub &'a [u8]);

impl Bytes<'_> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn u8(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes([self.u8(), self.u8(), self.u8(), self.u8()])
    }

    pub fn bool(&mut self) -> bool {
        self.u8() & 1 == 1
    }

    /// A row index: mostly near the top of a sheet, sometimes near the
    /// largest frame number, where frame numbers overflow.
    pub fn index(&mut self) -> usize {
        let flag = self.u8();
        let offset = usize::from(self.u16());
        if flag & 0x80 == 0 {
            offset
        } else {
            (u32::MAX as usize).saturating_sub(offset)
        }
    }

    /// Text of up to 255 bytes.
    pub fn text(&mut self) -> String {
        let len = usize::from(self.u8()).min(self.0.len());
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        String::from_utf8_lossy(text).into_owned()
    }
}

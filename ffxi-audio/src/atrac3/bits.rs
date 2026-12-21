//! Bit reading and canonical Huffman decoding for one channel unit.

use super::UnitError;

/// Reads bits most-significant first from a byte slice.
pub(super) struct BitReader<'a> {
    bytes: &'a [u8],
    bit: usize,
}

impl<'a> BitReader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, bit: 0 }
    }

    pub(super) fn read(&mut self, count: u32) -> Result<u32, UnitError> {
        let mut value = 0u32;
        let mut left = count;
        while left > 0 {
            let byte = *self
                .bytes
                .get(self.bit / 8)
                .ok_or(UnitError("bitstream overrun"))?;
            let free = 8 - (self.bit % 8) as u32;
            let take = free.min(left);
            let bits = (u32::from(byte) >> (free - take)) & ((1 << take) - 1);
            value = (value << take) | bits;
            self.bit += take as usize;
            left -= take;
        }
        Ok(value)
    }

    /// Reads a two's-complement value of `count` bits.
    pub(super) fn read_signed(&mut self, count: u32) -> Result<i32, UnitError> {
        let raw = self.read(count)?;
        let shift = 32 - count;
        Ok(((raw << shift) as i32) >> shift)
    }

    pub(super) fn read_bit(&mut self) -> Result<u32, UnitError> {
        let byte = *self
            .bytes
            .get(self.bit / 8)
            .ok_or(UnitError("bitstream overrun"))?;
        let value = (byte >> (7 - self.bit % 8)) & 1;
        self.bit += 1;
        Ok(u32::from(value))
    }
}

/// A canonical Huffman code built from per-symbol code lengths.
///
/// Codes of one length are consecutive integers in symbol order. Each length
/// starts at twice the code after the last code of the previous length.
pub(super) struct Huffman {
    /// Number of codes of each length, index 0 unused.
    counts: [u16; 9],
    /// Symbols sorted by code length, then by symbol.
    symbols: Vec<u8>,
}

impl Huffman {
    pub(super) fn from_lengths(lengths: &[u8]) -> Self {
        let mut counts = [0u16; 9];
        for &len in lengths {
            counts[usize::from(len)] += 1;
        }
        let mut symbols: Vec<u8> = (0..lengths.len() as u8).collect();
        symbols.sort_by_key(|&s| lengths[usize::from(s)]);
        Self { counts, symbols }
    }

    pub(super) fn decode(&self, reader: &mut BitReader<'_>) -> Result<usize, UnitError> {
        let mut code = 0u32;
        let mut first = 0u32;
        let mut offset = 0usize;
        for &count in &self.counts[1..] {
            code |= reader.read_bit()?;
            let count = u32::from(count);
            if code - first < count {
                return Ok(usize::from(self.symbols[offset + (code - first) as usize]));
            }
            offset += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(UnitError("invalid Huffman code"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bits_msb_first() {
        let mut r = BitReader::new(&[0b1010_0011, 0xFF]);
        assert_eq!(r.read(6).unwrap(), 0b101000);
        assert_eq!(r.read(4).unwrap(), 0b1111);
        assert_eq!(r.read_signed(3).unwrap(), -1);
        assert!(r.read(4).is_err());
    }

    #[test]
    fn decodes_canonical_codes() {
        // Lengths [2, 3, 3, 4, 4, ...] give 00, 010, 011, 1000, 1001, ...
        let h = Huffman::from_lengths(&[2, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 6, 6, 4, 4]);
        // 00 | 011 | 1100 | 111111 -> symbols 0, 2, 13, 12
        let bytes = [0b0001_1110, 0b0111_1110];
        let mut r = BitReader::new(&bytes);
        let got: Vec<usize> = (0..4).map(|_| h.decode(&mut r).unwrap()).collect();
        assert_eq!(got, vec![0, 2, 13, 12]);
    }
}

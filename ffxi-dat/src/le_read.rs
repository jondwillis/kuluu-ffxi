//! Bounds-checked little-endian reads shared by the DAT parsers.

pub(crate) fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let w = bytes.get(off..off.checked_add(size_of::<u16>())?)?;
    Some(u16::from_le_bytes([w[0], w[1]]))
}

pub(crate) fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let w = bytes.get(off..off.checked_add(size_of::<u32>())?)?;
    Some(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

/// Reads `N` bytes at `off`, taking 0 for each byte past the end, so a partly present word
/// returns its present low bytes.
fn zero_filled<const N: usize>(bytes: &[u8], off: usize) -> [u8; N] {
    std::array::from_fn(|i| bytes.get(off + i).copied().unwrap_or(0))
}

pub(crate) fn read_u16_le_zero_fill(bytes: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(zero_filled(bytes, off))
}

pub(crate) fn read_u32_le_zero_fill(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(zero_filled(bytes, off))
}

pub(crate) fn read_i32_le_zero_fill(bytes: &[u8], off: usize) -> i32 {
    i32::from_le_bytes(zero_filled(bytes, off))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_little_endian_and_rejects_short_input() {
        let b = [0x01, 0x02, 0x03, 0x04, 0x05];
        assert_eq!(read_u16_le(&b, 1), Some(0x0302));
        assert_eq!(read_u32_le(&b, 1), Some(0x0504_0302));
        assert_eq!(read_u32_le(&b, 2), None);
        assert_eq!(read_u16_le(&b, 5), None);
        assert_eq!(read_u16_le(&b, usize::MAX), None);
    }

    #[test]
    fn zero_fill_keeps_the_present_low_bytes() {
        let b = [0x01, 0x02, 0x03];
        assert_eq!(read_u32_le_zero_fill(&b, 1), 0x0302);
        assert_eq!(read_u16_le_zero_fill(&b, 2), 0x0003);
        assert_eq!(read_i32_le_zero_fill(&b, 3), 0);
    }
}

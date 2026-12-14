//! Bounds-checked little-endian reads shared by the DAT parsers.

pub(crate) fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let w = bytes.get(off..off.checked_add(size_of::<u16>())?)?;
    Some(u16::from_le_bytes([w[0], w[1]]))
}

pub(crate) fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let w = bytes.get(off..off.checked_add(size_of::<u32>())?)?;
    Some(u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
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
}

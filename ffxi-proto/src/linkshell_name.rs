//! Six-bit names shared by linkshell item data and Check replies.

pub const PACKED_LEN: usize = 16;

pub fn decode(packed: &[u8]) -> String {
    decode_present(packed).unwrap_or_default()
}

pub(crate) fn decode_present(packed: &[u8]) -> Option<String> {
    if packed.first().copied().unwrap_or(0) == 0 {
        return None;
    }
    let mut name = String::new();
    for index in 0..(packed.len().min(15) * 8 / 6) {
        let bit = index * 6;
        let byte = bit / 8;
        let shift = bit % 8;
        let pair = u16::from_be_bytes([packed[byte], packed.get(byte + 1).copied().unwrap_or(0)]);
        let code = ((pair >> (10 - shift)) & 63) as u8;
        match code {
            0..=26 => name.push(char::from(code + 96)),
            27..=52 => name.push(char::from(code + 38)),
            62 => name.push(' '),
            _ => break,
        }
    }
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_alphabet_and_limits() {
        // Three complete codes: a, space and backtick, followed by an end code.
        assert_eq!(decode(&[0x07, 0xe0, 0x3f]), "a `");
        for end in (53..=61).chain([63]) {
            assert_eq!(decode(&[0x04 | (end >> 4), end << 4]), "a");
        }
        assert_eq!(decode(&[0x55; PACKED_LEN]), "u".repeat(20));
        assert_eq!(decode(&[0, 0xff]), "");
        assert_eq!(decode(&[]), "");
    }
}

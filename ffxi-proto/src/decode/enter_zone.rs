use super::DecodeError;

/// The zones the character has visited, from the head of s2c 0x008
/// ENTERZONE. One bit per zone id, least significant bit first within each
/// byte: zone `n` is bit `n % 8` of byte `n / 8`. The Search area list counts
/// and lists a region's zones by this set.
///
/// The layout comes from a Kuluu client logged in as a character whose stored
/// zone bytes were known: the sub-packet body held them verbatim at offset
/// 0, 38 bytes in a 48-byte body (docs/search-region-table-observations-20261201.json).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisitedZones {
    bits: [u8; Self::LEN],
}

impl VisitedZones {
    /// Bytes of the set: 304 zone ids.
    pub const LEN: usize = 38;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let head = body
            .get(..Self::LEN)
            .ok_or(DecodeError::Truncated(Self::LEN, body.len()))?;
        Ok(Self {
            bits: head.try_into().expect("slice of LEN bytes"),
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bits
    }

    /// True when `zone` is in the set. An id past the set is not visited.
    pub fn contains(&self, zone: u16) -> bool {
        self.bits
            .get(usize::from(zone) / 8)
            .is_some_and(|byte| byte >> (zone % 8) & 1 == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_run_least_significant_first_per_byte() {
        let mut body = vec![0u8; 48];
        body[0] = 0b0001_0100;
        body[28] = 0b0111_0000;
        let zones = VisitedZones::decode(&body).unwrap();
        assert!(zones.contains(2) && zones.contains(4));
        assert!(!zones.contains(3));
        assert!(zones.contains(228) && zones.contains(229) && zones.contains(230));
        assert!(!zones.contains(231));
        assert!(!zones.contains(400), "past the set");
    }

    #[test]
    fn a_body_shorter_than_the_set_is_refused() {
        assert!(matches!(
            VisitedZones::decode(&[0; 37]),
            Err(DecodeError::Truncated(38, 37))
        ));
    }
}

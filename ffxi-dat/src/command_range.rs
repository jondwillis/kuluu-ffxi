//! The client's distance table, which a spell or command record indexes for the
//! range it puts on a sub-target cursor
//! (docs/sub-target-range-colour-research-implement-d433-w345-20261228.md).

/// Yalms by range code (`FFXiMain.dll` 30261102_0 VA 0x103654A8).
const RANGE_YALMS: [u8; 16] = [0, 1, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 20, 25, 30, 255];

/// The range of a record's code. A code past the table has none.
pub fn range_code_yalms(code: u8) -> Option<u8> {
    RANGE_YALMS.get(usize::from(code)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_code_indexes_the_distance_table() {
        assert_eq!(range_code_yalms(2), Some(3));
        assert_eq!(range_code_yalms(11), Some(16));
        assert_eq!(range_code_yalms(12), Some(20));
        assert_eq!(range_code_yalms(15), Some(255));
        assert_eq!(range_code_yalms(16), None);
    }
}

use super::DecodeError;
use crate::s2c_layout::combine_ans as lsb;

/// Slots of a synthesis grid: the materials of one request and one result.
pub const SYNTHESIS_SLOTS: usize = 8;

/// The crafter's synthesis result, s2c 0x06F
/// (vendor/server/src/map/packets/s2c/0x06f_combine_ans.h). The result code
/// is kept as received; docs/synthesis-observations.md lists the observed
/// codes and their lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombineAnswer {
    pub result: u8,
    /// The HQ tier of a success: 0 for NQ.
    pub grade: i8,
    pub count: u8,
    pub item_no: u16,
    /// The item id of each material lost to a break, 0 elsewhere.
    pub broken: [u16; SYNTHESIS_SLOTS],
    pub crystal: u16,
    /// The item id in each material slot of the request, 0 for an empty slot.
    pub materials: [u16; SYNTHESIS_SLOTS],
}

impl CombineAnswer {
    pub(crate) const RESULT_OFFSET: usize = 0;
    pub(crate) const GRADE_OFFSET: usize = 1;
    pub(crate) const COUNT_OFFSET: usize = 2;
    pub(crate) const ITEM_OFFSET: usize = 4;
    pub(crate) const BREAK_OFFSET: usize = 6;
    pub(crate) const CRYSTAL_OFFSET: usize = 30;
    pub(crate) const MATERIAL_OFFSET: usize = 32;
    /// The body ends after the materials; the trailing padding is optional.
    const MIN_BODY: usize = Self::MATERIAL_OFFSET + 2 * SYNTHESIS_SLOTS;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::MIN_BODY {
            return Err(DecodeError::Truncated(Self::MIN_BODY, body.len()));
        }
        let rd16 = |o: usize| u16::from_le_bytes([body[o], body[o + 1]]);
        Ok(Self {
            result: body[Self::RESULT_OFFSET],
            grade: body[Self::GRADE_OFFSET] as i8,
            count: body[Self::COUNT_OFFSET],
            item_no: rd16(Self::ITEM_OFFSET),
            broken: std::array::from_fn(|i| rd16(Self::BREAK_OFFSET + 2 * i)),
            crystal: rd16(Self::CRYSTAL_OFFSET),
            materials: std::array::from_fn(|i| rd16(Self::MATERIAL_OFFSET + 2 * i)),
        })
    }
}

pin_s2c_offset!(
    CombineAnswer::RESULT_OFFSET,
    lsb::RESULT,
    "GP_SERV_COMMAND_COMBINE_ANS.Result"
);
pin_s2c_offset!(
    CombineAnswer::GRADE_OFFSET,
    lsb::GRADE,
    "GP_SERV_COMMAND_COMBINE_ANS.Grade"
);
pin_s2c_offset!(
    CombineAnswer::COUNT_OFFSET,
    lsb::COUNT,
    "GP_SERV_COMMAND_COMBINE_ANS.Count"
);
pin_s2c_offset!(
    CombineAnswer::ITEM_OFFSET,
    lsb::ITEM_NO,
    "GP_SERV_COMMAND_COMBINE_ANS.ItemNo"
);
pin_s2c_offset!(
    CombineAnswer::BREAK_OFFSET,
    lsb::BREAK_NO,
    "GP_SERV_COMMAND_COMBINE_ANS.BreakNo"
);
pin_s2c_offset!(
    CombineAnswer::CRYSTAL_OFFSET,
    lsb::CRYSTAL_NO,
    "GP_SERV_COMMAND_COMBINE_ANS.CrystalNo"
);
pin_s2c_offset!(
    CombineAnswer::MATERIAL_OFFSET,
    lsb::MATERIAL_NO,
    "GP_SERV_COMMAND_COMBINE_ANS.MaterialNo"
);
pin_s2c_offset!(
    SYNTHESIS_SLOTS,
    lsb::MATERIAL_NO_COUNT,
    "GP_SERV_COMMAND_COMBINE_ANS.MaterialNo count"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_break_with_its_recipe() {
        let mut body = [0u8; 52];
        body[0] = 1;
        body[4..6].copy_from_slice(&0x0001_u16.to_le_bytes());
        body[6..8].copy_from_slice(&688_u16.to_le_bytes());
        body[30..32].copy_from_slice(&4098_u16.to_le_bytes());
        body[32..34].copy_from_slice(&688_u16.to_le_bytes());
        let answer = CombineAnswer::decode(&body).unwrap();
        assert_eq!(answer.result, 1);
        assert_eq!(answer.broken[0], 688);
        assert_eq!(answer.broken[1], 0);
        assert_eq!(answer.crystal, 4098);
        assert_eq!(answer.materials[0], 688);
        assert_eq!(answer.materials[1..], [0; 7]);
    }

    #[test]
    fn decodes_an_hq_success() {
        let mut body = [0u8; 48];
        body[1] = 1;
        body[2] = 2;
        body[4..6].copy_from_slice(&705_u16.to_le_bytes());
        let answer = CombineAnswer::decode(&body).unwrap();
        assert_eq!((answer.result, answer.grade, answer.count), (0, 1, 2));
        assert_eq!(answer.item_no, 705);
        assert!(CombineAnswer::decode(&body[..47]).is_err());
    }
}

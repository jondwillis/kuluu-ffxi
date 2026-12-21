use super::DecodeError;
use crate::s2c_layout::{combine_ans as lsb, combine_inf as lsb_inf, effect as lsb_eff};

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

/// Another player's synthesis result, s2c 0x070
/// (vendor/server/src/map/packets/s2c/0x070_combine_inf.h). The leading
/// fields repeat [`CombineAnswer`]; the crafter's identity follows the broken
/// materials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombineInfo {
    pub result: u8,
    /// The HQ tier of a success: 0 for NQ.
    pub grade: i8,
    pub count: u8,
    pub item_no: u16,
    /// The item id of each material lost to a break, 0 elsewhere.
    pub broken: [u16; SYNTHESIS_SLOTS],
    pub crafter_id: u16,
    pub crafter_name: String,
}

impl CombineInfo {
    pub(crate) const RESULT_OFFSET: usize = 0;
    pub(crate) const GRADE_OFFSET: usize = 1;
    pub(crate) const COUNT_OFFSET: usize = 2;
    pub(crate) const ITEM_OFFSET: usize = 4;
    pub(crate) const BREAK_OFFSET: usize = 6;
    pub(crate) const UNIQUE_OFFSET: usize = 22;
    pub(crate) const NAME_OFFSET: usize = 26;
    pub(crate) const NAME_LEN: usize = 16;
    const MIN_BODY: usize = Self::NAME_OFFSET + Self::NAME_LEN;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::MIN_BODY {
            return Err(DecodeError::Truncated(Self::MIN_BODY, body.len()));
        }
        let name = &body[Self::NAME_OFFSET..Self::NAME_OFFSET + Self::NAME_LEN];
        let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        Ok(Self {
            result: body[Self::RESULT_OFFSET],
            grade: body[Self::GRADE_OFFSET] as i8,
            count: body[Self::COUNT_OFFSET],
            item_no: u16::from_le_bytes([body[Self::ITEM_OFFSET], body[Self::ITEM_OFFSET + 1]]),
            broken: std::array::from_fn(|i| {
                let at = Self::BREAK_OFFSET + 2 * i;
                u16::from_le_bytes([body[at], body[at + 1]])
            }),
            crafter_id: u16::from_le_bytes([
                body[Self::UNIQUE_OFFSET],
                body[Self::UNIQUE_OFFSET + 1],
            ]),
            crafter_name: String::from_utf8_lossy(&name[..end]).into_owned(),
        })
    }
}

pin_s2c_offset!(
    CombineInfo::RESULT_OFFSET,
    lsb_inf::RESULT,
    "GP_SERV_COMMAND_COMBINE_INF.Result"
);
pin_s2c_offset!(
    CombineInfo::GRADE_OFFSET,
    lsb_inf::GRADE,
    "GP_SERV_COMMAND_COMBINE_INF.Grade"
);
pin_s2c_offset!(
    CombineInfo::COUNT_OFFSET,
    lsb_inf::COUNT,
    "GP_SERV_COMMAND_COMBINE_INF.Count"
);
pin_s2c_offset!(
    CombineInfo::ITEM_OFFSET,
    lsb_inf::ITEM_NO,
    "GP_SERV_COMMAND_COMBINE_INF.ItemNo"
);
pin_s2c_offset!(
    CombineInfo::UNIQUE_OFFSET,
    lsb_inf::UNIQUE_NO,
    "GP_SERV_COMMAND_COMBINE_INF.UniqueNo"
);
pin_s2c_offset!(
    CombineInfo::NAME_OFFSET,
    lsb_inf::NAME,
    "GP_SERV_COMMAND_COMBINE_INF.name"
);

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

/// The crafter's element effect, s2c 0x030
/// (vendor/server/src/map/packets/s2c/0x030_effect.h). The server sends it to
/// the crafter and to the players near them when it accepts a request, about
/// 16 s before the result. `effect` names the element (0x10 Water .. 0x17
/// Dark) and `kind` the result the server already drew: 0 failure, 1 NQ,
/// 2 and up an HQ tier. `status` is the animation byte the crafter takes
/// (docs/synthesis-effect-spec-20261221.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SynthesisEffect {
    pub unique_no: u32,
    pub act_index: u16,
    pub effect: i16,
    pub kind: i8,
    pub status: i8,
    /// Frames the reference waits before it ends the effect; 0 waits for the
    /// animation byte to change.
    pub timer: u16,
}

impl SynthesisEffect {
    pub(crate) const UNIQUE_NO_OFFSET: usize = 0;
    pub(crate) const ACT_INDEX_OFFSET: usize = 4;
    pub(crate) const EFFECT_OFFSET: usize = 6;
    pub(crate) const KIND_OFFSET: usize = 8;
    pub(crate) const STATUS_OFFSET: usize = 9;
    pub(crate) const TIMER_OFFSET: usize = 10;
    pub(crate) const SIZE: usize = 12;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let rd16 = |o: usize| u16::from_le_bytes([body[o], body[o + 1]]);
        Ok(Self {
            unique_no: u32::from_le_bytes(body[..4].try_into().unwrap()),
            act_index: rd16(Self::ACT_INDEX_OFFSET),
            effect: rd16(Self::EFFECT_OFFSET) as i16,
            kind: body[Self::KIND_OFFSET] as i8,
            status: body[Self::STATUS_OFFSET] as i8,
            timer: rd16(Self::TIMER_OFFSET),
        })
    }
}

pin_s2c_offset!(
    SynthesisEffect::UNIQUE_NO_OFFSET,
    lsb_eff::UNIQUE_NO,
    "GP_SERV_COMMAND_EFFECT.UniqueNo"
);
pin_s2c_offset!(
    SynthesisEffect::ACT_INDEX_OFFSET,
    lsb_eff::ACT_INDEX,
    "GP_SERV_COMMAND_EFFECT.ActIndex"
);
pin_s2c_offset!(
    SynthesisEffect::EFFECT_OFFSET,
    lsb_eff::EFFECT_NUM,
    "GP_SERV_COMMAND_EFFECT.EffectNum"
);
pin_s2c_offset!(
    SynthesisEffect::KIND_OFFSET,
    lsb_eff::TYPE,
    "GP_SERV_COMMAND_EFFECT.Type"
);
pin_s2c_offset!(
    SynthesisEffect::STATUS_OFFSET,
    lsb_eff::STATUS,
    "GP_SERV_COMMAND_EFFECT.Status"
);
pin_s2c_offset!(
    SynthesisEffect::TIMER_OFFSET,
    lsb_eff::TIMER,
    "GP_SERV_COMMAND_EFFECT.Timer"
);
pin_s2c_offset!(
    SynthesisEffect::SIZE,
    lsb_eff::SIZE,
    "GP_SERV_COMMAND_EFFECT.PacketData size"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_wind_effect_from_the_server_packet() {
        // The 0x030 body LSB sends for a Wind synthesis that ends in an NQ product:
        // unique id 0x01000123, index 0x0145, effect 0x11, type 1, status 44.
        let body = [0x23, 0x01, 0x00, 0x01, 0x45, 0x01, 0x11, 0x00, 1, 44, 0, 0];
        let fx = SynthesisEffect::decode(&body).unwrap();
        assert_eq!(fx.unique_no, 0x0100_0123);
        assert_eq!(fx.act_index, 0x0145);
        assert_eq!((fx.effect, fx.kind, fx.status, fx.timer), (0x11, 1, 44, 0));
        assert_eq!(fx.status as u8, crate::decode::animation::SYNTH);
        assert!(SynthesisEffect::decode(&body[..11]).is_err());
    }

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
    fn decodes_another_players_result() {
        let mut body = [0u8; 44];
        body[0] = 0x0C;
        body[2] = 1;
        body[4..6].copy_from_slice(&649_u16.to_le_bytes());
        body[22..24].copy_from_slice(&0x0401_u16.to_le_bytes());
        body[26..26 + 9].copy_from_slice(b"Surveyref");
        let info = CombineInfo::decode(&body).unwrap();
        assert_eq!((info.result, info.grade, info.count), (0x0C, 0, 1));
        assert_eq!(info.item_no, 649);
        assert_eq!(info.crafter_id, 0x0401);
        assert_eq!(info.crafter_name, "Surveyref");
        assert!(CombineInfo::decode(&body[..41]).is_err());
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

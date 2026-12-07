use super::*;
use crate::s2c_layout::magicschedulor as lsb;

/// s2c 0x03A GP_SERV_COMMAND_MAGICSCHEDULOR PacketData
/// (vendor/server/src/map/packets/s2c/0x03a_magicschedulor.h): play the cast animation
/// effect file selected by `kind` and `file_num` on the caster, aimed at the target
/// (docs/s2c-03a-magicschedulor-spec-20261206.md).
///
/// Offsets are from the body, which starts after the 4-byte sub-packet header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicSchedulor {
    pub unique_no_cast: u32,
    pub unique_no_target: u32,
    pub act_index_cast: u16,
    pub act_index_target: u16,
    pub file_num: u16,
    /// The action type. The reference drops values above 12.
    pub kind: u8,
}

impl MagicSchedulor {
    pub(crate) const UNIQUE_NO_CAST_OFFSET: usize = 0;
    pub(crate) const UNIQUE_NO_TARGET_OFFSET: usize = 4;
    pub(crate) const ACT_INDEX_CAST_OFFSET: usize = 8;
    pub(crate) const ACT_INDEX_TARGET_OFFSET: usize = 10;
    pub(crate) const FILE_NUM_OFFSET: usize = 12;
    pub(crate) const TYPE_OFFSET: usize = 14;
    pub(crate) const SIZE: usize = 16;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        // The reference reads through the type byte and ignores the padding byte.
        if body.len() <= Self::TYPE_OFFSET {
            return Err(DecodeError::Truncated(Self::TYPE_OFFSET + 1, body.len()));
        }
        let rd32 = |o: usize| u32::from_le_bytes(body[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(body[o..o + 2].try_into().unwrap());
        Ok(Self {
            unique_no_cast: rd32(Self::UNIQUE_NO_CAST_OFFSET),
            unique_no_target: rd32(Self::UNIQUE_NO_TARGET_OFFSET),
            act_index_cast: rd16(Self::ACT_INDEX_CAST_OFFSET),
            act_index_target: rd16(Self::ACT_INDEX_TARGET_OFFSET),
            file_num: rd16(Self::FILE_NUM_OFFSET),
            kind: body[Self::TYPE_OFFSET],
        })
    }
}

pin_s2c_offset!(
    MagicSchedulor::UNIQUE_NO_CAST_OFFSET,
    lsb::UNIQUE_NO_CAS,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.UniqueNoCas"
);
pin_s2c_offset!(
    MagicSchedulor::UNIQUE_NO_TARGET_OFFSET,
    lsb::UNIQUE_NO_TAR,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.UniqueNoTar"
);
pin_s2c_offset!(
    MagicSchedulor::ACT_INDEX_CAST_OFFSET,
    lsb::ACT_INDEX_CAST,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.ActIndexCast"
);
pin_s2c_offset!(
    MagicSchedulor::ACT_INDEX_TARGET_OFFSET,
    lsb::ACT_INDEX_TAR,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.ActIndexTar"
);
pin_s2c_offset!(
    MagicSchedulor::FILE_NUM_OFFSET,
    lsb::FILE_NUM,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.fileNum"
);
pin_s2c_offset!(
    MagicSchedulor::TYPE_OFFSET,
    lsb::TYPE,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.type"
);
pin_s2c_offset!(
    MagicSchedulor::SIZE,
    lsb::SIZE,
    "GP_SERV_COMMAND_MAGICSCHEDULOR.PacketData size"
);

#[cfg(test)]
mod magic_schedulor_tests {
    use super::*;
    use crate::framing::walk_sub_packets;
    use crate::map::s2c;

    /// A Cure cast (type 0, file 1) from caster 17 to target 18, as the
    /// `magic-sched-0x03a-cast` fixture lays it out.
    const CURE: [u8; 20] = [
        0x3A, 0x0A, 0x00, 0x00, 17, 0, 0, 0, 18, 0, 0, 0, 0x11, 0x00, 0x12, 0x00, 0x01, 0x00, 0x00,
        0x00,
    ];

    #[test]
    fn a_cure_cast_names_both_actors_the_file_and_the_type() {
        let mut walker = walk_sub_packets(&CURE);
        let sub = walker.next().unwrap().unwrap();
        assert!(walker.next().is_none());
        assert_eq!(sub.opcode, s2c::MAGIC_SCHEDULOR);
        assert_eq!(
            MagicSchedulor::decode(sub.data).unwrap(),
            MagicSchedulor {
                unique_no_cast: 17,
                unique_no_target: 18,
                act_index_cast: 0x11,
                act_index_target: 0x12,
                file_num: 1,
                kind: 0,
            }
        );
    }

    #[test]
    fn the_type_byte_and_a_wide_file_number_decode_from_their_offsets() {
        let mut body = [0u8; MagicSchedulor::SIZE];
        body[12..14].copy_from_slice(&0x1234u16.to_le_bytes());
        body[14] = 9;
        let p = MagicSchedulor::decode(&body).unwrap();
        assert_eq!((p.file_num, p.kind), (0x1234, 9));
    }

    #[test]
    fn a_body_that_ends_before_the_type_byte_is_an_error() {
        assert!(matches!(
            MagicSchedulor::decode(&CURE[4..18]),
            Err(DecodeError::Truncated(15, 14))
        ));
    }
}

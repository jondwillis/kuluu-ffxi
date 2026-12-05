use super::*;
use crate::s2c_layout::mapschedulor as lsb;

/// s2c 0x039 GP_SERV_COMMAND_MAPSCHEDULOR PacketData
/// (vendor/server/src/map/packets/s2c/0x039_mapschedulor.h).
///
/// `id` carries the FourCC of a Scheduler routine in the current zone DAT.
/// Both actor pairs are zero for a zone routine with no actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSchedulor {
    pub unique_no_cast: u32,
    pub unique_no_target: u32,
    pub fourcc: [u8; 4],
    pub act_index_cast: u16,
    pub act_index_target: u16,
}

impl MapSchedulor {
    pub(crate) const UNIQUE_NO_CAST_OFFSET: usize = 0;
    pub(crate) const UNIQUE_NO_TARGET_OFFSET: usize = 4;
    pub(crate) const FOURCC_OFFSET: usize = 8;
    pub(crate) const ACT_INDEX_CAST_OFFSET: usize = 12;
    pub(crate) const ACT_INDEX_TARGET_OFFSET: usize = 14;
    pub(crate) const SIZE: usize = 16;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let rd32 = |o: usize| u32::from_le_bytes(body[o..o + 4].try_into().unwrap());
        let rd16 = |o: usize| u16::from_le_bytes(body[o..o + 2].try_into().unwrap());
        Ok(Self {
            unique_no_cast: rd32(Self::UNIQUE_NO_CAST_OFFSET),
            unique_no_target: rd32(Self::UNIQUE_NO_TARGET_OFFSET),
            fourcc: body[Self::FOURCC_OFFSET..Self::FOURCC_OFFSET + 4]
                .try_into()
                .unwrap(),
            act_index_cast: rd16(Self::ACT_INDEX_CAST_OFFSET),
            act_index_target: rd16(Self::ACT_INDEX_TARGET_OFFSET),
        })
    }

    /// True when no actor is named, so the routine starts from the zone alone.
    pub fn is_zone_routine(&self) -> bool {
        self.unique_no_cast == 0
            && self.unique_no_target == 0
            && self.act_index_cast == 0
            && self.act_index_target == 0
    }
}

pin_s2c_offset!(
    MapSchedulor::UNIQUE_NO_CAST_OFFSET,
    lsb::UNIQUE_NO_CAS,
    "GP_SERV_COMMAND_MAPSCHEDULOR.UniqueNoCas"
);
pin_s2c_offset!(
    MapSchedulor::UNIQUE_NO_TARGET_OFFSET,
    lsb::UNIQUE_NO_TAR,
    "GP_SERV_COMMAND_MAPSCHEDULOR.UniqueNoTar"
);
pin_s2c_offset!(
    MapSchedulor::FOURCC_OFFSET,
    lsb::ID,
    "GP_SERV_COMMAND_MAPSCHEDULOR.id"
);
pin_s2c_offset!(
    MapSchedulor::ACT_INDEX_CAST_OFFSET,
    lsb::ACT_INDEX_CAST,
    "GP_SERV_COMMAND_MAPSCHEDULOR.ActIndexCast"
);
pin_s2c_offset!(
    MapSchedulor::ACT_INDEX_TARGET_OFFSET,
    lsb::ACT_INDEX_TAR,
    "GP_SERV_COMMAND_MAPSCHEDULOR.ActIndexTar"
);
pin_s2c_offset!(
    MapSchedulor::SIZE,
    lsb::SIZE,
    "GP_SERV_COMMAND_MAPSCHEDULOR.PacketData size"
);

#[cfg(test)]
mod map_schedulor_tests {
    use super::*;

    fn body(cast: u32, target: u32, cast_idx: u16, target_idx: u16) -> [u8; MapSchedulor::SIZE] {
        let mut b = [0u8; MapSchedulor::SIZE];
        b[0..4].copy_from_slice(&cast.to_le_bytes());
        b[4..8].copy_from_slice(&target.to_le_bytes());
        b[8..12].copy_from_slice(b"nam4");
        b[12..14].copy_from_slice(&cast_idx.to_le_bytes());
        b[14..16].copy_from_slice(&target_idx.to_le_bytes());
        b
    }

    #[test]
    fn nil_actor_nam4_is_a_zone_routine() {
        let p = MapSchedulor::decode(&body(0, 0, 0, 0)).unwrap();
        assert_eq!(&p.fourcc, b"nam4");
        assert!(p.is_zone_routine());
    }

    #[test]
    fn any_actor_field_makes_it_actor_bound() {
        for b in [
            body(1, 0, 0, 0),
            body(0, 2, 0, 0),
            body(0, 0, 3, 0),
            body(0, 0, 0, 4),
        ] {
            assert!(!MapSchedulor::decode(&b).unwrap().is_zone_routine());
        }
    }

    #[test]
    fn truncated_body_is_an_error() {
        assert!(matches!(
            MapSchedulor::decode(&[0u8; MapSchedulor::SIZE - 1]),
            Err(DecodeError::Truncated(MapSchedulor::SIZE, _))
        ));
    }
}

use super::*;
use crate::s2c_layout::entity_vis as lsb;

/// s2c 0x077: the server ids of gated actors that the client may show
/// (vendor/server/src/map/packets/s2c/0x077_entity_vis.h). When bit 0 of `flags` is set, the
/// ids replace the client's visibility list
/// (docs/actor-auto-run-generator-observations-20261129.json, rule `hidden-npc-gate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityVis {
    pub flags: u8,
    pub unique_no: [u32; EntityVis::LIST_LEN],
}

impl EntityVis {
    pub const LIST_LEN: usize = 32;
    const REPLACES_LIST: u8 = 0x01;
    pub(crate) const FLAGS_OFFSET: usize = 0;
    pub(crate) const UNIQUE_NO_OFFSET: usize = 4;
    pub(crate) const SIZE: usize = Self::UNIQUE_NO_OFFSET + 4 * Self::LIST_LEN;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let unique_no = std::array::from_fn(|i| {
            let at = Self::UNIQUE_NO_OFFSET + 4 * i;
            u32::from_le_bytes(body[at..at + 4].try_into().unwrap())
        });
        Ok(Self {
            flags: body[Self::FLAGS_OFFSET],
            unique_no,
        })
    }

    /// The list this packet installs, or `None` when bit 0 of `flags` is clear and the client
    /// keeps its current list. Zero entries are unused slots.
    pub fn replacement_list(&self) -> Option<Vec<u32>> {
        (self.flags & Self::REPLACES_LIST != 0).then(|| {
            self.unique_no
                .iter()
                .copied()
                .filter(|&id| id != 0)
                .collect()
        })
    }
}

pin_s2c_offset!(
    EntityVis::FLAGS_OFFSET,
    lsb::FLAGS,
    "GP_SERV_COMMAND_ENTITY_VIS.Flags"
);
pin_s2c_offset!(
    EntityVis::UNIQUE_NO_OFFSET,
    lsb::UNIQUE_NO,
    "GP_SERV_COMMAND_ENTITY_VIS.UniqueNo"
);
pin_s2c_offset!(
    EntityVis::SIZE,
    lsb::SIZE,
    "GP_SERV_COMMAND_ENTITY_VIS.PacketData size"
);

#[cfg(test)]
mod entity_vis_tests {
    use super::*;

    fn body(flags: u8, ids: &[u32]) -> Vec<u8> {
        let mut buf = vec![0u8; EntityVis::SIZE];
        buf[EntityVis::FLAGS_OFFSET] = flags;
        for (i, id) in ids.iter().enumerate() {
            let at = EntityVis::UNIQUE_NO_OFFSET + 4 * i;
            buf[at..at + 4].copy_from_slice(&id.to_le_bytes());
        }
        buf
    }

    #[test]
    fn bit_0_installs_the_listed_ids() {
        let packet = EntityVis::decode(&body(0x01, &[17736072, 17736073])).unwrap();
        assert_eq!(packet.replacement_list(), Some(vec![17736072, 17736073]));
    }

    #[test]
    fn without_bit_0_the_list_stays() {
        let packet = EntityVis::decode(&body(0x02, &[17736072])).unwrap();
        assert_eq!(packet.replacement_list(), None);
    }

    #[test]
    fn a_short_body_is_truncated() {
        assert!(matches!(
            EntityVis::decode(&[0u8; 8]),
            Err(DecodeError::Truncated(_, 8))
        ));
    }
}

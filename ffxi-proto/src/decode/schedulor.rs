use super::*;
use crate::s2c_layout::schedulor as lsb;

/// s2c 0x038 GP_SERV_COMMAND_SCHEDULOR PacketData
/// (vendor/server/src/map/packets/s2c/0x038_schedulor.h): start the Scheduler
/// routine named `fourcc` on the caster actor, aimed at the target actor.
///
/// The body has the 0x039 [`MapSchedulor`] layout, and the reference reads the
/// same offsets in both handlers (docs/s2c-038-schedulor-spec-20261205.md).
/// Unlike 0x039, this packet has no zone form: the reference drops it unless
/// both actors are live under the given index and id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Schedulor {
    pub unique_no_cast: u32,
    pub unique_no_target: u32,
    pub fourcc: [u8; 4],
    pub act_index_cast: u16,
    pub act_index_target: u16,
}

impl Schedulor {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        let MapSchedulor {
            unique_no_cast,
            unique_no_target,
            fourcc,
            act_index_cast,
            act_index_target,
        } = MapSchedulor::decode(body)?;
        Ok(Self {
            unique_no_cast,
            unique_no_target,
            fourcc,
            act_index_cast,
            act_index_target,
        })
    }
}

pin_s2c_offset!(
    MapSchedulor::UNIQUE_NO_CAST_OFFSET,
    lsb::UNIQUE_NO_CAS,
    "GP_SERV_COMMAND_SCHEDULOR.UniqueNoCas"
);
pin_s2c_offset!(
    MapSchedulor::UNIQUE_NO_TARGET_OFFSET,
    lsb::UNIQUE_NO_TAR,
    "GP_SERV_COMMAND_SCHEDULOR.UniqueNoTar"
);
pin_s2c_offset!(
    MapSchedulor::FOURCC_OFFSET,
    lsb::ID,
    "GP_SERV_COMMAND_SCHEDULOR.id"
);
pin_s2c_offset!(
    MapSchedulor::ACT_INDEX_CAST_OFFSET,
    lsb::ACT_INDEX_CAST,
    "GP_SERV_COMMAND_SCHEDULOR.ActIndexCast"
);
pin_s2c_offset!(
    MapSchedulor::ACT_INDEX_TARGET_OFFSET,
    lsb::ACT_INDEX_TAR,
    "GP_SERV_COMMAND_SCHEDULOR.ActIndexTar"
);
pin_s2c_offset!(
    MapSchedulor::SIZE,
    lsb::SIZE,
    "GP_SERV_COMMAND_SCHEDULOR.PacketData size"
);

#[cfg(test)]
mod schedulor_tests {
    use super::*;
    use crate::framing::walk_sub_packets;
    use crate::map::s2c;

    /// The Dangruf Wadi geyser trigger, as the trial server's
    /// `entityAnimationPacket('kan1')` on NPC 17559913 sends it.
    const KAN1: [u8; 20] = [
        0x38, 0x0A, 0x00, 0x00, 0x69, 0xF1, 0x0B, 0x01, 0x69, 0xF1, 0x0B, 0x01, 0x6B, 0x61, 0x6E,
        0x31, 0x69, 0x01, 0x69, 0x01,
    ];

    #[test]
    fn the_kan1_trigger_names_the_geyser_npc_and_routine() {
        let mut walker = walk_sub_packets(&KAN1);
        let sub = walker.next().unwrap().unwrap();
        assert!(walker.next().is_none());
        assert_eq!(sub.opcode, s2c::SCHEDULOR);
        let p = Schedulor::decode(sub.data).unwrap();
        assert_eq!(
            p,
            Schedulor {
                unique_no_cast: 17_559_913,
                unique_no_target: 17_559_913,
                fourcc: *b"kan1",
                act_index_cast: 0x169,
                act_index_target: 0x169,
            }
        );
    }

    #[test]
    fn truncated_body_is_an_error() {
        assert!(matches!(
            Schedulor::decode(&KAN1[4..19]),
            Err(DecodeError::Truncated(16, 15))
        ));
    }
}

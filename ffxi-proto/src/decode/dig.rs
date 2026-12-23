use super::*;

/// s2c 0x02F GP_SERV_COMMAND_DIG PacketData
/// (vendor/server/src/map/packets/s2c/0x02f_dig.h): play the dig motion on the named actor's
/// chocobo. The reference reads `TarUniqueNo` and `TarActIndex` to find the actor, and
/// `Flags` low nibble 1 marks a successful dig (docs/census/packet-handlers.json s2c 0x02F).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dig {
    pub unique_no_target: u32,
    pub act_index_target: u16,
    pub flags: u8,
}

impl Dig {
    pub const UNIQUE_NO_TARGET_OFFSET: usize = 0;
    pub const ACT_INDEX_TARGET_OFFSET: usize = 4;
    pub const FLAGS_OFFSET: usize = 6;
    pub const SIZE: usize = 8;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let u32_at = |at| u32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
        Ok(Self {
            unique_no_target: u32_at(Self::UNIQUE_NO_TARGET_OFFSET),
            act_index_target: u16::from_le_bytes([
                body[Self::ACT_INDEX_TARGET_OFFSET],
                body[Self::ACT_INDEX_TARGET_OFFSET + 1],
            ]),
            flags: body[Self::FLAGS_OFFSET],
        })
    }
}

#[cfg(test)]
mod dig_tests {
    use super::*;

    #[test]
    fn dig_reads_the_actor_and_the_flags() {
        let body = [0x69, 0xF1, 0x0B, 0x01, 0x11, 0x04, 0x01, 0x00];
        let dig = Dig::decode(&body).unwrap();
        assert_eq!(dig.unique_no_target, 0x010B_F169);
        assert_eq!(dig.act_index_target, 0x0411);
        assert_eq!(dig.flags, 1);
        assert!(Dig::decode(&body[..7]).is_err());
    }
}

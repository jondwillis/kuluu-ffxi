use super::*;

/// s2c 0x056 GP_SERV_COMMAND_MISSION, the quest ports: one area's current or
/// completed quest bits. The body is eight little-endian u32 words and a u16
/// port; quest `N` is bit `N & 7` of byte `N >> 3`. Server contract:
/// vendor/server/src/map/packets/s2c/0x056_mission_other.h and the port values
/// in LSB `enums/quest_log.h`. Reference observation:
/// docs/adoulin-assignments-research-20261202.md section F2.
///
/// Areas 0-7 are San d'Oria, Bastok, Windurst, Jeuno, Other Areas, Outlands,
/// Aht Urhgan and Crystal War, 8 Abyssea, 9 Adoulin and 10 Coalition. The
/// other ports of this opcode carry mission data and are not decoded here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestLogPage {
    pub completed: bool,
    pub area: u8,
    pub bits: [u8; Self::AREA_BYTES],
}

impl QuestLogPage {
    pub const AREA_BYTES: usize = 32;
    pub(crate) const SIZE: usize = Self::AREA_BYTES + 2;

    /// `None` for a port that holds no quest bits.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let port = u16::from_le_bytes([body[Self::AREA_BYTES], body[Self::AREA_BYTES + 1]]);
        let Some((completed, area)) = Self::port_area(port) else {
            return Ok(None);
        };
        let mut bits = [0u8; Self::AREA_BYTES];
        bits.copy_from_slice(&body[..Self::AREA_BYTES]);
        Ok(Some(Self {
            completed,
            area,
            bits,
        }))
    }

    fn port_area(port: u16) -> Option<(bool, u8)> {
        const STEP: u16 = 8;
        let area = |base: u16, port: u16| ((port - base) / STEP) as u8;
        match port {
            0x50..=0x88 if port.is_multiple_of(STEP) => Some((false, area(0x50, port))),
            0x90..=0xC8 if port.is_multiple_of(STEP) => Some((true, area(0x90, port))),
            0xE0 => Some((false, 8)),
            0xE8 => Some((true, 8)),
            0xF0 => Some((false, 9)),
            0xF8 => Some((true, 9)),
            0x100 => Some((false, 10)),
            0x108 => Some((true, 10)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(port: u16, bits: &[(usize, u8)]) -> Vec<u8> {
        let mut body = vec![0u8; 36];
        for &(byte, value) in bits {
            body[byte] = value;
        }
        body[32..34].copy_from_slice(&port.to_le_bytes());
        body
    }

    #[test]
    fn each_port_selects_an_area_and_a_kind() {
        let current = [
            0x50, 0x58, 0x60, 0x68, 0x70, 0x78, 0x80, 0x88, 0xE0, 0xF0, 0x100,
        ];
        let completed = [
            0x90, 0x98, 0xA0, 0xA8, 0xB0, 0xB8, 0xC0, 0xC8, 0xE8, 0xF8, 0x108,
        ];
        for (kind, ports) in [(false, current), (true, completed)] {
            for (area, port) in ports.into_iter().enumerate() {
                let page = QuestLogPage::decode(&body(port, &[])).unwrap().unwrap();
                assert_eq!(
                    (page.completed, usize::from(page.area)),
                    (kind, area),
                    "{port:#x}"
                );
            }
        }
    }

    #[test]
    fn mission_ports_hold_no_quest_bits() {
        for port in [0x30, 0x38, 0xD0, 0xD8, 0x54, 0xFFFF] {
            assert_eq!(QuestLogPage::decode(&body(port, &[])).unwrap(), None);
        }
    }

    #[test]
    fn the_bits_are_kept_in_byte_order() {
        let page = QuestLogPage::decode(&body(0x50, &[(0, 0x11), (31, 0x80)]))
            .unwrap()
            .unwrap();
        assert_eq!(page.bits[0], 0x11);
        assert_eq!(page.bits[31], 0x80);
    }

    #[test]
    fn a_short_body_is_rejected() {
        assert!(matches!(
            QuestLogPage::decode(&[0; 33]),
            Err(DecodeError::Truncated(34, 33))
        ));
    }
}

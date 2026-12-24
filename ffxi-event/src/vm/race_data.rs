//! Opcode 0xBF: one value of the chocobo race data into a work variable.
//!
//! See docs/chocobo-racing-0x069-research-20261201.md "Event opcode 0xBF".
//! Byte 1 selects the table. The operand at +2 is not used. An unready set, an
//! index out of range and a host without a provider all write 0.

use ffxi_vocab::chocobo_race_data::ChocoboRaceData;

use super::{EventVm, OP_CHOCOBO_RACE_DATA};
use crate::opcode_meta::sub_size;

const SUB_OFS: usize = 1;
const INDEX_OFS: usize = 4;
/// The record dword of the chocobo and section reads.
const DWORD_OFS: usize = 6;
/// The destination of the reads that take a record dword.
const RECORD_DEST_OFS: usize = 8;
/// The destination of the race parameter and result reads.
const WORD_DEST_OFS: usize = 6;

const RACE_PARAM: u8 = 0x00;
const CHOCOBO_PARAM: u8 = 0x20;
const SECTION_PARAM: u8 = 0x40;
const RESULT_PARAM: u8 = 0x60;

impl EventVm {
    /// Install the race data that opcode 0xBF reads. Child VMs read the same
    /// handle.
    pub fn set_chocobo_race_data(&mut self, data: ChocoboRaceData) {
        self.chocobo_race_data = Some(data.clone());
        let mut land = |child: &mut EventVm| child.set_chocobo_race_data(data.clone());
        self.for_each_child_vm(&mut land);
    }

    /// Run one 0xBF read and step past it. `false` for a sub-operation the
    /// reference does not advance past.
    pub(super) fn step_chocobo_race_data(&mut self) -> bool {
        let Some(&sub) = self.event_data.get(self.exec_pointer + SUB_OFS) else {
            return false;
        };
        let Some(width) = sub_size(OP_CHOCOBO_RACE_DATA, sub) else {
            return false;
        };
        let index = usize::try_from(self.getworkofs(INDEX_OFS, 0)).ok();
        let data = self.chocobo_race_data.as_ref();
        let (dest, value) = match sub {
            RACE_PARAM => (
                WORD_DEST_OFS,
                data.zip(index).map(|(data, index)| data.race_param(index)),
            ),
            RESULT_PARAM => (
                WORD_DEST_OFS,
                data.filter(|_| index == Some(0))
                    .map(ChocoboRaceData::result),
            ),
            CHOCOBO_PARAM | SECTION_PARAM => {
                let dword = usize::try_from(self.getworkofs(DWORD_OFS, 0)).ok();
                let value = data.zip(index).zip(dword).map(|((data, index), dword)| {
                    if sub == CHOCOBO_PARAM {
                        data.chocobo_param(index, dword)
                    } else {
                        data.section_param(index, dword)
                    }
                });
                (RECORD_DEST_OFS, value)
            }
            _ => return false,
        };
        self.setworkofs(dest, value.unwrap_or(0) as i32, 0);
        self.exec_pointer += usize::from(width);
        true
    }
}

#[cfg(test)]
mod tests {
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    use super::super::OP_END;
    use super::*;

    /// Work_Zone slot 2, the destination every read below names.
    const DEST_SLOT: usize = 2;
    const DEST: u16 = 0x1002;
    const SENTINEL: i32 = -1;

    fn operand(index: u16) -> [u8; 2] {
        (0x8000 | index).to_le_bytes()
    }

    /// Run one read with index 3 and record dword 1 and return the destination.
    fn read(sub: u8, index: u16, data: Option<ChocoboRaceData>) -> i32 {
        let mut event_data = vec![OP_CHOCOBO_RACE_DATA, sub, 0, 0];
        event_data.extend_from_slice(&operand(index));
        if matches!(sub, CHOCOBO_PARAM | SECTION_PARAM) {
            event_data.extend_from_slice(&operand(1));
        }
        event_data.extend_from_slice(&DEST.to_le_bytes());
        event_data.push(OP_END);
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![0, 1, 3, 40],
            event_data,
        };
        let mut vm = EventVm::start_at(&block, 0, 5, vec![]);
        vm.work_zone.lock().unwrap()[DEST_SLOT] = SENTINEL as u32;
        if let Some(data) = data {
            vm.set_chocobo_race_data(data);
        }
        vm.step();
        assert_eq!(vm.current_opcode(), OP_END, "sub {sub:#x}");
        vm.work_zone(DEST_SLOT)
    }

    fn race() -> ChocoboRaceData {
        let data = ChocoboRaceData::default();
        data.set_params([8, 0, 0, 0, 0, 0, 0, 0]);
        let mut record = [0u8; 12];
        record[4] = 0x11;
        data.copy_chocobos(3, &record);
        record[4] = 0x22;
        data.copy_sections(3, &record);
        data.copy_result(&[0x21, 0x43, 0, 0]);
        data.complete();
        data
    }

    #[test]
    fn each_sub_reads_its_table() {
        // References: 0 is the value 0, 1 is 1, 2 is 3, 3 is 40.
        assert_eq!(read(RACE_PARAM, 0, Some(race())), 8);
        assert_eq!(read(CHOCOBO_PARAM, 2, Some(race())), 0x11);
        assert_eq!(read(SECTION_PARAM, 2, Some(race())), 0x22);
        assert_eq!(read(RESULT_PARAM, 0, Some(race())), 0x4321);
    }

    #[test]
    fn an_absent_provider_an_unready_set_and_a_bad_index_write_zero() {
        for sub in [RACE_PARAM, CHOCOBO_PARAM, SECTION_PARAM, RESULT_PARAM] {
            assert_eq!(read(sub, 0, None), 0);
            assert_eq!(read(sub, 0, Some(ChocoboRaceData::default())), 0);
            assert_eq!(read(sub, 3, Some(race())), 0);
        }
    }
}

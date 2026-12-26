//! Whether a routine that 0x45 or a twin starts makes the event pass run twice in that frame.
//!
//! The reference runs its frame tasks from one list. A started routine goes in front of the
//! running event pass and gets its first update at once. A task that this update creates becomes
//! the next one to run, so the list continues from there and reaches the event pass again. A
//! routine start or motion start that follows in the same pass moves the list on, so the last
//! start decides. A file whose textures still load holds the first update back, and then nothing
//! repeats (docs/event-routine-start-second-pass-static-implement-084c-w630-20261226.json).

use std::collections::HashMap;

use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{
    Scheduler, AFTERIMAGE_OPCODE, FRAME_COLOR_OPCODE, SCREEN_COLOR_ADD_OPCODE, SHOT_DISSOLVE_OPCODE,
};
use ffxi_dat::DatRoot;

use super::EventVm;
use crate::cue::FourCc;

/// The routine frames one event frame covers. A stage due earlier runs in the first update.
const FIRST_UPDATE_FRAMES: u32 = 2;

const PARTICLE_OPCODE: u8 = 0x02;
const SUB_ROUTINE_OPCODE: u8 = 0x03;
const CAMERA_ROUTE_OPCODE: u8 = 0x04;
const TARGET_SUB_ROUTINE_OPCODE: u8 = 0x09;
const SCREEN_COLOR_OPCODE: u8 = 0x0F;

/// The stages that create a frame task when they run. Sound, motion and particle-stop stages
/// create none at the measured sites.
const TASK_STAGES: [u8; 9] = [
    PARTICLE_OPCODE,
    SUB_ROUTINE_OPCODE,
    CAMERA_ROUTE_OPCODE,
    TARGET_SUB_ROUTINE_OPCODE,
    AFTERIMAGE_OPCODE,
    SCREEN_COLOR_OPCODE,
    SHOT_DISSOLVE_OPCODE,
    FRAME_COLOR_OPCODE,
    SCREEN_COLOR_ADD_OPCODE,
];

/// What one routine file says about the starts of its routines.
#[derive(Debug, Default)]
struct RoutineFile {
    has_textures: bool,
    /// For each routine, whether its first update creates a frame task.
    creates_task: HashMap<FourCc, bool>,
}

impl RoutineFile {
    fn read(root: &DatRoot, dat_id: u32) -> Option<Self> {
        let path = root.resolve(dat_id).ok()?.path_under(root);
        Some(Self::parse(&std::fs::read(path).ok()?))
    }

    fn parse(bytes: &[u8]) -> Self {
        let mut file = Self::default();
        for chunk in ffxi_dat::chunk::walk(bytes).map_while(Result::ok) {
            if chunk.kind == ChunkKind::Img as u8 {
                file.has_textures = true;
            } else if chunk.kind == ChunkKind::Scheduler as u8 {
                let Ok(routine) = Scheduler::parse(chunk.name, chunk.data) else {
                    continue;
                };
                let creates_task = routine.stages.iter().any(|timed| {
                    timed.frame < FIRST_UPDATE_FRAMES && TASK_STAGES.contains(&timed.stage.raw_type)
                });
                file.creates_task.entry(chunk.name).or_insert(creates_task);
            }
        }
        file
    }
}

/// The routine files this VM started routines from.
#[derive(Debug, Default)]
pub(super) struct RoutineStarts {
    /// `None` for a file that could not be read.
    files: HashMap<u32, Option<RoutineFile>>,
    /// The update that first started a routine of each file.
    first_start: HashMap<u32, u64>,
    update: u64,
}

impl RoutineStarts {
    pub(super) fn begin_update(&mut self) {
        self.update += 1;
    }

    /// Whether starting `tag` of file `dat_id` now repeats the event pass. `None` when the file
    /// holds no such routine, so nothing starts. Without the file the answer is `true`, which
    /// fits the camera and fade routines that most 0x45 sites start.
    fn repeats_pass(
        &mut self,
        dat_id: u32,
        tag: FourCc,
        read: impl FnOnce() -> Option<RoutineFile>,
    ) -> Option<bool> {
        let first_start = *self.first_start.entry(dat_id).or_insert(self.update);
        let Some(file) = self.files.entry(dat_id).or_insert_with(read) else {
            return Some(true);
        };
        let creates_task = *file.creates_task.get(&tag)?;
        let textures_ready = !file.has_textures || first_start < self.update;
        Some(creates_task && textures_ready)
    }
}

impl EventVm {
    /// Record that this run started routine `tag` of file `dat_id`.
    pub(super) fn note_routine_start(&mut self, dat_id: u32, tag: FourCc) {
        let root = self.dat_root.as_deref();
        let repeats = self
            .routine_starts
            .repeats_pass(dat_id, tag, || RoutineFile::read(root?, dat_id));
        if let Some(repeats) = repeats {
            self.event_pass_repeats = repeats;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::SCHEDULER_FADE_DAT_ID;
    use crate::vm::{StepResult, OP_END, OP_LOADEVENTSCHEDULER2, OP_SCHEDULOR, OP_WAIT};
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};
    use ffxi_dat::scheduler::SCHEDULER_HEADER_LEN;

    const SOUND_OPCODE: u8 = 0x60;
    const CAMERA: FourCc = *b"s047";
    const SOUND: FourCc = *b"1108";
    const EFFECT: FourCc = *b"tim3";
    /// The 34 ms event frame, which counts as two wait units.
    const FRAME_SECS: f32 = 0.034;

    fn chunk(name: FourCc, kind: ChunkKind, body: &[u8]) -> Vec<u8> {
        const HEADER_LEN: usize = 16;
        const SIZE_UNIT: usize = 16;
        const SIZE_SHIFT: u32 = 7;
        let units = (HEADER_LEN + body.len()).div_ceil(SIZE_UNIT);
        let mut bytes = name.to_vec();
        bytes.extend((kind as u32 | (units as u32) << SIZE_SHIFT).to_le_bytes());
        bytes.resize(HEADER_LEN, 0);
        bytes.extend(body);
        bytes.resize(units * SIZE_UNIT, 0);
        bytes
    }

    /// A routine of `(opcode, delay)` stages; the delay holds back the stage that follows.
    fn routine(name: FourCc, stages: &[(u8, i16)]) -> Vec<u8> {
        const STAGE_WORDS: u8 = 4;
        let mut body = vec![0; SCHEDULER_HEADER_LEN];
        for &(opcode, delay) in stages.iter().chain(&[(0x00, 0)]) {
            body.extend([opcode, STAGE_WORDS, 0, 0]);
            body.extend(delay.to_le_bytes());
            body.extend([0; 10]);
        }
        chunk(name, ChunkKind::Scheduler, &body)
    }

    fn camera_file() -> RoutineFile {
        let mut bytes = routine(CAMERA, &[(CAMERA_ROUTE_OPCODE, 420)]);
        bytes.extend(routine(SOUND, &[(SOUND_OPCODE, 0)]));
        RoutineFile::parse(&bytes)
    }

    fn textured_file() -> RoutineFile {
        let mut bytes = chunk(*b"tex0", ChunkKind::Img, &[0; 16]);
        bytes.extend(routine(EFFECT, &[(PARTICLE_OPCODE, 163)]));
        RoutineFile::parse(&bytes)
    }

    #[test]
    fn a_routine_repeats_the_pass_when_its_first_update_creates_a_task() {
        let mut starts = RoutineStarts::default();
        starts.begin_update();
        assert_eq!(
            starts.repeats_pass(1, CAMERA, || Some(camera_file())),
            Some(true)
        );
        assert_eq!(starts.repeats_pass(1, SOUND, || None), Some(false));
        assert_eq!(
            starts.repeats_pass(1, EFFECT, || None),
            None,
            "no such routine"
        );
        assert_eq!(
            starts.repeats_pass(2, CAMERA, || None),
            Some(true),
            "no file"
        );
    }

    #[test]
    fn a_stage_due_in_the_next_frame_does_not_repeat_the_pass() {
        let file = |delay| {
            RoutineFile::parse(&routine(
                EFFECT,
                &[(SOUND_OPCODE, delay), (PARTICLE_OPCODE, 0)],
            ))
        };
        assert!(file(1).creates_task[&EFFECT]);
        assert!(!file(2).creates_task[&EFFECT]);
    }

    /// Event 36 starts `tim0` and later `tim1` and `tim3` of one textured file. Only the later
    /// starts repeat the pass.
    #[test]
    fn a_textured_file_repeats_the_pass_only_after_the_update_that_loads_it() {
        let mut starts = RoutineStarts::default();
        starts.begin_update();
        assert_eq!(
            starts.repeats_pass(1, EFFECT, || Some(textured_file())),
            Some(false)
        );
        assert_eq!(
            starts.repeats_pass(1, EFFECT, || None),
            Some(false),
            "same update"
        );
        starts.begin_update();
        assert_eq!(starts.repeats_pass(1, EFFECT, || None), Some(true));
    }

    /// The updates until a program of `starts` and then a WAIT of `units` ends.
    fn updates_to_finish(starts: &[Vec<u8>], units: u32) -> usize {
        const FADE_FILE_OPERAND: u32 = SCHEDULER_FADE_DAT_ID - crate::cue::SCHEDULER_DAT_ID_BASE;
        let mut program = starts.concat();
        program.extend([OP_WAIT, 0x02, 0x80, OP_END]);
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![FADE_FILE_OPERAND, 0, units],
            event_data: program,
        };
        let mut vm = EventVm::start_at(&block, 0, 5, vec![]);
        vm.routine_starts
            .files
            .insert(SCHEDULER_FADE_DAT_ID, Some(camera_file()));
        (1..=400)
            .find(|_| {
                vm.tick(FRAME_SECS);
                vm.step() == StepResult::Done
            })
            .expect("the wait ends")
    }

    fn start(tag: FourCc) -> Vec<u8> {
        let mut op = vec![OP_LOADEVENTSCHEDULER2, 0x00, 0x80];
        op.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        op.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        op.extend(tag);
        op.extend([0x01, 0x80]);
        op
    }

    fn motion_start() -> Vec<u8> {
        let mut op = vec![OP_SCHEDULOR];
        op.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        op.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        op.extend(*b"sjof");
        op
    }

    /// The two waits read in the running reference: 270 after `s047` holds 134 frames, one less
    /// than half its operand, and 120 after `1108` holds 60. One update arms the wait and one
    /// runs the END.
    #[test]
    fn the_wait_loses_a_second_delta_after_a_camera_start_only() {
        const ARM_AND_END: usize = 2;
        assert_eq!(updates_to_finish(&[start(CAMERA)], 270), 134 + ARM_AND_END);
        assert_eq!(updates_to_finish(&[start(SOUND)], 120), 60 + ARM_AND_END);
    }

    #[test]
    fn a_later_start_in_the_run_decides() {
        let one_delta = updates_to_finish(&[], 60);
        let camera = start(CAMERA);
        assert_eq!(
            updates_to_finish(std::slice::from_ref(&camera), 60),
            one_delta - 1
        );
        assert_eq!(
            updates_to_finish(&[camera.clone(), motion_start()], 60),
            one_delta
        );
        assert_eq!(updates_to_finish(&[camera, start(SOUND)], 60), one_delta);
    }
}

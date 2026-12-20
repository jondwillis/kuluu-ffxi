//! Event control for cutscenes: cue intake, the latched screen fade and additive colour, their
//! scheduler programs, and event name overrides. [`kuluu_render_world::cutscene`] draws these and registers
//! the systems.

use std::collections::HashMap;

use bevy::prelude::*;

use ffxi_dat::scheduler::{Scheduler, ScreenColor, StageKind};
use ffxi_event::{FourCc, SCHEDULER_FADE_DAT_ID, SCHEDULER_TAG_FADE_IN};
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use crate::scheduler_runtime::ROUTINE_FPS;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::snapshot::EventLog;

/// The screen colour that leaves the scene alone, in
/// [`ffxi_dat::scheduler::ScreenColor::tint`] units.
pub const SCREEN_TINT_IDENTITY: [f32; 4] = [1.0; 4];

/// research/XIClient `CMoSchedulerTask::CMoSchedulerTask` — the 0x45 duration operand is a
/// total-frame override: `speed_ratio = operand / total_frame`, except 0 (play as authored)
/// and 1 (loop, also as authored).
pub const SCHEDULER_DURATION_LOOP: u16 = 1;

/// Backstop only: no scene should ever reach it. The longest single `0x1C` WAIT any
/// shipped event authors is 3370 units of 1/60s (56.2s), so a legitimate hold cannot
/// pass this, and anything that does is a release that never arrived.
const SCREEN_FADE_MAX_HOLD_SECS: f32 = 90.0;

/// How long an event end holds a black screen for the zone change that follows a departure
/// fade. The Survival Guide reference shows black about 1.2 s before the zone is left.
pub const BLACK_HOLD_FOR_ZONE_SECS: f32 = 6.0;

pub fn scheduler_speed_ratio(duration_override: u16, total_frames: u32) -> f32 {
    if duration_override <= SCHEDULER_DURATION_LOOP || total_frames == 0 {
        return 1.0;
    }
    f32::from(duration_override) / total_frames as f32
}

/// One `ScreenColorDrive` stage, on the renderer's clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FadeStep {
    pub start_secs: f32,
    pub duration_secs: f32,
    pub dest: [f32; 4],
}

/// The `ScreenColorDrive` stages of one scheduler routine, in fire order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FadeProgram {
    pub steps: Vec<FadeStep>,
}

impl FadeProgram {
    pub fn from_scheduler(routine: &Scheduler, speed_ratio: f32) -> Self {
        Self::from_kind(routine, speed_ratio, StageKind::ScreenColorDrive, |c| {
            c.tint()
        })
    }

    /// The [`StageKind::ScreenColorAdd`] stages of `routine`. Each step's `dest` holds the
    /// added RGB and 0.0 in the fourth channel.
    ///
    /// Like the fade, a stage ramps from its fire frame; its own delay gates only later
    /// stages. `whi1` (delay 60, duration 60) began to fade at its cue in the reference
    /// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json, flash_fit).
    pub fn additive_from_scheduler(routine: &Scheduler, speed_ratio: f32) -> Self {
        Self::from_kind(routine, speed_ratio, StageKind::ScreenColorAdd, |c| {
            let [r, g, b] = c.added();
            [r, g, b, 0.0]
        })
    }

    fn from_kind(
        routine: &Scheduler,
        speed_ratio: f32,
        kind: StageKind,
        dest: fn(ScreenColor) -> [f32; 4],
    ) -> Self {
        let mut steps: Vec<FadeStep> = routine
            .stages
            .iter()
            .filter(|timed| timed.stage.kind == kind)
            .filter_map(|timed| {
                let color = timed.stage.screen_color?;
                Some(FadeStep {
                    start_secs: timed.frame as f32 * speed_ratio / ROUTINE_FPS,
                    duration_secs: timed.stage.duration_u32() as f32 * speed_ratio / ROUTINE_FPS,
                    dest: dest(color),
                })
            })
            .collect();
        steps.sort_by(|a, b| a.start_secs.total_cmp(&b.start_secs));
        Self { steps }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn total_secs(&self) -> f32 {
        self.steps
            .iter()
            .map(|s| s.start_secs + s.duration_secs)
            .fold(0.0, f32::max)
    }

    /// The colour this program latches at once its last step has run.
    pub fn latched(&self) -> Option<[f32; 4]> {
        self.steps.last().map(|s| s.dest)
    }

    /// Judged on the same RGB mean [`ScreenFade::opacity`] composites with, not on
    /// all four channels: the authored `fdi0` lands on alpha 0, so an exact compare
    /// against [`SCREEN_TINT_IDENTITY`] never matches the one program that does end
    /// clear.
    fn ends_clear(&self) -> bool {
        self.latched()
            .is_some_and(|dest| (dest[0] + dest[1] + dest[2]) / 3.0 >= 1.0)
    }
}

#[derive(Debug, Clone)]
struct FadeRun {
    from: [f32; 4],
    program: FadeProgram,
    elapsed: f32,
}

impl FadeRun {
    /// research/XIClient `ScreenColorDriveTask::OnMove` — `src` is captured as
    /// `current - dst` when the stage fires, so each step drives from wherever the
    /// previous one left the screen and holds its destination afterwards.
    fn tint(&self) -> [f32; 4] {
        let mut color = self.from;
        for step in &self.program.steps {
            if self.elapsed <= step.start_secs {
                break;
            }
            let progress = if step.duration_secs > 0.0 {
                ((self.elapsed - step.start_secs) / step.duration_secs).clamp(0.0, 1.0)
            } else {
                1.0
            };
            color = std::array::from_fn(|i| color[i] + (step.dest[i] - color[i]) * progress);
        }
        color
    }

    fn finished(&self) -> bool {
        self.elapsed >= self.program.total_secs()
    }
}

/// The persistent screen colour, and whatever is currently driving it.
#[derive(Resource, Debug, Clone)]
pub struct ScreenFade {
    tint: [f32; 4],
    run: Option<FadeRun>,
    held_secs: f32,
    pending_release: Option<PendingRelease>,
}

/// An event end that arrived while the screen was going or already black. The black holds
/// for a zone change, which clears it; the authored fade-in plays only if none arrives.
#[derive(Debug, Clone)]
struct PendingRelease {
    fade_in: Option<FadeProgram>,
    grace_secs: f32,
}

impl Default for ScreenFade {
    fn default() -> Self {
        Self {
            tint: SCREEN_TINT_IDENTITY,
            run: None,
            held_secs: 0.0,
            pending_release: None,
        }
    }
}

impl ScreenFade {
    pub fn tint(&self) -> [f32; 4] {
        self.run.as_ref().map_or(self.tint, FadeRun::tint)
    }

    /// How much of the scene the fade is currently swallowing, 0 clear .. 1 black. The retail
    /// composite is a `D3DTOP_MODULATE2X` of the scene by the screen colour. Every authored
    /// fade destination is neutral grey, so it multiplies the displayed values by `1 - opacity`.
    pub fn opacity(&self) -> f32 {
        let tint = self.tint();
        let mean = (tint[0] + tint[1] + tint[2]) / 3.0;
        (1.0 - mean).clamp(0.0, 1.0)
    }

    /// The alpha of the black overlay that shows [`Self::opacity`]. UI has no multiply blend
    /// and blends in linear light, so the displayed multiplier passes through the sRGB
    /// transfer before it becomes coverage.
    pub fn overlay_alpha(&self) -> f32 {
        1.0 - Srgba::gamma_function(1.0 - self.opacity())
    }

    pub fn is_clear(&self) -> bool {
        self.opacity() <= 0.0
    }

    pub fn start(&mut self, program: &FadeProgram) {
        if program.is_empty() {
            return;
        }
        self.run = Some(FadeRun {
            from: self.tint(),
            program: program.clone(),
            elapsed: 0.0,
        });
    }

    /// Snap back to an untinted screen. The teardown for exits with no picture to preserve.
    pub fn clear(&mut self) {
        self.tint = SCREEN_TINT_IDENTITY;
        self.run = None;
        self.held_secs = 0.0;
        self.pending_release = None;
    }

    /// End the session's hold on the screen. Plays the authored fade-in when one is
    /// available so a scene that ended dark recovers the way retail's does, and snaps
    /// otherwise — either way the fade cannot outlive the event that started it.
    pub fn release(&mut self, fade_in: Option<&FadeProgram>) {
        if self.run.as_ref().is_some_and(|r| r.program.ends_clear()) {
            return;
        }
        if self.run.is_none() && self.tint == SCREEN_TINT_IDENTITY {
            return;
        }
        // A departure fade that ends the event black is followed by the zone change. The
        // screen never lifts back toward full brightness before that change arrives.
        if fade_in.is_some() && (self.run.is_some() || self.opacity() >= 1.0) {
            self.pending_release = Some(PendingRelease {
                fade_in: fade_in.cloned(),
                grace_secs: BLACK_HOLD_FOR_ZONE_SECS,
            });
            return;
        }
        self.release_now(fade_in);
    }

    fn release_now(&mut self, fade_in: Option<&FadeProgram>) {
        match fade_in.filter(|p| p.ends_clear()) {
            Some(program) => self.start(program),
            None => self.clear(),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some(run) = self.run.as_mut() {
            run.elapsed += dt;
            if run.finished() {
                self.tint = run.tint();
                self.run = None;
            }
            self.held_secs = 0.0;
            return;
        }

        if let Some(pending) = self.pending_release.as_mut() {
            pending.grace_secs -= dt;
            if pending.grace_secs <= 0.0 {
                let pending = self.pending_release.take();
                self.release_now(pending.and_then(|p| p.fade_in).as_ref());
            }
            return;
        }

        // A latched tint is only ever lifted by an event the broadcast channel is
        // free to drop under lag, so the release is not guaranteed to arrive. Time
        // out rather than leave the player blind behind a screen nothing owns.
        if self.is_clear() {
            self.held_secs = 0.0;
            return;
        }
        self.held_secs += dt;
        if self.held_secs >= SCREEN_FADE_MAX_HOLD_SECS {
            warn!(
                held_secs = self.held_secs,
                "screen fade outlived its event; clearing"
            );
            self.clear();
        }
    }
}

/// The persistent colour added over the scene (stage 0x72), and whatever is driving it.
///
/// Event DAT 30905 `who0` ramps it to full white and `whi1` back to nothing. The
/// reference adds the colour to the scene and clamps
/// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json). Like
/// [`ScreenFade`] it latches, so [`kuluu_render_world::cutscene::release_cutscene_control`] and every event exit
/// clear it.
///
/// Each frame the reference resets the drawn colour to the stage 0x72 base, then sec3 0x60
/// elements add to it with a saturating add per channel. The particle simulator sets that sum
/// with [`Self::set_flash`] every frame, so it never latches.
#[derive(Resource, Debug, Clone, Default)]
pub struct ScreenAdd {
    color: [f32; 4],
    run: Option<FadeRun>,
    flash: [f32; 3],
}

impl ScreenAdd {
    /// The RGB added to the scene now, 0.0 for none.
    pub fn color(&self) -> [f32; 3] {
        let base = self.base();
        std::array::from_fn(|i| (base[i] + self.flash[i]).min(1.0))
    }

    /// The stage 0x72 colour alone, without this frame's element flash.
    fn base(&self) -> [f32; 3] {
        let [r, g, b, _] = self.run.as_ref().map_or(self.color, FadeRun::tint);
        [r, g, b]
    }

    /// Replaces this frame's sum of sec3 0x60 element colours.
    pub fn set_flash(&mut self, rgb: [f32; 3]) {
        self.flash = rgb;
    }

    pub fn flash(&self) -> [f32; 3] {
        self.flash
    }

    pub fn is_clear(&self) -> bool {
        self.color().iter().all(|&c| c <= 0.0)
    }

    pub fn start(&mut self, program: &FadeProgram) {
        if program.is_empty() {
            return;
        }
        let [r, g, b] = self.base();
        self.run = Some(FadeRun {
            from: [r, g, b, 0.0],
            program: program.clone(),
            elapsed: 0.0,
        });
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, dt: f32) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        run.elapsed += dt;
        if run.finished() {
            self.color = run.tint();
            self.run = None;
        }
    }
}

/// The event scheduler DATs whose routines stage an additive screen colour. DAT 30905 holds
/// the `who0`/`whi1` flash pair; a cue naming another DAT adds nothing.
pub const SCREEN_ADD_DAT_IDS: [u32; 1] = [30_905];

/// The additive routines of [`SCREEN_ADD_DAT_IDS`], keyed by DAT and scheduler tag.
/// Process-wide like [`FadePrograms`].
#[derive(Resource, Default)]
pub struct ScreenAddPrograms {
    by_key: HashMap<(u32, FourCc), FadeProgram>,
}

impl ScreenAddPrograms {
    pub fn get(&self, dat_id: u32, tag: FourCc) -> Option<&FadeProgram> {
        self.by_key.get(&(dat_id, tag))
    }

    pub fn insert(&mut self, dat_id: u32, tag: FourCc, program: FadeProgram) {
        self.by_key.insert((dat_id, tag), program);
    }
}

/// The scheduler DAT the fade tags live in, kept per-consumer like every other `*DatRoot`
/// so a launcher DAT-path change re-reads it (`view_native::insert_dat_roots`).
#[derive(Resource, Default, Clone)]
pub struct CutsceneFadeDatRoot(pub Option<std::sync::Arc<ffxi_dat::DatRoot>>);

/// The fade routines of [`SCHEDULER_FADE_DAT_ID`], keyed by their scheduler tag. Process-wide
/// like the DAT root it is read from: nothing in it is session state, so it survives a logout.
#[derive(Resource, Default)]
pub struct FadePrograms {
    by_tag: HashMap<FourCc, FadeProgram>,
}

impl FadePrograms {
    pub fn get(&self, tag: FourCc) -> Option<&FadeProgram> {
        self.by_tag.get(&tag)
    }

    pub fn fade_in(&self) -> Option<&FadeProgram> {
        self.get(SCHEDULER_TAG_FADE_IN)
    }

    pub fn insert(&mut self, tag: FourCc, program: FadeProgram) {
        self.by_tag.insert(tag, program);
    }
}

pub fn tick_screen_fade(time: Res<Time>, mut fade: ResMut<ScreenFade>, mut add: ResMut<ScreenAdd>) {
    if fade.run.is_some() || fade.pending_release.is_some() {
        let dt = time.delta_secs();
        fade.tick(dt);
    }
    if add.run.is_some() {
        add.tick(time.delta_secs());
    }
}

pub fn drain_cutscene_events(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    mut mode: ResMut<CutsceneMode>,
    (programs, mut fade): (Res<FadePrograms>, ResMut<ScreenFade>),
    (add_programs, mut add): (Res<ScreenAddPrograms>, ResMut<ScreenAdd>),
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    mut names: ResMut<EventNameOverrides>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::CutsceneStarted { .. } => mode.active = true,
            ViewerEvent::Cutscene { cue } => {
                apply_cue(cue, &programs, &mut mode, &mut fade);
                apply_screen_add_cue(cue, &add_programs, &mut add);
                if let CutsceneCue::EntityName { actor, name } = cue {
                    if let Some(id) = cutscene_actor_server_id(table.self_id(), *actor) {
                        names.set(id, event_name_string(name));
                    }
                }
            }
            ViewerEvent::CutsceneEnded => {
                mode.end();
                fade.release(programs.fade_in());
                add.clear();
                names.clear();
            }
            // Belt and braces: the producer guarantees a CutsceneEnded on both of these, so
            // reaching them with the screen still held means that guarantee broke.
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                mode.end();
                fade.clear();
                add.clear();
                names.clear();
            }
            _ => {}
        }
    }
    *cursor = total;
}

/// A `CutsceneCue::EntityName` target as a server id: the local player's own
/// id from the table, the literal id otherwise.
fn cutscene_actor_server_id(self_id: Option<u32>, actor: CutsceneActor) -> Option<u32> {
    match actor {
        CutsceneActor::LocalPlayer => self_id,
        CutsceneActor::Entity { server_id } => Some(server_id),
    }
}

/// The NUL-terminated string inside a 16-byte event name slot: retail's
/// names are C strings, so the padding after the terminator is not part of
/// the display name.
fn event_name_string(name: &[u8; 16]) -> String {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

/// Display names a running event overrode (0xB5 case 0, fed by an inline
/// literal or the s2c 0x005D PENDINGSTR table), keyed by entity server id.
/// Event-scoped like every other cue: cleared at [`ViewerEvent::CutsceneEnded`]
/// so the server-authored name returns. The nameplate pass reads these ahead
/// of the entity-table record.
/// research/XiEvents/OpCodes/0x00B5.md
#[derive(Resource, Debug, Default)]
pub struct EventNameOverrides {
    names: HashMap<u32, String>,
}

impl EventNameOverrides {
    pub fn set(&mut self, id: u32, name: String) {
        self.names.insert(id, name);
    }

    pub fn get(&self, id: u32) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    pub fn clear(&mut self) {
        self.names.clear();
    }
}

/// Apply the cue to the mode and fade state; actor motion and non-fade
/// schedulers are dispatched by scheduler_runtime::dispatch_cutscene_motion.
fn apply_cue(
    cue: &CutsceneCue,
    programs: &FadePrograms,
    mode: &mut CutsceneMode,
    fade: &mut ScreenFade,
) {
    match *cue {
        CutsceneCue::CameraLock { lock } => mode.camera_locked = lock,
        CutsceneCue::PlayerControl { locked } => mode.player_released = !locked,
        CutsceneCue::HudHide { hide } => mode.hud_event = Some(hide),
        CutsceneCue::Scheduler {
            dat_id,
            tag,
            duration,
            ..
        } if dat_id == SCHEDULER_FADE_DAT_ID => {
            let Some(program) = programs.get(tag) else {
                return;
            };
            let ratio = scheduler_speed_ratio(duration, fade_total_frames(program));
            if ratio == 1.0 {
                fade.start(program);
            } else {
                fade.start(&scaled(program, ratio));
            }
        }
        _ => {}
    }
}

/// Starts the additive colour program of a scheduler cue whose DAT and tag stage one. The
/// duration operand scales it the way it scales a fade.
fn apply_screen_add_cue(cue: &CutsceneCue, programs: &ScreenAddPrograms, add: &mut ScreenAdd) {
    let CutsceneCue::Scheduler {
        dat_id,
        tag,
        duration,
        ..
    } = *cue
    else {
        return;
    };
    let Some(program) = programs.get(dat_id, tag) else {
        return;
    };
    let ratio = scheduler_speed_ratio(duration, fade_total_frames(program));
    debug!(
        dat_id,
        tag = %String::from_utf8_lossy(&tag),
        duration,
        ratio,
        "cutscene: additive screen colour starts"
    );
    if ratio == 1.0 {
        add.start(program);
    } else {
        add.start(&scaled(program, ratio));
    }
}

fn fade_total_frames(program: &FadeProgram) -> u32 {
    (program.total_secs() * ROUTINE_FPS).round() as u32
}

fn scaled(program: &FadeProgram, ratio: f32) -> FadeProgram {
    FadeProgram {
        steps: program
            .steps
            .iter()
            .map(|s| FadeStep {
                start_secs: s.start_secs * ratio,
                duration_secs: s.duration_secs * ratio,
                ..*s
            })
            .collect(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load_fade_programs(
    root: Res<CutsceneFadeDatRoot>,
    mut programs: ResMut<FadePrograms>,
    mut add_programs: ResMut<ScreenAddPrograms>,
) {
    *programs = FadePrograms::default();
    *add_programs = ScreenAddPrograms::default();
    let Some(root) = root.0.as_ref() else {
        return;
    };
    for dat_id in SCREEN_ADD_DAT_IDS {
        let bytes = root
            .resolve(dat_id)
            .ok()
            .and_then(|location| std::fs::read(location.path_under(root)).ok());
        let Some(bytes) = bytes else {
            warn!("cutscene: screen colour scheduler DAT {dat_id} is unreadable");
            continue;
        };
        for (tag, program) in screen_add_programs_in(&bytes) {
            add_programs.insert(dat_id, tag, program);
        }
    }
    let Ok(location) = root.resolve(SCHEDULER_FADE_DAT_ID) else {
        warn!("cutscene: fade scheduler DAT {SCHEDULER_FADE_DAT_ID} does not resolve");
        return;
    };
    let Ok(bytes) = std::fs::read(location.path_under(root)) else {
        warn!("cutscene: fade scheduler DAT {SCHEDULER_FADE_DAT_ID} is unreadable");
        return;
    };
    for (tag, program) in fade_programs_in(&bytes) {
        programs.insert(tag, program);
    }
}

/// Every routine of an already-read [`SCHEDULER_FADE_DAT_ID`] body that stages
/// a screen colour. Events start more of them than the zone fade's `fdo0` and
/// `fdi0`: the reference blacks the scene for an event that starts `fdo1` and
/// clears it on `fdi2`.
pub fn fade_programs_in(dat: &[u8]) -> Vec<(FourCc, FadeProgram)> {
    ffxi_dat::walk(dat)
        .flatten()
        .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
        .filter_map(|chunk| {
            let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
            let program = FadeProgram::from_scheduler(&routine, 1.0);
            (!program.is_empty()).then_some((chunk.name, program))
        })
        .collect()
}

/// Every routine of an already-read scheduler DAT body that stages an additive screen colour.
pub fn screen_add_programs_in(dat: &[u8]) -> Vec<(FourCc, FadeProgram)> {
    ffxi_dat::walk(dat)
        .flatten()
        .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
        .filter_map(|chunk| {
            let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
            let program = FadeProgram::additive_from_scheduler(&routine, 1.0);
            (!program.is_empty()).then_some((chunk.name, program))
        })
        .collect()
}

/// Synthetic fade and flash routines that the cutscene tests share.
#[cfg(any(test, feature = "test-support"))]
pub mod test_support {
    use ffxi_dat::scheduler::{
        Scheduler, SchedulerStage, ScreenColor, StageKind, TimedStage, SCREEN_COLOR_UNIT,
    };
    use ffxi_event::{FourCc, SCHEDULER_TAG_FADE_IN, SCHEDULER_TAG_FADE_OUT};

    use super::{FadeProgram, FadePrograms};

    // The DAT-authored destinations of ROM/62/110.DAT's fdo0/fdi0, asserted against the real
    // file by `real_dat_fade_tags_drive_to_black_and_back`.
    pub const FADE_OUT_DEST: [u8; 4] = [0, 0, 0, SCREEN_COLOR_UNIT];
    pub const FADE_IN_DEST: [u8; 4] = [
        SCREEN_COLOR_UNIT,
        SCREEN_COLOR_UNIT,
        SCREEN_COLOR_UNIT,
        0x00,
    ];
    pub const FADE_FRAMES: u16 = 30;

    pub fn screen_color_routine(name: FourCc, rgba: [u8; 4]) -> Scheduler {
        Scheduler {
            name,
            stages: vec![TimedStage {
                frame: 0,
                stage: SchedulerStage {
                    hand_off_to: None,
                    stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                    kind: StageKind::ScreenColorDrive,
                    raw_type: 0x0F,
                    delay_frames: FADE_FRAMES as i16,
                    duration_frames: FADE_FRAMES as i16,
                    id: [0; 4],
                    max_loops: 0,
                    transition_in: 0,
                    transition_out: 0,
                    model_transform: None,
                    follow_points: None,
                    screen_color: Some(ScreenColor { rgba }),
                    afterimage: None,
                    actor_fade: None,
                    idle_transition_time: None,
                    flinch_duration: None,
                    defend_pose: None,
                    model_visibility: None,
                    look: None,
                    death_motion_file_scope: None,
                    spell_effect: None,
                    random_group: None,
                    sound_range: None,
                    control_flow: None,
                    actor_rotation: None,
                    animation_mode: None,
                    hand: None,
                    turn_toward_step_degrees: None,
                    local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                    motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                    random_gate_bit: None,
                },
            }],
        }
    }

    pub fn synthetic_programs() -> FadePrograms {
        let mut programs = FadePrograms::default();
        for (tag, rgba) in [
            (SCHEDULER_TAG_FADE_OUT, FADE_OUT_DEST),
            (SCHEDULER_TAG_FADE_IN, FADE_IN_DEST),
        ] {
            programs.insert(
                tag,
                FadeProgram::from_scheduler(&screen_color_routine(tag, rgba), 1.0),
            );
        }
        programs
    }

    pub const FLASH_DAT_ID: u32 = 30_905;
    pub const FLASH_ON: FourCc = *b"who0";
    pub const FLASH_OFF: FourCc = *b"whi1";
    pub const WHITE_ADD: [u8; 4] = [0xFF, 0xFF, 0xFF, SCREEN_COLOR_UNIT];

    /// One 0x72 stage whose delay equals its duration, as DAT 30905 authors them.
    pub fn screen_add_routine(name: FourCc, rgba: [u8; 4], frames: u16) -> Scheduler {
        let mut routine = screen_color_routine(name, rgba);
        let timed = &mut routine.stages[0];
        timed.stage.delay_frames = frames as i16;
        timed.stage.kind = StageKind::ScreenColorAdd;
        timed.stage.raw_type = ffxi_dat::scheduler::SCREEN_COLOR_ADD_OPCODE;
        timed.stage.duration_frames = frames as i16;
        routine
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;
    use ffxi_event::SCHEDULER_TAG_FADE_OUT;

    #[test]
    fn a_half_fade_shows_half_the_displayed_brightness() {
        let mut fade = ScreenFade {
            tint: [0.5, 0.5, 0.5, 1.0],
            ..Default::default()
        };
        // Black over a white pixel at the overlay alpha, blended in linear light, then shown.
        let shown = Srgba::gamma_function_inverse(1.0 - fade.overlay_alpha());
        assert!((shown - 0.5).abs() < 0.005, "shown {shown}");
        assert_eq!(fade.opacity(), 0.5);
        fade.tint = SCREEN_TINT_IDENTITY;
        assert_eq!(fade.overlay_alpha(), 0.0);
        fade.tint = [0.0, 0.0, 0.0, 1.0];
        assert_eq!(fade.overlay_alpha(), 1.0);
    }

    #[test]
    fn an_event_end_during_the_departure_fade_never_reverses_it() {
        let programs = synthetic_programs();
        let mut fade = ScreenFade::default();
        fade.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.tick(0.1);
        let mid = fade.opacity();
        assert!(mid > 0.0 && mid < 1.0);
        fade.release(programs.fade_in());
        let mut last = mid;
        for _ in 0..300 {
            fade.tick(1.0 / 60.0);
            let now = fade.opacity();
            assert!(now >= last, "brightness returned before the zone change");
            last = now;
        }
        assert_eq!(last, 1.0);
        fade.clear();
        assert!(fade.is_clear());
    }

    /// The 16-byte slot is a C string: truncate at the first NUL, and a
    /// full-width name without one keeps all sixteen bytes.
    #[test]
    fn the_name_slot_truncates_at_the_first_nul() {
        assert_eq!(event_name_string(b"Sajj'aka\0\0\0\0\0\0\0\0"), "Sajj'aka");
        assert_eq!(event_name_string(&[0u8; 16]), "");
        let full: [u8; 16] = *b"SixteenBytes!!!!";
        assert_eq!(event_name_string(&full), "SixteenBytes!!!!");
    }

    #[test]
    fn a_release_with_no_loaded_program_snaps_rather_than_stranding() {
        let programs = synthetic_programs();
        let mut fade = ScreenFade::default();
        fade.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.tick(FADE_FRAMES as f32 / ROUTINE_FPS);
        assert_eq!(fade.opacity(), 1.0);

        fade.release(None);
        assert!(fade.is_clear());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_fade_tags_drive_to_black_and_back() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root
            .resolve(SCHEDULER_FADE_DAT_ID)
            .expect("fade scheduler DAT resolves");
        let bytes = std::fs::read(location.path_under(&root)).expect("fade scheduler DAT reads");

        let programs: HashMap<FourCc, FadeProgram> = fade_programs_in(&bytes).into_iter().collect();
        for (tag, dest) in [
            (SCHEDULER_TAG_FADE_OUT, FADE_OUT_DEST),
            (SCHEDULER_TAG_FADE_IN, FADE_IN_DEST),
        ] {
            let program = programs
                .get(&tag)
                .unwrap_or_else(|| panic!("{} is authored", String::from_utf8_lossy(&tag)));
            assert_eq!(program.steps.len(), 1);
            assert_eq!(program.latched(), Some(ScreenColor { rgba: dest }.tint()));
            assert_eq!(
                program.total_secs(),
                FADE_FRAMES as f32 / ROUTINE_FPS,
                "half a second per half at the 60Hz routine clock"
            );
        }

        let mut fade = ScreenFade::default();
        fade.start(programs.get(&SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.tick(FADE_FRAMES as f32 / ROUTINE_FPS);
        assert_eq!(fade.opacity(), 1.0, "fdo0 ends black");
        fade.start(programs.get(&SCHEDULER_TAG_FADE_IN).unwrap());
        fade.tick(FADE_FRAMES as f32 / ROUTINE_FPS);
        assert!(fade.is_clear(), "fdi0 ends clear");
    }

    #[test]
    fn colour_stages_split_between_the_fade_and_the_additive_programs() {
        let add = screen_add_routine(FLASH_ON, WHITE_ADD, 15);
        assert!(FadeProgram::from_scheduler(&add, 1.0).is_empty());
        let drive = screen_color_routine(SCHEDULER_TAG_FADE_OUT, FADE_OUT_DEST);
        assert!(FadeProgram::additive_from_scheduler(&drive, 1.0).is_empty());

        let program = FadeProgram::additive_from_scheduler(&add, 1.0);
        assert_eq!(program.steps.len(), 1);
        assert_eq!(program.steps[0].dest, [1.0, 1.0, 1.0, 0.0]);
    }

    /// Event DAT 30905 authors the cs 205 flash: `who0` ramps to full white over 15 frames
    /// from its cue, and `whi1` takes the colour back to nothing over 60.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_who0_and_whi1_flash_white_and_back() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(FLASH_DAT_ID).expect("DAT 30905 resolves");
        let bytes = std::fs::read(location.path_under(&root)).expect("DAT 30905 reads");
        let programs: HashMap<FourCc, FadeProgram> =
            screen_add_programs_in(&bytes).into_iter().collect();

        let on = programs.get(&FLASH_ON).expect("who0 stages a colour");
        assert_eq!(on.steps.len(), 1);
        assert_eq!(on.steps[0].start_secs, 0.0);
        assert_eq!(on.steps[0].duration_secs, 15.0 / ROUTINE_FPS);
        assert_eq!(on.steps[0].dest, [1.0, 1.0, 1.0, 0.0]);

        let off = programs.get(&FLASH_OFF).expect("whi1 stages a colour");
        assert_eq!(off.steps.len(), 1);
        assert_eq!(off.steps[0].start_secs, 0.0);
        assert_eq!(off.steps[0].duration_secs, 60.0 / ROUTINE_FPS);
        assert_eq!(off.steps[0].dest, [0.0; 4]);
    }

    /// The Bastok Markets storyline prompt (zone event 22) starts `fdo1` and
    /// ends on `fdi2`.
    #[test]
    fn real_dat_loads_the_event_fade_routines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(SCHEDULER_FADE_DAT_ID).expect("fade DAT");
        let bytes = std::fs::read(location.path_under(&root)).expect("fade DAT body");
        let programs: std::collections::HashMap<_, _> =
            fade_programs_in(&bytes).into_iter().collect();
        let mut fade = ScreenFade::default();
        let out = programs.get(b"fdo1").expect("fdo1 stages a screen colour");
        fade.start(out);
        fade.tick(out.total_secs());
        assert_eq!(fade.opacity(), 1.0, "fdo1 ends black");
        let back = programs.get(b"fdi2").expect("fdi2 stages a screen colour");
        fade.start(back);
        fade.tick(back.total_secs());
        assert!(fade.is_clear(), "fdi2 ends clear");
    }
}

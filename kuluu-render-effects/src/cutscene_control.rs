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
use kuluu_render_core::snapshot::{EventLog, SceneState};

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

    /// The stage 0x51 steps of `routine`, which drive [`FrameFade`].
    pub fn frame_from_scheduler(routine: &Scheduler, speed_ratio: f32) -> Self {
        Self::from_kind(routine, speed_ratio, StageKind::FrameColorDrive, |c| {
            c.tint()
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

    /// Judged on RGB only: the authored `fdi0` lands on alpha 0, so an exact compare
    /// against [`SCREEN_TINT_IDENTITY`] never matches the one program that does end
    /// clear.
    fn ends_clear(&self) -> bool {
        self.latched().is_some_and(rgb_is_identity)
    }
}

/// Whether the multiply leaves every channel alone. A mean would call a tint such as
/// `(1.33, 1.0, 0.71)` clear.
fn rgb_is_identity(tint: [f32; 4]) -> bool {
    tint[..3] == SCREEN_TINT_IDENTITY[..3]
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
    kept: bool,
    carried: bool,
}

/// The darkness that counts as black when a zone change takes the screen.
const CARRY_BLACK_OPACITY: f32 = 0.9;

/// Present when the app has an owner that drops a carried black which no fade takes over
/// ([`ScreenFade::drop_carried`]). Without it a zone change clears the screen colour.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CarryBlackAcrossZone;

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
            kept: false,
            carried: false,
        }
    }
}

impl ScreenFade {
    pub fn tint(&self) -> [f32; 4] {
        self.run.as_ref().map_or(self.tint, FadeRun::tint)
    }

    /// How dark the screen colour is on average, 0 for none .. 1 black. The picture is the
    /// per-channel multiply of [`Self::tint`]; this grey level is only for callers that ask
    /// whether the scene is black. It equals the multiply for a neutral grey tint.
    pub fn opacity(&self) -> f32 {
        let tint = self.tint();
        let mean = (tint[0] + tint[1] + tint[2]) / 3.0;
        (1.0 - mean).clamp(0.0, 1.0)
    }

    pub fn is_clear(&self) -> bool {
        rgb_is_identity(self.tint())
    }

    /// Whether a program is driving the tint now.
    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    pub fn start(&mut self, program: &FadeProgram) {
        if program.is_empty() {
            return;
        }
        self.carried = false;
        self.run = Some(FadeRun {
            from: self.tint(),
            program: program.clone(),
            elapsed: 0.0,
        });
    }

    /// The zone changed. A black that an event drew stays, and the next fade routine ramps from
    /// it, as the reference keeps its screen colour across the change
    /// (docs/charts/transport-arrival-black-time.md). Any other colour clears, the black of a
    /// walked zone line included. `event_running` says an event was still open.
    pub fn carry_black_or_clear(&mut self, event_running: bool) {
        let event_owns = self.carried
            || self.kept
            || self.pending_release.is_some()
            || (event_running && !self.is_clear());
        if !event_owns || self.opacity() < CARRY_BLACK_OPACITY {
            self.clear();
            return;
        }
        let tint = self.tint();
        self.clear();
        self.tint = tint;
        self.carried = true;
    }

    /// Whether the screen still shows the black of the last zone, untouched by any fade.
    pub fn is_carried(&self) -> bool {
        self.carried
    }

    /// Clears a carried black that no fade will take over.
    pub fn drop_carried(&mut self) {
        if self.carried {
            self.clear();
        }
    }

    /// Snap back to an untinted screen. The teardown for exits with no picture to preserve.
    pub fn clear(&mut self) {
        self.tint = SCREEN_TINT_IDENTITY;
        self.run = None;
        self.held_secs = 0.0;
        self.pending_release = None;
        self.kept = false;
        self.carried = false;
    }

    /// Keep the screen colour past the end of the running event (opcode 0x30).
    pub fn keep_after_end(&mut self) {
        self.kept = true;
    }

    /// The server released the running event: a screen colour that already reached black
    /// stays past the event end, as [`Self::keep_after_end`] does. A fade that has not
    /// reached black, or another tint, ends as usual.
    pub fn hold_black_after_end(&mut self) {
        if self.run.is_none() && self.opacity() >= 1.0 {
            self.kept = true;
        }
    }

    /// A new event starts: its end releases the screen again.
    pub fn begin_event(&mut self) {
        self.kept = false;
    }

    /// End the session's hold on the screen. Plays the authored fade-in when one is
    /// available so a scene that ended dark recovers the way retail's does, and snaps
    /// otherwise. Only [`Self::keep_after_end`] and [`Self::hold_black_after_end`] let a
    /// fade outlive the event that started it, and [`Self::carry_black_or_clear`] keeps its
    /// black across a zone change.
    pub fn release(&mut self, fade_in: Option<&FadeProgram>) {
        if self.kept || self.carried {
            return;
        }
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
        if self.kept || self.is_clear() {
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

/// The second screen colour (stage 0x51), laid over the finished frame with the HUD, chat
/// and windows in it. Events clear it with their own `fdis`; an event end, a zone change or a
/// lost session clears it here, so the player is never left behind it.
#[derive(Resource, Debug, Clone)]
pub struct FrameFade {
    tint: [f32; 4],
    run: Option<FadeRun>,
}

impl Default for FrameFade {
    fn default() -> Self {
        Self {
            tint: SCREEN_TINT_IDENTITY,
            run: None,
        }
    }
}

impl FrameFade {
    pub fn tint(&self) -> [f32; 4] {
        self.run.as_ref().map_or(self.tint, FadeRun::tint)
    }

    pub fn is_clear(&self) -> bool {
        rgb_is_identity(self.tint())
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

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some(run) = self.run.as_mut() {
            run.elapsed += dt;
            if run.finished() {
                self.tint = run.tint();
                self.run = None;
            }
        }
    }
}

/// The persistent colour added over the scene (stage 0x72), and whatever is driving it.
///
/// Every stage 0x72 a routine fires drives it through [`ScreenAddStage`]: event DAT 30905
/// `who0` ramps it to full white and `whi1` back to nothing. The reference adds the colour to
/// the scene and clamps
/// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json). Like
/// [`ScreenFade`] it latches, so [`kuluu_render_world::cutscene::release_cutscene_control`] and every event exit
/// clear it.
///
/// Each frame the reference resets the drawn colour to the stage 0x72 base, then sec3 0x60
/// elements add to it with a saturating add per channel. The particle simulator sets that sum
/// with [`Self::set_flash`] every frame, so it never latches.
#[derive(Resource, Debug, Clone)]
pub struct ScreenAdd {
    /// The stage 0x72 registers: RGB, then alpha. The reference steps them separately and
    /// draws their product, so a ramp of both peaks above a ramp of the product.
    color: [f32; 4],
    run: Option<FadeRun>,
    flash: [f32; 3],
}

/// The alpha register at rest: the reference holds it at full once the colour is back to none.
const SCREEN_ADD_ALPHA_REST: f32 = 1.0;

impl Default for ScreenAdd {
    fn default() -> Self {
        Self {
            color: [0.0, 0.0, 0.0, SCREEN_ADD_ALPHA_REST],
            run: None,
            flash: [0.0; 3],
        }
    }
}

impl ScreenAdd {
    /// The RGB added to the scene now, 0.0 for none.
    pub fn color(&self) -> [f32; 3] {
        let base = self.base();
        std::array::from_fn(|i| (base[i] + self.flash[i]).min(1.0))
    }

    /// The stage 0x72 colour alone, without this frame's element flash.
    pub fn base(&self) -> [f32; 3] {
        let [r, g, b, alpha] = self.run.as_ref().map_or(self.color, FadeRun::tint);
        [r * alpha, g * alpha, b * alpha]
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

    /// Whether a stage 0x72 ramp is running now.
    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// Ramps the RGB and alpha registers linearly, each on its own, from where they are now to
    /// `dest_rgb` and `dest_alpha` over `duration_secs`, then latches them there. The drawn base
    /// is their product. A stage ramps from its fire frame: `whi1` (delay 60, duration 60) began
    /// to fade at its cue in the reference
    /// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json, flash_fit).
    pub fn drive(&mut self, dest_rgb: [f32; 3], dest_alpha: f32, duration_secs: f32) {
        let [r, g, b] = dest_rgb;
        self.start(&FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs,
                dest: [r, g, b, dest_alpha],
            }],
        });
    }

    fn start(&mut self, program: &FadeProgram) {
        if program.is_empty() {
            return;
        }
        let from = self.run.as_ref().map_or(self.color, FadeRun::tint);
        self.run = Some(FadeRun {
            from,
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

/// One stage 0x72 that a running routine fired. The scheduler runtime writes it for every
/// routine and DAT, nested or not, so [`apply_screen_add_stages`] is the one place that drives
/// [`ScreenAdd`] from a stage.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct ScreenAddStage {
    /// The name of the routine that fired the stage.
    pub routine: FourCc,

    /// The added RGB the stage ramps to; see [`ScreenColor::added`]. It is the product of
    /// [`Self::dest_rgb`] and [`Self::dest_alpha`].
    pub dest: [f32; 3],

    /// The RGB register the stage ramps to: each DAT byte over 255.
    pub dest_rgb: [f32; 3],

    /// The alpha register the stage ramps to. The reference holds twice the DAT byte.
    pub dest_alpha: f32,

    /// The ramp length, after the cue's duration operand has scaled it.
    pub duration_secs: f32,
}

impl ScreenAddStage {
    /// The [`StageKind::ScreenColorAdd`] stage of `timed`, or `None` for any other stage.
    pub fn of(routine: FourCc, timed: &ffxi_dat::scheduler::TimedStage) -> Option<Self> {
        if timed.stage.kind != StageKind::ScreenColorAdd {
            return None;
        }
        let color = timed.stage.screen_color?;
        Some(Self {
            routine,
            dest: color.added(),
            dest_rgb: [0, 1, 2].map(|i| f32::from(color.rgba[i]) / f32::from(u8::MAX)),
            dest_alpha: f32::from(color.rgba[3]) * 2.0 / f32::from(u8::MAX),
            duration_secs: timed.stage.duration_u32() as f32 / ROUTINE_FPS,
        })
    }
}

/// One stage 0x0F (`ScreenColorDrive`) that a running routine of an event or zone DAT fired.
/// The fade routines of [`SCHEDULER_FADE_DAT_ID`] reach [`ScreenFade`] through
/// [`FadePrograms`] instead, because no actor runs them. Event DAT 57176 `fi60` (Southern
/// San d'Oria [S] cs 155) fades the opening in from black this way.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct ScreenFadeStage {
    /// The name of the routine that fired the stage.
    pub routine: FourCc,

    /// The tint the stage drives to; see [`ScreenColor::tint`].
    pub dest: [f32; 4],

    /// The drive length, after the cue's duration operand has scaled it.
    pub duration_secs: f32,
}

impl ScreenFadeStage {
    /// The [`StageKind::ScreenColorDrive`] stage of `timed`, or `None` for any other stage.
    pub fn of(routine: FourCc, timed: &ffxi_dat::scheduler::TimedStage) -> Option<Self> {
        if timed.stage.kind != StageKind::ScreenColorDrive {
            return None;
        }
        let color = timed.stage.screen_color?;
        Some(Self {
            routine,
            dest: color.tint(),
            duration_secs: timed.stage.duration_u32() as f32 / ROUTINE_FPS,
        })
    }

    fn program(&self) -> FadeProgram {
        FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs: self.duration_secs,
                dest: self.dest,
            }],
        }
    }
}

/// The number of entries [`ScreenColourCueLog`] keeps.
pub const SCREEN_COLOUR_CUE_LOG_LEN: usize = 16;

/// What one [`ScreenColourCueLog`] entry records.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScreenColourCueKind {
    /// A LOADEVENTSCHEDULER2 cue.
    Scheduler { dat_id: u32, duration: u16 },

    /// A MAPSCHEDULOR cue, which names a routine of the zone's scene files.
    ZoneScheduler { zone_id: u16 },

    /// A [`ScreenAddStage`] that drove [`ScreenAdd`].
    AddStage { dest: [f32; 3], duration_secs: f32 },

    /// A [`ScreenFadeStage`] that drove [`ScreenFade`].
    FadeStage { dest: [f32; 4], duration_secs: f32 },

    /// An event exit, zone change or disconnect that cleared [`ScreenAdd`].
    Cleared { reason: &'static str },
}

/// One entry of [`ScreenColourCueLog`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenColourCue {
    /// Host seconds since startup when the entry was written.
    pub t: f64,
    pub kind: ScreenColourCueKind,

    /// The routine name, or blank for a clear.
    pub tag: FourCc,

    /// For a cue: whether a later stage 0x72 or 0x0F of the same routine name drove
    /// [`ScreenAdd`] or [`ScreenFade`].
    /// Always true for a [`ScreenColourCueKind::AddStage`] or [`ScreenColourCueKind::FadeStage`].
    pub applied: bool,
}

/// The last [`SCREEN_COLOUR_CUE_LOG_LEN`] scheduler cues, screen-add stages, screen-fade stages
/// and clears, oldest first. The key-drive `screen_colour` query reads it to show which cue drove the colour.
#[derive(Resource, Debug, Default, Clone)]
pub struct ScreenColourCueLog {
    entries: std::collections::VecDeque<ScreenColourCue>,
}

impl ScreenColourCueLog {
    pub fn entries(&self) -> impl Iterator<Item = &ScreenColourCue> {
        self.entries.iter()
    }

    fn push(&mut self, t: f64, kind: ScreenColourCueKind, tag: FourCc) {
        if self.entries.len() == SCREEN_COLOUR_CUE_LOG_LEN {
            self.entries.pop_front();
        }
        let applied = matches!(
            kind,
            ScreenColourCueKind::AddStage { .. } | ScreenColourCueKind::FadeStage { .. }
        );
        self.entries.push_back(ScreenColourCue {
            t,
            kind,
            tag,
            applied,
        });
    }

    /// Marks the newest unapplied cue for `routine` as applied.
    fn mark_applied(&mut self, routine: FourCc) {
        if let Some(cue) = self.entries.iter_mut().rev().find(|c| {
            !c.applied
                && c.tag == routine
                && !matches!(
                    c.kind,
                    ScreenColourCueKind::AddStage { .. }
                        | ScreenColourCueKind::FadeStage { .. }
                        | ScreenColourCueKind::Cleared { .. }
                )
        }) {
            cue.applied = true;
        }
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
    frame_by_tag: HashMap<FourCc, FadeProgram>,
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

    pub fn frame(&self, tag: FourCc) -> Option<&FadeProgram> {
        self.frame_by_tag.get(&tag)
    }

    pub fn insert_frame(&mut self, tag: FourCc, program: FadeProgram) {
        self.frame_by_tag.insert(tag, program);
    }
}

pub fn tick_screen_fade(
    time: Res<Time>,
    mut fade: ResMut<ScreenFade>,
    mut add: ResMut<ScreenAdd>,
    mut frame: ResMut<FrameFade>,
) {
    if frame.run.is_some() {
        frame.tick(time.delta_secs());
    }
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
    (mut mode, state, carries): (
        ResMut<CutsceneMode>,
        Option<Res<SceneState>>,
        Option<Res<CarryBlackAcrossZone>>,
    ),
    (programs, mut fade, mut frame): (Res<FadePrograms>, ResMut<ScreenFade>, ResMut<FrameFade>),
    (mut add, mut log, real): (
        ResMut<ScreenAdd>,
        ResMut<ScreenColourCueLog>,
        Option<Res<Time<Real>>>,
    ),
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    mut names: ResMut<EventNameOverrides>,
) {
    let now = real.map_or(0.0, |real| real.elapsed_secs_f64());
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::CutsceneStarted { event_id } => {
                debug!(
                    event_id,
                    was_active = mode.active,
                    "cutscene mode: event start"
                );
                mode.end();
                mode.active = true;
                fade.begin_event();
            }
            ViewerEvent::Cutscene { cue } => {
                apply_cue(cue, &programs, &mut mode, &mut fade);
                apply_frame_cue(cue, &programs, &mut frame);
                log_scheduler_cue(cue, now, &mut log);
                if let CutsceneCue::EntityName { actor, name } = cue {
                    if let Some(id) = cutscene_actor_server_id(table.self_id(), *actor) {
                        // The reference gives a monipulator no event name.
                        if !table.get(id).is_some_and(|r| r.entity.monstrosity) {
                            names.set(id, event_name_string(name));
                        }
                    }
                }
            }
            ViewerEvent::CutsceneEnded => {
                debug!(was_active = mode.active, "cutscene mode: event end");
                mode.end();
                fade.release(programs.fade_in());
                frame.clear();
                clear_screen_add(&mut add, &mut log, now, "cutscene_ended");
            }
            ViewerEvent::ActorNameRewritten { id } | ViewerEvent::EntityRemoved { id } => {
                names.remove(*id);
            }
            // Belt and braces: the producer guarantees a CutsceneEnded on both of these, so
            // reaching them with the screen still held means that guarantee broke.
            event @ (ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. }) => {
                debug!(
                    was_active = mode.active,
                    "cutscene mode: zone change or disconnect"
                );
                if carries.is_some() && matches!(event, ViewerEvent::ZoneChanged { .. }) {
                    fade.carry_black_or_clear(mode.active);
                } else {
                    fade.clear();
                }
                mode.end();
                frame.clear();
                clear_screen_add(&mut add, &mut log, now, "zone_changed_or_disconnected");
                names.clear();
            }
            _ => {}
        }
    }
    *cursor = total;
    if let Some(state) = state {
        if mode.control_lock != state.snapshot.control_lock {
            mode.control_lock = state.snapshot.control_lock;
        }
    }
}

/// Drives [`ScreenAdd`] from each stage 0x72 the scheduler runtime fired. Runs after
/// [`drain_cutscene_events`], so a stage that fires in the frame of an event exit still applies.
pub fn apply_screen_add_stages(
    mut stages: MessageReader<ScreenAddStage>,
    mut add: ResMut<ScreenAdd>,
    mut log: ResMut<ScreenColourCueLog>,
    real: Option<Res<Time<Real>>>,
) {
    let now = real.map_or(0.0, |real| real.elapsed_secs_f64());
    for stage in stages.read() {
        debug!(
            routine = %String::from_utf8_lossy(&stage.routine),
            dest = ?stage.dest,
            duration_secs = stage.duration_secs,
            "cutscene: additive screen colour stage"
        );
        add.drive(stage.dest_rgb, stage.dest_alpha, stage.duration_secs);
        log.mark_applied(stage.routine);
        log.push(
            now,
            ScreenColourCueKind::AddStage {
                dest: stage.dest,
                duration_secs: stage.duration_secs,
            },
            stage.routine,
        );
    }
}

/// Drives [`ScreenFade`] from each stage 0x0F that a routine of an event or zone DAT fired.
/// Each stage drives from the current tint, as one step of a [`FadeProgram`] does.
pub fn apply_screen_fade_stages(
    mut stages: MessageReader<ScreenFadeStage>,
    mut fade: ResMut<ScreenFade>,
    mut log: ResMut<ScreenColourCueLog>,
    real: Option<Res<Time<Real>>>,
) {
    let now = real.map_or(0.0, |real| real.elapsed_secs_f64());
    for stage in stages.read() {
        debug!(
            routine = %String::from_utf8_lossy(&stage.routine),
            dest = ?stage.dest,
            duration_secs = stage.duration_secs,
            "cutscene: screen colour drive stage"
        );
        fade.start(&stage.program());
        log.mark_applied(stage.routine);
        log.push(
            now,
            ScreenColourCueKind::FadeStage {
                dest: stage.dest,
                duration_secs: stage.duration_secs,
            },
            stage.routine,
        );
    }
}

fn log_scheduler_cue(cue: &CutsceneCue, now: f64, log: &mut ScreenColourCueLog) {
    match *cue {
        CutsceneCue::Scheduler {
            dat_id,
            tag,
            duration,
            ..
        } => log.push(
            now,
            ScreenColourCueKind::Scheduler { dat_id, duration },
            tag,
        ),
        CutsceneCue::ZoneScheduler { key, zone_id, .. } => {
            log.push(now, ScreenColourCueKind::ZoneScheduler { zone_id }, key);
        }
        _ => {}
    }
}

fn clear_screen_add(
    add: &mut ScreenAdd,
    log: &mut ScreenColourCueLog,
    now: f64,
    reason: &'static str,
) {
    if !add.is_clear() || add.is_running() {
        log.push(now, ScreenColourCueKind::Cleared { reason }, [0; 4]);
    }
    add.clear();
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

/// Display names events gave actors (0xB5 case 0, fed by an inline literal or
/// the s2c 0x005D PENDINGSTR table), keyed by entity server id. The nameplate
/// pass reads these ahead of the entity-table record. The reference writes the
/// name onto the actor, so the event's end keeps it. It goes when the server
/// writes the name again, when the actor despawns, and at a zone change or
/// session loss
/// (docs/packet-audit-static-answers-implement-2d89-w140-20261228.json).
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

    pub fn remove(&mut self, id: u32) {
        self.names.remove(&id);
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
        CutsceneCue::WeatherFactorHold { hold } => mode.weather_factor_held = hold,
        CutsceneCue::PresentationKeep => fade.keep_after_end(),
        CutsceneCue::ScreenColourHold => fade.hold_black_after_end(),
        CutsceneCue::HudHide { hide } => mode.hud_event = Some(hide),
        CutsceneCue::KeyItemView { id } => mode.key_item_view = id,
        CutsceneCue::TargetGauge { gauge } => mode.target_gauge = gauge,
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

/// Starts the [`FrameFade`] drive of a fade-DAT cue. A tag may stage either colour.
fn apply_frame_cue(cue: &CutsceneCue, programs: &FadePrograms, frame: &mut FrameFade) {
    let CutsceneCue::Scheduler {
        dat_id,
        tag,
        duration,
        ..
    } = *cue
    else {
        return;
    };
    if dat_id != SCHEDULER_FADE_DAT_ID {
        return;
    }
    let Some(program) = programs.frame(tag) else {
        return;
    };
    let ratio = scheduler_speed_ratio(duration, fade_total_frames(program));
    if ratio == 1.0 {
        frame.start(program);
    } else {
        frame.start(&scaled(program, ratio));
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
pub fn load_fade_programs(root: Res<CutsceneFadeDatRoot>, mut programs: ResMut<FadePrograms>) {
    *programs = FadePrograms::default();
    let Some(root) = root.0.as_ref() else {
        return;
    };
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
    for (tag, program) in frame_programs_in(&bytes) {
        programs.insert_frame(tag, program);
    }
}

/// Every routine of an already-read [`SCHEDULER_FADE_DAT_ID`] body that stages
/// a screen colour. Events start more of them than the zone fade's `fdo0` and
/// `fdi0`: the reference blacks the scene for an event that starts `fdo1` and
/// clears it on `fdi2`.
pub fn fade_programs_in(dat: &[u8]) -> Vec<(FourCc, FadeProgram)> {
    programs_in(dat, FadeProgram::from_scheduler)
}

/// Every routine of a [`SCHEDULER_FADE_DAT_ID`] body that stages the whole-frame colour.
pub fn frame_programs_in(dat: &[u8]) -> Vec<(FourCc, FadeProgram)> {
    programs_in(dat, FadeProgram::frame_from_scheduler)
}

fn programs_in(dat: &[u8], read: fn(&Scheduler, f32) -> FadeProgram) -> Vec<(FourCc, FadeProgram)> {
    ffxi_dat::walk(dat)
        .flatten()
        .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
        .filter_map(|chunk| {
            let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
            let program = read(&routine, 1.0);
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
                    clock_window: None,
                    hand_off_to: None,
                    routine_call: 0,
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
                    flinch_blend: None,
                    knockback: None,
                    defend_pose: None,
                    model_visibility: None,
                    look: None,
                    death_motion_file_scope: None,
                    spell_effect: None,
                    light_multiplier: None,
                    random_group: None,
                    sound_range: None,
                    control_flow: None,
                    actor_rotation: None,
                    animation_mode: None,
                    hand: None,
                    turn_toward_step_degrees: None,
                    overlay: None,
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

    /// A one-stage stage 0x51 program that drives the frame colour to `rgba`.
    pub fn frame_program(tag: FourCc, rgba: [u8; 4]) -> FadeProgram {
        let mut routine = screen_color_routine(tag, rgba);
        routine.stages[0].stage.kind = StageKind::FrameColorDrive;
        FadeProgram::frame_from_scheduler(&routine, 1.0)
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

    fn black_at_event_end(programs: &FadePrograms) -> ScreenFade {
        let mut fade = ScreenFade::default();
        fade.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.tick(10.0);
        fade.release(programs.fade_in());
        fade
    }

    /// The Manaclipper ride's event ends black, the zone changes twice on the wire (left, then
    /// entered), an arrival event ends, and only then does a routine fade in.
    #[test]
    fn an_events_black_is_carried_across_the_zone_change_to_the_next_fade() {
        let programs = synthetic_programs();
        let mut fade = black_at_event_end(&programs);
        fade.carry_black_or_clear(false);
        fade.carry_black_or_clear(false);
        fade.begin_event();
        fade.release(programs.fade_in());
        fade.tick(10.0);
        assert!(fade.is_carried());
        assert_eq!(fade.opacity(), 1.0);
        fade.start(programs.get(SCHEDULER_TAG_FADE_IN).unwrap());
        assert!(!fade.is_carried());
        assert_eq!(fade.opacity(), 1.0, "the ramp starts from black");
        fade.tick(10.0);
        assert!(fade.is_clear());
    }

    #[test]
    fn a_key_item_cue_replaces_and_closes_the_shown_page() {
        let (mut mode, mut fade) = (CutsceneMode::default(), ScreenFade::default());
        let programs = synthetic_programs();
        for id in [Some(2842), Some(2614), None] {
            apply_cue(
                &CutsceneCue::KeyItemView { id },
                &programs,
                &mut mode,
                &mut fade,
            );
            assert_eq!(mode.key_item_view, id);
        }
    }

    #[test]
    fn a_target_gauge_cue_replaces_and_closes_the_shown_gauge() {
        let (mut mode, mut fade) = (CutsceneMode::default(), ScreenFade::default());
        let programs = synthetic_programs();
        let gauge = |percent| kuluu_snapshot::EventTargetGauge {
            name: *b"Boko\0\0\0\0\0\0\0\0\0\0\0\0",
            percent,
        };
        for gauge in [Some(gauge(100)), Some(gauge(40)), None] {
            apply_cue(
                &CutsceneCue::TargetGauge { gauge },
                &programs,
                &mut mode,
                &mut fade,
            );
            assert_eq!(mode.target_gauge, gauge);
        }
    }

    #[test]
    fn a_black_that_no_event_drew_clears_at_the_zone_change() {
        let programs = synthetic_programs();
        let mut zone_line = ScreenFade::default();
        zone_line.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        zone_line.tick(10.0);
        zone_line.carry_black_or_clear(false);
        assert!(zone_line.is_clear() && !zone_line.is_carried());

        let mut dropped = black_at_event_end(&programs);
        dropped.carry_black_or_clear(false);
        dropped.drop_carried();
        assert!(dropped.is_clear() && !dropped.is_carried());
    }

    /// Zone 48 event 5 `lam0` is a red tint with a mean below 1; `(170, 128, 128)` has one above 1.
    #[test]
    fn a_tint_is_clear_only_when_every_channel_is_identity() {
        for rgba in [
            [143, 91, 97, 128],
            [170, 128, 128, 128],
            [160, 120, 104, 128],
        ] {
            let fade = ScreenFade {
                tint: ScreenColor { rgba }.tint(),
                ..Default::default()
            };
            assert!(!fade.is_clear(), "{rgba:?}");
        }
        let fade = ScreenFade {
            tint: ScreenColor { rgba: FADE_IN_DEST }.tint(),
            ..Default::default()
        };
        assert!(fade.is_clear());
    }

    #[test]
    fn an_event_end_returns_a_tinted_screen_to_identity() {
        let programs = synthetic_programs();
        let mut fade = ScreenFade::default();
        fade.start(&FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs: 0.0,
                dest: ScreenColor {
                    rgba: [170, 128, 128, 128],
                }
                .tint(),
            }],
        });
        fade.tick(1.0 / ROUTINE_FPS);
        assert!(!fade.is_clear());
        fade.release(programs.fade_in());
        fade.tick(FADE_FRAMES as f32 / ROUTINE_FPS);
        assert!(fade.is_clear(), "{:?}", fade.tint());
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
    fn a_kept_screen_stays_black_past_the_event_end_until_the_next_event() {
        let programs = synthetic_programs();
        let mut fade = ScreenFade::default();
        fade.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.keep_after_end();
        fade.release(programs.fade_in());
        for _ in 0..(SCREEN_FADE_MAX_HOLD_SECS as u32 + 10) {
            fade.tick(1.0);
        }
        assert_eq!(fade.opacity(), 1.0);

        fade.begin_event();
        fade.release(None);
        assert!(fade.is_clear());

        fade.start(programs.get(SCHEDULER_TAG_FADE_OUT).unwrap());
        fade.tick(FADE_FRAMES as f32 / ROUTINE_FPS);
        fade.keep_after_end();
        fade.clear();
        assert!(fade.is_clear(), "a zone change or session loss clears it");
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
    fn colour_stages_split_between_the_fade_and_the_additive_stage() {
        let add = screen_add_routine(FLASH_ON, WHITE_ADD, 15);
        assert!(FadeProgram::from_scheduler(&add, 1.0).is_empty());
        let drive = screen_color_routine(SCHEDULER_TAG_FADE_OUT, FADE_OUT_DEST);
        assert_eq!(ScreenAddStage::of(drive.name, &drive.stages[0]), None);

        let stage = ScreenAddStage::of(add.name, &add.stages[0]).expect("0x72 stage");
        assert_eq!(stage.dest, [1.0, 1.0, 1.0]);
        assert_eq!(stage.duration_secs, 15.0 / ROUTINE_FPS);
    }

    #[test]
    fn a_stage_ramps_from_the_current_base_and_latches() {
        let mut add = ScreenAdd::default();
        add.drive([1.0; 3], 1.0, 1.0);
        add.tick(0.5);
        assert_eq!(add.color(), [0.5; 3]);
        add.tick(0.5);
        assert_eq!(add.color(), [1.0; 3]);
        assert!(!add.is_running());
        add.drive([0.0; 3], 1.0, 2.0);
        add.tick(0.5);
        assert_eq!(add.color(), [0.75; 3]);
    }

    /// Zone 31 cs 15 W2 (`sn01`): the reference steps alpha 0xfe to 0x28 and rgb 0x01 to 0x80
    /// separately, so the drawn product peaks near 0.13 mid-ramp and ends at 0.078.
    #[test]
    fn separate_alpha_and_rgb_ramps_peak_above_the_end_value() {
        let mut add = ScreenAdd::default();
        let rgb = |c: u8| [f32::from(c) / 255.0; 3];
        add.drive(rgb(0x01), f32::from(0xfe_u8) / 255.0, 0.01);
        add.tick(0.01);
        assert!((add.base()[0] - 0.004).abs() < 1e-3);
        let stage = ScreenAddStage {
            routine: *b"sn01",
            dest: [0.0; 3],
            dest_rgb: rgb(0x80),
            dest_alpha: f32::from(0x28_u8) / 255.0,
            duration_secs: 1.0,
        };
        add.drive(stage.dest_rgb, stage.dest_alpha, stage.duration_secs);
        let mut peak = 0.0_f32;
        for _ in 0..100 {
            add.tick(0.01);
            peak = peak.max(add.base()[0]);
        }
        assert!((0.11..0.16).contains(&peak), "peak {peak}");
        assert!(
            (add.base()[0] - 0.0788).abs() < 1e-3,
            "end {}",
            add.base()[0]
        );
    }

    /// The cue log marks the newest unapplied cue of a routine once its stage drives the
    /// colour, and keeps only the last [`SCREEN_COLOUR_CUE_LOG_LEN`] entries.
    #[test]
    fn the_cue_log_marks_the_cue_its_stage_applied() {
        let mut log = ScreenColourCueLog::default();
        let cue = ScreenColourCueKind::Scheduler {
            dat_id: FLASH_DAT_ID,
            duration: 0,
        };
        log.push(1.0, cue, *b"who1");
        log.push(1.5, cue, *b"whi1");
        log.mark_applied(*b"who1");
        let applied: Vec<_> = log.entries().map(|c| (c.tag, c.applied)).collect();
        assert_eq!(applied, [(*b"who1", true), (*b"whi1", false)]);
        for _ in 0..SCREEN_COLOUR_CUE_LOG_LEN {
            log.push(2.0, cue, *b"next");
        }
        assert_eq!(log.entries().count(), SCREEN_COLOUR_CUE_LOG_LEN);
        assert!(log.entries().all(|c| c.tag == *b"next"));
    }

    /// Event DAT 30905 authors the cs 205 flash and the zone 31 cs 15 whiteout: `who0` and `who1`
    /// ramp the added colour to full white, and `whi1` takes it back to nothing over 60 frames.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_who_and_whi1_stage_white_and_back() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(FLASH_DAT_ID).expect("DAT 30905 resolves");
        let bytes = std::fs::read(location.path_under(&root)).expect("DAT 30905 reads");
        let stages: HashMap<FourCc, Vec<ScreenAddStage>> = ffxi_dat::walk(&bytes)
            .flatten()
            .filter(|chunk| chunk.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8)
            .filter_map(|chunk| {
                let routine = Scheduler::parse(chunk.name, chunk.data).ok()?;
                let stages: Vec<_> = routine
                    .stages
                    .iter()
                    .filter_map(|timed| ScreenAddStage::of(chunk.name, timed))
                    .collect();
                Some((chunk.name, stages))
            })
            .collect();

        let on = &stages[&FLASH_ON];
        assert_eq!(on.len(), 1);
        assert_eq!(on[0].duration_secs, 15.0 / ROUTINE_FPS);
        assert_eq!(on[0].dest, [1.0; 3]);

        let who1 = &stages[b"who1"];
        assert_eq!(who1.len(), 1, "who1 fires one 0x72");
        assert_eq!(who1[0].dest, [1.0; 3]);
        assert_eq!(who1[0].duration_secs, 60.0 / ROUTINE_FPS);

        let off = &stages[&FLASH_OFF];
        assert_eq!(off.len(), 1);
        assert_eq!(off[0].duration_secs, 60.0 / ROUTINE_FPS);
        assert_eq!(off[0].dest, [0.0; 3]);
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

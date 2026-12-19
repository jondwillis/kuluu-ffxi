//! Event-script staging: the screen fade and cutscene mode.
//!
//! The session produces [`ViewerEvent::CutsceneStarted`] / [`ViewerEvent::Cutscene`] /
//! [`ViewerEvent::CutsceneEnded`]; this module renders the two effects that are the
//! renderer's own — the persistent full-screen colour a `fdo0`/`fdi0` scheduler drives,
//! and the HUD/camera surrender a `CameraLock` cue asks for.
//!
//! Retail latches the fade: `ScreenColorDriveTask`'s destructor snaps the screen colour to
//! the destination and nothing drives it back on its own, so every session exit here must
//! end at [`SCREEN_TINT_IDENTITY`] or the player is left behind a black screen.
//!
//! The additive screen colour (stage 0x72, [`ScreenAdd`]) latches the same way, so every
//! session exit also clears it.

use std::collections::HashMap;

use bevy::picking::Pickable;
use bevy::prelude::*;

use ffxi_dat::scheduler::{Scheduler, ScreenColor, StageKind};
use ffxi_event::{FourCc, SCHEDULER_FADE_DAT_ID, SCHEDULER_TAG_FADE_IN};
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use crate::hud_hide::{HudHidden, HudHideExempt};
use crate::scheduler_runtime::ROUTINE_FPS;
use crate::snapshot::EventLog;
use crate::vana_time::{ClockHoldOrigin, VanaClock};

/// The screen colour that leaves the scene alone, in
/// [`ffxi_dat::scheduler::ScreenColor::tint`] units.
pub const SCREEN_TINT_IDENTITY: [f32; 4] = [1.0; 4];

/// Just above the scaled scene image (`graphics::render_scale`, `i32::MIN`) and
/// under every HUD node. The fade colours the scene: the reference draws its
/// chat log, party frame and event query window over an event's black screen.
pub(crate) const SCREEN_FADE_Z: i32 = i32::MIN + 1;

/// research/XIClient `CMoSchedulerTask::CMoSchedulerTask` — the 0x45 duration operand is a
/// total-frame override: `speed_ratio = operand / total_frame`, except 0 (play as authored)
/// and 1 (loop, also as authored).
const SCHEDULER_DURATION_LOOP: u16 = 1;

/// Backstop only: no scene should ever reach it. The longest single `0x1C` WAIT any
/// shipped event authors is 3370 units of 1/60s (56.2s), so a legitimate hold cannot
/// pass this, and anything that does is a release that never arrived.
const SCREEN_FADE_MAX_HOLD_SECS: f32 = 90.0;

/// How long an event end holds a black screen for the zone change that follows a departure
/// fade. The Survival Guide reference shows black about 1.2 s before the zone is left.
const BLACK_HOLD_FOR_ZONE_SECS: f32 = 6.0;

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
/// [`ScreenFade`] it latches, so [`release_cutscene_control`] and every event exit clear it.
#[derive(Resource, Debug, Clone, Default)]
pub struct ScreenAdd {
    color: [f32; 4],
    run: Option<FadeRun>,
}

impl ScreenAdd {
    /// The RGB added to the scene now, 0.0 for none.
    pub fn color(&self) -> [f32; 3] {
        let [r, g, b, _] = self.run.as_ref().map_or(self.color, FadeRun::tint);
        [r, g, b]
    }

    pub fn is_clear(&self) -> bool {
        self.color().iter().all(|&c| c <= 0.0)
    }

    pub fn start(&mut self, program: &FadeProgram) {
        if program.is_empty() {
            return;
        }
        let [r, g, b] = self.color();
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

/// What the running event script has taken from the player.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutsceneMode {
    pub active: bool,
    pub camera_locked: bool,
    /// The last 0x67/0x68 the running event staged; `None` until one arrives.
    /// research/XiEvents/OpCodes/0x0067.md
    pub(crate) hud_event: Option<bool>,
    /// True once the running event's 0x20 released the player's control
    /// (retail's `CliEventUcFlag` written 0), lifting the event-wide pin
    /// until a later 0x20 re-locks. research/XiEvents/OpCodes/0x0020.md
    pub player_released: bool,
}

impl CutsceneMode {
    fn end(&mut self) {
        *self = Self::default();
    }

    /// True while a running event has not released the player: the event owns
    /// movement and the world keys, between its frames too.
    ///
    /// Observed in Bastok Mines event 1 on the reference: Tab, Enter, Space and Escape
    /// inside a wait change no target, menu or chat input. Pointer input is unobserved.
    pub fn holds_player(&self) -> bool {
        self.active && !self.player_released
    }

    /// An active session holding the camera, no 0x67/0x68 staged yet — what tests construct
    /// when they need a locked cutscene without driving the cue stream.
    /// research/XiEvents/OpCodes/0x0067.md
    pub fn active_locked() -> Self {
        Self {
            active: true,
            camera_locked: true,
            hud_event: None,
            player_released: false,
        }
    }
}

/// True while nothing is holding the camera, so a caller can `run_if` its input systems on
/// it. `Option` because the mouse-camera systems are also registered by tests and by the
/// wasm viewer, neither of which builds this plugin.
pub fn player_camera_allowed(mode: Option<Res<CutsceneMode>>) -> bool {
    !mode.is_some_and(|m| m.camera_locked)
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

#[derive(Component)]
pub struct ScreenFadeOverlay;

/// Spawned for the process, not for the session (so no `InGameEntity`): a cue must never find
/// the overlay missing, and the session-scoped half is [`ScreenFade`], which
/// [`release_cutscene_control`] resets at the session boundary.
pub fn spawn_screen_fade_overlay(mut commands: Commands) {
    commands.spawn((
        ScreenFadeOverlay,
        // The fade is the one thing cutscene mode must not hide along with the HUD.
        HudHideExempt,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(0.0),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::NONE),
        GlobalZIndex(SCREEN_FADE_Z),
        Pickable::IGNORE,
    ));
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

pub fn apply_screen_fade(
    fade: Res<ScreenFade>,
    mut overlay: Query<(&mut BackgroundColor, &mut Node), With<ScreenFadeOverlay>>,
) {
    let alpha = fade.overlay_alpha();
    for (mut bg, mut node) in overlay.iter_mut() {
        let want_display = if alpha > 0.0 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want_display {
            node.display = want_display;
        }
        if bg.0.alpha() != alpha {
            bg.0 = Color::BLACK.with_alpha(alpha);
        }
    }
}

/// What an event does to the HUD before its script stages an explicit HUD
/// state.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EventHudDefault {
    /// A camera lock hides the HUD.
    #[default]
    HiddenWhileCameraLocked,
    /// The HUD stays. The reference kept its chat log and party frame through
    /// an event that locked the camera and staged no HUD state.
    Shown,
}

/// Selects [`EventHudDefault::Shown`] and hides the compass and clock while an
/// event runs. The reference draws neither during an event, with or without a
/// camera lock.
pub struct BaselineEventHudPlugin;

impl Plugin for BaselineEventHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(EventHudDefault::Shown).add_systems(
            Update,
            hide_compass_and_clock_during_events.in_set(CutsceneSet::Presentation),
        );
    }
}

/// Writes only `Visibility`; `yield_compass_and_clock` owns the cluster's `Display`.
fn hide_compass_and_clock_during_events(
    mode: Option<Res<CutsceneMode>>,
    mut clusters: Query<&mut Visibility, With<crate::hud::item_screen::CompassClockCluster>>,
) {
    let want = if mode.is_some_and(|mode| mode.active) {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut visibility in &mut clusters {
        visibility.set_if_neq(want);
    }
}

pub fn apply_cutscene_hud_hide(
    mode: Res<CutsceneMode>,
    default: Option<Res<EventHudDefault>>,
    mut hidden: ResMut<HudHidden>,
) {
    // Explicit HUD state wins over the default.
    // research/XiEvents/OpCodes/0x0068.md
    let cutscene = match mode.hud_event {
        Some(hide) => hide,
        None => {
            mode.camera_locked
                && default.as_deref().copied().unwrap_or_default()
                    == EventHudDefault::HiddenWhileCameraLocked
        }
    };
    if hidden.cutscene != cutscene {
        hidden.cutscene = cutscene;
    }
}

pub fn drain_cutscene_events(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    mut mode: ResMut<CutsceneMode>,
    (programs, mut fade): (Res<FadePrograms>, ResMut<ScreenFade>),
    (add_programs, mut add): (Res<ScreenAddPrograms>, ResMut<ScreenAdd>),
    table: Res<crate::entity_table::EntityTable>,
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

/// The 0x77/0x78 game-clock hold, drained on its own cursor because [`VanaClock`] outlives this
/// module's other systems; a session exit releases whatever it left held.
/// research/XiEvents/OpCodes/0x0077.md
pub fn drain_cutscene_clock(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    clock: Option<ResMut<VanaClock>>,
) {
    let Some(mut clock) = clock else {
        return;
    };
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene { cue } => match cue {
                CutsceneCue::ClockHold {
                    stop: true,
                    hour,
                    minute,
                    day_from_epoch,
                } => match *day_from_epoch {
                    Some(day) => {
                        let hour = hour.unwrap_or(0);
                        clock.freeze_at_day_hour_minute(
                            day,
                            hour,
                            *minute as u32,
                            ClockHoldOrigin::Cutscene,
                        );
                    }
                    None => match *hour {
                        Some(hour) => clock.freeze_at_hour_minute(
                            hour,
                            *minute as u32,
                            ClockHoldOrigin::Cutscene,
                        ),
                        None => clock.freeze(ClockHoldOrigin::Cutscene),
                    },
                },
                CutsceneCue::ClockHold { stop: false, .. } => clock.thaw(),
                _ => {}
            },
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. }
                if clock.is_frozen() =>
            {
                clock.thaw();
            }
            _ => {}
        }
    }
    *cursor = total;
}

/// Seats the free camera at the offset a 0x46 case 3 cue names. The Ancestry Moogle event
/// releases the camera lock and then sends (4000, -1200, 0) thousandths
/// (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md, "Camera").
///
/// The offset is read as event coordinates around the player: x and z on the ground and y as
/// height, negative up, as 0xBA placement reads them. Whether it is in world axes or turns with
/// the player is not yet observed; this applies it in world axes. The chase rig re-seats its eye
/// from the yaw, pitch and standoff written here.
///
/// On the reference the eye goes to the offset and looks at a point 0.5 above the feet. Then eye
/// and target rise together by 1.0, so the eye stays 0.7 above the target
/// (docs/ancestry-moogle-scene-camera-impl-anc-cam-20261208.json). The pitch keeps that 0.7.
pub fn apply_cutscene_camera_offset(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    chase: Option<ResMut<crate::camera::ChaseCamera>>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let latest = ((*cursor).max(first_global)..total).rev().find_map(|g| {
        match events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::CameraOffset {
                        x_milli,
                        y_milli,
                        z_milli,
                    },
            } => Some((x_milli, y_milli, z_milli)),
            _ => None,
        }
    });
    *cursor = total;
    let (Some((x, y, z)), Some(mut chase)) = (latest, chase) else {
        return;
    };
    const EVENT_UNITS: f32 = 1000.0;
    // The height above the feet that the reference eye looks at when the offset seats it.
    const OFFSET_TARGET_HEIGHT: f32 = 0.5;
    let offset = Vec3::new(x as f32, -(y as f32), -(z as f32)) / EVENT_UNITS;
    let ground = Vec2::new(offset.x, offset.z);
    if ground.length() <= f32::EPSILON {
        return;
    }
    chase.yaw = ground.x.atan2(ground.y);
    chase.pitch = (offset.y - OFFSET_TARGET_HEIGHT).atan2(ground.length());
    chase.distance = ground.length();
    chase.turn_owed = 0.0;
    chase.snap_to_anchor = true;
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

/// Cutscene handling stages. Event control settles mode, the latched fade, and the clock
/// before any presentation reads them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CutsceneSet {
    Control,
    Presentation,
}

/// The cutscene stack: one event-control owner and its optional presentation adapters.
pub struct CutscenePlugins;

impl PluginGroup for CutscenePlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        let group = bevy::app::PluginGroupBuilder::start::<Self>()
            .add(CutsceneEventPlugin)
            .add(ScreenFadePresentationPlugin)
            .add(crate::screen_add_view::ScreenAddPresentationPlugin)
            .add(CutsceneHudSuppressionPlugin)
            .add(CutsceneNameplatePlugin)
            .add(crate::event_other_pcs::EventOtherPcPlugin)
            .add(crate::shot_dissolve::ShotDissolvePlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(crate::cutscene_self_placement::CutsceneSelfPlacementPlugin)
            .add(crate::actor_attachment_release::ActorAttachmentReleasePlugin)
            .add(crate::scene_map_camera::SceneMapCameraPlugin);
        group
    }
}

/// Event control (kuluu-next-7m8.25): cue intake, [`CutsceneMode`], the latched
/// [`ScreenFade`] and its timing, event name overrides, and the cutscene clock hold.
/// Events complete and release input with no presentation plugin; the session
/// boundary calls [`release_cutscene_control`].
pub struct CutsceneEventPlugin;

impl Plugin for CutsceneEventPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CutsceneMode>()
            .init_resource::<ScreenFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<FadePrograms>()
            .init_resource::<ScreenAddPrograms>()
            .init_resource::<CutsceneFadeDatRoot>()
            .init_resource::<EventNameOverrides>()
            .configure_sets(
                Update,
                (CutsceneSet::Control, CutsceneSet::Presentation).chain(),
            )
            .add_systems(
                Update,
                (
                    drain_cutscene_events,
                    tick_screen_fade,
                    drain_cutscene_clock,
                    apply_cutscene_camera_offset,
                )
                    .chain()
                    .in_set(CutsceneSet::Control),
            );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            load_fade_programs.run_if(resource_exists_and_changed::<CutsceneFadeDatRoot>),
        );
    }
}

/// Draws [`ScreenFade`] as a full-screen overlay. Reads the fade; never drives it.
pub struct ScreenFadePresentationPlugin;

impl Plugin for ScreenFadePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_screen_fade_overlay)
            .add_systems(Update, apply_screen_fade.in_set(CutsceneSet::Presentation));
    }
}

/// Mirrors cutscene mode into [`HudHidden::cutscene`] only, so the player's manual
/// hide keeps its own reason.
pub struct CutsceneHudSuppressionPlugin;

impl Plugin for CutsceneHudSuppressionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudHidden>().add_systems(
            Update,
            apply_cutscene_hud_hide.in_set(CutsceneSet::Presentation),
        );
    }
}

/// Whether a loaded event decides the overhead names of its own actors. The
/// nameplate pass reads it; without the resource the ordinary name rule applies.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EventNameplates {
    pub event_loaded: bool,
}

/// Mirrors the running event into [`EventNameplates`].
///
/// The reference's name rule for an event actor has no camera-lock term. While
/// an event runs, the actor's name follows the event's hide flag (0x4E) and its
/// name-hide flag (0x92), and the server hidden and name-hide flags do not
/// apply. In CoP 8-4 csid 758 the friar's name goes because the script sets
/// 0x92 on him; in event 479 the "Previous Race" name shows once 0x4E 00 shows
/// the ghost (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json).
pub struct CutsceneNameplatePlugin;

impl Plugin for CutsceneNameplatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventNameplates>().add_systems(
            Update,
            apply_cutscene_nameplates.in_set(CutsceneSet::Presentation),
        );
    }
}

fn apply_cutscene_nameplates(mode: Res<CutsceneMode>, mut names: ResMut<EventNameplates>) {
    names.set_if_neq(EventNameplates {
        event_loaded: mode.active,
    });
}

/// The session boundary's release. The fade latches by design, so a black screen
/// with no driver left must stay unreachable after logout or a dropped session.
pub fn release_cutscene_control(
    mut mode: ResMut<CutsceneMode>,
    mut fade: ResMut<ScreenFade>,
    add: Option<ResMut<ScreenAdd>>,
    mut names: ResMut<EventNameOverrides>,
    hud_hidden: Option<ResMut<HudHidden>>,
    plates: Option<ResMut<EventNameplates>>,
    dissolve: Option<ResMut<crate::shot_dissolve::ShotDissolve>>,
    other_pcs: Option<ResMut<crate::event_other_pcs::EventOtherPcHide>>,
) {
    *mode = CutsceneMode::default();
    fade.clear();
    if let Some(mut add) = add {
        add.clear();
    }
    names.clear();
    if let Some(mut hidden) = hud_hidden {
        hidden.cutscene = false;
    }
    if let Some(mut plates) = plates {
        plates.set_if_neq(EventNameplates::default());
    }
    if let Some(mut dissolve) = dissolve {
        dissolve.clear();
    }
    if let Some(mut other_pcs) = other_pcs {
        other_pcs.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_event::SCHEDULER_TAG_FADE_OUT;

    use std::time::Duration;

    use ffxi_dat::scheduler::{
        SchedulerStage, ScreenColor, StageKind, TimedStage, SCREEN_COLOR_UNIT,
    };

    // The DAT-authored destinations of ROM/62/110.DAT's fdo0/fdi0, asserted against the real
    // file by `real_dat_fade_tags_drive_to_black_and_back`.
    const FADE_OUT_DEST: [u8; 4] = [0, 0, 0, SCREEN_COLOR_UNIT];
    const FADE_IN_DEST: [u8; 4] = [
        SCREEN_COLOR_UNIT,
        SCREEN_COLOR_UNIT,
        SCREEN_COLOR_UNIT,
        0x00,
    ];
    const FADE_FRAMES: u16 = 30;

    fn screen_color_routine(name: FourCc, rgba: [u8; 4]) -> Scheduler {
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

    fn synthetic_programs() -> FadePrograms {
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

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<HudHidden>()
            .init_resource::<CutsceneMode>()
            .init_resource::<ScreenFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<ScreenAddPrograms>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<EventNameOverrides>()
            .insert_resource(synthetic_programs())
            .add_systems(Startup, spawn_screen_fade_overlay)
            .add_systems(
                Update,
                (
                    drain_cutscene_events,
                    apply_cutscene_hud_hide,
                    tick_screen_fade,
                    apply_screen_fade,
                )
                    .chain(),
            );
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn fade_cue(tag: FourCc) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id: SCHEDULER_FADE_DAT_ID,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag,
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            },
        }
    }

    fn step(app: &mut App, frames: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(frames / ROUTINE_FPS));
        app.update();
    }

    /// Frames advance in slices under the virtual clock's per-update delta cap.
    fn wait_out_black_hold(app: &mut App) {
        for _ in 0..(BLACK_HOLD_FOR_ZONE_SECS * 4.0) as u32 + 4 {
            step(app, ROUTINE_FPS / 4.0);
        }
    }

    fn overlay_alpha(app: &mut App) -> f32 {
        let mut overlay = app
            .world_mut()
            .query_filtered::<&BackgroundColor, With<ScreenFadeOverlay>>();
        let bg = overlay.single(app.world()).expect("one fade overlay");
        bg.0.alpha()
    }

    #[test]
    fn a_fade_cue_drives_the_screen_to_black_and_latches_there() {
        let mut app = test_app();
        step(&mut app, 0.0);
        assert_eq!(overlay_alpha(&mut app), 0.0, "starts clear");

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32 / 2.0);
        let mid = overlay_alpha(&mut app);
        assert!(mid > 0.0 && mid < 1.0, "partially opaque mid-stage: {mid}");

        step(&mut app, FADE_FRAMES as f32 / 2.0);
        assert_eq!(
            overlay_alpha(&mut app),
            1.0,
            "fully black at the authored duration"
        );

        // The drive task's destructor snaps the field to the destination and nothing
        // else writes it, so the screen stays black with no driver left.
        step(&mut app, FADE_FRAMES as f32 * 10.0);
        assert_eq!(overlay_alpha(&mut app), 1.0, "latched");

        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_IN));
        step(&mut app, FADE_FRAMES as f32 / 2.0);
        let mid_in = overlay_alpha(&mut app);
        assert!(mid_in > 0.0 && mid_in < 1.0, "fading back in: {mid_in}");

        step(&mut app, FADE_FRAMES as f32 / 2.0);
        assert_eq!(overlay_alpha(&mut app), 0.0, "returns to clear");
    }

    #[test]
    fn the_camera_lock_hides_the_hud_and_gates_player_camera_input() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app, 1.0);
        assert!(app.world().resource::<HudHidden>().cutscene);
        assert!(app.world().resource::<CutsceneMode>().camera_locked);

        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: false },
            },
        );
        step(&mut app, 1.0);
        assert!(!app.world().resource::<HudHidden>().cutscene);
        assert!(!app.world().resource::<CutsceneMode>().camera_locked);
    }

    /// The 0x20 write of retail's CliEventUcFlag: 0 lifts the event-wide pin,
    /// 1 re-locks, and the session end resets it with the mode.
    /// research/XiEvents/OpCodes/0x0020.md
    #[test]
    fn the_player_control_cue_writes_the_pin_flag() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 100 });
        step(&mut app, 1.0);
        assert!(
            !app.world().resource::<CutsceneMode>().player_released,
            "the event pins until the script says otherwise"
        );

        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::PlayerControl { locked: false },
            },
        );
        step(&mut app, 1.0);
        assert!(app.world().resource::<CutsceneMode>().player_released);

        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::PlayerControl { locked: true },
            },
        );
        step(&mut app, 1.0);
        assert!(!app.world().resource::<CutsceneMode>().player_released);

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let mode = app.world().resource::<CutsceneMode>();
        assert!(
            !mode.active && !mode.player_released,
            "session end resets the mode"
        );
    }

    /// Event 503's D1 shows the HUD while the camera stays locked until H7: an explicit
    /// 0x68 must win over the lock default, and both clear at session end.
    /// research/XiEvents/OpCodes/0x0068.md
    #[test]
    fn an_explicit_show_hud_wins_over_the_camera_lock_and_clears_at_session_end() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 503 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app, 1.0);
        assert!(
            app.world().resource::<HudHidden>().cutscene,
            "camera lock hides the HUD by default"
        );

        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::HudHide { hide: false },
            },
        );
        step(&mut app, 1.0);
        assert!(
            !app.world().resource::<HudHidden>().cutscene,
            "explicit show wins over the lock"
        );

        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::HudHide { hide: true },
            },
        );
        step(&mut app, 1.0);
        assert!(
            app.world().resource::<HudHidden>().cutscene,
            "explicit hide re-hides"
        );

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        assert!(
            !app.world().resource::<HudHidden>().cutscene,
            "cleared at session end"
        );
    }

    #[test]
    fn local_mode_does_not_invent_hud_visibility() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 30035 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode: 0x2013 },
            },
        );
        step(&mut app, 1.0);
        assert!(!app.world().resource::<HudHidden>().cutscene);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app, 1.0);
        assert!(app.world().resource::<HudHidden>().cutscene);
    }

    fn clock_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .insert_resource(VanaClock::anchored_at_hour(12.0))
            .add_systems(Update, drain_cutscene_clock);
        app
    }

    /// The Ancestry Moogle's (4000, -1200, 0) offset seats the eye 4 yalms out
    /// on +x, 0.7 above the target, and re-seats the chase rig there.
    #[test]
    fn a_camera_offset_cue_seats_the_chase_eye_at_the_event_offset() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .insert_resource(crate::camera::ChaseCamera::default())
            .add_systems(Update, apply_cutscene_camera_offset);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraOffset {
                    x_milli: 4000,
                    y_milli: -1200,
                    z_milli: 0,
                },
            },
        );
        app.update();
        let chase = app.world().resource::<crate::camera::ChaseCamera>();
        assert!((chase.yaw - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((chase.pitch - 0.7f32.atan2(4.0)).abs() < 1e-6);
        assert!((chase.distance - 4.0).abs() < 1e-6);
        assert!(chase.snap_to_anchor);
    }

    fn clock_hold(stop: bool, hour: Option<u32>) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::ClockHold {
                stop,
                hour,
                minute: 0,
                day_from_epoch: None,
            },
        }
    }

    #[test]
    fn a_stop_clock_cue_freezes_the_vana_clock_at_the_authored_hour() {
        let mut app = clock_app();
        step(&mut app, 1.0);
        assert!(
            app.world().resource::<VanaClock>().earth_unix_now()
                >= crate::vana_time::EARTH_EPOCH_UNIX as f64
                    + 12.0 * crate::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
            "anchored at noon"
        );

        push(&mut app, clock_hold(true, Some(8)));
        step(&mut app, 60.0);
        let frozen = app.world().resource::<VanaClock>().earth_unix_now();
        assert_eq!(
            frozen,
            crate::vana_time::EARTH_EPOCH_UNIX as f64
                + 8.0 * crate::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
            "held at 8:00 on the anchored day"
        );

        step(&mut app, 600.0);
        assert_eq!(
            app.world().resource::<VanaClock>().earth_unix_now(),
            frozen,
            "still held across frames"
        );

        push(&mut app, clock_hold(false, None));
        step(&mut app, 1.0);
        let live = app.world().resource::<VanaClock>().earth_unix_now();
        assert!(
            live > frozen,
            "thawed back to the running anchor: {live} vs {frozen}"
        );
    }

    /// The debug row's indicator follows hold ownership through this drain in
    /// both directions.
    #[test]
    fn a_debug_hold_survives_until_the_drain_replaces_or_releases_it() {
        let mut app = clock_app();
        push(&mut app, clock_hold(true, Some(8)));
        step(&mut app, 1.0);

        app.world_mut()
            .resource_mut::<VanaClock>()
            .freeze_at_hour_minute(18, 0, ClockHoldOrigin::DebugRow);
        assert!(app.world().resource::<VanaClock>().debug_hold_active());

        push(&mut app, clock_hold(true, Some(9)));
        step(&mut app, 1.0);
        let clock = app.world().resource::<VanaClock>();
        assert!(clock.is_frozen(), "the authored replacement keeps the hold");
        assert_eq!(clock.hold_origin(), Some(ClockHoldOrigin::Cutscene));
        assert!(!clock.debug_hold_active(), "row off under an authored hour");

        push(&mut app, clock_hold(false, None));
        step(&mut app, 1.0);
        let clock = app.world().resource::<VanaClock>();
        assert!(!clock.is_frozen());
        assert_eq!(clock.hold_origin(), None);

        for boundary in [
            ViewerEvent::CutsceneEnded,
            ViewerEvent::ZoneChanged {
                from: Some(1),
                to: 2,
            },
            ViewerEvent::Disconnected {
                reason: "test".into(),
            },
        ] {
            app.world_mut()
                .resource_mut::<VanaClock>()
                .freeze_at_hour_minute(18, 0, ClockHoldOrigin::DebugRow);
            assert!(app.world().resource::<VanaClock>().debug_hold_active());
            push(&mut app, boundary);
            step(&mut app, 1.0);
            let clock = app.world().resource::<VanaClock>();
            assert!(!clock.is_frozen(), "boundary released the hold: {clock:?}");
            assert!(!clock.debug_hold_active());
        }
    }

    #[test]
    fn a_session_exit_releases_a_still_held_clock() {
        let mut app = clock_app();
        push(&mut app, clock_hold(true, Some(8)));
        step(&mut app, 1.0);
        assert!(app.world().resource::<VanaClock>().is_frozen());

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let clock = app.world().resource::<VanaClock>();
        assert!(!clock.is_frozen(), "released at session end");
        assert!(
            clock.earth_unix_now()
                >= crate::vana_time::EARTH_EPOCH_UNIX as f64
                    + 12.0 * crate::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
            "back on the running anchor"
        )
    }

    #[test]
    fn freeze_at_hour_minute_lands_on_the_authored_hour_and_minute() {
        let mut clock = VanaClock::default();
        clock.freeze_at_hour_minute(8, 0, ClockHoldOrigin::Cutscene);
        assert_eq!(
            crate::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "8:00"
        );
        clock.freeze_at_hour_minute(8, 30, ClockHoldOrigin::Cutscene);
        assert_eq!(
            crate::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "8:30"
        );
    }

    /// 0xA9's date jump: Vana day 14 from the epoch at 00:30 is 886/1/15
    /// (research/XiEvents/OpCodes/0x00A9.md).
    #[test]
    fn freeze_at_day_hour_minute_lands_on_the_authored_vana_day() {
        let mut clock = VanaClock::default();
        clock.freeze_at_day_hour_minute(14, 0, 30, ClockHoldOrigin::Cutscene);
        assert_eq!(
            crate::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "0:30"
        );
        let date = crate::vana_time::VanaDate::from_earth_unix(clock.earth_unix_secs_now());
        assert_eq!(date.year, 886);
        assert_eq!(date.month, 1);
        assert_eq!(date.day, 15);
    }

    /// A 0xA9-style cue (a day_from_epoch) drives the date jump through the
    /// drain, not just the VanaClock method
    /// (research/XiEvents/OpCodes/0x00A9.md).
    #[test]
    fn a_set_clock_date_cue_jumps_the_vana_date() {
        let mut app = clock_app();
        step(&mut app, 1.0);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ClockHold {
                    stop: true,
                    hour: Some(0),
                    minute: 30,
                    day_from_epoch: Some(14),
                },
            },
        );
        step(&mut app, 1.0);
        let clock = app.world().resource::<VanaClock>();
        assert!(clock.is_frozen());
        let date = crate::vana_time::VanaDate::from_earth_unix(clock.earth_unix_secs_now());
        assert_eq!(date.day, 15, "jumped to Vana day 14 (1-based 15)");
        assert_eq!(
            crate::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "0:30"
        );
    }

    #[test]
    fn a_session_that_ends_black_recovers_over_the_authored_fade_in() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 1.0);

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0.0);
        assert!(
            !app.world().resource::<HudHidden>().cutscene,
            "the HUD comes back without waiting for a CameraLock release"
        );

        step(&mut app, 1.0);
        assert_eq!(
            overlay_alpha(&mut app),
            1.0,
            "black holds for the zone change after the event ends"
        );

        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 0.0, "no driver, no black screen");
        assert!(!app.world().resource::<CutsceneMode>().active);
    }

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

    #[test]
    fn zone_change_and_disconnect_force_clear_a_latched_fade() {
        for exit in [
            ViewerEvent::ZoneChanged {
                from: Some(230),
                to: 231,
            },
            ViewerEvent::Disconnected {
                reason: "test".into(),
            },
        ] {
            let mut app = test_app();
            push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
            push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
            push(
                &mut app,
                ViewerEvent::Cutscene {
                    cue: CutsceneCue::CameraLock { lock: true },
                },
            );
            step(&mut app, FADE_FRAMES as f32);
            assert_eq!(overlay_alpha(&mut app), 1.0);

            push(&mut app, exit);
            step(&mut app, 0.0);
            assert_eq!(overlay_alpha(&mut app), 0.0, "cleared on the same frame");
            assert!(!app.world().resource::<HudHidden>().cutscene);
        }
    }

    /// A 0xB5 rename resolves its actor to a server id (the local player
    /// through the table's self id) and holds the name until the session ends.
    /// research/XiEvents/OpCodes/0x00B5.md
    #[test]
    fn an_entity_name_cue_overrides_the_plate_name_until_session_end() {
        const SELF: u32 = 0x010E_6001;
        const NPC: u32 = 0x010E_6032;
        let mut app = test_app();
        app.world_mut()
            .resource_mut::<crate::entity_table::EntityTable>()
            .set_self_id(Some(SELF));

        let name_cue = |actor: kuluu_snapshot::CutsceneActor| ViewerEvent::Cutscene {
            cue: CutsceneCue::EntityName {
                actor,
                name: *b"Sajj'aka\0\0\0\0\0\0\0\0",
            },
        };

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 503 });
        push(
            &mut app,
            name_cue(kuluu_snapshot::CutsceneActor::LocalPlayer),
        );
        push(
            &mut app,
            name_cue(kuluu_snapshot::CutsceneActor::Entity { server_id: NPC }),
        );
        step(&mut app, 1.0);
        let names = app.world().resource::<EventNameOverrides>();
        assert_eq!(names.get(SELF), Some("Sajj'aka"));
        assert_eq!(names.get(NPC), Some("Sajj'aka"));

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let names = app.world().resource::<EventNameOverrides>();
        assert_eq!(names.get(SELF), None, "cleared at session end");
        assert_eq!(names.get(NPC), None, "cleared at session end");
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

    #[test]
    fn a_fade_cue_from_the_vm_reaches_the_screen() {
        // The matcher half of kuluu
        // `wire_translate::tests::a_fade_cue_from_the_vm_arrives_as_a_viewer_event`: that
        // test pins what the producer emits, this one that the renderer still recognises it.
        let mut app = test_app();
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 1.0);
    }

    #[test]
    fn a_scheduler_cue_from_another_dat_is_not_a_fade() {
        let mut app = test_app();
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::Scheduler {
                    dat_id: SCHEDULER_FADE_DAT_ID + 1,
                    actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    tag: SCHEDULER_TAG_FADE_OUT,
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                },
            },
        );
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 0.0);
    }

    #[test]
    fn the_duration_operand_rescales_the_authored_timing() {
        assert_eq!(
            scheduler_speed_ratio(ffxi_event::SCHEDULER_DURATION_FROM_DAT, 30),
            1.0
        );
        assert_eq!(scheduler_speed_ratio(SCHEDULER_DURATION_LOOP, 30), 1.0);
        assert_eq!(scheduler_speed_ratio(60, 30), 2.0);

        let mut app = test_app();
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::Cutscene {
                cue: CutsceneCue::Scheduler {
                    dat_id: SCHEDULER_FADE_DAT_ID,
                    actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    tag: SCHEDULER_TAG_FADE_OUT,
                    // XIClient's own zone fade doubles the authored 30 frames this way.
                    duration: FADE_FRAMES * 2,
                },
            });
        step(&mut app, FADE_FRAMES as f32);
        let half = overlay_alpha(&mut app);
        assert!(half > 0.0 && half < 1.0, "still mid-fade at 2x: {half}");
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 1.0);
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

    const FLASH_DAT_ID: u32 = 30_905;
    const FLASH_ON: FourCc = *b"who0";
    const FLASH_OFF: FourCc = *b"whi1";
    const WHITE_ADD: [u8; 4] = [0xFF, 0xFF, 0xFF, SCREEN_COLOR_UNIT];

    /// One 0x72 stage whose delay equals its duration, as DAT 30905 authors them.
    fn screen_add_routine(name: FourCc, rgba: [u8; 4], frames: u16) -> Scheduler {
        let mut routine = screen_color_routine(name, rgba);
        let timed = &mut routine.stages[0];
        timed.stage.delay_frames = frames as i16;
        timed.stage.kind = StageKind::ScreenColorAdd;
        timed.stage.raw_type = ffxi_dat::scheduler::SCREEN_COLOR_ADD_OPCODE;
        timed.stage.duration_frames = frames as i16;
        routine
    }

    fn flash_cue(tag: FourCc) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id: FLASH_DAT_ID,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag,
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            },
        }
    }

    fn flash_app() -> App {
        let mut app = test_app();
        let mut programs = ScreenAddPrograms::default();
        for (tag, rgba, frames) in [
            (FLASH_ON, WHITE_ADD, 15),
            (FLASH_OFF, [0x00, 0x00, 0x00, SCREEN_COLOR_UNIT], 60),
        ] {
            let routine = screen_add_routine(tag, rgba, frames);
            programs.insert(
                FLASH_DAT_ID,
                tag,
                FadeProgram::additive_from_scheduler(&routine, 1.0),
            );
        }
        app.insert_resource(programs);
        app.update();
        app
    }

    fn added(app: &App) -> [f32; 3] {
        app.world().resource::<ScreenAdd>().color()
    }

    /// Steps `frames` 60 Hz frames in slices under the virtual clock's delta cap.
    fn step_frames(app: &mut App, frames: u32) {
        for _ in 0..frames / 5 {
            step(app, 5.0);
        }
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

    #[test]
    fn who0_ramps_to_white_and_latches_until_whi1_clears_it() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, flash_cue(FLASH_ON));
        step_frames(&mut app, 5);
        let mid = added(&app)[0];
        assert!(mid > 0.0 && mid < 1.0, "who0 ramps from its cue: {mid}");
        step_frames(&mut app, 15);
        assert_eq!(added(&app), [1.0; 3], "who0 ends at full white");
        step_frames(&mut app, 60);
        assert_eq!(added(&app), [1.0; 3], "the colour latches");

        push(&mut app, flash_cue(FLASH_OFF));
        step_frames(&mut app, 30);
        let fading = added(&app)[0];
        assert!(fading > 0.0 && fading < 1.0, "whi1 fades: {fading}");
        step_frames(&mut app, 35);
        assert!(app.world().resource::<ScreenAdd>().is_clear());
    }

    #[test]
    fn a_tag_with_no_additive_program_adds_nothing() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step_frames(&mut app, 40);
        assert!(app.world().resource::<ScreenAdd>().is_clear());
    }

    #[test]
    fn event_end_and_session_release_clear_a_latched_flash() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, flash_cue(FLASH_ON));
        step_frames(&mut app, 20);
        assert_eq!(added(&app), [1.0; 3]);
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        assert!(app.world().resource::<ScreenAdd>().is_clear());

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, flash_cue(FLASH_ON));
        step_frames(&mut app, 20);
        assert_eq!(added(&app), [1.0; 3]);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(app.world().resource::<ScreenAdd>().is_clear());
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

    #[test]
    fn the_baseline_hides_the_compass_and_clock_for_the_length_of_an_event() {
        let mut app = test_app();
        app.add_plugins(BaselineEventHudPlugin);
        let cluster = app
            .world_mut()
            .spawn((
                crate::hud::item_screen::CompassClockCluster,
                Visibility::Inherited,
            ))
            .id();
        step(&mut app, 0.0);
        assert_eq!(
            *app.world().get::<Visibility>(cluster).unwrap(),
            Visibility::Inherited
        );
        // This fixture leaves the cutscene sets unordered, so allow a frame.
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 8700 });
        step(&mut app, 0.1);
        step(&mut app, 0.1);
        assert_eq!(
            *app.world().get::<Visibility>(cluster).unwrap(),
            Visibility::Hidden
        );
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0.1);
        step(&mut app, 0.1);
        assert_eq!(
            *app.world().get::<Visibility>(cluster).unwrap(),
            Visibility::Inherited
        );
    }

    /// With the baseline default a camera lock leaves the HUD; an explicit
    /// event HUD state still hides it.
    #[test]
    fn the_baseline_default_keeps_the_hud_under_a_camera_lock() {
        let mut app = test_app();
        app.add_plugins(BaselineEventHudPlugin);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 22 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app, 1.0);
        assert!(app.world().resource::<CutsceneMode>().camera_locked);
        assert!(!app.world().resource::<HudHidden>().cutscene);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::HudHide { hide: true },
            },
        );
        step(&mut app, 1.0);
        assert!(app.world().resource::<HudHidden>().cutscene);
    }

    /// kuluu-next-7m8.25: the composition the client builds, minus whichever
    /// adapters a profile omits.
    fn plugin_app(fade: bool, hud: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<crate::entity_table::EntityTable>()
            .add_plugins(CutsceneEventPlugin);
        if fade {
            app.add_plugins(ScreenFadePresentationPlugin);
        }
        if hud {
            app.add_plugins(CutsceneHudSuppressionPlugin);
        }
        settle_programs(&mut app);
        app
    }

    /// The plugin's DAT loader runs on the first frame; the synthetic programs go in after it.
    fn settle_programs(app: &mut App) {
        step(app, 0.0);
        app.insert_resource(synthetic_programs());
    }

    fn lock(app: &mut App, lock: bool) {
        push(
            app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock },
            },
        );
    }

    #[test]
    fn events_complete_and_release_with_no_presentation() {
        let mut app = plugin_app(false, false);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        lock(&mut app, true);
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert!(app.world().resource::<CutsceneMode>().camera_locked);
        assert_eq!(app.world().resource::<ScreenFade>().opacity(), 1.0);

        push(&mut app, ViewerEvent::CutsceneEnded);
        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        let mode = app.world().resource::<CutsceneMode>();
        assert!(!mode.active && !mode.camera_locked, "input released");
        assert!(app.world().resource::<ScreenFade>().is_clear());
        let mut overlays = app
            .world_mut()
            .query_filtered::<(), With<ScreenFadeOverlay>>();
        assert_eq!(overlays.iter(app.world()).count(), 0);
        assert!(app.world().get_resource::<HudHidden>().is_none());
    }

    fn event_names_loaded(app: &App) -> bool {
        app.world().resource::<EventNameplates>().event_loaded
    }

    #[test]
    fn a_running_event_decides_its_actor_names_until_every_exit() {
        let mut app = plugin_app(true, true);
        app.add_plugins(CutsceneNameplatePlugin);
        for exit in [
            ViewerEvent::CutsceneEnded,
            ViewerEvent::ZoneChanged {
                from: Some(230),
                to: 231,
            },
            ViewerEvent::Disconnected {
                reason: "test".into(),
            },
        ] {
            push(&mut app, ViewerEvent::CutsceneStarted { event_id: 758 });
            step(&mut app, 1.0);
            assert!(
                event_names_loaded(&app),
                "the camera lock plays no part in the name rule"
            );
            push(&mut app, exit.clone());
            step(&mut app, 1.0);
            assert!(!event_names_loaded(&app), "{exit:?} ends the event rule");
        }
    }

    #[test]
    fn the_session_release_restores_names_and_drops_the_dissolve() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<crate::entity_table::EntityTable>()
            .add_plugins(CutscenePlugins);
        settle_programs(&mut app);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 758 });
        lock(&mut app, true);
        step(&mut app, 1.0);
        assert!(event_names_loaded(&app));
        app.world_mut()
            .resource_mut::<crate::shot_dissolve::ShotDissolve>()
            .start(30);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(!event_names_loaded(&app));
        assert!(!app
            .world()
            .resource::<crate::shot_dissolve::ShotDissolve>()
            .is_running());
    }

    #[test]
    fn events_complete_without_the_fade_with_names_and_dissolve_present() {
        let mut app = plugin_app(false, true);
        app.add_plugins((
            CutsceneNameplatePlugin,
            crate::shot_dissolve::ShotDissolvePlugin,
        ));
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 758 });
        lock(&mut app, true);
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert!(event_names_loaded(&app));
        push(&mut app, ViewerEvent::CutsceneEnded);
        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        let mode = app.world().resource::<CutsceneMode>();
        assert!(!mode.active && !mode.camera_locked);
        assert!(app.world().resource::<ScreenFade>().is_clear());
        assert!(!event_names_loaded(&app));
    }

    #[test]
    fn the_full_group_draws_the_fade_the_frame_control_settles_it() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<crate::entity_table::EntityTable>()
            .add_plugins(CutscenePlugins);
        settle_programs(&mut app);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(overlay_alpha(&mut app), 1.0);
        let mut overlays = app
            .world_mut()
            .query_filtered::<(), With<ScreenFadeOverlay>>();
        assert_eq!(overlays.iter(app.world()).count(), 1, "one overlay");
    }

    #[test]
    fn cutscene_suppression_leaves_a_manual_hide_in_place() {
        let mut app = plugin_app(false, true);
        app.world_mut().resource_mut::<HudHidden>().manual = true;
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        lock(&mut app, true);
        step(&mut app, 1.0);
        assert!(app.world().resource::<HudHidden>().cutscene);
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let hidden = app.world().resource::<HudHidden>();
        assert!(!hidden.cutscene);
        assert!(hidden.manual, "the player's hide survives the event");
    }

    #[test]
    fn back_to_back_events_each_lock_and_release() {
        let mut app = plugin_app(false, true);
        for event_id in [599, 600] {
            push(&mut app, ViewerEvent::CutsceneStarted { event_id });
            lock(&mut app, true);
            step(&mut app, 1.0);
            assert!(app.world().resource::<HudHidden>().cutscene);
            push(&mut app, ViewerEvent::CutsceneEnded);
            step(&mut app, 1.0);
            assert!(!app.world().resource::<CutsceneMode>().camera_locked);
            assert!(!app.world().resource::<HudHidden>().cutscene);
        }
    }

    #[test]
    fn the_session_boundary_release_clears_control_but_not_a_manual_hide() {
        let mut app = plugin_app(true, true);
        app.world_mut().resource_mut::<HudHidden>().manual = true;
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        lock(&mut app, true);
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        app.world_mut()
            .resource_mut::<EventNameOverrides>()
            .set(7, "Name".into());

        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        let mode = app.world().resource::<CutsceneMode>();
        assert!(!mode.active && !mode.camera_locked);
        assert!(app.world().resource::<ScreenFade>().is_clear());
        assert!(app
            .world()
            .resource::<EventNameOverrides>()
            .get(7)
            .is_none());
        let hidden = app.world().resource::<HudHidden>();
        assert!(!hidden.cutscene && hidden.manual);
        step(&mut app, 1.0);
        assert_eq!(overlay_alpha(&mut app), 0.0);
    }

    #[test]
    fn the_release_runs_without_the_hud_adapter() {
        let mut app = plugin_app(false, false);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(!app.world().resource::<CutsceneMode>().active);
    }
}

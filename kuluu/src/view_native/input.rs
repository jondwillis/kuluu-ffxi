use std::time::{Duration, Instant};

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonInput;
use bevy::prelude::*;
use bevy::window::WindowCloseRequested;

#[derive(SystemParam)]
pub struct StanceParams<'w> {
    pub rest_stance: ResMut<'w, kuluu_render::combat_stance::RestStance>,
    pub walk_mode: Res<'w, kuluu_render::combat_stance::WalkMode>,
    pub move_intent: ResMut<'w, kuluu_render::combat_stance::SelfMoveIntent>,
}

#[derive(SystemParam)]
pub struct MoveEnvParams<'w, 's> {
    // Player movement grounds height on the retail MZB zone collision (the real
    // .dat floor, which has the stairs). The coarse LSB Recast navmesh is a
    // mob-pathing mesh that flattens stairs, so it is NOT used here — only for
    // /pathto and minimap culling (kuluu-oe8y; see AGENTS.md).
    pub collision: Res<'w, kuluu_render::dat_mzb::MzbCollisionGeometry>,
    pub terrain_policy: Res<'w, super::walker::terrain_policy::TerrainPolicy>,
    pub floor_gate: kuluu_render::scene::ZoneFloorGate<'w>,
    /// Dynamic obstacles rebuilt every fixed tick before dispatch:
    /// closed door leaves (walls + floors) and mob circles. Bundled here — this
    /// fn sits at bevy's 16-param SystemParam ceiling.
    pub obstacles: Res<'w, super::walker::obstacles::ObstacleSet>,
    /// Lift platforms: a rider's height follows the platform, not the floor
    /// the walker's column probe finds under the shaft.
    pub elevators: Res<'w, kuluu_render::elevators::ZoneElevators>,
    /// The render frame's clock, which tells the walker when a stalled frame owes several fixed ticks.
    pub frame_clock: Option<Res<'w, Time<Virtual>>>,
    /// Debug noclip: when on, the wall clamp in dispatch_movement is bypassed
    /// (grounding stays on). Toggled from the Debug menu NoClip row or /noclip.
    pub hud_panels: Res<'w, kuluu_render::hud::HudPanels>,
    pub minimap_hover: Option<Res<'w, kuluu_render::minimap::input::MinimapHoverGate>>,
    pub pointer: Res<'w, kuluu_render::MousePointer>,
    pub pad: Res<'w, super::gamepad_input::PadStickIntent>,
    /// A third-person walk drag's presses, taken where the stick is not deflected.
    pub pointer_walk: Option<Res<'w, kuluu_render::mouse::PointerWalk>>,
    pub first_person_aim: Option<ResMut<'w, kuluu_render::first_person_aim::FirstPersonAimInput>>,
    pub camera_axes: Option<Res<'w, kuluu_render::camera::CameraAxes>>,
    // Focus-less GUI driving (kuluu-0pof): remote movement injection.
    pub(crate) debug_ctrl: Option<Res<'w, super::DebugControlHandle>>,
    /// Stair-capture drive channel (FFXI_STAIR_DRIVE): forward/strafe holds plus
    /// a Q/E-style turn axis for the external driver. None unless wired at connect.
    pub stair_drive: Option<Res<'w, StairDriveHandle>>,
    // The scene's tracked entities: the engage gate resolves the self char id
    // to its wire entity here.
    pub tracked: Res<'w, kuluu_render::scene::TrackedEntities>,
    /// Chocobo departures. A rider cannot move until its own has finished.
    pub departures: Option<Res<'w, kuluu_render::mount_departure::MountDepartures>>,
    /// A crossed zone line awaiting the server's answer holds the player.
    pub zone_line_hold: Option<Res<'w, kuluu_render::zone_line_hold::ZoneLineHold>>,
    /// An open primer page takes the walk keys and pad sticks to pan and zoom itself.
    pub primer_page: Option<Res<'w, kuluu_render::hud::help_desk_page::PrimerPageView>>,
    /// A Mog House exit fade holds the player from its confirm to the zone change.
    pub mog_house_exit_hold: Option<Res<'w, kuluu_render::mog_house_exit_hold::MogHouseExitHold>>,
    /// The wire entity's link to its actor root: FfxiRenderActor lives on the
    /// root (ffxi_actor_render.rs spawn_live_actor), not on the tracked entity.
    pub roots: Query<'w, 's, &'static kuluu_render::ffxi_actor_render::FfxiRenderRoot>,
    /// The self actor's engage machine: the weapon draw/sheathe hold gate.
    pub actors: Query<'w, 's, &'static kuluu_render::ffxi_actor_render::FfxiRenderActor>,
    /// The user's running routines, for the movement lock of an item finish.
    pub schedulers: Query<'w, 's, &'static kuluu_render::routine_timeline::ActiveSchedulers>,
    /// The self actor's knockback: its lock and the shove the walker owes it.
    pub self_knockback: ResMut<'w, kuluu_render::ffxi_actor_render::SelfKnockback>,
    pub cutscene: Res<'w, kuluu_render::cutscene::CutsceneMode>,
    pub mzb_in_flight: Res<'w, kuluu_render::dat_mzb::LoadMzbInFlight>,
    pub interiors: Option<Res<'w, kuluu_render::sub_area_activation::SubAreaActivation>>,
    /// View-window zoom (held PgUp/PgDn, `.`, `,`): these integrate the projection focal length,
    /// which camera.rs converts and pushes each frame. The mouse wheel joins here too, not in
    /// `mouse_camera_system` — retail's camera update spends keys first and the owed wheel frames
    /// second, in one block (`FFXiMain.dll retail-2026-09` RVA 0x1F7DE..0x1F968, M34).
    pub view_fov: ResMut<'w, kuluu_render::ViewFov>,
    /// The mouse wheel's frames of zoom owed to spend here (retail's `[0x1067A298]` counter,
    /// `FFXiMain.dll retail-2026-09`).
    pub wheel_zoom: ResMut<'w, kuluu_render::WheelZoom>,
    /// The facing one of kuluu-render's authored-turn integrators published for this player on its last
    /// frame. Bundled here because this fn is at bevy's system-parameter ceiling.
    pub authored_heading: ResMut<'w, kuluu_render::rotation_drives::SelfAuthoredHeading>,
    /// Set while a menu page types into a text field: its letters are not movement keys.
    pub menu_text_focus: Option<Res<'w, MenuTextFocus>>,
}

/// Rising-edge memory for the pad stick, standing in for `just_pressed` where
/// held keys have one (rest-break and autorun-cancel).
#[derive(Default)]
pub struct PadEdges {
    move_active: bool,
}

#[derive(Resource, Default)]
pub struct DispatchLocals {
    /// Run direction while Q/E turns a chase-camera run: (forward sign, yaw). It starts at the live
    /// camera direction and ends when no turn key is held. It is kept unquantized so the per-tick
    /// turn is not rounded to whole heading units.
    pub steer_latch: Option<(i32, f32)>,
    /// The run direction of an auto-run that A/D has steered. It holds after the keys are released,
    /// until the camera is panned, W/S is held or the run ends.
    autorun_steer: Option<f32>,
    /// Rising-edge memory for pad stick just_pressed emulation.
    pub pad_edges: PadEdges,
    pub walker: super::walker::Walker,
    /// The walker of a scripted event walk, apart from the player's own.
    event_walker: super::walker::Walker,
    /// A server seed not yet placed on its floor. The reference shows the player on the floor from
    /// the first frame after a zone-in, even when the server's point is above it.
    ground_seed: bool,
    /// The seed came with a zone-in, not with a placement inside the zone.
    zone_in_seed: bool,
    /// How long the placement has waited for a lift deck height under the player.
    deck_wait_secs: f32,
    /// The placement has floors only beyond the seed's reach above or below. The reference keeps
    /// the server height and ignores travel until the next placement or zone change.
    floorless_hold: bool,
    /// The last failed surface query; waiting for a load is not a failed query.
    /// While set, the placement's column has no up-facing surface at all, and travel is held as
    /// for `floorless_hold`. The query repeats each tick, so a floor that loads later still lands.
    pub grounding_failure: Option<super::grounding::GroundingFailed>,
    /// Continuous body facing (radians) while a standing Q/E turn is held. The
    /// body's wire heading is a u8, and re-deriving the facing from last tick's
    /// quantized heading would round the 1.15-unit-per-tick turn down to a
    /// 1-unit step; it reseeds from the server heading when no turn key is
    /// held.
    qe_facing: Option<f32>,
    /// Accumulates first-person standing turns; the timestamp rejects skipped movement ticks.
    fp_facing: Option<(u8, std::time::Duration)>,
    identity: Option<(Option<u32>, Option<u16>, Option<u32>, u64)>,
    /// Retail's both-zoom-keys flag (`FFXiMain.dll retail-2026-09`: `[0x10456D84]`, set at RVA
    /// 0x1F806): while it stands the focal eases toward neutral instead of taking any zoom arm, and it
    /// clears when that ease closes to under one focal unit (M34).
    zoom_neutral_latch: bool,
    /// Time since the last stand-up request of a held movement key.
    stand_request_secs: f32,
}

impl DispatchLocals {
    /// A server placement with no floor in reach, once its zone collision has loaded. The
    /// reference keeps the server height there and refuses walking in every direction; turning
    /// still works. Observed over a far plateau (`!pos -290 102 380 106`) and over a column with
    /// no surface (`!pos 180 255 1.9 106`, one 2 s walk hold so far):
    /// docs/floorless-hold-paired-observations-survey-5ef9-w50-20261203.json,
    /// docs/floorless-hold-eye-y-walk-paired-observations-impl-9wsn-w18-20261205.json.
    fn placement_holds_travel(&self) -> bool {
        self.floorless_hold || self.grounding_failure.is_some()
    }

    fn identity_of(
        snapshot: &kuluu_snapshot::SceneSnapshot,
    ) -> (Option<u32>, Option<u16>, Option<u32>, u64) {
        (
            snapshot.self_char_id,
            snapshot.zone_id,
            kuluu_render::snapshot::effective_zone_file_id(snapshot),
            snapshot.zone_generation,
        )
    }

    /// Whether the movement step has already resolved the ground seed of this zone-in.
    fn has_placed(&self, snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
        self.identity == Some(Self::identity_of(snapshot)) && self.zone_in_seed && !self.ground_seed
    }
}

#[derive(SystemParam)]
pub struct HudCaptureParams<'w> {
    pub hud_hidden: ResMut<'w, kuluu_render::hud_hide::HudHidden>,
    pub screenshot: Option<ResMut<'w, Messages<super::player_screenshot::PlayerScreenshotRequest>>>,
}

/// The reference runs from a movement stick deflected past this share of its travel and walks
/// below it.
const LIGHT_STICK_MAX: f32 = 0.9;

/// The reference's camera axis merge: a held camera key wins over the stick,
/// and they never add (docs/virtual-gamepad-paired-observations-20261202.json).
fn key_or_stick(key: f32, stick: f32) -> f32 {
    if key == 0.0 {
        stick
    } else {
        key
    }
}

#[derive(SystemParam)]
pub struct KeyActionSources<'w> {
    pub keys: Res<'w, ButtonInput<KeyCode>>,
    pub bindings: Res<'w, Bindings>,
    pub pad: Res<'w, super::gamepad_input::PadPressed>,
    pub pad_stick: Option<Res<'w, super::gamepad_input::PadStickIntent>>,
    pub pointer_walk: Option<Res<'w, kuluu_render::mouse::PointerWalk>>,
}

#[derive(SystemParam)]
pub struct CameraInputParams<'w> {
    pub mode: ResMut<'w, CameraMode>,
    pub chase: ResMut<'w, ChaseCamera>,
    pub cursor_lock: ResMut<'w, CursorLockRequest>,
    pub lock_on: ResMut<'w, LockOn>,
    pub transition: ResMut<'w, CameraTransition>,
    /// While a Mog House Layout level is open, the view key belongs to it.
    pub layout_view: Option<ResMut<'w, kuluu_render::mog_layout_view::MogLayoutView>>,
    pub layout_cursor: Option<Res<'w, kuluu_render::mog_layout::MogLayoutCursor>>,
}

/// Messages the world input system sends. Bundled to stay within Bevy's
/// system-parameter ceiling.
#[derive(SystemParam)]
pub struct WorldOutputParams<'w> {
    pub exit: MessageWriter<'w, AppExit>,
    /// Present with the Attack key owner; without it the key does nothing.
    pub attack: Option<MessageWriter<'w, super::engage::AttackKeyPressed>>,
    /// Present with the Check key owner; without it the key does nothing.
    pub check: Option<MessageWriter<'w, super::engage::CheckKeyPressed>>,
    /// Present with the command key owner; without it those keys do nothing.
    pub command_line: Option<MessageWriter<'w, super::engage::CommandKeyPressed>>,
    /// Present with the feedback presenter; without it a refused rest key prints nothing.
    pub feedback: Option<MessageWriter<'w, super::command_feedback::CommandFeedbackEmitted>>,
}
use kuluu_render::{
    heading_for_yaw, yaw_for_heading, Action, Bindings, CameraMode, CameraTransition, ChaseCamera,
    ChatBuffer, CursorLockRequest, InputMode, IsSelf, LockOn, LockOnToggle, MenuKind, MenuStack,
    OperatorCamera, PassiveCursorState, SceneState, Target, ViewFov, WorldEntity, ZoomArm,
};
use kuluu_snapshot::EntityKind;
use tokio::sync::mpsc;

use kuluu_session::state::{ActionKind, AgentCommand};

use super::command_surface::{error_message, CommandFeedback, MessageResource};

/// Set by a modal world-input owner (e.g. `FishingInputPlugin`) that ran
/// before [`handle_input_system`] and consumed this frame's world keys.
/// `handle_input_system` clears it every frame and skips world actions.
/// Target selection reads the claim after the handler, so it also skips them.
#[derive(Resource, Default)]
pub struct WorldInputClaim {
    claimed: bool,
    seen_by_input: bool,
}

impl WorldInputClaim {
    pub fn claim(&mut self) {
        self.claimed = true;
    }

    /// Clears the pending claim and records it as this frame's world-input state.
    pub fn take(&mut self) -> bool {
        let claimed = std::mem::take(&mut self.claimed);
        self.seen_by_input = claimed;
        claimed
    }

    /// Whether the world input handler saw a modal claim this frame.
    pub fn claimed_this_frame(&self) -> bool {
        self.seen_by_input
    }
}

/// Held by a menu page while it types into a text field, such as the bazaar
/// comment box. The menu stays open, so [`InputMode`] is still `Menu`; this flag
/// keeps the field's letters out of keyboard movement and camera turns.
#[derive(Resource, Default)]
pub struct MenuTextFocus(pub bool);

// The first-person A/D view-rotate rate (about 71 heading units over a 2 s
// hold, or 0.87 rad/s) follows an unverified lead, video of an unidentified
// client. The reference rate is not yet observed.
pub const HEADING_TURN_RATE: f32 = 0.86;

// A/D turn rate in first person and while auto-running. The reference turned at about 120 deg/s in
// both (`first_person` and `auto_run_steer` in
// docs/movement-contact-turn-diagonal-paired-observations-20261202.json), two degrees per movement
// tick. Behind the player Q/E turn at the camera orbit law's rate instead ([`qe_sweep`]).
const RETAIL_AUTORUN_STEER_DEG_PER_TICK: f32 = 2.0;
pub const ROTATE_KEY_RATE_RAD_PER_SEC: f32 =
    RETAIL_AUTORUN_STEER_DEG_PER_TICK * (std::f32::consts::PI / 180.0) * RETAIL_MOVE_TICKS_PER_SEC;

// The aim laws (Q/E orbit, arrow keys and mouse position alike) are single-
// sourced in kuluu_render::mouse. A held axis is digital ±1 here; how much a retail
// keyboard key contributes to its action axis is unresolved (FFXiMain.dll
// retail-2026-09 `GetAnalogKey` RVA 0x123970 dispatches per-action getters), so the
// rate carries that unknown rather than an extra tuning factor.
use kuluu_render::mouse::{
    camera_height_pitch_rate_rad_per_sec, camera_orbit_yaw_rate_rad_per_sec,
    FOLLOW_ACTOR_FREE_RUN_DEFAULT,
};

// Both pitch keys held eases toward vertical (0 rad); retail has no both-keys
// tilt snap at all, this is a product choice mirroring zoom's neutral focal.
// That retail has no both-keys tilt snap is unverified.
const PITCH_BOTH_KEYS_TARGET: f32 = 0.0;
const PITCH_BOTH_KEYS_DECAY: f32 = 0.25;

const STRAFE_CANCEL_MS: u64 = 300;

/// While a movement key is held in a heal rest or a sit, the reference asks to stand again about
/// this often, until the server status ends it (kuluu-next-f6s0.67.116). The margin over the
/// session's 1 s send interval keeps a repeat from being refused.
const STAND_REQUEST_REPEAT_SECS: f32 = 1.05;

use kuluu_session::state::{
    ground_correction_matches, move_speed_yps, walk_speed_yps, GROUND_CORRECTION_XY_EPSILON_YALMS,
};

// Movement tick (unverified lead:
// research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp,
// ControllableActor::StepControl, ControllableActor::ChangeVectorLengthByDirection):
// StepControl turns the actor's yalms/second speed into a per-tick step by
// dividing by 60, and the locked-on side-step lengths are per-tick constants in
// that same unit. GameManager::SmoothedTimeDeltaScale = 60 / EffectiveFramerate
// puts every other "tick" countdown in this same unit, so the walker's contact
// budget (walker::consts) imports it rather than re-typing the rate.
pub(crate) const RETAIL_MOVE_TICKS_PER_SEC: f32 = 60.0;
const LOCKED_SIDE_STEP_DIVISOR: f32 = 16.0;
const LOCKED_SIDE_STEP_DIVISOR_MOUNTED: f32 = 8.0;
/// The backward step is the walk speed over the tick rate, and mounted it is the
/// same walk speed over half of it - the only place the mount doubling comes
/// from, since BaseActor::GetWalkSpeed() is neither doubled nor clamped the way
/// StepControl's run speed is.
const LOCKED_BACK_STEP_DIVISOR: f32 = 60.0;
const LOCKED_BACK_STEP_DIVISOR_MOUNTED: f32 = 30.0;

/// The backward share of a third-person stick that ends auto-run. The reference keeps the run at
/// 0.83 and ends it at 0.91 (docs/autorun-stick-steer-reference-20261228.json).
const THIRD_PERSON_BACK_CANCEL_SHARE: f32 = 0.87;

/// The cosines between stick and run direction below which the stick ends auto-run in first person
/// and locked on (docs/charts/movement-gamepad-autorun-steering.md).
const FIRST_PERSON_AUTORUN_CANCEL_COS: f32 = -0.5;
const LOCKED_AUTORUN_CANCEL_COS: f32 = 0.3;

const PREDICTION_RESYNC_YALMS: f32 = 5.0;

/// Smallest one-tick ground step of a scripted (dialog) walk that counts as travel. The floor lift
/// leaves the predicted feet off the event's height, and the lerp back then moves the body by f32
/// rounding, about 1e-5 yalm. The reference starts no gait when an event places the player
/// (docs/cs955-player-and-move-speed-20261221.json), so such a step must not read as moving.
const DIALOG_WALK_MIN_STEP_YALMS: f32 = 1e-3;
/// A placement this close to the predicted position repeats it rather than moving the body.
const SAME_PLACEMENT_YALMS: f32 = 1e-3;

// A pure exponential barely moves out of a wide gap, so the camera released
// from a lock reads as a snap then a long glide on its way back behind the
// body: turn at a constant max rate until the gap is this small, then let the
// exponential settle in.
pub(crate) const LOCK_CAM_MAX_TURN_RAD_PER_SEC: f32 = 4.5;
pub(crate) const LOCK_CAM_ARRIVAL_GAP_RAD: f32 = 0.35;

const DIALOG_FLOOR_SNAP_EPSILON: f32 = 1e-3;

#[derive(Resource, Clone)]
pub struct CommandTx(pub mpsc::Sender<AgentCommand>);

#[derive(Resource, Default)]
pub struct AutoRun {
    pub phantom_forward: bool,
    pub strafe_held_since: Option<Instant>,
}

#[derive(Resource, Default)]
pub struct HeadingTurnAccum {
    pub units: f32,
}

#[allow(clippy::too_many_arguments)]
pub fn reset_interaction_flags_on_zone_change(
    state: Res<SceneState>,
    events: Option<Res<kuluu_render::EventLog>>,
    movement: Option<Res<DispatchLocals>>,
    camera_mode: Res<CameraMode>,
    mut prev_zone: Local<Option<Option<u16>>>,
    mut next_event: Local<u64>,
    mut mog_house_pose: Local<Option<(f32, f32)>>,
    // The door menu's exit request left and its zone-in has not been seated yet.
    mut mog_exit_requested: Local<bool>,
    // A camera reseat waiting for the new zone's position.
    mut reseat: Local<bool>,
    mut autorun: ResMut<AutoRun>,
    mut lock_on: ResMut<LockOn>,
    mut target: ResMut<Target>,
    mut rest: ResMut<kuluu_render::combat_stance::RestStance>,
    mut chase: ResMut<ChaseCamera>,
) {
    let zone = state.snapshot.zone_id;
    let switched = matches!(*prev_zone, Some(p) if p != zone);
    // The seat of a placement ends with its zone. It is not cleared at the arrival: in a zone whose
    // collision is still loaded, the movement step can ground the new placement before this runs.
    if matches!(*prev_zone, Some(Some(_))) && switched {
        chase.seat_rise = 0.0;
    }
    *prev_zone = Some(zone);
    // Every zone-in reports ZoneChanged, including a re-entry into the same zone, which leaves
    // zone_id unchanged.
    let zoned_in = events.is_some_and(|events| {
        let mut seen = false;
        for (_, event) in events
            .recent_with_index()
            .filter(|(i, _)| *i >= *next_event)
        {
            match event {
                kuluu_snapshot::ViewerEvent::ZoneChanged { .. } => seen = true,
                kuluu_snapshot::ViewerEvent::MogHouseExitRequested => *mog_exit_requested = true,
                kuluu_snapshot::ViewerEvent::ZoneLineRefused => *mog_exit_requested = false,
                _ => {}
            }
        }
        *next_event = events.pushed_total;
        seen
    });
    if state.snapshot.stage == kuluu_snapshot::Stage::Disconnected {
        *mog_house_pose = None;
        *mog_exit_requested = false;
    }
    let in_mog_house = state.snapshot.myroom.is_some();
    let in_room = state.snapshot.entered_by_room_login();
    let facing_yaw = kuluu_render::yaw_for_server_heading(state.snapshot.self_pos.heading);
    if switched || zoned_in {
        *autorun = AutoRun::default();
        lock_on.target_id = None;
        target.id = None;
        *rest = kuluu_render::combat_stance::RestStance::default();
        *reseat = true;
    }
    // The zone change empties the entity table before the new self record arrives, and until then
    // `self_pos` is the default pose (kuluu-next-f302).
    let positioned = state
        .snapshot
        .self_char_id
        .is_none_or(|id| state.snapshot.entities.iter().any(|e| e.id == id));
    if !*reseat {
        if in_mog_house {
            *mog_house_pose = Some((chase.yaw - facing_yaw, chase.distance));
        } else if zone.is_some() {
            *mog_house_pose = None;
        }
        return;
    }
    if zone.is_none() || !positioned {
        return;
    }
    *reseat = false;
    // Leaving a Mog House by its door menu keeps the camera's turn from the character and its
    // standoff; a floor change and every other zone-in, a GM zone change out of the house
    // included, do not
    // (docs/mog-house-camera-exit-paired-implement-b978-w38-20261223.json,
    // docs/camera-seat-and-concierge-cancel-paired-implement-084c-w192-20261224.json).
    // Zone-out publishes no zone and no Mog House, so the pose outlives it.
    let by_door = std::mem::take(&mut *mog_exit_requested);
    let kept = mog_house_pose.filter(|_| by_door && !in_room);
    // Except for that exit, every zone-in puts the reference camera back to its login pose: behind
    // the character's new facing at the resting pitch and distance. Its zoom is kept.
    // Snap rather than smooth: the player teleported, so a lerp would smear the eye across the
    // two zones' coordinates.
    chase.yaw = facing_yaw + kept.map_or(0.0, |(turn, _)| turn);
    match *camera_mode {
        CameraMode::FirstPerson => {
            chase.pitch = kuluu_render::camera::first_person_default_pitch();
        }
        _ => {
            (chase.distance, chase.pitch) = ChaseCamera::zone_in_seat(in_room);
            if let Some((_, standoff)) = kept {
                // The eye keeps the resting rise over the anchor at the kept standoff.
                let (resting, resting_pitch) = ChaseCamera::zone_in_seat(false);
                chase.distance = standoff;
                chase.pitch = (resting * resting_pitch.tan()).atan2(standoff);
            }
        }
    }
    chase.snap_to_anchor = true;
    chase.snap_in_zone = false;
    // With the collision still loaded, the movement step can place the player before this runs.
    chase.awaiting_floor = !movement.is_some_and(|movement| movement.has_placed(&state.snapshot));
}

/// `/automove` was submitted. [`automove_latch_system`] answers it.
#[derive(Message, Debug, Clone, Copy)]
pub struct AutoMoveRequested;

/// The auto-run latch after `/automove`. The reference ignores it at rest, keeps
/// a running latch (it does not toggle off), and latches while the player moves
/// (docs/slash-command-november-followup-observations.json).
pub fn autorun_after_automove(phantom_forward: bool, moved_recently: bool) -> bool {
    phantom_forward || moved_recently
}

/// Chat holds the player still while the line is typed, so the question is
/// whether the player was moving when the chat opened.
#[derive(Default)]
pub struct AutoMoveWatch {
    last_pos: Option<(f32, f32)>,
    last_move_secs: Option<f32>,
    was_chat: bool,
    moving_at_chat_open: bool,
    last_chat_secs: Option<f32>,
}

/// Latches auto-run for each `/automove` when the player is moving.
pub fn automove_latch_system(
    mut requests: MessageReader<AutoMoveRequested>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    time: Res<Time>,
    mut autorun: ResMut<AutoRun>,
    mut watch: Local<AutoMoveWatch>,
) {
    let now = time.elapsed_secs();
    let pos = (state.snapshot.self_pos.pos.x, state.snapshot.self_pos.pos.y);
    if watch.last_pos.is_some_and(|p| p != pos) {
        watch.last_move_secs = Some(now);
    }
    watch.last_pos = Some(pos);
    let recent = |watch: &AutoMoveWatch, window: f32| {
        watch.last_move_secs.is_some_and(|t| now - t <= window)
    };
    let in_chat = matches!(*mode, InputMode::Chat(_));
    if in_chat {
        if !watch.was_chat {
            watch.moving_at_chat_open = recent(&watch, AUTOMOVE_CHAT_OPEN_WINDOW_SECS);
        }
        watch.last_chat_secs = Some(now);
    }
    watch.was_chat = in_chat;
    if requests.read().count() == 0 {
        return;
    }
    let from_chat = watch.moving_at_chat_open
        && watch
            .last_chat_secs
            .is_some_and(|t| now - t <= AUTOMOVE_CHAT_CLOSE_WINDOW_SECS);
    let moved = from_chat || recent(&watch, FOLLOW_BREAK_MOVING_WINDOW_SECS);
    autorun.phantom_forward = autorun_after_automove(autorun.phantom_forward, moved);
}

/// How recently the player moved when chat opened to count as moving.
const AUTOMOVE_CHAT_OPEN_WINDOW_SECS: f32 = 0.3;
/// How long after chat closes its submitted line still counts as sent from chat.
const AUTOMOVE_CHAT_CLOSE_WINDOW_SECS: f32 = 0.5;

/// How recently the player moved for a follow break to leave it running.
const FOLLOW_BREAK_MOVING_WINDOW_SECS: f32 = 0.6;

/// Whether a /follow that just ended leaves the player auto-running. The reference keeps
/// running in its last heading when the leader leaves the entity list while it chases (observed
/// 2026-12-14, kuluu-next-f6s0.37.11). A follower standing still at the break stays still. A goal
/// that ends with the leader still followable ended by player input or a lock, so it never latches.
/// A listed leader that `/follow` now refuses is not followable; the reference's movement code
/// drops it without ending the run (static reading, pin 4cb22de1).
pub fn follow_break_latches_autorun(
    followed: Option<u32>,
    goal_is_following: bool,
    leader_followable: bool,
    moved_recently: bool,
) -> bool {
    followed.is_some() && !goal_is_following && !leader_followable && moved_recently
}

#[derive(Default)]
pub struct FollowBreakWatch {
    followed: Option<u32>,
    last_pos: Option<(f32, f32)>,
    last_move_secs: Option<f32>,
    zone_generation: u64,
}

/// Latches auto-run when /follow ends because the leader left the entity list while the
/// player was running.
pub fn follow_break_autorun_system(
    state: Res<SceneState>,
    time: Res<Time>,
    mut autorun: ResMut<AutoRun>,
    mut watch: Local<FollowBreakWatch>,
) {
    let snap = &state.snapshot;
    let now = time.elapsed_secs();
    let pos = (snap.self_pos.pos.x, snap.self_pos.pos.y);
    if watch.last_pos.is_some_and(|p| p != pos) {
        watch.last_move_secs = Some(now);
    }
    watch.last_pos = Some(pos);
    if watch.zone_generation != snap.zone_generation {
        watch.zone_generation = snap.zone_generation;
        watch.followed = None;
        return;
    }
    let following = match snap.current_goal {
        Some(kuluu_snapshot::ReactorGoal::Following { target_id, .. }) => Some(target_id),
        _ => None,
    };
    if let Some(followed) = watch.followed {
        let followable = snap
            .entities
            .iter()
            .any(|e| e.id == followed && !e.follow_refused());
        let moved = watch
            .last_move_secs
            .is_some_and(|t| now - t <= FOLLOW_BREAK_MOVING_WINDOW_SECS);
        if follow_break_latches_autorun(Some(followed), following.is_some(), followable, moved) {
            autorun.phantom_forward = true;
        }
    }
    watch.followed = following;
}

pub fn advance_heading_turn(
    accum_units: &mut f32,
    rate_rad_per_sec: f32,
    dt_secs: f32,
) -> (i32, f32) {
    let float_delta = rate_rad_per_sec * (256.0 / std::f32::consts::TAU) * dt_secs;
    if rate_rad_per_sec == 0.0 {
        *accum_units = 0.0;
        return (0, 0.0);
    }
    *accum_units += float_delta;
    let whole = accum_units.trunc();
    *accum_units -= whole;
    (whole as i32, float_delta)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedMoveInputs {
    pub forward: i32,
    pub strafe: i32,
    pub steer: i32,
    pub rotate_dir: i32,
}

/// Third-person movement is camera-relative. This follows an unverified lead,
/// video of an unidentified client:
/// W/A/S/D pick a run direction in the camera frame and the character turns
/// into it at full speed — S runs toward the camera, A/D never rotate in place
/// (that's Q/E, which first person ignores, and A/D in first person), and there is no unlocked
/// backpedal. Locked on, the character faces the target: A/D strafe and S
/// backpedals instead, and Q/E do nothing.
#[allow(clippy::too_many_arguments)]
pub fn resolve_move_inputs(
    forward_held: bool,
    backward_held: bool,
    turn_left: bool,
    turn_right: bool,
    strafe_left: bool,
    strafe_right: bool,
    rotate_left: bool,
    rotate_right: bool,
    autorun_forward: bool,
    locked: bool,
) -> ResolvedMoveInputs {
    let mut forward = i32::from(forward_held) - i32::from(backward_held);
    if autorun_forward {
        forward = forward.max(1);
    }
    let mut strafe = i32::from(strafe_right) - i32::from(strafe_left);
    let rotate_dir = qe_dir(rotate_left, rotate_right, locked);
    let mut steer = 0;
    let turn = i32::from(turn_right) - i32::from(turn_left);
    if locked {
        strafe = (strafe + turn).clamp(-1, 1);
    } else {
        steer = turn;
    }
    ResolvedMoveInputs {
        forward,
        strafe,
        steer,
        rotate_dir,
    }
}

/// Q/E's turn direction, Q negative; locked on they do nothing.
fn qe_dir(rotate_left: bool, rotate_right: bool, locked: bool) -> i32 {
    if locked {
        0
    } else {
        i32::from(rotate_right) - i32::from(rotate_left)
    }
}

/// The chase-yaw turn Q/E make over `dt` for a `rotate_dir` (Q negative): the camera orbit law's
/// rate, which the body turns and a run steers at too. The reference ignores Q/E in first person
/// (docs/movement-contact-turn-diagonal-paired-observations-20261202.json), so callers pass 0 there.
fn qe_sweep(rotate_dir: i32, distance: f32, dt: f32) -> f32 {
    camera_orbit_yaw_rate_rad_per_sec(
        -rotate_dir as f32,
        FOLLOW_ACTOR_FREE_RUN_DEFAULT,
        Some(distance),
    ) * dt
}

/// Whether a Q/E sweep turns a player that `lock` holds in place. The reference turns the body under
/// Bind (11) in chase view, while Sleep I, petrification, stun, Charm and terror hold it
/// (kuluu-next-f6s0.35.6, kuluu-next-n2df.13).
fn held_qe_turns_body(
    lock: kuluu_render::movement_lock::MovementLock,
    dead: bool,
    first_person: bool,
) -> bool {
    lock.holds_in_place() && lock.allows_turning() && !dead && !first_person
}

/// Whether autorun survives a frame that holds the player in place. Sleep I, petrification, stun,
/// Charm and terror suspend the run, which resumes without input once they lift; Bind ends it. Death and rest
/// also end it; the reference observation (kuluu-next-f6s0.35.6) covers the status effects only.
fn held_keeps_autorun(lock: kuluu_render::movement_lock::MovementLock, dead: bool) -> bool {
    lock.holds_in_place() && lock.keeps_travel_intent() && !dead
}

/// A Q/E `sweep` the player cannot take, so the camera turns alone and follows round at the catch
/// ([`ChaseCamera::turn_owed`]).
fn turn_camera_alone(chase: &mut ChaseCamera, sweep: f32) {
    chase.turn_owed += sweep;
}

/// Which quadrant, relative to the direction the actor is aimed at, a movement
/// vector falls in. Retail rotates the aim direction by +/-45 degrees and reads
/// the two dot-product signs; its two side ids (2 and 4) take the same step
/// length, so they share one variant here
/// (research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp,
/// ControllableActor::GetMoveVecDirId).
/// The retail rules here are unverified implementation history (research/XIClient).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirId {
    Forward,
    Side,
    Backward,
}

const MOVE_DIR_MIN_MAGNITUDE: f32 = 0.001;

/// `forward`/`strafe` are the movement vector in the actor's own frame, the
/// frame retail buckets in: `forward` along the aim, `strafe` along body-right.
/// There the two rotated dot products reduce exactly to `forward - strafe` and
/// `forward + strafe` (up to the positive `cos 45` both share), which keeps an
/// exact 45-degree diagonal on retail's `>= 0` side of the tie instead of
/// letting it fall out of float noise in an aim that round-tripped through a u8
/// heading. Retail's id 0 (a vector too short to classify) falls through to the
/// forward case, so a standstill returns [`MoveDirId::Forward`].
/// The retail bucketing is unverified implementation history (research/XIClient).
pub fn move_vec_dir_id(forward: f32, strafe: f32) -> MoveDirId {
    if (forward * forward + strafe * strafe).sqrt() < MOVE_DIR_MIN_MAGNITUDE {
        return MoveDirId::Forward;
    }
    match (forward - strafe >= 0.0, forward + strafe >= 0.0) {
        (true, true) => MoveDirId::Forward,
        (false, false) => MoveDirId::Backward,
        _ => MoveDirId::Side,
    }
}

/// Speed for this tick's step, in yalms/second. Retail scales movement by
/// direction only while locked on ("parallel move"), so free-running is full
/// speed in every direction; `locked_dir` is `None` when not locked on.
/// Retail claims here are unverified implementation history (research/XIClient).
/// `walk_scale` is the walk-lock analog multiplier, which retail normalizes
/// away for the side and backward buckets: those take absolute lengths (a
/// sixteenth of a yalm per tick, an eighth mounted, and the walk speed
/// backwards, doubled mounted). The forward bucket keeps the mounted and
/// clamped run speed the vector arrived with - the backward one is
/// `GetWalkSpeed()`, a third of the raw packet speed with neither the mount
/// doubling nor the 30 y/s cap
/// (research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp,
/// ControllableActor::HandleThirdPersonControl gate on IsParallelMove,
/// ControllableActor::ChangeVectorLengthByDirection;
/// research/XIClient/src/XIClient/source/World/Actor/BaseActor.cpp,
/// BaseActor::GetWalkSpeed).
///
/// Forward is an inference, not a literal read: the decompiled forward case
/// normalizes the vector and re-multiplies by its now-unit magnitude, which
/// would make every locked-on forward step a whole yalm per tick (60 y/s). It
/// is read as the length-preserving save/normalize/restore the same file spells
/// out explicitly a few blocks up (ControllableActor.cpp ControllableActor::HandleThirdPersonControl), which is
/// also what retail plays: locked-on forward is the ordinary run speed.
///
/// A held-in-place actor (speed 0) has a zero movement vector, and retail's
/// direction lengths are a multiply or a divide on it, so it stays zero: the
/// absolute side step must not conjure movement out of a bind.
pub fn move_step_speed_yps(
    locked_dir: Option<MoveDirId>,
    packet_speed: u8,
    walk_scale: f32,
    mounted: bool,
) -> f32 {
    if packet_speed == 0 {
        return 0.0;
    }
    match locked_dir {
        None | Some(MoveDirId::Forward) => move_speed_yps(packet_speed, mounted) * walk_scale,
        Some(MoveDirId::Side) => {
            let divisor = if mounted {
                LOCKED_SIDE_STEP_DIVISOR_MOUNTED
            } else {
                LOCKED_SIDE_STEP_DIVISOR
            };
            RETAIL_MOVE_TICKS_PER_SEC / divisor
        }
        Some(MoveDirId::Backward) => {
            let divisor = if mounted {
                LOCKED_BACK_STEP_DIVISOR_MOUNTED
            } else {
                LOCKED_BACK_STEP_DIVISOR
            };
            walk_speed_yps(packet_speed) * RETAIL_MOVE_TICKS_PER_SEC / divisor
        }
    }
}

/// Rate the walker paces its vertical merge with, in yalms/second. It is
/// normally the run/walk speed, but the locked-on side and backward steps are
/// absolute lengths that can exceed it (walk-locked strafing is 3.75 y/s of
/// feet against a 1.67 y/s merge), and a merge slower than the feet travel
/// leaves them behind the floor on a staircase.
pub fn ground_merge_pace_yps(move_yps: f32, step_yps: f32) -> f32 {
    move_yps.max(step_yps)
}

/// The pose intent handed to animation selection. research/xim Actor.kt getMovementDirection
/// buckets the live velocity into Forward/Left/Right/Backward against a state-dependent reference:
/// the target direction when locked, else the camera view while strafing (thresholds cos +0.25 /
/// −0.75; no reference ⇒ forward run). kuluu reaches the same buckets structurally: the free
/// walker turns the body onto travel each tick (camera_relative_motion_heading), so free motion is
/// always the Forward bucket — run clip, never a side strafe — and once the locked body has
/// squared to the target its input axes are already target-relative, which is what the buckets see.
pub fn pose_intent(locked: bool, moving: bool, forward: f32, strafe: f32) -> (f32, f32) {
    if locked {
        (forward, strafe)
    } else if moving {
        (1.0, 0.0)
    } else {
        (0.0, 0.0)
    }
}

/// World-space run heading for a camera-relative move: `forward` along the
/// camera's forward axis, `steer` along camera-right. Components are analog
/// (a stick preserves its direction ratio; keyboard passes -1/0/1). Callers
/// guarantee at least one component is non-zero (steer_in_chase requires it).
pub fn camera_relative_motion_heading(camera_forward_h: u8, forward: f32, steer: f32) -> u8 {
    let (cf_x, cf_y) = heading_to_forward(camera_forward_h);
    let (cr_x, cr_y) = heading_to_forward(camera_forward_h.wrapping_add(64));
    let mx = cf_x * forward + cr_x * steer;
    let my = cf_y * forward + cr_y * steer;
    let motion_radians = my.atan2(mx);
    let motion_raw = motion_radians * -(128.0 / std::f32::consts::PI);
    (motion_raw.round() as i32).rem_euclid(256) as u8
}

/// Returns the travel direction in chase-yaw coordinates without packet-heading quantization.
/// Pitch affects the observed third-person movement basis before horizontal normalization.
fn camera_relative_motion_yaw(yaw: f32, pitch: f32, forward: f32, steer: f32) -> f32 {
    let x = -yaw.sin() * forward + yaw.cos() * pitch.cos() * steer;
    let z = -yaw.cos() * pitch.cos() * forward - yaw.sin() * steer;
    (-x).atan2(-z)
}

/// Returns this tick's chase-camera run direction and the Q/E latch to keep.
///
/// The pinned reference re-reads the live camera every frame for a held run, so a camera that swings
/// behind a sliding body turns the run with it (reference observation:
/// `testdata/chase_run_request.json`). A held Q/E turns the run from a latch that starts at the live
/// camera direction; the latch ends when no turn key is held.
fn chase_run_yaw(
    latch: Option<(i32, f32)>,
    yaw: f32,
    pitch: f32,
    forward: f32,
    steer: f32,
    turn: f32,
) -> (f32, Option<(i32, f32)>) {
    let live = camera_relative_motion_yaw(yaw, pitch, forward, steer);
    if turn == 0.0 {
        return (live, None);
    }
    let sign = if forward > 0.0 { 1 } else { -1 };
    let base = match latch {
        Some((latched_sign, latched_yaw)) if latched_sign == sign => latched_yaw,
        _ => live,
    };
    (base + turn, Some((sign, base + turn)))
}

/// A steer key pressed, or held, while the auto-run direction is past this angle from the camera
/// forward toward the other key's side ends auto-run. The reference ended it at 73 degrees and
/// more and kept it at 70 degrees and less
/// (`docs/movement-autorun-reverse-steer-observations-20261223.json`).
const AUTORUN_REVERSE_STEER_RAD: f32 = 71.0 * std::f32::consts::PI / 180.0;

/// Whether `input` (+1 toward the left key, -1 toward the right) ends an auto-run that runs at
/// `run_yaw` under a camera facing `camera_yaw`.
fn steer_key_ends_autorun(run_yaw: f32, camera_yaw: f32, input: f32) -> bool {
    use std::f32::consts::{PI, TAU};
    let offset = (run_yaw - camera_yaw + PI).rem_euclid(TAU) - PI;
    input * offset < -AUTORUN_REVERSE_STEER_RAD
}

/// One tick of the auto-run steer: the stored run direction in chase-yaw coordinates, or `None`
/// before the first A/D press. `input` is +1 toward the left key and -1 toward the right.
/// A steer starts at `live_yaw`; `turn` is this tick's Q/E turn. The reference turns the run at
/// the full rate from the first frame of the press and stops it on the release frame
/// (`docs/melee-autorun-jobchange-paired-implement-084c-w662-20261226.json`). The drawn body
/// eases into that direction on its own.
fn advance_autorun_steer(
    steer: Option<f32>,
    live_yaw: f32,
    input: f32,
    turn: f32,
    dt: f32,
) -> Option<f32> {
    if steer.is_none() && input == 0.0 {
        return None;
    }
    Some(steer.unwrap_or(live_yaw) + input * ROTATE_KEY_RATE_RAD_PER_SEC * dt + turn)
}

/// A steer key turns the auto-run at the full rate. The stick turns it by its sideways share, and a
/// light stick by a third of that; a stick straight ahead keeps the direction
/// (docs/autorun-stick-steer-reference-20261228.json).
fn autorun_steer_input(key: i32, stick: Vec2, light: bool) -> f32 {
    if key != 0 {
        return -(key as f32);
    }
    let scale = if light {
        kuluu_snapshot::speed::WALK_SPEED_SCALE
    } else {
        1.0
    };
    -stick_share(stick).x * scale
}

/// Which rule reads the movement stick while auto-run is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutorunView {
    ThirdPerson,
    FirstPerson,
    Locked,
}

/// Whether the movement stick ends auto-run. `stick` and `run` are unit vectors in one frame, with
/// +y the camera forward in third person and the body facing in first person. The third-person
/// rule reads the stick alone.
fn stick_ends_autorun(view: AutorunView, stick: Vec2, run: Vec2) -> bool {
    match view {
        AutorunView::ThirdPerson => stick.y < -THIRD_PERSON_BACK_CANCEL_SHARE,
        AutorunView::FirstPerson => stick.dot(run) < FIRST_PERSON_AUTORUN_CANCEL_COS,
        AutorunView::Locked => stick.dot(run) < LOCKED_AUTORUN_CANCEL_COS,
    }
}

/// The wire-space ground direction of a chase-yaw run direction.
fn run_direction(yaw: f32) -> Vec2 {
    Vec2::new(-yaw.sin(), yaw.cos())
}

/// Retail resolves pad-vs-keyboard analog input by magnitude: whichever
/// source deflects further wins, ties to the keyboard
/// (research/XIClient InputManager::GetAnalogKey).
/// Unverified implementation history, not a reference observation.
pub fn pick_mag(keyboard: f32, pad: f32) -> f32 {
    if pad.abs() > keyboard.abs() {
        pad
    } else {
        keyboard
    }
}

/// The unlocked first-person movement input, as shares of the run speed and of the turn rate.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct FirstPersonDrive {
    forward: f32,
    turn: f32,
}

/// How a movement input splits between sideways (x) and forward (y).
fn stick_share(input: Vec2) -> Vec2 {
    input.normalize_or_zero()
}

/// The input has unit length, so a diagonal splits between running and turning
/// (docs/first-person-turn-while-running-reference-20261228.json).
fn first_person_drive(forward: f32, sideways: f32) -> FirstPersonDrive {
    let unit = stick_share(Vec2::new(sideways, forward));
    FirstPersonDrive {
        forward: unit.y,
        turn: unit.x,
    }
}

/// [`pick_mag`] reduced to a sign, for the gates that ask whether an axis is
/// held (locked-on strafe and backpedal, first-person forward).
pub fn merge_dir(keyboard: i32, pad: f32) -> i32 {
    if pad.abs() > keyboard.abs() as f32 {
        if pad > 0.0 {
            1
        } else {
            -1
        }
    } else {
        keyboard
    }
}

fn mode_blocks_walking(mode: &InputMode) -> bool {
    matches!(
        mode,
        InputMode::Dialog(_) | InputMode::GmTell(_) | InputMode::DeliveryBox
    )
}

pub fn mode_cancels_autorun(mode: &InputMode) -> bool {
    mode_blocks_walking(mode)
        || matches!(mode, InputMode::Check | InputMode::Bazaar | InputMode::Shop)
}

/// The unit travel direction `(forward, strafe)` of one locked-on or
/// first-person step. The reference follows the stick angle while locked on and
/// steps at the full speed of the sector it falls in, so only the direction counts.
pub fn travel_direction(forward: f32, strafe: f32) -> (f32, f32) {
    let length = forward.hypot(strafe);
    if length > 0.0 {
        (forward / length, strafe / length)
    } else {
        (0.0, 0.0)
    }
}

/// The sender of the newest incoming Tell, whom the reply chord addresses.
/// An echo of a sent Tell has no sender and never counts.
fn last_tell_sender(chat: &[kuluu_snapshot::ChatLine]) -> Option<&str> {
    chat.iter()
        .rev()
        .find(|line| line.channel == kuluu_snapshot::ChatChannel::Tell && !line.sender.is_empty())
        .map(|line| line.sender.as_str())
}

/// The window or chat line a pressed Ctrl or Alt letter chord opens, built from
/// the same menu stack and chat buffer the main menu and `/` open.
fn chord_mode(
    bindings: &Bindings,
    pressed: &dyn Fn(Action) -> bool,
    reply_to: Option<&str>,
) -> Option<InputMode> {
    const WINDOWS: [(Action, MenuKind); 6] = [
        (Action::OpenItems, MenuKind::Items),
        (Action::OpenMagic, MenuKind::Magic),
        (Action::OpenAbilities, MenuKind::Abilities),
        (Action::OpenWeaponSkills, MenuKind::Abilities),
        (Action::OpenPetCommands, MenuKind::Abilities),
        (Action::OpenEquipment, MenuKind::Equipment),
    ];
    const CHAT: [(Action, &str); 8] = [
        (Action::ChatSay, "/say "),
        (Action::ChatParty, "/party "),
        (Action::ChatTell, "/tell "),
        (Action::ChatLinkshell, "/linkshell "),
        (Action::ChatReply, "/tell "),
        (Action::ChatUnity, "/unity "),
        (Action::ChatLinkshell2, "/linkshell2 "),
        (Action::ChatAssist, "/assiste "),
    ];
    if let Some((_, kind)) = WINDOWS.iter().find(|(action, _)| pressed(*action)) {
        let mut stack = MenuStack::root();
        stack.push(*kind);
        return Some(InputMode::Menu(stack));
    }
    let (action, prefix) = CHAT.iter().find(|(action, _)| pressed(*action))?;
    let line = match (action, reply_to) {
        (Action::ChatReply, Some(sender)) => format!("/tell {sender} "),
        _ => (*prefix).to_string(),
    };
    let mut buffer = ChatBuffer::with_prefix(&line);
    buffer.swallow_key = bindings.get(*action).map(|bind| bind.key);
    buffer.origin = kuluu_render::input_mode::ChatOrigin::World;
    Some(InputMode::Chat(buffer))
}

/// A map page moves its own cursor or pan with the direction keys, so the walk
/// keys are the page's and the character holds until it closes. A list menu
/// leaves them live (docs/bazaar-movement-paired-20261202.json).
fn map_page_takes_walk_keys(mode: &InputMode) -> bool {
    use kuluu_render::hud::{conquest_presenter, map_screen, region_maps};
    map_screen::map_open(mode) || conquest_presenter::map_open(mode) || region_maps::page_open(mode)
}

/// Modes whose keystrokes belong to a text buffer, not to movement or camera.
/// Auto-run survives on `phantom_forward` alone.
pub fn mode_swallows_keys(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Chat(_))
}

/// The auto-run latch after this frame's toggle press. The reference ignores the toggle at rest:
/// it engages only while the player already holds a movement input, and always disengages.
pub fn autorun_after_toggle(
    phantom_forward: bool,
    toggle_just_pressed: bool,
    moving: bool,
) -> bool {
    match (toggle_just_pressed, phantom_forward) {
        (false, latched) => latched,
        (true, true) => false,
        (true, false) => moving,
    }
}

/// Whether the player holds a movement key, the movement stick, or a pointer walk this frame.
fn movement_input_held(input_src: &KeyActionSources) -> bool {
    const MOVE_ACTIONS: [Action; 6] = [
        Action::MoveForward,
        Action::MoveBackward,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::TurnLeft,
        Action::TurnRight,
    ];
    MOVE_ACTIONS
        .iter()
        .any(|action| input_src.bindings.pressed(*action, &input_src.keys))
        || input_src
            .pad_stick
            .as_deref()
            .is_some_and(|stick| stick.movement != Vec2::ZERO)
        || input_src
            .pointer_walk
            .as_deref()
            .is_some_and(|walk| walk.0 != Vec2::ZERO)
}

#[derive(Resource, Default)]
pub struct LocalPlayerPrediction {
    pub pos: Vec3,
    pub initialized: bool,
    /// The position jumped rather than moved, so the rendered body does not lerp across the gap.
    teleported: bool,
    /// Where the server placed the player; the next movement tick restarts there.
    server_reposition: Option<(Vec3, u8)>,
    /// The pending placement moves the player and leaves the camera pose alone.
    keep_camera: bool,
    snapshot_driven: bool,
    dialog_walk: Option<DialogWalk>,
    event_walk: Option<EventWalk>,
    event_spots: EventSpots,
}

/// Event positions count thousandths of a yalm.
const EVENT_UNITS_PER_YALM: f32 = 1000.0;

/// The ground positions that the running event last named for the local player.
#[derive(Clone, Copy, Default)]
struct EventSpots {
    /// Where the event placed the player. The change of position to this spot is no step.
    placed: Option<Vec2>,
    /// Where the event's last walk request leads.
    goal: Option<Vec2>,
}

impl EventSpots {
    /// The wire ground position of an event position, whose x and z are the ground plane.
    fn ground(x: i32, z: i32) -> Vec2 {
        Vec2::new(x as f32, z as f32) / EVENT_UNITS_PER_YALM
    }

    fn at(spot: Option<Vec2>, position: Vec3) -> bool {
        spot.is_some_and(|spot| spot.distance(position.truncate()) <= DIALOG_WALK_MIN_STEP_YALMS)
    }
}

/// A scripted event walk of the local player, open from its move request until the
/// session's position stops changing. While it is open the steps follow the zone's
/// ground (docs/event-player-walk-collision-observations-implement-c399-w27-20261224.json).
#[derive(Clone, Copy)]
struct EventWalk {
    /// A 0x5A walk, which the zone's walls and doors can hold. A 0x1F walk passes
    /// them (docs/event-player-walk-collision-20261222.json).
    spatial: bool,
    target: Vec3,
    still_secs: f32,
    since_report: f32,
}

/// How long the session position may rest before the walk is over.
const EVENT_WALK_STILL_SECS: f32 = 0.5;
/// A jump beyond one step is a placement, which ends the walk.
const EVENT_WALK_STEP_MAX_YALMS: f32 = 2.5;
const EVENT_WALK_BLOCKED_YALMS: f32 = 0.02;
const EVENT_WALK_HEIGHT_YALMS: f32 = 0.1;
/// How long the walk clip outlasts the last step of a walk that reached its goal. The reference ends
/// the player's clip on that step, though its other event actors keep the clip for a tail
/// (docs/event36-player-clips-cause-implement-084c-w247-20261225.json). This spans the gap to the
/// first step of a walk request that follows at once.
const EVENT_WALK_GOAL_TAIL_SECS: f32 = 0.05;
/// A sample off the walk's pace by more than this share changes the pace only when the next sample
/// is off the same way. The short last step of a walk then keeps its gait, and so does the long
/// sample that joins the steps of a slow frame.
const STEADY_STEP_SHARE: f32 = 0.75;

#[derive(Clone, Copy)]
struct DialogWalk {
    from: Vec3,
    target: Vec3,
    elapsed: f32,
    /// Ground speed of the walk in yalms per second, from the length of its samples. It picks the
    /// gait; one tick's displacement does not.
    pace: f32,
    /// How the last sample compared with the pace.
    last_sample: std::cmp::Ordering,
    /// Seconds since the walk last moved the player.
    since_step: f32,
    /// The goal that a sample last reached.
    reached: Option<Vec2>,
    /// The height correction last reported to the session, which publishes it back as the target.
    reported: Option<Vec3>,
    /// The session's pose when the event began, if it differs from the player's own only in
    /// height. It names no place for the player, so the player stays on the floor until another
    /// pose arrives.
    unplaced: Option<Vec3>,
}

impl DialogWalk {
    fn new(position: Vec3) -> Self {
        Self {
            from: position,
            target: position,
            elapsed: 0.0,
            pace: 0.0,
            last_sample: std::cmp::Ordering::Equal,
            since_step: f32::INFINITY,
            reached: None,
            reported: None,
            unplaced: None,
        }
    }

    /// The walk of an event that begins with the player at `position` and the session at `target`.
    fn begin(position: Vec3, target: Vec3) -> Self {
        let same_ground = (target - position).truncate().length() <= DIALOG_WALK_MIN_STEP_YALMS;
        Self {
            unplaced: same_ground.then_some(target),
            ..Self::new(position)
        }
    }

    /// The pose to move to: `target`, or `current` while the event has named no place.
    fn placed(&mut self, current: Vec3, target: Vec3, spots: EventSpots) -> Vec3 {
        if self.unplaced == Some(target) && !EventSpots::at(spots.placed, target) {
            return current;
        }
        self.unplaced = None;
        target
    }

    fn note_sample(&mut self, length: f32, period: f32) {
        if length > EVENT_WALK_STEP_MAX_YALMS {
            self.pace = 0.0;
            self.since_step = f32::INFINITY;
            return;
        }
        let pace = length / period;
        if pace > kuluu_render::combat_stance::EntityMotion::MOVE_EXIT {
            let sample = if pace < self.pace * STEADY_STEP_SHARE {
                std::cmp::Ordering::Less
            } else if self.pace > 0.0 && pace * STEADY_STEP_SHARE > self.pace {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            };
            if sample == std::cmp::Ordering::Equal || sample == self.last_sample {
                self.pace = pace;
            }
            self.last_sample = sample;
        }
    }

    /// The next position on the way to `target`, and the speed that paces the player's gait.
    ///
    /// Samples arrive unevenly: the session sends one each 102 ms against a lerp of one
    /// [`SESSION_TICK_PERIOD`](kuluu_session::session::SESSION_TICK_PERIOD), and a resolved walk
    /// position comes back as a sample of no length. The gait holds through those gaps, for the
    /// same tail as every other actor an event walks, until a sample reaches the walk's goal.
    ///
    /// The echo of a reported height correction is an earlier frame's place, not a sample: a lerp
    /// back to it would lengthen the next sample and pick the run gait
    /// (docs/event-walk-gait-correction-echo-implement-d433-w198-20261227.json).
    // research/XiEvents/OpCodes/0x001F.md CodeMOVE advances with frame delay.
    fn advance(&mut self, current: Vec3, target: Vec3, spots: EventSpots, dt: f32) -> (Vec3, f32) {
        let target = if self.reported == Some(target) {
            self.target.z = target.z;
            self.target
        } else {
            target
        };
        // The reference starts no gait when an event places the player, however short the move:
        // at 402 s of zone 261 event 36 it is 1.3 yalms
        // (docs/event36-player-clips-cause-implement-084c-w247-20261225.json).
        if EventSpots::at(spots.placed, target)
            || current.distance(target) > PREDICTION_RESYNC_YALMS
        {
            *self = Self::new(target);
            return (target, 0.0);
        }
        let period = kuluu_session::session::SESSION_TICK_PERIOD.as_secs_f32();
        if self.target != target {
            self.from = current;
            self.target = target;
            self.elapsed = 0.0;
            self.note_sample((target - current).truncate().length(), period);
            if EventSpots::at(spots.goal, target) {
                self.reached = spots.goal;
            }
        }
        self.elapsed = (self.elapsed + dt).min(period);
        let position = self.from.lerp(self.target, self.elapsed / period);
        let horizontal = (position - current).truncate().length();
        if self.pace > 0.0 && horizontal > DIALOG_WALK_MIN_STEP_YALMS {
            self.since_step = 0.0;
        } else {
            self.since_step += dt;
        }
        let tail = if spots.goal.is_some() && self.reached == spots.goal {
            EVENT_WALK_GOAL_TAIL_SECS
        } else {
            kuluu_render::combat_stance::EVENT_WALK_TAIL_SECS
        };
        if self.since_step >= tail {
            self.pace = 0.0;
            self.last_sample = std::cmp::Ordering::Equal;
            return (position, 0.0);
        }
        (position, self.pace)
    }
}

/// The place of a 0x1F walk step: the walk's own ground position at the floor height found
/// from the goal height. With no floor in reach, the goal height stays.
fn event_walk_ground(
    collision: &kuluu_render::dat_mzb::MzbCollisionGeometry,
    walk: Vec3,
    goal_wire_z: f32,
) -> Vec3 {
    let floor = collision.ground_step(
        bevy::math::Vec2::new(walk.x, -walk.y),
        -goal_wire_z,
        kuluu_render::dat_mzb::MAX_GROUND_STEP_UP,
    );
    Vec3::new(walk.x, walk.y, floor.map_or(goal_wire_z, |y| -y))
}

/// Lift the dialog-driven (CS) feet to the MZB floor when it sits above them
/// (wire z grows down); a floor at or below the feet is left alone, since the
/// script's height is authoritative there and a downward snap reads as a fall.
fn ground_dialog_feet_wire_z(
    collision: &kuluu_render::dat_mzb::MzbCollisionGeometry,
    position: Vec3,
) -> f32 {
    collision
        .ground_or_recover_wire_z(position.x, position.y, position.z)
        .filter(|floor_z| *floor_z < position.z - DIALOG_FLOOR_SNAP_EPSILON)
        .unwrap_or(position.z)
}

pub fn handle_input_system(
    input_src: KeyActionSources,
    mut window_close: MessageReader<WindowCloseRequested>,
    mut state: ResMut<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    mut autorun: ResMut<AutoRun>,
    mut camera: CameraInputParams,
    mut output: WorldOutputParams,
    rest_stance: Res<kuluu_render::combat_stance::RestStance>,
    mut walk_mode: ResMut<kuluu_render::combat_stance::WalkMode>,
    mut hud_capture: HudCaptureParams,
    mut world_claim: ResMut<WorldInputClaim>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
) {
    // Taken first so a claim never outlives its frame.
    let world_claimed = world_claim.take();
    let camera_mode = &mut camera.mode;
    let chase = &mut camera.chase;
    let cursor_lock = &mut camera.cursor_lock;
    let lock_on = &mut camera.lock_on;
    let camera_transition = &mut camera.transition;

    let keys = &input_src.keys;
    let bindings = &input_src.bindings;
    // Keyboard and pad are merged per action: the pad dispatches `Action`s
    // directly (gamepad_input::PadPressed) rather than pulsing synthetic keys.
    let just = |a: Action| bindings.just_pressed(a, keys) || input_src.pad.just_pressed(a);

    let cmd_held = keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight);
    let close_shortcut =
        cmd_held && (keys.just_pressed(KeyCode::KeyQ) || keys.just_pressed(KeyCode::KeyW));
    let os_close = window_close.read().next().is_some();
    if close_shortcut || os_close {
        let _ = cmd_tx.0.try_send(AgentCommand::Disconnect);
        output.exit.write_default();
        return;
    }

    let first_person_chord = mode.at_base() && just(Action::ChordFirstPerson);
    let typing = matches!(*mode, InputMode::Chat(_));
    let toggle_view = !typing && (just(Action::ToggleFirstPerson) || first_person_chord);
    // The Layout also reads bare V, which the Full keyboard leaves unbound.
    let bare_view_key = !typing
        && !cmd_held
        && keys.just_pressed(kuluu_render::mog_layout_view::LAYOUT_VIEW_KEY)
        && !keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::AltLeft,
            KeyCode::AltRight,
        ]);
    let layout_takes_view_key = (toggle_view || bare_view_key)
        && camera.layout_view.as_deref_mut().is_some_and(|view| {
            let level = state
                .snapshot
                .dialog
                .as_ref()
                .and_then(|dialog| dialog.mog_house_menu_level());
            let selected = camera
                .layout_cursor
                .as_deref()
                .is_some_and(|cursor| cursor.has_selection());
            kuluu_render::mog_layout_view::take_view_key(level, selected, view)
        });
    if toggle_view && !layout_takes_view_key {
        chase.yaw = kuluu_render::yaw_for_heading(state.snapshot.self_pos.heading);
        camera_transition.begin(**camera_mode, chase.distance);
        cursor_lock.locked = false;
    }

    if !matches!(*mode, InputMode::Chat(_)) {
        if just(Action::ToggleHud) {
            hud_capture.hud_hidden.manual = !hud_capture.hud_hidden.manual;
        }
        if just(Action::Screenshot) {
            if let Some(requests) = hud_capture.screenshot.as_mut() {
                requests.write(super::player_screenshot::PlayerScreenshotRequest);
            }
        }
    }

    if just(Action::TogglePassiveCursor) {
        match *mode {
            InputMode::World => {
                *mode = InputMode::PassiveCursor(PassiveCursorState::fresh_chat());
                return;
            }
            InputMode::PassiveCursor(_) => {
                *mode = InputMode::World;
                return;
            }
            InputMode::Menu(ref mut stack) if stack.admits_log_focus() => {
                stack.log_focus = match stack.log_focus {
                    Some(_) => None,
                    None => Some(Box::new(PassiveCursorState::fresh_chat())),
                };
                return;
            }
            _ => {}
        }
    }

    // The engaged Commands list stays up for a whole fight, so the world controls work under it.
    // Its own keys open the chat line and the main menu, in `text_input_system`.
    let at_base = mode.at_base();
    let in_world = matches!(*mode, InputMode::World);
    let lock_reaches_world = !at_base
        && matches!(
            &*mode,
            InputMode::Menu(stack) if stack.leaves_lock_key_to_world()
        );
    if !at_base && !lock_reaches_world {
        return;
    }

    // A modal world consumer (fishing) took this frame's keys, or a running event
    // holds the player: both take priority over chat/menu/targeting.
    if world_claimed || cutscene.holds_player() {
        return;
    }

    let lock_or_rest = just(Action::ToggleLockOn) || bindings.just_pressed(Action::Heal, keys);
    if lock_reaches_world {
        if lock_or_rest {
            press_lock_or_rest(
                lock_on,
                target.id,
                rest_stance.kind,
                &mut state,
                &mut output,
                &cmd_tx,
            );
        }
        return;
    }

    if in_world && bindings.just_pressed(Action::OpenChatCommand, keys) {
        *mode = InputMode::Chat(ChatBuffer::from_world());
        return;
    }
    if in_world && just(Action::OpenMenu) {
        // A cast rod swallows the menu key from the wait through the fight
        // (docs/interaction-pairs-paired-observations-survey-131d-w372-20261208.json).
        if !super::text_input::self_is_fishing(&state.snapshot) {
            let mut root = MenuStack::root();
            // Only the key itself reaches the menu again in this frame. After a pad or mouse
            // press nothing is left to absorb, and the next press must turn the page.
            if !bindings.just_pressed(Action::OpenMenu, keys) {
                root.take_absorb_open_minus();
            }
            *mode = InputMode::Menu(root);
        }
        return;
    }
    if let Some(opened) = chord_mode(
        bindings,
        &|a| just(a),
        last_tell_sender(&state.snapshot.chat),
    ) {
        *mode = opened;
        return;
    }

    autorun.phantom_forward = autorun_after_toggle(
        autorun.phantom_forward,
        just(Action::ToggleAutorun),
        movement_input_held(&input_src),
    );
    if bindings.just_pressed(Action::ToggleWalk, keys) {
        walk_mode.walking = !walk_mode.walking;
    }
    // Retail's "Select active window" action toggles lock-on / focuses the
    // active window; it never engages. The old engage/disengage toggle that
    // lived on this action pre-rename has been removed — engaging goes through
    // the Attack action menu entry.
    // That retail's action never engages is unverified.

    if bindings.just_pressed(Action::Sit, keys) {
        // Refused from a heal rest and under a costume like a typed /sit.
        if rest_stance.kind == kuluu_render::combat_stance::RestKind::Heal {
            refuse_rest_key(&mut output, error_message::WHILE_HEALING);
        } else if state.snapshot.self_wears_costume() {
            refuse_rest_key(&mut output, error_message::WHILE_IN_COSTUME);
        } else {
            let _ = cmd_tx.0.try_send(AgentCommand::Sit {
                mode: kuluu_session::state::HealMode::Toggle,
            });
        }
    }
    if lock_or_rest {
        press_lock_or_rest(
            lock_on,
            target.id,
            rest_stance.kind,
            &mut state,
            &mut output,
            &cmd_tx,
        );
    }
    if just(Action::ChordHeal) {
        let costume = state.snapshot.self_wears_costume();
        toggle_heal(rest_stance.kind, costume, &mut output, &cmd_tx);
    }

    if just(Action::ChordAttack) {
        if let Some(attack) = output.attack.as_mut() {
            attack.write(super::engage::AttackKeyPressed);
        }
    }
    if just(Action::ChordCheck) {
        if let Some(check) = output.check.as_mut() {
            check.write(super::engage::CheckKeyPressed);
        }
    }
    for (action, line) in [
        (Action::ChordRangedAttack, "/range <t>"),
        (Action::ChordCallForHelp, "/help"),
    ] {
        if just(action) {
            if let Some(commands) = output.command_line.as_mut() {
                commands.write(super::engage::CommandKeyPressed(line));
            }
        }
    }
    if input_src.pad.logout_just_pressed() {
        *mode = InputMode::Menu(log_out_prompt());
        return;
    }

    if let Some(id) = lock_on.target_id {
        let still_visible = state.snapshot.entities.iter().any(|e| e.id == id);
        // A lock with no main target under it would pin targeting against a
        // target that isn't there, so a /target that drops the selection
        // releases the lock with it.
        if !still_visible || target.id.is_none() {
            lock_on.target_id = None;
        }
    }
}

/// The "Log out?" question the pad's Logout function asks, on its No row.
fn log_out_prompt() -> MenuStack {
    let mut stack = MenuStack::direct(MenuKind::SessionExitConfirm {
        exit: kuluu_render::input_mode::SessionExit::LogOut,
    });
    if let Some(level) = stack.current_mut() {
        level.cursor = kuluu_render::hud::session_exit_prompt::DEFAULT_CURSOR;
    }
    stack
}

/// Compact H is the lock-or-heal key: it locks on while a target is set and
/// heals with no target (docs/config-client-local-paired-observations-20261128.json,
/// compact2-h). The Full layout binds H to ToggleLockOn, which resolves the
/// same way. Ctrl or Alt with H is always the heal toggle.
fn press_lock_or_rest(
    lock_on: &mut LockOn,
    target: Option<u32>,
    rest: kuluu_render::combat_stance::RestKind,
    state: &mut SceneState,
    output: &mut WorldOutputParams,
    cmd_tx: &CommandTx,
) {
    let text = match lock_on.toggle(target) {
        LockOnToggle::Locked(id) => {
            let name = state
                .snapshot
                .entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| e.name.clone())
                .unwrap_or_else(|| format!("#{id:08X}"));
            format!("lock-on: {name}")
        }
        LockOnToggle::Cleared => "lock-on cleared".into(),
        LockOnToggle::NoTarget => {
            toggle_heal(rest, state.snapshot.self_wears_costume(), output, cmd_tx);
            return;
        }
    };
    state.push_local_toast(kuluu_render::snapshot::debug_chat_line(text));
}

/// Asks the server for the other rest state. The pose changes when the server status does. A
/// sit or a costume refuses the request, as a typed /heal does.
fn toggle_heal(
    rest: kuluu_render::combat_stance::RestKind,
    costume: bool,
    output: &mut WorldOutputParams,
    cmd_tx: &CommandTx,
) {
    if rest == kuluu_render::combat_stance::RestKind::Sit {
        refuse_rest_key(output, error_message::WHILE_SITTING);
        return;
    }
    if costume {
        refuse_rest_key(output, error_message::WHILE_IN_COSTUME);
        return;
    }
    let _ = cmd_tx.0.try_send(AgentCommand::Heal {
        mode: kuluu_session::state::HealMode::Toggle,
    });
}

fn refuse_rest_key(output: &mut WorldOutputParams, message: u16) {
    if let Some(feedback) = output.feedback.as_mut() {
        feedback.write(super::command_feedback::CommandFeedbackEmitted(
            CommandFeedback::game_message(MessageResource::Errors, message),
        ));
    }
}

pub fn publish_cursor_target_system(
    target: Res<Target>,
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut last_sent: Local<Option<(u16, u16)>>,
) {
    if cmd_tx.is_changed() {
        *last_sent = None;
    }
    let Some(zone_id) = state.snapshot.zone_id else {
        *last_sent = None;
        return;
    };
    let target_index = target
        .id
        .and_then(|id| {
            state
                .snapshot
                .entities
                .iter()
                .find(|entity| entity.id == id && entity.is_targetable())
        })
        .map_or(0, |entity| entity.act_index);
    if *last_sent != Some((zone_id, target_index))
        && cmd_tx
            .0
            .try_send(AgentCommand::SetCursorTarget {
                zone_id,
                target_index,
            })
            .is_ok()
    {
        *last_sent = Some((zone_id, target_index));
    }
}

/// How long a confirmed switch waits for the server's 0x058. The answer has taken 5.3 s on a
/// loaded host (docs/switch-target-camera-door-box-kuluu-check-implement-d433-w203-20261227.json).
const SWITCH_ANSWER_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The Switch Target or attack pick the player confirmed. Its ChangeTarget is already sent, so
/// the target change that answers it is not sent again and does not close the engaged list.
#[derive(Resource, Default)]
pub struct SubmittedSwitch(Option<SubmittedPick>);

#[derive(Clone, Copy)]
struct SubmittedPick {
    zone_generation: u64,
    from: Option<u32>,
    to: u32,
    since: bevy::platform::time::Instant,
    landed: bool,
}

impl SubmittedSwitch {
    /// The enemy the switch goes to, until the player selects another one or the wait lapses.
    pub(super) fn target(&self) -> Option<u32> {
        self.0.map(|pick| pick.to)
    }

    fn track(&mut self, mode: &InputMode, state: &SceneState, target: Option<u32>) {
        if let InputMode::SubTarget(pick) = mode {
            if let Some((to, since)) = pick
                .pending_switch
                .zip(pick.pending_since)
                .filter(|_| pick.action.switches_battle_target())
            {
                self.0 = Some(SubmittedPick {
                    zone_generation: state.snapshot.zone_generation,
                    from: target,
                    to,
                    since,
                    landed: false,
                });
            }
        }
        self.0 = self.0.and_then(|pick| {
            let landed = target == Some(pick.to);
            let live = (landed || (!pick.landed && target == pick.from))
                && pick.zone_generation == state.snapshot.zone_generation
                && pick.since.elapsed() < SWITCH_ANSWER_LIMIT
                && state.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK;
            live.then_some(SubmittedPick { landed, ..pick })
        });
    }
}

/// Whether the enemy of the current fight is still a living entity.
fn fought_is_alive(state: &SceneState) -> bool {
    match state.snapshot.current_goal {
        Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => state
            .snapshot
            .entities
            .iter()
            .any(|e| e.id == target_id && e.is_targetable()),
        _ => true,
    }
}

pub fn dispatch_target_change_system(
    target: Res<Target>,
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mode: Res<InputMode>,
    mut last_sent: Local<Option<u32>>,
    mut submitted: ResMut<SubmittedSwitch>,
) {
    submitted.track(&mode, &state, target.id);
    // Other server retargets still use the ordinary dispatch.
    if target.id.is_some() && submitted.target() == target.id {
        *last_sent = target.id;
        return;
    }
    if !target.is_changed() {
        return;
    }
    // The map server accepts ChangeTarget only from an engaged player and
    // rejects the rest ("Character is not engaged"); outside combat the
    // target stays local.
    let engaged = state.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK;
    if !engaged {
        *last_sent = None;
        return;
    }

    if !matches!(
        *mode,
        InputMode::World | InputMode::Menu(_) | InputMode::Trade | InputMode::PassiveCursor(_)
    ) {
        return;
    }

    let (target_id, target_index) = match target.id {
        Some(id) => match state.snapshot.entities.iter().find(|e| e.id == id) {
            Some(ent) => (id, ent.act_index),

            None => return,
        },
        // A dead target is the server's to replace. A zero sent now would clear
        // the next enemy it has just chosen; the reference sends nothing here.
        None if !fought_is_alive(&state) => return,
        None => (0, 0),
    };

    if *last_sent == Some(target_id) {
        return;
    }
    *last_sent = Some(target_id);
    let _ = cmd_tx.0.try_send(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::ChangeTarget,
    });
}

/// The engage lock follows the server's own status.
///
/// The server's animation byte turning to ATTACK is its acceptance of the
/// engage, so a "wait longer" refusal never locks. A re-engage on another
/// target moves the lock at once, which commits Switch Target. The lock
/// toggle releases the camera during the fight, and a repeat for the same
/// target does not lock again. The status leaving ATTACK ends the lock by
/// every route: `/attackoff`, the Disengage row and the server.
pub fn engage_locks_target_system(
    state: Res<SceneState>,
    mut lock_on: ResMut<LockOn>,
    mut last_engaged: Local<Option<u32>>,
    mut was_engaged: Local<bool>,
) {
    let server_engaged = state.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK;
    if std::mem::replace(&mut *was_engaged, server_engaged) && !server_engaged {
        lock_on.target_id = None;
    }
    let engaged_target = if server_engaged {
        match &state.snapshot.current_goal {
            Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => Some(*target_id),
            _ => None,
        }
    } else {
        None
    };
    if engaged_target != *last_engaged {
        *last_engaged = engaged_target;
        if let Some(target_id) = engaged_target {
            lock_on.target_id = Some(target_id);
        }
    }
}

/// Sends the body facing system's published byte to the session on each change.
pub fn publish_self_facing_system(
    facing: Res<kuluu_render::combat_stance::SelfPublishedFacing>,
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut sent: Local<Option<(u16, Option<u8>)>>,
) {
    let Some(zone_id) = state.snapshot.zone_id else {
        return;
    };
    let heading = facing.0;
    if *sent != Some((zone_id, heading))
        && cmd_tx
            .0
            .try_send(AgentCommand::PublishFacing { zone_id, heading })
            .is_ok()
    {
        *sent = Some((zone_id, heading));
    }
}

/// The human owns the player's facing: the camera lock never squares the
/// body up (the first move after it engages does, in the movement system), so
/// the reactor's per-tick auto-aim stays off for the whole session. Headless
/// agents never run this system and keep the reactor's default facing, so
/// their auto-attack still lands.
pub fn sync_target_lock_system(cmd_tx: Res<CommandTx>, mut sent: Local<bool>) {
    if *sent {
        return;
    }
    if cmd_tx
        .0
        .try_send(AgentCommand::SetTargetLock { locked: false })
        .is_ok()
    {
        *sent = true;
    }
}

pub fn reset_local_movement(
    mut prediction: ResMut<LocalPlayerPrediction>,
    mut locals: ResMut<DispatchLocals>,
    mut move_intent: ResMut<kuluu_render::combat_stance::SelfMoveIntent>,
) {
    *prediction = LocalPlayerPrediction::default();
    *locals = DispatchLocals::default();
    *move_intent = kuluu_render::combat_stance::SelfMoveIntent::default();
}

fn snapshot_drives_movement(goal: Option<&kuluu_snapshot::ReactorGoal>) -> bool {
    matches!(
        goal,
        Some(
            kuluu_snapshot::ReactorGoal::Following { .. }
                | kuluu_snapshot::ReactorGoal::Pathing { .. }
                | kuluu_snapshot::ReactorGoal::Banking { .. }
        )
    )
}

/// Fold the live input — keys, pad, and the remote drive channels — into this
/// tick's movement command and camera update, and hand the horizontal intent
/// to the walker for its vertical authority.
///
/// The stair-capture drive channel (FFXI_STAIR_DRIVE) folds into the real
/// input pipeline exactly like held WASD/Q/E keys — steer-latch, heading carve
/// and re-ground all see them as normal movement; its camera axes pan at the
/// key yaw rate plus a one-shot exact warp (snap instead of timed presses
/// fighting latency), applied in the yaw section before the idle early-return
/// so aiming works while stopped.
///
/// Q/E do nothing locked on. Standing they turn the player in place and leave
/// the camera owing the same turn (ChaseCamera::turn_owed), so it follows
/// round from wherever it sits; a player who cannot move (dead, resting or
/// standing up, the weapon draw or sheathe, a knockback) turns the camera
/// alone. Travelling they steer the player and the camera owes the same turn,
/// paired as it is standing: the run holds its world direction and Q/E turn
/// it, so neither the camera frame nor a camera pan re-aims it while they are
/// held. A/D carve and camera panning recompute the run direction against the
/// live camera every frame; anything else holds the latch.
///
/// The one speed variable (yalms/s) paces the horizontal step and every
/// vertical move inside the step band (walk mode merges slower than run).
///
/// The locked target's bearing is kept unquantized in heading-angle space
/// (the `heading_to_forward` convention: forward is (cos a, -sin a)) so the
/// damped look-at integrates smoothly instead of re-aiming on every
/// heading-unit the bearing crosses: while stopped the camera keeps turning
/// toward the target and a heading-only Move goes out only on the ticks the
/// quantized facing actually changes; while moving the body turns toward the
/// target and moves along its own (smoothly turning) facing — forward closes
/// the gap, strafe orbits it.
///
/// Idle ticks send no horizontal move, but the walker still runs its vertical
/// step (settle onto the floor under the feet); a Move goes out only when z
/// actually changed — the session emits POS on its own 100 ms cadence anyway.
///
/// Holding both axes adds two body-aligned components, so each takes
/// 1/sqrt(2) of the direction's speed to leave the resultant at that speed.
///
/// In first person the view is the facing: A/D rotation
/// moves the camera rigidly and forward motion follows the view (mouse-look
/// included).
///
/// The walker owns this tick's horizontal clamp and vertical authority: wall
/// sweep + slide, then the mode-driven vertical step (MZB collision is in
/// Bevy space, bevy.x = ffxi.x, bevy.z = -ffxi.y, bevy.y = -ffxi.z). No floor
/// within one step of reach means airborne; a PERSISTENT wedge (a column with
/// floors but none within MAX_GROUND_STEP_UP) is broken by
/// `recover_self_ground_system`, which runs right after this one — the server
/// does not correct a bad z, it persists and echoes back whatever c2s 0x015
/// sends.
/// vendor/server/src/map/packets/c2s/0x015_pos.cpp
///
/// The `field_dbg` param records this tick's walker::step outcome for the
/// ramp-field gizmo and the stair debug snapshot; at bevy's 16-param ceiling
/// a new param here must bundle into an existing SystemParam struct.
pub fn dispatch_movement_system(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    time: Res<Time<Fixed>>,
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    lock_on: Res<LockOn>,
    mut autorun: ResMut<AutoRun>,
    mut chase: ResMut<ChaseCamera>,
    mut turn_accum: ResMut<HeadingTurnAccum>,
    mut locals: ResMut<DispatchLocals>,
    mut prediction: ResMut<LocalPlayerPrediction>,
    mut env: MoveEnvParams,
    mut stance: StanceParams,
    mut field_dbg: ResMut<super::walker::debug::FieldDebug>,
) {
    if let Some(input) = env.first_person_aim.as_deref_mut() {
        input.keyboard_pad = Vec2::ZERO;
    }
    chase.tilt_axis = 0.0;
    locals.walker.reference.active = false;
    locals.walker.reference.advanced = false;
    let frame_clock =
        env.frame_clock
            .as_ref()
            .map(|clock| super::walker::reference_motion::FrameClock {
                key: clock.elapsed().as_nanos(),
                delta: clock.delta_secs_f64(),
                step: time.delta_secs_f64(),
            });
    locals.walker.reference.note_frame(frame_clock);
    let rest_stance = &mut stance.rest_stance;
    let walk_mode = &stance.walk_mode;
    let move_intent = &mut stance.move_intent;
    // Default to stopped so every early return below reports no movement.
    **move_intent = kuluu_render::combat_stance::SelfMoveIntent::default();
    rest_stance.move_waiting = false;
    // The authored heading is taken on every tick this system runs, acting or not, because that
    // consumption is what bounds its life to one walker tick: a turn published just as a menu takes the
    // keys, or just before a zone change, cannot resurface behind them.
    let authored_facing = env
        .authored_heading
        .take()
        .map(kuluu_render::combat_stance::heading_byte_for_rad);

    let identity = DispatchLocals::identity_of(&state.snapshot);
    if locals.identity != Some(identity) {
        *locals = DispatchLocals {
            identity: Some(identity),
            ..default()
        };
        *prediction = LocalPlayerPrediction::default();
    }
    let mut previous_fp_facing = locals
        .fp_facing
        .take()
        .filter(|(_, last_tick)| time.elapsed().saturating_sub(*last_tick) <= time.delta())
        .map(|(heading, _)| heading);
    if !env.floor_gate.ready() {
        *prediction = LocalPlayerPrediction::default();
        locals.walker = super::walker::Walker::default();
        return;
    }

    // The reference also stops a player who has crossed a zone line, held keys
    // and all, until the server answers the request.
    let dialog_driven = matches!(*mode, InputMode::Dialog(_))
        || env.cutscene.holds_player()
        || env
            .zone_line_hold
            .as_deref()
            .is_some_and(|hold| hold.holds_player())
        || env
            .mog_house_exit_hold
            .as_deref()
            .is_some_and(|hold| hold.holds_player());
    let snapshot_driven =
        snapshot_drives_movement(state.snapshot.current_goal.as_ref()) || dialog_driven;
    // While an event holds the player, its drawn pose stands in for the player's own
    // position. The two can be any distance apart.
    let self_pos = if dialog_driven {
        state.snapshot.drawn_self_pos()
    } else {
        state.snapshot.self_pos
    };
    if snapshot_driven || prediction.snapshot_driven {
        // No ground seed resolves on this path, so the zone-in camera must not wait for one.
        chase.awaiting_floor = false;
        let target = Vec3::new(self_pos.pos.x, self_pos.pos.y, self_pos.pos.z);
        if dialog_driven && prediction.initialized {
            let current = prediction.pos;
            let spots = prediction.event_spots;
            let walk = prediction
                .dialog_walk
                .get_or_insert_with(|| DialogWalk::begin(current, target));
            let target = walk.placed(current, target, spots);
            let (position, speed) = walk.advance(current, target, spots, time.delta_secs());
            // An event scene map is a stage, and the server pose stays in the zone below it.
            let walking = prediction.event_walk.as_mut().is_some_and(|walk| {
                if walk.target.distance(target) > DIALOG_WALK_MIN_STEP_YALMS {
                    walk.target = target;
                    walk.still_secs = 0.0;
                } else {
                    walk.still_secs += time.delta_secs();
                }
                walk.since_report += time.delta_secs();
                walk.still_secs <= EVENT_WALK_STILL_SECS
                    && (target - current).truncate().length() <= EVENT_WALK_STEP_MAX_YALMS
            });
            if !walking {
                prediction.event_walk = None;
                locals.event_walker = super::walker::Walker::default();
            }
            let zone_ready = state.snapshot.event_scene_zone.is_none()
                && kuluu_render::snapshot::effective_zone_file_id(&state.snapshot)
                    .is_some_and(|file| env.collision.source_file_id() == Some(file))
                && !(env
                    .mzb_in_flight
                    .pending_in_slot(kuluu_render::dat_mzb::ZONE_SLOT_SUB_AREA)
                    && env
                        .collision
                        .ground_step(
                            bevy::math::Vec2::new(position.x, -position.y),
                            -position.z,
                            kuluu_render::dat_mzb::MAX_GROUND_STEP_UP,
                        )
                        .is_none());
            // A floorless hold has no floor in reach, so a far plateau must not pull it down.
            prediction.pos = if walking && zone_ready && !locals.floorless_hold {
                let spatial = prediction.event_walk.is_some_and(|walk| walk.spatial);
                let (resolved, blocked) = if spatial {
                    // A 0x5A walk meets ground and walls, not the actor contact of the stick.
                    let walls = super::walker::obstacles::ObstacleSet {
                        doors: env.obstacles.doors.clone(),
                        ..default()
                    };
                    let pace = speed.max(move_speed_yps(state.snapshot.self_pos.speed, false));
                    let res = super::walker::step::step(
                        &env.collision,
                        &walls,
                        &mut locals.event_walker,
                        current.x,
                        current.y,
                        current.z,
                        position.x - current.x,
                        position.y - current.y,
                        pace,
                        time.delta_secs(),
                        env.hud_panels.noclip,
                        true,
                    );
                    let resolved = Vec3::new(current.x + res.dx, current.y + res.dy, res.feet_z);
                    let blocked =
                        (resolved - position).truncate().length() > EVENT_WALK_BLOCKED_YALMS;
                    (resolved, blocked)
                } else {
                    (event_walk_ground(&env.collision, position, target.z), false)
                };
                let off_height = (resolved.z - position.z).abs() > EVENT_WALK_HEIGHT_YALMS;
                let mut height_report = None;
                if let Some(walk) = prediction.event_walk.as_mut() {
                    if (blocked || off_height)
                        && walk.since_report
                            >= kuluu_session::session::SESSION_TICK_PERIOD.as_secs_f32()
                    {
                        walk.since_report = 0.0;
                        height_report = (!blocked).then_some(resolved);
                        let _ = cmd_tx.0.try_send(AgentCommand::EventWalkResolved {
                            x: resolved.x,
                            y: resolved.y,
                            z: resolved.z,
                            blocked,
                        });
                    }
                }
                if let Some((walk, report)) = prediction.dialog_walk.as_mut().zip(height_report) {
                    walk.reported = Some(report);
                }
                resolved
            } else if zone_ready && !locals.floorless_hold {
                let grounded_z = ground_dialog_feet_wire_z(&env.collision, position);
                Vec3::new(position.x, position.y, grounded_z)
            } else {
                position
            };
            **move_intent = kuluu_render::combat_stance::SelfMoveIntent {
                moving: speed > f32::EPSILON,
                forward: 1.0,
                scripted_speed: Some(speed),
                ..default()
            };
        } else {
            prediction.pos = target;
            prediction.dialog_walk = None;
            prediction.event_walk = None;
            prediction.event_spots = EventSpots::default();
        }
        prediction.initialized = true;
        locals.walker = super::walker::Walker::default();
        // A placement hold lasts through the event. When control returns, the placement is
        // grounded again, so a floorless seat or a column with no surface keeps its server
        // height instead of integrating gravity from the seed.
        locals.ground_seed = !snapshot_driven;
        locals.floorless_hold &= snapshot_driven;
        locals.grounding_failure = None;
    }
    prediction.snapshot_driven = snapshot_driven;

    if mode_cancels_autorun(&mode) {
        autorun.phantom_forward = false;
        autorun.strafe_held_since = None;
    }
    if mode_blocks_walking(&mode) {
        return;
    }

    // Retail's StepControl returns before reading any input while the player
    // is locked (CliEventUcFlag or the event status a dialog frame carries),
    // so a dialog frame or a running event mutes the keys the way chat does.
    // Unverified lead: research/XIClient ControllableActor::StepControl, ActorTelemetry::CanIMove
    let no_keys = ButtonInput::<KeyCode>::default();
    // The reference ignores held movement keys from a dismount until the chocobo has left.
    // Cast and ranged routines also carry movement locks and do not hold a player, so this
    // reads the departure, not the routine's lock stages.
    let primer_open = env
        .primer_page
        .as_deref()
        .is_some_and(|page| page.is_open());
    let dismounting = state.snapshot.self_char_id.is_some_and(|id| {
        env.departures
            .as_deref()
            .is_some_and(|departures| departures.departing(id))
    });
    if dismounting {
        autorun.phantom_forward = false;
    }
    let text_focus = env.menu_text_focus.as_deref().is_some_and(|focus| focus.0);
    let keys: &ButtonInput<KeyCode> = if mode_swallows_keys(&mode)
        || text_focus
        || dialog_driven
        || dismounting
        || map_page_takes_walk_keys(&mode)
        || primer_open
    {
        &no_keys
    } else {
        &keys
    };

    let in_picker = matches!(
        *mode,
        InputMode::Menu(_) | InputMode::Trade | InputMode::PassiveCursor(_) | InputMode::Auction
    );

    // Pad sticks stay live where keyboard is muted or repurposed: retail keeps
    // the pad moving the character while the chat line has focus and while a
    // menu is open (menus are the d-pad's domain, not the sticks'). A locked
    // player (dialog frame or running event) reads no analog input at all
    // (research/XIClient ControllableActor::StepControl).
    // A left drag's walk presses join the stick here, so they stand the player up, cancel autorun
    // and steer the camera-relative run as a full stick deflection would.
    // The retail pad behaviour is unverified.
    let pad_move = if dialog_driven || dismounting || primer_open {
        Vec2::ZERO
    } else if env.pad.movement != Vec2::ZERO {
        env.pad.movement
    } else {
        env.pointer_walk
            .as_deref()
            .map_or(Vec2::ZERO, |walk| walk.0)
    };
    let pointer_walks = pad_move != Vec2::ZERO && env.pad.movement == Vec2::ZERO;
    let pad_cam = if dialog_driven || primer_open {
        Vec2::ZERO
    } else {
        env.pad.camera
    };
    let pad_move_started = pad_move != Vec2::ZERO && !locals.pad_edges.move_active;
    locals.pad_edges.move_active = pad_move != Vec2::ZERO;

    let (pitch_lo, pitch_hi) = match *camera_mode {
        CameraMode::Chase => (ChaseCamera::PITCH_MIN, ChaseCamera::PITCH_MAX),
        CameraMode::FirstPerson => (ChaseCamera::FP_PITCH_MIN, ChaseCamera::FP_PITCH_MAX),
    };
    // Retail turns the camera from its camera keys only while the actor runs free, which every lock
    // handler clears: the key yaw (`FFXiMain.dll retail-2026-09` RVA 0x25E100 / 0x25E170) is taken only
    // when the actor's free-run byte holds (RVA 0x1EFC8), and no key reaches the tilt. The analog axes,
    // pad stick and mouse, keep turning a locked camera.
    let camera_keys = !in_picker
        && lock_on.held_target().is_none()
        && !crate::view_native::target_selection::ground_target::holds_camera_keys(&mode, keys);
    // During the fight a reel-bound key drives only the reel: it turns neither the camera nor
    // the character. The reference Full layout reels on Numpad4/6 with a still eye
    // (docs/fishing-paired-observations-implement-2660-w50-20261219.json). Other keys keep working.
    let reel_only: &[Action] = if state
        .snapshot
        .self_fishing
        .is_some_and(|fishing| fishing.phase == 1)
    {
        &[Action::FishingReelLeft, Action::FishingReelRight]
    } else {
        &[]
    };
    let axes = env.camera_axes.as_deref().copied().unwrap_or_default();
    // The party-row cursor takes the up and down keys.
    let pitch_keys =
        camera_keys && !crate::view_native::target_selection::party_cursor::is_up(&mode);
    let pitch_up =
        pitch_keys && bindings.pressed_with_ctrl_alt_except(Action::CameraPitchUp, keys, reel_only);
    let pitch_down = pitch_keys
        && bindings.pressed_with_ctrl_alt_except(Action::CameraPitchDown, keys, reel_only);
    let aim_rig = matches!(*camera_mode, CameraMode::Chase).then_some(chase.orbit_radius());
    // The right stick shares the camera keys' axis choices: stick right acts as the right key and
    // stick up as the up key, so each Mouse/Cam. axis reverses both together.
    let first_person_aim =
        matches!(*camera_mode, CameraMode::FirstPerson) && env.first_person_aim.is_some();
    let signs = if first_person_aim {
        Vec2::new(axes.first_person_x.sign(), axes.first_person_y.sign())
    } else {
        Vec2::new(axes.third_person_x.sign(), axes.third_person_y.sign())
    };
    let pad_cam_signed = pad_cam * signs;
    if first_person_aim {
        let left = camera_keys && bindings.pressed_except(Action::CameraYawLeft, keys, reel_only);
        let right = camera_keys && bindings.pressed_except(Action::CameraYawRight, keys, reel_only);
        env.first_person_aim.as_deref_mut().unwrap().keyboard_pad = Vec2::new(
            key_or_stick(
                (i32::from(left) - i32::from(right)) as f32 * signs.x,
                -pad_cam_signed.x,
            ),
            key_or_stick(
                (i32::from(pitch_up) - i32::from(pitch_down)) as f32 * signs.y,
                pad_cam_signed.y,
            ),
        );
    } else {
        if pitch_up && pitch_down {
            // Both pitch keys held: ease toward vertical — kuluu's product mirror of zoom's
            // both-keys neutral snap (retail's snap being focal, not tilt, is unverified).
            chase.pitch = (chase.pitch
                + (PITCH_BOTH_KEYS_TARGET - chase.pitch) * PITCH_BOTH_KEYS_DECAY)
                .clamp(pitch_lo, pitch_hi);
        } else {
            let height_axis = key_or_stick(
                (i32::from(pitch_up) - i32::from(pitch_down)) as f32 * signs.y,
                pad_cam_signed.y,
            );
            let height_d = camera_height_pitch_rate_rad_per_sec(height_axis, chase.pitch, aim_rig);
            if height_d != 0.0 {
                let pitch = (chase.pitch + height_d * time.delta_secs()).clamp(pitch_lo, pitch_hi);
                if pitch != chase.pitch {
                    chase.tilt_axis = height_axis;
                }
                chase.pitch = pitch;
            }
        }

        let yaw_step =
            camera_orbit_yaw_rate_rad_per_sec(1.0, FOLLOW_ACTOR_FREE_RUN_DEFAULT, aim_rig)
                * time.delta_secs();
        // The eye orbits toward +yaw, which turns the view left: a normal left key turns it right.
        let yaw_left =
            camera_keys && bindings.pressed_except(Action::CameraYawLeft, keys, reel_only);
        let yaw_right =
            camera_keys && bindings.pressed_except(Action::CameraYawRight, keys, reel_only);
        let key_yaw = (i32::from(yaw_right) - i32::from(yaw_left)) as f32 * signs.x;
        let yaw_d = key_or_stick(key_yaw, pad_cam_signed.x) * yaw_step;
        if yaw_d != 0.0 {
            chase.yaw += yaw_d;
        }
    }
    // Home returns the camera behind the character after a swing (paired survey 131d-w293).
    if camera_keys && keys.just_pressed(KeyCode::Home) {
        chase.yaw = super::camera_collision::continuous_yaw(
            chase.yaw,
            kuluu_render::yaw_for_heading(state.snapshot.self_pos.heading),
        );
    }

    if matches!(*camera_mode, CameraMode::Chase)
        && !in_picker
        && !env
            .minimap_hover
            .as_deref()
            .is_some_and(|gate| gate.hovered)
    {
        // Retail's whole zoom block in one place: two keys (`0x4F` lengthens the focal toward 900,
        // `0x50` shortens it toward 242), then — only if neither key ran — the frames the mouse wheel
        // owes. Both arms apply the identical `tick × 6.0`, and a key frame throws the owed frames
        // away; hitting a band end does too (`FFXiMain.dll retail-2026-09` RVA 0x1F7DE..0x1F968, M34).
        // PgUp/PgDn drive the same pair: Action::PageUp/PageDown are bound to those keys in every
        // preset and were previously unconsumed.
        let zoom_in =
            bindings.pressed(Action::CameraZoomIn, keys) || bindings.pressed(Action::PageUp, keys);
        let zoom_out = bindings.pressed(Action::CameraZoomOut, keys)
            || bindings.pressed(Action::PageDown, keys);
        let trace_zoom = zoom_in || zoom_out || env.wheel_zoom.armed().is_some();
        let focal_before = env.view_fov.focal_length;
        let owed_before = env.wheel_zoom.frames_owed();
        let owed_arm = env.wheel_zoom.armed();
        // Retail's tick: the 1/60 s frames elapsed since the last update (M29), so the focal moves at
        // 360/s whatever rate the fixed step runs at.
        // That retail ticks this way has no tracked observation here (unverified).
        let tick_frames = time.delta_secs() * kuluu_render::scheduler_runtime::ROUTINE_FPS;
        if zoom_in && zoom_out {
            // Both keys: raise retail's neutral flag and skip every arm this frame.
            // Retail's neutral flag is unverified.
            locals.zoom_neutral_latch = true;
        } else if locals.zoom_neutral_latch {
            let (focal, settled) = ViewFov::ease_to_neutral(env.view_fov.focal_length);
            env.view_fov.focal_length = focal;
            if settled {
                locals.zoom_neutral_latch = false;
            }
        } else if zoom_in || zoom_out {
            let (focal, _clamped) = ViewFov::step(
                env.view_fov.focal_length,
                tick_frames,
                if zoom_in { ZoomArm::In } else { ZoomArm::Out },
            );
            env.view_fov.focal_length = focal;
            // Every key frame discards the wheel backlog, clamped or not: both paths out of retail's
            // key arm land on its clear-to-zero call.
            // Retail's clear-to-zero path is unverified.
            env.wheel_zoom.clear();
        } else if let Some(arm) = env.wheel_zoom.armed() {
            let (focal, hit_band_end) = ViewFov::step(env.view_fov.focal_length, tick_frames, arm);
            env.view_fov.focal_length = focal;
            if hit_band_end {
                // Reaching a band end discards the rest of the owed frames too.
                env.wheel_zoom.clear();
            }
        }
        if trace_zoom {
            tracing::trace!(target: "input_trace", delta_secs = time.delta_secs(), tick_frames, focal_before, focal_after = env.view_fov.focal_length, owed_before, owed_after = env.wheel_zoom.frames_owed(), ?owed_arm, zoom_in, zoom_out, "Fixed camera zoom");
        }
    }

    let locked = lock_on.held_target().is_some();
    let first_person = matches!(*camera_mode, CameraMode::FirstPerson);
    let rotate_left = bindings.pressed(Action::RotateLeft, keys);
    let rotate_right = bindings.pressed(Action::RotateRight, keys);

    // A Talk waiting for its answer, or a lock an ended event kept, holds the walk alone: the
    // camera and the world keys stay live, and auto-run resumes at the release
    // (docs/event-movement-gate-paired-observations-implement-0e8f-w26-20261224.json).
    if env.cutscene.holds_movement() && !env.cutscene.holds_player() {
        let sweep = qe_sweep(
            qe_dir(rotate_left, rotate_right, locked || first_person),
            chase.orbit_radius(),
            time.delta_secs(),
        );
        turn_camera_alone(&mut chase, sweep);
        autorun.strafe_held_since = None;
        return;
    }

    let status_lock =
        kuluu_render::movement_lock::MovementLock::from_effects(&state.snapshot.status_icons)
            .with_server_freeze(state.snapshot.self_frozen);
    let dead = kuluu_render::hud::death_prompt::is_dead(&state);
    let move_actions = [
        Action::MoveForward,
        Action::MoveBackward,
        Action::StrafeLeft,
        Action::StrafeRight,
        Action::TurnLeft,
        Action::TurnRight,
    ];
    let held_move =
        move_actions.iter().any(|a| bindings.pressed(*a, keys)) || pad_move != Vec2::ZERO;
    let held_in_place = if dead {
        true
    } else if rest_stance.is_resting() {
        // The stand-up request comes before the movement lock: a lock holds the body, not the
        // request. The reference keeps asking from a stunned sit
        // (docs/sit-standup-resend-interval-paired-implement-d433-w3-20261225.json).
        use kuluu_render::combat_stance::RestKind;
        let pressed_move =
            move_actions.iter().any(|a| bindings.just_pressed(*a, keys)) || pad_move_started;
        let repeat_due = if pressed_move || !held_move {
            locals.stand_request_secs = 0.0;
            false
        } else {
            locals.stand_request_secs += time.delta_secs();
            locals.stand_request_secs >= STAND_REQUEST_REPEAT_SECS
        };
        if repeat_due {
            locals.stand_request_secs = 0.0;
        }
        if pressed_move || repeat_due {
            let stand = match rest_stance.kind {
                RestKind::Heal => Some(AgentCommand::Heal {
                    mode: kuluu_session::state::HealMode::Off,
                }),
                RestKind::Sit => Some(AgentCommand::Sit {
                    mode: kuluu_session::state::HealMode::Off,
                }),
                RestKind::None => None,
            };
            if let Some(stand) = stand {
                let _ = cmd_tx.0.try_send(stand);
            }
        }
        // The character stays down until the server status ends the rest.
        true
    } else if status_lock.holds_in_place() {
        true
    } else {
        // The stand-up clip runs before the character moves (retail's cost for
        // breaking a rest); movement only starts if the keys are still held when it
        // ends, so this gate reads `pressed` state fresh on the frame it lifts.
        // The retail stand-up cost is unverified.
        let blocked = rest_stance.exit_blocks_movement(time.delta_secs());
        rest_stance.move_waiting = blocked && held_move;
        blocked
    };
    if held_in_place {
        let sweep = qe_sweep(
            qe_dir(rotate_left, rotate_right, locked || first_person),
            chase.orbit_radius(),
            time.delta_secs(),
        );
        let qe_turns_body = held_qe_turns_body(status_lock, dead, first_person) && sweep != 0.0;
        if !qe_turns_body {
            locals.qe_facing = None;
        }
        if status_lock.holds_in_place() && status_lock.allows_turning() && !dead {
            let forward = pick_mag(
                (i32::from(bindings.pressed(Action::MoveForward, keys))
                    - i32::from(bindings.pressed(Action::MoveBackward, keys)))
                    as f32,
                pad_move.y,
            );
            let steer = pick_mag(
                (i32::from(bindings.pressed_except(Action::TurnRight, keys, reel_only))
                    - i32::from(bindings.pressed_except(Action::TurnLeft, keys, reel_only)))
                    as f32,
                pad_move.x,
            );
            let pos = state.snapshot.self_pos;
            let facing = (!first_person && !locked && (forward != 0.0 || steer != 0.0))
                .then(|| camera_relative_motion_yaw(chase.yaw, chase.pitch, forward, steer))
                .or_else(|| {
                    // Bind keeps the standing Q/E body turn; the camera still owes the sweep below.
                    qe_turns_body.then(|| {
                        let facing = locals
                            .qe_facing
                            .unwrap_or_else(|| yaw_for_heading(pos.heading))
                            + sweep;
                        locals.qe_facing = Some(facing);
                        facing
                    })
                });
            if let Some(facing) = facing {
                let heading = heading_for_yaw(facing);
                if heading != pos.heading {
                    let _ = cmd_tx.0.try_send(AgentCommand::Move {
                        x: pos.pos.x,
                        y: pos.pos.y,
                        z: pos.pos.z,
                        heading,
                    });
                }
            }
        }
        turn_camera_alone(&mut chase, sweep);
        if !held_keeps_autorun(status_lock, dead) {
            autorun.phantom_forward = false;
        }
        autorun.strafe_held_since = None;
        return;
    }

    if bindings.just_pressed(Action::MoveBackward, keys) {
        autorun.phantom_forward = false;
    }
    // Locked on, an auto-run heads for the target, in either view.
    let lock_run_yaw = lock_on.held_target().and_then(|id| {
        let target = state.snapshot.entities.iter().find(|e| e.id == id)?;
        let to = Vec2::new(target.pos.x - self_pos.pos.x, target.pos.y - self_pos.pos.y);
        (to != Vec2::ZERO).then(|| (-to.x).atan2(to.y))
    });
    if autorun.phantom_forward && pad_move != Vec2::ZERO {
        let unit = stick_share(pad_move);
        let (view, stick, run) = match lock_run_yaw {
            Some(run_yaw) => {
                let yaw = camera_relative_motion_yaw(chase.yaw, chase.pitch, unit.y, unit.x);
                (
                    AutorunView::Locked,
                    run_direction(yaw),
                    run_direction(run_yaw),
                )
            }
            None if first_person => (AutorunView::FirstPerson, unit, Vec2::Y),
            None => (AutorunView::ThirdPerson, unit, Vec2::Y),
        };
        if stick_ends_autorun(view, stick, run) {
            autorun.phantom_forward = false;
            locals.autorun_steer = None;
            locals.steer_latch = None;
        }
    }

    // Neither turn family cancels auto-run: A/D and the unlocked stick steer its stored direction
    // and Q/E turn it. A held strafe key leaves the aimed run behind, so that cancels after a grace.
    let any_strafe =
        bindings.pressed(Action::StrafeLeft, keys) || bindings.pressed(Action::StrafeRight, keys);
    if any_strafe {
        let now = Instant::now();
        let started = *autorun.strafe_held_since.get_or_insert(now);
        if autorun.phantom_forward
            && now.duration_since(started) >= Duration::from_millis(STRAFE_CANCEL_MS)
        {
            autorun.phantom_forward = false;
        }
    } else {
        autorun.strafe_held_since = None;
    }

    let turn_left = bindings.pressed_except(Action::TurnLeft, keys, reel_only);
    let turn_right = bindings.pressed_except(Action::TurnRight, keys, reel_only);
    let pad_steer_x = pad_move.x;

    // The press that ends auto-run this way moves as it would without auto-run, from this tick.
    let steer_input = match i8::from(turn_left) - i8::from(turn_right) {
        0 => -pad_steer_x,
        key => f32::from(key),
    };
    if autorun.phantom_forward
        && !first_person
        && !locked
        && locals
            .autorun_steer
            .is_some_and(|yaw| steer_key_ends_autorun(yaw, chase.yaw, steer_input))
    {
        autorun.phantom_forward = false;
        locals.autorun_steer = None;
        locals.steer_latch = None;
    }

    // While the run stays on, the stick adds no strafe, no forward part and no light-stick speed.
    let stick_in_run = autorun.phantom_forward && pad_move != Vec2::ZERO;
    let stick_forward = if stick_in_run { 0.0 } else { pad_move.y };
    let stick_strafe = if stick_in_run && locked {
        0.0
    } else {
        pad_steer_x
    };

    let mut resolved = resolve_move_inputs(
        bindings.pressed_except(Action::MoveForward, keys, reel_only),
        bindings.pressed_except(Action::MoveBackward, keys, reel_only),
        turn_left,
        turn_right,
        bindings.pressed_except(Action::StrafeLeft, keys, reel_only),
        bindings.pressed_except(Action::StrafeRight, keys, reel_only),
        rotate_left,
        rotate_right,
        autorun.phantom_forward,
        locked,
    );
    if first_person {
        resolved.rotate_dir = 0;
    }
    let mut forward = resolved.forward;
    let mut strafe = resolved.strafe;
    // Focus-less GUI driving (kuluu-0pof): a socket `debug_drive` overrides the
    // key-derived axes, so a remote driver walks the real input path (heading,
    // wall-slide, re-ground) exactly as WASD would.
    if let Some(handle) = env.debug_ctrl.as_ref() {
        if let Ok(ctrl) = handle.0.lock() {
            if let Some((f, s)) = ctrl.active_drive(std::time::Instant::now()) {
                forward = f;
                strafe = s;
            }
        }
    }
    let drive_axes = env
        .stair_drive
        .as_ref()
        .and_then(|h| h.0.lock().ok())
        .and_then(|d| d.active());
    let drive_c = drive_axes.map(|a| a.3).unwrap_or(0);
    if let Some((df, ds, dt, _dc)) = drive_axes {
        forward = df;
        strafe = ds;
        resolved.rotate_dir += dt;
    }
    // Pad-vs-keyboard analog resolution is the larger-magnitude rule (pick_mag).
    // `pf`/`ps` keep the stick's direction ratio for the camera-relative run, and
    // `locked_axes` keeps it for the locked walk. Unverified lead: does the
    // reference resolve them this way?
    let pf = pick_mag(forward as f32, stick_forward);
    let ps = if first_person || locked {
        0.0
    } else {
        pick_mag(resolved.steer as f32, pad_steer_x)
    };
    let locked_axes = locked.then(|| {
        (
            pick_mag(forward as f32, stick_forward),
            pick_mag(strafe as f32, stick_strafe),
        )
    });
    if locked {
        forward = merge_dir(forward, stick_forward);
        strafe = merge_dir(strafe, stick_strafe);
    } else if first_person {
        forward = merge_dir(forward, stick_forward);
    }
    // In chase mode steer is always a camera-relative run component (solo A/D
    // runs sideways); only first person keeps the arrow-turn pivot.
    let light_stick = env.pad.movement != Vec2::ZERO
        && pad_move != Vec2::ZERO
        && pad_move.length() <= LIGHT_STICK_MAX
        && !move_actions.iter().any(|a| bindings.pressed(*a, keys));
    let first_person_input = if first_person && !locked {
        if stick_in_run && resolved.steer == 0 {
            // The stick only steers the run, which keeps its full speed.
            FirstPersonDrive {
                forward: 1.0,
                turn: stick_share(pad_move).x,
            }
        } else {
            first_person_drive(pf, pick_mag(resolved.steer as f32, pad_steer_x))
        }
    } else {
        FirstPersonDrive::default()
    };
    // In first person A/D (and the stick's x axis) turn the body; Q/E do nothing there.
    let fp_rotate = first_person_input.turn
        * if light_stick {
            kuluu_snapshot::speed::WALK_SPEED_SCALE
        } else {
            1.0
        };
    // The body-rotate accumulator serves first person only; behind the player
    // Q/E turn through `qe` below.
    let fp_turn = (resolved.rotate_dir as f32 + fp_rotate) * f32::from(first_person);
    let (player_rotate_u8, heading_delta_units) = advance_heading_turn(
        &mut turn_accum.units,
        ROTATE_KEY_RATE_RAD_PER_SEC * fp_turn,
        time.delta_secs(),
    );
    // The player is held for the weapon draw and the sheathe (unverified lead,
    // untracked note 2026-09-21-action-confirm-and-locks.md: does the reference
    // lock the player there?). The enhanced build lifts it unless the Debug row
    // forces it back on.
    #[cfg(feature = "enhanced-engage-move-lock-off")]
    let hold_applies = env.hud_panels.engage_anim_lock;
    #[cfg(not(feature = "enhanced-engage-move-lock-off"))]
    let hold_applies = true;
    // An item finish's movement lock holds the player as the draw does.
    let item_lock = state
        .snapshot
        .self_char_id
        .and_then(|id| env.tracked.by_id.get(&id).copied())
        .and_then(|wire| env.schedulers.get(wire).ok())
        .is_some_and(|routines| routines.item_movement_locked_now());
    let engage_transition = hold_applies
        && state
            .snapshot
            .self_char_id
            .and_then(|id| env.tracked.by_id.get(&id).copied())
            .and_then(|wire| env.roots.get(wire).ok())
            .and_then(|root| env.actors.get(root.0).ok())
            .is_some_and(|actor| actor.engage_transition_in_progress());
    if engage_transition || item_lock {
        forward = 0;
        strafe = 0;
    }
    // A knockback's lock holds while its shove moves
    // (docs/knockback-event-door-trigger-map-static-research-20261202.md, dwfc.7.7)
    // and beats the keys and the draw hold alike. Its shove is added to the walker step below, under
    // collision, whatever the keys say; the server forced move (the reactor
    // override) still outranks both, it returns before this system moves.
    let knockback = *env.self_knockback;
    env.self_knockback.pending = bevy::math::Vec2::ZERO;
    if knockback.active {
        forward = 0;
        strafe = 0;
    }
    let shove = knockback.pending;
    let shoved = shove != bevy::math::Vec2::ZERO;
    let steer_in_chase = (!first_person && !locked && (pf != 0.0 || ps != 0.0))
        && !engage_transition
        && !item_lock
        && !knockback.active;
    // Q/E's turn this tick behind the player; the draw hold and a knockback
    // leave it to the camera alone.
    let qe = if first_person {
        0.0
    } else {
        qe_sweep(resolved.rotate_dir, chase.orbit_radius(), time.delta_secs())
    };
    let move_held = engage_transition || item_lock || knockback.active;
    if move_held {
        turn_camera_alone(&mut chase, qe);
    }
    // A deliberate camera turn re-aims a pure W/S run in the live camera
    // frame: the yaw keys and the mouse drag steer the body with the eye. The
    // latch holds the run only against an idle camera, not against the player
    // actively turning it, and a held Q/E keeps it, since they steer the run
    // itself.
    let camera_panning = bindings.pressed(Action::CameraYawLeft, keys)
        || bindings.pressed(Action::CameraYawRight, keys)
        || pad_cam.x != 0.0
        || env.pointer.left
        || env.pointer.right
        || drive_c != 0;
    if !steer_in_chase || ((ps != 0.0 || camera_panning) && qe == 0.0) {
        locals.steer_latch = None;
    }
    let walk_keys_held = bindings.pressed_except(Action::MoveForward, keys, reel_only)
        || bindings.pressed_except(Action::MoveBackward, keys, reel_only)
        || pointer_walks;
    let autorun_steers = autorun.phantom_forward && steer_in_chase && !walk_keys_held;
    if !autorun_steers || camera_panning {
        locals.autorun_steer = None;
    }

    let mounted = state.snapshot.self_mount.is_some();
    let run_yps = move_speed_yps(self_pos.speed, mounted);
    // A light stick steers an auto-run without slowing it.
    let light_walks = light_stick && !stick_in_run;
    let walk_scale = if light_walks {
        kuluu_snapshot::speed::WALK_SPEED_SCALE
    } else {
        walk_mode.scale()
    };
    let speed_yps = run_yps * walk_scale;

    let self_present = state
        .snapshot
        .self_char_id
        .is_some_and(|id| state.snapshot.entities.iter().any(|e| e.id == id));
    if !self_present {
        prediction.initialized = false;
        return;
    }

    let snap_pos = Vec3::new(self_pos.pos.x, self_pos.pos.y, self_pos.pos.z);
    let server_reposition = prediction.server_reposition.take();
    let keep_camera = std::mem::take(&mut prediction.keep_camera);
    let snap_pos = server_reposition.map_or(snap_pos, |(pos, _)| pos);
    let basis_pos = if !prediction.initialized
        || server_reposition.is_some()
        || (snap_pos - prediction.pos).length() > PREDICTION_RESYNC_YALMS
    {
        previous_fp_facing = None;
        // A repeated 0x00A can carry the floor the body already landed on, as the server stores
        // the grounded Move. That placement keeps the seat of the seed it repeats.
        if (snap_pos - prediction.pos).length() > SAME_PLACEMENT_YALMS {
            chase.seat_rise = 0.0;
        }
        prediction.pos = snap_pos;
        // The zone change emptied the entity table, which ended the prediction.
        locals.zone_in_seed = !prediction.initialized && server_reposition.is_none();
        prediction.initialized = true;
        locals.walker = super::walker::Walker::default();
        locals.ground_seed = true;
        locals.floorless_hold = false;
        locals.grounding_failure = None;
        prediction.teleported = true;
        if let Some((_, heading)) = server_reposition.filter(|_| !keep_camera) {
            // The reference camera goes behind the placed facing, as on zone entry
            // (observed for GM `!pos`; event placements are not yet compared).
            let behind = kuluu_render::yaw_for_server_heading(heading);
            // A reposition takes the resting seat inside a room too
            // (docs/camera-seat-and-concierge-cancel-paired-implement-084c-w192-20261224.json).
            if matches!(*camera_mode, CameraMode::Chase) {
                chase.seat_behind(behind);
            } else {
                chase.yaw = behind;
                chase.snap_to_anchor = true;
            }
            chase.snap_in_zone = true;
            chase.seat_shift = Vec2::ZERO;
            // A run held through the placement re-aims behind the new facing.
            // After a refused zone line (0x065 reset, facing +128) the reference
            // walks the held run away from the gate, not back into it.
            locals.steer_latch = None;
            locals.autorun_steer = None;
        }
        snap_pos
    } else {
        prediction.pos
    };

    // z-hold gate for the first-load fall (kuluu-mo4q class): the walker's
    // vertical authority only runs against a collision set that belongs to THIS
    // zone. Until the main-zone MZB block lands, `MzbCollisionGeometry` is empty
    // or still the previous zone's — every column query misses, the idle tick
    // reads "no floor in reach" and integrates gravity from the server seed.
    // Each fallen z then goes back out via Move (the session mirrors our own
    // commands into self_pos), so the 5-yalm resync never fires; once we have
    // passed through the floor the landing band can't catch it, and under-floor
    // recovery's debounce resets every tick because the reported z keeps moving.
    // Hold wire z at the server value instead — the same fact scene.rs holds
    // actor spawns behind and the loading overlay lifts on. A zone with no DAT
    // mapping (effective id None) also holds: with no geometry there is nothing
    // to fall onto, so standing at the server's z is taken as the retail answer (unverified).
    // An event scene map does not ground the wire pose. Its floor would move the player in
    // the zone, as the Ancestry Moogle meadow lies 14.2 yalms above the Port Bastok pose.
    let geometry_ready = state.snapshot.event_scene_zone.is_none()
        && kuluu_render::snapshot::effective_zone_file_id(&state.snapshot)
            .is_some_and(|file| env.collision.source_file_id() == Some(file));
    let mut basis_pos = basis_pos;
    // The exterior roof is not valid support while an interior handoff is incomplete.
    if geometry_ready
        && locals.ground_seed
        && super::grounding::fresh_placement_geometry_ready(
            &env.collision,
            &env.mzb_in_flight,
            env.interiors.as_deref(),
            basis_pos,
        )
    {
        let resolution =
            env.collision
                .ground_seed_resolution(basis_pos.x, basis_pos.y, basis_pos.z);
        if resolution == kuluu_render::dat_mzb::SeedResolution::Floorless {
            locals.ground_seed = false;
            locals.floorless_hold = true;
            locals.grounding_failure = None;
        } else if matches!(resolution, kuluu_render::dat_mzb::SeedResolution::Floor(_))
            && locals.deck_wait_secs < DECK_WAIT_SECS
            && env.elevators.deck_pending(
                [basis_pos.x, basis_pos.y, basis_pos.z],
                kuluu_render::snapshot::effective_zone_file_id(&state.snapshot),
            )
        {
            // A player placed on a resting lift deck stands on the deck, whose height arrives
            // with the platform actor. Grounding now would drop it to the pit floor.
            locals.deck_wait_secs += time.delta_secs();
        } else if let kuluu_render::dat_mzb::SeedResolution::Floor(floor_z) = resolution {
            let wire = [basis_pos.x, basis_pos.y, basis_pos.z];
            tracing::debug!(
                target: "input_trace",
                ?wire,
                floor_z,
                waited_secs = locals.deck_wait_secs,
                ride_height = ?env.elevators.ride_height(wire),
                deck_pending = env.elevators.deck_pending(
                    wire,
                    kuluu_render::snapshot::effective_zone_file_id(&state.snapshot),
                ),
                shaft_count = env.elevators.shafts.len(),
                deck_heights = ?env.elevators.heights,
                "Ground seed clears on a floor"
            );
            locals.deck_wait_secs = 0.0;
            let floor_z = seed_floor_on_deck(&env.elevators, basis_pos, floor_z);
            locals.ground_seed = false;
            locals.grounding_failure = None;
            // Wire space has height in z; the contact kernel takes Bevy space.
            let arrival = Vec3::new(basis_pos.x, -basis_pos.z, -basis_pos.y);
            let starts_on_floor = locals.zone_in_seed
                && env.collision.arrival_starts_on_floor(
                    basis_pos.x,
                    basis_pos.y,
                    basis_pos.z,
                    floor_z,
                );
            // A zone-in that starts at the sent point can come to rest on an edge on the way down.
            let caught = (locals.zone_in_seed && !starts_on_floor)
                .then(|| {
                    super::walker::reference_contact::edge_rest(&*env.collision, arrival, -floor_z)
                })
                .flatten();
            let floor_z = caught.map_or(floor_z, |rest| -rest.y);
            // The eye seats on the seed, not on the floor. The reference eye ends about 2.0
            // above a seed up to 3 yalms over the floor, and the 6.0 band stops a higher seed.
            // This usually runs after the zone-in snap, while the zone is still loading. The
            // rig then seats on the seed until the zone is in (`resolve_camera`).
            // A seed under the floor counts too: the reference seats on the sent height, and a
            // repeated zone-in tests the pose of that seed again.
            let drop = floor_z - basis_pos.z;
            if drop.abs() > SAME_PLACEMENT_YALMS {
                if starts_on_floor {
                    // The reference seats this arrival on the floor. A rig that already stands on
                    // the seed seats again, or its height hold would keep it up there.
                    chase.seat_rise = 0.0;
                    chase.snap_to_anchor |= matches!(*camera_mode, CameraMode::Chase);
                } else {
                    chase.seat_rise = drop;
                }
            }
            let settled = caught.unwrap_or_else(|| {
                super::walker::reference_contact::settle_placement(
                    &*env.collision,
                    arrival,
                    -floor_z,
                )
            });
            if chase.snap_in_zone {
                chase.seat_shift = Vec2::new(arrival.x - settled.x, arrival.z - settled.z);
            }
            let (x, y) = (settled.x, -settled.z);
            if (floor_z - basis_pos.z).abs() > 1e-3
                || (x - basis_pos.x).hypot(y - basis_pos.y) > 1e-3
            {
                // The session drops moves while a server reposition runs and keeps the server
                // height, which a later event would then draw. It takes a height correction.
                if let Some((zone_id, self_id)) =
                    state.snapshot.zone_id.zip(state.snapshot.self_char_id)
                {
                    let _ = cmd_tx.0.try_send(ground_recovery_command(
                        zone_id,
                        self_id,
                        basis_pos.x,
                        basis_pos.y,
                        floor_z,
                        self_pos.heading,
                    ));
                }
                (basis_pos.x, basis_pos.y, basis_pos.z) = (x, y, floor_z);
                prediction.pos = basis_pos;
                prediction.teleported = true;
                let _ = cmd_tx.0.try_send(AgentCommand::Move {
                    x: basis_pos.x,
                    y: basis_pos.y,
                    z: basis_pos.z,
                    heading: self_pos.heading,
                });
            }
        } else {
            let failure = super::grounding::GroundingFailed {
                wire_position: basis_pos,
            };
            if locals.grounding_failure.is_none() {
                tracing::warn!(
                    ?failure,
                    "holding self placement until collision support is available"
                );
            }
            locals.grounding_failure = Some(failure);
        }
    }
    if !locals.ground_seed {
        chase.awaiting_floor = false;
    }
    let geometry_ready = geometry_ready && !locals.ground_seed && !locals.floorless_hold;

    let locked_bearing: Option<f32> = lock_on.held_target().and_then(|id| {
        state
            .snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|ent| {
                let dx = ent.pos.x - basis_pos.x;
                let dy = ent.pos.y - basis_pos.y;
                if dx.abs() <= 0.001 && dy.abs() <= 0.001 {
                    None
                } else {
                    Some((-dy).atan2(dx))
                }
            })
    });

    let lock_forward_allowance: Option<f32> = lock_on.held_target().and_then(|id| {
        state
            .snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .map(|ent| {
                let stop = kuluu_session::state::MODEL_RADIUS_PC
                    + radius_for_wire_kind(ent.kind)
                    + kuluu_session::state::CONTACT_GAP;
                forward_allowance((basis_pos.x, basis_pos.y), (ent.pos.x, ent.pos.y), stop)
            })
    });

    if player_rotate_u8 != 0 {
        chase.yaw -= heading_delta_units * std::f32::consts::TAU / 256.0;
    }

    let drive_axis = drive_c as f32;
    if drive_axis != 0.0 {
        chase.yaw += camera_orbit_yaw_rate_rad_per_sec(
            drive_axis,
            FOLLOW_ACTOR_FREE_RUN_DEFAULT,
            (!first_person).then_some(chase.orbit_radius()),
        ) * time.delta_secs();
    }
    if let Some(handle) = env.stair_drive.as_ref() {
        if let Ok(mut d) = handle.0.lock() {
            if let Some(target) = d.take_warp() {
                chase.yaw += wrap_signed_pi(target - chase.yaw);
            }
        }
    }

    // The first-person aim eases the view after the body, so the body keeps its own facing. Without
    // that plugin the view does not trail and a forward run takes its direction below.
    let body_leads = env.first_person_aim.is_some();
    let fp_running = first_person && forward != 0 && body_leads;
    let turn_heading = if (fp_running || (fp_turn != 0.0 && forward == 0 && strafe == 0))
        && !snapshot_driven
        && !locked
    {
        let heading = authored_facing
            .or(previous_fp_facing)
            .unwrap_or(self_pos.heading)
            .wrapping_add(player_rotate_u8.rem_euclid(256) as u8);
        locals.fp_facing = Some((heading, time.elapsed()));
        Some(heading)
    } else {
        None
    };

    if forward == 0 && strafe == 0 && player_rotate_u8 == 0 && !steer_in_chase && !shoved {
        // Standing Q/E turns the body in place and the camera owes the same
        // turn, so it follows round from wherever it sits instead of resetting
        // behind the body.
        let standing_qe_heading = if qe != 0.0 && !move_held {
            let facing = locals
                .qe_facing
                .unwrap_or_else(|| yaw_for_heading(self_pos.heading))
                + qe;
            locals.qe_facing = Some(facing);
            chase.turn_owed += qe;
            Some(heading_for_yaw(facing))
        } else {
            locals.qe_facing = None;
            None
        };
        // A routine turns a standing actor too, so an authored heading reaches the wire on its own: this
        // gate answers to the keys alone and left every face-the-target routine with no path out.
        let standing_heading = authored_facing.or(standing_qe_heading);
        if snapshot_driven && standing_heading.is_none() {
            return;
        }
        let resolved_heading = standing_heading.unwrap_or(self_pos.heading);
        if resolved_heading != self_pos.heading {
            let _ = cmd_tx.0.try_send(AgentCommand::Move {
                x: basis_pos.x,
                y: basis_pos.y,
                z: basis_pos.z,
                heading: resolved_heading,
            });
        }
        let res = super::walker::terrain_policy::step(
            *env.terrain_policy,
            &env.collision,
            &env.obstacles,
            &mut locals.walker,
            basis_pos.x,
            basis_pos.y,
            basis_pos.z,
            0.0,
            0.0,
            speed_yps,
            time.delta_secs(),
            env.hud_panels.noclip,
            geometry_ready,
        );
        super::walker::debug::record_tick(
            &mut field_dbg,
            &env.collision,
            basis_pos.x,
            basis_pos.y,
            res.feet_z,
            resolved_heading,
            speed_yps,
            &res,
        );
        let final_x = basis_pos.x + res.dx;
        let final_y = basis_pos.y + res.dy;
        let feet_z = ride_lift(
            &env.elevators,
            &mut locals.walker,
            [final_x, final_y, res.feet_z],
            basis_pos.z,
        );
        if (feet_z - basis_pos.z).abs() > 1e-3 || res.dx.abs() > 1e-3 || res.dy.abs() > 1e-3 {
            let _ = cmd_tx.0.try_send(AgentCommand::Move {
                x: final_x,
                y: final_y,
                z: feet_z,
                heading: resolved_heading,
            });
        }
        prediction.pos = Vec3::new(final_x, final_y, feet_z);
        return;
    }

    let moving = forward != 0 || strafe != 0 || steer_in_chase;
    // A hold (engage, knockback, chase steer) has zeroed both signs by now.
    let (travel_forward, travel_strafe) = match locked_axes {
        Some((f, s)) if forward != 0 || strafe != 0 => travel_direction(f, s),
        _ if first_person && forward != 0 && first_person_input.forward != 0.0 => {
            (first_person_input.forward, 0.0)
        }
        _ => travel_direction(forward as f32, strafe as f32),
    };
    let (intent_forward, intent_strafe) =
        pose_intent(locked, moving, travel_forward, travel_strafe);
    // The lock flag travels with the intent: it is what arms the locked look-at downstream
    // (kuluu-render's `locked_on`), so a tick where this fell back to its default left the head and
    // chest off the target through the crossfade.
    **move_intent = kuluu_render::combat_stance::SelfMoveIntent {
        moving,
        forward: intent_forward,
        strafe: intent_strafe,
        locked,
        light_stick: light_walks,
        ..default()
    };

    // An authored turn or rotation drive owns this tick's base facing, and every travel assignment below
    // re-aims over it on a tick where the player travels. The heading then leaves through the Move
    // command, which is how an authored self-turn reaches the wire (`kuluu-render`'s
    // SchedulerRuntimePlugin documents why these integrators publish one schedule before this system runs).
    let mut heading = match authored_facing {
        Some(byte) => byte,
        None => self_pos.heading,
    };
    if let Some(facing) = turn_heading {
        heading = facing;
    } else if player_rotate_u8 != 0 {
        heading = heading.wrapping_add(player_rotate_u8.rem_euclid(256) as u8);
    }
    if forward != 0 && first_person && !body_leads {
        heading = heading_for_yaw(chase.yaw);
    }

    let raw_step = speed_yps * time.delta_secs();

    let mut turn_dx: f32 = 0.0;
    let mut turn_dy: f32 = 0.0;
    if steer_in_chase {
        // A held Q/E turns the run, and the camera owes the same turn.
        let live_yaw = locals.steer_latch.map_or_else(
            || camera_relative_motion_yaw(chase.yaw, chase.pitch, pf, 0.0),
            |(_, yaw)| yaw,
        );
        locals.autorun_steer = autorun_steers
            .then(|| {
                advance_autorun_steer(
                    locals.autorun_steer,
                    live_yaw,
                    autorun_steer_input(resolved.steer, pad_move, light_stick),
                    qe,
                    time.delta_secs(),
                )
            })
            .flatten();
        let motion_yaw = match locals.autorun_steer {
            Some(yaw) => {
                locals.steer_latch = None;
                yaw
            }
            None => {
                let (yaw, latch) =
                    chase_run_yaw(locals.steer_latch, chase.yaw, chase.pitch, pf, ps, qe);
                locals.steer_latch = latch;
                yaw
            }
        };
        chase.turn_owed += qe;

        if raw_step > 0.0 {
            // Packet headings are quantized; displacement retains the observed continuous basis.
            // Visible body facing follows motion through its separate presentation owner.
            heading = heading_for_yaw(motion_yaw);

            let (mv_x, mv_y) = (-motion_yaw.sin(), motion_yaw.cos());
            turn_dx = mv_x * raw_step;
            turn_dy = mv_y * raw_step;
        }
        forward = 0;
        strafe = 0;
    }

    // Locked on, the walker re-aims at the target on every tick it moves; standing still changes
    // nothing (lock-on itself never turns the body — that is the difference between `Target` and
    // `Target locked`, and this function already returns above for a stationary player). Retail's
    // facing while locked comes from target-tracking feeding the walker each frame
    // (FFXiMain.dll retail-2026-09 target-track 0xA7B80, consumed by the steer branch that owns the
    // heading and the camera spring reference — movement.md M32), so A/D circle the target instead
    // of sliding along whatever axis the first move happened to pick. The previous rule here squared
    // the body once per target and froze that heading (the play-test report for this row is P2).
    if let Some(bearing) = locked_bearing {
        heading = heading_for_angle(bearing);
    }

    // Retail buckets the movement vector against the actor's own resolved
    // rotation - a point one unit ahead of itself, never the target's position
    // (research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp,
    // ControllableActor::HandleThirdPersonControl; unverified) - behind the IsParallelMove
    // flag alone. `travel_forward`/`travel_strafe` are that vector in the actor frame, which
    // lock-on has aimed at the target, so the flag that picks the strafe pose
    // above picks the scaling here; a target the snapshot has dropped leaves
    // the last aimed heading, still the frame we move along.
    let locked_dir = locked.then(|| move_vec_dir_id(travel_forward, travel_strafe));
    let step_yps = move_step_speed_yps(locked_dir, self_pos.speed, walk_scale, mounted);
    let step = step_yps * time.delta_secs();
    let ground_pace_yps = ground_merge_pace_yps(speed_yps, step_yps);
    let mut x = basis_pos.x;
    let mut y = basis_pos.y;

    x += turn_dx;
    y += turn_dy;
    if forward != 0 && step > 0.0 {
        let (fwd_x, fwd_y) = heading_to_forward(heading);

        let along = step * travel_forward.abs();
        let fwd_step = match (forward > 0, lock_forward_allowance) {
            (true, Some(allowed)) => along.min(allowed),
            _ => along,
        };
        x += fwd_x * fwd_step * travel_forward.signum();
        y += fwd_y * fwd_step * travel_forward.signum();
    }
    if strafe != 0 && step > 0.0 {
        let right_heading = heading.wrapping_add(64);
        let (right_x, right_y) = heading_to_forward(right_heading);
        x += right_x * step * travel_strafe;
        y += right_y * step * travel_strafe;
    }

    if locals.placement_holds_travel() {
        x = basis_pos.x;
        y = basis_pos.y;
    }
    let wall_dx = x - basis_pos.x;
    let wall_dy = y - basis_pos.y;
    // The shove rides the same step as a run so the walker's wall slide and grounding apply
    // to it. It is a distance, not a rate, so the walker takes it apart from the run.
    let shove = if locals.placement_holds_travel() {
        bevy::math::Vec2::ZERO
    } else {
        shove
    };
    locals
        .walker
        .reference
        .owe(Vec3::new(shove.x, 0.0, -shove.y));
    move_intent.travel = bevy::math::Vec2::new(wall_dx + shove.x, -(wall_dy + shove.y));
    let res = super::walker::terrain_policy::step(
        *env.terrain_policy,
        &env.collision,
        &env.obstacles,
        &mut locals.walker,
        basis_pos.x,
        basis_pos.y,
        basis_pos.z,
        wall_dx,
        wall_dy,
        ground_pace_yps,
        time.delta_secs(),
        env.hud_panels.noclip,
        geometry_ready,
    );

    let final_x = basis_pos.x + res.dx;
    let final_y = basis_pos.y + res.dy;
    let final_z = ride_lift(
        &env.elevators,
        &mut locals.walker,
        [final_x, final_y, res.feet_z],
        basis_pos.z,
    );

    super::walker::debug::record_tick(
        &mut field_dbg,
        &env.collision,
        final_x,
        final_y,
        final_z,
        heading,
        ground_pace_yps,
        &res,
    );

    let _ = cmd_tx.0.try_send(AgentCommand::Move {
        x: final_x,
        y: final_y,
        z: final_z,
        heading,
    });

    prediction.pos = Vec3::new(final_x, final_y, final_z);
}

/// The longest a placement waits for the deck under the player before it grounds on the floor.
const DECK_WAIT_SECS: f32 = 5.0;

/// A player placed on a resting lift deck stands on the deck, not on the floor of the pit under
/// it, so the placement seed keeps the deck height.
fn seed_floor_on_deck(
    elevators: &kuluu_render::elevators::ZoneElevators,
    placed: Vec3,
    floor_z: f32,
) -> f32 {
    elevators
        .ride_height([placed.x, placed.y, placed.z])
        .unwrap_or(floor_z)
}

/// A rider's feet sit on the lift platform, whatever the walker's column probe
/// found under the shaft. The walker is told it is carried, so it keeps walking
/// but never integrates a descending platform as a drop
/// (research/xim/src/jsMain/kotlin/xim/poc/Scene.kt checkElevatorInteraction
/// snaps the rider's y to the platform actor's).
fn ride_lift(
    elevators: &kuluu_render::elevators::ZoneElevators,
    walker: &mut super::walker::Walker,
    wire: [f32; 3],
    previous_z: f32,
) -> f32 {
    // A rider's feet continue from last tick's height, not the walker's probe.
    let from = if walker.lift.is_riding() {
        [wire[0], wire[1], previous_z]
    } else {
        wire
    };
    let platform = elevators.carry(&mut walker.lift, from);
    walker.reference.set_carried(platform.is_some());
    match platform {
        Some(platform_z) => {
            walker.mode = super::walker::WalkMode::Stopped;
            platform_z
        }
        None => wire[2],
    }
}

/// How long the player must be under every floor in their column before the
/// wedge recovery fires. A stray floorless column is crossed in a tick or two at
/// run speed; a wedge lasts forever, so the delay separates them and keeps a
/// residual collision hole from launching the player onto a roof the way
/// kuluu-0nnl did.
const UNDER_FLOOR_RECOVERY_SECS: f32 = 0.5;

#[derive(Debug, Clone, Copy)]
struct GroundRecoveryCandidate {
    zone_id: u16,
    self_id: u32,
    reported_pos: Vec3,
    recovered_z: f32,
}

impl GroundRecoveryCandidate {
    fn matches(self, other: Self) -> bool {
        self.zone_id == other.zone_id
            && self.self_id == other.self_id
            && ground_correction_matches(
                self.reported_pos.x,
                self.reported_pos.y,
                other.reported_pos.x,
                other.reported_pos.y,
            )
            && (self.reported_pos.z - other.reported_pos.z).abs()
                <= GROUND_CORRECTION_XY_EPSILON_YALMS
            && (self.recovered_z - other.recovered_z).abs() <= GROUND_CORRECTION_XY_EPSILON_YALMS
    }
}

#[derive(Default)]
pub(crate) struct GroundRecoveryTracker {
    candidate: Option<GroundRecoveryCandidate>,
    stable_secs: f32,
    queued: bool,
}

impl GroundRecoveryTracker {
    fn observe(&mut self, candidate: Option<GroundRecoveryCandidate>, dt: f32) -> bool {
        let Some(candidate) = candidate else {
            *self = Self::default();
            return false;
        };
        if !self.candidate.is_some_and(|prior| prior.matches(candidate)) {
            self.candidate = Some(candidate);
            self.stable_secs = 0.0;
            self.queued = false;
        }
        self.stable_secs += dt;
        !self.queued && self.stable_secs >= UNDER_FLOOR_RECOVERY_SECS
    }

    fn mark_queued(&mut self) {
        self.queued = true;
    }
}

/// Breaks the wire-z wedge (kuluu-mo4q). `dispatch_movement_system` holds height
/// whenever `ground_step` finds no floor within reach. LSB ordinarily accepts
/// all three client coordinates without terrain validation; forced-position
/// and charm states are the exceptions
/// (`vendor/server/src/map/packets/c2s/0x015_pos.cpp`).
/// Walking cannot leave the player beneath every complete floor in its column.
/// Fresh placement retains height ownership until its geometry query completes.
/// A floorless placement keeps it until the next placement or zone change: the
/// reference holds the server height under a far plateau (Gustaberg 106).
///
/// `pub(crate)` rather than `pub`: view_native is library-public now (the
/// walker's headless examples), so a bare `pub` would expose the crate-private
/// GroundRecoveryTracker through this signature.
pub(crate) fn recover_self_ground_system(
    time: Res<Time<Fixed>>,
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    collision: Res<kuluu_render::dat_mzb::MzbCollisionGeometry>,
    mzb_in_flight: Res<kuluu_render::dat_mzb::LoadMzbInFlight>,
    elevators: Res<kuluu_render::elevators::ZoneElevators>,
    placement: Option<Res<DispatchLocals>>,
    mut tracker: Local<GroundRecoveryTracker>,
) {
    // An event scene map replaces the zone collision, but the server pose stays in the zone.
    // A floor of the scene map above that pose is not a wedge. The Ancestry Moogle meadow
    // lies 14.2 yalms above the Port Bastok pose.
    if state.snapshot.event_scene_zone.is_some()
        || placement
            .as_ref()
            .is_some_and(|locals| locals.ground_seed || locals.floorless_hold)
    {
        tracker.observe(None, time.delta_secs());
        return;
    }
    let self_pos = state.snapshot.self_pos;
    let self_id = state.snapshot.self_char_id.filter(|id| {
        state
            .snapshot
            .entities
            .iter()
            .any(|entity| entity.id == *id)
    });
    let reported_pos = Vec3::new(self_pos.pos.x, self_pos.pos.y, self_pos.pos.z);
    let candidate = ground_recovery_candidate(
        &collision,
        &mzb_in_flight,
        &elevators,
        state.snapshot.zone_id,
        self_id,
        reported_pos,
    );
    if !tracker.observe(candidate, time.delta_secs()) {
        return;
    }
    let Some(candidate) = candidate else {
        return;
    };
    let cmd = ground_recovery_command(
        candidate.zone_id,
        candidate.self_id,
        candidate.reported_pos.x,
        candidate.reported_pos.y,
        candidate.recovered_z,
        self_pos.heading,
    );
    if cmd_tx.0.try_send(cmd).is_ok() {
        tracker.mark_queued();
    }
}

/// The corrective command [`recover_self_ground_system`] emits. It is
/// deliberately not an [`AgentCommand::Move`]: the reactor treats a Move as
/// player intent and would cancel a Following/Pathing goal for it, or drop it
/// outright under a forced-move override (kuluu-mo4q).
pub fn ground_recovery_command(
    zone_id: u16,
    self_id: u32,
    x: f32,
    y: f32,
    z: f32,
    heading: u8,
) -> AgentCommand {
    AgentCommand::GroundCorrection {
        zone_id,
        self_id,
        x,
        y,
        z,
        heading,
    }
}

/// Inert while a zone/interior load is in flight: the "under every floor is
/// unreachable by walking" argument holds only over a *complete* collision set,
/// and `sub_area_activation` swaps an interior in behind the exterior shell
/// asynchronously — mid-swap an indoor player's column holds only the shell
/// above them, and recovering onto it is the kuluu-0nnl roof snap. The load
/// outlasts [`UNDER_FLOOR_RECOVERY_SECS`], so the debounce alone cannot cover
/// this.
fn ground_recovery_candidate(
    collision: &kuluu_render::dat_mzb::MzbCollisionGeometry,
    mzb_in_flight: &kuluu_render::dat_mzb::LoadMzbInFlight,
    elevators: &kuluu_render::elevators::ZoneElevators,
    zone_id: Option<u16>,
    self_id: Option<u32>,
    pos: Vec3,
) -> Option<GroundRecoveryCandidate> {
    let zone_id = zone_id?;
    let self_id = self_id?;
    if mzb_in_flight.any_pending() {
        return None;
    }
    // A rider mid-shaft has no floor within reach by design: the platform is
    // the floor, and it is not in the MZB collision set.
    if elevators.in_shaft([pos.x, pos.y, pos.z]) {
        return None;
    }
    let column = bevy::math::Vec2::new(pos.x, -pos.y);
    let feet_y = -pos.z;

    if collision
        .ground_step(column, feet_y, kuluu_render::dat_mzb::MAX_GROUND_STEP_UP)
        .is_some()
    {
        return None;
    }
    let recovered_z = collision.ground_or_recover_wire_z(pos.x, pos.y, pos.z)?;
    if (recovered_z - pos.z).abs() <= f32::EPSILON {
        return None;
    }
    Some(GroundRecoveryCandidate {
        zone_id,
        self_id,
        reported_pos: pos,
        recovered_z,
    })
}

/// Marks the prediction for a restart when the server places the local player.
/// The pinned reference moves the player on a 1.5 yalm reposition; the distance
/// test alone restarts only beyond [`PREDICTION_RESYNC_YALMS`].
pub fn note_server_reposition_system(
    events: Res<kuluu_render::snapshot::EventLog>,
    mut prediction: ResMut<LocalPlayerPrediction>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let mut placed = None;
    let mut reseat = false;
    for event in events.recent.iter().rev().take(new_count) {
        if let kuluu_snapshot::ViewerEvent::SelfRepositioned {
            pos,
            heading,
            reseat_camera,
        } = event
        {
            placed.get_or_insert((Vec3::new(pos.x, pos.y, pos.z), *heading));
            reseat |= *reseat_camera;
        }
    }
    if placed.is_some() {
        // A seat still owed by an earlier placement survives a later one that keeps the camera.
        let owed = prediction.server_reposition.is_some() && !prediction.keep_camera;
        prediction.keep_camera = !(reseat || owed);
        prediction.server_reposition = placed;
    }
}

/// Opens the event walk that a move request for the local player starts, and records where the
/// event places the player.
pub fn note_event_walk_system(
    events: Res<kuluu_render::snapshot::EventLog>,
    mut prediction: ResMut<LocalPlayerPrediction>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for event in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::Cutscene { cue } = *event else {
            continue;
        };
        match cue {
            kuluu_snapshot::CutsceneCue::ActorMove {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                x,
                z,
                spatial,
                ..
            } => {
                prediction.event_spots = EventSpots {
                    placed: None,
                    goal: Some(EventSpots::ground(x, z)),
                };
                let target = prediction.pos;
                prediction.event_walk = Some(EventWalk {
                    spatial,
                    target,
                    still_secs: 0.0,
                    since_report: 0.0,
                });
            }
            kuluu_snapshot::CutsceneCue::ActorPlace {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                x,
                z,
                ..
            }
            | kuluu_snapshot::CutsceneCue::SelfPlaced { x, z } => {
                prediction.event_spots.placed = Some(EventSpots::ground(x, z));
            }
            _ => {}
        }
    }
}

/// Publish the tick's authoritative render position to the interpolation
/// buffer. Runs in FixedUpdate right after `dispatch_movement_system` so the
/// rendered player follows the walker deterministically at 60 Hz;
/// interpolate_self_transform_system (RunFixedMainLoop) lerps
/// Transform.translation between prev and curr every render frame, so the
/// chase camera sees smooth motion instead of stair-stepped 60Hz updates.
/// Render Y == wire Y: no vertical smoothing here — the walker's stop settle
/// owns the "don't dip when we stop mid-step" job.
///
/// `prediction.pos` is in wire (ffxi) space; the Transform is Bevy space.
/// Rotation is preserved: self_visual_yaw_system owns it. When both buffer
/// slots are still the placeholder ZERO (the frame before scene sync seeds
/// the spawn Transform), seed to this tick's target so the first render
/// does not warp from origin.
pub fn apply_self_prediction_system(
    mut prediction: ResMut<LocalPlayerPrediction>,
    cadence: Option<ResMut<kuluu_render::scene::SelfMotionCadence>>,
    intent: Option<Res<kuluu_render::combat_stance::SelfMoveIntent>>,
    mut q_self: Query<
        (
            &mut kuluu_render::PrevRenderPos,
            &mut kuluu_render::CurrRenderPos,
        ),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
) {
    if !prediction.initialized {
        return;
    }
    let Ok((mut prev, mut curr)) = q_self.single_mut() else {
        return;
    };
    let wire = kuluu_snapshot::Vec3 {
        x: prediction.pos.x,
        y: prediction.pos.y,
        z: prediction.pos.z,
    };
    let target = kuluu_render::ffxi_to_bevy(wire);

    let teleported = std::mem::take(&mut prediction.teleported);
    if teleported || (prev.0 == bevy::math::Vec3::ZERO && curr.0 == bevy::math::Vec3::ZERO) {
        prev.0 = target;
        curr.0 = target;
    } else if let Some(mut cadence) = cadence.filter(|cadence| cadence.enabled) {
        if cadence.advanced {
            prev.0 = curr.0;
            curr.0 = target;
            let requested = intent.map_or(bevy::math::Vec2::ZERO, |intent| intent.travel);
            cadence.record(bevy::math::Vec2::new(target.x, target.z), requested);
        }
    } else {
        prev.0 = curr.0;
        curr.0 = target;
    }
}

/// Places a self entity that has just received its render positions at the prediction. The
/// entity spawns at the snapshot's point, which can be a zone-in seed the prediction has already
/// put on its floor. The camera reads the Transform the same frame.
pub fn seed_self_render_pos_system(
    prediction: Res<LocalPlayerPrediction>,
    mut q_self: Query<
        (
            &mut Transform,
            &mut kuluu_render::PrevRenderPos,
            &mut kuluu_render::CurrRenderPos,
        ),
        (With<IsSelf>, Added<kuluu_render::CurrRenderPos>),
    >,
) {
    if !prediction.initialized {
        return;
    }
    let target = kuluu_render::ffxi_to_bevy(kuluu_snapshot::Vec3 {
        x: prediction.pos.x,
        y: prediction.pos.y,
        z: prediction.pos.z,
    });
    for (mut t, mut prev, mut curr) in &mut q_self {
        t.translation = target;
        prev.0 = target;
        curr.0 = target;
    }
}

pub(super) fn heading_to_forward(heading: u8) -> (f32, f32) {
    let angle = (heading as f32) * std::f32::consts::TAU / 256.0;
    (angle.cos(), -angle.sin())
}

/// Quantize a heading-angle (radians, `heading_to_forward` convention) to the
/// u8 heading the wire carries.
fn heading_for_angle(angle: f32) -> u8 {
    let normalized = angle.rem_euclid(std::f32::consts::TAU);
    (normalized * 128.0 / std::f32::consts::PI).round() as u32 as u8
}

fn radius_for_wire_kind(kind: EntityKind) -> f32 {
    match kind {
        EntityKind::Pc => kuluu_session::state::MODEL_RADIUS_PC,
        EntityKind::Npc => kuluu_session::state::MODEL_RADIUS_NPC,
        EntityKind::Mob => kuluu_session::state::MODEL_RADIUS_MOB,
        EntityKind::Pet => kuluu_session::state::MODEL_RADIUS_PET,
        EntityKind::Other => kuluu_session::state::MODEL_RADIUS_OTHER,
    }
}

fn forward_allowance(from_xy: (f32, f32), target_xy: (f32, f32), stop: f32) -> f32 {
    let dx = target_xy.0 - from_xy.0;
    let dy = target_xy.1 - from_xy.1;
    let dist = (dx * dx + dy * dy).sqrt();
    (dist - stop).max(0.0)
}

#[inline]
fn wrap_signed_pi(x: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (x + PI).rem_euclid(TAU) - PI
}

const FP_LOCK_PITCH_RATE: f32 = 3.0;

/// The aim height above the target's feet where no sampled height is published.
const TARGET_HEAD_OFFSET_Y: f32 = 1.5;

/// Publishes the locked target point when the first-person aim plugin is selected.
/// Without that plugin, preserves the legacy target-facing angle owner.
pub fn camera_polish_system(
    time: Res<Time>,
    mut aim_target: Option<ResMut<kuluu_render::first_person_aim::FirstPersonAimTarget>>,
    anchor: Option<Res<kuluu_render::lock_target_anchor::LockTargetAnchor>>,
    mode: Res<InputMode>,
    camera_mode: Res<CameraMode>,
    lock_on: Res<LockOn>,
    mut chase: ResMut<ChaseCamera>,
    self_q: Query<
        (
            &Transform,
            Option<&kuluu_render::scene::StandingCameraLocator>,
        ),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
    target_q: Query<
        (
            &WorldEntity,
            &Transform,
            Option<&kuluu_render::components::ActorVisualPosition>,
        ),
        Without<OperatorCamera>,
    >,
) {
    if let Some(target) = aim_target.as_deref_mut() {
        target.0 = None;
    }
    if !mode.at_base() || !matches!(*camera_mode, CameraMode::FirstPerson) {
        return;
    }
    let Some(target_id) = lock_on.target_id else {
        return;
    };
    let Ok((self_t, locator)) = self_q.single() else {
        return;
    };
    let mut target_pos: Option<Vec3> = None;
    for (we, t, visual) in target_q.iter() {
        if we.id == target_id {
            target_pos = Some(visual.map_or(t.translation, |position| position.0));
            break;
        }
    }
    let Some(target_pos) = target_pos else {
        return;
    };

    let eye = kuluu_render::camera::first_person_eye(self_t, locator, 0.0);
    let rise = anchor
        .and_then(|anchor| anchor.rise_for(target_id))
        .unwrap_or(TARGET_HEAD_OFFSET_Y);
    let head = target_pos + Vec3::Y * rise;
    if let Some(target) = aim_target.as_deref_mut() {
        target.0 = Some(head);
        return;
    }
    let to_head = head - eye;

    let horiz = (to_head.x * to_head.x + to_head.z * to_head.z).sqrt();
    if horiz < 1e-4 && to_head.y.abs() < 1e-4 {
        return;
    }

    let desired_pitch = to_head
        .y
        .atan2(horiz)
        .clamp(ChaseCamera::FP_PITCH_MIN, ChaseCamera::FP_PITCH_MAX);
    let max_step = FP_LOCK_PITCH_RATE * time.delta_secs();
    let diff = desired_pitch - chase.pitch;
    let step = diff.clamp(-max_step, max_step);
    chase.pitch += step;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::KeyBind;
    use kuluu_snapshot::{Entity as WireEntity, EntityKind, Vec3 as WireVec3};

    /// Offsets of the run direction from the camera forward, with the outcome each key had in the
    /// reference (docs/movement-autorun-reverse-steer-observations-20261223.json). Positive
    /// offsets are toward the left key's side.
    #[test]
    fn a_steer_key_against_a_turned_auto_run_ends_it() {
        let ends = |offset_degrees: f32, input: f32| {
            let camera = 0.4_f32;
            steer_key_ends_autorun(camera + offset_degrees.to_radians(), camera, input)
        };
        // Left turn, then the right key.
        assert!(ends(73.0, -1.0));
        assert!(ends(163.0, -1.0));
        assert!(!ends(69.0, -1.0));
        assert!(!ends(23.0, -1.0));
        // The same key again, and the mirrored cases.
        assert!(!ends(136.0, 1.0));
        assert!(ends(-174.0, 1.0));
        assert!(ends(-163.0, 1.0));
        assert!(!ends(-56.0, 1.0));
        // A held key that carries the run past straight back ends it.
        assert!(ends(185.0, 1.0));
        assert!(!ends(175.0, 1.0));
        assert!(!ends(163.0, 0.0));
    }

    #[test]
    fn autorun_steer_turns_at_the_full_rate_from_the_press_to_the_release() {
        let dt = 1.0 / RETAIL_MOVE_TICKS_PER_SEC;
        assert_eq!(advance_autorun_steer(None, 1.0, 0.0, 0.0, dt), None);
        let first = advance_autorun_steer(None, 1.0, 1.0, 0.0, dt).unwrap();
        assert!(((first - 1.0) - ROTATE_KEY_RATE_RAD_PER_SEC * dt).abs() < 1e-6);
        let mut steer = Some(first);
        for _ in 1..60 {
            steer = advance_autorun_steer(steer, 1.0, 1.0, 0.0, dt);
        }
        let turned = (steer.unwrap() - 1.0).to_degrees();
        assert!((turned - 120.0).abs() < 0.1, "turned {turned}");
        assert_eq!(advance_autorun_steer(steer, 2.0, 0.0, 0.0, dt), steer);
    }

    #[test]
    fn a_seed_above_its_floor_lands_on_it_and_the_rig_seats_on_the_seed() {
        let (mut app, mut commands) = movement_app();
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.pos.z = -2.25;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.insert_resource(zone_slab_collision(0.0, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.world_mut().resource_mut::<ChaseCamera>().awaiting_floor = true;
        app.update();
        assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.z, 0.0);
        assert!(!app.world().resource::<ChaseCamera>().awaiting_floor);
        let sent =
            std::iter::from_fn(|| commands.try_recv().ok()).find_map(|command| match command {
                AgentCommand::Move { z, .. } => Some(z),
                _ => None,
            });
        assert_eq!(sent, Some(0.0));
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 2.25);

        // The server repeats the placement on the floor the body landed on: the seat stays.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .z = 0.0;
        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .initialized = false;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 2.25);

        // A new placement elsewhere drops it.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x += 1.0;
        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .initialized = false;
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 0.0);
    }

    /// An arrival inside a zone-line box starts on the floor, and a placement inside the zone at the
    /// same point does not (docs/charts/zone-arrival-floor.md).
    #[test]
    fn a_zone_in_seed_inside_a_zone_line_box_seats_the_rig_on_the_floor() {
        use ffxi_dat::zone_interaction::{ZoneInteraction, RECT_CLASS_HIT_CHECKED};
        const SEED_Z: f32 = -2.25;
        let (mut app, _commands) = movement_app();
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.pos.z = SEED_Z;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        let mut block = zone_slab_collision(0.0, file_id)
            .block(kuluu_render::dat_mzb::ZONE_SLOT_MAIN)
            .clone();
        block.zone_line_boxes = vec![ZoneInteraction {
            position: [0.0, SEED_Z, 0.0],
            rect_class: RECT_CLASS_HIT_CHECKED,
            orientation: [0.0; 3],
            size: [2.0, 7.0, 12.0],
            source_id: ffxi_dat::datid::DatId(*b"z2t3"),
            dest_id: None,
            param: 0,
            terrain_flags: 0,
            map_id: 0,
            elevator_bottom_y: 0.0,
            elevator_top_y: 0.0,
        }];
        app.insert_resource(kuluu_render::dat_mzb::MzbCollisionGeometry::from_block(
            block,
        ));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.update();
        assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.z, 0.0);
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(chase.seat_rise, 0.0);
        assert!(chase.snap_to_anchor);

        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, SEED_Z), 0));
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, -SEED_Z);
    }

    /// Rala Waterways `!pos -267 -5 -380 258` (docs/charts/camera-ceiling-collision.md): the seed
    /// lies 0.767 under the floor. A repeated zone-in seats the rig on that seed again.
    #[test]
    fn a_zone_in_seed_under_its_floor_keeps_the_rig_on_the_seed() {
        const UNDER: f32 = 0.767;
        let (mut app, _commands) = movement_app();
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.pos.z = UNDER;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.insert_resource(zone_slab_collision(0.0, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.update();
        assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.z, 0.0);
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, -UNDER);

        // A placement inside the zone seats on the sent height too.
        app.world_mut().resource_mut::<ChaseCamera>().seat_rise = 0.0;
        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, UNDER), 0));
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert!(chase.snap_in_zone);
        assert_eq!(chase.seat_rise, -UNDER);
    }

    /// A floor farther below the seed than `GROUND_SEED_FAR_DOWN_REACH` (64.85) does not
    /// catch it. The reference bound is the Zeruhn scan; the Gustaberg plateau case is
    /// the same floorless outcome with the floor above.
    const FLOORLESS_SLAB_BELOW_SEED: f32 = 66.0;

    #[test]
    fn floorless_placement_holds_height_and_ignores_travel() {
        let (mut app, mut commands) = movement_app();
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.pos.z = 0.0;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.insert_resource(zone_slab_collision(-FLOORLESS_SLAB_BELOW_SEED, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        for _ in 0..5 {
            app.update();
        }
        let prediction = app.world().resource::<LocalPlayerPrediction>();
        assert_eq!(prediction.pos.z, 0.0);
        assert_eq!(prediction.pos.x, 0.0);
        let falls = std::iter::from_fn(|| commands.try_recv().ok())
            .any(|command| matches!(command, AgentCommand::Move { z, .. } if z != 0.0));
        assert!(!falls);
    }

    /// Gustaberg 106 at `!pos -290 102 380 106`: the only floor is a plateau 62.5 yalms
    /// past the seed's up reach.
    /// The session echoes each Move and ground correction into the snapshot, as live. The height
    /// must not move through a long idle and a held step once the zone has loaded.
    #[test]
    fn floorless_hold_under_a_far_plateau_survives_ground_recovery() {
        const PLATEAU_BEVY_Y: f32 = 62.5;
        let (mut app, mut commands) = movement_app();
        app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64))
            .add_systems(
                Update,
                recover_self_ground_system.after(dispatch_movement_system),
            );
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.speed = kuluu_session::state::BASE_PACKET_SPEED;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.insert_resource(zone_slab_collision(PLATEAU_BEVY_Y, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        let mut tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
            app.update();
            while let Ok(command) = commands.try_recv() {
                let (x, y, z) = match command {
                    AgentCommand::Move { x, y, z, .. }
                    | AgentCommand::GroundCorrection { x, y, z, .. } => (x, y, z),
                    _ => continue,
                };
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.self_pos.pos = WireVec3 { x, y, z };
            }
            app.world().resource::<SceneState>().snapshot.self_pos.pos
        };
        let idle_ticks = (5.0 * RETAIL_MOVE_TICKS_PER_SEC) as usize;
        for _ in 0..idle_ticks {
            let pos = tick(&mut app);
            assert_eq!((pos.x, pos.y, pos.z), (0.0, 0.0, 0.0));
        }
        assert!(app.world().resource::<DispatchLocals>().floorless_hold);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        for _ in 0..RETAIL_MOVE_TICKS_PER_SEC as usize {
            let pos = tick(&mut app);
            assert_eq!((pos.x, pos.y, pos.z), (0.0, 0.0, 0.0));
        }
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos,
            Vec3::ZERO
        );
    }

    /// Chocobo Circuit 70 at `!pos -319.4 0 -527 70`: an NPC event ended over a column with no
    /// floor in reach and the player fell for good. The reference stays at the placement
    /// (kuluu-next-f6s0.27.19.3).
    #[test]
    fn floorless_hold_survives_an_event_that_ends_in_place() {
        const PLATEAU_BEVY_Y: f32 = 62.5;
        let (mut app, mut commands) = movement_app();
        app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64))
            .add_systems(
                Update,
                recover_self_ground_system.after(dispatch_movement_system),
            );
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.speed = kuluu_session::state::BASE_PACKET_SPEED;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.insert_resource(zone_slab_collision(PLATEAU_BEVY_Y, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        let mut tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
            app.update();
            while let Ok(command) = commands.try_recv() {
                let (x, y, z) = match command {
                    AgentCommand::Move { x, y, z, .. }
                    | AgentCommand::GroundCorrection { x, y, z, .. } => (x, y, z),
                    _ => continue,
                };
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.self_pos.pos = WireVec3 { x, y, z };
            }
            app.world().resource::<SceneState>().snapshot.self_pos.pos
        };
        let per_sec = RETAIL_MOVE_TICKS_PER_SEC as usize;
        for _ in 0..per_sec * 2 {
            tick(&mut app);
        }
        assert!(app.world().resource::<DispatchLocals>().floorless_hold);
        app.insert_resource(InputMode::Dialog(kuluu_render::DialogCursor::default()));
        for _ in 0..per_sec {
            tick(&mut app);
        }
        app.insert_resource(InputMode::World);
        for _ in 0..per_sec * 5 {
            let pos = tick(&mut app);
            assert_eq!((pos.x, pos.y, pos.z), (0.0, 0.0, 0.0));
        }
        assert!(app.world().resource::<DispatchLocals>().floorless_hold);
    }

    #[test]
    fn a_new_self_render_pos_starts_at_the_prediction() {
        let mut app = App::new();
        app.insert_resource(LocalPlayerPrediction {
            pos: Vec3::new(1.0, 2.0, 0.0),
            initialized: true,
            ..Default::default()
        })
        .add_systems(Update, seed_self_render_pos_system);
        let seed = kuluu_render::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: 1.0,
            y: 2.0,
            z: -2.25,
        });
        let me = app
            .world_mut()
            .spawn((
                IsSelf,
                Transform::from_translation(seed),
                kuluu_render::PrevRenderPos(seed),
                kuluu_render::CurrRenderPos(seed),
            ))
            .id();
        app.update();
        let floor = kuluu_render::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        });
        let world = app.world();
        assert_eq!(world.get::<Transform>(me).unwrap().translation, floor);
        assert_eq!(
            world.get::<kuluu_render::PrevRenderPos>(me).unwrap().0,
            floor
        );
        assert_eq!(
            world.get::<kuluu_render::CurrRenderPos>(me).unwrap().0,
            floor
        );
    }

    #[test]
    fn a_teleported_prediction_moves_the_body_without_a_lerp() {
        let mut app = App::new();
        app.insert_resource(LocalPlayerPrediction {
            pos: Vec3::new(1.0, 2.0, 0.0),
            initialized: true,
            teleported: true,
            ..Default::default()
        })
        .add_systems(Update, apply_self_prediction_system);
        let seed = Vec3::new(1.0, 2.25, -2.0);
        let me = app
            .world_mut()
            .spawn((
                IsSelf,
                kuluu_render::PrevRenderPos(seed),
                kuluu_render::CurrRenderPos(seed),
            ))
            .id();
        app.update();
        let floor = kuluu_render::ffxi_to_bevy(kuluu_snapshot::Vec3 {
            x: 1.0,
            y: 2.0,
            z: 0.0,
        });
        let world = app.world();
        assert_eq!(
            world.get::<kuluu_render::PrevRenderPos>(me).unwrap().0,
            floor
        );
        assert_eq!(
            world.get::<kuluu_render::CurrRenderPos>(me).unwrap().0,
            floor
        );
        assert!(!world.resource::<LocalPlayerPrediction>().teleported);
    }

    /// A GM reposition of 1.5 yalms moved the reference player. The distance
    /// test alone left the native prediction at the old place.
    #[test]
    fn a_small_server_reposition_restarts_the_prediction() {
        let (mut app, _commands) = movement_app();
        app.init_resource::<kuluu_render::snapshot::EventLog>();
        app.add_systems(
            Update,
            note_server_reposition_system.before(dispatch_movement_system),
        );
        app.update();
        assert!(app.world().resource::<LocalPlayerPrediction>().initialized);
        assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.x, 0.0);

        const SMALL_MOVE: f32 = 1.5;
        const PLACED_HEADING: u8 = 64;
        const { assert!(SMALL_MOVE < PREDICTION_RESYNC_YALMS) };
        app.world_mut()
            .resource_mut::<kuluu_render::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::SelfRepositioned {
                pos: kuluu_snapshot::Vec3 {
                    x: SMALL_MOVE,
                    y: 0.0,
                    z: 0.0,
                },
                heading: PLACED_HEADING,
                reseat_camera: true,
            });
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().yaw,
            kuluu_render::yaw_for_server_heading(PLACED_HEADING)
        );
        let prediction = app.world().resource::<LocalPlayerPrediction>();
        assert_eq!(prediction.pos.x, SMALL_MOVE);
        assert!(prediction.teleported);
        assert!(app.world().resource::<ChaseCamera>().snap_to_anchor);
        assert!(app.world().resource::<ChaseCamera>().snap_in_zone);
    }

    /// The session drops a plain move while a server reposition runs, so the floor under a
    /// warp into the air has to reach it as a height correction.
    #[test]
    fn a_warp_into_the_air_reports_the_floor_as_a_height_correction() {
        const SEED_Z: f32 = -2.0;
        const FLOOR_Z: f32 = 0.0;
        const ZONE: u16 = 100;
        let (mut app, mut commands) = movement_app();
        let file_id = {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.zone_id = Some(ZONE);
            kuluu_render::snapshot::effective_zone_file_id(&state.snapshot)
        };
        app.insert_resource(zone_slab_collision(-FLOOR_Z, file_id));
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.update();
        while commands.try_recv().is_ok() {}
        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, SEED_Z), 0));
        app.update();
        let sent: Vec<_> = std::iter::from_fn(|| commands.try_recv().ok()).collect();
        assert!(
            sent.iter().any(|command| matches!(
                command,
                AgentCommand::GroundCorrection { zone_id: ZONE, self_id: 1, z, .. }
                    if (z - FLOOR_Z).abs() < 1e-3
            )),
            "no height correction in {sent:?}"
        );
    }

    /// The login seats the near eye in a Mog House; a same-zone reposition there seats the
    /// resting one, as in the Feretory and outside a room.
    #[test]
    fn a_reposition_inside_a_room_seats_the_resting_camera() {
        let mog_house = kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        };
        for (myroom, room_login) in [(Some(mog_house), true), (None, true), (None, false)] {
            let (mut app, _commands) = movement_app();
            app.init_resource::<kuluu_render::snapshot::EventLog>();
            app.add_systems(
                Update,
                note_server_reposition_system.before(dispatch_movement_system),
            );
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.myroom = myroom;
                state.snapshot.room_login = room_login;
            }
            app.update();
            {
                let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
                (chase.distance, chase.pitch) = ChaseCamera::zone_in_seat(true);
            }
            app.world_mut()
                .resource_mut::<kuluu_render::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::SelfRepositioned {
                    pos: kuluu_snapshot::Vec3 {
                        x: 1.5,
                        y: 0.0,
                        z: 0.0,
                    },
                    heading: 64,
                    reseat_camera: true,
                });
            app.update();
            let chase = app.world().resource::<ChaseCamera>();
            assert_eq!(chase.distance, 4.0, "{myroom:?} {room_login}");
            assert!(
                (chase.distance * chase.pitch.tan() - 1.5).abs() < 1e-5,
                "{myroom:?} {room_login}"
            );
        }
    }

    /// s2c 0x05B through the decoder and the viewer translation: every placing mode moves the
    /// player, and POP and MATERIALIZE leave the chase camera where it was.
    #[test]
    fn a_pop_or_materialize_position_keeps_the_chase_camera() {
        const PLACED_X: f32 = 1.5;
        const HEADING: u8 = 64;
        const POSE: (f32, f32, f32) = (1.0, 0.25, 7.0);
        for (mode, reseats) in [(0u8, true), (3, false), (5, true), (6, false)] {
            let (mut app, _commands) = movement_app();
            app.init_resource::<kuluu_render::snapshot::EventLog>();
            app.add_systems(
                Update,
                note_server_reposition_system.before(dispatch_movement_system),
            );
            app.update();
            {
                let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
                (chase.yaw, chase.pitch, chase.distance) = POSE;
                chase.snap_to_anchor = false;
                chase.snap_in_zone = false;
            }

            let mut body = [0u8; 24];
            body[0..4].copy_from_slice(&PLACED_X.to_le_bytes());
            body[18] = mode;
            body[19] = HEADING;
            let packet = ffxi_proto::decode::ForcedMove::decode(&body).expect("decode");
            let event = kuluu_session::wire_translate::event_to_viewer_event(
                kuluu_session::state::AgentEvent::ForcedMove {
                    mode: packet.raw_mode,
                    target: kuluu_session::state::Position {
                        pos: kuluu_session::state::Vec3 {
                            x: packet.x,
                            y: packet.y,
                            z: packet.z,
                        },
                        heading: packet.heading,
                        ..Default::default()
                    },
                    duration_ms: 1000,
                },
            )
            .expect("a viewer event");
            app.world_mut()
                .resource_mut::<kuluu_render::snapshot::EventLog>()
                .push(event);
            app.update();

            let prediction = app.world().resource::<LocalPlayerPrediction>();
            assert_eq!(prediction.pos.x, PLACED_X, "mode {mode}");
            assert!(prediction.teleported, "mode {mode}");
            let chase = app.world().resource::<ChaseCamera>();
            if reseats {
                assert_eq!(
                    chase.yaw,
                    kuluu_render::yaw_for_server_heading(HEADING),
                    "mode {mode}"
                );
                assert_eq!(
                    (chase.distance, chase.pitch),
                    ChaseCamera::zone_in_seat(false),
                    "mode {mode}"
                );
                assert!(chase.snap_to_anchor, "mode {mode}");
            } else {
                assert_eq!(
                    (chase.yaw, chase.pitch, chase.distance),
                    POSE,
                    "mode {mode}"
                );
                assert!(!chase.snap_to_anchor, "mode {mode}");
            }
        }
    }

    fn movement_app() -> (App, mpsc::Receiver<AgentCommand>) {
        movement_app_with_schedule(Update)
    }

    fn movement_app_with_schedule(
        schedule: impl bevy::ecs::schedule::ScheduleLabel,
    ) -> (App, mpsc::Receiver<AgentCommand>) {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel(32);
        app.add_plugins(MinimalPlugins)
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(kuluu_render::keybinds::Preset::Compact2.bindings())
            .init_resource::<SceneState>()
            .insert_resource(CommandTx(tx))
            .init_resource::<InputMode>()
            .init_resource::<CameraMode>()
            .init_resource::<LockOn>()
            .init_resource::<AutoRun>()
            .init_resource::<ChaseCamera>()
            .init_resource::<HeadingTurnAccum>()
            .init_resource::<DispatchLocals>()
            .init_resource::<crate::view_native::walker::terrain_policy::TerrainPolicy>()
            .init_resource::<LocalPlayerPrediction>()
            .init_resource::<kuluu_render::dat_mzb::MzbCollisionGeometry>()
            .init_resource::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render::dat_mzb::LoadMzbInFlight>()
            .init_resource::<kuluu_render::ViewFov>()
            .init_resource::<kuluu_render::WheelZoom>()
            .init_resource::<super::super::walker::obstacles::ObstacleSet>()
            .init_resource::<kuluu_render::elevators::ZoneElevators>()
            .init_resource::<kuluu_render::hud::HudPanels>()
            .init_resource::<kuluu_render::minimap::input::MinimapHoverGate>()
            .init_resource::<kuluu_render::MousePointer>()
            .init_resource::<super::super::gamepad_input::PadStickIntent>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::combat_stance::SelfMoveIntent>()
            .init_resource::<kuluu_render::scene::TrackedEntities>()
            .init_resource::<kuluu_render::ffxi_actor_render::SelfKnockback>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::rotation_drives::SelfAuthoredHeading>()
            .init_resource::<super::super::walker::debug::FieldDebug>()
            .add_systems(
                schedule,
                (dispatch_movement_system, engage_locks_target_system),
            );
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.entities.push(ent(1, 0.0, 0.0));
        (app, rx)
    }
    /// A movement key held against the stand-up is published for the pose owner, which holds the
    /// stand-up pose until movement starts
    /// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `stand_up_by_movement_key`).
    #[test]
    fn a_movement_key_held_against_the_stand_up_is_published() {
        use kuluu_render::combat_stance::{RestExit, RestStance};
        let (mut app, _commands) = movement_app();
        app.world_mut().resource_mut::<RestStance>().exit = RestExit::Playing;
        app.update();
        assert!(!app.world().resource::<RestStance>().move_waiting);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        assert!(app.world().resource::<RestStance>().move_waiting);

        app.world_mut().resource_mut::<RestStance>().exit = RestExit::Idle;
        app.update();
        assert!(!app.world().resource::<RestStance>().move_waiting);
    }

    /// An item finish's movement lock holds a user who keeps a movement key down
    /// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `item_use_move_during_ready_pose`).
    #[test]
    fn an_item_finish_movement_lock_stops_a_held_run() {
        use ffxi_dat::scheduler::{Scheduler, SchedulerStage, StageKind, TimedStage};
        use kuluu_render::frame_clock::ROUTINE_FPS;
        use kuluu_render::routine_timeline::{ActiveScheduler, ActiveSchedulers, RoutineLookup};
        let stage = |kind: StageKind, raw_type: u8, stage_words: u8, frames: i16| TimedStage {
            frame: 0,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                kind,
                raw_type,
                stage_words,
                delay_frames: frames,
                duration_frames: frames,
                id: [0; 4],
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                model_transform: None,
                follow_points: None,
                screen_color: None,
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
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                animation_mode: None,
                hand: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        };
        let schedulers = vec![Scheduler {
            name: *b"main",
            stages: vec![
                stage(StageKind::MovementLock, 0x2E, 4, 60),
                stage(StageKind::Unknown, 0x00, 2, 0),
            ],
        }];
        let mut active =
            ActiveScheduler::item_completion(&RoutineLookup::new().with_dat(&schedulers))
                .expect("item graph");
        active.tick_tasks(1.0 / ROUTINE_FPS);

        let (mut app, _commands) = movement_app();
        let user = app.world_mut().spawn(ActiveSchedulers::one(active)).id();
        app.world_mut()
            .resource_mut::<kuluu_render::scene::TrackedEntities>()
            .by_id
            .insert(1, user);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        assert!(
            !app.world()
                .resource::<kuluu_render::combat_stance::SelfMoveIntent>()
                .moving
        );

        app.world_mut()
            .entity_mut(user)
            .remove::<ActiveSchedulers>();
        app.update();
        assert!(
            app.world()
                .resource::<kuluu_render::combat_stance::SelfMoveIntent>()
                .moving
        );
    }

    #[test]
    fn selected_aim_owner_receives_target_without_legacy_angle_writes() {
        use kuluu_render::first_person_aim::FirstPersonAimTarget;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<InputMode>()
            .insert_resource(CameraMode::FirstPerson)
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<LockOn>()
            .init_resource::<ChaseCamera>()
            .init_resource::<FirstPersonAimTarget>()
            .add_systems(Update, camera_polish_system);
        app.world_mut().spawn((IsSelf, Transform::IDENTITY));
        let target = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 7,
                    act_index: 7,
                    kind: EntityKind::Mob,
                },
                Transform::from_xyz(4.0, 0.0, -4.0),
            ))
            .id();
        app.world_mut().resource_mut::<LockOn>().target_id = Some(7);
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        let pitch = app.world().resource::<ChaseCamera>().pitch;
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<FirstPersonAimTarget>().0,
            Some(Vec3::new(4.0, TARGET_HEAD_OFFSET_Y, -4.0))
        );
        assert_eq!(app.world().resource::<ChaseCamera>().yaw, yaw);
        assert_eq!(app.world().resource::<ChaseCamera>().pitch, pitch);
        app.world_mut()
            .entity_mut(target)
            .insert(kuluu_render::components::ActorVisualPosition(Vec3::new(
                4.5, 0.0, -4.2,
            )));
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<FirstPersonAimTarget>().0,
            Some(Vec3::new(4.5, TARGET_HEAD_OFFSET_Y, -4.2))
        );
        assert_eq!(
            app.world().get::<Transform>(target).unwrap().translation,
            Vec3::new(4.0, 0.0, -4.0)
        );
        app.world_mut()
            .entity_mut(target)
            .remove::<kuluu_render::components::ActorVisualPosition>();
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<FirstPersonAimTarget>().0,
            Some(Vec3::new(4.0, TARGET_HEAD_OFFSET_Y, -4.0))
        );
        app.world_mut().despawn(target);
        app.world_mut().run_schedule(Update);
        assert_eq!(app.world().resource::<FirstPersonAimTarget>().0, None);
    }

    #[test]
    fn the_first_person_lock_aim_works_under_the_engaged_list_alone() {
        use crate::view_native::text_input::world_commands::fixture::engaged_list;
        use kuluu_render::first_person_aim::FirstPersonAimTarget;
        for (mode, aims) in [
            (engaged_list(), true),
            (InputMode::Menu(MenuStack::root()), false),
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .insert_resource(mode)
                .insert_resource(CameraMode::FirstPerson)
                .init_resource::<LockOn>()
                .init_resource::<ChaseCamera>()
                .init_resource::<FirstPersonAimTarget>()
                .add_systems(Update, camera_polish_system);
            app.world_mut().spawn((IsSelf, Transform::IDENTITY));
            app.world_mut().spawn((
                WorldEntity {
                    id: 7,
                    act_index: 7,
                    kind: EntityKind::Mob,
                },
                Transform::from_xyz(4.0, 0.0, -4.0),
            ));
            app.world_mut().resource_mut::<LockOn>().target_id = Some(7);
            app.world_mut().run_schedule(Update);
            assert_eq!(
                app.world().resource::<FirstPersonAimTarget>().0.is_some(),
                aims
            );
        }
    }

    /// The engaged Commands list is up for a whole fight. The world controls work under it; the
    /// target keys, the chat key and the menu key stay with the list.
    #[test]
    fn world_controls_work_under_the_engaged_list_and_target_keys_do_not() {
        use crate::view_native::engage::{AttackKeyPressed, CheckKeyPressed, CommandKeyPressed};
        use crate::view_native::target_selection::plugin::tests::input_app;
        use crate::view_native::text_input::text_tokens::tests::named_entity;
        use crate::view_native::text_input::world_commands::fixture::{engaged_list, MOB, SELF};
        use kuluu_render::combat_stance::WalkMode;

        fn press(app: &mut App, keys: &[KeyCode]) {
            {
                let mut held = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                held.reset_all();
                for key in keys {
                    held.press(*key);
                }
            }
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
        fn sent<M: Message>(app: &App) -> usize {
            app.world()
                .resource::<Messages<M>>()
                .iter_current_update_messages()
                .count()
        }

        let mut app = input_app(true);
        app.add_message::<AttackKeyPressed>()
            .add_message::<CheckKeyPressed>()
            .add_message::<CommandKeyPressed>()
            .insert_resource(Bindings::from_pairs(
                [
                    (Action::MoveForward, KeyCode::KeyW),
                    (Action::ToggleAutorun, KeyCode::KeyR),
                    (Action::ToggleWalk, KeyCode::KeyZ),
                    (Action::ChordAttack, KeyCode::KeyA),
                    (Action::ChordCheck, KeyCode::KeyC),
                    (Action::ChordRangedAttack, KeyCode::KeyG),
                    (Action::ChordCallForHelp, KeyCode::KeyH),
                    (Action::TogglePassiveCursor, KeyCode::Insert),
                    (Action::OpenChatCommand, KeyCode::Slash),
                    (Action::OpenMenu, KeyCode::Minus),
                    (Action::TargetSelf, KeyCode::F1),
                    (Action::ClearTarget, KeyCode::Escape),
                ]
                .map(|(action, key)| (action, KeyBind::new(key))),
            ));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(SELF);
            scene.snapshot.entities = vec![named_entity(SELF, "Me"), named_entity(MOB, "Mob")];
        }
        app.world_mut().resource_mut::<Target>().id = Some(MOB);
        app.insert_resource(engaged_list());

        press(&mut app, &[KeyCode::KeyW, KeyCode::KeyR]);
        assert!(app.world().resource::<AutoRun>().phantom_forward);
        press(&mut app, &[KeyCode::KeyR]);
        assert!(!app.world().resource::<AutoRun>().phantom_forward);
        press(&mut app, &[KeyCode::KeyZ]);
        assert!(app.world().resource::<WalkMode>().walking);
        press(&mut app, &[KeyCode::KeyA]);
        assert_eq!(sent::<AttackKeyPressed>(&app), 1);
        press(&mut app, &[KeyCode::KeyC]);
        assert_eq!(sent::<CheckKeyPressed>(&app), 1);
        for key in [KeyCode::KeyG, KeyCode::KeyH] {
            press(&mut app, &[key]);
            assert_eq!(sent::<CommandKeyPressed>(&app), 1, "{key:?}");
        }
        for key in [KeyCode::F1, KeyCode::Escape, KeyCode::Slash, KeyCode::Minus] {
            press(&mut app, &[key]);
            assert_eq!(app.world().resource::<Target>().id, Some(MOB), "{key:?}");
            assert!(app.world().resource::<InputMode>().at_base(), "{key:?}");
        }

        // The log takes the keys over the list alone and over the main menu on it.
        for over_main_menu in [false, true] {
            if over_main_menu {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("the list is open");
                };
                stack.push(MenuKind::Root);
            }
            for focused in [true, false] {
                press(&mut app, &[KeyCode::Insert]);
                assert_eq!(
                    app.world()
                        .resource::<InputMode>()
                        .passive_cursor()
                        .is_some(),
                    focused
                );
                let walking = app.world().resource::<WalkMode>().walking;
                press(&mut app, &[KeyCode::KeyZ]);
                assert_eq!(
                    app.world().resource::<WalkMode>().walking != walking,
                    !focused && !over_main_menu,
                    "only the list with the keys leaves the walk key to the world"
                );
            }
        }
    }

    #[test]
    fn first_person_turn_accumulates_before_snapshot_feedback() {
        let (mut app, mut commands) = movement_app_with_schedule(FixedUpdate);
        app.insert_resource(CameraMode::FirstPerson)
            .insert_resource(Bindings::from_pairs([(
                Action::TurnLeft,
                KeyBind::new(KeyCode::KeyA),
            )]))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(1.0 / 30.0),
            ));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyA);
        let mut headings = Vec::new();
        for _ in 0..8 {
            app.update();
            while let Ok(command) = commands.try_recv() {
                if let AgentCommand::Move { heading, .. } = command {
                    headings.push(heading);
                }
            }
        }
        assert!(
            headings.len() >= 4,
            "turn must emit multiple movement ticks"
        );
        let total = (headings.last().copied().unwrap() as i8).unsigned_abs();
        assert!(total >= 8, "turns were lost before feedback: {headings:?}");
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyA);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyA);
        app.update();
        let resumed = std::iter::from_fn(|| commands.try_recv().ok())
            .filter_map(|command| match command {
                AgentCommand::Move { heading, .. } => Some(heading),
                _ => None,
            })
            .last()
            .unwrap();
        assert!(
            (60..64).contains(&resumed),
            "release must reseed facing: {resumed}"
        );
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .advance_by(Duration::from_secs(1));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 128;
        app.update();
        let after_gap = std::iter::from_fn(|| commands.try_recv().ok())
            .filter_map(|command| match command {
                AgentCommand::Move { heading, .. } => Some(heading),
                _ => None,
            })
            .last()
            .unwrap();
        assert!(
            (122..128).contains(&after_gap),
            "skipped ticks must reseed facing: {after_gap}"
        );
    }

    #[test]
    fn wheel_zoom_preserves_fractional_input_across_render_rates() {
        use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
        const RENDER_RATES: [u32; 4] = [30, 60, 120, 240];
        const SCROLL_EVENTS: u32 = 12;
        const SCROLL_DELTA: f32 = 0.25;
        const EPSILON: f32 = 0.001;
        for fps in RENDER_RATES {
            let (mut app, _commands) = movement_app_with_schedule(FixedUpdate);
            app.add_message::<MouseMotion>()
                .add_message::<MouseButtonInput>()
                .add_message::<MouseWheel>()
                .add_message::<CursorMoved>()
                .add_plugins(kuluu_render::MousePlugin);
            app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64));
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f64(1.0 / f64::from(fps)),
            ));
            app.insert_resource(slab_collision(0.0));
            let file_id = {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.zone_id = Some(100);
                kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
            };
            app.world_mut()
                .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
                .file_id = file_id;
            app.update();
            let initial = app.world().resource::<kuluu_render::ViewFov>().focal_length;
            for frame in 0..fps + SCROLL_EVENTS {
                if frame < SCROLL_EVENTS {
                    app.world_mut().write_message(MouseWheel {
                        unit: MouseScrollUnit::Pixel,
                        x: 0.0,
                        y: SCROLL_DELTA,
                        window: Entity::PLACEHOLDER,
                        phase: bevy::input::touch::TouchPhase::Moved,
                    });
                }
                app.update();
            }
            let expected = initial
                + SCROLL_EVENTS as f32
                    * SCROLL_DELTA
                    * kuluu_render::ViewFov::WHEEL_TICKS_PER_NOTCH as f32
                    * kuluu_render::ViewFov::FOCAL_STEP_PER_TICK;
            let actual = app.world().resource::<kuluu_render::ViewFov>().focal_length;
            assert!(
                (actual - expected).abs() < EPSILON,
                "{fps} FPS: {actual} != {expected}"
            );
            assert_eq!(
                app.world()
                    .resource::<kuluu_render::WheelZoom>()
                    .frames_owed(),
                0
            );
        }
    }

    #[test]
    fn movement_waits_for_current_zone_floor_before_sending_positions() {
        let (mut app, mut commands) = movement_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(100);
        for _ in 0..120 {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        assert!(!app.world().resource::<LocalPlayerPrediction>().initialized);
        assert!(commands.try_recv().is_err());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        assert!(!app.world().resource::<LocalPlayerPrediction>().initialized);
        assert!(commands.try_recv().is_err());
    }

    /// Engage lock lifecycle: the goal flipping to Engaged on send does not
    /// lock (the server has not accepted, so its animation byte is still
    /// NONE); the acceptance — the animation byte flipping to ATTACK — fires
    /// the lock; the in-fight H release is not re-applied while the goal
    /// stays Engaged; a re-engage onto a different target moves the lock at
    /// once (the Switch Target commit, with no swing-delay validation); the
    /// goal leaving Engaged keeps the lock while the server still reports
    /// the fight, and the server status leaving ATTACK clears it.
    #[test]
    fn engage_locks_on_server_accept() {
        let (mut app, _rx) = movement_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 2,
            attack_issued: false,
        });
        app.update();
        assert!(
            app.world().resource::<LockOn>().target_id.is_none(),
            "a send-time engage must not lock before the server accepts"
        );

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = ffxi_proto::decode::animation::ATTACK;
        app.update();
        assert_eq!(
            app.world().resource::<LockOn>().target_id,
            Some(2),
            "the server's accepted engage must lock the target"
        );

        app.world_mut().resource_mut::<LockOn>().target_id = None;
        app.update();
        assert!(
            app.world().resource::<LockOn>().target_id.is_none(),
            "the in-fight H release must not be re-applied while the goal stays Engaged"
        );

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 3,
            attack_issued: false,
        });
        app.update();
        assert_eq!(app.world().resource::<LockOn>().target_id, Some(3));

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
        app.update();
        assert_eq!(app.world().resource::<LockOn>().target_id, Some(3));

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = ffxi_proto::decode::animation::NONE;
        app.update();
        assert!(
            app.world().resource::<LockOn>().target_id.is_none(),
            "the server ending the fight must release the lock"
        );

        app.world_mut().resource_mut::<LockOn>().target_id = Some(3);
        app.update();
        assert_eq!(
            app.world().resource::<LockOn>().target_id,
            Some(3),
            "a lock taken outside a fight must stay"
        );
    }

    #[test]
    fn autonomous_movement_tracks_small_snapshot_steps_without_manual_commands() {
        let goals = [
            kuluu_snapshot::ReactorGoal::Following {
                target_id: 2,
                distance: 1.0,
            },
            kuluu_snapshot::ReactorGoal::Pathing {
                x: 3.0,
                y: 0.0,
                z: 0.0,
                waypoints_remaining: 1,
            },
        ];
        for goal in goals {
            let (mut app, mut commands) = movement_app();
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .current_goal = Some(goal);
            for x in [0.0, 0.25, 0.5] {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_pos
                    .pos
                    .x = x;
                app.update();
                assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.x, x);
                assert!(commands.try_recv().is_err());
            }
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
            scene.snapshot.self_pos.pos.x = 0.75;
            app.update();
            assert_eq!(app.world().resource::<LocalPlayerPrediction>().pos.x, 0.75);
        }
    }

    /// Spawns the self actor (world id 1, matching self_char_id) the way the
    /// game lays it out: the render actor on its own root, the tracked wire
    /// entity linked to it through FfxiRenderRoot. The weapon starts mid-draw.
    /// Returns the root, which carries the engage machine.
    fn spawn_drawing_self_actor(app: &mut App) -> Entity {
        let root = app
            .world_mut()
            .spawn(kuluu_render::ffxi_actor_render::render_actor_stub(1))
            .id();
        let wire = app
            .world_mut()
            .spawn(kuluu_render::ffxi_actor_render::FfxiRenderRoot(root))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render::scene::TrackedEntities>()
            .by_id
            .insert(1, wire);
        let mut actor = app.world_mut().entity_mut(root);
        actor
            .get_mut::<kuluu_render::ffxi_actor_render::FfxiRenderActor>()
            .expect("the self actor stub was just spawned")
            .set_engage_for_test(true);
        root
    }

    /// A knockback shove moves the player through the walker on a tick where
    /// the keys are held and the draw hold is on: the lock zeroes the keys, the
    /// shove still lands, and the walker takes it exactly once.
    #[cfg(not(feature = "enhanced-engage-move-lock-off"))]
    #[test]
    fn knockback_shove_moves_the_held_player_once() {
        let mut drive = MoveDrive::new();
        spawn_drawing_self_actor(&mut drive.app);
        let (_, start) = drive.tick();
        drive.press(KeyCode::KeyW);
        {
            let mut kb = drive
                .app
                .world_mut()
                .resource_mut::<kuluu_render::ffxi_actor_render::SelfKnockback>();
            kb.pending = bevy::math::Vec2::new(1.5, 0.0);
            kb.active = true;
        }
        let (_, shoved) = drive.tick();
        assert!(
            (shoved.x - start.x - 1.5).abs() < 0.05 && (shoved.y - start.y).abs() < 0.05,
            "the shove must move the held player by itself: {start:?} -> {shoved:?}"
        );
        let taken = drive
            .app
            .world()
            .resource::<kuluu_render::ffxi_actor_render::SelfKnockback>()
            .pending;
        assert_eq!(
            taken,
            bevy::math::Vec2::ZERO,
            "the walker takes the shove once"
        );
        let (_, held) = drive.tick();
        assert!(
            (held - shoved).length() < 1e-3,
            "with the shove spent and the lock on, W moves nothing: {shoved:?} -> {held:?}"
        );
    }

    /// A crossed zone line holds the player while the request is in flight,
    /// held run key and all, and lets go when the hold ends.
    #[test]
    fn a_zone_line_hold_stops_a_held_run() {
        let mut drive = MoveDrive::new();
        let generation = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .zone_generation;
        let mut hold = kuluu_render::zone_line_hold::ZoneLineHold::default();
        hold.begin(7, generation);
        drive.app.insert_resource(hold);
        drive.press(KeyCode::KeyW);
        let (_, before) = drive.tick();
        let (_, after) = drive.tick();
        assert!(
            (after - before).length() < 1e-3,
            "held: {before:?} -> {after:?}"
        );
        drive
            .app
            .insert_resource(kuluu_render::zone_line_hold::ZoneLineHold::default());
        drive.tick();
        let (_, from) = drive.tick();
        let (_, to) = drive.tick();
        assert!((to - from).length() > 0.01, "released: {from:?} -> {to:?}");
    }

    #[test]
    fn a_mog_house_exit_fade_stops_a_held_run() {
        let mut drive = MoveDrive::new();
        let generation = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .zone_generation;
        let mut hold = kuluu_render::mog_house_exit_hold::MogHouseExitHold::default();
        hold.begin(generation);
        drive.app.insert_resource(hold);
        drive.press(KeyCode::KeyW);
        let (_, before) = drive.tick();
        let (_, after) = drive.tick();
        assert!(
            (after - before).length() < 1e-3,
            "held: {before:?} -> {after:?}"
        );
    }

    /// A refused zone line resets the player turned 180 degrees with the run
    /// key still held. The held run re-aims behind the new facing and walks
    /// away, as the reference does, instead of keeping its latched direction.
    #[test]
    fn a_held_run_follows_a_server_reset_facing() {
        let mut drive = MoveDrive::new();
        drive.press(KeyCode::KeyW);
        let (heading, before) = drive.tick();
        let (_, after) = drive.tick();
        let run = after - before;
        assert!(run.length() > 0.01, "W runs: {before:?} -> {after:?}");
        let reset_heading = heading.wrapping_add(128);
        {
            let mut scene = drive.app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_pos.heading = reset_heading;
        }
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(after.x, after.y, 0.0), reset_heading));
        let (_, placed) = drive.tick();
        let (_, later) = drive.tick();
        let rerun = later - placed;
        assert!(
            rerun.dot(run) < 0.0,
            "the held run turns with the reset: {run:?} then {rerun:?}"
        );
    }

    /// The Map window and each region map page own the direction keys: they pan
    /// the map or move its cursor, and the character stays put until the page
    /// closes. The Region Info list leaves the walk keys live.
    #[test]
    fn an_open_map_page_holds_the_character_until_it_closes() {
        use kuluu_render::hud::conquest_map::CONQUEST_PAGE;
        use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
        use kuluu_render::hud::region_maps::RegionMap;

        let region_info = |page| {
            InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::RegionInfo,
                page,
            }))
        };
        let mut map_screen = MenuStack::root();
        map_screen.push(MenuKind::Map);
        let pages = std::iter::once(InputMode::Menu(map_screen))
            .chain(std::iter::once(region_info(CONQUEST_PAGE)))
            .chain(RegionMap::ALL.map(|map| region_info(map.page())));
        for page in pages {
            for key in [
                KeyCode::Numpad8,
                KeyCode::Numpad2,
                KeyCode::Numpad4,
                KeyCode::Numpad6,
                KeyCode::ArrowUp,
                KeyCode::ArrowDown,
                KeyCode::ArrowLeft,
                KeyCode::ArrowRight,
                KeyCode::KeyW,
            ] {
                let mut drive = MoveDrive::new();
                drive
                    .app
                    .insert_resource(kuluu_render::keybinds::Preset::Standard.bindings());
                drive.app.insert_resource(page.clone());
                drive.press(key);
                let held = drive.run(SETTLE_TICKS);
                assert_eq!(
                    held.last().expect("ticks"),
                    held.first().expect("ticks"),
                    "{key:?} moved the character behind {page:?}"
                );
            }
        }

        for mode in [InputMode::World, region_info(MenuPageId::ROOT)] {
            let mut drive = MoveDrive::new();
            drive
                .app
                .insert_resource(kuluu_render::keybinds::Preset::Standard.bindings());
            drive.app.insert_resource(mode.clone());
            drive.press(KeyCode::Numpad8);
            let free = drive.run(SETTLE_TICKS);
            assert_ne!(
                free.last().expect("ticks").1,
                free.first().expect("ticks").1,
                "numpad8 must walk in {mode:?}"
            );
        }
    }

    /// Runs on auto-run with `stick` held for half a second, which is past the strafe grace. Returns
    /// whether auto-run is still on, the turn in degrees and the speed of the last tick.
    fn autorun_stick_half_second(stick: Vec2) -> (bool, f32, f32) {
        let mut drive = MoveDrive::new();
        drive.engage_autorun();
        drive.run(SETTLE_TICKS);
        let (_, mut at) = drive.tick();
        let (_, to) = drive.tick();
        let start = (to - at).to_angle();
        at = to;
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .movement = stick;
        let ticks = RETAIL_MOVE_TICKS_PER_SEC as usize / 2;
        let mut step = Vec2::ZERO;
        for tick in 0..ticks {
            if tick == ticks / 2 {
                std::thread::sleep(Duration::from_millis(STRAFE_CANCEL_MS + 50));
            }
            let (_, to) = drive.tick();
            step = to - at;
            at = to;
        }
        let turned = wrap_signed_pi(step.to_angle() - start).to_degrees();
        let speed = step.length() * RETAIL_MOVE_TICKS_PER_SEC;
        (drive.autorun_engaged(), turned, speed)
    }

    #[test]
    fn the_stick_steers_an_autorun_and_only_a_backward_push_ends_it() {
        let (_, _, run) = autorun_stick_half_second(Vec2::ZERO);
        for (stick, rate) in [
            (Vec2::X, 120.0),
            (Vec2::NEG_X, 120.0),
            (Vec2::new(0.707, 0.707), 85.0),
            (Vec2::new(0.707, -0.707), 85.0),
            (Vec2::new(0.5, 0.0), 40.0),
            (Vec2::Y, 0.0),
        ] {
            let (kept, turned, speed) = autorun_stick_half_second(stick);
            assert!(kept, "{stick} ended the run");
            assert!(
                (turned.abs() - rate / 2.0).abs() < 4.0,
                "{stick} turned {turned}, want {}",
                rate / 2.0
            );
            assert!((speed - run).abs() < 0.2, "{stick}: {speed} of {run}");
        }
        let turned = |stick| autorun_stick_half_second(stick).1;
        assert!(turned(Vec2::X) * turned(Vec2::NEG_X) < 0.0);
        for stick in [Vec2::NEG_Y, Vec2::new(0.0, -0.4), Vec2::new(0.4, -0.9)] {
            assert!(!autorun_stick_half_second(stick).0, "{stick} kept the run");
        }
    }

    /// Holds a first-person stick for one second while the view stays where it was, as a
    /// trailing or glancing view does. Returns the turn in heading units and the path length.
    fn first_person_stick_second(stick: Vec2) -> (i32, f32) {
        let (_, turn, path) = first_person_second(stick, false);
        (turn, path)
    }

    /// [`first_person_stick_second`], with auto-run on first when `autorun` is set. Also returns
    /// whether auto-run is still on.
    fn first_person_second(stick: Vec2, autorun: bool) -> (bool, i32, f32) {
        let mut drive = MoveDrive::new();
        if autorun {
            drive.engage_autorun();
        }
        drive.app.insert_resource(CameraMode::FirstPerson);
        drive
            .app
            .init_resource::<kuluu_render::first_person_aim::FirstPersonAimInput>();
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .movement = stick;
        let yaw = drive.camera_yaw();
        let (mut heading, mut at) = drive.tick();
        let (mut turn, mut path) = (0, 0.0);
        for _ in 0..RETAIL_MOVE_TICKS_PER_SEC as usize {
            drive.app.world_mut().resource_mut::<ChaseCamera>().yaw = yaw;
            let (next, to) = drive.tick();
            turn += i32::from(next.wrapping_sub(heading) as i8);
            path += to.distance(at);
            (heading, at) = (next, to);
        }
        (drive.autorun_engaged(), turn, path)
    }

    #[test]
    fn the_stick_end_test_has_one_limit_for_each_view() {
        let at = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            Vec2::new(sin, cos)
        };
        for (view, kept, ended) in [
            (AutorunView::ThirdPerson, 145.0, 155.0),
            (AutorunView::FirstPerson, 119.0, 121.0),
            (AutorunView::Locked, 72.0, 73.0),
        ] {
            for side in [1.0, -1.0] {
                assert!(
                    !stick_ends_autorun(view, at(side * kept), Vec2::Y),
                    "{view:?} {kept}"
                );
                assert!(
                    stick_ends_autorun(view, at(side * ended), Vec2::Y),
                    "{view:?} {ended}"
                );
            }
        }
    }

    #[test]
    fn a_first_person_auto_run_turns_at_full_speed_until_the_stick_points_back() {
        let units = |degrees: f32| degrees * 256.0 / 360.0;
        let (kept, _, run) = first_person_second(Vec2::ZERO, true);
        assert!(kept);
        for (stick, degrees) in [
            (Vec2::X, 120.0),
            (Vec2::NEG_X, -120.0),
            (Vec2::new(0.707, 0.707), 85.0),
            (Vec2::new(0.9, -0.4), 110.0),
            (Vec2::new(0.5, 0.0), 40.0),
        ] {
            let (kept, turn, path) = first_person_second(stick, true);
            assert!(kept, "{stick} ended the run");
            assert!(
                (turn as f32 - units(degrees)).abs() <= 2.0,
                "{stick} turned {turn} units"
            );
            assert!((path / run - 1.0).abs() < 0.03, "{stick}: {path} of {run}");
        }
        for stick in [Vec2::new(0.7, -0.7), Vec2::NEG_Y] {
            assert!(!first_person_second(stick, true).0, "{stick} kept the run");
        }
    }

    /// Runs half a second of auto-run locked on a target straight ahead of the camera, with `stick`
    /// held. Returns whether auto-run is still on and the ground moved.
    fn locked_autorun_half_second(stick: Vec2) -> (bool, Vec2) {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(ent(7, 0.0, 40.0));
        drive.app.world_mut().resource_mut::<LockOn>().target_id = Some(7);
        drive.app.world_mut().resource_mut::<ChaseCamera>().yaw = 0.0;
        drive.engage_autorun();
        drive.run(SETTLE_TICKS);
        let (_, from) = drive.tick();
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .movement = stick;
        let mut to = from;
        for _ in 0..RETAIL_MOVE_TICKS_PER_SEC as usize / 2 {
            drive.app.world_mut().resource_mut::<ChaseCamera>().yaw = 0.0;
            (_, to) = drive.tick();
        }
        (drive.autorun_engaged(), to - from)
    }

    #[test]
    fn a_locked_auto_run_takes_no_strafe_and_ends_past_the_side_limit() {
        let (kept, run) = locked_autorun_half_second(Vec2::ZERO);
        assert!(kept && run.y > 1.0, "{run}");
        for stick in [
            Vec2::new(0.707, 0.707),
            Vec2::new(-0.707, 0.707),
            Vec2::new(0.0, 0.5),
        ] {
            let (kept, moved) = locked_autorun_half_second(stick);
            assert!(kept, "{stick} ended the run");
            assert!(moved.distance(run) < 0.2, "{stick}: {moved} against {run}");
        }
        for stick in [Vec2::X, Vec2::NEG_X, Vec2::new(0.707, -0.707), Vec2::NEG_Y] {
            assert!(!locked_autorun_half_second(stick).0, "{stick} kept the run");
        }
    }

    #[test]
    fn a_first_person_diagonal_splits_between_running_and_turning() {
        let units = |degrees: f32| degrees * 256.0 / 360.0;
        let near = |turn: i32, degrees: f32| (turn as f32 - units(degrees)).abs() <= 2.0;
        let (straight, run) = first_person_stick_second(Vec2::Y);
        assert_eq!(straight, 0, "the view steered a straight run");
        let (turn, path) = first_person_stick_second(Vec2::new(0.707, 0.707));
        assert!(near(turn, 85.0), "{turn} units");
        assert!((path / run - 0.707).abs() < 0.03, "{path} of {run}");
        let (left, _) = first_person_stick_second(Vec2::new(-0.707, 0.707));
        assert!(near(left, -85.0), "{left} units");
        let (light, still) = first_person_stick_second(Vec2::new(0.6, 0.0));
        assert!(near(light, 40.0) && still == 0.0, "{light} units, {still}");
        let (full, _) = first_person_stick_second(Vec2::X);
        assert!(near(full, 120.0), "{full} units");
    }

    #[test]
    fn an_open_primer_page_holds_the_character() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .insert_resource(kuluu_render::keybinds::Preset::Standard.bindings());
        let mut page = kuluu_render::hud::help_desk_page::PrimerPageView::default();
        page.show(1, 1);
        drive.app.insert_resource(page);
        drive.press(KeyCode::Numpad8);
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .movement = Vec2::Y;
        let held = drive.run(SETTLE_TICKS);
        assert_eq!(
            held.last().expect("ticks"),
            held.first().expect("ticks"),
            "numpad8 walked behind an open primer page"
        );
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::hud::help_desk_page::PrimerPageView>()
            .close();
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            free.first().expect("ticks").1
        );
    }

    #[test]
    fn an_open_primer_page_holds_the_camera_under_the_right_stick() {
        let mut drive = MoveDrive::new();
        let mut page = kuluu_render::hud::help_desk_page::PrimerPageView::default();
        page.show(1, 1);
        drive.app.insert_resource(page);
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .camera = Vec2::ONE;
        let yaw = drive.camera_yaw();
        drive.run(SETTLE_TICKS);
        assert_eq!(drive.camera_yaw(), yaw, "the camera turned behind the page");
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::hud::help_desk_page::PrimerPageView>()
            .close();
        drive.run(SETTLE_TICKS);
        assert_ne!(drive.camera_yaw(), yaw);
    }

    /// A rider's held keys and auto-run do nothing until its chocobo has left.
    #[test]
    fn a_dismount_holds_the_player_until_the_chocobo_has_left() {
        const SELF_ID: u32 = 1;
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(SELF_ID);
        let mut departures = kuluu_render::mount_departure::MountDepartures::default();
        departures.begin(
            SELF_ID,
            kuluu_snapshot::Mount::Chocobo {
                colour: kuluu_snapshot::ChocoboColour::Yellow,
            },
        );
        drive.app.insert_resource(departures);
        drive.tick();
        drive.engage_autorun();
        drive.press(KeyCode::KeyW);
        let held = drive.run(SETTLE_TICKS);
        assert_eq!(
            held.last().expect("ticks").1,
            held.first().expect("ticks").1,
            "a departing chocobo must hold its rider"
        );
        assert!(!drive.autorun_engaged(), "the hold must end auto-run");

        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::mount_departure::MountDepartures>()
            .cancel(SELF_ID);
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            free.first().expect("ticks").1,
            "the keys must move the player once the departure ends"
        );
    }

    /// [`zone_slab_collision`] at height zero with the contact metadata the reference walker needs:
    /// without it every tick falls back to the smoothed stepper.
    fn zone_slab_contact_collision(
        file_id: Option<u32>,
    ) -> kuluu_render::dat_mzb::MzbCollisionGeometry {
        use kuluu_render::dat_mzb::{
            build_collision_geometry, MzbCollisionGeometry, MzbInstance, MzbSubMesh,
            TerrainContactGrid, TerrainContactPlacement,
        };
        const HALF: f32 = 10.0;
        let sub = MzbSubMesh {
            positions: vec![
                [-HALF, 0.0, -HALF],
                [HALF, 0.0, -HALF],
                [HALF, 0.0, HALF],
                [-HALF, 0.0, HALF],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            tri_terrain: vec![0, 0],
            tri_normal: vec![[0.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            tri_camera_transparent: vec![false, false],
            tri_contact_valid: Vec::new(),
            flags: 0,
        };
        let inst = MzbInstance {
            submesh_idx: 0,
            bevy_transform: bevy::prelude::Transform::IDENTITY,
            water_height_bevy: None,
            lighting: None,
            sub_area_link: 0,
            contact: Some(TerrainContactPlacement {
                source_order_supported: true,
                world_transform: Mat4::IDENTITY,
                normal_transform: Mat3::IDENTITY,
                reverse_winding: false,
                deferred: false,
                object_index: Some(0),
                source_cell: (16, 16),
                vertical_bounds: [-1.0, 1.0],
                grid: TerrainContactGrid {
                    width: 32,
                    depth: 32,
                    extended: false,
                },
                map_number: 0,
                place_code: false,
            }),
        };
        MzbCollisionGeometry::from_block(build_collision_geometry(&[sub], &[inst], file_id))
    }

    /// A forward key held through a knockback adds nothing to it under the reference walker, and
    /// walks again once the lock is off.
    #[test]
    fn a_held_forward_key_adds_nothing_to_a_knockback() {
        use crate::view_native::walker::terrain_policy::TerrainPolicy;
        use kuluu_render::frame_clock::ROUTINE_FPS;
        use kuluu_render::knockback_shove::KnockbackShove;
        const CALL_SECONDS: f32 = 0.037;
        let mut drive = MoveDrive::new();
        let file_id = drive
            .app
            .world()
            .resource::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id;
        drive
            .app
            .insert_resource(zone_slab_contact_collision(file_id))
            .insert_resource(TerrainPolicy::Reference)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f32(CALL_SECONDS),
            ));
        drive.run(SETTLE_TICKS);
        let (_, start) = drive.tick();
        drive.press(KeyCode::KeyW);
        let mut shove = KnockbackShove::new(None, 1, Vec3::ZERO, Vec3::X).expect("a level 1 shove");
        while shove.active() {
            let step = shove.step(None, CALL_SECONDS * ROUTINE_FPS);
            let mut kb = drive
                .app
                .world_mut()
                .resource_mut::<kuluu_render::ffxi_actor_render::SelfKnockback>();
            kb.pending = step.truncate();
            kb.active = true;
            drive.tick();
        }
        drive.release(KeyCode::KeyW);
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::ffxi_actor_render::SelfKnockback>()
            .active = false;
        let settled = drive.run(SETTLE_TICKS).last().expect("ticks").1;
        assert!(
            drive
                .app
                .world()
                .resource::<DispatchLocals>()
                .walker
                .reference
                .active
        );
        assert!(
            (settled - start - Vec2::new(1.41, 0.0)).length() < 0.01,
            "{start:?} -> {settled:?}"
        );
        drive.press(KeyCode::KeyW);
        let walked = drive.run(SETTLE_TICKS).last().expect("ticks").1;
        assert!(
            (walked - settled).length() > 0.5,
            "{settled:?} -> {walked:?}"
        );
    }

    /// A rider walking on a moving deck takes the full stride of every terrain frame, and the
    /// feet stay on the deck (`docs/lift-observations.md`).
    #[test]
    fn walking_a_moving_lift_deck_takes_full_strides() {
        use crate::view_native::walker::terrain_policy::TerrainPolicy;
        use ffxi_dat::zone_interaction::ZoneInteraction;
        use kuluu_render::elevators::{Shaft, ShaftDir, ZoneElevators};
        const SHAFT: [u8; 4] = *b"@6l0";
        const DECK_YPS: f32 = 1.5;
        const WALK_TICKS: usize = 60;
        let tick_secs = 1.0 / RETAIL_MOVE_TICKS_PER_SEC;
        let mut drive = MoveDrive::new();
        let file_id = drive
            .app
            .world()
            .resource::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id;
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: ZoneInteraction {
                position: [0.0, -10.0, 0.0],
                rect_class: 0,
                orientation: [0.0; 3],
                size: [16.0, 40.0, 16.0],
                source_id: ffxi_dat::datid::DatId(SHAFT),
                dest_id: None,
                param: 0,
                terrain_flags: 0,
                map_id: 0,
                elevator_bottom_y: 0.0,
                elevator_top_y: -12.0,
            },
            dir: ShaftDir::default(),
        });
        lifts.set_height(u32::from_le_bytes(SHAFT), 0.0);
        drive
            .app
            .insert_resource(zone_slab_contact_collision(file_id))
            .insert_resource(TerrainPolicy::Reference)
            .insert_resource(lifts)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f32(tick_secs),
            ));
        drive.run(SETTLE_TICKS);
        drive.press(KeyCode::KeyW);
        let mut positions = vec![drive.tick().1];
        let mut deck = 0.0;
        for tick in 0..WALK_TICKS {
            deck -= DECK_YPS * tick_secs;
            drive
                .app
                .world_mut()
                .resource_mut::<ZoneElevators>()
                .set_height(u32::from_le_bytes(SHAFT), deck);
            positions.push(drive.tick().1);
            let z = drive
                .app
                .world()
                .resource::<SceneState>()
                .snapshot
                .self_pos
                .pos
                .z;
            assert!((z - deck).abs() < 1e-4, "tick {tick}: {z} off deck {deck}");
        }
        let strides: Vec<f32> = positions
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .filter(|step| *step > 1e-4)
            .collect();
        // The harness advances the app clock by 1/60 s a tick, so a terrain update spans two ticks
        // and moves its measured 33 ms interval.
        let stride = move_speed_yps(kuluu_session::state::BASE_PACKET_SPEED, false) * 0.033;
        assert!(strides.len() >= WALK_TICKS / 2 - 1, "{strides:?}");
        assert!(
            strides.iter().all(|step| (step - stride).abs() < 1e-3),
            "full stride {stride}: {strides:?}"
        );
    }

    /// The knockback lock alone, no shove, holds the player like the draw does
    /// and releases with the run.
    #[test]
    fn knockback_lock_holds_and_releases() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::ffxi_actor_render::SelfKnockback>()
            .active = true;
        drive.press(KeyCode::KeyW);
        let locked = drive.run(SETTLE_TICKS);
        assert_eq!(
            locked.last().expect("ticks").1,
            locked.first().expect("ticks").1,
            "the knockback lock must hold the player"
        );
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::ffxi_actor_render::SelfKnockback>()
            .active = false;
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            locked.last().expect("ticks").1,
            "the run over, the same key moves"
        );
    }

    /// The gate must reach the actor through the wire entity's root link; a
    /// render actor sitting on the tracked entity itself is not the game's
    /// layout and must not satisfy it.
    #[cfg(not(feature = "enhanced-engage-move-lock-off"))]
    #[test]
    fn hold_resolves_the_actor_through_the_root_link_only() {
        let mut drive = MoveDrive::new();
        let wire = drive
            .app
            .world_mut()
            .spawn(kuluu_render::ffxi_actor_render::render_actor_stub(1))
            .id();
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::scene::TrackedEntities>()
            .by_id
            .insert(1, wire);
        drive
            .app
            .world_mut()
            .entity_mut(wire)
            .get_mut::<kuluu_render::ffxi_actor_render::FfxiRenderActor>()
            .expect("the stub was just spawned")
            .set_engage_for_test(true);
        drive.press(KeyCode::KeyW);
        let ticks = drive.run(SETTLE_TICKS);
        assert_ne!(
            ticks.last().expect("ticks").1,
            ticks.first().expect("ticks").1,
            "an actor on the wire entity is not the self actor; nothing holds"
        );
    }

    #[test]
    fn running_event_holds_the_player_between_frames() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        drive.press(KeyCode::KeyW);
        let held = drive.run(SETTLE_TICKS);
        assert_eq!(
            held.last().expect("ticks").1,
            held.first().expect("ticks").1,
            "the event must hold the player through its waits"
        );
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = false;
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            held.last().expect("ticks").1,
            "the event over, the same key moves"
        );
    }

    #[test]
    fn a_held_key_waits_out_a_talk_and_resumes_at_its_release() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .control_lock = kuluu_snapshot::ControlLock {
            locked: true,
            pending_talk: Some(2),
        };
        drive.press(KeyCode::KeyW);
        let held = drive.run(SETTLE_TICKS);
        assert_eq!(
            held.last().expect("ticks").1,
            held.first().expect("ticks").1,
            "the Talk holds the walk"
        );
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .control_lock = Default::default();
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            held.last().expect("ticks").1,
            "the release frees the still-held key without a new press"
        );
    }

    /// Retail's one real player lock: the weapon draw holds the player in
    /// place, and once the weapon is fully out (Engaged) the same input moves.
    /// The gated build lifts this hold by default, so it pins the retail side
    /// only.
    /// That retail holds the player this way is unverified.
    #[cfg(not(feature = "enhanced-engage-move-lock-off"))]
    #[test]
    fn draw_and_sheathe_hold_the_player() {
        let mut drive = MoveDrive::new();
        let ent = spawn_drawing_self_actor(&mut drive.app);

        drive.press(KeyCode::KeyW);
        let held = drive.run(SETTLE_TICKS);
        let start = held.first().expect("ticks");
        assert_eq!(
            held.last().expect("ticks").1,
            start.1,
            "the draw must hold the player in place"
        );

        let mut actor = drive.app.world_mut().entity_mut(ent);
        actor
            .get_mut::<kuluu_render::ffxi_actor_render::FfxiRenderActor>()
            .expect("the self actor stub was just spawned")
            .set_engage_for_test(false);
        let free = drive.run(SETTLE_TICKS);
        assert_ne!(
            free.last().expect("ticks").1,
            start.1,
            "an out weapon must move on the same input"
        );
    }

    #[cfg(feature = "enhanced-engage-move-lock-off")]
    #[test]
    fn gated_build_moves_freely_during_the_draw() {
        let mut drive = MoveDrive::new();
        spawn_drawing_self_actor(&mut drive.app);
        // engage_anim_lock defaults to false: the gated build lifts the hold.
        drive.press(KeyCode::KeyW);
        let ticks = drive.run(SETTLE_TICKS);
        assert_ne!(
            ticks.last().expect("ticks").1,
            ticks.first().expect("ticks").1,
            "the gated build must move during the draw"
        );
    }

    #[cfg(feature = "enhanced-engage-move-lock-off")]
    #[test]
    fn engage_anim_lock_forces_the_hold() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::hud::HudPanels>()
            .engage_anim_lock = true;
        spawn_drawing_self_actor(&mut drive.app);
        drive.press(KeyCode::KeyW);
        let ticks = drive.run(SETTLE_TICKS);
        assert_eq!(
            ticks.last().expect("ticks").1,
            ticks.first().expect("ticks").1,
            "the Debug row must force the retail hold back on"
        );
    }

    #[test]
    fn scripted_walk_render_contract() {
        use kuluu_render::combat_stance::SelfMoveIntent;
        use kuluu_render::{CurrRenderPos, PrevRenderPos};
        const FIXED_HZ: f32 = 60.0;
        const SPEED: f32 = 1.3;
        const STEPS: usize = 60;
        const EPSILON: f32 = 0.00001;
        let dt = Duration::from_secs_f32(1.0 / FIXED_HZ);
        let source_period = kuluu_session::session::SESSION_TICK_PERIOD.as_secs_f32();
        let frames_per_sample = (source_period * FIXED_HZ).round() as usize;
        let (mut app, mut commands) = movement_app();
        app.insert_resource(Time::<Fixed>::from_hz(FIXED_HZ as f64));
        let actor = app
            .world_mut()
            .spawn((IsSelf, PrevRenderPos(Vec3::ZERO), CurrRenderPos(Vec3::ZERO)))
            .id();
        app.add_systems(
            Update,
            apply_self_prediction_system.after(dispatch_movement_system),
        );
        app.update();
        app.insert_resource(InputMode::Dialog(kuluu_render::DialogCursor::default()));
        let mut previous = 0.0;
        let mut target = 0.0;
        for frame in 0..STEPS {
            if frame % frames_per_sample == 0 {
                target += SPEED * source_period;
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_pos
                    .pos
                    .x = target;
            }
            app.world_mut().resource_mut::<Time<Fixed>>().advance_by(dt);
            app.world_mut().run_schedule(Update);
            let rendered = app.world().get::<CurrRenderPos>(actor).unwrap().0.x;
            let delta = rendered - previous;
            assert!(
                (delta - SPEED / FIXED_HZ).abs() < EPSILON,
                "frame {frame}: scripted movement must advance every render tick, delta={delta}"
            );
            assert!(rendered <= target + EPSILON);
            assert_eq!(
                app.world().resource::<SceneState>().snapshot.self_pos.pos.x,
                target
            );
            let intent = app.world().resource::<SelfMoveIntent>();
            assert!(
                intent.moving,
                "frame {frame}: scripted movement must animate"
            );
            assert!(
                intent.walking(false),
                "event speed must select walk even with the run toggle"
            );
            assert_eq!(intent.strafe, 0.0);
            assert!(
                commands.try_recv().is_err(),
                "render interpolation must not send player movement"
            );
            previous = rendered;
        }
        let tail_frames =
            (kuluu_render::combat_stance::EVENT_WALK_TAIL_SECS * FIXED_HZ).ceil() as usize;
        for _ in 0..frames_per_sample + tail_frames {
            app.world_mut().resource_mut::<Time<Fixed>>().advance_by(dt);
            app.world_mut().run_schedule(Update);
        }
        assert!(!app.world().resource::<SelfMoveIntent>().moving);
        assert!(!app.world().resource::<SelfMoveIntent>().walking(true));
        assert!((app.world().get::<CurrRenderPos>(actor).unwrap().0.x - target).abs() < EPSILON);

        target += SPEED * source_period;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = target;
        app.world_mut().resource_mut::<Time<Fixed>>().advance_by(dt);
        app.world_mut().run_schedule(Update);
        assert!(app.world().resource::<LocalPlayerPrediction>().pos.x < target);
        app.insert_resource(InputMode::World);
        app.world_mut().run_schedule(Update);
        let prediction = app.world().resource::<LocalPlayerPrediction>();
        assert_eq!(
            prediction.pos.x, target,
            "event exit preserves the authoritative terminal position"
        );
        assert!(prediction.dialog_walk.is_none());
        assert_eq!(
            app.world().resource::<SelfMoveIntent>().scripted_speed,
            None
        );
        assert!(commands.try_recv().is_err());

        app.insert_resource(InputMode::Dialog(kuluu_render::DialogCursor::default()));
        let discontinuity = target + PREDICTION_RESYNC_YALMS * 2.0;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = discontinuity;
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos.x,
            discontinuity
        );
        assert!(!app.world().resource::<SelfMoveIntent>().moving);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_generation += 1;
            scene.snapshot.self_pos.pos.x = target;
        }
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos.x,
            target
        );
        assert!(app
            .world()
            .resource::<LocalPlayerPrediction>()
            .dialog_walk
            .is_none());
        assert!(commands.try_recv().is_err());
    }

    /// The server can hold a height off the floor, as after a warp into the air. An event that
    /// moves nobody leaves the player on the floor.
    #[test]
    fn an_event_that_places_nobody_keeps_the_player_on_the_floor() {
        const FLOOR_BELOW: f32 = 2.0;
        let (mut app, _commands) = movement_app();
        app.update();
        let own = app.world().resource::<SceneState>().snapshot.self_pos;
        let floor = own.pos.z + FLOOR_BELOW;
        app.world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .pos
            .z = floor;
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(kuluu_session::session::SESSION_TICK_PERIOD);
            app.world_mut().run_schedule(Update);
            app.world().resource::<LocalPlayerPrediction>().pos.z
        };
        for _ in 0..5 {
            assert_eq!(step(&mut app), floor);
        }

        let mut placed = own;
        placed.pos.x += 1.0;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_drawn_pos = Some(placed);
        for _ in 0..3 {
            step(&mut app);
        }
        assert_eq!(step(&mut app), placed.pos.z, "a pose from the event wins");
    }

    /// The event draws the player far from its own position, which stays where the
    /// event began (docs/event-player-end-position-implement-b978-w36-20261223.json).
    #[test]
    fn an_event_walk_draws_the_player_beyond_the_resync_distance() {
        const STEP: f32 = 0.5;
        const STEPS: usize = 30;
        let (mut app, mut commands) = movement_app();
        app.update();
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        let own = app.world().resource::<SceneState>().snapshot.self_pos;
        for step in 1..=STEPS {
            let mut drawn = own;
            drawn.pos.x += STEP * step as f32;
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_drawn_pos = Some(drawn);
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(kuluu_session::session::SESSION_TICK_PERIOD);
            app.world_mut().run_schedule(Update);
            let shown = app.world().resource::<LocalPlayerPrediction>().pos.x;
            assert!(
                (shown - drawn.pos.x).abs() < STEP,
                "step {step}: drawn at {}, shown at {shown}",
                drawn.pos.x
            );
        }
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = false;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_drawn_pos = None;
        app.world_mut().run_schedule(Update);
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos.x,
            own.pos.x,
            "the player is drawn at its own position after the event"
        );
        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn same_zone_generation_change_resets_short_warp_and_fall_state() {
        let (mut app, _) = movement_app();
        app.insert_resource(slab_collision(0.0));
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.update();
        assert!(app.world().resource::<LocalPlayerPrediction>().initialized);
        {
            let mut locals = app.world_mut().resource_mut::<DispatchLocals>();
            locals.walker.mode = super::super::walker::WalkMode::Airborne { vy: -20.0 };
            locals.walker.grad = Vec2::ONE;
        }
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_generation += 1;
            scene.snapshot.self_pos.pos.x = 1.0;
        }
        app.update();
        let prediction = app.world().resource::<LocalPlayerPrediction>();
        assert_eq!(prediction.pos, Vec3::X);
        let locals = app.world().resource::<DispatchLocals>();
        assert!(matches!(
            locals.walker.mode,
            super::super::walker::WalkMode::Stopped
        ));
        assert_eq!(locals.walker.grad, Vec2::ZERO);
    }

    #[test]
    fn movement_exit_clears_prediction_and_walker_state() {
        let mut app = App::new();
        app.init_resource::<DispatchLocals>()
            .init_resource::<crate::view_native::walker::terrain_policy::TerrainPolicy>()
            .insert_resource(kuluu_render::combat_stance::SelfMoveIntent {
                moving: true,
                scripted_speed: Some(1.3),
                ..default()
            })
            .insert_resource(LocalPlayerPrediction {
                pos: Vec3::ONE,
                initialized: true,
                snapshot_driven: true,
                dialog_walk: Some(DialogWalk::new(Vec3::ONE)),
                ..Default::default()
            })
            .add_systems(Update, reset_local_movement);
        {
            let mut locals = app.world_mut().resource_mut::<DispatchLocals>();
            locals.walker.mode = super::super::walker::WalkMode::Airborne { vy: -20.0 };
            locals.grounding_failure = Some(super::super::grounding::GroundingFailed {
                wire_position: Vec3::ONE,
            });
        }
        app.update();
        assert!(app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_none());
        assert!(!app.world().resource::<LocalPlayerPrediction>().initialized);
        assert!(app
            .world()
            .resource::<LocalPlayerPrediction>()
            .dialog_walk
            .is_none());
        assert_eq!(
            *app.world()
                .resource::<kuluu_render::combat_stance::SelfMoveIntent>(),
            default()
        );
        assert!(matches!(
            app.world().resource::<DispatchLocals>().walker.mode,
            super::super::walker::WalkMode::Stopped
        ));
    }

    #[test]
    fn recovery_tracker_waits_then_latches_until_the_report_changes() {
        const TICK: f32 = 1.0 / 60.0;
        let candidate = GroundRecoveryCandidate {
            zone_id: 100,
            self_id: 7,
            reported_pos: Vec3::ZERO,
            recovered_z: -5.319,
        };
        let mut tracker = GroundRecoveryTracker::default();
        let mut ticks = 0;
        while !tracker.observe(Some(candidate), TICK) {
            ticks += 1;
            assert!(ticks < 1000, "debounce never fired while under the floor");
        }
        assert!(
            (ticks as f32 * TICK - UNDER_FLOOR_RECOVERY_SECS).abs() < TICK,
            "fired after {ticks} ticks, expected ~{UNDER_FLOOR_RECOVERY_SECS}s"
        );
        tracker.mark_queued();
        assert!(
            !tracker.observe(Some(candidate), UNDER_FLOOR_RECOVERY_SECS * 2.0),
            "one bad reported pose must enqueue at most one correction"
        );
        assert!(!tracker.observe(None, 0.0));
        assert!(!tracker.observe(Some(candidate), TICK));
    }

    #[test]
    fn recovery_tracker_does_not_accumulate_across_columns() {
        let first = GroundRecoveryCandidate {
            zone_id: 100,
            self_id: 7,
            reported_pos: Vec3::ZERO,
            recovered_z: -5.319,
        };
        let second = GroundRecoveryCandidate {
            reported_pos: Vec3::new(GROUND_CORRECTION_XY_EPSILON_YALMS * 2.0, 0.0, 0.0),
            ..first
        };
        let mut tracker = GroundRecoveryTracker::default();
        assert!(!tracker.observe(Some(first), UNDER_FLOOR_RECOVERY_SECS * 0.9));
        assert!(
            !tracker.observe(Some(second), UNDER_FLOOR_RECOVERY_SECS * 0.2),
            "time from another collision column must not satisfy the debounce"
        );
    }

    /// A single up-facing slab at bevy y = `floor_y` spanning the origin
    /// column, enough for `ground_step`/`ground_nearest` to resolve.
    fn slab_collision(floor_y: f32) -> kuluu_render::dat_mzb::MzbCollisionGeometry {
        zone_slab_collision(floor_y, None)
    }

    /// [`slab_collision`] loaded as zone `file_id`'s geometry.
    fn zone_slab_collision(
        floor_y: f32,
        file_id: Option<u32>,
    ) -> kuluu_render::dat_mzb::MzbCollisionGeometry {
        use kuluu_render::dat_mzb::{
            build_collision_geometry, MzbCollisionGeometry, MzbInstance, MzbSubMesh,
        };
        const HALF: f32 = 10.0;
        let sub = MzbSubMesh {
            positions: vec![
                [-HALF, floor_y, -HALF],
                [HALF, floor_y, -HALF],
                [HALF, floor_y, HALF],
                [-HALF, floor_y, HALF],
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            tri_terrain: vec![0, 0],
            tri_normal: vec![[0.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            tri_camera_transparent: vec![false, false],
            tri_contact_valid: Vec::new(),
            flags: 0,
        };
        let inst = MzbInstance {
            submesh_idx: 0,
            bevy_transform: bevy::prelude::Transform::IDENTITY,
            water_height_bevy: None,
            lighting: None,
            sub_area_link: 0,
            contact: None,
        };
        MzbCollisionGeometry::from_block(build_collision_geometry(&[sub], &[inst], file_id))
    }

    #[test]
    fn fresh_placement_holds_wire_height_until_support_arrives() {
        use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};
        let mut drive = MoveDrive::new();
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        let mut empty = MzbCollisionBlock::default();
        empty.source_file_id = file_id;
        let missing = MzbCollisionGeometry::from_block(empty);
        drive.app.insert_resource(zone_slab_collision(7.0, file_id));
        let mut pending = one_load_in_flight();
        let (requests, _) = pending.tasks.get_mut(&(0, None, None)).unwrap();
        requests.push(kuluu_render::dat_mzb::LoadMzbRequest {
            file_id: 0,
            chunk_idx: None,
            world_pos: Vec3::ZERO,
            auto_loaded: true,
            slot: kuluu_render::dat_mzb::ZONE_SLOT_SUB_AREA,
            active_sub_area: None,
        });
        assert!(!pending.pending_in_slot(kuluu_render::dat_mzb::ZONE_SLOT_MAIN));
        assert!(pending.pending_in_slot(kuluu_render::dat_mzb::ZONE_SLOT_SUB_AREA));
        drive.app.insert_resource(pending);
        {
            let mut scene = drive.app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_pos.pos.z = 7.5;
        }
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, 7.5), 0));
        for _ in 0..30 {
            drive.tick();
            let scene = drive.app.world().resource::<SceneState>();
            assert_eq!(scene.snapshot.self_pos.pos.z, 7.5);
            let locals = drive.app.world().resource::<DispatchLocals>();
            assert!(locals.grounding_failure.is_none());
        }
        drive
            .app
            .insert_resource(kuluu_render::dat_mzb::LoadMzbInFlight::default());
        drive.app.insert_resource(missing);
        for _ in 0..120 {
            drive.tick();
            assert_eq!(
                drive
                    .app
                    .world()
                    .resource::<SceneState>()
                    .snapshot
                    .self_pos
                    .pos
                    .z,
                7.5
            );
        }
        let locals = drive.app.world().resource::<DispatchLocals>();
        assert!(locals.ground_seed);
        assert_eq!(locals.grounding_failure.unwrap().wire_position.z, 7.5);

        drive
            .app
            .insert_resource(zone_slab_collision(-3.6, file_id));
        for _ in 0..120 {
            drive.tick();
            assert!(
                (drive
                    .app
                    .world()
                    .resource::<SceneState>()
                    .snapshot
                    .self_pos
                    .pos
                    .z
                    - 3.6)
                    .abs()
                    < 1e-3
            );
        }
        let locals = drive.app.world().resource::<DispatchLocals>();
        assert!(!locals.ground_seed);
        assert!(locals.grounding_failure.is_none());
    }

    #[test]
    fn an_event_scene_map_floor_does_not_move_the_wire_pose() {
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_scene_zone = Some(744);
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        drive
            .app
            .insert_resource(zone_slab_collision(-3.6, file_id));
        drive
            .app
            .world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .z = 7.5;
        drive.tick();
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, 7.5), 0));
        for _ in 0..60 {
            drive.tick();
            let scene = drive.app.world().resource::<SceneState>();
            assert_eq!(scene.snapshot.self_pos.pos.z, 7.5);
        }
    }

    #[test]
    fn recovery_waits_for_fresh_placement_and_restarts_its_debounce() {
        let mut app = App::new();
        let (tx, mut commands) = mpsc::channel(8);
        app.init_resource::<Time<Fixed>>()
            .init_resource::<SceneState>()
            .init_resource::<DispatchLocals>()
            .init_resource::<kuluu_render::dat_mzb::LoadMzbInFlight>()
            .init_resource::<kuluu_render::elevators::ZoneElevators>()
            .insert_resource(CommandTx(tx))
            .insert_resource(slab_collision(7.0))
            .add_systems(Update, recover_self_ground_system);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.entities.push(ent(1, 0.0, 0.0));
        }
        app.world_mut().resource_mut::<DispatchLocals>().ground_seed = true;
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(UNDER_FLOOR_RECOVERY_SECS));
            app.update();
            assert!(commands.try_recv().is_err());
        }
        app.world_mut().resource_mut::<DispatchLocals>().ground_seed = false;
        let half_window = Duration::from_secs_f32(UNDER_FLOOR_RECOVERY_SECS * 0.5);
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .advance_by(half_window);
        app.update();
        assert!(commands.try_recv().is_err());
        app.world_mut()
            .resource_mut::<Time<Fixed>>()
            .advance_by(half_window);
        app.update();
        match commands.try_recv().unwrap() {
            AgentCommand::GroundCorrection { z, .. } => assert!((z + 7.0).abs() < 1e-3),
            other => panic!("expected post-placement recovery, got {other:?}"),
        }
    }

    #[test]
    fn recovery_waits_while_an_event_scene_map_replaces_the_zone() {
        let mut app = App::new();
        let (tx, mut commands) = mpsc::channel(8);
        app.init_resource::<Time<Fixed>>()
            .init_resource::<SceneState>()
            .init_resource::<DispatchLocals>()
            .init_resource::<kuluu_render::dat_mzb::LoadMzbInFlight>()
            .init_resource::<kuluu_render::elevators::ZoneElevators>()
            .insert_resource(CommandTx(tx))
            .insert_resource(slab_collision(7.0))
            .add_systems(Update, recover_self_ground_system);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.entities.push(ent(1, 0.0, 0.0));
            scene.snapshot.event_scene_zone = Some(744);
        }
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(UNDER_FLOOR_RECOVERY_SECS));
            app.update();
            assert!(commands.try_recv().is_err());
        }
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_scene_zone = None;
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(UNDER_FLOOR_RECOVERY_SECS));
            app.update();
        }
        assert!(matches!(
            commands.try_recv(),
            Ok(AgentCommand::GroundCorrection { .. })
        ));
    }

    #[test]
    fn fresh_placement_failure_does_not_survive_a_zone_generation_change() {
        use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};
        let mut drive = MoveDrive::new();
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        let mut empty = MzbCollisionBlock::default();
        empty.source_file_id = file_id;
        drive
            .app
            .insert_resource(MzbCollisionGeometry::from_block(empty));
        drive.tick();
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_some());
        drive.app.insert_resource(zone_slab_collision(0.0, file_id));
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        drive.tick();
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_none());
    }

    /// Gustaberg 106 at `!pos 180 255 1.9 106`: the column holds no collision surface at all.
    /// A held W must not move the body or its height while that lasts, and a floor that loads
    /// into reach afterwards still lands it.
    #[test]
    fn placement_over_an_empty_column_holds_height_and_ignores_travel() {
        use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};
        let mut drive = MoveDrive::new();
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        let mut empty = MzbCollisionBlock::default();
        empty.source_file_id = file_id;
        drive
            .app
            .insert_resource(MzbCollisionGeometry::from_block(empty));
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .z = 255.0;
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, 255.0), 0));
        drive.tick();
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_some());
        drive.press(KeyCode::KeyW);
        for (_, xy) in drive.run((2.0 * RETAIL_MOVE_TICKS_PER_SEC) as usize) {
            assert_eq!(xy, Vec2::ZERO);
        }
        let held = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .self_pos
            .pos;
        assert_eq!((held.x, held.y, held.z), (0.0, 0.0, 255.0));
        drive.release(KeyCode::KeyW);

        drive
            .app
            .insert_resource(zone_slab_collision(-257.0, file_id));
        drive.tick();
        let landed = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .self_pos
            .pos;
        assert!((landed.z - 257.0).abs() < 1e-3);
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_none());
    }

    /// Opens an event text-entry frame (the casket's "Enter number:" bar) as the
    /// dialog systems would, so the walker reads a running event.
    fn open_text_entry(drive: &mut MoveDrive) {
        let scene = &mut drive.app.world_mut().resource_mut::<SceneState>().snapshot;
        scene.dialog = Some(kuluu_snapshot::DialogState {
            prompt: Some("Enter number:".into()),
            text_entry: true,
            ..Default::default()
        });
        drive
            .app
            .insert_resource(InputMode::Dialog(kuluu_render::DialogCursor::default()));
    }

    /// The submitted number ends the event: the frame closes and input returns to the world.
    fn submit_text_entry(drive: &mut MoveDrive) {
        let scene = &mut drive.app.world_mut().resource_mut::<SceneState>().snapshot;
        scene.dialog = None;
        drive.app.insert_resource(InputMode::World);
    }

    /// kuluu-next-yxn4.105: the casket number was submitted over a column with no surface
    /// (`GroundingFailed` at zone-in). The event cleared the hold, so the body fell from the
    /// first free tick, the free eye kept its height and the pitch went to near top-down.
    /// Keys held at the bar must not move the body, and the hold must outlast the event.
    #[test]
    fn a_text_entry_event_keeps_an_empty_column_hold_after_submit() {
        use kuluu_render::dat_mzb::{MzbCollisionBlock, MzbCollisionGeometry};
        let mut drive = MoveDrive::new();
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        let mut empty = MzbCollisionBlock::default();
        empty.source_file_id = file_id;
        drive
            .app
            .insert_resource(MzbCollisionGeometry::from_block(empty));
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .z = -14.0;
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::new(0.0, 0.0, -14.0), 0));
        drive.tick();
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_some());
        let pitch = drive.app.world().resource::<ChaseCamera>().pitch;

        open_text_entry(&mut drive);
        drive.press(KeyCode::KeyW);
        drive.press(KeyCode::KeyD);
        for (_, xy) in drive.run(RETAIL_MOVE_TICKS_PER_SEC as usize) {
            assert_eq!(
                xy,
                Vec2::ZERO,
                "keys at the input bar must not move the body"
            );
        }
        drive.release(KeyCode::KeyW);
        drive.release(KeyCode::KeyD);

        submit_text_entry(&mut drive);
        let moves = drive.moves_over((2.0 * RETAIL_MOVE_TICKS_PER_SEC) as usize);
        assert!(
            moves.is_empty(),
            "the held body must send no Move: {moves:?}"
        );
        let pos = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .self_pos
            .pos;
        assert_eq!((pos.x, pos.y, pos.z), (0.0, 0.0, -14.0));
        assert_eq!(
            drive.app.world().resource::<LocalPlayerPrediction>().pos,
            Vec3::new(0.0, 0.0, -14.0)
        );
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .grounding_failure
            .is_some());
        assert_eq!(drive.app.world().resource::<ChaseCamera>().pitch, pitch);
    }

    /// The floorless hold also outlasts a text-entry event, and a key held after it still
    /// moves nothing.
    #[test]
    fn a_text_entry_event_keeps_a_floorless_hold_after_submit() {
        let mut drive = MoveDrive::new();
        let file_id = kuluu_render::snapshot::effective_zone_file_id(
            &drive.app.world().resource::<SceneState>().snapshot,
        );
        drive
            .app
            .insert_resource(zone_slab_collision(-FLOORLESS_SLAB_BELOW_SEED, file_id));
        drive
            .app
            .world_mut()
            .resource_mut::<LocalPlayerPrediction>()
            .server_reposition = Some((Vec3::ZERO, 0));
        drive.tick();
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .placement_holds_travel());

        open_text_entry(&mut drive);
        drive.run(RETAIL_MOVE_TICKS_PER_SEC as usize);
        submit_text_entry(&mut drive);
        drive.press(KeyCode::KeyW);
        let travel = drive
            .moves_over((2.0 * RETAIL_MOVE_TICKS_PER_SEC) as usize)
            .into_iter()
            .find(|command| {
                matches!(command, AgentCommand::Move { x, y, z, .. } if (*x, *y, *z) != (0.0, 0.0, 0.0))
            });
        assert!(
            travel.is_none(),
            "the held body must not travel: {travel:?}"
        );
        assert_eq!(
            drive.app.world().resource::<LocalPlayerPrediction>().pos,
            Vec3::ZERO
        );
        assert!(drive
            .app
            .world()
            .resource::<DispatchLocals>()
            .placement_holds_travel());
    }

    /// A [`LoadMzbInFlight`] holding one outstanding zone-geometry load, as the
    /// window where `sub_area_activation` has retired a block and its
    /// replacement has not installed yet.
    fn one_load_in_flight() -> kuluu_render::dat_mzb::LoadMzbInFlight {
        use kuluu_render::dat_mzb::{LoadMzbInFlight, LoadedZoneGeom};
        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let task = bevy::tasks::AsyncComputeTaskPool::get().spawn(async {
            LoadedZoneGeom::new(0, Vec::new(), Vec::new(), Err(String::from("test stub")))
        });
        let mut in_flight = LoadMzbInFlight::default();
        in_flight.tasks.insert((0, None, None), (Vec::new(), task));
        in_flight
    }

    /// The CS (dialog-driven) feet lift to the MZB floor when the scripted
    /// height sits below it, and hold the scripted height when the floor is at
    /// or below the feet (a downward snap would read as a fall the script did
    /// not author).
    // cs 955 from a spot 6.2 yalm away: the event places the player, the floor lift leaves the
    // feet 0.05 yalm off the event height, and the lerp back moved the body by f32 rounding. That
    // read as a walk and started run0 for 0.1 s; the reference starts no gait.
    #[test]
    fn an_event_placement_of_the_local_player_reads_as_no_walk() {
        const TICK: f32 = 1.0 / 60.0;
        let start = Vec3::new(-84.0, 93.0, -12.403);
        let placed = Vec3::new(-85.764, 89.679, -6.949);
        let mut walk = DialogWalk::new(start);
        let (position, speed) = walk.advance(start, placed, EventSpots::default(), TICK);
        assert_eq!((position, speed), (placed, 0.0), "a far placement snaps");
        let lifted = Vec3::new(placed.x + 1e-5, placed.y, -7.000061);
        for tick in 0..10 {
            let (_, speed) = walk.advance(lifted, placed, EventSpots::default(), TICK);
            assert_eq!(speed, 0.0, "tick {tick} after the placement must not walk");
        }
        let (_, speed) = walk.advance(
            lifted,
            placed + Vec3::new(0.1, 0.0, 0.0),
            EventSpots::default(),
            TICK,
        );
        assert!(speed > 0.5, "a scripted step still walks, speed {speed}");
    }

    // Zone 261 event 36 at 64 s and 297 s: the reference ends the player's wlk0 on the last step,
    // and Kuluu held it 0.4 s longer. A second walk request that follows at once keeps the clip.
    #[test]
    fn an_event_walk_of_the_player_ends_at_its_goal() {
        const TICK: f32 = 1.0 / 60.0;
        const SAMPLE_TICKS: usize = 6;
        const STEPS: usize = 8;
        const GAP_TICKS: usize = 2;
        let step = Vec3::new(0.13, 0.0, 0.0);
        let spots = |goal: Vec3| EventSpots {
            placed: None,
            goal: Some(goal.truncate()),
        };
        let first = step * STEPS as f32;
        let second = first + step * STEPS as f32;
        let mut walk = DialogWalk::new(Vec3::ZERO);
        let mut current = Vec3::ZERO;
        let mut play = |target: Vec3, goal: Vec3, ticks: usize| {
            let mut speed = 0.0;
            for _ in 0..ticks {
                (current, speed) = walk.advance(current, target, spots(goal), TICK);
            }
            speed
        };
        for sample in 1..=STEPS {
            let speed = play(step * sample as f32, first, SAMPLE_TICKS);
            assert!(speed > 0.0, "sample {sample} of the first walk");
        }
        assert!(play(first, first, GAP_TICKS) > 0.0, "the gap between walks");
        for sample in 1..=STEPS {
            let target = if sample == STEPS {
                second
            } else {
                first + step * sample as f32
            };
            assert!(play(target, second, SAMPLE_TICKS) > 0.0, "second walk");
        }
        let tail_ticks = (EVENT_WALK_GOAL_TAIL_SECS / TICK).ceil() as usize + 1;
        assert_eq!(play(second, second, tail_ticks), 0.0, "the walk is over");
    }

    // Zone 261 event 36 at 300 s: a 0.26 s frame joined three steps of a walk into one sample, and
    // run0 showed for 0.2 s. A walk that does speed up takes its new gait on the second sample.
    #[test]
    fn a_slow_frame_does_not_turn_an_event_walk_into_a_run() {
        const TICK: f32 = 1.0 / 60.0;
        const PACE: f32 = 1.3;
        const SAMPLE_TICKS: usize = 6;
        let step = Vec3::new(PACE * 0.1, 0.0, 0.0);
        let mut walk = DialogWalk::new(Vec3::ZERO);
        let mut current = Vec3::ZERO;
        let mut target = Vec3::ZERO;
        let mut play = |steps: f32| {
            target += step * steps;
            let mut speed = 0.0;
            for _ in 0..SAMPLE_TICKS {
                (current, speed) = walk.advance(current, target, EventSpots::default(), TICK);
            }
            kuluu_render::combat_stance::infers_walk_gait(speed)
        };
        for (sample, steps) in [1.0, 1.0, 3.0, 1.0, 1.0, 4.0].into_iter().enumerate() {
            assert!(
                play(steps),
                "sample {sample} of {steps} steps keeps the walk"
            );
        }
        assert!(!play(4.0), "a second long sample is a run");
    }

    // Zone 261 event 36 at 402 s places the player 1.3 yalms away with 0xBA and starts pfd0. The
    // move read as a run, and its end cut pfd0 after 0.4 s.
    #[test]
    fn a_short_event_placement_of_the_local_player_reads_as_no_walk() {
        const TICK: f32 = 1.0 / 60.0;
        let before = Vec3::new(282.44, -278.989, 0.0);
        let after = Vec3::new(283.596, -279.599, -0.027);
        let mut log = kuluu_render::snapshot::EventLog::default();
        log.push(kuluu_snapshot::ViewerEvent::Cutscene {
            cue: kuluu_snapshot::CutsceneCue::ActorPlace {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                x: 283_596,
                y: -27,
                z: -279_599,
                heading: 2473,
            },
        });
        let mut app = App::new();
        app.insert_resource(log)
            .init_resource::<LocalPlayerPrediction>()
            .add_systems(Update, note_event_walk_system);
        app.update();
        let spots = app.world().resource::<LocalPlayerPrediction>().event_spots;

        let mut walk = DialogWalk::new(before);
        for tick in 0..60 {
            let current = if tick == 0 { before } else { after };
            assert_eq!(
                walk.advance(current, after, spots, TICK),
                (after, 0.0),
                "tick {tick}"
            );
        }
        let mut unnamed = DialogWalk::new(before);
        let (_, speed) = unnamed.advance(before, after, EventSpots::default(), TICK);
        assert!(speed > 0.0, "a step the event did not place still walks");
    }

    // Zone 14 event 155 at 77.5 s moves the player 1.0 yalm with 0x37. The reference keeps the
    // idle clip (docs/event-walk-load-wait-menu-answer-zone-out-paired-implement-d433-w219-20261227.json).
    #[test]
    fn a_script_snap_of_the_local_player_reads_as_no_walk() {
        const TICK: f32 = 1.0 / 60.0;
        let before = Vec3::new(280.0, 52.5, -80.63);
        let after = Vec3::new(281.0, 52.375, -80.63);
        let mut log = kuluu_render::snapshot::EventLog::default();
        log.push(kuluu_snapshot::ViewerEvent::Cutscene {
            cue: kuluu_snapshot::CutsceneCue::SelfPlaced {
                x: 281_000,
                z: 52_375,
            },
        });
        let mut app = App::new();
        app.insert_resource(log)
            .init_resource::<LocalPlayerPrediction>()
            .add_systems(Update, note_event_walk_system);
        app.update();
        let spots = app.world().resource::<LocalPlayerPrediction>().event_spots;
        let mut walk = DialogWalk::new(before);
        assert_eq!(walk.advance(before, after, spots, TICK), (after, 0.0));
    }

    // Event 36 in zone 261: the player's own clip restarted between idle, walk and run every
    // 30 to 100 ms while the event walked it (kuluu-next-f6s0.67.86).
    #[test]
    fn an_event_walk_keeps_one_gait_through_late_and_echoed_samples() {
        const TICK: f32 = 1.0 / 60.0;
        const PACE: f32 = 1.3;
        const SAMPLE_TICKS: usize = 7;
        const ECHO_TICK: usize = 4;
        let step = Vec3::new(PACE * 0.102, 0.0, 0.0);
        let mut walk = DialogWalk::new(Vec3::ZERO);
        let mut current = Vec3::ZERO;
        let mut sample = Vec3::ZERO;
        let mut target = Vec3::ZERO;
        for tick in 0..SAMPLE_TICKS * 12 {
            match tick % SAMPLE_TICKS {
                0 => {
                    sample += step;
                    target = sample;
                }
                ECHO_TICK => target = current,
                _ => {}
            }
            let (position, speed) = walk.advance(current, target, EventSpots::default(), TICK);
            current = position;
            assert!(
                kuluu_render::combat_stance::infers_walk_gait(speed),
                "tick {tick}: the walk must keep its gait, speed {speed}"
            );
        }
        for _ in 0..SAMPLE_TICKS {
            current = walk.advance(current, sample, EventSpots::default(), TICK).0;
        }

        sample += Vec3::new(0.004, 0.0, 0.0);
        let (position, speed) = walk.advance(current, sample, EventSpots::default(), TICK);
        assert!(
            kuluu_render::combat_stance::infers_walk_gait(speed),
            "a short last step keeps the walk: {speed}"
        );
        current = position;
        let tail_ticks = (kuluu_render::combat_stance::EVENT_WALK_TAIL_SECS / TICK).ceil() as usize;
        let mut speed = f32::INFINITY;
        for _ in 0..tail_ticks + SAMPLE_TICKS {
            let (position, next) = walk.advance(current, sample, EventSpots::default(), TICK);
            current = position;
            speed = next;
        }
        assert_eq!(speed, 0.0, "the walk ends after its tail");
    }

    // Zone 233 event 61: the player ran for 2 s on the stairs, where its walk reports floor heights.
    #[test]
    fn an_event_walk_does_not_measure_the_echo_of_its_height_report() {
        const TICK: f32 = 1.0 / 60.0;
        const PACE: f32 = 1.3;
        const SAMPLE_TICKS: usize = 7;
        const REPORT_TICK: usize = 3;
        const ECHO_TICK: usize = 4;
        const FLOOR_Z: f32 = -0.5;
        let step = Vec3::new(PACE * 0.102, 0.0, 0.0);
        let mut walk = DialogWalk::new(Vec3::ZERO);
        let mut current = Vec3::ZERO;
        let mut sample = Vec3::ZERO;
        let mut target = Vec3::ZERO;
        for tick in 0..SAMPLE_TICKS * 12 {
            match tick % SAMPLE_TICKS {
                0 => {
                    sample += step;
                    target = sample;
                }
                REPORT_TICK => walk.reported = Some(current.with_z(FLOOR_Z)),
                ECHO_TICK => target = walk.reported.unwrap(),
                _ => {}
            }
            let (position, speed) = walk.advance(current, target, EventSpots::default(), TICK);
            current = position;
            assert!(
                speed <= PACE * 1.2,
                "tick {tick}: the echo lengthened a sample, speed {speed}"
            );
        }
        assert_eq!(current.z, FLOOR_Z, "the echo keeps its corrected height");
    }

    #[test]
    fn a_planar_event_walk_keeps_its_own_place_on_the_ground() {
        const FLOOR_BEVY_Y: f32 = 10.0;
        let collision = slab_collision(FLOOR_BEVY_Y);

        // A goal height 0.3 yalm off the floor takes the floor, above it or below it.
        for goal_z in [-9.7, -10.3] {
            let at = event_walk_ground(&collision, Vec3::new(1.0, 2.0, 0.0), goal_z);
            assert_eq!((at.x, at.y), (1.0, 2.0));
            assert!(
                (at.z - -FLOOR_BEVY_Y).abs() < 1e-3,
                "{goal_z}: got {}",
                at.z
            );
        }

        // No floor in the column: the goal height stays.
        let off_floor = event_walk_ground(&collision, Vec3::new(50.0, 2.0, 0.0), -9.7);
        assert_eq!(off_floor, Vec3::new(50.0, 2.0, -9.7));
    }

    #[test]
    fn dialog_feet_lift_to_the_floor_when_the_scripted_height_sits_below_it() {
        // Floor at bevy y = 10.0 (wire z = -10.0).
        const FLOOR_BEVY_Y: f32 = 10.0;
        let collision = slab_collision(FLOOR_BEVY_Y);

        // Feet 0.2 yalms in the floor: wire z = -9.8 (bevy y = 9.8), within
        // MAX_GROUND_STEP_UP of the floor, so ground_step resolves it.
        let in_floor = Vec3::new(0.0, 0.0, -9.8);
        let lifted = ground_dialog_feet_wire_z(&collision, in_floor);
        assert!(
            (lifted - (-FLOOR_BEVY_Y)).abs() < 1e-3,
            "feet below the floor must lift to it, got {lifted}"
        );

        // Feet already on the floor: wire z = -10.0 (bevy y = 10.0).
        let on_floor = Vec3::new(0.0, 0.0, -FLOOR_BEVY_Y);
        let held = ground_dialog_feet_wire_z(&collision, on_floor);
        assert!(
            (held - on_floor.z).abs() < 1e-3,
            "feet already on the floor must not re-snap, got {held}"
        );

        // Feet above the floor: wire z = -10.5 (bevy y = 10.5), floating. The
        // floor is below the feet, so a downward snap is refused.
        let above = Vec3::new(0.0, 0.0, -10.5);
        let floating = ground_dialog_feet_wire_z(&collision, above);
        assert!(
            (floating - above.z).abs() < 1e-3,
            "feet above the floor must not snap down, got {floating}"
        );
    }

    /// The wedge repro: feet at wire z = 0 (bevy y = 0) with the only floor a
    /// full body above, past `MAX_GROUND_STEP_UP`.
    const WEDGE_FLOOR_BEVY_Y: f32 = 5.0;
    const WEDGE_POS: Vec3 = Vec3::new(0.0, 0.0, 0.0);

    #[test]
    fn wedged_candidate_repairs_the_reported_column() {
        const ASSERT_EPSILON: f32 = 1e-3;
        let collision = slab_collision(WEDGE_FLOOR_BEVY_Y);
        let candidate = ground_recovery_candidate(
            &collision,
            &kuluu_render::dat_mzb::LoadMzbInFlight::default(),
            &kuluu_render::elevators::ZoneElevators::default(),
            Some(103),
            Some(7),
            WEDGE_POS,
        )
        .expect("the reported wire position is still wedged");
        let cmd = ground_recovery_command(
            candidate.zone_id,
            candidate.self_id,
            candidate.reported_pos.x,
            candidate.reported_pos.y,
            candidate.recovered_z,
            7,
        );

        assert!(matches!(
            cmd,
            AgentCommand::GroundCorrection { x, y, z, heading, .. }
                if x.abs() < ASSERT_EPSILON
                    && y.abs() < ASSERT_EPSILON
                    && (z + WEDGE_FLOOR_BEVY_Y).abs() < ASSERT_EPSILON
                    && heading == 7
        ));
        assert!(
            ground_recovery_candidate(
                &collision,
                &kuluu_render::dat_mzb::LoadMzbInFlight::default(),
                &kuluu_render::elevators::ZoneElevators::default(),
                Some(103),
                Some(7),
                Vec3::new(20.0, 0.0, 0.0),
            )
            .is_none(),
            "a diagnosis from the origin column must not select another column's floor"
        );
    }

    /// A rider mid-shaft is above every floor in the column, which is the wedge
    /// signature exactly; the platform under the feet is what makes it not one.
    #[test]
    fn recovery_leaves_a_lift_rider_on_the_platform() {
        use ffxi_dat::zone_interaction::ZoneInteraction;
        use kuluu_render::elevators::{Shaft, ShaftDir, ZoneElevators};
        const SHAFT: [u8; 4] = *b"@6l0";
        const PLATFORM_HEIGHT: f32 = 12.0;
        let collision = slab_collision(WEDGE_FLOOR_BEVY_Y);
        let idle = kuluu_render::dat_mzb::LoadMzbInFlight::default();
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: ZoneInteraction {
                position: [0.0, 0.0, 0.0],
                rect_class: 0,
                orientation: [0.0; 3],
                size: [4.0, 40.0, 4.0],
                source_id: ffxi_dat::datid::DatId(SHAFT),
                dest_id: None,
                param: 0,
                terrain_flags: 0,
                map_id: 0,
                elevator_bottom_y: 0.0,
                elevator_top_y: -PLATFORM_HEIGHT,
            },
            dir: ShaftDir::default(),
        });
        // WEDGE_POS is a proven wedge: feet a body below the only floor.
        let rider = WEDGE_POS;
        assert!(
            ground_recovery_candidate(&collision, &idle, &lifts, Some(103), Some(7), rider)
                .is_some(),
            "no platform under the feet: the wedge recovery still fires"
        );
        lifts.set_height(u32::from_le_bytes(SHAFT), rider.z);
        assert!(
            ground_recovery_candidate(&collision, &idle, &lifts, Some(103), Some(7), rider)
                .is_none(),
            "carried by the platform: not a wedge"
        );
        lifts.set_height(u32::from_le_bytes(SHAFT), -PLATFORM_HEIGHT);
        assert!(
            ground_recovery_candidate(&collision, &idle, &lifts, Some(103), Some(7), rider)
                .is_some(),
            "the platform at the far floor carries nobody here"
        );
    }

    #[test]
    fn placement_on_a_resting_deck_keeps_the_deck_height() {
        use ffxi_dat::zone_interaction::ZoneInteraction;
        use kuluu_render::elevators::{Shaft, ShaftDir, ZoneElevators};
        const SHAFT: [u8; 4] = *b"@3x0";
        let mut lifts = ZoneElevators::default();
        lifts.insert_shaft(Shaft {
            rect: ZoneInteraction {
                position: [0.0, -10.0, 0.0],
                rect_class: 0,
                orientation: [0.0; 3],
                size: [4.0, 40.0, 4.0],
                source_id: ffxi_dat::datid::DatId(SHAFT),
                dest_id: None,
                param: 0,
                terrain_flags: 0,
                map_id: 0,
                elevator_bottom_y: 0.0,
                elevator_top_y: -12.0,
            },
            dir: ShaftDir::default(),
        });
        lifts.set_height(u32::from_le_bytes(SHAFT), -28.0);
        let on_deck = Vec3::new(0.0, 0.0, -28.0);
        assert_eq!(seed_floor_on_deck(&lifts, on_deck, -25.8), -28.0);
        let outside = Vec3::new(30.0, 0.0, -28.0);
        assert_eq!(seed_floor_on_deck(&lifts, outside, -25.8), -25.8);
    }

    #[test]
    fn recovery_is_gated_while_zone_collision_is_still_loading() {
        const TICK: f32 = 1.0 / 60.0;
        let collision = slab_collision(WEDGE_FLOOR_BEVY_Y);
        let loading = one_load_in_flight();
        let idle = kuluu_render::dat_mzb::LoadMzbInFlight::default();
        let mut tracker = GroundRecoveryTracker::default();

        // Well past the debounce: an interior swap outlasts
        // UNDER_FLOOR_RECOVERY_SECS, which is exactly why the debounce alone is
        // not the gate.
        let loading_ticks = (UNDER_FLOOR_RECOVERY_SECS * 4.0 / TICK) as u32;
        for _ in 0..loading_ticks {
            let candidate = ground_recovery_candidate(
                &collision,
                &loading,
                &kuluu_render::elevators::ZoneElevators::default(),
                Some(103),
                Some(7),
                WEDGE_POS,
            );
            assert!(
                candidate.is_none(),
                "recovered onto the shell while the collision set was incomplete"
            );
            assert!(!tracker.observe(candidate, TICK));
        }

        let mut fired = None;
        for _ in 0..loading_ticks {
            let candidate = ground_recovery_candidate(
                &collision,
                &idle,
                &kuluu_render::elevators::ZoneElevators::default(),
                Some(103),
                Some(7),
                WEDGE_POS,
            );
            if tracker.observe(candidate, TICK) {
                fired = candidate;
                break;
            }
        }
        match fired {
            Some(GroundRecoveryCandidate { recovered_z, .. }) => {
                assert!(
                    (recovered_z + WEDGE_FLOOR_BEVY_Y).abs() < 1e-3,
                    "recovered to wire z {recovered_z}, expected the slab"
                );
            }
            other => panic!("recovery must still fire on a real wedge once loaded, got {other:?}"),
        }
    }

    #[test]
    fn recovery_command_keeps_the_goal_and_only_rebases_its_own_override_column() {
        use kuluu_session::reactor::{Goal, Reactor, ReactorConfig};
        use kuluu_session::state::{AgentEvent, Position, Vec3 as WireVec3};

        let collision = slab_collision(WEDGE_FLOOR_BEVY_Y);
        let candidate = ground_recovery_candidate(
            &collision,
            &kuluu_render::dat_mzb::LoadMzbInFlight::default(),
            &kuluu_render::elevators::ZoneElevators::default(),
            Some(103),
            Some(7),
            WEDGE_POS,
        )
        .expect("the wedge column must produce a recovery");
        let recovered_z = candidate.recovered_z;
        let cmd = ground_recovery_command(103, 7, 0.0, 0.0, recovered_z, 0);

        let mut r = Reactor::new(ReactorConfig::default());
        r.observe_event(&AgentEvent::Connected {
            account_id: 1,
            char_id: 7,
            character: "Tester".into(),
            zone_id: 103,
        });
        r.handle_command(AgentCommand::Follow {
            target_id: 7,
            distance: 3.0,
        });
        let routing = r.handle_command(cmd.clone());
        assert!(
            routing.forward.is_some(),
            "recovery never reached the wire: {routing:?}"
        );
        assert!(
            matches!(r.current_goal(), Goal::Following { target_id: 7, .. }),
            "recovery cancelled the player's follow: {:?}",
            r.current_goal()
        );

        const OVERRIDE_TTL_MS: u32 = 5_000;
        let forced_target = Position {
            pos: WireVec3 {
                x: 10.0,
                y: 0.0,
                z: 0.0,
            },
            ..Position::default()
        };
        r.observe_event(&AgentEvent::ForcedMove {
            mode: 0,
            target: forced_target,
            duration_ms: OVERRIDE_TTL_MS,
        });
        let routing = r.handle_command(cmd.clone());
        assert!(
            routing.forward.is_none(),
            "a correction diagnosed in another column must not affect forced movement"
        );
        assert!(
            matches!(r.current_override(), Some(ov) if ov.target.z.abs() < f32::EPSILON),
            "a different forced-move column must keep its own height"
        );

        let matching = ground_recovery_command(103, 7, 10.0, 0.0, recovered_z, 0);
        let routing = r.handle_command(matching);
        assert!(
            routing.forward.is_some(),
            "a correction at the forced target may repair that target"
        );
        assert!(
            matches!(r.current_override(), Some(ov) if (ov.target.z - recovered_z).abs() < 1e-6),
            "the override's own column should retain the corrected height"
        );
    }

    #[test]
    fn recovery_debounce_restarts_after_the_load_gate_clears() {
        let collision = slab_collision(WEDGE_FLOOR_BEVY_Y);
        let loading = one_load_in_flight();
        let idle = kuluu_render::dat_mzb::LoadMzbInFlight::default();
        let mut tracker = GroundRecoveryTracker::default();
        let candidate = ground_recovery_candidate(
            &collision,
            &loading,
            &kuluu_render::elevators::ZoneElevators::default(),
            Some(103),
            Some(7),
            WEDGE_POS,
        );
        assert!(candidate.is_none());
        assert!(!tracker.observe(candidate, UNDER_FLOOR_RECOVERY_SECS * 10.0));
        let candidate = ground_recovery_candidate(
            &collision,
            &idle,
            &kuluu_render::elevators::ZoneElevators::default(),
            Some(103),
            Some(7),
            WEDGE_POS,
        );
        assert!(
            !tracker.observe(candidate, UNDER_FLOOR_RECOVERY_SECS * 0.5),
            "gated time must not count toward the debounce"
        );
    }

    #[test]
    fn forward_allowance_caps_at_contact() {
        let a = forward_allowance((0.0, 0.0), (5.0, 0.0), 0.7);
        assert!((a - 4.3).abs() < 1e-3, "got {a}");
    }

    #[test]
    fn forward_allowance_zero_at_or_inside_contact() {
        assert!(forward_allowance((0.0, 0.0), (0.7, 0.0), 0.7).abs() < 1e-6);

        assert_eq!(forward_allowance((0.0, 0.0), (0.4, 0.0), 0.7), 0.0);
    }

    #[test]
    fn radius_for_wire_kind_matches_state_source() {
        assert_eq!(
            radius_for_wire_kind(EntityKind::Pc),
            kuluu_session::state::MODEL_RADIUS_PC
        );
        assert_eq!(
            radius_for_wire_kind(EntityKind::Mob),
            kuluu_session::state::MODEL_RADIUS_MOB
        );
        assert_eq!(
            radius_for_wire_kind(EntityKind::Pet),
            kuluu_session::state::MODEL_RADIUS_PET
        );
    }

    #[test]
    fn leaving_a_mog_house_keeps_the_camera_turn_and_a_floor_change_drops_it() {
        const TOWN: u16 = 230;
        const TURN: f32 = 2.74;
        let mut app = App::new();
        app.init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<CameraMode>()
            .init_resource::<AutoRun>()
            .init_resource::<LockOn>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, reset_interaction_flags_on_zone_change);
        let room = kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        };
        let publish = |app: &mut App,
                       zone: Option<u16>,
                       myroom: Option<kuluu_snapshot::MyRoom>,
                       heading: u8| {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = kuluu_snapshot::Stage::InZone;
            state.snapshot.zone_id = zone;
            state.snapshot.myroom = myroom;
            state.snapshot.self_pos.heading = heading;
        };
        let turned_in_house = |app: &mut App| {
            publish(app, Some(TOWN), Some(room), 192);
            app.update();
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.yaw = kuluu_render::yaw_for_server_heading(192) + TURN;
            chase.distance = ChaseCamera::ROOM_STANDOFF;
            app.update();
        };
        let leave_by_door = |app: &mut App| {
            app.world_mut()
                .resource_mut::<kuluu_render::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::MogHouseExitRequested);
            app.update();
        };
        let cross = |app: &mut App, myroom: Option<kuluu_snapshot::MyRoom>| {
            publish(app, None, None, 0);
            app.update();
            app.update();
            publish(app, Some(TOWN), myroom, 95);
            app.update();
            app.world().resource::<ChaseCamera>().yaw - kuluu_render::yaw_for_server_heading(95)
        };

        turned_in_house(&mut app);
        leave_by_door(&mut app);
        assert!((cross(&mut app, None) - TURN).abs() < 1e-4);
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(chase.distance, ChaseCamera::ROOM_STANDOFF);
        assert!(chase.pitch > ChaseCamera::default().pitch);
        turned_in_house(&mut app);
        leave_by_door(&mut app);
        assert_eq!(cross(&mut app, Some(room)), 0.0);
        // A zone change with no door-menu request, as a GM zone change, seats the resting pose.
        turned_in_house(&mut app);
        assert_eq!(cross(&mut app, None), 0.0);
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(
            (chase.distance, chase.pitch),
            ChaseCamera::zone_in_seat(false)
        );
        // A refused request does not carry over to the next zone change.
        turned_in_house(&mut app);
        leave_by_door(&mut app);
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneLineRefused);
        app.update();
        assert_eq!(cross(&mut app, None), 0.0);
        // A town zone-in that follows a town frame starts behind the character again.
        publish(&mut app, Some(TOWN), None, 95);
        app.update();
        assert_eq!(cross(&mut app, None), 0.0);
    }

    /// The Feretory's room login seats the near eye; Mog Garden, a like instance zone with an
    /// ordinary login, and an ordinary field zone seat the resting one.
    #[test]
    fn a_room_login_seats_the_near_camera_and_other_zones_the_resting_one() {
        const FERETORY: u16 = 285;
        const MOG_GARDEN: u16 = 280;
        const WEST_RONFAURE: u16 = 100;
        let mut app = App::new();
        app.init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<CameraMode>()
            .init_resource::<AutoRun>()
            .init_resource::<LockOn>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, reset_interaction_flags_on_zone_change);
        app.update();
        for (zone, room_login) in [
            (WEST_RONFAURE, false),
            (FERETORY, true),
            (MOG_GARDEN, false),
            (FERETORY, true),
            (WEST_RONFAURE, false),
        ] {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = kuluu_snapshot::Stage::InZone;
            state.snapshot.zone_id = Some(zone);
            state.snapshot.room_login = room_login;
            app.update();
            let chase = app.world().resource::<ChaseCamera>();
            let (standoff, rise) = if room_login { (3.0, 1.0) } else { (4.0, 1.5) };
            assert_eq!(chase.distance, standoff, "zone {zone}");
            assert!(
                (chase.distance * chase.pitch.tan() - rise).abs() < 1e-5,
                "zone {zone}"
            );
        }
    }

    // An in-place re-zone keeps zone_id, so only the ZoneChanged event can trigger the
    // reference's zone-in camera pose.
    #[test]
    fn every_zone_in_restores_the_resting_camera_pose() {
        const SELBINA: u16 = 248;
        let mut app = App::new();
        app.init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<CameraMode>()
            .init_resource::<AutoRun>()
            .init_resource::<LockOn>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, reset_interaction_flags_on_zone_change);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(SELBINA);
        app.update();

        let heading = 64;
        let zone_in = |app: &mut App, mode: CameraMode| {
            *app.world_mut().resource_mut::<CameraMode>() = mode;
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.yaw = 2.0;
            chase.pitch = ChaseCamera::PITCH_MAX;
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_pos
                .heading = heading;
            app.world_mut()
                .resource_mut::<kuluu_render::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                    from: Some(SELBINA),
                    to: SELBINA,
                });
            app.update();
            let chase = app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch)
        };

        let (yaw, pitch) = zone_in(&mut app, CameraMode::Chase);
        assert_eq!(yaw, kuluu_render::yaw_for_server_heading(heading));
        assert_eq!(pitch, ChaseCamera::default().pitch);
        let (_, pitch) = zone_in(&mut app, CameraMode::FirstPerson);
        assert_eq!(pitch, kuluu_render::camera::first_person_default_pitch());

        // No new event and no zone switch: a later frame leaves the player's camera alone.
        app.world_mut().resource_mut::<ChaseCamera>().pitch = ChaseCamera::PITCH_MAX;
        app.update();
        assert_eq!(
            app.world().resource::<ChaseCamera>().pitch,
            ChaseCamera::PITCH_MAX
        );

        // A repeated zone-in keeps the seat on the seed; a zone switch drops it.
        app.world_mut().resource_mut::<ChaseCamera>().seat_rise = 3.0;
        zone_in(&mut app, CameraMode::Chase);
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 3.0);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(SELBINA + 1);
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 0.0);

        // A re-entry with the collision still loaded: the movement step grounds the new placement
        // before this system sees the zone, and the seat stays.
        let set_zone = |app: &mut App, zone: Option<u16>| {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_id = zone;
        };
        app.world_mut().resource_mut::<ChaseCamera>().seat_rise = 1.0;
        set_zone(&mut app, None);
        app.update();
        assert_eq!(app.world().resource::<ChaseCamera>().seat_rise, 0.0);
        app.world_mut().resource_mut::<ChaseCamera>().seat_rise = 3.0;
        set_zone(&mut app, Some(SELBINA + 1));
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!(chase.seat_rise, 3.0);
        assert!(chase.snap_to_anchor);
    }

    // The zone-in snapshot arrives before the new self record, with a default heading.
    #[test]
    fn a_zone_in_reseats_once_the_new_self_record_arrives() {
        const SELBINA: u16 = 248;
        const SELF_ID: u32 = 1;
        let mut app = App::new();
        app.init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<CameraMode>()
            .init_resource::<AutoRun>()
            .init_resource::<LockOn>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, reset_interaction_flags_on_zone_change);
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.self_char_id = Some(SELF_ID);
            state.snapshot.zone_id = Some(SELBINA - 1);
            state.snapshot.entities.push(ent(SELF_ID, 0.0, 0.0));
        }
        app.update();
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.zone_id = Some(SELBINA);
            state.snapshot.entities.clear();
        }
        app.update();
        let before = app.world().resource::<ChaseCamera>().yaw;
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.self_pos.heading = 192;
            state.snapshot.entities.push(ent(SELF_ID, 0.0, 0.0));
        }
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert_ne!(before, kuluu_render::yaw_for_server_heading(192));
        assert_eq!(chase.yaw, kuluu_render::yaw_for_server_heading(192));
        assert!(chase.snap_to_anchor);
    }

    #[test]
    fn cursor_target_publishes_selection_and_clear_without_a_combat_action() {
        let (mut app, mut rx) = target_dispatch_app();
        app.add_systems(PostUpdate, publish_cursor_target_system);
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.zone_id = Some(230);
        state.snapshot.entities[0].act_index = 142;
        state.snapshot.self_server_status = 0;

        app.update();
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::SetCursorTarget {
                zone_id: 230,
                target_index: 0,
            }
        );
        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.update();
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::SetCursorTarget {
                zone_id: 230,
                target_index: 142,
            }
        );
        app.update();
        assert!(rx.try_recv().is_err());
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::SetCursorTarget {
                zone_id: 230,
                target_index: 0,
            }
        );
    }

    fn target_dispatch_app() -> (App, mpsc::Receiver<AgentCommand>) {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel(32);
        app.init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<LockOn>()
            .init_resource::<InputMode>()
            .init_resource::<SubmittedSwitch>()
            .insert_resource(CommandTx(tx))
            .add_systems(
                Update,
                (
                    kuluu_render::scene::apply_server_retarget_system,
                    dispatch_target_change_system,
                )
                    .chain(),
            );
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = vec![ent(11, 0.0, 0.0), ent(22, 0.0, 0.0)];
        state.snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
        state.dirty = true;
        (app, rx)
    }

    /// The map server rejects ChangeTarget from a player who is not engaged,
    /// so targeting, clearing and chat outside combat send nothing.
    #[test]
    fn target_changes_outside_combat_stay_local() {
        let (mut app, mut commands) = target_dispatch_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = 0;
        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.update();
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(commands.try_recv().is_err());
    }

    /// An engaged switch sends one ChangeTarget; touching `Target` without
    /// changing the id sends no repeat.
    #[test]
    fn an_engaged_switch_sends_one_change_target() {
        let (mut app, mut commands) = target_dispatch_app();
        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.update();
        app.world_mut().resource_mut::<Target>().set_changed();
        app.update();
        assert!(matches!(
            commands.try_recv(),
            Ok(AgentCommand::Action {
                target_id: 11,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
        assert!(commands.try_recv().is_err(), "no repeat for the same id");
    }

    /// `/assist` is the case that needs the round trip: `battleutils::
    /// assistTarget` pushes s2c 0x058 without touching `m_battleTarget`
    /// (vendor/server/src/map/utils/battleutils.cpp assistTarget), so the c2s 0x01A
    /// ChangeTarget this dispatch sends back is what actually moves the server's
    /// battle target (vendor/server/src/map/ai/ai_container.cpp CAIContainer::Internal_ChangeTarget calls
    /// `SetBattleTargetID` for an engaged player). Swallowing it would leave
    /// `CAttackState` swinging at the old mob.
    #[test]
    fn a_server_retarget_is_forwarded_as_change_target() {
        let (mut app, mut commands) = target_dispatch_app();
        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.update();
        while commands.try_recv().is_ok() {}

        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                target_id: Some(22),
            });
        app.update();

        assert_eq!(app.world().resource::<Target>().id, Some(22));
        assert!(matches!(
            commands.try_recv(),
            Ok(AgentCommand::Action {
                target_id: 22,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
    }

    /// A repeat 0x058 for the target we already have must not deref `Target` at
    /// all: LSB pushes one per `CPlayerController::Engage` and one per
    /// `CAttackState::UpdateTarget` auto-target, and every change-detection tick
    /// costs a c2s ChangeTarget.
    #[test]
    fn a_repeat_server_retarget_sends_nothing() {
        let (mut app, mut commands) = target_dispatch_app();
        app.world_mut().resource_mut::<Target>().id = Some(22);
        app.update();
        while commands.try_recv().is_ok() {}

        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                target_id: Some(22),
            });
        app.update();

        assert!(
            commands.try_recv().is_err(),
            "a retarget onto the current target must not resend ChangeTarget"
        );
    }

    /// Player targeting input after a server retarget still reaches the wire.
    #[test]
    fn a_local_retarget_after_a_server_retarget_is_still_sent() {
        let (mut app, mut commands) = target_dispatch_app();
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                target_id: Some(22),
            });
        app.update();
        while commands.try_recv().is_ok() {}

        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.update();
        assert!(matches!(
            commands.try_recv(),
            Ok(AgentCommand::Action {
                target_id: 11,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
    }

    /// A server push and a local pick in the same frame leave one ChangeTarget for the final
    /// target, whichever is applied last.
    #[test]
    fn a_server_and_a_local_retarget_in_one_frame_send_one_change_target() {
        fn pick_locally(mut target: ResMut<Target>, mut done: Local<bool>) {
            if !std::mem::replace(&mut *done, true) {
                target.id = Some(11);
            }
        }
        for local_last in [false, true] {
            let (mut app, mut commands) = target_dispatch_app();
            if local_last {
                app.add_systems(
                    Update,
                    pick_locally
                        .after(kuluu_render::scene::apply_server_retarget_system)
                        .before(dispatch_target_change_system),
                );
            } else {
                app.add_systems(
                    Update,
                    pick_locally.before(kuluu_render::scene::apply_server_retarget_system),
                );
            }
            app.world_mut()
                .resource_mut::<kuluu_render::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::TargetChanged {
                    target_id: Some(22),
                });
            app.update();

            let expected = if local_last { 11 } else { 22 };
            assert_eq!(app.world().resource::<Target>().id, Some(expected));
            assert!(matches!(
                commands.try_recv(),
                Ok(AgentCommand::Action {
                    target_id,
                    kind: ActionKind::ChangeTarget,
                    ..
                }) if target_id == expected
            ));
            assert!(commands.try_recv().is_err());
        }
    }

    fn ent(id: u32, x: f32, y: f32) -> WireEntity {
        ent_xyz(id, x, y, 0.0)
    }

    fn ent_xyz(id: u32, x: f32, y: f32, z: f32) -> WireEntity {
        WireEntity {
            id,
            act_index: 0,
            kind: EntityKind::Mob,
            name: None,
            pos: WireVec3 { x, y, z },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[derive(Default)]
    struct MoveKeys {
        forward: bool,
        backward: bool,
        turn_left: bool,
        turn_right: bool,
        rotate_left: bool,
        autorun: bool,
        locked: bool,
    }

    fn resolve(k: MoveKeys) -> ResolvedMoveInputs {
        resolve_move_inputs(
            k.forward,
            k.backward,
            k.turn_left,
            k.turn_right,
            false,
            false,
            k.rotate_left,
            false,
            k.autorun,
            k.locked,
        )
    }

    /// The movement vector `deg` degrees off the aim, in the actor's own frame.
    fn move_at(deg: f32) -> (f32, f32) {
        let (sin, cos) = deg.to_radians().sin_cos();
        (cos, sin)
    }

    #[test]
    fn move_dir_buckets_split_at_the_retail_45_degree_quadrants() {
        for deg in [0.0, 20.0, -20.0, 44.0, -44.0] {
            let (f, s) = move_at(deg);
            assert_eq!(
                move_vec_dir_id(f, s),
                MoveDirId::Forward,
                "{deg} degrees off the aim is the forward quadrant"
            );
        }
        for deg in [46.0, 90.0, 134.0, -46.0, -90.0, -134.0] {
            let (f, s) = move_at(deg);
            assert_eq!(
                move_vec_dir_id(f, s),
                MoveDirId::Side,
                "{deg} degrees off the aim is a side quadrant"
            );
        }
        for deg in [136.0, 180.0, -136.0] {
            let (f, s) = move_at(deg);
            assert_eq!(
                move_vec_dir_id(f, s),
                MoveDirId::Backward,
                "{deg} degrees off the aim is the backward quadrant"
            );
        }
        assert_eq!(move_vec_dir_id(0.0, 0.0), MoveDirId::Forward);
    }

    /// Both keyboard diagonals sit exactly on retail's `>= 0` tie-break, so
    /// the bucket is decided by the sign pair, not by float noise: the
    /// forward ones take the run speed, the backward ones the side step.
    /// The retail tie side is unverified.
    #[test]
    fn diagonal_holds_land_on_retail_side_of_the_bucket_tie() {
        for strafe in [1.0, -1.0] {
            assert_eq!(
                move_vec_dir_id(1.0, strafe),
                MoveDirId::Forward,
                "an exact 45-degree diagonal is retail's id 1"
            );
            assert_eq!(
                move_vec_dir_id(-1.0, strafe),
                MoveDirId::Side,
                "an exact 135-degree diagonal is retail's id 2 or 4"
            );
        }
    }

    /// The wire speed LSB sends an unmounted PC: a 5 y/s run.
    const BASE_SPEED: u8 = kuluu_session::state::BASE_PACKET_SPEED;
    const BASE_RUN_YPS: f32 = 5.0;

    fn close(got: f32, want: f32) -> bool {
        (got - want).abs() < 1e-4
    }

    #[test]
    fn free_run_is_full_speed_in_every_direction() {
        assert_eq!(move_speed_yps(BASE_SPEED, false), BASE_RUN_YPS);
        assert_eq!(move_step_speed_yps(None, BASE_SPEED, 1.0, false), 5.0);
        assert_eq!(move_step_speed_yps(None, BASE_SPEED, 1.0, true), 10.0);
        for dir in [MoveDirId::Side, MoveDirId::Backward] {
            assert!(
                move_step_speed_yps(Some(dir), BASE_SPEED, 1.0, false) < BASE_RUN_YPS,
                "the locked-on {dir:?} step is the only one retail slows"
            );
        }
        let walk = WALK_LOCK.scale();
        assert!(close(
            move_step_speed_yps(None, BASE_SPEED, walk, false),
            BASE_RUN_YPS / 3.0
        ));
    }

    const WALK_LOCK: kuluu_render::combat_stance::WalkMode =
        kuluu_render::combat_stance::WalkMode { walking: true };

    /// The forward walk-lock and the locked-on backpedal are both retail's
    /// GetWalkSpeed, a third of the raw packet speed; the two paths through
    /// `move_step_speed_yps` must not drift into two walk speeds.
    /// That retail uses one walk speed for both is unverified.
    #[test]
    fn walk_lock_forward_and_locked_backpedal_share_one_walk_speed() {
        for speed in [BASE_SPEED, 80, 255] {
            let forward = move_step_speed_yps(None, speed, WALK_LOCK.scale(), false);
            let backpedal = move_step_speed_yps(Some(MoveDirId::Backward), speed, 1.0, false);
            let want = move_speed_yps(speed, false) / 3.0;
            assert!(
                close(forward, backpedal) && close(forward, want),
                "speed {speed}: forward walk {forward}, backpedal {backpedal}, want {want}"
            );
        }
    }

    /// The side step paces the vertical merge when it outruns the walk; a
    /// free run does not lose its own pace to a slower step.
    #[test]
    fn locked_steps_pace_the_vertical_merge_when_they_outrun_the_walk() {
        let walk = WALK_LOCK.scale();
        let merge = BASE_RUN_YPS * walk;
        let side = move_step_speed_yps(Some(MoveDirId::Side), BASE_SPEED, walk, false);
        assert!(
            side > merge,
            "the absolute side step outruns the walk-locked merge: {side} vs {merge}"
        );
        assert_eq!(ground_merge_pace_yps(merge, side), side);
        assert_eq!(
            ground_merge_pace_yps(
                BASE_RUN_YPS,
                move_step_speed_yps(None, BASE_SPEED, 1.0, false)
            ),
            BASE_RUN_YPS
        );
    }

    /// The locked-on side step is a sixteenth of a yalm per 1/60 s tick
    /// (3.75 y/s, three quarters of the 5 y/s base run); backwards is
    /// GetWalkSpeed(), a third of the run (1.667 y/s). Mounted doubles the
    /// run and halves the side divisor, so the side step keeps the same
    /// three-quarter ratio; the backward step doubles out of its /30 tick
    /// divisor. The side step is an absolute per-tick length, so a speed buff
    /// does not widen it the way it widens the run. Bound sets speed 0: the
    /// absolute side step must not walk out of it.
    #[test]
    fn locked_on_directional_speeds_match_retail() {
        assert_eq!(
            move_step_speed_yps(Some(MoveDirId::Forward), BASE_SPEED, 1.0, false),
            BASE_RUN_YPS
        );
        assert_eq!(
            move_step_speed_yps(Some(MoveDirId::Side), BASE_SPEED, 1.0, false),
            3.75
        );
        let back = move_step_speed_yps(Some(MoveDirId::Backward), BASE_SPEED, 1.0, false);
        assert!(
            close(back, 1.666_666_7),
            "locked backpedal is 1.667 y/s, got {back}"
        );

        assert_eq!(move_speed_yps(BASE_SPEED, true), 10.0);
        assert_eq!(
            move_step_speed_yps(Some(MoveDirId::Forward), BASE_SPEED, 1.0, true),
            10.0
        );
        assert_eq!(
            move_step_speed_yps(Some(MoveDirId::Side), BASE_SPEED, 1.0, true),
            7.5
        );
        let back_mounted = move_step_speed_yps(Some(MoveDirId::Backward), BASE_SPEED, 1.0, true);
        assert!(
            close(back_mounted, 3.333_333_3),
            "mounted backpedal is 3.333 y/s, got {back_mounted}"
        );

        const BUFFED_SPEED: u8 = 80;
        assert_eq!(move_speed_yps(BUFFED_SPEED, false), 8.0);
        assert_eq!(
            move_step_speed_yps(Some(MoveDirId::Side), BUFFED_SPEED, 1.0, false),
            3.75
        );

        for dir in [MoveDirId::Forward, MoveDirId::Side, MoveDirId::Backward] {
            assert_eq!(move_step_speed_yps(Some(dir), 0, 1.0, false), 0.0);
        }
    }

    /// StepControl doubles the run and clamps it at 30 y/s, but the backward
    /// case reads GetWalkSpeed(), which neither the doubling nor the clamp
    /// touches - only its /30 mounted tick divisor doubles it. A wire speed
    /// whose mounted run clamps therefore still backpedals at 2 * 25.5/3.
    #[test]
    fn mounted_backpedal_is_the_uncapped_walk_speed() {
        const CLAMPING_SPEED: u8 = 255;
        assert_eq!(
            move_speed_yps(CLAMPING_SPEED, true),
            kuluu_session::state::MAX_MOVE_SPEED_YPS
        );
        let back = move_step_speed_yps(Some(MoveDirId::Backward), CLAMPING_SPEED, 1.0, true);
        assert!(close(back, 17.0), "mounted backpedal is 17 y/s, got {back}");
    }

    /// Retail's per-tick lengths, restated independently of the constants under
    /// test: a 5 y/s run over a 60 Hz movement tick is a twelfth of a yalm, and
    /// a locked-on side step is a flat sixteenth.
    /// The retail lengths are unverified.
    const RUN_STEP: f32 = 5.0 / 60.0;
    const LOCKED_SIDE_STEP: f32 = 1.0 / 16.0;
    /// The locked-on backpedal is the walk speed, a third of the run.
    const LOCKED_BACK_STEP: f32 = (5.0 / 3.0) / 60.0;

    /// Far enough that `lock_forward_allowance` does not clamp the step under test.
    const DRIVE_TARGET_DIST: f32 = 30.0;
    /// Strafe has no default binding; the drive harness gives it a free key.
    const DRIVE_STRAFE_LEFT: KeyCode = KeyCode::KeyX;

    fn held_tick_yalms(locked: bool, keys: &[KeyCode]) -> f32 {
        held_tick_yalms_toward(locked, keys, 0)
    }

    /// Yalms the real movement system advances the player over one retail tick
    /// with `keys` held, standing on a flat floor at the base run speed, with
    /// the lock-on target `DRIVE_TARGET_DIST` away along `target_heading`. The
    /// fixed clock is pinned to the tick this harness advances by: bevy's own
    /// 64 Hz default otherwise overwrites the delta whenever wall-clock time
    /// lets a fixed step run inside `app.update()`. The first held tick turns
    /// the body onto the run heading; the measured step is the settled one
    /// after it.
    fn held_tick_yalms_toward(locked: bool, keys: &[KeyCode], target_heading: u8) -> f32 {
        let (mut app, _rx) = movement_app();
        app.insert_resource(slab_collision(0.0));
        app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64));
        app.world_mut()
            .resource_mut::<Bindings>()
            .insert(Action::StrafeLeft, KeyBind::new(DRIVE_STRAFE_LEFT));
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.speed = kuluu_session::state::BASE_PACKET_SPEED;
            let (tx, ty) = heading_to_forward(target_heading);
            scene
                .snapshot
                .entities
                .push(ent(2, tx * DRIVE_TARGET_DIST, ty * DRIVE_TARGET_DIST));
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        if locked {
            app.world_mut().resource_mut::<LockOn>().target_id = Some(2);
        }
        fn tick(app: &mut App) {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
            app.update();
        }
        tick(&mut app);
        for key in keys {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(*key);
        }
        tick(&mut app);
        let before = app.world().resource::<LocalPlayerPrediction>().pos;
        tick(&mut app);
        let after = app.world().resource::<LocalPlayerPrediction>().pos;
        Vec2::new(after.x - before.x, after.y - before.y).length()
    }

    #[test]
    fn directional_scaling_applies_only_while_locked_on() {
        for keys in [
            vec![KeyCode::KeyW],
            vec![KeyCode::KeyS],
            vec![DRIVE_STRAFE_LEFT],
        ] {
            let got = held_tick_yalms(false, &keys);
            assert!(
                close(got, RUN_STEP),
                "free run is full speed in every direction: {keys:?} moved {got}, want {RUN_STEP}"
            );
        }

        let forward = held_tick_yalms(true, &[KeyCode::KeyW]);
        assert!(
            close(forward, RUN_STEP),
            "locked forward keeps the run speed, got {forward}"
        );
        let side = held_tick_yalms(true, &[KeyCode::KeyA]);
        assert!(
            close(side, LOCKED_SIDE_STEP),
            "locked side-step is a sixteenth of a yalm per tick, got {side}"
        );
        let back = held_tick_yalms(true, &[KeyCode::KeyS]);
        assert!(
            close(back, LOCKED_BACK_STEP),
            "locked backpedal is the walk speed, got {back}"
        );
    }

    /// Both keyboard diagonals sit exactly on the bucket tie-break (unverified
    /// lead for the reference's rule), so the travel must not depend on where the
    /// target - and with it the body heading the movement vector is built from -
    /// happens to sit: W+A is the forward bucket at the full run, S+A a side one at
    /// the flat sixteenth. A heading-dependent answer here is the float-noise bug.
    #[test]
    fn locked_diagonals_keep_one_speed_whatever_the_heading() {
        for heading in [0u8, 37, 96, 200] {
            let ahead = held_tick_yalms_toward(true, &[KeyCode::KeyW, KeyCode::KeyA], heading);
            assert!(
                close(ahead, RUN_STEP),
                "locked W+A is the run step from heading {heading}, got {ahead}"
            );
            let behind = held_tick_yalms_toward(true, &[KeyCode::KeyS, KeyCode::KeyA], heading);
            assert!(
                close(behind, LOCKED_SIDE_STEP),
                "locked S+A is the side step from heading {heading}, got {behind}"
            );
        }
    }

    /// Retail gates the bucket on the IsParallelMove flag and measures the
    /// move vector against the actor's own resolved rotation, not the target's
    /// position, so a lock on an entity the snapshot has dropped still
    /// backpedals at the walk speed off the last aimed heading.
    /// The retail gate is unverified implementation history.
    #[test]
    fn directional_scaling_follows_the_lock_flag_not_the_snapshot_target() {
        let (mut app, _rx) = movement_app();
        app.insert_resource(slab_collision(0.0));
        app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64));
        let file_id = {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.self_pos.speed = kuluu_session::state::BASE_PACKET_SPEED;
            kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
        };
        app.world_mut()
            .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id = file_id;
        app.world_mut().resource_mut::<LockOn>().target_id = Some(2);
        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
            app.update();
        };
        tick(&mut app);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyS);
        tick(&mut app);
        let before = app.world().resource::<LocalPlayerPrediction>().pos;
        tick(&mut app);
        let after = app.world().resource::<LocalPlayerPrediction>().pos;
        let got = Vec2::new(after.x - before.x, after.y - before.y).length();
        assert!(
            close(got, LOCKED_BACK_STEP),
            "a lock on a missing entity still scales the step, got {got}"
        );
    }

    #[test]
    fn unlocked_turn_steers_not_strafes_not_rotates() {
        let r = resolve(MoveKeys {
            turn_left: true,
            ..Default::default()
        });
        assert_eq!(r.steer, -1);
        assert_eq!(r.strafe, 0);
        assert_eq!(r.rotate_dir, 0);
        assert_eq!(r.forward, 0);
    }

    #[test]
    fn mounted_speed_doubles_and_clamps_like_retail() {
        // LSB defaults: 50 on foot, 40 mounted. Without the client-side doubling
        // the mount would be the slower of the two.
        assert_eq!(move_speed_yps(50, false), 5.0);
        assert_eq!(move_speed_yps(40, true), 8.0);
        assert!(move_speed_yps(40, true) > move_speed_yps(50, false));

        // ControllableActor.cpp clamps after doubling, so the cap is only ever
        // reachable mounted (an unmounted u8 tops out at 25.5).
        assert_eq!(move_speed_yps(u8::MAX, false), 25.5);
        assert_eq!(
            move_speed_yps(u8::MAX, true),
            kuluu_session::state::MAX_MOVE_SPEED_YPS
        );

        // Bound sets speed 0; doubling must not conjure movement.
        assert_eq!(move_speed_yps(0, true), 0.0);
    }

    #[test]
    fn unlocked_forward_plus_turn_steers_at_full_speed() {
        let r = resolve(MoveKeys {
            forward: true,
            turn_left: true,
            ..Default::default()
        });
        assert_eq!(r.forward, 1);
        assert_eq!(r.steer, -1);
        assert_eq!(r.strafe, 0, "unlocked W+A must not strafe");
    }

    #[test]
    fn unlocked_backward_steers_toward_camera_full_speed() {
        let r = resolve(MoveKeys {
            backward: true,
            ..Default::default()
        });
        assert_eq!(r.forward, -1, "S feeds the camera-relative steer, no flip");
        assert_eq!(r.strafe, 0);
    }

    #[test]
    fn locked_backward_backpedals() {
        let r = resolve(MoveKeys {
            backward: true,
            locked: true,
            ..Default::default()
        });
        assert_eq!(r.forward, -1);
        assert_eq!(r.steer, 0);
    }

    #[test]
    fn locked_turn_strafes_not_steers() {
        let r = resolve(MoveKeys {
            turn_right: true,
            locked: true,
            ..Default::default()
        });
        assert_eq!(r.strafe, 1);
        assert_eq!(r.steer, 0);
    }

    /// The lock flag must reach animation selection through the pose intent: it alone arms the
    /// locked look-at in the pose pass, which keeps the head and chest on the target through a side
    /// step. Without it a walker that squares correctly on the target still leaves them off it.
    #[test]
    fn locked_side_step_covers_the_reference_arc_in_one_and_a_half_seconds() {
        // Live 2026-12-14: the reference side-step chord over a 1.5 s hold was 5.58 yalms,
        // and Kuluu sampled 5.57 at 30 fps (docs/locked-strafe-observation-20261214.md).
        let yps = move_step_speed_yps(Some(MoveDirId::Side), 50, 1.0, false);
        let frames = (1.5_f32 * 30.0) as u32;
        let covered: f32 = (0..frames).map(|_| yps / 30.0).sum();
        assert!((covered - 5.625).abs() < 0.01, "got {covered}");
    }

    #[test]
    fn locked_side_step_reports_the_lock_in_pose_intent() {
        use kuluu_render::combat_stance::SelfMoveIntent;
        let mut drive = MoveDrive::new();
        // The latch state the toggle system would leave behind; this harness drives dispatch directly.
        *drive.app.world_mut().resource_mut::<LockOn>() = LockOn {
            target_id: Some(1),
            ..Default::default()
        };
        drive.press(KeyCode::KeyD);
        for _ in 0..SETTLE_TICKS {
            drive.tick();
            let intent = *drive.app.world().resource::<SelfMoveIntent>();
            assert!(intent.moving, "held D keeps the actor moving");
            assert_ne!(
                intent.strafe, 0.0,
                "locked turn-right travels on the strafe axis"
            );
            assert!(
                intent.locked,
                "a locked-on side step must arm the locked look-at in pose intent"
            );
        }

        drive.release(KeyCode::KeyD);
        drive.tick();
        *drive.app.world_mut().resource_mut::<LockOn>() = LockOn::default();
        drive.press(KeyCode::KeyD);
        for _ in 0..3 {
            drive.tick();
            assert!(
                !drive.app.world().resource::<SelfMoveIntent>().locked,
                "free motion never arms the locked look-at"
            );
        }
    }

    /// A lock takes the camera keys away: the arrows neither turn nor tilt a locked
    /// camera, while the pad stick still turns it. Unlocked, the arrows turn and tilt
    /// it again. Unverified lead: does the reference keep reading that analog axis?
    #[test]
    fn camera_keys_leave_a_locked_camera_alone() {
        const ARROWS: [KeyCode; 4] = [
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
        ];
        let mut drive = MoveDrive::new();
        let aim = |drive: &MoveDrive| {
            let chase = drive.app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch)
        };
        let hold = |drive: &mut MoveDrive, key: KeyCode| {
            drive.press(key);
            drive.tick();
            drive.tick();
            drive.release(key);
            drive.tick();
        };

        *drive.app.world_mut().resource_mut::<LockOn>() = LockOn {
            target_id: Some(1),
            ..Default::default()
        };
        let locked = aim(&drive);
        for key in ARROWS {
            hold(&mut drive, key);
            assert_eq!(aim(&drive), locked, "{key:?} moved the locked camera");
        }
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .camera = Vec2::X;
        drive.tick();
        assert_ne!(
            drive.camera_yaw(),
            locked.0,
            "the stick turns a locked camera"
        );
        drive
            .app
            .world_mut()
            .resource_mut::<super::super::gamepad_input::PadStickIntent>()
            .camera = Vec2::ZERO;
        drive.tick();

        *drive.app.world_mut().resource_mut::<LockOn>() = LockOn::default();
        for key in ARROWS {
            let before = aim(&drive);
            hold(&mut drive, key);
            assert_ne!(aim(&drive), before, "{key:?} turns a free camera");
        }
    }

    /// Under every preset, a reel-bound key turns neither the camera nor the character during
    /// the fight, and a camera key outside the reel binds still turns the camera
    /// (docs/fishing-paired-observations-implement-2660-w50-20261219.json).
    #[test]
    fn reel_keys_leave_the_camera_alone_during_a_fish_fight() {
        use kuluu_render::keybinds::Preset;

        let fighting = kuluu_snapshot::SelfFishing {
            phase: 1,
            fish_max: 0,
            fish_hp: 0,
            arrow: None,
            size: None,
        };
        let aim = |drive: &MoveDrive| {
            let chase = drive.app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch)
        };
        let hold = |drive: &mut MoveDrive, key: KeyCode| {
            drive.press(key);
            let first = drive.tick().0;
            let second = drive.tick().0;
            drive.release(key);
            let third = drive.tick().0;
            (first, second, third)
        };

        for preset in [Preset::Compact1, Preset::Compact2, Preset::Standard] {
            let bindings = preset.bindings();
            let mut drive = MoveDrive::new();
            drive.app.world_mut().insert_resource(bindings.clone());

            let reel_left = bindings.get(Action::FishingReelLeft).expect("reel left");
            let reel_right = bindings.get(Action::FishingReelRight).expect("reel right");
            if bindings.matches_keycode(Action::CameraYawLeft, reel_left.key)
                || bindings.matches_keycode(Action::CameraYawRight, reel_left.key)
            {
                let free = aim(&drive);
                hold(&mut drive, reel_left.key);
                assert_ne!(
                    aim(&drive),
                    free,
                    "{preset:?} {reel_left:?} turns the free camera"
                );
            }

            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_fishing = Some(fighting);
            let before = aim(&drive);
            let before_heading = drive
                .app
                .world()
                .resource::<SceneState>()
                .snapshot
                .self_pos
                .heading;
            for key in [reel_left.key, reel_right.key] {
                let headings = hold(&mut drive, key);
                assert_eq!(
                    aim(&drive),
                    before,
                    "{preset:?} reel key {key:?} moved the camera during the fight"
                );
                assert_eq!(
                    headings,
                    (before_heading, before_heading, before_heading),
                    "{preset:?} reel key {key:?} turned the character during the fight"
                );
            }

            let camera_key = [
                Action::CameraYawLeft,
                Action::CameraYawRight,
                Action::CameraPitchUp,
                Action::CameraPitchDown,
            ]
            .into_iter()
            .find_map(|action| {
                let key = bindings.get(action)?.key;
                (!bindings.matches_keycode(Action::FishingReelLeft, key)
                    && !bindings.matches_keycode(Action::FishingReelRight, key))
                .then_some(key)
            })
            .expect("a camera key outside the reel binds");
            hold(&mut drive, camera_key);
            assert_ne!(
                aim(&drive),
                before,
                "{preset:?} camera key {camera_key:?} stayed still during the fight"
            );
        }
    }

    /// The camera keys follow the Mouse/Cam. axis choices. A normal left arrow turns the view
    /// right (the eye orbits toward -yaw) and a normal up arrow lifts the eye; inverted, each turns
    /// the other way. A fresh character's inverted third-person axes are the default.
    #[test]
    fn camera_arrows_follow_the_axis_choices() {
        use kuluu_render::camera::{AxisSense, CameraAxes};
        let turn = |axes: CameraAxes, key: KeyCode| {
            let mut drive = MoveDrive::new();
            drive.app.world_mut().insert_resource(axes);
            let before = {
                let chase = drive.app.world().resource::<ChaseCamera>();
                (chase.yaw, chase.pitch)
            };
            drive.press(key);
            drive.tick();
            drive.tick();
            drive.release(key);
            drive.tick();
            let chase = drive.app.world().resource::<ChaseCamera>();
            (chase.yaw - before.0, chase.pitch - before.1)
        };
        let normal = CameraAxes {
            third_person_x: AxisSense::Normal,
            third_person_y: AxisSense::Normal,
            ..CameraAxes::default()
        };
        assert!(
            turn(normal, KeyCode::ArrowLeft).0 < 0.0,
            "normal left turns the view right"
        );
        assert!(
            turn(normal, KeyCode::ArrowRight).0 > 0.0,
            "normal right turns the view left"
        );
        assert!(
            turn(normal, KeyCode::ArrowUp).1 > 0.0,
            "normal up lifts the eye"
        );
        let default = CameraAxes::default();
        assert!(
            turn(default, KeyCode::ArrowLeft).0 > 0.0,
            "inverted left turns the view left"
        );
        assert!(
            turn(default, KeyCode::ArrowRight).0 < 0.0,
            "inverted right turns the view right"
        );
        assert!(
            turn(default, KeyCode::ArrowUp).1 < 0.0,
            "inverted up lowers the eye"
        );
    }

    /// Every Normal/Inverted combination of one view's axes, after the defaults.
    fn axis_choice_cases(first_person: bool) -> Vec<kuluu_render::camera::CameraAxes> {
        use kuluu_render::camera::{AxisSense, CameraAxes};
        let senses = [AxisSense::Normal, AxisSense::Inverted];
        let mut cases = vec![CameraAxes::default()];
        for x in senses {
            for y in senses {
                cases.push(if first_person {
                    CameraAxes {
                        first_person_x: x,
                        first_person_y: y,
                        ..CameraAxes::default()
                    }
                } else {
                    CameraAxes {
                        third_person_x: x,
                        third_person_y: y,
                        ..CameraAxes::default()
                    }
                });
            }
        }
        cases
    }

    /// The right stick turns the chase camera as the equivalent camera key does under every
    /// third-person axis choice: stick right as the right key, stick up as the up key.
    #[test]
    fn chase_pad_stick_follows_the_camera_key_axes() {
        use super::super::gamepad_input::PadStickIntent;
        use kuluu_render::camera::AxisSense;
        let aim = |drive: &MoveDrive| {
            let chase = drive.app.world().resource::<ChaseCamera>();
            (chase.yaw, chase.pitch)
        };
        let by_key = |axes, key: KeyCode| {
            let mut drive = MoveDrive::new();
            drive.app.world_mut().insert_resource(axes);
            let before = aim(&drive);
            drive.press(key);
            drive.tick();
            drive.tick();
            drive.release(key);
            drive.tick();
            let after = aim(&drive);
            (after.0 - before.0, after.1 - before.1)
        };
        let by_stick = |axes, stick: Vec2| {
            let mut drive = MoveDrive::new();
            drive.app.world_mut().insert_resource(axes);
            let before = aim(&drive);
            drive
                .app
                .world_mut()
                .resource_mut::<PadStickIntent>()
                .camera = stick;
            drive.tick();
            drive.tick();
            drive
                .app
                .world_mut()
                .resource_mut::<PadStickIntent>()
                .camera = Vec2::ZERO;
            drive.tick();
            let after = aim(&drive);
            (after.0 - before.0, after.1 - before.1)
        };
        for axes in axis_choice_cases(false) {
            let yaw = by_stick(axes, Vec2::X).0;
            let pitch = by_stick(axes, Vec2::Y).1;
            assert!(
                yaw != 0.0 && pitch != 0.0,
                "{axes:?}: the stick turns the camera"
            );
            assert_eq!(
                yaw.signum(),
                by_key(axes, KeyCode::ArrowRight).0.signum(),
                "{axes:?}: stick right turns as the right key"
            );
            assert_eq!(
                pitch.signum(),
                by_key(axes, KeyCode::ArrowUp).1.signum(),
                "{axes:?}: stick up tilts as the up key"
            );
            // The eye orbits toward +yaw, which turns the view left; a lowered eye tilts it up.
            assert_eq!(yaw < 0.0, axes.third_person_x == AxisSense::Inverted);
            assert_eq!(pitch < 0.0, axes.third_person_y == AxisSense::Inverted);
        }
    }

    /// A held camera key replaces the stick on its own axis instead of adding to it.
    #[test]
    fn a_held_camera_key_wins_over_the_stick() {
        use super::super::gamepad_input::PadStickIntent;
        let turn = |key: KeyCode, stick: Vec2| {
            let mut drive = MoveDrive::new();
            let before = drive.app.world().resource::<ChaseCamera>().yaw;
            drive.press(key);
            drive
                .app
                .world_mut()
                .resource_mut::<PadStickIntent>()
                .camera = stick;
            drive.tick();
            drive.tick();
            drive.app.world().resource::<ChaseCamera>().yaw - before
        };
        let alone = turn(KeyCode::ArrowLeft, Vec2::ZERO);
        assert!(alone != 0.0);
        for stick in [Vec2::X, Vec2::NEG_X, Vec2::X * 0.4] {
            assert_eq!(turn(KeyCode::ArrowLeft, stick), alone, "{stick}");
        }
    }

    /// In first person the right stick feeds the aim as the equivalent camera key does under every
    /// first-person axis choice.
    #[test]
    fn first_person_pad_stick_follows_the_camera_key_axes() {
        use super::super::gamepad_input::PadStickIntent;
        use kuluu_render::camera::AxisSense;
        use kuluu_render::first_person_aim::FirstPersonAimInput;
        let drive_in = |axes| {
            let mut drive = MoveDrive::new();
            drive
                .app
                .insert_resource(axes)
                .insert_resource(CameraMode::FirstPerson)
                .init_resource::<FirstPersonAimInput>();
            drive
        };
        let aim_input = |drive: &MoveDrive| {
            drive
                .app
                .world()
                .resource::<FirstPersonAimInput>()
                .keyboard_pad
        };
        let by_key = |axes, key: KeyCode| {
            let mut drive = drive_in(axes);
            drive.press(key);
            drive.tick();
            aim_input(&drive)
        };
        let by_stick = |axes, stick: Vec2| {
            let mut drive = drive_in(axes);
            drive
                .app
                .world_mut()
                .resource_mut::<PadStickIntent>()
                .camera = stick;
            drive.tick();
            aim_input(&drive)
        };
        for axes in axis_choice_cases(true) {
            let right = by_stick(axes, Vec2::X);
            let up = by_stick(axes, Vec2::Y);
            assert_eq!(
                right,
                by_key(axes, KeyCode::ArrowRight),
                "{axes:?}: stick right"
            );
            assert_eq!(up, by_key(axes, KeyCode::ArrowUp), "{axes:?}: stick up");
            let x = match axes.first_person_x {
                AxisSense::Normal => -1.0,
                AxisSense::Inverted => 1.0,
            };
            let y = match axes.first_person_y {
                AxisSense::Normal => 1.0,
                AxisSense::Inverted => -1.0,
            };
            assert_eq!(right, Vec2::new(x, 0.0), "{axes:?}: stick right aim input");
            assert_eq!(up, Vec2::new(0.0, y), "{axes:?}: stick up aim input");
        }
    }

    /// The horizon tilts from Ctrl+Up, Alt+Up and Ctrl+Down as from the bare arrows, and Home
    /// returns a swung camera behind the character. Reference observation:
    /// docs/settings-bindings-paired-observations-survey-131d-w293-20261207.json.
    #[test]
    fn ctrl_alt_tilt_and_home_return_camera() {
        let mut drive = MoveDrive::new();
        let tap = |drive: &mut MoveDrive, mods: &[KeyCode], key: KeyCode| {
            for m in mods {
                drive.press(*m);
            }
            drive.press(key);
            drive.tick();
            drive.tick();
            drive.release(key);
            for m in mods {
                drive.release(*m);
            }
            drive.tick();
        };
        let pitch = |drive: &MoveDrive| drive.app.world().resource::<ChaseCamera>().pitch;
        let bare = |drive: &mut MoveDrive, key: KeyCode| {
            let before = pitch(drive);
            tap(drive, &[], key);
            pitch(drive) > before
        };
        let bare_up_raises = bare(&mut drive, KeyCode::ArrowUp);
        let bare_down_raises = bare(&mut drive, KeyCode::ArrowDown);
        assert_ne!(bare_up_raises, bare_down_raises);
        for (mods, key, raises) in [
            (vec![KeyCode::ControlLeft], KeyCode::ArrowUp, bare_up_raises),
            (vec![KeyCode::AltLeft], KeyCode::ArrowUp, bare_up_raises),
            (
                vec![KeyCode::ControlLeft],
                KeyCode::ArrowDown,
                bare_down_raises,
            ),
        ] {
            let before = pitch(&drive);
            tap(&mut drive, &mods, key);
            let after = pitch(&drive);
            assert_ne!(after, before, "{mods:?}+{key:?} left the tilt alone");
            assert_eq!(
                after > before,
                raises,
                "{mods:?}+{key:?}: {before} -> {after}"
            );
        }

        tap(&mut drive, &[], KeyCode::ArrowLeft);
        let swung = drive.camera_yaw();
        let behind = kuluu_render::yaw_for_heading(
            drive
                .app
                .world()
                .resource::<SceneState>()
                .snapshot
                .self_pos
                .heading,
        );
        assert!((swung - behind).abs() > 0.05, "the swing moved the camera");
        tap(&mut drive, &[], KeyCode::Home);
        assert!(
            (drive.camera_yaw() - behind).abs() < 1e-3,
            "Home puts the camera behind the character"
        );
    }

    #[test]
    fn a_held_tilt_key_publishes_its_height_axis_until_release() {
        let mut drive = MoveDrive::new();
        let axis = |drive: &MoveDrive| drive.app.world().resource::<ChaseCamera>().tilt_axis;
        drive.press(KeyCode::ArrowDown);
        drive.tick();
        drive.tick();
        assert_eq!(axis(&drive).abs(), 1.0);
        drive.release(KeyCode::ArrowDown);
        drive.tick();
        assert_eq!(axis(&drive), 0.0);
    }

    #[test]
    fn locked_rotate_keys_decode_to_nothing() {
        let r = resolve(MoveKeys {
            rotate_left: true,
            locked: true,
            ..Default::default()
        });
        assert_eq!(r.rotate_dir, 0);
    }

    #[test]
    fn rotate_and_steer_decode_to_separate_axes() {
        let r = resolve(MoveKeys {
            rotate_left: true,
            turn_right: true,
            ..Default::default()
        });
        assert_eq!(r.rotate_dir, -1);
        assert_eq!(r.steer, 1);
    }

    /// 3 s: a held key's request at the press and one more at each full second.
    const HELD_TICKS: usize = 3 * RETAIL_MOVE_TICKS_PER_SEC as usize;

    #[test]
    fn a_light_stick_walks_at_a_third_of_the_run() {
        use super::super::gamepad_input::PadStickIntent;
        use kuluu_render::combat_stance::SelfMoveIntent;
        const TICKS: usize = 30;
        let travel = |deflection: f32| {
            let mut drive = MoveDrive::new();
            drive
                .app
                .world_mut()
                .resource_mut::<PadStickIntent>()
                .movement = Vec2::new(0.0, deflection);
            let start = drive.tick().1;
            let mut end = start;
            for _ in 0..TICKS {
                end = drive.tick().1;
            }
            let walking = drive
                .app
                .world()
                .resource::<SelfMoveIntent>()
                .walking(false);
            (start.distance(end), walking)
        };
        let (full, running) = travel(1.0);
        let (light, walking) = travel(0.5);
        assert!(!running && walking);
        assert!(full > 0.0);
        assert!(
            (light / full - kuluu_snapshot::speed::WALK_SPEED_SCALE).abs() < 0.05,
            "light {light} full {full}"
        );
    }

    /// Drives the real movement system one retail tick at a time, mirroring each
    /// emitted Move back into the snapshot the way the session mirrors our own
    /// commands, and reporting the resulting heading and position per tick.
    /// The retail tick rate is unverified.
    struct MoveDrive {
        app: App,
        commands: mpsc::Receiver<AgentCommand>,
    }

    impl MoveDrive {
        fn new() -> Self {
            Self::new_in(Update)
        }

        fn new_in(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
            let (mut app, commands) = movement_app_with_schedule(schedule);
            app.insert_resource(slab_collision(0.0));
            app.insert_resource(Time::<Fixed>::from_hz(RETAIL_MOVE_TICKS_PER_SEC as f64));
            let file_id = {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.zone_id = Some(100);
                scene.snapshot.self_pos.speed = kuluu_session::state::BASE_PACKET_SPEED;
                kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
            };
            app.world_mut()
                .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
                .file_id = file_id;
            let mut drive = Self { app, commands };
            drive.tick();
            drive
        }

        fn press(&mut self, key: KeyCode) {
            self.app
                .world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
        }

        fn release(&mut self, key: KeyCode) {
            self.app
                .world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(key);
        }

        /// The toggle itself lives in the key-action system, which this harness
        /// does not run; engage the latch the way that system would.
        fn engage_autorun(&mut self) {
            self.app
                .world_mut()
                .resource_mut::<AutoRun>()
                .phantom_forward = true;
        }

        fn autorun_engaged(&self) -> bool {
            self.app.world().resource::<AutoRun>().phantom_forward
        }

        /// Publishes an authored facing the way `kuluu-render`'s rotation integrators do, so what the
        /// test measures is the walker's own consumption of it.
        fn publish_authored(&mut self, heading: u8) {
            let mut authored =
                self.app
                    .world_mut()
                    .resource_mut::<kuluu_render::rotation_drives::SelfAuthoredHeading>();
            authored.publish(kuluu_render::combat_stance::heading_to_rad(heading));
        }

        /// The facing still waiting to be taken, if any.
        fn authored_residue(&self) -> Option<u8> {
            self.app
                .world()
                .resource::<kuluu_render::rotation_drives::SelfAuthoredHeading>()
                .0
                .map(kuluu_render::combat_stance::heading_byte_for_rad)
        }

        fn camera_yaw(&self) -> f32 {
            self.app.world().resource::<ChaseCamera>().yaw
        }

        fn turn_owed(&self) -> f32 {
            self.app.world().resource::<ChaseCamera>().turn_owed
        }

        fn tick(&mut self) -> (u8, Vec2) {
            self.app
                .world_mut()
                .resource_mut::<Time<Fixed>>()
                .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
            self.app.update();
            let mut echo = None;
            while let Ok(cmd) = self.commands.try_recv() {
                if let AgentCommand::Move { x, y, z, heading } = cmd {
                    echo = Some((x, y, z, heading));
                }
            }
            let mut scene = self.app.world_mut().resource_mut::<SceneState>();
            if let Some((x, y, z, heading)) = echo {
                scene.snapshot.self_pos.pos = WireVec3 { x, y, z };
                scene.snapshot.self_pos.heading = heading;
            }
            let pos = scene.snapshot.self_pos.pos;
            (scene.snapshot.self_pos.heading, Vec2::new(pos.x, pos.y))
        }

        fn run(&mut self, ticks: usize) -> Vec<(u8, Vec2)> {
            (0..ticks).map(|_| self.tick()).collect()
        }

        /// Runs `ticks` ticks and returns every command they sent, ending each just-pressed edge
        /// as the input plugin would.
        fn commands_over(&mut self, ticks: usize) -> Vec<AgentCommand> {
            let mut sent = Vec::new();
            for _ in 0..ticks {
                self.app
                    .world_mut()
                    .resource_mut::<Time<Fixed>>()
                    .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
                self.app.update();
                self.app
                    .world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .clear();
                sent.extend(std::iter::from_fn(|| self.commands.try_recv().ok()));
            }
            sent
        }

        fn set_server_status(&mut self, status: u8) {
            let mut scene = self.app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_server_status = status;
        }

        /// Runs `ticks` ticks and returns every Move they sent, unlike [`Self::tick`], which keeps
        /// only the last one.
        fn moves_over(&mut self, ticks: usize) -> Vec<AgentCommand> {
            let mut moves = Vec::new();
            for _ in 0..ticks {
                self.app
                    .world_mut()
                    .resource_mut::<Time<Fixed>>()
                    .advance_by(Duration::from_secs_f32(1.0 / RETAIL_MOVE_TICKS_PER_SEC));
                self.app.update();
                while let Ok(cmd) = self.commands.try_recv() {
                    if let AgentCommand::Move { x, y, z, heading } = cmd {
                        let mut scene = self.app.world_mut().resource_mut::<SceneState>();
                        scene.snapshot.self_pos.pos = WireVec3 { x, y, z };
                        scene.snapshot.self_pos.heading = heading;
                        moves.push(cmd);
                    }
                }
            }
            moves
        }
    }

    impl MoveDrive {
        /// A drive over the DAT collision of `zone`, placed at `wire` the way a GM `!pos` does:
        /// the placement restarts the prediction and the walker.
        fn on_zone(zone: u16, wire: Vec3, heading: u8, fixed: bool) -> Option<Self> {
            let root = ffxi_dat::archive::open_test_install()?;
            let mut drive = if fixed {
                Self::new_in(FixedUpdate)
            } else {
                Self::new()
            };
            let file_id = {
                let mut scene = drive.app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.zone_id = Some(zone);
                scene.snapshot.self_pos.pos = WireVec3 {
                    x: wire.x,
                    y: wire.y,
                    z: wire.z,
                };
                scene.snapshot.self_pos.heading = heading;
                kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot)
            };
            let door_bytes = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone), None)
                .and_then(|file| root.resolve(file).ok())
                .and_then(|loc| std::fs::read(loc.path_under(&root)).ok())
                .unwrap_or_default();
            let rects = kuluu_render::zone_doors::ZoneDoors::from_dat(&door_bytes);
            drive
                .app
                .world_mut()
                .resource_mut::<crate::view_native::walker::obstacles::ObstacleSet>()
                .doors = rects
                .collision_rects()
                .iter()
                .map(crate::view_native::walker::obstacles::rid_obstacle)
                .collect();
            drive
                .app
                .insert_resource(crate::view_native::walker::live_tests::zone_collision(
                    &root, zone,
                ));
            drive
                .app
                .world_mut()
                .resource_mut::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
                .file_id = file_id;
            drive.app.insert_resource(
                crate::view_native::walker::terrain_policy::TerrainPolicy::Reference,
            );
            drive
                .app
                .world_mut()
                .resource_mut::<LocalPlayerPrediction>()
                .server_reposition = Some((wire, heading));
            drive.app.world_mut().resource_mut::<ChaseCamera>().yaw =
                kuluu_render::yaw_for_heading(heading);
            Some(drive)
        }

        /// One real frame of `seconds` through the app clock, so the fixed loop runs the ticks it
        /// owes. Returns the position the walker published.
        fn frame(&mut self, seconds: f32) -> Vec3 {
            self.app
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    Duration::from_secs_f32(seconds),
                ));
            self.app.update();
            let mut echo = None;
            while let Ok(cmd) = self.commands.try_recv() {
                if let AgentCommand::Move { x, y, z, heading } = cmd {
                    echo = Some((x, y, z, heading));
                }
            }
            let mut scene = self.app.world_mut().resource_mut::<SceneState>();
            if let Some((x, y, z, heading)) = echo {
                scene.snapshot.self_pos.pos = WireVec3 { x, y, z };
                scene.snapshot.self_pos.heading = heading;
            }
            let pos = scene.snapshot.self_pos.pos;
            Vec3::new(pos.x, pos.y, pos.z)
        }
    }

    /// A stalled frame runs its owed fixed ticks back to back. The reference runs one update with an
    /// elevated frame delta: on the zone 231 curb it moves about 1.085 yalms and falls 0.1643 of the
    /// 0.5 drop, then 0.3277 more, rather than resolving the drop at once.
    #[test]
    fn live_hitch_frame_is_one_update_with_the_fall_still_growing() {
        let Some(mut drive) = MoveDrive::on_zone(231, Vec3::new(2.507, 20.447, 0.0), 192, true)
        else {
            return;
        };
        drive.press(KeyCode::KeyW);
        let mut last = drive.frame(1.0 / 30.0);
        for _ in 0..200 {
            if last.y >= 23.9 {
                break;
            }
            last = drive.frame(1.0 / 30.0);
        }
        assert!(last.y >= 23.9, "never reached the curb: {last:?}");
        let before = last;
        let hitch = drive.frame(0.2);
        let after: Vec<Vec3> = (0..3).map(|_| drive.frame(1.0 / 30.0)).collect();
        let drops: Vec<f32> = std::iter::once(&hitch)
            .chain(after.iter())
            .map(|p| p.z - before.z)
            .collect();
        assert!(
            (hitch.y - before.y - 1.04).abs() < 0.1,
            "hitch move: {before:?} -> {hitch:?}"
        );
        assert!((drops[0] - 0.1643).abs() < 0.03, "first fall {drops:?}");
        assert!((drops[1] - 0.4920).abs() < 0.03, "second fall {drops:?}");
        assert!((drops[2] - 0.5).abs() < 0.03, "landed {drops:?}");
    }

    /// Walking +x at zone 230 (7.5, -110.5), void from x 7.0, through the live fixed loop with the
    /// zone's closed doors. The reference alternates x 6.6622 and 6.8322 at height -1.4.
    #[test]
    fn live_void_edge_holds_the_reference_two_frame_cycle() {
        for frame_seconds in [1.0 / 30.0, 1.0 / 60.0, 0.0157] {
            let Some(mut drive) = MoveDrive::on_zone(230, Vec3::new(3.0, -110.5, 1.4), 0, true)
            else {
                return;
            };
            drive.press(KeyCode::KeyW);
            let trace: Vec<Vec3> = (0..400).map(|_| drive.frame(frame_seconds)).collect();
            let tail = &trace[trace.len() - 20..];
            for p in tail {
                assert!(
                    (p.x - 6.6622).abs() < 0.02 || (p.x - 6.8322).abs() < 0.02,
                    "frame {frame_seconds}: off the reference cycle: {tail:?}"
                );
            }
        }
    }

    /// Below 30 FPS each rendered frame runs one terrain update with its own time, so the run
    /// covers the same distance on every frame, and at most 20/60 s of it.
    #[test]
    fn a_low_rate_frame_walks_its_own_time_capped_at_a_third_of_a_second() {
        use crate::view_native::walker::reference_motion::{cap_frame_time, MAX_FRAME_SECONDS};
        use crate::view_native::walker::terrain_policy::TerrainPolicy;
        let mut drive = MoveDrive::new_in(FixedUpdate);
        let file_id = drive
            .app
            .world()
            .resource::<kuluu_render::dat_mzb::LastAutoLoadedZone>()
            .file_id;
        drive
            .app
            .insert_resource(zone_slab_contact_collision(file_id))
            .insert_resource(TerrainPolicy::Reference);
        cap_frame_time(&mut drive.app);
        for _ in 0..30 {
            drive.frame(1.0 / 30.0);
        }
        drive.press(KeyCode::KeyW);
        let speed = move_speed_yps(kuluu_session::state::BASE_PACKET_SPEED, false);
        let mut last = drive.frame(0.04);
        for seconds in [0.04, 0.04, 0.045, 0.04, 0.5] {
            let next = drive.frame(seconds);
            let walked = next.truncate().distance(last.truncate());
            let want = speed * seconds.min(MAX_FRAME_SECONDS as f32);
            assert!(
                (walked - want).abs() < 2e-3,
                "{seconds}: {walked} != {want}"
            );
            last = next;
        }
    }

    /// The session cancels a spell in flight on any translated Move, so a player who stops and
    /// stands must send none: not from the terrain settle, the heading, or float noise.
    #[test]
    fn a_player_who_stops_sends_no_move_while_standing() {
        const STOP_TICKS: usize = 4;
        const STANDING_TICKS: usize = 90;
        use crate::view_native::walker::terrain_policy::TerrainPolicy;
        for policy in [TerrainPolicy::Reference, TerrainPolicy::Smoothed] {
            let mut drive = MoveDrive::new();
            drive.app.insert_resource(policy);
            drive.press(KeyCode::KeyW);
            let run = drive.run(SETTLE_TICKS);
            assert_ne!(
                run.first().map(|t| t.1),
                run.last().map(|t| t.1),
                "{policy:?} run moves"
            );
            drive.release(KeyCode::KeyW);
            drive.run(STOP_TICKS);
            let moves = drive.moves_over(STANDING_TICKS);
            assert!(moves.is_empty(), "{policy:?} standing sent {moves:?}");
        }
    }

    fn tell_line(sender: &str, text: &str) -> kuluu_snapshot::ChatLine {
        kuluu_snapshot::ChatLine {
            spans: Vec::new(),
            channel: kuluu_snapshot::ChatChannel::Tell,
            sender: sender.into(),
            text: text.into(),
            server_ts: 0,
            local_seq: 0,
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        }
    }

    #[test]
    fn the_reply_chord_addresses_the_newest_incoming_tell() {
        let chat = [
            tell_line("Alpha", "one"),
            tell_line("Beta", "two"),
            tell_line("", ">>Gamma : sent"),
        ];
        assert_eq!(last_tell_sender(&chat), Some("Beta"));
        let bindings = kuluu_render::keybinds::Preset::Standard.bindings();
        let reply = |a: Action| a == Action::ChatReply;
        let Some(InputMode::Chat(buffer)) = chord_mode(&bindings, &reply, Some("Beta")) else {
            panic!("reply opens a chat line");
        };
        assert_eq!(buffer.text, "/tell Beta ");
        let Some(InputMode::Chat(blank)) = chord_mode(&bindings, &reply, None) else {
            panic!("reply opens a chat line");
        };
        assert_eq!(blank.text, "/tell ");
        assert_eq!(last_tell_sender(&[]), None);
    }

    /// Compact A and D run to the camera's left and right and leave the camera
    /// alone, as the reference does; they do not turn the body in place.
    #[test]
    fn compact_a_and_d_run_camera_relative_without_turning_the_camera() {
        for (key, side) in [(KeyCode::KeyA, -1.0_f32), (KeyCode::KeyD, 1.0)] {
            let mut drive = MoveDrive::new();
            let yaw = drive.camera_yaw();
            let start = drive.tick().1;
            drive.press(key);
            let end = drive.run(30).last().unwrap().1;
            let moved = end - start;
            assert!(moved.length() > 0.5, "{key:?} runs: {moved:?}");
            let (sin, cos) = yaw.sin_cos();
            let camera_right = Vec2::new(cos, -sin);
            let across = moved.dot(camera_right);
            assert!(
                across * side > 0.9 * moved.length(),
                "{key:?} runs along the camera's side: {moved:?}"
            );
            assert_eq!(drive.camera_yaw(), yaw, "{key:?} leaves the camera yaw");
            assert!(
                drive.turn_owed().abs() < 1e-4,
                "{key:?} owes no camera turn"
            );
        }
    }

    #[test]
    fn status_locks_hold_real_input_and_restore_movement_after_removal() {
        for effect in [2, 7, 10, 11, 14, 28] {
            let mut drive = MoveDrive::new();
            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .status_icons = vec![effect];
            let before = drive.tick().1;
            drive.press(KeyCode::KeyW);
            for (_, pos) in drive.run(90) {
                assert_eq!(pos, before, "effect {effect} must prevent displacement");
            }
            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .status_icons
                .clear();
            assert_ne!(drive.tick().1, before, "effect removal releases movement");
        }
    }

    #[test]
    fn status_locks_distinguish_stationary_facing_from_translation() {
        for effect in [2, 7, 10, 11, 14, 28] {
            let mut drive = MoveDrive::new();
            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .status_icons = vec![effect];
            let before = drive.tick();
            drive.press(KeyCode::KeyA);
            let left = drive.run(72).pop().unwrap();
            drive.release(KeyCode::KeyA);
            drive.press(KeyCode::KeyD);
            let right = drive.run(72).pop().unwrap();
            assert_eq!(left.1, before.1, "effect {effect}: left stays in place");
            assert_eq!(right.1, before.1, "effect {effect}: right stays in place");
            if effect == 11 {
                assert_ne!(left.0, right.0, "effect {effect}: body can turn");
            } else {
                assert_eq!(left.0, before.0, "effect {effect}: left cannot turn");
                assert_eq!(right.0, before.0, "effect {effect}: right cannot turn");
            }
        }
    }

    /// Bind (11) admits the stationary Q/E body turn; the hard locks and death refuse it, and first
    /// person ignores Q/E (kuluu-next-dwfc.7.6).
    #[test]
    fn held_qe_body_turn_admission_follows_each_effect() {
        use kuluu_render::movement_lock::MovementLock;
        for (effects, admits) in [
            (&[11u16][..], true),
            (&[2][..], false),
            (&[7][..], false),
            (&[10][..], false),
            (&[14][..], false),
            (&[28][..], false),
            (&[11, 2][..], false),
            (&[][..], false),
            (&[19][..], false),
        ] {
            let lock = MovementLock::from_effects(effects);
            assert_eq!(
                held_qe_turns_body(lock, false, false),
                admits,
                "effects {effects:?}"
            );
            assert!(!held_qe_turns_body(lock, true, false), "dead {effects:?}");
            assert!(
                !held_qe_turns_body(lock, false, true),
                "first person {effects:?}"
            );
        }
    }

    #[test]
    fn first_person_ignores_q_and_e_and_turns_with_a() {
        let mut drive = MoveDrive::new();
        drive.app.insert_resource(CameraMode::FirstPerson);
        let before = drive.tick();
        let yaw = drive.camera_yaw();
        drive.press(KeyCode::KeyQ);
        let held = drive.run(ROTATE_TICKS).pop().unwrap();
        drive.release(KeyCode::KeyQ);
        assert_eq!(held.0, before.0, "Q turned the body in first person");
        assert_eq!(drive.camera_yaw(), yaw, "Q turned the first-person view");
        drive.press(KeyCode::KeyA);
        let turned_a = drive.run(ROTATE_TICKS).pop().unwrap();
        assert_ne!(turned_a.0, before.0, "A turns in first person");
    }

    /// Held Q then E under each holding effect: Bind turns the body both ways at a fixed position, the
    /// hard locks keep heading and position, and the camera owes each sweep in every case.
    #[test]
    fn held_qe_turns_a_bound_body_in_place_and_hard_locks_hold_it() {
        for effect in [2u16, 7, 10, 11, 14, 28] {
            let mut drive = MoveDrive::new();
            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .status_icons = vec![effect];
            let before = drive.tick();
            drive.press(KeyCode::KeyQ);
            let left = drive.run(ROTATE_TICKS).pop().unwrap();
            let owed_left = drive.turn_owed();
            drive.release(KeyCode::KeyQ);
            drive.press(KeyCode::KeyE);
            let right = drive.run(ROTATE_TICKS).pop().unwrap();
            drive.release(KeyCode::KeyE);
            assert_eq!(left.1, before.1, "effect {effect}: Q stays in place");
            assert_eq!(right.1, before.1, "effect {effect}: E stays in place");
            assert!(
                (owed_left - orbit_radians()).abs() < 1e-4,
                "effect {effect}: the camera owes Q's sweep, got {owed_left}"
            );
            if effect == 11 {
                let q_turn = turned(before.0, left.0);
                assert!(
                    (q_turn - orbit_radians()).abs() < HEADING_UNIT_RAD,
                    "bind: Q turned {q_turn} rad, want {}",
                    orbit_radians()
                );
                assert!(
                    turned(before.0, right.0).abs() < HEADING_UNIT_RAD,
                    "bind: E turns the body back"
                );
            } else {
                assert_eq!(left.0, before.0, "effect {effect}: Q cannot turn");
                assert_eq!(right.0, before.0, "effect {effect}: E cannot turn");
            }
        }
    }

    /// Long enough for the body to settle onto its run heading before the
    /// rotate key joins it.
    const SETTLE_TICKS: usize = 10;
    /// Half a second of held rotate.
    const ROTATE_TICKS: usize = 30;

    /// Orbit radians the eye sweeps over `ROTATE_TICKS` of held Q, at the rig
    /// radius this harness runs with.
    fn orbit_radians() -> f32 {
        let rig = Some(ChaseCamera::default().distance);
        camera_orbit_yaw_rate_rad_per_sec(1.0, FOLLOW_ACTOR_FREE_RUN_DEFAULT, rig)
            * ROTATE_TICKS as f32
            / RETAIL_MOVE_TICKS_PER_SEC
    }

    /// One wire heading unit in radians: the most the u8 heading rounds a turn's two ends by together.
    const HEADING_UNIT_RAD: f32 = std::f32::consts::TAU / 256.0;

    /// The turn from one wire heading to another, in facing-yaw radians.
    fn turned(from: u8, to: u8) -> f32 {
        wrap_signed_pi(yaw_for_heading(to) - yaw_for_heading(from))
    }

    /// A W/S run keeps going once it starts, and a held Q steers it: the run
    /// turns left by the key sweep every tick while every tick still travels a
    /// full run step in the current heading direction, and the camera owes the
    /// same turn, paired with it.
    fn assert_steering_run(move_key: KeyCode) {
        let mut drive = MoveDrive::new();
        drive.press(move_key);
        let settled = drive.run(SETTLE_TICKS);
        let (start_heading, start_pos) = *settled.last().expect("settle ticks");
        let yaw_start = drive.camera_yaw();
        drive.press(KeyCode::KeyQ);
        let ticks = drive.run(ROTATE_TICKS);

        let mut prev = start_pos;
        for (heading, pos) in &ticks {
            let step = *pos - prev;
            prev = *pos;
            assert!(
                close(step.length(), RUN_STEP),
                "{move_key:?}+Q must keep the full run step, got {}",
                step.length()
            );
            let (fx, fy) = heading_to_forward(*heading);
            let along = step.normalize().dot(Vec2::new(fx, fy));
            assert!(
                along > 0.999,
                "{move_key:?}+Q must travel in its current heading direction, got {along}"
            );
        }

        let (end_heading, _) = *ticks.last().expect("ticks");
        let body_turned = turned(start_heading, end_heading);
        assert!(
            (body_turned - orbit_radians()).abs() < HEADING_UNIT_RAD,
            "{move_key:?}+Q steered the run {body_turned} rad, want {} rad",
            orbit_radians()
        );
        assert_eq!(drive.camera_yaw(), yaw_start);
        assert!(
            (drive.turn_owed() - orbit_radians()).abs() < 1e-4,
            "{move_key:?}+Q left the camera owing {} rad, want {} rad",
            drive.turn_owed(),
            orbit_radians()
        );
    }

    #[test]
    fn rotate_key_steers_a_forward_run() {
        assert_steering_run(KeyCode::KeyW);
    }

    #[test]
    fn rotate_key_steers_a_backward_run() {
        assert_steering_run(KeyCode::KeyS);
    }

    /// Standing, a held Q turns the body left in place by the key sweep each
    /// tick and leaves the camera owing the same turn, for the chase camera to
    /// follow round with; the camera yaw itself is not set here, so nothing
    /// resets it behind the body.
    #[test]
    fn a_held_rotate_key_turns_a_standing_body_and_the_camera_owes_the_turn() {
        let mut drive = MoveDrive::new();
        drive.run(SETTLE_TICKS);
        let (start_heading, _) = drive.tick();
        let yaw_start = drive.camera_yaw();
        drive.press(KeyCode::KeyQ);
        let ticks = drive.run(ROTATE_TICKS);
        let (end_heading, _) = *ticks.last().expect("ticks");
        let body_turned = turned(start_heading, end_heading);
        assert!(
            (body_turned - orbit_radians()).abs() < HEADING_UNIT_RAD,
            "the body turned {body_turned} rad, want {} rad",
            orbit_radians()
        );
        assert_eq!(drive.camera_yaw(), yaw_start);
        assert!(
            (drive.turn_owed() - orbit_radians()).abs() < 1e-4,
            "the camera owes {} rad, want {} rad",
            drive.turn_owed(),
            orbit_radians()
        );
    }

    /// Locked on, Q/E do nothing: the body keeps its heading and the camera
    /// neither turns nor owes a turn.
    #[test]
    fn rotate_keys_do_nothing_locked_on() {
        const TARGET_ID: u32 = 2;
        const TARGET_DIST: f32 = 10.0;
        let mut drive = MoveDrive::new();
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(ent(TARGET_ID, 0.0, TARGET_DIST));
        *drive.app.world_mut().resource_mut::<LockOn>() = LockOn {
            target_id: Some(TARGET_ID),
            ..Default::default()
        };
        let (start_heading, _) = drive.tick();
        let yaw_start = drive.camera_yaw();
        for key in [KeyCode::KeyQ, KeyCode::KeyE] {
            drive.press(key);
            let ticks = drive.run(ROTATE_TICKS);
            drive.release(key);
            assert!(
                ticks.iter().all(|(heading, _)| *heading == start_heading),
                "{key:?} turned a locked-on body"
            );
        }
        assert_eq!(drive.camera_yaw(), yaw_start, "Q/E turned a locked camera");
        assert_eq!(drive.turn_owed(), 0.0);
    }

    /// A holding effect stops a held W in the tick it is published, for each
    /// effect the reference held at 0.00 yalms (kuluu-next-f6s0.35.4, kuluu-next-n2df.13).
    #[test]
    fn a_holding_effect_stops_a_held_run_in_the_same_tick() {
        for effect in [7u16, 10, 11, 14, 28] {
            let mut drive = MoveDrive::new();
            drive.press(KeyCode::KeyW);
            let running = drive.run(SETTLE_TICKS);
            assert_ne!(running.first().unwrap().1, running.last().unwrap().1);
            drive
                .app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .status_icons = vec![effect];
            let (_, held_at) = drive.tick();
            let (_, prev) = *running.last().unwrap();
            assert_eq!(held_at, prev, "effect {effect} leaked a step");
            assert!(
                drive.run(SETTLE_TICKS).iter().all(|(_, pos)| *pos == prev),
                "effect {effect} let the player move"
            );
        }
    }

    /// A movement key asks the server to end the rest. The character stays down, and in place,
    /// until the status changes; then the held key moves it. The reference repeats the request of
    /// a heal rest or a sit about once a second while the key is held
    /// (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json).
    #[test]
    fn a_movement_key_leaves_a_rest_at_the_server_status() {
        use ffxi_proto::decode::animation;
        use kuluu_render::combat_stance::{
            reconcile_self_rest_stance_system, RestKind, RestStance,
        };
        use kuluu_session::state::HealMode;
        for (status, kind) in [
            (animation::HEALING, RestKind::Heal),
            (animation::SIT, RestKind::Sit),
        ] {
            let mut drive = MoveDrive::new();
            drive
                .app
                .add_systems(Update, reconcile_self_rest_stance_system);
            drive.set_server_status(status);
            drive.commands_over(HELD_TICKS);

            drive.press(KeyCode::KeyW);
            let sent = drive.commands_over(HELD_TICKS);
            let request = if kind == RestKind::Heal {
                AgentCommand::Heal {
                    mode: HealMode::Off,
                }
            } else {
                AgentCommand::Sit {
                    mode: HealMode::Off,
                }
            };
            let expected = vec![request; 3];
            assert_eq!(sent, expected, "{kind:?}");
            assert_eq!(drive.app.world().resource::<RestStance>().kind, kind);

            drive.release(KeyCode::KeyW);
            assert!(
                drive.commands_over(HELD_TICKS).is_empty(),
                "a released key asks no more"
            );
            drive.press(KeyCode::KeyW);
            drive.commands_over(HELD_TICKS);

            drive.set_server_status(animation::NONE);
            let sent = drive.commands_over(HELD_TICKS);
            assert_eq!(
                drive.app.world().resource::<RestStance>().kind,
                RestKind::None
            );
            assert!(
                sent.iter()
                    .any(|command| matches!(command, AgentCommand::Move { .. })),
                "{sent:?}"
            );
        }
    }

    /// A stun holds a sitting body, and a held movement key still asks the server to stand, at the
    /// same pace.
    #[test]
    fn a_movement_key_asks_to_stand_from_a_stunned_sit() {
        use ffxi_proto::decode::animation;
        use kuluu_render::combat_stance::reconcile_self_rest_stance_system;
        use kuluu_session::state::HealMode;
        const STUN: u16 = 10;

        let mut drive = MoveDrive::new();
        drive
            .app
            .add_systems(Update, reconcile_self_rest_stance_system);
        drive.set_server_status(animation::SIT);
        drive
            .app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .status_icons = vec![STUN];
        drive.commands_over(HELD_TICKS);

        drive.press(KeyCode::KeyW);
        let sent = drive.commands_over(HELD_TICKS);
        let request = AgentCommand::Sit {
            mode: HealMode::Off,
        };
        assert_eq!(sent, vec![request; 3]);
    }

    /// Resting, Q turns the camera alone: the player stays down, facing where
    /// it faced, and the camera owes the key sweep.
    #[test]
    fn a_rotate_key_turns_only_the_camera_while_resting() {
        use kuluu_render::combat_stance::{RestKind, RestStance};
        let mut drive = MoveDrive::new();
        let (start_heading, _) = drive.tick();
        drive.app.world_mut().resource_mut::<RestStance>().kind = RestKind::Sit;
        drive.press(KeyCode::KeyQ);
        let ticks = drive.run(ROTATE_TICKS);
        assert!(
            drive.app.world().resource::<RestStance>().is_resting(),
            "Q stood the player up"
        );
        assert!(
            ticks.iter().all(|(heading, _)| *heading == start_heading),
            "Q turned a resting body"
        );
        assert!(
            (drive.turn_owed() - orbit_radians()).abs() < 1e-4,
            "the camera owes {} rad, want {} rad",
            drive.turn_owed(),
            orbit_radians()
        );
    }

    /// A mid-run re-aim (A joining a W run) is instant: the player has no
    /// turn rate, so the heading is the new run direction on the very first
    /// tick - no carved arc, no settle.
    #[test]
    fn a_mid_run_reaim_is_instant_not_carved() {
        let mut drive = MoveDrive::new();
        drive.press(KeyCode::KeyW);
        drive.run(SETTLE_TICKS);
        let (pre_heading, _) = drive.tick();
        drive.press(KeyCode::KeyA);
        let first = drive.tick();
        let first_turn =
            wrap_signed_pi(yaw_for_heading(first.0) - yaw_for_heading(pre_heading)).abs();
        assert!(
            (first_turn - std::f32::consts::FRAC_PI_4).abs() < std::f32::consts::TAU / 256.0,
            "the re-aim must be complete on the first tick, turned {first_turn} rad"
        );
    }

    /// Autorun under each effect, as the reference recorded it (kuluu-next-f6s0.35.6 autorun.json):
    /// Sleep I, petrification, stun, Charm and terror hold position but keep the run, which resumes
    /// without input after removal; Bind ends it at once; Sleep II keeps running throughout.
    #[test]
    fn autorun_survives_hard_locks_ends_under_bind_and_runs_through_sleep_ii() {
        for effect in [2u16, 7, 10, 11, 14, 19, 28] {
            let mut drive = MoveDrive::new();
            drive.engage_autorun();
            drive.run(SETTLE_TICKS);
            let set_icons = |drive: &mut MoveDrive, icons: Vec<u16>| {
                drive
                    .app
                    .world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .status_icons = icons;
            };
            set_icons(&mut drive, vec![effect]);
            let start = drive.tick().1;
            let during = drive.run(SETTLE_TICKS).pop().unwrap().1;
            let moved_during = (during - start).length();
            if effect == 19 {
                assert!(moved_during > 0.5, "Sleep II keeps running: {moved_during}");
                assert!(drive.autorun_engaged(), "Sleep II keeps the latch");
                continue;
            }
            assert_eq!(moved_during, 0.0, "effect {effect}: held in place");
            assert_eq!(
                drive.autorun_engaged(),
                effect != 11,
                "effect {effect}: only Bind ends the autorun"
            );
            set_icons(&mut drive, Vec::new());
            let after = drive.run(SETTLE_TICKS).pop().unwrap().1;
            let moved_after = (after - during).length();
            if effect == 11 {
                assert_eq!(moved_after, 0.0, "Bind: no run after removal");
            } else {
                assert!(
                    moved_after > 0.5,
                    "effect {effect}: the run resumes after removal, moved {moved_after}"
                );
            }
        }
    }

    /// The cancel grace is wall-clock, not tick-driven, so the held Q has to
    /// outlast it in real time.
    #[test]
    fn rotate_keeps_an_autorun_running_instead_of_cancelling_it() {
        let mut drive = MoveDrive::new();
        drive.engage_autorun();
        drive.run(SETTLE_TICKS);
        let (start_heading, _) = drive.tick();
        let yaw_start = drive.camera_yaw();
        drive.press(KeyCode::KeyQ);
        let mut turning = drive.run(ROTATE_TICKS / 2);
        std::thread::sleep(Duration::from_millis(STRAFE_CANCEL_MS * 2));
        turning.extend(drive.run(ROTATE_TICKS / 2));
        drive.release(KeyCode::KeyQ);
        let after = drive.run(ROTATE_TICKS);

        assert!(
            drive.autorun_engaged(),
            "a held Q must keep the autorun running, not cancel it"
        );
        // `turning` is every Q-hold tick (both halves): the held Q steers the
        // autorun by the key sweep and the camera owes the same turn.
        let (end_turning, _) = *turning.last().expect("ticks");
        let body_turned = turned(start_heading, end_turning);
        assert!(
            (body_turned - orbit_radians()).abs() < HEADING_UNIT_RAD,
            "the autorun steered {body_turned} rad, want {} rad",
            orbit_radians()
        );
        assert_eq!(drive.camera_yaw(), yaw_start);
        assert!((drive.turn_owed() - orbit_radians()).abs() < 1e-4);
        let (_, before_release) = *turning.last().expect("ticks");
        let (_, settled) = *after.last().expect("ticks");
        assert!(
            (settled - before_release).length() > 1.0,
            "the autorun must keep running once Q comes up"
        );
    }

    #[test]
    fn forward_and_backward_cancel() {
        let r = resolve(MoveKeys {
            forward: true,
            backward: true,
            ..Default::default()
        });
        assert_eq!(r.forward, 0);
    }

    #[test]
    fn autorun_keeps_running_while_steering() {
        let r = resolve(MoveKeys {
            autorun: true,
            turn_left: true,
            ..Default::default()
        });
        assert_eq!(r.forward, 1);
        assert_eq!(r.steer, -1);
    }

    #[test]
    fn backward_motion_heading_is_toward_camera() {
        // S runs at the camera: motion heading = camera forward + 180° (128 units).
        for cam in [0u8, 64, 128, 200] {
            assert_eq!(
                camera_relative_motion_heading(cam, -1.0, 0.0),
                cam.wrapping_add(128),
                "cam={cam}"
            );
        }
    }

    #[test]
    fn movement_basis_matches_recorded_pitch_and_cardinal_probes() {
        #[derive(serde::Deserialize)]
        struct Sample {
            yaw: f32,
            pitch: f32,
            forward: f32,
            steer: f32,
            heading: f32,
        }
        let samples: Vec<Sample> =
            serde_json::from_str(include_str!("testdata/reference_movement_basis.json")).unwrap();
        for (index, sample) in samples.into_iter().enumerate() {
            let yaw =
                camera_relative_motion_yaw(sample.yaw, sample.pitch, sample.forward, sample.steer);
            let heading = -yaw - std::f32::consts::FRAC_PI_2;
            let error = wrap_signed_pi(heading - sample.heading).abs();
            assert!(error.to_degrees() < 0.05, "sample {index}: {error}");
        }
    }

    /// Reference held runs whose camera swings during the run: an oblique wall slide and a run
    /// toward the camera. Each frame's request follows that frame's camera, so a run direction
    /// latched at the start would miss the slide by up to 10 heading units.
    #[test]
    fn a_held_run_follows_the_live_camera_like_the_reference_request() {
        #[derive(serde::Deserialize)]
        struct Trial {
            source: String,
            forward: f32,
            frames: Vec<[f32; 3]>,
        }
        #[derive(serde::Deserialize)]
        struct Fixture {
            trials: Vec<Trial>,
        }
        let fixture: Fixture =
            serde_json::from_str(include_str!("testdata/chase_run_request.json")).unwrap();
        for trial in fixture.trials {
            let mut latch = None;
            for (index, [camera, pitch, request]) in trial.frames.into_iter().enumerate() {
                let chase_yaw = -camera - std::f32::consts::FRAC_PI_2;
                let (yaw, kept) = chase_run_yaw(latch, chase_yaw, pitch, trial.forward, 0.0, 0.0);
                latch = kept;
                let heading = -yaw - std::f32::consts::FRAC_PI_2;
                let error = wrap_signed_pi(heading - request).abs();
                assert!(error < 0.012, "{} frame {index}: {error}", trial.source);
            }
        }
    }

    #[test]
    fn a_turn_key_turns_the_run_from_its_start_and_its_release_returns_to_the_camera() {
        let (first, latch) = chase_run_yaw(None, 0.5, 0.0, 1.0, 0.0, 0.02);
        assert!((first - 0.52).abs() < 1e-6);
        let (second, latch) = chase_run_yaw(latch, 0.9, 0.0, 1.0, 0.0, 0.02);
        assert!((second - 0.54).abs() < 1e-6);
        let (released, latch) = chase_run_yaw(latch, 0.9, 0.0, 1.0, 0.0, 0.0);
        assert!((released - 0.9).abs() < 1e-6);
        assert_eq!(latch, None);
    }

    #[test]
    fn forward_motion_heading_matches_camera_forward() {
        for cam in [0u8, 33, 100, 250] {
            assert_eq!(
                camera_relative_motion_heading(cam, 1.0, 0.0),
                cam,
                "cam={cam}"
            );
        }
    }

    #[test]
    fn steer_motion_heading_is_camera_right() {
        // D alone runs along camera-right (+64 heading units); A camera-left.
        assert_eq!(camera_relative_motion_heading(0, 0.0, 1.0), 64);
        assert_eq!(camera_relative_motion_heading(0, 0.0, -1.0), 192);
    }

    #[test]
    fn forward_steer_motion_heading_is_diagonal() {
        assert_eq!(camera_relative_motion_heading(0, 1.0, 1.0), 32);
        assert_eq!(camera_relative_motion_heading(0, -1.0, 1.0), 96);
    }

    #[test]
    fn analog_motion_heading_preserves_stick_direction_ratio() {
        // A stick at 30° off camera-forward must not collapse to the 45°
        // digital diagonal: atan(0.5/0.866) = 30° = ~21 heading units.
        let h = camera_relative_motion_heading(0, 0.866, 0.5);
        assert!((21i32 - i32::from(h)).abs() <= 1, "got {h}");
    }

    #[test]
    fn pick_mag_larger_deflection_wins_ties_to_keyboard() {
        assert_eq!(pick_mag(1.0, 0.4), 1.0);
        assert_eq!(pick_mag(0.0, -0.7), -0.7);
        assert_eq!(pick_mag(-1.0, 0.9), -1.0);
        assert_eq!(pick_mag(1.0, -1.0), 1.0);
        assert_eq!(pick_mag(0.0, 0.0), 0.0);
    }

    /// The reference changes the motion set at 45 and 135 degrees of stick
    /// angle, mirrored to the left.
    #[test]
    fn locked_stick_angle_picks_the_sector_at_45_and_135_degrees() {
        for (degrees, sector) in [
            (44.0f32, MoveDirId::Forward),
            (46.0, MoveDirId::Side),
            (134.0, MoveDirId::Side),
            (136.0, MoveDirId::Backward),
        ] {
            for side in [1.0f32, -1.0] {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let (f, s) = travel_direction(0.8 * cos, 0.8 * sin * side);
                assert_eq!(move_vec_dir_id(f, s), sector, "{degrees} {side}");
                let angle = s.atan2(f).to_degrees().abs();
                assert!(close(angle, degrees), "{angle} for {degrees}");
            }
        }
    }

    #[test]
    fn merge_dir_quantizes_a_winning_stick() {
        assert_eq!(merge_dir(0, 0.8), 1);
        assert_eq!(merge_dir(0, -0.3), -1);
        assert_eq!(merge_dir(1, -0.4), 1);
        assert_eq!(merge_dir(-1, 0.9), -1);
        assert_eq!(merge_dir(0, 0.0), 0);
    }

    /// The H key toggles the lock while A/D stay held: the reference frame is
    /// the target bearing when locked, but the free walker turns the body onto
    /// the travel direction, so a held A is a left strafe (mvl) when locked and
    /// a forward run when free. The frames follow the movement semantics, not a
    /// shared camera frame (research/xim Actor.kt getMovementDirection).
    #[test]
    fn pose_intent_frames_locked_movement_in_the_target_frame() {
        // Locked: input is the target frame — W runs toward, A strafes left,
        // S backpedals, D strafes right.
        assert_eq!(pose_intent(true, true, 1.0, 0.0), (1.0, 0.0));
        assert_eq!(pose_intent(true, true, 0.0, -1.0), (0.0, -1.0));
        assert_eq!(pose_intent(true, true, -1.0, 0.0), (-1.0, 0.0));
        assert_eq!(pose_intent(true, true, 0.0, 1.0), (0.0, 1.0));
    }

    #[test]
    fn pose_intent_frames_free_movement_in_the_heading_frame() {
        // Free: the walker turns the body onto the travel direction
        // (camera_relative_motion_heading), so whatever the camera-relative
        // axes are, the body travels forward of its heading — the run clip,
        // never a side strafe.
        assert_eq!(pose_intent(false, true, 1.0, 0.0), (1.0, 0.0));
        assert_eq!(pose_intent(false, true, 0.0, -1.0), (1.0, 0.0));
        assert_eq!(pose_intent(false, true, -1.0, 0.0), (1.0, 0.0));
        assert_eq!(pose_intent(false, true, 1.0, 1.0), (1.0, 0.0));
        // Not moving is always the standstill: the keys are zero, and the
        // free branch never reports travel without it.
        assert_eq!(pose_intent(true, false, 0.0, 0.0), (0.0, 0.0));
        assert_eq!(pose_intent(false, false, 1.0, -1.0), (0.0, 0.0));
    }

    #[test]
    fn automove_latches_only_while_moving_and_never_toggles_off() {
        assert!(!autorun_after_automove(false, false));
        assert!(autorun_after_automove(false, true));
        assert!(autorun_after_automove(true, false));
        assert!(autorun_after_automove(true, true));
    }

    #[test]
    fn autorun_toggle_at_rest_does_nothing() {
        assert!(!autorun_after_toggle(false, true, false));
    }

    #[test]
    fn autorun_toggle_engages_while_moving() {
        assert!(autorun_after_toggle(false, true, true));
    }

    #[test]
    fn autorun_toggle_disengages_when_active() {
        assert!(!autorun_after_toggle(true, true, false));
        assert!(!autorun_after_toggle(true, true, true));
    }

    #[test]
    fn follow_break_latches_only_for_a_running_follower_that_lost_the_leader() {
        assert!(follow_break_latches_autorun(Some(7), false, false, true));
        assert!(!follow_break_latches_autorun(Some(7), false, false, false));
        assert!(!follow_break_latches_autorun(Some(7), false, true, true));
        assert!(!follow_break_latches_autorun(Some(7), true, false, true));
        assert!(!follow_break_latches_autorun(None, false, false, true));
    }

    #[test]
    fn autorun_unchanged_without_toggle_press() {
        for moving in [false, true] {
            assert!(!autorun_after_toggle(false, false, moving));
            assert!(autorun_after_toggle(true, false, moving));
        }
    }

    #[test]
    fn focused_chat_input_keeps_autorun_running() {
        let chat = InputMode::Chat(ChatBuffer::empty());
        assert!(!mode_cancels_autorun(&chat));
        assert!(mode_swallows_keys(&chat));
    }

    #[test]
    fn npc_and_shop_screens_cancel_autorun() {
        for mode in [
            InputMode::Dialog(kuluu_render::DialogCursor::default()),
            InputMode::DeliveryBox,
            InputMode::Check,
            InputMode::Bazaar,
            InputMode::Shop,
        ] {
            assert!(mode_cancels_autorun(&mode), "{mode:?}");
            assert!(!mode_swallows_keys(&mode), "{mode:?}");
        }
    }

    #[test]
    fn check_and_bazaar_leave_manual_movement_keys_live() {
        for mode in [InputMode::Check, InputMode::Bazaar, InputMode::Shop] {
            assert!(!mode_blocks_walking(&mode), "{mode:?}");
            assert!(!mode_swallows_keys(&mode), "{mode:?}");
        }
    }

    #[test]
    fn the_auction_screen_leaves_movement_keys_live() {
        assert!(!mode_cancels_autorun(&InputMode::Auction));
        assert!(!mode_swallows_keys(&InputMode::Auction));
    }

    #[test]
    fn world_mode_neither_cancels_autorun_nor_swallows_keys() {
        assert!(!mode_cancels_autorun(&InputMode::World));
        assert!(!mode_swallows_keys(&InputMode::World));
    }

    #[test]
    fn heading_turn_accumulates_to_finite_rate_over_one_second() {
        let mut accum = 0.0_f32;
        let dt = 1.0 / 60.0;
        let mut total_u8: i32 = 0;
        for _ in 0..60 {
            let (whole, _f) = advance_heading_turn(&mut accum, HEADING_TURN_RATE, dt);
            total_u8 += whole;
        }
        let expected = (HEADING_TURN_RATE * 256.0 / std::f32::consts::TAU).round() as i32;

        assert!(
            (total_u8 - expected).abs() <= 1,
            "1s of held turn produced {total_u8} u8 (expected ~{expected})",
        );

        let degrees = total_u8 as f32 * 360.0 / 256.0;
        assert!(
            (degrees - 49.0).abs() < 3.0,
            "1s of held turn = {degrees:.1}°, expected ~49°",
        );
    }

    #[test]
    fn heading_turn_does_not_round_to_zero_per_tick() {
        let mut accum = 0.0_f32;
        let dt = 1.0 / 60.0;

        let (whole_1, float_1) = advance_heading_turn(&mut accum, HEADING_TURN_RATE, dt);
        assert_eq!(whole_1, 0, "first 60Hz tick must not yet flip a u8");
        assert!(float_1 > 0.0 && float_1 < 1.0);
        assert!(accum > 0.0, "fractional units must carry over");

        let mut flipped = false;
        for _ in 0..10 {
            let (w, _) = advance_heading_turn(&mut accum, HEADING_TURN_RATE, dt);
            if w != 0 {
                flipped = true;
                break;
            }
        }
        assert!(flipped, "accumulator never produced a whole-unit step");
    }

    #[test]
    fn heading_turn_release_clears_fraction() {
        let mut accum = 0.0_f32;
        let dt = 1.0 / 60.0;

        let _ = advance_heading_turn(&mut accum, HEADING_TURN_RATE, dt);
        assert!(accum > 0.0);

        let (whole, fdelta) = advance_heading_turn(&mut accum, 0.0, dt);
        assert_eq!(whole, 0);
        assert_eq!(fdelta, 0.0);
        assert_eq!(accum, 0.0);
    }

    #[test]
    fn heading_turn_is_symmetric() {
        let dt = 1.0 / 60.0;
        let mut accum_l = 0.0_f32;
        let mut accum_r = 0.0_f32;
        let mut total_l: i32 = 0;
        let mut total_r: i32 = 0;
        for _ in 0..30 {
            total_l += advance_heading_turn(&mut accum_l, -HEADING_TURN_RATE, dt).0;
            total_r += advance_heading_turn(&mut accum_r, HEADING_TURN_RATE, dt).0;
        }
        assert_eq!(total_l, -total_r);
    }

    /// Most authored turns fire on a player who is not travelling, so an authored facing has to reach the
    /// wire command with no key held — and it is owed exactly one tick, because the walker takes it.
    #[test]
    fn an_authored_facing_turns_a_standing_player_once() {
        const AUTHORED_BYTE: u8 = 64;
        let mut drive = MoveDrive::new();
        let start = drive.tick().0;
        assert_eq!(
            drive.authored_residue(),
            None,
            "nothing pending before the routine fires"
        );

        drive.publish_authored(AUTHORED_BYTE);
        let (heading, pos) = drive.tick();
        assert_eq!(
            heading, AUTHORED_BYTE,
            "an authored facing turns the standing body and goes out on the wire"
        );
        assert_eq!(drive.authored_residue(), None, "the tick consumed it");
        assert_eq!(
            drive.tick().1,
            pos,
            "a turn in place moves nobody: the facing is not a step"
        );
        assert_ne!(
            heading, start,
            "and it really did turn from where the player stood"
        );
    }

    #[test]
    fn grounding_a_standing_turn_keeps_the_authored_heading() {
        const AUTHORED_BYTE: u8 = 64;
        const FLOOR_RISE: f32 = 0.2;
        const FLOOR_SETTLE_TICKS: usize = 3;
        let mut drive = MoveDrive::new();
        drive.app.insert_resource(slab_collision(FLOOR_RISE));
        drive.publish_authored(AUTHORED_BYTE);
        let (heading, _) = drive.tick();
        assert_eq!(
            heading, AUTHORED_BYTE,
            "the floor correction must preserve the turn"
        );
        assert!(drive
            .run(FLOOR_SETTLE_TICKS)
            .iter()
            .all(|(h, _)| *h == AUTHORED_BYTE));
        let feet = drive
            .app
            .world()
            .resource::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .z;
        assert!(
            (feet + FLOOR_RISE).abs() < DIALOG_FLOOR_SNAP_EPSILON,
            "grounding must also apply: {feet}"
        );
    }

    /// Travelling owns its own heading: an authored turn that lands on a tick where the player is moving
    /// publishes a facing, and the travel assignment re-aims over it rather than fighting the step.
    #[test]
    fn travel_re_aims_over_an_authored_facing() {
        let mut drive = MoveDrive::new();
        drive.press(KeyCode::KeyW);
        let ticks = drive.run(SETTLE_TICKS + 2);
        let (travelled, travelled_pos) = *ticks.last().expect("a settled run has ticks");

        // A settled run holds its heading tick after tick, so this one answers for itself: the authored
        // byte is half a turn off the run and none of it reaches the wire.
        drive.publish_authored(travelled.wrapping_add(128));
        let (heading, pos) = drive.tick();
        assert_eq!(
            heading, travelled,
            "the run keeps its facing whatever the routine published"
        );
        assert_eq!(
            drive.authored_residue(),
            None,
            "taken even though it was not used"
        );
        let step = pos - travelled_pos;
        assert!(
            step.length() > 0.0,
            "and the run is still travelling its own way"
        );
    }
}

/// Remote drive state: axis holds from the external driver. Same {-1,0,1}
/// forward/strafe semantics as held keys, plus a Q/E-style turn axis (folded
/// into rotate_dir) and a chase-camera pan axis; `yaw_warp` is a one-shot exact
/// camera-aim target consumed on the next dispatch tick.
#[derive(Default)]
pub struct StairDrive {
    pub f: i32,
    pub s: i32,
    pub t: i32,
    /// Chase-camera yaw pan axis (a standing `f` is camera-relative in chase
    /// mode; holding `t` with it carves the run like Q/E).
    pub c: i32,
    /// Hold expiry; `None` means no armed hold (a fresh handle has none).
    until: Option<Instant>,
    /// One-shot exact chase.yaw target (radians); applied once, then cleared.
    yaw_warp: Option<f32>,
}

impl StairDrive {
    /// Live override axes (f, s, t, c), or `None` once the hold expired.
    pub fn active(&self) -> Option<(i32, i32, i32, i32)> {
        match self.until {
            Some(u) if Instant::now() < u => Some((self.f, self.s, self.t, self.c)),
            _ => None,
        }
    }

    /// Consume the pending one-shot camera warp, if any.
    pub fn take_warp(&mut self) -> Option<f32> {
        self.yaw_warp.take()
    }
}

/// Shared with the `FFXI_STAIR_DRIVE` TCP listener so driver holds reach the Bevy
/// input path without OS keystrokes. Inserted unconditionally; only listened on
/// when the env var names an address.
#[derive(Resource)]
pub struct StairDriveHandle(pub std::sync::Arc<std::sync::Mutex<StairDrive>>);

/// One TCP line per hold: `{"f":1,"s":0,"t":0,"c":0,"ms":8000}`. `f`/`s` are the
/// run axes (W/S, A/D), `t` is Q/E-style rotate-in-place, `c` pans the chase
/// camera at the key yaw rate; optional `"w"` sets a one-shot exact yaw target.
/// Replaces any prior hold; all-zero with `ms == 0` clears.
pub async fn serve_stair_drive(
    addr: std::net::SocketAddr,
    drive: std::sync::Arc<std::sync::Mutex<StairDrive>>,
) {
    let Ok(listener) = tokio::net::TcpListener::bind(addr).await else {
        tracing::warn!(%addr, "FFXI_STAIR_DRIVE bind failed");
        return;
    };
    tracing::info!(%addr, "FFXI_STAIR_DRIVE listening");
    loop {
        let Ok((sock, _)) = listener.accept().await else {
            break;
        };
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut lines = BufReader::new(tokio::io::BufWriter::new(sock)).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            let f = v.get("f").and_then(|x| x.as_i64()).unwrap_or(0);
            let s = v.get("s").and_then(|x| x.as_i64()).unwrap_or(0);
            let t = v.get("t").and_then(|x| x.as_i64()).unwrap_or(0);
            let c = v.get("c").and_then(|x| x.as_i64()).unwrap_or(0);
            let ms = v.get("ms").and_then(|x| x.as_u64()).unwrap_or(0);
            let w = v.get("w").and_then(|x| x.as_f64());
            if (f, s, t, c) == (0, 0, 0, 0) && ms == 0 {
                if let Ok(mut d) = drive.lock() {
                    d.until = None;
                }
            } else {
                if let Ok(mut d) = drive.lock() {
                    d.f = f as i32;
                    d.s = s as i32;
                    d.t = t as i32;
                    d.c = c as i32;
                    d.until = Some(Instant::now() + Duration::from_millis(ms));
                }
            }
            if let Some(target) = w {
                if let Ok(mut d) = drive.lock() {
                    d.yaw_warp = Some(target as f32);
                }
            }
        }
    }
}

/// Per-tick capture state: tick counter + direction hysteresis memory.
#[derive(Default)]
pub struct CaptureState {
    tick: u64,
    last_z: Option<f32>,
    dir: &'static str,
}

/// One JSON position sample per FixedUpdate tick while FFXI_STAIR_CAPTURE names
/// an output file. Emits rendered transform, wire (FFXI-space) prediction +
/// heading, derived up/down direction,
/// and gate diagnostics (active drive axes + dispatch early-return conditions)
/// so a frozen run can be diagnosed from the stream itself. Before the self is
/// rendered (zone transition, not logged in) or the self char id is missing,
/// the system emits nothing. Direction hysteresis: |dwz| above 0.015/tick
/// flips dir, otherwise hold last. pslope/pslope_up emit JSON null: the
/// purple-march slopes had no detector, and the fields stay null until the
/// walker's field debug feeds real values. rx/ry/rz are the per-tick
/// authoritative render position (pre-interpolation): Transform.translation is
/// what the camera sees (lerped between ticks); CurrRenderPos.0 is what
/// apply_self_prediction wrote this tick. lock/slope/streak are constants
/// (false, 0.0, 0u8): the values were removed but the harness JSON schema is
/// kept for tool compat.
pub fn stair_capture_system(
    state: Res<SceneState>,
    prediction: Res<LocalPlayerPrediction>,
    mode: Res<InputMode>,
    rest: Res<kuluu_render::combat_stance::RestStance>,
    camera: Res<ChaseCamera>,
    drive: Option<Res<'_, StairDriveHandle>>,
    q_self: Query<&kuluu_render::CurrRenderPos, (With<IsSelf>, Without<OperatorCamera>)>,
    mut cap: Local<CaptureState>,
) {
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let Some(path) = PATH.get_or_init(|| std::env::var("FFXI_STAIR_CAPTURE").ok()) else {
        return;
    };
    let Some(curr_pos) = q_self.single().ok() else {
        return;
    };
    if state.snapshot.self_char_id.is_none() {
        return;
    }
    let wire = prediction.pos;
    cap.tick += 1;

    let dz = match cap.last_z {
        Some(last) => wire.z - last,
        None => 0.0,
    };
    if dz.abs() > 0.015 {
        cap.dir = if dz < 0.0 { "up" } else { "down" };
    }
    cap.last_z = Some(wire.z);

    let axes = drive
        .as_ref()
        .and_then(|h| h.0.lock().ok())
        .and_then(|d| d.active())
        .unwrap_or((0, 0, 0, 0));
    let rest_on = !matches!(rest.kind, kuluu_render::combat_stance::RestKind::None);
    let pslope_json = String::from("null");
    let pslope_up_json = String::from("null");

    let line = format!(
        "{{\"tick\":{},\"t_ms\":{},\"cyaw\":{:.9e},\"wx\":{:.9e},\"wy\":{:.9e},\"wz\":{:.9e},\
         \"rx\":{:.9e},\"ry\":{:.9e},\"rz\":{:.9e},\"heading\":{},\
         \"lock\":{},\"slope\":{},\"streak\":{},\
         \"pslope\":{},\"pslope_up\":{},\"dir\":\"{}\",\
         \"cancel\":{},\"swallow\":{},\"rest\":{},\
         \"df\":{},\"ds\":{},\"dt\":{},\"dc\":{}}}",
        cap.tick,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        camera.yaw,
        wire.x,
        wire.y,
        wire.z,
        curr_pos.0.x,
        curr_pos.0.y,
        curr_pos.0.z,
        state.snapshot.self_pos.heading,
        false,
        0.0,
        0u8,
        pslope_json,
        pslope_up_json,
        cap.dir,
        mode_cancels_autorun(&mode),
        mode_swallows_keys(&mode),
        rest_on,
        axes.0,
        axes.1,
        axes.2,
        axes.3,
    );

    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{line}");
    }
}

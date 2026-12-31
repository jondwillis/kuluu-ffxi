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

use bevy::prelude::*;

use kuluu_snapshot::{CutsceneCue, ViewerEvent};

pub use crate::screen_add_view::ScreenFadePresentationPlugin;
pub use kuluu_render_core::cutscene_mode::{player_camera_allowed, CutsceneMode};
pub use kuluu_render_core::schedule_sets::CutsceneSet;
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_core::vana_time::{ClockHoldOrigin, VanaClock};
pub use kuluu_render_effects::cutscene_control::*;
use kuluu_render_ui::hud_hide::HudHidden;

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

/// Selects [`EventHudDefault::Shown`], hides the compass and clock while an event
/// runs and hides the status icons while it holds the camera. The reference drew
/// no compass in either kind of event, and kept the icons through a plain talk
/// while dropping them in the stable scene (event 823).
pub struct BaselineEventHudPlugin;

impl Plugin for BaselineEventHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(EventHudDefault::Shown).add_systems(
            Update,
            hide_clusters_during_events.in_set(CutsceneSet::Presentation),
        );
    }
}

/// Writes only `Visibility`; `yield_compass_and_clock` owns the compass cluster's `Display`.
fn hide_clusters_during_events(
    mode: Option<Res<CutsceneMode>>,
    mut compass: Query<
        &mut Visibility,
        (
            With<kuluu_render_ui::hud_hide::CompassClockCluster>,
            Without<kuluu_render_ui::hud_hide::StatusIconCluster>,
        ),
    >,
    mut icons: Query<&mut Visibility, With<kuluu_render_ui::hud_hide::StatusIconCluster>>,
) {
    let visibility_while = |hidden: bool| {
        if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        }
    };
    let active = mode.as_ref().is_some_and(|mode| mode.active);
    for mut visibility in &mut compass {
        visibility.set_if_neq(visibility_while(active));
    }
    let holds_camera = mode.is_some_and(|mode| mode.active && mode.camera_locked);
    for mut visibility in &mut icons {
        visibility.set_if_neq(visibility_while(holds_camera));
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
            mode.active
                && mode.camera_locked
                && default.as_deref().copied().unwrap_or_default()
                    == EventHudDefault::HiddenWhileCameraLocked
        }
    };
    if hidden.cutscene != cutscene {
        hidden.cutscene = cutscene;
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

/// How long a seat at an event's end follows the body back to the player's own position.
const END_SEAT_WAIT_SECS: f32 = 1.0;

/// The ground distance from that position at which the body counts as back.
const END_SEAT_HOME_YALMS: f32 = 1.0;

/// Seats the chase camera for the event cues that do so, in cue order.
///
/// [`CutsceneCue::CameraSeat`] puts the eye behind the player at the resting standoff and pitch
/// (reference observation:
/// docs/event-200-end-camera-paired-implement-d433-w99-20261226.json; which events seat is a
/// static reading of the pinned translated client). Mid-event the heading is
/// the one the event drew. At the end it is the player's own, because an event that seats then
/// has put the player back. The body can stay at the event's place for a frame after the end, so
/// that seat repeats until the body is home. First person keeps its view.
/// [`CutsceneCue::CameraOffset`] seats at the event's offset. A camera that the event kept is
/// held again in the frame after its end seat.
pub fn apply_cutscene_camera_seats(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    chase: Option<ResMut<crate::camera::ChaseCamera>>,
    camera_mode: Option<Res<kuluu_render_core::view_camera::CameraMode>>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    #[cfg(not(target_arch = "wasm32"))] placement: Option<
        Res<kuluu_render_effects::cutscene_self_placement::CutsceneSelfPlacement>,
    >,
    q_self: Query<&Transform, With<kuluu_render_core::components::IsSelf>>,
    time: Option<Res<Time>>,
    mut end_seat_left: Local<Option<f32>>,
    (mut mode, mut end_seat_done): (Option<ResMut<CutsceneMode>>, Local<bool>),
) {
    if std::mem::take(&mut *end_seat_done) {
        if let Some(mode) = mode.as_deref_mut().filter(|mode| mode.camera_kept) {
            mode.camera_locked = true;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let placed = placement.and_then(|p| p.held());
    #[cfg(target_arch = "wasm32")]
    let placed: Option<(Vec3, Quat)> = None;
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let from = (*cursor).max(first_global);
    *cursor = total;
    let Some(mut chase) = chase else {
        return;
    };
    let first_person = camera_mode.is_some_and(|mode| {
        matches!(
            *mode,
            kuluu_render_core::view_camera::CameraMode::FirstPerson
        )
    });
    for g in from..total {
        let cue = match &events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene { cue } => cue,
            ViewerEvent::CutsceneStarted { .. }
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => {
                *end_seat_done |= end_seat_left.take().is_some();
                continue;
            }
            _ => continue,
        };
        match *cue {
            CutsceneCue::CameraSeat { at_end: true } => *end_seat_left = Some(END_SEAT_WAIT_SECS),
            CutsceneCue::CameraSeat { at_end: false } if !first_person => {
                let Some(scene) = scene.as_deref() else {
                    continue;
                };
                let yaw = if let Some((_, rotation)) = placed {
                    let forward = rotation * Vec3::X;
                    (-forward.x).atan2(-forward.z)
                } else {
                    kuluu_render_core::coords::yaw_for_heading(
                        scene.snapshot.drawn_self_pos().heading,
                    )
                };
                seat_resting_behind(&mut chase, yaw);
            }
            CutsceneCue::CameraOffset {
                x_milli,
                y_milli,
                z_milli,
            } => seat_at_event_offset(&mut chase, x_milli, y_milli, z_milli),
            _ => {}
        }
    }

    let Some(left) = end_seat_left.take() else {
        return;
    };
    if first_person {
        *end_seat_done = true;
        return;
    }
    let Some(scene) = scene.as_deref() else {
        return;
    };
    let own = scene.snapshot.self_pos;
    seat_resting_behind(
        &mut chase,
        kuluu_render_core::coords::yaw_for_heading(own.heading),
    );
    let home = kuluu_render_core::coords::ffxi_to_bevy(own.pos);
    let away = q_self
        .iter()
        .next()
        .is_some_and(|body| body.translation.xz().distance(home.xz()) > END_SEAT_HOME_YALMS);
    let left = left - time.map_or(0.0, |time| time.delta_secs());
    *end_seat_left = (away && left > 0.0).then_some(left);
    *end_seat_done = end_seat_left.is_none();
}

/// The resting seat behind `yaw`, with no placement rise, shift or owed turn left over.
pub(crate) fn seat_resting_behind(chase: &mut crate::camera::ChaseCamera, yaw: f32) {
    chase.seat_behind(yaw);
    chase.seat_rise = 0.0;
    chase.snap_in_zone = false;
    chase.seat_shift = Vec2::ZERO;
    chase.turn_owed = 0.0;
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
fn seat_at_event_offset(chase: &mut crate::camera::ChaseCamera, x: i32, y: i32, z: i32) {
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

/// The cutscene stack: one event-control owner and its optional presentation adapters.
pub struct CutscenePlugins;

impl PluginGroup for CutscenePlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        let group = bevy::app::PluginGroupBuilder::start::<Self>()
            .add(CutsceneEventPlugin)
            .add(ScreenFadePresentationPlugin)
            .add(CutsceneHudSuppressionPlugin)
            .add(CutsceneNameplatePlugin)
            .add(kuluu_render_actors::event_other_pcs::EventOtherPcPlugin)
            .add(crate::shot_dissolve::ShotDissolvePlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(kuluu_render_effects::cutscene_self_placement::CutsceneSelfPlacementPlugin)
            .add(kuluu_render_effects::actor_attachment_release::ActorAttachmentReleasePlugin)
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
            .init_resource::<FrameFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<FadePrograms>()
            .init_resource::<ScreenColourCueLog>()
            .add_message::<ScreenAddStage>()
            .add_message::<ScreenFadeStage>()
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
                    apply_screen_add_stages,
                    apply_screen_fade_stages,
                    tick_screen_fade,
                    drain_cutscene_clock,
                )
                    .chain()
                    .in_set(CutsceneSet::Control),
            );

        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, apply_cutscene_camera_seats);
        // Outside the control set: a seat mid-event reads the placement the same frame's cues
        // made.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            apply_cutscene_camera_seats
                .after(kuluu_render_effects::cutscene_self_placement::hold_cutscene_self_placement),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            load_fade_programs.run_if(resource_exists_and_changed::<CutsceneFadeDatRoot>),
        );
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
    frame: Option<ResMut<FrameFade>>,
    mut names: ResMut<EventNameOverrides>,
    hud_hidden: Option<ResMut<HudHidden>>,
    plates: Option<ResMut<EventNameplates>>,
    dissolve: Option<ResMut<crate::shot_dissolve::ShotDissolve>>,
    other_pcs: Option<ResMut<kuluu_render_actors::event_other_pcs::EventOtherPcHide>>,
) {
    debug!(was_active = mode.active, "cutscene mode: session boundary");
    *mode = CutsceneMode::default();
    fade.clear();
    if let Some(mut add) = add {
        add.clear();
    }
    if let Some(mut frame) = frame {
        frame.clear();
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
    use ffxi_event::{
        FourCc, SCHEDULER_FADE_DAT_ID, SCHEDULER_TAG_FADE_IN, SCHEDULER_TAG_FADE_OUT,
    };
    use kuluu_render_core::snapshot::SceneState;
    use kuluu_render_effects::cutscene_control::test_support::*;
    use kuluu_render_effects::scheduler_runtime::ROUTINE_FPS;

    use crate::camera::OperatorCamera;
    use crate::screen_add_view::ScreenColourPass;

    use std::time::Duration;

    use ffxi_dat::scheduler::SCREEN_COLOR_UNIT;

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<HudHidden>()
            .init_resource::<CutsceneMode>()
            .init_resource::<ScreenFade>()
            .init_resource::<FrameFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<ScreenColourCueLog>()
            .add_message::<ScreenAddStage>()
            .add_message::<ScreenFadeStage>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<EventNameOverrides>()
            .insert_resource(synthetic_programs())
            .add_plugins(ScreenFadePresentationPlugin)
            .add_systems(
                Update,
                (
                    drain_cutscene_events,
                    apply_screen_add_stages,
                    apply_screen_fade_stages,
                    apply_cutscene_hud_hide,
                    tick_screen_fade,
                )
                    .chain()
                    .before(CutsceneSet::Presentation),
            );
        app.world_mut().spawn(OperatorCamera);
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

    /// How much of the displayed scene the drawn screen colour takes away.
    fn drawn_dark(app: &mut App) -> f32 {
        let mut passes = app.world_mut().query::<&ScreenColourPass>();
        passes
            .iter(app.world())
            .next()
            .map_or(0.0, |pass| 1.0 - pass.tint().iter().sum::<f32>() / 3.0)
    }

    // Event DAT 30904 `fdos` and `fdis` stage only 0x51, so they cover the whole frame and
    // leave the scene's screen colour alone.
    #[test]
    fn a_frame_colour_cue_covers_the_frame_and_the_event_end_clears_it() {
        let mut app = test_app();
        app.world_mut().resource_mut::<FadePrograms>().insert_frame(
            *b"fdos",
            frame_program(*b"fdos", [0, 0, 0, SCREEN_COLOR_UNIT]),
        );
        step(&mut app, 0.0);

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 225 });
        push(&mut app, fade_cue(*b"fdos"));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(
            app.world().resource::<FrameFade>().tint()[..3],
            [0.0, 0.0, 0.0]
        );
        assert_eq!(drawn_dark(&mut app), 0.0, "the scene colour is untouched");

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0.0);
        assert!(app.world().resource::<FrameFade>().is_clear());
    }

    #[test]
    fn a_fade_cue_drives_the_screen_to_black_and_latches_there() {
        let mut app = test_app();
        step(&mut app, 0.0);
        assert_eq!(drawn_dark(&mut app), 0.0, "starts clear");

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32 / 2.0);
        let mid = drawn_dark(&mut app);
        assert!(mid > 0.0 && mid < 1.0, "partially opaque mid-stage: {mid}");

        step(&mut app, FADE_FRAMES as f32 / 2.0);
        assert_eq!(
            drawn_dark(&mut app),
            1.0,
            "fully black at the authored duration"
        );

        // The drive task's destructor snaps the field to the destination and nothing
        // else writes it, so the screen stays black with no driver left.
        step(&mut app, FADE_FRAMES as f32 * 10.0);
        assert_eq!(drawn_dark(&mut app), 1.0, "latched");

        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_IN));
        step(&mut app, FADE_FRAMES as f32 / 2.0);
        let mid_in = drawn_dark(&mut app);
        assert!(mid_in > 0.0 && mid_in < 1.0, "fading back in: {mid_in}");

        step(&mut app, FADE_FRAMES as f32 / 2.0);
        assert_eq!(drawn_dark(&mut app), 0.0, "returns to clear");
    }

    /// An event that faded to black and has not ended yet.
    fn black_event_app() -> App {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 1.0);
        app
    }

    fn screen_colour_hold() -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::ScreenColourHold,
        }
    }

    /// docs/event-15-end-screen-colour-paired-implement-084c-w328-20261224.json
    #[test]
    fn a_black_screen_survives_a_server_release_until_the_zone_change() {
        let mut app = black_event_app();
        push(&mut app, screen_colour_hold());
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 1.0, "black after the release");
        assert!(!app.world().resource::<CutsceneMode>().active);
        assert!(!app.world().resource::<HudHidden>().cutscene);

        push(
            &mut app,
            ViewerEvent::ZoneChanged {
                from: Some(31),
                to: 31,
            },
        );
        step(&mut app, 1.0);
        assert_eq!(drawn_dark(&mut app), 0.0, "the zone change clears it");
    }

    /// Guard: an event that ends by its own script keeps its black only for the zone hold.
    #[test]
    fn an_event_that_ends_by_its_own_script_lifts_its_black_after_the_zone_hold() {
        let mut app = black_event_app();
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        assert_eq!(drawn_dark(&mut app), 1.0, "held for a zone change");
        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 0.0);
    }

    /// Only a black screen was observed to stay, so a fade that the release interrupts ends
    /// as it does without the release.
    #[test]
    fn a_server_release_before_black_does_not_hold_the_screen() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32 / 2.0);
        push(&mut app, screen_colour_hold());
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        step(&mut app, FADE_FRAMES as f32);
        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 0.0);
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

    /// A map load or restore runs inside an event, which stays active across both.
    #[test]
    fn a_scene_map_load_and_restore_leave_the_event_active() {
        let mut app = test_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 214 });
        step(&mut app, 1.0);
        for cue in [
            CutsceneCue::SceneMapLoad { map: 86 },
            CutsceneCue::SceneMapRestore,
        ] {
            push(&mut app, ViewerEvent::Cutscene { cue });
            step(&mut app, 1.0);
            assert!(app.world().resource::<CutsceneMode>().active);
        }
    }

    /// 0x20 0 writes only the control lock, so the running event keeps holding the player,
    /// and the lock that outlives it comes from the snapshot.
    /// docs/event-movement-gate-static-trace-implement-0e8f-w16-20261224.json
    #[test]
    fn a_control_release_inside_an_event_does_not_free_the_player() {
        let mut app = test_app();
        app.init_resource::<SceneState>();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 100 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::PlayerControl { locked: false },
            },
        );
        step(&mut app, 1.0);
        let mode = *app.world().resource::<CutsceneMode>();
        assert!(mode.holds_movement() && mode.holds_player());

        let lock = kuluu_snapshot::ControlLock {
            locked: true,
            pending_talk: None,
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .control_lock = lock;
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let mode = *app.world().resource::<CutsceneMode>();
        assert!(!mode.active && mode.holds_movement() && mode.control_lock == lock);
        assert!(!mode.holds_player(), "the kept lock leaves the world keys");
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
            .add_systems(Update, apply_cutscene_camera_seats);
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

    const DRAWN_HEADING: u8 = 64;
    const SERVER_HEADING: u8 = 192;

    fn moved_camera() -> crate::camera::ChaseCamera {
        crate::camera::ChaseCamera {
            yaw: 1.0,
            pitch: 0.1,
            distance: 7.0,
            snap_to_anchor: false,
            ..Default::default()
        }
    }

    fn seat_app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .insert_resource(moved_camera())
            .add_systems(Update, apply_cutscene_camera_seats);
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_pos.heading = SERVER_HEADING;
        let mut drawn = scene.snapshot.self_pos;
        drawn.heading = DRAWN_HEADING;
        scene.snapshot.self_drawn_pos = Some(drawn);
        app
    }

    fn assert_seated(app: &App, heading: u8) {
        let chase = app.world().resource::<crate::camera::ChaseCamera>();
        assert_eq!(
            chase.yaw,
            kuluu_render_core::coords::yaw_for_heading(heading)
        );
        assert_eq!(chase.pitch, 1.5f32.atan2(4.0));
        assert_eq!(chase.distance, 4.0);
        assert!(chase.snap_to_anchor);
    }

    fn assert_kept(app: &App) {
        let chase = app.world().resource::<crate::camera::ChaseCamera>();
        assert_eq!((chase.yaw, chase.pitch, chase.distance), (1.0, 0.1, 7.0));
        assert!(!chase.snap_to_anchor);
    }

    fn seat_cue(at_end: bool) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::CameraSeat { at_end },
        }
    }

    #[test]
    fn a_case_zero_seats_behind_the_drawn_heading() {
        let mut app = seat_app();
        push(&mut app, seat_cue(false));
        app.update();
        assert_seated(&app, DRAWN_HEADING);
    }

    #[test]
    fn an_end_seat_takes_the_players_own_heading_over_a_moved_camera() {
        let mut app = seat_app();
        push(&mut app, seat_cue(false));
        app.update();
        *app.world_mut().resource_mut::<crate::camera::ChaseCamera>() = moved_camera();
        push(&mut app, seat_cue(true));
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert_seated(&app, SERVER_HEADING);
    }

    /// Moves the camera away, runs one frame and reports whether that frame seated it.
    fn seats_again(app: &mut App) -> bool {
        *app.world_mut().resource_mut::<crate::camera::ChaseCamera>() = moved_camera();
        app.update();
        app.world()
            .resource::<crate::camera::ChaseCamera>()
            .snap_to_anchor
    }

    #[test]
    fn an_end_seat_repeats_until_the_body_leaves_the_events_place() {
        let mut app = seat_app();
        let body = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::IsSelf,
                Transform::from_xyz(-321.0, 0.0, -434.0),
            ))
            .id();
        push(&mut app, seat_cue(true));
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert_seated(&app, SERVER_HEADING);
        assert!(seats_again(&mut app), "the body is still away");

        app.world_mut()
            .entity_mut(body)
            .insert(Transform::default());
        assert!(seats_again(&mut app), "the first frame at home");
        assert!(!seats_again(&mut app), "the seat is done");
        assert_kept(&app);
    }

    #[test]
    fn an_end_seat_stops_when_the_body_never_returns_or_an_event_starts() {
        let mut app = seat_app();
        app.init_resource::<Time>();
        app.world_mut().spawn((
            kuluu_render_core::components::IsSelf,
            Transform::from_xyz(-321.0, 0.0, -434.0),
        ));
        push(&mut app, seat_cue(true));
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(END_SEAT_WAIT_SECS));
        assert!(seats_again(&mut app));
        assert!(!seats_again(&mut app), "the wait is over");

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::ZERO);
        push(&mut app, seat_cue(true));
        app.update();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 201 });
        assert!(!seats_again(&mut app), "a new event owns the camera");
    }

    #[test]
    fn a_kept_camera_is_seated_once_and_held_again() {
        let mut app = seat_app();
        app.insert_resource(CutsceneMode {
            camera_kept: true,
            ..Default::default()
        });
        app.world_mut()
            .spawn((kuluu_render_core::components::IsSelf, Transform::default()));
        let locked = |app: &App| app.world().resource::<CutsceneMode>().camera_locked;
        push(&mut app, seat_cue(true));
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert_seated(&app, SERVER_HEADING);
        assert!(!locked(&app), "the seat needs the free camera");
        assert!(!seats_again(&mut app));
        assert!(locked(&app));
    }

    #[test]
    fn an_end_without_a_seat_cue_keeps_the_view() {
        let mut app = seat_app();
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraLock { lock: false },
            },
        );
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert_kept(&app);
    }

    #[test]
    fn a_first_person_view_is_not_seated() {
        let mut app = seat_app();
        app.insert_resource(kuluu_render_core::view_camera::CameraMode::FirstPerson);
        push(&mut app, seat_cue(false));
        push(&mut app, seat_cue(true));
        app.update();
        assert_kept(&app);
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
                >= kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64
                    + 12.0 * kuluu_render_core::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
            "anchored at noon"
        );

        push(&mut app, clock_hold(true, Some(8)));
        step(&mut app, 60.0);
        let frozen = app.world().resource::<VanaClock>().earth_unix_now();
        assert_eq!(
            frozen,
            kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64
                + 8.0 * kuluu_render_core::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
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
                >= kuluu_render_core::vana_time::EARTH_EPOCH_UNIX as f64
                    + 12.0 * kuluu_render_core::vana_time::EARTH_SECS_PER_VANA_HOUR as f64,
            "back on the running anchor"
        )
    }

    #[test]
    fn freeze_at_hour_minute_lands_on_the_authored_hour_and_minute() {
        let mut clock = VanaClock::default();
        clock.freeze_at_hour_minute(8, 0, ClockHoldOrigin::Cutscene);
        assert_eq!(
            kuluu_render_core::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "8:00"
        );
        clock.freeze_at_hour_minute(8, 30, ClockHoldOrigin::Cutscene);
        assert_eq!(
            kuluu_render_core::vana_time::format_vana_time(clock.earth_unix_secs_now()),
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
            kuluu_render_core::vana_time::format_vana_time(clock.earth_unix_secs_now()),
            "0:30"
        );
        let date =
            kuluu_render_core::vana_time::VanaDate::from_earth_unix(clock.earth_unix_secs_now());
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
        let date =
            kuluu_render_core::vana_time::VanaDate::from_earth_unix(clock.earth_unix_secs_now());
        assert_eq!(date.day, 15, "jumped to Vana day 14 (1-based 15)");
        assert_eq!(
            kuluu_render_core::vana_time::format_vana_time(clock.earth_unix_secs_now()),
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
        assert_eq!(drawn_dark(&mut app), 1.0);

        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0.0);
        assert!(
            !app.world().resource::<HudHidden>().cutscene,
            "the HUD comes back without waiting for a CameraLock release"
        );

        step(&mut app, 1.0);
        assert_eq!(
            drawn_dark(&mut app),
            1.0,
            "black holds for the zone change after the event ends"
        );

        wait_out_black_hold(&mut app);
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 0.0, "no driver, no black screen");
        assert!(!app.world().resource::<CutsceneMode>().active);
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
            assert_eq!(drawn_dark(&mut app), 1.0);

            push(&mut app, exit);
            step(&mut app, 0.0);
            assert_eq!(drawn_dark(&mut app), 0.0, "cleared on the same frame");
            assert!(!app.world().resource::<HudHidden>().cutscene);
        }
    }

    /// A 0xB5 rename resolves its actor to a server id (the local player
    /// through the table's self id). The event's end keeps the name; a server
    /// name write, a despawn or a zone change ends it
    /// (docs/packet-audit-static-answers-implement-2d89-w140-20261228.json).
    #[test]
    fn an_entity_name_cue_outlives_the_event_until_the_name_is_written_again() {
        const SELF: u32 = 0x010E_6001;
        const NPC: u32 = 0x010E_6032;
        const OTHER: u32 = 0x010E_6033;
        let mut app = test_app();
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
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
        for server_id in [NPC, OTHER] {
            push(
                &mut app,
                name_cue(kuluu_snapshot::CutsceneActor::Entity { server_id }),
            );
        }
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let names = app.world().resource::<EventNameOverrides>();
        for id in [SELF, NPC, OTHER] {
            assert_eq!(names.get(id), Some("Sajj'aka"), "kept past the event");
        }

        push(&mut app, ViewerEvent::ActorNameRewritten { id: NPC });
        push(&mut app, ViewerEvent::EntityRemoved { id: OTHER });
        step(&mut app, 1.0);
        let names = app.world().resource::<EventNameOverrides>();
        assert_eq!(names.get(NPC), None);
        assert_eq!(names.get(OTHER), None);
        assert_eq!(names.get(SELF), Some("Sajj'aka"));

        push(&mut app, ViewerEvent::ZoneChanged { from: None, to: 1 });
        step(&mut app, 1.0);
        assert_eq!(app.world().resource::<EventNameOverrides>().get(SELF), None);
    }

    #[test]
    fn a_fade_cue_from_the_vm_reaches_the_screen() {
        // The matcher half of kuluu
        // `wire_translate::tests::a_fade_cue_from_the_vm_arrives_as_a_viewer_event`: that
        // test pins what the producer emits, this one that the renderer still recognises it.
        let mut app = test_app();
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 1.0);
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
        assert_eq!(drawn_dark(&mut app), 0.0);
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
        let half = drawn_dark(&mut app);
        assert!(half > 0.0 && half < 1.0, "still mid-fade at 2x: {half}");
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 1.0);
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

    /// The stage 0x72 that the scheduler runtime fires for a `who0` or `whi1` routine.
    fn flash_stage(app: &mut App, tag: FourCc) {
        let (rgba, frames) = if tag == FLASH_ON {
            (WHITE_ADD, 15)
        } else {
            ([0x00, 0x00, 0x00, SCREEN_COLOR_UNIT], 60)
        };
        let routine = screen_add_routine(tag, rgba, frames);
        let stage = ScreenAddStage::of(tag, &routine.stages[0]).expect("0x72 stage");
        app.world_mut().write_message(stage);
    }

    fn flash_app() -> App {
        let mut app = test_app();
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
    fn who0_ramps_to_white_and_latches_until_whi1_clears_it() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, flash_cue(FLASH_ON));
        flash_stage(&mut app, FLASH_ON);
        step_frames(&mut app, 5);
        let mid = added(&app)[0];
        assert!(mid > 0.0 && mid < 1.0, "who0 ramps from its stage: {mid}");
        step_frames(&mut app, 15);
        assert_eq!(added(&app), [1.0; 3], "who0 ends at full white");
        step_frames(&mut app, 60);
        assert_eq!(added(&app), [1.0; 3], "the colour latches");

        push(&mut app, flash_cue(FLASH_OFF));
        flash_stage(&mut app, FLASH_OFF);
        step_frames(&mut app, 30);
        let fading = added(&app)[0];
        assert!(fading > 0.0 && fading < 1.0, "whi1 fades: {fading}");
        step_frames(&mut app, 35);
        assert!(app.world().resource::<ScreenAdd>().is_clear());

        let log = app.world().resource::<ScreenColourCueLog>();
        let cues: Vec<_> = log
            .entries()
            .filter(|c| matches!(c.kind, ScreenColourCueKind::Scheduler { .. }))
            .map(|c| (c.tag, c.applied))
            .collect();
        assert_eq!(cues, [(FLASH_ON, true), (FLASH_OFF, true)]);
    }

    /// A 30905 cue alone no longer starts the colour: the routine's own stage does, once.
    #[test]
    fn a_who_cue_starts_the_colour_only_through_its_stage() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
        push(&mut app, flash_cue(*b"who1"));
        step_frames(&mut app, 20);
        assert!(app.world().resource::<ScreenAdd>().is_clear());

        flash_stage(&mut app, FLASH_ON);
        step_frames(&mut app, 5);
        let first = added(&app)[0];
        step_frames(&mut app, 5);
        let second = added(&app)[0];
        assert!(
            (second - 2.0 * first).abs() < 0.01,
            "one linear ramp from 0: {first} then {second}"
        );
        let stages = app
            .world()
            .resource::<ScreenColourCueLog>()
            .entries()
            .filter(|c| matches!(c.kind, ScreenColourCueKind::AddStage { .. }))
            .count();
        assert_eq!(stages, 1);
    }

    #[test]
    fn a_tag_with_no_additive_stage_adds_nothing() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step_frames(&mut app, 40);
        assert!(app.world().resource::<ScreenAdd>().is_clear());
    }

    /// The routine fires its stage in the last frame before the event ends. The emitters are
    /// added after event control, so only their own order puts them before it.
    #[test]
    fn a_stage_in_the_last_frame_of_an_event_does_not_outlive_it() {
        use kuluu_render_effects::scheduler_runtime::{SchedulerStageEvent, ScreenStagePlugin};
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .add_plugins((CutsceneEventPlugin, ScreenStagePlugin));
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        app.update();

        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: Entity::PLACEHOLDER,
            target: None,
            stage: screen_add_routine(FLASH_ON, WHITE_ADD, 15).stages.remove(0),
            scheduler: FLASH_ON,
        });
        step(&mut app, 1.0);
        assert_ne!(added(&app), [0.0; 3], "the stage applies in its own frame");

        push(&mut app, ViewerEvent::CutsceneEnded);
        step_frames(&mut app, 20);
        assert!(app.world().resource::<ScreenAdd>().is_clear());
    }

    #[test]
    fn event_end_and_session_release_clear_a_latched_flash() {
        let mut app = flash_app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        flash_stage(&mut app, FLASH_ON);
        step_frames(&mut app, 20);
        assert_eq!(added(&app), [1.0; 3]);
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        assert!(app.world().resource::<ScreenAdd>().is_clear());
        assert!(app
            .world()
            .resource::<ScreenColourCueLog>()
            .entries()
            .any(|c| matches!(c.kind, ScreenColourCueKind::Cleared { .. })));

        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 205 });
        flash_stage(&mut app, FLASH_ON);
        step_frames(&mut app, 20);
        assert_eq!(added(&app), [1.0; 3]);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(app.world().resource::<ScreenAdd>().is_clear());
    }

    #[test]
    fn the_baseline_hides_the_compass_and_clock_for_an_event_and_the_icons_for_a_held_camera() {
        let mut app = test_app();
        app.add_plugins(BaselineEventHudPlugin);
        let cluster = app
            .world_mut()
            .spawn((
                kuluu_render_ui::hud_hide::CompassClockCluster,
                Visibility::Inherited,
            ))
            .id();
        let icons = app
            .world_mut()
            .spawn((
                kuluu_render_ui::hud_hide::StatusIconCluster,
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
        assert_eq!(
            *app.world().get::<Visibility>(icons).unwrap(),
            Visibility::Inherited,
            "a talk that leaves the camera keeps the icons"
        );
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = true;
        step(&mut app, 0.0);
        assert_eq!(
            *app.world().get::<Visibility>(icons).unwrap(),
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
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .add_plugins(CutsceneEventPlugin);
        if fade {
            app.add_plugins(ScreenFadePresentationPlugin);
        }
        if hud {
            app.add_plugins(CutsceneHudSuppressionPlugin);
        }
        settle_programs(&mut app);
        app.world_mut().spawn(OperatorCamera);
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
        let mut passes = app.world_mut().query::<&ScreenColourPass>();
        assert_eq!(passes.iter(app.world()).count(), 0);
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
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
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
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .add_plugins(CutscenePlugins);
        settle_programs(&mut app);
        app.world_mut().spawn(OperatorCamera);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        push(&mut app, fade_cue(SCHEDULER_TAG_FADE_OUT));
        step(&mut app, FADE_FRAMES as f32);
        assert_eq!(drawn_dark(&mut app), 1.0);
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
    fn a_kept_camera_stays_held_with_the_hud_shown_until_a_zone_change() {
        let mut app = plugin_app(false, true);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 599 });
        lock(&mut app, true);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::CameraKept,
            },
        );
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 1.0);
        let mode = app.world().resource::<CutsceneMode>();
        assert!(!mode.active && mode.camera_locked);
        assert!(!app.world().resource::<HudHidden>().cutscene);
        push(
            &mut app,
            ViewerEvent::ZoneChanged {
                from: Some(230),
                to: 231,
            },
        );
        step(&mut app, 1.0);
        assert_eq!(
            *app.world().resource::<CutsceneMode>(),
            CutsceneMode::default()
        );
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
        assert_eq!(drawn_dark(&mut app), 0.0);
    }

    #[test]
    fn the_release_runs_without_the_hud_adapter() {
        let mut app = plugin_app(false, false);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(!app.world().resource::<CutsceneMode>().active);
    }

    #[test]
    fn the_session_release_clears_the_hide() {
        use kuluu_render_actors::event_other_pcs::{EventOtherPcHide, EventOtherPcPlugin};
        use kuluu_snapshot::EntityKind;

        const SELF_ID: u32 = 7;
        const OTHER_ID: u32 = 8;
        /// Zone 53 Halshaob event 300's mode word.
        const EVENT_300_MODE: u16 = 0x2013;

        fn hides(app: &App, id: u32, kind: EntityKind) -> bool {
            let table = app
                .world()
                .resource::<kuluu_render_core::entity_table::EntityTable>();
            app.world()
                .resource::<EventOtherPcHide>()
                .withholds(table, id, kind)
        }

        fn start(app: &mut App, mode: u16) {
            push(app, ViewerEvent::CutsceneStarted { event_id: 300 });
            push(
                app,
                ViewerEvent::Cutscene {
                    cue: CutsceneCue::LocalMode { mode },
                },
            );
            app.update();
        }

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .add_plugins((CutsceneEventPlugin, EventOtherPcPlugin));
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(SELF_ID));
        app.update();

        start(&mut app, EVENT_300_MODE);
        app.world_mut()
            .run_system_cached(release_cutscene_control)
            .unwrap();
        assert!(!app.world().resource::<EventOtherPcHide>().active());
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode {
                    mode: EVENT_300_MODE,
                },
            },
        );
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "the span closed");
    }
}

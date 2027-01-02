//! The local player's movement on the fixed tick: server placement, dispatch, ground recovery,
//! prediction and stair capture.

use super::*;

use crate::view_native::AppPhase;

/// The stages of one fixed movement tick. A replacement of [`LocalMovementPlugin`] puts its
/// systems in these stages, so the obstacle rebuild, terrain cadence, body facing and camera
/// keep their order against it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalMovementSet {
    /// Server placements and event walk requests.
    Intake,
    /// The one writer of the tick's movement command and of [`LocalPlayerPrediction`].
    Dispatch,
    /// The corrective command for a pose under every floor.
    Recovery,
    /// The prediction's copy to the drawn body's render positions.
    Predict,
    Capture,
}

fn configure_movement_sets(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (
            LocalMovementSet::Intake,
            LocalMovementSet::Dispatch,
            LocalMovementSet::Recovery,
            LocalMovementSet::Predict,
            LocalMovementSet::Capture,
        )
            .chain(),
    );
}

/// Owns the local player's movement command and predicted pose. A profile replaces it by
/// disabling it and adding a plugin whose writer runs in [`LocalMovementSet::Dispatch`].
/// [`AutoRun`], [`HeadingTurnAccum`] and [`CommandTx`] are shared input contracts, which the
/// composition registers.
pub struct LocalMovementPlugin;

impl Plugin for LocalMovementPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalPlayerPrediction>()
            .init_resource::<DispatchLocals>();
        configure_movement_sets(app);
        app.add_systems(
            FixedUpdate,
            (
                (note_server_reposition_system, note_event_walk_system)
                    .chain()
                    .in_set(LocalMovementSet::Intake),
                dispatch_movement_system.in_set(LocalMovementSet::Dispatch),
                recover_self_ground_system.in_set(LocalMovementSet::Recovery),
                stair_capture_system.in_set(LocalMovementSet::Capture),
            )
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset_local_movement);
    }
}

/// Moves the drawn body with the predicted pose between server reports. Without it the movement
/// commands stay authoritative, and nothing on the fixed tick moves the drawn body.
pub struct LocalPredictionPlugin;

impl Plugin for LocalPredictionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalPlayerPrediction>();
        configure_movement_sets(app);
        app.add_systems(
            FixedUpdate,
            apply_self_prediction_system
                .in_set(LocalMovementSet::Predict)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            seed_self_render_pos_system
                .after(kuluu_render::scene::ensure_self_render_pos_system)
                .before(crate::view_native::camera_collision::resolve_camera)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Drops the local movement state, auto-run included, when the in-game phase ends: the
/// reference clears auto-run before each world entry
/// (docs/autorun-clears-and-compact-log-idle-timer-static-read-implement-2d89-w122-20261228.json,
/// read from the executable, not observed in a trial).
pub fn reset_local_movement(
    mut autorun: ResMut<AutoRun>,
    mut prediction: ResMut<LocalPlayerPrediction>,
    mut locals: ResMut<DispatchLocals>,
    mut move_intent: ResMut<kuluu_render::combat_stance::SelfMoveIntent>,
) {
    *autorun = AutoRun::default();
    *prediction = LocalPlayerPrediction::default();
    *locals = DispatchLocals::default();
    *move_intent = kuluu_render::combat_stance::SelfMoveIntent::default();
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
    mut field_dbg: ResMut<super::super::walker::debug::FieldDebug>,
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
            .map(|clock| super::super::walker::reference_motion::FrameClock {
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
        locals.walker = super::super::walker::Walker::default();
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
                locals.event_walker = super::super::walker::Walker::default();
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
                    let walls = super::super::walker::obstacles::ObstacleSet {
                        doors: env.obstacles.doors.clone(),
                        ..default()
                    };
                    let pace = speed.max(move_speed_yps(state.snapshot.self_pos.speed, false));
                    let res = super::super::walker::step::step(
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
        locals.walker = super::super::walker::Walker::default();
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
    // The open Map is the exception: its pan and zoom systems own both sticks, so neither walks
    // the character nor turns the camera.
    let map_owns_sticks = kuluu_render::hud::map_screen::map_open(&mode);
    let stick_move = if map_owns_sticks {
        Vec2::ZERO
    } else {
        env.pad.movement
    };
    let pad_move = if dialog_driven || dismounting || primer_open {
        Vec2::ZERO
    } else if stick_move != Vec2::ZERO {
        stick_move
    } else {
        env.pointer_walk
            .as_deref()
            .map_or(Vec2::ZERO, |walk| walk.0)
    };
    let pointer_walks = pad_move != Vec2::ZERO && stick_move == Vec2::ZERO;
    let pad_cam = if dialog_driven || primer_open || map_owns_sticks {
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
    let camera_unheld = lock_on.held_target().is_none()
        && !crate::view_native::target_selection::ground_target::holds_camera_keys(&mode, keys);
    let camera_keys = camera_unheld && !mode.takes_arrow_keys();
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
    if camera_unheld && !in_picker && keys.just_pressed(KeyCode::Home) {
        chase.yaw = super::super::camera_collision::continuous_yaw(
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
    let light_stick = stick_move != Vec2::ZERO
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
    let key_panning = !mode.takes_arrow_keys()
        && (bindings.pressed(Action::CameraYawLeft, keys)
            || bindings.pressed(Action::CameraYawRight, keys));
    let camera_panning =
        key_panning || pad_cam.x != 0.0 || env.pointer.left || env.pointer.right || drive_c != 0;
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
        locals.walker = super::super::walker::Walker::default();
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
    // An event scene map does not ground the wire pose while the event runs. Its floor would
    // move the player in the zone, as the Ancestry Moogle meadow lies 14.2 yalms above the Port
    // Bastok pose. A scene map that outlasts its event carries the player and stops them at its
    // walls (docs/charts/npc-event-scene-map-at-end.md).
    let geometry_ready = (state.snapshot.event_scene_zone.is_none()
        || !env.cutscene.holds_player())
        && kuluu_render::snapshot::effective_zone_file_id(&state.snapshot)
            .is_some_and(|file| env.collision.source_file_id() == Some(file));
    let mut basis_pos = basis_pos;
    // The exterior roof is not valid support while an interior handoff is incomplete.
    if geometry_ready
        && locals.ground_seed
        && super::super::grounding::fresh_placement_geometry_ready(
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
                deck_height = ?env.elevators.deck_under(wire),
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
            use super::super::walker::reference_contact::{edge_hold, edge_rest};
            let caught = if locals.zone_in_seed {
                // A zone-in that starts at the sent point can come to rest on an edge on the way
                // down.
                (!starts_on_floor)
                    .then(|| edge_rest(&*env.collision, arrival, -floor_z))
                    .flatten()
            } else {
                // The column has nothing but a floor over the sent point. An edge beside it at the
                // sent height holds a placement inside the zone before that floor can.
                (floor_z < basis_pos.z)
                    .then(|| edge_hold(&*env.collision, arrival))
                    .flatten()
            };
            use super::super::walker::reference_contact::{settle_on_floor, settle_placement};
            let settled = caught.unwrap_or_else(|| {
                // A zone-in on the floor starts there, not at the sent height.
                if starts_on_floor {
                    settle_on_floor(&*env.collision, arrival, -floor_z)
                } else {
                    settle_placement(&*env.collision, arrival, -floor_z)
                }
            });
            let floor_z = -settled.y;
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
            if chase.snap_in_zone {
                chase.seat_shift = Vec2::new(arrival.x - settled.x, arrival.z - settled.z);
            }
            let (x, y) = (settled.x, -settled.z);
            if (floor_z - basis_pos.z).abs() > 1e-3
                || (x - basis_pos.x).hypot(y - basis_pos.y) > 1e-3
            {
                // The session drops moves while a server reposition runs and keeps the server
                // position, which a later event would then draw. It takes a correction.
                if let Some((zone_id, self_id)) =
                    state.snapshot.zone_id.zip(state.snapshot.self_char_id)
                {
                    let _ = cmd_tx.0.try_send(AgentCommand::GroundCorrection {
                        zone_id,
                        self_id,
                        x: basis_pos.x,
                        y: basis_pos.y,
                        z: floor_z,
                        heading: self_pos.heading,
                        settled: Some([x, y]),
                    });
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
            let failure = super::super::grounding::GroundingFailed {
                wire_position: basis_pos,
            };
            if locals.grounding_failure.is_none() {
                tracing::warn!(
                    ?failure,
                    "holding self placement until collision support is available"
                );
            }
            locals.grounding_failure = Some(failure);
            // The zone's collision is there and has no face in this column, so the body stays on
            // the sent point. The camera settles on it as on a floor.
            chase.awaiting_floor = false;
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
        let res = super::super::walker::terrain_policy::step(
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
        super::super::walker::debug::record_tick(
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
    // RoutineMotionPlugin documents why these integrators publish one schedule before this system runs).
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
    let res = super::super::walker::terrain_policy::step(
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

    super::super::walker::debug::record_tick(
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

/// A player placed at any height in a lift box comes to rest on the deck and not on the floor of
/// the pit under it (docs/charts/movement-lift-boarding.md).
pub(super) fn seed_floor_on_deck(
    elevators: &kuluu_render::elevators::ZoneElevators,
    placed: Vec3,
    floor_z: f32,
) -> f32 {
    elevators
        .deck_under([placed.x, placed.y, placed.z])
        .unwrap_or(floor_z)
}

/// A rider's feet sit on the lift platform, whatever the walker's column probe
/// found under the shaft. The walker is told it is carried, so it keeps walking
/// but never integrates a descending platform as a drop. The probe can leave the
/// box through its bottom, so last tick's height counts too
/// (docs/charts/movement-lift-boarding.md).
fn ride_lift(
    elevators: &kuluu_render::elevators::ZoneElevators,
    walker: &mut super::super::walker::Walker,
    wire: [f32; 3],
    previous_z: f32,
) -> f32 {
    let platform = elevators
        .deck_under(wire)
        .or_else(|| elevators.deck_under([wire[0], wire[1], previous_z]));
    walker.reference.set_carried(platform.is_some());
    match platform {
        Some(platform_z) => {
            walker.mode = super::super::walker::WalkMode::Stopped;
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
pub(super) const UNDER_FLOOR_RECOVERY_SECS: f32 = 0.5;

#[derive(Debug, Clone, Copy)]
pub(super) struct GroundRecoveryCandidate {
    pub(super) zone_id: u16,
    pub(super) self_id: u32,
    pub(super) reported_pos: Vec3,
    pub(super) recovered_z: f32,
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
    pub(super) fn observe(&mut self, candidate: Option<GroundRecoveryCandidate>, dt: f32) -> bool {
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

    pub(super) fn mark_queued(&mut self) {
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
        settled: None,
    }
}

/// Inert while a zone/interior load is in flight: the "under every floor is
/// unreachable by walking" argument holds only over a *complete* collision set,
/// and `sub_area_activation` swaps an interior in behind the exterior shell
/// asynchronously — mid-swap an indoor player's column holds only the shell
/// above them, and recovering onto it is the kuluu-0nnl roof snap. The load
/// outlasts [`UNDER_FLOOR_RECOVERY_SECS`], so the debounce alone cannot cover
/// this.
pub(super) fn ground_recovery_candidate(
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
    // A body on a floor edge beside its column is supported, whatever lies over it.
    let feet = Vec3::new(column.x, feet_y, column.y);
    if super::super::walker::reference_contact::edge_hold(collision, feet).is_some() {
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

#[cfg(test)]
mod plugin_tests {
    use super::super::tests::movement_world;
    use super::*;
    use crate::view_native::world_plugins::WorldPlugins;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use kuluu_render::{CurrRenderPos, KeyBind, PrevRenderPos};

    const FRAME: Duration = Duration::from_millis(33);
    /// The server's x for the player, so a drawn body that follows the prediction is not at zero.
    const START_X: f32 = 3.0;
    const REPLACED_X: f32 = 1.0;

    struct ReplacementMovement;

    impl Plugin for ReplacementMovement {
        fn build(&self, app: &mut App) {
            app.init_resource::<LocalPlayerPrediction>().add_systems(
                FixedUpdate,
                replacement_movement_system
                    .in_set(LocalMovementSet::Dispatch)
                    .run_if(in_state(AppPhase::InGame)),
            );
        }
    }

    fn replacement_movement_system(
        cmd_tx: Res<CommandTx>,
        mut prediction: ResMut<LocalPlayerPrediction>,
    ) {
        prediction.pos = Vec3::new(REPLACED_X, 0.0, 0.0);
        prediction.initialized = true;
        let _ = cmd_tx.0.try_send(AgentCommand::Move {
            x: REPLACED_X,
            y: 0.0,
            z: 0.0,
            heading: 0,
        });
    }

    /// An in-game app holding a first-person turn key, which sends a movement command on each
    /// tick that turns the player, and a drawn self body.
    fn client() -> (App, mpsc::Receiver<AgentCommand>, Entity) {
        let (mut app, commands) = movement_world();
        app.add_plugins(StatesPlugin)
            .insert_state(AppPhase::InGame)
            .init_resource::<kuluu_render::snapshot::EventLog>()
            .insert_resource(CameraMode::FirstPerson)
            .insert_resource(Bindings::from_pairs([(
                Action::TurnLeft,
                KeyBind::new(KeyCode::KeyA),
            )]))
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyA);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = START_X;
        let body = app
            .world_mut()
            .spawn((
                IsSelf,
                Transform::default(),
                PrevRenderPos(Vec3::ZERO),
                CurrRenderPos(Vec3::ZERO),
            ))
            .id();
        (app, commands, body)
    }

    fn run_frames(app: &mut App) {
        for _ in 0..4 {
            app.update();
        }
    }

    fn move_xs(commands: &mut mpsc::Receiver<AgentCommand>) -> Vec<f32> {
        std::iter::from_fn(|| commands.try_recv().ok())
            .filter_map(|command| match command {
                AgentCommand::Move { x, .. } => Some(x),
                _ => None,
            })
            .collect()
    }

    fn drawn_x(app: &App, body: Entity) -> f32 {
        app.world().get::<CurrRenderPos>(body).unwrap().0.x
    }

    #[test]
    fn the_world_group_selects_one_movement_owner_and_accepts_a_replacement() {
        let group = WorldPlugins.build();
        assert!(group.enabled::<LocalMovementPlugin>());
        assert!(group.enabled::<LocalPredictionPlugin>());
        let replaced = WorldPlugins
            .build()
            .disable::<LocalMovementPlugin>()
            .add(ReplacementMovement);
        assert!(!replaced.enabled::<LocalMovementPlugin>());
        assert!(replaced.enabled::<ReplacementMovement>());
        assert!(replaced.enabled::<LocalPredictionPlugin>());
    }

    #[test]
    fn a_replacement_is_the_only_writer_of_the_command_and_the_pose() {
        let (mut app, mut commands, body) = client();
        app.add_plugins((ReplacementMovement, LocalPredictionPlugin));
        run_frames(&mut app);
        let sent = move_xs(&mut commands);
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|x| *x == REPLACED_X), "{sent:?}");
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos.x,
            REPLACED_X
        );
        assert_eq!(drawn_x(&app, body), REPLACED_X);
    }

    #[test]
    fn leaving_prediction_out_keeps_the_movement_command() {
        let (mut app, mut commands, body) = client();
        app.add_plugins(LocalMovementPlugin);
        run_frames(&mut app);
        assert!(!move_xs(&mut commands).is_empty());
        assert_eq!(drawn_x(&app, body), 0.0);
    }

    #[test]
    fn movement_runs_on_the_fixed_tick_and_hands_its_pose_to_the_drawn_body() {
        let (mut app, mut commands, body) = client();
        app.add_plugins((LocalMovementPlugin, LocalPredictionPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        run_frames(&mut app);
        assert!(move_xs(&mut commands).is_empty());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(FRAME));
        run_frames(&mut app);
        assert!(!move_xs(&mut commands).is_empty());
        assert_eq!(drawn_x(&app, body), START_X);
    }

    #[test]
    fn a_zone_change_and_a_disconnect_reset_the_movement_state() {
        let (mut app, _commands, _body) = client();
        app.add_plugins((LocalMovementPlugin, LocalPredictionPlugin));
        run_frames(&mut app);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.zone_generation += 1;
            scene.snapshot.self_pos.pos.x = -START_X;
        }
        run_frames(&mut app);
        assert_eq!(
            app.world().resource::<LocalPlayerPrediction>().pos.x,
            -START_X
        );
        app.world_mut().resource_mut::<AutoRun>().phantom_forward = true;
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(!app.world().resource::<AutoRun>().phantom_forward);
        let prediction = app.world().resource::<LocalPlayerPrediction>();
        assert!(!prediction.initialized);
        assert_eq!(prediction.pos, Vec3::ZERO);
        assert!(app.world().resource::<DispatchLocals>().identity.is_none());
    }
}

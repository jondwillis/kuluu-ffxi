use bevy::picking::Pickable;
use bevy::prelude::*;

use kuluu_render::hud_hide::{HudHidden, HudHideStash};

use kuluu_render::dat_mzb::{
    LastAutoLoadedZone, LoadMzbInFlight, MzbCollisionGeometry, ZONE_SLOT_MAIN,
};
use kuluu_render::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
use kuluu_render::SceneState;
use kuluu_snapshot::{
    CutsceneActor, CutsceneCue, EntityKind, SceneSnapshot, Stage, Vec3 as WireVec3, ViewerEvent,
};

use kuluu_render::hud::downloading_indicator::{spawn_downloading_indicator, DownloadingIndicator};

use super::AppPhase;

const FADE_OUT_SECS: f32 = 0.2;

const FADE_IN_SECS: f32 = 0.4;

const FADE_HOLD_MIN_SECS: f32 = 0.35;

/// How long after the stream ends the overlay keeps its black while the released cutscene takes
/// the camera. The session starts the cutscene on the release, and its first cues follow within
/// a few frames.
const EVENT_REVEAL_SECS: f32 = 0.8;

/// How long a zone-in event that ended under the black still counts as running, so that an event
/// that follows it can arrive. The Manaclipper's second event came 0.52 s after the first ended
/// (docs/landed-check-implement-8d80-w16-20261223.json). One 0.41 s send interval and a server
/// round trip fit inside it; the margin above that is a choice.
const FOLLOW_ON_GRACE_SECS: f32 = 1.5;

const MAX_HOLD_SECS: f32 = 15.0;

/// Least time the Streaming phase lasts. The reference keeps its top banner up for about 6.5 s
/// after the first world frame at login and on a GM zone change into a sparse zone, where the
/// zone's actors arrive early (`docs/trial-goldens/login-streaming-banner-implement-6da8-w20-20261211.json`,
/// `docs/trial-goldens/zone-arrival-gm-zone-100-implement-3b15-w1-20261212.json`).
const STREAMING_MIN_SECS: f32 = 6.5;

/// Quiet time after the last growth of the zone's actor population before Streaming may end.
/// On the walked line into Southern San d'Oria the reference banner stayed up about 33 s. Its
/// entity table held only the own character until about 30 s after the first world frame, and
/// the banner cleared 1.5 to 3 s after the actors arrived
/// (`docs/trial-goldens/zone-arrival-walk-100-to-230-implement-3b15-w15-20261212.json`).
/// Provisional: what ends the reference's stream is not observable from Kuluu.
const ENTITY_SETTLE_SECS: f32 = 2.0;

/// Backstop for an arrival where no zone population actor ever arrives. No route has measured
/// this case.
const STREAMING_MAX_SECS: f32 = 45.0;

/// A new character's first CHAR_PC lands at the origin (the pre-cutscene
/// "unplaced" position) and the cutscene quest corrects it a few seconds in.
/// Hold the loading overlay until a real position arrives; if none does within
/// this window, disconnect and return to the login screen (retail behavior).
const POSITION_WAIT_TIMEOUT_SECS: f32 = 30.0;

/// Whether the overlay must keep waiting for a spawn position. A first-login character sits at
/// the unplaced origin until the cutscene quest sets its real spawn, and lifting on it drops the
/// player through unloaded ground — so wait, but only while an event that could still set it is
/// running. With nothing running, nothing is going to move us: a server that simply stored the
/// origin is no reason to sit on a loading screen. `timed_out` is the backstop for an event that
/// runs but does not place us.
fn hold_for_spawn(pos_real: bool, correctable: bool, timed_out: bool) -> bool {
    !pos_real && correctable && !timed_out
}

/// Whether `pos` is away from the origin, which outside a Mog House is the "unplaced" sentinel a
/// first-login CHAR_PC carries. Any real zone position is far from it, so a per-axis epsilon
/// cleanly separates the two.
fn position_is_real(pos: &WireVec3) -> bool {
    const EPS: f32 = 1e-2;
    pos.x.abs() > EPS || pos.y.abs() > EPS || pos.z.abs() > EPS
}

/// Whether the server has placed the own character. In a Mog House the origin is a real spawn:
/// the 2F unlock event leaves the player there, and the reference reveals its first shot without
/// a wait (docs/event-self-visibility-and-door-reading-implement-084c-w57-20261224.json,
/// `build_check`). The 0x00A myroom cluster says the character is in one.
fn own_position_is_placed(snapshot: &SceneSnapshot) -> bool {
    snapshot.myroom.is_some() || position_is_real(&snapshot.self_pos.pos)
}

#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
enum ZoneOverlayFade {
    #[default]
    Idle,
    FadingOut {
        elapsed: f32,
    },
    Holding {
        elapsed: f32,
    },
    FadingIn {
        elapsed: f32,
    },
    /// The world is loaded and a zone-in cutscene waits to start. The screen stays black under
    /// the chat log and the streaming bar until the stream ends and the cutscene has had
    /// [`EVENT_REVEAL_SECS`] to take the camera. `released_secs` counts from the stream's end.
    StreamHold {
        released_secs: Option<f32>,
    },
}

/// What the zone-in cutscene asks of the overlay on this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct EventArrival {
    /// A cutscene is running or waiting to start, or one that ran under the black may still be
    /// followed, the own position is placed, and the event started while the own character was
    /// still withheld. An event that starts after the character is drawn keeps the world on
    /// screen.
    holds: bool,
    /// The arrival's Streaming phase has ended.
    stream_done: bool,
}

impl ZoneOverlayFade {
    fn alpha(&self) -> f32 {
        match *self {
            ZoneOverlayFade::Idle => 0.0,
            ZoneOverlayFade::FadingOut { elapsed } => (elapsed / FADE_OUT_SECS).clamp(0.0, 1.0),
            ZoneOverlayFade::Holding { .. } | ZoneOverlayFade::StreamHold { .. } => 1.0,
            ZoneOverlayFade::FadingIn { elapsed } => 1.0 - (elapsed / FADE_IN_SECS).clamp(0.0, 1.0),
        }
    }
}

/// The time since a zone-in event last ran under the black overlay.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct FollowOnGrace {
    quiet_secs: Option<f32>,
}

impl FollowOnGrace {
    /// Records this frame and returns whether an event runs or may still follow one. Only an
    /// event under the black starts the wait, and a new load drops it.
    fn observe(&mut self, running: bool, fade: ZoneOverlayFade, dt: f32) -> bool {
        match fade {
            ZoneOverlayFade::FadingOut { .. } => self.quiet_secs = None,
            ZoneOverlayFade::Holding { .. } | ZoneOverlayFade::StreamHold { .. } if running => {
                self.quiet_secs = Some(0.0)
            }
            _ => {
                self.quiet_secs = self
                    .quiet_secs
                    .map(|quiet| quiet + dt)
                    .filter(|quiet| *quiet < FOLLOW_ON_GRACE_SECS)
            }
        }
        running || self.quiet_secs.is_some()
    }
}

/// [`tick`] plus the zone-in cutscene hold. A loaded world that has a cutscene waiting is not
/// revealed: the reference stays black under its streaming bar until the docking cutscene
/// starts (`docs/trial-goldens/zone-arrival-ferry-selbina-impl-cc-w-n5-20261213.json`).
fn step(state: ZoneOverlayFade, dt: f32, ready: bool, event: EventArrival) -> ZoneOverlayFade {
    match state {
        ZoneOverlayFade::Holding { elapsed }
            if ready && event.holds && elapsed + dt >= FADE_HOLD_MIN_SECS =>
        {
            ZoneOverlayFade::StreamHold {
                released_secs: None,
            }
        }
        // The session starts the cutscene a moment after the load can finish. A reveal that began
        // before it arrived goes back to black while the stream still runs.
        ZoneOverlayFade::FadingIn { .. } | ZoneOverlayFade::Idle
            if ready && event.holds && !event.stream_done =>
        {
            ZoneOverlayFade::StreamHold {
                released_secs: None,
            }
        }
        ZoneOverlayFade::StreamHold { released_secs } => {
            // A cutscene that ended or never began leaves nothing to wait for.
            let released = released_secs.or((event.stream_done || !event.holds).then_some(0.0));
            match released {
                Some(secs) if secs + dt >= EVENT_REVEAL_SECS => {
                    ZoneOverlayFade::FadingIn { elapsed: 0.0 }
                }
                Some(secs) => ZoneOverlayFade::StreamHold {
                    released_secs: Some(secs + dt),
                },
                None => ZoneOverlayFade::StreamHold {
                    released_secs: None,
                },
            }
        }
        other => tick(other, dt, ready),
    }
}

fn tick(state: ZoneOverlayFade, dt: f32, ready: bool) -> ZoneOverlayFade {
    match state {
        ZoneOverlayFade::StreamHold { .. } => state,
        ZoneOverlayFade::Idle => ZoneOverlayFade::Idle,
        ZoneOverlayFade::FadingOut { elapsed } => {
            let next = elapsed + dt;
            if next >= FADE_OUT_SECS {
                ZoneOverlayFade::Holding { elapsed: 0.0 }
            } else {
                ZoneOverlayFade::FadingOut { elapsed: next }
            }
        }
        ZoneOverlayFade::Holding { elapsed } => {
            let next = elapsed + dt;
            if (next >= FADE_HOLD_MIN_SECS && ready) || next >= MAX_HOLD_SECS {
                ZoneOverlayFade::FadingIn { elapsed: 0.0 }
            } else {
                ZoneOverlayFade::Holding { elapsed: next }
            }
        }
        ZoneOverlayFade::FadingIn { elapsed } => {
            let next = elapsed + dt;
            if next >= FADE_IN_SECS {
                ZoneOverlayFade::Idle
            } else {
                ZoneOverlayFade::FadingIn { elapsed: next }
            }
        }
    }
}

#[derive(Resource, Default)]
struct HudVisibilityStash(std::collections::HashMap<Entity, Visibility>);

/// Growth of the zone's actor population during Streaming. The server sends a zone's actors
/// some time after the world shows. Kuluu received them about 1 s after it on a GM change into
/// West Ronfaure and about 26 s after it on the walked line into Southern San d'Oria.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct ActorStream {
    /// Largest population count seen in this arrival.
    peak: usize,
    /// Seconds since `peak` last grew.
    quiet_secs: f32,
}

/// Whether an actor of `kind` belongs to the zone population that [`ActorStream`] counts.
/// Characters and their pets are left out. Another player already in the zone can arrive
/// alone seconds before the zone's actors. On the walked line into Southern San d'Oria one
/// character arrived about 2 s after the own one, and the NPCs about 14 s after the world
/// showed (`docs/trial-goldens/zone-arrival-faa5-retrial-implement-3b15-w21-20261212.json`).
/// Provisional: Kuluu cannot observe which actors the reference waits for.
fn joins_zone_population(kind: EntityKind) -> bool {
    !matches!(kind, EntityKind::Pc | EntityKind::Pet)
}

impl ActorStream {
    /// Records `population`, the current count of zone population actors.
    fn observe(&mut self, population: usize, dt: f32) {
        if population > self.peak {
            self.peak = population;
            self.quiet_secs = 0.0;
        } else {
            self.quiet_secs += dt;
        }
    }

    /// At least one population actor arrived and none followed within
    /// [`ENTITY_SETTLE_SECS`].
    fn settled(&self) -> bool {
        self.peak > 0 && self.quiet_secs >= ENTITY_SETTLE_SECS
    }
}

/// Whether Streaming ends after `streamed` seconds: past the minimum, the actor stream settled
/// and no actor model still loading, or past the backstop.
fn streaming_done(streamed: f32, stream: &ActorStream, loads_pending: bool) -> bool {
    streamed >= STREAMING_MAX_SECS
        || (streamed >= STREAMING_MIN_SECS && stream.settled() && !loads_pending)
}

/// Whether the black overlay draws under the HUD. The held cutscene arrival shows the chat log
/// and the streaming bar over black, as the reference does.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
struct OverlayBehindHud(bool);

/// Z of the overlay while it draws under the HUD: just above the scaled scene image.
const OVERLAY_BEHIND_HUD_Z: i32 = i32::MIN + 1;

/// One-shot guard so the position-wait timeout disconnects only once per zone
/// transition, not every frame while the overlay holds.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
struct PositionTimeoutFired(bool);

/// How long the overlay remembers a dark event screen. The cutscene clears its fade on the
/// zone change, which can come a few frames before the session reports the Zoning stage.
const DARK_CARRY_SECS: f32 = 0.25;

/// The darkest event screen fade of the last [`DARK_CARRY_SECS`]. A zone change that leaves an
/// event already black starts the loading overlay at that darkness. Otherwise the overlay fades
/// out from clear over an emptied scene, and one pale frame shows between the event black and
/// the loading black (the Survival Guide departure,
/// docs/survival-guide-departure-reference-timing-20261214.json).
#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct RecentScreenDark {
    opacity: f32,
    age: f32,
}

impl RecentScreenDark {
    fn observe(&mut self, opacity: f32, dt: f32) {
        self.age += dt;
        if opacity >= self.opacity || self.age > DARK_CARRY_SECS {
            self.opacity = opacity;
            self.age = 0.0;
        }
    }

    /// The overlay fade-out already covered by the screen's darkness.
    fn fade_out_start(&self) -> ZoneOverlayFade {
        ZoneOverlayFade::FadingOut {
            elapsed: self.opacity.clamp(0.0, 1.0) * FADE_OUT_SECS,
        }
    }
}

#[derive(Component)]
struct ZoneOverlayRoot;

type HudRootFilter = (
    With<Node>,
    Without<ChildOf>,
    Without<ZoneOverlayRoot>,
    Without<super::zone_streaming_bar::ZoneStreamingBarRoot>,
);

pub struct ZoneTransitionOverlayPlugin;

impl Plugin for ZoneTransitionOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneOverlayFade>()
            .init_resource::<HudVisibilityStash>()
            .init_resource::<HudHidden>()
            .init_resource::<PositionTimeoutFired>()
            .init_resource::<OverlayBehindHud>()
            .init_resource::<ZoneArrivalState>()
            .add_systems(OnEnter(AppPhase::InGame), spawn_zone_overlay)
            .add_systems(OnExit(AppPhase::InGame), clear_zone_arrival)
            .add_systems(
                Update,
                (
                    drive_zone_overlay_fade,
                    publish_zone_arrival,
                    hold_self_for_zone_in_event,
                    report_zone_arrival_ready,
                    apply_zone_overlay_alpha,
                )
                    .chain()
                    .before(kuluu_render::hud::downloading_indicator::DownloadingIndicatorSet)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

fn spawn_zone_overlay(
    mut commands: Commands,
    mut fade: ResMut<ZoneOverlayFade>,
    mut stash: ResMut<HudVisibilityStash>,
    mut fired: ResMut<PositionTimeoutFired>,
    mut behind_hud: ResMut<OverlayBehindHud>,
    mut hud_hidden: ResMut<HudHidden>,
) {
    hud_hidden.zone_load = false;
    *fade = ZoneOverlayFade::Holding { elapsed: 0.0 };
    *fired = PositionTimeoutFired(false);
    *behind_hud = OverlayBehindHud(false);
    stash.0.clear();

    commands
        .spawn((
            super::InGameEntity,
            ZoneOverlayRoot,
            kuluu_render::hud_hide::HudHideExempt,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),

                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::FlexEnd,
                padding: UiRect {
                    right: Val::Px(40.0),
                    bottom: Val::Px(28.0),
                    ..default()
                },
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(1.0)),
            GlobalZIndex(i32::MAX),
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            spawn_downloading_indicator(
                p,
                TextFont {
                    font_size: 20.0.into(),
                    ..default()
                },
                Color::WHITE,
            );
        });
}

fn clear_zone_arrival(mut arrival: ResMut<ZoneArrivalState>, mut hud_hidden: ResMut<HudHidden>) {
    hud_hidden.zone_load = false;
    arrival.publish(ZoneArrivalPhase::Ready);
}

/// Publishes the arrival phase from the overlay state this plugin owns. Loading covers the
/// black overlay. Streaming starts when the world shows and ends by [`streaming_done`]. A new
/// zone change replaces the arrival at once.
fn publish_zone_arrival(
    time: Res<Time>,
    fade: Res<ZoneOverlayFade>,
    actor_loads: Option<Res<kuluu_render::ffxi_actor_render::ActorLoadInFlight>>,
    entities: Option<Res<kuluu_render::entity_table::EntityTable>>,
    mut arrival: ResMut<ZoneArrivalState>,
    mut stream: Local<ActorStream>,
) {
    let loading = matches!(
        *fade,
        ZoneOverlayFade::FadingOut { .. } | ZoneOverlayFade::Holding { .. }
    );
    if loading {
        *stream = ActorStream::default();
        arrival.publish(ZoneArrivalPhase::Loading);
        return;
    }
    match arrival.phase {
        ZoneArrivalPhase::Loading => {
            *stream = ActorStream::default();
            arrival.publish(ZoneArrivalPhase::Streaming);
        }
        ZoneArrivalPhase::Streaming => {
            arrival.advance_streaming(time.delta());
            let population = entities.map_or(0, |table| {
                table
                    .iter()
                    .filter(|record| joins_zone_population(record.entity.kind))
                    .count()
            });
            stream.observe(population, time.delta_secs());
            let loads_pending =
                actor_loads.is_some_and(|loads| loads.diagnostic_counts() != Default::default());
            if streaming_done(arrival.streamed.as_secs_f32(), &stream, loads_pending) {
                arrival.publish(ZoneArrivalPhase::Ready);
            }
        }
        ZoneArrivalPhase::Ready => {}
    }
}

/// Keeps the own character undrawn while a zone-in event is queued or running. A session that
/// opens while the character is still withheld marks the event; its end releases the character,
/// which then fades in as an ordinary arrival. The own model reappears after the ferry arrival
/// cutscene that way, as the reference draws it. An event that shows the player by name ends the
/// hold at that cue instead. Only that cue does: the ferry script also runs on the player's own
/// block.
fn hold_self_for_zone_in_event(
    time: Res<Time>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    events: Res<kuluu_render::EventLog>,
    scene: Res<SceneState>,
    mut arrival: ResMut<ZoneArrivalState>,
    mut cursor: Local<u64>,
) {
    let self_id = scene.snapshot.self_char_id;
    for (index, event) in events.recent_with_index() {
        if index < *cursor {
            continue;
        }
        match event {
            ViewerEvent::CutsceneStarted { .. } => arrival.begin_event(),
            ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::ActorHide {
                        target,
                        hide: false,
                    },
            } if names_local_player(self_id, *target) => arrival.show_self_for_event(),
            _ => {}
        }
    }
    *cursor = events.pushed_total;
    if cutscene.active {
        arrival.hold_self_for_event();
    } else {
        arrival.release_self_event();
    }
    arrival.advance_event_release(time.delta());
}

fn names_local_player(self_id: Option<u32>, target: CutsceneActor) -> bool {
    match target {
        CutsceneActor::LocalPlayer => true,
        CutsceneActor::Entity { server_id } => self_id == Some(server_id),
    }
}

/// How long an arrival's own position may stay unplaced, with a cutscene running, before the
/// viewer releases the held cutscene. Right after a zone change the snapshot position is
/// unplaced for a moment before the LOGIN position lands.
const UNPLACED_RELEASE_SECS: f32 = 2.5;

/// Tells the session once per arrival that the zone finished streaming, which releases the held
/// zone-in events. A character that stays unplaced with a cutscene running has a zone-in event
/// that must run to place it (first login, the Manaclipper), and the overlay waits for that
/// placement. The session then gets [`AgentCommand::ZoneInPlacementRelease`], which runs that
/// event without ending the arrival.
///
/// [`AgentCommand::ZoneArrivalReady`]: kuluu_session::state::AgentCommand::ZoneArrivalReady
/// [`AgentCommand::ZoneInPlacementRelease`]: kuluu_session::state::AgentCommand::ZoneInPlacementRelease
fn report_zone_arrival_ready(
    time: Res<Time>,
    arrival: Res<ZoneArrivalState>,
    scene: Res<SceneState>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    cmd_tx: Option<Res<super::input::CommandTx>>,
    mut reports: Local<ArrivalReports>,
    mut unplaced_secs: Local<f32>,
) {
    let unplaced = !own_position_is_placed(&scene.snapshot);
    if arrival.is_loading() && unplaced && cutscene.active {
        *unplaced_secs += time.delta_secs();
    } else {
        *unplaced_secs = 0.0;
    }
    let generation = arrival.generation;
    if generation == 0 {
        return;
    }
    let Some(cmd_tx) = cmd_tx else {
        return;
    };
    if *unplaced_secs >= UNPLACED_RELEASE_SECS
        && reports.placement != generation
        && cmd_tx
            .0
            .try_send(kuluu_session::state::AgentCommand::ZoneInPlacementRelease)
            .is_ok()
    {
        tracing::info!(
            generation,
            "zone-in: released the zone-in event to place the player"
        );
        reports.placement = generation;
    }
    if arrival.phase == ZoneArrivalPhase::Ready
        && reports.ready != generation
        && cmd_tx
            .0
            .try_send(kuluu_session::state::AgentCommand::ZoneArrivalReady)
            .is_ok()
    {
        tracing::info!(
            generation,
            "zone-in: reported the arrival ready to the session"
        );
        reports.ready = generation;
    }
}

/// The arrival generation each report was last sent for.
#[derive(Default)]
struct ArrivalReports {
    placement: u32,
    ready: u32,
}

fn drive_zone_overlay_fade(
    time: Res<Time>,
    scene: Res<SceneState>,
    mzb_in_flight: Res<LoadMzbInFlight>,
    last_auto: Res<LastAutoLoadedZone>,
    collision: Res<MzbCollisionGeometry>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    arrival: Res<ZoneArrivalState>,
    mut fade: ResMut<ZoneOverlayFade>,
    mut behind_hud: ResMut<OverlayBehindHud>,
    mut stash: ResMut<HudVisibilityStash>,
    mut fired: ResMut<PositionTimeoutFired>,
    mut hud_roots: Query<(Entity, &mut Visibility), HudRootFilter>,
    (screen_fade, mut recent_dark, mut follow_on, mut hud_hidden, hud_hide_stash): (
        Option<Res<kuluu_render::cutscene::ScreenFade>>,
        Local<RecentScreenDark>,
        Local<FollowOnGrace>,
        ResMut<HudHidden>,
        Option<Res<HudHideStash>>,
    ),
) {
    let stage = scene.snapshot.stage;
    recent_dark.observe(
        screen_fade.as_ref().map_or(0.0, |f| f.opacity()),
        time.delta_secs(),
    );

    if stage == Stage::Zoning
        && matches!(
            *fade,
            ZoneOverlayFade::Idle
                | ZoneOverlayFade::FadingIn { .. }
                | ZoneOverlayFade::StreamHold { .. }
        )
    {
        *fade = recent_dark.fade_out_start();
        *fired = PositionTimeoutFired(false);
        behind_hud.0 = false;
        hud_hidden.zone_load = true;

        if stash.0.is_empty() {
            for (e, mut vis) in hud_roots.iter_mut() {
                let original = hud_hide_stash.as_ref().and_then(|hide| hide.original(e));
                stash.0.insert(e, original.unwrap_or(*vis));
                *vis = Visibility::Hidden;
            }
        }
    }

    let want_file_id = kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot);
    let pos_real = own_position_is_placed(&scene.snapshot);

    let correctable = cutscene.active || scene.snapshot.dialog.is_some();
    let hold = hold_for_spawn(pos_real, correctable, fired.0);

    let dt = time.delta_secs();
    let event_holds = follow_on.observe(cutscene.active, *fade, dt);
    if let ZoneOverlayFade::Holding { elapsed } = *fade {
        if hold {
            let next = elapsed + dt;
            if next < POSITION_WAIT_TIMEOUT_SECS {
                *fade = ZoneOverlayFade::Holding { elapsed: next };
                return;
            }
            fired.0 = true;
            tracing::warn!(
                "zone-in: the running event did not set a spawn position within \
                 {POSITION_WAIT_TIMEOUT_SECS:.0}s — lifting the overlay where the server placed us"
            );
        }
    }

    let ready = stage == Stage::InZone
        && last_auto.file_id.is_some()
        && last_auto.file_id == want_file_id
        // Slot 0 only: a sub-area interior streaming in behind a doorway is not
        // a zone transition, and gating on it re-raises the loading overlay
        // every time the player walks into a shop.
        && !mzb_in_flight.pending_in_slot(ZONE_SLOT_MAIN)
        // The walker grounds the spawn and seats the camera on the first tick with this zone's
        // collision, which lands a frame or two after the mesh. The reference shows no world
        // frame before that pose.
        && collision.source_file_id() == want_file_id
        && !hold_for_spawn(pos_real, correctable, fired.0);

    let prev = *fade;
    let event = EventArrival {
        holds: event_holds && pos_real && arrival.event_keeps_black(),
        stream_done: arrival.phase == ZoneArrivalPhase::Ready,
    };
    *fade = step(*fade, dt, ready, event);
    if std::mem::discriminant(&prev) != std::mem::discriminant(&*fade) {
        tracing::debug!(
            fade = ?*fade,
            ?event,
            ready,
            cutscene = cutscene.active,
            pos_real,
            "zone-in: overlay state"
        );
    }
    let entered_hold = !matches!(prev, ZoneOverlayFade::StreamHold { .. })
        && matches!(*fade, ZoneOverlayFade::StreamHold { .. });
    if entered_hold {
        behind_hud.0 = true;
    }

    if (!matches!(prev, ZoneOverlayFade::Idle) && *fade == ZoneOverlayFade::Idle) || entered_hold {
        hud_hidden.zone_load = false;
        for (e, mut vis) in hud_roots.iter_mut() {
            if let Some(prev_vis) = stash.0.get(&e) {
                *vis = *prev_vis;
            }
        }
        stash.0.clear();
    }
}

fn apply_zone_overlay_alpha(
    fade: Res<ZoneOverlayFade>,
    behind_hud: Res<OverlayBehindHud>,
    mut root_q: Query<
        (Entity, &mut BackgroundColor, &mut Node, &mut GlobalZIndex),
        With<ZoneOverlayRoot>,
    >,
    mut indicator_q: Query<(&ChildOf, &mut DownloadingIndicator)>,
) {
    let alpha = fade.alpha();
    let idle = matches!(*fade, ZoneOverlayFade::Idle);
    let want_display = if idle { Display::None } else { Display::Flex };
    let Ok((root, mut bg, mut node, mut z)) = root_q.single_mut() else {
        return;
    };
    let want_z = if behind_hud.0 {
        OVERLAY_BEHIND_HUD_Z
    } else {
        i32::MAX
    };
    if z.0 != want_z {
        z.0 = want_z;
    }
    if node.display != want_display {
        node.display = want_display;
    }
    if (bg.0.alpha() - alpha).abs() > 0.001 {
        bg.0 = Color::BLACK.with_alpha(alpha);
    }

    // Only the overlay's own indicator fades. The streaming bar's indicator is shown after the
    // overlay goes idle at alpha 0.
    // The streaming bar carries the indicator while the held arrival waits.
    let indicator_alpha = if behind_hud.0 { 0.0 } else { alpha };
    for (parent, mut indicator) in &mut indicator_q {
        if parent.parent() == root && (indicator.opacity - indicator_alpha).abs() > 0.001 {
            indicator.opacity = indicator_alpha;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A first-login character at the origin with the quest cutscene running:
    /// wait, or the player lands under the world before it places them. The
    /// same origin with no event running: nothing is going to move us, so the
    /// world comes up where the server put us instead of on a timer. An event
    /// that ran but did not place us stops holding at the backstop. A real
    /// position does not wait, event or not.
    #[test]
    fn an_origin_position_only_holds_the_overlay_while_an_event_can_place_us() {
        assert!(hold_for_spawn(false, true, false));
        assert!(!hold_for_spawn(false, false, false));
        assert!(!hold_for_spawn(false, true, true));
        assert!(!hold_for_spawn(true, true, false));
        assert!(!hold_for_spawn(true, false, false));
    }

    /// The pre-cutscene "unplaced" sentinel is the origin; a real spawn
    /// (Bastok's first-login correction) is far from it. A single non-zero
    /// axis counts as real (a ground-plane spawn), and sub-centimeter jitter
    /// at the origin stays "unplaced".
    #[test]
    fn position_is_real_separates_origin_from_spawn() {
        assert!(!position_is_real(&WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0
        }));
        assert!(position_is_real(&WireVec3 {
            x: -280.0,
            y: -12.0,
            z: -90.0
        }));
        assert!(position_is_real(&WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 5.0
        }));
        assert!(!position_is_real(&WireVec3 {
            x: 0.001,
            y: 0.0,
            z: -0.001
        }));
    }

    /// Runs `frames` of 0.1 s from the black stream hold, as `drive_zone_overlay_fade` does, with
    /// the event running where `running` says so. Returns the alpha after each frame.
    fn alphas_over(frames: usize, running: impl Fn(usize) -> bool) -> Vec<f32> {
        let mut fade = ZoneOverlayFade::StreamHold {
            released_secs: None,
        };
        let mut grace = FollowOnGrace::default();
        (0..frames)
            .map(|frame| {
                let event = EventArrival {
                    holds: grace.observe(running(frame), fade, 0.1),
                    stream_done: false,
                };
                fade = step(fade, 0.1, true, event);
                fade.alpha()
            })
            .collect()
    }

    #[test]
    fn a_follow_on_event_keeps_the_black_across_the_gap() {
        let alphas = alphas_over(60, |frame| !(5..9).contains(&frame));
        assert!(alphas.iter().all(|alpha| *alpha == 1.0), "{alphas:?}");
    }

    #[test]
    fn an_event_that_nothing_follows_reveals_after_the_grace() {
        let alphas = alphas_over(60, |frame| frame < 5);
        let first_clear = alphas.iter().position(|alpha| *alpha < 1.0).unwrap();
        let soonest = 5 + ((FOLLOW_ON_GRACE_SECS + EVENT_REVEAL_SECS) / 0.1) as usize - 1;
        assert!(
            (soonest..soonest + 4).contains(&first_clear),
            "first clear frame {first_clear}"
        );
    }

    #[test]
    fn an_event_outside_the_black_or_before_a_new_load_leaves_no_grace() {
        let mut grace = FollowOnGrace::default();
        assert!(grace.observe(true, ZoneOverlayFade::Idle, 0.1));
        assert!(!grace.observe(false, ZoneOverlayFade::Idle, 0.1));
        let black = ZoneOverlayFade::Holding { elapsed: 0.0 };
        assert!(grace.observe(true, black, 0.1));
        assert!(grace.observe(false, black, 0.1));
        assert!(!grace.observe(false, ZoneOverlayFade::FadingOut { elapsed: 0.0 }, 0.1));
    }

    const CUTSCENE_WAITING: EventArrival = EventArrival {
        holds: true,
        stream_done: false,
    };

    /// The ferry arrival: the world is loaded and the docking cutscene waits. The screen stays
    /// black while the stream runs, and reveals only after it ends and the cutscene took over.
    #[test]
    fn a_loaded_world_with_a_waiting_cutscene_stays_black_until_the_stream_ends() {
        let loaded = ZoneOverlayFade::Holding { elapsed: 1.0 };
        let mut state = step(loaded, 0.016, true, CUTSCENE_WAITING);
        assert_eq!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: None
            }
        );
        assert_eq!(state.alpha(), 1.0);
        for _ in 0..1000 {
            state = step(state, 0.1, true, CUTSCENE_WAITING);
        }
        assert!(matches!(state, ZoneOverlayFade::StreamHold { .. }));
        let done = EventArrival {
            stream_done: true,
            ..CUTSCENE_WAITING
        };
        state = step(state, 0.1, true, done);
        assert!(matches!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: Some(_)
            }
        ));
        assert_eq!(state.alpha(), 1.0, "the cutscene takes the camera first");
        let mut frames = 0;
        while matches!(state, ZoneOverlayFade::StreamHold { .. }) {
            state = step(state, 0.1, true, done);
            frames += 1;
            assert!(frames < 20, "the hold must end");
        }
        assert_eq!(state, ZoneOverlayFade::FadingIn { elapsed: 0.0 });
    }

    #[test]
    fn a_plain_zone_in_or_an_unplaced_spawn_reveals_the_world_at_once() {
        let loaded = ZoneOverlayFade::Holding { elapsed: 1.0 };
        let plain = EventArrival::default();
        assert_eq!(
            step(loaded, 0.016, true, plain),
            ZoneOverlayFade::FadingIn { elapsed: 0.0 }
        );
        // A cutscene with the own position at the origin is the first-login placement: its
        // `holds` is false, so the overlay does not wait on a stream the cutscene gates.
        assert!(matches!(
            step(loaded, 0.016, true, plain),
            ZoneOverlayFade::FadingIn { .. }
        ));
        // A world not yet loaded keeps the overlay either way.
        assert!(matches!(
            step(loaded, 0.016, false, CUTSCENE_WAITING),
            ZoneOverlayFade::Holding { .. }
        ));
    }

    #[test]
    fn a_cutscene_that_starts_during_the_reveal_returns_to_black() {
        let revealing = ZoneOverlayFade::FadingIn { elapsed: 0.1 };
        assert!(matches!(
            step(revealing, 0.016, true, CUTSCENE_WAITING),
            ZoneOverlayFade::StreamHold { .. }
        ));
        let done = EventArrival {
            stream_done: true,
            ..CUTSCENE_WAITING
        };
        assert!(matches!(
            step(revealing, 0.016, true, done),
            ZoneOverlayFade::FadingIn { .. }
        ));
    }

    #[test]
    fn a_held_arrival_whose_cutscene_ended_reveals_the_world() {
        let held = ZoneOverlayFade::StreamHold {
            released_secs: None,
        };
        let state = step(held, 0.1, true, EventArrival::default());
        assert!(matches!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: Some(_)
            }
        ));
    }

    #[test]
    fn streaming_waits_for_the_actor_stream_to_settle() {
        let mut stream = ActorStream::default();
        // Only the own character so far: the minimum alone does not end Streaming.
        for _ in 0..100 {
            stream.observe(0, 0.1);
        }
        assert!(!streaming_done(10.0, &stream, false));
        // The zone's actors arrive in two bursts.
        stream.observe(9, 0.1);
        assert!(!stream.settled());
        stream.observe(9, ENTITY_SETTLE_SECS - 0.2);
        stream.observe(22, 0.1);
        assert!(!streaming_done(30.0, &stream, false));
        // Departures do not restart the quiet time.
        stream.observe(18, ENTITY_SETTLE_SECS);
        assert!(stream.settled());
        assert!(streaming_done(30.0, &stream, false));
        assert!(!streaming_done(30.0, &stream, true), "models still loading");
    }

    #[test]
    fn streaming_keeps_the_minimum_when_actors_arrive_early() {
        let mut stream = ActorStream::default();
        stream.observe(4, 0.0);
        stream.observe(4, ENTITY_SETTLE_SECS);
        assert!(stream.settled());
        assert!(!streaming_done(STREAMING_MIN_SECS - 0.1, &stream, false));
        assert!(streaming_done(STREAMING_MIN_SECS, &stream, false));
    }

    /// Population counts of an arrival, sampled every 0.1 s from the first world frame.
    fn stream_until(stream: &mut ActorStream, from: f32, to: f32, kinds: &[EntityKind]) {
        let population = kinds.iter().filter(|&&k| joins_zone_population(k)).count();
        let mut t = from;
        while t < to {
            stream.observe(population, 0.1);
            t += 0.1;
        }
    }

    /// The walked line: another character arrives about 2 s after the world shows and the
    /// NPCs about 14 s after it. The lone character does not end Streaming at the minimum.
    #[test]
    fn a_character_arriving_alone_does_not_settle_the_stream() {
        use EntityKind::{Mob, Npc, Pc, Pet};
        let mut stream = ActorStream::default();
        stream_until(&mut stream, 0.0, 2.0, &[Pc]);
        stream_until(&mut stream, 2.0, 14.0, &[Pc, Pc, Pet]);
        assert!(!streaming_done(13.9, &stream, false));
        let zone = [Pc, Pc, Pet, Npc, Npc, Npc, Mob];
        stream_until(&mut stream, 14.0, 14.0 + ENTITY_SETTLE_SECS - 0.2, &zone);
        assert!(!streaming_done(15.8, &stream, false));
        stream_until(&mut stream, 15.8, 16.3, &zone);
        assert!(streaming_done(16.3, &stream, false));
    }

    /// The GM route: the NPCs arrive about 1 s after the world shows, so Streaming ends at
    /// the minimum.
    #[test]
    fn early_npcs_end_the_stream_at_the_minimum() {
        use EntityKind::{Npc, Other, Pc};
        let mut stream = ActorStream::default();
        stream_until(&mut stream, 0.0, 1.0, &[Pc]);
        stream_until(
            &mut stream,
            1.0,
            STREAMING_MIN_SECS - 0.1,
            &[Pc, Npc, Npc, Other],
        );
        assert!(!streaming_done(STREAMING_MIN_SECS - 0.1, &stream, false));
        assert!(stream.settled());
        assert!(streaming_done(STREAMING_MIN_SECS, &stream, false));
    }

    #[test]
    fn streaming_ends_at_the_backstop_without_actors() {
        let stream = ActorStream::default();
        assert!(!streaming_done(STREAMING_MAX_SECS - 0.1, &stream, false));
        assert!(streaming_done(STREAMING_MAX_SECS, &stream, true));
    }

    #[test]
    fn alpha_edges() {
        assert_eq!(ZoneOverlayFade::Idle.alpha(), 0.0);
        assert_eq!((ZoneOverlayFade::Holding { elapsed: 0.0 }).alpha(), 1.0);

        let half_out = ZoneOverlayFade::FadingOut {
            elapsed: FADE_OUT_SECS / 2.0,
        }
        .alpha();
        assert!((half_out - 0.5).abs() < 0.01, "fade-out mid: {half_out}");
        let half_in = ZoneOverlayFade::FadingIn {
            elapsed: FADE_IN_SECS / 2.0,
        }
        .alpha();
        assert!((half_in - 0.5).abs() < 0.01, "fade-in mid: {half_in}");
    }

    #[test]
    fn a_zone_change_from_an_event_black_starts_the_overlay_black() {
        let mut dark = RecentScreenDark::default();
        dark.observe(1.0, 1.0 / 30.0);
        // The cutscene clears its fade on the zone change, before the Zoning stage arrives.
        for _ in 0..3 {
            dark.observe(0.0, 1.0 / 30.0);
        }
        assert_eq!(dark.fade_out_start().alpha(), 1.0);
        for _ in 0..10 {
            dark.observe(0.0, 1.0 / 30.0);
        }
        assert_eq!(
            dark.fade_out_start(),
            ZoneOverlayFade::FadingOut { elapsed: 0.0 },
            "a plain zone change fades out from clear"
        );
    }

    #[test]
    fn fade_out_advances_to_hold() {
        let s = tick(
            ZoneOverlayFade::FadingOut { elapsed: 0.0 },
            FADE_OUT_SECS,
            false,
        );
        assert_eq!(s, ZoneOverlayFade::Holding { elapsed: 0.0 });
    }

    #[test]
    fn hold_waits_for_ready() {
        let s = tick(
            ZoneOverlayFade::Holding {
                elapsed: FADE_HOLD_MIN_SECS,
            },
            0.016,
            false,
        );
        assert!(matches!(s, ZoneOverlayFade::Holding { .. }));

        let s = tick(
            ZoneOverlayFade::Holding {
                elapsed: FADE_HOLD_MIN_SECS,
            },
            0.016,
            true,
        );
        assert_eq!(s, ZoneOverlayFade::FadingIn { elapsed: 0.0 });
    }

    #[test]
    fn hold_does_not_fade_in_before_minimum_even_if_ready() {
        let s = tick(ZoneOverlayFade::Holding { elapsed: 0.0 }, 0.016, true);
        assert!(matches!(s, ZoneOverlayFade::Holding { .. }));
    }

    #[test]
    fn hold_times_out_without_ready() {
        let s = tick(
            ZoneOverlayFade::Holding {
                elapsed: MAX_HOLD_SECS,
            },
            0.016,
            false,
        );
        assert_eq!(s, ZoneOverlayFade::FadingIn { elapsed: 0.0 });
    }

    #[test]
    fn fade_in_completes_to_idle() {
        let s = tick(
            ZoneOverlayFade::FadingIn { elapsed: 0.0 },
            FADE_IN_SECS,
            false,
        );
        assert_eq!(s, ZoneOverlayFade::Idle);
    }

    /// The streaming bar shows after the overlay has gone idle at alpha 0, so the overlay's fade
    /// must leave the bar's indicator opaque.
    #[test]
    fn the_overlay_fade_leaves_the_streaming_bar_indicator_opaque() {
        use super::super::zone_streaming_bar::{spawn_streaming_bar, ZoneStreamingBarRoot};
        use kuluu_render::hud::downloading_indicator::DownloadingIndicatorPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, DownloadingIndicatorPlugin))
            .init_resource::<ZoneOverlayFade>()
            .init_resource::<HudVisibilityStash>()
            .init_resource::<HudHidden>()
            .init_resource::<PositionTimeoutFired>()
            .init_resource::<OverlayBehindHud>()
            .add_systems(Startup, (spawn_zone_overlay, spawn_streaming_bar))
            .add_systems(Update, apply_zone_overlay_alpha);
        app.update();
        *app.world_mut().resource_mut::<ZoneOverlayFade>() = ZoneOverlayFade::Idle;
        app.update();
        app.update();

        let world = app.world_mut();
        let bar = world
            .query_filtered::<Entity, With<ZoneStreamingBarRoot>>()
            .single(world)
            .unwrap();
        let mut rows = world.query_filtered::<(&ChildOf, &Children), With<DownloadingIndicator>>();
        let rows: Vec<(bool, Vec<Entity>)> = rows
            .iter(world)
            .map(|(parent, children)| (parent.parent() == bar, children.to_vec()))
            .collect();
        assert_eq!(rows.len(), 2, "one indicator on each surface");
        for (on_bar, parts) in rows {
            let mut label = None;
            let mut dots = Vec::new();
            for part in parts {
                if let Some(color) = world.get::<TextColor>(part) {
                    label = Some(color.0.alpha());
                } else if let Some(bg) = world.get::<BackgroundColor>(part) {
                    dots.push(bg.0.alpha());
                }
            }
            assert_eq!(dots.len(), 8, "four circles on each side");
            if on_bar {
                assert_eq!(label, Some(1.0), "bar label stays opaque");
                assert!(dots.iter().all(|alpha| *alpha > 0.0), "{dots:?}");
            } else {
                assert_eq!(label, Some(0.0), "idle overlay label is transparent");
                assert!(dots.iter().all(|alpha| *alpha == 0.0), "{dots:?}");
            }
        }
    }

    fn zone_in_app() -> App {
        let mut app = App::new();
        let mut arrival = ZoneArrivalState::default();
        arrival.publish(ZoneArrivalPhase::Loading);
        arrival.publish(ZoneArrivalPhase::Streaming);
        app.init_resource::<Time>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .insert_resource(arrival)
            .add_systems(Update, hold_self_for_zone_in_event);
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        app
    }

    fn frame_with(app: &mut App, event: ViewerEvent) -> bool {
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(event);
        app.update();
        app.world().resource::<ZoneArrivalState>().withholds_self()
    }

    fn show(target: CutsceneActor) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorHide {
                target,
                hide: false,
            },
        }
    }

    #[test]
    fn a_zone_in_event_that_shows_the_player_ends_the_hold() {
        let mut app = zone_in_app();
        assert!(frame_with(
            &mut app,
            ViewerEvent::CutsceneStarted { event_id: 3535 }
        ));
        assert!(!frame_with(&mut app, show(CutsceneActor::LocalPlayer)));
        app.update();
        assert!(!app.world().resource::<ZoneArrivalState>().withholds_self());
    }

    /// The ferry arrival (zone 248 event 202) shows no actor, and another actor's show does not
    /// release the player.
    #[test]
    fn a_zone_in_event_without_a_player_show_keeps_the_hold() {
        let mut app = zone_in_app();
        assert!(frame_with(
            &mut app,
            ViewerEvent::CutsceneStarted { event_id: 202 }
        ));
        assert!(frame_with(
            &mut app,
            show(CutsceneActor::Entity { server_id: 8 })
        ));
    }

    /// The session reports the new zone generation before the Zoning stage. The HUD must not
    /// draw in between, and must come back after the load.
    #[test]
    fn a_mog_house_exit_keeps_the_hud_hidden_into_the_loading_overlay() {
        use kuluu_render::hud_hide::apply_hud_hidden;
        use kuluu_render::mog_house_exit_hold::{MogHouseExitHold, MogHouseExitHoldPlugin};
        use std::time::Duration;

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<LoadMzbInFlight>()
            .init_resource::<LastAutoLoadedZone>()
            .init_resource::<MzbCollisionGeometry>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<ZoneArrivalState>()
            .init_resource::<ZoneOverlayFade>()
            .init_resource::<OverlayBehindHud>()
            .init_resource::<HudVisibilityStash>()
            .init_resource::<PositionTimeoutFired>()
            .init_resource::<HudHideStash>()
            .add_plugins(MogHouseExitHoldPlugin)
            .add_systems(Update, drive_zone_overlay_fade)
            .add_systems(PostUpdate, apply_hud_hidden);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        let hud = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();
        let frame = |app: &mut App, secs: f32| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(secs));
            app.update();
            *app.world().get::<Visibility>(hud).unwrap()
        };

        app.world_mut()
            .write_message(kuluu_render::zone_doors::MogHouseExitChosen);
        frame(&mut app, 0.0);
        assert_eq!(frame(&mut app, 2.3), Visibility::Hidden);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        for _ in 0..3 {
            assert_eq!(frame(&mut app, 0.03), Visibility::Hidden);
        }
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
        for _ in 0..3 {
            assert_eq!(frame(&mut app, 0.03), Visibility::Hidden);
        }
        assert!(!app.world().resource::<MogHouseExitHold>().holds_player());

        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        frame(&mut app, FADE_OUT_SECS);
        frame(&mut app, MAX_HOLD_SECS);
        assert_eq!(frame(&mut app, FADE_IN_SECS), Visibility::Inherited);
    }

    const MOG_HOUSE: kuluu_snapshot::MyRoom = kuluu_snapshot::MyRoom {
        model: 257,
        sub_map: 2,
    };

    /// A LOGIN that leaves the player at the origin of zone 230, with the zone's geometry
    /// already loaded, driven by the arrival systems in their plugin order.
    fn origin_arrival_app(
        myroom: Option<kuluu_snapshot::MyRoom>,
        event_running: bool,
    ) -> (
        App,
        tokio::sync::mpsc::Receiver<kuluu_session::state::AgentCommand>,
    ) {
        let mut arrival = ZoneArrivalState::default();
        arrival.publish(ZoneArrivalPhase::Loading);
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.zone_id = Some(230);
        scene.snapshot.myroom = myroom;
        let file_id = kuluu_render::snapshot::effective_zone_file_id(&scene.snapshot);
        assert!(file_id.is_some());
        let mut block = kuluu_render::dat_mzb::MzbCollisionBlock::default();
        block.source_file_id = file_id;
        let (tx, rx) = tokio::sync::mpsc::channel(8);

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render::EventLog>()
            .init_resource::<LoadMzbInFlight>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<OverlayBehindHud>()
            .init_resource::<HudVisibilityStash>()
            .init_resource::<HudHidden>()
            .init_resource::<PositionTimeoutFired>()
            .insert_resource(arrival)
            .insert_resource(scene)
            .insert_resource(LastAutoLoadedZone { file_id })
            .insert_resource(MzbCollisionGeometry::from_block(block))
            .insert_resource(ZoneOverlayFade::Holding { elapsed: 0.0 })
            .insert_resource(super::super::input::CommandTx(tx))
            .add_systems(
                Update,
                (
                    drive_zone_overlay_fade,
                    publish_zone_arrival,
                    hold_self_for_zone_in_event,
                    report_zone_arrival_ready,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = event_running;
        (app, rx)
    }

    fn run_secs(app: &mut App, secs: f32) {
        for _ in 0..(secs * 10.0) as usize {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(100));
            app.update();
        }
    }

    fn overlay(app: &App) -> ZoneOverlayFade {
        *app.world().resource::<ZoneOverlayFade>()
    }

    fn placement_released(
        rx: &mut tokio::sync::mpsc::Receiver<kuluu_session::state::AgentCommand>,
    ) -> bool {
        std::iter::from_fn(|| rx.try_recv().ok()).any(|command| {
            matches!(
                command,
                kuluu_session::state::AgentCommand::ZoneInPlacementRelease
            )
        })
    }

    /// The Mog House 2F unlock: no spawn wait and no early release of the event, and the screen
    /// stays black until the stream has ended and the event has had time to take the camera.
    #[test]
    fn a_mog_house_origin_with_an_event_stays_black_until_the_arrival_ends() {
        let (mut app, mut rx) = origin_arrival_app(Some(MOG_HOUSE), true);
        run_secs(&mut app, 10.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::StreamHold { .. }));
        run_secs(&mut app, STREAMING_MAX_SECS - 11.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::StreamHold { .. }));
        assert!(!placement_released(&mut rx));
        run_secs(&mut app, 1.0 + 1.0 + EVENT_REVEAL_SECS + FADE_IN_SECS);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(!app.world().resource::<PositionTimeoutFired>().0);
    }

    #[test]
    fn a_mog_house_origin_without_an_event_reveals_the_world_at_once() {
        let (mut app, mut rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        run_secs(&mut app, 1.0 + FADE_IN_SECS);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(!placement_released(&mut rx));
    }

    /// The first login and the Manaclipper arrival: outside a Mog House the origin is unplaced,
    /// so the event is released to place the player and the overlay waits for it.
    #[test]
    fn an_unplaced_origin_outside_a_mog_house_still_waits_for_the_event() {
        let (mut app, mut rx) = origin_arrival_app(None, true);
        run_secs(&mut app, POSITION_WAIT_TIMEOUT_SECS - 1.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::Holding { .. }));
        assert!(placement_released(&mut rx));
    }
}

use bevy::picking::Pickable;
use bevy::prelude::*;

use kuluu_render::event_other_pcs::EventOtherPcHide;
use kuluu_render::hud_hide::{HudHidden, HudHideStash};

use kuluu_render::dat_mzb::{
    LastAutoLoadedZone, LoadMzbInFlight, MzbCollisionGeometry, ZONE_SLOT_MAIN,
};
use kuluu_render::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState, SELF_ARRIVAL_DELAY};
use kuluu_render::SceneState;
use kuluu_snapshot::{
    CutsceneActor, CutsceneCue, SceneSnapshot, Stage, Vec3 as WireVec3, ViewerEvent,
};

use kuluu_render::hud::downloading_indicator::{spawn_downloading_indicator, DownloadingIndicator};

use super::AppPhase;

const FADE_OUT_SECS: f32 = 0.2;

/// The fade-in of an arrival without a zone-in event: 60 units of 1/60 s by the
/// reference's code (docs/charts/zone-change-timing.md). The Mog House arrival
/// measured 0.86 to 0.95 s from first light to 97 percent brightness
/// (docs/mog-house-transition-stage-times-paired-implement-d433-w62-20261225.json).
const ARRIVAL_FADE_IN_SECS: f32 = 1.0;

/// The reveal of an arrival that opened in an event. The reference arms no
/// fade-in there, and the event script owns the fade.
const EVENT_FADE_IN_SECS: f32 = 0.4;

/// The longest the fade-in waits for the entity updates that the 0x00A
/// `SendCount` names: 600 units of 1/60 s after the load
/// (docs/charts/zone-change-timing.md).
const ENTITY_GATE_MAX_SECS: f32 = 10.0;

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

/// Backstop for an arrival whose conquest reply never comes. No server that leaves the request
/// unanswered has been observed.
const STREAMING_MAX_SECS: f32 = 45.0;

/// A new character's first CHAR_PC lands at the origin (the pre-cutscene
/// "unplaced" position) and the cutscene quest corrects it a few seconds in.
/// Hold the loading overlay until a real position arrives; if none does within
/// this window, disconnect and return to the login screen (retail behavior, unverified).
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
    /// followed, the own position is placed, and the arrival opened in the event. An event that
    /// starts after the character is drawn keeps the world on screen.
    holds: bool,
    /// The arrival's Streaming phase has ended, and [`LeftBlack`] waits for no script.
    stream_done: bool,
}

/// Whether the last zone was left with its screen colour black: by a fade of a departure event,
/// or by the fade of a walked zone line or a Mog House door. The reference keeps that colour
/// across the zone change and runs no fade-in of its own when a zone-in event waits, so the
/// screen stays black until the script starts. A server move with no fade leaves the screen
/// clear, and the world shows through the wait
/// (docs/windurst-opening-367-own-hide-rule-implement-084c-w731-20261226.json).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct LeftBlack {
    black: bool,
    /// How long the loaded world has waited behind the black for the script.
    waited_secs: f32,
}

impl LeftBlack {
    fn on_departure(recent: &RecentScreenDark) -> Self {
        Self {
            black: recent.opacity >= LEFT_BLACK_OPACITY,
            waited_secs: 0.0,
        }
    }

    /// Whether the overlay may lift for an event whose script has or has not started.
    fn lets_reveal(self, script_started: bool) -> bool {
        !self.black || script_started || self.waited_secs >= LEFT_BLACK_MAX_SECS
    }
}

/// The darkness that counts as black when the zone is left. A departure fade can lack its last
/// frames there, while a light tint must not hold the screen.
const LEFT_BLACK_OPACITY: f32 = 0.9;

/// The longest a loaded world stays behind the black. A script waits without a limit for a
/// participant that the server never sends, and the reference stays black there. Kuluu shows
/// the world instead. The King NPC wait and the participant requests fit in this time.
const LEFT_BLACK_MAX_SECS: f32 = 30.0;

impl ZoneOverlayFade {
    fn alpha(&self, fade_in_secs: f32) -> f32 {
        match *self {
            ZoneOverlayFade::Idle => 0.0,
            ZoneOverlayFade::FadingOut { elapsed } => (elapsed / FADE_OUT_SECS).clamp(0.0, 1.0),
            ZoneOverlayFade::Holding { .. } | ZoneOverlayFade::StreamHold { .. } => 1.0,
            ZoneOverlayFade::FadingIn { elapsed } => 1.0 - (elapsed / fade_in_secs).clamp(0.0, 1.0),
        }
    }
}

/// How long the current arrival's fade-in lasts.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
struct ArrivalFadeIn(f32);

impl Default for ArrivalFadeIn {
    fn default() -> Self {
        Self(ARRIVAL_FADE_IN_SECS)
    }
}

/// How long a loaded arrival has waited for its entity updates.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct EntityGate {
    waited_secs: f32,
}

impl EntityGate {
    /// Records this frame and returns whether the fade-in still waits. The wait
    /// counts only under the black of a loaded zone.
    fn holds(&mut self, fade: ZoneOverlayFade, loaded: bool, awaited: u16, dt: f32) -> bool {
        if !matches!(fade, ZoneOverlayFade::Holding { .. }) {
            self.waited_secs = 0.0;
            return false;
        }
        if !loaded || awaited == 0 || self.waited_secs >= ENTITY_GATE_MAX_SECS {
            return false;
        }
        self.waited_secs += dt;
        true
    }
}

/// How long the black screen of a zone change stays without its loading text. The reference
/// draws 12 frames at 30 FPS between the emptied scene and the text
/// (docs/event-walk-load-wait-menu-answer-zone-out-paired-implement-d433-w219-20261227.json).
const LOADING_TEXT_WAIT_SECS: f32 = 0.4;

/// The black time left before the overlay shows its loading text. Zero at login, which leaves
/// no scene behind.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
struct LoadingTextWait(f32);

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
fn step(
    state: ZoneOverlayFade,
    dt: f32,
    ready: bool,
    event: EventArrival,
    fade_in_secs: f32,
) -> ZoneOverlayFade {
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
        other => tick(other, dt, ready, fade_in_secs),
    }
}

fn tick(state: ZoneOverlayFade, dt: f32, ready: bool, fade_in_secs: f32) -> ZoneOverlayFade {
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
            if next >= fade_in_secs {
                ZoneOverlayFade::Idle
            } else {
                ZoneOverlayFade::FadingIn { elapsed: next }
            }
        }
    }
}

#[derive(Resource, Default)]
struct HudVisibilityStash(std::collections::HashMap<Entity, Visibility>);

/// The conquest reply (s2c 0x05E) that Streaming waits for. The reference asks for it on each
/// arrival and ends its banner text on the reply's frame; actors have no effect
/// (docs/zone-download-bar-end-condition-observations-20261224.md).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct ArrivalReply {
    /// The receipt already held when the arrival started. It answers an earlier request.
    stale: Option<u64>,
}

impl ArrivalReply {
    fn at_arrival(snapshot: &SceneSnapshot) -> Self {
        Self {
            stale: conquest_receipt(snapshot),
        }
    }

    fn received(&self, snapshot: &SceneSnapshot) -> bool {
        conquest_receipt(snapshot).is_some_and(|receipt| Some(receipt) != self.stale)
    }
}

fn conquest_receipt(snapshot: &SceneSnapshot) -> Option<u64> {
    snapshot.conquest_world.as_ref().map(|world| world.receipt)
}

/// Whether Streaming ends after `streamed` seconds: on this arrival's reply, or past the
/// backstop. A reply that came under the black overlay still leaves the world in Streaming for
/// [`SELF_ARRIVAL_DELAY`], which the own character's observed late draw depends on.
fn streaming_done(streamed: f32, replied: bool) -> bool {
    streamed >= STREAMING_MAX_SECS || (replied && streamed >= SELF_ARRIVAL_DELAY.as_secs_f32())
}

/// Whether the black overlay draws under the HUD. The held cutscene arrival shows the chat log
/// and the streaming bar over black, as the reference does.
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
struct OverlayBehindHud(bool);

/// Z of the overlay while it draws under the HUD: just above the scaled scene image.
const OVERLAY_BEHIND_HUD_Z: i32 = i32::MIN + 1;

/// An arrival whose first picture belongs to an event: the last zone was left on the black that
/// an event drew, and the arrival's event places the player (the Manaclipper). The screen colour
/// holds that black until the event's own fade, so the overlay adds no wait of its own
/// (docs/charts/transport-arrival-black-time.md).
#[derive(Resource, Default, Clone, Copy, PartialEq, Debug)]
struct BlackEventArrival {
    /// The new zone's geometry and DATs are in.
    world_loaded: bool,
    /// The placement release went out while the screen held the carried black.
    placing: bool,
    /// The overlay lifted and left the black to the screen colour.
    lifted: bool,
}

/// What releases a carried black that no fade takes over: no event for
/// [`FOLLOW_ON_GRACE_SECS`], or [`LEFT_BLACK_MAX_SECS`] in all. Both count only once the loading
/// overlay is gone.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct CarriedBlackLimit {
    quiet_secs: f32,
    waited_secs: f32,
}

impl CarriedBlackLimit {
    fn expired(&mut self, event_running: bool, dt: f32) -> bool {
        self.waited_secs += dt;
        self.quiet_secs = if event_running {
            0.0
        } else {
            self.quiet_secs + dt
        };
        self.quiet_secs >= FOLLOW_ON_GRACE_SECS || self.waited_secs >= LEFT_BLACK_MAX_SECS
    }
}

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
            .init_resource::<ArrivalFadeIn>()
            .init_resource::<LoadingTextWait>()
            .init_resource::<HudVisibilityStash>()
            .init_resource::<HudHidden>()
            .init_resource::<PositionTimeoutFired>()
            .init_resource::<OverlayBehindHud>()
            .init_resource::<ZoneArrivalState>()
            .init_resource::<BlackEventArrival>()
            .init_resource::<kuluu_render::cutscene::CarryBlackAcrossZone>()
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
    mut fade_in: ResMut<ArrivalFadeIn>,
    mut text_wait: ResMut<LoadingTextWait>,
) {
    hud_hidden.zone_load = false;
    *fade_in = ArrivalFadeIn::default();
    *text_wait = LoadingTextWait::default();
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

fn clear_zone_arrival(
    mut arrival: ResMut<ZoneArrivalState>,
    mut hud_hidden: ResMut<HudHidden>,
    mut from_black: ResMut<BlackEventArrival>,
) {
    *from_black = BlackEventArrival::default();
    hud_hidden.zone_load = false;
    arrival.publish(ZoneArrivalPhase::Ready);
}

/// Publishes the arrival phase from the overlay state this plugin owns. Loading covers the
/// black overlay. Streaming starts when the world shows and ends by [`streaming_done`]. A new
/// zone change replaces the arrival at once.
fn publish_zone_arrival(
    time: Res<Time>,
    fade: Res<ZoneOverlayFade>,
    scene: Res<SceneState>,
    mut arrival: ResMut<ZoneArrivalState>,
    mut reply: Local<ArrivalReply>,
) {
    let loading = matches!(
        *fade,
        ZoneOverlayFade::FadingOut { .. } | ZoneOverlayFade::Holding { .. }
    );
    if loading {
        // Sampled once: this arrival's own reply can land while the overlay is still black.
        if !arrival.is_loading() {
            *reply = ArrivalReply::at_arrival(&scene.snapshot);
        }
        arrival.publish(ZoneArrivalPhase::Loading);
        return;
    }
    match arrival.phase {
        ZoneArrivalPhase::Loading => arrival.publish(ZoneArrivalPhase::Streaming),
        ZoneArrivalPhase::Streaming => {
            arrival.advance_streaming(time.delta());
            let replied = reply.received(&scene.snapshot);
            if streaming_done(arrival.streamed.as_secs_f32(), replied) {
                tracing::info!(
                    streamed_secs = arrival.streamed.as_secs_f32(),
                    replied,
                    "zone-in: arrival streaming ended"
                );
                arrival.publish(ZoneArrivalPhase::Ready);
            }
        }
        ZoneArrivalPhase::Ready => {}
    }
}

/// Carries the zone-in event's hide of the own character past the event end. [`EventOtherPcHide`]
/// decides when the event hides the character; a waiting event does not. Once hidden, the
/// character stays undrawn to the event end and then fades in as an ordinary arrival. The own
/// model reappears after the ferry arrival cutscene that way, as the reference draws it. An event
/// that shows the player by name ends the hold at that cue instead. Only that cue does: the ferry
/// script also runs on the player's own block.
fn hold_self_for_zone_in_event(
    time: Res<Time>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    event_hide: Option<Res<EventOtherPcHide>>,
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
        arrival.note_running_event();
        if event_hide.is_some_and(|hide| hide.withholds_own()) {
            arrival.hold_self_for_event();
        }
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
/// unplaced for a moment before the LOGIN position lands. A [`BlackEventArrival`] does not wait
/// this long once its zone has loaded.
const UNPLACED_RELEASE_SECS: f32 = 2.5;

/// Tells the session once per arrival that the zone finished streaming, which releases the held
/// zone-in events. A character that stays unplaced with a cutscene running has a zone-in event
/// that must run to place it (first login, the Manaclipper), and the overlay waits for that
/// placement. The session then gets [`AgentCommand::ZoneInPlacementRelease`], which runs that
/// event without ending the arrival. A lifted [`BlackEventArrival`] is ready at once, so that the
/// event with its first picture does not wait for the stream to end.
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
    screen_fade: Option<Res<kuluu_render::cutscene::ScreenFade>>,
    mut from_black: ResMut<BlackEventArrival>,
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
    let carried = screen_fade.is_some_and(|fade| fade.is_carried());
    let loaded_behind_black = carried && from_black.world_loaded && *unplaced_secs > 0.0;
    if (*unplaced_secs >= UNPLACED_RELEASE_SECS || loaded_behind_black)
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
        from_black.placing = carried;
    }
    if (arrival.phase == ZoneArrivalPhase::Ready || (from_black.lifted && !arrival.is_loading()))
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
    mut fade_in: ResMut<ArrivalFadeIn>,
    mmb_queue: Option<Res<kuluu_render::dat_mmb::MmbLoadQueue>>,
    (
        mut screen_fade,
        zone_dats,
        event_hide,
        mut recent_dark,
        mut left_black,
        mut follow_on,
        mut hud_hidden,
        hud_hide_stash,
        mut text_wait,
        mut entity_gate,
        mut from_black,
        mut carried_limit,
    ): (
        Option<ResMut<kuluu_render::cutscene::ScreenFade>>,
        Option<Res<kuluu_render::zone_dat::ZoneDats>>,
        Option<Res<EventOtherPcHide>>,
        Local<RecentScreenDark>,
        Local<LeftBlack>,
        Local<FollowOnGrace>,
        ResMut<HudHidden>,
        Option<Res<HudHideStash>>,
        ResMut<LoadingTextWait>,
        Local<EntityGate>,
        ResMut<BlackEventArrival>,
        Local<CarriedBlackLimit>,
    ),
) {
    let stage = scene.snapshot.stage;
    recent_dark.observe(
        screen_fade.as_ref().map_or(0.0, |f| f.opacity()),
        time.delta_secs(),
    );

    // The zone is left a few frames before the session reports the Zoning stage. The event's
    // screen fade and the zone-line HUD hold end on that frame, so waiting for the stage shows
    // an emptied scene under the HUD.
    let zone_emptied = kuluu_render::snapshot::between_zones(&scene.snapshot);
    if (stage == Stage::Zoning || zone_emptied)
        && matches!(
            *fade,
            ZoneOverlayFade::Idle
                | ZoneOverlayFade::FadingIn { .. }
                | ZoneOverlayFade::StreamHold { .. }
        )
    {
        *left_black = LeftBlack::on_departure(&recent_dark);
        *text_wait = LoadingTextWait(LOADING_TEXT_WAIT_SECS);
        // A ramp over an emptied scene shows the clear color through the overlay.
        *fade = if zone_emptied {
            ZoneOverlayFade::Holding { elapsed: 0.0 }
        } else {
            recent_dark.fade_out_start()
        };
        *fade_in = ArrivalFadeIn::default();
        *fired = PositionTimeoutFired(false);
        behind_hud.0 = false;
        hud_hidden.zone_load = true;
        *from_black = BlackEventArrival::default();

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

    // Set before the spawn wait returns: the early placement release reads it during that wait.
    let world_loaded = stage == Stage::InZone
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
        // The sky, particles, lights and sounds take the zone DAT after its read lands.
        && zone_dats.is_none_or(|dats| dats.settled(want_file_id));
    from_black.world_loaded = world_loaded;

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

    let loaded = world_loaded
        // The zone's models spawn after its collision, so a reveal on collision alone can show
        // the sea without the ship around the player. MAX_HOLD_SECS bounds a placement that
        // never loads.
        && mmb_queue.is_none_or(|queue| !queue.near_placements_waiting)
        && !hold_for_spawn(pos_real, correctable, fired.0);
    let awaited = scene.snapshot.arrival_entities_awaited;
    let gated = entity_gate.holds(*fade, loaded, awaited, dt);
    // The wait has its own limit, so it does not run down the load backstop.
    if gated {
        if let ZoneOverlayFade::Holding { elapsed } = *fade {
            *fade = ZoneOverlayFade::Holding {
                elapsed: elapsed.min(FADE_HOLD_MIN_SECS),
            };
        }
    }
    let ready = loaded && !gated;

    let mut carried = screen_fade.as_ref().is_some_and(|f| f.is_carried());
    if carried {
        let black_overlay = matches!(
            *fade,
            ZoneOverlayFade::FadingOut { .. } | ZoneOverlayFade::Holding { .. }
        );
        // An arrival that its event did not place shows its world as before.
        let shows_world = !from_black.placing
            && (matches!(*fade, ZoneOverlayFade::FadingIn { .. })
                || (ready && matches!(*fade, ZoneOverlayFade::Holding { .. })));
        let lost = !black_overlay && carried_limit.expired(cutscene.active, dt);
        if shows_world || lost {
            if let Some(screen) = screen_fade.as_mut() {
                screen.drop_carried();
            }
            carried = false;
        }
    } else {
        *carried_limit = CarriedBlackLimit::default();
    }
    let lifts = from_black.placing
        && carried
        && ready
        && pos_real
        && matches!(*fade, ZoneOverlayFade::Holding { .. });
    from_black.lifted |= lifts;

    let prev = *fade;
    if arrival.phase == ZoneArrivalPhase::Ready {
        left_black.waited_secs += dt;
    }
    let event = EventArrival {
        holds: event_holds && pos_real && arrival.event_keeps_black() && !from_black.lifted,
        stream_done: arrival.phase == ZoneArrivalPhase::Ready
            && left_black.lets_reveal(event_hide.is_none_or(|hide| hide.script_started())),
    };
    *fade = if lifts {
        *left_black = LeftBlack::default();
        ZoneOverlayFade::Idle
    } else {
        step(*fade, dt, ready, event, fade_in.0)
    };
    if matches!(prev, ZoneOverlayFade::StreamHold { .. })
        && matches!(*fade, ZoneOverlayFade::FadingIn { .. })
    {
        // The reveal used up the black of the last zone. A follow-on event keeps the world.
        *left_black = LeftBlack::default();
    }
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
        *fade_in = ArrivalFadeIn(EVENT_FADE_IN_SECS);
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

/// The alpha that dims the screen's stored values by `alpha`. UI blends in linear light, where a
/// plain `alpha` reaches half brightness a quarter of the way into the fade-in. The reference
/// gets there at .41 to .47 of its 1.0 s.
fn overlay_cover(alpha: f32) -> f32 {
    1.0 - Srgba::gamma_function(1.0 - alpha)
}

fn apply_zone_overlay_alpha(
    time: Res<Time>,
    mut text_wait: ResMut<LoadingTextWait>,
    fade: Res<ZoneOverlayFade>,
    behind_hud: Res<OverlayBehindHud>,
    fade_in: Res<ArrivalFadeIn>,
    mut root_q: Query<
        (Entity, &mut BackgroundColor, &mut Node, &mut GlobalZIndex),
        With<ZoneOverlayRoot>,
    >,
    mut indicator_q: Query<(&ChildOf, &mut DownloadingIndicator)>,
) {
    let alpha = fade.alpha(fade_in.0);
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
    let cover = overlay_cover(alpha);
    if (bg.0.alpha() - cover).abs() > 0.001 {
        bg.0 = Color::BLACK.with_alpha(cover);
    }

    // Only the overlay's own indicator fades. The streaming bar's indicator is shown after the
    // overlay goes idle at alpha 0.
    let text_waits = text_wait.0 > 0.0;
    if text_waits && alpha >= 1.0 {
        text_wait.0 -= time.delta_secs();
    }
    // The streaming bar carries the indicator while the held arrival waits.
    let indicator_alpha = if behind_hud.0 || text_waits {
        0.0
    } else {
        alpha
    };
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
                fade = step(fade, 0.1, true, event, EVENT_FADE_IN_SECS);
                fade.alpha(EVENT_FADE_IN_SECS)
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
        let mut state = step(loaded, 0.016, true, CUTSCENE_WAITING, EVENT_FADE_IN_SECS);
        assert_eq!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: None
            }
        );
        assert_eq!(state.alpha(EVENT_FADE_IN_SECS), 1.0);
        for _ in 0..1000 {
            state = step(state, 0.1, true, CUTSCENE_WAITING, EVENT_FADE_IN_SECS);
        }
        assert!(matches!(state, ZoneOverlayFade::StreamHold { .. }));
        let done = EventArrival {
            stream_done: true,
            ..CUTSCENE_WAITING
        };
        state = step(state, 0.1, true, done, EVENT_FADE_IN_SECS);
        assert!(matches!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: Some(_)
            }
        ));
        assert_eq!(
            state.alpha(EVENT_FADE_IN_SECS),
            1.0,
            "the cutscene takes the camera first"
        );
        let mut frames = 0;
        while matches!(state, ZoneOverlayFade::StreamHold { .. }) {
            state = step(state, 0.1, true, done, EVENT_FADE_IN_SECS);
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
            step(loaded, 0.016, true, plain, EVENT_FADE_IN_SECS),
            ZoneOverlayFade::FadingIn { elapsed: 0.0 }
        );
        // A cutscene with the own position at the origin is the first-login placement: its
        // `holds` is false, so the overlay does not wait on a stream the cutscene gates.
        assert!(matches!(
            step(loaded, 0.016, true, plain, EVENT_FADE_IN_SECS),
            ZoneOverlayFade::FadingIn { .. }
        ));
        // A world not yet loaded keeps the overlay either way.
        assert!(matches!(
            step(loaded, 0.016, false, CUTSCENE_WAITING, EVENT_FADE_IN_SECS),
            ZoneOverlayFade::Holding { .. }
        ));
    }

    #[test]
    fn a_cutscene_that_starts_during_the_reveal_returns_to_black() {
        let revealing = ZoneOverlayFade::FadingIn { elapsed: 0.1 };
        assert!(matches!(
            step(revealing, 0.016, true, CUTSCENE_WAITING, EVENT_FADE_IN_SECS),
            ZoneOverlayFade::StreamHold { .. }
        ));
        let done = EventArrival {
            stream_done: true,
            ..CUTSCENE_WAITING
        };
        assert!(matches!(
            step(revealing, 0.016, true, done, EVENT_FADE_IN_SECS),
            ZoneOverlayFade::FadingIn { .. }
        ));
    }

    #[test]
    fn a_held_arrival_whose_cutscene_ended_reveals_the_world() {
        let held = ZoneOverlayFade::StreamHold {
            released_secs: None,
        };
        let state = step(held, 0.1, true, EventArrival::default(), EVENT_FADE_IN_SECS);
        assert!(matches!(
            state,
            ZoneOverlayFade::StreamHold {
                released_secs: Some(_)
            }
        ));
    }

    fn reply(receipt: u64) -> kuluu_snapshot::ConquestWorld {
        kuluu_snapshot::ConquestWorld {
            besieged: None,
            ranks: [1, 1, 1],
            controls: [kuluu_snapshot::ConquestControl::Neutral; 19],
            influence: [0; 19],
            current_shares: [0; 4],
            tally_days: 146,
            receipt,
        }
    }

    fn npc(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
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
            char_flags: kuluu_snapshot::CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    /// An arrival under the black overlay whose snapshot holds `held`, the reply seen when the
    /// arrival starts.
    fn streaming_app(held: Option<u64>) -> App {
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.conquest_world = held.map(reply);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ZoneArrivalState>()
            .insert_resource(scene)
            .insert_resource(ZoneOverlayFade::Holding { elapsed: 0.0 })
            .add_systems(Update, publish_zone_arrival);
        app.update();
        app.insert_resource(ZoneOverlayFade::Idle);
        app.update();
        app
    }

    fn receive(app: &mut App, receipt: u64) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(reply(receipt));
    }

    fn phase(app: &App) -> ZoneArrivalPhase {
        app.world().resource::<ZoneArrivalState>().phase
    }

    #[test]
    fn the_conquest_reply_ends_streaming() {
        let mut app = streaming_app(None);
        run_secs(&mut app, 10.0);
        assert_eq!(phase(&app), ZoneArrivalPhase::Streaming);
        receive(&mut app, 1);
        app.update();
        assert_eq!(phase(&app), ZoneArrivalPhase::Ready);
    }

    #[test]
    fn a_reply_under_the_black_overlay_ends_streaming_after_the_self_delay() {
        let mut app = streaming_app(None);
        receive(&mut app, 1);
        run_secs(&mut app, SELF_ARRIVAL_DELAY.as_secs_f32() - 0.3);
        assert_eq!(phase(&app), ZoneArrivalPhase::Streaming);
        run_secs(&mut app, 0.5);
        assert_eq!(phase(&app), ZoneArrivalPhase::Ready);
    }

    #[test]
    fn without_a_reply_streaming_holds_to_the_backstop() {
        let mut app = streaming_app(None);
        run_secs(&mut app, STREAMING_MAX_SECS - 1.0);
        assert_eq!(phase(&app), ZoneArrivalPhase::Streaming);
        run_secs(&mut app, 2.0);
        assert_eq!(phase(&app), ZoneArrivalPhase::Ready);
    }

    #[test]
    fn arriving_actors_do_not_end_streaming() {
        let mut app = streaming_app(None);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = (1..=28).map(npc).collect();
        let mut table = kuluu_render::entity_table::EntityTable::default();
        for id in 1..=28 {
            table.upsert(&npc(id));
        }
        app.insert_resource(table);
        run_secs(&mut app, 20.0);
        assert_eq!(phase(&app), ZoneArrivalPhase::Streaming);
    }

    #[test]
    fn a_reply_held_from_before_the_arrival_does_not_end_streaming() {
        let mut app = streaming_app(Some(1));
        run_secs(&mut app, 10.0);
        assert_eq!(phase(&app), ZoneArrivalPhase::Streaming);
        receive(&mut app, 2);
        app.update();
        assert_eq!(phase(&app), ZoneArrivalPhase::Ready);
    }

    #[test]
    fn alpha_edges() {
        assert_eq!(ZoneOverlayFade::Idle.alpha(EVENT_FADE_IN_SECS), 0.0);
        assert_eq!(
            (ZoneOverlayFade::Holding { elapsed: 0.0 }).alpha(EVENT_FADE_IN_SECS),
            1.0
        );

        let half_out = ZoneOverlayFade::FadingOut {
            elapsed: FADE_OUT_SECS / 2.0,
        }
        .alpha(EVENT_FADE_IN_SECS);
        assert!((half_out - 0.5).abs() < 0.01, "fade-out mid: {half_out}");
        let half_in = ZoneOverlayFade::FadingIn {
            elapsed: EVENT_FADE_IN_SECS / 2.0,
        }
        .alpha(EVENT_FADE_IN_SECS);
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
        assert_eq!(dark.fade_out_start().alpha(EVENT_FADE_IN_SECS), 1.0);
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
            EVENT_FADE_IN_SECS,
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
            EVENT_FADE_IN_SECS,
        );
        assert!(matches!(s, ZoneOverlayFade::Holding { .. }));

        let s = tick(
            ZoneOverlayFade::Holding {
                elapsed: FADE_HOLD_MIN_SECS,
            },
            0.016,
            true,
            EVENT_FADE_IN_SECS,
        );
        assert_eq!(s, ZoneOverlayFade::FadingIn { elapsed: 0.0 });
    }

    #[test]
    fn hold_does_not_fade_in_before_minimum_even_if_ready() {
        let s = tick(
            ZoneOverlayFade::Holding { elapsed: 0.0 },
            0.016,
            true,
            EVENT_FADE_IN_SECS,
        );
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
            EVENT_FADE_IN_SECS,
        );
        assert_eq!(s, ZoneOverlayFade::FadingIn { elapsed: 0.0 });
    }

    #[test]
    fn fade_in_completes_to_idle() {
        let s = tick(
            ZoneOverlayFade::FadingIn { elapsed: 0.0 },
            EVENT_FADE_IN_SECS,
            false,
            EVENT_FADE_IN_SECS,
        );
        assert_eq!(s, ZoneOverlayFade::Idle);
    }

    #[test]
    fn the_overlay_dims_stored_brightness_in_a_straight_line() {
        for alpha in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let light_left = 1.0 - overlay_cover(alpha);
            let brightness = Srgba::gamma_function_inverse(light_left);
            assert!(
                (brightness - (1.0 - alpha)).abs() < 1e-3,
                "{alpha}: {brightness}"
            );
        }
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
            .init_resource::<ArrivalFadeIn>()
            .init_resource::<LoadingTextWait>()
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
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(SELF_ID);
        scene.snapshot.self_hide_flag = true;
        app.init_resource::<Time>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::EventLog>()
            .init_resource::<kuluu_render::EntityTable>()
            .insert_resource(scene)
            .insert_resource(arrival)
            .add_plugins(kuluu_render::event_other_pcs::EventOtherPcPlugin)
            .add_systems(
                Update,
                hold_self_for_zone_in_event
                    .after(kuluu_render::cutscene::CutsceneSet::Presentation),
            );
        app.world_mut()
            .resource_mut::<kuluu_render::EntityTable>()
            .set_self_id(Some(SELF_ID));
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        app
    }

    const SELF_ID: u32 = 7;

    fn participant(server_id: u32) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::EventParticipant { server_id },
        }
    }

    fn arrival_mut(app: &mut App) -> Mut<'_, ZoneArrivalState> {
        app.world_mut().resource_mut::<ZoneArrivalState>()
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
        assert!(frame_with(&mut app, participant(SELF_ID)));
        assert!(!frame_with(&mut app, show(CutsceneActor::LocalPlayer)));
        app.update();
        assert!(!app.world().resource::<ZoneArrivalState>().withholds_self());
    }

    /// The ferry arrival (zone 248 event 202) shows no actor, and another actor's show does not
    /// release the player. The player fades in after the event.
    #[test]
    fn a_zone_in_event_without_a_player_show_keeps_the_hold() {
        let mut app = zone_in_app();
        assert!(frame_with(
            &mut app,
            ViewerEvent::CutsceneStarted { event_id: 202 }
        ));
        assert!(frame_with(&mut app, participant(SELF_ID)));
        assert!(frame_with(
            &mut app,
            show(CutsceneActor::Entity { server_id: 8 })
        ));
        arrival_mut(&mut app).publish(ZoneArrivalPhase::Ready);
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = false;
        assert!(frame_with(&mut app, ViewerEvent::CutsceneEnded));
        arrival_mut(&mut app).advance_event_release(SELF_ARRIVAL_DELAY);
        assert!(!app.world().resource::<ZoneArrivalState>().withholds_self());
    }

    /// Windurst event 367: the player draws after the ordinary delay, while the event waits for
    /// its King NPCs, and goes when it joins the event.
    #[test]
    fn a_waiting_zone_in_event_hides_the_player_only_from_its_admission() {
        let mut app = zone_in_app();
        assert!(frame_with(
            &mut app,
            ViewerEvent::CutsceneStarted { event_id: 367 }
        ));
        arrival_mut(&mut app).advance_streaming(SELF_ARRIVAL_DELAY);
        arrival_mut(&mut app).publish(ZoneArrivalPhase::Ready);
        app.update();
        let arrival = *app.world().resource::<ZoneArrivalState>();
        assert!(!arrival.withholds_self(), "the server flag waits too");
        assert!(arrival.event_keeps_black());
        assert!(frame_with(&mut app, participant(SELF_ID)));
        assert!(!frame_with(&mut app, show(CutsceneActor::LocalPlayer)));
    }

    /// An event that starts after the player is drawn hides it through the event hide alone.
    #[test]
    fn a_later_event_leaves_the_arrival_alone() {
        let mut app = zone_in_app();
        arrival_mut(&mut app).advance_streaming(SELF_ARRIVAL_DELAY);
        assert!(!frame_with(
            &mut app,
            ViewerEvent::CutsceneStarted { event_id: 14 }
        ));
        assert!(!frame_with(&mut app, participant(SELF_ID)));
        assert!(app.world().resource::<EventOtherPcHide>().withholds_own());
        assert!(!app
            .world()
            .resource::<ZoneArrivalState>()
            .event_keeps_black());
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
            .init_resource::<ArrivalFadeIn>()
            .init_resource::<LoadingTextWait>()
            .init_resource::<BlackEventArrival>()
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
        assert_eq!(
            *app.world().resource::<ArrivalFadeIn>(),
            ArrivalFadeIn(ARRIVAL_FADE_IN_SECS)
        );

        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = Stage::InZone;
            scene.snapshot.zone_id = Some(230);
        }
        frame(&mut app, FADE_OUT_SECS);
        frame(&mut app, MAX_HOLD_SECS);
        assert_eq!(
            frame(&mut app, ARRIVAL_FADE_IN_SECS / 2.0),
            Visibility::Hidden
        );
        assert_eq!(frame(&mut app, ARRIVAL_FADE_IN_SECS), Visibility::Inherited);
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
            .init_resource::<ArrivalFadeIn>()
            .init_resource::<LoadingTextWait>()
            .init_resource::<BlackEventArrival>()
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
        run_secs(&mut app, 1.0 + 1.0 + EVENT_REVEAL_SECS + EVENT_FADE_IN_SECS);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(!app.world().resource::<PositionTimeoutFired>().0);
    }

    /// Runs a zone change into an event that waits to start, with the last zone's screen colour
    /// at the grey `tint`. Returns whether the world shows while the event waits, and after its
    /// script starts.
    fn reveals_around_the_script_start(tint: f32) -> (bool, bool) {
        let mut app = arrival_that_waits_for_its_script(tint);
        let waiting = overlay(&app) == ZoneOverlayFade::Idle;
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(participant(8));
        run_secs(&mut app, EVENT_REVEAL_SECS + EVENT_FADE_IN_SECS + 0.5);
        (waiting, overlay(&app) == ZoneOverlayFade::Idle)
    }

    /// The part of [`reveals_around_the_script_start`] before the script starts.
    fn arrival_that_waits_for_its_script(tint: f32) -> App {
        use kuluu_render::cutscene::{FadeProgram, FadeStep, ScreenFade};
        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), true);
        let mut fade = ScreenFade::default();
        fade.start(&FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs: 0.0,
                dest: [tint, tint, tint, 1.0],
            }],
        });
        fade.tick(1.0);
        app.insert_resource(fade)
            .init_resource::<kuluu_render::EntityTable>()
            .insert_resource(ZoneOverlayFade::Idle)
            .add_plugins(kuluu_render::event_other_pcs::EventOtherPcPlugin);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
        app.update();
        app.insert_resource(ScreenFade::default());
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        app.world_mut()
            .resource_mut::<kuluu_render::EventLog>()
            .push(ViewerEvent::CutsceneStarted { event_id: 202 });
        run_secs(&mut app, STREAMING_MAX_SECS + 5.0);
        app
    }

    /// A participant the server never sends must not leave the player on a black screen.
    #[test]
    fn the_black_ends_when_the_script_never_starts() {
        let mut app = arrival_that_waits_for_its_script(0.0);
        assert_ne!(overlay(&app), ZoneOverlayFade::Idle);
        run_secs(
            &mut app,
            LEFT_BLACK_MAX_SECS + EVENT_REVEAL_SECS + EVENT_FADE_IN_SECS,
        );
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
    }

    /// The ferry arrival leaves the ship on a black screen and stays black through the King NPC
    /// wait. A `!zone` into the Windurst opening leaves on a clear one, and the world shows.
    #[test]
    fn a_zone_left_on_black_stays_black_until_the_script_starts() {
        assert_eq!(reveals_around_the_script_start(0.0), (false, true));
        assert_eq!(reveals_around_the_script_start(1.0), (true, true));
    }

    /// A zone whose collision is in but whose near models are not stays black, and a model
    /// that never loads cannot hold the screen past the backstop.
    #[test]
    fn the_overlay_waits_for_the_near_placements_up_to_the_backstop() {
        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        app.insert_resource(kuluu_render::dat_mmb::MmbLoadQueue {
            near_placements_waiting: true,
            ..Default::default()
        });
        run_secs(&mut app, MAX_HOLD_SECS - 1.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::Holding { .. }));
        run_secs(&mut app, 1.0 + ARRIVAL_FADE_IN_SECS + 0.5);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
    }

    #[test]
    fn the_overlay_is_opaque_on_the_frame_the_zone_is_left() {
        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        app.insert_resource(ZoneOverlayFade::Idle);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = Stage::InZone;
            scene.snapshot.zone_generation = 1;
            scene.snapshot.zone_id = None;
        }
        app.update();
        assert_eq!(overlay(&app).alpha(EVENT_FADE_IN_SECS), 1.0);
    }

    /// The Survival Guide departure shows a plain black screen before its loading text.
    #[test]
    fn the_loading_text_follows_the_black_of_a_zone_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(100),
            ))
            .init_resource::<HudVisibilityStash>()
            .init_resource::<HudHidden>()
            .init_resource::<PositionTimeoutFired>()
            .init_resource::<ZoneOverlayFade>()
            .init_resource::<OverlayBehindHud>()
            .init_resource::<ArrivalFadeIn>()
            .init_resource::<LoadingTextWait>()
            .add_systems(Startup, spawn_zone_overlay)
            .add_systems(Update, apply_zone_overlay_alpha);
        let shown = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut indicators = world.query::<&DownloadingIndicator>();
            indicators.single(world).unwrap().opacity
        };
        assert_eq!(
            shown(&mut app),
            1.0,
            "a login shows the text with the black"
        );

        app.insert_resource(LoadingTextWait(LOADING_TEXT_WAIT_SECS));
        for frame in 0..4 {
            assert_eq!(shown(&mut app), 0.0, "frame {frame}");
        }
        shown(&mut app);
        assert_eq!(shown(&mut app), 1.0);
    }

    /// The seconds the overlay spends in its fade-in, after a walked or ordered zone change
    /// whose new zone is already loaded.
    fn fade_in_after_a_zone_change(app: &mut App) -> f32 {
        app.insert_resource(ZoneOverlayFade::Idle);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
        app.update();
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        let mut fading = 0;
        for _ in 0..200 {
            run_secs(app, 0.1);
            match overlay(app) {
                ZoneOverlayFade::FadingIn { .. } => fading += 1,
                ZoneOverlayFade::Idle => break,
                _ => {}
            }
        }
        assert_eq!(overlay(app), ZoneOverlayFade::Idle);
        fading as f32 * 0.1
    }

    #[test]
    fn a_zone_line_arrival_fades_in_for_sixty_units() {
        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        let secs = fade_in_after_a_zone_change(&mut app);
        assert!((0.9..=1.15).contains(&secs), "{secs}");
    }

    #[test]
    fn the_fade_in_waits_for_the_send_count_or_ten_seconds() {
        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .arrival_entities_awaited = 1;
        run_secs(&mut app, ENTITY_GATE_MAX_SECS - 1.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::Holding { .. }));
        run_secs(&mut app, 2.0);
        assert!(!matches!(overlay(&app), ZoneOverlayFade::Holding { .. }));

        let (mut app, _rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .arrival_entities_awaited = 1;
        run_secs(&mut app, 2.0);
        assert!(matches!(overlay(&app), ZoneOverlayFade::Holding { .. }));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .arrival_entities_awaited = 0;
        run_secs(&mut app, 0.2);
        assert!(matches!(overlay(&app), ZoneOverlayFade::FadingIn { .. }));
    }

    #[test]
    fn a_mog_house_origin_without_an_event_reveals_the_world_at_once() {
        let (mut app, mut rx) = origin_arrival_app(Some(MOG_HOUSE), false);
        run_secs(&mut app, 1.0 + ARRIVAL_FADE_IN_SECS);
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

    /// The Manaclipper arrival after a tour: the ride's event left the screen black, and the
    /// arrival event places the player at the origin of a zone outside a Mog House.
    fn black_event_arrival(
        world_in: bool,
    ) -> (
        App,
        tokio::sync::mpsc::Receiver<kuluu_session::state::AgentCommand>,
    ) {
        use kuluu_render::cutscene::ScreenFade;
        let (mut app, rx) = origin_arrival_app(None, true);
        let mut screen = ScreenFade::default();
        screen.start(&screen_ramp(0.0, 0.0));
        screen.tick(0.1);
        screen.carry_black_or_clear(true);
        assert!(screen.is_carried());
        app.insert_resource(screen)
            .init_resource::<kuluu_render::cutscene::EventNameOverrides>();
        if !world_in {
            app.insert_resource(MzbCollisionGeometry::default());
        }
        (app, rx)
    }

    fn screen_ramp(grey: f32, secs: f32) -> kuluu_render::cutscene::FadeProgram {
        kuluu_render::cutscene::FadeProgram {
            steps: vec![kuluu_render::cutscene::FadeStep {
                start_secs: 0.0,
                duration_secs: secs,
                dest: [grey, grey, grey, 1.0],
            }],
        }
    }

    fn screen(app: &App) -> &kuluu_render::cutscene::ScreenFade {
        app.world().resource::<kuluu_render::cutscene::ScreenFade>()
    }

    fn place(app: &mut App) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos = WireVec3 {
            x: 489.0,
            y: -3.0,
            z: 713.0,
        };
    }

    fn set_event_running(app: &mut App, running: bool) {
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = running;
    }

    fn load_world(app: &mut App) {
        let file_id = app.world().resource::<LastAutoLoadedZone>().file_id;
        let mut block = kuluu_render::dat_mzb::MzbCollisionBlock::default();
        block.source_file_id = file_id;
        app.insert_resource(MzbCollisionGeometry::from_block(block));
    }

    fn arrival_reported(
        rx: &mut tokio::sync::mpsc::Receiver<kuluu_session::state::AgentCommand>,
    ) -> bool {
        std::iter::from_fn(|| rx.try_recv().ok()).any(|command| {
            matches!(
                command,
                kuluu_session::state::AgentCommand::ZoneArrivalReady
            )
        })
    }

    /// The assets are in first: the placement release leaves at once, the overlay lifts on the
    /// placement with no fade, and the shot event's fade ramps from black.
    #[test]
    fn a_black_event_arrival_hands_the_black_to_the_event_fade() {
        let (mut app, mut rx) = black_event_arrival(true);
        run_secs(&mut app, 0.2);
        assert!(placement_released(&mut rx));
        place(&mut app);
        run_secs(&mut app, 0.1);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(arrival_reported(&mut rx), "no wait for the stream");
        set_event_running(&mut app, false);
        run_secs(&mut app, 0.5);
        set_event_running(&mut app, true);
        run_secs(&mut app, 3.0);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert_eq!(screen(&app).opacity(), 1.0, "black until the event's fade");

        let mut ramp = app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::ScreenFade>();
        ramp.start(&screen_ramp(1.0, 2.0));
        assert_eq!(ramp.opacity(), 1.0);
        ramp.tick(1.0);
        assert!((ramp.opacity() - 0.5).abs() < 1e-3);
        assert!(!ramp.is_carried());
    }

    #[test]
    fn a_black_event_arrival_releases_the_event_when_the_zone_loads_late() {
        let (mut app, mut rx) = black_event_arrival(false);
        run_secs(&mut app, 1.0);
        assert!(!placement_released(&mut rx));
        load_world(&mut app);
        run_secs(&mut app, 0.2);
        assert!(placement_released(&mut rx));
        place(&mut app);
        run_secs(&mut app, 0.1);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(arrival_reported(&mut rx));
    }

    /// A zone that never loads and an event that never fades still give the player the world.
    #[test]
    fn a_black_event_arrival_that_never_loads_releases_the_screen() {
        let (mut app, mut rx) = black_event_arrival(false);
        run_secs(&mut app, UNPLACED_RELEASE_SECS + 0.5);
        assert!(
            placement_released(&mut rx),
            "the timed release still stands"
        );
        place(&mut app);
        run_secs(&mut app, MAX_HOLD_SECS + LEFT_BLACK_MAX_SECS + 2.0);
        assert!(screen(&app).is_clear());
        set_event_running(&mut app, false);
        run_secs(&mut app, STREAMING_MAX_SECS + 5.0);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
    }

    #[test]
    fn a_lost_shot_event_releases_the_carried_black() {
        let (mut app, _rx) = black_event_arrival(true);
        run_secs(&mut app, 0.2);
        place(&mut app);
        run_secs(&mut app, 0.1);
        set_event_running(&mut app, false);
        run_secs(&mut app, FOLLOW_ON_GRACE_SECS - 0.5);
        assert!(screen(&app).is_carried());
        run_secs(&mut app, 1.0);
        assert!(screen(&app).is_clear());
    }

    /// A teleport event that left black, into a zone with no arrival event: the screen colour
    /// clears under the overlay, and the fade-in is the ordinary one.
    #[test]
    fn an_arrival_without_an_event_drops_the_carried_black_and_fades_in() {
        let (mut app, mut rx) = black_event_arrival(true);
        set_event_running(&mut app, false);
        place(&mut app);
        run_secs(&mut app, FADE_HOLD_MIN_SECS + 0.2);
        assert!(screen(&app).is_clear());
        assert!(matches!(overlay(&app), ZoneOverlayFade::FadingIn { .. }));
        run_secs(&mut app, ARRIVAL_FADE_IN_SECS);
        assert_eq!(overlay(&app), ZoneOverlayFade::Idle);
        assert!(!placement_released(&mut rx));
    }

    #[test]
    fn a_disconnect_during_the_hold_clears_the_black() {
        let (mut app, _rx) = black_event_arrival(true);
        run_secs(&mut app, 0.2);
        app.world_mut()
            .run_system_cached(kuluu_render::cutscene::release_cutscene_control)
            .unwrap();
        app.world_mut()
            .run_system_cached(clear_zone_arrival)
            .unwrap();
        assert!(screen(&app).is_clear());
        assert!(!screen(&app).is_carried());
        assert_eq!(
            *app.world().resource::<BlackEventArrival>(),
            BlackEventArrival::default()
        );
    }
}

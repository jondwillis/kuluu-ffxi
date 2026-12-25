#![cfg(feature = "enhanced-shutdown-counter")]

//! Enhanced (non-reference) on-screen shutdown/logout countdown banner. Retail's
//! client shows only the 0x053 system chat lines for these ticks
//! (vendor/server/src/map/packets/s2c/0x053_systemmes.cpp, a server contract; that
//! retail shows nothing else is unverified); this whole module
//! (banner node, anchor/pending state machines, update system) exists only with
//! `enhanced-shutdown-counter`. The chat lines themselves come from kuluu-session
//! and are unaffected.
use crate::hud::style::pt;
use bevy::prelude::*;
use kuluu_snapshot::{LogoutCountdown, SceneSnapshot, Stage};

use super::chrome::{PanelChrome, PANEL_EDGE};
use super::typography::CatalogueItalic;
use crate::hud::style::{self, space, text_size, theme};
use kuluu_render_core::rest_stance::{RestKind, RestStance};
use kuluu_render_core::snapshot::SceneState;

fn blocker_diagnostic(snap: &SceneSnapshot) -> String {
    if let Some(d) = &snap.dialog {
        let npc = d
            .npc_name
            .clone()
            .unwrap_or_else(|| format!("#{:08X}", d.npc_id));
        return format!(
            "Active dialog detected (NPC: {npc}, event_id={}, mode={}). \
             Close the NPC menu/dialog before retrying.",
            d.event_id, d.mode
        );
    }
    if !snap.status_icons.is_empty() {
        return format!(
            "Active status icons: {:?}. One of these is likely an \
             AbnormalStatus blocker (Weakness, Sleep, Charm, Petrify, \
             Encumbrance, etc.). Wait for the relevant effect to wear off.",
            snap.status_icons
        );
    }
    "No dialog or status icons visible to the client - likely Crafting \
     (synthesis in progress) or a PreventAction debuff."
        .into()
}

/// The server sends the first 0x053 tick in the same map update that accepts
/// the request: onEffectGain adds the LEAVEGAME effect and immediately calls
/// messageSystem(kind, 30) (vendor/server/scripts/effects/leavegame.lua).
/// Subsequent ticks are 5s apart - the effect is created with a 5s tick at
/// vendor/server/src/map/packets/c2s/0x0e7_reqlogout.cpp GP_CLI_COMMAND_REQLOGOUT::process.
/// If no tick has
/// arrived within this window, the request was silently rejected by the 0x0e7
/// validator (InEvent / AbnormalStatus / Crafting / PreventAction) and nothing
/// will ever arrive.
const REQUEST_ACK_TIMEOUT_SECS: f64 = 2.0;

const BLOCKED_DISPLAY_SECS: f64 = 5.0;

/// A new tick that lands within this window of what the current anchor already
/// implies is the same countdown seen from a slightly different clock, not a
/// restart: re-anchoring would visibly jump the displayed number (the +-2s
/// rule). Ticks are 5s apart on the server and each carries exactly 5 fewer
/// seconds than the previous one (leavegame.lua onEffectTick), so a genuine
/// restart always shows up as para=30, which only ever comes from
/// onEffectGain.
const RESYNC_TOLERANCE_SECS: f64 = 2.0;

pub use kuluu_render_core::logout_flow::LogoutRequested;

/// Enhanced countdown banner (kuluu-next-7m8.29). It observes
/// [`LogoutRequested`] and the snapshot countdown only: the logout flow owns
/// the request, the server command, and the exit. `spawn_schedule` is where the
/// HUD spawns its in-game nodes.
pub struct LogoutCountdownPlugin<L> {
    pub spawn_schedule: L,
}

impl<L: bevy::ecs::schedule::ScheduleLabel + Clone> Plugin for LogoutCountdownPlugin<L> {
    fn build(&self, app: &mut App) {
        app.add_message::<LogoutRequested>()
            .init_resource::<LogoutCountdownAnchor>()
            .init_resource::<PendingLogoutRequest>()
            .add_systems(Update, update_logout_countdown)
            .add_systems(self.spawn_schedule.clone(), spawn_logout_countdown);
    }
}

/// Lifecycle of a locally-sent /logout or /shutdown request until (and unless)
/// the server confirms it with a 0x053 tick (leavegame.lua onEffectTick).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum LogoutRequestState {
    #[default]
    None,
    /// Request sent; no 0x053 tick yet. The banner stays hidden until the first
    /// tick anchors the countdown: on accept the server sends para=30 in the
    /// same map update (leavegame.lua onEffectGain), so the visible start is
    /// server-confirmed, not local guesswork.
    AwaitingTick { requested_at: f64, shutdown: bool },
    /// No tick within REQUEST_ACK_TIMEOUT_SECS of the request: the 0x0e7
    /// validator silently rejected it (0x0e7_reqlogout.cpp; no packet exists
    /// for that case).
    Blocked { entered_at: f64, shutdown: bool },
}

#[derive(Resource, Default, Debug)]
pub struct PendingLogoutRequest {
    pub state: LogoutRequestState,
}

#[derive(Resource, Default, Debug)]
pub struct LogoutCountdownAnchor {
    pub server_seconds: Option<u16>,
    pub shutdown: bool,
    pub anchor_secs: f64,
    /// The snapshot value last folded in. The snapshot holds a tick until the
    /// next 0x053 tick replaces or clears it (leavegame.lua onEffectTick), so
    /// only a changed value is a new server observation; folding the held value
    /// again would re-anchor every RESYNC_TOLERANCE_SECS as the implied
    /// remaining drifts past it.
    pub consumed: Option<LogoutCountdown>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickFold {
    /// No new server observation this frame.
    Unchanged,
    /// A new tick within RESYNC_TOLERANCE_SECS of the running anchor: same
    /// countdown seen from a slightly different clock, so the anchor stays and
    /// only the kind flag refreshes (/shutdown during a /logout re-powers the
    /// existing effect without restarting it: 0x0e7_reqlogout.cpp SetPower).
    Held,
    /// A fresh countdown: para=30 only ever comes from leavegame.lua
    /// onEffectGain, so anything outside the tolerance re-anchors.
    Anchored,
}

pub fn fold_tick(
    anchor: &mut LogoutCountdownAnchor,
    tick: Option<LogoutCountdown>,
    now: f64,
) -> TickFold {
    let Some(c) = tick else {
        anchor.server_seconds = None;
        anchor.consumed = None;
        return TickFold::Unchanged;
    };
    if anchor.consumed == Some(c) {
        return TickFold::Unchanged;
    }
    anchor.consumed = Some(c);
    if let Some(prev) = anchor.server_seconds {
        let implied = prev as f64 - (now - anchor.anchor_secs);
        if (implied - c.seconds_remaining as f64).abs() <= RESYNC_TOLERANCE_SECS {
            anchor.shutdown = c.shutdown;
            return TickFold::Held;
        }
    }
    anchor.server_seconds = Some(c.seconds_remaining);
    anchor.shutdown = c.shutdown;
    anchor.anchor_secs = now;
    TickFold::Anchored
}

#[derive(Component)]
pub struct LogoutCountdownBanner;

#[derive(Component)]
pub struct LogoutCountdownLabel;

pub fn spawn_logout_countdown(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            LogoutCountdownBanner,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(35.0),
                left: Val::Percent(50.0),
                margin: UiRect {
                    left: pt(-140.0),
                    ..default()
                },
                width: pt(280.0),
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.times(5.0).val()),
                border: UiRect::all(pt(1.0)),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            PanelChrome::PLAIN,
            BackgroundColor(Color::NONE),
            BorderColor::all(PANEL_EDGE),
        ))
        .with_children(|p| {
            p.spawn((
                LogoutCountdownLabel,
                CatalogueItalic,
                Text::new(""),
                style::text_font(text_size::BODY),
                TextColor(theme::DANGER),
            ));
        });
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DisplayMode {
    Hidden,
    Counting { seconds: u32, shutdown: bool },
    LoggingOut { shutdown: bool },
    Blocked { shutdown: bool },
}

/// The banner is driven only by the server anchor. AwaitingTick shows
/// nothing: the countdown starts when the first 0x053 tick with para 30 lands,
/// not on the local request (leavegame.lua onEffectGain).
fn compute_display(
    now: f64,
    server: Option<(u16, bool, f64)>,
    pending: LogoutRequestState,
) -> DisplayMode {
    if let Some((server_secs, shutdown, anchor)) = server {
        let elapsed = (now - anchor).max(0.0);
        let remaining = (server_secs as f64 - elapsed).max(0.0);
        let secs = remaining.round() as u32;
        return if secs == 0 {
            DisplayMode::LoggingOut { shutdown }
        } else {
            DisplayMode::Counting {
                seconds: secs,
                shutdown,
            }
        };
    }

    match pending {
        LogoutRequestState::None | LogoutRequestState::AwaitingTick { .. } => DisplayMode::Hidden,
        LogoutRequestState::Blocked {
            entered_at,
            shutdown,
        } => {
            if now - entered_at > BLOCKED_DISPLAY_SECS {
                DisplayMode::Hidden
            } else {
                DisplayMode::Blocked { shutdown }
            }
        }
    }
}

/// Per-frame driver for the banner: folds the snapshot's logout countdown
/// into the anchor, tracks the pending /logout or /shutdown request, and writes
/// the display mode to the banner node. A zoning or disconnect invalidates the
/// pending request: /logout inside a Mog House is accepted with an immediate
/// leaveGame() and no countdown ticks, so the ack timeout would otherwise fire
/// "blocked" after we are already disconnected, and the snapshot's own
/// logout_countdown clears on both transitions, dropping the anchor. Stand-up
/// (heal to walk) is local knowledge — the server drops leavegame with no
/// cancel packet — so the pending request is cleared and the held snapshot
/// value is marked consumed so it does not re-anchor; that check runs before
/// request handling so a /shutdown on the same frame as stand-up still arms
/// fresh.
#[allow(clippy::too_many_arguments)]
pub fn update_logout_countdown(
    mut requests: MessageReader<LogoutRequested>,
    time: Res<Time>,
    rest: Res<RestStance>,
    mut prev_rest: Local<RestKind>,
    mut anchor: ResMut<LogoutCountdownAnchor>,
    mut pending: ResMut<PendingLogoutRequest>,

    scene_state: Res<SceneState>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    mut banner_q: Query<&mut Node, With<LogoutCountdownBanner>>,
    mut label_q: Query<&mut Text, With<LogoutCountdownLabel>>,
) {
    let now = time.elapsed_secs_f64();

    // A zoning or disconnect ends the map-session context a pending request
    // belongs to. In particular /logout inside a Mog House is accepted by an
    // IMMEDIATE leaveGame() with no countdown ticks at all (leavegame.lua
    // onEffectGain), so without this the ack timeout would fire "blocked" two
    // seconds after we were already disconnected. The snapshot's own
    // logout_countdown clears on both transitions (kuluu-session state.rs
    // ZoneChanged / Disconnected folds), which drops the anchor through the
    // None branch below; only the pending request needs explicit invalidation.
    if matches!(
        scene_state.snapshot.stage,
        Stage::Disconnected | Stage::Zoning
    ) {
        pending.state = LogoutRequestState::None;
    }

    let stood_up = rest.kind == RestKind::None && *prev_rest != RestKind::None;
    *prev_rest = rest.kind;
    if stood_up {
        pending.state = LogoutRequestState::None;
        anchor.server_seconds = None;
        anchor.consumed = scene_state.snapshot.logout_countdown;
    }

    let mut latest_request: Option<LogoutRequested> = None;
    for ev in requests.read() {
        latest_request = Some(*ev);
    }
    if let Some(req) = latest_request {
        // Do NOT start counting locally. The banner stays hidden until the
        // server's first 0x053 tick (para=30, sent in the same map update as
        // the accept - leavegame.lua onEffectGain) anchors it below. If no
        // tick arrives within REQUEST_ACK_TIMEOUT_SECS the request was
        // silently rejected and we surface Blocked instead.
        pending.state = LogoutRequestState::AwaitingTick {
            requested_at: now,
            shutdown: req.shutdown,
        };
    }

    if fold_tick(&mut anchor, scene_state.snapshot.logout_countdown, now) == TickFold::Anchored
        && matches!(pending.state, LogoutRequestState::AwaitingTick { .. })
    {
        pending.state = LogoutRequestState::None;
    }

    if let LogoutRequestState::AwaitingTick {
        requested_at,
        shutdown,
    } = pending.state
    {
        if now - requested_at >= REQUEST_ACK_TIMEOUT_SECS {
            pending.state = LogoutRequestState::Blocked {
                entered_at: now,
                shutdown,
            };
            let diagnostic = blocker_diagnostic(&scene_state.snapshot);
            let label = if shutdown { "/shutdown" } else { "/logout" };
            toasts.write(kuluu_render_core::snapshot::ToastEvent::debug(format!(
                "{label}: server did not acknowledge (silent reject \
                 by 0x0e7_reqlogout.cpp validator). {diagnostic}"
            )));
        }
    }

    let server_anchor = anchor
        .server_seconds
        .map(|s| (s, anchor.shutdown, anchor.anchor_secs));
    let mode = compute_display(now, server_anchor, pending.state);

    let Ok(mut node) = banner_q.single_mut() else {
        return;
    };
    let Ok(mut text) = label_q.single_mut() else {
        return;
    };

    let (display_flex, label) = match mode {
        DisplayMode::Hidden => (false, String::new()),
        DisplayMode::Counting { seconds, shutdown } => (
            true,
            if shutdown {
                format!("Shutdown in {seconds}s")
            } else {
                format!("Logout in {seconds}s")
            },
        ),
        DisplayMode::LoggingOut { shutdown } => (
            true,
            if shutdown {
                "Shutting down…".to_string()
            } else {
                "Logging out…".to_string()
            },
        ),
        DisplayMode::Blocked { shutdown } => (
            true,
            if shutdown {
                "Shutdown blocked".to_string()
            } else {
                "Logout blocked".to_string()
            },
        ),
    };

    let want_display = if display_flex {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want_display {
        node.display = want_display;
    }
    if display_flex && **text != label {
        **text = label;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(secs: u16, shutdown: bool) -> LogoutCountdown {
        LogoutCountdown {
            seconds_remaining: secs,
            shutdown,
        }
    }

    fn anchored(secs: u16, shutdown: bool, at: f64) -> LogoutCountdownAnchor {
        LogoutCountdownAnchor {
            server_seconds: Some(secs),
            shutdown,
            anchor_secs: at,
            consumed: Some(tick(secs, shutdown)),
        }
    }

    #[test]
    fn the_box_takes_the_shared_chrome() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(spawn_logout_countdown).unwrap();
        assert_eq!(
            world
                .query_filtered::<(), (With<LogoutCountdownBanner>, With<PanelChrome>)>()
                .iter(&world)
                .count(),
            1
        );
        assert!(world
            .query::<&BorderColor>()
            .iter(&world)
            .all(|edge| *edge != BorderColor::all(theme::FRAME_EDGE)));
        assert!(world
            .query::<&BackgroundColor>()
            .iter(&world)
            .all(|fill| fill.0 != theme::FRAME_BG));
    }

    #[test]
    fn hidden_when_nothing_pending() {
        let mode = compute_display(100.0, None, LogoutRequestState::None);
        assert_eq!(mode, DisplayMode::Hidden);
    }

    /// Requirement 1: the banner must NOT start on the local request. While a
    /// tick is awaited (even well past where an old optimistic counter would
    /// have been counting) nothing displays; only the first server tick starts
    /// the countdown.
    #[test]
    fn awaiting_tick_shows_nothing_until_the_first_server_tick() {
        let pending = LogoutRequestState::AwaitingTick {
            requested_at: 0.0,
            shutdown: false,
        };

        assert_eq!(
            compute_display(10.0, None, pending),
            DisplayMode::Hidden,
            "10s after the request with no tick: still hidden"
        );

        // The first tick (para=30, leavegame.lua onEffectGain) starts it:
        // anchored at t=10.2 carrying 30, so at t=10.5 remaining = 29.7 -> 30.
        let server = Some((30u16, false, 10.2));
        assert_eq!(
            compute_display(10.5, server, LogoutRequestState::None),
            DisplayMode::Counting {
                seconds: 30,
                shutdown: false
            }
        );
    }

    #[test]
    fn server_wins_over_pending() {
        let server = Some((25u16, false, 100.0));
        let pending = LogoutRequestState::AwaitingTick {
            requested_at: 99.0,
            shutdown: false,
        };
        let mode = compute_display(100.5, server, pending);
        assert!(matches!(
            mode,
            DisplayMode::Counting {
                seconds: 24 | 25,
                shutdown: false
            }
        ));
    }

    #[test]
    fn blocked_displays_then_hides() {
        let blocked = LogoutRequestState::Blocked {
            entered_at: 0.0,
            shutdown: false,
        };

        assert_eq!(
            compute_display(2.0, None, blocked),
            DisplayMode::Blocked { shutdown: false }
        );

        assert_eq!(
            compute_display(BLOCKED_DISPLAY_SECS + 0.5, None, blocked),
            DisplayMode::Hidden
        );
    }

    #[test]
    fn shutdown_label_propagates() {
        let server = Some((25u16, true, 100.0));
        let mode = compute_display(100.0, server, LogoutRequestState::None);
        assert_eq!(
            mode,
            DisplayMode::Counting {
                seconds: 25,
                shutdown: true
            }
        );
    }

    /// Requirement 2: a tick within +-2s of the implied remaining keeps the
    /// running anchor (no visible jump), even when it arrives off-cadence.
    #[test]
    fn tick_within_tolerance_keeps_the_running_anchor() {
        let mut a = anchored(30, false, 0.0);
        assert_eq!(
            fold_tick(&mut a, Some(tick(25, false)), 6.0),
            TickFold::Held
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 0.0));

        assert_eq!(
            fold_tick(&mut a, Some(tick(20, false)), 11.0),
            TickFold::Held
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 0.0));

        let mode = compute_display(6.0, Some((30u16, false, 0.0)), LogoutRequestState::None);
        assert_eq!(
            mode,
            DisplayMode::Counting {
                seconds: 24,
                shutdown: false
            },
            "the late tick keeps the original anchor: reads 24, not 25"
        );
    }

    /// The snapshot holds a tick until the next 0x053 replaces it
    /// (leavegame.lua onEffectTick). Folding that held value frame after frame
    /// does not re-anchor, or the display would read 30, 29, 28, 30, 29, 28 as
    /// the implied remaining drifts past the tolerance.
    #[test]
    fn held_snapshot_value_never_reanchors() {
        let mut a = LogoutCountdownAnchor::default();
        assert_eq!(
            fold_tick(&mut a, Some(tick(30, false)), 0.0),
            TickFold::Anchored
        );
        for frame in 1..=300u32 {
            let now = frame as f64 / 60.0;
            assert_eq!(
                fold_tick(&mut a, Some(tick(30, false)), now),
                TickFold::Unchanged,
                "frame {frame}"
            );
            assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 0.0));
        }
        assert_eq!(
            compute_display(5.0, Some((30u16, false, 0.0)), LogoutRequestState::None),
            DisplayMode::Counting {
                seconds: 25,
                shutdown: false
            }
        );
    }

    /// A cleared snapshot drops the anchor, and the same value arriving again
    /// afterwards is a new observation.
    #[test]
    fn cleared_then_repeated_value_anchors_again() {
        let mut a = anchored(30, false, 0.0);
        assert_eq!(fold_tick(&mut a, None, 1.0), TickFold::Unchanged);
        assert_eq!(a.server_seconds, None);
        assert_eq!(
            fold_tick(&mut a, Some(tick(30, false)), 2.0),
            TickFold::Anchored
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 2.0));
    }

    /// A tick further than +-2s from the implied remaining is a fresh countdown
    /// (para=30 only ever comes from onEffectGain) and re-anchors.
    #[test]
    fn tick_beyond_tolerance_reanchors() {
        let mut a = anchored(15, false, 0.0);
        assert_eq!(
            fold_tick(&mut a, Some(tick(30, false)), 2.0),
            TickFold::Anchored
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 2.0));
    }

    /// The +-2s boundary itself: exactly 2 apart keeps the anchor (the rule is
    /// "within +-2 seconds").
    #[test]
    fn tick_exactly_at_tolerance_keeps_the_anchor() {
        let mut a = anchored(30, false, 0.0);
        assert_eq!(
            fold_tick(&mut a, Some(tick(24, false)), 4.0),
            TickFold::Held
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(30), 0.0));

        let mut a = anchored(30, false, 0.0);
        assert_eq!(
            fold_tick(&mut a, Some(tick(23, false)), 4.5),
            TickFold::Anchored
        );
        assert_eq!((a.server_seconds, a.anchor_secs), (Some(23), 4.5));
    }

    /// /shutdown during a /logout (or vice versa) re-powers the existing effect
    /// without restarting it: the tick stays within tolerance and only the kind
    /// flag flips.
    #[test]
    fn kind_switch_within_tolerance_refreshes_flag_without_reanchor() {
        let mut a = anchored(30, false, 0.0);
        assert_eq!(fold_tick(&mut a, Some(tick(25, true)), 5.0), TickFold::Held);
        assert!(a.shutdown);
        assert_eq!(a.anchor_secs, 0.0);

        let mode = compute_display(5.0, Some((30u16, true, 0.0)), LogoutRequestState::None);
        assert_eq!(
            mode,
            DisplayMode::Counting {
                seconds: 25,
                shutdown: true
            }
        );
    }

    /// The first tick after a request anchors whatever it carries.
    #[test]
    fn first_tick_always_anchors() {
        let mut a = LogoutCountdownAnchor::default();
        assert_eq!(
            fold_tick(&mut a, Some(tick(30, true)), 0.4),
            TickFold::Anchored
        );
        assert_eq!(
            (a.server_seconds, a.shutdown, a.anchor_secs),
            (Some(30), true, 0.4)
        );
    }
}

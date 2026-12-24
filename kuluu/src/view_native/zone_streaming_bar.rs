//! The top banner shown while a zone's data streams in over the visible world.
//!
//! It is a presenter of [`ZoneArrivalState`]: visible while the phase is Streaming. The
//! reference draws its help bar in the top row, with "Downloading data" centred between animated
//! dots and the "Help" caption on the top rule. The Network panel beside it takes its frame and
//! title (login golden `docs/trial-goldens/login-streaming-banner-implement-6da8-w20-20261211.json`,
//! zone-change golden `docs/trial-goldens/zone-arrival-gm-zone-100-implement-3b15-w1-20261212.json`).
//!
//! The same bar shows after the server refuses a zone line: the indicator briefly, then the
//! empty bar with its captions (stored frames `artifacts/zoneline-refusal-ref-20261130/`).
//!
//! The bar is a [`HelpRowSurface`] in the help bar's place. It yields to the menu help bar,
//! because a menu opened during streaming has not been observed in the reference.

use bevy::picking::Pickable;
use bevy::prelude::*;

use kuluu_render::hud::chrome::{panel_frame, HelpRowSurface, PanelChrome};
use kuluu_render::hud::downloading_indicator::{
    spawn_downloading_indicator, DownloadingIndicator, DownloadingIndicatorSet,
};
use kuluu_render::hud::layout::{HudPlace, HudRegion};
use kuluu_render::hud::menu_help_bar::{help_row_node, spawn_help_caption, MenuHelpBar};
use kuluu_render::hud::style::{self, theme};
use kuluu_render::snapshot::{EventLog, SceneState};
use kuluu_render::zone_arrival::ZoneArrivalState;
use kuluu_snapshot::ViewerEvent;

use super::AppPhase;

/// How long the bar stays after a zone-line refusal. Provisional: the exact time is not
/// measured. The reference frames only bound it, to at least 2.4 s and less than 5.9 s.
const REFUSAL_BAR_SECS: f32 = 3.0;

/// How long the refusal bar holds the downloading indicator before it is empty.
const REFUSAL_INDICATOR_SECS: f32 = 0.5;

/// The bar that a zone-line refusal opened, if it is still up.
#[derive(Resource, Debug, Default)]
struct RefusalBar {
    shown_secs: Option<f32>,
    zone_generation: u64,
}

#[derive(Component)]
pub(super) struct ZoneStreamingBarRoot;

pub struct ZoneStreamingBarPlugin;

impl Plugin for ZoneStreamingBarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RefusalBar>()
            .add_systems(
                OnEnter(AppPhase::InGame),
                (spawn_streaming_bar, clear_refusal_bar),
            )
            .add_systems(
                Update,
                (track_refusal_bar, update_streaming_bar)
                    .chain()
                    .before(DownloadingIndicatorSet)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

pub(super) fn spawn_streaming_bar(mut commands: Commands) {
    commands
        .spawn((
            super::InGameEntity,
            ZoneStreamingBarRoot,
            HelpRowSurface,
            kuluu_render::hud_hide::HudHideExempt,
            HudPlace::at(HudRegion::TopBar),
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..help_row_node()
            },
            panel_frame(PanelChrome::HELP_BAR),
            GlobalZIndex(style::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            spawn_downloading_indicator(
                bar,
                style::text_font(style::text_size::SMALL),
                theme::TEXT,
            );
            spawn_help_caption(bar);
        });
}

fn clear_refusal_bar(mut refusal: ResMut<RefusalBar>) {
    refusal.shown_secs = None;
}

fn track_refusal_bar(
    time: Res<Time>,
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut refusal: ResMut<RefusalBar>,
    mut last_seen: Local<u64>,
) {
    if let Some(shown) = refusal.shown_secs {
        let shown = shown + time.delta_secs();
        let same_zone = state.snapshot.zone_generation == refusal.zone_generation;
        refusal.shown_secs = (same_zone && shown < REFUSAL_BAR_SECS).then_some(shown);
    }
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let skip = events.recent.len() - new_count;
    for event in events.recent.iter().skip(skip) {
        match event {
            ViewerEvent::ZoneLineRefused => {
                refusal.shown_secs = Some(0.0);
                refusal.zone_generation = state.snapshot.zone_generation;
            }
            ViewerEvent::ZoneLineEntered { .. } | ViewerEvent::Disconnected { .. } => {
                refusal.shown_secs = None;
            }
            _ => {}
        }
    }
}

fn update_streaming_bar(
    state: Res<ZoneArrivalState>,
    refusal: Res<RefusalBar>,
    menu_help: Query<&Node, (With<MenuHelpBar>, Without<ZoneStreamingBarRoot>)>,
    mut root: Query<(Entity, &mut Node), With<ZoneStreamingBarRoot>>,
    mut indicators: Query<(&mut DownloadingIndicator, &ChildOf)>,
) {
    let streaming = state.is_streaming();
    let menu_help_shown = menu_help.iter().any(|node| node.display != Display::None);
    let want = if (streaming || refusal.shown_secs.is_some()) && !menu_help_shown {
        Display::Flex
    } else {
        Display::None
    };
    let indicator_done = !streaming
        && refusal
            .shown_secs
            .is_some_and(|shown| shown >= REFUSAL_INDICATOR_SECS);
    let opacity = if indicator_done { 0.0 } else { 1.0 };
    for (entity, mut node) in &mut root {
        if node.display != want {
            node.display = want;
        }
        for (mut indicator, parent) in &mut indicators {
            if parent.parent() == entity && indicator.opacity != opacity {
                indicator.opacity = opacity;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use kuluu_render::zone_arrival::ZoneArrivalPhase;
    use std::time::Duration;

    const TICK: Duration = Duration::from_millis(100);

    #[test]
    fn the_bar_takes_the_help_bar_chrome() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_streaming_bar);
        app.update();
        let world = app.world_mut();
        let mut bars =
            world.query_filtered::<(&PanelChrome, &BackgroundColor), With<ZoneStreamingBarRoot>>();
        let (chrome, fill) = bars.single(world).unwrap();
        assert!(!chrome.follows_help_bar);
        assert_eq!(fill.0, Color::NONE);
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(TICK))
            .init_resource::<ZoneArrivalState>()
            .init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<RefusalBar>()
            .add_systems(Startup, spawn_streaming_bar)
            .add_systems(Update, (track_refusal_bar, update_streaming_bar).chain());
        app
    }

    fn advance(app: &mut App, ticks: usize) {
        for _ in 0..ticks {
            app.update();
        }
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn indicator_opacity(app: &mut App) -> f32 {
        app.world_mut()
            .query::<&DownloadingIndicator>()
            .single(app.world())
            .unwrap()
            .opacity
    }

    fn bar_display(app: &mut App) -> Display {
        app.world_mut()
            .query_filtered::<&Node, With<ZoneStreamingBarRoot>>()
            .single(app.world())
            .unwrap()
            .display
    }

    #[test]
    fn the_bar_shows_only_while_streaming() {
        let mut app = app();
        app.update();
        assert_eq!(bar_display(&mut app), Display::None);
        for (phase, want) in [
            (ZoneArrivalPhase::Loading, Display::None),
            (ZoneArrivalPhase::Streaming, Display::Flex),
            (ZoneArrivalPhase::Ready, Display::None),
        ] {
            app.world_mut()
                .resource_mut::<ZoneArrivalState>()
                .publish(phase);
            app.update();
            assert_eq!(bar_display(&mut app), want, "{phase:?}");
        }
    }

    #[test]
    fn the_bar_yields_to_the_menu_help_bar() {
        let mut app = app();
        let help = app
            .world_mut()
            .spawn((
                MenuHelpBar,
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        app.update();
        assert_eq!(bar_display(&mut app), Display::Flex);
        app.world_mut().get_mut::<Node>(help).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(bar_display(&mut app), Display::None);
    }

    #[test]
    fn a_zone_line_refusal_shows_the_bar_for_its_time() {
        let mut app = app();
        app.update();
        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        assert_eq!(bar_display(&mut app), Display::Flex);
        advance(&mut app, 3);
        assert_eq!(indicator_opacity(&mut app), 1.0);
        advance(&mut app, 4);
        assert_eq!(indicator_opacity(&mut app), 0.0);
        advance(&mut app, 17);
        assert_eq!(bar_display(&mut app), Display::Flex, "at 2.4 s");
        advance(&mut app, 7);
        assert_eq!(bar_display(&mut app), Display::None, "after its time");
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        app.update();
        assert_eq!(indicator_opacity(&mut app), 1.0);
    }

    #[test]
    fn a_new_zone_line_or_zone_hides_the_refusal_bar() {
        let mut app = app();
        app.update();
        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        push(&mut app, ViewerEvent::ZoneLineEntered { line_id: 7 });
        app.update();
        assert_eq!(bar_display(&mut app), Display::None);

        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert_eq!(bar_display(&mut app), Display::None);
    }

    #[test]
    fn the_refusal_bar_yields_to_the_menu_help_bar() {
        let mut app = app();
        app.world_mut().spawn((MenuHelpBar, Node::default()));
        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        assert_eq!(bar_display(&mut app), Display::None);
    }
}

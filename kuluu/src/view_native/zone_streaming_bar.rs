//! The top banner shown while a zone's data streams in over the visible world.
//!
//! It is a presenter of [`ZoneArrivalState`]: visible while the phase is Streaming. The
//! reference draws its help bar in the top row, with "Downloading data" centred between animated
//! dots and the "Help" caption on the top rule. The Network panel beside it takes its frame and
//! title (login golden `docs/trial-goldens/login-streaming-banner-implement-6da8-w20-20261211.json`,
//! zone-change golden `docs/trial-goldens/zone-arrival-gm-zone-100-implement-3b15-w1-20261212.json`).
//!
//! The bar is a [`HelpRowSurface`] in the help bar's place. It yields to the menu help bar,
//! because a menu opened during streaming has not been observed in the reference.

use bevy::picking::Pickable;
use bevy::prelude::*;

use kuluu_render::hud::chrome::{HelpRowSurface, PanelChrome};
use kuluu_render::hud::layout::{HudPlace, HudRegion};
use kuluu_render::hud::menu_help_bar::{help_row_node, spawn_help_caption, MenuHelpBar};
use kuluu_render::hud::style::{self, theme};
use kuluu_render::zone_arrival::ZoneArrivalState;

use super::AppPhase;

const BANNER_TEXT: &str = "Downloading data";
const DOT_FRAMES: [&str; 4] = [" ", ". ", ". . ", ". . ."];
const DOT_PERIOD_SECS: f32 = 0.4;

#[derive(Component)]
pub(super) struct ZoneStreamingBarRoot;

#[derive(Component)]
struct ZoneStreamingBarLabel;

pub struct ZoneStreamingBarPlugin;

impl Plugin for ZoneStreamingBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppPhase::InGame), spawn_streaming_bar)
            .add_systems(
                Update,
                update_streaming_bar.run_if(in_state(AppPhase::InGame)),
            );
    }
}

fn spawn_streaming_bar(mut commands: Commands) {
    commands
        .spawn((
            super::InGameEntity,
            ZoneStreamingBarRoot,
            HelpRowSurface,
            kuluu_render::hud_hide::HudHideExempt,
            PanelChrome::HELP_BAR,
            HudPlace::at(HudRegion::TopBar),
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..help_row_node()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
            GlobalZIndex(style::WINDOW_Z),
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            bar.spawn((
                ZoneStreamingBarLabel,
                Text::new(label(0)),
                style::text_font(style::text_size::SMALL),
                TextColor(theme::TEXT),
                Pickable::IGNORE,
            ));
            spawn_help_caption(bar);
        });
}

fn label(frame: usize) -> String {
    let dots = DOT_FRAMES[frame % DOT_FRAMES.len()];
    format!("{dots} {BANNER_TEXT} {dots}")
}

fn update_streaming_bar(
    time: Res<Time>,
    state: Res<ZoneArrivalState>,
    mut elapsed: Local<f32>,
    menu_help: Query<&Node, (With<MenuHelpBar>, Without<ZoneStreamingBarRoot>)>,
    mut root: Query<&mut Node, With<ZoneStreamingBarRoot>>,
    mut text: Query<&mut Text, With<ZoneStreamingBarLabel>>,
) {
    let streaming = state.is_streaming();
    let menu_help_shown = menu_help.iter().any(|node| node.display != Display::None);
    if !streaming {
        *elapsed = 0.0;
    } else {
        *elapsed += time.delta_secs();
    }
    let want = if streaming && !menu_help_shown {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root {
        if node.display != want {
            node.display = want;
        }
    }
    if streaming {
        let frame = (*elapsed / DOT_PERIOD_SECS) as usize;
        for mut text in &mut text {
            let next = label(frame);
            if **text != next {
                **text = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::zone_arrival::ZoneArrivalPhase;

    fn bar_display(app: &mut App) -> Display {
        app.world_mut()
            .query_filtered::<&Node, With<ZoneStreamingBarRoot>>()
            .single(app.world())
            .unwrap()
            .display
    }

    #[test]
    fn the_bar_shows_only_while_streaming() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ZoneArrivalState>()
            .add_systems(Startup, spawn_streaming_bar)
            .add_systems(Update, update_streaming_bar);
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
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<ZoneArrivalState>()
            .add_systems(Startup, spawn_streaming_bar)
            .add_systems(Update, update_streaming_bar);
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
    fn the_label_puts_the_text_between_dots() {
        assert_eq!(label(0), "  Downloading data  ");
        assert_eq!(label(3), ". . . Downloading data . . .");
    }
}

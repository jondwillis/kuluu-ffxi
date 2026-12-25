//! The empty bar over a party member pick. It holds, then fades out with the
//! frames that follow the help bar, and does not return during that pick. A
//! cursor move during the hold starts the fade at once
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::{update_menu_help_bar, MenuHelpContentSet, MenuHelpNameBox, MenuHelpTextBox};
use crate::hud::chrome::{
    apply_panel_chrome, fade_paint, hold_fade_alpha, ChromeLayer, FadePaint, PanelChrome, TitleRow,
};
use kuluu_render_ui::input_mode::InputMode;

/// Seconds from entering the pick to the start of the fade.
const HOLD_SECS: f32 = 3.17;
const FADE_SECS: f32 = 0.3;

#[derive(Clone, Copy)]
struct PickClock {
    row: usize,
    elapsed: f32,
    fade_from: f32,
}

#[derive(Resource, Default)]
pub struct PickBarFade(Option<PickClock>);

impl PickBarFade {
    /// `row` is the cursor row of the open pick, `None` while no pick is open.
    fn advance(&mut self, row: Option<usize>, delta: f32) {
        let Some(row) = row else {
            self.0 = None;
            return;
        };
        let Some(clock) = self.0.as_mut() else {
            self.0 = Some(PickClock {
                row,
                elapsed: 0.0,
                fade_from: HOLD_SECS,
            });
            return;
        };
        clock.elapsed += delta;
        if clock.row != row {
            clock.row = row;
            clock.fade_from = clock.fade_from.min(clock.elapsed);
        }
    }

    fn alpha(&self) -> f32 {
        self.0.map_or(1.0, |clock| {
            hold_fade_alpha(clock.elapsed, clock.fade_from, FADE_SECS)
        })
    }

    pub fn gone(&self) -> bool {
        self.alpha() <= 0.0
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<PickBarFade>().add_systems(
        Update,
        (
            advance_pick_fade.before(update_menu_help_bar),
            paint_pick_fade
                .after(advance_pick_fade)
                .after(MenuHelpContentSet)
                .after(apply_panel_chrome),
        ),
    );
}

fn advance_pick_fade(time: Res<Time<Real>>, mode: Res<InputMode>, mut fade: ResMut<PickBarFade>) {
    let row = match &*mode {
        InputMode::Menu(stack) => stack.party_pick.as_ref().map(|pick| pick.row),
        _ => None,
    };
    fade.advance(row, time.delta_secs());
}

/// The surfaces that fade: the bar's two boxes, and the frame and title of
/// each panel that follows the help bar; that panel's own content stays.
#[derive(SystemParam)]
struct FadingSurfaces<'w, 's> {
    boxes: Query<'w, 's, Entity, Or<(With<MenuHelpNameBox>, With<MenuHelpTextBox>)>>,
    panels: Query<'w, 's, (&'static PanelChrome, &'static Children)>,
    frames: Query<'w, 's, (), Or<(With<ChromeLayer>, With<TitleRow>)>>,
    children: Query<'w, 's, &'static Children>,
}

impl FadingSurfaces<'_, '_> {
    fn nodes(&self) -> Vec<Entity> {
        let followers = self
            .panels
            .iter()
            .filter(|(chrome, _)| chrome.follows_help_bar)
            .flat_map(|(_, parts)| parts.iter())
            .filter(|part| self.frames.contains(*part));
        self.boxes
            .iter()
            .chain(followers)
            .flat_map(|root| std::iter::once(root).chain(self.children.iter_descendants(root)))
            .collect()
    }
}

fn paint_pick_fade(
    mut commands: Commands,
    fade: Res<PickBarFade>,
    mut dimmed: Local<bool>,
    surfaces: FadingSurfaces,
    mut paints: Query<FadePaint>,
) {
    let alpha = fade.alpha();
    if alpha >= 1.0 && !*dimmed {
        return;
    }
    *dimmed = alpha < 1.0;
    fade_paint(&mut commands, surfaces.nodes(), &mut paints, alpha);
}

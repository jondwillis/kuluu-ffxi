//! The empty bar over a party member pick and over the full-screen log. It
//! holds, then fades out with the frames that follow the help bar, and does not
//! return while the same view stays open. In the pick, a cursor move during the
//! hold starts the fade at once
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).
//! In the log it does not, and closing the Link menu over the log starts the
//! fade at once
//! (docs/full-log-empty-bar-fade-paired-implement-2d89-20261229.json).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::{update_menu_help_bar, MenuHelpContentSet, MenuHelpNameBox, MenuHelpTextBox};
use crate::hud::chrome::{
    apply_panel_chrome, fade_paint, hold_fade_alpha, ChromeLayer, FadePaint, PanelChrome, TitleRow,
};
use crate::hud::link_menu;
use crate::hud::log_view::LogViewMode;
use kuluu_render_ui::input_mode::InputMode;

/// Seconds from opening the view to the start of the fade.
const HOLD_SECS: f32 = 3.05;
const FADE_SECS: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyView {
    PartyPick { row: usize },
    FullLog { link_menu: bool },
}

impl EmptyView {
    /// The view that `mode` opens with an empty bar. The Link menu over the log
    /// has help of its own, and the log's clock runs on under it.
    fn of(mode: &InputMode) -> Option<Self> {
        if LogViewMode::of(mode) == LogViewMode::FullScreen {
            let link_menu = link_menu::open_row(mode).is_some();
            return Some(Self::FullLog { link_menu });
        }
        match mode {
            InputMode::Menu(stack) => stack
                .party_pick
                .as_ref()
                .map(|pick| Self::PartyPick { row: pick.row }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct EmptyClock {
    view: EmptyView,
    elapsed: f32,
    fade_from: f32,
}

#[derive(Resource, Default)]
pub struct EmptyBarFade(Option<EmptyClock>);

impl EmptyBarFade {
    fn advance(&mut self, view: Option<EmptyView>, delta: f32) {
        let Some(view) = view else {
            self.0 = None;
            return;
        };
        let same_kind = |clock: &&mut EmptyClock| {
            std::mem::discriminant(&clock.view) == std::mem::discriminant(&view)
        };
        let Some(clock) = self.0.as_mut().filter(same_kind) else {
            self.0 = Some(EmptyClock {
                view,
                elapsed: 0.0,
                fade_from: HOLD_SECS,
            });
            return;
        };
        clock.elapsed += delta;
        if clock.view == view {
            return;
        }
        clock.view = view;
        match view {
            EmptyView::PartyPick { .. } => clock.fade_from = clock.fade_from.min(clock.elapsed),
            // A close before the first hold ends is not observed (unverified);
            // it takes the same rule.
            EmptyView::FullLog { link_menu: false } => clock.fade_from = clock.elapsed,
            EmptyView::FullLog { link_menu: true } => {}
        }
    }

    fn alpha(&self) -> f32 {
        match self.0 {
            None
            | Some(EmptyClock {
                view: EmptyView::FullLog { link_menu: true },
                ..
            }) => 1.0,
            Some(clock) => hold_fade_alpha(clock.elapsed, clock.fade_from, FADE_SECS),
        }
    }

    pub fn gone(&self) -> bool {
        self.alpha() <= 0.0
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<EmptyBarFade>().add_systems(
        Update,
        (
            advance_empty_fade.before(update_menu_help_bar),
            paint_empty_fade
                .after(advance_empty_fade)
                .after(MenuHelpContentSet)
                .after(apply_panel_chrome),
        ),
    );
}

fn advance_empty_fade(time: Res<Time<Real>>, mode: Res<InputMode>, mut fade: ResMut<EmptyBarFade>) {
    fade.advance(EmptyView::of(&mode), time.delta_secs());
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

fn paint_empty_fade(
    mut commands: Commands,
    fade: Res<EmptyBarFade>,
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

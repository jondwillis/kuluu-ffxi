//! The empty bar over a party member pick, over the full-screen log, and after
//! a menu closes to the world. It holds, then fades out with the frames that
//! follow the help bar, and does not return while the same view stays open.
//! In the pick, a cursor move during the hold starts the fade at once
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).
//! In the log it does not, and the help of the Link menu over the log stops the
//! clock until that menu closes
//! (docs/full-log-empty-bar-fade-paired-implement-2d89-20261229.json).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::{
    update_menu_help_bar, MenuHelpBar, MenuHelpContentSet, MenuHelpNameBox, MenuHelpTextBox,
};
use crate::hud::chrome::{
    apply_panel_chrome, fade_paint, hold_fade_alpha, ChromeLayer, FadePaint, PanelChrome, TitleRow,
};
use crate::hud::link_menu;
use crate::hud::log_view::LogViewMode;
use kuluu_render_ui::input_mode::InputMode;

/// Seconds the bar stands empty before the fade.
const HOLD_SECS: f32 = 3.05;
const FADE_SECS: f32 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyView {
    PartyPick {
        row: usize,
    },
    FullLog {
        link_menu: bool,
    },
    /// The world, just after a menu with a bar closed.
    LeftMenu,
}

impl EmptyView {
    /// The view that `mode` opens with an empty bar.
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
        if view != (EmptyView::FullLog { link_menu: true }) {
            clock.elapsed += delta;
        }
        if clock.view != view && matches!(view, EmptyView::PartyPick { .. }) {
            clock.fade_from = clock.fade_from.min(clock.elapsed);
        }
        clock.view = view;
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

    fn left_menu(&self) -> bool {
        matches!(
            self.0,
            Some(EmptyClock {
                view: EmptyView::LeftMenu,
                ..
            })
        )
    }

    /// Whether the empty bar of a closed menu still stands over the world.
    pub fn stands_after_menu(&self) -> bool {
        self.left_menu() && !self.gone()
    }

    /// Ends the hold after a menu, because the bar has a line to show again.
    pub fn end_after_menu(&mut self) {
        if self.left_menu() {
            self.0 = None;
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

fn advance_empty_fade(
    time: Res<Time<Real>>,
    mode: Res<InputMode>,
    bar: Query<&Node, With<MenuHelpBar>>,
    mut in_menu: Local<bool>,
    mut fade: ResMut<EmptyBarFade>,
) {
    let was_in_menu = std::mem::replace(
        &mut *in_menu,
        matches!(*mode, InputMode::Menu(_) | InputMode::PassiveCursor(_)),
    );
    let left_menu = || {
        let closed = was_in_menu && bar.iter().any(|node| node.display != Display::None);
        (matches!(*mode, InputMode::World) && (closed || fade.left_menu()))
            .then_some(EmptyView::LeftMenu)
    };
    let view = EmptyView::of(&mode).or_else(left_menu);
    fade.advance(view, time.delta_secs());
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

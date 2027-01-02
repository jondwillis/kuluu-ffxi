//! The bar while it has no text: under a question, over a party member pick, over
//! the full-screen log, and after a menu closes to the world. It holds, then fades
//! out with the frames that follow the help bar, and does not return while the same
//! view stays open.
//! It fades back in when that view ends.
//! In the pick, a cursor move during the hold starts the fade at once
//! (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json).
//! In the log it does not, and the help of the Link menu over the log stops the
//! clock until that menu closes
//! (docs/full-log-empty-bar-fade-paired-implement-2d89-20261229.json).
//! After an event map it holds through the event's next line
//! (docs/event-map-close-paired-implement-2d89-20261229.json).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::{
    update_menu_help_bar, HelpSources, MenuHelpBar, MenuHelpContentSet, MenuHelpNameBox,
    MenuHelpTextBox,
};
use crate::hud::chrome::{
    apply_panel_chrome, fade_paint, hold_fade_alpha, ChromeLayer, FadePaint, PanelChrome, TitleRow,
};
use crate::hud::link_menu;
use crate::hud::log_view::LogViewMode;
use kuluu_render_ui::input_mode::InputMode;

/// Seconds the bar stands empty before the fade: 180 sixtieths
/// (docs/charts/hud-animation-timing.md#empty-help-bar).
const HOLD_SECS: f32 = 3.0;
/// The fade out, and the fade back in when the bar has a line again: 20 sixtieths each.
const FADE_SECS: f32 = 20.0 / 60.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyView {
    PartyPick {
        row: usize,
    },
    FullLog {
        link_menu: bool,
    },
    /// The world or an event line, just after a menu with a bar closed. An event map
    /// counts as closed when its close starts.
    LeftMenu,
    /// Any other view whose bar has no text, such as a side-by-side question.
    Blank,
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
pub struct EmptyBarFade {
    clock: Option<EmptyClock>,
    /// Seconds into the fade back in, after a view whose bar had faded.
    returning: Option<f32>,
    /// Whether a menu was open, and whether the bar was shown, at the last advance.
    /// A key handler can close that menu later in the same frame, before the bar updates.
    in_menu: bool,
    bar_shown: bool,
    /// Whether the last content of the bar had no text.
    blank: bool,
}

impl EmptyBarFade {
    fn advance(&mut self, view: Option<EmptyView>, delta: f32) {
        let Some(view) = view else {
            if self.clock.is_some() {
                self.end_view();
            } else {
                self.returning = self
                    .returning
                    .map(|elapsed| elapsed + delta)
                    .filter(|elapsed| *elapsed < FADE_SECS);
            }
            return;
        };
        let same_kind = |clock: &&mut EmptyClock| {
            // A bar that stays blank keeps its clock. The flag is from the last frame, so a
            // line that this frame brings still finds the level to come back from.
            view == EmptyView::Blank
                || (clock.view, view) == (EmptyView::Blank, EmptyView::LeftMenu)
                || std::mem::discriminant(&clock.view) == std::mem::discriminant(&view)
        };
        let Some(clock) = self.clock.as_mut().filter(same_kind) else {
            self.returning = None;
            self.clock = Some(EmptyClock {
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

    /// Leaves the empty view. A bar that had started to fade comes back from its level.
    fn end_view(&mut self) {
        let alpha = self.alpha();
        self.returning = (alpha < 1.0).then_some(alpha * FADE_SECS);
        self.clock = None;
    }

    fn alpha(&self) -> f32 {
        match self.clock {
            None => self.returning.map_or(1.0, |elapsed| elapsed / FADE_SECS),
            Some(EmptyClock {
                view: EmptyView::FullLog { link_menu: true },
                ..
            }) => 1.0,
            Some(clock) => hold_fade_alpha(clock.elapsed, clock.fade_from, FADE_SECS),
        }
    }

    fn left_menu(&self) -> bool {
        matches!(
            self.clock,
            Some(EmptyClock {
                view: EmptyView::LeftMenu,
                ..
            })
        )
    }

    /// Whether the empty bar of a closed menu still stands.
    pub fn holds_after_menu(&self) -> bool {
        self.left_menu() && !self.gone()
    }

    /// [`Self::holds_after_menu`] over the world, from the frame that closes the menu.
    pub fn stands_over_world(&self) -> bool {
        self.in_menu && self.bar_shown || self.holds_after_menu()
    }

    /// Takes whether the bar stands blank, or `None` when the view has no bar. Text ends the hold
    /// after a menu and the clock of a blank bar.
    pub fn set_blank(&mut self, blank: Option<bool>) {
        self.blank = blank == Some(true);
        let clock = self.clock.as_ref().map(|clock| clock.view);
        if blank == Some(false) && matches!(clock, Some(EmptyView::LeftMenu | EmptyView::Blank)) {
            self.end_view();
        }
    }

    /// Whether a blank bar outside the other empty views has faded out.
    pub fn blank_gone(&self) -> bool {
        let blank = self
            .clock
            .as_ref()
            .is_some_and(|clock| clock.view == EmptyView::Blank);
        blank && self.gone()
    }

    pub fn gone(&self) -> bool {
        self.clock.is_some() && self.alpha() <= 0.0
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

pub(super) fn advance_empty_fade(
    time: Res<Time<Real>>,
    mode: Res<InputMode>,
    bar: Query<&Node, With<MenuHelpBar>>,
    sources: HelpSources,
    mut fade: ResMut<EmptyBarFade>,
) {
    let in_menu = matches!(*mode, InputMode::Menu(_) | InputMode::PassiveCursor(_));
    let bar_shown = bar.iter().any(|node| node.display != Display::None);
    fade.bar_shown = bar_shown;
    let closed = std::mem::replace(&mut fade.in_menu, in_menu) && bar_shown;
    let left_menu = || {
        let stands = match *mode {
            InputMode::World => closed || fade.left_menu(),
            InputMode::Dialog(_) => fade.left_menu(),
            _ => sources.map_closing(),
        };
        stands.then_some(EmptyView::LeftMenu)
    };
    let view = EmptyView::of(&mode)
        .or_else(left_menu)
        .or_else(|| fade.blank.then_some(EmptyView::Blank));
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

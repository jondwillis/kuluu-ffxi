use bevy::app::PropagateOver;
use bevy::ecs::hierarchy::ChildOf;
use bevy::ecs::system::SystemParam;
use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::ui::{
    Checked, ComputedNode, InteractionDisabled, Overflow, ScrollPosition, UiGlobalTransform,
};
use bevy::ui_widgets::{
    Activate, Button, Checkbox, ControlOrientation, Scrollbar, ScrollbarThumb, ValueChange,
};
use bevy::window::PrimaryWindow;
use kuluu_render::hud::style::theme;
use kuluu_render::input_hints::HintText;

use crate::view_native::gamepad_input::{LauncherNav, NavDir, PageDir};
use crate::view_native::widgets::text_field::{
    text_field, TextEntryActive, TextField, TextFieldSubmitted,
};
use crate::view_native::widgets::{TextFieldDisplay, TextFieldProps};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::system::EntityCommands;

use super::lobby::LobbyPromptOpen;
use super::{LauncherState, ServerInfo};

#[derive(Clone)]
#[allow(dead_code)]
pub(super) enum Crumb {
    Server,

    Sign(Option<String>),

    Characters,

    Other(String),
}

impl Crumb {
    fn label(&self) -> String {
        match self {
            Crumb::Server => "Servers".to_string(),
            Crumb::Sign(Some(u)) => format!("Sign in: {u}"),
            Crumb::Sign(None) => "Sign in".to_string(),
            Crumb::Characters => "Characters".to_string(),
            Crumb::Other(s) => s.clone(),
        }
    }

    fn target(&self) -> Option<LauncherState> {
        match self {
            Crumb::Server => Some(LauncherState::ServerSelect),
            Crumb::Sign(_) => Some(LauncherState::Login),
            Crumb::Characters => Some(LauncherState::CharList),
            Crumb::Other(_) => None,
        }
    }
}

/// Marker for the widget that should receive initial keyboard focus when its
/// screen is shown (see [`focus_default_target_system`]). The blue focus
/// outline starts here instead of nowhere, so Enter activates it immediately.
#[derive(Component)]
pub(super) struct DefaultFocusTarget;

pub(super) const PANEL_BG: Color = Color::srgba(0.04, 0.04, 0.05, 0.85);
pub(super) const PANEL_BORDER_COLOR: Color = Color::srgb(0.20, 0.20, 0.24);

const PANEL_ROW_GAP: f32 = 12.0;
const PANEL_PADDING: f32 = 24.0;
const PANEL_BORDER: f32 = 1.0;
const PANEL_RADIUS: f32 = 6.0;
const SCREEN_EDGE_PADDING: f32 = 16.0;

fn panel_layout(width_px: f32) -> Node {
    Node {
        width: Val::Px(width_px),
        max_width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        justify_content: JustifyContent::FlexStart,
        row_gap: Val::Px(PANEL_ROW_GAP),
        padding: UiRect::all(Val::Px(PANEL_PADDING)),
        border: UiRect::all(Val::Px(PANEL_BORDER)),
        border_radius: BorderRadius::all(Val::Px(PANEL_RADIUS)),
        ..default()
    }
}

fn panel_bundle(node: Node) -> impl Bundle {
    (
        node,
        BackgroundColor(PANEL_BG),
        BorderColor::all(PANEL_BORDER_COLOR),
        TabGroup::default(),
    )
}

/// Width of the panel scrollbar. Wide enough to hit with a trackpad cursor.
const PANEL_SCROLLBAR_WIDTH: f32 = 12.0;
/// Shortest the thumb shrinks to, so it stays grabbable on a long body.
const PANEL_SCROLLBAR_MIN_THUMB: f32 = 36.0;
pub(super) const SCROLLBAR_TRACK_COLOR: Color = Color::srgba(1.0, 1.0, 1.0, 0.06);
pub(super) const SCROLLBAR_THUMB_COLOR: Color = Color::srgba(0.62, 0.62, 0.68, 0.9);

/// The scrollbar track of a [`spawn_panel`] body. Holds the scrolled node so
/// [`update_panel_scrollbar_visibility`] can hide the track when the body fits.
#[derive(Component)]
pub(super) struct PanelScrollTrack(Entity);

/// Spawns a panel capped to the window, with `body` in a column that scrolls
/// when it is taller than the window. Without the cap a short window pushes
/// rows and buttons past the screen edge with no way to reach them.
///
/// Every input device has a route to the hidden rows. A pointer without a
/// wheel, such as the Steam Deck trackpad, drags the visible scrollbar. The
/// wheel, shoulder-button paging, and focus-into-view all drive the same
/// [`ScrollRegion`]. A screen that pins a title or buttons uses
/// [`panel_node_capped`] with [`spawn_scroll_area`] for its middle.
pub(super) fn spawn_panel(
    parent: &mut ChildSpawnerCommands,
    width_px: f32,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let layout = panel_layout(width_px);
    let shell = Node {
        max_height: Val::Percent(100.0),
        // The shell is not a scroll container, so its automatic minimum height
        // is its content height and it would never shrink below the body.
        min_height: Val::ZERO,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Stretch,
        column_gap: px(PANEL_ROW_GAP),
        row_gap: Val::ZERO,
        ..layout.clone()
    };
    let column = Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        row_gap: layout.row_gap,
        ..default()
    };
    parent.spawn(panel_bundle(shell)).with_children(|shell| {
        spawn_scroll_column(shell, column, body);
    });
}

/// A fixed panel that does not scroll, for a short progress or notice body.
pub(super) fn spawn_static_panel(
    parent: &mut ChildSpawnerCommands,
    width_px: f32,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let layout = panel_layout(width_px);
    let shell = Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        ..layout
    };
    parent.spawn(panel_bundle(shell)).with_children(body);
}

/// A scrolling region with a visible scrollbar beside it. `wrapper` positions
/// the pair inside its parent. A caller sets `max_height` there. A caller that
/// wants the area to take only the parent's leftover height sets
/// `min_height: 0`, which lets it shrink below its content so the rows scroll
/// instead of pushing siblings off screen. A caller inside another scrolling
/// column sets `flex_shrink: 0`, or the outer column squeezes it to nothing.
/// `column` lays out the scrolled rows.
pub(super) fn spawn_scroll_area(
    parent: &mut ChildSpawnerCommands,
    wrapper: Node,
    column: Node,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Stretch,
            column_gap: px(PANEL_ROW_GAP),
            ..wrapper
        })
        .with_children(|wrapper| spawn_scroll_column(wrapper, column, body));
}

fn spawn_scroll_column(
    parent: &mut ChildSpawnerCommands,
    column: Node,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let list = parent
        .spawn((
            Node {
                flex_grow: 1.0,
                // Without these a column keeps its content size and never scrolls.
                min_width: Val::ZERO,
                min_height: Val::ZERO,
                overflow: Overflow::scroll_y(),
                ..column
            },
            ScrollPosition::default(),
            ScrollRegion,
        ))
        .with_children(body)
        .id();
    parent
        .spawn((
            PanelScrollTrack(list),
            Scrollbar::new(
                list,
                ControlOrientation::Vertical,
                PANEL_SCROLLBAR_MIN_THUMB,
            ),
            Node {
                width: px(PANEL_SCROLLBAR_WIDTH),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                border_radius: BorderRadius::all(px(PANEL_SCROLLBAR_WIDTH / 2.0)),
                ..default()
            },
            BackgroundColor(SCROLLBAR_TRACK_COLOR),
        ))
        .with_children(|track| {
            track.spawn((
                ScrollbarThumb {
                    border_radius: BorderRadius::all(px(PANEL_SCROLLBAR_WIDTH / 2.0)),
                    border: UiRect::DEFAULT,
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                BackgroundColor(SCROLLBAR_THUMB_COLOR),
            ));
        });
}

/// Hides a panel's scrollbar while its body fits, so a full-height thumb never
/// implies scrolling that is not there.
pub(super) fn update_panel_scrollbar_visibility(
    lists: Query<&ComputedNode, With<ScrollRegion>>,
    mut tracks: Query<(&PanelScrollTrack, &mut Node)>,
) {
    for (track, mut node) in tracks.iter_mut() {
        let Ok(list) = lists.get(track.0) else {
            continue;
        };
        let want = if list.content_size.y > list.size.y + 0.5 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
}

/// A panel capped to `max_height` so a body taller than the
/// window scrolls inside the panel instead of spilling off screen. The caller
/// gives one child `flex_grow: 1` + `min_height: 0` + `Overflow::scroll_y()` to
/// be the scroll region; the panel's other children stay pinned.
pub(super) fn panel_node_capped(width_px: f32, max_height: Val) -> impl Bundle {
    panel_bundle(Node {
        max_height,
        // The panel is a flex item; its automatic minimum height would keep it
        // at its content height instead of shrinking to the window.
        min_height: Val::ZERO,
        ..panel_layout(width_px)
    })
}

pub(super) fn screen_root() -> impl Bundle {
    screen_root_node()
}

fn screen_root_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        // The root is a flex item whose automatic minimum size is its content.
        // Without this a tall screen grows past the window instead of letting
        // its panel shrink and scroll.
        min_width: Val::ZERO,
        min_height: Val::ZERO,
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        padding: UiRect::new(
            Val::Px(SCREEN_EDGE_PADDING),
            Val::Px(SCREEN_EDGE_PADDING),
            Val::Px(SCREEN_EDGE_PADDING),
            Val::Px(SCREEN_EDGE_PADDING + super::footer::FOOTER_RESERVED_PX),
        ),
        ..default()
    }
}

pub(super) fn title(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: 22.0.into(),
            ..default()
        },
        TextColor(crate::view_native::widgets::ACCENT_CYAN),
        ThemedText,
    )
}

/// The hint of a form screen: `keyboard`, or a pad sentence that ends with `pad_cancel`.
pub(super) fn form_hint(keyboard: &'static str, pad_cancel: &'static str) -> impl Bundle {
    let text = HintText::LauncherForm {
        keyboard,
        pad_cancel,
    };
    (text, hint(text.fixed()))
}

pub(super) fn hint(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: 12.0.into(),
            ..default()
        },
        TextColor(Color::srgb(0.6, 0.6, 0.65)),
        ThemedText,
    )
}

#[derive(Component, Clone, Default)]
pub(super) struct ServerChipLabel;

pub(super) fn spawn_breadcrumb(
    parent: &mut ChildSpawnerCommands,
    server: &ServerInfo,
    crumbs: &[Crumb],
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            max_width: Val::Percent(100.0),
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
            margin: UiRect::bottom(Val::Px(12.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(4.0)),
            ..default()
        })
        .insert((
            BackgroundColor(PANEL_BG),
            BorderColor::all(PANEL_BORDER_COLOR),
        ))
        .with_children(|chip| {
            let server_label = format!("Server: {}", server.display_label());
            chip.spawn_empty()
                .apply_scene(bsn! {
                    @FeathersButton {
                        @caption: bsn! {
                            Text::new(server_label)
                            ThemedText
                            ServerChipLabel
                        },
                    }
                    Node { flex_grow: 1.0 }
                    InheritableFont { font: {Handle::<Font>::default()} }
                })
                .observe(
                    |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                        next.set(LauncherState::ServerSelect);
                    },
                );

            let Some((_current, trail)) = crumbs.split_last() else {
                return;
            };
            for crumb in trail {
                chip.spawn((
                    Text::new(">"),
                    TextFont {
                        font_size: 14.0.into(),
                        ..default()
                    },
                    TextColor(Color::srgb(0.55, 0.55, 0.60)),
                    ThemedText,
                ));
                let label = crumb.label();
                if let Some(target) = crumb.target() {
                    chip.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: ButtonVariant::Normal,
                                @caption: bsn! {
                                    Text::new(label)
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .observe(
                            move |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(target.clone());
                            },
                        );
                } else {
                    chip.spawn((
                        Text::new(label),
                        TextFont {
                            font_size: 14.0.into(),
                            ..default()
                        },
                        TextColor(Color::srgb(0.85, 0.85, 0.90)),
                        ThemedText,
                    ));
                }
            }
        });
}

pub(super) fn update_server_chips(
    server: Res<ServerInfo>,
    mut q: Query<&mut Text, With<ServerChipLabel>>,
) {
    if !server.is_changed() {
        return;
    }
    let want = format!("Server: {}", server.display_label());
    for mut t in q.iter_mut() {
        if t.0 != want {
            t.0 = want.clone();
        }
    }
}

pub(super) fn row() -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(8.0),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// Visually attaches a value button and its companion action (e.g. an `x`
/// remove button) into one bordered unit, and refuses to shrink so a wrapping
/// parent moves the whole chip to the next line instead of squishing it.
pub(super) fn chip_group() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(2.0),
            padding: UiRect::all(Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            border_radius: BorderRadius::all(Val::Px(PANEL_RADIUS)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::srgb(0.28, 0.28, 0.33)),
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.04)),
    )
}

/// Marks a `ScrollPosition` node whose wheel scrolling is handled by
/// [`scroll_region_wheel_system`].
#[derive(Component)]
pub(super) struct ScrollRegion;

const SCROLL_LINE_PX: f32 = 28.0;

/// Scroll any visible [`ScrollRegion`] with the mouse wheel, clamped to its
/// content so it never over- or under-scrolls. Bevy clamps the *rendered*
/// offset but not the [`ScrollPosition`] component, so we clamp it here
/// against [`ComputedNode`].
pub(super) fn scroll_region_wheel_system(
    mut wheel: MessageReader<MouseWheel>,
    mut regions: Query<(&mut ScrollPosition, &ComputedNode), With<ScrollRegion>>,
) {
    let mut delta = 0.0;
    for ev in wheel.read() {
        delta += match ev.unit {
            MouseScrollUnit::Line => ev.y * SCROLL_LINE_PX,
            MouseScrollUnit::Pixel => ev.y,
        };
    }
    if delta == 0.0 {
        return;
    }
    for (mut scroll, node) in regions.iter_mut() {
        let max = node_max_scroll_y(node);
        scroll.0.y = (scroll.0.y - delta).clamp(0.0, max);
    }
}

fn max_scroll_y(content_y: f32, size_y: f32, scrollbar_y: f32, inverse_scale: f32) -> f32 {
    (content_y - size_y + scrollbar_y).max(0.0) * inverse_scale
}

fn node_max_scroll_y(node: &ComputedNode) -> f32 {
    max_scroll_y(
        node.content_size.y,
        node.size.y,
        node.scrollbar_size.y,
        node.inverse_scale_factor,
    )
}

/// The fraction of the incoming page that repeats the outgoing view, so the
/// reader keeps an anchor row.
const PAGE_SCROLL_OVERLAP_FRACTION: f32 = 0.15;

fn paged_scroll_y(current: f32, viewport_y: f32, page: PageDir, max: f32) -> f32 {
    let step = viewport_y * (1.0 - PAGE_SCROLL_OVERLAP_FRACTION);
    let next = match page {
        PageDir::Prev => current - step,
        PageDir::Next => current + step,
    };
    next.clamp(0.0, max)
}

/// Perpendicular misalignment is heavily penalized, so a directional move
/// prefers the widget actually in line with the current one.
pub(super) const SPATIAL_CROSS_PENALTY: f32 = 2.5;
/// Slack so a candidate sharing a row (within sub-pixel rounding) is not
/// counted as being ahead along the movement axis.
const SPATIAL_FORWARD_EPSILON: f32 = 0.25;

/// A node this small is either laid out to nothing or not laid out yet.
/// `graphics` collapses whole sections with `Display::None` while their
/// button children keep their `TabIndex`, so size is what separates a
/// reachable widget from a hidden one.
const MIN_FOCUSABLE_PX: f32 = 1.0;

pub(super) fn is_pad_focusable(size: Vec2, inherited_visible: bool) -> bool {
    inherited_visible && size.x >= MIN_FOCUSABLE_PX && size.y >= MIN_FOCUSABLE_PX
}

/// The first pad nudge on a screen whose ring is still hidden should show
/// where focus already is rather than move it out from under the player.
pub(super) fn move_reveals_only(ring_visible: bool, has_focus: bool) -> bool {
    has_focus && !ring_visible
}

/// A widget's center in screen space. `UiGlobalTransform` translation is
/// already the node's center, and `ComputedNode::size` is its full extent, so
/// [`pick_directional`] takes the half-size directly beside it.
pub(super) fn widget_center(transform: &UiGlobalTransform) -> Vec2 {
    transform.affine().translation
}

/// Nearest tabbable widget in `dir` from `current`, wrapping to the farthest
/// one behind at an edge. `cands` are `(center, half_size)` rects in screen
/// space; the index is into that slice. With no current widget the group
/// centroid is the anchor, so the first move lands somewhere sensible. A
/// forward candidate whose perpendicular span overlaps the current widget's
/// (the same row or column) wins over one off to the side, so a wide field
/// counts as aligned with a control anywhere along its width.
pub(super) fn pick_directional(
    cands: &[(Vec2, Vec2)],
    current: Option<usize>,
    dir: Vec2,
) -> Option<usize> {
    if cands.is_empty() {
        return None;
    }
    let cur = current.and_then(|i| cands.get(i)).copied();
    let cur_pos = match cur {
        Some((p, _)) => p,
        None => cands.iter().map(|(p, _)| *p).sum::<Vec2>() / cands.len() as f32,
    };
    let cur_half = cur.map_or(Vec2::ZERO, |(_, half)| half);
    let perp = Vec2::new(-dir.y, dir.x);

    let mut best_aligned: Option<(f32, f32, usize)> = None;
    let mut best_forward: Option<(f32, f32, usize)> = None;
    let mut best_wrap: Option<(f32, f32, usize)> = None;
    for (i, (p, half)) in cands.iter().enumerate() {
        if current == Some(i) {
            continue;
        }
        let d = *p - cur_pos;
        let along = d.dot(dir);
        let center_cross = d.dot(perp).abs();
        let span_gap = (center_cross - (half.dot(perp).abs() + cur_half.dot(perp).abs())).max(0.0);
        if along > SPATIAL_FORWARD_EPSILON {
            if span_gap <= 0.0 {
                if best_aligned.is_none_or(|(a, c, _)| (along, center_cross) < (a, c)) {
                    best_aligned = Some((along, center_cross, i));
                }
            } else {
                let score = along + span_gap * SPATIAL_CROSS_PENALTY;
                if best_forward.is_none_or(|(s, c, _)| (score, center_cross) < (s, c)) {
                    best_forward = Some((score, center_cross, i));
                }
            }
        } else if along < 0.0 && best_wrap.is_none_or(|(a, c, _)| (along, center_cross) < (a, c)) {
            best_wrap = Some((along, center_cross, i));
        }
    }

    best_aligned
        .or(best_forward)
        .or(best_wrap)
        .map(|(_, _, i)| i)
}

/// Whether pad input moves the focus ring or types into the focused field.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LauncherFocusMode {
    #[default]
    Navigate,
    TextEntry(Entity),
    /// Delete is armed on this saved-account chip; the next Confirm removes it.
    ConfirmDelete(Entity),
}

/// On a saved-account chip: the entity of its delete button. Pad Secondary
/// on the focused chip arms it, and a following Confirm presses it.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ChipDelete(pub(super) Entity);

/// On a text field that does not submit on Enter itself and whose screen acts
/// on a screen-wide Enter. Committing pad text entry sends that Enter, as no
/// other pad press can reach a focused field's screen.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct CommitSendsEnter;

/// On a screen whose own cursor the pad directions move, as the arrow keys do.
#[derive(Component, Debug, Default, Clone, Copy)]
pub(super) struct OwnsPadDirections;

/// Whether an [`OwnsPadDirections`] screen has the input now. The character
/// list stays drawn under the screens and boxes opened over it, so its marker
/// alone does not say so.
#[derive(SystemParam)]
pub(super) struct PadDirectionOwner<'w, 's> {
    screens: Query<'w, 's, (), With<OwnsPadDirections>>,
    state: Option<Res<'w, State<LauncherState>>>,
    prompt: Option<Res<'w, LobbyPromptOpen>>,
}

impl PadDirectionOwner<'_, '_> {
    pub(super) fn claimed(&self) -> bool {
        !self.screens.is_empty()
            && self
                .state
                .as_ref()
                .is_some_and(|state| *state.get() == LauncherState::CharList)
            && !self.prompt.as_ref().is_some_and(|prompt| prompt.0)
    }
}

/// On a delete button while pad delete is armed on its chip.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ArmedDeleteCue;

/// The line that names the two answers to an armed delete. Hidden, and still
/// laid out, while nothing is armed.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ArmedDeleteHint;

/// A widget the pad ring never lands on: the d-pad skips it, and only a
/// deliberate pad input on its owner reaches it. Pointer and keyboard still can.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct PadDeleteStop;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavOutcome {
    Nothing,
    MoveFocus(NavDir),
    Activate,
    EnterTextEntry,
    CommitTextEntry,
    ExitTextEntry,
    ArmDelete,
    RunDelete,
    DisarmDelete,
    SendEscape,
    Page(PageDir),
}

fn resolve_intent(
    mode: &LauncherFocusMode,
    focused_is_text_field: bool,
    focused_has_delete: bool,
    nav: &LauncherNav,
) -> NavOutcome {
    match mode {
        LauncherFocusMode::ConfirmDelete(_) => match *nav {
            LauncherNav::Confirm => NavOutcome::RunDelete,
            LauncherNav::Cancel => NavOutcome::DisarmDelete,
            _ => resolve_intent(
                &LauncherFocusMode::Navigate,
                focused_is_text_field,
                focused_has_delete,
                nav,
            ),
        },
        LauncherFocusMode::Navigate => match *nav {
            LauncherNav::Move(dir) => NavOutcome::MoveFocus(dir),
            LauncherNav::Confirm if focused_is_text_field => NavOutcome::EnterTextEntry,
            LauncherNav::Confirm => NavOutcome::Activate,
            LauncherNav::Cancel => NavOutcome::SendEscape,
            LauncherNav::Secondary if focused_has_delete => NavOutcome::ArmDelete,
            LauncherNav::Secondary => NavOutcome::Nothing,
            LauncherNav::Page(dir) => NavOutcome::Page(dir),
        },
        LauncherFocusMode::TextEntry(_) => match *nav {
            LauncherNav::Confirm => NavOutcome::CommitTextEntry,
            LauncherNav::Cancel => NavOutcome::ExitTextEntry,
            LauncherNav::Move(_) | LauncherNav::Page(_) | LauncherNav::Secondary => {
                NavOutcome::Nothing
            }
        },
    }
}

/// A press with no matching release would leave `ButtonInput<KeyCode>` stuck
/// on that key for the rest of the session - the hazard `PadKeyEvent` exists
/// to dodge in-game.
fn synth_key(window: Entity, key_code: KeyCode) -> Option<[KeyboardInput; 2]> {
    let logical_key = kuluu_render::keybinds::logical_key_for(key_code)?;
    let make = |state| KeyboardInput {
        key_code,
        logical_key: logical_key.clone(),
        state,
        text: None,
        repeat: false,
        window,
    };
    Some([make(ButtonState::Pressed), make(ButtonState::Released)])
}

/// How Confirm reaches the focused widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activation {
    Button,
    Toggle,
    /// Nothing focusable under the ring: fall back to the global Enter every
    /// screen's own `MessageReader<KeyboardInput>` already handles.
    ScreenEnter,
    None,
}

/// Buttons and checkboxes are driven through the very triggers their pointer
/// paths use, not a synthesized Enter: a screen-wide Enter handler
/// (`dat_setup::keyboard_input_system`) would otherwise fire its own default
/// action from the same press that activated the focused widget.
fn activation_for(is_button: bool, is_toggle: bool, disabled: bool) -> Activation {
    match (is_button, is_toggle, disabled) {
        (_, _, true) => Activation::None,
        (true, _, false) => Activation::Button,
        (false, true, false) => Activation::Toggle,
        (false, false, false) => Activation::ScreenEnter,
    }
}

/// The one pad-driven focus model for every launcher screen: it moves
/// `InputFocus` spatially over the tabbable widgets (so feathers' focus ring
/// and the widgets' own hover styling stay the single visual) and confirms
/// through each widget's own trigger, falling back to the Enter/Escape every
/// screen already handles. Reads only pad messages, so mouse and keyboard are
/// untouched. Directions move no focus while [`PadDirectionOwner`] claims them.
pub(super) fn launcher_focus_nav_system(
    mut nav: MessageReader<LauncherNav>,
    mut mode: ResMut<LauncherFocusMode>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    q_tabs: Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
        ),
        (With<TabIndex>, Without<PadDeleteStop>),
    >,
    q_fields: Query<(&TextField, Has<CommitSendsEnter>)>,
    q_chip_delete: Query<&ChipDelete>,
    q_widgets: Query<(
        Has<Button>,
        Has<Checkbox>,
        Has<InteractionDisabled>,
        Has<Checked>,
    )>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut keys: MessageWriter<KeyboardInput>,
    mut commands: Commands,
    mut osk: MessageWriter<super::steam_keyboard::OskRequest>,
    directions: PadDirectionOwner,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let mut moved = false;
    for msg in nav.read() {
        let focused = focus.get();
        let is_field = focused.is_some_and(|e| q_fields.contains(e));
        let delete_button = focused.and_then(|e| q_chip_delete.get(e).ok().map(|d| d.0));
        let outcome = resolve_intent(&mode, is_field, delete_button.is_some(), msg);
        if outcome != NavOutcome::RunDelete && matches!(*mode, LauncherFocusMode::ConfirmDelete(_))
        {
            *mode = LauncherFocusMode::Navigate;
        }
        tracing::info!(
            target: "launcher_input",
            ?msg, ?outcome, ?focused, is_field, mode = ?*mode,
            "pad intent"
        );
        match outcome {
            NavOutcome::Nothing | NavOutcome::Page(_) => {}
            NavOutcome::MoveFocus(dir) => {
                if moved || directions.claimed() {
                    continue;
                }
                moved = true;
                if move_reveals_only(visible.0, focused.is_some()) {
                    visible.0 = true;
                    continue;
                }
                let cands: Vec<(Vec2, Vec2, Entity)> = q_tabs
                    .iter()
                    .filter(|(_, cn, _, vis)| is_pad_focusable(cn.size, vis.get()))
                    .map(|(e, cn, gt, _)| (widget_center(gt), cn.size * 0.5, e))
                    .collect();
                let rects: Vec<(Vec2, Vec2)> = cands.iter().map(|(p, h, _)| (*p, *h)).collect();
                let current = focused.and_then(|f| cands.iter().position(|(_, _, e)| *e == f));
                if let Some(i) = pick_directional(&rects, current, dir.as_vec2()) {
                    focus.set(cands[i].2, FocusCause::Navigated);
                    visible.0 = true;
                }
            }
            NavOutcome::Activate => {
                let widget = focused.and_then(|e| Some((e, q_widgets.get(e).ok()?)));
                let (is_button, is_toggle, disabled, checked) =
                    widget.map_or((false, false, false, false), |(_, w)| w);
                match activation_for(is_button, is_toggle, disabled) {
                    Activation::Button => {
                        if let Some((entity, _)) = widget {
                            commands.trigger(Activate { entity });
                        }
                    }
                    Activation::Toggle => {
                        if let Some((source, _)) = widget {
                            commands.trigger(ValueChange {
                                source,
                                value: !checked,
                                is_final: true,
                            });
                        }
                    }
                    Activation::ScreenEnter => {
                        if let Some(events) = synth_key(window, KeyCode::Enter) {
                            keys.write_batch(events);
                        }
                    }
                    Activation::None => {}
                }
            }
            NavOutcome::EnterTextEntry => {
                if let Some(e) = focused {
                    osk.write(super::steam_keyboard::OskRequest);
                    *mode = LauncherFocusMode::TextEntry(e);
                    commands.entity(e).try_insert(TextEntryActive);
                    visible.0 = true;
                }
            }
            NavOutcome::CommitTextEntry => {
                if let LauncherFocusMode::TextEntry(e) = *mode {
                    commands.entity(e).try_remove::<TextEntryActive>();
                    match q_fields.get(e) {
                        Ok((field, _)) if field.submit_on_enter => {
                            commands.trigger(TextFieldSubmitted { entity: e });
                        }
                        Ok((_, true)) => {
                            if let Some(events) = synth_key(window, KeyCode::Enter) {
                                keys.write_batch(events);
                            }
                        }
                        _ => {}
                    }
                }
                *mode = LauncherFocusMode::Navigate;
            }
            NavOutcome::ExitTextEntry => {
                if let LauncherFocusMode::TextEntry(e) = *mode {
                    commands.entity(e).try_remove::<TextEntryActive>();
                }
                *mode = LauncherFocusMode::Navigate;
            }
            NavOutcome::ArmDelete => {
                if let Some(chip) = focused {
                    *mode = LauncherFocusMode::ConfirmDelete(chip);
                }
            }
            NavOutcome::RunDelete => {
                let armed = match *mode {
                    LauncherFocusMode::ConfirmDelete(chip) => Some(chip),
                    _ => None,
                };
                *mode = LauncherFocusMode::Navigate;
                if let Some(entity) = armed
                    .filter(|chip| focused == Some(*chip))
                    .and_then(|chip| q_chip_delete.get(chip).ok())
                {
                    commands.trigger(Activate { entity: entity.0 });
                }
            }
            NavOutcome::DisarmDelete => {}
            NavOutcome::SendEscape => {
                if let Some(events) = synth_key(window, KeyCode::Escape) {
                    keys.write_batch(events);
                }
            }
        }
    }
}

/// Draws the armed state of [`LauncherFocusMode::ConfirmDelete`]: the chip's
/// delete caption turns the danger colour and the [`ArmedDeleteHint`] shows.
/// [`PropagateOver`] holds the button's own text colour off the caption until
/// disarm, and its removal lets that colour return.
pub(super) fn armed_delete_cue_system(
    mode: Res<LauncherFocusMode>,
    q_chip_delete: Query<&ChipDelete>,
    q_cued: Query<Entity, With<ArmedDeleteCue>>,
    q_children: Query<&Children>,
    q_text: Query<(), With<Text>>,
    mut q_hint: Query<&mut Visibility, With<ArmedDeleteHint>>,
    mut commands: Commands,
) {
    let armed = match *mode {
        LauncherFocusMode::ConfirmDelete(chip) => q_chip_delete.get(chip).ok().map(|d| d.0),
        _ => None,
    };
    for button in q_cued.iter().filter(|button| Some(*button) != armed) {
        commands.entity(button).try_remove::<ArmedDeleteCue>();
        for caption in q_children.iter_descendants(button) {
            if q_text.contains(caption) {
                commands
                    .entity(caption)
                    .try_remove::<PropagateOver<TextColor>>();
            }
        }
    }
    if let Some(button) = armed.filter(|button| !q_cued.contains(*button)) {
        commands.entity(button).try_insert(ArmedDeleteCue);
        for caption in q_children.iter_descendants(button) {
            if q_text.contains(caption) {
                commands.entity(caption).try_insert((
                    PropagateOver::<TextColor>::default(),
                    TextColor(theme::DANGER),
                ));
            }
        }
    }
    let shown = if armed.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_hint {
        visibility.set_if_neq(shown);
    }
}

/// Logs each focus change under the `launcher_input` target. A run that
/// cannot focus a field shows no line for it, which separates "the input never
/// arrived" from "it arrived and nothing took focus".
pub(super) fn log_focus_changes_system(
    focus: Res<InputFocus>,
    fields: Query<(), With<TextField>>,
    mut last: Local<Option<Entity>>,
) {
    if focus.get() == *last {
        return;
    }
    *last = focus.get();
    tracing::info!(
        target: "launcher_input",
        focused = ?*last,
        text_field = last.is_some_and(|e| fields.contains(e)),
        "focus changed"
    );
}

/// Logs a primary-button press with the widget under it, from any pointer:
/// mouse, trackpad, or touch. A press inside a text field also asks Steam for
/// its on-screen keyboard.
pub(super) fn on_pointer_press(
    ev: On<PointerPress>,
    fields: Query<(), With<TextField>>,
    buttons: Query<(), With<Button>>,
    parents: Query<&ChildOf>,
    mut keyboard: Local<super::steam_keyboard::SteamKeyboardRequests>,
    profile: Res<crate::platform::PlatformProfile>,
) {
    if ev.button != PointerButton::Primary {
        return;
    }
    let in_field = fields.contains(ev.entity)
        || parents
            .iter_ancestors(ev.entity)
            .any(|ancestor| fields.contains(ancestor));
    tracing::info!(
        target: "launcher_input",
        entity = ?ev.entity,
        text_field = in_field,
        button = buttons.contains(ev.entity),
        "pointer press"
    );
    if in_field {
        super::steam_keyboard::request(&profile, &mut keyboard);
    }
}

/// A screen rebuild despawns the focused widget; without this the ring points
/// at a dead entity and no directional move can anchor. Focus is only cleared
/// here - re-landing is [`focus_default_target_system`]'s job, so screens with
/// a global Enter handler do not gain an auto-focused widget.
pub(super) fn reconcile_focus_system(
    mut focus: ResMut<InputFocus>,
    mut mode: ResMut<LauncherFocusMode>,
    q_alive: Query<(), With<TabIndex>>,
    q_fields: Query<(), With<TextField>>,
    mut commands: Commands,
) {
    if focus.get().is_some_and(|e| !q_alive.contains(e)) {
        focus.clear();
    }
    if let LauncherFocusMode::ConfirmDelete(chip) = *mode {
        if focus.get() != Some(chip) {
            *mode = LauncherFocusMode::Navigate;
        }
    }
    if let LauncherFocusMode::TextEntry(e) = *mode {
        let still_editing = focus.get() == Some(e) && q_fields.contains(e);
        if !still_editing {
            commands.entity(e).try_remove::<TextEntryActive>();
            *mode = LauncherFocusMode::Navigate;
        }
    }
}

/// Initial focus for any screen carrying a [`DefaultFocusTarget`]: land on it
/// once per spawned instance, then leave it alone so Tab and the pad can move
/// away freely until a rebuild or re-entry produces a new instance. On a
/// pad-first form factor the ring shows at once, so the first d-pad press
/// moves focus instead of only revealing it.
pub(super) fn focus_default_target_system(
    mut input_focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    profile: Res<crate::platform::PlatformProfile>,
    mut last: Local<Option<Entity>>,
    q: Query<Entity, With<DefaultFocusTarget>>,
) {
    let Some(target) = q.iter().next() else {
        *last = None;
        return;
    };
    if *last == Some(target) {
        return;
    }
    input_focus.set(target, FocusCause::Navigated);
    if profile.pad_first() {
        visible.0 = true;
    }
    *last = Some(target);
}

/// Shoulder-button paging for the focused widget's [`ScrollRegion`], falling
/// back to every visible region the way the wheel does.
pub(super) fn launcher_page_scroll_system(
    mut nav: MessageReader<LauncherNav>,
    mode: Res<LauncherFocusMode>,
    focus: Res<InputFocus>,
    parents: Query<&ChildOf>,
    mut regions: Query<(Entity, &mut ScrollPosition, &ComputedNode), With<ScrollRegion>>,
) {
    for msg in nav.read() {
        let NavOutcome::Page(dir) = resolve_intent(&mode, false, false, msg) else {
            continue;
        };
        let owner = focus
            .get()
            .and_then(|f| parents.iter_ancestors(f).find(|a| regions.contains(*a)));
        for (e, mut scroll, node) in regions.iter_mut() {
            if owner.is_some_and(|o| o != e) {
                continue;
            }
            let viewport = node.size.y * node.inverse_scale_factor;
            scroll.0.y = paged_scroll_y(scroll.0.y, viewport, dir, node_max_scroll_y(node));
        }
    }
}

/// Keeps a pad-moved focus ring on screen when it lands inside a scrolled
/// region.
pub(super) fn scroll_focus_into_view_system(
    focus: Res<InputFocus>,
    parents: Query<&ChildOf>,
    q_nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut regions: Query<
        (
            Entity,
            &mut ScrollPosition,
            &ComputedNode,
            &UiGlobalTransform,
        ),
        With<ScrollRegion>,
    >,
) {
    if !focus.is_changed() {
        return;
    }
    let Some(focused) = focus.get() else {
        return;
    };
    let Ok((node, transform)) = q_nodes.get(focused) else {
        return;
    };
    let Some(owner) = parents
        .iter_ancestors(focused)
        .find(|a| regions.contains(*a))
    else {
        return;
    };
    let Ok((_, mut scroll, region_node, region_transform)) = regions.get_mut(owner) else {
        return;
    };

    let half = node.size.y * 0.5;
    let region_half = region_node.size.y * 0.5;
    let top = transform.affine().translation.y - half;
    let bottom = transform.affine().translation.y + half;
    let region_top = region_transform.affine().translation.y - region_half;
    let region_bottom = region_transform.affine().translation.y + region_half;

    let shift = if top < region_top {
        top - region_top
    } else if bottom > region_bottom {
        bottom - region_bottom
    } else {
        return;
    };
    let max = node_max_scroll_y(region_node);
    scroll.0.y = (scroll.0.y + shift * region_node.inverse_scale_factor).clamp(0.0, max);
}

/// A `KeyboardInput` stays readable for a frame after the transition it
/// caused, so without this the Escape that backs out of one screen is read
/// again by the screen it lands on and falls through several screens at once.
/// Runs in `First`, where a [`NextState`] set last frame is still pending.
/// Releases survive: dropping one would strand `ButtonInput<KeyCode>` holding
/// that key, the hazard [`synth_key`] pairs its events to avoid.
pub(super) fn drop_keys_leaving_screen_system(
    next: Res<NextState<LauncherState>>,
    mut keys: ResMut<Messages<KeyboardInput>>,
) {
    if !matches!(*next, NextState::Pending(_)) {
        return;
    }
    let releases: Vec<KeyboardInput> = keys
        .drain()
        .filter(|k| k.state == ButtonState::Released)
        .collect();
    keys.write_batch(releases);
}

/// Launcher-scoped pad state must not survive into the game (the
/// bevy-lifecycle-symmetry rule).
pub(super) fn drain_focus_mode(mut mode: ResMut<LauncherFocusMode>, mut focus: ResMut<InputFocus>) {
    *mode = LauncherFocusMode::Navigate;
    focus.clear();
}

enum NavAction {
    Close,
    Back(LauncherState),
}

fn spawn_titlebar(
    parent: &mut ChildSpawnerCommands,
    title_text: impl Into<String>,
    action: NavAction,
    show_settings: bool,
) {
    let label = match &action {
        NavAction::Close => "X",
        NavAction::Back(_) => "Back to login",
    };
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|bar| {
            bar.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                Text::new(title_text.into()),
                TextFont {
                    font_size: 22.0.into(),
                    ..default()
                },
                TextColor(crate::view_native::widgets::ACCENT_CYAN),
                ThemedText,
            ));
            if show_settings {
                bar.spawn_empty()
                    .apply_scene(bsn! {
                        @FeathersButton {
                            @caption: bsn! {
                                Text::new("Settings")
                                ThemedText
                            },
                        }
                        Node { flex_grow: 1.0 }
                        InheritableFont { font: {Handle::<Font>::default()} }
                    })
                    .observe(
                        |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                            next.set(LauncherState::Settings);
                        },
                    );
            }
            bar.spawn(Node::default()).with_children(|slot| {
                let mut btn = slot.spawn_empty();
                btn.apply_scene(bsn! {
                    @FeathersButton {
                        @caption: bsn! {
                            Text::new(label)
                            ThemedText
                        },
                    }
                    Node { flex_grow: 1.0 }
                    InheritableFont { font: {Handle::<Font>::default()} }
                });
                match action {
                    NavAction::Close => {
                        btn.observe(|_ev: On<Activate>, mut exit: MessageWriter<AppExit>| {
                            exit.write_default();
                        });
                    }
                    NavAction::Back(target) => {
                        btn.observe(
                            move |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(target.clone());
                            },
                        );
                    }
                }
            });
        });
}

/// Close titlebar with a "Settings" entry point next to the close button.
pub(super) fn spawn_settings_close_titlebar(
    parent: &mut ChildSpawnerCommands,
    title_text: impl Into<String>,
) {
    spawn_titlebar(parent, title_text, NavAction::Close, true);
}

pub(super) fn spawn_back_titlebar(
    parent: &mut ChildSpawnerCommands,
    title_text: impl Into<String>,
) {
    spawn_titlebar(
        parent,
        title_text,
        NavAction::Back(LauncherState::Login),
        false,
    );
}

// Hand-rolled per-platform shell-out rather than a crate, to keep the
// launcher's dependency surface at zero for this.
pub(super) fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let cmd = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let cmd = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = cmd {
        tracing::warn!(error = %e, url, "could not open external url");
    }
}

/// Native blocking folder picker shared by the DAT-setup and Settings screens.
/// On Windows the dialog runs on its own thread: winit owns the main thread's
/// COM apartment and message pump, and a blocking IFileDialog there took the
/// whole client down (kuluu-38bj); the join also turns a dialog panic into a
/// cancelled pick instead of a dead launcher. macOS must stay on the main
/// thread (NSOpenPanel requirement); Linux goes through the xdg portal.
pub(super) fn pick_folder_blocking(
    title: String,
    start_dir: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(move || run_folder_dialog(title, start_dir))
            .join()
            .ok()
            .flatten()
    }
    #[cfg(not(target_os = "windows"))]
    run_folder_dialog(title, start_dir)
}

fn run_folder_dialog(
    title: String,
    start_dir: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder()
}

/// `HOME` is a Unix convention; a plain PowerShell launch has only
/// `USERPROFILE`, which left the picker with no start directory on Windows.
pub(super) fn home_dir_fallback() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
}
/// Spawns one launcher form row: a fixed-width label and a text field.
/// `configure` adds the caller's observers and markers to the field entity.
pub(super) fn spawn_labeled_text_field(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    label_width: f32,
    props: TextFieldProps,
    configure: impl FnOnce(&mut EntityCommands),
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            height: Val::Px(32.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: Val::Px(label_width),
                    ..default()
                },
                Text::new(label.to_string()),
                ThemedText,
            ));
            let mut field = row.spawn(text_field(props));
            field.with_children(|tf| {
                tf.spawn((
                    Node {
                        flex_grow: 1.0,
                        ..default()
                    },
                    Text::new(String::new()),
                    TextColor(crate::view_native::widgets::BODY_TEXT),
                    TextFieldDisplay {
                        owner: Entity::PLACEHOLDER,
                    },
                    ThemedText,
                ));
            });
            configure(&mut field);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::Key;

    const NEAR_PX: f32 = 20.0;
    const FAR_PX: f32 = 200.0;

    const IN_COLUMN_DROP_PX: f32 = 200.0;
    const OFF_AXIS_DROP_PX: f32 = 40.0;
    const OFF_AXIS_SIDESTEP_PX: f32 = 150.0;

    fn point(p: Vec2) -> (Vec2, Vec2) {
        (p, Vec2::ZERO)
    }

    #[test]
    fn pick_directional_prefers_the_aligned_candidate_over_a_nearer_offset_one() {
        let origin = Vec2::ZERO;
        let in_column = Vec2::new(0.0, IN_COLUMN_DROP_PX);
        let off_axis = Vec2::new(OFF_AXIS_SIDESTEP_PX, OFF_AXIS_DROP_PX);
        assert!(
            off_axis.length() < in_column.length(),
            "the off-axis candidate must be the nearer one for this to bite"
        );
        let cands = [point(origin), point(in_column), point(off_axis)];
        assert_eq!(
            pick_directional(&cands, Some(0), NavDir::Down.as_vec2()),
            Some(1)
        );
    }

    #[test]
    fn pick_directional_counts_a_wide_candidate_as_aligned_across_its_span() {
        let button = (Vec2::new(0.0, 0.0), Vec2::new(50.0, 15.0));
        let wide_field = (Vec2::new(40.0, 60.0), Vec2::new(200.0, 15.0));
        let narrow_header = (Vec2::new(0.0, 120.0), Vec2::new(20.0, 15.0));
        let cands = [button, wide_field, narrow_header];
        assert_eq!(
            pick_directional(&cands, Some(0), NavDir::Down.as_vec2()),
            Some(1),
            "the field spans the button's column, so it beats the aligned header"
        );
    }

    #[test]
    fn pick_directional_wraps_to_the_far_edge() {
        let cands = [
            point(Vec2::new(0.0, 0.0)),
            point(Vec2::new(0.0, NEAR_PX)),
            point(Vec2::new(0.0, FAR_PX)),
        ];
        assert_eq!(
            pick_directional(&cands, Some(2), NavDir::Down.as_vec2()),
            Some(0)
        );
        assert_eq!(
            pick_directional(&cands, Some(0), NavDir::Up.as_vec2()),
            Some(2)
        );
    }

    #[test]
    fn pick_directional_anchors_on_the_centroid_when_nothing_is_focused() {
        let cands = [
            point(Vec2::new(-FAR_PX, -FAR_PX)),
            point(Vec2::new(FAR_PX, -FAR_PX)),
            point(Vec2::new(-FAR_PX, FAR_PX)),
            point(Vec2::new(FAR_PX, FAR_PX)),
        ];
        for dir in [NavDir::Up, NavDir::Down, NavDir::Left, NavDir::Right] {
            assert!(pick_directional(&cands, None, dir.as_vec2()).is_some());
        }
        assert_eq!(pick_directional(&[], None, NavDir::Down.as_vec2()), None);
        assert_eq!(
            pick_directional(&[point(Vec2::ZERO)], Some(0), NavDir::Down.as_vec2()),
            None
        );
    }

    #[test]
    fn resolve_intent_in_navigate_mode_routes_each_pad_message() {
        let mode = LauncherFocusMode::Navigate;
        assert_eq!(
            resolve_intent(&mode, false, false, &LauncherNav::Move(NavDir::Left)),
            NavOutcome::MoveFocus(NavDir::Left)
        );
        assert_eq!(
            resolve_intent(&mode, false, false, &LauncherNav::Confirm),
            NavOutcome::Activate
        );
        assert_eq!(
            resolve_intent(&mode, true, false, &LauncherNav::Confirm),
            NavOutcome::EnterTextEntry
        );
        assert_eq!(
            resolve_intent(&mode, false, false, &LauncherNav::Cancel),
            NavOutcome::SendEscape
        );
        assert_eq!(
            resolve_intent(&mode, false, false, &LauncherNav::Page(PageDir::Next)),
            NavOutcome::Page(PageDir::Next)
        );
    }

    #[test]
    fn resolve_intent_in_text_entry_mode_swallows_movement_and_paging() {
        let mode = LauncherFocusMode::TextEntry(Entity::from_raw_u32(1).unwrap());
        assert_eq!(
            resolve_intent(&mode, true, false, &LauncherNav::Move(NavDir::Down)),
            NavOutcome::Nothing
        );
        assert_eq!(
            resolve_intent(&mode, true, false, &LauncherNav::Page(PageDir::Prev)),
            NavOutcome::Nothing
        );
        assert_eq!(
            resolve_intent(&mode, true, false, &LauncherNav::Confirm),
            NavOutcome::CommitTextEntry
        );
        assert_eq!(
            resolve_intent(&mode, true, false, &LauncherNav::Cancel),
            NavOutcome::ExitTextEntry
        );
    }

    #[test]
    fn paged_scroll_y_advances_one_viewport_less_the_overlap_and_clamps() {
        let viewport = FAR_PX;
        let step = viewport * (1.0 - PAGE_SCROLL_OVERLAP_FRACTION);
        let max = viewport * 3.0;
        assert_eq!(paged_scroll_y(0.0, viewport, PageDir::Next, max), step);
        assert_eq!(paged_scroll_y(max, viewport, PageDir::Next, max), max);
        assert_eq!(paged_scroll_y(0.0, viewport, PageDir::Prev, max), 0.0);
        assert_eq!(paged_scroll_y(step, viewport, PageDir::Prev, max), 0.0);
    }

    #[test]
    fn max_scroll_y_is_zero_when_the_content_fits() {
        assert_eq!(max_scroll_y(NEAR_PX, FAR_PX, 0.0, 1.0), 0.0);
        let overflow = max_scroll_y(FAR_PX * 2.0, FAR_PX, 0.0, 1.0);
        assert_eq!(overflow, FAR_PX);
        assert_eq!(max_scroll_y(FAR_PX * 2.0, FAR_PX, 0.0, 0.5), FAR_PX * 0.5);
    }

    #[test]
    fn hidden_and_unlaid_out_widgets_are_not_focus_candidates() {
        assert!(is_pad_focusable(Vec2::splat(FAR_PX), true));
        assert!(!is_pad_focusable(Vec2::ZERO, true));
        assert!(!is_pad_focusable(Vec2::new(FAR_PX, 0.0), true));
        assert!(!is_pad_focusable(Vec2::splat(FAR_PX), false));
    }

    #[test]
    fn first_move_only_reveals_an_invisible_ring() {
        assert!(move_reveals_only(false, true));
        assert!(!move_reveals_only(true, true));
        assert!(!move_reveals_only(false, false));
        assert!(!move_reveals_only(true, false));
    }

    #[derive(Resource, Default)]
    struct SeenKeys(Vec<KeyboardInput>);

    fn collect_keys(mut events: MessageReader<KeyboardInput>, mut seen: ResMut<SeenKeys>) {
        seen.0.extend(events.read().cloned());
    }

    fn nav_app() -> App {
        let mut app = App::new();
        app.add_message::<LauncherNav>()
            .add_message::<KeyboardInput>()
            .add_message::<super::super::steam_keyboard::OskRequest>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<LauncherFocusMode>()
            .init_resource::<SeenKeys>()
            .add_systems(Update, (launcher_focus_nav_system, collect_keys).chain());
        app.world_mut().spawn(PrimaryWindow);
        app
    }

    fn focus_on(app: &mut App, entity: Entity) {
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(entity, FocusCause::Navigated);
    }

    #[test]
    fn pad_confirm_synthesizes_a_paired_enter_press_and_release() {
        let mut app = nav_app();
        let widget = app.world_mut().spawn(TabIndex(0)).id();
        focus_on(&mut app, widget);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();

        let seen = &app.world().resource::<SeenKeys>().0;
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|k| k.logical_key == Key::Enter));
        assert_eq!(seen[0].state, ButtonState::Pressed);
        assert_eq!(seen[1].state, ButtonState::Released);
    }

    fn ring_app() -> App {
        nav_app()
    }

    fn osk_requests(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<super::super::steam_keyboard::OskRequest>>()
            .drain()
            .count()
    }

    fn stop(app: &mut App, x: f32, y: f32, extra: impl Bundle) -> Entity {
        app.world_mut()
            .spawn((
                TabIndex(0),
                ComputedNode {
                    size: Vec2::new(100.0, 30.0),
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(x, y))),
                InheritedVisibility::VISIBLE,
                extra,
            ))
            .id()
    }

    /// A widget of `size` centered at `center`, the way Bevy lays out a node.
    fn widget_at(app: &mut App, center: Vec2, size: Vec2, extra: impl Bundle) -> Entity {
        app.world_mut()
            .spawn((
                TabIndex(0),
                ComputedNode { size, ..default() },
                UiGlobalTransform::from_translation(center),
                InheritedVisibility::VISIBLE,
                extra,
            ))
            .id()
    }

    /// Username, Password, Log in, then `chips` saved accounts, each a pick
    /// chip with its delete button beside it.
    fn login_ring(app: &mut App, chips: usize) -> (Vec<Entity>, Vec<(Entity, Entity)>) {
        let mut ring = vec![
            stop(app, 0.0, 0.0, TextField::default()),
            stop(app, 0.0, 50.0, TextField::default()),
            stop(app, 0.0, 100.0, Button),
        ];
        let mut pairs = Vec::new();
        for n in 0..chips {
            let y = 150.0 + 50.0 * n as f32;
            let delete = stop(app, 150.0, y, PadDeleteStop);
            let pick = stop(app, 0.0, y, (Button, ChipDelete(delete)));
            ring.push(pick);
            pairs.push((pick, delete));
        }
        (ring, pairs)
    }

    fn step(app: &mut App, nav: LauncherNav) -> Option<Entity> {
        app.world_mut().write_message(nav);
        app.update();
        app.world().resource::<InputFocus>().get()
    }

    #[test]
    fn dpad_down_walks_fields_login_then_chips_and_never_delete() {
        for chips in [0, 3] {
            let mut app = ring_app();
            let (ring, pairs) = login_ring(&mut app, chips);
            focus_on(&mut app, ring[0]);
            app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
            for expected in &ring[1..] {
                let got = step(&mut app, LauncherNav::Move(NavDir::Down));
                assert_eq!(got, Some(*expected));
            }
            for (_, delete) in &pairs {
                assert_ne!(app.world().resource::<InputFocus>().get(), Some(*delete));
            }
            // Right from a chip has nowhere to go but wrap; it must not hit delete.
            if let Some((pick, delete)) = pairs.first() {
                focus_on(&mut app, *pick);
                let got = step(&mut app, LauncherNav::Move(NavDir::Right));
                assert_ne!(got, Some(*delete));
            }
        }
    }

    /// The login panel places wide fields right of their labels, a panel-wide
    /// remember row between the fields and the action row, the server chip
    /// above the panel, and the saved-account chips below it. D-pad Up from
    /// the default Log in focus walks remember, Password, Username, and Down
    /// walks back; Left/Right stay on the action row; the chips stay
    /// reachable and never land on an X.
    #[test]
    fn dpad_walks_the_real_login_panel_to_both_fields() {
        let mut app = ring_app();
        let _server = widget_at(
            &mut app,
            Vec2::new(640.0, 243.0),
            Vec2::new(140.0, 26.0),
            Button,
        );
        let user = widget_at(
            &mut app,
            Vec2::new(702.0, 360.0),
            Vec2::new(381.0, 25.0),
            TextField::default(),
        );
        let pass = widget_at(
            &mut app,
            Vec2::new(702.0, 402.0),
            Vec2::new(381.0, 25.0),
            TextField::default(),
        );
        let remember = widget_at(
            &mut app,
            Vec2::new(640.0, 445.0),
            Vec2::new(520.0, 20.0),
            Checkbox,
        );
        let login = widget_at(
            &mut app,
            Vec2::new(443.0, 477.0),
            Vec2::new(115.0, 21.0),
            Button,
        );
        let create = widget_at(
            &mut app,
            Vec2::new(605.0, 477.0),
            Vec2::new(186.0, 21.0),
            Button,
        );
        let change = widget_at(
            &mut app,
            Vec2::new(798.0, 477.0),
            Vec2::new(189.0, 21.0),
            Button,
        );
        let mut chips = Vec::new();
        let mut deletes = Vec::new();
        for (x, w) in [(417.0, 62.0), (514.0, 62.0), (594.0, 62.0), (674.0, 29.0)] {
            let delete = widget_at(
                &mut app,
                Vec2::new(x + 44.0, 548.0),
                Vec2::new(26.0, 27.0),
                PadDeleteStop,
            );
            let pick = widget_at(
                &mut app,
                Vec2::new(x, 548.0),
                Vec2::new(w, 27.0),
                (Button, ChipDelete(delete)),
            );
            chips.push(pick);
            deletes.push(delete);
        }

        focus_on(&mut app, login);
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        assert_eq!(
            step(&mut app, LauncherNav::Move(NavDir::Up)),
            Some(remember)
        );
        assert_eq!(step(&mut app, LauncherNav::Move(NavDir::Up)), Some(pass));
        assert_eq!(step(&mut app, LauncherNav::Move(NavDir::Up)), Some(user));
        assert_eq!(step(&mut app, LauncherNav::Move(NavDir::Down)), Some(pass));
        assert_eq!(
            step(&mut app, LauncherNav::Move(NavDir::Down)),
            Some(remember)
        );

        focus_on(&mut app, login);
        assert_eq!(
            step(&mut app, LauncherNav::Move(NavDir::Down)),
            Some(chips[0])
        );

        focus_on(&mut app, create);
        assert_eq!(step(&mut app, LauncherNav::Move(NavDir::Left)), Some(login));
        assert_eq!(
            step(&mut app, LauncherNav::Move(NavDir::Right)),
            Some(create)
        );
        assert_eq!(
            step(&mut app, LauncherNav::Move(NavDir::Right)),
            Some(change)
        );

        for chip in chips {
            focus_on(&mut app, chip);
            for dir in [NavDir::Up, NavDir::Down, NavDir::Left, NavDir::Right] {
                if let Some(got) = step(&mut app, LauncherNav::Move(dir)) {
                    assert!(
                        !deletes.contains(&got),
                        "plain {dir:?} reached a delete button"
                    );
                }
            }
        }
    }

    #[test]
    fn south_on_a_field_enters_text_entry_and_requests_the_osk_and_east_exits() {
        let mut app = ring_app();
        let (ring, _) = login_ring(&mut app, 1);
        focus_on(&mut app, ring[1]);
        step(&mut app, LauncherNav::Confirm);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::TextEntry(ring[1])
        );
        assert_eq!(osk_requests(&mut app), 1);
        step(&mut app, LauncherNav::Cancel);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
        assert_eq!(osk_requests(&mut app), 0);
        assert!(app.world().resource::<SeenKeys>().0.is_empty());
    }

    #[derive(Resource, Default)]
    struct DeletePressed(Vec<Entity>);

    fn delete_app() -> (App, Entity, Entity) {
        let mut app = ring_app();
        app.init_resource::<DeletePressed>();
        let (_, pairs) = login_ring(&mut app, 1);
        let (pick, delete) = pairs[0];
        app.world_mut()
            .entity_mut(delete)
            .observe(|ev: On<Activate>, mut seen: ResMut<DeletePressed>| seen.0.push(ev.entity));
        focus_on(&mut app, pick);
        (app, pick, delete)
    }

    fn deletes(app: &App) -> usize {
        app.world().resource::<DeletePressed>().0.len()
    }

    #[test]
    fn delete_needs_secondary_on_the_chip_then_confirm() {
        let (mut app, pick, _) = delete_app();
        step(&mut app, LauncherNav::Confirm);
        assert_eq!(deletes(&app), 0, "plain confirm picks the account");
        step(&mut app, LauncherNav::Secondary);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::ConfirmDelete(pick)
        );
        assert_eq!(deletes(&app), 0, "arming alone deletes nothing");
        step(&mut app, LauncherNav::Confirm);
        assert_eq!(deletes(&app), 1);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
    }

    #[test]
    fn armed_delete_is_dropped_by_cancel_or_movement() {
        let (mut app, _, _) = delete_app();
        step(&mut app, LauncherNav::Secondary);
        step(&mut app, LauncherNav::Cancel);
        step(&mut app, LauncherNav::Confirm);
        assert_eq!(deletes(&app), 0);
        assert!(app.world().resource::<SeenKeys>().0.is_empty());

        step(&mut app, LauncherNav::Secondary);
        step(&mut app, LauncherNav::Move(NavDir::Up));
        step(&mut app, LauncherNav::Confirm);
        assert_eq!(deletes(&app), 0);
    }

    #[test]
    fn armed_delete_shows_its_cue_until_disarmed() {
        let (mut app, _, delete) = delete_app();
        app.add_plugins(bevy::app::HierarchyPropagatePlugin::<
            TextColor,
            With<ThemedText>,
        >::new(PostUpdate))
            .add_systems(
                Update,
                armed_delete_cue_system.after(launcher_focus_nav_system),
            );
        app.world_mut()
            .entity_mut(delete)
            .insert((bevy::app::Propagate(TextColor(Color::WHITE)), ThemedText));
        let caption = app
            .world_mut()
            .spawn((Text::new("X"), ThemedText, ChildOf(delete)))
            .id();
        let hint = app
            .world_mut()
            .spawn((ArmedDeleteHint, Visibility::Hidden))
            .id();
        let cue = |app: &App| {
            (
                app.world().get::<ArmedDeleteCue>(delete).is_some(),
                app.world().get::<TextColor>(caption).map(|c| c.0),
                app.world().get::<Visibility>(hint).copied(),
            )
        };
        let idle = (false, Some(Color::WHITE), Some(Visibility::Hidden));
        let armed = (true, Some(theme::DANGER), Some(Visibility::Inherited));
        app.update();
        assert_eq!(cue(&app), idle);
        for disarm in [
            LauncherNav::Cancel,
            LauncherNav::Move(NavDir::Up),
            LauncherNav::Confirm,
        ] {
            let pick = app.world().resource::<InputFocus>().get();
            step(&mut app, LauncherNav::Secondary);
            assert_eq!(cue(&app), armed);
            step(&mut app, disarm);
            assert_eq!(cue(&app), idle);
            focus_on(&mut app, pick.expect("a chip holds focus"));
        }
    }

    #[test]
    fn armed_delete_cue_clears_without_a_pad_answer() {
        use super::super::super::gamepad_input::PageDir;
        use bevy::ecs::system::RunSystemOnce;

        let (mut app, pick, delete) = delete_app();
        app.add_systems(
            Update,
            (
                reconcile_focus_system.before(launcher_focus_nav_system),
                armed_delete_cue_system.after(launcher_focus_nav_system),
            ),
        );
        let elsewhere = app.world_mut().spawn(TabIndex(0)).id();
        let hint = app
            .world_mut()
            .spawn((ArmedDeleteHint, Visibility::Hidden))
            .id();
        let cue = |app: &App| {
            (
                *app.world().resource::<LauncherFocusMode>(),
                app.world().get::<ArmedDeleteCue>(delete).is_some(),
                app.world().get::<Visibility>(hint).copied(),
            )
        };
        let idle = (LauncherFocusMode::Navigate, false, Some(Visibility::Hidden));
        let arm = |app: &mut App| {
            focus_on(app, pick);
            step(app, LauncherNav::Secondary);
            assert_eq!(
                cue(app),
                (
                    LauncherFocusMode::ConfirmDelete(pick),
                    true,
                    Some(Visibility::Inherited),
                )
            );
        };

        arm(&mut app);
        step(&mut app, LauncherNav::Page(PageDir::Next));
        assert_eq!(cue(&app), idle, "shoulder page");

        arm(&mut app);
        focus_on(&mut app, elsewhere);
        app.update();
        assert_eq!(cue(&app), idle, "pointer or Tab moved focus");

        arm(&mut app);
        app.world_mut()
            .run_system_once(drain_focus_mode)
            .expect("drain runs");
        app.update();
        assert_eq!(cue(&app), idle, "left the launcher");

        arm(&mut app);
        app.world_mut().entity_mut(pick).despawn();
        app.update();
        assert_eq!(cue(&app), idle, "screen rebuilt without the chip");
        assert_eq!(deletes(&app), 0);
    }

    #[test]
    fn secondary_on_a_widget_without_delete_does_nothing() {
        let mut app = ring_app();
        let (ring, _) = login_ring(&mut app, 1);
        focus_on(&mut app, ring[2]);
        step(&mut app, LauncherNav::Secondary);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
    }

    #[test]
    fn pad_confirm_on_a_text_field_arms_text_entry_then_cancel_disarms() {
        let mut app = nav_app();
        let field = app
            .world_mut()
            .spawn((TabIndex(0), TextField::default()))
            .id();
        focus_on(&mut app, field);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();

        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::TextEntry(field)
        );
        assert!(app.world().get::<TextEntryActive>(field).is_some());
        assert!(app.world().resource::<InputFocusVisible>().0);
        assert!(app.world().resource::<SeenKeys>().0.is_empty());

        app.world_mut().write_message(LauncherNav::Cancel);
        app.update();
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
        assert!(app.world().get::<TextEntryActive>(field).is_none());
        assert!(app.world().resource::<SeenKeys>().0.is_empty());
    }

    #[test]
    fn reconcile_clears_focus_when_the_focused_widget_despawns_and_drops_text_entry() {
        let mut app = App::new();
        app.init_resource::<InputFocus>()
            .init_resource::<LauncherFocusMode>()
            .add_systems(Update, reconcile_focus_system);
        let widget = app.world_mut().spawn(TabIndex(0)).id();
        focus_on(&mut app, widget);
        app.world_mut().entity_mut(widget).despawn();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );

        let field = app
            .world_mut()
            .spawn((TabIndex(0), TextField::default(), TextEntryActive))
            .id();
        let other = app.world_mut().spawn(TabIndex(0)).id();
        *app.world_mut().resource_mut::<LauncherFocusMode>() = LauncherFocusMode::TextEntry(field);
        focus_on(&mut app, other);
        app.update();
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
        assert!(app.world().get::<TextEntryActive>(field).is_none());
    }

    #[derive(Resource, Default)]
    struct SeenActivations(Vec<Entity>);

    #[derive(Resource, Default)]
    struct SeenToggles(Vec<(Entity, bool)>);

    fn activation_app() -> App {
        let mut app = nav_app();
        app.init_resource::<SeenActivations>()
            .init_resource::<SeenToggles>()
            .add_observer(|ev: On<Activate>, mut seen: ResMut<SeenActivations>| {
                seen.0.push(ev.entity);
            })
            .add_observer(|ev: On<ValueChange<bool>>, mut seen: ResMut<SeenToggles>| {
                seen.0.push((ev.source, ev.value));
            });
        app
    }

    #[test]
    fn activation_routes_widgets_to_their_own_trigger_and_bare_focus_to_enter() {
        assert_eq!(activation_for(true, false, false), Activation::Button);
        assert_eq!(activation_for(false, true, false), Activation::Toggle);
        assert_eq!(activation_for(false, false, false), Activation::ScreenEnter);
        assert_eq!(activation_for(true, false, true), Activation::None);
        assert_eq!(activation_for(false, true, true), Activation::None);
    }

    #[test]
    fn pad_confirm_on_a_button_fires_activate_without_a_screen_wide_enter() {
        let mut app = activation_app();
        let button = app.world_mut().spawn((TabIndex(0), Button)).id();
        focus_on(&mut app, button);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();

        assert_eq!(app.world().resource::<SeenActivations>().0, vec![button]);
        assert!(
            app.world().resource::<SeenKeys>().0.is_empty(),
            "a screen-wide Enter handler would fire its own default action too"
        );
    }

    #[test]
    fn pad_confirm_on_a_checkbox_toggles_it() {
        let mut app = activation_app();
        let unchecked = app.world_mut().spawn((TabIndex(0), Checkbox)).id();
        focus_on(&mut app, unchecked);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert_eq!(
            app.world().resource::<SeenToggles>().0,
            vec![(unchecked, true)]
        );

        let checked = app.world_mut().spawn((TabIndex(0), Checkbox, Checked)).id();
        focus_on(&mut app, checked);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert_eq!(
            app.world().resource::<SeenToggles>().0.last(),
            Some(&(checked, false))
        );
        assert!(app.world().resource::<SeenKeys>().0.is_empty());
    }

    #[test]
    fn pad_confirm_on_a_disabled_widget_does_nothing() {
        let mut app = activation_app();
        let button = app
            .world_mut()
            .spawn((TabIndex(0), Button, InteractionDisabled))
            .id();
        focus_on(&mut app, button);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert!(app.world().resource::<SeenActivations>().0.is_empty());
        assert!(app.world().resource::<SeenKeys>().0.is_empty());
    }

    #[test]
    fn pad_cancel_still_reaches_the_screen_as_escape() {
        let mut app = activation_app();
        let button = app.world_mut().spawn((TabIndex(0), Button)).id();
        focus_on(&mut app, button);
        app.world_mut().write_message(LauncherNav::Cancel);
        app.update();

        let seen = &app.world().resource::<SeenKeys>().0;
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|k| k.key_code == KeyCode::Escape));
        assert!(app.world().resource::<SeenActivations>().0.is_empty());
    }

    #[test]
    fn a_panel_body_scrolls_and_pairs_with_a_draggable_scrollbar() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|root| {
                    spawn_panel(root, 480.0, |_| {});
                });
            })
            .unwrap();

        let mut regions = app
            .world_mut()
            .query_filtered::<(Entity, &Node), With<ScrollRegion>>();
        let (list, node) = regions.single(app.world()).unwrap();
        assert_eq!(node.overflow, Overflow::scroll_y());
        assert_eq!(node.min_height, Val::ZERO);

        let mut tracks = app.world_mut().query::<(&PanelScrollTrack, &Scrollbar)>();
        let (track, bar) = tracks.single(app.world()).unwrap();
        assert_eq!(track.0, list);
        assert_eq!(bar.target, list);
    }

    const VIEWPORT_PX: f32 = 300.0;
    const CONTENT_PAGES: f32 = 4.0;

    fn scroll_node(content_pages: f32) -> ComputedNode {
        ComputedNode {
            size: Vec2::new(FAR_PX, VIEWPORT_PX),
            content_size: Vec2::new(FAR_PX, VIEWPORT_PX * content_pages),
            inverse_scale_factor: 1.0,
            ..default()
        }
    }

    fn scroll_y(app: &App, region: Entity) -> f32 {
        app.world().get::<ScrollPosition>(region).unwrap().0.y
    }

    #[test]
    fn shoulder_paging_moves_the_focused_regions_scroll_position() {
        let mut app = App::new();
        app.add_message::<LauncherNav>()
            .init_resource::<InputFocus>()
            .init_resource::<LauncherFocusMode>()
            .add_systems(Update, launcher_page_scroll_system);
        let region = app
            .world_mut()
            .spawn((
                ScrollRegion,
                ScrollPosition::default(),
                scroll_node(CONTENT_PAGES),
            ))
            .id();
        let row = app.world_mut().spawn((TabIndex(0), ChildOf(region))).id();
        focus_on(&mut app, row);

        app.world_mut()
            .write_message(LauncherNav::Page(PageDir::Next));
        app.update();
        let paged = scroll_y(&app, region);
        assert_eq!(
            paged,
            paged_scroll_y(
                0.0,
                VIEWPORT_PX,
                PageDir::Next,
                max_scroll_y(VIEWPORT_PX * CONTENT_PAGES, VIEWPORT_PX, 0.0, 1.0),
            )
        );
        assert!(paged > 0.0);

        app.world_mut()
            .write_message(LauncherNav::Page(PageDir::Prev));
        app.update();
        assert_eq!(scroll_y(&app, region), 0.0);

        *app.world_mut().resource_mut::<LauncherFocusMode>() = LauncherFocusMode::TextEntry(row);
        app.world_mut()
            .write_message(LauncherNav::Page(PageDir::Next));
        app.update();
        assert_eq!(
            scroll_y(&app, region),
            0.0,
            "paging is inert while a field is armed for typing"
        );
    }

    fn default_focus_app(profile: crate::platform::PlatformProfile) -> App {
        let mut app = App::new();
        app.init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .insert_resource(profile)
            .add_systems(Update, focus_default_target_system);
        app
    }

    #[test]
    fn default_focus_shows_the_ring_only_on_a_pad_first_form_factor() {
        use crate::platform::{FormFactor, PlatformProfile};
        for (form_factor, shown) in [
            (FormFactor::Desktop, false),
            (FormFactor::SteamDeck, true),
            (FormFactor::Handheld, true),
        ] {
            let mut app = default_focus_app(PlatformProfile {
                form_factor,
                ..PlatformProfile::default()
            });
            app.world_mut().spawn((TabIndex(0), DefaultFocusTarget));
            app.update();
            assert_eq!(
                app.world().resource::<InputFocusVisible>().0,
                shown,
                "{form_factor:?}"
            );
        }
    }

    #[test]
    fn default_focus_lands_once_per_spawned_screen_instance() {
        let mut app = default_focus_app(crate::platform::PlatformProfile::default());
        let target = app
            .world_mut()
            .spawn((TabIndex(0), DefaultFocusTarget))
            .id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(target));

        let elsewhere = app.world_mut().spawn(TabIndex(0)).id();
        focus_on(&mut app, elsewhere);
        app.update();
        assert_eq!(
            app.world().resource::<InputFocus>().get(),
            Some(elsewhere),
            "the default target must not steal focus back mid-screen"
        );

        app.world_mut().entity_mut(target).despawn();
        let rebuilt = app
            .world_mut()
            .spawn((TabIndex(0), DefaultFocusTarget))
            .id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(rebuilt));
    }

    #[test]
    fn a_pending_screen_change_drops_the_key_that_caused_it() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .init_resource::<NextState<LauncherState>>()
            .init_resource::<SeenKeys>()
            .add_systems(
                Update,
                (drop_keys_leaving_screen_system, collect_keys).chain(),
            );
        let window = app.world_mut().spawn(PrimaryWindow).id();

        for event in synth_key(window, KeyCode::Escape).unwrap() {
            app.world_mut().write_message(event);
        }
        app.update();
        assert_eq!(
            app.world().resource::<SeenKeys>().0.len(),
            2,
            "with no screen change pending the key reaches the screen"
        );

        app.world_mut().resource_mut::<SeenKeys>().0.clear();
        for event in synth_key(window, KeyCode::Escape).unwrap() {
            app.world_mut().write_message(event);
        }
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::ServerSelect);
        app.update();
        let seen = &app.world().resource::<SeenKeys>().0;
        assert!(
            seen.iter().all(|k| k.state == ButtonState::Released),
            "the screen being left must not hand its Escape press to the next one"
        );
        assert_eq!(
            seen.len(),
            1,
            "the release must survive or ButtonInput keeps reporting the key held"
        );
    }

    #[test]
    fn committing_a_lobby_field_sends_its_screen_one_enter() {
        let mut app = nav_app();
        let field = app
            .world_mut()
            .spawn((TabIndex(0), TextField::default(), CommitSendsEnter))
            .id();
        focus_on(&mut app, field);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert!(app.world().resource::<SeenKeys>().0.is_empty());

        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        let seen = &app.world().resource::<SeenKeys>().0;
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|k| k.logical_key == Key::Enter));
    }

    #[derive(Resource, Default)]
    struct SeenSubmits(Vec<Entity>);

    fn submit_app() -> App {
        let mut app = nav_app();
        app.init_resource::<SeenSubmits>().add_observer(
            |ev: On<TextFieldSubmitted>, mut seen: ResMut<SeenSubmits>| {
                seen.0.push(ev.entity);
            },
        );
        app
    }

    fn arm(app: &mut App, field: Entity) {
        focus_on(app, field);
        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::TextEntry(field)
        );
    }

    #[test]
    fn committing_a_field_submits_it_without_a_screen_wide_enter() {
        let mut app = submit_app();
        let field = app
            .world_mut()
            .spawn((
                TabIndex(0),
                TextField {
                    submit_on_enter: true,
                    ..default()
                },
            ))
            .id();
        arm(&mut app, field);

        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
        assert!(app.world().get::<TextEntryActive>(field).is_none());
        assert_eq!(app.world().resource::<SeenSubmits>().0, vec![field]);
        assert!(
            app.world().resource::<SeenKeys>().0.is_empty(),
            "a screen-wide Enter handler would fire its own default action too"
        );
    }

    #[test]
    fn committing_a_field_that_does_not_submit_on_enter_only_disarms_it() {
        let mut app = submit_app();
        let field = app
            .world_mut()
            .spawn((TabIndex(0), TextField::default()))
            .id();
        arm(&mut app, field);

        app.world_mut().write_message(LauncherNav::Confirm);
        app.update();
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::Navigate
        );
        assert!(app.world().resource::<SeenSubmits>().0.is_empty());
        assert!(app.world().resource::<SeenKeys>().0.is_empty());
    }
}

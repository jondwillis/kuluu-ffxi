//! The paged row list retail's item windows draw: a fixed page of fixed-height
//! rows, a page offset that is state rather than a function of the cursor, and
//! a scrollbar that reports where in the list the page sits.

mod plates;
pub(crate) use plates::{
    compact_count_node, compact_row_bar, compact_row_node, compact_slot_plate, row_value,
    set_slot_icon, spawn_compact_item_row,
};

use bevy::prelude::*;

use super::art::ClientDatCellArt;
use crate::hud::item_ui::theme;

/// Rows one page of a retail item list draws
/// (.agents/skills/retail-observe/references/2026-09-11-items-window.md).
pub const LIST_ROWS: usize = 10;

/// The icon plate on a list row.
pub const ROW_ICON_PX: f32 = 18.0;

/// A row is exactly as tall as its icon. Fixing the height is what stops a
/// label too long for its column from wrapping to a second line and growing the
/// list out from under the page.
pub const ROW_HEIGHT_PX: f32 = ROW_ICON_PX;

const ROW_GAP_PX: f32 = 5.0;

/// The list cursor's plum bar, pink at the left edge (17f frame 68; Items in
/// artifacts/kuluu-swr-alpha-20261101/c1.png).
const ROW_BAR_EDGE: Color = Color::srgb(171.0 / 255.0, 131.0 / 255.0, 175.0 / 255.0);
const ROW_BAR_BODY: Color = Color::srgb(90.0 / 255.0, 55.0 / 255.0, 100.0 / 255.0);
const ROW_BAR_TAIL: Color = Color::srgb(55.0 / 255.0, 38.0 / 255.0, 80.0 / 255.0);

const SCROLLBAR_WIDTH: Val = Val::Px(4.0);

/// First visible row of a list. Retail scrolls one row when the cursor leaves
/// the page and shifts the page along with the cursor on Left/Right, so the
/// offset is state, not a function of the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListViewport {
    pub start: usize,
}

impl ListViewport {
    pub fn max_start(total: usize) -> usize {
        total.saturating_sub(LIST_ROWS)
    }

    /// Pull the page just far enough to keep `cursor` drawn.
    pub fn follow(&mut self, cursor: usize, total: usize) {
        if cursor < self.start {
            self.start = cursor;
        } else if cursor >= self.start + LIST_ROWS {
            self.start = cursor + 1 - LIST_ROWS;
        }
        self.start = self.start.min(Self::max_start(total));
    }

    /// Left/Right: the page shifts by a full page in step with the cursor (see
    /// [`page_cursor`]), clamped at both ends, no wrap.
    pub fn page(&mut self, forward: bool, total: usize) {
        self.start = if forward {
            (self.start + LIST_ROWS).min(Self::max_start(total))
        } else {
            self.start.saturating_sub(LIST_ROWS)
        };
    }
}

/// Up/Down in a list: one row, clamped at both ends (retail: Up on the first
/// row and Down on the last stay put).
pub fn step_cursor(cursor: usize, total: usize, down: bool) -> usize {
    if down {
        (cursor + 1).min(total.saturating_sub(1))
    } else {
        cursor.saturating_sub(1)
    }
}

/// Left/Right in a list: the cursor jumps a full page, clamped.
pub fn page_cursor(cursor: usize, total: usize, forward: bool) -> usize {
    if forward {
        (cursor + LIST_ROWS).min(total.saturating_sub(1))
    } else {
        cursor.saturating_sub(LIST_ROWS)
    }
}

/// A list row's plate.
pub fn row_node() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(ROW_GAP_PX),
        height: Val::Px(ROW_HEIGHT_PX),
        flex_shrink: 0.0,
        overflow: Overflow::clip(),
        ..default()
    }
}

/// The grey bevelled slot under each row icon, measured from the reference
/// Items list (artifacts/kuluu-swr-alpha-20261101/c1.png).
const SLOT_FACE: Color = Color::srgb(107.0 / 255.0, 106.0 / 255.0, 117.0 / 255.0);
const SLOT_TOP: Color = Color::srgb(57.0 / 255.0, 56.0 / 255.0, 66.0 / 255.0);
const SLOT_LEFT: Color = Color::srgb(62.0 / 255.0, 60.0 / 255.0, 71.0 / 255.0);
const SLOT_RIGHT: Color = Color::srgb(144.0 / 255.0, 143.0 / 255.0, 154.0 / 255.0);
const SLOT_BOTTOM: Color = Color::srgb(120.0 / 255.0, 121.0 / 255.0, 131.0 / 255.0);

/// The cursor row's slot: an orange frame on the plate edges, and the face and
/// icon brightened by (1.89, 1.44, 1.36) in gamma, measured from the same capture.
const SLOT_FOCUS_FACE: Color = Color::srgb(202.0 / 255.0, 153.0 / 255.0, 159.0 / 255.0);
const SLOT_FOCUS_TOP: Color = Color::srgb(196.0 / 255.0, 94.0 / 255.0, 58.0 / 255.0);
const SLOT_FOCUS_LEFT: Color = Color::srgb(1.0, 177.0 / 255.0, 128.0 / 255.0);
const SLOT_FOCUS_RIGHT: Color = Color::srgb(1.0, 130.0 / 255.0, 104.0 / 255.0);
const SLOT_FOCUS_BOTTOM: Color = Color::srgb(192.0 / 255.0, 94.0 / 255.0, 64.0 / 255.0);
/// The face gain as a linear multiplier, for the icon's vertex colour.
const SLOT_FOCUS_ICON_GAIN: LinearRgba = LinearRgba::rgb(4.01, 2.21, 1.95);

/// The side pointer beside the gil field and the list cursor row: six
/// animation groups (zdd.14.2).
pub(crate) const POINTER_SIDE: &str = "anc     anc_s   ";
pub(crate) const POINTER_FRAMES: usize = 6;
/// The reference steps the arrow forward one group every ~68 ms: two ticks
/// of its 30 fps loop (artifacts/zdd14-2-pointer-20261101).
pub(crate) const POINTER_FRAME_SECS: f32 = 1.0 / 15.0;

/// Marks a list row's icon slot.
#[derive(Component)]
pub struct ListSlot;

/// Marks a list row's cursor bar; its row holds the cursor while it shows.
#[derive(Component)]
pub struct ListRowBar;

/// The side pointer at the cursor row's slot.
#[derive(Component)]
pub(crate) struct ListPointer;

#[derive(Component)]
struct ListPointerProvider(super::HudCursorArt);

/// One animation group of the list pointer.
#[derive(Component)]
pub(crate) struct ListPointerFrame(usize);

/// Draws the cursor row's slot focus and side pointer for every list built
/// from [`slot_plate`] and [`row_bar`]. The windows own which row has the
/// cursor; this plugin follows their bars.
pub struct ListCursorPlugin;

impl Plugin for ListCursorPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<super::menu_cell_art::SharedCursorArtPlugin>() {
            app.add_plugins(super::menu_cell_art::SharedCursorArtPlugin);
        }
        app.add_systems(
            PostUpdate,
            (
                plates::load_plates.run_if(resource_exists::<ClientDatCellArt>),
                plates::remove_dat_plates.run_if(resource_removed::<ClientDatCellArt>),
                load_list_pointer,
                sync_list_cursor,
            )
                .chain()
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

/// A row's icon slot. Rows without an item show it empty.
pub fn slot_plate() -> (ListSlot, Node, BackgroundColor, BorderColor) {
    (
        ListSlot,
        Node {
            width: Val::Px(ROW_ICON_PX),
            height: Val::Px(ROW_ICON_PX),
            flex_shrink: 0.0,
            border: UiRect {
                left: Val::Px(1.0),
                right: Val::Px(1.0),
                top: Val::Px(2.0),
                bottom: Val::Px(1.0),
            },
            ..default()
        },
        BackgroundColor(SLOT_FACE),
        slot_border(false),
    )
}

fn slot_border(focused: bool) -> BorderColor {
    if focused {
        BorderColor {
            top: SLOT_FOCUS_TOP,
            right: SLOT_FOCUS_RIGHT,
            bottom: SLOT_FOCUS_BOTTOM,
            left: SLOT_FOCUS_LEFT,
        }
    } else {
        BorderColor {
            top: SLOT_TOP,
            right: SLOT_RIGHT,
            bottom: SLOT_BOTTOM,
            left: SLOT_LEFT,
        }
    }
}

fn slot_face(focused: bool) -> Color {
    if focused {
        SLOT_FOCUS_FACE
    } else {
        SLOT_FACE
    }
}

/// The icon's vertex colour in its slot. Only RGB: the window owns alpha.
fn slot_icon_rgb(focused: bool) -> LinearRgba {
    if focused {
        SLOT_FOCUS_ICON_GAIN
    } else {
        LinearRgba::WHITE
    }
}

/// Spawns the selected side pointer and replaces it when the art source changes.
fn load_list_pointer(
    mut commands: Commands,
    art: Res<super::HudCursorArt>,
    atlas: Option<ResMut<crate::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<crate::ui_element_atlas::UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<crate::ui_element_atlas::UiAdditiveMaterial>>>,
    pointers: Query<(Entity, &ListPointerProvider)>,
) {
    if let Some((entity, provider)) = pointers.iter().next() {
        if provider.0 != *art {
            commands.entity(entity).despawn();
        }
        return;
    }
    let root = |commands: &mut Commands| {
        commands
            .spawn((
                ListPointer,
                ListPointerProvider(*art),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                GlobalZIndex(crate::hud::item_ui::WINDOW_Z + 1),
                Visibility::Hidden,
            ))
            .id()
    };
    if *art == super::HudCursorArt::Owned {
        let entity = root(&mut commands);
        commands.entity(entity).with_children(|pointer| {
            use super::style::Length;
            pointer
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(-26.0).val(),
                    top: Length::points(2.0).val(),
                    width: Length::points(24.0).val(),
                    height: Length::points(14.0).val(),
                    ..default()
                })
                .with_children(super::menu_cell_art::spawn_owned_pointer_graphic);
        });
        return;
    }
    let (Some(mut atlas), Some(dat_root), Some(mut images)) = (atlas, dat_root, images) else {
        return;
    };
    if dat_root.0.is_none() {
        return;
    }
    let groups: Option<Vec<_>> = (0..POINTER_FRAMES)
        .map(|i| atlas.ensure_element(POINTER_SIDE, i, &dat_root, &mut images))
        .collect();
    let Some(groups) = groups else {
        return;
    };
    let entity = root(&mut commands);
    commands.entity(entity).with_children(|pointer| {
        for (i, quads) in groups.into_iter().enumerate() {
            pointer
                .spawn((
                    ListPointerFrame(i),
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    Visibility::Hidden,
                ))
                .with_children(|frame| {
                    crate::ui_element_atlas::spawn_element_quads(
                        frame,
                        quads,
                        additive.as_deref_mut(),
                    )
                });
        }
    });
}

/// Styles each slot by whether its row's bar shows, and places the pointer at
/// the first focused slot's laid-out corner. The pointer is a root node: rows
/// clip their overflow, and the hand hangs outside the list.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_list_cursor(
    time: Res<Time>,
    bars: Query<(&ChildOf, &Visibility), (With<ListRowBar>, Without<ListPointer>)>,
    mut slots: Query<
        (
            &ChildOf,
            Option<&Children>,
            &UiGlobalTransform,
            &ComputedNode,
            &mut BackgroundColor,
            &mut BorderColor,
            Has<plates::PlateReady>,
        ),
        With<ListSlot>,
    >,
    mut icons: Query<&mut ImageNode>,
    art: Query<&MaterialNode<crate::ui_element_atlas::UiAlphaMaterial>, With<plates::PlateArt>>,
    mut materials: Option<ResMut<Assets<crate::ui_element_atlas::UiAlphaMaterial>>>,
    mut pointers: Query<
        (&mut Node, &mut Visibility),
        (With<ListPointer>, Without<ListRowBar>, Without<ListSlot>),
    >,
    mut frames: Query<
        (&ListPointerFrame, &mut Visibility),
        (Without<ListPointer>, Without<ListRowBar>),
    >,
) {
    let mut target = None;
    for (row, children, transform, computed, mut face, mut border, ready) in &mut slots {
        let focused = bars.iter().any(|(bar_row, shown)| {
            bar_row.parent() == row.parent() && *shown != Visibility::Hidden
        });
        // A slot in a closed window has no laid-out size; it holds no pointer.
        let laid_out = computed.size().cmpgt(Vec2::ZERO).all();
        if focused && laid_out && target.is_none() {
            let top_left = transform.translation - computed.size() / 2.0;
            target = Some(top_left * computed.inverse_scale_factor());
        }
        let want_face = if ready && !focused {
            Color::NONE
        } else {
            slot_face(focused)
        };
        if face.0 != want_face {
            face.0 = want_face;
        }
        let want = if ready && !focused {
            BorderColor::all(Color::NONE)
        } else {
            slot_border(focused)
        };
        if *border != want {
            *border = want;
        }
        let rgb = slot_icon_rgb(focused);
        for &child in children.into_iter().flatten() {
            if let (Ok(handle), Some(materials)) = (art.get(child), materials.as_deref_mut()) {
                if let Some(mut material) = materials.get_mut(&handle.0) {
                    let alpha = if focused { 0.0 } else { 1.0 };
                    if material.color.alpha != alpha {
                        material.color.alpha = alpha;
                    }
                }
            }
            if let Ok(mut icon) = icons.get_mut(child) {
                let current = icon.color.to_linear();
                if (current.red, current.green, current.blue) != (rgb.red, rgb.green, rgb.blue) {
                    icon.color = Color::LinearRgba(rgb.with_alpha(current.alpha));
                }
            }
        }
    }
    for (mut node, mut visibility) in &mut pointers {
        let want = match target {
            Some(at) => {
                let (left, top) = (Val::Px(at.x), Val::Px(at.y));
                if (node.left, node.top) != (left, top) {
                    node.left = left;
                    node.top = top;
                }
                Visibility::Inherited
            }
            None => Visibility::Hidden,
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let step = (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES;
    for (frame, mut visibility) in &mut frames {
        let want = if frame.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

/// The cursor bar behind a row, hidden until its row holds the cursor. Spawn
/// it first so the row's icon and label draw over it.
pub fn row_bar() -> (ListRowBar, Node, BackgroundGradient, Visibility) {
    (
        ListRowBar,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(0.0),
            bottom: Val::Px(0.0),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(ROW_BAR_EDGE, 0.0),
            ColorStop::percent(ROW_BAR_BODY, 8.0),
            ColorStop::percent(ROW_BAR_TAIL, 100.0),
        ])),
        Visibility::Hidden,
    )
}

/// The label column of a list row: takes the slack the other columns leave and
/// clips whatever still does not fit, rather than wrapping. The label's text
/// goes *inside* this node, because a node's clip bounds its children and not
/// its own glyphs. Text reports its whole width as its basis, so the basis
/// starts at 0 or a long name would take the fixed columns' space instead of
/// being clipped.
pub fn row_label_clip() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_width: Val::Px(0.0),
        overflow: Overflow::clip(),
        ..default()
    }
}

/// Single-line text layout for a row label.
pub fn row_label_layout() -> TextLayout {
    TextLayout {
        justify: Justify::Left,
        linebreak: LineBreak::NoWrap,
    }
}

/// Retail paints the cursor row gold and dims a row the player cannot act on
/// (a ware they cannot afford, an entry the window will not take).
pub fn row_color(cursor: bool, enabled: bool) -> Color {
    match (cursor, enabled) {
        (true, _) => theme::CURSOR,
        (false, true) => theme::TEXT,
        (false, false) => theme::FAINT,
    }
}

/// Rows one unit of wheel travel walks. A notch reports 1.0 and a trackpad
/// reports a stream of small fractions, so the carry below is what makes both
/// feel like the same list.
pub(crate) const WHEEL_ROWS_PER_UNIT: f32 = 0.12;

/// Walk `current` by the rows in `delta`, carrying the fraction that does not
/// reach a whole row. Result is clamped to `0..buffer_len`, and the carry is
/// dropped at either end so a long push does not bank travel to spend on the
/// way back.
pub fn apply_wheel_delta(
    current: usize,
    accum: f32,
    delta: f32,
    buffer_len: usize,
) -> (usize, f32) {
    if buffer_len == 0 {
        return (current, 0.0);
    }
    let mut frac = accum + delta * WHEEL_ROWS_PER_UNIT;

    let whole = frac.trunc() as i32;
    frac -= whole as f32;
    let max_rows = buffer_len.saturating_sub(1) as i32;
    let next = (current as i32 + whole).clamp(0, max_rows);

    let frac = if (next == 0 && whole < 0) || (next == max_rows && whole > 0) {
        0.0
    } else {
        frac
    };
    (next as usize, frac)
}

pub(super) fn scrollbar_track_width() -> Val {
    SCROLLBAR_WIDTH
}

/// Dock for a list frame's scrollbar. It overlays the frame's right edge, so
/// the label column keeps its full width.
pub fn scrollbar_dock() -> (Pickable, Node) {
    (
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(-2.0),
            top: Val::Px(-1.0),
            bottom: Val::Px(-1.0),
            width: Val::Px(8.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
    )
}

/// Track + thumb for a list that outgrows its page. Each caller tags its own
/// pair so two windows' scrollbars do not answer one query.
pub fn spawn_scrollbar(parent: &mut ChildSpawnerCommands, track: impl Bundle, thumb: impl Bundle) {
    parent
        .spawn((
            track,
            Node {
                width: SCROLLBAR_WIDTH,
                align_self: AlignSelf::Stretch,
                flex_shrink: 0.0,
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::CELL_BG),
        ))
        .with_children(|track| {
            track.spawn((
                thumb,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    top: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(theme::FRAME_EDGE),
            ));
        });
}

/// Where the thumb sits and how much of the list the page covers, as fractions
/// of the track. `None` for a list that fits on one page and so has no bar.
pub fn thumb_geometry(start: usize, total: usize) -> Option<(f32, f32)> {
    thumb_geometry_for(start, total, LIST_ROWS)
}

pub(super) fn thumb_geometry_for(
    start: usize,
    total: usize,
    page_size: usize,
) -> Option<(f32, f32)> {
    (total > page_size).then(|| (start as f32 / total as f32, page_size as f32 / total as f32))
}

/// Drive a scrollbar spawned by [`spawn_scrollbar`] from the page it reports.
pub fn apply_scrollbar(track: &mut Mut<Node>, thumb: &mut Mut<Node>, start: usize, total: usize) {
    apply_scrollbar_page(track, thumb, start, total, LIST_ROWS);
}

/// Supply the visible row count when a shared list has a nonstandard page size.
pub fn apply_scrollbar_page(
    track: &mut Mut<Node>,
    thumb: &mut Mut<Node>,
    start: usize,
    total: usize,
    page_size: usize,
) {
    let Some((top, height)) = thumb_geometry_for(start, total, page_size) else {
        if track.display != Display::None {
            track.display = Display::None;
        }
        return;
    };
    if track.display != Display::Flex {
        track.display = Display::Flex;
    }
    let top = Val::Percent(top * 100.0);
    let height = Val::Percent(height * 100.0);
    if thumb.top != top {
        thumb.top = top;
    }
    if thumb.height != height {
        thumb.height = height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_cursor_omits_menu_cell_art_and_reuses_shared_provider() {
        let mut app = App::new();
        app.add_plugins(ListCursorPlugin);
        assert!(app.is_plugin_added::<super::super::menu_cell_art::SharedCursorArtPlugin>());
        assert!(!app.is_plugin_added::<super::super::menu_cell_art::MenuCellArtPlugin>());
        app.add_plugins(super::super::menu_cell_art::MenuCellArtPlugin);
        assert!(app.is_plugin_added::<super::super::menu_cell_art::SharedCursorArtPlugin>());
    }

    #[test]
    fn dat_pointer_selection_loads_frames_and_releases_them_on_replacement() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<crate::ui_element_atlas::UiElementAtlas>()
            .insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .insert_resource(super::super::HudCursorArt::ClientDat)
            .add_systems(Update, load_list_pointer);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ListPointerFrame>()
                .iter(app.world())
                .count(),
            POINTER_FRAMES
        );
        *app.world_mut().resource_mut::<super::super::HudCursorArt>() =
            super::super::HudCursorArt::Owned;
        app.update();
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ListPointerFrame>()
                .iter(app.world())
                .count(),
            0
        );
        let provider = app
            .world_mut()
            .query::<&ListPointerProvider>()
            .single(app.world())
            .unwrap();
        assert_eq!(provider.0, super::super::HudCursorArt::Owned);
    }

    #[test]
    fn pointer_provider_replaces_owned_art_when_selection_changes() {
        let mut app = App::new();
        app.init_resource::<super::super::HudCursorArt>()
            .add_systems(Update, load_list_pointer);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ListPointerProvider>()
                .iter(app.world())
                .count(),
            1
        );
        *app.world_mut().resource_mut::<super::super::HudCursorArt>() =
            super::super::HudCursorArt::ClientDat;
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ListPointerProvider>()
                .iter(app.world())
                .count(),
            0
        );
        *app.world_mut().resource_mut::<super::super::HudCursorArt>() =
            super::super::HudCursorArt::Owned;
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ListPointerProvider>()
                .iter(app.world())
                .count(),
            1
        );
    }

    #[test]
    fn the_page_follows_the_cursor_one_row_at_a_time() {
        const TOTAL: usize = 30;
        let mut v = ListViewport::default();
        v.follow(LIST_ROWS - 1, TOTAL);
        assert_eq!(v.start, 0, "the last drawn row needs no scroll");
        v.follow(LIST_ROWS, TOTAL);
        assert_eq!(v.start, 1, "one past the page scrolls by one row");
        v.follow(0, TOTAL);
        assert_eq!(v.start, 0, "moving above the page scrolls back up");
    }

    #[test]
    fn a_shrinking_list_pulls_the_page_back() {
        let mut v = ListViewport { start: 12 };
        v.follow(0, 4);
        assert_eq!(v.start, 0, "a list that fits has nothing to scroll");
    }

    #[test]
    fn a_list_that_fits_draws_no_scrollbar() {
        assert_eq!(thumb_geometry(0, LIST_ROWS), None);
        let (top, height) = thumb_geometry(0, LIST_ROWS * 2).expect("scrollable");
        assert_eq!((top, height), (0.0, 0.5));
        let (top, _) = thumb_geometry(LIST_ROWS, LIST_ROWS * 2).expect("scrollable");
        assert_eq!(top, 0.5, "the thumb sits where the page does");
    }

    /// The list's height must not depend on what is in it: a name too long for
    /// its column is clipped on its row instead of wrapping onto a second line
    /// and pushing the rows below it down.
    #[test]
    fn a_row_is_a_fixed_height_and_its_label_does_not_wrap() {
        assert_eq!(row_node().height, Val::Px(ROW_HEIGHT_PX));
        assert_eq!(row_node().overflow, Overflow::clip());
        assert_eq!(row_label_layout().linebreak, LineBreak::NoWrap);
        assert_eq!(row_label_clip().overflow, Overflow::clip());
        assert_eq!(
            row_label_clip().flex_basis,
            Val::Px(0.0),
            "a long label may not take the fixed columns' space"
        );
    }

    #[test]
    fn a_row_the_player_cannot_act_on_dims_and_the_cursor_row_stays_gold() {
        assert_eq!(row_color(false, true), theme::TEXT);
        assert_eq!(row_color(false, false), theme::FAINT);
        assert_eq!(row_color(true, false), theme::CURSOR);
    }

    /// Only the slot whose row shows its bar takes the focus art; its icon
    /// brightens and keeps the alpha its window gave it.
    #[test]
    fn the_cursor_slot_follows_the_row_bar() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        let mut slots = Vec::new();
        let mut icons = Vec::new();
        for shown in [false, true] {
            let row = world.spawn(row_node()).id();
            let mut bar = row_bar();
            if shown {
                bar.3 = Visibility::Inherited;
            }
            world.spawn((bar, ChildOf(row)));
            let slot = world.spawn((slot_plate(), laid_out(), ChildOf(row))).id();
            let icon = world
                .spawn((
                    ImageNode {
                        color: Color::WHITE.with_alpha(0.5),
                        ..default()
                    },
                    ChildOf(slot),
                ))
                .id();
            slots.push(slot);
            icons.push(icon);
        }
        let pointer = world
            .spawn((ListPointer, Node::default(), Visibility::Hidden))
            .id();
        world.run_system_once(sync_list_cursor).unwrap();
        assert_eq!(
            world.get::<Visibility>(pointer),
            Some(&Visibility::Inherited),
            "the pointer shows at the cursor slot"
        );
        let face = |e| world.get::<BackgroundColor>(e).unwrap().0;
        assert_eq!(face(slots[0]), SLOT_FACE);
        assert_eq!(face(slots[1]), SLOT_FOCUS_FACE);
        assert_eq!(
            *world.get::<BorderColor>(slots[1]).unwrap(),
            slot_border(true)
        );
        let tint = |e| world.get::<ImageNode>(e).unwrap().color.to_linear();
        assert_eq!(tint(icons[0]), LinearRgba::WHITE.with_alpha(0.5));
        assert_eq!(tint(icons[1]), SLOT_FOCUS_ICON_GAIN.with_alpha(0.5));
    }

    #[test]
    fn an_empty_slot_can_anchor_the_cursor_without_an_icon_child() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        let row = world.spawn(row_node()).id();
        let mut bar = row_bar();
        bar.3 = Visibility::Inherited;
        world.spawn((bar, ChildOf(row)));
        let slot = world.spawn((slot_plate(), laid_out(), ChildOf(row))).id();
        let pointer = world
            .spawn((ListPointer, Node::default(), Visibility::Hidden))
            .id();
        world.run_system_once(sync_list_cursor).unwrap();
        assert_eq!(
            world.get::<Visibility>(pointer),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            world.get::<BackgroundColor>(slot).unwrap().0,
            SLOT_FOCUS_FACE
        );
    }

    /// A closed window keeps its last cursor row. Its slots have no layout,
    /// so the pointer must not show at the window's origin.
    #[test]
    fn a_slot_without_layout_holds_no_pointer() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        let row = world.spawn(row_node()).id();
        let mut bar = row_bar();
        bar.3 = Visibility::Inherited;
        world.spawn((bar, ChildOf(row)));
        world.spawn((slot_plate(), ChildOf(row)));
        let pointer = world
            .spawn((ListPointer, Node::default(), Visibility::Inherited))
            .id();
        world.run_system_once(sync_list_cursor).unwrap();
        assert_eq!(world.get::<Visibility>(pointer), Some(&Visibility::Hidden));
    }

    fn laid_out() -> ComputedNode {
        ComputedNode {
            size: Vec2::splat(16.0),
            ..default()
        }
    }

    #[test]
    fn cursor_steps_clamp_at_both_ends() {
        assert_eq!(step_cursor(0, 30, false), 0);
        assert_eq!(step_cursor(29, 30, true), 29);
        assert_eq!(page_cursor(0, 30, true), LIST_ROWS);
        assert_eq!(page_cursor(25, 30, true), 29);
        assert_eq!(page_cursor(5, 30, false), 0);
    }
}

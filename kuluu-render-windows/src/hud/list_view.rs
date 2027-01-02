//! The paged row list the reference item windows draw: a fixed page of fixed-height
//! rows, a page offset that is state rather than a function of the cursor, and
//! a scrollbar that reports where in the list the page sits.

mod grip;
mod plates;
pub use grip::ScrollGripDrag;
pub(crate) use grip::{add_scroll_grip, ScrollGripKey, ScrollStep};
#[cfg(test)]
pub(crate) use plates::CompactSlot;
pub(crate) use plates::{
    compact_count_node, compact_icon_node, compact_row_bar, compact_row_node, compact_slot_plate,
    item_text_style, list_heading_style, list_row_text_style, row_value, set_slot_icon,
    slanted_value, slanted_value_style, spawn_compact_item_row, storage_heading_label,
    storage_heading_style, STORAGE_HEADING_SIZE,
};

use crate::hud::style::pt;
use bevy::prelude::*;

use super::art::ClientDatCellArt;
use crate::hud::chrome::{menu_frame, PanelChrome};
use crate::hud::item_ui::theme;
pub use kuluu_render_ui::list_cursor::{
    page_cursor, step_cursor, ListViewport, LIST_ROWS, POINTER_FRAMES, POINTER_FRAME_SECS,
};
use kuluu_render_ui::pointer_marks::FocusedRowCell;

/// The icon plate on a list row.
pub const ROW_ICON_PX: f32 = 18.0;

/// A row is exactly as tall as its icon. Fixing the height is what stops a
/// label too long for its column from wrapping to a second line and growing the
/// list out from under the page.
pub const ROW_HEIGHT_PX: f32 = ROW_ICON_PX;

const ROW_GAP_PX: f32 = 5.0;
/// Room between a list box's rows and its scroll bar.
const RAIL_GAP_PX: f32 = 4.0;

/// The list cursor's plum bar, pink at the left edge (as in the Items list).
const ROW_BAR_EDGE: Color = Color::srgb_u8(171, 131, 175);
const ROW_BAR_BODY: Color = Color::srgb_u8(90, 55, 100);
const ROW_BAR_TAIL: Color = Color::srgb_u8(55, 38, 80);

/// The dark red cursor bar of the name lists (Blacklist, Linkshell Concierge), which
/// is not the plum of the item and spell lists.
const NAME_BAR_EDGE: Color = Color::srgb_u8(120, 66, 63);
const NAME_BAR_BODY: Color = Color::srgb_u8(112, 58, 58);
const NAME_BAR_TAIL: Color = Color::srgb_u8(108, 53, 53);

/// A column header bar under the cursor, from left to right.
const HEADER_FOCUS_STOPS: [Color; 3] = [
    Color::srgb_u8(215, 160, 158),
    Color::srgb_u8(185, 115, 113),
    Color::srgb_u8(150, 78, 76),
];
/// The pale bar a column header keeps while the cursor is elsewhere.
const HEADER_REST_STOPS: [Color; 3] = [
    Color::srgb_u8(130, 126, 150),
    Color::srgb_u8(104, 86, 110),
    Color::srgb_u8(60, 40, 63),
];

const SCROLLBAR_WIDTH: Val = crate::hud::style::space::SCROLL_BAR_WIDTH.val();

/// The space a box of item rows keeps inside its frame.
pub(crate) fn list_box_padding() -> UiRect {
    UiRect::axes(pt(2.0), pt(3.0))
}

/// The frame of a box of item rows. The rows stand one row height apart.
pub(crate) fn list_box_frame() -> (Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (mut node, fill, border) = menu_frame();
    node.padding = list_box_padding();
    node.flex_direction = FlexDirection::Column;
    node.row_gap = pt(0.0);
    (node, fill, border)
}

/// A list row's plate.
pub fn row_node() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: pt(ROW_GAP_PX),
        height: pt(ROW_HEIGHT_PX),
        flex_shrink: 0.0,
        overflow: Overflow::clip(),
        ..default()
    }
}

/// The grey bevelled slot under each row icon, measured from the reference
/// Items list.
const SLOT_FACE: Color = Color::srgb_u8(107, 106, 117);
const SLOT_TOP: Color = Color::srgb_u8(57, 56, 66);
const SLOT_LEFT: Color = Color::srgb_u8(62, 60, 71);
const SLOT_RIGHT: Color = Color::srgb_u8(144, 143, 154);
const SLOT_BOTTOM: Color = Color::srgb_u8(120, 121, 131);

/// The cursor row's slot: an orange frame on the plate edges, and the face and
/// icon brightened by (1.89, 1.44, 1.36) in gamma, measured from the same capture.
const SLOT_FOCUS_FACE: Color = Color::srgb_u8(202, 153, 159);
const SLOT_FOCUS_TOP: Color = Color::srgb_u8(196, 94, 58);
const SLOT_FOCUS_LEFT: Color = Color::srgb_u8(255, 177, 128);
const SLOT_FOCUS_RIGHT: Color = Color::srgb_u8(255, 130, 104);
const SLOT_FOCUS_BOTTOM: Color = Color::srgb_u8(192, 94, 64);
/// The face gain as a linear multiplier, for the icon's vertex colour.
const SLOT_FOCUS_ICON_GAIN: LinearRgba = LinearRgba::rgb(4.01, 2.21, 1.95);

/// The side pointer beside the gil field and the list cursor row: six
/// animation groups.
pub(crate) const POINTER_SIDE: &str = "anc     anc_s   ";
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
            width: pt(ROW_ICON_PX),
            height: pt(ROW_ICON_PX),
            flex_shrink: 0.0,
            border: UiRect {
                left: pt(1.0),
                right: pt(1.0),
                top: pt(2.0),
                bottom: pt(1.0),
            },
            ..default()
        },
        BackgroundColor(SLOT_FACE),
        slot_border(false),
    )
}

/// The slot plate of an item card, `side` square, with `icon` over the whole
/// of it. The owner fills or hides the icon only. A detail card also hides the
/// plate of an empty icon. `icon` carries the `ImageNode`.
pub(super) fn spawn_item_plate(parent: &mut ChildSpawnerCommands, side: Val, icon: impl Bundle) {
    let (slot, mut node, face, edge) = slot_plate();
    node.width = side;
    node.height = side;
    parent
        .spawn((slot, node, face, edge))
        .with_children(|plate| {
            plate.spawn((
                icon,
                // Over the plate's border as well as its face.
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(-1.0),
                    top: pt(-2.0),
                    width: side,
                    height: side,
                    ..default()
                },
            ));
        });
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
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>>,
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
                    left: Length::points(-2.0 - super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
                    top: Val::ZERO,
                    width: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.x).val(),
                    height: Length::points(super::menu_cell_art::OWNED_POINTER_SIZE.y).val(),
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
                    kuluu_render_ui::ui_element_atlas::spawn_element_quads(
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
    mut commands: Commands,
    marked: Query<Entity, With<FocusedRowCell>>,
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
    art: Query<
        &MaterialNode<kuluu_render_ui::ui_element_atlas::UiAlphaMaterial>,
        With<plates::PlateArt>,
    >,
    mut materials: Option<ResMut<Assets<kuluu_render_ui::ui_element_atlas::UiAlphaMaterial>>>,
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
    let mut target_row = None;
    for (row, children, transform, computed, mut face, mut border, ready) in &mut slots {
        let focused = bars.iter().any(|(bar_row, shown)| {
            bar_row.parent() == row.parent() && *shown != Visibility::Hidden
        });
        // A slot in a closed window has no laid-out size; it holds no pointer.
        let laid_out = computed.size().cmpgt(Vec2::ZERO).all();
        if focused && laid_out && target.is_none() {
            let top_left = transform.translation - computed.size() / 2.0;
            target = Some(top_left * computed.inverse_scale_factor());
            target_row = Some(row.parent());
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
    for row in &marked {
        if Some(row) != target_row {
            commands.entity(row).remove::<FocusedRowCell>();
        }
    }
    if let Some(row) = target_row.filter(|&row| !marked.contains(row)) {
        commands.entity(row).insert(FocusedRowCell);
    }
    for (mut node, mut visibility) in &mut pointers {
        let want = match target {
            Some(at) => {
                let (left, top) = (pt(at.x), pt(at.y));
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

/// A node laid over its whole row, out of the row's flow, for a bar drawn behind the parts.
pub(crate) fn row_overlay_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(0.0),
        right: pt(0.0),
        top: pt(0.0),
        bottom: pt(0.0),
        ..default()
    }
}

/// The cursor bar behind a row, hidden until its row holds the cursor. Spawn
/// it first so the row's icon and label draw over it.
pub fn row_bar() -> (ListRowBar, Node, BackgroundGradient, Visibility) {
    (
        ListRowBar,
        row_overlay_node(),
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(ROW_BAR_EDGE, 0.0),
            ColorStop::percent(ROW_BAR_BODY, 8.0),
            ColorStop::percent(ROW_BAR_TAIL, 100.0),
        ])),
        Visibility::Hidden,
    )
}

/// The dim red-brown band the reference draws behind the cursor row of its
/// name and text lists.
pub(crate) fn cursor_band() -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_right(vec![
        ColorStop::percent(NAME_BAR_EDGE, 0.0),
        ColorStop::percent(NAME_BAR_BODY, 8.0),
        ColorStop::percent(NAME_BAR_TAIL, 100.0),
    ]))
}

/// [`row_bar`] in the dark red of the name lists.
fn name_row_bar() -> (ListRowBar, Node, BackgroundGradient, Visibility) {
    let (bar, node, _, visibility) = row_bar();
    let fill = cursor_band();
    (bar, node, fill, visibility)
}

/// A row of a name list (Blacklist, Friend List, Linkshell Concierge): `node`, with the name bar
/// behind its content while it holds the cursor. The caller spawns the content as its children.
pub(crate) fn spawn_name_row<'a>(
    list: &'a mut ChildSpawnerCommands,
    node: Node,
    on_cursor: bool,
) -> EntityCommands<'a> {
    let mut row = list.spawn(node);
    if on_cursor {
        row.with_children(|row| {
            let (bar, node, fill, _) = name_row_bar();
            row.spawn((bar, node, fill, Visibility::Inherited));
        });
    }
    row
}

/// Marks the bar behind a list's header row.
#[derive(Component)]
pub(crate) struct ColumnHeaderBar;

/// The fill of a header row's bar: red under the cursor, pale otherwise.
pub(crate) fn header_fill(on_cursor: bool) -> BackgroundGradient {
    let [left, middle, right] = if on_cursor {
        HEADER_FOCUS_STOPS
    } else {
        HEADER_REST_STOPS
    };
    BackgroundGradient::from(LinearGradient::to_right(vec![
        ColorStop::percent(left, 0.0),
        ColorStop::percent(middle, 50.0),
        ColorStop::percent(right, 100.0),
    ]))
}

/// A header row's label with the arrow that shows it opens a choice.
pub(crate) fn header_label(label: &str) -> String {
    format!("{label}\u{25b8}")
}

/// Spawns the bar behind a header row: red under the cursor, pale otherwise.
/// Only the red bar is a [`ListRowBar`]. Spawn it before the row's labels.
pub(crate) fn spawn_column_header_bar(row: &mut ChildSpawnerCommands, on_cursor: bool) {
    let (bar, node, _, _) = row_bar();
    let mut entity = row.spawn((ColumnHeaderBar, node, header_fill(on_cursor)));
    if on_cursor {
        entity.insert(bar);
    }
}

/// Sets a header row's label at its right end.
pub(crate) fn place_header_label(node: &mut Node) {
    node.justify_content = JustifyContent::FlexEnd;
    node.padding = UiRect::horizontal(pt(ROW_GAP_PX));
}

/// The bar and label of a header row placed by [`place_header_label`].
pub(crate) fn spawn_list_header_parts(
    row: &mut ChildSpawnerCommands,
    label: &str,
    on_cursor: bool,
) {
    spawn_column_header_bar(row, on_cursor);
    row.spawn((
        Text::new(label),
        crate::hud::style::text_font(crate::hud::style::text_size::BODY.pt()),
        TextColor(theme::TEXT),
        row_label_layout(),
    ));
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
        flex_basis: pt(0.0),
        min_width: pt(0.0),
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

/// Whether the row under an item list's cursor stays lit. A count prompt takes
/// the cursor, so the list under it lights no row and draws no pointer.
pub(crate) fn row_lit(on_cursor: bool, count_prompt_open: bool) -> bool {
    on_cursor && !count_prompt_open
}

/// A list row's text colour: dim for a row the player cannot act on (a ware
/// they cannot afford, an entry the window will not take). The cursor does
/// not change it; the cursor bar and the pointer mark the row.
pub fn row_color(enabled: bool) -> Color {
    if enabled {
        theme::LIST_TEXT
    } else {
        theme::DISABLED_LIST_TEXT
    }
}

/// The name colour of a list row. `child_open` marks the row an open count, price or answer
/// step acts on, which reads orange on the reference until the step closes.
pub fn name_color(enabled: bool, child_open: bool) -> Color {
    if child_open {
        theme::PICKED_NAME
    } else {
        row_color(enabled)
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
            right: pt(-2.0),
            top: pt(-1.0),
            bottom: pt(-1.0),
            width: pt(8.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
    )
}

/// Room between an item list box and the row of boxes under it, as the reference shop and bazaar
/// draw them at 1280x720.
pub(crate) const UNDER_LIST_ROW_GAP: crate::hud::style::Length =
    crate::hud::style::space::GUTTER.times(2.0);
/// Room between the gil box and the card beside it.
pub(crate) const UNDER_LIST_COLUMN_GAP: crate::hud::style::Length =
    crate::hud::style::space::GUTTER;

/// [`spawn_scrollbar`] in a rail that keeps its room while the list fits, so the row values stay
/// in place.
pub(crate) fn spawn_railed_scrollbar(
    parent: &mut ChildSpawnerCommands,
    track: impl Bundle,
    thumb: impl Bundle,
) {
    parent
        .spawn(Node {
            width: SCROLLBAR_WIDTH,
            align_self: AlignSelf::Stretch,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|rail| spawn_scrollbar(rail, track, thumb));
}

/// [`list_box_frame`] with its rows beside the scroll bar's rail.
pub(crate) fn scrolled_list_box_frame() -> (Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (mut node, fill, border) = list_box_frame();
    node.flex_direction = FlexDirection::Row;
    node.column_gap = pt(RAIL_GAP_PX);
    (node, fill, border)
}

/// Spawns the rows of a [`scrolled_list_box_frame`] and [`spawn_railed_scrollbar`] at their right.
pub(crate) fn spawn_scrolled_rows(
    frame: &mut ChildSpawnerCommands,
    track: impl Bundle,
    thumb: impl Bundle,
    rows: impl FnOnce(&mut ChildSpawnerCommands),
) {
    frame
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            min_width: pt(0.0),
            ..default()
        })
        .with_children(rows);
    spawn_railed_scrollbar(frame, track, thumb);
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
            BackgroundColor(list_bar_colors().0),
        ))
        .with_children(|track| {
            track.spawn((
                thumb,
                kuluu_render_ui::pointer_marks::ScrollGrip,
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(0.0),
                    width: Val::Percent(100.0),
                    top: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(list_bar_colors().1),
            ));
        });
}

/// The shared grip on a window that redraws its whole list: `track` places the bar, and the
/// thumb covers `page` of `total` rows from `start`. A list that fits gets no bar.
pub(crate) fn spawn_page_scrollbar(
    parent: &mut ChildSpawnerCommands,
    track: Node,
    (track_color, thumb_color): (Color, Color),
    key: ScrollGripKey,
    start: usize,
    total: usize,
    page: usize,
) {
    spawn_page_thumb(
        parent,
        track,
        (track_color, thumb_color),
        (key, kuluu_render_ui::pointer_marks::ScrollGrip),
        start,
        total,
        page,
    );
}

/// [`spawn_page_scrollbar`] with no grip, for a list that the pointer cannot drag.
pub(crate) fn spawn_still_page_scrollbar(
    parent: &mut ChildSpawnerCommands,
    track: Node,
    colors: (Color, Color),
    start: usize,
    total: usize,
    page: usize,
) {
    spawn_page_thumb(parent, track, colors, (), start, total, page);
}

fn spawn_page_thumb(
    parent: &mut ChildSpawnerCommands,
    track: Node,
    (track_color, thumb_color): (Color, Color),
    thumb: impl Bundle,
    start: usize,
    total: usize,
    page: usize,
) {
    let Some((top, height)) = thumb_geometry_for(start, total, page) else {
        return;
    };
    parent
        .spawn((track, BackgroundColor(track_color)))
        .with_children(|track| {
            track.spawn((
                thumb,
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(0.0),
                    width: Val::Percent(100.0),
                    top: Val::Percent(top * 100.0),
                    height: Val::Percent(height * 100.0),
                    ..default()
                },
                BackgroundColor(thumb_color),
            ));
        });
}

/// Track and thumb colours of every list bar.
pub(crate) const fn list_bar_colors() -> (Color, Color) {
    (theme::SCROLL_TRACK, theme::SCROLL_THUMB)
}

/// [`spawn_page_scrollbar`] docked on a list frame's right edge, in the list colours.
pub(crate) fn spawn_docked_page_scrollbar(
    frame: &mut ChildSpawnerCommands,
    key: ScrollGripKey,
    start: usize,
    total: usize,
    page: usize,
) {
    frame
        .spawn((scrollbar_dock(), ZIndex(1)))
        .with_children(|dock| {
            spawn_page_scrollbar(
                dock,
                Node {
                    width: SCROLLBAR_WIDTH,
                    align_self: AlignSelf::Stretch,
                    ..default()
                },
                list_bar_colors(),
                key,
                start,
                total,
                page,
            );
        });
}

/// Where the thumb sits and how much of the list the page covers, as fractions
/// of the track. `None` for a list that fits on one page and so has no bar.
/// The thumb stops at the track end, so a short last page does not push it out.
pub fn thumb_geometry(start: usize, total: usize) -> Option<(f32, f32)> {
    thumb_geometry_for(start, total, LIST_ROWS)
}

pub(super) fn thumb_geometry_for(
    start: usize,
    total: usize,
    page_size: usize,
) -> Option<(f32, f32)> {
    (total > page_size).then(|| {
        let height = page_size as f32 / total as f32;
        ((start as f32 / total as f32).min(1.0 - height), height)
    })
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

/// The width of the track under the first node filled with `thumb`.
#[cfg(test)]
pub(crate) fn drawn_bar_width(world: &mut World, thumb: Color) -> Option<Val> {
    let track = world
        .query::<(&BackgroundColor, &ChildOf)>()
        .iter(world)
        .find(|(fill, _)| fill.0 == thumb)
        .map(|(_, child_of)| child_of.parent())?;
    world.get::<Node>(track).map(|node| node.width)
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
    fn list_bars_draw_the_reference_track_and_thumb() {
        assert_eq!(
            list_bar_colors(),
            (Color::srgb_u8(118, 114, 166), Color::srgb_u8(255, 222, 228))
        );
        #[derive(Component)]
        struct Track;
        #[derive(Component)]
        struct Thumb;
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_scrollbar(parent, Track, Thumb);
            });
        });
        app.update();
        let world = app.world_mut();
        let track = world
            .query_filtered::<&BackgroundColor, With<Track>>()
            .single(world)
            .unwrap()
            .0;
        let thumb = world
            .query_filtered::<&BackgroundColor, With<Thumb>>()
            .single(world)
            .unwrap()
            .0;
        assert_eq!((track, thumb), list_bar_colors());
    }

    #[test]
    fn dat_pointer_selection_loads_frames_and_releases_them_on_replacement() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>()
            .insert_resource(kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(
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
    fn a_scroll_bar_takes_the_shared_width() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_scrollbar(parent, ListTrackProbe, ());
            });
        });
        app.update();
        let world = app.world_mut();
        let track = world
            .query_filtered::<&Node, With<ListTrackProbe>>()
            .single(world)
            .unwrap();
        assert_eq!(
            track.width,
            crate::hud::style::space::SCROLL_BAR_WIDTH.val()
        );
        assert_eq!(scrollbar_track_width(), track.width);
    }

    #[derive(Component)]
    struct ListTrackProbe;

    #[test]
    fn a_list_that_fits_draws_no_scrollbar() {
        assert_eq!(thumb_geometry(0, LIST_ROWS), None);
        let (top, height) = thumb_geometry(0, LIST_ROWS * 2).expect("scrollable");
        assert_eq!((top, height), (0.0, 0.5));
        let (top, _) = thumb_geometry(LIST_ROWS, LIST_ROWS * 2).expect("scrollable");
        assert_eq!(top, 0.5, "the thumb sits where the page does");
    }

    #[test]
    fn the_thumb_never_passes_the_track_end() {
        // A list that turns whole pages starts its last page past `total - page`.
        for (total, page) in [(13, 9), (10, 9), (55, 14)] {
            for start in (0..total).step_by(page) {
                let (top, height) = thumb_geometry_for(start, total, page).expect("scrollable");
                assert!(top + height <= 1.0, "{start} of {total}: {top} + {height}");
            }
            let last = (total - 1) / page * page;
            let (top, height) = thumb_geometry_for(last, total, page).expect("scrollable");
            assert_eq!(
                top + height,
                1.0,
                "the last page reaches the end of {total}"
            );
        }
    }

    /// The list's height must not depend on what is in it: a name too long for
    /// its column is clipped on its row instead of wrapping onto a second line
    /// and pushing the rows below it down.
    #[test]
    fn a_row_is_a_fixed_height_and_its_label_does_not_wrap() {
        assert_eq!(row_node().height, pt(ROW_HEIGHT_PX));
        assert_eq!(row_node().overflow, Overflow::clip());
        assert_eq!(row_label_layout().linebreak, LineBreak::NoWrap);
        assert_eq!(row_label_clip().overflow, Overflow::clip());
        assert_eq!(
            row_label_clip().flex_basis,
            pt(0.0),
            "a long label may not take the fixed columns' space"
        );
    }

    #[test]
    fn a_row_the_player_cannot_act_on_dims_and_no_row_takes_a_cursor_colour() {
        assert_eq!(row_color(true), theme::LIST_TEXT);
        assert_eq!(row_color(false), theme::DISABLED_LIST_TEXT);
    }

    /// A plain name is the brightest row ink, as on the reference, then the usable yellow, the
    /// worn green and the dimmed rows.
    #[test]
    fn coloured_and_dimmed_names_stay_below_a_plain_one() {
        use crate::hud::item_ui;
        let light = |color: Color| color.to_linear().luminance();
        let inks = [
            theme::LIST_TEXT,
            item_ui::USABLE,
            item_ui::EQUIPPED,
            theme::DISABLED_LIST_TEXT,
        ];
        assert!(inks.windows(2).all(|pair| light(pair[0]) > light(pair[1])));
    }

    /// Only the slot whose row shows its bar takes the focus art; its icon
    /// brightens and keeps the alpha its window gave it.
    #[test]
    fn a_name_row_bar_is_a_row_bar_in_its_own_colour() {
        let (_, node, fill, visibility) = name_row_bar();
        let (_, plum_node, plum_fill, plum_visibility) = row_bar();
        assert_eq!((node, visibility), (plum_node, plum_visibility));
        assert_ne!(fill, plum_fill);
    }

    #[test]
    fn only_the_header_under_the_cursor_is_a_row_bar() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|list| {
                list.spawn(row_node())
                    .with_children(|row| spawn_column_header_bar(row, true));
                list.spawn(row_node())
                    .with_children(|row| spawn_list_header_parts(row, "Type", false));
            });
        });
        app.update();
        let mut bars = app
            .world_mut()
            .query_filtered::<(&BackgroundGradient, Has<ListRowBar>), With<ColumnHeaderBar>>();
        let mut found: Vec<(bool, bool)> = bars
            .iter(app.world())
            .map(|(fill, row_bar)| (row_bar, *fill == header_fill(row_bar)))
            .collect();
        found.sort_unstable();
        assert_eq!(found, [(false, true), (true, true)]);
    }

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

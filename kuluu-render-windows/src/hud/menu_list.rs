//! The shared menu list.
//!
//! A menu list is a column of rows inside a frame that its owner provides.
//! The owner writes a [`MenuList`] on the list node; [`draw_menu_lists`]
//! draws every list from it. The row treatment is therefore one contract:
//! font labels at a fixed pitch, the focus colour and the side pointer on the
//! cursor row, dim labels on disabled rows, and a mark on a row that opens a
//! list sideways. A row can ask for a pill button, or for a slot pill, which
//! shows the row when it has no label. A list that asks a question shows it on the first line, with
//! the answers side by side under it. A list can change how it marks the
//! cursor row, and a row can draw its label in coloured spans.
//!
//! A list owns no menu state and reads no input. Its owner keeps the cursor,
//! and adds its own components to the rows for pointer hits.

mod row_badge;
mod slot_pill;
#[cfg(test)]
pub(super) use slot_pill::slot_label_room;

use bevy::ecs::system::EntityCommands;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};
use bevy::ui_widgets::Button;

use super::chrome::{menu_frame, spawn_title_row, PanelChrome};
use super::icon_cell::{add_icon_cells, sync_line_runs, IconShadow, LineRun, RunChild, RunStyle};
use super::item_grid;
use super::list_view;
use super::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use super::pixel_shape::{self, Span};
use super::style::{self, theme, Length};
use super::typography::{MenuLabelFace, ProportionalFace};
use kuluu_render_ui::ui_font::{drawable_text, tint_runs, TextRun};

#[cfg(test)]
pub(super) use row_badge::BADGE_SIZE;

/// Row pitch of every menu list.
pub(super) const ROW_HEIGHT: Length = Length::points(16.0);
/// The pitch of a list whose rows each draw a 16-point picture, as the
/// reference piece list of Edit Equip. Set spaces them.
pub(super) const ICON_ROW_HEIGHT: Length = ROW_HEIGHT.plus(style::space::GUTTER);
/// Room at each row's left before the focus bar. The side pointer hangs
/// past it over the frame edge, as the reference pointer does, so the
/// labels keep the reference pane width.
const POINTER_ROOM: Length = Length::points(4.0);
/// Room at each row's right, and between the parts of a row.
pub(super) const ROW_END: Length = Length::points(6.0);
pub(super) const LABEL_SIZE: Length = Length::points(12.5);
const NOTE_SIZE: Length = Length::points(10.0);
/// The line pitch of a wrapping label, and the hang of its later lines, as the
/// reference Wide Scan list draws a two-line name at 1280x720.
pub(super) const WRAPPED_LINE_HEIGHT: Length = Length::points(12.0);
const WRAPPED_INDENT: Length = Length::points(3.0);
/// The least height of each row of a list built with [`spawn_wrapping_slots`].
#[derive(Component, Clone, Copy, PartialEq)]
pub(super) struct RowPitch(pub Length);
/// Marks a row that opens a list with the right key.
const SIDEWAYS_MARK: &str = ">";
const PILL_SIDEWAYS_MARK: &str = "\u{25ba}";
/// Room between a question and its answers.
const QUESTION_GAP: Length = Length::points(24.0);
/// The reference's in-game question box, 252 by 88 at 1280x720, with the
/// question at its top left and Yes and No at its lower right
/// (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json).
pub(super) const QUESTION_BOX_WIDTH: Length = style::space::PANEL_WIDTH.times(2.25);
pub(super) const QUESTION_BOX_HEIGHT: Length = Length::points(88.0);
/// The reference Raise box, 112 by 64 at 1280x720: two question lines 14 apart
/// over two stacked pills.
pub(super) const STACKED_QUESTION_BOX_WIDTH: Length = style::space::PANEL_WIDTH;
const STACKED_QUESTION_BOX_HEIGHT: Length = ROW_HEIGHT.times(4.0);
const STACKED_QUESTION_PITCH: Length = Length::points(14.0);
/// The line height of a list face text left to Bevy's default.
const DEFAULT_LINE_HEIGHT: f32 = 1.2;
/// Room left of a stacked question's pill, which leaves it 88 wide.
const STACKED_ANSWER_INDENT: Length = PILL_ROW_INDENT.plus(style::space::GUTTER.times(2.0));
/// Room between a list frame's rules and its first and last rows, for windows that size
/// their own frame.
pub(super) const FRAME_PADDING: Length = Length::points(4.0);
/// [`FRAME_PADDING`] of the shared [`frame`]. The reference's first row starts just under
/// the title on the top rule.
pub(super) const LIST_PADDING: Length = Length::points(1.0);
/// Room above a titled list pane in the right column. The reference's title
/// rule sits about 5 pixels under the rule of the panel above.
pub(super) const TITLED_PANE_MARGIN: Length = Length::points(1.5);
/// Room under a titled pane's top rule. It keeps the first pill clear of the
/// title, as the reference does.
pub(super) const TITLED_PANE_PADDING: Length = Length::points(3.0);
/// The tightest letter spacing, in logical pixels, of a pill label that is
/// too long for the column. A longer label widens the pane.
const PILL_SQUEEZE_LIMIT_PX: f32 = -1.0;

/// Places a titled right-column list pane under the panel above it.
pub(super) fn place_titled_pane(node: &mut Node) {
    node.margin = UiRect::top(TITLED_PANE_MARGIN.val());
    node.padding.top = TITLED_PANE_PADDING.val();
}

/// The page arrows outside both sides of a titled pane, level with its first
/// row. Spawn them before the rows so that the row pointer draws over them.
/// The entity holds both arrows, and the owner shows or hides it.
pub(super) fn spawn_side_page_arrows(pane: &mut ChildSpawnerCommands) -> Entity {
    let outside = -(Length::points(pixel_shape::PAGE_ARROW_WIDTH).plus(style::space::GUTTER));
    pane.spawn((
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            top: TITLED_PANE_PADDING.val(),
            left: outside.val(),
            right: outside.val(),
            height: ROW_HEIGHT.val(),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        },
    ))
    .with_children(|line| {
        for points_left in [true, false] {
            pixel_shape::spawn_page_arrow(line, Node::default(), points_left);
        }
    })
    .id()
}

/// The letter spacing that fits a pill row's label inside the command column,
/// as the reference condenses "Trust Ascension". Zero when it already fits.
fn pill_label_spacing(row: &MenuListRow) -> f32 {
    let condensable = row.pill
        && row.spans.is_empty()
        && !row.centered
        && row.note.is_none()
        && row.trailing.is_none()
        && row.label_width.is_none();
    if !condensable || row.label.is_empty() {
        return 0.0;
    }
    let inset = row.label_inset.unwrap_or(PILL_ROW_LABEL_INSET);
    let indent = row.indent.unwrap_or(PILL_ROW_INDENT);
    // The frame's border is 1 point on each side.
    let room = style::space::PANEL_WIDTH.pt() - 2.0 - indent.pt() - PILL_ROW_END.pt() - inset.pt();
    let label = drawable_text(&row.label);
    let width = kuluu_render_ui::ui_font::menu_text_width_px(&label, LABEL_SIZE.pt());
    let spacing = (room - width) / label.chars().count() as f32;
    spacing.clamp(PILL_SQUEEZE_LIMIT_PX, 0.0)
}

/// Room left of a pill button. The reference pill starts about 17 points inside its window,
/// which leaves the side pointer inside the frame edge.
pub(super) const PILL_ROW_INDENT: Length = Length::points(16.0);
/// Room right of a pill button, in place of [`ROW_END`].
pub(super) const PILL_ROW_END: Length = Length::points(2.0);
/// Room between a pill button's left end and its label.
pub(super) const PILL_ROW_LABEL_INSET: Length = Length::points(2.0);
/// Room at each end of a centred pill button's label, as wide as the
/// reference mannequin's Unequip All draws it.
const CENTERED_PILL_LABEL_INSET: Length = Length::points(6.0);
/// The focus bar leaves a thin gap to the next row.
pub(super) const FOCUS_BAR_HEIGHT: Length = Length::points(14.0);
const FOCUS_BAR_RADIUS: Length = Length::points(3.0);
/// Room between the focus bar's left end and its label.
pub(super) const LABEL_INSET: Length = Length::points(4.0);
/// A question's Yes and No pills each take 85 of the box's 252.
const ANSWER_PILL_WIDTH: Length = QUESTION_BOX_WIDTH.times(85.0 / 252.0);
/// An answer row is its pill and the room on both sides of it.
const ANSWER_ROW_WIDTH: Length = POINTER_ROOM.plus(ANSWER_PILL_WIDTH).plus(ROW_END);

/// The rows of one menu list, as its owner wants them drawn.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub(super) struct MenuList {
    /// A question the rows answer.
    pub question: Option<String>,
    pub rows: Vec<MenuListRow>,
    /// The cursor row. It keeps the focus colour when the list has lost input
    /// to a list it opened.
    pub cursor: Option<usize>,
    /// The list that takes input shows the pointer.
    pub focused: bool,
}

/// The text role of a list's row labels. A list node without one draws the
/// menu role.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RowText {
    /// The narrow oblique face of the command lists.
    #[default]
    Menu,
    /// The upright proportional face at the item list size, as Currencies rows draw.
    List,
    /// The item lists' face and tracking, each row picture on the item slot plate, and a header
    /// row as the Equipment list's "Storage Options" heading.
    Item,
    /// The command face at the item list size, each row at the picture row pitch, and the note
    /// as a second name column, as Linkshell rows draw.
    Named,
}

impl RowText {
    fn label_size(self) -> Length {
        match self {
            Self::Menu => LABEL_SIZE,
            Self::List | Self::Item | Self::Named => style::text_size::LIST,
        }
    }

    fn menu_face(self) -> bool {
        matches!(self, Self::Menu | Self::Named)
    }

    fn row_height(self) -> Length {
        match self {
            Self::Named => ICON_ROW_HEIGHT,
            Self::Menu | Self::List | Self::Item => ROW_HEIGHT,
        }
    }

    /// The reference draws list values smaller than their names. A list role
    /// value also takes [`list_view::slanted_value_style`].
    fn note_size(self) -> Length {
        match self {
            Self::Menu => NOTE_SIZE,
            Self::List | Self::Item => style::text_size::VALUE,
            Self::Named => style::text_size::LIST,
        }
    }
}

/// How a list marks its cursor row, beside the pointer. Pill rows keep their
/// lit pill under every variant. A list node without one marks with the bar.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum CursorRow {
    /// The cursor band. A plain label keeps its colour, and a pill label takes
    /// the focus colour.
    #[default]
    Bar,
    /// No bar, and the label keeps its colour, as the reference event choice
    /// window draws.
    Plain,
    /// No bar, and the label and note in this colour, as the reference
    /// Currencies rows draw.
    Tinted(Color),
}

/// One part of a label drawn in several colours. A span that is exactly one
/// [`kuluu_render_ui::ui_font::ElementIcon::cell`] draws as that icon in its
/// element colour.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LabelSpan {
    pub text: String,
    /// The span's colour. `None` follows the row's label colour.
    pub color: Option<Color>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MenuListRow {
    pub label: String,
    /// Draws these spans in place of [`Self::label`] when there are any.
    pub spans: Vec<LabelSpan>,
    /// Why the row is disabled, or what it is set to.
    pub note: Option<String>,
    /// The note's colour in place of the shared note colour.
    pub note_tint: Option<Color>,
    /// Draws an icon before the note.
    pub note_icon: Option<NoteIcon>,
    pub enabled: bool,
    pub sideways: bool,
    pub leading_icon: bool,
    /// Room before the label, in place of the shared label inset, for rows
    /// whose owner draws a mark there.
    pub label_inset: Option<Length>,
    pub label_tint: Option<Color>,
    /// The pill's own colour, for a pill row set apart from its neighbours.
    pub pill_tint: Option<Color>,
    pub detail_column: bool,
    /// A fixed width for the label cell, so cells the owner adds after it
    /// line up from row to row. The cell grows to fill the row otherwise.
    pub label_width: Option<Length>,
    /// Draws the row as a slot pill with a round icon of this colour at its
    /// left end, so a row with no label still shows its slot.
    pub slot_pill: Option<Color>,
    /// Draws the slot pill icon as a bevelled square, as the party rows of the
    /// reference Markers list do.
    pub square_icon: bool,
    /// Draws the row as a pill button without an icon, as the reference Map
    /// menus do.
    pub pill: bool,
    /// Room left of the row, in place of the shared pointer room, as the
    /// reference indents some choice bars.
    pub indent: Option<Length>,
    /// Draws a coloured round dot at the left end of the row.
    pub leading_dot: Option<Color>,
    /// Draws a rule under the row, as Mode Switch marks the active mode.
    pub underlined: bool,
    /// Centres the label in the row.
    pub centered: bool,
    /// Draws the row as a list's header: the column header bar with the label
    /// at its right end.
    pub header: bool,
    /// A letter drawn inside the right end of the row.
    pub trailing: Option<String>,
    /// A picture drawn before the label, such as an item icon.
    pub icon: Option<Handle<Image>>,
    /// A round badge in the room left of a pill row, as the reference Friend
    /// List rows draw.
    pub badge: Option<&'static [Span]>,
}

impl MenuListRow {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            spans: Vec::new(),
            note: None,
            note_tint: None,
            note_icon: None,
            enabled: true,
            sideways: false,
            leading_icon: false,
            label_inset: None,
            label_tint: None,
            pill_tint: None,
            detail_column: false,
            label_width: None,
            slot_pill: None,
            square_icon: false,
            pill: false,
            indent: None,
            leading_dot: None,
            underlined: false,
            centered: false,
            header: false,
            trailing: None,
            icon: None,
            badge: None,
        }
    }

    /// A row for text from the game, whose element icons keep their element
    /// colours.
    pub fn game_text(raw: &str) -> Self {
        let mut row = Self::new(drawable_text(raw));
        let runs = tint_runs(raw);
        if runs.iter().any(|run| matches!(run, TextRun::Element(_))) {
            row.spans = runs
                .iter()
                .map(|run| LabelSpan {
                    text: run.drawn().into_owned(),
                    color: None,
                })
                .collect();
        }
        row
    }

    /// Whether the row draws on a pill, which gives its label the pill ink: a
    /// pill button or a slot pill with a round or square icon.
    fn draws_pill(&self) -> bool {
        self.pill || self.slot_pill.is_some()
    }

    /// A pill button row.
    pub fn pill(label: impl Into<String>) -> Self {
        Self {
            pill: true,
            ..Self::new(label)
        }
    }
}

/// The icon a row draws before its note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum NoteIcon {
    /// A shaded round pearl of this colour, as a Linkshell row draws.
    Pearl(Color),
    /// A red arrow, as the reference Tell row draws before its recipient.
    Arrow,
}

/// The side of a row's picture, inside the focus bar.
const ROW_ICON_SIZE: Length = Length::points(16.0);

/// The picture node of a row slot.
#[derive(Component)]
struct RowIcon;

/// The rule under the active Mode Switch row, red as in the reference.
const UNDERLINE_WIDTH: Length = Length::points(2.0);
const UNDERLINE_COLOR: Color = Color::srgb_u8(204, 40, 28);

/// The note arrow glyph and its red, as the reference Tell row draws it.
const NOTE_ARROW: &str = "\u{25ba}";
const NOTE_ARROW_COLOR: Color = Color::srgb_u8(204, 40, 28);

/// The item slot plate under a [`RowText::Item`] row's picture.
#[derive(Component)]
struct RowIconPlate;

/// A row slot of a menu list. Slot `n` draws row `n` of its list.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MenuListSlot(pub usize);

/// The runs of a label drawn in spans. The label text stays empty while there
/// are any, and [`draw_label_spans`] draws them under it.
#[derive(Component, Default, PartialEq)]
struct LabelRuns(Vec<LineRun>);

/// A span or icon under a label or under one of its outline strokes.
#[derive(Component, Clone)]
struct LabelRunPart;

#[derive(Component, Clone, Copy)]
enum RowPart {
    Question,
    /// The centred heading an item list's header row draws in place of its label.
    Heading,
    Label,
    Trailing,
    Note,
    NoteArrow,
    Mark,
}

/// Draws menu lists. Owners write their [`MenuList`] before this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct MenuListSet;

#[derive(Component, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum AnswerLayout {
    #[default]
    Horizontal,
    Stacked,
}

/// The list's question wraps inside the frame. Other lists keep it on one line.
#[derive(Component, Clone, Copy)]
pub(super) struct WrappedQuestion;

pub(super) struct MenuListPlugin;

impl Plugin for MenuListPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        add_icon_cells(app);
        app.add_systems(
            Update,
            (
                (
                    restyle_row_faces,
                    draw_menu_lists,
                    draw_label_strokes,
                    draw_label_spans,
                )
                    .chain(),
                draw_row_icons,
                draw_row_counts,
                row_badge::draw,
                wrap_questions,
            )
                .in_set(MenuListSet)
                .before(style::sync_title_strokes),
        );
    }
}

/// The parts of a list's question line that its answer layout sets.
type QuestionLine = (
    &'static RowPart,
    &'static mut TextLayout,
    &'static mut LetterSpacing,
    &'static mut LineHeight,
    &'static mut Node,
);

/// Wraps a question, and condenses a stacked one into its narrow box.
fn wrap_questions(
    lists: Query<(&Children, Option<&AnswerLayout>), With<WrappedQuestion>>,
    mut parts: Query<QuestionLine, Without<WrappedQuestion>>,
) {
    for (children, answer_layout) in &lists {
        let stacked = answer_layout == Some(&AnswerLayout::Stacked);
        let (tracking, line_height, side) = if stacked {
            (
                style::text_size::NARROW_TRACKING_PX,
                STACKED_QUESTION_PITCH.pt() / style::text_size::LIST.pt(),
                style::space::GUTTER,
            )
        } else {
            (
                style::text_size::LIST_ROW_TRACKING_PX,
                DEFAULT_LINE_HEIGHT,
                ROW_END,
            )
        };
        let tracking = LetterSpacing::Px(tracking);
        let line_height = LineHeight::RelativeToFont(line_height);
        let margin = UiRect::horizontal(side.val());
        for child in children.iter() {
            let Ok((RowPart::Question, mut layout, mut spacing, mut height, mut node)) =
                parts.get_mut(child)
            else {
                continue;
            };
            if layout.linebreak != bevy::text::LineBreak::WordBoundary {
                layout.linebreak = bevy::text::LineBreak::WordBoundary;
            }
            spacing.set_if_neq(tracking);
            height.set_if_neq(line_height);
            if node.margin != margin {
                node.margin = margin;
            }
        }
    }
}

/// Gives the row labels of a list whose [`RowText`] changed after they spawned that role's
/// face and size.
fn restyle_row_faces(
    mut commands: Commands,
    lists: Query<(Entity, &RowText), Changed<RowText>>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    labels: Query<(&RowPart, Has<MenuLabelFace>)>,
    strokes: Query<(), With<style::OutlineStroke>>,
    mut fonts: Query<&mut TextFont>,
) {
    for (list, role) in &lists {
        let menu = role.menu_face();
        let size = bevy::text::FontSize::from(role.label_size());
        for label in children.iter_descendants(list) {
            let Ok((RowPart::Label, menu_face)) = labels.get(label) else {
                continue;
            };
            if menu_face == menu {
                continue;
            }
            if menu {
                commands
                    .entity(label)
                    .remove::<ProportionalFace>()
                    .insert(MenuLabelFace);
            } else {
                commands
                    .entity(label)
                    .remove::<MenuLabelFace>()
                    .insert(ProportionalFace);
            }
            let Ok(holder) = parents.get(label) else {
                continue;
            };
            for &layer in children.get(holder.parent()).into_iter().flatten() {
                if layer == label || strokes.contains(layer) {
                    if let Ok(mut font) = fonts.get_mut(layer) {
                        font.font_size = size;
                    }
                }
            }
        }
    }
}

/// The frame of a menu list, hidden until [`present`] shows it. The frame is
/// one column wide at least, and a longer row widens it.
pub(super) fn frame() -> (MenuList, Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.min_width = style::space::PANEL_WIDTH.val();
    node.padding = UiRect::vertical(LIST_PADDING.val());
    (MenuList::default(), node, fill, border)
}

/// Gives a question list the one shape of the in-game question box.
pub(super) fn shape_question_box(node: &mut Node) {
    node.width = QUESTION_BOX_WIDTH.val();
    node.min_width = QUESTION_BOX_WIDTH.val();
    node.min_height = QUESTION_BOX_HEIGHT.val();
    node.align_content = AlignContent::SpaceBetween;
}

/// [`shape_question_box`] for a question that stands at the lower left, past
/// the status panel, in the list column.
pub(super) fn shape_column_question_box(node: &mut Node) {
    shape_question_box(node);
    node.margin.left = style::space::LIST_COLUMN_INDENT.val();
}

/// Gives a question list the shape of the box whose answers stack under the
/// question, as the Raise offer's.
pub(super) fn shape_stacked_question_box(node: &mut Node) {
    node.width = STACKED_QUESTION_BOX_WIDTH.val();
    node.min_width = STACKED_QUESTION_BOX_WIDTH.val();
    node.min_height = STACKED_QUESTION_BOX_HEIGHT.val();
    node.align_content = Node::default().align_content;
    node.margin.left = Val::ZERO;
}

/// Shows `want` in a list frame, or hides the frame. A hidden list keeps no
/// cursor, so the shared pointer cannot stay on it.
///
/// Owners call this every frame, so it writes, and marks changed, only fields
/// that differ. An unchanged list then skips the slot redraw and UI relayout.
pub(super) fn present(node: &mut Mut<Node>, list: &mut Mut<MenuList>, want: Option<MenuList>) {
    let width = present_width(want.as_ref());
    present_with_min_width(node, list, want, width);
}

/// [`present`] for a frame that is not spawned yet, so it has no change ticks.
pub(super) fn present_unspawned(node: &mut Node, list: &mut MenuList, want: Option<MenuList>) {
    node.display = if want.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    node.min_width = present_width(want.as_ref());
    *list = want.unwrap_or_default();
}

fn present_width(want: Option<&MenuList>) -> Val {
    if want.is_some_and(|list| list.question.is_some()) {
        style::space::PANEL_WIDTH.times(2.0).val()
    } else {
        style::space::PANEL_WIDTH.val()
    }
}

pub(super) fn present_with_min_width(
    node: &mut Mut<Node>,
    list: &mut Mut<MenuList>,
    want: Option<MenuList>,
    width: Val,
) {
    set_display(
        node,
        if want.is_some() {
            Display::Flex
        } else {
            Display::None
        },
    );
    if node.min_width != width {
        node.min_width = width;
    }
    list.set_if_neq(want.unwrap_or_default());
}

/// The line under a list title, which names what the keypad plus or the list
/// acts on.
#[derive(Component)]
pub(super) struct MenuSubtitle;

/// Spawns the title on a list frame's top rule, and the "+ : <name>" line
/// under it when `subtitle` names one. Spawn it before [`spawn_slots`].
pub(super) fn spawn_heading(pane: &mut ChildSpawnerCommands, title: &str, subtitle: Option<&str>) {
    spawn_title_row(pane, |row| style::spawn_title(row, (), title));
    let Some(name) = subtitle else {
        return;
    };
    pane.spawn((
        MenuSubtitle,
        // The menu face is narrow enough that the line does not widen the list.
        MenuLabelFace,
        Node {
            height: ROW_HEIGHT.val(),
            margin: UiRect::horizontal(ROW_END.val()),
            align_items: AlignItems::Center,
            ..default()
        },
        Text::new(format!("+ : {name}")),
        style::text_font(LABEL_SIZE),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
        style::text_outline(),
    ));
}

/// The width of a pill that holds a picture, as the reference Maze filter
/// draws it. Its height and row pitch are the list rows' own.
pub(super) const PICTURE_PILL_WIDTH: Length = Length::points(30.0);

/// The fill of a pill that holds a picture instead of a label, such as a Maze
/// Monger shape filter: brown under the cursor and blue otherwise. The node
/// rounds its ends.
pub(super) fn picture_pill_fill(on_cursor: bool) -> BackgroundGradient {
    slot_pill::pill_fill(on_cursor)
}

/// A list that is one pill button, such as the Check window's View Wares.
/// The pointer shows while `focused`.
pub(super) fn pill_button(label: &str, focused: bool) -> MenuList {
    MenuList {
        question: None,
        rows: vec![MenuListRow::pill(label)],
        cursor: focused.then_some(0),
        focused,
    }
}

/// [`pill_button`] for a pill that stands centred in its parent: the pointer
/// room on its left is matched on its right.
pub(super) fn centered_pill_button(label: &str, focused: bool) -> MenuList {
    let mut button = pill_button(label, focused);
    for row in &mut button.rows {
        row.centered = true;
    }
    button
}

/// The node of a pill button that is as wide as its label: the list hugs its
/// row and does not stretch across its parent.
pub(super) fn fitted_pill_node() -> Node {
    Node {
        align_self: AlignSelf::FlexStart,
        ..default()
    }
}

/// Spawns the question line and `slots` hidden rows under a list node. `mark`
/// adds the owner's components to each row.
pub(super) fn spawn_slots(
    list: &mut ChildSpawnerCommands,
    slots: usize,
    mark: impl FnMut(&mut EntityCommands, usize),
) {
    spawn_slots_in(list, RowText::Menu, slots, mark);
}

/// [`spawn_slots`] in another text role. The list node carries the same
/// [`RowText`], which [`draw_menu_lists`] reads for the letter spacing.
pub(super) fn spawn_slots_in(
    list: &mut ChildSpawnerCommands,
    role: RowText,
    slots: usize,
    mark: impl FnMut(&mut EntityCommands, usize),
) {
    spawn_slot_rows(list, role, false, slots, mark);
}

/// [`spawn_slots`] whose labels wrap to the list width, so a long name grows its row.
pub(super) fn spawn_wrapping_slots(
    list: &mut ChildSpawnerCommands,
    slots: usize,
    mark: impl FnMut(&mut EntityCommands, usize),
) {
    spawn_slot_rows(list, RowText::Menu, true, slots, mark);
}

fn spawn_slot_rows(
    list: &mut ChildSpawnerCommands,
    role: RowText,
    wrap: bool,
    slots: usize,
    mut mark: impl FnMut(&mut EntityCommands, usize),
) {
    list.spawn((
        RowPart::Question,
        Node {
            display: Display::None,
            // The full width puts the answers on the next line.
            width: Val::Percent(100.0),
            margin: UiRect::horizontal(ROW_END.val()),
            ..default()
        },
        Text::new(""),
        style::text_font(style::text_size::LIST),
        ProportionalFace,
        LetterSpacing::Px(style::text_size::LIST_ROW_TRACKING_PX),
        LineHeight::default(),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
        style::text_outline(),
    ));
    for slot in 0..slots {
        let mut row = list.spawn((
            MenuListSlot(slot),
            Button,
            Hovered::default(),
            Node {
                display: Display::None,
                align_items: AlignItems::Center,
                column_gap: ROW_END.val(),
                height: if wrap {
                    Val::Auto
                } else {
                    role.row_height().val()
                },
                min_height: if wrap {
                    role.row_height().val()
                } else {
                    Val::Auto
                },
                padding: UiRect::new(POINTER_ROOM.val(), ROW_END.val(), Val::ZERO, Val::ZERO),
                ..default()
            },
        ));
        row.with_children(|row| {
            row_badge::spawn(row);
            // The pointer hangs from the label's left edge.
            let cell_node = if wrap {
                wrapping_label_cell()
            } else {
                label_cell()
            };
            row.spawn((MenuCellCursor::Hidden, cell_node, focus_fill(false)))
                .with_children(|cell| {
                    menu_cell_art::spawn_list_pointer_anchor(cell);
                    slot_pill::spawn_icon(cell);
                    slot_pill::spawn_leading_dot(cell);
                    spawn_row_icon(cell, role);
                    // The reference outlines its labels, which keeps them
                    // readable over a bright scene.
                    spawn_label(cell, role, wrap);
                    if role == RowText::Item {
                        cell.spawn((
                            RowPart::Heading,
                            Node {
                                display: Display::None,
                                flex_grow: 1.0,
                                ..default()
                            },
                            Text::new(""),
                            list_view::storage_heading_style(),
                        ));
                    }
                    cell.spawn((
                        RowPart::Trailing,
                        Node {
                            display: Display::None,
                            margin: UiRect::new(Val::Auto, LABEL_INSET.val(), Val::ZERO, Val::ZERO),
                            ..default()
                        },
                        Text::new(""),
                        style::text_font(NOTE_SIZE),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                        style::text_outline(),
                    ));
                });
            slot_pill::spawn_note_icon(row);
            row.spawn((
                RowPart::NoteArrow,
                Node {
                    display: Display::None,
                    flex_shrink: 0.0,
                    ..default()
                },
                Text::new(NOTE_ARROW),
                style::text_font(NOTE_SIZE),
                TextColor(NOTE_ARROW_COLOR),
                TextLayout::no_wrap(),
            ));
            let mut note = row.spawn((
                RowPart::Note,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new(""),
                style::text_font(role.note_size()),
                TextColor(theme::FAINT),
                TextLayout::no_wrap(),
            ));
            match role {
                RowText::Named => {
                    note.insert(MenuLabelFace);
                }
                RowText::List | RowText::Item => {
                    note.insert(list_view::slanted_value_style());
                }
                RowText::Menu => {}
            }
            row.spawn((
                RowPart::Mark,
                Node {
                    display: Display::None,
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
                Text::new(SIDEWAYS_MARK),
                style::text_font(NOTE_SIZE),
                TextColor(theme::MUTED),
            ));
        });
        mark(&mut row, slot);
    }
}

/// The hidden picture node of a row slot.
fn spawn_row_icon(cell: &mut ChildSpawnerCommands, role: RowText) {
    if role != RowText::Item {
        cell.spawn((
            RowIcon,
            Node {
                display: Display::None,
                width: ROW_ICON_SIZE.val(),
                height: ROW_ICON_SIZE.val(),
                flex_shrink: 0.0,
                ..default()
            },
            ImageNode::default(),
        ));
        return;
    }
    let (compact, slot, mut node, face, edge) = list_view::compact_slot_plate();
    node.display = Display::None;
    node.align_self = AlignSelf::Center;
    node.margin = UiRect::right(style::space::GUTTER.val());
    cell.spawn((RowIconPlate, compact, slot, node, face, edge))
        .with_children(|plate| {
            plate.spawn((
                RowIcon,
                Node {
                    display: Display::None,
                    ..list_view::compact_icon_node()
                },
                ImageNode::default(),
            ));
        });
}

fn spawn_label(cell: &mut ChildSpawnerCommands, role: RowText, wrap: bool) {
    let size = role.label_size();
    let main = (RowPart::Label, LabelRuns::default());
    if wrap {
        style::spawn_outlined_hanging(
            cell,
            Node::default(),
            (main, MenuLabelFace),
            "",
            size,
            theme::TEXT,
            (
                LineHeight::Px(WRAPPED_LINE_HEIGHT.pt()),
                WRAPPED_INDENT.pt(),
            ),
        );
        return;
    }
    match role {
        RowText::Menu | RowText::Named => style::spawn_outlined(
            cell,
            Node::default(),
            (main, MenuLabelFace),
            "",
            size,
            theme::TEXT,
        ),
        RowText::List | RowText::Item => style::spawn_outlined(
            cell,
            Node::default(),
            (main, ProportionalFace),
            "",
            size,
            theme::TEXT,
        ),
    }
}

/// Shows each row's picture, or hides its node.
fn draw_row_icons(
    lists: Query<(&MenuList, &Children), Changed<MenuList>>,
    slots: Query<(&MenuListSlot, &Children)>,
    cells: Query<&Children>,
    mut icons: Query<(&mut Node, &mut ImageNode), With<RowIcon>>,
    mut plates: Query<(&mut Node, &Children), (With<RowIconPlate>, Without<RowIcon>)>,
) {
    for (list, list_children) in &lists {
        for (slot, children) in list_children.iter().filter_map(|row| slots.get(row).ok()) {
            let row = list.rows.get(slot.0);
            let handle = row.and_then(|row| row.icon.as_ref());
            // A header row right-aligns its label; its picture stays at the left.
            let margin = if row.is_some_and(|row| row.header) {
                UiRect::right(Val::Auto)
            } else {
                UiRect::ZERO
            };
            let shown = if handle.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            for part in children
                .iter()
                .filter_map(|cell| cells.get(cell).ok())
                .flat_map(|parts| parts.iter())
            {
                // A plated picture is one level down and keeps the plate's place.
                let (icon, plated) = match plates.get_mut(part) {
                    Ok((mut plate, under)) => {
                        set_display(&mut plate, shown);
                        match under.iter().find(|child| icons.contains(*child)) {
                            Some(icon) => (icon, true),
                            None => continue,
                        }
                    }
                    Err(_) => (part, false),
                };
                let Ok((mut node, mut image)) = icons.get_mut(icon) else {
                    continue;
                };
                set_display(&mut node, shown);
                if !plated && node.margin != margin {
                    node.margin = margin;
                }
                if let Some(handle) = handle {
                    if image.image != *handle {
                        image.image = handle.clone();
                    }
                }
            }
        }
    }
}

fn label_color(list: &MenuList, mark: CursorRow, slot: usize, row: &MenuListRow) -> Color {
    if !row.enabled {
        theme::MUTED
    } else if let Some(tint) = row.label_tint {
        match mark {
            CursorRow::Tinted(_) => cursor_tint(list, mark, slot).unwrap_or(tint),
            CursorRow::Bar | CursorRow::Plain => tint,
        }
    } else if let Some(tint) = cursor_tint(list, mark, slot)
        .filter(|_| !row.header && (mark != CursorRow::Bar || row.draws_pill()))
    {
        tint
    } else if row.draws_pill() {
        theme::PILL_TEXT
    } else {
        theme::TEXT
    }
}

/// The colour the cursor gives row `slot`'s text, if it gives one.
fn cursor_tint(list: &MenuList, mark: CursorRow, slot: usize) -> Option<Color> {
    if list.cursor != Some(slot) {
        return None;
    }
    match mark {
        CursorRow::Bar => Some(FOCUS_TINT),
        CursorRow::Plain => None,
        CursorRow::Tinted(tint) => Some(tint),
    }
}

/// The shaded round fill of a row's note icon, for owners that draw the
/// same icon outside a list.
pub(super) fn note_icon_fill(color: Color) -> BackgroundGradient {
    slot_pill::icon_fill(color)
}

/// A label cell that shows the focus bar when `focused`. The caller spawns
/// the label as its child.
pub(super) fn focus_cell(focused: bool) -> (Node, BackgroundGradient) {
    (label_cell(), focus_fill(focused))
}

fn label_cell() -> Node {
    Node {
        align_items: AlignItems::Center,
        flex_grow: 1.0,
        height: FOCUS_BAR_HEIGHT.val(),
        padding: UiRect::left(LABEL_INSET.val()),
        border_radius: BorderRadius::all(FOCUS_BAR_RADIUS.val()),
        ..default()
    }
}

fn wrapping_label_cell() -> Node {
    Node {
        height: Val::Auto,
        min_height: FOCUS_BAR_HEIGHT.val(),
        min_width: Val::ZERO,
        ..label_cell()
    }
}

/// The cursor row's bar. Rows that the reference draws as pills ask for them
/// with `MenuListRow::pill`, and other rows stay plain outlined text.
fn focus_fill(focused: bool) -> BackgroundGradient {
    if !focused {
        return BackgroundGradient::default();
    }
    list_view::cursor_band()
}

/// Reads through `Deref` and writes only a differing value, so an unchanged
/// field leaves the component's change tick alone.
fn set_display(node: &mut Mut<Node>, want: Display) {
    if node.display != want {
        node.display = want;
    }
}

/// Folds before it compares, so a row of table text is written once.
fn set_text(text: &mut Mut<Text>, want: &str) {
    let want = drawable_text(want);
    if text.0 != *want {
        text.0 = want.into_owned();
    }
}

/// Aligns a row's label cell: its alignment, label inset and width.
fn place_label_cell(row: &MenuListRow, cell_node: &mut Mut<Node>) {
    let justify = if row.centered {
        JustifyContent::Center
    } else if row.header {
        JustifyContent::FlexEnd
    } else {
        JustifyContent::FlexStart
    };
    if cell_node.justify_content != justify {
        cell_node.justify_content = justify;
    }
    let inset = if row.centered && row.pill {
        CENTERED_PILL_LABEL_INSET.val()
    } else if row.centered {
        Val::ZERO
    } else if let Some(inset) = row.label_inset {
        inset.val()
    } else if row.slot_pill.is_some() || row.leading_dot.is_some() {
        slot_pill::PILL_LABEL_INSET.val()
    } else if row.leading_icon {
        style::space::TOP_ROW.times(1.25).val()
    } else if row.pill {
        PILL_ROW_LABEL_INSET.val()
    } else {
        LABEL_INSET.val()
    };
    if cell_node.padding.left != inset {
        cell_node.padding.left = inset;
    }
    let end_inset = if row.centered && row.pill {
        CENTERED_PILL_LABEL_INSET.val()
    } else if row.header {
        LABEL_INSET.val()
    } else {
        Val::ZERO
    };
    if cell_node.padding.right != end_inset {
        cell_node.padding.right = end_inset;
    }
    let (width, grow) = match row.label_width {
        Some(width) => (width.val(), 0.0),
        None => (Val::Auto, 1.0),
    };
    if cell_node.width != width {
        cell_node.width = width;
    }
    if cell_node.flex_grow != grow {
        cell_node.flex_grow = grow;
    }
    if cell_node.flex_shrink != if grow == 0.0 { 0.0 } else { 1.0 } {
        cell_node.flex_shrink = if grow == 0.0 { 0.0 } else { 1.0 };
    }
}

/// Shows the letter at a row's right end, or hides it.
fn draw_trailing(trailing: Option<&str>, node: &mut Mut<Node>, text: &mut Mut<Text>) {
    match trailing {
        Some(letter) => {
            set_display(node, Display::Flex);
            set_text(text, letter);
        }
        None => set_display(node, Display::None),
    }
}

/// Sizes a slot as an answer of a question, or as a list row. The last answer
/// stands clear of the frame by the pointer room.
fn place_answer(node: &mut Mut<Node>, answers: bool, last: bool) {
    let width = if answers {
        ANSWER_ROW_WIDTH.val()
    } else {
        Val::ZERO
    };
    if node.min_width != width {
        node.min_width = width;
    }
    let clear = if answers && last {
        POINTER_ROOM.val()
    } else {
        Val::ZERO
    };
    if node.margin.right != clear {
        node.margin.right = clear;
    }
}

/// The list changes that redraw its rows.
type ListRedrawn = Or<(
    Changed<MenuList>,
    Changed<AnswerLayout>,
    Changed<CursorRow>,
    Changed<RowText>,
    Changed<RowPitch>,
)>;

#[allow(clippy::type_complexity)]
fn draw_menu_lists(
    mut lists: Query<
        (
            &MenuList,
            &mut Node,
            &Children,
            Option<&AnswerLayout>,
            Option<&CursorRow>,
            Option<&RowText>,
            Option<&RowPitch>,
        ),
        (ListRedrawn, Without<MenuListSlot>, Without<RowPart>),
    >,
    mut slots: Query<(&MenuListSlot, &mut Node, &Children), (Without<RowPart>, Without<MenuList>)>,
    mut cells: Query<
        (
            &mut MenuCellCursor,
            &Children,
            &mut BackgroundGradient,
            &mut Node,
            &mut BorderColor,
        ),
        (Without<MenuListSlot>, Without<RowPart>, Without<MenuList>),
    >,
    mut parts: Query<
        (&RowPart, &mut Node, &mut Text, &mut TextColor),
        (Without<MenuList>, Without<MenuCellCursor>),
    >,
    mut label_runs: Query<&mut LabelRuns>,
    mut spacings: Query<&mut LetterSpacing>,
    holders: Query<
        &Children,
        (
            Without<MenuCellCursor>,
            Without<MenuListSlot>,
            Without<RowPart>,
            Without<slot_pill::SlotPillIcon>,
        ),
    >,
    mut icons: Query<
        (&mut Node, &mut BackgroundGradient),
        (
            With<slot_pill::SlotPillIcon>,
            Without<MenuCellCursor>,
            Without<MenuListSlot>,
            Without<RowPart>,
            Without<MenuList>,
        ),
    >,
    mut dots: Query<
        (&mut Node, &mut BackgroundGradient),
        (
            With<slot_pill::LeadingDot>,
            Without<MenuCellCursor>,
            Without<MenuListSlot>,
            Without<RowPart>,
            Without<MenuList>,
            Without<slot_pill::SlotPillIcon>,
        ),
    >,
) {
    for (list, mut list_node, list_children, answer_layout, mark, role, pitch) in &mut lists {
        let mark = mark.copied().unwrap_or_default();
        let (direction, wrap, justify, gap) =
            if list.question.is_some() && answer_layout != Some(&AnswerLayout::Stacked) {
                (
                    FlexDirection::Row,
                    FlexWrap::Wrap,
                    JustifyContent::FlexEnd,
                    QUESTION_GAP.val(),
                )
            } else {
                (
                    FlexDirection::Column,
                    FlexWrap::NoWrap,
                    JustifyContent::FlexStart,
                    Val::ZERO,
                )
            };
        let have = (
            list_node.flex_direction,
            list_node.flex_wrap,
            list_node.justify_content,
            list_node.row_gap,
        );
        if have != (direction, wrap, justify, gap) {
            list_node.flex_direction = direction;
            list_node.flex_wrap = wrap;
            list_node.justify_content = justify;
            list_node.row_gap = gap;
        }
        for &slot_entity in list_children {
            if let Ok((RowPart::Question, mut node, mut text, _)) = parts.get_mut(slot_entity) {
                match list.question.as_deref() {
                    Some(asked) => {
                        set_display(&mut node, Display::Flex);
                        set_text(&mut text, asked);
                    }
                    None => set_display(&mut node, Display::None),
                }
                continue;
            }
            let Ok((slot, mut node, children)) = slots.get_mut(slot_entity) else {
                continue;
            };
            let slot = slot.0;
            let stacked = answer_layout == Some(&AnswerLayout::Stacked);
            let answers = list.question.is_some() && !stacked;
            place_answer(&mut node, answers, slot + 1 == list.rows.len());
            let row = list.rows.get(slot);
            let pill = row.is_some_and(|row| row.pill);
            let pill_bar = pill && list.question.is_none();
            let (indent, end) = if row.is_some_and(|row| row.slot_pill.is_some()) {
                // The reference starts a Markers slot near the window edge,
                // party member or marker alike.
                (POINTER_ROOM, PILL_ROW_END)
            } else if pill && stacked && list.question.is_some() {
                (STACKED_ANSWER_INDENT, PILL_ROW_END)
            } else if pill_bar && row.is_some_and(|row| row.centered) {
                (PILL_ROW_INDENT, PILL_ROW_INDENT)
            } else if pill_bar {
                (PILL_ROW_INDENT, PILL_ROW_END)
            } else {
                (POINTER_ROOM, ROW_END)
            };
            let indent = row.and_then(|row| row.indent).unwrap_or(indent).val();
            fit_slot_row(&mut node, indent, end.val(), pitch);
            set_display(
                &mut node,
                if row.is_some() {
                    Display::Flex
                } else {
                    Display::None
                },
            );
            let pointer = if row.is_some() && list.focused && list.cursor == Some(slot) {
                if list.question.is_some() {
                    MenuCellCursor::Answer
                } else {
                    MenuCellCursor::Side
                }
            } else {
                MenuCellCursor::Hidden
            };
            for &child in children {
                // Slot pill icons sit in the label cell; a row's own icon is
                // the note icon.
                if let Ok((mut icon, mut icon_fill)) = icons.get_mut(child) {
                    let color = match row.and_then(|row| row.note.as_ref().and(row.note_icon)) {
                        Some(NoteIcon::Pearl(color)) => Some(color),
                        _ => None,
                    };
                    set_display(
                        &mut icon,
                        if color.is_some() {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    );
                    if let Some(color) = color {
                        let want = slot_pill::icon_fill(color);
                        if *icon_fill != want {
                            *icon_fill = want;
                        }
                    }
                    continue;
                }
                if let Ok((mut cursor, cell_children, mut fill, mut cell_node, mut rule)) =
                    cells.get_mut(child)
                {
                    if *cursor != pointer {
                        *cursor = pointer;
                    }
                    let Some(row) = row else {
                        continue;
                    };
                    place_label_cell(row, &mut cell_node);
                    let on_cursor = list.cursor == Some(slot);
                    let (want, radius) = if row.header {
                        (
                            crate::hud::list_view::header_fill(on_cursor),
                            FOCUS_BAR_RADIUS,
                        )
                    } else if row.pill || row.slot_pill.is_some() {
                        (
                            slot_pill::row_pill_fill(row.pill_tint, on_cursor),
                            slot_pill::PILL_RADIUS,
                        )
                    } else {
                        (
                            focus_fill(on_cursor && mark == CursorRow::Bar),
                            FOCUS_BAR_RADIUS,
                        )
                    };
                    if *fill != want {
                        *fill = want;
                    }
                    let (rule_width, rule_color) = if row.underlined {
                        (UNDERLINE_WIDTH.val(), UNDERLINE_COLOR)
                    } else {
                        (Val::ZERO, Color::NONE)
                    };
                    if cell_node.border.bottom != rule_width {
                        cell_node.border.bottom = rule_width;
                    }
                    if rule.bottom != rule_color {
                        rule.bottom = rule_color;
                    }
                    let radius = BorderRadius::all(radius.val());
                    if cell_node.border_radius != radius {
                        cell_node.border_radius = radius;
                    }
                    let headed = row.header && role == Some(&RowText::Item);
                    for &part in cell_children {
                        if let Ok((RowPart::Heading, mut node, mut text, _)) = parts.get_mut(part) {
                            draw_heading(headed.then_some(row), &mut node, &mut text);
                            continue;
                        }
                        if let Ok((RowPart::Trailing, mut node, mut text, _)) = parts.get_mut(part)
                        {
                            draw_trailing(row.trailing.as_deref(), &mut node, &mut text);
                            continue;
                        }
                        if let Ok((mut dot, mut dot_fill)) = dots.get_mut(part) {
                            let shown = row.leading_dot.is_some();
                            set_display(
                                &mut dot,
                                if shown { Display::Flex } else { Display::None },
                            );
                            if let Some(color) = row.leading_dot {
                                let want = slot_pill::icon_fill(color);
                                if *dot_fill != want {
                                    *dot_fill = want;
                                }
                            }
                            continue;
                        }
                        if let Ok((mut icon, mut icon_fill)) = icons.get_mut(part) {
                            slot_pill::update_icon(row, &mut icon, &mut icon_fill);
                        }
                    }
                    // Each label sits in an outline holder beside the pointer.
                    let labels = cell_children
                        .iter()
                        .filter_map(|holder| holders.get(holder).ok())
                        .flat_map(|layers| layers.iter());
                    let column = list_node.min_width == style::space::PANEL_WIDTH.val();
                    let spacing = LetterSpacing::Px(match role {
                        Some(RowText::List) => style::text_size::LIST_ROW_TRACKING_PX,
                        Some(RowText::Item) => style::text_size::ITEM_TRACKING_PX,
                        _ if column => pill_label_spacing(row),
                        _ => 0.0,
                    });
                    for label in labels {
                        if let Ok(mut have) = spacings.get_mut(label) {
                            if *have != spacing {
                                *have = spacing;
                            }
                        }
                        if let Ok((RowPart::Label, _, mut text, mut color)) = parts.get_mut(label) {
                            let want = label_color(list, mark, slot, row);
                            draw_label(row, headed, want, &mut text, &mut color);
                            if let Ok(mut runs) = label_runs.get_mut(label) {
                                runs.set_if_neq(label_line_runs(row, want));
                            }
                        }
                    }
                    continue;
                }
                let (Some(row), Ok((part, mut node, mut text, mut color))) =
                    (row, parts.get_mut(child))
                else {
                    continue;
                };
                match part {
                    RowPart::Note => {
                        let tinted = matches!(mark, CursorRow::Tinted(_)) && row.enabled;
                        let under = cursor_tint(list, mark, slot).filter(|_| tinted);
                        draw_note(row, under, &mut node, &mut text, &mut color);
                    }
                    RowPart::NoteArrow => set_display(
                        &mut node,
                        if row.note.is_some() && row.note_icon == Some(NoteIcon::Arrow) {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    ),
                    RowPart::Mark => draw_mark(row, &mut node, &mut text, &mut color),
                    RowPart::Label | RowPart::Heading | RowPart::Trailing | RowPart::Question => {}
                }
            }
        }
    }
}

/// A slot row's side padding, and its least height where the list sets one.
fn fit_slot_row(node: &mut Mut<Node>, left: Val, right: Val, pitch: Option<&RowPitch>) {
    if node.padding.left != left {
        node.padding.left = left;
    }
    if node.padding.right != right {
        node.padding.right = right;
    }
    if let Some(&RowPitch(height)) = pitch {
        if node.min_height != height.val() {
            node.min_height = height.val();
        }
    }
}

/// Shows the heading of a header row, or hides it.
fn draw_heading(row: Option<&MenuListRow>, node: &mut Mut<Node>, text: &mut Mut<Text>) {
    match row {
        Some(row) => {
            set_display(node, Display::Flex);
            set_text(text, &row.label);
        }
        None => set_display(node, Display::None),
    }
}

/// Writes a row's label text in `want`. A spanned label keeps no text of its
/// own, and neither does a `headed` row, which draws its heading instead.
fn draw_label(
    row: &MenuListRow,
    headed: bool,
    want: Color,
    text: &mut Mut<Text>,
    color: &mut Mut<TextColor>,
) {
    set_text(
        text,
        if row.spans.is_empty() && !headed {
            row.label.as_str()
        } else {
            ""
        },
    );
    if color.0 != want {
        color.0 = want;
    }
}

/// A row's spans as line runs, the spans without a colour in `want`.
fn label_line_runs(row: &MenuListRow, want: Color) -> LabelRuns {
    LabelRuns(
        row.spans
            .iter()
            .map(|span| LineRun::from_segment(&span.text, span.color.unwrap_or(want)))
            .collect(),
    )
}

/// Shows a row's note, or hides it. `cursor_tint` colours the note of a tinted
/// cursor row.
fn draw_note(
    row: &MenuListRow,
    cursor_tint: Option<Color>,
    node: &mut Mut<Node>,
    text: &mut Mut<Text>,
    color: &mut Mut<TextColor>,
) {
    let Some(note) = row.note.as_deref() else {
        set_display(node, Display::None);
        return;
    };
    set_display(node, Display::Flex);
    node.width = if row.detail_column {
        Val::Percent(50.0)
    } else {
        Val::Auto
    };
    color.0 = match row.note_tint.or(cursor_tint) {
        Some(tint) => tint,
        None if row.detail_column => theme::TEXT,
        None => theme::FAINT,
    };
    set_text(text, note);
}

/// Draws each spanned label's runs under its text, and the same runs in each
/// outline copy's stroke colour under that copy. It runs every frame for spanned
/// labels, because the typography provider changes their font after a redraw.
fn draw_label_spans(
    mut commands: Commands,
    labels: Query<(Entity, Ref<LabelRuns>, &ChildOf)>,
    holders: Query<&Children>,
    strokes: Query<&TextColor, (With<style::OutlineStroke>, Without<LabelRunPart>)>,
    mut fonts: Query<&mut TextFont>,
    mut parts: Query<RunChild, With<LabelRunPart>>,
) {
    for (label, runs, holder) in &labels {
        if runs.0.is_empty() && !runs.is_changed() {
            continue;
        }
        let Ok(font) = fonts.get(label).cloned() else {
            continue;
        };
        let style = RunStyle {
            font: font.clone(),
            line_height: default(),
            letter_spacing: default(),
        };
        let stroke_layers = holders
            .get(holder.parent())
            .into_iter()
            .flatten()
            .filter_map(|&layer| Some((layer, strokes.get(layer).ok()?.0)));
        for (layer, stroke) in stroke_layers {
            let outline: Vec<LineRun> = runs
                .0
                .iter()
                .map(|run| match run {
                    LineRun::Text(text, _) => LineRun::Text(text.clone(), stroke),
                    other => other.clone(),
                })
                .collect();
            let children = holders.get(layer).ok();
            sync_line_runs(
                &mut commands,
                layer,
                children,
                &outline,
                false,
                (LabelRunPart, IconShadow),
                &style,
                &mut parts,
            );
        }
        let children = holders.get(label).ok();
        sync_line_runs(
            &mut commands,
            label,
            children,
            &runs.0,
            false,
            LabelRunPart,
            &style,
            &mut parts,
        );
        for layer in holders.get(holder.parent()).into_iter().flatten() {
            for child in holders.get(*layer).into_iter().flatten() {
                if let Ok(mut have) = fonts.get_mut(*child) {
                    if have.font != font.font {
                        have.font = font.font.clone();
                    }
                }
            }
        }
    }
}

/// Gives each label's outline copies the stroke of its row: the full ring, or
/// a pill button's soft edge.
fn draw_label_strokes(
    lists: Query<(&MenuList, &Children), Changed<MenuList>>,
    slots: Query<(&MenuListSlot, &Children)>,
    nodes: Query<&Children>,
    mut strokes: Query<&mut TextColor, With<style::OutlineStroke>>,
) {
    for (list, list_children) in &lists {
        for (slot, children) in list_children.iter().filter_map(|row| slots.get(row).ok()) {
            let Some(row) = list.rows.get(slot.0) else {
                continue;
            };
            let holders = children
                .iter()
                .filter_map(|cell| nodes.get(cell).ok())
                .flat_map(|parts| parts.iter())
                .filter_map(|holder| nodes.get(holder).ok());
            for layers in holders {
                // The outline copies are spawned in the order of their offsets.
                let mut offsets = style::OUTLINE_OFFSETS.iter();
                for layer in layers.iter() {
                    let Ok(mut color) = strokes.get_mut(layer) else {
                        continue;
                    };
                    let Some(&offset) = offsets.next() else {
                        break;
                    };
                    let want = slot_pill::stroke_color(row.draws_pill(), offset);
                    if color.0 != want {
                        color.0 = want;
                    }
                }
            }
        }
    }
}

/// The mark of a row that opens a list: a chevron at the row end, or a solid
/// white triangle inside the right end of a choice bar, out of the row flow.
fn draw_mark(
    row: &MenuListRow,
    node: &mut Mut<Node>,
    text: &mut Mut<Text>,
    color: &mut Mut<TextColor>,
) {
    set_display(
        node,
        if row.sideways {
            Display::Flex
        } else {
            Display::None
        },
    );
    let (position, right, mark, tint) = if row.pill {
        (
            PositionType::Absolute,
            ROW_END.plus(LABEL_INSET).val(),
            PILL_SIDEWAYS_MARK,
            theme::TEXT,
        )
    } else {
        (
            PositionType::Relative,
            Val::Auto,
            SIDEWAYS_MARK,
            theme::MUTED,
        )
    };
    if node.position_type != position {
        node.position_type = position;
    }
    if node.right != right {
        node.right = right;
    }
    set_text(text, mark);
    if color.0 != tint {
        color.0 = tint;
    }
}

/// A count over each row's picture, one entry per slot. A list node carries
/// it when its rows name items by the stack, such as ammunition.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RowIconCounts(pub Vec<Option<String>>);

#[derive(Component)]
pub(super) struct RowIconCount;

/// Writes each [`RowIconCounts`] entry over its row's picture, with the count
/// widget of the compact item rows. A picture gets its widget the first time.
fn draw_row_counts(
    mut commands: Commands,
    lists: Query<(&RowIconCounts, &Children)>,
    slots: Query<(&MenuListSlot, &Children)>,
    cells: Query<&Children>,
    icons: Query<Option<&Children>, With<RowIcon>>,
    mut counts: Query<(&mut Text, &mut Node), With<RowIconCount>>,
) {
    for (list, list_children) in &lists {
        for (slot, children) in list_children.iter().filter_map(|row| slots.get(row).ok()) {
            let want = list.0.get(slot.0).and_then(Option::as_deref);
            for icon in children
                .iter()
                .filter_map(|cell| cells.get(cell).ok())
                .flat_map(|parts| parts.iter())
                .flat_map(|part| {
                    let under = cells.get(part).into_iter().flat_map(|under| under.iter());
                    std::iter::once(part).chain(under)
                })
            {
                let Ok(parts) = icons.get(icon) else {
                    continue;
                };
                let count = parts
                    .into_iter()
                    .flat_map(|parts| parts.iter())
                    .find(|part| counts.contains(*part));
                let Some(count) = count else {
                    commands.entity(icon).with_children(|icon| {
                        item_grid::spawn_stack_count(
                            icon,
                            (RowIconCount, item_grid::CompactStackCount),
                            list_view::compact_count_node(),
                        );
                    });
                    continue;
                };
                if let Ok((mut text, mut node)) = counts.get_mut(count) {
                    set_text(&mut text, want.unwrap_or_default());
                    set_display(
                        &mut node,
                        if want.is_some() {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    );
                }
            }
        }
    }
}

/// What a list shows, for tests of the list and of its owners.
#[cfg(test)]
pub(super) mod probe {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    pub struct Shown {
        pub slot: usize,
        pub entity: Entity,
        pub label: String,
        pub color: Color,
        pub note: Option<String>,
        pub sideways: bool,
        pub pointer: bool,
    }

    /// The letter spacing of the label of each visible row of the list on `list`. A hidden
    /// slot keeps the spacing of the last row it drew.
    pub fn shown_label_spacings(world: &World, list: Entity) -> Vec<f32> {
        fn labels(world: &World, entity: Entity, out: &mut Vec<Entity>) {
            if matches!(world.get::<RowPart>(entity), Some(RowPart::Label)) {
                out.push(entity);
            }
            for child in world.get::<Children>(entity).into_iter().flatten() {
                labels(world, *child, out);
            }
        }
        let mut found = Vec::new();
        for row in shown(world, list) {
            labels(world, row.entity, &mut found);
        }
        found
            .into_iter()
            .map(|label| match world.get::<LetterSpacing>(label) {
                Some(LetterSpacing::Px(px)) => *px,
                _ => 0.0,
            })
            .collect()
    }

    /// The font size, letter spacing, menu-face tag and proportional-face tag of
    /// each row label under the list on `list`.
    pub fn label_styles(
        world: &World,
        list: Entity,
    ) -> Vec<(bevy::text::FontSize, f32, bool, bool)> {
        fn walk(world: &World, entity: Entity, out: &mut Vec<Entity>) {
            out.push(entity);
            for child in world.get::<Children>(entity).into_iter().flatten() {
                walk(world, *child, out);
            }
        }
        let mut under = Vec::new();
        walk(world, list, &mut under);
        under
            .into_iter()
            .filter(|e| matches!(world.get::<RowPart>(*e), Some(RowPart::Label)))
            .map(|e| {
                let size = world.get::<TextFont>(e).expect("label font").font_size;
                let spacing = match world.get::<LetterSpacing>(e) {
                    Some(LetterSpacing::Px(px)) => *px,
                    _ => 0.0,
                };
                (
                    size,
                    spacing,
                    world.get::<MenuLabelFace>(e).is_some(),
                    world.get::<ProportionalFace>(e).is_some(),
                )
            })
            .collect()
    }

    /// Draws lists without the pointer art, which needs image assets.
    pub fn add_draw(app: &mut App) {
        app.add_systems(
            Update,
            (
                restyle_row_faces,
                draw_menu_lists,
                draw_label_strokes,
                draw_label_spans,
                row_badge::draw,
            )
                .chain()
                .in_set(MenuListSet),
        );
    }

    /// The question the list on `list` shows.
    pub fn question(world: &World, list: Entity) -> Option<String> {
        world
            .get::<Children>(list)?
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::Question)))
            .filter(|child| {
                world
                    .get::<Node>(*child)
                    .is_some_and(|n| n.display != Display::None)
            })
            .map(|child| world.get::<Text>(child).expect("question text").0.clone())
    }

    /// The visible rows of the list on `list`, in slot order.
    pub fn shown(world: &World, list: Entity) -> Vec<Shown> {
        let part = |entity: Entity, want: fn(&RowPart) -> bool| {
            world.get::<RowPart>(entity).is_some_and(want)
        };
        let displayed = |entity: Entity| {
            world
                .get::<Node>(entity)
                .is_some_and(|n| n.display != Display::None)
        };
        let mut rows: Vec<Shown> = world
            .get::<Children>(list)
            .into_iter()
            .flatten()
            .copied()
            .filter_map(|entity| {
                let slot = world.get::<MenuListSlot>(entity)?.0;
                if !displayed(entity) {
                    return None;
                }
                let children = world.get::<Children>(entity)?;
                let cell = children
                    .iter()
                    .find(|child| world.get::<MenuCellCursor>(*child).is_some())?;
                let label = world
                    .get::<Children>(cell)?
                    .iter()
                    .filter_map(|holder| world.get::<Children>(holder))
                    .flat_map(|layers| layers.iter())
                    .find(|child| part(*child, |part| matches!(part, RowPart::Label)))?;
                let note = children
                    .iter()
                    .find(|child| part(*child, |part| matches!(part, RowPart::Note)))
                    .filter(|note| displayed(*note))
                    .map(|note| world.get::<Text>(note).expect("note text").0.clone());
                let sideways = children
                    .iter()
                    .find(|child| part(*child, |part| matches!(part, RowPart::Mark)))
                    .is_some_and(displayed);
                Some(Shown {
                    slot,
                    entity,
                    label: match world.get::<LabelRuns>(label) {
                        Some(runs) if !runs.0.is_empty() => runs
                            .0
                            .iter()
                            .map(|run| match run {
                                LineRun::Text(text, _) => text.clone(),
                                LineRun::Icon(icon) => icon.cell(),
                                LineRun::Lit(..) | LineRun::Rank(_) | LineRun::Info => {
                                    String::new()
                                }
                            })
                            .collect(),
                        _ => world.get::<Text>(label)?.0.clone(),
                    },
                    color: world.get::<TextColor>(label)?.0,
                    note,
                    sideways,
                    pointer: matches!(
                        world.get::<MenuCellCursor>(cell),
                        Some(MenuCellCursor::Side | MenuCellCursor::Answer)
                    ),
                })
            })
            .collect();
        rows.sort_by_key(|row| row.slot);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::probe::shown;
    use super::*;
    use crate::hud::icon_cell::drawn_runs;
    use kuluu_render_ui::ui_font;

    fn app(list: MenuList) -> (App, Entity) {
        let mut app = App::new();
        probe::add_draw(&mut app);
        let mut commands = app.world_mut().commands();
        let entity = commands
            .spawn((Node::default(), list))
            .with_children(|list| spawn_slots(list, 4, |_, _| {}))
            .id();
        app.update();
        (app, entity)
    }

    #[test]
    fn a_wrapping_slot_row_grows_with_its_label() {
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|list| spawn_wrapping_slots(list, 1, |_, _| {}));
        world.flush();
        let mut rows = world.query_filtered::<&Node, With<MenuListSlot>>();
        let row = rows.single(&world).unwrap();
        assert_eq!((row.height, row.min_height), (Val::Auto, ROW_HEIGHT.val()));
    }

    #[test]
    fn a_row_picture_carries_the_count_its_list_names() {
        let mut app = App::new();
        app.add_systems(Update, draw_row_counts);
        let mut commands = app.world_mut().commands();
        commands
            .spawn((
                Node::default(),
                MenuList::default(),
                RowIconCounts(vec![Some("98".into()), None]),
            ))
            .with_children(|list| spawn_slots(list, 2, |_, _| {}));
        // The first pass spawns the widgets and the second writes them.
        app.update();
        app.update();
        let world = app.world_mut();
        let mut shown: Vec<(String, Display)> = world
            .query_filtered::<(&Text, &Node), With<RowIconCount>>()
            .iter(world)
            .map(|(text, node)| (text.0.clone(), node.display))
            .collect();
        shown.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            shown,
            [
                (String::new(), Display::None),
                ("98".to_string(), Display::Flex)
            ]
        );
    }

    /// The Edit Equip. Set "Storage Options" row is centred in the room after its plate, in the
    /// style of the Equipment header.
    #[test]
    fn an_item_list_header_row_draws_the_shared_storage_heading() {
        let mut app = App::new();
        probe::add_draw(&mut app);
        let heading = list_view::storage_heading_label("Storage Options");
        let list = MenuList {
            rows: vec![MenuListRow {
                header: true,
                ..MenuListRow::new(heading.clone())
            }],
            ..default()
        };
        let entity = app
            .world_mut()
            .commands()
            .spawn((Node::default(), RowText::Item, list))
            .with_children(|list| spawn_slots_in(list, RowText::Item, 1, |_, _| {}))
            .id();
        app.update();

        assert_eq!(shown(app.world(), entity)[0].label, "");
        let world = app.world_mut();
        let shown_heading: Vec<_> = world
            .query::<(
                &RowPart,
                &Node,
                &Text,
                &TextColor,
                &TextLayout,
                &LetterSpacing,
            )>()
            .iter(world)
            .filter(|(part, ..)| matches!(part, RowPart::Heading))
            .map(|(_, node, text, color, layout, spacing)| {
                (
                    node.display,
                    node.flex_grow,
                    text.0.clone(),
                    color.0,
                    layout.justify,
                    layout.linebreak,
                    *spacing,
                )
            })
            .collect();
        // A no-wrap heading has no width bound, so it would not centre.
        assert_eq!(
            shown_heading,
            [(
                Display::Flex,
                1.0,
                heading,
                theme::TEXT,
                Justify::Center,
                bevy::text::LineBreak::WordBoundary,
                LetterSpacing::Px(style::text_size::FORM_TRACKING_PX),
            )]
        );
    }

    #[test]
    fn an_item_list_picture_sits_on_the_item_plate() {
        let mut app = App::new();
        app.add_systems(Update, (draw_row_icons, draw_row_counts).chain());
        let row = MenuListRow {
            icon: Some(Handle::default()),
            ..MenuListRow::new("Hume Tunic")
        };
        app.world_mut()
            .commands()
            .spawn((
                Node::default(),
                RowText::Item,
                MenuList {
                    rows: vec![row],
                    ..default()
                },
                RowIconCounts(vec![Some("7".into())]),
            ))
            .with_children(|list| spawn_slots_in(list, RowText::Item, 2, |_, _| {}));
        app.update();
        app.update();
        let world = app.world_mut();
        let mut plates: Vec<(Display, Display)> = world
            .query_filtered::<(Entity, &Node), With<list_view::CompactSlot>>()
            .iter(world)
            .map(|(plate, node)| {
                let icon = world.get::<Children>(plate).unwrap()[0];
                assert!(world.get::<RowIcon>(icon).is_some());
                (node.display, world.get::<Node>(icon).unwrap().display)
            })
            .collect();
        plates.sort_by_key(|(plate, _)| *plate == Display::None);
        assert_eq!(
            plates,
            [
                (Display::Flex, Display::Flex),
                (Display::None, Display::None)
            ]
        );
        let count: Vec<String> = world
            .query_filtered::<&Text, With<RowIconCount>>()
            .iter(world)
            .map(|text| text.0.clone())
            .filter(|text| !text.is_empty())
            .collect();
        assert_eq!(count, ["7"]);
    }

    #[test]
    fn a_long_pill_label_condenses_into_the_command_column() {
        let spacing = |label: &str| pill_label_spacing(&MenuListRow::pill(label));
        assert_eq!(spacing("Status"), 0.0);
        let long = spacing("Trust Ascension");
        assert!((PILL_SQUEEZE_LIMIT_PX..0.0).contains(&long), "{long}");
        let room = style::space::PANEL_WIDTH.pt()
            - 2.0
            - (PILL_ROW_INDENT.pt() + PILL_ROW_END.pt() + PILL_ROW_LABEL_INSET.pt());
        let width = ui_font::menu_text_width_px("Trust Ascension", LABEL_SIZE.pt());
        assert!(width + long * 15.0 <= room + 1e-3);
        assert_eq!(
            pill_label_spacing(&MenuListRow::new("Trust Ascension")),
            0.0
        );
    }

    #[test]
    fn a_titled_pane_title_clears_the_first_pill_and_draws_over_it() {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            bevy::picking::PickingPlugin,
            bevy::picking::InteractionPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
        ));
        app.add_plugins(MenuListPlugin);
        app.init_resource::<ui_font::UiFont>()
            .add_systems(Startup, ui_font::load_ui_font)
            .add_systems(
                PostUpdate,
                ui_font::apply_ui_font.before(bevy::ui::UiSystems::Prepare),
            );
        let size = UVec2::new(1280, 720);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: size,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: size,
                    ..default()
                }),
                ..default()
            },
            bevy::ui::IsDefaultUiCamera,
        ));
        let (mut list, mut node, fill, border) = frame();
        list.rows = vec![MenuListRow::pill("Status")];
        node.display = Display::Flex;
        place_titled_pane(&mut node);
        app.world_mut()
            .commands()
            .spawn((list, node, fill, border))
            .with_children(|pane| {
                spawn_title_row(pane, |row| style::spawn_title(row, (), "Commands"));
                spawn_slots(pane, 1, |_, _| {});
            });
        app.world_mut().flush();
        app.finish();
        app.cleanup();
        for _ in 0..3 {
            app.update();
        }
        let world = app.world_mut();
        let (row, layer) = world
            .query_filtered::<(Entity, &ZIndex), With<crate::hud::chrome::TitleRow>>()
            .single(world)
            .map(|(row, layer)| (row, layer.0))
            .unwrap();
        assert!(layer > 0, "the title draws over the rows");
        let top = |world: &World, entity: Entity| {
            let node = world.get::<ComputedNode>(entity).unwrap();
            let at = world.get::<bevy::ui::UiGlobalTransform>(entity).unwrap();
            at.translation.y - node.size().y * 0.5
        };
        let centre = top(world, row) + world.get::<ComputedNode>(row).unwrap().size().y * 0.5;
        let pill = world
            .query_filtered::<Entity, With<MenuCellCursor>>()
            .single(world)
            .unwrap();
        // The title's capitals are 0.73 of its size, centred on the rule.
        let title_bottom = centre + style::text_size::RULE_TITLE.pt() * 0.73 / 2.0;
        assert!(
            top(world, pill) >= title_bottom,
            "pill top {} title bottom {title_bottom}",
            top(world, pill)
        );
    }

    fn pills(labels: &[&str]) -> Vec<MenuListRow> {
        labels
            .iter()
            .map(|label| MenuListRow::pill(*label))
            .collect()
    }

    fn rows(labels: &[&str]) -> Vec<MenuListRow> {
        labels
            .iter()
            .map(|label| MenuListRow::new(*label))
            .collect()
    }

    /// The focus bar each visible row draws, by slot.
    fn bars(app: &App, list: Entity) -> Vec<bool> {
        let world = app.world();
        shown(world, list)
            .iter()
            .map(|row| {
                let cell = world
                    .get::<Children>(row.entity)
                    .expect("row parts")
                    .iter()
                    .find(|child| world.get::<MenuCellCursor>(*child).is_some())
                    .expect("label cell");
                !world
                    .get::<BackgroundGradient>(cell)
                    .expect("cell fill")
                    .0
                    .is_empty()
            })
            .collect()
    }

    #[test]
    fn a_tinted_pill_keeps_its_colour_until_the_cursor_is_on_it() {
        let mut tinted = rows(&["Monstrosity", "Comment"]);
        for row in &mut tinted {
            row.pill = true;
        }
        tinted[0].pill_tint = Some(theme::PILL_TINT_RED);
        let (mut app, entity) = app(MenuList {
            rows: tinted,
            cursor: Some(1),
            focused: true,
            ..default()
        });
        let fill = |app: &App, slot: usize| {
            let cell = cells_and_icons(app, entity)[slot].0;
            app.world().get::<BackgroundGradient>(cell).unwrap().clone()
        };
        assert_ne!(fill(&app, 0), slot_pill::pill_fill(false));
        app.world_mut().get_mut::<MenuList>(entity).unwrap().cursor = Some(0);
        app.update();
        assert_eq!(fill(&app, 0), slot_pill::pill_fill(true));
    }

    #[test]
    fn detail_column_and_label_tint_are_opt_in() {
        let tint = Color::srgb_u8(128, 255, 160);
        let mut row = MenuListRow::new("Linkshell");
        row.note = Some("Group".into());
        row.label_tint = Some(tint);
        row.detail_column = true;
        let (app, entity) = app(MenuList {
            rows: vec![row],
            cursor: Some(0),
            focused: true,
            ..default()
        });
        let world = app.world();
        let shown_row = &shown(world, entity)[0];
        assert_eq!(shown_row.color, tint);
        let note = world
            .get::<Children>(shown_row.entity)
            .unwrap()
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::Note)))
            .unwrap();
        assert_eq!(world.get::<Node>(note).unwrap().width, Val::Percent(50.0));
        assert_eq!(world.get::<TextColor>(note).unwrap().0, theme::TEXT);
    }

    /// Whether row `slot` shows the note arrow and the note pearl.
    fn note_icons(app: &App, list: Entity, slot: usize) -> (bool, bool) {
        let world = app.world();
        let row = shown(world, list)[slot].entity;
        let displayed = |entity: Entity| {
            world
                .get::<Node>(entity)
                .is_some_and(|n| n.display != Display::None)
        };
        let children = world.get::<Children>(row).unwrap();
        let arrow = children
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::NoteArrow)))
            .is_some_and(displayed);
        let pearl = children
            .iter()
            .find(|child| world.get::<slot_pill::SlotPillIcon>(*child).is_some())
            .is_some_and(displayed);
        (arrow, pearl)
    }

    #[test]
    fn a_note_draws_its_arrow_or_pearl_and_no_note_draws_neither() {
        let mut tell = MenuListRow::new("Tell");
        tell.note = Some("Surveyfour".into());
        tell.note_icon = Some(NoteIcon::Arrow);
        let mut shell = MenuListRow::new("Linkshell");
        shell.note = Some("Surveyls".into());
        shell.note_icon = Some(NoteIcon::Pearl(theme::CURSOR));
        let mut bare = MenuListRow::new("Say");
        bare.note_icon = Some(NoteIcon::Arrow);
        let (app, entity) = app(MenuList {
            rows: vec![tell, shell, bare],
            ..default()
        });
        assert_eq!(note_icons(&app, entity, 0), (true, false));
        assert_eq!(note_icons(&app, entity, 1), (false, true));
        assert_eq!(note_icons(&app, entity, 2), (false, false));
    }

    /// The label cell and slot icon of each visible row, by slot.
    fn cells_and_icons(app: &App, list: Entity) -> Vec<(Entity, Entity)> {
        let world = app.world();
        shown(world, list)
            .iter()
            .map(|row| {
                let cell = world
                    .get::<Children>(row.entity)
                    .unwrap()
                    .iter()
                    .find(|child| world.get::<MenuCellCursor>(*child).is_some())
                    .unwrap();
                let icon = world
                    .get::<Children>(cell)
                    .unwrap()
                    .iter()
                    .find(|child| world.get::<slot_pill::SlotPillIcon>(*child).is_some())
                    .unwrap();
                (cell, icon)
            })
            .collect()
    }

    #[test]
    fn an_empty_slot_pill_row_still_draws_its_pill_and_icon() {
        let icon_color = Color::srgb_u8(128, 46, 96);
        let mut slots = rows(&["", "", "Home"]);
        for row in &mut slots {
            row.slot_pill = Some(icon_color);
        }
        let (mut app, entity) = app(MenuList {
            rows: slots,
            cursor: Some(1),
            focused: true,
            ..default()
        });
        let parts = cells_and_icons(&app, entity);
        assert_eq!(parts.len(), 3);
        for (slot, (cell, icon)) in parts.iter().enumerate() {
            let world = app.world();
            assert_eq!(
                world.get::<BackgroundGradient>(*cell).unwrap(),
                &slot_pill::pill_fill(slot == 1)
            );
            assert_eq!(world.get::<Node>(*icon).unwrap().display, Display::Flex);
            assert_eq!(
                world.get::<BackgroundGradient>(*icon).unwrap(),
                &slot_pill::icon_fill(icon_color)
            );
            assert_eq!(
                world.get::<Node>(*cell).unwrap().padding.left,
                slot_pill::PILL_LABEL_INSET.val()
            );
            let row = world.get::<ChildOf>(*cell).unwrap().parent();
            let padding = world.get::<Node>(row).unwrap().padding;
            assert_eq!(
                (padding.left, padding.right),
                (POINTER_ROOM.val(), PILL_ROW_END.val())
            );
        }

        // A plain list on the same slots drops the pills and icons.
        *app.world_mut().get_mut::<MenuList>(entity).unwrap() = MenuList {
            rows: rows(&["A", "B", "C"]),
            cursor: Some(1),
            focused: true,
            ..default()
        };
        app.update();
        assert_eq!(bars(&app, entity), vec![false, true, false]);
        for (cell, icon) in cells_and_icons(&app, entity) {
            let world = app.world();
            assert_eq!(world.get::<Node>(icon).unwrap().display, Display::None);
            assert_eq!(
                world.get::<Node>(cell).unwrap().border_radius,
                BorderRadius::all(FOCUS_BAR_RADIUS.val())
            );
        }
    }

    #[test]
    fn a_pill_button_holds_the_cursor_only_while_focused() {
        let button = pill_button("View Wares", true);
        assert_eq!(button.rows, [MenuListRow::pill("View Wares")]);
        assert_eq!((button.cursor, button.focused), (Some(0), true));
        let resting = pill_button("View Wares", false);
        assert_eq!((resting.cursor, resting.focused), (None, false));
    }

    #[test]
    fn a_centred_pill_button_balances_its_room_on_both_sides() {
        let (app, list) = app(centered_pill_button("Unequip All", true));
        let world = app.world();
        let row = world
            .get::<Children>(list)
            .unwrap()
            .iter()
            .find(|child| world.get::<MenuListSlot>(*child).is_some())
            .unwrap();
        let padding = world.get::<Node>(row).unwrap().padding;
        assert_eq!(padding.left, padding.right);
        let cell = world
            .get::<Children>(row)
            .unwrap()
            .iter()
            .find(|child| world.get::<MenuCellCursor>(*child).is_some())
            .unwrap();
        let cell = world.get::<Node>(cell).unwrap();
        assert_eq!(cell.padding.left, CENTERED_PILL_LABEL_INSET.val());
        assert_eq!(cell.padding.right, CENTERED_PILL_LABEL_INSET.val());
    }

    #[test]
    fn a_pill_row_draws_its_pill_without_an_icon() {
        let (app, entity) = app(MenuList {
            rows: vec![MenuListRow::pill("Markers"), MenuListRow::pill("Wide Scan")],
            cursor: Some(1),
            focused: true,
            ..default()
        });
        for (slot, (cell, icon)) in cells_and_icons(&app, entity).into_iter().enumerate() {
            let world = app.world();
            assert_eq!(
                world.get::<BackgroundGradient>(cell).unwrap(),
                &slot_pill::pill_fill(slot == 1)
            );
            assert_eq!(
                world.get::<Node>(cell).unwrap().border_radius,
                BorderRadius::all(slot_pill::PILL_RADIUS.val())
            );
            assert_eq!(world.get::<Node>(icon).unwrap().display, Display::None);
            assert_eq!(
                world.get::<Node>(cell).unwrap().padding.left,
                PILL_ROW_LABEL_INSET.val()
            );
            let row = shown(world, entity)[slot].entity;
            let padding = world.get::<Node>(row).unwrap().padding;
            assert_eq!(
                (padding.left, padding.right),
                (PILL_ROW_INDENT.val(), PILL_ROW_END.val())
            );
        }
    }

    #[test]
    fn a_row_badge_stands_outside_the_label_cell_and_clears() {
        const GLYPH: &[Span] = &[[1.0, 1.0, 2.0, 2.0]];
        let mut list = MenuList {
            rows: vec![MenuListRow {
                badge: Some(GLYPH),
                ..MenuListRow::pill("To List")
            }],
            cursor: Some(0),
            ..default()
        };
        let (mut app, entity) = app(list.clone());
        let badge = |app: &App| {
            let world = app.world();
            let row = shown(world, entity)[0].entity;
            world
                .get::<Children>(row)
                .unwrap()
                .iter()
                .find(|child| world.get::<row_badge::RowBadge>(*child).is_some())
                .unwrap()
        };
        let shown_badge = badge(&app);
        let node = app.world().get::<Node>(shown_badge).unwrap();
        assert_eq!(node.display, Display::Flex);
        assert_eq!(node.width, row_badge::BADGE_SIZE.val());
        assert!(row_badge::BADGE_SIZE.pt() <= PILL_ROW_INDENT.pt());
        assert!(app.world().get::<Children>(shown_badge).is_some());
        // The pointer is the menu's only while the menu takes input, and it
        // stands left of the badge.
        let anchor_left = |app: &App| {
            let world = app.world();
            let row = shown(world, entity)[0].entity;
            world
                .get::<Children>(row)
                .unwrap()
                .iter()
                .filter(|child| world.get::<MenuCellCursor>(*child).is_some())
                .flat_map(|cell| world.get::<Children>(cell).unwrap().iter())
                .find(|child| {
                    world
                        .get::<menu_cell_art::ListMenuPointerAnchor>(*child)
                        .is_some()
                })
                .map(|anchor| world.get::<Node>(anchor).unwrap().left)
                .unwrap()
        };
        assert!(!shown(app.world(), entity)[0].pointer);
        list.focused = true;
        *app.world_mut().get_mut::<MenuList>(entity).unwrap() = list.clone();
        app.update();
        assert!(shown(app.world(), entity)[0].pointer);
        assert_eq!(
            anchor_left(&app),
            menu_cell_art::list_anchor_left(PILL_ROW_INDENT)
        );
        list.rows[0].badge = None;
        *app.world_mut().get_mut::<MenuList>(entity).unwrap() = list;
        app.update();
        let node = app.world().get::<Node>(shown_badge).unwrap();
        assert_eq!(node.display, Display::None);
        assert_eq!(
            anchor_left(&app),
            menu_cell_art::list_anchor_left(Length::points(0.0))
        );
    }

    #[test]
    fn leading_icon_inset_is_scoped_and_resets() {
        let mut list = MenuList {
            rows: rows(&["Shell"]),
            ..default()
        };
        let (mut app, entity) = app(list.clone());
        let cell = {
            let world = app.world();
            let row = shown(world, entity)[0].entity;
            world
                .get::<Children>(row)
                .unwrap()
                .iter()
                .find(|child| world.get::<MenuCellCursor>(*child).is_some())
                .unwrap()
        };
        assert_eq!(
            app.world().get::<Node>(cell).unwrap().padding.left,
            LABEL_INSET.val()
        );
        list.rows[0].leading_icon = true;
        *app.world_mut().get_mut::<MenuList>(entity).unwrap() = list.clone();
        app.update();
        assert_eq!(
            app.world().get::<Node>(cell).unwrap().padding.left,
            style::space::TOP_ROW.times(1.25).val()
        );
        list.rows[0].leading_icon = false;
        *app.world_mut().get_mut::<MenuList>(entity).unwrap() = list;
        app.update();
        assert_eq!(
            app.world().get::<Node>(cell).unwrap().padding.left,
            LABEL_INSET.val()
        );
    }

    #[test]
    fn only_the_cursor_row_draws_the_focus_bar_and_it_follows_the_cursor() {
        let mut disabled = MenuListRow::new("Bazaar");
        disabled.enabled = false;
        let mut list = MenuList {
            rows: vec![
                MenuListRow::new("Missions"),
                disabled,
                MenuListRow::new("Macros"),
            ],
            cursor: Some(0),
            focused: true,
            ..default()
        };
        let (mut app, entity) = app(list.clone());
        assert_eq!(bars(&app, entity), vec![true, false, false]);
        list.cursor = Some(1);
        *app.world_mut().get_mut::<MenuList>(entity).expect("list") = list;
        app.update();
        assert_eq!(bars(&app, entity), vec![false, true, false]);
    }

    #[test]
    fn a_pill_label_takes_white_ink_and_the_soft_edge_and_a_plain_row_keeps_the_ring() {
        assert_eq!(theme::PILL_TEXT, Color::WHITE);
        assert!(theme::PILL_SHADOW.alpha() < style::OUTLINE_STROKE.alpha());
        let (app, list) = app(MenuList {
            rows: vec![MenuListRow::pill("Auto"), MenuListRow::new("Sort")],
            ..default()
        });
        let shown = shown(app.world(), list);
        let colors: Vec<Color> = shown.iter().map(|row| row.color).collect();
        assert_eq!(colors, [theme::PILL_TEXT, theme::TEXT]);

        let world = app.world();
        let strokes = |row: Entity| -> Vec<Color> {
            let children = |entity: Entity| world.get::<Children>(entity).into_iter().flatten();
            children(row)
                .flat_map(|cell| children(*cell))
                .flat_map(|holder| children(*holder))
                .filter(|layer| world.get::<style::OutlineStroke>(**layer).is_some())
                .map(|layer| world.get::<TextColor>(*layer).unwrap().0)
                .collect()
        };
        let pill = strokes(shown[0].entity);
        let soft = pill.iter().filter(|c| **c == theme::PILL_SHADOW).count();
        let clear = pill.iter().filter(|c| **c == Color::NONE).count();
        assert_eq!((soft, clear), (3, 5));
        assert_eq!(strokes(shown[1].entity), [style::OUTLINE_STROKE; 8]);
    }

    #[test]
    fn a_list_shows_its_rows_and_hides_the_spare_slots() {
        let (app, list) = app(MenuList {
            rows: pills(&["Status", "Equipment"]),
            cursor: Some(1),
            focused: true,
            ..default()
        });
        let shown = shown(app.world(), list);
        assert_eq!(
            shown
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Status", "Equipment"]
        );
        assert_eq!(shown[0].color, theme::PILL_TEXT);
        assert_eq!(shown[1].color, FOCUS_TINT);
        assert_eq!(
            shown.iter().map(|row| row.pointer).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn a_list_without_input_keeps_the_cursor_colour_and_drops_the_pointer() {
        let (app, list) = app(MenuList {
            rows: pills(&["Chat", "Magic"]),
            cursor: Some(0),
            focused: false,
            ..default()
        });
        let shown = shown(app.world(), list);
        assert_eq!(shown[0].color, FOCUS_TINT);
        assert!(!shown[0].pointer);
    }

    #[test]
    fn a_disabled_row_is_dim_under_the_cursor_too() {
        let mut list = MenuList {
            rows: rows(&["Synthesis", "Map"]),
            cursor: Some(0),
            focused: true,
            ..default()
        };
        list.rows[0].enabled = false;
        list.rows[0].note = Some("not yet".into());
        list.rows[1].sideways = true;
        let (app, list) = app(list);
        let shown = shown(app.world(), list);
        assert_eq!(shown[0].color, theme::MUTED);
        assert!(
            shown[0].pointer,
            "the pointer still shows where the cursor is"
        );
        assert_eq!(shown[0].note.as_deref(), Some("not yet"));
        assert!(!shown[0].sideways);
        assert!(shown[1].sideways);
        assert_eq!(shown[1].note, None);
    }

    #[test]
    fn a_shorter_list_hides_the_rows_it_lost_and_their_pointer() {
        let (mut app, list) = app(MenuList {
            rows: rows(&["Yes", "No"]),
            cursor: Some(1),
            focused: true,
            ..default()
        });
        *app.world_mut().get_mut::<MenuList>(list).expect("list") = MenuList {
            rows: rows(&["Yes"]),
            cursor: Some(0),
            focused: true,
            ..default()
        };
        app.update();
        let shown = shown(app.world(), list);
        assert_eq!(shown.len(), 1);
        assert!(shown[0].pointer);
        let world = app.world_mut();
        let pointers = world
            .query::<&MenuCellCursor>()
            .iter(world)
            .filter(|cursor| **cursor == MenuCellCursor::Side)
            .count();
        assert_eq!(pointers, 1);
    }

    #[test]
    fn a_question_puts_its_answers_side_by_side_and_a_plain_list_stacks_them() {
        let (mut app, list) = app(MenuList {
            question: Some("Dismount?".into()),
            rows: rows(&["Yes", "No"]),
            cursor: Some(1),
            focused: true,
        });
        assert_eq!(
            probe::question(app.world(), list).as_deref(),
            Some("Dismount?")
        );
        let node = app.world().get::<Node>(list).expect("list node");
        assert_eq!(node.flex_direction, FlexDirection::Row);
        assert_eq!(node.flex_wrap, FlexWrap::Wrap);
        app.world_mut()
            .entity_mut(list)
            .insert(AnswerLayout::Stacked);
        app.update();
        let node = app.world().get::<Node>(list).expect("list node");
        assert_eq!(node.flex_direction, FlexDirection::Column);
        app.world_mut()
            .entity_mut(list)
            .insert(AnswerLayout::Horizontal);
        app.update();
        assert_eq!(
            app.world().get::<Node>(list).unwrap().flex_direction,
            FlexDirection::Row
        );
        app.world_mut()
            .get_mut::<MenuList>(list)
            .expect("list")
            .question = None;
        app.update();
        assert_eq!(probe::question(app.world(), list), None);
        let node = app.world().get::<Node>(list).expect("list node");
        assert_eq!(node.flex_direction, FlexDirection::Column);
        assert_eq!(shown(app.world(), list).len(), 2);
    }

    #[test]
    fn a_question_takes_wide_pills_at_its_right_and_the_list_face() {
        let (app, list) = app(MenuList {
            question: Some("Set objective?".into()),
            rows: rows(&["Yes", "No"]),
            cursor: Some(0),
            focused: true,
        });
        let world = app.world();
        assert_eq!(
            world.get::<Node>(list).unwrap().justify_content,
            JustifyContent::FlexEnd
        );
        let children = world.get::<Children>(list).unwrap();
        let question = children
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::Question)))
            .expect("question line");
        assert!(world.get::<ProportionalFace>(question).is_some());
        assert_eq!(
            world.get::<TextFont>(question).unwrap().font_size,
            style::text_size::LIST.into()
        );
        assert!(matches!(
            world.get::<LetterSpacing>(question),
            Some(LetterSpacing::Px(px)) if *px == style::text_size::LIST_ROW_TRACKING_PX
        ));
        let answers: Vec<&Node> = children
            .iter()
            .filter(|child| world.get::<MenuListSlot>(*child).is_some())
            .map(|child| world.get::<Node>(child).unwrap())
            .filter(|node| node.display != Display::None)
            .collect();
        assert_eq!(answers.len(), 2);
        for node in &answers {
            assert_eq!(node.min_width, ANSWER_ROW_WIDTH.val());
        }
        assert_eq!(answers[0].margin.right, Val::ZERO);
        assert_eq!(answers[1].margin.right, POINTER_ROOM.val());
    }

    /// The reference stacked question, two lines 14 apart, over pills 88 wide
    /// that start 20 inside the box.
    #[test]
    fn a_stacked_question_condenses_and_insets_its_pills() {
        let (mut app, list) = app(MenuList {
            question: Some("Allow yourself\n to be revived?".into()),
            rows: vec![MenuListRow::pill("Yes"), MenuListRow::pill("No")],
            cursor: Some(0),
            focused: true,
        });
        app.add_systems(Update, wrap_questions);
        app.world_mut()
            .entity_mut(list)
            .insert((AnswerLayout::Stacked, WrappedQuestion));
        app.update();
        let world = app.world();
        let children = world.get::<Children>(list).unwrap();
        let question = children
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::Question)))
            .expect("question line");
        assert_eq!(
            world.get::<LetterSpacing>(question),
            Some(&LetterSpacing::Px(style::text_size::NARROW_TRACKING_PX))
        );
        assert_eq!(
            world.get::<LineHeight>(question),
            Some(&LineHeight::RelativeToFont(14.0 / 15.0))
        );
        assert_eq!(
            world.get::<Node>(question).unwrap().margin,
            UiRect::horizontal(Length::points(2.0).val())
        );
        for child in children.iter() {
            let node = world.get::<Node>(child).unwrap();
            if world.get::<MenuListSlot>(child).is_none() || node.display == Display::None {
                continue;
            }
            assert_eq!(node.padding.left, Length::points(20.0).val());
            assert_eq!(node.padding.right, PILL_ROW_END.val());
        }
    }

    #[test]
    fn a_question_box_is_shaped_to_the_reference() {
        let mut node = Node::default();
        shape_question_box(&mut node);
        assert_eq!(node.width, QUESTION_BOX_WIDTH.val());
        assert_eq!(node.min_width, QUESTION_BOX_WIDTH.val());
        assert_eq!(node.min_height, QUESTION_BOX_HEIGHT.val());
        assert_eq!(node.align_content, AlignContent::SpaceBetween);
    }

    #[test]
    fn a_named_list_takes_the_item_size_and_picture_pitch_in_the_command_face() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn((Node::default(), RowText::Named))
                .with_children(|list| spawn_slots_in(list, RowText::Named, 1, |_, _| {}));
        });
        app.update();
        let world = app.world_mut();
        let mut rows = world.query_filtered::<&Node, With<MenuListSlot>>();
        assert_eq!(
            rows.single(world).expect("row").height,
            ICON_ROW_HEIGHT.val()
        );
        let mut labels = world.query_filtered::<&TextFont, With<MenuLabelFace>>();
        let size = bevy::text::FontSize::from(style::text_size::LIST);
        let sizes: Vec<_> = labels.iter(world).map(|font| font.font_size).collect();
        assert!(!sizes.is_empty());
        assert!(sizes.iter().all(|have| *have == size), "{sizes:?}");
    }

    #[test]
    fn a_plain_cursor_row_keeps_its_ink_on_the_reference_band() {
        let (app, list) = app(MenuList {
            rows: rows(&["Current Area", "All Areas"]),
            cursor: Some(0),
            focused: true,
            ..default()
        });
        let shown = shown(app.world(), list);
        assert_eq!(shown[0].color, theme::TEXT);
        assert_eq!(bars(&app, list), [true, false]);
        assert_eq!(focus_fill(true), list_view::cursor_band());
    }

    #[test]
    fn a_plain_or_tinted_cursor_row_draws_no_bar() {
        let (mut app, list) = app(MenuList {
            rows: rows(&["Yes", "No"]),
            cursor: Some(1),
            focused: true,
            ..default()
        });
        assert_eq!(bars(&app, list), [false, true]);
        app.world_mut().entity_mut(list).insert(CursorRow::Plain);
        app.update();
        assert_eq!(bars(&app, list), [false, false]);
        assert_eq!(shown(app.world(), list)[1].color, theme::TEXT);
        app.world_mut()
            .entity_mut(list)
            .insert(CursorRow::Tinted(theme::CURSOR_ROW_TEXT));
        app.update();
        assert_eq!(bars(&app, list), [false, false]);
        let shown_rows = shown(app.world(), list);
        assert_eq!(shown_rows[1].color, theme::CURSOR_ROW_TEXT);
        assert_eq!(shown_rows[0].color, theme::TEXT);
        assert!(shown_rows[1].pointer);
    }

    #[test]
    fn icon_pills_and_spanned_pills_take_the_pill_ink() {
        let mut icon = MenuListRow::new("Camp");
        icon.slot_pill = Some(Color::srgb_u8(200, 0, 0));
        let mut spanned = MenuListRow::pill("Red plain");
        spanned.spans = vec![LabelSpan {
            text: "Red plain".into(),
            color: None,
        }];
        let (app, list) = app(MenuList {
            rows: vec![icon, spanned],
            ..default()
        });
        let shown = shown(app.world(), list);
        assert_eq!(shown[0].color, theme::PILL_TEXT);

        let world = app.world();
        let children = |entity: Entity| world.get::<Children>(entity).into_iter().flatten();
        for row in &shown {
            // The outline copies of the label and the span copies under them.
            let strokes: Vec<Color> = children(row.entity)
                .flat_map(|cell| children(*cell))
                .flat_map(|holder| children(*holder))
                .filter(|layer| world.get::<style::OutlineStroke>(**layer).is_some())
                .flat_map(|layer| {
                    std::iter::once(layer)
                        .chain(children(*layer))
                        .filter_map(|part| world.get::<TextColor>(*part))
                        .map(|color| color.0)
                })
                .collect();
            assert!(strokes.contains(&theme::PILL_SHADOW));
            assert!(strokes
                .iter()
                .all(|c| *c == theme::PILL_SHADOW || *c == Color::NONE));
        }
    }

    #[test]
    fn a_coloured_span_keeps_its_colour_under_the_cursor() {
        let red = Color::srgb_u8(200, 0, 0);
        let icon = ui_font::ElementIcon::Fire;
        let mut row = MenuListRow::new("Red plain");
        row.spans = vec![
            LabelSpan {
                text: "Red".into(),
                color: Some(red),
            },
            LabelSpan {
                text: icon.cell(),
                color: None,
            },
            LabelSpan {
                text: " plain".into(),
                color: None,
            },
        ];
        let (mut app, list) = app(MenuList {
            rows: vec![row],
            cursor: Some(0),
            focused: true,
            ..default()
        });
        let label = app
            .world_mut()
            .query::<(Entity, &LabelRuns)>()
            .iter(app.world())
            .find(|(_, runs)| !runs.0.is_empty())
            .expect("spanned label")
            .0;
        assert_eq!(
            drawn_runs(app.world(), label),
            [
                ("Red".to_string(), red),
                (icon.cell(), theme::element_icon(icon)),
                (" plain".to_string(), theme::TEXT),
            ]
        );
        assert_eq!(
            shown(app.world(), list)[0].label,
            format!("Red{} plain", icon.cell())
        );
    }

    #[test]
    fn game_text_splits_spans_only_for_element_icons() {
        assert!(MenuListRow::game_text("None.").spans.is_empty());
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let row = MenuListRow::game_text(&format!("Cost {fire}5"));
        let spans: Vec<&str> = row.spans.iter().map(|span| span.text.as_str()).collect();
        assert_eq!(spans, ["Cost ", &ui_font::ElementIcon::Fire.cell(), "5"]);
    }

    #[test]
    fn a_heading_draws_its_subtitle_line_only_when_named() {
        let mut app = App::new();
        for subtitle in [Some("Line Edit"), None] {
            app.world_mut()
                .commands()
                .spawn(Node::default())
                .with_children(|pane| spawn_heading(pane, "Options", subtitle));
        }
        app.update();
        let lines: Vec<String> = app
            .world_mut()
            .query_filtered::<&Text, With<MenuSubtitle>>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect();
        assert_eq!(lines, ["+ : Line Edit"]);
        let mut faces = app
            .world_mut()
            .query_filtered::<(), (With<MenuSubtitle>, With<MenuLabelFace>)>();
        assert_eq!(faces.iter(app.world()).count(), 1);
    }
}

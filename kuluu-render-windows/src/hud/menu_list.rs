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

mod row_art;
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
use super::typography::{list_row_face, MenuLabelFace, ProportionalFace};
use kuluu_render_core::audio_state::{CursorRowState, MenuCursorRow};
use kuluu_render_ui::input_hints::HintText;
use kuluu_render_ui::ui_font::{drawable_text, tint_runs, TextRun};

#[cfg(test)]
pub(super) use row_art::RowBead;
pub(super) use row_art::{bead, bead_in, LeadingArt, BEAD_SIZE};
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
/// The solid triangle a choice bar draws for the same thing, as the reference's: its base and
/// the odd row count that makes its height.
const PILL_MARK_WIDTH: f32 = 10.0;
const PILL_MARK_ROWS: u8 = 11;
/// How far the triangle's dark edge stands below and right of it.
const PILL_MARK_DROP: f32 = 1.0;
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
    /// The [`Self::List`] face, each row at the picture row pitch, and the note as a second
    /// name column in that face, as Linkshell rows draw.
    Named,
    /// The [`Self::List`] face, and the note as a second column in the oblique command face, as
    /// the Search Area list draws its scope tags and counts.
    Tagged,
}

impl RowText {
    fn label_size(self) -> Length {
        match self {
            Self::Menu => LABEL_SIZE,
            Self::List | Self::Item | Self::Named | Self::Tagged => style::text_size::LIST,
        }
    }

    fn menu_face(self) -> bool {
        matches!(self, Self::Menu)
    }

    fn row_height(self) -> Length {
        match self {
            Self::Named => ICON_ROW_HEIGHT,
            Self::Menu | Self::List | Self::Item | Self::Tagged => ROW_HEIGHT,
        }
    }

    /// The reference draws list values smaller than their names. A list role
    /// value also takes [`list_view::slanted_value_style`].
    fn note_size(self) -> Length {
        match self {
            Self::Menu => NOTE_SIZE,
            Self::List | Self::Item => style::text_size::VALUE,
            Self::Named | Self::Tagged => style::text_size::LIST,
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
    /// Draws a picture at the left end of the row and starts the label past it.
    pub leading_art: Option<LeadingArt>,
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
            leading_art: None,
            underlined: false,
            centered: false,
            header: false,
            trailing: None,
            icon: None,
            badge: None,
        }
    }

    /// A row for text from the game, whose element icons and rank flags keep
    /// their colours.
    pub fn game_text(raw: &str) -> Self {
        let mut row = Self::new(drawable_text(raw));
        let runs = tint_runs(raw);
        if runs
            .iter()
            .any(|run| matches!(run, TextRun::Element(_) | TextRun::Rank(_)))
        {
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

/// The cursor band of a fixed-pitch row. It spans the whole row, the note column included,
/// as the reference list bars do.
#[derive(Component)]
struct RowBand;

fn row_band(role: RowText) -> impl Bundle {
    let inset = role.row_height().plus(-FOCUS_BAR_HEIGHT).times(0.5);
    (
        RowBand,
        Pickable::IGNORE,
        Node {
            left: POINTER_ROOM.val(),
            right: ROW_END.val(),
            top: inset.val(),
            bottom: inset.val(),
            border_radius: BorderRadius::all(FOCUS_BAR_RADIUS.val()),
            ..list_view::row_overlay_node()
        },
        focus_fill(false),
    )
}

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
        app.init_resource::<MenuCursorRow>();
        app.add_systems(
            Update,
            (
                note_cursor_row,
                (
                    restyle_row_faces,
                    draw_menu_lists,
                    draw_label_strokes,
                    draw_label_spans,
                )
                    .chain(),
                draw_row_icons,
                draw_pill_marks,
                draw_row_counts,
                row_art::draw,
                row_badge::draw,
                wrap_questions,
            )
                .in_set(MenuListSet)
                .before(style::sync_title_strokes),
        );
    }
}

/// Records whether the cursor row of the drawn list that takes input is dim. A list its
/// window does not lay out has no size.
fn note_cursor_row(
    lists: Query<(&MenuList, &ComputedNode, &InheritedVisibility)>,
    mut cursor_row: ResMut<MenuCursorRow>,
) {
    let mut rows = lists
        .iter()
        .filter(|(list, node, visible)| list.focused && !node.is_empty() && visible.get())
        .filter_map(|(list, ..)| list.rows.get(list.cursor?))
        .map(|row| CursorRowState::of(row.enabled));
    let row = rows.next().filter(|first| rows.all(|row| row == *first));
    cursor_row.set_if_neq(MenuCursorRow(row));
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
/// face and size. Notes follow a change to or from [`RowText::Tagged`].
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
            let Ok((part, menu_face)) = labels.get(label) else {
                continue;
            };
            if matches!(part, RowPart::Note) {
                let tagged = *role == RowText::Tagged;
                if tagged == menu_face {
                    continue;
                }
                if tagged {
                    commands
                        .entity(label)
                        .insert((MenuLabelFace, style::text_outline()));
                } else {
                    commands
                        .entity(label)
                        .remove::<(MenuLabelFace, TextShadow)>();
                }
                if let Ok(mut font) = fonts.get_mut(label) {
                    *font = style::text_font(role.note_size());
                }
                continue;
            }
            if !matches!(part, RowPart::Label) {
                continue;
            }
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

/// Spawns the title on a list frame's top rule, and the window key's hint line
/// under it when `subtitle` names one. Spawn it before [`spawn_slots`].
pub(super) fn spawn_heading(
    pane: &mut ChildSpawnerCommands,
    title: &str,
    subtitle: Option<&'static str>,
) {
    spawn_title_row(pane, |row| style::spawn_title(row, (), title));
    let Some(name) = subtitle else {
        return;
    };
    let hint = HintText::Window(name);
    pane.spawn((
        MenuSubtitle,
        hint,
        // The menu face is narrow enough that the line does not widen the list.
        MenuLabelFace,
        Node {
            height: ROW_HEIGHT.val(),
            margin: UiRect::horizontal(ROW_END.val()),
            align_items: AlignItems::Center,
            ..default()
        },
        Text::new(hint.fixed()),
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
    spawn_slot_rows(list, role, false, slots, |_, _| {}, mark);
}

/// [`spawn_slots`] whose labels wrap to the list width, so a long name grows its row.
pub(super) fn spawn_wrapping_slots(
    list: &mut ChildSpawnerCommands,
    slots: usize,
    mark: impl FnMut(&mut EntityCommands, usize),
) {
    spawn_slot_rows(list, RowText::Menu, true, slots, |_, _| {}, mark);
}

/// [`spawn_slots_in`] whose owner adds cells inside each row's cursor bar, after the label.
pub(super) fn spawn_filled_slots(
    list: &mut ChildSpawnerCommands,
    role: RowText,
    slots: usize,
    fill: impl FnMut(&mut ChildSpawnerCommands, usize),
    mark: impl FnMut(&mut EntityCommands, usize),
) {
    spawn_slot_rows(list, role, false, slots, fill, mark);
}

fn spawn_slot_rows(
    list: &mut ChildSpawnerCommands,
    role: RowText,
    wrap: bool,
    slots: usize,
    mut fill: impl FnMut(&mut ChildSpawnerCommands, usize),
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
        TextColor(theme::LIST_TEXT),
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
            // A wrapping row's bar follows its label's own height instead.
            if !wrap {
                row.spawn(row_band(role));
            }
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
                    row_art::spawn(cell);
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
                    fill(cell, slot);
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
                    note.insert(list_row_face());
                }
                RowText::Tagged => {
                    note.insert((MenuLabelFace, style::text_outline()));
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
            spawn_pill_mark(row);
        });
        mark(&mut row, slot);
    }
}

/// The triangle of a choice bar that opens a list.
#[derive(Component)]
struct PillSidewaysMark;

/// Spawns the hidden triangle of a slot, inside the right end of its bar and out of the row
/// flow.
fn spawn_pill_mark(row: &mut ChildSpawnerCommands) {
    let height = f32::from(PILL_MARK_ROWS);
    let spans = pixel_shape::side_triangle(PILL_MARK_WIDTH, PILL_MARK_ROWS, false);
    row.spawn((
        PillSidewaysMark,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            right: ROW_END.val(),
            width: style::pt(PILL_MARK_WIDTH),
            height: style::pt(height),
            ..default()
        },
    ))
    .with_children(|mark| {
        pixel_shape::spawn_dropped_shape(
            mark,
            PILL_MARK_WIDTH,
            height,
            &spans,
            Color::WHITE,
            PILL_MARK_DROP,
            style::text_outline().color,
        );
    });
}

/// Shows the triangle on each choice bar that opens a list.
fn draw_pill_marks(
    lists: Query<(&MenuList, &Children), Changed<MenuList>>,
    slots: Query<(&MenuListSlot, &Children)>,
    mut marks: Query<&mut Node, With<PillSidewaysMark>>,
) {
    for (list, list_children) in &lists {
        for (slot, children) in list_children.iter().filter_map(|row| slots.get(row).ok()) {
            let shown = list
                .rows
                .get(slot.0)
                .is_some_and(|row| row.pill && row.sideways);
            for child in children.iter() {
                if let Ok(mut node) = marks.get_mut(child) {
                    set_display(&mut node, if shown { Display::Flex } else { Display::None });
                }
            }
        }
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
            theme::LIST_TEXT,
            (
                LineHeight::Px(WRAPPED_LINE_HEIGHT.pt()),
                WRAPPED_INDENT.pt(),
            ),
        );
        return;
    }
    match role {
        RowText::Menu => style::spawn_outlined(
            cell,
            Node::default(),
            (main, MenuLabelFace),
            "",
            size,
            theme::LIST_TEXT,
        ),
        RowText::List | RowText::Item | RowText::Named | RowText::Tagged => style::spawn_outlined(
            cell,
            Node::default(),
            (main, ProportionalFace),
            "",
            size,
            theme::LIST_TEXT,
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
        if row.draws_pill() {
            theme::DISABLED_PILL_TEXT
        } else {
            theme::DISABLED_LIST_TEXT
        }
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
        theme::LIST_TEXT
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
    } else if let Some(art) = row.leading_art {
        art.left().val()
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

/// The bands of [`row_band`], apart from every other node the list draw writes.
type RowBands<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, &'static mut BackgroundGradient),
    (
        With<RowBand>,
        Without<MenuList>,
        Without<MenuListSlot>,
        Without<MenuCellCursor>,
        Without<RowPart>,
        Without<slot_pill::SlotPillIcon>,
        Without<slot_pill::LeadingDot>,
    ),
>;

/// Whether the band of row `slot` shows: a plain row under a bar cursor. Pill and header rows
/// light their label cell instead.
fn band_lit(list: &MenuList, mark: CursorRow, slot: usize, row: Option<&MenuListRow>) -> bool {
    list.cursor == Some(slot)
        && mark == CursorRow::Bar
        && row.is_some_and(|row| !(row.header || row.draws_pill()))
}

/// Fits a row's band to the row's room and lights it under the cursor.
fn place_band(
    node: &mut Mut<Node>,
    fill: &mut Mut<BackgroundGradient>,
    (left, right): (Val, Val),
    lit: bool,
) {
    if node.left != left {
        node.left = left;
    }
    if node.right != right {
        node.right = right;
    }
    let want = focus_fill(lit);
    if **fill != want {
        **fill = want;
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

/// A column of rows, or a question's answers side by side under it.
fn lay_out_list(node: &mut Mut<Node>, side_by_side: bool) {
    let (direction, wrap, justify, gap) = if side_by_side {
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
        node.flex_direction,
        node.flex_wrap,
        node.justify_content,
        node.row_gap,
    );
    if have != (direction, wrap, justify, gap) {
        node.flex_direction = direction;
        node.flex_wrap = wrap;
        node.justify_content = justify;
        node.row_gap = gap;
    }
}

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
    mut bands: RowBands,
) {
    for (list, mut list_node, list_children, answer_layout, mark, role, pitch) in &mut lists {
        let mark = mark.copied().unwrap_or_default();
        lay_out_list(
            &mut list_node,
            list.question.is_some() && answer_layout != Some(&AnswerLayout::Stacked),
        );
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
            let banded = children.iter().any(|child| bands.contains(child));
            for &child in children {
                if let Ok((mut band, mut band_fill)) = bands.get_mut(child) {
                    let lit = band_lit(list, mark, slot, row);
                    place_band(&mut band, &mut band_fill, (indent, end.val()), lit);
                    continue;
                }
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
                            focus_fill(!banded && on_cursor && mark == CursorRow::Bar),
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
                        Some(RowText::List | RowText::Named | RowText::Tagged) => {
                            style::text_size::LIST_ROW_TRACKING_PX
                        }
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
                    RowPart::Mark => draw_mark(row, &mut node),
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

/// The chevron at the end of a plain row that opens a list. A choice bar draws its triangle
/// instead ([`draw_pill_marks`]).
fn draw_mark(row: &MenuListRow, node: &mut Mut<Node>) {
    set_display(
        node,
        if row.sideways && !row.pill {
            Display::Flex
        } else {
            Display::None
        },
    );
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
                draw_pill_marks,
                row_art::draw,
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
                let sideways = children.iter().any(|child| {
                    (part(child, |part| matches!(part, RowPart::Mark))
                        || world.get::<PillSidewaysMark>(child).is_some())
                        && displayed(child)
                });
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
                                LineRun::Lit(..)
                                | LineRun::Mark(_)
                                | LineRun::Rank(_)
                                | LineRun::Info => String::new(),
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
mod tests;

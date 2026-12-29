//! Draws the Config list pages and publishes the help line of submenus and
//! lists.
//!
//! The list window stands in the left column under the help bar while the
//! submenu stays at the right. The Log list is one frame: a title strip with
//! the window name between two switch arrows, then one row per category
//! with an ON or OFF chip. The Font Colors list is two frames: a sample line
//! in the category's colour, which becomes the RGB editor on Enter, and the
//! category rows, with a scroll bar when they do not all fit. The reset box
//! of a Default row stands under the submenu. All are built once; cursor and
//! values restyle the existing nodes.

use bevy::prelude::*;
use bevy::text::LetterSpacing;

use super::{
    open_list, ColorListCursor, ConfigListCursors, ConfigListId, EditorFocus, LogRow, RowGroup,
    COLOR_LEVELS, COLOR_LIST_ROWS,
};
use super::{ConfigSubmenuIdExt, RowGroupExt};
use crate::hud::chrome::menu_frame;
use crate::hud::config_page::ConfigFieldValuesExt;
use crate::hud::config_page::{
    row_label, row_tracking_px, ConfigFieldValues, ConfigPagePresenterSet, ConfigPageText,
};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_cell_art::{self, MenuCellCursor};
use crate::hud::menu_list::ROW_HEIGHT;
use crate::hud::pixel_shape;
use crate::hud::style::{self, space, theme, Length};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_render_ui::row_budget::{BudgetFixed, RowBudget};

const INDENT: Length = Length::points(8.0);
const ROW_GAP: Length = Length::points(1.0);
const HAIRLINE: Length = Length::points(1.0);
const LABEL_SIZE: Length = Length::points(12.0);
const CHIP_WIDTH: Length = Length::points(30.0);
const CHIP_HEIGHT: Length = Length::points(12.0);
const CHIP_SIZE: Length = Length::points(9.0);
const CHIP_GAP: Length = Length::points(10.0);
const LIST_INDENT: Length = Length::points(28.0);
/// The width a colour row leaves its label: the pane less the frame border,
/// the row indent and the scroll bar with its margin.
const COLOR_LABEL_ROOM_PT: f32 = space::LIST_PANE_WIDTH.pt()
    - 2.0 * HAIRLINE.pt()
    - LIST_INDENT.pt()
    - INDENT.pt()
    - space::SCROLL_BAR_WIDTH.pt();
/// The width a Log row leaves its label: the pane less the frame border, the
/// row indent and the chip with its gap.
const LOG_LABEL_ROOM_PT: f32 = space::LIST_PANE_WIDTH.pt()
    - 2.0 * HAIRLINE.pt()
    - LIST_INDENT.pt()
    - CHIP_WIDTH.pt()
    - CHIP_GAP.pt();
/// The reference spaces Font Colors rows wider than menu rows.
const COLOR_ROW_HEIGHT: Length = ROW_HEIGHT.plus(space::GUTTER);
const SAMPLE_HEIGHT: Length = ROW_HEIGHT.times(3.0);
const BAR_WIDTH: Length = Length::points(72.0);
const BAR_HEIGHT: Length = ROW_HEIGHT.times(0.5);
const MARK_WIDTH: Length = Length::points(12.0);
const BUTTON_SIZE: Length = ROW_HEIGHT.times(2.0);
const BUTTON_GAP: Length = Length::points(4.0);

const HEADING_BAR: Color = Color::srgba_u8(115, 102, 140, 140);
const CHIP_FILL: Color = Color::srgb_u8(110, 92, 80);
const CHIP_EDGE: Color = Color::srgb_u8(60, 48, 40);
const TRACK_FILL: Color = Color::srgb_u8(51, 59, 107);
const BUTTON_FILL: Color = Color::srgb_u8(102, 110, 168);
/// The reference fills the button under the cursor orange, as it does pills.
const BUTTON_FOCUS_FILL: Color = Color::srgb_u8(204, 107, 36);
const RED_FILL: Color = Color::srgb_u8(180, 30, 30);
const GREEN_FILL: Color = Color::srgb_u8(40, 170, 40);
const BLUE_FILL: Color = Color::srgb_u8(30, 40, 170);

/// The help bar's title and line while a Config submenu or list is open.
/// `None` otherwise.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigSubmenuHelp(pub Option<(String, String)>);

/// Spawns the list window in `spawn_schedule` and keeps it current. The
/// window is an `InGameEntity`, so session cleanup removes it.
pub struct ConfigSubmenuPresenterPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ConfigSubmenuPresenterPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ConfigSubmenuPresenterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfigFieldValues>()
            .init_resource::<ConfigListCursors>()
            .init_resource::<ConfigSubmenuHelp>()
            .init_resource::<ConfigPageText>()
            .init_resource::<crate::hud::menu::DynamicMenu>()
            .add_systems(self.spawn_schedule, (spawn_list_window, spawn_reset_box))
            .add_systems(
                Update,
                (
                    follow_open_list,
                    style_list_window,
                    style_reset_box,
                    publish_submenu_help,
                )
                    .chain()
                    .in_set(ConfigPagePresenterSet),
            );
        app.world_mut()
            .resource_mut::<crate::hud::menu::DynamicMenu>()
            .config_submenus = true;
    }
}

#[derive(Component)]
pub struct ConfigListWindow;

#[derive(Component)]
struct LogPanel;

/// The Font Colors rows' frame, which holds their row budget.
#[derive(Component)]
struct ColorListFrame;

#[derive(Component)]
pub struct LogTitle;

/// One Log row. Rows past the open group's last stay hidden.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogLine {
    pub row: usize,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogLabelText {
    pub row: usize,
}

/// The ON or OFF chip of a Log row. The pointer hangs from it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogChip {
    pub row: usize,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogChipText {
    pub row: usize,
}

#[derive(Component)]
struct ColorPanel;

#[derive(Component)]
pub struct ColorSampleText;

#[derive(Component)]
struct ColorEditorGroup;

/// One visible Font Colors row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSlot {
    pub slot: usize,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSlotText {
    pub slot: usize,
}

#[derive(Component)]
struct ColorScrollTrack;

#[derive(Component)]
struct ColorScrollThumb;

/// The Yes/No box of a Default row.
#[derive(Component)]
pub struct ResetBox;

/// A row of the reset box.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetOption {
    pub yes: bool,
}

/// A cursor stop of the RGB editor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorStop(pub EditorFocus);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorFill {
    pub channel: usize,
}

fn label(text: &str, color: Color) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(LABEL_SIZE),
        TextColor(color),
        style::text_outline(),
        bevy::picking::Pickable::IGNORE,
    )
}

fn framed() -> impl Bundle {
    let (mut node, background, border) = menu_frame();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::axes(Val::ZERO, ROW_GAP.val());
    node.row_gap = ROW_GAP.val();
    (node, background, border)
}

/// [`framed`] with the rows stacked edge to edge, inset like the reference
/// list panes.
fn list_frame() -> impl Bundle {
    let (mut node, background, border) = menu_frame();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::axes(Val::ZERO, space::GUTTER.val());
    node.row_gap = Val::ZERO;
    (node, background, border)
}

fn spawn_list_window(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ConfigListWindow,
            HudPlace::at(HudRegion::LeftStack),
            crate::hud::item_screen::CoversCompassClock,
            GlobalZIndex(style::WINDOW_Z),
            Node {
                width: space::LIST_PANE_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                row_gap: ROW_GAP.val(),
                ..default()
            },
        ))
        .with_children(|window| {
            let (mut node, background, border) = menu_frame();
            node.flex_direction = FlexDirection::Column;
            node.padding = UiRect::axes(Val::ZERO, space::GUTTER.val());
            node.row_gap = Val::ZERO;
            // Every group stands in the same pane, whatever its row count.
            node.min_height = space::LIST_PANE_HEIGHT.val();
            window
                .spawn((
                    LogPanel,
                    RowBudget::new(most_log_rows(), ROW_HEIGHT.pt()),
                    node,
                    background,
                    border,
                ))
                .with_children(spawn_log_panel);
            window
                .spawn((
                    ColorPanel,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: space::GUTTER.val(),
                        ..default()
                    },
                ))
                .with_children(spawn_color_panel);
        });
}

/// Rows of the longest Log group.
fn most_log_rows() -> usize {
    RowGroup::ALL
        .into_iter()
        .map(|group| group.rows().len())
        .max()
        .unwrap_or(0)
}

fn spawn_log_panel(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            BudgetFixed(space::GUTTER.pt()),
            Node {
                padding: UiRect::axes(INDENT.val(), HAIRLINE.val()),
                margin: UiRect::bottom(space::GUTTER.val()),
                align_items: AlignItems::Center,
                column_gap: INDENT.val(),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(HEADING_BAR, 0.0),
                ColorStop::percent(HEADING_BAR.with_alpha(0.0), 100.0),
            ])),
        ))
        .with_children(|strip| {
            pixel_shape::spawn_page_arrow(strip, Node::default(), true);
            crate::hud::config_page::spawn_title_text(
                strip,
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                LogTitle,
            );
            pixel_shape::spawn_page_arrow(strip, Node::default(), false);
        });
    for row in 0..most_log_rows() {
        panel
            .spawn((
                LogLine { row },
                Node {
                    height: ROW_HEIGHT.val(),
                    align_items: AlignItems::Center,
                    column_gap: CHIP_GAP.val(),
                    padding: UiRect::left(LIST_INDENT.val()),
                    ..default()
                },
            ))
            .with_children(|line| {
                line.spawn((
                    LogChip { row },
                    MenuCellCursor::Hidden,
                    Node {
                        width: CHIP_WIDTH.val(),
                        height: CHIP_HEIGHT.val(),
                        border: UiRect::all(HAIRLINE.val()),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..default()
                    },
                    BackgroundColor(CHIP_FILL),
                    BorderColor::all(CHIP_EDGE),
                ))
                .with_children(|chip| {
                    menu_cell_art::spawn_pointer_anchor(chip);
                    chip.spawn((
                        LogChipText { row },
                        Text::new(""),
                        style::text_font(CHIP_SIZE),
                        TextColor(theme::TEXT),
                        style::text_outline(),
                        bevy::picking::Pickable::IGNORE,
                    ));
                });
                line.spawn((LogLabelText { row }, row_label("", theme::TEXT)));
            });
    }
}

fn spawn_color_panel(panel: &mut ChildSpawnerCommands) {
    panel.spawn(list_frame()).with_children(|frame| {
        frame
            .spawn(Node {
                min_height: SAMPLE_HEIGHT.val(),
                align_items: AlignItems::Center,
                padding: UiRect {
                    left: INDENT.val(),
                    right: BUTTON_GAP.val(),
                    ..default()
                },
                column_gap: BUTTON_GAP.val(),
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    ColorSampleText,
                    Node {
                        flex_grow: 1.0,
                        padding: UiRect::left(INDENT.val()),
                        ..default()
                    },
                    row_label("", theme::TEXT),
                ));
                line.spawn((
                    ColorEditorGroup,
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: BUTTON_GAP.val(),
                        display: Display::None,
                        ..default()
                    },
                ))
                .with_children(spawn_editor);
            });
    });
    let budget = RowBudget::new(COLOR_LIST_ROWS, COLOR_ROW_HEIGHT.pt());
    let mut list = panel.spawn((ColorListFrame, budget, list_frame()));
    list.with_children(|frame| {
        frame
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                ..default()
            })
            .with_children(|body| {
                body.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    padding: UiRect::left(LIST_INDENT.val()),
                    ..default()
                })
                .with_children(|rows| {
                    for slot in 0..COLOR_LIST_ROWS {
                        rows.spawn((
                            ColorSlot { slot },
                            MenuCellCursor::Hidden,
                            Node {
                                height: COLOR_ROW_HEIGHT.val(),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|cell| {
                            menu_cell_art::spawn_pointer_anchor(cell);
                            cell.spawn((ColorSlotText { slot }, row_label("", theme::TEXT)));
                        });
                    }
                });
                body.spawn((
                    ColorScrollTrack,
                    Node {
                        width: space::SCROLL_BAR_WIDTH.val(),
                        margin: UiRect::left(INDENT.val()),
                        ..default()
                    },
                    BackgroundColor(theme::SCROLL_TRACK),
                ))
                .with_child((
                    ColorScrollThumb,
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(theme::SCROLL_THUMB),
                ));
            });
    });
}

fn spawn_editor(group: &mut ChildSpawnerCommands) {
    group
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|bars| {
            for (channel, ((letter, fill), letter_color)) in
                [("R", RED_FILL), ("G", GREEN_FILL), ("B", BLUE_FILL)]
                    .into_iter()
                    .zip(theme::CHANNEL_LETTERS)
                    .enumerate()
            {
                bars.spawn(Node {
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn((
                        EditorStop(EditorFocus::Channel(channel)),
                        MenuCellCursor::Hidden,
                        Node {
                            width: MARK_WIDTH.val(),
                            justify_content: JustifyContent::FlexEnd,
                            ..default()
                        },
                    ))
                    .with_children(|cell| {
                        menu_cell_art::spawn_pointer_anchor(cell);
                        cell.spawn((
                            Text::new(letter),
                            style::text_font(CHIP_SIZE),
                            TextColor(letter_color),
                            style::text_outline(),
                        ));
                    });
                    bar.spawn((
                        Node {
                            width: BAR_WIDTH.val(),
                            height: BAR_HEIGHT.val(),
                            border_radius: BorderRadius::all(Val::Percent(50.0)),
                            ..default()
                        },
                        BackgroundColor(TRACK_FILL),
                    ))
                    .with_child((
                        EditorFill { channel },
                        Node {
                            height: Val::Percent(100.0),
                            border_radius: BorderRadius::all(Val::Percent(50.0)),
                            ..default()
                        },
                        BackgroundColor(fill),
                    ));
                });
            }
        });
    for (focus, text) in [(EditorFocus::Ok, "OK"), (EditorFocus::Cancel, "Cancel")] {
        group
            .spawn((
                EditorStop(focus),
                MenuCellCursor::Hidden,
                Node {
                    width: BUTTON_SIZE.val(),
                    height: BUTTON_SIZE.val(),
                    border: UiRect::all(HAIRLINE.val()),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(BUTTON_FILL),
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|button| {
                menu_cell_art::spawn_pointer_anchor(button);
                button.spawn((
                    Text::new(text),
                    style::text_font(CHIP_SIZE),
                    TextColor(theme::TEXT),
                    style::text_outline(),
                ));
            });
    }
}

/// Assigns a differing value only. The comparison reads through `Deref`, so
/// an equal value leaves a `Mut` component's change tick, and UI layout, alone.
/// A function taking `&mut field` would mark the component changed first.
macro_rules! set {
    ($slot:expr, $want:expr $(,)?) => {{
        let want = $want;
        if $slot != want {
            $slot = want;
        }
    }};
}

/// Colour levels as sRGB channels of eight bytes per level, unclamped up to
/// 504 of 255. The reference adds a log glyph's colour to the pixels under it
/// before it clamps, so a level above 31 still brightens a partly covered
/// pixel (docs/font-colors-level-to-pixel-sweep-paired-check-implement-846d-w42-20261220.json).
pub fn unclamped_rgb(levels: [u16; 3]) -> Color {
    let [r, g, b] = levels.map(|level| f32::from(level * 8) / 255.0);
    Color::Srgba(Srgba::rgb(r, g, b))
}

/// Colour levels as 8-bit sRGB channels. The reference sample brightens
/// about 8 of 255 for each level and is full from half the bar.
pub fn rgb(levels: [u16; 3]) -> Color {
    let [r, g, b] = levels.map(|level| u8::try_from(level * 8).unwrap_or(u8::MAX));
    Color::srgb_u8(r, g, b)
}

/// The sample characters the editor header keeps.
const HEADER_CHARS: usize = 17;

/// The editor header: the sample cut short with "...". The reference cuts
/// by drawn width, mid-word: "Player: Color of ...", "Player starts cas...".
fn editor_header(sample: &str) -> String {
    if sample.chars().count() <= HEADER_CHARS {
        return sample.to_string();
    }
    let cut: String = sample.chars().take(HEADER_CHARS).collect();
    format!("{cut}...")
}

fn spawn_reset_box(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ResetBox,
            HudPlace::at(HudRegion::RightMenus).order(1),
            GlobalZIndex(style::WINDOW_Z),
            framed(),
        ))
        .with_children(|frame| {
            for (yes, text) in [(true, "Yes"), (false, "No")] {
                frame
                    .spawn((
                        ResetOption { yes },
                        MenuCellCursor::Hidden,
                        Node {
                            padding: UiRect::horizontal(LIST_INDENT.val()),
                            ..default()
                        },
                    ))
                    .with_children(|cell| {
                        menu_cell_art::spawn_pointer_anchor(cell);
                        cell.spawn(label(text, theme::TEXT));
                    });
            }
        });
}

/// Places the cursors when a list opens, before it is drawn, and scrolls the
/// colour list until the rows its budget allows hold the cursor.
fn follow_open_list(
    mode: Res<InputMode>,
    budgets: Query<&RowBudget, With<ColorListFrame>>,
    mut cursors: ResMut<ConfigListCursors>,
) {
    let list = open_list(&mode);
    if cursors.shown() != list {
        cursors.follow(list);
    }
    if let Some(ConfigListId::FontColors(group)) = list {
        let mut viewport = ListViewport {
            start: cursors.colors.top,
        };
        viewport.follow_rows(cursors.colors.row, group.rows().len(), color_rows(&budgets));
        if cursors.colors.top != viewport.start {
            cursors.colors.top = viewport.start;
        }
    }
}

fn color_rows(budgets: &Query<&RowBudget, With<ColorListFrame>>) -> usize {
    budgets.single().map_or(COLOR_LIST_ROWS, RowBudget::visible)
}

fn style_reset_box(
    mode: Res<InputMode>,
    cursors: Res<ConfigListCursors>,
    mut boxes: Query<&mut Node, With<ResetBox>>,
    mut options: Query<(&ResetOption, &mut MenuCellCursor)>,
) {
    let open = matches!(open_list(&mode), Some(ConfigListId::Reset(_)));
    for mut node in &mut boxes {
        set!(
            node.display,
            if open { Display::Flex } else { Display::None },
        );
    }
    for (option, mut pointer) in &mut options {
        let here = open && option.yes == cursors.reset_yes;
        set!(
            *pointer,
            if here {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            },
        );
    }
}

type ListNodes<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'static, 'static, &'static mut Node, With<ConfigListWindow>>,
        Query<'static, 'static, (&'static mut Node, &'static RowBudget), With<LogPanel>>,
        Query<'static, 'static, &'static mut Node, With<ColorPanel>>,
        Query<'static, 'static, &'static mut Node, With<ColorEditorGroup>>,
        Query<'static, 'static, (&'static EditorFill, &'static mut Node)>,
        Query<'static, 'static, &'static mut Node, With<ColorScrollThumb>>,
        Query<
            'static,
            'static,
            (
                &'static mut Node,
                Option<&'static LogLine>,
                Option<&'static ColorSlot>,
            ),
            Or<(With<LogLine>, With<ColorSlot>, With<ColorScrollTrack>)>,
        >,
    ),
>;

type ListTexts<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'static, 'static, &'static mut Text, With<LogTitle>>,
        Query<'static, 'static, (&'static LogChipText, &'static mut Text)>,
        Query<'static, 'static, (&'static mut Text, &'static mut TextColor), With<ColorSampleText>>,
        Query<
            'static,
            'static,
            (
                &'static ColorSlotText,
                &'static mut Text,
                &'static mut LetterSpacing,
            ),
        >,
        Query<
            'static,
            'static,
            (
                &'static LogLabelText,
                &'static mut Text,
                &'static mut LetterSpacing,
            ),
        >,
    ),
>;

type ListCells<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'static, 'static, (&'static LogChip, &'static mut MenuCellCursor)>,
        Query<'static, 'static, (&'static ColorSlot, &'static mut MenuCellCursor)>,
        Query<
            'static,
            'static,
            (
                &'static EditorStop,
                &'static mut MenuCellCursor,
                &'static mut BackgroundColor,
            ),
        >,
    ),
>;

fn style_list_window(
    mode: Res<InputMode>,
    values: Res<ConfigFieldValues>,
    cursors: Res<ConfigListCursors>,
    mut nodes: ListNodes,
    mut texts: ListTexts,
    mut cells: ListCells,
    color_budgets: Query<&RowBudget, With<ColorListFrame>>,
    mut log_view: Local<ListViewport>,
) {
    let list = open_list(&mode);
    let log = match list {
        Some(ConfigListId::Log(window, group)) => Some((window, group.rows())),
        _ => None,
    };
    let colors = match list {
        Some(ConfigListId::FontColors(group)) => Some((cursors.colors, group.rows())),
        _ => None,
    };
    for mut node in &mut nodes.p0() {
        set!(node.display, shown(log.is_some() || colors.is_some()));
    }
    let mut log_rows = most_log_rows();
    for (mut node, budget) in &mut nodes.p1() {
        set!(node.display, shown(log.is_some()));
        log_rows = budget.visible();
        // A cut list gives up the shared pane height, which would not fit.
        set!(
            node.min_height,
            if log_rows < most_log_rows() {
                Val::Auto
            } else {
                space::LIST_PANE_HEIGHT.val()
            },
        );
    }
    for mut node in &mut nodes.p2() {
        set!(node.display, shown(colors.is_some()));
    }
    let editor = colors.and_then(|(c, _)| c.editor);
    for mut node in &mut nodes.p3() {
        set!(node.display, shown(editor.is_some()));
    }
    // Every cell hides its pointer while its list is closed.
    for (chip, mut pointer) in &mut cells.p0() {
        let here = log.is_some() && chip.row == cursors.log_row;
        set!(
            *pointer,
            if here {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            },
        );
    }
    for (slot, mut pointer) in &mut cells.p1() {
        let here = colors.is_some_and(|(c, _)| c.editor.is_none() && c.top + slot.slot == c.row);
        set!(
            *pointer,
            if here {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            },
        );
    }
    for (stop, mut pointer, mut fill) in &mut cells.p2() {
        let here = editor.is_some_and(|e| e.focus == stop.0 && !e.grabbed);
        set!(
            *pointer,
            if here {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            },
        );
        if !matches!(stop.0, EditorFocus::Channel(_)) {
            let focused = editor.is_some_and(|e| e.focus == stop.0);
            set!(
                fill.0,
                if focused {
                    BUTTON_FOCUS_FILL
                } else {
                    BUTTON_FILL
                },
            );
        }
    }
    if let Some((window, rows)) = log {
        for mut text in &mut texts.p0() {
            set!(text.0, format!("Log Settings ({})", window.label()));
        }
        log_view.follow_rows(cursors.log_row, rows.len(), log_rows);
        let drawn = log_view.start..(log_view.start + log_rows).min(rows.len());
        for (mut node, line, _) in &mut nodes.p6() {
            if let Some(line) = line {
                set!(node.display, shown(drawn.contains(&line.row)));
            }
        }
        for (chip, mut text) in &mut texts.p1() {
            let on = rows
                .get(chip.row)
                .is_some_and(|row| values.get(row.log[window.index()]) != 0);
            set!(text.0, if on { "ON" } else { "OFF" }.to_string());
        }
        for (line, mut text, mut spacing) in &mut texts.p4() {
            let want = rows.get(line.row).map_or("", |row| row.log_label);
            set!(text.0, want.to_string());
            spacing.set_if_neq(LetterSpacing::Px(row_tracking_px(want, LOG_LABEL_ROOM_PT)));
        }
    }
    let Some((colors, rows)) = colors else {
        return;
    };
    let visible = color_rows(&color_budgets);
    style_color_list(&colors, rows, visible, &values, &mut texts, &mut nodes);
}

fn shown(on: bool) -> Display {
    if on {
        Display::Flex
    } else {
        Display::None
    }
}

fn style_color_list(
    colors: &ColorListCursor,
    list: &[LogRow],
    visible: usize,
    values: &ConfigFieldValues,
    texts: &mut ListTexts,
    nodes: &mut ListNodes,
) {
    let row = &list[colors.row.min(list.len() - 1)];
    let levels = colors.sample_rgb(list, values);
    for (mut text, mut color) in &mut texts.p2() {
        let want = match colors.editor {
            Some(_) => editor_header(row.sample),
            None => row.sample.to_string(),
        };
        set!(text.0, want);
        set!(color.0, rgb(levels));
    }
    for (slot, mut text, mut spacing) in &mut texts.p3() {
        let want = list.get(colors.top + slot.slot).map_or("", |row| row.label);
        set!(text.0, want.to_string());
        spacing.set_if_neq(LetterSpacing::Px(row_tracking_px(
            want,
            COLOR_LABEL_ROOM_PT,
        )));
    }
    // The scroll bar shows only when rows are cut off.
    for (mut node, line, slot) in &mut nodes.p6() {
        let on = match (line, slot) {
            (Some(_), _) => continue,
            (None, Some(slot)) => slot.slot < visible && colors.top + slot.slot < list.len(),
            (None, None) => list.len() > visible,
        };
        set!(node.display, shown(on));
    }
    for (fill, mut node) in &mut nodes.p4() {
        let level = levels[fill.channel].min(COLOR_LEVELS);
        set!(
            node.width,
            Val::Percent(f32::from(level) * 100.0 / f32::from(COLOR_LEVELS)),
        );
    }
    let rows = list.len() as f32;
    for mut node in &mut nodes.p5() {
        set!(node.top, Val::Percent(colors.top as f32 * 100.0 / rows),);
        set!(
            node.height,
            Val::Percent(visible.min(list.len()) as f32 * 100.0 / rows),
        );
    }
}

fn publish_submenu_help(
    mode: Res<InputMode>,
    cursors: Res<ConfigListCursors>,
    text: Res<ConfigPageText>,
    mut help: ResMut<ConfigSubmenuHelp>,
) {
    let line = |entry: crate::hud::config_page::HelpEntry| {
        text.help.get(entry.0).unwrap_or_default().to_string()
    };
    let want = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|level| match level.kind {
            MenuKind::ConfigSubmenu(id) => Some((
                id.title().to_string(),
                id.rows()
                    .get(level.cursor)
                    .map(|row| line(row.help))
                    .unwrap_or_default(),
            )),
            MenuKind::ConfigList(list) => {
                Some((list.title().to_string(), line(cursors.help(list))))
            }
            _ => None,
        }),
        _ => None,
    };
    set!(*help, ConfigSubmenuHelp(want));
}

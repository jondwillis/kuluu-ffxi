//! The automaton equipment screen, the Equipment page a Puppetmaster reaches through
//! Equipment > Automaton (Bead kuluu-next-zdd.57).
//!
//! The screen shows the automaton's status, the head and frame cells, twelve attachment
//! cells, the element capacity rows, an item list and a detail box. `AutomatonEquipmentUiPlugin`
//! draws it from `SceneSnapshot::self_automaton` and the installed puppet item DAT; the
//! client's `AutomatonEquipmentMenuPlugin` owns the keys and the set requests. Without this
//! plugin the Automaton row opens a blank screen.

mod model;

use crate::hud::window_pane::mark_waiting;
use std::sync::Arc;

use bevy::color::palettes::css;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};
use bevy::ui_widgets::Button;
use kuluu_snapshot::{SceneSnapshot, SelfAutomaton, Stage};

use crate::hud::chrome::{menu_frame, spawn_title_row};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_screen::DETAIL_LINE_PX;
use crate::hud::item_ui::{text_font, theme, EQUIPPED};
use crate::hud::list_view::{self, row_label_layout, ScrollGripKey};
use crate::hud::menu_cell_art::MenuCellArtPlugin;
use crate::hud::menu_field::{self, MenuFieldKind, MenuFieldPlugin};
use crate::hud::status_panel::PRIMARY_ATTRS;
use crate::hud::status_sidebar::{spawn_value_line, status_name_style};
use crate::hud::style::{spawn_title, text_size, Length};
use crate::hud::tinted_text::{add_tinted_text, TintedText};
use crate::hud::window_effect::WindowIdentity;
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub use model::*;

/// Main-job id of Puppetmaster.
pub const PUP_JOB: u8 = 18;

pub const CHOICE_ROWS: [&str; 2] = ["Master", "Automaton"];

/// Help text of the Master / Automaton choice rows.
pub fn choice_help(cursor: usize) -> &'static str {
    match cursor {
        0 => "Equip weapons and armor.",
        _ => "Customize automaton.",
    }
}

/// The Remove All question shown in the shared Yes | No window.
pub const REMOVE_ALL_QUESTION: &str = "Remove all attachments?";

/// Cursor state of the open screen. Reset whenever the screen closes.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct AutomatonScreen(pub Cursor);

/// The help-bar title and text while the screen is open. The title is `Some("Refine by")`
/// while the Element picker is open.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct AutomatonHelp {
    pub title: Option<&'static str>,
    pub text: String,
}

/// The puppet items of the installed game, loaded when the screen first opens.
#[derive(Resource, Default, Clone)]
pub struct AutomatonCatalog(pub Option<Arc<PuppetCatalog>>);

#[derive(Component)]
struct AutomatonRoot;

#[derive(Component)]
struct AutomatonPickerRoot;

/// The block of head, frame and attachment cells.
#[derive(Component)]
struct AutomatonGrid;

/// A grid cell of the automaton equipment screen, by slot index.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomatonCell(pub usize);

/// A visible list row, by its index in the full list.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomatonListRow(pub usize);

/// A row of the Element picker, by element index.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutomatonPickerRow(pub usize);

pub struct AutomatonEquipmentUiPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl AutomatonEquipmentUiPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for AutomatonEquipmentUiPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        list_view::add_scroll_grip(app);
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        if !app.is_plugin_added::<MenuCellArtPlugin>() {
            app.add_plugins(MenuCellArtPlugin);
        }
        app.init_resource::<AutomatonScreen>()
            .init_resource::<AutomatonHelp>()
            .init_resource::<AutomatonCatalog>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<YesNoPrompt>()
            .add_systems(self.spawn_schedule, spawn_root)
            .add_systems(
                Update,
                (
                    close_on_boundary,
                    load_catalog,
                    drag_list,
                    draw,
                    publish_prompt,
                )
                    .chain()
                    .after(crate::hud::equipment_screen::EquipmentListSet),
            );
    }
}

/// Whether the main job is Puppetmaster. An unknown job does not count as either answer.
pub fn is_puppetmaster(snapshot: &SceneSnapshot) -> bool {
    snapshot.main_job == PUP_JOB
}

fn automaton_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::Automaton))
}

/// Closes the menus when the session ends or the job stops being Puppetmaster.
fn close_on_boundary(state: Res<SceneState>, mut mode: ResMut<InputMode>) {
    let leaves = state.snapshot.stage != Stage::InZone || !is_puppetmaster(&state.snapshot);
    let involved = matches!(&*mode, InputMode::Menu(stack)
        if stack.levels.iter().any(|l| matches!(l.kind, MenuKind::Automaton | MenuKind::EquipmentChoice)));
    if leaves && involved {
        *mode = InputMode::World;
    }
}

fn load_catalog(
    mode: Res<InputMode>,
    dat_root: Res<ItemDatRoot>,
    mut cache: ResMut<ItemIconCache>,
    mut catalog: ResMut<AutomatonCatalog>,
) {
    if catalog.0.is_some() || !automaton_open(&mode) {
        return;
    }
    if let Some(table) = cache.table(&dat_root) {
        catalog.0 = Some(Arc::new(PuppetCatalog::load(&table)));
    }
}

/// Scrolls the part list by the pointer while it has the keys.
fn drag_list(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    catalog: Res<AutomatonCatalog>,
    mut screen: ResMut<AutomatonScreen>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
) {
    let cursor = &screen.0;
    let boxed = cursor.picker.is_some() || cursor.prompt.is_some();
    if !automaton_open(&mode) || cursor.focus != Focus::List || boxed {
        return;
    }
    let (Some(catalog), Some(automaton)) = (&catalog.0, &state.snapshot.self_automaton) else {
        return;
    };
    let total = list_rows(
        catalog,
        automaton,
        cursor.slot,
        cursor.slot_chosen(),
        cursor.filter,
    )
    .len();
    let next = drag.page_for_own_cursor(LIST_GRIP, cursor.offset, cursor.row, total, LIST_ROWS);
    if let Some((offset, row)) = next {
        (screen.0.offset, screen.0.row) = (offset, row);
    }
}

fn px(points: f32) -> Val {
    Length::points(points).val()
}

fn spawn_root(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        AutomatonRoot,
        crate::hud::item_screen::CoversCompassClock,
        GlobalZIndex(crate::hud::style::WINDOW_Z),
        crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            display: Display::None,
            ..default()
        },
    ));
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        AutomatonPickerRoot,
        GlobalZIndex(crate::hud::style::WINDOW_Z),
        crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::RightMenus),
        Node {
            display: Display::None,
            ..default()
        },
    ));
}

/// What the screen shows; the screen is rebuilt when it changes.
#[derive(Clone, PartialEq)]
struct View {
    cursor: Cursor,
    automaton: Option<SelfAutomaton>,
    catalog: bool,
}

/// Resources the screen reads and the two it keeps current.
#[derive(bevy::ecs::system::SystemParam)]
struct ScreenData<'w> {
    state: Res<'w, SceneState>,
    catalog: Res<'w, AutomatonCatalog>,
    screen: ResMut<'w, AutomatonScreen>,
    help: ResMut<'w, AutomatonHelp>,
}

fn draw(
    mode: Res<InputMode>,
    data: ScreenData,
    dat_root: Res<ItemDatRoot>,
    mut icons: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut root_q: Query<(Entity, &mut Node), With<AutomatonRoot>>,
    mut picker_q: Query<(Entity, &mut Node), (With<AutomatonPickerRoot>, Without<AutomatonRoot>)>,
    mut commands: Commands,
    mut shown: Local<Option<View>>,
) {
    let ScreenData {
        state,
        catalog,
        mut screen,
        mut help,
    } = data;
    let Ok((root, mut node)) = root_q.single_mut() else {
        return;
    };
    let Ok((picker_root, mut picker_node)) = picker_q.single_mut() else {
        return;
    };
    if !automaton_open(&mode) {
        if node.display != Display::None {
            node.display = Display::None;
            commands.entity(root).despawn_children();
        }
        if picker_node.display != Display::None {
            picker_node.display = Display::None;
            commands.entity(picker_root).despawn_children();
        }
        *shown = None;
        if screen.0 != Cursor::default() {
            screen.0 = Cursor::default();
        }
        if help.text.is_empty() && help.title.is_none() {
            return;
        }
        help.text.clear();
        help.title = None;
        return;
    }
    let catalog_arc = catalog.0.clone().unwrap_or_default();
    let automaton = state.snapshot.self_automaton.clone();
    let cursor = screen.0.clone();
    let row = automaton.as_ref().and_then(|a| {
        let rows = list_rows(
            &catalog_arc,
            a,
            cursor.slot,
            cursor.slot_chosen(),
            cursor.filter,
        );
        (cursor.focus == Focus::List)
            .then(|| rows.get(cursor.row).copied())
            .flatten()
    });
    let text = help_text(cursor.slot, row).to_string();
    let title = cursor.picker.map(|_| "Refine by");
    if help.text != text {
        help.text = text;
    }
    if help.title != title {
        help.title = title;
    }
    let view = View {
        cursor,
        automaton,
        catalog: catalog.0.is_some(),
    };
    if shown.as_ref() == Some(&view) {
        return;
    }
    node.display = Display::Flex;
    commands.entity(root).despawn_children();
    commands.entity(picker_root).despawn_children();
    if let Some(selected) = view.cursor.picker {
        picker_node.display = Display::Flex;
        commands.entity(picker_root).with_children(|picker| {
            build_picker(picker, selected);
        });
    } else {
        picker_node.display = Display::None;
    }
    let mut art = Art {
        dat_root: &dat_root,
        icons: &mut icons,
        images: &mut images,
    };
    commands.entity(root).with_children(|root| {
        build(root, &view, &catalog_arc, &mut art);
    });
    *shown = Some(view);
}

fn help_text(slot: usize, row: Option<ListRow>) -> &'static str {
    model::help(slot, row)
}

/// The Remove All question and highlighted choice (0 = Yes, 1 = No) while
/// the prompt is open on the automaton screen.
pub fn prompt_for(mode: &InputMode, screen: &AutomatonScreen) -> Option<(String, usize)> {
    if !automaton_open(mode) {
        return None;
    }
    screen
        .0
        .prompt
        .map(|yes| (REMOVE_ALL_QUESTION.to_owned(), usize::from(!yes)))
}

/// Publishes the Remove All question to the shared prompt window and clears it
/// when the screen or the prompt closes.
fn publish_prompt(
    mode: Res<InputMode>,
    screen: Res<AutomatonScreen>,
    mut prompt: ResMut<YesNoPrompt>,
) {
    match prompt_for(&mode, &screen) {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| text == REMOVE_ALL_QUESTION)
            {
                prompt.0 = None;
            }
        }
    }
}

struct Art<'a> {
    dat_root: &'a ItemDatRoot,
    icons: &'a mut ItemIconCache,
    images: &'a mut Assets<Image>,
}

impl Art<'_> {
    fn icon(&mut self, id: u16) -> Option<Handle<Image>> {
        self.icons.ensure(id, self.dat_root, self.images)
    }
}

fn element_color(element: usize) -> Color {
    Color::Srgba(match element {
        0 => css::RED,
        1 => css::LIGHT_SKY_BLUE,
        2 => css::LIME,
        3 => css::GOLD,
        4 => css::VIOLET,
        5 => css::ROYAL_BLUE,
        6 => css::WHITE_SMOKE,
        _ => css::PURPLE,
    })
}

/// Text of the element counts.
fn label(p: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) {
    p.spawn((
        Text::new(text),
        text_font(text_size::TITLE),
        TextColor(color),
    ));
}

/// Text of a list row, at the shared list size.
fn list_label(p: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) {
    p.spawn((
        Text::new(text),
        list_view::list_row_text_style(),
        TextColor(color),
        row_label_layout(),
    ));
}

/// The type settings of the detail box, at the item detail line pitch.
fn detail_style() -> impl Bundle {
    (
        text_font(text_size::LIST),
        LineHeight::RelativeToFont(DETAIL_LINE_PX / text_size::LIST.pt()),
        LetterSpacing::Px(text_size::NARROW_TRACKING_PX),
    )
}

/// Text of the detail box.
fn detail_label(p: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) {
    p.spawn((Text::new(text), detail_style(), TextColor(color)));
}

/// An item description line of the detail box, which can hold element icons.
fn description_line(p: &mut ChildSpawnerCommands, line: String) {
    p.spawn((
        TintedText(line),
        detail_style(),
        TextColor(theme::LIST_TEXT),
    ));
}

fn frame_node(width: f32, height: Option<f32>) -> impl Bundle {
    let (mut node, background, border) = menu_frame();
    node.width = px(width);
    node.flex_shrink = 0.0;
    node.padding = UiRect::all(px(DETAIL_PADDING));
    node.row_gap = px(0.0);
    if let Some(height) = height {
        node.height = px(height);
    }
    (node, background, border)
}

/// Padding of each framed box.
const DETAIL_PADDING: f32 = 3.0;
/// The cost icons' distance from the detail frame's inner right and top edges.
const COST_INSET: f32 = 6.0;
const COST_TOP: f32 = 3.0;
const STATUS_WIDTH: f32 = 114.0;
const SKILL_GAP: Length = crate::hud::style::space::GUTTER.times(4.0);
const PANE_WIDTH: f32 = 184.0;
const UPPER_HEIGHT: f32 = 200.0;
const CELL: f32 = 31.0;
/// Cells repeat every 34 in the reference.
const CELL_GAP: f32 = 3.0;
/// Room over the head and frame cells, and between them and the attachment
/// cells, in the same frame.
const GRID_TOP: f32 = 5.0;
const HEAD_GAP: f32 = 7.0;
const LIST_GRIP: ScrollGripKey = ScrollGripKey("automaton_equipment");
const PICKER_WIDTH: f32 = 60.0;

/// The Element picker: one pill per element in `ELEMENTS` order, with the pointer at
/// the highlighted pill.
fn build_picker(root: &mut ChildSpawnerCommands, selected: usize) {
    let (mut node, background, border) = menu_frame();
    node.width = px(PICKER_WIDTH);
    node.flex_shrink = 0.0;
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(px(3.0));
    node.row_gap = px(1.0);
    root.spawn((
        WindowIdentity::new("automaton-picker"),
        node,
        background,
        border,
    ))
    .with_children(|picker| {
        for element in 0..ELEMENTS.len() {
            let active = element == selected;
            let (mut state, mut node, fill, edge) = menu_field::field(MenuFieldKind::Plate);
            state.lit = active;
            state.pointed = active;
            node.height = px(13.0);
            node.width = Val::Percent(100.0);
            node.padding = UiRect::horizontal(px(2.0));
            node.border_radius = BorderRadius::MAX;
            picker
                .spawn((
                    AutomatonPickerRow(element),
                    Button,
                    Hovered::default(),
                    state,
                    node,
                    fill,
                    edge,
                ))
                .with_children(|row| {
                    dot(row, element);
                    menu_field::spawn_pointer(row);
                });
        }
    });
}

fn build(root: &mut ChildSpawnerCommands, view: &View, catalog: &PuppetCatalog, art: &mut Art) {
    let automaton = view.automaton.as_ref();
    root.spawn((
        WindowIdentity::new("automaton-status"),
        frame_node(STATUS_WIDTH, Some(UPPER_HEIGHT)),
    ))
    .with_children(|status| status_column(status, automaton));
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        ..default()
    })
    .with_children(|right| {
        right
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                ..default()
            })
            .with_children(|upper| {
                let mut cells = upper.spawn((
                    WindowIdentity::new("automaton-cells"),
                    frame_node(PANE_WIDTH, Some(UPPER_HEIGHT)),
                ));
                mark_waiting(&mut cells, view.cursor.pane_waits(Focus::Slots));
                cells.with_children(|cells| cells_column(cells, view, catalog, art));
                let mut list = upper.spawn((
                    WindowIdentity::new("automaton-list"),
                    frame_node(PANE_WIDTH, Some(UPPER_HEIGHT)),
                ));
                mark_waiting(&mut list, view.cursor.pane_waits(Focus::List));
                list.with_children(|list| list_column(list, view, catalog, art));
            });
        right
            .spawn((
                WindowIdentity::new("automaton-detail"),
                frame_node(PANE_WIDTH * 2.0, None),
            ))
            .with_children(|detail| detail_box(detail, view, catalog));
    });
}

fn status_column(p: &mut ChildSpawnerCommands, automaton: Option<&SelfAutomaton>) {
    spawn_title_row(p, |row| spawn_title(row, (), "Status"));
    let Some(a) = automaton else {
        return;
    };
    p.spawn((
        Text::new(a.name.clone()),
        status_name_style(),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    ));
    spawn_value_line(p, "HP", &format!("{}/{}", a.hp[0], a.hp[1]), UiRect::ZERO);
    spawn_value_line(p, "MP", &format!("{}/{}", a.mp[0], a.mp[1]), UiRect::ZERO);
    for (index, (name, skill)) in ["Melee", "Ranged", "Magic"]
        .into_iter()
        .zip(a.skills)
        .enumerate()
    {
        // The reference leaves a gap between the vitals and the skills.
        let margin = if index == 0 {
            UiRect::top(SKILL_GAP.val())
        } else {
            UiRect::ZERO
        };
        spawn_value_line(p, name, &format!("{}/{}", skill[0], skill[1]), margin);
    }
    for (name, value) in PRIMARY_ATTRS.iter().zip(a.attributes) {
        spawn_value_line(p, name, &value.to_string(), UiRect::ZERO);
    }
}

/// Whether the grid or the list holds the cursor, not the picker or the question.
fn takes_pointer(cursor: &Cursor) -> bool {
    cursor.picker.is_none() && cursor.prompt.is_none()
}

fn cell(p: &mut ChildSpawnerCommands, slot: usize, view: &View, art: &mut Art) {
    let selected = view.cursor.slot == slot;
    let icon = view
        .automaton
        .as_ref()
        .and_then(|a| a.item_in_slot(slot))
        .and_then(|id| art.icon(id));
    let (mut state, mut node, fill, edge) = menu_field::field(MenuFieldKind::Plate);
    state.lit = selected;
    state.pointed = selected && view.cursor.focus == Focus::Slots && takes_pointer(&view.cursor);
    node.width = px(CELL);
    node.height = px(CELL);
    let mut cell = p.spawn((
        AutomatonCell(slot),
        Button,
        Hovered::default(),
        state,
        node,
        fill,
        edge,
    ));
    cell.with_children(menu_field::spawn_pointer);
    if let Some(handle) = icon {
        cell.with_children(|c| {
            c.spawn((
                ImageNode::new(handle),
                Node {
                    width: px(CELL - 2.0),
                    height: px(CELL - 2.0),
                    ..default()
                },
            ));
        });
    }
}

fn cells_column(p: &mut ChildSpawnerCommands, view: &View, catalog: &PuppetCatalog, art: &mut Art) {
    // The grid is centred in its pane; the head and frame cells start on its
    // left edge.
    p.spawn((
        AutomatonGrid,
        Node {
            flex_direction: FlexDirection::Column,
            align_self: AlignSelf::Center,
            margin: UiRect::top(px(GRID_TOP)),
            ..default()
        },
    ))
    .with_children(|grid| {
        grid.spawn(Node {
            column_gap: px(CELL_GAP),
            margin: UiRect::bottom(px(HEAD_GAP - CELL_GAP)),
            ..default()
        })
        .with_children(|row| {
            for slot in [SLOT_HEAD, SLOT_FRAME] {
                cell(row, slot, view, art);
            }
        });
        for first in (SLOT_FRAME + 1..SLOT_COUNT).step_by(GRID_COLUMNS) {
            grid.spawn(Node {
                column_gap: px(CELL_GAP),
                margin: UiRect::top(px(CELL_GAP)),
                ..default()
            })
            .with_children(|row| {
                for slot in first..first + GRID_COLUMNS {
                    cell(row, slot, view, art);
                }
            });
        }
    });
    let Some(a) = view.automaton.as_ref() else {
        return;
    };
    let cap = capacity(catalog, a);
    let used = used(catalog, a, None);
    p.spawn(Node {
        flex_wrap: FlexWrap::Wrap,
        margin: UiRect::top(px(4.0)),
        ..default()
    })
    .with_children(|rows| {
        for element in CAPACITY_ORDER {
            rows.spawn(Node {
                width: px(56.0),
                column_gap: px(3.0),
                ..default()
            })
            .with_children(|row| {
                dot(row, element);
                label(
                    row,
                    format!("{}/{}", used[element], cap[element]),
                    theme::TEXT,
                );
            });
        }
    });
}

fn list_column(p: &mut ChildSpawnerCommands, view: &View, catalog: &PuppetCatalog, art: &mut Art) {
    let Some(a) = view.automaton.as_ref() else {
        return;
    };
    let cursor = &view.cursor;
    let active = cursor.focus == Focus::List;
    let rows = list_rows(catalog, a, cursor.slot, cursor.slot_chosen(), cursor.filter);
    let equipped: Vec<u16> = (0..SLOT_COUNT).filter_map(|s| a.item_in_slot(s)).collect();
    for (index, row) in rows.iter().enumerate().skip(cursor.offset).take(LIST_ROWS) {
        // The row of a part that waits for its slot stays lit.
        let selected = (active || cursor.held.is_some()) && index == cursor.row;
        let (state, mut node, fill, edge) =
            menu_field::cursor_row(selected, selected && active && takes_pointer(cursor));
        if matches!(*row, ListRow::Filter) {
            node.justify_content = JustifyContent::FlexEnd;
        }
        p.spawn((
            AutomatonListRow(index),
            Button,
            Hovered::default(),
            state,
            node,
            fill,
            edge,
        ))
        .with_children(|line| {
            menu_field::spawn_cursor_row_parts(line, selected);
            match *row {
                ListRow::Filter => {
                    list_label(line, "Element ▸", theme::TITLE);
                }
                ListRow::RemoveAll => {
                    list_label(line, "(Remove All)", theme::LIST_TEXT);
                }
                ListRow::Item(id) => {
                    if let Some(handle) = art.icon(id) {
                        line.spawn((
                            ImageNode::new(handle),
                            Node {
                                width: px(14.0),
                                height: px(14.0),
                                ..default()
                            },
                        ));
                    }
                    let name = catalog.get(id).map_or_else(String::new, |e| e.name.clone());
                    let color = if equipped.contains(&id) {
                        EQUIPPED
                    } else if (cursor.part_first && !holdable(catalog, a, id))
                        || (cursor.slot_chosen()
                            && slot_family(cursor.slot) == SlotFamily::Attachment
                            && !attachment_fits(catalog, a, cursor.slot, id))
                    {
                        theme::FAINT
                    } else {
                        theme::LIST_TEXT
                    };
                    list_label(line, name, color);
                }
            }
        });
    }
    // A list that fits on one page gets no bar.
    list_view::spawn_docked_page_scrollbar(p, LIST_GRIP, cursor.offset, rows.len(), LIST_ROWS);
}

fn detail_box(p: &mut ChildSpawnerCommands, view: &View, catalog: &PuppetCatalog) {
    let Some(a) = view.automaton.as_ref() else {
        return;
    };
    let cursor = &view.cursor;
    // The prompt shows in the shared Yes | No window; the detail box stays empty.
    if cursor.prompt.is_some() {
        return;
    }
    let focused = if cursor.focus == Focus::List {
        match list_rows(catalog, a, cursor.slot, cursor.slot_chosen(), cursor.filter)
            .get(cursor.row)
        {
            Some(ListRow::Item(id)) => Some(*id),
            _ => None,
        }
    } else {
        a.item_in_slot(cursor.slot)
    };
    let Some(entry) = focused.and_then(|id| catalog.get(id)) else {
        return;
    };
    let attachment = entry.family >= 2;
    let title = if attachment {
        &entry.name
    } else {
        &entry.log_name
    };
    if attachment {
        cost_title(p, title, entry);
        for line in entry.description.lines() {
            description_line(p, format!(" {line}"));
        }
    } else {
        detail_label(p, title.clone(), theme::TITLE);
        p.spawn(Node {
            flex_wrap: FlexWrap::Wrap,
            width: px(PANE_WIDTH),
            ..default()
        })
        .with_children(|grid| {
            for element in DETAIL_ORDER {
                grid.spawn(Node {
                    width: px(PANE_WIDTH / 4.0),
                    column_gap: px(3.0),
                    ..default()
                })
                .with_children(|cellbox| {
                    dot(cellbox, element);
                    detail_label(cellbox, entry.elements[element].to_string(), theme::TEXT);
                });
            }
        });
    }
}

fn dot(p: &mut ChildSpawnerCommands, element: usize) {
    p.spawn((
        Node {
            width: px(8.0),
            height: px(8.0),
            margin: UiRect::top(px(3.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(element_color(element)),
    ));
}

/// An attachment's title line: its name, then its cost, one dot for each point
/// of capacity it uses.
fn cost_title(p: &mut ChildSpawnerCommands, title: &str, entry: &PuppetEntry) {
    p.spawn(Node {
        align_items: AlignItems::FlexStart,
        ..default()
    })
    .with_children(|line| {
        detail_label(line, title, theme::TITLE);
        line.spawn(Node {
            margin: UiRect {
                left: Val::Auto,
                right: px(COST_INSET - DETAIL_PADDING),
                top: px(COST_TOP - DETAIL_PADDING),
                ..default()
            },
            column_gap: px(2.0),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|icons| {
            for (element, &count) in entry.elements.iter().enumerate().take(8) {
                for _ in 0..count {
                    dot(icons, element);
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_field::MenuField;
    use kuluu_render_ui::input_mode::MenuStack;

    fn automaton_mode() -> InputMode {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Automaton);
        InputMode::Menu(stack)
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::AutomatonRoot, _>(
            super::spawn_root,
        );
    }

    #[test]
    fn remove_all_prompt_highlights_no_and_clears_without_touching_foreign_questions() {
        let mut app = App::new();
        app.insert_resource(automaton_mode())
            .init_resource::<AutomatonScreen>()
            .init_resource::<YesNoPrompt>()
            .add_systems(Update, publish_prompt);
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);

        app.world_mut().resource_mut::<AutomatonScreen>().0.prompt = Some(false);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((REMOVE_ALL_QUESTION.to_owned(), 1))
        );

        app.world_mut().resource_mut::<AutomatonScreen>().0.prompt = Some(true);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((REMOVE_ALL_QUESTION.to_owned(), 0))
        );

        app.world_mut().resource_mut::<AutomatonScreen>().0.prompt = None;
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);

        app.world_mut().resource_mut::<YesNoPrompt>().0 = Some(("Log out?".into(), 1));
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some(("Log out?".into(), 1))
        );
    }

    #[test]
    fn closed_screen_does_not_publish_the_prompt() {
        let screen = AutomatonScreen(Cursor {
            prompt: Some(false),
            ..default()
        });
        assert_eq!(
            prompt_for(&InputMode::World, &screen),
            None,
            "a closed screen leaves no prompt"
        );
        assert_eq!(
            prompt_for(&automaton_mode(), &screen),
            Some((REMOVE_ALL_QUESTION.to_owned(), 1))
        );
    }

    /// The reference Status column draws the Status window's face, with each
    /// attribute value mid-column and the vitals at the right edge.
    #[test]
    fn the_status_column_takes_the_status_window_face_with_values_mid_column() {
        let automaton = SelfAutomaton {
            sub: false,
            opaque_prefix: [0; 2],
            set: [0; 14],
            unlocked_heads: 0,
            unlocked_frames: 0,
            unlocked_attachments: [0; 8],
            name: "Mk.IV".into(),
            hp: [2205, 2205],
            mp: [344, 344],
            skills: [[388, 388]; 3],
            attributes: [98, 93, 95, 92, 89, 92, 96],
        };
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|column| status_column(column, Some(&automaton)));
        });
        app.update();
        let mut texts = app
            .world_mut()
            .query_filtered::<(&Text, Has<crate::hud::typography::MenuLabelFace>), (
                Without<crate::hud::style::PanelTitle>,
                Without<crate::hud::style::OutlineStroke>,
            )>();
        for (text, slanted) in texts.iter(app.world()) {
            assert!(slanted, "{}", text.0);
        }
        let mut rows = app.world_mut().query::<(&Text, &ChildOf)>();
        for (label, value, width) in [
            ("HP", "2205/2205", Val::Auto),
            ("Melee", "388/388", Val::Auto),
            ("STR", "98", crate::hud::style::pt(68.0)),
            ("CHR", "96", crate::hud::style::pt(68.0)),
        ] {
            let row = rows
                .iter(app.world())
                .find(|(text, _)| text.0 == label)
                .unwrap_or_else(|| panic!("{label} is a text of its own"))
                .1
                .parent();
            assert_eq!(
                app.world().get::<Node>(row).unwrap().width,
                width,
                "{label}"
            );
            assert!(rows
                .iter(app.world())
                .any(|(text, of)| of.parent() == row && text.0 == value));
        }
    }

    #[test]
    fn an_element_icon_in_a_description_line_draws_as_an_icon_cell() {
        let mut app = App::new();
        crate::hud::tinted_text::add_tinted_text(&mut app);
        app.add_systems(Startup, |mut commands: Commands| {
            let line = format!("{}+1", ffxi_dat::dmsg::ELEMENT_ICON_BASE);
            commands.spawn(Node::default()).with_children(|parent| {
                description_line(parent, line);
            });
        });
        app.update();
        let world = app.world_mut();
        let cells = world
            .query::<&crate::hud::icon_cell::IconCell>()
            .iter(world)
            .count();
        assert_eq!(cells, 1);
    }

    fn marked<M: Component>(app: &mut App) -> Vec<(bool, bool)> {
        let mut query = app.world_mut().query_filtered::<&MenuField, With<M>>();
        query
            .iter(app.world())
            .map(|field| (field.lit, field.pointed))
            .collect()
    }

    #[test]
    fn list_rows_take_the_proportional_list_face() {
        let mut app = App::new();
        app.add_systems(Update, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|row| list_label(row, "Heat Capacitor", theme::TEXT));
        });
        app.update();
        let mut rows = app.world_mut().query::<(
            &TextFont,
            &LetterSpacing,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        let (font, spacing, proportional) = rows.single(app.world()).unwrap();
        assert_eq!(font.font_size, text_size::LIST.into());
        assert_eq!(*spacing, LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX));
        assert!(proportional);
    }

    /// Row widths measured in the reference at 1280x720.
    #[test]
    fn attachment_rows_lay_out_near_the_reference_width() {
        for (name, reference) in [
            ("Tension Spring II", 132.0),
            ("Reactive Shield", 119.0),
            ("Heat Capacitor", 114.0),
        ] {
            let width = kuluu_render_ui::ui_font::list_text_width_px(name, text_size::LIST.pt())
                + text_size::LIST_ROW_TRACKING_PX * name.chars().count() as f32;
            assert!(
                (0.9..=1.1).contains(&(width / reference)),
                "{name}: {width}"
            );
        }
    }

    #[test]
    fn the_element_picker_uses_shared_plates_with_one_pointer() {
        let mut app = App::new();
        app.add_systems(Update, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build_picker(root, 2));
        });
        app.update();
        let rows = marked::<AutomatonPickerRow>(&mut app);
        assert_eq!(rows.len(), ELEMENTS.len());
        assert_eq!(rows.iter().filter(|m| **m == (true, true)).count(), 1);
    }

    #[test]
    fn only_a_list_longer_than_its_page_draws_the_scroll_bar() {
        for (total, bars) in [(LIST_ROWS, 0), (LIST_ROWS * 2, 1)] {
            let mut app = App::new();
            app.add_systems(Update, move |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|pane| {
                    list_view::spawn_docked_page_scrollbar(pane, LIST_GRIP, 0, total, LIST_ROWS)
                });
            });
            app.update();
            let mut grips = app.world_mut().query::<&ScrollGripKey>();
            assert_eq!(grips.iter(app.world()).count(), bars);
        }
    }

    #[test]
    fn grid_cells_point_only_while_the_grid_holds_the_cursor() {
        for (focus, pointed) in [(Focus::Slots, true), (Focus::List, false)] {
            let view = View {
                cursor: Cursor { focus, ..default() },
                automaton: None,
                catalog: false,
            };
            let mut app = App::new();
            app.init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .insert_resource(Assets::<Image>::default())
                .add_systems(
                    Update,
                    move |mut commands: Commands,
                          dat_root: Res<ItemDatRoot>,
                          mut icons: ResMut<ItemIconCache>,
                          mut images: ResMut<Assets<Image>>| {
                        let mut art = Art {
                            dat_root: &dat_root,
                            icons: &mut icons,
                            images: &mut images,
                        };
                        commands.spawn(Node::default()).with_children(|root| {
                            cells_column(root, &view, &PuppetCatalog::default(), &mut art)
                        });
                    },
                );
            app.update();
            let cells = marked::<AutomatonCell>(&mut app);
            assert_eq!(cells.len(), SLOT_COUNT);
            assert_eq!(cells.iter().filter(|m| m.0).count(), 1);
            assert_eq!(cells.iter().any(|m| m.1), pointed);
            let mut grid = app
                .world_mut()
                .query_filtered::<&Node, With<AutomatonGrid>>();
            assert_eq!(
                grid.single(app.world()).unwrap().align_self,
                AlignSelf::Center
            );
        }
    }

    /// The cost dots stand on the title line, at the frame's right, clear of
    /// the name, at each UI Scale; at scale 1 they keep their old places.
    #[test]
    fn the_cost_icons_keep_their_place_on_the_title_line() {
        use bevy::ui::UiGlobalTransform;
        for scale in [1.0, 1.5, 2.0] {
            let mut app = crate::hud::icon_cell::tests::layout_app();
            app.insert_resource(UiScale(scale))
                .add_systems(Startup, |mut commands: Commands| {
                    let entry = PuppetEntry {
                        id: 0,
                        name: "Attuner".into(),
                        log_name: String::new(),
                        description: String::new(),
                        family: 2,
                        elements: [2, 0, 0, 0, 0, 0, 0, 0],
                    };
                    commands
                        .spawn(frame_node(PANE_WIDTH * 2.0, None))
                        .with_children(|detail| cost_title(detail, &entry.name, &entry));
                });
            for _ in 0..4 {
                app.update();
            }
            let world = app.world_mut();
            let (title, line) = world
                .query_filtered::<(Entity, &ChildOf), With<Text>>()
                .single(world)
                .map(|(title, line)| (title, line.parent()))
                .expect("one title");
            let dots: Vec<Entity> = world
                .query_filtered::<Entity, (With<BackgroundColor>, Without<Text>, Without<Children>)>()
                .iter(world)
                .collect();
            assert_eq!(dots.len(), 2);
            let frame = world.get::<ChildOf>(line).expect("frame").parent();
            let rect = |entity: Entity| {
                let computed = world.get::<ComputedNode>(entity).expect("laid out");
                let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
                Rect::from_center_size(transform.translation / scale, computed.size() / scale)
            };
            let (title, frame) = (rect(title), rect(frame));
            let mut dots: Vec<Rect> = dots.into_iter().map(rect).collect();
            dots.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
            assert!(title.max.x <= dots[0].min.x + 0.5, "scale {scale}");
            assert!(dots[0].max.x <= dots[1].min.x + 0.5, "scale {scale}");
            assert!(
                frame.contains(dots[0].min) && frame.contains(dots[1].max),
                "scale {scale}: {dots:?} outside {frame:?}"
            );
            if scale == 1.0 {
                // The old offsets were measured inside the 1 point border, and
                // each dot stands 3 points under its column's top.
                let right = frame.max.x - 1.0 - COST_INSET;
                assert!((dots[1].max.x - right).abs() <= 1.0, "{dots:?}");
                let top = frame.min.y + 1.0 + COST_TOP + 3.0;
                assert!((dots[1].min.y - top).abs() <= 1.0, "{dots:?}");
            }
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Automaton);
            laid.init_resource::<SceneState>()
                .insert_resource(InputMode::Menu(stack))
                .add_plugins(AutomatonEquipmentUiPlugin::new(Startup));
            let mut state = laid.world_mut().resource_mut::<SceneState>();
            state.snapshot.stage = Stage::InZone;
            state.snapshot.main_job = PUP_JOB;
            let case = format!("{window} x{scale}");
            assert_fixed::<AutomatonRoot>(&mut laid, window, scale, Some(2.0), &case);
        }
    }
}

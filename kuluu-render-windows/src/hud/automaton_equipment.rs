//! The automaton equipment screen, the Equipment page a Puppetmaster reaches through
//! Equipment > Automaton (Bead kuluu-next-zdd.57).
//!
//! The screen shows the automaton's status, the head and frame cells, twelve attachment
//! cells, the element capacity rows, an item list and a detail box. `AutomatonEquipmentUiPlugin`
//! draws it from `SceneSnapshot::self_automaton` and the installed puppet item DAT; the
//! client's `AutomatonEquipmentMenuPlugin` owns the keys and the set requests. Without this
//! plugin the Automaton row opens a blank screen.

mod model;

use std::sync::Arc;

use bevy::color::palettes::css;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
use kuluu_snapshot::{SceneSnapshot, SelfAutomaton, Stage};

use crate::hud::chrome::menu_frame;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_ui::{text_font, theme, EQUIPPED};
use crate::hud::style::Length;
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
        app.init_resource::<AutomatonScreen>()
            .init_resource::<AutomatonHelp>()
            .init_resource::<AutomatonCatalog>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<YesNoPrompt>()
            .add_systems(self.spawn_schedule, spawn_root)
            .add_systems(
                Update,
                (close_on_boundary, load_catalog, draw, publish_prompt)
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

fn px(points: f32) -> Val {
    Length::points(points).val()
}

fn spawn_root(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        AutomatonRoot,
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
            cursor.focus == Focus::List,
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

fn label(p: &mut ChildSpawnerCommands, text: impl Into<String>, size: f32, color: Color) -> Entity {
    p.spawn((
        Text::new(text),
        text_font(Length::points(size)),
        TextColor(color),
    ))
    .id()
}

fn frame_node(width: f32, height: Option<f32>) -> impl Bundle {
    let (mut node, background, border) = menu_frame();
    node.width = px(width);
    node.flex_shrink = 0.0;
    node.padding = UiRect::all(px(3.0));
    node.row_gap = px(0.0);
    if let Some(height) = height {
        node.height = px(height);
    }
    (node, background, border)
}

const STATUS_WIDTH: f32 = 114.0;
const PANE_WIDTH: f32 = 184.0;
const UPPER_HEIGHT: f32 = 200.0;
const CELL: f32 = 31.0;
const PICKER_WIDTH: f32 = 60.0;

/// The Element picker: one pill per element in `ELEMENTS` order, with the highlighted
/// pill carrying the arrow cursor.
fn build_picker(root: &mut ChildSpawnerCommands, selected: usize) {
    let (mut node, background, border) = menu_frame();
    node.width = px(PICKER_WIDTH);
    node.flex_shrink = 0.0;
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(px(3.0));
    node.row_gap = px(1.0);
    root.spawn((node, background, border))
        .with_children(|picker| {
            for element in 0..ELEMENTS.len() {
                let active = element == selected;
                picker
                    .spawn((
                        AutomatonPickerRow(element),
                        Button,
                        Hovered::default(),
                        Node {
                            height: px(13.0),
                            width: Val::Percent(100.0),
                            align_items: AlignItems::Center,
                            column_gap: px(2.0),
                            padding: UiRect::horizontal(px(2.0)),
                            border_radius: BorderRadius::MAX,
                            ..default()
                        },
                        BackgroundColor(if active {
                            theme::CURSOR_BG
                        } else {
                            theme::CELL_BG
                        }),
                    ))
                    .with_children(|row| {
                        if active {
                            label(row, "▸", 9.0, theme::CURSOR);
                        } else {
                            row.spawn(Node {
                                width: px(6.0),
                                ..default()
                            });
                        }
                        dot(row, element);
                    });
            }
        });
}

fn build(root: &mut ChildSpawnerCommands, view: &View, catalog: &PuppetCatalog, art: &mut Art) {
    let automaton = view.automaton.as_ref();
    root.spawn(frame_node(STATUS_WIDTH, Some(UPPER_HEIGHT)))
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
                upper
                    .spawn(frame_node(PANE_WIDTH, Some(UPPER_HEIGHT)))
                    .with_children(|cells| cells_column(cells, view, catalog, art));
                upper
                    .spawn(frame_node(PANE_WIDTH, Some(UPPER_HEIGHT)))
                    .with_children(|list| list_column(list, view, catalog, art));
            });
        right
            .spawn(frame_node(PANE_WIDTH * 2.0, None))
            .with_children(|detail| detail_box(detail, view, catalog));
    });
}

fn status_column(p: &mut ChildSpawnerCommands, automaton: Option<&SelfAutomaton>) {
    label(p, "Status", 10.0, theme::MUTED);
    let Some(a) = automaton else {
        return;
    };
    label(p, a.name.clone(), 11.0, theme::TITLE);
    label(p, format!("HP  {}/{}", a.hp[0], a.hp[1]), 11.0, theme::TEXT);
    label(p, format!("MP  {}/{}", a.mp[0], a.mp[1]), 11.0, theme::TEXT);
    for (name, skill) in ["Melee", "Ranged", "Magic"].into_iter().zip(a.skills) {
        label(
            p,
            format!("{name} {}/{}", skill[0], skill[1]),
            11.0,
            theme::TEXT,
        );
    }
    for (name, value) in ["STR", "DEX", "VIT", "AGI", "INT", "MND", "CHR"]
        .into_iter()
        .zip(a.attributes)
    {
        label(p, format!("{name}  {value}"), 11.0, theme::TEXT);
    }
}

fn cell(p: &mut ChildSpawnerCommands, slot: usize, view: &View, art: &mut Art) {
    let selected = view.cursor.slot == slot;
    let edge = if selected {
        theme::CURSOR
    } else {
        theme::CELL_EDGE
    };
    let icon = view
        .automaton
        .as_ref()
        .and_then(|a| a.item_in_slot(slot))
        .and_then(|id| art.icon(id));
    let mut cell = p.spawn((
        AutomatonCell(slot),
        Button,
        Hovered::default(),
        Node {
            width: px(CELL),
            height: px(CELL),
            border: UiRect::all(px(1.0)),
            ..default()
        },
        BackgroundColor(theme::CELL_BG),
        BorderColor::all(edge),
    ));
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
    p.spawn(Node {
        column_gap: px(2.0),
        ..default()
    })
    .with_children(|row| {
        for slot in [SLOT_HEAD, SLOT_FRAME] {
            cell(row, slot, view, art);
        }
    });
    for first in (SLOT_FRAME + 1..SLOT_COUNT).step_by(GRID_COLUMNS) {
        p.spawn(Node {
            column_gap: px(2.0),
            margin: UiRect::top(px(2.0)),
            ..default()
        })
        .with_children(|row| {
            for slot in first..first + GRID_COLUMNS {
                cell(row, slot, view, art);
            }
        });
    }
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
                    10.0,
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
    let rows = list_rows(catalog, a, cursor.slot, active, cursor.filter);
    let equipped: Vec<u16> = (0..SLOT_COUNT).filter_map(|s| a.item_in_slot(s)).collect();
    for (index, row) in rows.iter().enumerate().skip(cursor.offset).take(LIST_ROWS) {
        let selected = active && index == cursor.row;
        p.spawn((
            AutomatonListRow(index),
            Button,
            Hovered::default(),
            Node {
                column_gap: px(3.0),
                align_items: AlignItems::Center,
                justify_content: if matches!(*row, ListRow::Filter) {
                    JustifyContent::FlexEnd
                } else {
                    JustifyContent::Default
                },
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(if selected {
                theme::CURSOR_BG
            } else {
                Color::NONE
            }),
        ))
        .with_children(|line| match *row {
            ListRow::Filter => {
                label(line, "Element ▸", 10.0, theme::TITLE);
            }
            ListRow::RemoveAll => {
                label(line, "(Remove All)", 11.0, theme::TEXT);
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
                } else if active
                    && slot_family(cursor.slot) == SlotFamily::Attachment
                    && !attachment_fits(catalog, a, cursor.slot, id)
                {
                    theme::FAINT
                } else {
                    theme::TEXT
                };
                label(line, name, 11.0, color);
            }
        });
    }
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
        match list_rows(catalog, a, cursor.slot, true, cursor.filter).get(cursor.row) {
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
    label(p, title.clone(), 11.0, theme::TITLE);
    if attachment {
        for line in entry.description.lines() {
            label(p, format!(" {line}"), 11.0, theme::TEXT);
        }
        cost_icons(p, entry);
    } else {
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
                    label(
                        cellbox,
                        entry.elements[element].to_string(),
                        11.0,
                        theme::TEXT,
                    );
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

/// An attachment's cost, one dot for each point of capacity it uses.
fn cost_icons(p: &mut ChildSpawnerCommands, entry: &PuppetEntry) {
    p.spawn(Node {
        position_type: PositionType::Absolute,
        right: px(6.0),
        top: px(3.0),
        column_gap: px(2.0),
        ..default()
    })
    .with_children(|icons| {
        for (element, &count) in entry.elements.iter().enumerate().take(8) {
            for _ in 0..count {
                dot(icons, element);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    fn automaton_mode() -> InputMode {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Automaton);
        InputMode::Menu(stack)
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
}

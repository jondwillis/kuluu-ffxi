//! The shared menu list.
//!
//! A menu list is a column of rows inside a frame that its owner provides.
//! The owner writes a [`MenuList`] on the list node; [`draw_menu_lists`]
//! draws every list from it. The row treatment is therefore one contract:
//! font labels at a fixed pitch, the focus colour and the side pointer on the
//! cursor row, dim labels on disabled rows, and a mark on a row that opens a
//! list sideways. A list that asks a question shows it on the first line, with
//! the answers side by side under it.
//!
//! A list owns no menu state and reads no input. Its owner keeps the cursor,
//! and adds its own components to the rows for pointer hits.

use bevy::ecs::system::EntityCommands;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::chrome::{menu_frame, PanelChrome};
use super::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use super::style::{self, theme, Length};

/// Row pitch of every menu list.
pub(super) const ROW_HEIGHT: Length = Length::points(16.0);
/// Room at each row's left for the side pointer.
const POINTER_ROOM: Length = Length::points(20.0);
/// Room at each row's right, and between the parts of a row.
pub(super) const ROW_END: Length = Length::points(6.0);
pub(super) const LABEL_SIZE: Length = Length::points(12.0);
const NOTE_SIZE: Length = Length::points(10.0);
/// Marks a row that opens a list with the right key.
const SIDEWAYS_MARK: &str = ">";
/// Room between a question and its answers.
const QUESTION_GAP: Length = Length::points(24.0);
/// Room between a list frame's rules and its first and last rows.
pub(super) const FRAME_PADDING: Length = Length::points(4.0);
/// A pill leaves a thin gap to the next row.
const PILL_HEIGHT: Length = Length::points(12.0);
/// Room between a pill's rounded end and its label.
const PILL_INSET: Length = Length::points(4.0);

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
    /// Draws each label on a pill, as the reference command columns do.
    pub pills: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MenuListRow {
    pub label: String,
    /// Why the row is disabled, or what it is set to.
    pub note: Option<String>,
    pub enabled: bool,
    pub sideways: bool,
}

impl MenuListRow {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            note: None,
            enabled: true,
            sideways: false,
        }
    }
}

/// A row slot of a menu list. Slot `n` draws row `n` of its list.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MenuListSlot(pub usize);

#[derive(Component, Clone, Copy)]
enum RowPart {
    Question,
    Label,
    Note,
    Mark,
}

/// Draws menu lists. Owners write their [`MenuList`] before this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct MenuListSet;

pub(super) struct MenuListPlugin;

impl Plugin for MenuListPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.add_systems(Update, draw_menu_lists.in_set(MenuListSet));
    }
}

/// The frame of a menu list, hidden until [`present`] shows it. The frame is
/// one column wide at least, and a longer row widens it.
pub(super) fn frame() -> (
    MenuList,
    Node,
    BackgroundColor,
    (BorderColor, PanelChrome),
) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.min_width = style::space::PANEL_WIDTH.val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    (MenuList::default(), node, fill, border)
}

/// Shows `want` in a list frame, or hides the frame. A hidden list keeps no
/// cursor, so the shared pointer cannot stay on it.
pub(super) fn present(node: &mut Node, list: &mut MenuList, want: Option<MenuList>) {
    set_display(
        node,
        if want.is_some() {
            Display::Flex
        } else {
            Display::None
        },
    );
    let want = want.unwrap_or_default();
    // A question and its answers need more room than a list.
    let width = if want.question.is_some() {
        style::space::PANEL_WIDTH.times(2.0).val()
    } else {
        style::space::PANEL_WIDTH.val()
    };
    if node.min_width != width {
        node.min_width = width;
    }
    if *list != want {
        *list = want;
    }
}

/// Spawns the question line and `slots` hidden rows under a list node. `mark`
/// adds the owner's components to each row.
pub(super) fn spawn_slots(
    list: &mut ChildSpawnerCommands,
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
        style::text_font(LABEL_SIZE),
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
                height: ROW_HEIGHT.val(),
                padding: UiRect::new(POINTER_ROOM.val(), ROW_END.val(), Val::ZERO, Val::ZERO),
                ..default()
            },
        ));
        row.with_children(|row| {
            // The pointer hangs from the label's left edge.
            row.spawn((
                MenuCellCursor::Hidden,
                Node {
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundGradient::default(),
            ))
                .with_children(|cell| {
                    menu_cell_art::spawn_pointer_anchor(cell);
                    cell.spawn((
                        RowPart::Label,
                        Text::new(""),
                        style::text_font(LABEL_SIZE),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                        style::text_outline(),
                    ));
                });
            row.spawn((
                RowPart::Note,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new(""),
                style::text_font(NOTE_SIZE),
                TextColor(theme::FAINT),
                TextLayout::no_wrap(),
            ));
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

fn label_color(list: &MenuList, slot: usize, row: &MenuListRow) -> Color {
    if !row.enabled {
        theme::FAINT
    } else if list.cursor == Some(slot) {
        FOCUS_TINT
    } else {
        theme::TEXT
    }
}

fn pill_shade(list: &MenuList, slot: usize, row: &MenuListRow) -> [Color; 3] {
    shade_of(row.enabled, list.cursor == Some(slot))
}

/// A label cell on the pill of a row outside a [`MenuList`]. The caller
/// spawns the label as its child.
pub(super) fn pill_cell(enabled: bool, focused: bool) -> (Node, BackgroundGradient) {
    let mut node = Node {
        align_items: AlignItems::Center,
        ..default()
    };
    let mut fill = BackgroundGradient::default();
    shape_cell(&mut node, &mut fill, Some(shade_of(enabled, focused)));
    (node, fill)
}

/// Pill shading from top to bottom. The reference pill is brightest above
/// its middle. The cursor pill is the same pill under the focus tint.
fn shade_of(enabled: bool, focused: bool) -> [Color; 3] {
    let base = style::bar::MP_TRACK;
    let shade = [
        base.mix(&theme::FRAME_EDGE, 0.45),
        base.mix(&theme::FRAME_EDGE, 0.85),
        base,
    ];
    if !enabled {
        // The reference Commands rows were all enabled, so this dimmer pill
        // is not a reference observation.
        shade.map(|c| c.mix(&theme::MAP_BACKING, 0.5))
    } else if focused {
        shade.map(|c| menu_cell_art::tinted(c, FOCUS_TINT))
    } else {
        shade
    }
}

fn pill_gradient(shade: [Color; 3]) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom(vec![
        ColorStop::percent(shade[0], 0.0),
        ColorStop::percent(shade[1], 40.0),
        ColorStop::percent(shade[2], 100.0),
    ]))
}

/// Gives a label cell the pill of its row, or takes the pill away.
fn shape_cell(node: &mut Node, fill: &mut BackgroundGradient, pill: Option<[Color; 3]>) {
    let (grow, height, inset, radius) = match pill {
        Some(_) => (1.0, PILL_HEIGHT.val(), PILL_INSET.val(), BorderRadius::MAX),
        None => (0.0, Val::Auto, Val::ZERO, BorderRadius::ZERO),
    };
    if node.flex_grow != grow || node.height != height || node.padding.left != inset {
        node.flex_grow = grow;
        node.height = height;
        node.padding = UiRect::horizontal(inset);
        node.border_radius = radius;
    }
    let want = pill.map(pill_gradient).unwrap_or_default();
    if *fill != want {
        *fill = want;
    }
}

fn set_display(node: &mut Node, want: Display) {
    if node.display != want {
        node.display = want;
    }
}

fn set_text(text: &mut Text, want: &str) {
    if text.0 != want {
        text.0 = want.into();
    }
}

#[allow(clippy::type_complexity)]
fn draw_menu_lists(
    mut lists: Query<
        (&MenuList, &mut Node, &Children),
        (Changed<MenuList>, Without<MenuListSlot>, Without<RowPart>),
    >,
    mut slots: Query<(&MenuListSlot, &mut Node, &Children), (Without<RowPart>, Without<MenuList>)>,
    mut cells: Query<
        (&mut MenuCellCursor, &Children, &mut Node, &mut BackgroundGradient),
        (Without<MenuListSlot>, Without<RowPart>, Without<MenuList>),
    >,
    mut parts: Query<(&RowPart, &mut Node, &mut Text, &mut TextColor), Without<MenuList>>,
) {
    for (list, mut list_node, list_children) in &mut lists {
        let (direction, wrap, justify, gap) = if list.question.is_some() {
            (
                FlexDirection::Row,
                FlexWrap::Wrap,
                JustifyContent::Center,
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
            let row = list.rows.get(slot);
            set_display(
                &mut node,
                if row.is_some() {
                    Display::Flex
                } else {
                    Display::None
                },
            );
            let pointer = if row.is_some() && list.focused && list.cursor == Some(slot) {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            };
            for &child in children {
                if let Ok((mut cursor, cell_children, mut cell, mut fill)) = cells.get_mut(child) {
                    if *cursor != pointer {
                        *cursor = pointer;
                    }
                    let Some(row) = row else {
                        continue;
                    };
                    let pill = list.pills.then(|| pill_shade(list, slot, row));
                    shape_cell(&mut cell, &mut fill, pill);
                    for &label in cell_children {
                        if let Ok((RowPart::Label, _, mut text, mut color)) = parts.get_mut(label)
                        {
                            set_text(&mut text, &row.label);
                            let want = label_color(list, slot, row);
                            if color.0 != want {
                                color.0 = want;
                            }
                        }
                    }
                    continue;
                }
                let (Some(row), Ok((part, mut node, mut text, _))) = (row, parts.get_mut(child))
                else {
                    continue;
                };
                match part {
                    RowPart::Note => match row.note.as_deref() {
                        Some(note) => {
                            set_display(&mut node, Display::Flex);
                            set_text(&mut text, note);
                        }
                        None => set_display(&mut node, Display::None),
                    },
                    RowPart::Mark => set_display(
                        &mut node,
                        if row.sideways {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    ),
                    RowPart::Label | RowPart::Question => {}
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

    /// Draws lists without the pointer art, which needs image assets.
    pub fn add_draw(app: &mut App) {
        app.add_systems(Update, draw_menu_lists.in_set(MenuListSet));
    }

    /// The question the list on `list` shows.
    pub fn question(world: &World, list: Entity) -> Option<String> {
        world
            .get::<Children>(list)?
            .iter()
            .find(|child| matches!(world.get::<RowPart>(*child), Some(RowPart::Question)))
            .filter(|child| world.get::<Node>(*child).is_some_and(|n| n.display != Display::None))
            .map(|child| world.get::<Text>(child).expect("question text").0.clone())
    }

    /// The visible rows of the list on `list`, in slot order.
    pub fn shown(world: &World, list: Entity) -> Vec<Shown> {
        let part = |entity: Entity, want: fn(&RowPart) -> bool| {
            world.get::<RowPart>(entity).is_some_and(want)
        };
        let displayed =
            |entity: Entity| world.get::<Node>(entity).is_some_and(|n| n.display != Display::None);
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
                    label: world.get::<Text>(label)?.0.clone(),
                    color: world.get::<TextColor>(label)?.0,
                    note,
                    sideways,
                    pointer: world.get::<MenuCellCursor>(cell) == Some(&MenuCellCursor::Side),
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

    fn rows(labels: &[&str]) -> Vec<MenuListRow> {
        labels.iter().map(|label| MenuListRow::new(*label)).collect()
    }

    /// The pill each visible row draws, by slot.
    fn pills(app: &App, list: Entity) -> Vec<Option<BackgroundGradient>> {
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
                let fill = world.get::<BackgroundGradient>(cell).expect("cell fill");
                (!fill.0.is_empty()).then(|| fill.clone())
            })
            .collect()
    }

    #[test]
    fn a_pill_list_shades_the_cursor_and_disabled_rows_and_a_plain_list_has_no_pills() {
        let mut disabled = MenuListRow::new("Bazaar");
        disabled.enabled = false;
        let mut list = MenuList {
            rows: vec![MenuListRow::new("Missions"), disabled, MenuListRow::new("Macros")],
            cursor: Some(0),
            focused: true,
            pills: true,
            ..default()
        };
        let (mut app, entity) = app(list.clone());
        assert_eq!(
            pills(&app, entity),
            (0..3)
                .map(|slot| Some(pill_gradient(pill_shade(&list, slot, &list.rows[slot]))))
                .collect::<Vec<_>>()
        );
        let plain = pill_shade(&list, 2, &list.rows[2]);
        assert_eq!(
            pill_shade(&list, 0, &list.rows[0]),
            plain.map(|c| menu_cell_art::tinted(c, FOCUS_TINT))
        );
        assert_ne!(pill_shade(&list, 1, &list.rows[1]), plain);
        list.pills = false;
        *app.world_mut().get_mut::<MenuList>(entity).expect("list") = list;
        app.update();
        assert_eq!(pills(&app, entity), vec![None, None, None]);
    }

    #[test]
    fn a_list_shows_its_rows_and_hides_the_spare_slots() {
        let (app, list) = app(MenuList {
            rows: rows(&["Status", "Equipment"]),
            cursor: Some(1),
            focused: true,
            ..default()
        });
        let shown = shown(app.world(), list);
        assert_eq!(
            shown.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            ["Status", "Equipment"]
        );
        assert_eq!(shown[0].color, theme::TEXT);
        assert_eq!(shown[1].color, FOCUS_TINT);
        assert_eq!(
            shown.iter().map(|row| row.pointer).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn a_list_without_input_keeps_the_cursor_colour_and_drops_the_pointer() {
        let (app, list) = app(MenuList {
            rows: rows(&["Chat", "Magic"]),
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
        assert_eq!(shown[0].color, theme::FAINT);
        assert!(shown[0].pointer, "the pointer still shows where the cursor is");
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
            pills: false,
            question: Some("Dismount?".into()),
            rows: rows(&["Yes", "No"]),
            cursor: Some(1),
            focused: true,
        });
        assert_eq!(probe::question(app.world(), list).as_deref(), Some("Dismount?"));
        let node = app.world().get::<Node>(list).expect("list node");
        assert_eq!(node.flex_direction, FlexDirection::Row);
        assert_eq!(node.flex_wrap, FlexWrap::Wrap);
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
}

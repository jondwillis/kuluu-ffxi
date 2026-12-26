//! The linkshell concierge's recruitment list (event 0x71 0x40), from the
//! observed frame in
//! docs/linkshell-concierge-listing-paired-observations-20261206-w275.json: a
//! title box over a list of name, language letter and members-left columns in
//! slot order, with a language filter box at the top right. All three are menu
//! windows.

use bevy::prelude::*;

use crate::hud::chrome::{menu_frame, spawn_picture_title};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::list_view;
use crate::hud::menu_cell_art::FOCUS_TINT;
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style::{self, space, text_size, theme, Length};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, ListCursor};
use kuluu_snapshot::{ConciergeLanguageView, ConciergeListingRow, SelfChatSources};

pub const TITLE: &str = "Linkshells Seeking Members";
pub const HELP_TITLE: &str = "Linkshell";
pub const HELP_HINT: &str = "Select a Linkshell, Pearlsack, or Linkpearl.";
const FILTER_TITLE: &str = "Languages";
/// The item pictured beside the title.
const TITLE_ITEM: u16 = 513;

/// The language filter rows, in the order the box lists them. A language with a
/// list letter shows it at the right end of its row.
pub const FILTER_ROWS: [(&str, Option<ConciergeLanguageView>); 4] = [
    ("View All", None),
    ("Japanese", Some(ConciergeLanguageView::Japanese)),
    ("English", Some(ConciergeLanguageView::English)),
    ("Other", Some(ConciergeLanguageView::Other)),
];

/// The listed rows the filter lets through, in slot order.
pub fn visible_rows(rows: &[ConciergeListingRow], filter: usize) -> Vec<&ConciergeListingRow> {
    let wanted = FILTER_ROWS.get(filter).and_then(|(_, language)| *language);
    rows.iter()
        .filter(|row| wanted.is_none() || row.language == wanted)
        .collect()
}

fn language_letter(language: Option<ConciergeLanguageView>) -> &'static str {
    match language {
        Some(ConciergeLanguageView::Japanese) => "J",
        Some(ConciergeLanguageView::English) => "E",
        Some(ConciergeLanguageView::Other) | None => "",
    }
}

/// The colour of the linkshell's icon.
fn shell_color(rgba4444: u16) -> Color {
    let channel = |shift: u16| ((rgba4444 >> shift) & 0xF) as u8 * 17;
    Color::srgb_u8(channel(0), channel(4), channel(8))
}

// Row metrics of the reference list: the dot at 3 points into the pane, the
// name at 21, and the Lang and Left centres 78 and 38 from the right edge.
const ROW_INSET: Length = Length::points(3.0);
const ROW_END: Length = Length::points(18.0);
const DOT_SIZE: Length = Length::points(14.0);
const DOT_GAP: Length = Length::points(4.0);
const COLUMN_WIDTH: Length = Length::points(38.0);

#[derive(Component)]
struct TitlePicture;
#[derive(Component)]
struct ListPanel;
#[derive(Component)]
struct ListBody;
#[derive(Component)]
struct FilterPanel;

/// Draws the list and its filter box while an event's list window is open.
/// Omitting it leaves the window with no presentation.
pub struct LinkshellConciergePlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl LinkshellConciergePlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for LinkshellConciergePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<ItemIconCache>()
            .add_systems(self.spawn_schedule, spawn_panels)
            .add_systems(
                Update,
                (update_panels.before(MenuListSet), draw_title_picture),
            );
    }
}

fn spawn_panels(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ListPanel,
            Node {
                position_type: PositionType::Absolute,
                top: space::BELOW_TOP_ROW.val(),
                left: space::MARGIN.val(),
                width: space::LIST_PANE_WIDTH.val(),
                min_height: space::LIST_PANE_HEIGHT.val(),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|column| {
            let (mut node, bg, chrome) = menu_frame();
            node.min_height = space::TOP_ROW.times(2.0).val();
            node.align_items = AlignItems::Center;
            column.spawn((node, bg, chrome)).with_children(|title| {
                spawn_picture_title(title, TitlePicture, TITLE);
            });
            let (mut node, bg, chrome) = menu_frame();
            node.flex_grow = 1.0;
            column.spawn((node, bg, chrome)).with_children(|list| {
                list.spawn((
                    ListBody,
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: Val::Percent(100.0),
                        ..default()
                    },
                ));
            });
        });

    let (list, mut node, bg, chrome) = menu_list::frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.right = space::MARGIN.val();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FilterPanel,
            list,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            menu_list::spawn_heading(list, HELP_TITLE, Some(FILTER_TITLE));
            menu_list::spawn_slots(list, FILTER_ROWS.len(), |_, _| {});
        });
}

fn draw_title_picture(
    dat_root: Option<Res<ItemDatRoot>>,
    cache: Option<ResMut<ItemIconCache>>,
    images: Option<ResMut<Assets<Image>>>,
    mut pictures: Query<(&mut Node, &mut ImageNode), With<TitlePicture>>,
) {
    let (Some(dat_root), Some(mut cache), Some(mut images)) = (dat_root, cache, images) else {
        return;
    };
    for (mut node, mut image) in &mut pictures {
        let icon = cache.ensure(TITLE_ITEM, &dat_root, &mut images);
        list_view::set_slot_icon(&mut node, &mut image, icon);
    }
}

/// The language filter box's rows. Its cursor and pointer show only while the
/// box holds the keys.
fn filter_list(list: ListCursor) -> MenuList {
    MenuList {
        question: None,
        rows: FILTER_ROWS
            .iter()
            .enumerate()
            .map(|(i, (label, language))| {
                let letter = language_letter(*language);
                MenuListRow {
                    trailing: (!letter.is_empty()).then(|| letter.to_string()),
                    label_tint: (list.in_filter && i == list.filter).then_some(FOCUS_TINT),
                    ..MenuListRow::pill(*label)
                }
            })
            .collect(),
        cursor: list.in_filter.then_some(list.filter_cursor),
        focused: list.in_filter,
    }
}

fn text(value: impl Into<String>, color: Color) -> impl Bundle {
    (
        Text::new(value),
        style::text_font(text_size::NAME),
        TextColor(color),
    )
}

fn row_node() -> Node {
    Node {
        column_gap: DOT_GAP.val(),
        padding: UiRect::new(ROW_INSET.val(), ROW_END.val(), Val::ZERO, Val::ZERO),
        ..list_view::row_node()
    }
}

fn cursor_bar(row: &mut ChildSpawnerCommands) {
    let (bar, node, fill, _) = list_view::name_row_bar();
    row.spawn((bar, node, fill, Visibility::Inherited));
}

/// The group id of the item in linkshell slot 1, from the first word of its item data.
fn worn_group_id(sources: &SelfChatSources) -> Option<u32> {
    let worn = &sources.linkshells[0];
    if worn.reference.value.index == 0 || worn.item.value.item_number == 0 {
        return None;
    }
    let bytes = worn.item.value.metadata.current_bytes()?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// A listing of the linkshell in slot 1 keeps its colour on the cursor row, which the cursor bar
/// marks. The reference compares group ids and does not read the list header
/// (docs/linkshell-concierge-own-colour-static-implement-084c-w630-20261226.json).
fn name_color(entry: &ConciergeListingRow, worn: Option<u32>, row_color: Color) -> Color {
    if worn == Some(entry.group_id) {
        theme::WORN_LISTING_NAME
    } else {
        row_color
    }
}

/// The name, language and members-left columns of one list line.
fn columns(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    language: &str,
    left: &str,
    name_color: Color,
    color: Color,
) {
    parent.spawn((
        Node {
            flex_grow: 1.0,
            ..default()
        },
        children![text(name.to_string(), name_color)],
    ));
    for value in [language, left] {
        parent.spawn((
            Node {
                width: COLUMN_WIDTH.val(),
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![text(value.to_string(), color)],
        ));
    }
}

type ListFilter = (With<ListPanel>, Without<FilterPanel>);
type FilterFilter = (With<FilterPanel>, Without<ListPanel>);

#[derive(PartialEq)]
struct Shown {
    rows: Vec<ConciergeListingRow>,
    worn: Option<u32>,
    cursor: usize,
    list: ListCursor,
}

fn update_panels(
    mut commands: Commands,
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut shown: Local<Option<Shown>>,
    mut list: Query<&mut Node, ListFilter>,
    mut filter: Query<(&mut MenuList, &mut Node), FilterFilter>,
    list_body: Query<Entity, With<ListBody>>,
) {
    let open = scene
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|d| d.concierge_list);
    let want = if open { Display::Flex } else { Display::None };
    for mut node in list.iter_mut() {
        if node.display != want {
            node.display = want;
        }
    }
    let cursor = match &*mode {
        InputMode::Dialog(cursor) => Some((cursor.cursor as usize, cursor.list)),
        _ => None,
    };
    let next = cursor.filter(|_| open).map(|(cursor, list)| Shown {
        rows: scene.snapshot.concierge_listing.clone(),
        worn: scene
            .snapshot
            .self_chat_sources
            .as_ref()
            .and_then(worn_group_id),
        cursor,
        list,
    });
    if *shown == next {
        return;
    }
    let Ok(list_body) = list_body.single() else {
        return;
    };
    *shown = next;
    for (mut list, mut node) in &mut filter {
        let want = shown.as_ref().map(|view| filter_list(view.list));
        menu_list::present(&mut node, &mut list, want);
    }
    commands.entity(list_body).despawn_children();
    let Some(view) = shown.as_ref() else {
        return;
    };
    let rows = visible_rows(&view.rows, view.list.filter);
    let on_row = view.cursor.min(rows.len());
    commands.entity(list_body).with_children(|p| {
        p.spawn(row_node()).with_children(|row| {
            list_view::spawn_column_header_bar(row, on_row == 0 && !view.list.in_filter);
            // The header has no dot, and its label starts with the names.
            row.spawn(Node {
                width: DOT_SIZE.val(),
                flex_shrink: 0.0,
                ..default()
            });
            columns(row, "Linkshell", "Lang", "Left", theme::TEXT, theme::TEXT);
        });
        for (i, entry) in rows.iter().enumerate() {
            let on_cursor = i + 1 == on_row && !view.list.in_filter;
            let color = list_view::row_color(on_cursor, true);
            p.spawn(row_node()).with_children(|row| {
                if on_cursor {
                    cursor_bar(row);
                }
                row.spawn((
                    Node {
                        width: DOT_SIZE.val(),
                        height: DOT_SIZE.val(),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        ..default()
                    },
                    menu_list::note_icon_fill(shell_color(entry.color)),
                ));
                columns(
                    row,
                    &entry.name,
                    language_letter(entry.language),
                    &entry.members_left.to_string(),
                    name_color(entry, view.worn, color),
                    color,
                );
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::chrome::PanelChrome;
    use kuluu_render_ui::input_mode::DialogCursor;
    use kuluu_snapshot::{
        ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource,
        ChatSourceValue,
    };

    fn row(slot: u8, language: ConciergeLanguageView) -> ConciergeListingRow {
        ConciergeListingRow {
            slot,
            group_id: u32::from(slot) + 100,
            name: format!("Shell{slot}"),
            color: 0x0FFF,
            language: Some(language),
            members_left: 3,
        }
    }

    /// Sources with an item of group `ids[n]` in linkshell slot n + 1; group 0 is an empty slot.
    fn wearing(ids: [u32; 2]) -> SelfChatSources {
        const LINKPEARL: u16 = 515;
        SelfChatSources {
            self_id: 1,
            zone_generation: 1,
            epoch: 1,
            revision: 1,
            linkshells: ids.map(|id| {
                let worn = id != 0;
                let mut item_data = [0; 24];
                item_data[..4].copy_from_slice(&id.to_le_bytes());
                ChatLinkshellSource {
                    reference: ChatSourceValue::received(ChatLinkshellReference {
                        container: 0,
                        index: u8::from(worn),
                    }),
                    item: ChatSourceValue::received(ChatLinkshellItem {
                        item_number: if worn { LINKPEARL } else { 0 },
                        name: None,
                        metadata: ChatItemMetadata::Received(item_data),
                    }),
                }
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::initialized(0),
            unity_ready: ChatSourceValue::initialized(false),
            unity_chat_preference: ChatSourceValue::initialized(0),
        }
    }

    /// The reference frame draws Surveyls green for a character that wears it, although the
    /// list header it received is all zero after the sentinel.
    #[test]
    fn only_a_listing_of_the_linkshell_in_slot_one_takes_the_worn_colour() {
        let entry = row(5, ConciergeLanguageView::English);
        let color = |ids| name_color(&entry, worn_group_id(&wearing(ids)), theme::TEXT);
        assert_eq!(color([entry.group_id, 0]), theme::WORN_LISTING_NAME);
        assert_eq!(color([entry.group_id + 1, 0]), theme::TEXT);
        assert_eq!(color([0, entry.group_id]), theme::TEXT, "slot 2");
        assert_eq!(worn_group_id(&wearing([0, 0])), None);
    }

    #[test]
    fn the_language_filter_keeps_slot_order() {
        let rows = vec![
            row(0, ConciergeLanguageView::English),
            row(1, ConciergeLanguageView::Japanese),
            row(4, ConciergeLanguageView::English),
        ];
        let slots = |filter| {
            visible_rows(&rows, filter)
                .iter()
                .map(|r| r.slot)
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(0), [0, 1, 4]);
        assert_eq!(slots(2), [0, 4]);
        assert_eq!(slots(3), [0u8; 0]);
    }

    #[test]
    fn the_colour_nibbles_are_red_green_blue() {
        assert_eq!(shell_color(0xF0F0), Color::srgb_u8(0, 255, 0));
        assert_eq!(shell_color(0x0FFF), Color::srgb_u8(255, 255, 255));
    }

    fn open_app(list: ListCursor) -> App {
        let mut scene = SceneState::default();
        scene.snapshot.concierge_listing = vec![row(0, ConciergeLanguageView::English)];
        scene.snapshot.dialog = Some(kuluu_snapshot::DialogState {
            concierge_list: true,
            ..Default::default()
        });
        let mut app = App::new();
        app.insert_resource(InputMode::Dialog(DialogCursor {
            list,
            ..Default::default()
        }))
        .insert_resource(scene)
        .add_systems(Startup, spawn_panels)
        .add_systems(Update, update_panels);
        app.update();
        app
    }

    #[test]
    fn the_three_boxes_are_menu_windows_and_the_header_holds_the_cursor_bar() {
        let mut app = open_app(ListCursor::default());
        let mut chromes = app.world_mut().query::<&PanelChrome>();
        let menu: Vec<bool> = chromes
            .iter(app.world())
            .map(PanelChrome::is_menu_window)
            .collect();
        assert_eq!(menu, [true, true, true]);
        let mut bars = app.world_mut().query::<&list_view::ListRowBar>();
        assert_eq!(bars.iter(app.world()).count(), 1);
    }

    #[test]
    fn the_list_column_takes_the_shared_pane_size() {
        let mut app = open_app(ListCursor::default());
        let mut panels = app.world_mut().query_filtered::<&Node, With<ListPanel>>();
        let panel = panels.single(app.world()).unwrap();
        assert_eq!(panel.width, space::LIST_PANE_WIDTH.val());
        assert_eq!(panel.min_height, space::LIST_PANE_HEIGHT.val());
    }

    #[test]
    fn the_filter_is_a_shared_pill_list_with_its_language_letters() {
        let mut app = open_app(ListCursor::default());
        let mut lists = app.world_mut().query::<&MenuList>();
        let list = lists.single(app.world()).unwrap();
        assert!(list.rows.iter().all(|row| row.pill));
        let letters: Vec<Option<&str>> = list
            .rows
            .iter()
            .map(|row| row.trailing.as_deref())
            .collect();
        assert_eq!(letters, [None, Some("J"), Some("E"), None]);
        assert_eq!((list.cursor, list.focused), (None, false));
    }
}

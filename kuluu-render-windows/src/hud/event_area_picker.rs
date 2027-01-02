//! The zone window of an event (0xCC cases 0x10 and 0x11), the reference
//! "Search by Area" picker: a region page with zone counts and a zone page
//! with each zone's level, both on the five-row list above the chat log
//! (docs/monstrosity-paired-observations-20261202.json, step 12). It is the
//! reference's area list without the scope rows, so it shares [`AreaListView`]
//! with Search > Area. The rows come from [`event_area_rows`]; the input owner
//! keeps the cursor in the dialog mode and answers the event.

use bevy::prelude::*;
use ffxi_dat::search_regions::SearchAreas;
use kuluu_snapshot::{AreaPickList, SceneSnapshot};

use super::layout::{HudPlace, HudRegion};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet, LIST_PADDING, ROW_HEIGHT};
use super::player_search::{cap_note, event_area_rows, AreaListView, AreaRow, SearchAreaTable};
use super::style::{self, space};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::menu_nav::{ListFocus, AREA_VISIBLE_ROWS};

const WINDOW_WIDTH_PANELS: f32 = 3.25;

/// Draws the zone window while an event holds one open. Omitting it leaves the
/// window with no presentation; the keys still answer it.
pub struct EventAreaPickerPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl EventAreaPickerPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EventAreaPickerPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(self.spawn_schedule, spawn_picker)
            .add_systems(Update, update_picker.before(MenuListSet));
    }
}

#[derive(Component)]
struct PickerList;

fn spawn_picker(mut commands: Commands) {
    let (list, node, fill, border) = menu_list::frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            PickerList,
            HudPlace::at(HudRegion::AboveChat),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| menu_list::spawn_slots(list, AREA_VISIBLE_ROWS, |_, _| {}));
}

/// A window row's label and its note: a region with its zone count, or a zone with its level.
fn picker_row(table: &SearchAreas, offered: &AreaPickList, row: AreaRow) -> Option<MenuListRow> {
    let (label, note) = match row {
        AreaRow::Region { region, count } => (
            table.regions()[region].name.to_string(),
            format!("[{count}]"),
        ),
        AreaRow::Zone(zone) => (
            table.label(zone)?.name.clone(),
            level_note(offered, offered.level(zone)?),
        ),
        AreaRow::Scope(_) => return None,
    };
    Some(MenuListRow {
        note: Some(note),
        ..MenuListRow::new(label)
    })
}

/// The note of a zone row: the zone's level, or the cap in the Belligerency list.
fn level_note(offered: &AreaPickList, level: u8) -> String {
    if offered.belligerency {
        cap_note(level)
    } else {
        format!("Lv{level:>2}~")
    }
}

/// The list the open page draws, or `None` without a window.
fn picker_list(
    mode: &InputMode,
    table: Option<&SearchAreas>,
    view: AreaListView,
    snapshot: &SceneSnapshot,
) -> Option<MenuList> {
    let InputMode::Dialog(cursor) = mode else {
        return None;
    };
    let offered = snapshot.dialog.as_ref()?.area_picker.as_ref()?;
    let (region, focus) = match cursor.area.open {
        Some((region, focus)) => (Some(region), focus),
        None => (None, cursor.area.regions),
    };
    let table = table?;
    let rows = event_area_rows(Some(table), offered, view, region, |zone| {
        snapshot.zone_visited(zone)
    });
    let ListFocus { cursor, top } = focus;
    Some(MenuList {
        rows: rows
            .into_iter()
            .skip(top)
            .take(AREA_VISIBLE_ROWS)
            .filter_map(|row| picker_row(table, offered, row))
            .collect(),
        cursor: Some(cursor.saturating_sub(top)),
        focused: true,
        ..default()
    })
}

fn update_picker(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    view: Option<Res<AreaListView>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<PickerList>>,
) {
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    let want = picker_list(
        &mode,
        table.as_deref().and_then(|table| table.0.as_ref()),
        view.as_deref().copied().unwrap_or_default(),
        &scene.snapshot,
    );
    menu_list::present_with_min_width(
        &mut node,
        &mut list,
        want,
        space::PANEL_WIDTH.times(WINDOW_WIDTH_PANELS).val(),
    );
    // The frame keeps its five-row height when a page has fewer rows.
    let height = ROW_HEIGHT
        .times(AREA_VISIBLE_ROWS as f32)
        .plus(LIST_PADDING.times(2.0))
        .val();
    if node.min_height != height {
        node.min_height = height;
    }
}

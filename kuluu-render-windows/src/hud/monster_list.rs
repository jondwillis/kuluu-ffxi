//! The windows of the monster Customization pages, beside the status panel: the
//! equipment panel, then the Species list, a descriptor's word list or the
//! instinct list, with the instinct panel under both. A word list also keeps its "Descriptor" submenu in
//! the menu column. A feature fills [`MonsterList`]; each window is a shared
//! menu list.
//!
//! The placement is in
//! docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json.

use bevy::prelude::*;

use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_grid::{spawn_item_cell_sized, CellOverlay, CellSize};
use super::item_ui::set_icon;
use super::layout::{HudPlace, HudRegion};
use super::list_view::{self, ScrollGripDrag, ScrollGripKey};
use super::menu::{MainMenuRow, ProviderMenuRow, SET_ROW_TINT};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuProjectionKey, MenuRowId, MenuRowSelection};
use super::monster_grid::{equip_panel_shown, spawn_equip_panel, MonsterGrid};
use super::style::{self, space, theme};
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::row_budget::{BudgetFixed, BudgetFrame, RowBudget};

/// Rows the reference shows of each list before it scrolls.
pub const MONSTER_LIST_ROWS: u8 = 11;
/// The "(Remove All)" row (docs/stage41-check-implement-d433-w250-20261227.json).
const REMOVE_ALL_TINT: Color = Color::srgb_u8(255, 255, 177);
const DETAIL_CELL: CellSize = CellSize {
    frame: 32.0,
    icon: 30.0,
};

/// How a list row is drawn.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum MonsterRowKind {
    #[default]
    Item,
    /// A filter row, drawn as the list's header with an arrow.
    Header,
    /// The "(Remove All)" row, drawn in pale yellow.
    RemoveAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterListRow {
    pub id: MenuRowId,
    pub label: String,
    pub note: Option<String>,
    pub enabled: bool,
    /// Drawn as set, such as the current species or an equipped instinct.
    pub set: bool,
    /// The item whose icon stands before the label.
    pub icon: Option<u16>,
    pub kind: MonsterRowKind,
}

/// The panel under the instinct list. It stays, blank, on a row that is no
/// instinct.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonsterDetail {
    pub item: Option<u16>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonsterListModel {
    /// The page the rows belong to, for pointer selections.
    pub projection: MenuProjectionKey,
    /// The rows in view.
    pub rows: Vec<MonsterListRow>,
    /// The position of the first row in view, and the length of the whole list,
    /// for the scroll bar.
    pub start: usize,
    pub total: usize,
    /// The cursor among `rows`. `None` draws a list without focus, which takes
    /// no pointer input.
    pub cursor: Option<usize>,
    pub detail: Option<MonsterDetail>,
    /// The labels of the submenu kept beside a word list, and its opened row.
    pub submenu: Option<(Vec<String>, usize)>,
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct MonsterList(pub Option<MonsterListModel>);

/// Rows the list draws and pages by: [`MONSTER_LIST_ROWS`], or fewer where the
/// chat log leaves less room. The feature that fills [`MonsterList`] reads it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterListPage(pub usize);

impl Default for MonsterListPage {
    fn default() -> Self {
        Self(usize::from(MONSTER_LIST_ROWS))
    }
}

const GRIP: ScrollGripKey = ScrollGripKey("monster-list");

/// The first row and the cursor row of the open list after the pointer scrolled it.
pub fn scrolled_by_pointer(
    drag: &mut ScrollGripDrag,
    (start, cursor): (usize, usize),
    total: usize,
    page: usize,
) -> Option<(usize, usize)> {
    drag.page_for(GRIP, start, cursor, total, page)
}

#[derive(Component)]
struct ListColumn;

#[derive(Component)]
struct ListPane;

#[derive(Component)]
struct SubmenuPane;

#[derive(Component)]
struct ListSlot(usize);

#[derive(Component)]
struct ListTrack;

#[derive(Component)]
struct ListThumb;

#[derive(Component)]
struct DetailPanel;

#[derive(Component)]
struct DetailIcon;

#[derive(Component)]
struct DetailText;

pub struct MonsterListPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MonsterListPresentationPlugin {
    /// `schedule` spawns the windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MonsterListPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        super::monster_grid::register(app);
        list_view::add_scroll_grip(app);
        app.init_resource::<MonsterList>()
            .init_resource::<ItemIconCache>()
            .init_resource::<MonsterListPage>()
            .add_systems(self.spawn_schedule, spawn_monster_list)
            .add_systems(
                Update,
                (
                    publish_page_rows,
                    update_lists.before(MenuListSet),
                    update_scroll_bar,
                    update_row_identities,
                    update_detail,
                ),
            );
    }
}

fn spawn_monster_list(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ListColumn,
            crate::hud::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            RowBudget::new(usize::from(MONSTER_LIST_ROWS), menu_list::ROW_HEIGHT.pt()),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|column| {
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: space::GUTTER.val(),
                    ..default()
                })
                .with_children(|windows| {
                    spawn_equip_panel(windows);
                    let (list, node, fill, border) = menu_list::frame();
                    windows
                        .spawn((ListPane, list, node, fill, border, BudgetFrame))
                        .with_children(|list| {
                            menu_list::spawn_slots(
                                list,
                                usize::from(MONSTER_LIST_ROWS),
                                |row, slot| {
                                    row.insert((ListSlot(slot), MainMenuRow { slot }));
                                },
                            );
                            list.spawn((list_view::scrollbar_dock(), ZIndex(1)))
                                .with_children(|dock| {
                                    list_view::spawn_scrollbar(dock, ListTrack, (ListThumb, GRIP))
                                });
                        });
                });
            spawn_detail(column);
        });

    let (list, mut node, fill, border) = menu_list::frame();
    node.margin = UiRect::top(space::TITLE_PROTRUSION.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            SubmenuPane,
            HudPlace::at(HudRegion::RightMenus),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            menu_list::spawn_slots(list, 2, |_, _| {});
        });
}

fn spawn_detail(column: &mut ChildSpawnerCommands) {
    // The list frame's chrome without its rows.
    let (_, mut node, fill, border) = menu_list::frame();
    node.flex_direction = FlexDirection::Row;
    node.column_gap = space::GUTTER.times(4.0).val();
    node.padding = UiRect::all(space::GUTTER.times(3.0).val());
    node.min_width = space::MONSTER_LIST_WIDTH.val();
    node.min_height = space::MONSTER_DETAIL_HEIGHT.val();
    column
        .spawn((
            DetailPanel,
            node,
            fill,
            border,
            BudgetFixed(space::GUTTER.pt()),
        ))
        .with_children(|panel| {
            spawn_item_cell_sized(
                panel,
                (),
                DetailIcon,
                (),
                CellOverlay::Name(""),
                Handle::default(),
                DETAIL_CELL,
                |_| {},
            );
            panel.spawn((
                DetailText,
                Text::new(""),
                style::text_font(menu_list::LABEL_SIZE),
                TextColor(theme::TEXT),
                style::text_outline(),
            ));
        });
}

fn list_of(
    model: &MonsterListModel,
    mut icon: impl FnMut(u16) -> Option<Handle<Image>>,
) -> MenuList {
    MenuList {
        rows: model
            .rows
            .iter()
            .map(|row| {
                let header = row.kind == MonsterRowKind::Header;
                let remove_all = row.kind == MonsterRowKind::RemoveAll;
                let tint = remove_all.then_some(REMOVE_ALL_TINT);
                MenuListRow {
                    note: row.note.clone(),
                    // The reference draws the level as bright as the name.
                    note_tint: row.enabled.then_some(theme::LIST_TEXT),
                    // The reference keeps Remove All yellow with nothing equipped.
                    enabled: row.enabled || remove_all,
                    label_tint: row.set.then_some(SET_ROW_TINT).or(tint),
                    icon: row.icon.and_then(&mut icon),
                    header,
                    ..MenuListRow::new(if header {
                        list_view::header_label(&row.label)
                    } else {
                        row.label.clone()
                    })
                }
            })
            .collect(),
        cursor: model.cursor,
        focused: model.cursor.is_some(),
        ..default()
    }
}

fn submenu_of(labels: &[String], opened: usize) -> MenuList {
    MenuList {
        rows: labels.iter().map(MenuListRow::pill).collect(),
        cursor: Some(opened),
        // The opened row keeps its colour and gives the pointer to the list.
        focused: false,
        ..default()
    }
}

fn update_lists(
    model: Res<MonsterList>,
    grid: Res<MonsterGrid>,
    mode: Option<Res<InputMode>>,
    mut cache: ResMut<ItemIconCache>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut column: Query<&mut Node, (With<ListColumn>, Without<ListPane>, Without<SubmenuPane>)>,
    mut list: Query<(&mut Node, &mut MenuList), (With<ListPane>, Without<SubmenuPane>)>,
    mut submenu: Query<(&mut Node, &mut MenuList), (With<SubmenuPane>, Without<ListPane>)>,
) {
    let model = model.0.as_ref();
    let shown = if model.is_some() || equip_panel_shown(&grid, mode.as_deref()) {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut column {
        if node.display != shown {
            node.display = shown;
        }
    }
    for (mut node, mut list) in &mut list {
        let want = model.map(|model| {
            list_of(model, |item| {
                cache.ensure(item, dat_root.as_deref()?, images.as_deref_mut()?)
            })
        });
        menu_list::present_with_min_width(
            &mut node,
            &mut list,
            want,
            space::MONSTER_LIST_WIDTH.val(),
        );
    }
    for (mut node, mut list) in &mut submenu {
        let want = model
            .and_then(|model| model.submenu.as_ref())
            .map(|(labels, opened)| submenu_of(labels, *opened));
        menu_list::present(&mut node, &mut list, want);
    }
}

fn publish_page_rows(
    budgets: Query<&RowBudget, With<ListColumn>>,
    mut page: ResMut<MonsterListPage>,
) {
    if let Ok(budget) = budgets.single() {
        page.set_if_neq(MonsterListPage(budget.visible()));
    }
}

fn update_scroll_bar(
    model: Res<MonsterList>,
    page: Res<MonsterListPage>,
    mut track: Query<&mut Node, With<ListTrack>>,
    mut thumb: Query<&mut Node, (With<ListThumb>, Without<ListTrack>)>,
) {
    let Some(model) = model.0.as_ref() else {
        return;
    };
    if let (Ok(mut track), Ok(mut thumb)) = (track.single_mut(), thumb.single_mut()) {
        list_view::apply_scrollbar_page(&mut track, &mut thumb, model.start, model.total, page.0);
    }
}

/// Only a focused list carries row identities. The general menu pane, which
/// takes the input over an unfocused list, writes its own rows' identities
/// into every identity component.
fn update_row_identities(
    model: Res<MonsterList>,
    mut slots: Query<(Entity, &ListSlot, Option<&mut ProviderMenuRow>)>,
    mut commands: Commands,
) {
    let focused = model.0.as_ref().filter(|model| model.cursor.is_some());
    for (entity, slot, identity) in &mut slots {
        let selection = focused.and_then(|model| {
            model.rows.get(slot.0).map(|row| MenuRowSelection {
                projection: model.projection,
                row: row.id,
            })
        });
        match (identity, selection) {
            (Some(mut identity), Some(_)) => {
                if identity.selection != selection {
                    identity.selection = selection;
                }
            }
            (None, Some(_)) => {
                commands.entity(entity).insert(ProviderMenuRow {
                    slot: slot.0,
                    selection,
                });
            }
            (Some(_), None) => {
                commands.entity(entity).remove::<ProviderMenuRow>();
            }
            (None, None) => {}
        }
    }
}

fn update_detail(
    model: Res<MonsterList>,
    mut cache: ResMut<ItemIconCache>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut panel: Query<&mut Node, (With<DetailPanel>, Without<DetailIcon>)>,
    mut icons: Query<(&mut ImageNode, &mut Node), (With<DetailIcon>, Without<DetailPanel>)>,
    mut texts: Query<&mut Text, With<DetailText>>,
) {
    let detail = model.0.as_ref().and_then(|model| model.detail.as_ref());
    let shown = if detail.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel {
        if node.display != shown {
            node.display = shown;
        }
    }
    let Some(detail) = detail else {
        return;
    };
    for mut text in &mut texts {
        if **text != detail.text {
            (**text).clone_from(&detail.text);
        }
    }
    let handle = detail
        .item
        .and_then(|item| cache.ensure(item, dat_root.as_deref()?, images.as_deref_mut()?));
    for (mut image, mut node) in &mut icons {
        let shown = if handle.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != shown {
            node.display = shown;
        }
        set_icon(&mut image, handle.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::super::menu_navigation::{
        MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviders, MenuRoute,
        MenuVerticalPolicy,
    };
    use super::*;

    fn published_key() -> MenuProjectionKey {
        let route = MenuRoute::Customization;
        let owner = MenuProviderId("test");
        let mut providers = MenuProviders::default();
        providers.register(route, owner).unwrap();
        providers
            .publish_presented(
                route,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: String::new(),
                    rows: Vec::new(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation::default(),
                },
            )
            .unwrap();
        providers.projection(route, MenuPageId::ROOT).unwrap().key
    }

    fn model(cursor: Option<usize>) -> MonsterListModel {
        MonsterListModel {
            projection: published_key(),
            rows: vec![MonsterListRow {
                id: MenuRowId(1),
                label: "Rabbit".into(),
                note: Some("Lv99".into()),
                enabled: true,
                set: true,
                icon: None,
                kind: MonsterRowKind::Item,
            }],
            start: 0,
            total: 1,
            cursor,
            detail: None,
            submenu: None,
        }
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::ListColumn, _>(
            super::spawn_monster_list,
        );
    }

    #[test]
    fn a_list_longer_than_its_window_draws_the_scroll_bar() {
        let mut app = App::new();
        app.insert_resource(MonsterList(Some(model(Some(0)))))
            .init_resource::<MonsterListPage>()
            .add_systems(Startup, spawn_monster_list)
            .add_systems(Update, update_scroll_bar);
        app.update();
        let shown = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&Node, With<ListTrack>>()
                .single(app.world())
                .unwrap()
                .display
        };
        assert_eq!(shown(&mut app), Display::None, "one row fits");
        let total = usize::from(MONSTER_LIST_ROWS) * 2;
        app.world_mut()
            .resource_mut::<MonsterList>()
            .0
            .as_mut()
            .unwrap()
            .total = total;
        app.update();
        assert_eq!(shown(&mut app), Display::Flex);
        let height = app
            .world_mut()
            .query_filtered::<&Node, With<ListThumb>>()
            .single(app.world())
            .unwrap()
            .height;
        assert_eq!(height, Val::Percent(50.0));
    }

    #[test]
    fn the_list_takes_the_rows_that_clear_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        let full = usize::from(MONSTER_LIST_ROWS);
        for (window, scale) in cases() {
            let case = format!("{window} x{scale}");
            let mut laid = app(window, scale);
            let mut listed = model(Some(0));
            let row = listed.rows[0].clone();
            listed.rows = vec![row.clone(); full];
            listed.total = full * 3;
            listed.detail = Some(MonsterDetail::default());
            laid.insert_resource(InputMode::World)
                .insert_resource(MonsterList(Some(listed)))
                .add_plugins(MonsterListPresentationPlugin::new(Startup));
            settle(&mut laid);
            let rows = laid.world().resource::<MonsterListPage>().0;
            // The feature projects the published page back into the model.
            if let Some(listed) = &mut laid.world_mut().resource_mut::<MonsterList>().0 {
                listed.rows = vec![row; rows];
            }
            settle(&mut laid);
            assert_eq!(laid.world().resource::<MonsterListPage>().0, rows, "{case}");
            if scale == 1.0 {
                assert_eq!(rows, full, "{case}");
            }
            if window.y == 720 && scale == 2.0 {
                assert!(rows < full, "{case}: {rows}");
            }
            let column = rects::<With<ListColumn>>(&mut laid)[0];
            let drawn = rects::<With<ListSlot>>(&mut laid);
            assert_eq!(drawn.len(), rows, "{case}");
            assert_rows_clear(
                &mut laid,
                column,
                &drawn,
                menu_list::ROW_HEIGHT.pt() * scale,
                &case,
            );
        }
    }

    /// The equipment panel beside the list has no row budget.
    #[test]
    fn the_equipment_panel_is_clear_of_the_log_or_may_cover_it() {
        use super::super::monster_grid::{MonsterCombat, MonsterGridModel};
        use crate::hud::row_budget_probe::{app, assert_fixed, cases, settle};
        use kuluu_render_ui::input_mode::{MenuKind, MenuStack};
        let full = usize::from(MONSTER_LIST_ROWS);
        for (window, scale) in cases() {
            let case = format!("{window} x{scale}");
            let mut laid = app(window, scale);
            let mut listed = model(Some(0));
            let row = listed.rows[0].clone();
            listed.rows = vec![row.clone(); full];
            listed.total = full * 3;
            listed.detail = Some(MonsterDetail {
                item: None,
                text: "Rabbit I\nHP+10 STR+2\nCost: 2".into(),
            });
            laid.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Customization,
                page: MenuPageId::ROOT,
            })))
            .insert_resource(MonsterList(Some(listed)))
            .add_plugins(MonsterListPresentationPlugin::new(Startup));
            laid.world_mut().resource_mut::<MonsterGrid>().0 = Some(MonsterGridModel {
                combat: Some(MonsterCombat {
                    attack: 9999,
                    defense: 9999,
                    resist: [-999; 8],
                }),
                ..default()
            });
            settle(&mut laid);
            let rows = laid.world().resource::<MonsterListPage>().0;
            // The feature projects the published page back into the model.
            if let Some(listed) = &mut laid.world_mut().resource_mut::<MonsterList>().0 {
                listed.rows = vec![row; rows];
            }
            assert_fixed::<ListColumn>(&mut laid, window, scale, Some(2.0), &case);
        }
    }

    #[test]
    fn a_level_note_is_as_bright_as_its_name_unless_the_row_is_dim() {
        let mut model = model(Some(0));
        model.rows[0].note = Some("Lv99".into());
        assert_eq!(
            list_of(&model, |_| None).rows[0].note_tint,
            Some(theme::LIST_TEXT)
        );
        model.rows[0].enabled = false;
        assert_eq!(list_of(&model, |_| None).rows[0].note_tint, None);
    }

    #[test]
    fn a_preview_has_no_cursor_and_a_focused_list_keeps_its_tint() {
        let preview = list_of(&model(None), |_| None);
        assert_eq!((preview.cursor, preview.focused), (None, false));
        let focused = list_of(&model(Some(0)), |_| None);
        assert_eq!((focused.cursor, focused.focused), (Some(0), true));
        assert_eq!(focused.rows[0].label_tint, Some(SET_ROW_TINT));
        assert_eq!(focused.rows[0].note.as_deref(), Some("Lv99"));
    }

    #[test]
    fn a_filter_row_is_a_header_with_an_arrow_and_remove_all_warns() {
        let mut model = model(Some(0));
        model.rows[0].set = false;
        model.rows[0].kind = MonsterRowKind::Header;
        let header = list_of(&model, |_| None);
        assert!(header.rows[0].header);
        assert_eq!(header.rows[0].label, list_view::header_label("Rabbit"));
        assert_eq!(header.rows[0].label_tint, None);

        model.rows[0].set = true;
        assert_eq!(
            list_of(&model, |_| None).rows[0].label_tint,
            Some(SET_ROW_TINT)
        );

        model.rows[0].set = false;
        model.rows[0].enabled = false;
        model.rows[0].kind = MonsterRowKind::RemoveAll;
        let remove = list_of(&model, |_| None);
        assert!(!remove.rows[0].header);
        assert_eq!(remove.rows[0].label_tint, Some(REMOVE_ALL_TINT));
        assert!(remove.rows[0].enabled, "it is not dimmed");
    }

    #[test]
    fn the_kept_submenu_marks_the_opened_row_without_the_pointer() {
        let labels = ["Descriptor 1".to_owned(), "Descriptor 2".to_owned()];
        let list = submenu_of(&labels, 1);
        assert_eq!((list.cursor, list.focused), (Some(1), false));
        assert!(list.rows.iter().all(|row| row.pill));
    }
}

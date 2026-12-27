use super::super::menu_navigation::{MenuProviderRow, MenuRowId};
use super::*;
use crate::hud::window_effect::WindowIdentity;

/// Third Blue Magic option row, the Set Spells editor.
pub const SET_SPELLS_LABEL: &str = "Set Spells";

pub(super) fn spawn_controls(
    surface: &mut ChildSpawnerCommands,
    route: MenuRoute,
    key: MenuProjectionKey,
    model: &CataloguePage,
) {
    let confirmation = model.sort.as_ref().filter(|sort| sort.confirmation);
    if model.options == CatalogueOptions::None && confirmation.is_none() {
        return;
    }
    surface
        .spawn(Node {
            row_gap: style::space::MARGIN.plus(style::space::GUTTER).val(),
            ..right_menu_column()
        })
        .with_children(|column| {
            if model.options != CatalogueOptions::None {
                let active = model.sort.as_ref().filter(|sort| !sort.confirmation);
                let rows = match active {
                    Some(sort) => control_rows(&sort.controls),
                    None => match model.options {
                        CatalogueOptions::AutoManual => ["Auto", "Manual"]
                            .into_iter()
                            .map(MenuListRow::pill)
                            .collect(),
                        CatalogueOptions::AutoManualSetSpells => {
                            ["Auto", "Manual", SET_SPELLS_LABEL]
                                .into_iter()
                                .map(MenuListRow::pill)
                                .collect()
                        }
                        CatalogueOptions::Manual => vec![MenuListRow::pill("Manual")],
                        CatalogueOptions::None => unreachable!(),
                    },
                };
                let list = control_list(rows, active.map(|sort| sort.control_cursor));
                let title = if route == MenuRoute::Abilities {
                    "Option"
                } else {
                    "Options"
                };
                spawn_control_list(
                    column,
                    key,
                    list,
                    active.map(|sort| sort.controls.as_slice()),
                    Some(title),
                    Some((
                        model.sort_hint.as_deref().unwrap_or("Sort"),
                        route == MenuRoute::Magic && model.sort.is_none(),
                    )),
                );
            }
            if let Some(sort) = confirmation {
                spawn_control_list(
                    column,
                    key,
                    control_list(control_rows(&sort.controls), Some(sort.control_cursor)),
                    Some(&sort.controls),
                    None,
                    None,
                );
            }
        });
}

fn control_rows(rows: &[MenuProviderRow]) -> Vec<MenuListRow> {
    rows.iter()
        .map(|row| MenuListRow {
            enabled: row.enabled,
            ..MenuListRow::pill(&row.label)
        })
        .collect()
}

fn control_list(rows: Vec<MenuListRow>, cursor: Option<usize>) -> MenuList {
    let cursor = cursor.filter(|&cursor| cursor < rows.len());
    MenuList {
        rows,
        cursor,
        focused: cursor.is_some(),
        ..default()
    }
}

fn spawn_control_list(
    parent: &mut ChildSpawnerCommands,
    key: MenuProjectionKey,
    want: MenuList,
    controls: Option<&[MenuProviderRow]>,
    title: Option<&str>,
    hint: Option<(&str, bool)>,
) {
    let (mut list, mut node, fill, border) = menu_list::frame();
    menu_list::present_unspawned(&mut node, &mut list, Some(want));
    let slots = list.rows.len();
    parent
        .spawn((
            CataloguePanel,
            WindowIdentity::page(
                if title.is_some() {
                    "catalogue-options"
                } else {
                    "catalogue-confirmation"
                },
                key.route,
                0,
            ),
            list,
            node,
            fill,
            border,
        ))
        .with_children(|panel| {
            if let Some(title) = title {
                chrome::spawn_title_row(panel, |row| style::spawn_title(row, (), title));
            }
            if let Some((hint, active)) = hint {
                let mut row = panel.spawn(Node {
                    height: menu_list::ROW_HEIGHT.val(),
                    padding: UiRect::horizontal(menu_list::FRAME_PADDING.val()),
                    align_items: AlignItems::Center,
                    ..default()
                });
                if active {
                    row.insert((
                        Button,
                        Row {
                            sort: true,
                            inactive: false,
                            slot: 0,
                            selection: MenuRowSelection {
                                projection: key,
                                row: MenuRowId(0),
                            },
                        },
                    ));
                }
                row.with_children(|row| {
                    style::spawn_outlined(
                        row,
                        Node::default(),
                        (),
                        hint,
                        menu_list::LABEL_SIZE,
                        style::theme::TEXT,
                    );
                });
            }
            menu_list::spawn_slots(panel, slots, |row, slot| {
                let control = controls.and_then(|rows| rows.get(slot));
                row.insert(Row {
                    sort: false,
                    inactive: control.is_none_or(|row| !row.enabled),
                    slot,
                    selection: MenuRowSelection {
                        projection: key,
                        row: control.map_or(MenuRowId(0), |row| row.id),
                    },
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_navigation::{
        MenuProviderId, MenuProviders, MenuRowAction, MenuVerticalPolicy,
    };

    fn spawn(route: MenuRoute, model: &CataloguePage) -> (World, MenuProjectionKey) {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("catalogue-controls-test");
        providers.register(route, owner).unwrap();
        let key = providers
            .publish(
                route,
                owner,
                MenuPageId(1),
                MenuVerticalPolicy::Wrap,
                "Catalogue".into(),
                vec![],
            )
            .unwrap();
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|surface| spawn_controls(surface, route, key, model));
        world.flush();
        (world, key)
    }

    fn control(id: u64, label: &str, enabled: bool) -> MenuProviderRow {
        MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: label.into(),
            help: String::new(),
            enabled,
            action: MenuRowAction::OpenPage(MenuPageId(2)),
        }
    }

    #[test]
    fn browsing_keeps_controls_visible_and_only_magic_hint_active() {
        for route in [MenuRoute::Magic, MenuRoute::Abilities] {
            let mut model = CataloguePage::new(CataloguePhase::Browse);
            model.options = CatalogueOptions::AutoManual;
            model.sort_hint = Some("+ :Sort".into());
            let (mut world, key) = spawn(route, &model);
            let list = world.query::<&MenuList>().single(&world).unwrap();
            assert_eq!(
                list.rows,
                vec![MenuListRow::pill("Auto"), MenuListRow::pill("Manual")]
            );
            assert_eq!(list.cursor, None);
            assert!(!list.focused);
            let hits: Vec<_> = world.query::<&Row>().iter(&world).collect();
            assert_eq!(
                hits.iter().filter(|row| !row.inactive).count(),
                usize::from(route == MenuRoute::Magic)
            );
            assert!(hits.iter().all(|row| row.selection.projection == key));
            assert!(hits.iter().filter(|row| !row.sort).all(|row| row.inactive));
        }
    }

    #[test]
    fn blue_browse_options_add_the_set_spells_row() {
        let mut model = CataloguePage::new(CataloguePhase::Browse);
        model.options = CatalogueOptions::AutoManualSetSpells;
        let (mut world, _) = spawn(MenuRoute::Magic, &model);
        let list = world.query::<&MenuList>().single(&world).unwrap();
        assert_eq!(
            list.rows,
            vec![
                MenuListRow::pill("Auto"),
                MenuListRow::pill("Manual"),
                MenuListRow::pill("Set Spells")
            ]
        );
    }

    #[test]
    fn active_options_preserve_provider_labels_ids_and_permissions() {
        let mut model = CataloguePage::new(CataloguePhase::SortOptions);
        model.options = CatalogueOptions::AutoManual;
        model.sort = Some(CatalogueSortView {
            list_rows: vec![],
            list_cursor: 0,
            controls: vec![
                control(41, "Automatic", false),
                control(77, "By hand", true),
            ],
            control_cursor: 1,
            confirmation: false,
        });
        let (mut world, key) = spawn(MenuRoute::Magic, &model);
        let list = world.query::<&MenuList>().single(&world).unwrap();
        assert_eq!(
            list.rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Automatic", "By hand"]
        );
        assert!(!list.rows[0].enabled);
        assert_eq!(list.cursor, Some(1));
        assert!(list.focused);
        let mut hits: Vec<_> = world.query::<&Row>().iter(&world).collect();
        hits.sort_by_key(|row| row.slot);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].selection.row, MenuRowId(41));
        assert!(hits[0].inactive);
        assert_eq!(
            hits[1].selection,
            MenuRowSelection {
                projection: key,
                row: MenuRowId(77)
            }
        );
        assert!(!hits[1].inactive);
        assert!(hits.iter().all(|row| !row.sort));
    }

    #[test]
    fn confirmation_stacks_below_inactive_options_with_one_focus_owner() {
        let mut model = CataloguePage::new(CataloguePhase::SortConfirmation);
        model.options = CatalogueOptions::AutoManual;
        model.sort = Some(CatalogueSortView {
            list_rows: vec![],
            list_cursor: 0,
            controls: vec![control(1, "Yes", true), control(2, "No", true)],
            control_cursor: 1,
            confirmation: true,
        });
        let (mut world, _) = spawn(MenuRoute::Magic, &model);
        let lists: Vec<_> = world
            .query::<(Entity, &MenuList, &ChildOf)>()
            .iter(&world)
            .collect();
        assert_eq!(lists.len(), 2);
        assert_eq!(lists.iter().filter(|(_, list, _)| list.focused).count(), 1);
        let confirmation = lists.iter().find(|(_, list, _)| list.focused).unwrap();
        assert_eq!(
            confirmation
                .1
                .rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Yes", "No"]
        );
        assert_eq!(confirmation.1.cursor, Some(1));
        let column = confirmation.2.parent();
        assert!(lists.iter().all(|(_, _, parent)| parent.parent() == column));
        let children = world.get::<Children>(column).unwrap();
        assert_eq!(children.last().copied(), Some(confirmation.0));
        let node = world.get::<Node>(column).unwrap();
        assert_eq!(node.flex_direction, FlexDirection::Column);
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.margin.right, style::space::PANEL_COLUMN_RIGHT.val());
        assert_eq!(node.margin.top, style::space::BELOW_TOP_ROW.val());
        assert_ne!(node.row_gap, Val::ZERO);
    }

    #[test]
    fn absent_options_spawn_nothing_and_manual_options_have_one_row() {
        let model = CataloguePage::new(CataloguePhase::Browse);
        let (mut world, _) = spawn(MenuRoute::Magic, &model);
        assert_eq!(world.query::<&MenuList>().iter(&world).count(), 0);
        let mut model = model;
        model.options = CatalogueOptions::Manual;
        let (mut world, _) = spawn(MenuRoute::Abilities, &model);
        let list = world.query::<&MenuList>().single(&world).unwrap();
        assert_eq!(list.rows, vec![MenuListRow::pill("Manual")]);
        assert!(world.query::<&Row>().iter(&world).all(|row| row.inactive));
    }
}

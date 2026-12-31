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

/// The focus bar each visible row draws, by slot: the row's band, or its label cell's fill.
fn bars(app: &App, list: Entity) -> Vec<bool> {
    let world = app.world();
    shown(world, list)
        .iter()
        .map(|row| {
            let parts = world.get::<Children>(row.entity).expect("row parts");
            parts
                .iter()
                .filter(|child| {
                    world.get::<MenuCellCursor>(*child).is_some()
                        || world.get::<RowBand>(*child).is_some()
                })
                .any(|child| {
                    !world
                        .get::<BackgroundGradient>(child)
                        .expect("fill")
                        .0
                        .is_empty()
                })
        })
        .collect()
}

/// The reference cursor band covers the whole row, so a note column does not cut it short.
#[test]
fn the_cursor_band_spans_the_row_past_its_note() {
    let mut row = MenuListRow::new("Current Area");
    row.note = Some("(Area)".into());
    let (app, list) = app(MenuList {
        rows: vec![row],
        cursor: Some(0),
        focused: true,
        ..default()
    });
    let world = app.world();
    let shown = shown(world, list);
    let band = world
        .get::<Children>(shown[0].entity)
        .unwrap()
        .iter()
        .find(|child| world.get::<RowBand>(*child).is_some())
        .unwrap();
    let node = world.get::<Node>(band).unwrap();
    assert_eq!((node.left, node.right), (POINTER_ROOM.val(), ROW_END.val()));
    assert_eq!(bars(&app, list), [true]);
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
fn a_choice_bar_draws_its_triangle_as_a_shape() {
    let mut list = MenuList {
        rows: rows(&["Magic", "Abilities"]),
        ..default()
    };
    for row in &mut list.rows {
        row.pill = true;
    }
    list.rows[0].sideways = true;
    let (app, list) = app(list);
    let shown = shown(app.world(), list);
    assert!(shown[0].sideways);
    assert!(!shown[1].sideways);
    let world = app.world();
    let mark = world
        .get::<Children>(shown[0].entity)
        .expect("row parts")
        .iter()
        .find(|child| world.get::<PillSidewaysMark>(*child).is_some())
        .expect("a triangle node");
    let node = world.get::<Node>(mark).expect("node");
    assert_eq!(node.display, Display::Flex);
    assert_eq!(
        (node.width, node.height),
        (style::pt(10.0), style::pt(11.0))
    );
    assert!(world.get::<Text>(mark).is_none());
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
    assert_eq!(colors, [theme::PILL_TEXT, theme::LIST_TEXT]);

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
    assert_eq!(shown[0].color, theme::DISABLED_LIST_TEXT);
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
fn a_disabled_pill_and_a_disabled_plain_row_take_their_own_blue_violet() {
    let mut list = MenuList {
        rows: vec![MenuListRow::pill("Party"), MenuListRow::new("Cure V")],
        ..default()
    };
    for row in &mut list.rows {
        row.enabled = false;
    }
    let (app, list) = app(list);
    let colors: Vec<Color> = shown(app.world(), list)
        .iter()
        .map(|row| row.color)
        .collect();
    assert_eq!(
        colors,
        [theme::DISABLED_PILL_TEXT, theme::DISABLED_LIST_TEXT]
    );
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
fn a_named_list_takes_the_item_size_and_picture_pitch_in_the_list_face() {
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
    let mut labels = world.query_filtered::<&TextFont, With<ProportionalFace>>();
    let size = bevy::text::FontSize::from(style::text_size::LIST);
    let sizes: Vec<_> = labels.iter(world).map(|font| font.font_size).collect();
    assert!(!sizes.is_empty());
    assert!(sizes.iter().all(|have| *have == size), "{sizes:?}");
}

/// The reference draws the Search Area labels upright and its tags and counts oblique.
#[test]
fn a_tagged_list_draws_upright_labels_beside_oblique_notes() {
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        commands
            .spawn((Node::default(), RowText::Tagged))
            .with_children(|list| spawn_slots_in(list, RowText::Tagged, 1, |_, _| {}));
    });
    app.update();
    let world = app.world_mut();
    let mut parts = world.query::<(&RowPart, Has<ProportionalFace>, Has<MenuLabelFace>)>();
    let faces: Vec<_> = parts
        .iter(world)
        .filter(|(part, ..)| matches!(part, RowPart::Label | RowPart::Note))
        .map(|(part, upright, oblique)| (matches!(part, RowPart::Note), upright, oblique))
        .collect();
    assert!(faces.contains(&(false, true, false)), "{faces:?}");
    assert!(faces.contains(&(true, false, true)), "{faces:?}");
}

#[test]
fn a_list_that_turns_tagged_and_back_moves_its_note_face() {
    let (mut app, list) = app(MenuList::default());
    let note_faces = |app: &mut App| {
        let world = app.world_mut();
        let mut parts = world.query::<(&RowPart, &TextFont, Has<MenuLabelFace>)>();
        parts
            .iter(world)
            .filter(|(part, ..)| matches!(part, RowPart::Note))
            .map(|(_, font, oblique)| (font.font_size, oblique))
            .collect::<Vec<_>>()
    };
    for (role, oblique) in [(RowText::Tagged, true), (RowText::Menu, false)] {
        app.world_mut().entity_mut(list).insert(role);
        app.update();
        let size = bevy::text::FontSize::from(role.note_size());
        assert_eq!(note_faces(&mut app), [(size, oblique); 4], "{role:?}");
    }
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
    assert_eq!(shown[0].color, theme::LIST_TEXT);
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
    assert_eq!(shown(app.world(), list)[1].color, theme::LIST_TEXT);
    app.world_mut()
        .entity_mut(list)
        .insert(CursorRow::Tinted(theme::CURSOR_ROW_TEXT));
    app.update();
    assert_eq!(bars(&app, list), [false, false]);
    let shown_rows = shown(app.world(), list);
    assert_eq!(shown_rows[1].color, theme::CURSOR_ROW_TEXT);
    assert_eq!(shown_rows[0].color, theme::LIST_TEXT);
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
            (" plain".to_string(), theme::LIST_TEXT),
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

#[test]
fn the_cursor_row_state_follows_the_drawn_list_that_takes_input() {
    let list = |enabled: bool, focused: bool| MenuList {
        rows: vec![
            MenuListRow::new("One"),
            MenuListRow {
                enabled,
                ..MenuListRow::new("Two")
            },
        ],
        cursor: Some(1),
        focused,
        ..Default::default()
    };
    let state = |lists: Vec<(MenuList, Vec2)>| {
        let mut app = App::new();
        app.init_resource::<MenuCursorRow>()
            .add_systems(Update, note_cursor_row);
        for (list, size) in lists {
            app.world_mut().spawn((
                list,
                ComputedNode {
                    size,
                    ..Default::default()
                },
                InheritedVisibility::VISIBLE,
            ));
        }
        app.update();
        app.world().resource::<MenuCursorRow>().0
    };
    let (open, dim) = (Some(CursorRowState::Open), Some(CursorRowState::Dim));
    assert_eq!(state(vec![(list(true, true), Vec2::ONE)]), open);
    assert_eq!(state(vec![(list(false, true), Vec2::ONE)]), dim);
    let parent = (list(false, false), Vec2::ONE);
    assert_eq!(state(vec![(list(true, true), Vec2::ONE), parent]), open);
    let hidden = (list(false, true), Vec2::ZERO);
    assert_eq!(state(vec![(list(true, true), Vec2::ONE), hidden]), open);
    let rival = (list(false, true), Vec2::ONE);
    assert_eq!(state(vec![(list(true, true), Vec2::ONE), rival]), None);
    assert_eq!(state(Vec::new()), None);
}

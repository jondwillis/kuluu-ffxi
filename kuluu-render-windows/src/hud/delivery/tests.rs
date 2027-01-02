use super::*;
use kuluu_snapshot::DeliverySlot;

/// The item list and the count control take the help bar from the Send box.
#[test]
fn the_item_pick_and_the_count_control_have_their_own_titles() {
    let d = DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        slots: vec![None; GRID_SLOTS],
        ..Default::default()
    };
    let mut screen = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(0),
        ..Default::default()
    };
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(("Items", "Select an item."))
    );
    screen.selector = Some(SpinnerBinding {
        spinner: DigitSpinner::item(12),
        target: SpinnerTarget::ItemQty {
            inv_slot: 1,
            out_slot: 0,
        },
    });
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(("No. of Items", "Set the number of items."))
    );
}

/// A parcel is staged, yet the grid's OK and Cancel and the item list name
/// no state.
#[test]
fn the_grid_buttons_and_the_item_list_read_a_bare_recipient() {
    let mut d = status_of(None, RecipientStatus::Unset);
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        ..Default::default()
    });
    for focus in [
        DeliveryFocus::SendOk,
        DeliveryFocus::GridCancel,
        DeliveryFocus::InvRow(0),
    ] {
        let screen = DeliveryScreenState {
            focus,
            pick_slot: Some(1),
            ..Default::default()
        };
        assert_eq!(recipient_label(&d, &screen), "Recipient");
    }
}

#[test]
fn the_send_box_names_its_observed_help_text() {
    let outgoing = DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        slots: vec![None; GRID_SLOTS],
        ..Default::default()
    };
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    assert_eq!(
        help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
        Some("Deliveries")
    );
    screen.focus = DeliveryFocus::Slot(4);
    assert_eq!(
        help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
        Some("Cancel Delivery")
    );
    for focus in [DeliveryFocus::SendOk, DeliveryFocus::GridCancel] {
        screen.focus = focus;
        assert_eq!(
            help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
            Some("Cancel Delivery")
        );
    }
    for focus in [DeliveryFocus::RecipientOk, DeliveryFocus::Exit] {
        screen.focus = focus;
        assert_eq!(
            help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
            Some("Deliveries")
        );
    }
    // An empty slot with a confirmed recipient keeps the window's help.
    let named = DeliveryBoxState {
        recipient_status: RecipientStatus::Ok {
            same_account: false,
        },
        ..outgoing.clone()
    };
    screen.focus = DeliveryFocus::Slot(0);
    assert_eq!(
        help_bar_content(&screen, Some(&named)),
        Some(SEND_HELP),
        "not Cancel Delivery"
    );
    // Every other stop keeps it too once the recipient is confirmed.
    for focus in [
        DeliveryFocus::SendOk,
        DeliveryFocus::Recipient,
        DeliveryFocus::RecipientOk,
    ] {
        screen.focus = focus;
        assert_eq!(help_bar_content(&screen, Some(&named)), Some(SEND_HELP));
    }
    let mut staged = named.clone();
    staged.slots[0] = Some(DeliverySlot::default());
    screen.focus = DeliveryFocus::Slot(0);
    assert_eq!(
        help_bar_content(&screen, Some(&staged)),
        Some(SEND_HELP),
        "a filled slot keeps the title"
    );
    let unnamed = DeliveryBoxState {
        recipient_status: RecipientStatus::Unset,
        ..staged
    };
    assert_eq!(help_bar_content(&screen, Some(&unnamed)), None);
    let incoming = DeliveryBoxState {
        box_no: DeliveryBoxNo::Incoming,
        ..outgoing.clone()
    };
    screen.focus = DeliveryFocus::Slot(0);
    assert_eq!(
        help_bar_content(&screen, Some(&incoming)),
        Some(("Delivery Box", "Select an item from the delivery box."))
    );
    assert_eq!(help_bar_content(&screen, None), None);
}

#[test]
fn receive_filled_slot_keeps_title_and_take_has_its_own_help() {
    let mut d = status_of(None, RecipientStatus::Unset);
    d.box_no = DeliveryBoxNo::Incoming;
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: ffxi_proto::map::GIL_ITEM_NO,
        quantity: 6,
        counterpart: Some("AH-Jeuno".into()),
        ..Default::default()
    });
    let mut screen = DeliveryScreenState {
        focus: DeliveryFocus::Slot(0),
        ..Default::default()
    };
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(("Delivery Box", "Select an item from the delivery box."))
    );
    screen.focus = DeliveryFocus::TakeBtn;
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(("Delivery Box", "Take item out of delivery box."))
    );
}

#[test]
fn receive_sender_is_a_label_with_a_yellow_name_below() {
    let mut d = status_of(None, RecipientStatus::Unset);
    d.box_no = DeliveryBoxNo::Incoming;
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        counterpart: Some("AH-Jeuno".into()),
        ..Default::default()
    });
    let screen = DeliveryScreenState {
        focus: DeliveryFocus::Slot(0),
        ..Default::default()
    };
    let value = |role, screen: &DeliveryScreenState| {
        text_value(role, &d, screen, false, 0, false, &[], 0, "", &[])
    };
    assert_eq!(
        value(Role::RecipientLabel, &screen),
        ("Sender:".to_string(), theme::LIST_TEXT, true)
    );
    assert_eq!(
        value(Role::SenderLine, &screen),
        ("AH-Jeuno".to_string(), SENDER_NAME, true)
    );
    let empty = DeliveryScreenState {
        focus: DeliveryFocus::Slot(1),
        ..Default::default()
    };
    assert!(!value(Role::RecipientLabel, &empty).2);
    assert!(!value(Role::SenderLine, &empty).2);
}

#[test]
fn the_recipient_label_names_the_state_of_the_parcel_under_the_grid_cursor() {
    use ffxi_proto::map::pbx::stat;
    let mut d = status_of(None, RecipientStatus::Unset);
    d.slots = vec![None; GRID_SLOTS];
    for (i, s) in [stat::SENT, stat::CANCELED].into_iter().enumerate() {
        d.slots[i] = Some(DeliverySlot {
            item_no: ffxi_proto::map::GIL_ITEM_NO,
            quantity: 3,
            stat: s,
            ..Default::default()
        });
    }
    let at = |focus, last_out_slot, resting_send_ok| {
        recipient_label(
            &d,
            &DeliveryScreenState {
                focus,
                last_out_slot,
                resting_send_ok,
                out_slot_visited: true,
                ..Default::default()
            },
        )
    };
    assert_eq!(at(DeliveryFocus::Slot(1), 0, false), "Recipient (canceled)");
    assert_eq!(at(DeliveryFocus::Recipient, 0, false), "Recipient (sent)");
    assert_eq!(at(DeliveryFocus::Recipient, 1, true), "Recipient");
    assert_eq!(at(DeliveryFocus::Slot(2), 1, false), "Recipient");
    d.slots[2] = Some(DeliverySlot {
        item_no: 4096,
        quantity: 1,
        stat: stat::STAGED,
        ..Default::default()
    });
    let visited = DeliveryScreenState {
        out_slot_visited: true,
        ..Default::default()
    };
    assert_eq!(recipient_label(&d, &visited), "Recipient (sent)");
}

#[test]
fn a_reopened_window_takes_no_state_from_a_parcel_the_cursor_never_reached() {
    use ffxi_proto::map::pbx::stat;
    let mut d = status_of(None, RecipientStatus::Unset);
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        stat: stat::CANCELED,
        ..Default::default()
    });
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    assert_eq!(recipient_label(&d, &screen), "Recipient");
    screen.focus = DeliveryFocus::Slot(0);
    assert_eq!(recipient_label(&d, &screen), "Recipient (canceled)");
    screen.leave_send_grid();
    assert_eq!(recipient_label(&d, &screen), "Recipient (canceled)");
    screen.open(DeliveryBoxNo::Outgoing);
    assert_eq!(recipient_label(&d, &screen), "Recipient");
}

/// The reference draws a 1 on a single A Egg in the box.
#[test]
fn a_box_cell_counts_a_single_item_that_stacks() {
    const FIRE_CRYSTAL: u16 = 4096;
    const UNSTACKED: u16 = 7;
    let cell = |item_no, quantity| {
        let d = DeliveryBoxState {
            slots: vec![Some(DeliverySlot {
                item_no,
                quantity,
                ..Default::default()
            })],
            ..Default::default()
        };
        let screen = DeliveryScreenState::default();
        let role = Role::CellQty(0);
        text_value(role, &d, &screen, false, 0, false, &[], 0, "", &[]).0
    };
    assert_eq!(cell(FIRE_CRYSTAL, 1), "1");
    assert_eq!(cell(FIRE_CRYSTAL, 12), "12");
    assert_eq!(cell(UNSTACKED, 1), "");
    assert_eq!(cell(GIL_ITEM_NO, 500), "");
}

#[test]
fn only_the_gil_amount_carries_the_price_set_help() {
    let d = DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        slots: vec![None; GRID_SLOTS],
        ..Default::default()
    };
    let gil = DeliveryScreenState {
        selector: begin_gil_stage(6082, Some(0)),
        ..Default::default()
    };
    assert_eq!(help_bar_content(&gil, Some(&d)), Some(PRICE_SET_HELP));
}

#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct EnterGame;

fn delivery_app() -> App {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.init_resource::<ItemDatRoot>();
    app.init_resource::<ItemIconCache>();
    app.init_resource::<SceneState>();
    app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();
    app.init_resource::<Time>();
    app.init_schedule(EnterGame);
    app.add_plugins(DeliveryPresentationPlugin::new(EnterGame));
    app
}

/// The plugin alone, with its required providers, spawns one window on
/// its schedule and keeps it out of the layout while no box is open.
#[test]
fn the_plugin_spawns_one_closed_window_on_its_schedule() {
    let mut app = delivery_app();
    app.update();
    let roots = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Node, With<DeliveryScreenRoot>>();
        q.iter(world).map(|node| node.display).collect::<Vec<_>>()
    };
    assert!(roots(&mut app).is_empty());
    app.world_mut().run_schedule(EnterGame);
    app.update();
    assert_eq!(roots(&mut app), [Display::None]);
}

#[test]
fn the_sender_block_takes_the_list_face_with_an_indented_name() {
    use crate::hud::typography::ProportionalFace;
    let mut app = delivery_app();
    app.world_mut().run_schedule(EnterGame);
    let world = app.world_mut();
    let mut rows = world.query_filtered::<(&DeliveryText, &Node), With<ProportionalFace>>();
    let indents: Vec<(bool, Val)> = rows
        .iter(world)
        .filter(|(tag, _)| matches!(tag.0, Role::RecipientLabel | Role::SenderLine))
        .map(|(tag, node)| (matches!(tag.0, Role::SenderLine), node.padding.left))
        .collect();
    assert_eq!(indents.len(), 2);
    assert!(indents.contains(&(false, pt(LABEL_INDENT_PT))));
    assert!(indents.contains(&(true, pt(SENDER_INDENT_PT))));
    let mut rows = world.query::<(&DeliveryText, &Node)>();
    for (tag, node) in rows.iter(world) {
        match tag.0 {
            Role::RecipientLabel => assert_eq!(node.padding.top, pt(LABEL_TOP_PT)),
            Role::SenderLine => assert_eq!(node.margin.top, pt(SENDER_LEAD_PT)),
            _ => {}
        }
    }
}

#[test]
fn a_ready_button_only_hides_its_own_fallback_caption() {
    let mut app = delivery_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .delivery_box = Some(DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        slots: vec![None; GRID_SLOTS],
        ..default()
    });
    app.world_mut().run_schedule(EnterGame);
    let world = app.world_mut();
    let mut layers = world.query::<(Entity, &MenuCellArt)>();
    let exit = layers
        .iter(world)
        .find_map(|(entity, art)| (*art == MenuCellArt::Exit).then_some(entity))
        .unwrap();
    world.entity_mut(exit).remove::<MenuCellArt>();
    app.update();
    app.update();
    let world = app.world_mut();
    let mut labels = world.query::<(&DeliveryText, &Node)>();
    let mut caption = |id| {
        labels
            .iter(world)
            .find_map(|(role, node)| (role.0 == Role::Button(id)).then_some(node.display))
            .unwrap()
    };
    assert_eq!(caption(BtnId::Send), Display::None);
    assert_eq!(caption(BtnId::Cancel), Display::None);
    assert_eq!(caption(BtnId::RecipientOk), Display::None);
    assert_eq!(caption(BtnId::Exit), Display::Flex);
}

/// The send window covers the compass and clock like the shop does.
#[test]
fn the_window_root_covers_the_compass_and_clock() {
    let mut app = delivery_app();
    app.world_mut().run_schedule(EnterGame);
    let world = app.world_mut();
    let mut q = world.query_filtered::<(), (
        With<DeliveryScreenRoot>,
        With<crate::hud::item_screen::CoversCompassClock>,
    )>();
    assert_eq!(q.iter(world).count(), 1);
}

/// The picker the player actually sees: spawn the panel, open a stack
/// quantity on it, run the real update system, and read the drawn row back
/// off the entities. Covers the spawn/marker/update wiring that a direct
/// `slot_style` call cannot.
#[test]
fn the_spawned_panel_draws_the_shared_count_control() {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.init_resource::<ItemDatRoot>();
    app.init_resource::<ItemIconCache>();
    app.init_resource::<DeliveryInventory>();
    app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();

    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    screen.selector = Some(SpinnerBinding {
        spinner: DigitSpinner::item(12),
        target: SpinnerTarget::ItemQty {
            inv_slot: 1,
            out_slot: 0,
        },
    });
    app.insert_resource(screen);
    app.insert_resource(SceneState {
        snapshot: SceneSnapshot {
            delivery_box: Some(DeliveryBoxState {
                box_no: DeliveryBoxNo::Outgoing,
                slots: vec![None; GRID_SLOTS],
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    });

    app.add_systems(Startup, spawn_delivery_screen);
    app.add_systems(Update, update_delivery_screen);
    app.update();

    let world = app.world_mut();
    let mut q = world.query::<(&DeliveryText, &Text)>();
    let part = |want| {
        q.iter(world)
            .find_map(|(tag, text)| (tag.0 == Role::Count(want)).then(|| text.0.clone()))
            .expect("the count control draws every part")
    };
    let row: String = [
        StackCountPart::All,
        StackCountPart::Value,
        StackCountPart::Max,
        StackCountPart::One,
    ]
    .into_iter()
    .map(part)
    .collect();
    assert_eq!(row, "All1/ 121");
}

/// The value field has one width at the floor and at the maximum, and the
/// count row fits the box over Current Gil.
#[test]
fn the_count_row_fits_its_box_and_the_value_field_keeps_one_width() {
    use crate::hud::style::space;
    use crate::hud::typography::MenuLabelFace;
    use bevy::text::FontSize;
    use bevy::text::LetterSpacing;
    use kuluu_render_ui::ui_font::{menu_text_width_px, text_width_px};

    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.init_resource::<ItemDatRoot>();
    app.init_resource::<ItemIconCache>();
    app.init_resource::<DeliveryInventory>();
    app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    screen.selector = Some(SpinnerBinding {
        spinner: DigitSpinner::item(999),
        target: SpinnerTarget::ItemQty {
            inv_slot: 1,
            out_slot: 0,
        },
    });
    app.insert_resource(screen);
    app.insert_resource(SceneState {
        snapshot: SceneSnapshot {
            delivery_box: Some(DeliveryBoxState {
                box_no: DeliveryBoxNo::Outgoing,
                slots: vec![None; GRID_SLOTS],
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    });
    app.add_systems(Startup, spawn_delivery_screen);
    app.add_systems(Update, update_delivery_screen);

    let text_entity = |app: &mut App, part| {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &DeliveryText)>();
        q.iter(world)
            .find_map(|(entity, tag)| (tag.0 == Role::Count(part)).then_some(entity))
            .expect("the count control draws every part")
    };
    let mut widths = Vec::new();
    for value in [1, 999] {
        app.world_mut()
            .resource_mut::<DeliveryScreenState>()
            .selector
            .as_mut()
            .unwrap()
            .spinner
            .value = value;
        app.update();
        let value_text = text_entity(&mut app, StackCountPart::Value);
        let all = text_entity(&mut app, StackCountPart::All);
        let world = app.world();
        assert_eq!(world.get::<Text>(value_text).unwrap().0, value.to_string());
        let field = world.get::<ChildOf>(value_text).unwrap().parent();
        let field_width = world.get::<Node>(field).unwrap().width;
        widths.push(field_width);

        let width_of = |entity: Entity| {
            let text = &world.get::<Text>(entity).unwrap().0;
            let px = match world.get::<TextFont>(entity).unwrap().font_size {
                FontSize::Px(px) => px,
                FontSize::Rem(rem) => rem * style::ROOT_SIZE,
                _ => panic!("count text is sized in points"),
            };
            if world.get::<MenuLabelFace>(entity).is_none() {
                return text_width_px(text, px);
            }
            let tracking = match world.get::<LetterSpacing>(entity) {
                Some(&LetterSpacing::Px(step)) => step * text.chars().count() as f32,
                _ => 0.0,
            };
            menu_text_width_px(text, px) + tracking
        };
        let row = world.get::<ChildOf>(all).unwrap().parent();
        let children = world.get::<Children>(row).unwrap();
        let field_points = space::MARGIN.pt() * 1.5;
        assert_eq!(field_width, pt(field_points));
        assert!(width_of(value_text) + space::GUTTER.pt() <= field_points);
        let gap = space::GUTTER.times(1.25);
        assert_eq!(world.get::<Node>(row).unwrap().column_gap, gap.val());
        let row_width: f32 = children
            .iter()
            .map(|child| {
                if world.get::<Text>(child).is_some() {
                    width_of(child)
                } else {
                    // The shape in an arrow's button carries its width; the value column takes
                    // the field's.
                    let shape = world.get::<Children>(child).unwrap()[0];
                    let width = world.get::<Node>(shape).unwrap().width;
                    style::points_of(width).unwrap_or(field_points)
                }
            })
            .sum::<f32>()
            + gap.pt() * (children.len() - 1) as f32;

        let lines = world.get::<ChildOf>(row).unwrap().parent();
        let cover = world.get::<ChildOf>(lines).unwrap().parent();
        let cover = world.get::<Node>(cover).unwrap();
        assert_eq!(cover.padding.left, space::GUTTER.val());
        assert_eq!(cover.padding.right, space::GUTTER.val());
        let border = 1.0;
        let inner =
            crate::hud::exchange_panes::GIL_PANE_SIZE.0 - 2.0 * (border + space::GUTTER.pt());
        assert!(row_width <= inner, "{row_width} > {inner}");
    }
    assert_eq!(widths[0], widths[1]);
}

/// Until the menu art loads, cells and the recipient field keep a flat
/// edge, and focus marks the field.
#[test]
fn flat_cells_mark_focus_until_their_art_loads() {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.init_resource::<ItemDatRoot>();
    app.init_resource::<ItemIconCache>();
    app.init_resource::<DeliveryInventory>();
    app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    screen.focus = DeliveryFocus::Slot(0);
    app.insert_resource(screen);
    app.insert_resource(SceneState {
        snapshot: SceneSnapshot {
            delivery_box: Some(DeliveryBoxState {
                box_no: DeliveryBoxNo::Outgoing,
                slots: vec![None; GRID_SLOTS],
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    });
    app.add_systems(Startup, spawn_delivery_screen);
    app.add_systems(
        Update,
        (
            update_delivery_screen,
            fill_recipient_field,
            crate::hud::menu_cell_art::paint_bare_cells,
        )
            .chain(),
    );
    app.update();

    let world = app.world_mut();
    let mut cells =
        world.query_filtered::<&DeliveryFrame, With<crate::hud::menu_cell_art::BareCell>>();
    let grid = cells
        .iter(world)
        .filter(|frame| matches!(frame.0, FrameId::Cell(_)))
        .count();
    assert_eq!(grid, GRID_SLOTS);

    let edge = |app: &mut App, want: fn(FrameId) -> bool| {
        let world = app.world_mut();
        let mut q = world.query::<(&DeliveryFrame, &BorderColor, &MenuCellFocus)>();
        q.iter(world)
            .find(|(f, ..)| want(f.0))
            .map(|(_, b, focus)| (b.left, focus.0))
            .unwrap()
    };
    let field_edge = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query::<(&DeliveryFrame, &BorderColor)>();
        q.iter(world)
            .find(|(f, _)| matches!(f.0, FrameId::RecipientField))
            .map(|(_, b)| b.left)
            .unwrap()
    };
    let field_fill = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query::<(&DeliveryFrame, &BackgroundColor)>();
        q.iter(world)
            .find(|(f, _)| f.0 == FrameId::RecipientField)
            .map(|(_, fill)| fill.0)
            .unwrap()
    };
    assert_eq!(field_edge(&mut app), theme::CELL_EDGE);
    assert_eq!(field_fill(&mut app), RECIPIENT_FIELD_IDLE_BG);
    assert_eq!(
        edge(&mut app, |id| matches!(id, FrameId::Cell(0))),
        (theme::CURSOR, true)
    );
    assert_eq!(
        edge(&mut app, |id| matches!(id, FrameId::Cell(1))),
        (theme::CELL_EDGE, false)
    );

    app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Recipient;
    app.update();
    assert_eq!(field_edge(&mut app), theme::CURSOR);
    assert_eq!(field_fill(&mut app), RECIPIENT_FIELD_BG);
    // The grid keeps its tint on the remembered slot.
    assert_eq!(
        edge(&mut app, |id| matches!(id, FrameId::Cell(0))),
        (theme::CURSOR, true)
    );
    assert_eq!(
        edge(&mut app, |id| matches!(id, FrameId::Cell(1))),
        (theme::CELL_EDGE, false)
    );
}

#[test]
fn the_parcel_actions_keep_the_chosen_slot_lit() {
    let mut app = delivery_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .delivery_box = Some(DeliveryBoxState {
        box_no: DeliveryBoxNo::Incoming,
        slots: vec![None; GRID_SLOTS],
        ..Default::default()
    });
    app.world_mut().run_schedule(EnterGame);
    app.update();

    let lit_cells = |app: &mut App, focus: DeliveryFocus| {
        let mut screen = app.world_mut().resource_mut::<DeliveryScreenState>();
        screen.last_in_slot = 2;
        screen.focus = focus;
        app.world_mut()
            .run_system_cached(update_delivery_screen)
            .unwrap();
        let world = app.world_mut();
        let mut frames = world.query::<(&DeliveryFrame, &MenuCellFocus)>();
        frames
            .iter(world)
            .filter(|(frame, focus)| matches!(frame.0, FrameId::Cell(_)) && focus.0)
            .map(|(frame, _)| frame.0)
            .collect::<Vec<_>>()
    };
    for button in [
        DeliveryFocus::TakeBtn,
        DeliveryFocus::DropBtn,
        DeliveryFocus::RejectBtn,
    ] {
        assert_eq!(
            lit_cells(&mut app, button),
            [FrameId::Cell(2)],
            "{button:?}"
        );
    }
    // The actions close back onto the grid, where only the cursor cell is lit.
    assert_eq!(
        lit_cells(&mut app, DeliveryFocus::Slot(5)),
        [FrameId::Cell(5)]
    );
}

/// The cursor's pointer follows focus, and the resting slot has none.
#[test]
fn the_pointer_kind_follows_the_focused_control() {
    let at = |id, focus| cursor_for(id, focus, false);
    assert_eq!(
        at(FrameId::RecipientField, DeliveryFocus::Recipient),
        MenuCellCursor::Side
    );
    assert_eq!(
        at(FrameId::Cell(0), DeliveryFocus::Recipient),
        MenuCellCursor::Hidden
    );
    assert_eq!(
        at(FrameId::Cell(4), DeliveryFocus::Slot(4)),
        MenuCellCursor::Framed
    );
    assert_eq!(
        at(FrameId::Button(BtnId::Send), DeliveryFocus::SendOk),
        MenuCellCursor::Framed
    );
    assert_eq!(
        at(
            FrameId::Button(BtnId::RecipientOk),
            DeliveryFocus::RecipientOk
        ),
        MenuCellCursor::Side
    );
    assert_eq!(
        at(FrameId::Button(BtnId::Drop), DeliveryFocus::TakeBtn),
        MenuCellCursor::Hidden
    );
    assert_eq!(
        at(FrameId::Button(BtnId::Drop), DeliveryFocus::DropBtn),
        MenuCellCursor::Side
    );
    assert_eq!(
        cursor_for(FrameId::Cell(4), DeliveryFocus::Slot(4), true),
        MenuCellCursor::Hidden
    );
}

/// The Send box shows the grid's OK and Cancel and the Recipient pane's
/// OK and Exit; the Receive box shows Take, Drop and Return.
#[test]
fn each_box_shows_its_own_buttons() {
    let shown = |outgoing: bool| {
        [
            BtnId::Send,
            BtnId::Cancel,
            BtnId::RecipientOk,
            BtnId::Exit,
            BtnId::Take,
            BtnId::Drop,
            BtnId::Reject,
        ]
        .into_iter()
        .filter(|id| {
            frame_state(
                FrameId::Button(*id),
                outgoing,
                DeliveryFocus::Slot(0),
                false,
                None,
            )
            .0
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(
        shown(true),
        [BtnId::Send, BtnId::Cancel, BtnId::RecipientOk, BtnId::Exit]
    );
    assert_eq!(shown(false), [BtnId::Take, BtnId::Drop, BtnId::Reject]);
}

/// A gil amount takes the item card's place in the detail strip and draws
/// the Price Set control; the stack quantity box stays hidden.
#[test]
fn a_gil_amount_draws_price_set_in_the_detail_strip() {
    let mut app = App::new();
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.init_asset::<Image>();
    app.init_resource::<ItemDatRoot>();
    app.init_resource::<ItemIconCache>();
    app.init_resource::<DeliveryInventory>();
    app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();

    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    let mut spinner = DigitSpinner::price_set(17_488);
    for _ in 0..3 {
        spinner.left();
    }
    for _ in 0..7 {
        spinner.up();
    }
    screen.selector = Some(SpinnerBinding {
        spinner,
        target: SpinnerTarget::Gil { out_slot: 0 },
    });
    app.insert_resource(screen);
    app.insert_resource(SceneState {
        snapshot: SceneSnapshot {
            delivery_box: Some(DeliveryBoxState {
                box_no: DeliveryBoxNo::Outgoing,
                slots: vec![None; GRID_SLOTS],
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    });

    app.add_systems(Startup, spawn_delivery_screen);
    app.add_systems(Update, (update_delivery_screen, update_price_panel).chain());
    app.update();

    let drawn: String = app
        .world_mut()
        .query::<(&DeliveryText, &Text, &Node)>()
        .iter(app.world())
        .filter(|(tag, _, node)| matches!(tag.0, Role::Price(_)) && node.display != Display::None)
        .map(|(_, text, _)| text.0.clone())
        .collect();
    assert!(
        drawn.contains("7,000") && drawn.contains("/17,488"),
        "{drawn}"
    );
    let world = app.world_mut();
    let panel = world
        .query_filtered::<&Node, With<DeliveryPricePanel>>()
        .single(world)
        .unwrap()
        .display;
    let card = world
        .query_filtered::<&Node, With<DeliveryDetailCard>>()
        .single(world)
        .unwrap()
        .display;
    assert_eq!((panel, card), (Display::Flex, Display::None));
}

fn ctx_out(inv_len: usize, recipient_ok: bool) -> DeliveryCtx {
    DeliveryCtx {
        box_no: DeliveryBoxNo::Outgoing,
        inv_len,
        recipient_ok,
    }
}

fn ctx_in() -> DeliveryCtx {
    DeliveryCtx {
        box_no: DeliveryBoxNo::Incoming,
        inv_len: 0,
        recipient_ok: false,
    }
}

fn button_text(id: BtnId, button_art: bool) -> (String, bool) {
    let state = DeliveryBoxState {
        box_no: DeliveryBoxNo::Incoming,
        slots: vec![None; ffxi_proto::map::pbx::SLOT_COUNT],
        ..Default::default()
    };
    let (text, _, visible) = text_value(
        Role::Button(id),
        &state,
        &DeliveryScreenState::default(),
        false,
        0,
        button_art,
        &[],
        0,
        "",
        &[],
    );
    (text, visible)
}

/// A flat button draws its caption; loaded button art carries its own.
#[test]
fn flat_buttons_show_their_captions() {
    assert_eq!(button_text(BtnId::Take, false), ("Take".to_string(), true));
    assert_eq!(
        button_text(BtnId::Reject, false),
        ("Return".to_string(), true)
    );
    assert_eq!(button_text(BtnId::Send, false), ("OK".to_string(), true));
    assert_eq!(button_text(BtnId::Exit, false), ("Exit".to_string(), true));
    assert!(!button_text(BtnId::Take, true).1);
}

#[test]
fn grid_nav_within_4x2() {
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::Slot(0),
        ..Default::default()
    };
    let ctx = ctx_out(5, true);
    focus_right(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(1));
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(5));
    focus_left(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(4));
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(0));
}

/// The Recipient pane's edges in `stringdl`, and Up into the grid at
/// slot 5.
#[test]
fn the_recipient_pane_walks_its_buttons_and_enters_the_grid_at_slot_five() {
    let ctx = ctx_out(0, false);
    let mut s = DeliveryScreenState::default();
    s.open(DeliveryBoxNo::Outgoing);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::RecipientOk);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::RecipientOk);
    focus_right(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Exit);
    focus_right(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Exit);
    focus_left(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::RecipientOk);
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Recipient);
    s.last_out_slot = 6;
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(4));
}

/// The Send grid's edges with no recipient: rows stop at the top and bottom, the last column
/// reaches OK or Cancel, and the gil field takes no cursor.
#[test]
fn the_send_grid_reaches_ok_and_cancel_and_stops_at_its_rows() {
    let ctx = ctx_out(0, false);
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::Slot(4),
        ..Default::default()
    };
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(4));
    focus_up(&mut s, &ctx);
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(0));
    for _ in 0..4 {
        focus_right(&mut s, &ctx);
    }
    assert_eq!(s.focus, DeliveryFocus::SendOk);
    focus_right(&mut s, &ctx);
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::SendOk);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::GridCancel);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::GridCancel);
    focus_left(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(7));
    focus_right(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::GridCancel);
    focus_up(&mut s, &ctx);
    focus_left(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Slot(3));
}

/// With a confirmed recipient the gil field sits above the top row and
/// OK, and steps down to OK, as `delivery` defines.
#[test]
fn a_confirmed_recipient_opens_the_gil_field() {
    let ctx = ctx_out(0, true);
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::Slot(2),
        ..Default::default()
    };
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Gil);
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Gil);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::SendOk);
    focus_up(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::Gil);
}

/// Retail activates the item list from Enter on an empty slot, not as a
/// sibling region of the grid (untracked note
/// 2026-07-17-moghouse-menu.md "Send flow" step 3).
/// The note is untracked, so this is an unverified lead.
#[test]
fn arrows_never_cross_between_the_grid_and_the_item_list() {
    let ctx = ctx_out(20, true);
    for start in [
        DeliveryFocus::Slot(3),
        DeliveryFocus::Slot(7),
        DeliveryFocus::Recipient,
        DeliveryFocus::Gil,
    ] {
        for step in [focus_left, focus_right, focus_up, focus_down] {
            let mut s = DeliveryScreenState {
                focus: start,
                ..Default::default()
            };
            step(&mut s, &ctx);
            assert!(
                !matches!(s.focus, DeliveryFocus::InvRow(_)),
                "{start:?} reached the item list with an arrow key"
            );
        }
    }

    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(4),
        pick_slot: Some(2),
        ..Default::default()
    };
    for step in [focus_left, focus_right, focus_up, focus_down] {
        step(&mut s, &ctx);
        assert!(
            matches!(s.focus, DeliveryFocus::InvRow(_)),
            "an arrow key left the item list"
        );
    }
}

/// Enter on an empty slot carries that slot into the list, and Esc takes
/// the cursor back to it.
#[test]
fn the_item_list_remembers_the_slot_it_was_entered_from() {
    let mut s = DeliveryScreenState::default();
    s.open(DeliveryBoxNo::Outgoing);
    assert_eq!(
        s.focus,
        DeliveryFocus::Recipient,
        "retail opens on the name"
    );

    s.enter_item_list(5, 20);
    assert_eq!(s.focus, DeliveryFocus::InvRow(0));
    assert_eq!(s.pick_slot, Some(5));

    focus_down(&mut s, &ctx_out(20, true));
    s.leave_item_list();
    assert_eq!(s.focus, DeliveryFocus::Slot(5));
    assert_eq!(s.pick_slot, None);
    assert_eq!(s.last_inv_row, 1, "the row it was left on is remembered");
}

/// The Receive panel opens on the grid, where the parcel is.
#[test]
fn the_receive_panel_opens_on_the_grid() {
    let mut s = DeliveryScreenState::default();
    s.open(DeliveryBoxNo::Incoming);
    assert_eq!(s.focus, DeliveryFocus::Slot(0));
    assert_eq!(s.box_no, Some(DeliveryBoxNo::Incoming));
}

#[test]
fn inventory_scroll_clamps_to_len() {
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(0),
        ..Default::default()
    };
    let ctx = ctx_out(2, true);
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::InvRow(1));
    focus_down(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::InvRow(1), "clamps at last row");
}

/// Left/Right page the list the way every other reference item window (docs/items-window-observations.md) does.
#[test]
fn left_right_page_the_item_list() {
    let total = LIST_ROWS * 3;
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(0),
        ..Default::default()
    };
    let ctx = ctx_out(total, true);
    focus_right(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::InvRow(LIST_ROWS));
    assert_eq!(s.viewport.start, LIST_ROWS);
    focus_left(&mut s, &ctx);
    assert_eq!(s.focus, DeliveryFocus::InvRow(0));
    assert_eq!(s.viewport.start, 0);
}

/// Staging the last row leaves no cursor pointing past the shrunken list.
#[test]
fn a_shrinking_list_pulls_the_cursor_back() {
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(9),
        pick_slot: Some(1),
        last_inv_row: 9,
        ..Default::default()
    };
    s.reclamp(5);
    assert_eq!(s.focus, DeliveryFocus::InvRow(4));
    s.reclamp(0);
    assert_eq!(
        s.focus,
        DeliveryFocus::Slot(1),
        "an empty list is not a list"
    );
}

/// The Receive buttons: Right steps Take, Drop, Return and wraps, with
/// no Exit among them; Left steps back; Up and Down stay on every button.
/// Escape leaves the buttons.
#[test]
fn receive_buttons_wrap_and_keep_the_cursor_on_up_and_down() {
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::TakeBtn,
        last_in_slot: 3,
        ..Default::default()
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        focus_up(&mut s, &ctx_in());
        focus_down(&mut s, &ctx_in());
        seen.push(s.focus);
        focus_right(&mut s, &ctx_in());
    }
    assert_eq!(
        seen,
        [
            DeliveryFocus::TakeBtn,
            DeliveryFocus::DropBtn,
            DeliveryFocus::RejectBtn
        ]
    );
    assert_eq!(s.focus, DeliveryFocus::TakeBtn, "Right wraps to Take");
    focus_left(&mut s, &ctx_in());
    assert_eq!(s.focus, DeliveryFocus::RejectBtn);
    focus_left(&mut s, &ctx_in());
    assert_eq!(s.focus, DeliveryFocus::DropBtn);
    s.leave_parcel_actions();
    assert_eq!(s.focus, DeliveryFocus::Slot(3));
}

/// Each Receive focus target has its help; the Return question blanks the
/// bar without hiding it.
#[test]
fn every_receive_focus_has_its_help() {
    let mut d = status_of(None, RecipientStatus::Unset);
    d.box_no = DeliveryBoxNo::Incoming;
    d.slots = vec![None; GRID_SLOTS];
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Incoming);
    let mut help = |focus| {
        screen.focus = focus;
        help_bar_content(&screen, Some(&d))
    };
    assert_eq!(
        help(DeliveryFocus::DropBtn),
        Some(("Delivery Box", "Dispose of item from delivery box."))
    );
    assert_eq!(
        help(DeliveryFocus::RejectBtn),
        Some(("Delivery Box", "Return item to sender."))
    );
    for slot in 0..GRID_SLOTS {
        assert_eq!(
            help(DeliveryFocus::Slot(slot)).map(|(title, _)| title),
            Some("Delivery Box")
        );
    }
    screen.focus = DeliveryFocus::RejectBtn;
    screen.ask_return();
    assert_eq!(
        screen.parcel_prompt,
        Some(ParcelPrompt {
            question: ParcelQuestion::Return,
            choice: QUESTION_NO,
        })
    );
    assert_eq!(help_bar_content(&screen, Some(&d)), Some(("", "")));
    screen.leave_parcel_actions();
    assert_eq!(screen.parcel_prompt, None);

    screen.focus = DeliveryFocus::DropBtn;
    screen.ask_drop();
    assert_eq!(
        screen.parcel_prompt,
        Some(ParcelPrompt {
            question: ParcelQuestion::Drop,
            choice: QUESTION_NO,
        })
    );
    assert_eq!(help_bar_content(&screen, Some(&d)), Some(("", "")));
    screen.leave_parcel_actions();
    assert_eq!(screen.parcel_prompt, None);
}

#[test]
fn a_parcel_question_leaves_only_the_parcels_cell_tinted() {
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Incoming);
    screen.last_in_slot = 2;
    screen.focus = DeliveryFocus::RejectBtn;
    let tinted = |screen: &DeliveryScreenState, id| {
        frame_state(id, false, tinted_focus(screen), false, None).1
    };
    let button = FrameId::Button(BtnId::Reject);
    assert!(tinted(&screen, button));
    screen.ask_return();
    assert!(!tinted(&screen, button));
    assert!(tinted(&screen, FrameId::Cell(2)));
}

/// Return dims for an auction-house parcel while the cursor is on the
/// buttons, keeps its cursor and help, and draws plain from the grid and
/// for any other sender.
#[test]
fn return_dims_for_the_auction_house_but_keeps_the_cursor() {
    let mut d = status_of(None, RecipientStatus::Unset);
    d.box_no = DeliveryBoxNo::Incoming;
    d.slots = vec![None; GRID_SLOTS];
    for (slot, sender) in [(0, "AH-Jeuno"), (1, "Gilmart")] {
        d.slots[slot] = Some(DeliverySlot {
            item_no: GIL_ITEM_NO,
            quantity: 5,
            counterpart: Some(sender.into()),
            ..Default::default()
        });
    }
    let mut screen = DeliveryScreenState {
        focus: DeliveryFocus::Slot(0),
        ..Default::default()
    };
    assert!(!return_dimmed(&d, &screen), "plain from the grid");
    screen.last_in_slot = 0;
    for focus in [
        DeliveryFocus::TakeBtn,
        DeliveryFocus::DropBtn,
        DeliveryFocus::RejectBtn,
    ] {
        screen.focus = focus;
        assert!(return_dimmed(&d, &screen));
    }
    assert_eq!(
        frame_state(
            FrameId::Button(BtnId::Reject),
            false,
            DeliveryFocus::RejectBtn,
            false,
            None
        ),
        (true, true),
        "the dimmed button still takes the cursor"
    );
    assert_eq!(
        cursor_for(
            FrameId::Button(BtnId::Reject),
            DeliveryFocus::RejectBtn,
            false
        ),
        MenuCellCursor::Side
    );
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(("Delivery Box", "Return item to sender."))
    );
    screen.last_in_slot = 1;
    assert!(!return_dimmed(&d, &screen), "another sender keeps Return");
}

/// The chooser the generic dialog owner draws covers the compass and
/// clock through the plugin's stand-in; another frame does not.
#[test]
fn the_delivery_chooser_covers_the_compass_and_clock() {
    let mut app = delivery_app();
    app.world_mut().run_schedule(EnterGame);
    let covered = |app: &mut App| {
        app.update();
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Node, (
            With<DeliveryChooserCover>,
            With<crate::hud::item_screen::CoversCompassClock>,
        )>();
        q.single(world).unwrap().display != Display::None
    };
    assert!(!covered(&mut app));
    let chooser = kuluu_snapshot::DialogState {
        npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
        prompt: Some(kuluu_snapshot::DELIVERY_CHOOSER_PROMPT.into()),
        ..Default::default()
    };
    app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(chooser.clone());
    assert!(covered(&mut app));
    app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
        Some(kuluu_snapshot::DialogState {
            prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into()),
            ..chooser
        });
    assert!(!covered(&mut app), "the root menu window covers itself");
}

#[test]
fn incoming_has_no_recipient_or_gil() {
    let mut s = DeliveryScreenState {
        focus: DeliveryFocus::Slot(1),
        ..Default::default()
    };
    focus_up(&mut s, &ctx_in());
    assert_eq!(
        s.focus,
        DeliveryFocus::Slot(1),
        "top row stays (no recipient)"
    );
    s.focus = DeliveryFocus::Slot(5);
    focus_down(&mut s, &ctx_in());
    assert_eq!(s.focus, DeliveryFocus::Slot(5), "bottom row stays (no gil)");
}

#[test]
fn a_stack_opens_at_one_and_a_singleton_is_already_the_whole_stack() {
    let stack = InvRow {
        inv_slot: 3,
        item_no: 4096,
        quantity: 12,
        dim: false,
        name: String::new(),
    };
    let b = begin_item_stage(&stack, Some(0)).expect("binding");
    assert_eq!(b.spinner.value, 1, "stackable starts at 1");
    assert_eq!(b.spinner.cap, 12);

    let single = InvRow {
        inv_slot: 4,
        item_no: 5000,
        quantity: 1,
        dim: false,
        name: String::new(),
    };
    let b = begin_item_stage(&single, Some(2)).expect("binding");
    assert_eq!(b.spinner.confirm(), 1);
    assert!(b.spinner.is_all());
}

#[test]
fn non_deliverable_and_full_box_reject_stage() {
    let ex = InvRow {
        inv_slot: 1,
        item_no: 1,
        quantity: 1,
        dim: true,
        name: String::new(),
    };
    assert!(begin_item_stage(&ex, Some(0)).is_none());
    let ok = InvRow { dim: false, ..ex };
    assert!(begin_item_stage(&ok, None).is_none(), "no target slot");
}

#[test]
fn gil_stage_binds_slot_zero() {
    let b = begin_gil_stage(17_488, Some(1)).expect("binding");
    assert_eq!(b.spinner.cap, 17_488);
    assert_eq!(b.target.inventory_slot(), 0);
    assert_eq!(b.target.out_slot(), 1);
}

#[test]
fn first_free_slot_finds_gap() {
    let mut d = DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        slots: vec![None; GRID_SLOTS],
        ..Default::default()
    };
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        ..Default::default()
    });
    assert_eq!(first_free_slot(&d), Some(1));
}

fn named_check(name: &str) -> DeliveryScreenState {
    let mut screen = DeliveryScreenState::default();
    screen.open(DeliveryBoxNo::Outgoing);
    screen.recipient_draft = Some(name.to_string());
    screen.begin_recipient_check(name.to_string(), 0);
    screen
}

fn status_of(name: Option<&str>, status: RecipientStatus) -> DeliveryBoxState {
    DeliveryBoxState {
        box_no: DeliveryBoxNo::Outgoing,
        recipient: name.map(str::to_string),
        recipient_status: status,
        ..Default::default()
    }
}

/// The reference prints no status text in the field: a pending check and a
/// refusal both keep showing the typed name, and an edit shows a bar caret.
#[test]
fn the_field_keeps_the_name_through_a_check_and_a_refusal() {
    let mut screen = named_check("Zzqxnobody");
    let pending = status_of(Some("Zzqxnobody"), RecipientStatus::Pending);
    assert_eq!(recipient_value_text(&pending, &screen), "Zzqxnobody");
    assert_eq!(screen.focus, DeliveryFocus::Slot(0), "OK moves to slot 1");

    screen.follow_recipient_check(&pending);
    // The answer of an earlier check is still published: no move yet.
    let stale = status_of(None, RecipientStatus::NoSuchChar);
    screen.follow_recipient_check(&stale);
    assert_eq!(screen.focus, DeliveryFocus::Slot(0));
    // The server can answer before a Pending snapshot is seen.
    let mut screen = named_check("Zzqxnobody");
    let refused = DeliveryBoxState {
        recipient_checks: 1,
        ..stale
    };
    screen.follow_recipient_check(&refused);
    assert_eq!(screen.focus, DeliveryFocus::Recipient);
    assert!(screen.recipient_check.is_none());
    assert_eq!(
        recipient_value_text(&refused, &screen),
        "Zzqxnobody",
        "the name entry stays closed"
    );

    screen.recipient_buf = Some("Zz".into());
    assert_eq!(recipient_value_text(&refused, &screen), "Zz|");
}

#[test]
fn a_confirmed_name_leaves_the_cursor_on_slot_one() {
    let mut screen = named_check("Shadenative");
    let ok = status_of(
        Some("Shadenative"),
        RecipientStatus::Ok {
            same_account: false,
        },
    );
    screen.follow_recipient_check(&status_of(Some("Shadenative"), RecipientStatus::Pending));
    let ok = DeliveryBoxState {
        recipient_checks: 1,
        ..ok
    };
    screen.follow_recipient_check(&ok);
    assert_eq!(screen.focus, DeliveryFocus::Slot(0));
    assert_eq!(recipient_value_text(&ok, &screen), "Shadenative");
}

#[test]
fn committed_names_are_coloured_and_edits_are_plain() {
    let d = status_of(Some("Shadenative"), RecipientStatus::Pending);
    let mut screen = named_check("Shadenative");
    let color = |screen: &DeliveryScreenState| {
        text_value(
            Role::RecipientValue,
            &d,
            screen,
            true,
            0,
            false,
            &[],
            0,
            "",
            &[],
        )
        .1
    };
    assert_eq!(color(&screen), COMMITTED_NAME);
    screen.recipient_buf = Some("Sha".into());
    assert_eq!(color(&screen), theme::LIST_TEXT);
}

#[test]
fn the_label_reads_preparing_only_while_an_item_is_staged_unsent() {
    let mut d = status_of(
        Some("Shadenative"),
        RecipientStatus::Ok {
            same_account: false,
        },
    );
    d.slots = vec![None; GRID_SLOTS];
    let screen = DeliveryScreenState {
        out_slot_visited: true,
        ..Default::default()
    };
    let label = |d: &DeliveryBoxState| {
        text_value(
            Role::RecipientLabel,
            d,
            &screen,
            true,
            0,
            false,
            &[],
            0,
            "",
            &[],
        )
        .0
    };
    assert_eq!(label(&d), "Recipient");
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        ..Default::default()
    });
    assert_eq!(label(&d), "Recipient (preparing)");
    // A sent slot under the grid cursor reads as sent.
    d.slots[0].as_mut().unwrap().stat = ffxi_proto::map::pbx::stat::SENT;
    assert_eq!(label(&d), "Recipient (sent)");
}

/// Dimming follows the Ex tag. A Rare-only item stays bright; an equipped
/// bright item is still not deliverable, a server-contract reason apart
/// from the visual rule.
#[test]
fn rows_grey_by_the_send_rule_and_worn_rows_grey() {
    let mut snap = SceneSnapshot::default();
    snap.containers.push(kuluu_snapshot::ContainerView {
        id: 0,
        capacity: 80,
        items: vec![
            kuluu_snapshot::InventoryItem {
                container: 0,
                index: 1,
                item_no: 100,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            },
            kuluu_snapshot::InventoryItem {
                container: 0,
                index: 2,
                item_no: 200,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            },
            kuluu_snapshot::InventoryItem {
                container: 0,
                index: 3,
                item_no: 300,
                quantity: 1,
                locked: true,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            },
        ],
    });
    // Item 100 is NoDelivery, 200 is Ex only, 300 is worn.
    snap.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
        container: 0,
        container_index: 3,
    });
    let rows = build_inventory(&snap, |no| {
        let flags = match no {
            100 => 0x2000,
            200 => 0x4000,
            _ => 0,
        };
        (format!("i{no}"), flags, 0)
    });
    // The equipped row leads; the rest keep bag order.
    assert_eq!(
        rows.iter().map(|r| r.item_no).collect::<Vec<_>>(),
        vec![300, 100, 200]
    );
    assert_eq!(
        rows.iter().map(|r| r.dim).collect::<Vec<_>>(),
        vec![true, true, false]
    );
    let d = status_of(None, RecipientStatus::Unset);
    let cursor_on_the_bright_row = DeliveryScreenState {
        focus: DeliveryFocus::InvRow(2),
        ..Default::default()
    };
    let color = |row| {
        let screen = &cursor_on_the_bright_row;
        text_value(
            Role::InvRow(row),
            &d,
            screen,
            true,
            0,
            false,
            &rows,
            0,
            "",
            &[],
        )
        .1
    };
    assert_eq!(color(0), theme::DISABLED_LIST_TEXT);
    assert_eq!(color(1), theme::DISABLED_LIST_TEXT);
    assert_eq!(color(2), theme::LIST_TEXT);
}

fn list_rows(len: u8) -> Vec<InvRow> {
    (1..=len)
        .map(|inv_slot| InvRow {
            inv_slot,
            item_no: 100 + u16::from(inv_slot),
            quantity: 1,
            dim: false,
            name: format!("i{inv_slot}"),
        })
        .collect()
}

#[test]
fn the_list_scrollbar_shows_only_when_the_bag_overflows_the_page() {
    let mut app = delivery_app();
    app.world_mut().run_schedule(EnterGame);
    let track = |app: &mut App| {
        app.world_mut()
            .run_system_cached(update_list_scrollbar)
            .unwrap();
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Node, With<DeliveryScrollTrack>>();
        q.single(world).unwrap().display
    };
    app.world_mut().resource_mut::<DeliveryInventory>().rows = list_rows(LIST_ROWS as u8);
    assert_eq!(track(&mut app), Display::None);
    app.world_mut().resource_mut::<DeliveryInventory>().rows = list_rows(40);
    assert_eq!(track(&mut app), Display::Flex);
}

#[test]
fn the_item_list_and_count_prompt_keep_the_filled_slot_and_recipient_ok_lit() {
    let mut app = delivery_app();
    let mut d = status_of(
        Some("Surveysixr"),
        RecipientStatus::Ok {
            same_account: false,
        },
    );
    d.slots = vec![None; GRID_SLOTS];
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .delivery_box = Some(d);
    app.world_mut().run_schedule(EnterGame);
    app.update();
    app.world_mut().resource_mut::<DeliveryInventory>().rows = list_rows(3);
    app.world_mut()
        .resource_mut::<DeliveryScreenState>()
        .enter_item_list(1, 3);

    let lit = |app: &mut App| {
        app.world_mut()
            .run_system_cached(update_delivery_screen)
            .unwrap();
        let world = app.world_mut();
        let mut frames = world.query::<(&DeliveryFrame, &MenuCellFocus)>();
        let cells: Vec<FrameId> = frames
            .iter(world)
            .filter_map(|(frame, focus)| focus.0.then_some(frame.0))
            .collect();
        let mut bars = world.query::<(&DeliveryRowBar, &Visibility)>();
        let rows = bars
            .iter(world)
            .filter(|(_, shown)| **shown != Visibility::Hidden)
            .count();
        (cells, rows)
    };
    let want = [FrameId::Cell(1), FrameId::Button(BtnId::RecipientOk)];
    let (cells, rows) = lit(&mut app);
    assert!(
        cells.len() == 2 && want.iter().all(|id| cells.contains(id)),
        "{cells:?}"
    );
    assert_eq!(rows, 1);

    app.world_mut()
        .resource_mut::<DeliveryScreenState>()
        .selector = Some(SpinnerBinding {
        spinner: DigitSpinner::item(12),
        target: SpinnerTarget::ItemQty {
            inv_slot: 1,
            out_slot: 1,
        },
    });
    let (cells, rows) = lit(&mut app);
    assert!(
        cells.len() == 2 && want.iter().all(|id| cells.contains(id)),
        "{cells:?}"
    );
    assert_eq!(rows, 0);
}

#[test]
fn the_card_name_of_a_worn_list_item_takes_the_worn_colour() {
    let mut app = delivery_app();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.delivery_box = Some(DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            slots: vec![None; GRID_SLOTS],
            ..default()
        });
        scene.snapshot.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            container_index: 1,
        });
    }
    app.world_mut().run_schedule(EnterGame);
    app.update();
    app.world_mut().resource_mut::<DeliveryInventory>().rows = list_rows(2);

    let name_color = |app: &mut App, row: usize| {
        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::InvRow(row);
        app.world_mut()
            .run_system_cached(update_delivery_screen)
            .unwrap();
        let world = app.world_mut();
        let mut texts = world.query::<(&DeliveryText, &TextColor)>();
        texts
            .iter(world)
            .find_map(|(tag, color)| (tag.0 == Role::DetailName).then_some(color.0))
            .unwrap()
    };
    assert_eq!(name_color(&mut app, 0), ItemNameTone::Equipped.color());
    assert_eq!(name_color(&mut app, 1), theme::LIST_TEXT);
}

/// The reference draws a sent parcel's icon opaque and darker, so the light
/// cell does not show through it.
#[test]
fn a_sent_icon_is_darkened_and_stays_opaque() {
    let tint = theme::SENT_ICON_TINT.to_srgba();
    assert_eq!(tint.alpha, 1.0);
    assert!(tint.red < 1.0 && tint.red == tint.green && tint.green == tint.blue);
}

#[test]
fn the_recipient_field_follows_the_grid_cursor() {
    use ffxi_proto::map::pbx::stat;
    let mut d = status_of(None, RecipientStatus::Unset);
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        counterpart: Some("Atti".into()),
        stat: stat::SENT,
        ..Default::default()
    });
    let at = |d: &DeliveryBoxState, focus| {
        let screen = DeliveryScreenState {
            focus,
            recipient_draft: Some("Typed".into()),
            ..Default::default()
        };
        (
            recipient_value_text(d, &screen),
            recipient_label(d, &screen),
        )
    };
    assert_eq!(at(&d, DeliveryFocus::Slot(0)).0, "Atti");
    assert_eq!(at(&d, DeliveryFocus::Slot(1)).0, "");
    assert_eq!(at(&d, DeliveryFocus::GridCancel).0, "");
    assert_eq!(at(&d, DeliveryFocus::Recipient).0, "Typed");

    d.recipient_status = RecipientStatus::Ok {
        same_account: false,
    };
    d.slots[0].as_mut().unwrap().stat = stat::STAGED;
    assert_eq!(at(&d, DeliveryFocus::Slot(1)).0, "Typed");
    assert_eq!(at(&d, DeliveryFocus::Slot(1)).1, "Recipient");
    assert_eq!(
        at(&d, DeliveryFocus::RecipientOk).1,
        "Recipient (preparing)"
    );
}

#[test]
fn a_sent_parcel_takes_the_cancel_title_and_offers_the_cancel_button() {
    use ffxi_proto::map::pbx::stat;
    let mut d = status_of(
        Some("Atti"),
        RecipientStatus::Ok {
            same_account: false,
        },
    );
    d.slots = vec![None; GRID_SLOTS];
    d.slots[0] = Some(DeliverySlot {
        item_no: 9,
        quantity: 1,
        stat: stat::SENT,
        ..Default::default()
    });
    let mut screen = DeliveryScreenState {
        focus: DeliveryFocus::Slot(0),
        ..Default::default()
    };
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(CANCEL_DELIVERY_HELP)
    );
    assert!(cancel_button_shown(&d, &screen));
    screen.offer_cancel(0);
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(CANCEL_DELIVERY_HELP)
    );
    assert!(cancel_button_shown(&d, &screen));
    assert_eq!(recipient_label(&d, &screen), "Recipient (sent)");
    assert_eq!(resting_slot(&screen, true), Some(0));

    screen.leave_cancel_button();
    d.slots[0].as_mut().unwrap().stat = stat::CANCELED;
    assert_eq!(
        help_bar_content(&screen, Some(&d)),
        Some(CANCEL_DELIVERY_HELP)
    );
    assert!(!cancel_button_shown(&d, &screen));
}

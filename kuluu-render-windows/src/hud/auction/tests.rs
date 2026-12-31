use super::*;
use kuluu_snapshot::AhListingView;

/// The chat lines `auction_chat_echo_system` publishes for `events`.
fn echoed(events: &[kuluu_snapshot::ViewerEvent]) -> Vec<kuluu_snapshot::ChatLine> {
    echoed_from(AuctionScreenState::default(), events)
}

/// [`echoed`] with the auction screen in `screen`.
fn echoed_from(
    screen: AuctionScreenState,
    events: &[kuluu_snapshot::ViewerEvent],
) -> Vec<kuluu_snapshot::ChatLine> {
    use kuluu_render_core::snapshot::{EventLog, ToastEvent};
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<AuctionEventCursor>()
        .insert_resource(screen)
        .add_message::<ToastEvent>()
        .add_systems(Update, auction_chat_echo_system);
    for event in events {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(event.clone());
    }
    app.update();
    let messages = app.world().resource::<Messages<ToastEvent>>();
    messages
        .iter_current_update_messages()
        .map(|toast| toast.line.clone())
        .collect()
}

fn flour_and_hide_facts() -> AuctionScreenState {
    let mut state = AuctionScreenState::default();
    state.item_facts.insert(
        610,
        ItemFacts {
            log_name: "bag of San d'Orian flour".into(),
            log_plural: "bags of San d'Orian flour".into(),
            article: Some(LogArticle::A),
            ..Default::default()
        },
    );
    state.item_facts.insert(
        856,
        ItemFacts {
            log_name: "rabbit hide".into(),
            log_plural: "rabbit hides".into(),
            article: Some(LogArticle::A),
            ..Default::default()
        },
    );
    state
}

#[test]
fn prompts_use_the_log_name_with_its_article_or_the_plural_for_a_stack() {
    let state = flour_and_hide_facts();
    assert_eq!(
        place_confirm_text(&item_wording(&state, 610, true, true), 7),
        "Place bags of San d'Orian flour up on auction for 7 gil?"
    );
    assert_eq!(
        place_confirm_text(&item_wording(&state, 856, false, true), 5),
        "Place a rabbit hide up on auction for 5 gil?"
    );
    assert_eq!(
        bid_confirm_text(&item_wording(&state, 856, false, false), 3),
        "Make a bid of 3 gil\nfor the rabbit hide?"
    );
    // Until the DAT is read, the menu name stands in.
    assert_eq!(
        item_wording(&AuctionScreenState::default(), 856, false, true),
        item_name(856)
    );
}

#[test]
fn the_bid_question_keeps_the_counter_of_a_paired_item() {
    let mut state = flour_and_hide_facts();
    state.item_facts.insert(
        16385,
        ItemFacts {
            log_name: "cesti".into(),
            log_plural: "cesti".into(),
            article: Some(LogArticle::PairOf),
            ..Default::default()
        },
    );
    assert_eq!(
        bid_confirm_text(&definite_item_wording(&state, 16385, false), 1),
        "Make a bid of 1 gil\nfor the pair of cesti?"
    );
    assert_eq!(
        bid_confirm_text(&definite_item_wording(&state, 856, false), 3),
        "Make a bid of 3 gil\nfor the rabbit hide?"
    );
    assert_eq!(
        place_confirm_text(&item_wording(&state, 16385, false, true), 5),
        "Place a pair of cesti up on auction for 5 gil?"
    );
}

#[test]
fn bid_results_print_the_log_name_in_the_item_colour() {
    use kuluu_snapshot::{ChatSpanKind, ViewerEvent};
    let state = flour_and_hide_facts();
    let mut app_lines = Vec::new();
    for ok in [false, true] {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<AuctionEventCursor>()
            .insert_resource(state.clone())
            .add_message::<ToastEvent>()
            .add_systems(Update, auction_chat_echo_system);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ViewerEvent::AuctionBidResult {
                ok,
                item_no: 856,
                price: if ok { 6 } else { 3 },
                quantity: 1,
            });
        app.update();
        let messages = app.world().resource::<Messages<ToastEvent>>();
        app_lines.extend(
            messages
                .iter_current_update_messages()
                .map(|toast| toast.line.clone()),
        );
    }
    let texts: Vec<&str> = app_lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "You were unable to buy the rabbit hide for 3 gil.",
            "You buy the rabbit hide for 6 gil."
        ]
    );
    for line in &app_lines {
        assert_eq!(line.spans[1].text, "rabbit hide");
        assert_eq!(line.spans[1].kind, ChatSpanKind::Item);
    }
}

#[test]
fn a_bid_result_after_the_screen_closes_keeps_the_log_name() {
    let mut state = flour_and_hide_facts();
    state.open();
    state.close();
    assert!(!state.active);
    let lines = echoed_from(
        state,
        &[kuluu_snapshot::ViewerEvent::AuctionBidResult {
            ok: true,
            item_no: 856,
            price: 100,
            quantity: 1,
        }],
    );
    assert_eq!(lines[0].text, "You buy the rabbit hide for 100 gil.");
}

#[test]
fn the_scrolls_and_others_lists_take_the_reference_titles() {
    let titles: Vec<&str> = AH_CATEGORY_ROOT.iter().map(|n| n.title()).collect();
    assert_eq!(titles[2], "Magic Scrolls");
    assert_eq!(titles[8], "Misc.");
    assert_eq!(titles[0], "Weapons");
}

#[test]
fn a_placed_listing_echoes_four_lines_without_the_fee() {
    let lines = echoed(&[kuluu_snapshot::ViewerEvent::AuctionSellResult { ok: true }]);
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts[0], CHAT_MERCH_PLACED);
    assert_eq!(texts[1..], CHAT_POLICY_LINES);
    assert!(texts.iter().all(|text| !text.contains("transaction fee")));
}

#[test]
fn a_refused_listing_prints_one_refusal_line_and_no_placement_echo() {
    let lines = echoed(&[kuluu_snapshot::ViewerEvent::AuctionSellResult { ok: false }]);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, CHAT_SELL_FAILED);
    assert_eq!(
        lines[0].channel,
        kuluu_snapshot::ChatChannel::GameMessage {
            log_mode: Some(SELL_FAILED_LOG_MODE)
        }
    );
}

#[test]
fn a_result_with_a_line_of_its_own_prints_no_partial_stack_notice() {
    let refused = |result| {
        echoed(&[kuluu_snapshot::ViewerEvent::AuctionSellRefused { result }])
            .iter()
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(refused(197), [CHAT_PARTIAL_STACK]);
    assert!(refused(0xF3).is_empty());
}

#[test]
fn the_dock_keeps_the_open_tab_in_the_cursor_colour_without_the_pointer() {
    let dock = DockView {
        title: "Auction".into(),
        rows: vec!["Bid".into(), "Sell".into()],
        cursor: None,
        active_tab: Some(1),
        disabled: vec![0],
    };
    let list = dock_list(&dock);
    assert!(
        !list.rows[0].enabled && list.rows[1].enabled,
        "a disabled row draws dim"
    );
    assert_eq!(list.cursor, Some(1));
    assert!(!list.focused);
    assert_eq!(list.rows.len(), 2);
    assert!(
        list.rows.iter().all(|row| row.pill),
        "the reference draws the auction rows as pills"
    );

    let focused = dock_list(&DockView {
        cursor: Some(0),
        ..dock
    });
    assert_eq!(focused.cursor, Some(0));
    assert!(focused.focused);
}

#[test]
fn sales_status_with_no_listing_shows_an_empty_slot_card() {
    let state = AuctionScreenState {
        screen: AhScreen::SalesStatus { cursor: 0 },
        ..AuctionScreenState::default()
    };
    let inv = AuctionSellInventory::default();
    let model = frame_model(&state, &SceneSnapshot::default(), &inv, None);
    assert_eq!(model.card, Some(CardPlace::BelowList));
    assert!(model.empty_slot && model.detail.is_none());
}

#[test]
fn a_confirm_with_text_asks_a_question_and_one_without_is_a_plain_list() {
    let asking = confirm_list(&ConfirmModel {
        text: "Pay the fee?".into(),
        cursor: YesNo::No,
        labels: YES_NO_LABELS,
    });
    assert_eq!(asking.question.as_deref(), Some("Pay the fee?"));
    assert_eq!(asking.cursor, Some(1));
    assert!(asking.focused);

    let plain = confirm_list(&ConfirmModel {
        text: String::new(),
        cursor: YesNo::Yes,
        labels: ["Sell", "Cancel"],
    });
    assert_eq!(plain.question, None);
    assert_eq!(plain.cursor, Some(0));
    assert!(
        asking.rows.iter().chain(&plain.rows).all(|row| row.pill),
        "the answers are pills"
    );
}

#[test]
fn leaf_ids_match_the_lsb_category_doc() {
    // vendor/server/docs/Auction Categories.txt: every reference-
    // reachable category id, exactly once, nothing else.
    let mut ids = leaf_ids();
    ids.sort_unstable();
    let mut expect: Vec<u8> = (1..=65).collect();
    // 27 = UNUSED, and 13's siblings are all present; remove non-leaves.
    expect.retain(|id| *id != 27);
    assert_eq!(ids, expect);

    // Spot-check the ids called out in the doc.
    fn id_of(label: &str) -> u8 {
        fn walk(nodes: &'static [AhNode], label: &str) -> Option<u8> {
            for n in nodes {
                match n {
                    AhNode::Leaf(l) if l.label == label => return Some(l.id),
                    AhNode::Leaf(_) => {}
                    AhNode::Menu { children, .. } => {
                        if let Some(hit) = walk(children, label) {
                            return Some(hit);
                        }
                    }
                }
            }
            None
        }
        walk(AH_CATEGORY_ROOT, label).unwrap_or_else(|| panic!("leaf {label:?} missing"))
    }
    assert_eq!(id_of("Hand-to-Hand"), 1);
    assert_eq!(id_of("Ammunition"), 15);
    assert_eq!(id_of("Fishing Gear"), 47);
    assert_eq!(id_of("Pet Items"), 48);
    assert_eq!(id_of("Grips"), 62);
    assert_eq!(id_of("Meat & Eggs"), 52);
    assert_eq!(id_of("Drinks"), 58);
    assert_eq!(id_of("Fish"), 51);
    assert_eq!(id_of("Ingredients"), 59);
    assert_eq!(id_of("Geomancy"), 45);
    assert_eq!(id_of("Alchemy 2"), 63);
    assert_eq!(id_of("Misc. 3"), 65);
    assert_eq!(id_of("Medicines"), 33);
    assert_eq!(id_of("Furnishings"), 34);
    assert_eq!(id_of("Crystals"), 35);
}

#[test]
fn top_level_and_armor_follow_retail_order() {
    let top: Vec<&str> = AH_CATEGORY_ROOT.iter().map(|n| n.label()).collect();
    assert_eq!(
        top,
        vec![
            "Weapons",
            "Armor",
            "Scrolls",
            "Medicines",
            "Furnishings",
            "Materials",
            "Food",
            "Crystals",
            "Others"
        ]
    );
    // Retail equip-slot order: Neck 3rd, Waist 6th (NOT LSB id order). Unverified.
    let armor: Vec<&str> = ARMOR.iter().map(|n| n.label()).collect();
    assert_eq!(armor[2], "Neck");
    assert_eq!(armor[5], "Waist");
    assert_eq!(armor.len(), 11);
    // Weapons: 15 entries ending in the Ammo&Misc. submenu.
    assert_eq!(WEAPONS.len(), 15);
    assert!(matches!(WEAPONS[14], AhNode::Menu { .. }));
}

#[test]
fn retail_strings_exact() {
    assert_eq!(HELP_BID, "View all merchandise up for auction.");
    assert_eq!(HELP_SELL, "Place unwanted items on auction.");
    assert_eq!(
        HELP_SALES_STATUS,
        "Check your items currently placed on auction."
    );
    assert_eq!(
        HELP_HISTORY_TABLE,
        "Sales data for the last ten transactions of selected merchandise."
    );
    assert_eq!(
        HELP_ITEM_PRICE_HISTORY,
        "View recent sales data for this merchandise."
    );
    assert_eq!(HELP_ITEM_BID, "Place a bid on this merchandise.");
    assert_eq!(HELP_ITEM_SORT, "Rearrange the order of listed items.");
    assert_eq!(SALES_STATUS_EMPTY, "You have no items up for auction.");
    assert_eq!(CHAT_MERCH_PLACED, "Merchandise placed on auction.");
    assert_eq!(
        CHAT_PARTIAL_STACK,
        "You can only place a single item or a set of 12 such items on auction."
    );
    assert_eq!(partial_stack_text(12), CHAT_PARTIAL_STACK);
    assert_eq!(
        partial_stack_text(99),
        "You can only place a single item or a set of 99 such items on auction."
    );
    assert_eq!(sale_unit(12, 12), SaleUnit::Stack);
    assert_eq!(sale_unit(6, 12), SaleUnit::Single);
    assert_eq!(sale_unit(1, 12), SaleUnit::Single);
    assert_eq!(sale_unit(1, 1), SaleUnit::Single, "a non-stacking item");
    assert!(is_partial_stack(6, 12));
    assert!(!is_partial_stack(12, 12) && !is_partial_stack(1, 12) && !is_partial_stack(1, 1));
    assert_eq!(
        chat_bid_failed("cat baghnakhs", 490),
        "You were unable to buy the cat baghnakhs for 490 gil."
    );
    assert_eq!(
        fee_confirm_text(Some(12), 9),
        "The total transaction fee for a set of 12 items is 9 gil."
    );
    assert_eq!(
        fee_confirm_text(None, 17),
        "You have to pay a transaction fee of 17 gil."
    );
    assert_eq!(
        place_confirm_text("bird eggs", 1180),
        "Place bird eggs up on auction for 1,180 gil?"
    );
    assert_eq!(category_menu_help("Weapons"), "View weapons on auction.");
    assert_eq!(HELP_H2H, "Knuckles, claws, and other hand-to-hand weapons.");
}

#[test]
fn sell_dates_format_yy_m_d() {
    let utc = chrono::Utc;
    assert_eq!(format_sell_date_in(&utc, 0), "70/1/1");
    // 2001-09-09 01:46:40 UTC.
    assert_eq!(format_sell_date_in(&utc, 1_000_000_000), "01/9/9");
    // 2026-08-04 12:00:00 UTC.
    assert_eq!(format_sell_date_in(&utc, 1_785_844_800), "26/8/4");
}

#[test]
fn sell_dates_use_the_local_calendar_day() {
    let utc = chrono::Utc;
    let pst = chrono::FixedOffset::west_opt(8 * 3600).unwrap();
    let jst = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
    // Reference capture: 2026-11-23 05:26:30 UTC showed 26/11/22 in PST.
    assert_eq!(format_sell_date_in(&pst, 1_795_411_590), "26/11/22");
    assert_eq!(format_sell_date_in(&utc, 1_795_411_590), "26/11/23");
    // 2026-11-23 00:00:00 UTC: the western day is still the 22nd.
    assert_eq!(format_sell_date_in(&pst, 1_795_392_000), "26/11/22");
    assert_eq!(format_sell_date_in(&utc, 1_795_392_000), "26/11/23");
    // 2026-11-22 23:59:59 UTC: the eastern day is already the 23rd.
    assert_eq!(format_sell_date_in(&utc, 1_795_391_999), "26/11/22");
    assert_eq!(format_sell_date_in(&jst, 1_795_391_999), "26/11/23");
    assert_eq!(format_sell_date_in(&pst, 1_795_391_999), "26/11/22");
}

#[test]
fn history_lines_draw_in_the_list_text_role() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    world
        .run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|p| spawn_history_text(p, Role::HistRow(0)));
        })
        .unwrap();
    let (font, face) = world
        .query_filtered::<(&TextFont, Has<crate::hud::typography::ProportionalFace>), With<AhText>>(
        )
        .single(&world)
        .unwrap();
    assert!(face);
    assert_eq!(font.font_size, style::text_size::LIST.into());
}

#[test]
fn history_rows_ellipsize_names() {
    let sale = AhSaleView {
        price: 4_000,
        sell_date: 1_785_844_800,
        seller: "Firedragon".into(),
        buyer: "Bob".into(),
    };
    let row = history_row_text_in(&chrono::Utc, &sale);
    assert!(row.starts_with("26/8/4"));
    assert!(row.contains("Firedra\u{2026}"));
    assert!(row.contains("Bob"));
}

#[test]
fn wrap_math() {
    assert_eq!(wrap_up(0, 3), 2);
    assert_eq!(wrap_down(2, 3), 0);
    assert_eq!(wrap_down(0, 0), 0);
}

#[test]
fn the_cursor_leaves_bid_list_names_white_or_pink() {
    let mut snap = SceneSnapshot::default();
    snap.auction.browse = Some(kuluu_snapshot::AhCatalogView {
        listings: vec![AhListingView {
            item_id: 610,
            singles_for_sale: 0,
            stacks_for_sale: Some(0),
        }],
        ..Default::default()
    });
    let mut state = AuctionScreenState::default();
    for (cursor, want) in [(0, theme::LIST_TEXT), (1, STACK_ROW_NAME)] {
        state.screen = AhScreen::Catalog {
            cursor,
            overlay: None,
        };
        let model = frame_model(&state, &snap, &AuctionSellInventory::default(), None);
        let (_, color, _) = text_value(Role::ListRowText(cursor), &model, "", &[]);
        assert_eq!(color, want, "cursor on row {cursor}");
    }
}

const WAR: u8 = 1;
const WHM: u8 = 3;

/// The local Hume male whose look names its race.
fn hume_self(id: u32) -> kuluu_snapshot::Entity {
    kuluu_snapshot::Entity {
        id,
        act_index: 0,
        kind: kuluu_snapshot::EntityKind::Pc,
        name: None,
        pos: kuluu_snapshot::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        heading: 0,
        hp_pct: Some(100),
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        name_vis: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: Some(kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        }),
        animation: 0,
        animationsub: 0,
        mount: None,
        status: 0,
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
    }
}

/// Bid > Armor > Body for a Hume male at level 99 of `main_job`: a Lv.51 WHM
/// body piece (13700) with a stack row that pins the stack colour, a Lv.10
/// WAR body piece (13701) and a level-0 item (13702).
fn body_list(main_job: u8) -> (AuctionScreenState, SceneSnapshot) {
    let mut job_levels = vec![0; 24];
    job_levels[usize::from(main_job)] = 99;
    let mut snap = SceneSnapshot {
        self_char_id: Some(7),
        main_job,
        job_levels,
        ..Default::default()
    };
    snap.entities.push(hume_self(7));
    let listing = |item_id, stacks_for_sale| AhListingView {
        item_id,
        singles_for_sale: 0,
        stacks_for_sale,
    };
    snap.auction.browse = Some(kuluu_snapshot::AhCatalogView {
        listings: vec![
            listing(13700, Some(0)),
            listing(13701, None),
            listing(13702, None),
        ],
        ..Default::default()
    });
    let gear = |level, job: u8| ItemFacts {
        equip: EquipNeeds {
            level,
            superior_level: 0,
            slot_mask: 1 << 5,
            races_mask: 0x01FE,
            jobs_mask: 1 << job,
        },
        ..Default::default()
    };
    let mut state = AuctionScreenState::default();
    state.item_facts.insert(13700, gear(51, WHM));
    state.item_facts.insert(13701, gear(10, WAR));
    state.item_facts.insert(13702, ItemFacts::default());
    (state, snap)
}

fn row_colors(state: &AuctionScreenState, snap: &SceneSnapshot) -> Vec<Color> {
    let model = frame_model(state, snap, &AuctionSellInventory::default(), None);
    (0..model.list.rows.len())
        .map(|i| text_value(Role::ListRowText(i), &model, "", &[]).1)
        .collect()
}

fn at_row(state: &mut AuctionScreenState, cursor: usize) {
    state.screen = AhScreen::Catalog {
        cursor,
        overlay: None,
    };
}

#[test]
fn bid_rows_are_yellow_for_main_job_gear_pink_for_stacks_and_white_otherwise() {
    let (mut state, snap) = body_list(WHM);
    at_row(&mut state, 3);
    assert_eq!(
        row_colors(&state, &snap),
        [
            item_ui::USABLE,
            STACK_ROW_NAME,
            theme::LIST_TEXT,
            theme::LIST_TEXT
        ]
    );
    let (mut state, snap) = body_list(WAR);
    at_row(&mut state, 3);
    assert_eq!(
        row_colors(&state, &snap),
        [
            theme::LIST_TEXT,
            STACK_ROW_NAME,
            item_ui::USABLE,
            theme::LIST_TEXT
        ]
    );
}

#[test]
fn a_worn_bid_row_is_green_and_keeps_its_colour_under_the_cursor() {
    let (mut state, mut snap) = body_list(WAR);
    snap.equipped[5] = Some(13700);
    for cursor in [0, 3] {
        at_row(&mut state, cursor);
        assert_eq!(
            row_colors(&state, &snap)[0],
            crate::hud::item_name_tone::WORN_NAME,
            "cursor {cursor}"
        );
    }
    assert_eq!(catalog_rows(&state, &snap)[1].tone, ItemNameTone::Plain);
}

#[test]
fn a_locked_body_slot_leaves_body_gear_white() {
    let (state, mut snap) = body_list(WHM);
    snap.equip_lock_slots = 1 << 5;
    assert_eq!(catalog_rows(&state, &snap)[0].tone, ItemNameTone::Plain);
}

#[test]
fn a_stackable_listing_adds_a_stack_row_after_its_single_row() {
    let mut snap = SceneSnapshot::default();
    snap.auction.browse = Some(kuluu_snapshot::AhCatalogView {
        listings: vec![
            AhListingView {
                item_id: 610,
                singles_for_sale: 0,
                stacks_for_sale: Some(0),
            },
            AhListingView {
                item_id: 16482,
                singles_for_sale: 2,
                stacks_for_sale: None,
            },
        ],
        ..Default::default()
    });
    let row = |item_id, stack, listings| CatalogRow {
        item_id,
        stack,
        listings,
        tone: ItemNameTone::Plain,
    };
    assert_eq!(
        catalog_rows(&AuctionScreenState::default(), &snap),
        [row(610, false, 0), row(610, true, 0), row(16482, false, 2)]
    );
}

#[test]
fn bid_rows_show_counts_for_their_own_sale_form() {
    let mut snap = SceneSnapshot::default();
    snap.auction.browse = Some(kuluu_snapshot::AhCatalogView {
        listings: vec![AhListingView {
            item_id: 610,
            singles_for_sale: 3,
            stacks_for_sale: Some(7),
        }],
        ..Default::default()
    });
    let state = AuctionScreenState {
        screen: AhScreen::Catalog {
            cursor: 0,
            overlay: None,
        },
        ..AuctionScreenState::default()
    };
    let model = frame_model(&state, &snap, &AuctionSellInventory::default(), None);
    assert_eq!(
        model
            .list
            .rows
            .iter()
            .map(|row| row.count.as_str())
            .collect::<Vec<_>>(),
        ["[3]", "[7]"]
    );
    snap.auction.browse.as_mut().unwrap().listings[0].singles_for_sale = 0;
    let model = frame_model(&state, &snap, &AuctionSellInventory::default(), None);
    assert_eq!(model.list.rows[0].count, "");
    assert_eq!(model.list.rows[1].count, "[7]");
}

#[test]
fn sort_menu_splits_equipment_from_goods() {
    let weapons = sort_rows(1);
    let labels: Vec<&str> = weapons.iter().map(|(l, _, _)| *l).collect();
    assert_eq!(
        labels,
        vec![
            SORT_RESET,
            SORT_BY_DAMAGE,
            SORT_BY_DELAY,
            SORT_BY_LEVEL,
            SORT_JOB,
            SORT_RACE
        ]
    );
    assert_eq!(
        weapons[1].1,
        SortChoice::Param(ffxi_proto::search::SORT_DAMAGE_DESC)
    );
    assert_eq!(
        weapons[2].1,
        SortChoice::Param(ffxi_proto::search::SORT_DELAY)
    );
    assert_eq!(
        weapons[3].1,
        SortChoice::Param(ffxi_proto::search::SORT_LEVEL_DESC)
    );

    assert!(sort_rows(51).is_empty());
    assert!(is_equipment_category(16));
    assert!(is_equipment_category(62));
    assert!(!is_equipment_category(33));
}

#[test]
fn armor_sort_menu_uses_defense_and_resistance() {
    let body = sort_rows(18);
    let labels: Vec<&str> = body.iter().map(|(l, _, _)| *l).collect();
    assert_eq!(
        labels,
        vec![
            SORT_RESET,
            SORT_BY_DEFENSE,
            SORT_BY_RESISTANCE,
            SORT_BY_LEVEL,
            SORT_JOB,
            SORT_RACE
        ]
    );
    assert_eq!(body[0].2, "Return to list of merchandise on auction.");
    assert_eq!(
        body[5].2,
        "Narrow down list to weapons usable by your race."
    );
    assert_eq!(
        body[1].1,
        SortChoice::Param(ffxi_proto::search::SORT_DEFENSE_DESC)
    );
}

#[test]
fn item_facts_race() {
    let facts = ItemFacts {
        equip: EquipNeeds {
            races_mask: 0x0080,
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(facts.usable_by_race(7));
    assert!(!facts.usable_by_race(1));
    assert!(ItemFacts::default().usable_by_race(1));
    assert!(ItemFacts {
        equip: EquipNeeds {
            races_mask: 0x01FE,
            ..Default::default()
        },
        ..Default::default()
    }
    .usable_by_race(8));
}

#[test]
fn dock_view_tracks_screens() {
    let mut s = AuctionScreenState::default();
    s.open();
    let dock = dock_view(&s).expect("root dock");
    assert_eq!(dock.title, AH_ROOT_TITLE);
    assert_eq!(dock.rows, vec![ROOT_BID, ROOT_SELL, ROOT_SALES_STATUS]);
    assert_eq!(dock.cursor, Some(0));

    s.screen = AhScreen::Category {
        path: vec![0],
        cursor: 2,
    };
    let dock = dock_view(&s).expect("weapons dock");
    assert_eq!(dock.title, AH_ROOT_TITLE, "submenus keep the Auction title");
    assert_eq!(dock.rows.len(), 15);
    assert_eq!(dock.rows[0], "Hand-to-Hand");

    // Catalog: sibling tab stack with the active leaf highlighted.
    s.browse_path = vec![0];
    s.browse_leaf = 0;
    s.screen = AhScreen::Catalog {
        cursor: 0,
        overlay: None,
    };
    let dock = dock_view(&s).expect("tab stack");
    assert_eq!(dock.cursor, None);
    assert_eq!(dock.active_tab, Some(0));
    assert_eq!(dock.rows.len(), 15);
}

#[test]
fn help_bar_reports_busy_spinner() {
    let mut s = AuctionScreenState::default();
    s.open();
    let mut snap = SceneSnapshot::default();
    snap.auction.busy = Some(kuluu_snapshot::AuctionBusy::Downloading);
    let inv = AuctionSellInventory::default();
    let (title, hint) = help_bar_content(&s, &snap, &inv, None);
    assert_eq!(title, "Auction");
    assert!(hint.contains(BUSY_DOWNLOADING));
    snap.auction.busy = Some(kuluu_snapshot::AuctionBusy::PlacingBid);
    let (_, hint) = help_bar_content(&s, &snap, &inv, None);
    assert!(hint.contains(BUSY_PLACING_BID));
}

fn inventory_snapshot(items: &[(u8, u16, bool)]) -> SceneSnapshot {
    use kuluu_snapshot::{ContainerView, InventoryItem};
    let inv = ffxi_proto::map::container::LOC_INVENTORY;
    SceneSnapshot {
        containers: vec![ContainerView {
            id: inv,
            capacity: 30,
            items: items
                .iter()
                .map(|&(index, item_no, locked)| InventoryItem {
                    container: inv,
                    index,
                    item_no,
                    quantity: 1,
                    locked,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                })
                .collect(),
        }],
        ..Default::default()
    }
}

fn sellable(snap: &SceneSnapshot, facts: &HashMap<u16, ItemFacts>) -> Vec<(u16, bool)> {
    build_sell_rows(snap, facts)
        .iter()
        .map(|r| (r.item_no, r.sellable))
        .collect()
}

#[test]
fn sell_rows_list_every_item_and_dim_locked_and_noauction() {
    let snap = inventory_snapshot(&[
        (0, ffxi_proto::map::GIL_ITEM_NO, false),
        (1, 4570, false),
        (2, 4571, true),
        // Item 1 carries @FLAG_NOAUCTION in item_basic.sql.
        (3, 1, false),
    ]);
    assert_eq!(
        sellable(&snap, &HashMap::new()),
        [(4570, true), (4571, false), (1, false)]
    );
}

/// Each row dims on its own properties: an equipped slot and the linkshell
/// family dim even when the slot status is plain, and the item DAT's
/// no-auction flag decides once the DAT has been read.
#[test]
fn sell_rows_dim_equipped_slots_linkshells_and_the_dat_no_auction_flag() {
    let mut snap = inventory_snapshot(&[
        (1, 4570, false),
        (2, 513, false),
        (3, 515, false),
        (4, 4148, false),
        (5, 1, false),
    ]);
    snap.equipped_refs[2] = Some(kuluu_snapshot::EquippedRef {
        container: ffxi_proto::map::container::LOC_INVENTORY,
        container_index: 1,
    });
    assert_eq!(
        sellable(&snap, &HashMap::new()),
        [
            (4570, false),
            (513, false),
            (515, false),
            (4148, true),
            (1, false)
        ]
    );
    let facts = HashMap::from([
        (
            4148,
            ItemFacts {
                flags: Some(0x0040),
                ..Default::default()
            },
        ),
        (
            1,
            ItemFacts {
                flags: Some(0),
                ..Default::default()
            },
        ),
    ]);
    assert_eq!(
        sellable(&snap, &facts),
        [
            (4570, false),
            (513, false),
            (515, false),
            (4148, false),
            (1, true)
        ]
    );
}

// ---------------------------------------------------------------------------
// Sales Status side menu
// ---------------------------------------------------------------------------

const SOUTHERN_SANDORIA: u16 = 230;
const LA_THEINE: u16 = 102;

fn listing_snapshot(zone: u16) -> SceneSnapshot {
    let mut snap = SceneSnapshot {
        zone_id: Some(zone),
        ..Default::default()
    };
    snap.auction.sales_status[0] = Some(kuluu_snapshot::AhSaleStatus {
        stat: ffxi_proto::decode::AUCTION_SALE_STAT_LISTED,
        item_no: 4148,
        quantity: 1,
        price: 5,
        market_no: 4,
        timestamp: 0,
    });
    snap
}

fn screen(at: AhScreen) -> AuctionScreenState {
    let mut state = AuctionScreenState::default();
    state.open();
    state.screen = at;
    state
}

fn model_of(state: &AuctionScreenState, snap: &SceneSnapshot) -> FrameModel {
    frame_model(state, snap, &AuctionSellInventory::default(), None)
}

#[test]
fn sales_status_names_are_green_in_the_listing_market_and_grey_elsewhere() {
    let state = screen(AhScreen::SalesStatus { cursor: 0 });
    for (zone, want) in [(SOUTHERN_SANDORIA, theme::GOOD), (LA_THEINE, theme::MUTED)] {
        let model = model_of(&state, &listing_snapshot(zone));
        let (text, color, _) = text_value(Role::ListRowText(0), &model, "", &[]);
        assert!(!text.is_empty());
        assert_eq!(color, want, "zone {zone}");
        assert_eq!(model.card, Some(CardPlace::BelowList));
        assert_eq!(model.detail, Some(4148));
    }
}

#[test]
fn the_side_menu_offers_price_history_and_stop_sale_over_the_list() {
    let state = screen(AhScreen::SaleMenu { slot: 0, cursor: 0 });
    let snap = listing_snapshot(SOUTHERN_SANDORIA);
    let model = model_of(&state, &snap);
    let dock = model.dock.as_ref().expect("side menu");
    assert_eq!(dock.title, AH_ROOT_TITLE);
    assert_eq!(dock.rows, [ITEM_MENU_PRICE_HISTORY, ITEM_MENU_STOP_SALE]);
    assert_eq!(dock.cursor, Some(0));
    assert!(dock.disabled.is_empty());
    assert!(
        model.list.visible && !model.list.focused,
        "the list stays drawn without its bar"
    );
    assert_eq!(model.card, Some(CardPlace::BelowList));
    assert_eq!(mode_label(&state), "Auction");
    let inv = AuctionSellInventory::default();
    assert_eq!(
        help_bar_content(&state, &snap, &inv, None).1,
        "View recent sales data for this merchandise."
    );
    let stop = screen(AhScreen::SaleMenu { slot: 0, cursor: 1 });
    assert_eq!(
        help_bar_content(&stop, &snap, &inv, None).1,
        "Merchandise currently on auction. Press the confirm button to remove from auction."
    );
}

#[test]
fn a_listing_of_another_market_dims_both_rows_and_explains_stop_sale() {
    let snap = listing_snapshot(LA_THEINE);
    let inv = AuctionSellInventory::default();
    let ph = screen(AhScreen::SaleMenu { slot: 0, cursor: 0 });
    let model = model_of(&ph, &snap);
    assert_eq!(model.dock.as_ref().unwrap().disabled, [0, 1]);
    assert_eq!(
        help_bar_content(&ph, &snap, &inv, None).1,
        "View recent sales data for this merchandise."
    );
    let stop = screen(AhScreen::SaleMenu { slot: 0, cursor: 1 });
    assert_eq!(
        help_bar_content(&stop, &snap, &inv, None).1,
        "This merchandise is on auction in another country and cannot be removed from auction here."
    );
    let list = dock_list(model.dock.as_ref().unwrap());
    assert!(list.rows.iter().all(|row| !row.enabled));
}

#[test]
fn the_stop_sale_question_names_no_item_and_keeps_the_list_and_card() {
    let state = screen(AhScreen::StopSaleConfirm {
        slot: 0,
        cursor: YesNo::No,
    });
    let snap = listing_snapshot(SOUTHERN_SANDORIA);
    let model = model_of(&state, &snap);
    let confirm = model.confirm.as_ref().expect("question");
    assert_eq!(confirm.text, "Remove merchandise from auction?");
    assert_eq!(confirm.cursor, YesNo::No);
    assert_eq!(confirm.labels, [CONFIRM_YES, CONFIRM_NO]);
    assert!(model.list.visible && !model.list.focused);
    assert_eq!(
        (model.detail, model.card),
        (Some(4148), Some(CardPlace::BelowList))
    );
    let dock = model.dock.as_ref().unwrap();
    assert_eq!((dock.cursor, dock.active_tab), (None, Some(2)));
    let (title, help) = help_bar_content(&state, &snap, &AuctionSellInventory::default(), None);
    assert_eq!((title.as_str(), help.as_str()), ("Auction", ""));
}

/// After a removal the list keeps its slot rows with the cursor bar, the
/// pink empty line and an empty card.
#[test]
fn an_emptied_sales_status_keeps_its_slots_card_and_pink_line() {
    let state = screen(AhScreen::SalesStatus { cursor: 0 });
    let snap = SceneSnapshot::default();
    let model = model_of(&state, &snap);
    assert_eq!(model.list.rows.len(), SALES_SLOTS);
    assert!(model.list.focused && model.list.rows[0].is_cursor);
    assert_eq!(model.list.empty_text, SALES_STATUS_EMPTY);
    let (_, color, _) = text_value(Role::ListEmpty, &model, "", &[]);
    assert_eq!(color, STACK_ROW_NAME);
    assert_eq!(
        (model.detail, model.card),
        (None, Some(CardPlace::BelowList))
    );
}

#[test]
fn a_listings_price_history_keeps_the_auction_title_and_root_menu() {
    let state = screen(AhScreen::History {
        return_to: HistoryReturn::SalesStatus { slot: 0 },
    });
    let mut snap = listing_snapshot(SOUTHERN_SANDORIA);
    snap.auction.history = kuluu_snapshot::AuctionHistory::Empty(kuluu_snapshot::AhHistoryView {
        item_id: 4148,
        category: 33,
        ..Default::default()
    });
    let model = model_of(&state, &snap);
    assert_eq!(mode_label(&state), "Auction");
    let dock = model.dock.as_ref().unwrap();
    assert_eq!((dock.cursor, dock.active_tab), (None, Some(2)));
    let hist = model.hist.as_ref().expect("history panel");
    assert!(hist.header.is_none());
    assert!(hist.full_box);
    let (text, _, _) = text_value(Role::HistRow(1), &model, "", &[]);
    assert_eq!(text, HISTORY_EMPTY);
    assert_eq!(model.detail, Some(4148));
    assert_eq!(
        help_bar_content(&state, &snap, &AuctionSellInventory::default(), None).1,
        HELP_HISTORY_TABLE
    );
}

// ---------------------------------------------------------------------------
// Price Set history panel
// ---------------------------------------------------------------------------

fn antidote_sales() -> Vec<AhSaleView> {
    vec![
        AhSaleView {
            price: 95,
            sell_date: 1_764_484_920,
            seller: "Surveythrr".into(),
            buyer: "Surveyfour".into(),
        },
        AhSaleView {
            price: 120,
            sell_date: 1_764_483_120,
            seller: "Surveyfour".into(),
            buyer: "Surveythrr".into(),
        },
    ]
}

fn price_set_state() -> AuctionScreenState {
    screen(AhScreen::SellPrice {
        sell: SellPick {
            inv_slot: 4,
            item_no: 4148,
            quantity: 1,
        },
        stack: false,
        spinner: DigitSpinner::price_set(PRICE_CAP),
    })
}

#[test]
fn price_set_history_has_no_title_and_heads_its_sales_older_first() {
    let state = price_set_state();
    let mut snap = SceneSnapshot::default();
    snap.auction.history = kuluu_snapshot::AuctionHistory::Entries(kuluu_snapshot::AhHistoryView {
        item_id: 4148,
        stack: false,
        open_listings: 0,
        category: 33,
        sales: antidote_sales(),
    });
    let model = model_of(&state, &snap);
    let hist = model.hist.as_ref().expect("history panel");
    let (name, count) = hist.header.clone().expect("header above the sales");
    assert!(name.starts_with("Medicines :"), "{name}");
    assert!(name.ends_with(&item_name(4148)), "{name}");
    assert_eq!(count, "[0]");
    let prices: Vec<u32> = hist.rows.iter().map(|sale| sale.price).collect();
    assert_eq!(prices, [120, 95], "the older sale comes first");
    assert_eq!(text_value(Role::HistHeaderCount, &model, "", &[]).0, "[0]");
    assert_eq!(mode_label(&state), "Price Set");
}

#[test]
fn price_set_history_without_sales_shows_only_the_empty_line() {
    let state = price_set_state();
    let mut snap = SceneSnapshot::default();
    snap.auction.history = kuluu_snapshot::AuctionHistory::Empty(kuluu_snapshot::AhHistoryView {
        item_id: 4148,
        category: 33,
        ..Default::default()
    });
    let model = model_of(&state, &snap);
    assert!(model.hist.as_ref().unwrap().header.is_none());
    assert_eq!(text_value(Role::HistHeader, &model, "", &[]).0, "");
    assert_eq!(
        text_value(Role::HistRow(0), &model, "", &[]).0,
        HISTORY_EMPTY
    );
    assert_eq!(model.card, None, "Price Set draws no item card");
}

#[test]
fn only_the_history_screen_gives_its_lines_a_fixed_height() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .insert_resource(screen(AhScreen::History {
            return_to: HistoryReturn::Catalog,
        }))
        .add_systems(Update, size_history_lines);
    let head = app.world_mut().spawn((AhHistHead, Node::default())).id();
    let line = app.world_mut().spawn((AhHistLine(0), Node::default())).id();
    app.update();
    let node = |app: &App, id| app.world().get::<Node>(id).unwrap().clone();
    assert_eq!(node(&app, line).height, pt(list_view::ROW_HEIGHT_PX));
    assert_eq!(node(&app, head).display, Display::None);
    app.insert_resource(price_set_state());
    app.update();
    assert_eq!(node(&app, line).height, Val::Auto);
    assert_eq!(node(&app, head).display, Display::Flex);
}

#[test]
fn the_bid_question_closes_the_price_field_and_keeps_current_gil() {
    let spinner = DigitSpinner::new(100);
    let asked = model_of(
        &screen(AhScreen::BidConfirm {
            item_no: 4148,
            stack: false,
            spinner: spinner.clone(),
            cursor: YesNo::No,
        }),
        &SceneSnapshot::default(),
    );
    assert!(asked.price.is_some_and(|p| !p.field_open));
    let setting = model_of(
        &screen(AhScreen::BidPrice {
            item_no: 4148,
            stack: false,
            spinner,
        }),
        &SceneSnapshot::default(),
    );
    assert!(setting.price.is_some_and(|p| p.field_open));
}

/// A question stands in the shared box past the compass and clock, so no
/// compass letter shows on its top edge. The Sell/Cancel rows keep the margin.
#[test]
fn a_question_stands_in_the_list_column_and_wraps_in_the_shared_box() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_auction_screen);
    app.update();
    let world = app.world_mut();
    let mut frames = world.query::<(Entity, &AhFrame, Has<menu_list::WrappedQuestion>)>();
    let (confirm, wraps) = frames
        .iter(world)
        .find(|(_, frame, _)| frame.0 == FrameId::Confirm)
        .map(|(entity, _, wraps)| (entity, wraps))
        .expect("the confirm frame");
    assert!(wraps);

    let show = |world: &mut World, text: &str| {
        let want = confirm_list(&ConfirmModel {
            text: text.into(),
            cursor: YesNo::No,
            labels: YES_NO_LABELS,
        });
        let mut frame = world.query::<(&mut Node, &mut MenuList)>();
        let (mut node, mut list) = frame.get_mut(world, confirm).expect("frame");
        present_confirm(&mut node, &mut list, Some(want));
        world.get::<Node>(confirm).expect("node").clone()
    };
    let asked = show(world, &bid_confirm_text("pair of cesti", 1));
    let mut want = Node::default();
    menu_list::shape_column_question_box(&mut want);
    assert_eq!(
        (
            asked.margin.left,
            asked.width,
            asked.min_width,
            asked.min_height
        ),
        (
            want.margin.left,
            want.width,
            want.min_width,
            want.min_height
        )
    );

    let plain = show(world, "");
    assert_eq!(
        (plain.margin.left, plain.width, plain.min_height),
        (Val::ZERO, Val::Auto, Val::Auto)
    );
    assert_eq!(plain.min_width, style::space::PANEL_WIDTH.val());
}

/// The Bid-side Price History keeps its form: the title in the mode label and
/// no header over the rows.
#[test]
fn bid_price_history_keeps_its_title_and_has_no_header() {
    let state = screen(AhScreen::History {
        return_to: HistoryReturn::Catalog,
    });
    let mut snap = SceneSnapshot::default();
    snap.auction.history = kuluu_snapshot::AuctionHistory::Entries(kuluu_snapshot::AhHistoryView {
        item_id: 4148,
        category: 33,
        sales: antidote_sales(),
        ..Default::default()
    });
    let model = model_of(&state, &snap);
    assert_eq!(mode_label(&state), "Price History");
    assert!(model.hist.as_ref().unwrap().header.is_none());
}

// ---------------------------------------------------------------------------
// Item card placement
// ---------------------------------------------------------------------------

#[test]
fn the_sell_list_card_stands_above_the_chat_and_prompts_move_it() {
    let inv = AuctionSellInventory {
        rows: vec![SellRow {
            inv_slot: 4,
            item_no: 4148,
            quantity: 1,
            sellable: true,
            depleted: false,
        }],
    };
    let sell = SellPick {
        inv_slot: 4,
        item_no: 4148,
        quantity: 1,
    };
    let snap = SceneSnapshot::default();
    let place = |at: AhScreen| {
        let state = screen(at);
        let model = frame_model(&state, &snap, &inv, None);
        (
            model.card,
            model.list.visible,
            mode_label(&state).to_string(),
        )
    };
    assert_eq!(
        place(AhScreen::SellList { cursor: 0 }),
        (Some(CardPlace::AboveChat), true, "Auction".into())
    );
    assert_eq!(
        place(AhScreen::SellConfirm {
            sell,
            stack: false,
            price: 5,
            cursor: YesNo::No,
        }),
        (None, true, String::new()),
        "the Sell/Cancel prompt draws no card"
    );
    let tint = |at: AhScreen| frame_model(&screen(at), &snap, &inv, None).list.rows[0].fixed_color;
    assert_eq!(
        tint(AhScreen::SellConfirm {
            sell,
            stack: false,
            price: 5,
            cursor: YesNo::No,
        }),
        Some(theme::PICKED_NAME),
        "the answered row reads orange"
    );
    assert_eq!(tint(AhScreen::SellList { cursor: 0 }), None);
    for at in [
        AhScreen::FeeConfirm {
            sell,
            stack: false,
            price: 5,
            cursor: YesNo::No,
        },
        AhScreen::PlaceConfirm {
            sell,
            stack: false,
            price: 5,
            cursor: YesNo::No,
        },
    ] {
        let state = screen(at);
        let model = frame_model(&state, &snap, &inv, None);
        assert_eq!(model.card, Some(CardPlace::BelowList));
        assert!(model.list.visible && !model.list.rows[0].is_cursor);
        assert_eq!(model.dock.as_ref().unwrap().active_tab, Some(1));
        assert_eq!(mode_label(&state), "");
    }
}

/// The list, history and above-chat card windows hide the compass and clock
/// while shown; the side menu and the question boxes leave them drawn.
#[test]
fn the_left_windows_cover_the_compass_and_clock() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_auction_screen);
    app.update();
    let world = app.world_mut();
    let mut frames = world.query::<(&AhFrame, Has<CoversCompassClock>)>();
    let mut covering: Vec<FrameId> = frames
        .iter(world)
        .filter(|(_, covers)| *covers)
        .map(|(frame, _)| frame.0)
        .collect();
    covering.sort_by_key(|frame| format!("{frame:?}"));
    assert_eq!(
        covering,
        [FrameId::DetailAboveChat, FrameId::Hist, FrameId::List]
    );
}

/// A list longer than its box reports its page to the shared scroll bar.
#[test]
fn a_long_list_reports_its_page_to_the_scroll_bar() {
    let inv = AuctionSellInventory {
        rows: (0..CATALOG_ROWS as u8 + 3)
            .map(|inv_slot| SellRow {
                inv_slot,
                item_no: 4148,
                quantity: 1,
                sellable: true,
                depleted: false,
            })
            .collect(),
    };
    let state = screen(AhScreen::SellList {
        cursor: inv.rows.len() - 1,
    });
    let model = frame_model(&state, &SceneSnapshot::default(), &inv, None);
    assert_eq!(
        model.list.page,
        list_box::AhListPage {
            start: 3,
            total: inv.rows.len(),
        }
    );
}

/// The list and the item card stand one width, the list's rows stand one row
/// height apart, and both cards are the shared icon-and-column card.
#[test]
fn the_list_and_the_cards_take_the_shared_boxes() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .add_systems(Startup, spawn_auction_screen);
    app.update();
    let world = app.world_mut();
    let mut frames = world.query::<(&AhFrame, &Node)>();
    let nodes: Vec<(FrameId, Node)> = frames
        .iter(world)
        .map(|(frame, node)| (frame.0, node.clone()))
        .collect();
    let node = |id: FrameId| {
        &nodes
            .iter()
            .find(|(frame, _)| *frame == id)
            .expect("frame")
            .1
    };

    let list = node(FrameId::List);
    assert_eq!(list.padding, list_view::list_box_padding());
    assert_eq!(list.row_gap, pt(0.0));
    let (card, ..) = detail_columns_frame();
    for id in [FrameId::Detail, FrameId::DetailAboveChat] {
        assert_eq!(node(id).width, card.width, "{id:?}");
        assert_eq!(node(id).flex_direction, FlexDirection::Row, "{id:?}");
    }
    let mut root = world.query_filtered::<&Node, With<AuctionScreenRoot>>();
    assert_eq!(root.single(world).expect("the column").width, card.width);
}

/// The help a category row draws at `path` and `cursor`, from `table`.
fn row_help(path: &[usize], cursor: usize, table: Option<&MenuTextTable>) -> String {
    let node = menu_children(path).unwrap()[cursor];
    category_help(path, &node, table)
}

#[test]
fn category_rows_read_their_line_from_the_help_table() {
    let mut rows = vec![String::new(); 1000];
    rows[523] = "View synthesis materials on auction.".into();
    rows[544] = "Rings, etc.".into();
    rows[570] = "View soups on auction.".into();
    let table = MenuTextTable::from_entries(rows);
    // Root > Materials, Armor > Rings, Food > Meals > Soups.
    assert_eq!(
        row_help(&[], 5, Some(&table)),
        "View synthesis materials on auction."
    );
    assert_eq!(row_help(&[1], 10, Some(&table)), "Rings, etc.");
    assert_eq!(row_help(&[6, 0], 3, Some(&table)), "View soups on auction.");
    // An empty entry and a row without an index fall back.
    assert_eq!(row_help(&[0], 0, Some(&table)), HELP_H2H);
    assert_eq!(row_help(&[0], 1, Some(&table)), HELP_SELECT_CATEGORY);
    // Without a table the observed wording stays.
    assert_eq!(row_help(&[], 0, None), "View weapons on auction.");
    assert_eq!(row_help(&[6], 0, None), HELP_MEALS);
}

#[test]
fn every_category_row_has_a_help_line() {
    fn walk(nodes: &'static [AhNode], missing: &mut Vec<&'static str>) {
        for node in nodes {
            if category_help_index(node).is_none() {
                missing.push(node.label());
            }
            if let AhNode::Menu { children, .. } = node {
                walk(children, missing);
            }
        }
    }
    let mut missing = Vec::new();
    walk(AH_CATEGORY_ROOT, &mut missing);
    assert!(missing.is_empty(), "rows without a help line: {missing:?}");
}

#[test]
#[ignore = "requires FFXI_DAT_PATH pointing at a retail-2026-09..11 install"]
fn installed_help_table_holds_each_category_line() {
    let root = ffxi_dat::archive::DatRoot::open(
        std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"),
    )
    .unwrap();
    let table = MenuTextTable::open_from_root(&root, ffxi_dat::menu_text::MENU_HELP_FILE_ID);
    let help = |path: &[usize], cursor| row_help(path, cursor, Some(&table));
    assert_eq!(help(&[], 0), "View weapons on auction.");
    assert_eq!(help(&[], 2), "View magic scrolls on auction.");
    assert_eq!(help(&[], 8), "View other miscellaneous items on auction.");
    assert_eq!(help(&[0], 0), HELP_H2H);
    assert_eq!(help(&[0], 13), "Musical instruments.");
    assert_eq!(
        help(&[0], 14),
        "Arrows, bullets, throwing weapons, tackle, etc."
    );
    assert_eq!(help(&[0, 14], 0), "View ammunition on auction.");
    assert_eq!(help(&[0, 14], 3), "View weapon grips on auction.");
    assert_eq!(help(&[1], 0), "Shields, etc.");
    assert_eq!(help(&[2], 5), "Display corsair dice.");
    assert_eq!(help(&[2], 6), "Display geomancer luopans.");
    assert_eq!(help(&[1], 2), "Necklaces, collars, and other neckwear.");
    assert_eq!(help(&[2], 4), "Display summoning pacts.");
    assert_eq!(help(&[5], 7), "View alchemy materials 2 on auction.");
    assert_eq!(help(&[6], 0), HELP_MEALS);
    assert_eq!(help(&[6], 1), HELP_INGREDIENTS);
    assert_eq!(help(&[6, 0], 6), "View drinks on auction.");
    assert_eq!(help(&[8], 2), "View miscellaneous items 3 on auction.");
    assert_eq!(help(&[8], 7), "View automaton parts on auction.");
}

#[test]
fn sell_rows_dim_an_augment_that_adds_ex() {
    const BRONZE_CAP: u16 = 12448;
    let mut snap = inventory_snapshot(&[(1, BRONZE_CAP, false), (2, BRONZE_CAP, false)]);
    snap.item_augment_headers = vec![kuluu_snapshot::ItemAugmentHeader {
        container: ffxi_proto::map::container::LOC_INVENTORY,
        slot: 1,
        item: BRONZE_CAP,
        kind: 2,
        sub_kind: 3,
        extdata: [2, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    }];
    let facts = HashMap::from([(
        BRONZE_CAP,
        ItemFacts {
            item_type: 5,
            flags: Some(0),
            ..Default::default()
        },
    )]);
    assert_eq!(
        sellable(&snap, &facts),
        [(BRONZE_CAP, false), (BRONZE_CAP, true)]
    );
}

#[test]
fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
    use crate::hud::row_budget_probe::{app, assert_budgeted, cases};
    for (window, scale) in cases() {
        let mut laid = app(window, scale);
        laid.insert_resource(SceneState::default())
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<EventLog>()
            .add_message::<ToastEvent>()
            .add_plugins(AuctionPresentationPlugin::new(Startup));
        for cursor in [0, SALES_SLOTS - 1, 0] {
            let mut screen = laid.world_mut().resource_mut::<AuctionScreenState>();
            screen.active = true;
            screen.screen = AhScreen::SalesStatus { cursor };
            let case = format!("{window} x{scale} cursor {cursor}");
            let visible = assert_budgeted::<AuctionScreenRoot>(
                &mut laid,
                scale,
                CATALOG_ROWS,
                list_view::ROW_HEIGHT_PX,
                &case,
            );
            let start = laid
                .world()
                .resource::<AuctionScreenState>()
                .sales_top(cursor);
            assert!(
                (start..start + visible).contains(&cursor),
                "{case}: {start}"
            );
        }
    }
}

/// Draws every row of the item card, as a weapon with a long description
/// does. A test app has no item DAT to take one from.
fn describe_at_length(mut texts: Query<(&AhText, &mut Text, &mut Node)>) {
    for (role, mut text, mut node) in &mut texts {
        if matches!(role.0, Role::DetailRow(_)) {
            text.0 = "DMG:120 Delay:504".to_string();
            node.display = Display::Flex;
        }
    }
}

/// The Price History screen with ten sales. Its lines and item card are inside
/// the screen up to UI Scale 1.5; at 2 the foot of the card may leave it.
#[test]
fn the_history_screen_is_clear_of_the_log_or_may_cover_it() {
    use crate::hud::left_stack_table::may_cover_from;
    use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};

    let from = may_cover_from("auction.rs");
    for (window, scale) in cases().filter(|(window, _)| window.y == 720) {
        let mut laid = app(window, scale);
        let mut state = SceneState::default();
        state.snapshot.auction.history =
            kuluu_snapshot::AuctionHistory::Entries(kuluu_snapshot::AhHistoryView {
                item_id: 4148,
                category: 33,
                sales: antidote_sales()
                    .into_iter()
                    .cycle()
                    .take(HISTORY_ROWS)
                    .collect(),
                ..Default::default()
            });
        laid.insert_resource(state)
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<EventLog>()
            .add_message::<ToastEvent>()
            .add_plugins(AuctionPresentationPlugin::new(Startup))
            .add_systems(
                PostUpdate,
                describe_at_length.before(bevy::ui::UiSystems::Prepare),
            );
        let case = format!("{window} x{scale}");
        let mut screen = laid.world_mut().resource_mut::<AuctionScreenState>();
        screen.active = true;
        screen.screen = AhScreen::History {
            return_to: HistoryReturn::Catalog,
        };
        settle(&mut laid);
        let target = window.as_vec2();
        let lines = rects::<With<AhHistLine>>(&mut laid);
        assert_eq!(lines.len(), HISTORY_ROWS, "{case}");
        for line in &lines {
            assert!(
                line.min.cmpge(Vec2::splat(-0.5)).all() && line.max.cmple(target + 0.5).all(),
                "{case}: {line:?}"
            );
        }
        // The item card is the lowest of the window's frames.
        let card = *rects::<With<AhFrame>>(&mut laid)
            .last()
            .expect("the item card");
        assert!(card.min.y < target.y, "{case}: {card:?}");
        if scale < 2.0 {
            assert!(card.max.cmple(target + 0.5).all(), "{case}: {card:?}");
        }
        if scale < from {
            assert_rows_clear(&mut laid, card, &[], 0.0, &case);
        }
    }
}

/// The two Price Set screens: the bid's with its item card, the sale's with
/// ten sales.
#[test]
fn the_price_set_screens_are_clear_of_the_log_or_may_cover_it() {
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    let bid = AhScreen::BidPrice {
        item_no: 4148,
        stack: false,
        spinner: DigitSpinner::price_set(PRICE_CAP),
    };
    let sale = AhScreen::SellPrice {
        sell: SellPick {
            inv_slot: 4,
            item_no: 4148,
            quantity: 1,
        },
        stack: false,
        spinner: DigitSpinner::price_set(PRICE_CAP),
    };
    let from = crate::hud::left_stack_table::may_cover_from("auction.rs");
    for (window, scale) in cases() {
        for price_set in [bid.clone(), sale.clone()] {
            let mut laid = app(window, scale);
            let mut state = SceneState::default();
            state.snapshot.auction.history =
                kuluu_snapshot::AuctionHistory::Entries(kuluu_snapshot::AhHistoryView {
                    item_id: 4148,
                    category: 33,
                    sales: antidote_sales()
                        .into_iter()
                        .cycle()
                        .take(HISTORY_ROWS)
                        .collect(),
                    ..Default::default()
                });
            laid.insert_resource(state)
                .init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .init_resource::<EventLog>()
                .add_message::<ToastEvent>()
                .add_plugins(AuctionPresentationPlugin::new(Startup))
                .add_systems(
                    PostUpdate,
                    describe_at_length.before(bevy::ui::UiSystems::Prepare),
                );
            let case = format!("{window} x{scale} {price_set:?}");
            let mut screen = laid.world_mut().resource_mut::<AuctionScreenState>();
            screen.active = true;
            screen.screen = price_set;
            assert_fixed::<AuctionScreenRoot>(&mut laid, window, scale, Some(from), &case);
        }
    }
}

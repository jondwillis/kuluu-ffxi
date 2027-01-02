use super::*;

#[test]
fn event_map_wire_preserves_authored_and_unknown_fields() {
    let open = serde_json::json!({"map_id": 234, "tutorial": true});
    let marker =
        serde_json::json!({"map_id": 234, "x_milli": -40211, "y_milli": -8110, "label": "Arva"});
    for (agent_type, old_type, new_type, payload, key, value) in [
        ("map_open", "MapOpen", "MapOpenOnSubmap", open, "submap", -1),
        (
            "map_marker_placed",
            "MapMarkerPlaced",
            "MapMarkerInSlot",
            marker,
            "slot",
            7,
        ),
    ] {
        for present in [false, true] {
            let mut fields = payload.clone();
            if present {
                fields[key] = value.into();
            }
            let viewer_type = if present { new_type } else { old_type };
            let expected = serde_json::json!({(viewer_type): fields});
            let decoded: wire::ViewerEvent = serde_json::from_value(expected.clone()).unwrap();
            assert_eq!(serde_json::to_value(decoded).unwrap(), expected);

            fields["type"] = agent_type.into();
            let agent: AgentEvent = serde_json::from_value(fields).unwrap();
            let viewer = event_to_viewer_event(agent).unwrap();
            assert_eq!(serde_json::to_value(viewer).unwrap(), expected);
        }
    }
}

#[test]
fn a_forced_move_reaches_the_viewer_as_a_self_reposition() {
    let target = Position {
        pos: Vec3 {
            x: 10.19,
            y: -117.2,
            z: 0.0,
        },
        heading: 64,
        ..Position::default()
    };
    let target_heading = target.heading;
    let event = event_to_viewer_event(AgentEvent::ForcedMove {
        mode: 0,
        target,
        duration_ms: 1000,
    });
    assert!(matches!(
        event,
        Some(wire::ViewerEvent::SelfRepositioned { pos, heading, reseat_camera: true })
            if pos.x == 10.19 && pos.y == -117.2 && heading == target_heading
    ));
}

#[test]
fn an_actor_pop_reaches_the_viewer() {
    assert!(matches!(
        event_to_viewer_event(AgentEvent::ActorPop {
            actor_id: 7,
            routine: *b"pop1",
        }),
        Some(wire::ViewerEvent::ActorPopped { actor_id: 7, routine }) if &routine == b"pop1"
    ));
}

#[test]
fn a_mog_house_exit_request_reaches_the_viewer() {
    assert!(matches!(
        event_to_viewer_event(AgentEvent::MogHouseExitRequested),
        Some(wire::ViewerEvent::MogHouseExitRequested)
    ));
}

#[test]
fn self_vitals_projection_distinguishes_unknown_zero_and_current_values() {
    let mut state = SessionState {
        char_id: Some(42),
        stage: Stage::InZone,
        ..Default::default()
    };
    let mut member = PartyMember {
        id: 42,
        act_index: 1,
        name: None,
        hp: 0,
        mp: 0,
        tp: 0,
        hp_pct: 0,
        mp_pct: 0,
        zone_no: 230,
        main_job: 0,
        main_job_lv: 0,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: false,
        is_alliance_leader: false,
        party_no: ffxi_proto::decode::NO_PARTY,
        is_level_sync: false,
        in_mog_house: false,
    };
    state.party.push(member.clone());
    let unknown = state_to_snapshot(&state);
    assert!(!unknown.self_vitals_ready);
    assert_eq!(
        (
            unknown.party[0].hp,
            unknown.party[0].mp,
            unknown.party[0].tp
        ),
        (0, 0, 0)
    );
    assert!(state.apply_event(&AgentEvent::PartyMemberUpdated {
        member: member.clone()
    }));
    let zero = state_to_snapshot(&state);
    assert!(zero.self_vitals_ready);
    assert_eq!(zero.party, unknown.party);
    member.hp = 25;
    member.mp = 12;
    member.tp = 390;
    member.hp_pct = 73;
    member.mp_pct = 40;
    state.apply_event(&AgentEvent::PartyMemberUpdated { member });
    let current = state_to_snapshot(&state);
    assert!(current.self_vitals_ready);
    let own = &current.party[0];
    assert_eq!(
        (own.hp, own.mp, own.tp, own.hp_pct, own.mp_pct),
        (25, 12, 390, 73, 40)
    );
    state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    let disconnected = state_to_snapshot(&state);
    assert!(!disconnected.self_vitals_ready);
    assert_eq!(disconnected.party, current.party);
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    let zoned = state_to_snapshot(&state);
    assert!(!zoned.self_vitals_ready);
    assert!(zoned.party.is_empty());
}

#[test]
fn self_vitals_projection_requires_a_present_nonzero_self_row() {
    let mut state = SessionState {
        self_vitals_ready: true,
        ..Default::default()
    };
    assert!(!state_to_snapshot(&state).self_vitals_ready);
    state.char_id = Some(0);
    assert!(!state_to_snapshot(&state).self_vitals_ready);
    state.char_id = Some(42);
    assert!(!state_to_snapshot(&state).self_vitals_ready);
}

#[test]
fn mount_is_read_from_the_animation_byte_not_the_stale_mount_index() {
    use ffxi_proto::decode::animation;

    // The index stays set after a dismount, so it alone would keep a
    // phantom mount under the player forever.
    assert_eq!(mount_to_wire(animation::NONE, 34), None);
    assert_eq!(mount_to_wire(animation::ATTACK, 17), None);

    // The chocobo status draws the chocobo whatever the index says.
    for index in [0, 2, 34] {
        assert!(matches!(
            mount_to_wire(animation::CHOCOBO, index),
            Some(wire::Mount::Chocobo { .. })
        ));
    }
    // The mount status never falls back to a chocobo, even on index 0 or 34:
    // a remote Raptor rider whose index reads 0 still rides a mount model.
    for index in [0, 2, 17, 34] {
        assert_eq!(
            mount_to_wire(animation::MOUNT, index),
            Some(wire::Mount::Other { mount_id: index })
        );
    }
}

#[test]
fn a_personal_chocobo_wears_its_parts_only_while_the_status_says_chocobo() {
    use ffxi_proto::decode::animation;

    let parts = personal_chocobo_mount(ffxi_proto::decode::ChocoboWords {
        index: 2,
        properties: [1 << 9 | 1, 0],
    });
    assert_eq!(
        parts,
        Some(wire::Mount::PersonalChocobo {
            race: 33,
            models: [1, 7, 0, 0, 0],
        })
    );
    let chocobo = mount_to_wire(animation::CHOCOBO, 0);
    assert_eq!(with_personal_parts(chocobo, parts), parts);
    assert_eq!(with_personal_parts(chocobo, None), chocobo);
    assert_eq!(with_personal_parts(None, parts), None);
    let other = mount_to_wire(animation::MOUNT, 2);
    assert_eq!(with_personal_parts(other, parts), other);
}

#[test]
fn snapshot_self_entity_carries_look() {
    const SELF_CHAR_ID: u32 = 7;
    let look = ffxi_proto::decode::LookData::Equipped {
        face: 3,
        race: 3,
        head: 0x011,
        body: 0x022,
        hands: 0x033,
        legs: 0x044,
        feet: 0x055,
        main: 0x066,
        sub: 0x077,
        ranged: 0x088,
    };

    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::Connected {
        account_id: 42,
        char_id: SELF_CHAR_ID,
        character: "Tester".into(),
        zone_id: 100,
    });
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            id: SELF_CHAR_ID,
            act_index: SELF_CHAR_ID as u16,
            kind: EntityKind::Pc,
            name: Some("Tester".into()),
            pos: Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            npc_state: None,
            char_flags: None,
            status: 0,
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        },
        pos_present: true,
    });
    s.apply_event(&AgentEvent::SelfLookUpdated { look });

    let snap = state_to_snapshot(&s);
    let self_entity = snap
        .entities
        .iter()
        .find(|e| Some(e.id) == snap.self_char_id)
        .expect("self entity present in snapshot");
    assert_eq!(self_entity.look, Some(look_to_wire(look)));
}

#[test]
fn action_started_carries_target_id() {
    for target_id in [Some(0xBEEFu32), None] {
        let mapped = event_to_viewer_event(AgentEvent::ActionStarted {
            actor_id: 0xCAFE,
            action_id: 220,
            action_kind: 4,
            target_id,
            result: None,
            animation: None,
            outcome: None,
            first_value: None,
            first_resolution: None,
        });
        assert!(matches!(
            mapped,
            Some(wire::ViewerEvent::ActionStarted { target_id: t, .. }) if t == target_id
        ));
    }
}

#[test]
fn action_started_keeps_absent_result_absent() {
    let hit_right = ffxi_proto::melee::MeleeResult {
        resolution: ffxi_proto::melee::ActionResolution::Hit,
        animation: ffxi_proto::melee::AttackAnimation::RightAttack,
        info: ffxi_proto::melee::ActionInfo::CRITICAL_HIT,
        hit_distortion: ffxi_proto::melee::HitDistortion::Heavy,
        knockback: ffxi_proto::melee::KnockbackLevel::Level2,
    };
    let crit = ffxi_proto::melee::ResultOutcome::from_wire(2, 3, 2);
    for result in [None, Some(hit_right)] {
        let mapped = event_to_viewer_event(AgentEvent::ActionStarted {
            actor_id: 0xCAFE,
            action_id: 0,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            target_id: Some(0xBEEF),
            result,
            animation: None,
            outcome: Some(crit),
            first_value: None,
            first_resolution: None,
        });
        assert!(matches!(
            mapped,
            Some(wire::ViewerEvent::ActionStarted {
                result: r,
                outcome: Some((2, 3, 2)),
                ..
            }) if r
                == result.map(|m| (m.resolution.to_wire(), m.animation.to_wire()))
        ));
    }
}

/// Status > Job Levels reads JOB_INFO levels and the main job; a session
/// without JOB_INFO projects none.
#[test]
fn job_levels_project_from_job_info() {
    let mut s = SessionState::default();
    assert!(state_to_snapshot(&s).job_levels.is_empty());
    let mut job_levels = [0u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE];
    job_levels[1] = 2;
    job_levels[2] = 1;
    s.job_info = Some(crate::state::JobInfoState {
        mjob_no: 1,
        sjob_no: 0,
        unlocked: 0,
        sub_job_unlocked: false,
        job_levels,
        equip_lock_slots: 0x0020,
        mastery_rank: 0,
        can_thumbs_up_mentor: 0,
        mentor_rank: 0,
        job_mastery_flags: 0,
        job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
    });
    let snap = state_to_snapshot(&s);
    assert_eq!(
        (snap.main_job, snap.job_levels[1], snap.job_levels[2]),
        (1, 2, 1)
    );
    assert_eq!(snap.job_levels.len(), job_levels.len());
    assert_eq!(snap.equip_lock_slots, 0x0020);
}

/// Every populated container crosses the wire (sorted by id, real
/// capacities), not just the main bag — the Mog House storage UI reads them.
#[test]
fn containers_project_sorted_with_capacities() {
    use crate::state::{ContainerInfo, ItemSlot};
    let mut s = SessionState::default();
    for (id, capacity, items) in [(4u8, 30u8, 1usize), (0, 30, 2), (1, 60, 0)] {
        let slots = (0..items)
            .map(|i| ItemSlot {
                index: i as u8 + 1,
                item_no: 4509,
                quantity: 3,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                price: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: (id == 0 && i == 0).then_some(12_345),
                ready: (id == 0 && i == 0).then_some(false),
            })
            .collect();
        s.inventory
            .containers
            .insert(id, ContainerInfo { capacity, slots });
    }
    // Known zero-capacity containers remain distinguishable from missing containers.
    s.inventory.containers.insert(
        9,
        ContainerInfo {
            capacity: 0,
            slots: Vec::new(),
        },
    );

    let out = project_containers(&s);
    assert_eq!(
        out.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![0, 1, 4, 9],
        "known containers remain sorted, including zero-capacity entries"
    );
    assert_eq!(out[1].capacity, 60);
    assert_eq!(out[0].items.len(), 2);
    assert_eq!(out[0].items[0].use_delay_end_vana_ts, Some(12_345));
    assert_eq!(out[0].items[0].ready, Some(false));
    assert_eq!(out[2].items[0].container, 4, "items tag their source bag");
    assert_eq!(out[3].capacity, 0);
    assert!(out[3].items.is_empty());
    assert!(!out.iter().any(|container| container.id == 8));
}

#[test]
fn inventory_projection_distinguishes_partial_complete_zero_and_missing() {
    use crate::state::{AgentEvent, ContainerInfo, ItemSlot};
    let mut state = SessionState::default();
    let missing = state_to_snapshot(&state);
    assert!(!missing.inventory_initial_load_complete);
    assert!(missing.container(1).is_none());
    state.inventory.containers.insert(
        1,
        ContainerInfo {
            capacity: 50,
            slots: Vec::new(),
        },
    );
    state
        .inventory
        .containers
        .insert(9, ContainerInfo::default());
    let partial = state_to_snapshot(&state);
    assert!(!partial.inventory_initial_load_complete);
    assert_eq!(partial.container(1).unwrap().capacity, 50);
    assert!(partial.container(1).unwrap().items.is_empty());
    assert_eq!(partial.container(9).unwrap().capacity, 0);
    assert!(partial.container(9).unwrap().items.is_empty());
    assert!(partial.container(8).is_none());
    state.apply_event(&AgentEvent::InventoryReady);
    let complete = state_to_snapshot(&state);
    assert!(complete.inventory_initial_load_complete);
    assert_eq!(partial.containers, complete.containers);
    state
        .inventory
        .containers
        .get_mut(&1)
        .unwrap()
        .slots
        .push(ItemSlot {
            index: 3,
            item_no: 536,
            quantity: 2,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            price: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        });
    let populated = state_to_snapshot(&state);
    assert!(populated.inventory_initial_load_complete);
    let item = &populated.container(1).unwrap().items[0];
    assert_eq!(
        (item.container, item.index, item.item_no, item.quantity),
        (1, 3, 536, 2)
    );
    assert!(populated.container(8).is_none());
}

#[test]
fn inventory_projection_preserves_existing_zone_and_disconnect_cache() {
    use crate::state::{AgentEvent, ContainerInfo};
    let mut state = SessionState::default();
    state.inventory.containers.insert(
        1,
        ContainerInfo {
            capacity: 50,
            slots: Vec::new(),
        },
    );
    state.apply_event(&AgentEvent::InventoryReady);
    let before = state_to_snapshot(&state);
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    let zoned = state_to_snapshot(&state);
    assert_eq!(zoned.zone_generation, before.zone_generation + 1);
    assert!(zoned.inventory_initial_load_complete);
    assert_eq!(zoned.containers, before.containers);
    state.apply_event(&AgentEvent::Disconnected {
        reason: "projection test".into(),
    });
    let disconnected = state_to_snapshot(&state);
    assert_eq!(disconnected.stage, wire::Stage::Disconnected);
    assert!(disconnected.inventory_initial_load_complete);
    assert_eq!(disconnected.containers, before.containers);
}

#[test]
fn storage_access_is_acquired_separately_and_invalidated_without_erasing_inventory_cache() {
    use crate::state::{AgentEvent, InventoryUpdate};
    let mut state = SessionState::default();
    let initial = state_to_snapshot(&state);
    assert!(initial.storage_access.is_none());
    assert!(initial.mh_2f_unlocked.is_none());
    state.apply_event(&AgentEvent::InventoryReady);
    assert!(state_to_snapshot(&state).storage_access.is_none());
    let facts = wire::StorageAccessFacts {
        legacy_display_capacities: vec![30, 50, 0, 0, 30, 29],
        satchel_selectable: true,
        locker_access: false,
    };
    state.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::Capacities {
            capacities: vec![30, 50, 0, 0, 0, 0],
        },
    });
    assert!(state.apply_event(&AgentEvent::StorageAccessUpdated {
        facts: facts.clone()
    }));
    assert!(!state.apply_event(&AgentEvent::StorageAccessUpdated {
        facts: facts.clone()
    }));
    state.apply_event(&AgentEvent::MogHouse2fUnlockUpdated { unlocked: false });
    assert!(initial.mh_guest.is_none());
    assert!(initial.mh_open.is_none());
    assert!(state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: true }));
    assert!(!state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: true }));
    assert!(state.apply_event(&AgentEvent::MogHouseOpenUpdated { open: true }));
    assert!(!state.apply_event(&AgentEvent::MogHouseOpenUpdated { open: true }));
    let acquired = state_to_snapshot(&state);
    assert_eq!(acquired.storage_access, Some(facts.clone()));
    assert_eq!(acquired.mh_2f_unlocked, Some(false));
    assert_eq!(acquired.mh_guest, Some(true));
    assert_eq!(acquired.mh_open, Some(true));
    assert_eq!(acquired.container(4).unwrap().capacity, 0);
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    let zoned = state_to_snapshot(&state);
    assert!(zoned.storage_access.is_none());
    assert!(zoned.mh_2f_unlocked.is_none());
    assert!(zoned.mh_guest.is_none());
    assert!(zoned.mh_open.is_none());
    assert!(zoned.inventory_initial_load_complete);
    assert_eq!(zoned.containers, acquired.containers);
    state.apply_event(&AgentEvent::StorageAccessUpdated {
        facts: facts.clone(),
    });
    state.apply_event(&AgentEvent::MogHouse2fUnlockUpdated { unlocked: true });
    state.apply_event(&AgentEvent::MogHouseGuestUpdated { guest: false });
    state.apply_event(&AgentEvent::MogHouseOpenUpdated { open: false });
    assert_eq!(state_to_snapshot(&state).storage_access, Some(facts));
    state.apply_event(&AgentEvent::Disconnected {
        reason: "storage acquisition test".into(),
    });
    let disconnected = state_to_snapshot(&state);
    assert!(disconnected.storage_access.is_none());
    assert!(disconnected.mh_2f_unlocked.is_none());
    assert!(disconnected.mh_guest.is_none());
    assert!(disconnected.mh_open.is_none());
    assert!(disconnected.inventory_initial_load_complete);
    assert_eq!(disconnected.containers, acquired.containers);
    assert!(!state.apply_event(&AgentEvent::Disconnected {
        reason: "repeat".into()
    }));
}

#[test]
fn goal_to_wire_covers_all_variants() {
    let cases = vec![
        (
            ReactorGoalSnapshot::Idle,
            matches_idle as fn(&wire::ReactorGoal) -> bool,
        ),
        (
            ReactorGoalSnapshot::Following {
                target_id: 0x42,
                distance: 3.0,
            },
            matches_following,
        ),
        (
            ReactorGoalSnapshot::Engaged {
                target_id: 0x99,
                attack_issued: true,
            },
            matches_engaged,
        ),
        (
            ReactorGoalSnapshot::Engaging {
                target_id: 0x99,
                attack_issued: false,
            },
            matches_engaging,
        ),
        (
            ReactorGoalSnapshot::Pathing {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                waypoints_remaining: 4,
            },
            matches_pathing,
        ),
        (
            ReactorGoalSnapshot::Banking {
                threshold: 60,
                mog_house_zoneline: 0xDEAD,
            },
            matches_banking,
        ),
    ];
    for (g, check) in cases {
        let w = goal_to_wire(&g);
        assert!(check(&w), "wire form of {g:?} failed shape-check ({w:?})");
    }
}

fn matches_idle(w: &wire::ReactorGoal) -> bool {
    matches!(w, wire::ReactorGoal::Idle)
}
fn matches_following(w: &wire::ReactorGoal) -> bool {
    matches!(w, wire::ReactorGoal::Following { target_id: 0x42, distance } if (distance - 3.0).abs() < f32::EPSILON)
}
fn matches_engaged(w: &wire::ReactorGoal) -> bool {
    matches!(
        w,
        wire::ReactorGoal::Engaged {
            target_id: 0x99,
            attack_issued: true
        }
    )
}
fn matches_engaging(w: &wire::ReactorGoal) -> bool {
    matches!(
        w,
        wire::ReactorGoal::Engaging {
            target_id: 0x99,
            attack_issued: false
        }
    )
}
fn matches_pathing(w: &wire::ReactorGoal) -> bool {
    match w {
        wire::ReactorGoal::Pathing {
            x,
            y,
            z,
            waypoints_remaining,
        } => {
            (*x - 1.0).abs() < f32::EPSILON
                && (*y - 2.0).abs() < f32::EPSILON
                && (*z - 3.0).abs() < f32::EPSILON
                && *waypoints_remaining == 4
        }
        _ => false,
    }
}
fn matches_banking(w: &wire::ReactorGoal) -> bool {
    matches!(
        w,
        wire::ReactorGoal::Banking {
            threshold: 60,
            mog_house_zoneline: 0xDEAD
        }
    )
}

#[test]
fn reconnect_to_wire_passes_through() {
    let r = ReconnectInfo {
        downtime_ms: 1234,
        at_unix_ms: 1_700_000_001_000,
    };
    let w = reconnect_to_wire(&r);
    assert_eq!(w.downtime_ms, 1234);
    assert_eq!(w.at_unix_ms, 1_700_000_001_000);
}

#[test]
fn state_to_snapshot_populates_v2_fields() {
    let s = SessionState {
        character: Some("Sylvie".into()),
        zone_id: Some(230),
        current_goal: Some(ReactorGoalSnapshot::Engaged {
            target_id: 0xCAFE,
            attack_issued: true,
        }),
        last_reconnect: Some(ReconnectInfo {
            downtime_ms: 800,
            at_unix_ms: 1_700_000_002_000,
        }),
        ..Default::default()
    };

    let snap = state_to_snapshot(&s);
    assert_eq!(snap.char_name.as_deref(), Some("Sylvie"));
    assert_eq!(snap.zone_id, Some(230));

    match snap.current_goal {
        Some(wire::ReactorGoal::Engaged {
            target_id,
            attack_issued,
        }) => {
            assert_eq!(target_id, 0xCAFE);
            assert!(attack_issued);
        }
        other => panic!("goal: {other:?}"),
    }

    let rc = snap.last_reconnect.expect("last_reconnect");
    assert_eq!(rc.downtime_ms, 800);
    assert_eq!(rc.at_unix_ms, 1_700_000_002_000);

    let snap2 = state_to_snapshot(&s);
    assert!(
        snap2.producer_monotonic_ms >= snap.producer_monotonic_ms,
        "producer_monotonic_ms must be monotonic across snapshots; \
             got {} then {}",
        snap.producer_monotonic_ms,
        snap2.producer_monotonic_ms,
    );
}

#[test]
fn state_to_snapshot_v2_fields_default_empty() {
    let s = SessionState::default();
    let snap = state_to_snapshot(&s);
    assert!(snap.current_goal.is_none());
    assert!(snap.last_reconnect.is_none());

    let snap2 = state_to_snapshot(&s);
    assert!(
        snap2.producer_monotonic_ms >= snap.producer_monotonic_ms,
        "monotonic violation: {} then {}",
        snap.producer_monotonic_ms,
        snap2.producer_monotonic_ms,
    );
}

#[test]
fn check_result_crosses_the_wire_boundary() {
    let mut s = SessionState::default();
    assert!(state_to_snapshot(&s).check.is_none());

    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(0, 17440), (15, 13465)],
        augment_headers: vec![],
    });
    s.apply_event(&AgentEvent::CheckGeneralReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        main_job: 1,
        sub_job: 13,
        main_job_lv: 75,
        sub_job_lv: 37,
        master_lv: 0,
        linkshell: "Kuluu".into(),
        linkshell_icon: Some(kuluu_snapshot::CheckLinkshellIcon {
            item_id: 513,
            rgb: [147; 3],
        }),
        ballista: None,
    });
    let snap = state_to_snapshot(&s);
    let c = snap.check.expect("check result on the wire");
    assert_eq!(c.target_id, 0xCAFE);
    assert_eq!(c.equipped[0], Some(17440));
    assert_eq!(c.equipped[15], Some(13465));
    assert_eq!(c.equipped[1], None);
    assert_eq!((c.main_job, c.main_job_lv), (1, 75));
    assert_eq!((c.sub_job, c.sub_job_lv), (13, 37));
    assert_eq!(c.linkshell, "Kuluu");
    let icon = c.linkshell_icon.unwrap();
    assert_eq!((icon.item_id, icon.rgb), (513, [147; 3]));
}

#[test]
fn check_message_and_bazaar_cross_the_wire_boundary() {
    let mut s = SessionState::default();
    let snap = state_to_snapshot(&s);
    assert!(snap.check_message.is_none());
    assert!(snap.bazaar.is_none());

    s.apply_event(&AgentEvent::CheckMessageReceived {
        name: "Aliya".into(),
        message: "Sneak oil 2k".into(),
        own: false,
    });
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Aliya".into(),
    });
    s.apply_event(&AgentEvent::BazaarItemReceived {
        index: 3,
        item_no: 4096,
        quantity: 5,
        price: 1000,
        tax_rate: 500,
    });

    let snap = state_to_snapshot(&s);
    let m = snap.check_message.expect("inspect message on the wire");
    assert_eq!(
        (m.name.as_str(), m.message.as_str()),
        ("Aliya", "Sneak oil 2k")
    );

    let b = snap.bazaar.expect("bazaar on the wire");
    assert_eq!(b.seller_id, 0xCAFE);
    assert_eq!(b.seller_name, "Aliya");
    assert_eq!(b.items.len(), 1);
    let row = b.items[0];
    assert_eq!(
        (row.index, row.item_no, row.quantity, row.price),
        (3, 4096, 5, 1000)
    );
    // 5% zone tax, applied by the consumer rather than stored pre-taxed.
    assert_eq!(row.total_price(2), 2100);
}

#[test]
fn auction_sales_slot_counts_agree() {
    assert_eq!(wire::AH_SALES_SLOT_COUNT, crate::state::AUCTION_SLOTS);
}

#[test]
fn auction_state_crosses_the_wire_boundary() {
    use crate::state::{
        AhCatalogView, AhFeeQuote, AhHistoryView, AhListingView, AhSaleStatus, AhSaleView,
        AuctionBusy, AuctionHistory, AuctionState, AUCTION_SLOTS,
    };

    let mut s = SessionState::default();
    assert_eq!(state_to_snapshot(&s).auction, wire::AuctionUi::default());

    let mut sales_status: [Option<AhSaleStatus>; AUCTION_SLOTS] = Default::default();
    sales_status[6] = Some(AhSaleStatus {
        stat: 1,
        item_no: 4570,
        quantity: 12,
        price: 1_180,
        market_no: 4,
        timestamp: 1_700_000_100,
    });
    s.auction = AuctionState {
        open: true,
        open_generation: 3,
        browse: Some(AhCatalogView {
            category: 7,
            total: 2,
            listings: vec![
                AhListingView {
                    item_id: 4570,
                    singles_for_sale: 14,
                    stacks_for_sale: Some(3),
                },
                AhListingView {
                    item_id: 17440,
                    singles_for_sale: 0,
                    stacks_for_sale: None,
                },
            ],
        }),
        history: AuctionHistory::Entries(AhHistoryView {
            item_id: 4570,
            stack: true,
            open_listings: 3,
            category: 7,
            sales: vec![AhSaleView {
                price: 1_180,
                sell_date: 1_700_000_000,
                seller: "Aliya".into(),
                buyer: "Sylvie".into(),
            }],
        }),
        sales_status,
        fee_quote: Some(AhFeeQuote {
            fee: 9,
            inventory_slot: 5,
            item_no: 4570,
            stack: true,
            asking_price: 1_180,
        }),
        busy: Some(AuctionBusy::PlacingBid),
        bid_unanswered: true,
    };

    let a = state_to_snapshot(&s).auction;
    assert!(a.open);
    assert_eq!(a.busy, Some(wire::AuctionBusy::PlacingBid));
    assert!(a.bid_unanswered);

    let b = a.browse.expect("catalog on the wire");
    assert_eq!((b.category, b.total), (7, 2));
    assert_eq!(b.listings.len(), 2);
    assert_eq!(
        (
            b.listings[0].item_id,
            b.listings[0].singles_for_sale,
            b.listings[0].stacks_for_sale
        ),
        (4570, 14, Some(3))
    );
    assert_eq!(
        b.listings[1].stacks_for_sale, None,
        "unstackable stays None"
    );

    let wire::AuctionHistory::Entries(h) = a.history else {
        panic!("history on the wire")
    };
    assert_eq!(
        (h.item_id, h.stack, h.open_listings, h.category),
        (4570, true, 3, 7)
    );
    assert_eq!(h.sales.len(), 1);
    assert_eq!(
        (
            h.sales[0].price,
            h.sales[0].seller.as_str(),
            h.sales[0].buyer.as_str()
        ),
        (1_180, "Aliya", "Sylvie")
    );

    assert!(a.sales_status[..6].iter().all(Option::is_none));
    let slot = a.sales_status[6].expect("sales slot on the wire");
    assert_eq!(
        (
            slot.stat,
            slot.item_no,
            slot.quantity,
            slot.price,
            slot.timestamp
        ),
        (1, 4570, 12, 1_180, 1_700_000_100)
    );

    let q = a.fee_quote.expect("fee quote on the wire");
    assert_eq!(
        (q.fee, q.inventory_slot, q.item_no, q.stack, q.asking_price),
        (9, 5, 4570, true, 1_180)
    );
}

#[test]
fn myroom_crosses_the_wire_boundary() {
    let mut s = SessionState::default();
    assert!(state_to_snapshot(&s).myroom.is_none());

    s.myroom = Some(crate::state::MyRoomInfo {
        model: 615,
        sub_map: 2,
        exit_bit: 1,
    });
    let snap = state_to_snapshot(&s);
    // exit_bit stays session-side: the exit menu is DialogState-driven.
    assert_eq!(
        snap.myroom,
        Some(wire::MyRoom {
            model: 615,
            sub_map: 2
        })
    );
}

#[test]
fn resolve_equipment_joins_equipment_against_inventory() {
    use crate::state::{ContainerInfo, EquippedRef, ItemSlot};
    let mut s = SessionState::default();

    let mut inv0 = ContainerInfo::default();
    inv0.slots.push(ItemSlot {
        index: 3,
        item_no: 16448,
        quantity: 1,
        locked: false,
        unselectable: false,
        lock_flg: 0,
        price: 0,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
    });
    s.inventory.containers.insert(0, inv0);

    s.equipment[0] = Some(EquippedRef {
        container: 0,
        container_index: 3,
    });

    s.equipment[4] = Some(EquippedRef {
        container: 0,
        container_index: 99,
    });

    let snap = state_to_snapshot(&s);
    assert_eq!(snap.equipped[0], Some(16448), "main slot resolves");
    assert_eq!(snap.equipped[4], None, "dangling ref → None");
    assert_eq!(snap.equipped[5], None, "empty slot → None");

    assert_eq!(
        snap.equipped_refs[0],
        Some(wire::EquippedRef {
            container: 0,
            container_index: 3
        })
    );
    assert_eq!(
        snap.equipped_refs[4],
        Some(wire::EquippedRef {
            container: 0,
            container_index: 99
        })
    );
    let mut same_item = s.inventory.containers[&0].slots[0].clone();
    same_item.index = 1;
    s.inventory.containers.insert(
        8,
        ContainerInfo {
            slots: vec![same_item],
            ..Default::default()
        },
    );
    s.equipment[0] = Some(EquippedRef {
        container: 8,
        container_index: 1,
    });
    let swapped = state_to_snapshot(&s);
    assert_eq!(swapped.equipped[0], snap.equipped[0]);
    assert_eq!(
        swapped.equipped_refs[0],
        Some(wire::EquippedRef {
            container: 8,
            container_index: 1
        })
    );

    assert_eq!(snap.equipped.len(), 16);
}

#[test]
fn equip_cleared_resets_all_slots() {
    use crate::state::EquippedRef;
    let mut s = SessionState::default();

    for cell in s.equipment.iter_mut() {
        *cell = Some(EquippedRef {
            container: 0,
            container_index: 0,
        });
    }
    s.apply_event(&AgentEvent::EquipCleared);
    assert!(s.equipment.iter().all(|c| c.is_none()));
    assert_eq!(state_to_snapshot(&s).equipped_refs, [None; 16]);
}

/// Bytecode for one `LOADEVENTSCHEDULER2` (0x45) carrying the screen
/// fade-out tag, followed by EXECEND. The file operand has to be a reference
/// (bit 0x8000) because `getworkofs` reads a bare small literal out of the
/// work array, not as an immediate.
fn fade_out_block(event_id: u16) -> ffxi_dat::event_dat::EventBlock {
    const OP_LOADEVENTSCHEDULER2: u8 = 0x45;
    const REFERENCE_FLAG: u16 = 0x8000;
    /// 30704 + 200 == `ffxi_event::SCHEDULER_FADE_DAT_ID`, the pair every
    /// authored fade call site resolves to.
    const FADE_WORK_OPERAND: u32 = 200;

    let width = ffxi_event::opcode_meta::OPCODE_META[OP_LOADEVENTSCHEDULER2 as usize].size;
    let mut code = vec![0u8; width as usize];
    code[0] = OP_LOADEVENTSCHEDULER2;
    code[1..3].copy_from_slice(&REFERENCE_FLAG.to_le_bytes());
    code[3..7].copy_from_slice(&ffxi_event::ActorLookup::EVENT_ENTITY.0.to_le_bytes());
    code[7..11].copy_from_slice(&ffxi_event::ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
    code[11..15].copy_from_slice(&ffxi_event::SCHEDULER_TAG_FADE_OUT);
    code.push(0x21);

    ffxi_dat::event_dat::EventBlock {
        actor: 0,
        event_ids: vec![event_id],
        event_offsets: vec![0],
        references: vec![FADE_WORK_OPERAND],
        event_data: code,
    }
}

/// A one-entry dialog DAT: the VM needs a string table to run, but a
/// choreography-only script never reads it.
fn empty_strings() -> ffxi_dat::dmsg::StringDat {
    const TEXT_XOR: u8 = 0x80;
    const OFFSET_XOR: u32 = 0x8080_8080;
    const MAGIC_BASE: u32 = 0x1000_0000;
    let entry: &[u8] = b" ";
    let table_size = 4u32;
    let mut buf = Vec::new();
    buf.extend_from_slice(&(MAGIC_BASE + table_size + entry.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(table_size ^ OFFSET_XOR).to_le_bytes());
    buf.extend(entry.iter().map(|b| b ^ TEXT_XOR));
    ffxi_dat::dmsg::StringDat::parse(&buf).expect("synthetic dialog DAT parses")
}

/// The full channel: a cue the VM emits reaches the renderer as a
/// `ViewerEvent`, with the FourCC the emitter exported still matching what
/// a consumer would match on. Re-typing `b"fdo0"` here would defeat the
/// point — the guard is that both sides name `SCHEDULER_TAG_FADE_OUT`.
#[test]
fn a_fade_cue_from_the_vm_arrives_as_a_viewer_event() {
    use crate::event_dialog::{resolve_cue, CutsceneScope, EventSessionExit};

    const EVENT_ID: u16 = 599;
    const NPC_ID: u32 = 0x010E_602F;

    let block = fade_out_block(EVENT_ID);
    let strings = empty_strings();
    let mut runner = ffxi_event::DialogRunner::start(&block, EVENT_ID, 0, Vec::new())
        .expect("block authors the event");
    let step = runner.advance(None, &strings);
    assert!(
        matches!(step, ffxi_event::DialogStep::Ended { .. }),
        "the initial fade requests completion before selected dispatch: {step:?}"
    );

    let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
    let mut scope = CutsceneScope::default();
    scope.start(crate::event_dialog::agent_event_id(NPC_ID, EVENT_ID), &tx);
    for cue in runner.take_cues() {
        scope.push(resolve_cue(cue, NPC_ID, 0, 0), &tx);
    }
    scope.end(EventSessionExit::ScriptEnded, &tx);

    let mut viewer = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        viewer.extend(event_to_viewer_event(ev));
    }

    assert!(
        matches!(
            viewer.first(),
            Some(wire::ViewerEvent::CutsceneStarted { .. })
        ),
        "the session start opens the channel: {viewer:?}"
    );
    assert!(
        matches!(viewer.last(), Some(wire::ViewerEvent::CutsceneEnded)),
        "and the session end closes it: {viewer:?}"
    );
    let fade = viewer.iter().find(|ev| {
        matches!(
            ev,
            wire::ViewerEvent::Cutscene {
                cue: wire::CutsceneCue::Scheduler { .. }
            }
        )
    });
    let Some(wire::ViewerEvent::Cutscene { cue }) = fade else {
        panic!("no scheduler cue crossed the wire: {viewer:?}");
    };
    assert_eq!(
        *cue,
        wire::CutsceneCue::Scheduler {
            dat_id: ffxi_event::SCHEDULER_FADE_DAT_ID,
            actor: wire::CutsceneActor::Entity { server_id: NPC_ID },
            partner: wire::CutsceneActor::LocalPlayer,
            // The emitter's const, never a re-typed b"fdo0": that identity
            // is the whole contract this test pins.
            tag: ffxi_event::SCHEDULER_TAG_FADE_OUT,
            duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
        }
    );
}
#[test]
fn learned_receipts_project_unknown_empty_positive_and_lifecycle_without_fabrication() {
    let mut state = SessionState::default();
    let snapshot = state_to_snapshot(&state);
    assert!(!snapshot.spells_known_received && !snapshot.command_data_received);
    assert_eq!(snapshot.job_traits_known, None);
    state.apply_event(&AgentEvent::Connected {
        account_id: 2,
        char_id: 42,
        character: "Self".into(),
        zone_id: 100,
    });
    state.apply_event(&AgentEvent::StageChanged {
        stage: Stage::InZone,
    });
    state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![] });
    state.apply_event(&AgentEvent::CommandDataUpdated {
        weapon_skills: vec![],
        job_abilities: vec![],
        pet_abilities: vec![],
        traits: Some(vec![]),
    });
    let empty = state_to_snapshot(&state);
    assert!(empty.spells_known_received && empty.command_data_received);
    assert_eq!(empty.job_traits_known, Some(vec![]));
    state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![1] });
    state.apply_event(&AgentEvent::CommandDataUpdated {
        weapon_skills: vec![32],
        job_abilities: vec![16],
        pet_abilities: vec![3],
        traits: Some(vec![7]),
    });
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 101,
        myroom: None,
        mog_zone_flag: false,
    });
    let zoned = state_to_snapshot(&state);
    assert!(zoned.spells_known_received && zoned.command_data_received);
    assert_eq!(zoned.job_traits_known, Some(vec![7]));
    assert_eq!(zoned.spells_known, [1]);
    assert_eq!(zoned.weaponskills_known, [32]);
    assert_eq!(zoned.job_abilities_known, [16]);
    assert_eq!(zoned.pet_abilities_known, [3]);
    state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    let disconnected = state_to_snapshot(&state);
    assert!(!disconnected.spells_known_received && !disconnected.command_data_received);
    assert_eq!(disconnected.job_traits_known, None);
    assert_eq!(disconnected.weaponskills_known, [32]);
    state.apply_event(&AgentEvent::CommandDataUpdated {
        weapon_skills: vec![16],
        job_abilities: vec![],
        pet_abilities: vec![],
        traits: None,
    });
    let legacy = state_to_snapshot(&state);
    assert!(!legacy.command_data_received);
    assert_eq!(legacy.job_traits_known, None);
    assert_eq!(legacy.weaponskills_known, [16]);
}

#[test]
fn genuine_status_receipt_is_projected_without_display_inference() {
    for receipt in [None, Some(0), Some(1)] {
        let state = crate::state::SessionState {
            self_server_status: 5,
            received_self_server_status: receipt,
            ..Default::default()
        };
        let snapshot = state_to_snapshot(&state);
        assert_eq!(snapshot.received_self_server_status, receipt);
        assert_eq!(snapshot.self_server_status, 5);
    }
}

#[test]
fn mount_catalog_projection_preserves_unknown_empty_and_acquired_ids() {
    for mounts in [None, Some(vec![]), Some(vec![0, 7, 63])] {
        let mut state = crate::state::SessionState {
            char_id: Some(7),
            stage: crate::state::Stage::InZone,
            mounts_known: mounts.clone(),
            self_mount_id: 2,
            ..Default::default()
        };
        assert_eq!(state_to_snapshot(&state).mounts_known, mounts);
        state.apply_event(&crate::state::AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        });
        assert_eq!(state_to_snapshot(&state).mounts_known, mounts);
        state.apply_event(&crate::state::AgentEvent::Disconnected {
            reason: "fixture".into(),
        });
        assert_eq!(state_to_snapshot(&state).mounts_known, None);
    }
}

#[test]
fn magic_mode_receipts_project_independently_from_legacy_main_job() {
    for (form, job) in [
        (None, None),
        (Some(0), None),
        (None, Some(0)),
        (Some(31), Some(23)),
        (Some(u16::MAX), Some(u8::MAX)),
    ] {
        let state = crate::state::SessionState {
            received_self_login_form: form,
            received_clistatus_main_job: job,
            ..Default::default()
        };
        let snapshot = state_to_snapshot(&state);
        assert_eq!(
            (
                snapshot.received_self_login_form,
                snapshot.received_clistatus_main_job
            ),
            (form, job)
        );
        assert_eq!(snapshot.main_job, 0);
    }
}
#[test]
fn genuine_effect_slots_project_without_substituting_status_icons() {
    let mut effects = [None; 32];
    effects[0] = Some(0);
    effects[31] = Some(1023);
    for receipt in [None, Some([None; 32]), Some(effects)] {
        let state = crate::state::SessionState {
            received_self_status_effects: receipt,
            status_icons: vec![47, 229],
            ..Default::default()
        };
        assert_eq!(
            state_to_snapshot(&state).received_self_status_effects,
            receipt
        );
    }
}
#[test]
fn admission_receipts_project_independently_from_legacy_sources() {
    let jobs = kuluu_snapshot::CliStatusJobContext {
        main_job: 255,
        main_level: 254,
        sub_job: 253,
        sub_level: 252,
    };
    for present in [false, true] {
        let state = crate::state::SessionState {
            received_clistatus_jobs: present.then_some(jobs),
            ability_recasts_received: present,
            received_miscdata_job_operands: present.then_some([65535; 24]),
            job_info: Some(crate::state::JobInfoState {
                mjob_no: 1,
                sjob_no: 0,
                unlocked: 0,
                sub_job_unlocked: false,
                job_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
                equip_lock_slots: 0,
                mastery_rank: 0,
                can_thumbs_up_mentor: 0,
                mentor_rank: 0,
                job_mastery_flags: 0,
                job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
            }),
            ability_recasts: vec![(1, 99)],
            ..Default::default()
        };
        let snapshot = state_to_snapshot(&state);
        assert_eq!(
            snapshot.received_clistatus_jobs,
            state.received_clistatus_jobs
        );
        assert_eq!(snapshot.ability_recasts_received, present);
        assert_eq!(
            snapshot.received_miscdata_job_operands,
            state.received_miscdata_job_operands
        );
        assert_eq!(snapshot.main_job, 1);
    }
}

#[test]
fn the_config_word_sets_the_own_seek_marker_only() {
    const SELF: u32 = 0x1111;
    const PEER: u32 = 0x2222;
    let entity = |id: u32, act_index: u16| Entity {
        id,
        act_index,
        kind: EntityKind::Pc,
        name: Some("Tester".into()),
        pos: Vec3::default(),
        heading: 0,
        hp_pct: Some(100),
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        name_vis: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: None,
        npc_state: None,
        char_flags: None,
        status: 0,
        mount_id: None,
        monstrosity: None,
        costume: None,
        job_master_display: None,
        ballista_info: None,
    };
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: SELF,
        character: "Tester".into(),
        zone_id: 100,
    });
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: entity(SELF, 1),
        pos_present: true,
    });
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: entity(PEER, 2),
        pos_present: true,
    });
    s.apply_event(&AgentEvent::ConfigWordReceived { word: 0x0800_8001 });
    let snap = state_to_snapshot(&s);
    let own = snap.entities.iter().find(|e| e.id == SELF).unwrap();
    let peer = snap.entities.iter().find(|e| e.id == PEER).unwrap();
    assert!(own.char_flags.lfg);
    assert!(!own.char_flags.auto_party);
    assert!(!peer.char_flags.lfg);

    s.apply_event(&AgentEvent::ConfigWordReceived { word: 0x0000_8000 });
    let snap = state_to_snapshot(&s);
    let own = snap.entities.iter().find(|e| e.id == SELF).unwrap();
    assert!(!own.char_flags.lfg, "autogroup alone does not show seek");
    assert!(!own.char_flags.auto_party);
}

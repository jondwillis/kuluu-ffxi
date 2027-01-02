use super::*;
use kuluu_snapshot::CHAT_HISTORY_CAP;

#[test]
fn voyage_disconnect_clears_snapshot_and_legacy_state_deserializes() {
    let voyage = kuluu_snapshot::Voyage {
        start: 123_456,
        duration: 897,
        reverse: true,
        route: 2,
    };
    let mut state = SessionState::default();
    state.apply_event(&AgentEvent::VoyageSynced { voyage });
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).voyage,
        Some(voyage)
    );
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into()
    }));
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).voyage,
        None
    );
    let mut old = serde_json::to_value(SessionState::default()).unwrap();
    old.as_object_mut().unwrap().remove("voyage");
    assert_eq!(
        serde_json::from_value::<SessionState>(old).unwrap().voyage,
        None
    );
}

#[test]
fn net_stats_clear_on_a_new_map_connection_zone_change_and_disconnect() {
    let sample = NetStats {
        send_bps: 10,
        recv_bps: 20,
        send_health: Some(0),
        recv_health: Some(0),
    };
    let mut state = SessionState::default();
    assert_eq!(state.net_stats, NetStats::default());

    // In-zone keeps the sample for the live map connection.
    state.apply_event(&AgentEvent::StageChanged {
        stage: Stage::InZone,
    });
    assert!(state.apply_event(&AgentEvent::NetStats { stats: sample }));
    assert_eq!(state.net_stats, sample);
    state.apply_event(&AgentEvent::StageChanged {
        stage: Stage::InZone,
    });
    assert_eq!(state.net_stats, sample);

    // A zone hop starts a new map connection and clears the old sample.
    assert!(state.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Zoning,
    }));
    assert_eq!(state.net_stats, NetStats::default());

    // A zone change clears it too.
    assert!(state.apply_event(&AgentEvent::NetStats { stats: sample }));
    assert!(state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    }));
    assert_eq!(state.net_stats, NetStats::default());

    // Disconnect clears it, so reentry shows the reset value until the new
    // connection publishes.
    assert!(state.apply_event(&AgentEvent::NetStats { stats: sample }));
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    }));
    assert_eq!(state.net_stats, NetStats::default());
}

#[test]
fn ballista_gauges_keep_the_first_reply_until_the_zone_changes() {
    let mut s = SessionState::default();
    let gauges = |stars| kuluu_snapshot::BallistaGauges {
        stars,
        ..Default::default()
    };
    assert!(s.apply_event(&AgentEvent::BallistaGaugesReceived { gauges: gauges(2) }));
    assert!(!s.apply_event(&AgentEvent::BallistaGaugesReceived { gauges: gauges(5) }));
    assert_eq!(s.ballista_gauges, Some(gauges(2)));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(286),
        to: 104,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.ballista_gauges, None);
    assert!(s.apply_event(&AgentEvent::BallistaGaugesReceived { gauges: gauges(5) }));
}

#[test]
fn weather_fold_sets_and_zone_change_clears() {
    let mut s = SessionState::default();
    assert_eq!(s.current_weather, None);
    s.apply_event(&AgentEvent::WeatherUpdated {
        weather_number: 6,
        transition_minutes: 0,
    });
    assert_eq!(s.current_weather, Some(6));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.current_weather, None);
}

// The fold half of the zone-in weather path: a WeatherUpdated applied after
// a ZoneChanged is kept, so the 0x00A weather is not re-cleared. The emit
// ordering that feeds it is pinned in session/mod.rs by
// `login_emits_zone_in_weather_after_the_zone_change`.
#[test]
fn zone_in_weather_survives_the_zone_change_clear() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 103,
        myroom: None,
        mog_zone_flag: false,
    });
    s.apply_event(&AgentEvent::WeatherUpdated {
        weather_number: 4,
        transition_minutes: 0,
    });
    assert_eq!(s.current_weather, Some(4));
}

/// Stand-up cancels leavegame server-side with no 0x053 cancel packet
/// (vendor/server/src/map/packets/s2c/0x053_systemmes.cpp); the heal→walk
/// transition folds in as LogoutCountdownCancelled and must drop a live
/// countdown. A cancel with nothing active is a no-op fold (no churn).
#[test]
fn logout_countdown_cancelled_clears_the_live_countdown() {
    let mut s = SessionState::default();
    assert!(!s.apply_event(&AgentEvent::LogoutCountdownCancelled));
    s.apply_event(&AgentEvent::LogoutCountdown {
        seconds_remaining: 25,
        shutdown: true,
    });
    assert_eq!(s.logout_countdown.map(|c| c.seconds_remaining), Some(25));
    assert!(s.apply_event(&AgentEvent::LogoutCountdownCancelled));
    assert_eq!(s.logout_countdown, None);
}

#[test]
fn widescan_list_builds_between_start_and_end_and_clears_on_zone_change() {
    let mut s = SessionState::default();
    let entry = |act: u16| WidescanEntry {
        act_index: act,
        level: 10,
        kind: 2,
        rel_x: 1,
        rel_z: 2,
        name: String::new(),
    };

    // An entry outside a build window is dropped (server frames every list).
    s.apply_event(&AgentEvent::WidescanEntryReceived { entry: entry(1) });
    assert!(s.widescan.entries.is_empty());

    s.apply_event(&AgentEvent::WidescanListStart);
    assert!(s.widescan.building);
    s.apply_event(&AgentEvent::WidescanEntryReceived { entry: entry(1) });
    s.apply_event(&AgentEvent::WidescanEntryReceived { entry: entry(2) });
    s.apply_event(&AgentEvent::WidescanListEnd);
    assert!(!s.widescan.building);
    assert_eq!(s.widescan.entries.len(), 2);

    // A fresh ListStart clears the previous list.
    s.apply_event(&AgentEvent::WidescanListStart);
    assert!(s.widescan.entries.is_empty());
    s.apply_event(&AgentEvent::WidescanEntryReceived { entry: entry(3) });
    s.apply_event(&AgentEvent::WidescanListEnd);
    assert_eq!(s.widescan.entries.len(), 1);

    let pos = WidescanPos {
        act_index: 3,
        x: 1.0,
        y: 2.0,
        z: 3.0,
    };
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: Some(pos) });
    assert_eq!(s.widescan.tracked, Some(pos));
    // State == Lose clears the tracked marker.
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: None });
    assert_eq!(s.widescan.tracked, None);

    // A local stop ignores late 0x0F5 positions until the next Track request.
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: Some(pos) });
    s.apply_event(&AgentEvent::WidescanTrackStopped);
    assert_eq!(s.widescan.tracked, None);
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: Some(pos) });
    assert_eq!(s.widescan.tracked, None);
    s.apply_event(&AgentEvent::WidescanTrackRequested);
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: Some(pos) });
    assert_eq!(s.widescan.tracked, Some(pos));
    s.apply_event(&AgentEvent::WidescanTrackUpdated { tracked: None });

    s.apply_event(&AgentEvent::WidescanListStart);
    s.apply_event(&AgentEvent::WidescanEntryReceived { entry: entry(4) });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(
        s.widescan,
        WidescanList::default(),
        "zone change clears widescan"
    );
}

#[test]
fn a_wide_scan_list_holds_one_entry_for_each_index_below_the_limit_in_ascending_order() {
    let mut s = SessionState::default();
    let entry = |act: u16, level: u8| WidescanEntry {
        act_index: act,
        level,
        kind: 0,
        rel_x: 1,
        rel_z: 2,
        name: "Aaaa".to_string(),
    };
    let held = |s: &SessionState| -> Vec<(u16, u8)> {
        s.widescan
            .entries
            .iter()
            .map(|e| (e.act_index, e.level))
            .collect()
    };

    s.apply_event(&AgentEvent::WidescanListStart);
    for (act, level) in [(0x8ff, 1), (0x400, 2), (7, 3), (0x900, 4), (0x400, 5)] {
        s.apply_event(&AgentEvent::WidescanEntryReceived {
            entry: entry(act, level),
        });
    }
    s.apply_event(&AgentEvent::WidescanListEnd);
    assert_eq!(held(&s), [(7, 3), (0x400, 5), (0x8ff, 1)]);
}

#[test]
fn widescan_tracking_ends_when_the_tracked_actor_despawns_nearby_only() {
    let place = |s: &mut SessionState, id: u32, x: f32| {
        let mut e = make_test_entity(id, Some("Forest Hare"), EntityKind::Mob);
        e.pos = Vec3 { x, y: 0.0, z: 0.0 };
        s.apply_event(&AgentEvent::EntityUpserted {
            entity: e,
            pos_present: true,
        });
    };
    let track = |s: &mut SessionState, act_index: u16| {
        s.apply_event(&AgentEvent::WidescanTrackRequested);
        s.apply_event(&AgentEvent::WidescanTrackUpdated {
            tracked: Some(WidescanPos {
                act_index,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
        });
    };
    let mut s = SessionState {
        char_id: Some(1),
        ..SessionState::default()
    };
    place(&mut s, 1, 0.0);
    place(&mut s, 60, 150.0);
    track(&mut s, 60);
    // Leaving view range keeps tracking and the stream.
    s.apply_event(&AgentEvent::EntityRemoved { id: 60 });
    assert!(s.widescan.tracked.is_some());
    // An unrelated nearby removal does not end it.
    place(&mut s, 61, 5.0);
    s.apply_event(&AgentEvent::EntityRemoved { id: 61 });
    assert!(s.widescan.tracked.is_some());
    // A nearby despawn ends it and late positions are ignored.
    place(&mut s, 60, 5.0);
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 60 }));
    assert_eq!(s.widescan.tracked, None);
    s.apply_event(&AgentEvent::WidescanTrackUpdated {
        tracked: Some(WidescanPos {
            act_index: 60,
            x: 1.0,
            y: 1.0,
            z: 1.0,
        }),
    });
    assert_eq!(s.widescan.tracked, None);
    // A new Track request after the cleanup tracks again.
    track(&mut s, 60);
    assert!(s.widescan.tracked.is_some());
}

#[test]
fn disconnect_clears_the_mog_house_floor_state() {
    let mut s = SessionState {
        char_id: Some(0xCAFE),
        ..Default::default()
    };
    let room = MyRoomInfo {
        model: 257,
        sub_map: 0,
        exit_bit: 1,
    };
    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 230,
        myroom: Some(room),
        mog_zone_flag: true,
    });
    assert!(s.self_in_mog_house());
    assert!(s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    }));
    assert_eq!(s.myroom, None);
    assert!(!s.mog_zone_flag);
    assert!(!s.self_in_mog_house());
}

#[test]
fn celestite_table_replaces_and_clears_on_a_zone_change_and_logout() {
    let mut s = SessionState::default();
    let mut table = ffxi_proto::trust_ascension::CelestiteTable::default();
    table.kind[0][0] = 1;
    let event = AgentEvent::CelestiteTableReceived {
        table: Box::new(table),
    };
    let zoned = AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    };
    let out = AgentEvent::Disconnected {
        reason: String::new(),
    };
    for clears in [zoned, out] {
        assert!(s.apply_event(&event));
        assert!(!s.apply_event(&event));
        assert_eq!(s.progression.celestite.map(|t| t.kind[0][0]), Some(1));
        s.apply_event(&clears);
        assert!(s.progression.celestite.is_none());
    }
}

#[test]
fn alter_ego_table_replaces_survives_zoning_and_clears_on_logout() {
    let mut s = SessionState::default();
    let mut points = ffxi_proto::alter_ego::AlterEgoPoints {
        points: 50,
        ..Default::default()
    };
    points.upgrades[8] = 3;
    let event = AgentEvent::AlterEgoPointsReceived {
        points: Box::new(points),
    };
    assert!(s.progression.alter_ego.is_none());
    assert!(s.apply_event(&event));
    assert!(!s.apply_event(&event));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.progression.alter_ego.map(|t| t.upgrades[8]), Some(3));
    let empty = AgentEvent::AlterEgoPointsReceived {
        points: Box::default(),
    };
    assert!(s.apply_event(&empty));
    assert_eq!(s.progression.alter_ego, Some(Default::default()));
    s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    assert!(s.progression.alter_ego.is_none());
}

#[test]
fn zone_change_sets_and_clears_myroom() {
    let mut s = SessionState {
        char_id: Some(0xCAFE),
        ..Default::default()
    };
    let room = MyRoomInfo {
        model: 257,
        sub_map: 0,
        exit_bit: 1,
    };
    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 230,
        myroom: Some(room),
        mog_zone_flag: false,
    });
    assert_eq!(s.myroom, Some(room));
    assert!(
        s.self_in_mog_house(),
        "myroom must drive self_in_mog_house before any party attrs arrive"
    );

    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.myroom, None);
    assert!(!s.self_in_mog_house());

    let mut self_member = party_member(0xCAFE, "Vanari", 1500);
    self_member.in_mog_house = true;
    s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: self_member,
    });
    assert!(
        !s.self_in_mog_house(),
        "the party MoghouseFlg byte must not override the 0x00A myroom cluster"
    );
}

#[test]
fn job_info_and_2f_unlock_fold() {
    let mut s = SessionState::default();
    let mut job_levels = [0u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE];
    job_levels[1] = 75;
    let info = JobInfoState {
        mjob_no: 1,
        sjob_no: 3,
        unlocked: 0b1011,
        sub_job_unlocked: true,
        job_levels,
        equip_lock_slots: 0,
        mastery_rank: 0,
        can_thumbs_up_mentor: 0,
        mentor_rank: 0,
        job_mastery_flags: 0,
        job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
    };
    s.apply_event(&AgentEvent::JobInfoUpdated { info });
    assert_eq!(s.job_info, Some(info));

    assert_eq!(s.mh_2f_unlocked, None);
    s.apply_event(&AgentEvent::MogHouse2fUnlockUpdated { unlocked: true });
    assert_eq!(s.mh_2f_unlocked, Some(true));
}

#[test]
fn monstrosity_state_folds_and_clears_when_main_job_changes() {
    use ffxi_proto::monstrosity::{MonstrosityMisc, MonstrosityRecord};
    let mut body = [0u8; 160];
    body[0] = 23;
    body[4] = 1;
    let record = MonstrosityRecord::decode(&body).unwrap().unwrap();
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::MonstrosityRecordReceived { record }));
    assert!(!s.apply_event(&AgentEvent::MonstrosityRecordReceived { record }));
    let mut misc = [0u8; 216];
    misc[0] = 3;
    let misc = MonstrosityMisc::decode(&misc).unwrap().unwrap();
    assert!(s.apply_event(&AgentEvent::MonstrosityMiscReceived {
        misc: Box::new(misc)
    }));
    assert_eq!(s.monstrosity.main().map(|r| r.species), Some(1));
    let info = |mjob_no| JobInfoState {
        mjob_no,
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
    };
    s.apply_event(&AgentEvent::JobInfoUpdated { info: info(23) });
    assert!(s.monstrosity.main().is_some());
    s.apply_event(&AgentEvent::JobInfoUpdated { info: info(1) });
    assert_eq!(s.monstrosity, Default::default());
}

/// Another player's monipulator keeps the mark, species and Naming words that its last
/// General-block update carried
/// (docs/monstrosity-remote-nameplate-spawn-state-implement-084c-w556-20261226.json).
#[test]
fn another_monipulator_carries_the_mark_of_its_general_block() {
    const SELF_ID: u32 = 7;
    const PEER_ID: u32 = 8;
    let s = SessionState {
        char_id: Some(SELF_ID),
        ..Default::default()
    };
    let wire = |word| {
        let mut entity = make_test_entity(PEER_ID, Some("Tester"), EntityKind::Pc);
        entity.monstrosity = Some(ffxi_proto::decode::MonstrosityPlate {
            word,
            name_words: [3, 0],
        });
        crate::wire_translate::entity_to_wire_in(&s, &entity)
    };
    let marked = wire(0x8001);
    assert!(marked.monstrosity);
    assert_eq!(
        marked.monster_name,
        Some(kuluu_snapshot::MonsterPartyName {
            species: 1,
            words: [3, 0],
        })
    );
    let cleared = wire(0);
    assert!(!cleared.monstrosity);
    assert_eq!(cleared.monster_name, None);
}

/// The own character gets no 0x00D General block, so its marker and party box
/// name come from the monster state.
#[test]
fn an_own_monster_marks_the_self_entity_and_names_the_party_box() {
    use ffxi_proto::monstrosity::{MonstrosityMisc, PartyMonsterName};
    const SELF_ID: u32 = 7;
    let mut s = SessionState {
        char_id: Some(SELF_ID),
        stage: Stage::InZone,
        ..Default::default()
    };
    let clistatus = |main_job| AgentEvent::SelfCliStatusMainJobReceived {
        char_id: SELF_ID,
        main_job,
    };
    let info = |mjob_no| AgentEvent::JobInfoUpdated {
        info: JobInfoState {
            mjob_no,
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
        },
    };
    let marked = |s: &SessionState, id| {
        let entity = make_test_entity(id, Some("Tester"), EntityKind::Pc);
        crate::wire_translate::entity_to_wire_in(s, &entity).monstrosity
    };
    s.apply_event(&info(23));
    assert!(!marked(&s, SELF_ID));
    let mut misc = [0u8; 216];
    misc[0] = 3;
    misc[4] = 1;
    let misc = MonstrosityMisc::decode(&misc).unwrap().unwrap();
    s.apply_event(&AgentEvent::MonstrosityMiscReceived {
        misc: Box::new(misc),
    });
    let name = PartyMonsterName {
        species: 1,
        words: [1, 128],
    };
    assert!(s.apply_event(&AgentEvent::MonstrosityPartyNameReceived { name: Some(name) }));
    assert!(!marked(&s, SELF_ID), "the record alone marks nothing");
    s.apply_event(&clistatus(23));
    assert!(marked(&s, SELF_ID));
    assert!(!marked(&s, SELF_ID + 1));
    let shown = |s: &SessionState| {
        crate::wire_translate::state_to_snapshot(s)
            .self_monster
            .and_then(|monster| monster.party_name)
    };
    assert_eq!(
        shown(&s),
        Some(kuluu_snapshot::MonsterPartyName {
            species: 1,
            words: [1, 128],
        })
    );
    s.apply_event(&AgentEvent::MonstrosityPartyNameReceived { name: None });
    assert_eq!(shown(&s), None);
    // A job change in place: 0x061 names the new job, and 0x01B still says Monstrosity.
    s.apply_event(&clistatus(1));
    assert!(!marked(&s, SELF_ID));
    s.apply_event(&info(1));
    assert!(!marked(&s, SELF_ID));
}

#[test]
fn equip_updated_index_zero_clears_slot() {
    let mut s = SessionState::default();
    // Equip something in the waist slot (10).
    s.apply_event(&AgentEvent::EquipUpdated {
        slot: 10,
        container: 0,
        container_index: 7,
    });
    assert_eq!(
        s.equipment[10],
        Some(EquippedRef {
            container: 0,
            container_index: 7
        })
    );
    // Server reports an unequipped slot as inventory index 0 (= Gil); the
    // slot must clear, not point at inventory slot 0.
    s.apply_event(&AgentEvent::EquipUpdated {
        slot: 10,
        container: 0,
        container_index: 0,
    });
    assert_eq!(s.equipment[10], None, "index 0 = empty, not Gil");
}

#[test]
fn key_items_merge_across_tables_and_replace_in_place() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 0,
        ids: vec![1, 5],
        seen_ids: vec![1],
    });
    s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 1,
        ids: vec![KEY_ITEMS_PER_TABLE as u16],
        seen_ids: Vec::new(),
    });
    assert_eq!(s.key_items, vec![1, 5, KEY_ITEMS_PER_TABLE as u16]);
    assert_eq!(s.key_items_seen, vec![1]);

    s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 0,
        ids: vec![5],
        seen_ids: vec![5],
    });
    assert_eq!(s.key_items, vec![5, KEY_ITEMS_PER_TABLE as u16]);
    assert_eq!(s.key_items_seen, vec![5], "table 0 seen set replaced");
}

#[test]
fn key_items_seen_refresh_keeps_other_tables() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 1,
        ids: vec![KEY_ITEMS_PER_TABLE as u16 + 2],
        seen_ids: vec![KEY_ITEMS_PER_TABLE as u16 + 2],
    });
    let changed = s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 0,
        ids: vec![3],
        seen_ids: vec![3],
    });
    assert!(changed);
    assert_eq!(s.key_items_seen, vec![3, KEY_ITEMS_PER_TABLE as u16 + 2]);

    let unchanged = s.apply_event(&AgentEvent::KeyItemsUpdated {
        table_index: 0,
        ids: vec![3],
        seen_ids: vec![3],
    });
    assert!(!unchanged, "identical refresh must not report a change");
}

#[test]
fn agent_event_roundtrip() {
    let ev = AgentEvent::PositionChanged {
        pos: Position {
            pos: Vec3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            heading: 64,
            ..Position::default()
        },
    };
    let s = serde_json::to_string(&ev).unwrap();
    let back: AgentEvent = serde_json::from_str(&s).unwrap();
    match back {
        AgentEvent::PositionChanged { pos } => {
            assert_eq!(pos.heading, 64);
            assert_eq!(pos.pos.y, 2.0);
        }
        _ => panic!("wrong variant: {back:?}"),
    }
}

#[test]
fn agent_command_roundtrip() {
    let line = r#"{"cmd":"move","x":1.0,"y":2.0,"z":3.0,"heading":42}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    match cmd {
        AgentCommand::Move { x, y, z, heading } => {
            assert_eq!((x, y, z, heading), (1.0, 2.0, 3.0, 42));
        }
        _ => panic!("wrong variant: {cmd:?}"),
    }
}

/// The flattened op tag keeps delivery box commands one-level JSON for
/// headless agents: {"cmd":"delivery_box","op":"set",...}.
#[test]
fn delivery_box_command_roundtrip() {
    let line = r#"{"cmd":"delivery_box","op":"set","slot":0,"inventory_slot":11,"quantity":1,"recipient":"Atti"}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    match &cmd {
        AgentCommand::DeliveryBox {
            op:
                DeliveryBoxOp::Set {
                    slot,
                    inventory_slot,
                    quantity,
                    recipient,
                },
        } => {
            assert_eq!((*slot, *inventory_slot, *quantity), (0, 11, 1));
            assert_eq!(recipient, "Atti");
        }
        _ => panic!("wrong variant: {cmd:?}"),
    }
    let back = serde_json::to_string(&cmd).unwrap();
    assert_eq!(serde_json::from_str::<AgentCommand>(&back).unwrap(), cmd);

    let line = r#"{"cmd":"delivery_box","op":"post_open"}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    assert!(matches!(
        cmd,
        AgentCommand::DeliveryBox {
            op: DeliveryBoxOp::PostOpen
        }
    ));

    let line = r#"{"cmd":"delivery_box","op":"check","box_no":"incoming"}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    assert!(matches!(
        cmd,
        AgentCommand::DeliveryBox {
            op: DeliveryBoxOp::Check {
                box_no: DeliveryBoxNo::Incoming
            }
        }
    ));
}

#[test]
fn entities_command_decodes_with_and_without_filters() {
    let decode = |line| serde_json::from_str::<AgentCommand>(line).unwrap();
    assert_eq!(
        decode(r#"{"cmd":"entities"}"#),
        AgentCommand::Entities {
            id: None,
            name: None,
            kind: None,
            max_distance: None,
        }
    );
    assert_eq!(
        decode(r#"{"cmd":"entities","id":7,"name":"Moogle","kind":"npc","max_distance":10.5}"#),
        AgentCommand::Entities {
            id: Some(7),
            name: Some("Moogle".into()),
            kind: Some(EntityKind::Npc),
            max_distance: Some(10.5),
        }
    );
}

#[test]
fn action_kind_talk_decodes() {
    let line = r#"{"cmd":"action","target_id":42,"target_index":7,"kind":{"kind":"talk"}}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    match cmd {
        AgentCommand::Action {
            target_id,
            target_index,
            kind,
        } => {
            assert_eq!((target_id, target_index), (42, 7));
            assert!(matches!(kind, ActionKind::Talk));
            assert_eq!(kind.action_id(), 0x00);
        }
        _ => panic!("wrong variant"),
    }
}

#[test]
fn action_kind_castmagic_fills_buf() {
    let kind = ActionKind::CastMagic {
        spell_id: 0x101,
        pos_x: 1.5,
        pos_y: 0.0,
        pos_z: -2.5,
    };
    assert_eq!(kind.action_id(), 0x03);
    let mut buf = [0u8; 16];
    kind.fill_action_buf(&mut buf);
    assert_eq!(u32::from_le_bytes(buf[0..4].try_into().unwrap()), 0x101);
    assert_eq!(f32::from_le_bytes(buf[4..8].try_into().unwrap()), 1.5);

    assert_eq!(f32::from_le_bytes(buf[8..12].try_into().unwrap()), -2.5);
    assert_eq!(f32::from_le_bytes(buf[12..16].try_into().unwrap()), 0.0);
}

#[test]
fn action_kind_weaponskill_fills_skill_id() {
    let kind = ActionKind::Weaponskill { skill_id: 0xCAFE };
    assert_eq!(kind.action_id(), 0x07);
    let mut buf = [0u8; 16];
    kind.fill_action_buf(&mut buf);
    assert_eq!(u32::from_le_bytes(buf[0..4].try_into().unwrap()), 0xCAFE);

    assert!(buf[4..].iter().all(|&b| b == 0));
}

#[test]
fn party_member_upsert_preserves_name_across_attr_only_update() {
    let mut s = SessionState::default();
    let from_list = PartyMember {
        id: 42,
        act_index: 7,
        name: Some("Vanari".into()),
        hp: 2000,
        mp: 100,
        tp: 0,
        hp_pct: 100,
        mp_pct: 100,
        zone_no: 230,
        main_job: 1,
        main_job_lv: 75,
        sub_job: 6,
        sub_job_lv: 37,
        is_party_leader: true,
        is_alliance_leader: false,
        is_level_sync: false,
        in_mog_house: false,
        party_no: 0,
    };
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: from_list });
    assert_eq!(s.party.len(), 1);
    assert_eq!(s.party[0].name.as_deref(), Some("Vanari"));
    assert!(s.party[0].is_party_leader);

    let from_attr = PartyMember {
        id: 42,
        act_index: 7,
        name: None,
        hp: 1500,
        mp: 100,
        tp: 1234,
        hp_pct: 75,
        mp_pct: 100,
        zone_no: 230,
        main_job: 1,
        main_job_lv: 75,
        sub_job: 6,
        sub_job_lv: 37,
        is_party_leader: false,
        is_alliance_leader: false,
        is_level_sync: false,
        in_mog_house: false,
        party_no: 0,
    };
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: from_attr });
    assert_eq!(s.party.len(), 1, "upsert by id");
    assert_eq!(s.party[0].name.as_deref(), Some("Vanari"), "name preserved");
    assert!(s.party[0].is_party_leader, "leader preserved");
    assert_eq!(s.party[0].hp, 1500, "HP overwritten");
    assert_eq!(s.party[0].hp_pct, 75);
}

/// s2c 0x0E2 creates an absent record with its name, which a 0x0DD does not.
#[test]
fn a_group_list2_row_is_created_and_a_group_list_row_is_not() {
    let mut s = SessionState {
        zone_id: Some(100),
        ..Default::default()
    };
    let mut peer = party_member(43, "Surveytwon", 700);
    peer.zone_no = 230;
    s.apply_event(&AgentEvent::PartyListReceived {
        member: peer.clone(),
    });
    assert!(s.party.is_empty());

    let mut nameless = peer.clone();
    nameless.name = None;
    assert!(!s.apply_event(&AgentEvent::PartyMemberAdded { member: nameless }));
    assert!(s.party.is_empty());

    assert!(s.apply_event(&AgentEvent::PartyMemberAdded { member: peer }));
    assert_eq!(s.party[0].name.as_deref(), Some("Surveytwon"));
    assert_eq!(s.party[0].zone_no, 230);
}

/// An away member keeps its zone through the zone-less GROUP_ATTR vitals LSB
/// sends across zones; only GROUP_LIST brings it back to "here" (zone 0).
#[test]
fn group_attr_vitals_keep_an_away_members_zone() {
    let mut s = SessionState {
        zone_id: Some(100),
        ..Default::default()
    };
    let mut away = party_member(43, "Surveytwon", 0);
    away.zone_no = 230;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: away });

    let mut vitals = party_member(43, "", 612);
    vitals.name = None;
    vitals.zone_no = 0;
    vitals.party_no = ffxi_proto::decode::NO_PARTY;
    assert!(s.apply_event(&AgentEvent::PartyMemberUpdated { member: vitals }));
    assert_eq!(s.party[0].zone_no, 230, "GROUP_ATTR zero is not a zone");
    assert_eq!(s.party[0].hp, 612, "vitals still land");

    let mut back = party_member(43, "Surveytwon", 700);
    back.zone_no = 0;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: back });
    assert_eq!(
        s.party[0].zone_no, 0,
        "GROUP_LIST zero means the recipient's zone"
    );
}

/// The own zone change drops every member, so no zone read against the old
/// zone survives; GROUP_TBL and GROUP_LIST then rebuild them against the new one.
#[test]
fn own_zone_change_recomputes_member_zones() {
    let mut s = SessionState {
        char_id: Some(42),
        zone_id: Some(100),
        ..Default::default()
    };
    let mut mate = party_member(43, "Surveytwon", 900);
    mate.zone_no = 0;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: mate });

    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.party.is_empty());

    s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![ffxi_proto::decode::GroupTblEntry {
            unique_no: 43,
            act_index: 0,
            party_no: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            zone_no: 100,
        }],
    });
    let mut listed = party_member(43, "Surveytwon", 0);
    listed.zone_no = 100;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: listed });
    let mut vitals = party_member(43, "", 900);
    vitals.name = None;
    vitals.zone_no = 0;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: vitals });
    assert_eq!(s.zone_id, Some(230));
    assert_eq!(
        s.party[0].zone_no, 100,
        "the member stays away from the new zone"
    );
}

pub(super) fn party_member(id: u32, name: &str, hp: u32) -> PartyMember {
    PartyMember {
        id,
        act_index: 1,
        name: Some(name.into()),
        hp,
        mp: 50,
        tp: 0,
        hp_pct: 80,
        mp_pct: 100,
        zone_no: 230,
        main_job: 1,
        main_job_lv: 75,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: id == 42,
        is_alliance_leader: false,
        is_level_sync: false,
        in_mog_house: false,
        party_no: 0,
    }
}

#[test]
fn party_list_entry_fills_listed_records_and_creates_only_the_own_one() {
    let mut s = SessionState {
        char_id: Some(42),
        ..Default::default()
    };
    let list = |id, name: &str| {
        let mut member = party_member(id, name, 900);
        member.name = (!name.is_empty()).then(|| name.to_string());
        AgentEvent::PartyListReceived { member }
    };
    assert!(!s.apply_event(&list(200, "Stranger")), "unmatched peer");
    assert!(s.party.is_empty());

    let entry = |unique_no| ffxi_proto::decode::GroupTblEntry {
        unique_no,
        act_index: 1,
        party_no: 1,
        is_party_leader: false,
        is_alliance_leader: false,
        zone_no: 230,
    };
    s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![entry(200)],
    });
    assert!(!s.apply_event(&list(200, "")), "empty name");
    assert_eq!(s.party[0].name, None);
    assert!(s.apply_event(&list(200, "Peera")));
    assert_eq!(s.party[0].name.as_deref(), Some("Peera"));
    assert_eq!(s.party[0].hp, 900);

    assert!(s.apply_event(&list(42, "Selfish")));
    assert_eq!(s.party.len(), 2);
    assert_eq!(s.party[0].id, 42, "the own id fills the first record");

    assert!(s.apply_event(&AgentEvent::PartyTableReset { members: vec![] }));
    assert_eq!(s.party.len(), 1, "an empty table erases the peers");
    assert!(!s.apply_event(&list(200, "Peera")));
}

#[test]
fn party_status_effects_replace_and_clear_with_membership_and_zone() {
    let effects = |ids: &[u32]| AgentEvent::PartyStatusEffectsUpdated {
        members: ids
            .iter()
            .map(|&id| kuluu_snapshot::PartyStatusEffects {
                id,
                icons: vec![40],
            })
            .collect(),
    };
    let mut s = SessionState {
        char_id: Some(42),
        party: vec![
            party_member(42, "Cleanup", 1500),
            party_member(43, "Readability", 900),
            party_member(44, "Scope", 900),
        ],
        ..Default::default()
    };
    assert!(s.apply_event(&effects(&[43, 44])));
    assert!(!s.apply_event(&effects(&[43, 44])));
    assert_eq!(s.party_status_effects.len(), 2);

    let entry = |unique_no| ffxi_proto::decode::GroupTblEntry {
        unique_no,
        act_index: 1,
        party_no: 0,
        is_party_leader: false,
        is_alliance_leader: false,
        zone_no: 230,
    };
    assert!(s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![entry(42), entry(43)],
    }));
    assert_eq!(s.party_status_effects.len(), 1);
    assert_eq!(s.party_status_effects[0].id, 43);

    s.apply_event(&AgentEvent::Disconnected {
        reason: String::new(),
    });
    assert!(s.party_status_effects.is_empty());
}

#[test]
fn empty_party_roster_clears_membership_without_losing_self_stats() {
    let mut s = SessionState {
        char_id: Some(42),
        party: vec![
            party_member(42, "Cleanup", 1500),
            party_member(43, "Readability", 900),
        ],
        ..Default::default()
    };
    s.party[0].is_alliance_leader = true;
    s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![ffxi_proto::decode::GroupTblEntry {
            unique_no: 42,
            act_index: 1,
            party_no: 0,
            is_party_leader: true,
            is_alliance_leader: true,
            zone_no: 230,
        }],
    });
    assert_eq!(s.party.len(), 1);
    assert_eq!(s.party[0].party_no, 0);
    assert!(s.party[0].is_party_leader);
    assert!(s.party[0].is_alliance_leader);
    assert!(s.apply_event(&AgentEvent::PartyTableReset { members: vec![] }));
    assert_eq!(s.party.len(), 1);
    let own = &s.party[0];
    assert_eq!(own.id, 42);
    assert_eq!(own.name.as_deref(), Some("Cleanup"));
    assert_eq!((own.hp, own.mp, own.tp), (1500, 50, 0));
    assert_eq!(own.party_no, ffxi_proto::decode::NO_PARTY);
    assert!(!own.is_party_leader);
    assert!(!own.is_alliance_leader);
    assert!(!s.apply_event(&AgentEvent::PartyTableReset { members: vec![] }));

    let mut stats = party_member(42, "", 1200);
    stats.name = None;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: stats });
    assert_eq!(s.party[0].hp, 1200);
    assert_eq!(s.party[0].name.as_deref(), Some("Cleanup"));
    assert_eq!(s.party[0].party_no, ffxi_proto::decode::NO_PARTY);
    assert!(!s.party[0].is_party_leader);
    assert!(!s.party[0].is_alliance_leader);
}

/// A session in a party with one occupied pool slot, as after a drop.
fn pooled_party(own: u32, peer: u32) -> SessionState {
    let mut s = SessionState {
        char_id: Some(own),
        party: vec![
            party_member(own, "Cleanup", 1500),
            party_member(peer, "Readability", 900),
        ],
        ..Default::default()
    };
    s.treasure_pool = vec![Some(crate::state::TreasurePoolSlot {
        slot: 0,
        item_id: 12448,
        ..Default::default()
    })];
    s
}

#[test]
fn leaving_the_party_drops_the_treasure_pool() {
    let mut s = pooled_party(42, 43);
    assert!(s.apply_event(&AgentEvent::PartyTableReset { members: vec![] }));
    assert!(s.treasure_pool.is_empty());
}

#[test]
fn a_member_who_stays_keeps_the_treasure_pool() {
    let mut s = pooled_party(42, 43);
    s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![ffxi_proto::decode::GroupTblEntry {
            unique_no: 42,
            act_index: 1,
            party_no: 0,
            is_party_leader: true,
            is_alliance_leader: false,
            zone_no: 230,
        }],
    });
    assert_eq!(s.treasure_pool.len(), 1);
}

#[test]
fn an_empty_table_keeps_a_solo_players_treasure_pool() {
    let mut s = pooled_party(42, 43);
    s.party.truncate(1);
    // The GROUP_LIST of a lone player reads party number 0 with no leader flag.
    s.party[0].party_no = 0;
    s.party[0].is_party_leader = false;
    s.apply_event(&AgentEvent::PartyTableReset { members: vec![] });
    assert_eq!(s.treasure_pool.len(), 1);
}

#[test]
fn party_table_reset_solo_empty_table_keeps_self() {
    // LSB answers a solo player's 0x076 with GROUP_TBL(nullptr): Kind 0, zero
    // entries. Self is not in the table and its only stats source is
    // GROUP_ATTR, so an empty reset must not wipe self.
    let mut s = SessionState {
        char_id: Some(42),
        ..Default::default()
    };
    s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: PartyMember {
            party_no: ffxi_proto::decode::NO_PARTY,
            is_party_leader: false,
            ..party_member(42, "Sylvie", 1500)
        },
    });

    let changed = s.apply_event(&AgentEvent::PartyTableReset { members: vec![] });
    assert!(!changed, "no-op reset reports no change");
    assert_eq!(s.party.len(), 1);
    assert_eq!(s.party[0].id, 42);
    assert_eq!(s.party[0].hp, 1500, "self stats survive the empty table");
}

#[test]
fn party_table_reset_drops_unlisted_keeps_stats_seeds_skeletons() {
    let mut s = SessionState {
        char_id: Some(42),
        ..Default::default()
    };
    for m in [
        party_member(42, "Sylvie", 1500),
        party_member(7, "Vanari", 900),
        party_member(99, "LeftTheParty", 300),
    ] {
        s.apply_event(&AgentEvent::PartyMemberUpdated { member: m });
    }

    use ffxi_proto::decode::GroupTblEntry;
    let changed = s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![
            GroupTblEntry {
                unique_no: 42,
                act_index: 3,
                party_no: 0,
                is_party_leader: true,
                is_alliance_leader: false,
                zone_no: 235,
            },
            GroupTblEntry {
                unique_no: 7,
                act_index: 9,
                party_no: 1,
                is_party_leader: false,
                is_alliance_leader: true,
                zone_no: 0,
            },
            GroupTblEntry {
                unique_no: 55,
                act_index: 4,
                party_no: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                zone_no: 235,
            },
        ],
    });
    assert!(changed);

    let by_id = |id: u32| {
        s.party
            .iter()
            .find(|m| m.id == id)
            .unwrap_or_else(|| panic!("missing {id}"))
    };
    assert_eq!(s.party.len(), 3, "unlisted member dropped, new id seeded");
    assert!(s.party.iter().all(|m| m.id != 99), "stale member gone");

    let self_row = by_id(42);
    assert_eq!(
        self_row.hp, 1500,
        "listed member keeps stats until the 0x0DD burst"
    );
    assert_eq!(self_row.name.as_deref(), Some("Sylvie"));
    assert_eq!(
        self_row.act_index, 3,
        "roster fields refreshed from the table"
    );
    assert_eq!(self_row.zone_no, 235);

    let mate = by_id(7);
    assert_eq!(mate.party_no, 1);
    assert!(mate.is_alliance_leader);
    assert!(!mate.is_party_leader);

    let skeleton = by_id(55);
    assert_eq!(
        skeleton.name, None,
        "new id is a skeleton row until its 0x0DD lands"
    );
    assert_eq!(skeleton.hp, 0);
}

#[test]
fn action_kind_raise_menu_accept_zero_reject_one() {
    let mut buf = [0u8; 16];
    ActionKind::RaiseMenu { accept: true }.fill_action_buf(&mut buf);
    assert_eq!(u32::from_le_bytes(buf[0..4].try_into().unwrap()), 0);
    ActionKind::RaiseMenu { accept: false }.fill_action_buf(&mut buf);
    assert_eq!(u32::from_le_bytes(buf[0..4].try_into().unwrap()), 1);
}

#[test]
fn apply_event_folds_in_documented_order() {
    let mut s = SessionState::default();
    assert_eq!(s.stage, Stage::Idle);

    s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Authenticating,
    });
    assert_eq!(s.stage, Stage::Authenticating);
    assert_eq!(s.diagnostics.stage, Some(Stage::Authenticating));

    s.apply_event(&AgentEvent::Connected {
        account_id: 42,
        char_id: 7,
        character: "Tester".into(),
        zone_id: 100,
    });
    assert_eq!(s.account_id, Some(42));
    assert_eq!(s.char_id, Some(7));
    assert_eq!(s.character.as_deref(), Some("Tester"));
    assert_eq!(s.zone_id, Some(100));

    s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            id: 999,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some("Other".into()),
            pos: Vec3 {
                x: 1.0,
                y: 0.0,
                z: 2.0,
            },
            heading: 64,
            hp_pct: Some(80),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            npc_state: None,
            status: 0,
            char_flags: Default::default(),
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        },
        pos_present: true,
    });
    assert_eq!(s.entities.len(), 1);

    s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            id: 999,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some("Other".into()),
            pos: Vec3 {
                x: 5.0,
                y: 0.0,
                z: 6.0,
            },
            heading: 32,
            hp_pct: Some(50),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            npc_state: None,
            status: 0,
            char_flags: Default::default(),
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        },
        pos_present: true,
    });
    assert_eq!(s.entities.len(), 1, "upsert must not duplicate by id");
    assert_eq!(s.entities[0].pos.x, 5.0, "upsert must overwrite");

    s.party.push(PartyMember {
        id: 1,
        act_index: 1,
        name: None,
        hp: 0,
        mp: 0,
        tp: 0,
        hp_pct: 0,
        mp_pct: 100,
        zone_no: 100,
        main_job: 0,
        main_job_lv: 0,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: true,
        is_alliance_leader: false,
        is_level_sync: false,
        in_mog_house: false,
        party_no: 0,
    });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.zone_id, Some(230));
    assert!(
        s.entities.is_empty(),
        "zone change must clear stale entities"
    );
    assert!(
        s.party.is_empty(),
        "zone change must clear stale party (avoids stale dead-state on home-point warp)"
    );

    s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    assert_eq!(s.stage, Stage::Disconnected);
}

#[test]
fn merge_kind_specialized_wins_over_other() {
    use EntityKind::*;

    assert_eq!(merge_kind(Pc, Other), Pc);
    assert_eq!(merge_kind(Npc, Other), Npc);
    assert_eq!(merge_kind(Mob, Other), Mob);
    assert_eq!(merge_kind(Pet, Other), Pet);

    assert_eq!(merge_kind(Other, Pet), Pet);
    assert_eq!(merge_kind(Other, Npc), Npc);

    assert_eq!(merge_kind(Npc, Pet), Pet);
    assert_eq!(merge_kind(Pet, Npc), Npc);

    assert_eq!(merge_kind(Other, Other), Other);
}

/// `Flags4.JobMasterFlag` is written on every non-despawn 0x0D outside all
/// SendFlg blocks (char_update.cpp), so a pos-only upsert (`char_flags: None`)
/// must still refresh the preserved flags — unlike the General words.
#[test]
fn job_master_flag_refreshes_on_pos_only_updates() {
    let mut s = SessionState::default();

    let mut e = make_test_entity(9, Some("Star"), EntityKind::Pc);
    e.char_flags = Some(ffxi_proto::decode::CharFlags::default());
    e.job_master_display = Some(false);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: e,
        pos_present: true,
    });

    let mut e = make_test_entity(9, None, EntityKind::Pc);
    e.char_flags = None;
    e.job_master_display = Some(true);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: e,
        pos_present: true,
    });

    assert!(
        s.entities[0]
            .char_flags
            .expect("the General update materialized the flags")
            .job_master_display,
        "a pos-only tick must carry the fresh star"
    );

    let mut e = make_test_entity(9, None, EntityKind::Pc);
    e.char_flags = None;
    e.job_master_display = Some(false);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: e,
        pos_present: true,
    });

    assert!(
        !s.entities[0].char_flags.unwrap().job_master_display,
        "a pos-only 'off' must clear the star"
    );
}

pub(crate) fn make_test_entity(id: u32, name: Option<&str>, kind: EntityKind) -> Entity {
    Entity {
        id,
        act_index: id as u16,
        kind,
        name: name.map(str::to_string),
        pos: Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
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
        look: None,
        npc_state: None,
        status: 0,
        char_flags: Default::default(),
        mount_id: None,
        monstrosity: None,
        costume: None,
        job_master_display: None,
        ballista_info: None,
    }
}

#[test]
fn entity_upserted_preserves_name_across_attr_only_update() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(42, Some("Sigli-Sea"), EntityKind::Npc),
        pos_present: true,
    });
    assert_eq!(s.entities[0].name.as_deref(), Some("Sigli-Sea"));

    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(42, None, EntityKind::Npc),
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].name.as_deref(),
        Some("Sigli-Sea"),
        "name must persist across attr-only update"
    );
}

#[test]
fn entity_upserted_status_refreshes_on_pos_only_tick() {
    let mut s = SessionState::default();
    let mut ent = make_test_entity(42, Some("Antlion"), EntityKind::Mob);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent.clone(),
        pos_present: true,
    });
    assert_eq!(s.entities[0].status, 0, "spawns NORMAL");

    ent.npc_state = None;
    ent.status = 3;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].status, 3,
        "a pos-only tick (no npc_state) must still refresh STATUS_TYPE"
    );
}

#[test]
fn entity_upserted_preserves_position_when_pos_absent() {
    let mut s = SessionState::default();
    let mut ent = make_test_entity(42, Some("Tunnel Worm"), EntityKind::Mob);
    ent.pos = Vec3 {
        x: 123.0,
        y: 4.0,
        z: -89.0,
    };
    ent.heading = 200;
    ent.speed = 40;
    ent.speed_base = 40;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(s.entities[0].pos.x, 123.0);

    let mut hp_only = make_test_entity(42, None, EntityKind::Mob);
    hp_only.pos = Vec3::default();
    hp_only.heading = 0;
    hp_only.speed = 0;
    hp_only.speed_base = 0;
    hp_only.hp_pct = Some(75);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: hp_only,
        pos_present: false,
    });
    assert_eq!(
        s.entities[0].pos,
        Vec3 {
            x: 123.0,
            y: 4.0,
            z: -89.0
        },
        "position must persist across a non-UPDATE_POS tick (no teleport to origin)"
    );
    assert_eq!(s.entities[0].heading, 200, "heading must persist too");
    assert_eq!(s.entities[0].speed, 40, "speed must persist too");
    assert_eq!(
        s.entities[0].hp_pct,
        Some(75),
        "the HP this tick *did* carry must still apply"
    );

    let mut moved = make_test_entity(42, None, EntityKind::Mob);
    moved.pos = Vec3 {
        x: 200.0,
        y: 4.0,
        z: -50.0,
    };
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: moved,
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].pos.x, 200.0,
        "a genuine position update must overwrite, not get preserved"
    );
}

#[test]
fn entity_upserted_preserves_hp_pct_across_position_only_update() {
    let mut s = SessionState::default();
    let mut ent = make_test_entity(42, Some("Worker Bee"), EntityKind::Npc);
    ent.hp_pct = Some(50);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(s.entities[0].hp_pct, Some(50));

    let mut pos_only = make_test_entity(42, None, EntityKind::Npc);
    pos_only.hp_pct = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pos_only,
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].hp_pct,
        Some(50),
        "hp_pct must persist across UPDATE_POS-only follow-up (no UPDATE_HP bit set)"
    );

    let mut died = make_test_entity(42, None, EntityKind::Npc);
    died.hp_pct = Some(0);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: died,
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].hp_pct,
        Some(0),
        "Some(0) (mob died) must overwrite, not get preserved as Some(50)"
    );
}

#[test]
fn team_state_survives_a_general_update_and_folds_ballista_info_in() {
    let mut state = SessionState::default();
    let team = |state: &SessionState| {
        let flags = state.entities[0].char_flags.unwrap_or_default();
        (flags.ballista_info, flags.team_word)
    };
    let mut entity = make_test_entity(7, Some("Teamed"), EntityKind::Pc);
    entity.ballista_info = Some(3);
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: entity.clone(),
        pos_present: true,
    });
    assert_eq!(team(&state), (3, 0));
    state.apply_event(&AgentEvent::EntityPatched {
        id: Some(7),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        ballista_info: None,
        team_word: Some(1),
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
    });
    entity.ballista_info = None;
    entity.char_flags = Some(Default::default());
    state.apply_event(&AgentEvent::EntityUpserted {
        entity,
        pos_present: true,
    });
    assert_eq!(team(&state), (3, 1));
}

#[test]
fn entity_upserted_name_vis_survives_pos_only_tick() {
    // #512-4: namevis is written under UPDATE_HP (entity_update.cpp CEntityUpdatePacket::updateWith), and a
    // POS-only 0x00E carries the byte zero-filled. Merging off pos_present would
    // un-hide a hidden entity the moment it moved.
    let mut s = SessionState::default();
    let mut ent = make_test_entity(42, Some("Survival Guide"), EntityKind::Npc);
    ent.name_vis = Some(8);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(s.entities[0].name_vis, Some(8));

    let mut moved = make_test_entity(42, None, EntityKind::Npc);
    moved.pos = Vec3 {
        x: 50.0,
        y: 1.0,
        z: -20.0,
    };
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: moved,
        pos_present: true,
    });
    assert_eq!(
        s.entities[0].name_vis,
        Some(0x08),
        "a POS-only tick must not un-hide a hidden entity (zero-filled byte is not data)"
    );
}

/// #512-4: HideName(true) sets UPDATE_HP, not UPDATE_POS. Merging off
/// pos_present kept the stale visible value for a static NPC the server
/// just hid.
#[test]
fn entity_upserted_name_vis_applies_on_hp_only_tick() {
    let mut s = SessionState::default();
    let ent = make_test_entity(42, Some("Unity Master"), EntityKind::Npc);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(s.entities[0].name_vis, None);

    let mut hidden = make_test_entity(42, None, EntityKind::Npc);
    hidden.name_vis = Some(8);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: hidden,
        pos_present: false,
    });
    assert_eq!(
        s.entities[0].name_vis,
        Some(8),
        "an HP-only tick must apply the new namevis even without UPDATE_POS"
    );
}

#[test]
fn entity_upserted_preserves_look_across_position_only_update() {
    use ffxi_proto::decode::LookData;
    let mut s = SessionState::default();
    let mut ent = make_test_entity(42, Some("Jonisbarius"), EntityKind::Pc);
    let look = LookData::Equipped {
        face: 3,
        race: 3,
        head: 0x1000,
        body: 0x2004,
        hands: 0x3000,
        legs: 0x4000,
        feet: 0x5000,
        main: 0x6000,
        sub: 0x7000,
        ranged: 0x8000,
    };
    ent.look = Some(look);
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert!(matches!(
        s.entities[0].look,
        Some(LookData::Equipped { race: 3, .. })
    ));

    let mut pos_only = make_test_entity(42, None, EntityKind::Pc);
    pos_only.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pos_only,
        pos_present: true,
    });
    assert!(
        matches!(s.entities[0].look, Some(LookData::Equipped { race: 3, .. })),
        "look must persist across position-only refresh (no look bits set)"
    );

    let mut changed = make_test_entity(42, None, EntityKind::Pc);
    changed.look = Some(LookData::Standard { modelid: 99 });
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: changed,
        pos_present: true,
    });
    assert!(
        matches!(s.entities[0].look, Some(LookData::Standard { modelid: 99 })),
        "Some(new_look) must overwrite, not get preserved as the prior Equipped value"
    );
}

const SELF_CHAR_ID: u32 = 7;

fn self_test_look() -> ffxi_proto::decode::LookData {
    ffxi_proto::decode::LookData::Equipped {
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
    }
}

fn connected_self_state() -> SessionState {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::Connected {
        account_id: 42,
        char_id: SELF_CHAR_ID,
        character: "Tester".into(),
        zone_id: 100,
    });
    s
}

/// Self takes the costume from 0x037 and another player from its 0x0D. It rides beside the
/// gear look, and a zero clears it
/// (docs/costume-packet-fields-paired-implement-084c-w108-20261224.json).
#[test]
fn costume_ids_ride_beside_the_gear_look_and_clear() {
    const OTHER_ID: u32 = SELF_CHAR_ID + 1;
    let mut s = connected_self_state();
    s.apply_event(&AgentEvent::SelfLookUpdated {
        look: self_test_look(),
    });
    let upsert = |s: &mut SessionState, id: u32, costume: Option<u16>| {
        let mut entity = make_test_entity(id, Some("Tester"), EntityKind::Pc);
        entity.look = Some(self_test_look());
        entity.costume = costume;
        s.apply_event(&AgentEvent::EntityUpserted {
            entity,
            pos_present: true,
        });
    };
    let wire = |s: &SessionState, id: u32| {
        let entity = s.entities.iter().find(|e| e.id == id).unwrap();
        crate::wire_translate::entity_to_wire_in(s, entity)
    };
    upsert(&mut s, SELF_CHAR_ID, None);
    upsert(&mut s, OTHER_ID, Some(0));
    let gear = Some(crate::wire_translate::look_to_wire(self_test_look()));

    for (model, drawn) in [(31, Some(31)), (268, Some(268)), (0, None)] {
        s.pending_entity_upserts.clear();
        assert!(s.apply_event(&AgentEvent::SelfCostumeUpdated { model }));
        assert!(s.pending_entity_upserts.contains(&SELF_CHAR_ID));
        upsert(&mut s, OTHER_ID, Some(model));
        for id in [SELF_CHAR_ID, OTHER_ID] {
            assert_eq!(wire(&s, id).costume, drawn, "model {model}, id {id}");
            assert_eq!(wire(&s, id).look, gear, "model {model}, id {id}");
        }
    }

    // An update without the field keeps the last one.
    upsert(&mut s, OTHER_ID, Some(31));
    upsert(&mut s, OTHER_ID, None);
    assert_eq!(wire(&s, OTHER_ID).costume, Some(31));

    s.apply_event(&AgentEvent::SelfCostumeUpdated { model: 31 });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.self_costume, 0);
}

#[test]
fn self_look_updated_sets_look_on_self_entity() {
    let mut s = connected_self_state();
    let mut ent = make_test_entity(SELF_CHAR_ID, Some("Tester"), EntityKind::Pc);
    ent.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });

    let dirty = s.apply_event(&AgentEvent::SelfLookUpdated {
        look: self_test_look(),
    });
    assert!(dirty, "a new self look must mark the state dirty");
    assert_eq!(s.entities[0].look, Some(self_test_look()));
}

#[test]
fn self_look_latch_applies_when_grap_list_precedes_self_entity() {
    let mut s = connected_self_state();
    s.apply_event(&AgentEvent::SelfLookUpdated {
        look: self_test_look(),
    });

    let mut ent = make_test_entity(SELF_CHAR_ID, Some("Tester"), EntityKind::Pc);
    ent.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    assert_eq!(s.entities[0].look, Some(self_test_look()));
}

#[test]
fn self_look_survives_pos_only_upsert() {
    let mut s = connected_self_state();
    s.apply_event(&AgentEvent::SelfLookUpdated {
        look: self_test_look(),
    });
    let mut ent = make_test_entity(SELF_CHAR_ID, Some("Tester"), EntityKind::Pc);
    ent.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });

    let mut pos_only = make_test_entity(SELF_CHAR_ID, None, EntityKind::Pc);
    pos_only.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pos_only,
        pos_present: true,
    });
    assert_eq!(s.entities[0].look, Some(self_test_look()));
}

#[test]
fn self_look_latch_does_not_leak_to_other_entities() {
    let mut s = connected_self_state();
    s.apply_event(&AgentEvent::SelfLookUpdated {
        look: self_test_look(),
    });
    let mut other = make_test_entity(SELF_CHAR_ID + 1, Some("Someone"), EntityKind::Pc);
    other.look = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: other,
        pos_present: true,
    });
    assert_eq!(s.entities[0].look, None);
}

#[test]
fn entity_upserted_specialized_kind_resists_demotion_to_other() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(7, Some("Stout Servitor"), EntityKind::Npc),
        pos_present: true,
    });
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(7, Some("Stout Servitor"), EntityKind::Other),
        pos_present: true,
    });
    assert_eq!(s.entities[0].kind, EntityKind::Npc);
}

#[test]
fn entity_patched_by_id_sets_name_on_existing_entity() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(99, None, EntityKind::Other),
        pos_present: true,
    });
    s.apply_event(&AgentEvent::EntityPatched {
        id: Some(99),
        act_index: None,
        name: Some("Mihli Aliapoh".into()),
        kind: Some(EntityKind::Pet),
        hp_pct: None,
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    });
    assert_eq!(s.entities[0].name.as_deref(), Some("Mihli Aliapoh"));
    assert_eq!(s.entities[0].kind, EntityKind::Pet);
}

#[test]
fn entity_patched_by_act_index_resolves_when_id_unknown() {
    let mut s = SessionState::default();
    let mut ent = make_test_entity(0xABCD, None, EntityKind::Other);
    ent.act_index = 0x07A5;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: ent,
        pos_present: true,
    });
    s.apply_event(&AgentEvent::EntityPatched {
        id: None,
        act_index: Some(0x07A5),
        name: Some("Crab Familiar".into()),
        kind: Some(EntityKind::Pet),
        hp_pct: Some(75),
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    });
    assert_eq!(s.entities[0].name.as_deref(), Some("Crab Familiar"));
    assert_eq!(s.entities[0].kind, EntityKind::Pet);
    assert_eq!(s.entities[0].hp_pct, Some(75));
}

/// Self's entity carries no flags until its first 0x037
/// (vendor/server/src/map/packets/char_status.cpp) — the patch must
/// materialize rather than skip.
#[test]
fn entity_patched_allegiance_materializes_flags_and_preserves_the_rest() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, None, EntityKind::Pc),
        pos_present: true,
    });
    assert!(s.entities[0].char_flags.is_none());

    let changed = s.apply_event(&AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: Some(9),
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    });
    assert!(changed);
    let flags = s.entities[0].char_flags.expect("materialized by the patch");
    assert_eq!(flags.allegiance, 9);

    assert!(
        !s.apply_event(&AgentEvent::EntityPatched {
            id: Some(1),
            act_index: None,
            name: None,
            kind: None,
            hp_pct: None,
            allegiance: Some(9),
            new_character: None,
            mentor: None,
            anonymous: None,
            away: None,
            gm_level: None,
            gm_icon: None,
            invis: None,
            job_master_display: None,
            bazaar: None,
            linkshell: None,
            ballista_info: None,
            team_word: None,
        }),
        "a repeat of the same value is a no-op fold"
    );

    s.apply_event(&AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: Some(3),
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    });
    let flags = s.entities[0].char_flags.expect("still materialized");
    assert_eq!(
        flags.allegiance, 3,
        "a later value updates in place without zeroing the other flags"
    );
}

/// The self status packet is the only carrier of the player's own away and
/// anonymous flags.
#[test]
fn entity_patched_away_and_anonymous_reach_the_self_flags() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, None, EntityKind::Pc),
        pos_present: true,
    });
    let patch = |anonymous, away| AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: Some(anonymous),
        away: Some(away),
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    };
    assert!(s.apply_event(&patch(false, true)));
    let flags = s.entities[0].char_flags.expect("materialized by the patch");
    assert!(flags.away && !flags.anonymous);
    assert!(
        !s.apply_event(&patch(false, true)),
        "a repeat is a no-op fold"
    );
    assert!(s.apply_event(&patch(true, false)));
    let flags = s.entities[0].char_flags.unwrap();
    assert!(flags.anonymous && !flags.away);
}

#[test]
fn entity_patched_new_character_sets_and_clears_the_self_marker() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, None, EntityKind::Pc),
        pos_present: true,
    });
    let patch = |new_character| AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: Some(1),
        new_character: Some(new_character),
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    };

    assert!(s.apply_event(&patch(true)));
    let flags = s.entities[0].char_flags.expect("materialized by the patch");
    assert!(flags.new_character);
    assert_eq!(flags.allegiance, 1);

    assert!(!s.apply_event(&patch(true)), "a repeat is a no-op fold");
    assert!(s.apply_event(&patch(false)));
    assert!(!s.entities[0].char_flags.unwrap().new_character);
}

/// The self status packet is the only carrier of the player's own job-master
/// star flag (0x037 `Flags4.JobMasterFlag`).
#[test]
fn entity_patched_job_master_display_sets_and_clears_the_self_flag() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, None, EntityKind::Pc),
        pos_present: true,
    });
    let patch = |job_master_display| AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: Some(job_master_display),
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    };

    assert!(s.apply_event(&patch(true)));
    assert!(s.entities[0].char_flags.unwrap().job_master_display);
    assert!(!s.apply_event(&patch(true)), "a repeat is a no-op fold");
    assert!(s.apply_event(&patch(false)));
    assert!(!s.entities[0].char_flags.unwrap().job_master_display);
}

#[test]
fn entity_patched_bazaar_sets_and_clears_the_self_flag() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, None, EntityKind::Pc),
        pos_present: true,
    });
    let patch = |bazaar| AgentEvent::EntityPatched {
        id: Some(1),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: Some(bazaar),
        linkshell: None,
        ballista_info: None,
        team_word: None,
    };

    assert!(s.apply_event(&patch(true)));
    assert!(s.entities[0].char_flags.unwrap().bazaar);
    assert!(!s.apply_event(&patch(true)), "a repeat is a no-op fold");
    assert!(s.apply_event(&patch(false)));
    assert!(!s.entities[0].char_flags.unwrap().bazaar);
}

#[test]
fn name_extraction_miss_appends_to_ring_buffer_with_cap() {
    const BODY_BYTE_MASK: u32 = 0xFF;
    let mut s = SessionState::default();

    for i in 0..(NAME_MISSES_CAP as u32 + 5) {
        s.apply_event(&AgentEvent::NameExtractionMiss {
            miss: NameExtractionMiss {
                opcode: 0x00E,
                unique_no: i,
                act_index: i as u16,
                send_flag: 0,
                body_len: 64,
                body_hex: format!("{:02x}", i & BODY_BYTE_MASK),
                miss_kind: NameMissKind::NameBitClear,
                at_unix_ms: 1000 + u64::from(i),
            },
        });
    }
    assert_eq!(s.name_misses.len(), NAME_MISSES_CAP);

    assert_eq!(s.name_misses.front().unwrap().unique_no, 5);

    assert_eq!(
        s.name_misses.back().unwrap().unique_no,
        NAME_MISSES_CAP as u32 + 4
    );
}

#[test]
fn name_extraction_miss_round_trips_serde() {
    let miss = NameExtractionMiss {
        opcode: 0x00D,
        unique_no: 0x0102_0304,
        act_index: 0x07A5,
        send_flag: 0x09,
        body_len: 72,
        body_hex: "deadbeef".into(),
        miss_kind: NameMissKind::NameBitSetExtractionFailed,
        at_unix_ms: 1_700_000_000_123,
    };
    let s = serde_json::to_string(&miss).unwrap();
    let back: NameExtractionMiss = serde_json::from_str(&s).unwrap();
    assert_eq!(back.unique_no, 0x0102_0304);
    assert_eq!(back.miss_kind, NameMissKind::NameBitSetExtractionFailed);

    assert!(s.contains("name_bit_set_extraction_failed"));
}

#[test]
fn the_own_status_patch_sets_and_clears_the_linkshell_pearl() {
    const ME: u32 = 7;
    const COLOR: [u8; 3] = [0x1F, 0x2F, 0x3F];
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(ME, None, EntityKind::Pc),
        pos_present: true,
    });
    let patch = |linkshell| AgentEvent::EntityPatched {
        id: Some(ME),
        act_index: None,
        name: None,
        kind: None,
        hp_pct: None,
        allegiance: None,
        ballista_info: None,
        team_word: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell,
    };
    let pearl = |s: &SessionState| {
        s.entities[0]
            .char_flags
            .map(|f| (f.linkshell, f.linkshell_color))
    };

    assert!(s.apply_event(&patch(Some((true, COLOR)))));
    assert_eq!(pearl(&s), Some((true, COLOR)));
    assert!(s.apply_event(&patch(Some((false, [0; 3])))));
    assert_eq!(pearl(&s), Some((false, [0; 3])));
}

#[test]
fn entity_patched_for_unknown_entity_is_dropped() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityPatched {
        id: Some(1234),
        act_index: None,
        name: Some("Ghost".into()),
        kind: Some(EntityKind::Pet),
        hp_pct: None,
        allegiance: None,
        new_character: None,
        mentor: None,
        anonymous: None,
        away: None,
        gm_level: None,
        gm_icon: None,
        invis: None,
        job_master_display: None,
        bazaar: None,
        linkshell: None,
        ballista_info: None,
        team_word: None,
    });
    assert!(s.entities.is_empty());
}

#[test]
fn heal_command_roundtrip() {
    for (line, expect) in [
        (r#"{"cmd":"heal","mode":"toggle"}"#, HealMode::Toggle),
        (r#"{"cmd":"heal","mode":"on"}"#, HealMode::On),
        (r#"{"cmd":"heal","mode":"off"}"#, HealMode::Off),
    ] {
        let cmd: AgentCommand = serde_json::from_str(line).unwrap();
        match cmd {
            AgentCommand::Heal { mode } => assert_eq!(mode, expect, "for line {line}"),
            _ => panic!("wrong variant for {line}: {cmd:?}"),
        }
    }
}

#[test]
fn use_item_command_roundtrip() {
    let line = r#"{"cmd":"use_item","container":0,"slot":3,"item_no":4112,"target_id":42,"target_index":7}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    match cmd {
        AgentCommand::UseItem {
            container,
            slot,
            item_no,
            target_id,
            target_index,
        } => {
            assert_eq!(
                (container, slot, item_no, target_id, target_index),
                (0, 3, 4112, 42, 7)
            );
        }
        _ => panic!("wrong variant: {cmd:?}"),
    }
}

#[test]
fn bank_when_full_command_roundtrip() {
    let line = r#"{"cmd":"bank_when_full","threshold":90,"mog_house_zoneline":12345}"#;
    let cmd: AgentCommand = serde_json::from_str(line).unwrap();
    match cmd {
        AgentCommand::BankWhenFull {
            threshold,
            mog_house_zoneline,
        } => {
            assert_eq!((threshold, mog_house_zoneline), (90, 12345));
        }
        _ => panic!("wrong variant: {cmd:?}"),
    }
}

#[test]
fn reactor_goal_changed_event_roundtrip() {
    let ev = AgentEvent::ReactorGoalChanged {
        goal: ReactorGoalSnapshot::Engaged {
            target_id: 99,
            attack_issued: true,
        },
    };
    let s = serde_json::to_string(&ev).unwrap();
    let back: AgentEvent = serde_json::from_str(&s).unwrap();
    match back {
        AgentEvent::ReactorGoalChanged {
            goal:
                ReactorGoalSnapshot::Engaged {
                    target_id,
                    attack_issued,
                },
        } => {
            assert_eq!(target_id, 99);
            assert!(attack_issued);
        }
        other => panic!("wrong shape: {other:?}"),
    }
}

#[test]
fn reconnected_fold_writes_last_reconnect() {
    let mut s = SessionState::default();
    assert!(s.last_reconnect.is_none());
    s.apply_event(&AgentEvent::Reconnected { downtime_ms: 1234 });
    let info = s.last_reconnect.expect("set");
    assert_eq!(info.downtime_ms, 1234);
    assert!(info.at_unix_ms > 0, "wall-clock stamped");
}

#[test]
fn self_position_returns_self_entity_pos() {
    let mut s = SessionState::default();

    assert!(s.self_position().is_none());

    s.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: 99,
        character: "Self".into(),
        zone_id: 230,
    });

    assert!(s.self_position().is_none());

    s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            id: 99,
            act_index: 5,
            kind: EntityKind::Pc,
            name: Some("Self".into()),
            pos: Vec3 {
                x: 10.0,
                y: 20.0,
                z: 30.0,
            },
            heading: 64,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 40,
            speed_base: 40,
            look: None,
            npc_state: None,
            status: 0,
            char_flags: Default::default(),
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        },
        pos_present: true,
    });
    let p = s.self_position().expect("self entity present");
    assert_eq!(
        p.pos,
        Vec3 {
            x: 10.0,
            y: 20.0,
            z: 30.0
        }
    );
    assert_eq!(p.heading, 64);
    assert_eq!(p.speed, 40);
    assert_eq!(p.speed_base, 40);

    s.apply_event(&AgentEvent::PositionChanged {
        pos: Position {
            pos: Vec3 {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
            heading: 32,
            speed: 25,
            speed_base: 25,
        },
    });
    let p = s.self_position().expect("self entity present");
    assert_eq!(
        p.pos,
        Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0
        }
    );
    assert_eq!(p.heading, 32);
}

#[test]
fn reactor_goal_changed_fold_writes_current_goal() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::ReactorGoalChanged {
        goal: ReactorGoalSnapshot::Following {
            target_id: 42,
            distance: 3.0,
        },
    });
    match s.current_goal {
        Some(ReactorGoalSnapshot::Following {
            target_id,
            distance,
        }) => {
            assert_eq!(target_id, 42);
            assert!((distance - 3.0).abs() < 1e-3);
        }
        other => panic!("expected Following, got {other:?}"),
    }
}

#[test]
fn inventory_ready_sets_all_loaded() {
    let mut s = SessionState::default();
    assert!(!s.inventory.all_loaded);
    s.apply_event(&AgentEvent::InventoryReady);
    assert!(s.inventory.all_loaded);
}

#[test]
fn inventory_fold_capacities_writes_each_container() {
    let mut s = SessionState::default();
    let mut caps = vec![0u16; 18];
    caps[0] = 80;
    caps[1] = 200;
    caps[5] = 30;
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::Capacities { capacities: caps },
    });
    assert_eq!(s.inventory.containers[&0].capacity, 80);
    assert_eq!(s.inventory.containers[&1].capacity, 200);
    assert_eq!(s.inventory.containers[&5].capacity, 30);

    // A later 0 must land too — it is LSB's "container disabled" sentinel
    // (e.g. a lapsed Mog Locker lease), not an absence of data.
    let mut caps = vec![0u16; 18];
    caps[0] = 80;
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::Capacities { capacities: caps },
    });
    assert_eq!(
        s.inventory.containers[&5].capacity, 0,
        "capacity grants must not be sticky"
    );
}

#[test]
fn inventory_fold_slot_changed_inserts_then_updates_then_removes() {
    let mut s = SessionState::default();
    let slot = ItemSlot {
        index: 3,
        item_no: 4112,
        quantity: 5,
        locked: false,
        unselectable: false,
        lock_flg: 0,
        price: 0,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
    };

    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged { slot: slot.clone() },
    });
    assert_eq!(s.inventory.containers[&0].slots.len(), 1);
    assert_eq!(s.inventory.containers[&0].slots[0].quantity, 5);

    let mut updated = slot.clone();
    updated.quantity = 12;
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged { slot: updated },
    });
    assert_eq!(s.inventory.containers[&0].slots.len(), 1, "no duplication");
    assert_eq!(s.inventory.containers[&0].slots[0].quantity, 12);

    let mut removed = slot.clone();
    removed.quantity = 0;
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged { slot: removed },
    });
    assert!(s.inventory.containers[&0].slots.is_empty());
}

/// The server deletes temporary items on a zone change without sending empty
/// slots; the zone change drops them and keeps the other bags.
#[test]
fn zone_change_drops_temporary_items_only() {
    let mut s = SessionState::default();
    let slot = |index, item_no| ItemSlot {
        index,
        item_no,
        quantity: 1,
        locked: false,
        unselectable: false,
        lock_flg: 0,
        price: 0,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
    };
    for (container, item_no) in [(3u8, 5431u16), (0, 4112)] {
        s.apply_event(&AgentEvent::InventoryUpdated {
            container,
            update: InventoryUpdate::SlotChanged {
                slot: slot(1, item_no),
            },
        });
    }
    assert!(s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(234),
        to: 235,
        myroom: None,
        mog_zone_flag: false,
    }));
    assert!(s.inventory.containers[&3].slots.is_empty());
    assert_eq!(s.inventory.containers[&0].slots.len(), 1);
}

#[test]
fn inventory_fold_keeps_slots_in_index_order() {
    // LSB's zone-in flood sends equipped items first; the bag lists by slot.
    let mut s = SessionState::default();
    for (index, item_no) in [
        (3u8, 12631u16),
        (4, 12754),
        (2, 12883),
        (1, 13005),
        (6, 536),
        (5, 16534),
    ] {
        s.apply_event(&AgentEvent::InventoryUpdated {
            container: 0,
            update: InventoryUpdate::SlotChanged {
                slot: ItemSlot {
                    index,
                    item_no,
                    quantity: 1,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    price: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                },
            },
        });
    }
    let order: Vec<u8> = s.inventory.containers[&0]
        .slots
        .iter()
        .map(|s| s.index)
        .collect();
    assert_eq!(order, [1, 2, 3, 4, 5, 6]);
}

#[test]
fn inventory_fold_item_list_after_item_attr_keeps_charge_state() {
    let mut s = SessionState::default();
    let charged = ItemSlot {
        index: 3,
        item_no: 28652,
        quantity: 1,
        locked: false,
        unselectable: false,
        lock_flg: 0,
        price: 0,
        charges_remaining: Some(1),
        next_use_vana_ts: Some(1_000),
        use_delay_end_vana_ts: Some(5_030),
        ready: Some(false),
    };
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged {
            slot: charged.clone(),
        },
    });

    let bare = ItemSlot {
        locked: true,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
        ..charged.clone()
    };
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged { slot: bare },
    });
    let slots = &s.inventory.containers[&0].slots;
    assert_eq!(slots.len(), 1);
    assert!(slots[0].locked, "the ITEM_LIST lock flag still applies");
    assert_eq!(slots[0].charges_remaining, Some(1));
    assert_eq!(slots[0].use_delay_end_vana_ts, Some(5_030));
    assert_eq!(slots[0].ready, Some(false));

    let replaced = ItemSlot {
        item_no: 4112,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
        ..charged
    };
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged { slot: replaced },
    });
    let slots = &s.inventory.containers[&0].slots;
    assert_eq!(slots[0].item_no, 4112);
    assert_eq!(
        slots[0].charges_remaining, None,
        "a different item in the slot takes no timers from its predecessor"
    );
}

/// The packet order an enchanted-equipment use produces
/// (vendor/server/src/map/ai/states/item_state.cpp CItemState::init then CItemState::Cleanup):
/// a bare ITEM_LIST marks the slot NoSelect as the use starts, and only seconds later — once the
/// item state exits — does the ITEM_ATTR carrying the new recast arrive. The NoSelect slot has no
/// charge info of its own, so folding it must keep the charges *and* take the new lock.
#[test]
fn inventory_fold_no_select_covers_a_use_until_its_recast_lands() {
    let mut s = SessionState::default();
    let equipped = ItemSlot {
        index: 3,
        item_no: 28652,
        quantity: 1,
        locked: true,
        unselectable: false,
        lock_flg: 0,
        price: 0,
        charges_remaining: Some(1),
        next_use_vana_ts: Some(0),
        use_delay_end_vana_ts: Some(0),
        ready: Some(true),
    };
    let fold = |s: &mut SessionState, slot: ItemSlot| {
        s.apply_event(&AgentEvent::InventoryUpdated {
            container: 0,
            update: InventoryUpdate::SlotChanged { slot },
        });
    };
    fold(&mut s, equipped.clone());

    let bare = |unselectable| ItemSlot {
        unselectable,
        lock_flg: 0,
        charges_remaining: None,
        next_use_vana_ts: None,
        use_delay_end_vana_ts: None,
        ready: None,
        ..equipped.clone()
    };
    fold(&mut s, bare(true));
    let slot = &s.inventory.containers[&0].slots[0];
    assert!(slot.unselectable, "the use owns the slot");
    assert_eq!(
        slot.charges_remaining,
        Some(1),
        "a lock-only update restates no charge info and must not erase it"
    );

    fold(&mut s, bare(false));
    fold(
        &mut s,
        ItemSlot {
            next_use_vana_ts: Some(86_400),
            ready: Some(false),
            ..equipped
        },
    );
    let slot = &s.inventory.containers[&0].slots[0];
    assert!(
        !slot.unselectable,
        "the use resolves: the slot is selectable again, and the recast is what keeps it greyed"
    );
    assert_eq!(slot.next_use_vana_ts, Some(86_400));
}

#[test]
fn inventory_fold_quantity_changed_updates_existing_slot_only() {
    let mut s = SessionState::default();

    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::QuantityChanged {
            index: 7,
            quantity: 99,
            locked: false,
            lock_flg: 0,
        },
    });

    assert!(
        s.inventory
            .containers
            .get(&0)
            .map(|c| c.slots.is_empty())
            .unwrap_or(true),
        "ITEM_NUM without prior ITEM_LIST drops"
    );

    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::SlotChanged {
            slot: ItemSlot {
                index: 7,
                item_no: 4112,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                price: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
            },
        },
    });
    s.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update: InventoryUpdate::QuantityChanged {
            index: 7,
            quantity: 25,
            locked: true,
            lock_flg: 0,
        },
    });
    let slot = &s.inventory.containers[&0].slots[0];
    assert_eq!(slot.quantity, 25);
    assert!(slot.locked, "lock flag updated");
    assert_eq!(slot.item_no, 4112, "item_no preserved (qty-only update)");
}

#[test]
fn auction_events_fold_open_browse_history_and_busy() {
    let mut s = SessionState::default();
    assert!(!s.auction.open);

    assert!(s.apply_event(&AgentEvent::AuctionMenuOpened));
    assert!(s.auction.open);

    s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::Downloading,
    });
    assert_eq!(s.auction.busy, Some(AuctionBusy::Downloading));

    s.apply_event(&AgentEvent::AuctionBrowseResults {
        category: 35,
        total: 2,
        listings: vec![AhListingView {
            item_id: 4096,
            singles_for_sale: 3,
            stacks_for_sale: Some(1),
        }],
    });
    let browse = s.auction.browse.as_ref().expect("catalog stored");
    assert_eq!(browse.category, 35);
    assert_eq!(browse.listings[0].singles_for_sale, 3);
    assert_eq!(s.auction.busy, None, "results clear the spinner");

    s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::Downloading,
    });
    s.apply_event(&AgentEvent::AuctionSearchFailed);
    assert_eq!(s.auction.busy, None, "failure clears the spinner");

    s.apply_event(&AgentEvent::AuctionHistoryResults {
        history: AhHistoryView {
            item_id: 4096,
            stack: true,
            open_listings: 4,
            category: 35,
            sales: vec![AhSaleView {
                price: 1180,
                sell_date: 1_754_000_000,
                seller: "Atti".into(),
                buyer: "Verilight".into(),
            }],
        },
    });
    assert_eq!(s.auction.history.view().unwrap().sales.len(), 1);

    s.apply_event(&AgentEvent::AuctionHistoryPending);
    assert_eq!(s.auction.history, AuctionHistory::Pending);
    s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::Downloading,
    });
    s.apply_event(&AgentEvent::AuctionHistoryUnavailable);
    assert_eq!(s.auction.history, AuctionHistory::Unavailable);
    assert_eq!(s.auction.busy, None, "unavailable clears the spinner");

    s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::PlacingBid,
    });
    s.apply_event(&AgentEvent::AuctionBidResult {
        ok: false,
        item_no: 17440,
        price: 490,
        quantity: 1,
        result: 0xC5,
    });
    assert_eq!(s.auction.busy, None, "bid verdict clears the spinner");
}

#[test]
fn an_own_bid_stays_unanswered_until_its_result_arrives() {
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::PlacingBid,
    }));
    s.apply_event(&AgentEvent::AuctionOpStarted {
        op: AuctionBusy::Downloading,
    });
    s.apply_event(&AgentEvent::AuctionSearchFailed);
    assert!(s.auction.bid_unanswered, "a search does not answer the bid");
    assert!(s.apply_event(&AgentEvent::AuctionBidAnswered));
    assert!(!s.auction.bid_unanswered);
}

#[test]
fn auction_sell_quote_sales_slots_and_zone_reset() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::AuctionMenuOpened);

    let quote = AhFeeQuote {
        fee: 9,
        inventory_slot: 5,
        item_no: 4570,
        stack: true,
        asking_price: 1180,
    };
    s.apply_event(&AgentEvent::AuctionSellQuote {
        quote: Some(quote),
        result: ffxi_proto::decode::AUCTION_RESULT_OPEN,
    });
    assert_eq!(s.auction.fee_quote, Some(quote));

    s.apply_event(&AgentEvent::AuctionSellResult {
        ok: true,
        result: ffxi_proto::decode::AUCTION_RESULT_OPEN,
    });
    assert_eq!(s.auction.fee_quote, None, "listed sale consumes the quote");

    // A new AskCommit retires an earlier quote, even one naming the same
    // listing, so it cannot promote the new request (kuluu-next-ed7).
    s.apply_event(&AgentEvent::AuctionSellQuote {
        quote: Some(quote),
        result: ffxi_proto::decode::AUCTION_RESULT_OPEN,
    });
    assert!(s.apply_event(&AgentEvent::AuctionSellRequested));
    assert_eq!(
        s.auction.fee_quote, None,
        "a new request retires the old quote"
    );

    let sale = AhSaleStatus {
        stat: ffxi_proto::decode::AUCTION_SALE_STAT_LISTED,
        item_no: 4570,
        quantity: 12,
        price: 1180,
        market_no: 4,
        timestamp: 0,
    };
    s.apply_event(&AgentEvent::AuctionSalesSlot {
        slot: 3,
        sale: Some(sale.clone()),
    });
    assert_eq!(s.auction.sales_status[3], Some(sale));

    s.apply_event(&AgentEvent::AuctionSalesStatusReset { result: 246 });
    assert!(
        s.auction.sales_status[3].is_some(),
        "throttled Info keeps slots"
    );
    s.apply_event(&AgentEvent::AuctionSalesStatusReset {
        result: ffxi_proto::decode::AUCTION_RESULT_OPEN,
    });
    assert!(s.auction.sales_status.iter().all(Option::is_none));

    assert!(!s.apply_event(&AgentEvent::AuctionSalesSlot {
        slot: AUCTION_SLOTS as u8,
        sale: None,
    }));

    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(234),
        to: 235,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.auction, AuctionState::default(), "AH is zone-local");
}

#[test]
fn check_result_accumulates_equipment_batches_and_general() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(0, 17440), (4, 12511)],
        augment_headers: vec![],
    });
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(15, 13465)],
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
    let r = s.check_result.as_ref().expect("accumulated");
    assert_eq!(r.target_id, 0xCAFE);
    assert_eq!(r.equipped[0], Some(17440), "batch 1 Main");
    assert_eq!(r.equipped[4], Some(12511), "batch 1 Head");
    assert_eq!(r.equipped[15], Some(13465), "batch 2 Back");
    assert_eq!(r.equipped[1], None, "unsent slot stays empty");
    assert_eq!((r.main_job, r.main_job_lv), (1, 75));
    assert_eq!((r.sub_job, r.sub_job_lv), (13, 37));
    assert_eq!(r.linkshell, "Kuluu");
}

#[test]
fn a_check_batch_without_augment_headers_still_reads() {
    let batch = AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(0, 17440), (4, 12511)],
        augment_headers: vec![[2, 1], [3, 0]],
    };
    let mut s = SessionState::default();
    s.apply_event(&batch);
    let headers = s.check_result.as_ref().unwrap().equipped_augment_headers;
    assert_eq!((headers[0], headers[4]), ([2, 1], [3, 0]));

    let mut stored = serde_json::to_value(&batch).unwrap();
    let removed = stored
        .as_object_mut()
        .and_then(|fields| fields.remove("augment_headers"));
    assert!(removed.is_some());
    assert_eq!(stored["items"], serde_json::json!([[0, 17440], [4, 12511]]));
    let earlier: AgentEvent = serde_json::from_value(stored).unwrap();
    let mut s = SessionState::default();
    s.apply_event(&earlier);
    let r = s.check_result.as_ref().unwrap();
    assert_eq!((r.equipped[0], r.equipped[4]), (Some(17440), Some(12511)));
    assert_eq!(r.equipped_augment_headers[0], [0; 2]);
}

#[test]
fn check_message_is_kept_beside_the_result_and_cleared_with_it() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::CheckMessageReceived {
        name: "Aliya".into(),
        message: "Sneak oil 2k".into(),
        own: false,
    });
    let m = s.check_message.as_ref().expect("message stored");
    assert_eq!(m.name, "Aliya");
    assert_eq!(m.message, "Sneak oil 2k");

    // The 0x0CA lands before the 0x0C9 batches
    // (0x0dd_equip_inspect.cpp GP_CLI_COMMAND_EQUIP_INSPECT::process), so a later result must not drop it.
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(0, 17440)],
        augment_headers: vec![],
    });
    assert!(s.check_message.is_some(), "gear batch keeps the message");

    s.apply_event(&AgentEvent::CheckCleared);
    assert!(s.check_message.is_none(), "a fresh /check drops it");
}

#[test]
fn own_inspect_message_stores_the_bazaar_comment_and_clears_on_zone_change_and_disconnect() {
    let mut state = SessionState::default();
    state.apply_event(&AgentEvent::Connected {
        account_id: 7,
        char_id: 9,
        character: "Survey".into(),
        zone_id: 230,
    });
    assert!(state.apply_event(&AgentEvent::CheckMessageReceived {
        name: "Survey".into(),
        message: "Survey goods".into(),
        own: true,
    }));
    assert_eq!(state.own_bazaar_message.as_deref(), Some("Survey goods"));
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state)
            .own_bazaar_message
            .as_deref(),
        Some("Survey goods")
    );

    state.apply_event(&AgentEvent::CheckMessageReceived {
        name: "Aliya".into(),
        message: "Sneak oil 2k".into(),
        own: false,
    });
    assert_eq!(
        state.own_bazaar_message.as_deref(),
        Some("Survey goods"),
        "another player's message does not replace our comment"
    );

    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 100,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(
        state.own_bazaar_message.is_none(),
        "a zone change drops the old comment until the new own packet"
    );
    state.apply_event(&AgentEvent::CheckMessageReceived {
        name: "Survey".into(),
        message: "Survey goods".into(),
        own: true,
    });
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    }));
    assert!(state.own_bazaar_message.is_none());
}

#[test]
fn bazaar_rows_merge_by_slot_and_sold_out_rows_leave() {
    let mut s = SessionState::default();
    let row = |index: u8, quantity: u32, price: u32| AgentEvent::BazaarItemReceived {
        index,
        item_no: 4096,
        quantity,
        price,
        tax_rate: 500,
    };

    assert!(
        !s.apply_event(&row(3, 5, 100)),
        "a row with no open bazaar is dropped"
    );

    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Aliya".into(),
    });
    s.apply_event(&row(5, 2, 900));
    s.apply_event(&row(3, 5, 100));
    let view = s.bazaar.as_ref().expect("open");
    assert_eq!(
        view.items.iter().map(|i| i.index).collect::<Vec<_>>(),
        vec![3, 5],
        "rows sort by seller slot"
    );

    // The post-purchase refresh re-sends the same slot rather than adding one.
    s.apply_event(&row(3, 4, 100));
    let view = s.bazaar.as_ref().expect("open");
    assert_eq!(view.items.len(), 2, "same slot merges");
    assert_eq!(view.items[0].quantity, 4);

    // A depleted slot comes back priced 0 (0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process).
    s.apply_event(&row(3, 0, 0));
    let view = s.bazaar.as_ref().expect("open");
    assert_eq!(
        view.items.iter().map(|i| i.index).collect::<Vec<_>>(),
        vec![5]
    );
}

#[test]
fn bazaar_other_buyer_sale_prints_the_reference_line_and_mode() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut s = SessionState {
        item_wording: crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root))),
        ..SessionState::default()
    };
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Bazaark".into(),
    });
    s.apply_event(&AgentEvent::BazaarItemReceived {
        index: 9,
        item_no: 4096,
        quantity: 2,
        price: 100,
        tax_rate: 500,
    });
    s.apply_event(&AgentEvent::BazaarSoldToOther {
        buyer: "Wavebuyer".into(),
        index: 9,
        quantity: 1,
    });
    let line = s.chat.last().expect("sale line");
    assert_eq!(line.text, "Wavebuyer bought a fire crystal.");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(138)
        }
    );

    s.apply_event(&AgentEvent::BazaarSoldToOther {
        buyer: "Wavebuyer".into(),
        index: 4,
        quantity: 1,
    });
    assert_eq!(
        s.chat.last().expect("empty-slot line").text,
        "Wavebuyer bought ."
    );
}

#[test]
fn bazaar_last_unit_sale_closes_with_the_close_line_before_the_sale_line() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut s = SessionState {
        item_wording: crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root))),
        ..SessionState::default()
    };
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Bazaark".into(),
    });
    s.apply_event(&AgentEvent::BazaarItemReceived {
        index: 25,
        item_no: 4096,
        quantity: 12,
        price: 50,
        tax_rate: 500,
    });
    s.apply_event(&AgentEvent::BazaarSoldToOther {
        buyer: "Bazaarr".into(),
        index: 25,
        quantity: 12,
    });
    assert!(s.bazaar.is_none(), "the emptied list closes");
    let tail: Vec<_> = s.chat.iter().rev().take(2).rev().collect();
    assert_eq!(
        tail[0].text,
        "Bazaark's bazaar was closed midway through your transaction."
    );
    assert_eq!(
        tail[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
    assert_eq!(tail[1].text, "Bazaarr bought 12 fire crystals.");
    assert_eq!(
        tail[1].channel,
        ChatChannel::GameMessage {
            log_mode: Some(138)
        }
    );
    // The server's own close afterwards prints no second line.
    let before = s.chat.len();
    s.apply_event(&AgentEvent::BazaarClosed { server: true });
    assert_eq!(s.chat.len(), before);
}

#[test]
fn bazaar_server_close_prints_closed_midway_and_own_exit_prints_nothing() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Bazaark".into(),
    });
    let before = s.chat.len();
    s.apply_event(&AgentEvent::BazaarClosed { server: false });
    assert_eq!(s.chat.len(), before, "our own exit prints no line");

    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Bazaark".into(),
    });
    s.apply_event(&AgentEvent::BazaarClosed { server: true });
    let line = s.chat.last().expect("closed-midway line");
    assert_eq!(
        line.text,
        "Bazaark's bazaar was closed midway through your transaction."
    );
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
    assert!(s.bazaar.is_none());
}

#[test]
fn bazaar_buy_success_prints_the_seller_bazaar_line_in_mode_121() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BazaarBuyResult {
        ok: true,
        seller: "Surveynat".into(),
    });
    let line = s.chat.last().expect("purchase line");
    assert_eq!(line.text, "You made a purchase from Surveynat's bazaar.");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
}

#[test]
fn bazaar_buy_refusal_prints_the_reference_error_line() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BazaarBuyResult {
        ok: false,
        seller: "Surveynat".into(),
    });
    let line = s.chat.last().expect("refusal line");
    assert_eq!(line.text, "You were unable to make that purchase.");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(123)
        }
    );
}

#[test]
fn bazaar_view_drops_on_close_and_on_zone_change() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Aliya".into(),
    });
    assert!(s.apply_event(&AgentEvent::BazaarClosed { server: false }));
    assert!(s.bazaar.is_none());

    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Aliya".into(),
    });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.bazaar.is_none(), "the seller is a zone-local entity");
}

#[test]
fn bazaar_view_closes_silently_when_the_seller_entity_despawns() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BazaarOpened {
        seller_id: 0xCAFE,
        seller_index: 0x123,
        seller_name: "Aliya".into(),
    });
    let before = s.chat.len();
    s.apply_event(&AgentEvent::EntityRemoved { id: 0xBEEF });
    assert!(
        s.bazaar.is_some(),
        "another entity's despawn keeps the wares open"
    );
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 0xCAFE }));
    assert!(s.bazaar.is_none(), "the seller despawn closes the wares");
    assert_eq!(s.chat.len(), before, "the close prints no line");
}

#[test]
fn check_result_resets_on_new_target_and_clears() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(0, 17440)],
        augment_headers: vec![],
    });
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xBEEF,
        act_index: 0x456,
        items: vec![(4, 12511)],
        augment_headers: vec![],
    });
    let r = s.check_result.as_ref().expect("new target");
    assert_eq!(r.target_id, 0xBEEF);
    assert_eq!(r.equipped[0], None, "old target's gear dropped");
    assert_eq!(r.equipped[4], Some(12511));

    s.apply_event(&AgentEvent::CheckCleared);
    assert!(
        s.check_result.is_none(),
        "outbound /check drops stale result"
    );

    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xBEEF,
        act_index: 0x456,
        items: vec![(4, 12511)],
        augment_headers: vec![],
    });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.check_result.is_none(), "zone change drops stale result");
}

#[test]
fn check_equip_out_of_range_slot_is_ignored() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::CheckEquipReceived {
        target_id: 0xCAFE,
        act_index: 0x123,
        items: vec![(16, 17440), (0xFF, 1)],
        augment_headers: vec![],
    });
    let r = s.check_result.as_ref().expect("result created");
    assert!(r.equipped.iter().all(|c| c.is_none()));
}

#[test]
fn snapshots_share_the_chat_history_until_a_line_arrives() {
    let mut s = SessionState::default();
    let line = |text: &str| ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::Say,
        sender: "x".into(),
        text: text.into(),
        server_ts: 0,
        relation: None,
        result: None,
        battle: None,
    };
    s.push_chat(line("first"));
    let first = crate::wire_translate::state_to_snapshot(&s).chat;
    assert!(first.ptr_eq(&crate::wire_translate::state_to_snapshot(&s).chat));
    s.push_chat(line("second"));
    let second = crate::wire_translate::state_to_snapshot(&s).chat;
    assert_eq!((first.len(), second.len()), (1, 2));
    assert_eq!(second[1].text, "second");
}

#[test]
fn apply_event_caps_chat_history() {
    let mut s = SessionState::default();
    for i in 0..(CHAT_HISTORY_CAP + 1) {
        s.apply_event(&AgentEvent::ChatLine {
            line: ChatLine {
                spans: Vec::new(),
                channel: ChatChannel::Say,
                sender: "x".into(),
                text: format!("msg {i}"),
                server_ts: 0,
                relation: None,
                result: None,
                battle: None,
            },
        });
    }
    assert_eq!(s.chat.len(), CHAT_HISTORY_CAP - 49);
    assert_eq!(s.chat_dropped, 50);
    assert_eq!(s.chat[0].text, "msg 50");
}

#[test]
fn the_blacklist_keeps_no_more_than_the_client_holds() {
    use ffxi_proto::blacklist::{BlacklistEntry, BlacklistList, LIST_CAPACITY, LIST_SLOTS};
    let page = |first: usize, reset| AgentEvent::BlacklistListed {
        list: BlacklistList {
            entries: (first..first + LIST_SLOTS)
                .map(|n| BlacklistEntry {
                    id: n as u32,
                    name: format!("Name{n}"),
                })
                .collect(),
            reset,
            last: false,
        },
    };
    let mut s = SessionState::default();
    for number in 0..=LIST_CAPACITY / LIST_SLOTS {
        s.apply_event(&page(number * LIST_SLOTS, number == 0));
    }
    assert_eq!(s.blacklist.len(), LIST_CAPACITY);
    assert_eq!(s.blacklist[LIST_SLOTS].id, LIST_SLOTS as u32);
}

#[test]
fn the_zone_in_blacklist_without_a_reset_bit_replaces_the_old_zones_list() {
    use ffxi_proto::blacklist::{BlacklistEntry, BlacklistList};
    let entry = |id: u32, name: &str| BlacklistEntry {
        id,
        name: name.into(),
    };
    let page = |entries: Vec<BlacklistEntry>, last| AgentEvent::BlacklistListed {
        list: BlacklistList {
            entries,
            reset: false,
            last,
        },
    };
    let zone = |to| AgentEvent::ZoneChanged {
        from: None,
        to,
        myroom: None,
        mog_zone_flag: false,
    };
    let peer = entry(8, "Shadenative");
    let offline = entry(9, "Shadecheck");
    let mut s = SessionState::default();
    for to in [247, 230] {
        s.apply_event(&zone(kuluu_snapshot::ZONE_UNKNOWN));
        s.apply_event(&zone(to));
        s.apply_event(&page(vec![peer.clone()], false));
        s.apply_event(&page(vec![offline.clone()], true));
        assert_eq!(s.blacklist, [peer.clone(), offline.clone()]);
    }
    // Within one zone the client appends and replaces nothing (0x100e0680).
    s.apply_event(&page(vec![peer.clone()], true));
    assert_eq!(s.blacklist, [peer.clone(), offline, peer]);
}

#[test]
fn a_blacklisted_speaker_leaves_no_chat_line_until_deleted() {
    use ffxi_proto::blacklist::{BlacklistOp, BlacklistOutcome, BlacklistResult};
    let say = |channel| AgentEvent::ChatLine {
        line: ChatLine {
            spans: Vec::new(),
            channel,
            sender: "Shadenative".into(),
            text: "hi".into(),
            server_ts: 0,
            relation: None,
            result: None,
            battle: None,
        },
    };
    let answer = |outcome| AgentEvent::BlacklistAnswered {
        result: BlacklistResult {
            account_id: 1005,
            name: "Shadenative".into(),
            outcome,
        },
    };
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::BlacklistRequested {
        op: BlacklistOp::Add,
    });
    s.apply_event(&answer(BlacklistOutcome::Added));
    assert_eq!(s.blacklist.len(), 1);
    for channel in [
        ChatChannel::Say,
        ChatChannel::Tell,
        ChatChannel::Shout,
        ChatChannel::Yell,
    ] {
        s.apply_event(&say(channel));
    }
    s.apply_event(&say(ChatChannel::Party));
    assert_eq!(s.chat.len(), 1);
    s.apply_event(&AgentEvent::BlacklistRequested {
        op: BlacklistOp::Delete,
    });
    s.apply_event(&answer(BlacklistOutcome::Failed));
    assert_eq!(
        s.blacklist_reply.map(|(_, r)| r),
        Some(kuluu_snapshot::BlacklistReply::FailedRemove)
    );
    s.apply_event(&answer(BlacklistOutcome::Deleted));
    assert!(s.blacklist.is_empty());
    s.apply_event(&say(ChatChannel::Say));
    assert_eq!(s.chat.len(), 2);
}

#[test]
fn apply_event_reports_real_mutations_only() {
    let mut s = SessionState::default();

    // Machine-input / notification-only events never mutate folded state.
    assert!(!s.apply_event(&AgentEvent::HumanReleased));
    assert!(!s.apply_event(&AgentEvent::FishingEnded));

    // A repeated weather packet is a new request, which the renderer must see.
    for requests in 1..=2 {
        assert!(s.apply_event(&AgentEvent::WeatherUpdated {
            weather_number: 6,
            transition_minutes: 0,
        }));
        assert_eq!(s.weather_requests, requests);
    }

    assert!(s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Authenticating,
    }));
    assert!(!s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Authenticating,
    }));
}

/// A 0x058 target push with no engage goal of our own (an /assist push, a
/// stray commit) never arms the weapon: the byte stays NONE.
#[test]
fn target_push_without_an_engage_goal_never_draws() {
    use ffxi_proto::decode::animation::NONE;
    let mut s = SessionState::default();
    assert!(!s.apply_event(&AgentEvent::TargetChanged {
        target_id: Some(99)
    }));
    assert_eq!(s.self_server_status, NONE);
}

/// With our engage pending, the server's 0x058 is the accept: the byte flips
/// to ATTACK on it, before any 0x037 arrives. The standing Engaged goal
/// (a re-aim while fighting) passes the same gate.
#[test]
fn target_push_with_the_engage_goal_draws_on_the_accept() {
    use ffxi_proto::decode::animation::{ATTACK, NONE};
    for goal in [
        ReactorGoalSnapshot::Engaging {
            target_id: 99,
            attack_issued: true,
        },
        ReactorGoalSnapshot::Engaged {
            target_id: 99,
            attack_issued: true,
        },
    ] {
        let mut s = SessionState::default();
        s.apply_event(&AgentEvent::ReactorGoalChanged { goal });
        assert_eq!(
            s.self_server_status, NONE,
            "sending the engage draws nothing"
        );
        assert!(s.apply_event(&AgentEvent::TargetChanged {
            target_id: Some(99)
        }));
        assert_eq!(s.self_server_status, ATTACK);
    }
}

/// The refusal event is inert in the fold: the reactor owns the goal change,
/// and the byte never moved.
#[test]
fn engage_refused_changes_nothing_in_the_fold() {
    use ffxi_proto::decode::animation::NONE;
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::ReactorGoalChanged {
        goal: ReactorGoalSnapshot::Engaging {
            target_id: 99,
            attack_issued: true,
        },
    });
    assert!(!s.apply_event(&AgentEvent::EngageRefused {
        message_num: crate::session::MSG_BASIC_WAIT_LONGER
    }));
    assert_eq!(s.self_server_status, NONE);
}

#[test]
fn engaging_goal_event_roundtrip() {
    let ev = AgentEvent::ReactorGoalChanged {
        goal: ReactorGoalSnapshot::Engaging {
            target_id: 99,
            attack_issued: false,
        },
    };
    let s = serde_json::to_string(&ev).unwrap();
    let back: AgentEvent = serde_json::from_str(&s).unwrap();
    assert!(matches!(
        back,
        AgentEvent::ReactorGoalChanged {
            goal: ReactorGoalSnapshot::Engaging {
                target_id: 99,
                attack_issued: false,
            },
        }
    ));
}

/// 0x037 remains the authority in both directions: it can flip the byte to
/// ATTACK on its own and back to NONE, and a 0x058 clear also sheathes.
#[test]
fn char_status_and_target_clear_both_move_the_byte() {
    use ffxi_proto::decode::animation::{ATTACK, NONE};
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::SelfServerStatus {
        status: ATTACK,
        mount_id: 0
    }));
    assert_eq!(s.self_server_status, ATTACK);
    assert!(s.apply_event(&AgentEvent::TargetChanged { target_id: None }));
    assert_eq!(s.self_server_status, NONE);
    assert!(s.apply_event(&AgentEvent::SelfServerStatus {
        status: ATTACK,
        mount_id: 0
    }));
    assert!(s.apply_event(&AgentEvent::SelfServerStatus {
        status: NONE,
        mount_id: 0
    }));
    assert_eq!(s.self_server_status, NONE);
}

/// A cutscene's 0x7E mount cue arms the local mount on the client; a stale on-foot
/// 0x037 must not clobber it until the server re-asserts a mounted byte of its own.
#[test]
fn cutscene_mount_latch_releases_on_terminal_lifecycle() {
    use ffxi_proto::decode::animation::{CHOCOBO, NONE};
    for terminal in [
        AgentEvent::CutsceneEnded,
        AgentEvent::Disconnected {
            reason: "fixture".into(),
        },
    ] {
        let mut state = SessionState::default();
        state.apply_event(&AgentEvent::CsMountArmed {
            status: CHOCOBO,
            mount_id: 0,
        });
        state.apply_event(&terminal);
        assert!(!state.cs_mount_armed);
        state.apply_event(&AgentEvent::SelfServerStatus {
            status: NONE,
            mount_id: 0,
        });
        assert_eq!(state.self_server_status, NONE);
    }
}

/// The parts of a 0x7E case 3 or 6 cue dress the local player's chocobo until
/// the next mount write.
#[test]
fn a_cutscene_chocobo_takes_its_cue_parts() {
    use ffxi_proto::decode::animation::CHOCOBO;
    let armed = AgentEvent::CsMountArmed {
        status: CHOCOBO,
        mount_id: 0,
    };
    let mount = |state: &SessionState| crate::wire_translate::state_to_snapshot(state).self_mount;
    let mut state = SessionState::default();
    state.apply_event(&armed);
    let plain = mount(&state);
    state.apply_event(&AgentEvent::CsChocoboParts {
        race: 36,
        models: [1, 2, 3, 4, 5],
    });
    assert_eq!(
        mount(&state),
        Some(kuluu_snapshot::Mount::EventChocobo {
            race: 36,
            models: [1, 2, 3, 4, 5]
        })
    );
    state.apply_event(&armed);
    assert_eq!(mount(&state), plain);
}

/// The personal chocobo's words stay after a dismount, for the departing bird.
#[test]
fn a_plain_cutscene_chocobo_does_not_wear_the_last_personal_one() {
    use ffxi_proto::decode::animation::{CHOCOBO, NONE};
    let mount = |state: &SessionState| crate::wire_translate::state_to_snapshot(state).self_mount;
    let armed = AgentEvent::CsMountArmed {
        status: CHOCOBO,
        mount_id: 0,
    };
    let mut plain = SessionState::default();
    plain.apply_event(&armed);

    let mut state = SessionState::default();
    for event in [
        AgentEvent::SelfChocoboIndex { index: 2 },
        AgentEvent::SelfChocoboPropertiesReceived {
            properties: [1 << 9 | 1, 0],
        },
        AgentEvent::SelfServerStatus {
            status: CHOCOBO,
            mount_id: 0,
        },
    ] {
        state.apply_event(&event);
    }
    let personal = mount(&state);
    assert!(matches!(
        personal,
        Some(kuluu_snapshot::Mount::PersonalChocobo { .. })
    ));
    state.apply_event(&armed);
    assert_eq!(mount(&state), personal, "still riding it");

    for event in [
        AgentEvent::SelfChocoboIndex { index: 0 },
        AgentEvent::SelfServerStatus {
            status: CHOCOBO,
            mount_id: 0,
        },
        AgentEvent::SelfServerStatus {
            status: NONE,
            mount_id: 0,
        },
        armed,
    ] {
        state.apply_event(&event);
    }
    assert_eq!(mount(&state), mount(&plain));
}

#[test]
fn cs_mount_cue_holds_against_stale_on_foot_char_status() {
    use ffxi_proto::decode::animation::{CHOCOBO, NONE};
    let mut s = SessionState::default();
    // The CS cue arms the mount (status 5 = chocobo).
    assert!(s.apply_event(&AgentEvent::CsMountArmed {
        status: CHOCOBO,
        mount_id: 0
    }));
    assert_eq!(s.self_server_status, CHOCOBO);
    assert!(s.cs_mount_armed, "the cue arms the latch");

    // A stale on-foot 0x037 (the server never saw the cue) is dropped.
    assert!(
        !s.apply_event(&AgentEvent::SelfServerStatus {
            status: NONE,
            mount_id: 0
        }),
        "the stale on-foot byte must not clobber the cue's write"
    );
    assert_eq!(s.self_server_status, CHOCOBO, "the mount byte survives");
    assert!(s.cs_mount_armed, "the latch stays armed");

    // The server's own mounted byte (MOUNTED effect at event finish) releases the latch.
    // The byte is already CHOCOBO, so `apply_event` reports no change — but the latch
    // is released regardless.
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: CHOCOBO,
        mount_id: 0,
    });
    assert_eq!(s.self_server_status, CHOCOBO);
    assert!(!s.cs_mount_armed, "the mounted byte releases the latch");

    // Now a genuine on-foot 0x037 (dismount) applies.
    assert!(s.apply_event(&AgentEvent::SelfServerStatus {
        status: NONE,
        mount_id: 0
    }));
    assert_eq!(s.self_server_status, NONE);
}

/// The dismissal edge clears the displayed frame so its advance hint cannot linger over
/// camera moves and holds; a second dismissal with nothing up is a no-op, and the next
/// message opcode reopens it.
#[test]
fn apply_event_dialog_dismissed_clears_the_frame() {
    let mut s = SessionState::default();
    assert!(
        !s.apply_event(&AgentEvent::DialogDismissed),
        "nothing up yet"
    );

    let dialog = DialogState {
        event_id: 503,
        prompt: Some("The coupon line".into()),
        ..Default::default()
    };
    assert!(s.apply_event(&AgentEvent::EventDialog {
        dialog: dialog.clone()
    }));
    assert!(s.dialog.is_some());

    assert!(s.apply_event(&AgentEvent::DialogDismissed));
    assert!(s.dialog.is_none());
    assert!(
        !s.apply_event(&AgentEvent::DialogDismissed),
        "already clear"
    );

    assert!(s.apply_event(&AgentEvent::EventDialog { dialog }));
}

#[test]
fn apply_event_dedupes_identical_entity_upserts() {
    let mut s = SessionState::default();
    let entity = Entity {
        id: 999,
        act_index: 1,
        kind: EntityKind::Pc,
        name: Some("Other".into()),
        pos: Vec3 {
            x: 1.0,
            y: 0.0,
            z: 2.0,
        },
        heading: 64,
        hp_pct: Some(80),
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        name_vis: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: None,
        npc_state: None,
        status: 0,
        char_flags: Default::default(),
        mount_id: None,
        monstrosity: None,
        costume: None,
        job_master_display: None,
        ballista_info: None,
    };

    // First upsert inserts.
    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: entity.clone(),
        pos_present: true,
    }));
    // Byte-identical resend folds to a no-op.
    assert!(!s.apply_event(&AgentEvent::EntityUpserted {
        entity: entity.clone(),
        pos_present: true,
    }));
    // A real change signals again.
    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            heading: 32,
            ..entity
        },
        pos_present: true,
    }));

    // Removing a missing entity is a no-op; removing a present one is not.
    assert!(!s.apply_event(&AgentEvent::EntityRemoved { id: 1234 }));
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 999 }));
}

// A 0x077 list releases the gated actors it names and marks only those whose listing
// changed for the next delta (docs/actor-auto-run-generator-observations-20261129.json).
#[test]
fn visibility_list_releases_the_named_gated_actor() {
    let mut s = SessionState::default();
    let gated = |id: u32| Entity {
        id,
        act_index: id as u16,
        kind: EntityKind::Npc,
        name: None,
        pos: Vec3::default(),
        heading: 0,
        hp_pct: None,
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        name_vis: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: None,
        npc_state: None,
        status: 0,
        char_flags: Some(ffxi_proto::decode::CharFlags {
            auto_party: true,
            ..Default::default()
        }),
        mount_id: None,
        monstrosity: None,
        costume: None,
        job_master_display: None,
        ballista_info: None,
    };
    for id in [17736072, 17736073] {
        s.apply_event(&AgentEvent::EntityUpserted {
            entity: gated(id),
            pos_present: true,
        });
    }
    let wire_gated = |s: &SessionState, id: u32| {
        let e = &s.entities[s.entity_index[&id]];
        crate::wire_translate::entity_to_wire_in(s, e).visibility_gated()
    };
    assert!(wire_gated(&s, 17736072) && wire_gated(&s, 17736073));

    s.pending_entity_upserts.clear();
    assert!(s.apply_event(&AgentEvent::VisibilityListReplaced {
        ids: vec![17736072]
    }));
    assert!(!wire_gated(&s, 17736072) && wire_gated(&s, 17736073));
    assert_eq!(
        s.pending_entity_upserts,
        std::collections::HashSet::from([17736072])
    );
    assert!(!s.apply_event(&AgentEvent::VisibilityListReplaced {
        ids: vec![17736072]
    }));

    // A later list that drops the id hides the actor again.
    s.apply_event(&AgentEvent::VisibilityListReplaced { ids: vec![] });
    assert!(wire_gated(&s, 17736072));
}

#[test]
fn apply_event_dedupes_identical_self_position() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: 7,
        character: "Tester".into(),
        zone_id: 100,
    });

    let pos = Position {
        pos: Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        heading: 10,
        speed: 40,
        speed_base: 40,
    };
    // No self entity folded yet: position update touches nothing.
    assert!(!s.apply_event(&AgentEvent::PositionChanged { pos }));

    s.apply_event(&AgentEvent::EntityUpserted {
        entity: Entity {
            id: 7,
            act_index: 1,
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
            speed: 40,
            speed_base: 40,
            look: None,
            npc_state: None,
            status: 0,
            char_flags: Default::default(),
            mount_id: None,
            monstrosity: None,
            costume: None,
            job_master_display: None,
            ballista_info: None,
        },
        pos_present: true,
    });

    // First real move mutates; the identical resend does not.
    assert!(s.apply_event(&AgentEvent::PositionChanged { pos }));
    assert!(!s.apply_event(&AgentEvent::PositionChanged { pos }));
}

/// AgentCommand is an EXTENSION SURFACE: its serde tags ("cmd"/"type",
/// snake_case variant names) are the agent-socket/MCP wire contract, so it
/// evolves additive-only. This match is exhaustive on purpose — adding,
/// removing, or renaming a variant fails compilation HERE, so the wire-name
/// change lands as a reviewed edit to this sentinel instead of a silent
/// consumer break.
#[allow(dead_code)]
// Uniform `{ .. }` keeps the sentinel name-only: a variant gaining or losing
// fields must not break it, only a rename/removal should.
#[allow(clippy::unneeded_struct_pattern)]
fn _agentcommand_is_additive_only(x: &AgentCommand) {
    match x {
        AgentCommand::SetCursorTarget { .. } => (),
        AgentCommand::Move { .. } => (),
        AgentCommand::PublishFacing { .. } => (),
        AgentCommand::PartyInvite { .. } => (),
        AgentCommand::AllianceInvite { .. } => (),
        AgentCommand::PartyLevelSync { .. } => (),
        AgentCommand::AllianceLeader { .. } => (),
        AgentCommand::AllianceKick { .. } => (),
        AgentCommand::AllianceLeave => (),
        AgentCommand::AllianceBreakup => (),
        AgentCommand::PartyRequest { .. } => (),
        AgentCommand::PartyPollPropose { .. } => (),
        AgentCommand::PartyPollVote { .. } => (),
        AgentCommand::SubmitSearchComment { .. } => (),
        AgentCommand::PartyRespond { .. } => (),
        AgentCommand::PartyLeave { .. } => (),
        AgentCommand::PartyBreakup { .. } => (),
        AgentCommand::PartyKick { .. } => (),
        AgentCommand::PartyLeader { .. } => (),
        AgentCommand::PartyQuartermaster { .. } => (),
        AgentCommand::PartyLottery => (),
        AgentCommand::AllianceQuartermaster { .. } => (),
        AgentCommand::PartyRequestRemove { .. } => (),
        AgentCommand::LinkshellMessageLevel { .. } => (),
        AgentCommand::PartyMemberList => (),
        AgentCommand::RequestMapGroup => (),
        AgentCommand::RequestCurrencies { .. } => (),
        AgentCommand::SetUnityChat { .. } => (),
        AgentCommand::SpendMerit { .. } => (),
        AgentCommand::RequestJobPoints => (),
        AgentCommand::SpendJobPoint { .. } => (),
        AgentCommand::SetMeritMode { .. } => (),
        AgentCommand::LinkRequestCancel { .. } => (),
        AgentCommand::RequestConquest => (),
        AgentCommand::RemoveObjective { .. } => (),
        AgentCommand::SetObjective { .. } => (),
        AgentCommand::ClaimObjective { .. } => (),
        AgentCommand::LinkshellName { .. } => (),
        AgentCommand::LinkshellEquip { .. } => (),
        AgentCommand::LinkshellUnequip { .. } => (),
        AgentCommand::LinkshellCreatePearl { .. } => (),
        AgentCommand::Translate { .. } => (),
        AgentCommand::LinkshellMessage { .. } => (),
        AgentCommand::LinkshellSetMessage { .. } => (),
        AgentCommand::LinkshellSetRank { .. } => (),
        AgentCommand::LinkshellKick { .. } => (),
        AgentCommand::LinkshellRoster { .. } => (),
        AgentCommand::PlayerSearch { .. } => (),
        AgentCommand::PlayerCriterionSearch { .. } => (),
        AgentCommand::PlayerRefinedSearch { .. } => (),
        AgentCommand::PlayerMonstrositySearch { .. } => (),
        AgentCommand::PlayerSearchEmptyList { .. } => (),
        AgentCommand::PlayerSearchIds { .. } => (),
        AgentCommand::MuteListSearch { .. } => (),
        AgentCommand::PartyRequestSearch { .. } => (),
        AgentCommand::PartySeekerSearch { .. } => (),
        AgentCommand::SetPartyLanguages { .. } => (),
        AgentCommand::PlayerComment { .. } => (),
        AgentCommand::PartyRequestDelete { .. } => (),
        AgentCommand::BlacklistEdit { .. } => (),
        AgentCommand::AssistModeration { .. } => (),
        AgentCommand::NpcTrade { .. } => (),
        AgentCommand::TradeRequest { .. } => (),
        AgentCommand::TradeRespond { .. } => (),
        AgentCommand::TradeSetSlot { .. } => (),
        AgentCommand::StopMove { .. } => (),
        AgentCommand::GroundCorrection { .. } => (),
        AgentCommand::EventWalkResolved { .. } => (),
        AgentCommand::TextInput { .. } => (),
        AgentCommand::RequestZoneChange { .. } => (),
        AgentCommand::MogHouseExit { .. } => (),
        AgentCommand::ChangeJob { .. } => (),
        AgentCommand::OpenMogMenu { .. } => (),
        AgentCommand::OpenMogMenuRow { .. } => (),
        AgentCommand::TreasureLot { .. } => (),
        AgentCommand::TreasurePass { .. } => (),
        AgentCommand::MarkKeyItemsSeen { .. } => (),
        AgentCommand::CancelBuff { .. } => (),
        AgentCommand::ReportSubArea { .. } => (),
        AgentCommand::BattleStatusApplied { .. } => (),
        AgentCommand::CutsceneMotionDone { .. } => (),
        AgentCommand::ChainResultReleased { .. } => (),
        AgentCommand::EndEvent { .. } => (),
        AgentCommand::ZoneArrivalReady => (),
        AgentCommand::ZoneInPlacementRelease => (),
        AgentCommand::EndEventBack { .. } => (),
        AgentCommand::EventCancelInput => (),
        AgentCommand::EndEventChoice { .. } => (),
        AgentCommand::PlaceFurniture { .. } => (),
        AgentCommand::CustomMenuRespond { .. } => (),
        AgentCommand::SelectFurniture { .. } => (),
        AgentCommand::SwitchMannequinPane { .. } => (),
        AgentCommand::GmTellAnswer { .. } => (),
        AgentCommand::Disconnect { .. } => (),
        AgentCommand::ReqLogout { .. } => (),
        AgentCommand::Snapshot { .. } => (),
        AgentCommand::RequestCharacterStatus { .. } => (),
        AgentCommand::EditAutomatonSet { .. } => (),
        AgentCommand::RemoveAllAutomatonAttachments { .. } => (),
        AgentCommand::EditBlueMagicSet { .. } => (),
        AgentCommand::EditMonstrosity { .. } => (),
        AgentCommand::DebugDrive { .. } => (),
        AgentCommand::DebugHeights { .. } => (),
        AgentCommand::Entities { .. } => (),
        AgentCommand::Screenshot { .. } => (),
        AgentCommand::ParticleCensus { .. } => (),
        AgentCommand::SelectTarget { .. } => (),
        AgentCommand::MotionTrace { .. } => (),
        AgentCommand::EventTrace { .. } => (),
        AgentCommand::InjectInbound { .. } => (),
        AgentCommand::Chat { .. } => (),
        AgentCommand::Tell { .. } => (),
        AgentCommand::Action { .. } => (),
        AgentCommand::Emote { .. } => (),
        AgentCommand::RequestEmoteList { .. } => (),
        AgentCommand::RequestMapMarkers => (),
        AgentCommand::RollDice { .. } => (),
        AgentCommand::Volunteer { .. } => (),
        AgentCommand::ReturnToHomePoint { .. } => (),
        AgentCommand::SetFps { .. } => (),
        AgentCommand::Follow { .. } => (),
        AgentCommand::Engage { .. } => (),
        AgentCommand::SetTargetLock { .. } => (),
        AgentCommand::PathTo { .. } => (),
        AgentCommand::Cancel { .. } => (),
        AgentCommand::UseItem { .. } => (),
        AgentCommand::MazeTabulaCommit { .. } => (),
        AgentCommand::Equip { .. } => (),
        AgentCommand::EquipSet { .. } => (),
        AgentCommand::CheckEquipSetPiece { .. } => (),
        AgentCommand::StackInventory { .. } => (),
        AgentCommand::DeliveryBox { .. } => (),
        AgentCommand::DeliveryTake { .. } => (),
        AgentCommand::MoveItem { .. } => (),
        AgentCommand::DropItem { .. } => (),
        AgentCommand::BankWhenFull { .. } => (),
        AgentCommand::ShopBuy { .. } => (),
        AgentCommand::ShopSellReq { .. } => (),
        AgentCommand::ShopSellConfirm { .. } => (),
        AgentCommand::ShopSellCancel { .. } => (),
        AgentCommand::CloseShop { .. } => (),
        AgentCommand::GuildShopList { .. } => (),
        AgentCommand::GuildSell { .. } => (),
        AgentCommand::CheckTarget { .. } => (),
        AgentCommand::OpenBazaar { .. } => (),
        AgentCommand::BuyBazaarItem { .. } => (),
        AgentCommand::CloseBazaar { .. } => (),
        AgentCommand::Synthesize { .. } => (),
        AgentCommand::BeginBazaarPricing => (),
        AgentCommand::SetBazaarPrice { .. } => (),
        AgentCommand::OpenOwnBazaar => (),
        AgentCommand::SetBazaarMessage { .. } => (),
        AgentCommand::SetConfigFlag { .. } => (),
        AgentCommand::SetChatFilters { .. } => (),
        AgentCommand::SetSearchCommentLine { .. } => (),
        AgentCommand::RegisterSearchComment { .. } => (),
        AgentCommand::RequestServerMessage => (),
        AgentCommand::SetJobMasteryDisplay { .. } => (),
        AgentCommand::Heal { .. } => (),
        AgentCommand::Sit { .. } => (),
        AgentCommand::Jump => (),
        AgentCommand::SitChair { .. } => (),
        AgentCommand::StyleLock { .. } => (),
        AgentCommand::StyleLockSet { .. } => (),
        AgentCommand::ItemSearch { .. } => (),
        AgentCommand::Fish { .. } => (),
        AgentCommand::FishingInput { .. } => (),
        AgentCommand::FishingRequest { .. } => (),
        AgentCommand::WidescanRequest { .. } => (),
        AgentCommand::WidescanTrack { .. } => (),
        AgentCommand::WidescanEnd { .. } => (),
        AgentCommand::AhBrowse { .. } => (),
        AgentCommand::AhHistory { .. } => (),
        AgentCommand::AhBid { .. } => (),
        AgentCommand::AhSell { .. } => (),
        AgentCommand::AhSellConfirm { .. } => (),
        AgentCommand::AhSalesStatus { .. } => (),
        AgentCommand::AhWindowClosed => (),
        AgentCommand::AhCancelSale { .. } => (),
        AgentCommand::RequestAlterEgoPoints => (),
        AgentCommand::RequestCelestite => (),
        AgentCommand::RequestAbilityList => (),
        AgentCommand::RequestUnityRankings => (),
        AgentCommand::RequestRoeTotals => (),
        AgentCommand::ReportSupportOpened => (),
        AgentCommand::ReportSupport { .. } => (),
        AgentCommand::DeleteGmAnswer => (),
        AgentCommand::RequestRescue => (),
        AgentCommand::RegisterCelestite { .. } => (),
        AgentCommand::SpendAlterEgoPoint { .. } => (),
    }
}

#[test]
fn death_menu_offer_is_durable_and_clears_on_revive_or_zone_change() {
    use ffxi_proto::decode::DeathMenuOffer;

    let mut state = SessionState::default();
    assert!(state.apply_event(&AgentEvent::DeathMenuUpdated {
        offer: Some(DeathMenuOffer::Raise),
    }));
    assert_eq!(state.death_menu_offer, Some(DeathMenuOffer::Raise));

    assert!(state.apply_event(&AgentEvent::DeathTimerUpdated {
        seconds_until_homepoint: None,
    }));
    assert_eq!(state.death_menu_offer, None);

    state.apply_event(&AgentEvent::DeathMenuUpdated {
        offer: Some(DeathMenuOffer::Tractor),
    });
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 101,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(state.death_menu_offer, None);
}

#[test]
fn ground_height_correction_is_same_column_and_height_only() {
    let mut position = Position {
        pos: Vec3 {
            x: 10.0,
            y: 20.0,
            z: 0.0,
        },
        heading: 73,
        speed: 4,
        speed_base: 5,
    };
    assert!(!apply_ground_height_correction(
        &mut position,
        11.0,
        20.0,
        -5.319
    ));
    assert_eq!(position.pos.z, 0.0);

    assert!(apply_ground_height_correction(
        &mut position,
        10.0,
        20.0,
        -5.319
    ));
    assert_eq!(
        position.pos,
        Vec3 {
            x: 10.0,
            y: 20.0,
            z: -5.319
        }
    );
    assert_eq!(position.heading, 73);
    assert_eq!(position.speed, 4);
    assert_eq!(position.speed_base, 5);
}

/// AgentEvent is an EXTENSION SURFACE: its serde tags ("cmd"/"type",
/// snake_case variant names) are the agent-socket/MCP wire contract, so it
/// evolves additive-only. This match is exhaustive on purpose — adding,
/// removing, or renaming a variant fails compilation HERE, so the wire-name
/// change lands as a reviewed edit to this sentinel instead of a silent
/// consumer break.
#[allow(dead_code)]
// Uniform `{ .. }` keeps the sentinel name-only: a variant gaining or losing
// fields must not break it, only a rename/removal should.
#[allow(clippy::unneeded_struct_pattern)]
fn _agentevent_is_additive_only(x: &AgentEvent) {
    match x {
        AgentEvent::SelfChatSource { .. } => (),
        AgentEvent::SelfAutomatonUpdated { .. } => (),
        AgentEvent::SelfBlueMagicSource { .. } => (),
        AgentEvent::BlueMagicContextStarted { .. } => (),
        AgentEvent::BlueMagicContextEnded { .. } => (),
        AgentEvent::Connected { .. } => (),
        AgentEvent::PartyInvitation { .. } => (),
        AgentEvent::StageChanged { .. } => (),
        AgentEvent::ZoneChanged { .. } => (),
        AgentEvent::FishRankingView { .. } => (),
        AgentEvent::ChocobetWindow { .. } => (),
        AgentEvent::ChocobetRefresh { .. } => (),
        AgentEvent::ChocobetToteboard { .. } => (),
        AgentEvent::ChocobetList { .. } => (),
        AgentEvent::SubAreaSynced { .. } => (),
        AgentEvent::ArrivalEntitiesAwaited { .. } => (),
        AgentEvent::MoogleMenuHeld { .. } => (),
        AgentEvent::ZoneAreaSynced { .. } => (),
        AgentEvent::VoyageSynced { .. } => (),
        AgentEvent::RoomLogin => (),
        AgentEvent::MogHouseMusic => (),
        AgentEvent::PositionChanged { .. } => (),
        AgentEvent::SelfDrawnPositionChanged { .. } => (),
        AgentEvent::CharStatsUpdated { .. } => (),
        AgentEvent::SkillsUpdated { .. } => (),
        AgentEvent::TradeRequested { .. } => (),
        AgentEvent::TradeResult { .. } => (),
        AgentEvent::TradeLeft => (),
        AgentEvent::TradeSlot { .. } => (),
        AgentEvent::CurrenciesUpdated { .. } => (),
        AgentEvent::RoeActiveLogReceived { .. } => (),
        AgentEvent::QuestLogReceived { .. } => (),
        AgentEvent::MissionLogReceived { .. } => (),
        AgentEvent::RoeCurrenciesReceived { .. } => (),
        AgentEvent::RoeCompletedPageReceived { .. } => (),
        AgentEvent::ConquestUpdated { .. } => (),
        AgentEvent::CampaignInfluenceReceived { .. } => (),
        AgentEvent::ColonizationReceived { .. } => (),
        AgentEvent::SynthesisResultReceived { .. } => (),
        AgentEvent::EntityUpserted { .. } => (),
        AgentEvent::EntityRemoved { .. } => (),
        AgentEvent::OwnPetSynced { .. } => (),
        AgentEvent::EntityMasterSet { .. } => (),
        AgentEvent::EntityPetSet { .. } => (),
        AgentEvent::NameExtractionMiss { .. } => (),
        AgentEvent::GeoIndiUpdated { .. } => (),
        AgentEvent::ActorChocoboMountUpdated { .. } => (),
        AgentEvent::ActorModelRadiusReceived { .. } => (),
        AgentEvent::EntityPatched { .. } => (),
        AgentEvent::ChatLine { .. } => (),
        AgentEvent::EventStart { .. } => (),
        AgentEvent::EventDialog { .. } => (),
        AgentEvent::EventCancelPolicyChanged { .. } => (),
        AgentEvent::DialogDismissed { .. } => (),
        AgentEvent::GmTellPrompt { .. } => (),
        AgentEvent::EquipSetChecked { .. } => (),
        AgentEvent::RequestRefused { .. } => (),
        AgentEvent::CutsceneStarted { .. } => (),
        AgentEvent::CutsceneCue { .. } => (),
        AgentEvent::CutsceneEnded { .. } => (),
        AgentEvent::TalkSent { .. } => (),
        AgentEvent::ControlReleased => (),
        AgentEvent::EventActorLook { .. } => (),
        AgentEvent::EventActorLookWord { .. } => (),
        AgentEvent::EventActorMount { .. } => (),
        AgentEvent::EventActorScale { .. } => (),
        AgentEvent::ShopUpdated { .. } => (),
        AgentEvent::ShopSellAppraisal { .. } => (),
        AgentEvent::ShopClosed { .. } => (),
        AgentEvent::StatusTimerSlotsReceived { .. } => (),
        AgentEvent::StatusIconsUpdated { .. } => (),
        AgentEvent::PartyStatusEffectsUpdated { .. } => (),
        AgentEvent::AbilityRecastsUpdated { .. } => (),
        AgentEvent::ItemNamesLookedUp { .. } => (),
        AgentEvent::JobInfoUpdated { .. } => (),
        AgentEvent::MonstrosityRecordReceived { .. } => (),
        AgentEvent::MonstrosityMiscReceived { .. } => (),
        AgentEvent::MonstrosityNameReceived { .. } => (),
        AgentEvent::MonstrosityPartyNameReceived { .. } => (),
        AgentEvent::UnityEvaluationReceived { .. } => (),
        AgentEvent::UnityRankingReceived { .. } => (),
        AgentEvent::MeritBalancesReceived { .. } => (),
        AgentEvent::MeritLevelsReceived { .. } => (),
        AgentEvent::JobPointLevelsReceived { .. } => (),
        AgentEvent::AlterEgoPointsReceived { .. } => (),
        AgentEvent::CelestiteTableReceived { .. } => (),
        AgentEvent::MapMarkerMasksReceived { .. } => (),
        AgentEvent::MazeUnlocksReceived(_) => (),
        AgentEvent::JobPointBalancesReceived { .. } => (),
        AgentEvent::MogHouse2fUnlockUpdated { .. } => (),
        AgentEvent::MogHouseGuestUpdated { .. } => (),
        AgentEvent::MogHouseOpenUpdated { .. } => (),
        AgentEvent::StorageAccessUpdated { .. } => (),
        AgentEvent::TreasurePoolUpdated { .. } => (),
        AgentEvent::TreasurePoolCleared { .. } => (),
        AgentEvent::WeatherUpdated { .. } => (),
        AgentEvent::ZoneRoutineStart { .. } => (),
        AgentEvent::ActorRoutineStart { .. } => (),
        AgentEvent::ActorPop { .. } => (),
        AgentEvent::ChocoboDigStart { .. } => (),
        AgentEvent::MagicRoutineStart { .. } => (),
        AgentEvent::SynthesisEffectStart { .. } => (),
        AgentEvent::JobChangeEffectStart { .. } => (),
        AgentEvent::MoogleJobMenuOpened => (),
        AgentEvent::VisibilityListReplaced { .. } => (),
        AgentEvent::VanaTimeSynced { .. } => (),
        AgentEvent::LogoutCountdown { .. } => (),
        AgentEvent::LogoutCountdownCancelled { .. } => (),
        AgentEvent::EventEnded { .. } => (),
        AgentEvent::EventStatusReleased => (),
        AgentEvent::ActionStarted { .. } => (),
        AgentEvent::SelfCastStarted { .. } => (),
        AgentEvent::SelfCastProgress { .. } => (),
        AgentEvent::SelfCastEnded { .. } => (),
        AgentEvent::EntityEmoted { .. } => (),
        AgentEvent::EntityJumped { .. } => (),
        AgentEvent::ActorNameRewritten { .. } => (),
        AgentEvent::EmoteListUpdated { .. } => (),
        AgentEvent::KeyRotated { .. } => (),
        AgentEvent::Disconnected { .. } => (),
        AgentEvent::Error { .. } => (),
        AgentEvent::Diagnostics { .. } => (),
        AgentEvent::NetStats { .. } => (),
        AgentEvent::PartyMemberUpdated { .. } => (),
        AgentEvent::PartyListReceived { .. } => (),
        AgentEvent::PartyMemberAdded { .. } => (),
        AgentEvent::PartyTableReset { .. } => (),
        AgentEvent::PartyMemberListRequested => (),
        AgentEvent::PartyRequestReceived { .. } => (),
        AgentEvent::PartyRequestStopped { .. } => (),
        AgentEvent::PartyQuartermasterChanged { .. } => (),
        AgentEvent::PartyRequestsRemoved { .. } => (),
        AgentEvent::LinkshellMessage { .. } => (),
        AgentEvent::PartyGroupId { .. } => (),
        AgentEvent::PartyMemberListResults { .. } => (),
        AgentEvent::PartyMemberListUnavailable { .. } => (),
        AgentEvent::LinkshellRosterRequested { .. } => (),
        AgentEvent::LinkshellRosterResults { .. } => (),
        AgentEvent::LinkshellRosterUnavailable { .. } => (),
        AgentEvent::PlayerSearchRequested { .. } => (),
        AgentEvent::ZonesVisitedReceived { .. } => (),
        AgentEvent::PlayerSearchResults { .. } => (),
        AgentEvent::PlayerSearchUnavailable { .. } => (),
        AgentEvent::PlayerCommentReceived { .. } => (),
        AgentEvent::LowHp { .. } => (),
        AgentEvent::PartyMemberLowHp { .. } => (),
        AgentEvent::EngagedBy { .. } => (),
        AgentEvent::TargetChanged { .. } => (),
        AgentEvent::StyleLockSet { .. } => (),
        AgentEvent::ForcedMove { .. } => (),
        AgentEvent::ZoneLineEntered { .. } => (),
        AgentEvent::ZoneLineRefused { .. } => (),
        AgentEvent::SubAreaDropped => (),
        AgentEvent::MapGroupMember { .. } => (),
        AgentEvent::MogHouseExitRequested => (),
        AgentEvent::SetFps { .. } => (),
        AgentEvent::TellReceived { .. } => (),
        AgentEvent::PartyCallCue { .. } => (),
        AgentEvent::Reconnected { .. } => (),
        AgentEvent::SceneSummary { .. } => (),
        AgentEvent::EntityList { .. } => (),
        AgentEvent::InventoryUpdated { .. } => (),
        AgentEvent::InventoryReady { .. } => (),
        AgentEvent::DeliveryBoxUpdated { .. } => (),
        AgentEvent::EquipUpdated { .. } => (),
        AgentEvent::EquipCleared { .. } => (),
        AgentEvent::SelfLookUpdated { .. } => (),
        AgentEvent::SpellsKnownUpdated { .. } => (),
        AgentEvent::CommandDataUpdated { .. } => (),
        AgentEvent::MountsKnownUpdated { .. } => (),
        AgentEvent::KeyItemsUpdated { .. } => (),
        AgentEvent::ReactorGoalChanged { .. } => (),
        AgentEvent::HumanInControl { .. } => (),
        AgentEvent::HumanReleased { .. } => (),
        AgentEvent::MusicChanged { .. } => (),
        AgentEvent::DeathTimerUpdated { .. } => (),
        AgentEvent::PlayTimeSynced { .. } => (),
        AgentEvent::BlacklistListed { .. } => (),
        AgentEvent::ConciergeListed { .. } => (),
        AgentEvent::BlacklistRequested { .. } => (),
        AgentEvent::BlacklistAnswered { .. } => (),
        AgentEvent::DeathMenuUpdated { .. } => (),
        AgentEvent::ObjectiveUtilityReceived { .. } => (),
        AgentEvent::MusicVolumeChanged { .. } => (),
        AgentEvent::EventSoundVolume { .. } => (),
        AgentEvent::EventMusicRestart => (),
        AgentEvent::LevelUp { .. } => (),
        AgentEvent::MessageSound { .. } => (),
        AgentEvent::SkillLevelUp { .. } => (),
        AgentEvent::EngageRefused { .. } => (),
        AgentEvent::Knockbacks { .. } => (),
        AgentEvent::FollowUpSwings { .. } => (),
        AgentEvent::ActionTargets { .. } => (),
        AgentEvent::ResultReactions { .. } => (),
        AgentEvent::AdditionalEffect(_) => (),
        AgentEvent::CombatPopups { .. } => (),
        AgentEvent::FishingCast { .. } => (),
        AgentEvent::FishHooked { .. } => (),
        AgentEvent::FishHookedSize { .. } => (),
        AgentEvent::FishingServerPhase { .. } => (),
        AgentEvent::SelfServerStatus { .. } => (),
        AgentEvent::SelfFrozenUpdated { .. } => (),
        AgentEvent::SelfCharmedUpdated { .. } => (),
        AgentEvent::SelfHideFlagUpdated { .. } => (),
        AgentEvent::SelfCostumeUpdated { .. } => (),
        AgentEvent::SelfChocoboIndex { .. } => (),
        AgentEvent::SelfChocoboPropertiesReceived { .. } => (),
        AgentEvent::SelfStatusEffectsReceived { .. } => (),
        AgentEvent::SpellRecastsUpdated { .. } => (),
        AgentEvent::SelfLoginFormReceived { .. } => (),
        AgentEvent::SelfCliStatusMainJobReceived { .. } => (),
        AgentEvent::SelfCliStatusJobsReceived { .. } => (),
        AgentEvent::SelfAbilityRecastsReceived { .. } => (),
        AgentEvent::SelfJobSupplementReceived { .. } => (),
        AgentEvent::CsMountArmed { .. } => (),
        AgentEvent::CsChocoboParts { .. } => (),
        AgentEvent::FishingPhaseChanged { .. } => (),
        AgentEvent::FishingFightStarted { .. } => (),
        AgentEvent::FishingProgress { .. } => (),
        AgentEvent::FishingEnded { .. } => (),
        AgentEvent::CheckEquipReceived { .. } => (),
        AgentEvent::ChatFilterWordsReceived { .. } => (),
        AgentEvent::ConfigWordReceived { .. } => (),
        AgentEvent::GmAnswerReceived { .. } => (),
        AgentEvent::PartyLanguagesReceived { .. } => (),
        AgentEvent::SearchCommentUpdated { .. } => (),
        AgentEvent::CheckGeneralReceived { .. } => (),
        AgentEvent::CheckMessageReceived { .. } => (),
        AgentEvent::CheckCleared { .. } => (),
        AgentEvent::BazaarItemReceived { .. } => (),
        AgentEvent::BazaarOpened { .. } => (),
        AgentEvent::BazaarClosed { .. } => (),
        AgentEvent::BazaarBuyResult { .. } => (),
        AgentEvent::BazaarSoldToOther { .. } => (),
        AgentEvent::WidescanListStart { .. } => (),
        AgentEvent::WidescanEntryReceived { .. } => (),
        AgentEvent::WidescanListEnd { .. } => (),
        AgentEvent::WidescanTrackUpdated { .. } => (),
        AgentEvent::WidescanTrackStopped => (),
        AgentEvent::WidescanTrackRequested => (),
        AgentEvent::AuctionMenuOpened { .. } => (),
        AgentEvent::AuctionOpStarted { .. } => (),
        AgentEvent::AuctionBrowseResults { .. } => (),
        AgentEvent::AuctionHistoryResults { .. } => (),
        AgentEvent::AuctionSearchFailed => (),
        AgentEvent::AuctionHistoryPending => (),
        AgentEvent::AuctionHistoryUnavailable => (),
        AgentEvent::AuctionSellQuote { .. } => (),
        AgentEvent::AuctionSellRequested => (),
        AgentEvent::AuctionSellResult { .. } => (),
        AgentEvent::AuctionBidAnswered => (),
        AgentEvent::AuctionBidResult { .. } => (),
        AgentEvent::AuctionSalesStatusReset { .. } => (),
        AgentEvent::AuctionSalesSlot { .. } => (),
        AgentEvent::AuctionCancelResult { .. } => (),
        AgentEvent::MapOpen { .. } => (),
        AgentEvent::MapMarkerPlaced { .. } => (),
        AgentEvent::MapMarkerRemoved { .. } => (),
        AgentEvent::MapPageLoaded { .. } => (),
        AgentEvent::MapViewSet(_) => (),
        AgentEvent::EventTimerSet { .. } => (),
        AgentEvent::EventQueryConfirmSet(_) => (),
        AgentEvent::EventTextRollChanged { .. } => (),
        AgentEvent::MapClosed
        | AgentEvent::EventActorPlaced { .. }
        | AgentEvent::EventActorFurnishing { .. }
        | AgentEvent::EventActorModel { .. }
        | AgentEvent::SelfConflictUpdated { .. }
        | AgentEvent::BallistaGaugesReceived { .. }
        | AgentEvent::ActorLevelSyncUpdated { .. } => (),
    }
}

/// An event script's model write replaces the NPC's look and reports a change
/// only when the model differs.
#[test]
fn event_actor_model_replaces_the_npc_look() {
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(7, Some("Pilgrimage Moogle"), EntityKind::Npc),
        pos_present: true,
    }));
    let set = AgentEvent::EventActorModel { id: 7, modelid: 82 };
    assert!(s.apply_event(&set));
    assert_eq!(
        s.entities[s.entity_index[&7]].look,
        Some(ffxi_proto::decode::LookData::Standard { modelid: 82 })
    );
    assert!(!s.apply_event(&set));
    assert!(!s.apply_event(&AgentEvent::EventActorModel { id: 8, modelid: 82 }));
}

/// The snapshot carries the server's look beside an event model, through event
/// end, until the server sends the NPC a look again.
#[test]
fn an_event_model_keeps_the_server_look_in_the_snapshot() {
    use ffxi_proto::decode::LookData;
    const NPC: u32 = 7;
    let server_look = |s: &SessionState| {
        crate::wire_translate::state_to_snapshot(s)
            .event_actor_flags_of(NPC)
            .server_look
    };
    let mut npc = make_test_entity(NPC, Some("Ygnas"), EntityKind::Npc);
    npc.look = Some(LookData::Standard { modelid: 52 });
    let upsert = AgentEvent::EntityUpserted {
        entity: npc,
        pos_present: true,
    };
    let sent = Some(kuluu_snapshot::EntityLook::Standard { modelid: 52 });
    let mut s = SessionState::default();
    s.apply_event(&upsert);
    assert_eq!(server_look(&s), None);
    for modelid in [2706, 2716] {
        s.apply_event(&AgentEvent::EventActorModel { id: NPC, modelid });
        assert_eq!(server_look(&s), sent, "event model {modelid}");
    }
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(server_look(&s), sent);
    s.apply_event(&upsert);
    assert_eq!(server_look(&s), None);

    s.apply_event(&AgentEvent::EventActorLook {
        actor: CutsceneActor::Entity { server_id: NPC },
        look: LookData::Standard { modelid: 2706 },
    });
    assert_eq!(server_look(&s), sent);
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(server_look(&s), sent);
    s.apply_event(&upsert);
    assert_eq!(server_look(&s), None);
}

/// The wire-id index stays in lockstep with the entities Vec across every
/// mutation path.
#[test]
fn entity_index_stays_in_lockstep_with_the_vec() {
    let mut s = SessionState::default();
    for id in [10u32, 20, 30] {
        assert!(s.apply_event(&AgentEvent::EntityUpserted {
            entity: make_test_entity(id, Some("m"), EntityKind::Mob),
            pos_present: true,
        }));
    }
    for (i, e) in s.entities.iter().enumerate() {
        assert_eq!(s.entity_index.get(&e.id), Some(&i));
    }

    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 20 }));
    for (i, e) in s.entities.iter().enumerate() {
        assert_eq!(s.entity_index.get(&e.id), Some(&i));
    }
    assert!(!s.entity_index.contains_key(&20));

    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(40, None, EntityKind::Npc),
        pos_present: true,
    }));
    for (i, e) in s.entities.iter().enumerate() {
        assert_eq!(s.entity_index.get(&e.id), Some(&i));
    }

    s.apply_event(&AgentEvent::ZoneChanged {
        from: None,
        to: 103,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.entities.is_empty());
    assert!(s.entity_index.is_empty());
}

/// The pending sets carry exactly the ids that changed since the last drain.
#[test]
fn pending_entity_sets_carry_exactly_the_changed_ids() {
    let mut s = SessionState::default();

    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(1, Some("a"), EntityKind::Mob),
        pos_present: true,
    }));
    let (up, rem) = s.take_pending_entities();
    assert_eq!(up, std::collections::HashSet::from([1u32]));
    assert!(rem.is_empty());

    let same = make_test_entity(1, Some("a"), EntityKind::Mob);
    assert!(!s.apply_event(&AgentEvent::EntityUpserted {
        entity: same,
        pos_present: true,
    }));
    let (up, rem) = s.take_pending_entities();
    assert!(up.is_empty(), "no-op upsert must not stamp");
    assert!(rem.is_empty());

    let mut moved = make_test_entity(1, Some("a"), EntityKind::Mob);
    moved.pos.z += 5.0;
    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: moved,
        pos_present: true,
    }));
    assert!(!s.apply_event(&AgentEvent::EntityRemoved { id: 999 }));
    let (up, rem) = s.take_pending_entities();
    assert_eq!(up, std::collections::HashSet::from([1u32]));
    assert!(rem.is_empty());

    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(2, None, EntityKind::Npc),
        pos_present: true,
    }));
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 2 }));
    let (up, rem) = s.take_pending_entities();
    assert!(up.is_empty(), "voided upsert must not survive the drain");
    assert_eq!(rem, std::collections::HashSet::from([2u32]));

    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(3, None, EntityKind::Mob),
        pos_present: true,
    }));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(103),
        to: 104,
        myroom: None,
        mog_zone_flag: false,
    });
    let (up, rem) = s.take_pending_entities();
    assert!(up.is_empty());
    assert_eq!(
        rem,
        std::collections::HashSet::from([1u32, 3]),
        "entity 1 is still live at the wipe, so both ids are marked removed"
    );

    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(4, None, EntityKind::Mob),
        pos_present: true,
    }));
    let (up, rem) = s.take_pending_entities();
    assert_eq!(up, std::collections::HashSet::from([4u32]));
    assert!(rem.is_empty());
}

#[test]
fn self_position_events_stamp_the_self_id() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: 7,
        character: "Cow".into(),
        zone_id: 103,
    });
    assert!(s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(7, Some("Cow"), EntityKind::Pc),
        pos_present: true,
    }));
    s.take_pending_entities();

    let p1 = Position {
        pos: Vec3 {
            x: 1.0,
            y: 2.0,
            z: 9.0,
        },
        heading: 4,
        speed: 5,
        speed_base: 5,
    };
    assert!(s.apply_event(&AgentEvent::PositionChanged { pos: p1 }));
    let (up, rem) = s.take_pending_entities();
    assert_eq!(up, std::collections::HashSet::from([7u32]));
    assert!(rem.is_empty());

    assert!(!s.apply_event(&AgentEvent::PositionChanged { pos: p1 }));
    let (up, _) = s.take_pending_entities();
    assert!(up.is_empty(), "identical self position must not stamp");
}

#[test]
fn respawn_cancels_pending_removal_before_batch_drain() {
    let mut state = SessionState::default();
    for event in [
        AgentEvent::EntityUpserted {
            entity: make_test_entity(9, Some("old"), EntityKind::Mob),
            pos_present: true,
        },
        AgentEvent::EntityRemoved { id: 9 },
        AgentEvent::EntityUpserted {
            entity: make_test_entity(9, Some("new"), EntityKind::Mob),
            pos_present: true,
        },
    ] {
        assert!(state.apply_event(&event));
    }
    let (upserts, removals) = state.take_pending_entities();
    assert_eq!(upserts, std::collections::HashSet::from([9]));
    assert!(removals.is_empty());
    assert_eq!(
        state.entities[state.entity_index[&9]].name.as_deref(),
        Some("new")
    );
}

#[test]
fn legacy_clock_hold_event_uses_hour_only_defaults() {
    let event: AgentEvent = serde_json::from_value(serde_json::json!({
        "type": "cutscene_cue",
        "cue": {"ClockHold": {"stop": true, "hour": null}}
    }))
    .unwrap();
    assert!(matches!(
        event,
        AgentEvent::CutsceneCue {
            cue: CutsceneCue::ClockHold {
                stop: true,
                hour: None,
                minute: 0,
                day_from_epoch: None
            }
        }
    ));
}

/// 0x97 holds the wind pair until the event ends or the zone changes.
#[test]
fn event_wind_override_lasts_until_event_end_or_zone_change() {
    let set = AgentEvent::CutsceneCue {
        cue: CutsceneCue::WindOverride { base: 0, width: 1 },
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&set));
    assert_eq!(
        s.event_wind,
        Some(kuluu_snapshot::EventWind { base: 0, width: 1 })
    );
    assert!(!s.apply_event(&set), "a repeat write changes nothing");
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(s.event_wind, None);

    s.apply_event(&set);
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(231),
        to: 232,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.event_wind, None);
}

/// 0x94 sets a flag bit that survives event end, clears on a rewrite, and
/// drops at a zone change.
#[test]
fn event_actor_flags_persist_past_event_end_and_clear_on_zone_change() {
    const NPC: u32 = 0x0100_0284;
    let cue = |set| AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: NPC },
            flag: kuluu_snapshot::EventActorFlag::ExtraB,
            set,
        },
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&cue(true)));
    assert!(s.event_actor_flags[&NPC].extra_b);
    assert!(!s.apply_event(&cue(true)));
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert!(s.event_actor_flags[&NPC].extra_b);
    assert!(s.apply_event(&cue(false)));
    assert!(!s.event_actor_flags[&NPC].extra_b);

    s.apply_event(&cue(true));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(102),
        to: 103,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.event_actor_flags.is_empty());
}

/// 0xAE sub 0 shows its weather over the server weather until 0x78, event
/// end or a zone change; the server weather stays recorded underneath.
#[test]
fn event_weather_hides_the_server_weather_until_restore_end_or_zone_change() {
    let set = AgentEvent::CutsceneCue {
        cue: CutsceneCue::WeatherOverride {
            weather: 2,
            fade_seconds: 30,
        },
    };
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::WeatherUpdated {
        weather_number: 12,
        transition_minutes: 0,
    });
    assert!(s.apply_event(&set));
    assert_eq!(
        s.event_weather,
        Some(kuluu_snapshot::EventWeather {
            weather: 2,
            fade_seconds: 30
        })
    );
    assert_eq!(s.current_weather, Some(12));
    assert!(!s.apply_event(&set), "a repeat write changes nothing");
    assert!(s.apply_event(&AgentEvent::CutsceneCue {
        cue: CutsceneCue::WeatherRestore
    }));
    assert_eq!(s.event_weather, None);

    s.apply_event(&set);
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(s.event_weather, None);

    s.apply_event(&set);
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(10),
        to: 11,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.event_weather, None);
}

/// Event end releases the 0x81 blink hold, the 0x92 bit and the talk state.
#[test]
fn event_end_releases_the_event_scoped_bits() {
    const NPC: u32 = 0x0103_20EC;
    let cue = |flag| AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: NPC },
            flag,
            set: true,
        },
    };
    let mut s = SessionState::default();
    s.apply_event(&cue(kuluu_snapshot::EventActorFlag::BlinkHeld));
    s.apply_event(&cue(kuluu_snapshot::EventActorFlag::Talk {
        word: 6,
        listener: 0x0103_20ED,
    }));
    s.apply_event(&cue(kuluu_snapshot::EventActorFlag::ExtraA));
    assert_eq!(s.event_actor_flags[&NPC].word_148(), 6);
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    let flags = s.event_actor_flags[&NPC];
    assert!(!flags.blink_held && !flags.extra_a);
    assert_eq!((flags.word_12c() & 0x300, flags.word_148()), (0, 0));
}

/// The ranking view is event-scoped: event end, cutscene end, a zone change
/// and a disconnect all drop it.
#[test]
fn fish_ranking_view_clears_on_event_end_cutscene_zone_and_disconnect() {
    let view = || AgentEvent::FishRankingView {
        view: Some(kuluu_snapshot::FishRankingView {
            title: 4,
            rows: vec![kuluu_snapshot::FishRankingRow {
                rank: 1,
                fish_rank: 0,
                name: "Angler".to_string(),
                score: 1200,
                ..Default::default()
            }],
        }),
    };
    let clearers = [
        AgentEvent::EventEnded,
        AgentEvent::CutsceneEnded,
        AgentEvent::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "test".to_string(),
        },
    ];
    for clearer in clearers {
        let mut s = SessionState::default();
        assert!(s.apply_event(&view()));
        assert!(s.fish_ranking.is_some());
        s.apply_event(&clearer);
        assert!(s.fish_ranking.is_none());
    }
    let mut s = SessionState::default();
    assert!(s.apply_event(&view()));
    assert!(s.apply_event(&AgentEvent::FishRankingView { view: None }));
    assert!(s.fish_ranking.is_none());
}

/// 0x84 after a talk start leaves +0x12C reading only the talk bit, as the
/// reference shows once the actor's next frame update has rebuilt the model.
#[test]
fn model_rebuild_request_leaves_no_bit() {
    const NPC: u32 = 0x010E_9006;
    let cue = |flag| AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: NPC },
            flag,
            set: true,
        },
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&cue(kuluu_snapshot::EventActorFlag::Talk {
        word: 6,
        listener: 0x0103_20ED,
    })));
    assert!(!s.apply_event(&cue(kuluu_snapshot::EventActorFlag::ModelRebuild)));
    assert_eq!(s.event_actor_flags[&NPC].word_12c(), 0x100);
}

/// 0x61 sub 0 clears +0x128 bit 0x1, which reads set before any event, and
/// event end sets it again.
#[test]
fn op_61_clear_lasts_until_event_end() {
    const NPC: u32 = 0x0101_A00C;
    let mut s = SessionState::default();
    assert!(!s.event_actor_flags.contains_key(&NPC));
    assert!(s.apply_event(&AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: NPC },
            flag: kuluu_snapshot::EventActorFlag::Op61,
            set: false,
        },
    }));
    assert_eq!(s.event_actor_flags[&NPC].word_128(), 0x2_0000);
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(s.event_actor_flags[&NPC].word_128(), 0x2_0001);
}

/// 0xAB case 8 sets +0x128 bit 0x2. Event end keeps it, and case 7 or a zone change clears it.
#[test]
fn the_idle_step_flag_outlasts_event_end() {
    const NPC: u32 = 0x010E_B097;
    let cue = |set| AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: NPC },
            flag: kuluu_snapshot::EventActorFlag::IdleSteps,
            set,
        },
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&cue(true)));
    assert_eq!(s.event_actor_flags[&NPC].word_128(), 0x2_0003);
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(s.event_actor_flags[&NPC].word_128(), 0x2_0003);
    assert!(s.apply_event(&cue(false)));
    assert_eq!(s.event_actor_flags[&NPC].word_128(), 0x2_0001);
    s.apply_event(&cue(true));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(235),
        to: 236,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.event_actor_flags.is_empty());
}

/// 0x7C sub 0 clears +0x128 bit 0x20000 on the named actor (zone 50 event
/// 3036: 0xa0020001 to 0xa0000001). Event end sets it again and clears the
/// 0x86, 0xA4 and 0xA5 bits.
#[test]
fn op_7c_clear_and_event_pass_bits_last_until_event_end() {
    const NPC: u32 = 0x0100_C0EC;
    let mut s = SessionState::default();
    for (flag, set) in [
        (kuluu_snapshot::EventActorFlag::Op7c, false),
        (kuluu_snapshot::EventActorFlag::Op86, true),
        (kuluu_snapshot::EventActorFlag::OpA4, true),
        (kuluu_snapshot::EventActorFlag::OpA5, true),
    ] {
        assert!(s.apply_event(&AgentEvent::CutsceneCue {
            cue: CutsceneCue::ActorFlag {
                target: CutsceneActor::Entity { server_id: NPC },
                flag,
                set,
            },
        }));
    }
    let flags = s.event_actor_flags[&NPC];
    assert_eq!((flags.word_128(), flags.word_12c()), (0x1, 0x400_0808));
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    let flags = s.event_actor_flags[&NPC];
    assert_eq!((flags.word_128(), flags.word_12c()), (0x2_0001, 0));
}

/// 0x34 shows the map its operand reads. 0x35 and a zone change each give the
/// zone back, and the end of the event does not.
#[test]
fn event_scene_map_tracks_load_restore_end_and_zone_change() {
    let load = AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapLoad { map: 744 },
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&load));
    assert_eq!(s.event_scene_zone, Some(744));
    assert!(!s.apply_event(&load), "a repeat load changes nothing");
    assert!(s.apply_event(&AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapLoad { map: 230 },
    }));
    assert_eq!(s.event_scene_zone, Some(230), "another map replaces it");
    assert!(s.apply_event(&AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapRestore
    }));
    assert_eq!(s.event_scene_zone, None);

    s.apply_event(&load);
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(s.event_scene_zone, Some(744));

    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(236),
        to: 237,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.event_scene_zone, None);
}

/// 0x75 opens an interior that goes with the scene map: a new map, 0x35 and a
/// zone change each drop it. Event end drops one that has no scene map.
#[test]
fn event_scene_sub_area_goes_with_the_scene_map() {
    let map = AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapLoad { map: 230 },
    };
    let open = AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneSubArea { sub_area: 329 },
    };
    let mut s = SessionState::default();
    s.apply_event(&map);
    assert!(s.apply_event(&open));
    assert_eq!(s.event_scene_sub_area, Some(329));
    assert!(!s.apply_event(&open), "a repeat open changes nothing");
    assert!(s.apply_event(&map), "a new map drops it");
    assert_eq!(s.event_scene_sub_area, None);

    for end in [
        AgentEvent::CutsceneCue {
            cue: CutsceneCue::SceneMapRestore,
        },
        AgentEvent::CutsceneEnded,
        AgentEvent::ZoneChanged {
            from: Some(80),
            to: 81,
            myroom: None,
            mog_zone_flag: false,
        },
    ] {
        s.apply_event(&open);
        assert!(s.apply_event(&end));
        assert_eq!(s.event_scene_sub_area, None);
    }

    s.apply_event(&map);
    s.apply_event(&open);
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(s.event_scene_sub_area, Some(329));
}

/// The zone-in sub-area serves one zone-in: an event's map load or return leaves
/// none, and the next zone-in supplies its own.
#[test]
fn a_scene_map_load_spends_the_zone_in_sub_area() {
    let zone_in = AgentEvent::SubAreaSynced {
        sub_area: Some(357),
    };
    let load = AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapLoad { map: 230 },
    };
    let restore = AgentEvent::CutsceneCue {
        cue: CutsceneCue::SceneMapRestore,
    };
    let none = Some(ffxi_proto::map::submap::NO_SUB_AREA);

    let mut s = SessionState::default();
    s.apply_event(&zone_in);
    for event in [&load, &restore, &AgentEvent::CutsceneEnded] {
        s.apply_event(event);
        assert_eq!(s.sub_area, none);
    }

    s.apply_event(&zone_in);
    assert!(s.apply_event(&restore), "the spent value is a change");
    assert_eq!(s.sub_area, none);

    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(236),
        to: 237,
        myroom: None,
        mog_zone_flag: false,
    });
    s.apply_event(&load);
    assert_eq!(s.sub_area, None, "no zone-in value to spend");
    s.apply_event(&zone_in);
    assert_eq!(s.sub_area, Some(357));
}

/// The Ancestry Moogle preview look and size name the local player, and the
/// ghost's look names an event NPC. Both looks outlast the event; of the scales, only the
/// local player's does.
#[test]
fn event_actor_looks_outlast_the_event_and_only_the_own_scale_does() {
    const PLAYER: u32 = 0x0001_0203;
    const GHOST: u32 = 17_727_689;
    let preview = ffxi_proto::decode::LookData::Equipped {
        face: 5,
        race: 3,
        head: 8,
        body: 8,
        hands: 8,
        legs: 8,
        feet: 8,
        main: 0,
        sub: 0,
        ranged: 0,
    };
    let mut s = SessionState::default();
    let player_look = AgentEvent::EventActorLook {
        actor: CutsceneActor::LocalPlayer,
        look: preview,
    };
    assert!(
        !s.apply_event(&player_look),
        "the local player has no id yet"
    );
    s.char_id = Some(PLAYER);
    assert!(s.apply_event(&player_look));
    assert!(
        !s.apply_event(&player_look),
        "a repeat look changes nothing"
    );
    assert!(s.apply_event(&AgentEvent::EventActorScale {
        actor: CutsceneActor::LocalPlayer,
        percent: 93,
    }));
    assert!(s.apply_event(&AgentEvent::EventActorLook {
        actor: CutsceneActor::Entity { server_id: GHOST },
        look: preview,
    }));
    assert_eq!(s.event_looks.get(&PLAYER), Some(&preview));
    assert_eq!(s.event_looks.get(&GHOST), Some(&preview));
    assert_eq!(s.event_scales.get(&PLAYER), Some(&93));

    s.apply_event(&AgentEvent::EventActorScale {
        actor: CutsceneActor::Entity { server_id: GHOST },
        percent: 90,
    });

    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(s.event_looks.get(&GHOST), Some(&preview));
    assert_eq!(s.event_scales.get(&GHOST), None);
    assert_eq!(s.event_looks.get(&PLAYER), Some(&preview));
    assert_eq!(s.event_scales.get(&PLAYER), Some(&93));
}

/// Western Adoulin event 185 draws the NPC Logan as a Tarutaru and can be cancelled by the
/// server on any page. The body stays until the server names a look for the NPC again.
#[test]
fn an_event_body_of_an_npc_stays_until_a_server_look_a_removal_or_a_zone_change() {
    use ffxi_proto::decode::LookData;
    const LOGAN: u32 = 17_825_989;
    let worn = |race, face, body| LookData::Equipped {
        face,
        race,
        head: 0,
        body,
        hands: 0,
        legs: 0,
        feet: 0,
        main: 0,
        sub: 0,
        ranged: 0,
    };
    let (own, tarutaru) = (worn(1, 3, 105), worn(5, 8, 143));
    let update = |look| {
        let mut entity = make_test_entity(LOGAN, Some("Logan"), EntityKind::Npc);
        entity.look = look;
        AgentEvent::EntityUpserted {
            entity,
            pos_present: true,
        }
    };
    let drawn = |s: &SessionState| {
        crate::wire_translate::state_to_snapshot(s)
            .entities
            .into_iter()
            .find(|e| e.id == LOGAN)
            .and_then(|e| e.look)
    };
    let body = |look| Some(crate::wire_translate::look_to_wire(look));
    let cancelled = || {
        let mut s = SessionState::default();
        s.apply_event(&update(Some(own)));
        s.apply_event(&AgentEvent::EventActorLook {
            actor: CutsceneActor::Entity { server_id: LOGAN },
            look: tarutaru,
        });
        s.apply_event(&AgentEvent::CutsceneEnded);
        assert_eq!(drawn(&s), body(tarutaru), "after the event end");
        s
    };

    let mut s = cancelled();
    s.apply_event(&update(None));
    assert_eq!(drawn(&s), body(tarutaru), "an update without a look");
    assert!(s.apply_event(&update(Some(own))));
    assert_eq!(drawn(&s), body(own), "the server's look");

    let mut s = cancelled();
    s.apply_event(&AgentEvent::EntityRemoved { id: LOGAN });
    assert!(s.event_looks.is_empty());

    let mut s = cancelled();
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(256),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.event_looks.is_empty());
}

/// A script that gives the NPC its own look again before it ends leaves that look.
#[test]
fn a_script_that_restores_a_look_before_the_end_leaves_the_restored_one() {
    use ffxi_proto::decode::LookData;
    const NPC: u32 = 7;
    let own = LookData::Standard { modelid: 52 };
    let mut npc = make_test_entity(NPC, Some("Logan"), EntityKind::Npc);
    npc.look = Some(own);
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: npc,
        pos_present: true,
    });
    for look in [LookData::Standard { modelid: 82 }, own] {
        s.apply_event(&AgentEvent::EventActorLook {
            actor: CutsceneActor::Entity { server_id: NPC },
            look,
        });
    }
    s.apply_event(&AgentEvent::CutsceneEnded);
    let snapshot = crate::wire_translate::state_to_snapshot(&s);
    assert_eq!(
        snapshot.entities[0].look,
        Some(kuluu_snapshot::EntityLook::Standard { modelid: 52 })
    );
}

/// A session whose event has ended with a preview held on the local player.
fn state_holding_a_self_preview() -> SessionState {
    let mut s = SessionState {
        char_id: Some(SELF_CHAR_ID),
        ..Default::default()
    };
    s.apply_event(&self_update(None));
    s.apply_event(&AgentEvent::EventActorLook {
        actor: CutsceneActor::LocalPlayer,
        look: ffxi_proto::decode::LookData::Standard { modelid: 80 },
    });
    s.apply_event(&AgentEvent::EventActorScale {
        actor: CutsceneActor::LocalPlayer,
        percent: 93,
    });
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert!(holds_preview(&s));
    s
}

fn holds_preview(s: &SessionState) -> bool {
    s.event_looks.contains_key(&SELF_CHAR_ID) && s.event_scales.contains_key(&SELF_CHAR_ID)
}

fn self_update(look: Option<ffxi_proto::decode::LookData>) -> AgentEvent {
    let mut entity = make_test_entity(SELF_CHAR_ID, Some("Tester"), EntityKind::Pc);
    entity.look = look;
    AgentEvent::EntityUpserted {
        entity,
        pos_present: true,
    }
}

#[test]
fn a_held_preview_ends_at_the_next_own_model_update() {
    let mut s = state_holding_a_self_preview();
    s.apply_event(&self_update(None));
    assert!(holds_preview(&s), "an update without the model block");
    let worn = ffxi_proto::decode::LookData::Standard { modelid: 1 };
    assert!(s.apply_event(&self_update(Some(worn))));
    assert!(!holds_preview(&s));
    assert!(!s.self_preview_held);
}

/// An equipment change reaches the own character as an appearance record.
#[test]
fn a_held_preview_ends_at_the_own_appearance_record() {
    let mut s = state_holding_a_self_preview();
    let worn = ffxi_proto::decode::LookData::Standard { modelid: 1 };
    assert!(s.apply_event(&AgentEvent::SelfLookUpdated { look: worn }));
    assert!(!holds_preview(&s));
    assert!(!s.self_preview_held);
}

#[test]
fn a_held_preview_ends_at_a_zone_change() {
    let mut s = state_holding_a_self_preview();
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(80),
        to: 81,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(!holds_preview(&s));
    assert!(!s.self_preview_held);
}

/// A logout reaches the state as a disconnect.
#[test]
fn a_held_preview_ends_at_a_disconnect() {
    let mut s = state_holding_a_self_preview();
    s.apply_event(&AgentEvent::Disconnected {
        reason: "logout".into(),
    });
    assert!(!holds_preview(&s));
    assert!(!s.self_preview_held);
}

#[test]
fn a_released_preview_does_not_return() {
    let mut s = state_holding_a_self_preview();
    let worn = ffxi_proto::decode::LookData::Standard { modelid: 1 };
    let drawn = |s: &SessionState| {
        let own = &s.entities[s.entity_index[&SELF_CHAR_ID]];
        crate::wire_translate::entity_to_wire_in(s, own).look
    };
    let held = drawn(&s);
    s.apply_event(&self_update(Some(worn)));
    let after_release = drawn(&s);
    assert_ne!(after_release, held);
    s.apply_event(&self_update(None));
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(drawn(&s), after_release);
}

#[test]
fn a_new_event_look_takes_over_a_held_preview() {
    let mut s = state_holding_a_self_preview();
    s.apply_event(&AgentEvent::EventActorLook {
        actor: CutsceneActor::LocalPlayer,
        look: ffxi_proto::decode::LookData::Standard { modelid: 81 },
    });
    assert!(!s.self_preview_held);
    let worn = ffxi_proto::decode::LookData::Standard { modelid: 1 };
    s.apply_event(&self_update(Some(worn)));
    assert!(holds_preview(&s), "the running event owns its look");
}

/// 0xB6 cases 0x15 and 0x14 write the target bit of the actor record. Event end leaves it.
#[test]
fn an_event_refuses_and_accepts_an_actor_as_a_target() {
    const FLOTSAM: u32 = 0x0111_8036;
    let mut s = SessionState::default();
    s.entity_index.insert(FLOTSAM, 0);
    s.entities
        .push(make_test_entity(FLOTSAM, None, EntityKind::Npc));
    let cue = |set| AgentEvent::CutsceneCue {
        cue: CutsceneCue::ActorFlag {
            target: CutsceneActor::Entity { server_id: FLOTSAM },
            flag: kuluu_snapshot::EventActorFlag::TargetRefused,
            set,
        },
    };
    let refused = |s: &SessionState| s.entities[0].char_flags.unwrap().untargetable;
    assert!(s.apply_event(&cue(true)));
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert!(refused(&s));
    assert!(s.apply_event(&cue(false)));
    assert!(!refused(&s) && !s.event_actor_flags.contains_key(&FLOTSAM));
}

/// Riders of an event that the server never mounts. A status write that
/// dismounts an actor on foot changes nothing.
#[test]
fn an_event_mount_holds_until_the_event_ends() {
    use kuluu_snapshot::Mount;
    const RIDER: u32 = 17_063_953;
    const BIRD: Mount = Mount::EventChocobo {
        race: 33,
        models: [1, 2, 3, 0, 4],
    };
    let mut s = SessionState::default();
    s.entity_index.insert(RIDER, 0);
    s.entities
        .push(make_test_entity(RIDER, None, EntityKind::Npc));
    let drawn =
        |s: &SessionState| crate::wire_translate::entity_to_wire_in(s, &s.entities[0]).mount;
    let put = |mount| AgentEvent::EventActorMount { id: RIDER, mount };

    assert!(!s.apply_event(&put(None)), "the actor is on foot");
    assert!(s.apply_event(&put(Some(BIRD))));
    assert!(!s.apply_event(&put(Some(BIRD))), "a repeat changes nothing");
    assert_eq!(drawn(&s), Some(BIRD));
    assert!(s.apply_event(&put(None)));
    assert_eq!(drawn(&s), None);

    assert!(s.apply_event(&put(Some(BIRD))));
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(drawn(&s), None);
}

/// A session holding an NPC frame, vendor stock, and an owned pet index.
fn session_with_zone_scoped_interactions() -> SessionState {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EventDialog {
        dialog: DialogState {
            event_id: 503,
            prompt: Some("Choose".into()),
            ..Default::default()
        },
    });
    s.apply_event(&AgentEvent::ShopUpdated {
        shop: ShopState {
            opened: true,
            ..Default::default()
        },
    });
    s.apply_event(&own_pet_sync(17));
    s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0111,
        master_act_index: Some(0x0400),
    });
    s
}

/// Dialogue, vendor stock, and the pet's target index end with their map
/// connection (kuluu-next-8ig, kuluu-next-7m7, kuluu-next-a7m).
#[test]
fn zone_scoped_interactions_clear_on_zone_change_and_disconnect() {
    let zone = AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    };
    let disconnect = AgentEvent::Disconnected {
        reason: "test".into(),
    };
    for boundary in [zone, disconnect] {
        let mut s = session_with_zone_scoped_interactions();
        assert!(
            s.apply_event(&boundary),
            "{boundary:?} must report the change"
        );
        assert!(s.dialog.is_none(), "{boundary:?} kept the NPC frame");
        assert!(s.shop.is_none(), "{boundary:?} kept the vendor stock");
        assert!(
            s.self_pet_targid.is_none(),
            "{boundary:?} kept the pet index"
        );
        let snap = crate::wire_translate::state_to_snapshot(&s);
        assert!(snap.dialog.is_none() && snap.shop.is_none() && snap.self_pet_targid.is_none());
        assert!(snap.entity_masters.is_empty(), "{boundary:?} kept a master");
    }
}

/// An open event text-entry frame reaches the snapshot as an event frame, and
/// a zone change closes it, which clears the input bar.
#[test]
fn a_zone_change_clears_the_event_text_entry_frame() {
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EventDialog {
        dialog: DialogState {
            event_id: 1005,
            npc_id: 0x0100_0636,
            prompt: Some("Password:".into()),
            text_entry: true,
            text_max_len: Some(16),
            ..Default::default()
        },
    });
    let open = crate::wire_translate::state_to_snapshot(&s);
    assert!(open.dialog.as_ref().is_some_and(|d| {
        d.event_text_entry()
            && d.prompt.as_deref() == Some("Password:")
            && d.text_max_len == Some(16)
    }));
    assert!(s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(101),
        to: 102,
        myroom: None,
        mog_zone_flag: false,
    }));
    assert!(crate::wire_translate::state_to_snapshot(&s)
        .dialog
        .is_none());
}

/// A 0x067 master index reaches the snapshot; a zero index or the pet's
/// removal ends it.
#[test]
fn a_master_index_lasts_until_cleared_or_the_pet_leaves() {
    let master = |act_index, master_act_index| AgentEvent::EntityMasterSet {
        act_index,
        master_act_index,
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&master(0x0111, Some(0x0400))));
    assert!(!s.apply_event(&master(0x0111, Some(0x0400))));
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&s).entity_masters,
        [kuluu_snapshot::EntityMaster {
            act_index: 0x0111,
            master_act_index: 0x0400,
        }]
    );
    assert!(s.apply_event(&master(0x0111, None)));
    assert!(s.entity_masters.is_empty());
}

#[test]
fn retired_pet_index_does_not_transfer_ownership_to_a_new_entity() {
    let mut s = SessionState::default();
    let mut pet = make_test_entity(42, Some("Carbuncle"), EntityKind::Pet);
    pet.act_index = 0x0111;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pet,
        pos_present: true,
    });
    s.apply_event(&own_pet_sync(0x0111));
    s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0111,
        master_act_index: Some(0x0400),
    });
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 42 }));
    let mut replacement = make_test_entity(43, Some("Forest Hare"), EntityKind::Mob);
    replacement.act_index = 0x0111;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: replacement,
        pos_present: true,
    });
    let snapshot = crate::wire_translate::state_to_snapshot(&s);
    assert_eq!(snapshot.self_pet_targid, None);
    assert!(snapshot.entity_masters.is_empty());
    assert_eq!(snapshot.entities[0].id, 43);
}

#[test]
fn explicit_pet_master_clear_retires_own_fallback_without_a_master_map_entry() {
    let mut s = SessionState::default();
    s.apply_event(&own_pet_sync(0x0111));
    let clear = AgentEvent::EntityMasterSet {
        act_index: 0x0111,
        master_act_index: None,
    };
    assert!(s.apply_event(&clear));
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&s).self_pet_targid,
        None
    );
    assert!(!s.apply_event(&clear));
}

/// An explicit master-zero for the own pet's index ends the 0x068 pet state,
/// also after the pet entity left range.
#[test]
fn explicit_pet_master_clear_ends_the_own_pet_state() {
    let mut s = SessionState::default();
    let mut pet = make_test_entity(42, Some("Wyvern"), EntityKind::Pet);
    pet.act_index = 0x0111;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pet,
        pos_present: true,
    });
    s.apply_event(&own_pet_sync(0x0111));
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 42 }));
    assert!(s.own_pet.is_some());

    assert!(!s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0112,
        master_act_index: None,
    }));
    assert!(s.own_pet.is_some());

    assert!(s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0111,
        master_act_index: None,
    }));
    assert_eq!(s.own_pet, None);
    assert_eq!(s.self_pet_targid, None);
    assert_eq!(crate::wire_translate::state_to_snapshot(&s).own_pet, None);
}

#[test]
fn another_pet_retirement_preserves_own_pet_and_unrelated_masters() {
    let mut s = SessionState::default();
    s.apply_event(&own_pet_sync(0x0111));
    s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0111,
        master_act_index: Some(0x0400),
    });
    let mut other = make_test_entity(42, Some("Forest Hare"), EntityKind::Pet);
    other.act_index = 0x0112;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: other,
        pos_present: true,
    });
    s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0112,
        master_act_index: Some(0x0401),
    });
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 42 }));
    assert!(!s.apply_event(&AgentEvent::EntityMasterSet {
        act_index: 0x0112,
        master_act_index: None,
    }));
    assert_eq!(s.self_pet_targid, Some(0x0111));
    assert_eq!(s.entity_masters.len(), 1);
    assert_eq!(s.entity_masters[&0x0111], 0x0400);
}

/// A 0x068 up form for the own pet at `act_index`.
fn own_pet_sync(act_index: u16) -> AgentEvent {
    AgentEvent::OwnPetSynced {
        targid: Some(act_index),
        pet: Some(kuluu_snapshot::PetState {
            act_index,
            name: Some("Wyvern".into()),
            hp_pct: 100,
            mp_pct: 0,
            tp: 0,
        }),
    }
}

/// The pet entity leaving update range keeps the 0x068 pet state; the
/// despawn form, a zone change and a disconnect end it.
#[test]
fn own_pet_state_outlives_the_pet_entity_until_the_despawn_form() {
    let mut s = SessionState::default();
    let mut pet = make_test_entity(42, Some("Wyvern"), EntityKind::Pet);
    pet.act_index = 0x0711;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: pet,
        pos_present: true,
    });
    assert!(s.apply_event(&own_pet_sync(0x0711)));
    assert!(s.apply_event(&AgentEvent::EntityRemoved { id: 42 }));
    let mut hurt = own_pet_sync(0x0711);
    if let AgentEvent::OwnPetSynced { pet: Some(p), .. } = &mut hurt {
        p.name = None;
        p.hp_pct = 40;
    }
    assert!(s.apply_event(&hurt));
    let snapshot = crate::wire_translate::state_to_snapshot(&s);
    assert!(snapshot.entities.is_empty());
    let own = snapshot.own_pet.expect("pet state outlives the entity");
    assert_eq!((own.act_index, own.hp_pct), (0x0711, 40));
    assert_eq!(
        own.name.as_deref(),
        Some("Wyvern"),
        "a nameless sync keeps the name"
    );

    assert!(s.apply_event(&AgentEvent::OwnPetSynced {
        targid: None,
        pet: None,
    }));
    assert_eq!(s.own_pet, None);
    assert_eq!(s.self_pet_targid, None);

    s.apply_event(&own_pet_sync(0x0711));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.own_pet, None);

    s.apply_event(&own_pet_sync(0x0711));
    assert!(s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    }));
    assert_eq!(s.own_pet, None);
}

/// After zoning, the pet returns only through a fresh owner sync.
#[test]
fn pet_index_returns_with_the_next_owner_sync() {
    let mut s = session_with_zone_scoped_interactions();
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(s.self_pet_targid.is_none());
    assert!(s.apply_event(&own_pet_sync(23)));
    assert_eq!(s.self_pet_targid, Some(23));
}

/// `targid` stays in the event JSON beside `pet`, and the older form that
/// carries only `targid` still names the own pet.
#[test]
fn own_pet_synced_json_keeps_targid_beside_pet() {
    let json = serde_json::to_value(own_pet_sync(0x0711)).unwrap();
    assert_eq!(json["targid"], 0x0711);
    assert_eq!(json["pet"]["act_index"], 0x0711);

    let despawn = serde_json::to_value(AgentEvent::OwnPetSynced {
        targid: None,
        pet: None,
    })
    .unwrap();
    assert!(despawn.get("targid").is_none());

    let older: AgentEvent =
        serde_json::from_value(serde_json::json!({"type": "own_pet_synced", "targid": 0x0711}))
            .unwrap();
    let mut s = SessionState::default();
    assert!(s.apply_event(&older));
    assert_eq!(s.self_pet_targid, Some(0x0711));
    assert_eq!(s.own_pet, None);
}

#[test]
fn only_refusals_the_reference_sounds_are_counted() {
    use ffxi_proto::map::pbx::{command, result};
    let count = |box_no, commands: &[u8]| {
        let mut state = SessionState::default();
        state.apply_event(&AgentEvent::DeliveryBoxUpdated {
            box_no,
            update: DeliveryBoxUpdate::Opened,
        });
        for &command in commands {
            state.apply_event(&AgentEvent::DeliveryBoxUpdated {
                box_no,
                update: DeliveryBoxUpdate::Failed {
                    command,
                    result: result::TAKE_FAILED,
                },
            });
        }
        state.delivery_box.audible_refusals
    };
    let commands = [command::GET, command::REJECT];
    assert_eq!(count(DeliveryBoxNo::Incoming, &commands), 1);
    assert_eq!(count(DeliveryBoxNo::Outgoing, &commands), 2);
}

/// An open delivery box, its parcels, and the recipient belong to one map
/// connection. Zoning or disconnecting must not hand them to the next one.
#[test]
fn delivery_box_clears_on_zone_change_and_disconnect() {
    fn opened_with_parcel() -> SessionState {
        let mut state = SessionState::default();
        state.apply_event(&AgentEvent::DeliveryBoxUpdated {
            box_no: DeliveryBoxNo::Incoming,
            update: DeliveryBoxUpdate::Opened,
        });
        state.apply_event(&AgentEvent::DeliveryBoxUpdated {
            box_no: DeliveryBoxNo::Incoming,
            update: DeliveryBoxUpdate::SlotChanged {
                slot: 2,
                item: Some(DeliveryItem {
                    item_no: 4869,
                    quantity: 1,
                    counterpart: Some("Atti".into()),
                    stat: ffxi_proto::map::pbx::stat::INCOMING,
                    sale: None,
                }),
            },
        });
        state.apply_event(&AgentEvent::DeliveryBoxUpdated {
            box_no: DeliveryBoxNo::Incoming,
            update: DeliveryBoxUpdate::RecipientPending {
                name: "Atti".into(),
            },
        });
        assert!(crate::wire_translate::state_to_snapshot(&state)
            .delivery_box
            .is_some());
        state
    }

    let boundaries = [
        AgentEvent::ZoneChanged {
            from: Some(230),
            to: 234,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "test".into(),
        },
    ];
    for boundary in boundaries {
        let mut state = opened_with_parcel();
        assert!(state.apply_event(&boundary), "{boundary:?}");
        assert_eq!(
            state.delivery_box,
            DeliveryBoxState::default(),
            "{boundary:?}"
        );
        assert_eq!(
            crate::wire_translate::state_to_snapshot(&state).delivery_box,
            None,
            "{boundary:?}"
        );
    }
}

#[test]
fn party_invitation_is_set_answered_and_cleared_by_a_formed_party() {
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::PartyInvitation {
        from: Some("Launchtwo".into()),
        alliance: false,
    }));
    assert_eq!(s.party_invite.as_deref(), Some("Launchtwo"));
    assert!(s.apply_event(&AgentEvent::PartyInvitation {
        from: None,
        alliance: false,
    }));
    assert_eq!(s.party_invite, None);
    s.apply_event(&AgentEvent::PartyInvitation {
        from: Some("Launchtwo".into()),
        alliance: false,
    });
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.party_invite, None, "zone change drops the invitation");
}

#[test]
fn an_alliance_invitation_is_marked_until_a_party_invitation_replaces_it() {
    let mut s = SessionState::default();
    for alliance in [true, false] {
        assert!(s.apply_event(&AgentEvent::PartyInvitation {
            from: Some("Launchtwo".into()),
            alliance,
        }));
        assert_eq!(s.party_invite_alliance, alliance);
    }
}

#[test]
fn party_commands_use_snake_case_wire_names() {
    let invite: AgentCommand =
        serde_json::from_str(r#"{"cmd":"party_invite","name":"Readability"}"#).unwrap();
    assert_eq!(
        invite,
        AgentCommand::PartyInvite {
            name: "Readability".into()
        }
    );
    let join: AgentCommand =
        serde_json::from_str(r#"{"cmd":"party_respond","accept":true}"#).unwrap();
    assert_eq!(join, AgentCommand::PartyRespond { accept: true });
    let leave: AgentCommand = serde_json::from_str(r#"{"cmd":"party_leave"}"#).unwrap();
    assert_eq!(leave, AgentCommand::PartyLeave);
    let breakup: AgentCommand = serde_json::from_str(r#"{"cmd":"party_breakup"}"#).unwrap();
    assert_eq!(breakup, AgentCommand::PartyBreakup);
    let kick: AgentCommand =
        serde_json::from_str(r#"{"cmd":"party_kick","name":"Readability"}"#).unwrap();
    assert_eq!(
        kick,
        AgentCommand::PartyKick {
            name: "Readability".into()
        }
    );
    let leader: AgentCommand =
        serde_json::from_str(r#"{"cmd":"party_leader","name":"Readability"}"#).unwrap();
    assert_eq!(
        leader,
        AgentCommand::PartyLeader {
            name: "Readability".into()
        }
    );
}

#[test]
fn party_invitation_clears_on_disconnect_and_reports_a_state_change() {
    let mut state = SessionState::default();
    let disconnect = AgentEvent::Disconnected {
        reason: "test".into(),
    };
    state.apply_event(&disconnect);
    state.apply_event(&AgentEvent::PartyInvitation {
        from: Some("Leader".into()),
        alliance: false,
    });
    assert!(state.apply_event(&disconnect));
    assert!(state.party_invite.is_none());
    assert!(crate::wire_translate::state_to_snapshot(&state)
        .party_invite
        .is_none());
    assert!(!state.apply_event(&disconnect));
}

#[test]
fn party_invitation_clears_when_an_unchanged_roster_confirms_self_membership() {
    let mut state = SessionState {
        char_id: Some(42),
        ..Default::default()
    };
    let roster = AgentEvent::PartyTableReset {
        members: vec![ffxi_proto::decode::GroupTblEntry {
            unique_no: 42,
            act_index: 3,
            party_no: 0,
            is_party_leader: true,
            is_alliance_leader: false,
            zone_no: 230,
        }],
    };
    state.apply_event(&roster);
    state.apply_event(&AgentEvent::PartyInvitation {
        from: Some("Leader".into()),
        alliance: false,
    });
    assert!(
        state.apply_event(&roster),
        "invitation-only changes must reach the renderer"
    );
    assert!(state.party_invite.is_none());
    assert!(!state.apply_event(&roster));
}

/// kuluu-next-zdd.9.1: CLISTATUS2 skills reach the snapshot; a repeat is unchanged.
#[test]
fn skills_update_reaches_the_snapshot() {
    let mut state = SessionState::default();
    assert!(crate::wire_translate::state_to_snapshot(&state)
        .skill_base
        .is_empty());
    let mut skill_base = vec![0u16; 64];
    skill_base[1] = 5;
    skill_base[9] = 0x8000;
    let event = AgentEvent::SkillsUpdated {
        skill_base: skill_base.clone(),
    };
    assert!(state.apply_event(&event));
    assert!(!state.apply_event(&event), "repeat is unchanged");
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).skill_base,
        skill_base
    );
}

/// kuluu-next-zdd.9.2: each CURRENCIES page lands in its own snapshot slot.
#[test]
fn currencies_update_fills_the_page_slot() {
    let mut state = SessionState::default();
    let body = vec![7u8; 240];
    assert!(state.apply_event(&AgentEvent::CurrenciesUpdated {
        page: 2,
        body: body.clone()
    }));
    assert!(!state.apply_event(&AgentEvent::CurrenciesUpdated {
        page: 2,
        body: body.clone()
    }));
    let snap = crate::wire_translate::state_to_snapshot(&state);
    assert_eq!(snap.currencies_2, body);
    assert!(snap.currencies_1.is_empty());
}

/// kuluu-next-zdd.21: start opens, slots clear the partner lock, own cancel
/// and server closes reset the trade with the close recorded.
#[test]
fn apply_event_follows_player_trade() {
    use kuluu_snapshot::{TradeClose, TradeParty};
    let mut state = SessionState::default();
    let party = TradeParty {
        id: 3,
        act_index: 0x403,
    };
    state.apply_event(&AgentEvent::TradeRequested {
        id: 3,
        act_index: 0x403,
    });
    assert_eq!(state.player_trade.request_from, Some(party));
    state.apply_event(&AgentEvent::TradeResult {
        id: 3,
        act_index: 0x403,
        kind: 0,
    });
    assert_eq!(state.player_trade.partner, Some(party));
    assert_eq!(state.player_trade.request_from, None);
    state.apply_event(&AgentEvent::TradeResult {
        id: 3,
        act_index: 0x403,
        kind: 2,
    });
    assert!(state.player_trade.their_lock);
    state.apply_event(&AgentEvent::TradeSlot {
        mine: false,
        trade_index: 0,
        item_no: 0xFFFF,
        count: 1,
        inv_index: 0,
    });
    assert!(!state.player_trade.their_lock);
    assert_eq!(state.player_trade.theirs[0].count, 1);
    let seq = state.player_trade.slot_seq;
    state.apply_event(&AgentEvent::TradeResult {
        id: 3,
        act_index: 0x403,
        kind: 9,
    });
    let trade = &state.player_trade;
    assert_eq!(
        (trade.partner, trade.close_seq, trade.slot_seq),
        (None, 1, seq)
    );
    assert_eq!(trade.last_close, Some((party, TradeClose::Completed)));
    state.apply_event(&AgentEvent::TradeResult {
        id: 3,
        act_index: 0x403,
        kind: 7,
    });
    assert_eq!(
        state.player_trade.last_close,
        Some((party, TradeClose::Refused))
    );
    state.apply_event(&AgentEvent::TradeLeft);
    assert_eq!(
        (state.player_trade.last_close, state.player_trade.close_seq),
        (None, 3)
    );
    let snap = crate::wire_translate::state_to_snapshot(&state);
    assert_eq!(snap.player_trade.close_seq, 3);
}

/// Case 4: a pending offer ends when its requester leaves view; the next
/// menu Trade sends a fresh request. Another entity's removal leaves it alone.
#[test]
fn requester_despawn_clears_the_pending_offer() {
    use kuluu_snapshot::TradeParty;
    let mut state = SessionState::default();
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(8, Some("Shadenative"), EntityKind::Pc),
        pos_present: true,
    });
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(9, Some("Bystander"), EntityKind::Pc),
        pos_present: true,
    });
    state.apply_event(&AgentEvent::TradeRequested {
        id: 8,
        act_index: 0x401,
    });
    assert_eq!(
        state.player_trade.request_from,
        Some(TradeParty {
            id: 8,
            act_index: 0x401
        })
    );
    assert!(state.apply_event(&AgentEvent::EntityRemoved { id: 9 }));
    assert_eq!(
        state.player_trade.request_from,
        Some(TradeParty {
            id: 8,
            act_index: 0x401
        })
    );
    assert!(state.apply_event(&AgentEvent::EntityRemoved { id: 8 }));
    assert_eq!(state.player_trade.request_from, None);
}

#[test]
fn position_update_identity_survives_metadata_and_advances_on_repeated_packets() {
    use kuluu_snapshot::PositionUpdate;
    let mut state = SessionState::default();
    let mut entity = make_test_entity(9, Some("Patrol"), EntityKind::Npc);
    entity.position_update = Some(PositionUpdate {
        counter: 8190,
        previous_counter: None,
        revision: 500,
        keeps_server_height: false,
    });
    let position = |entity: Entity| AgentEvent::EntityUpserted {
        entity,
        pos_present: true,
    };
    assert!(state.apply_event(&position(entity.clone())));
    let first = PositionUpdate {
        counter: 8190,
        previous_counter: None,
        revision: 1,
        keeps_server_height: false,
    };
    assert_eq!(state.entities[0].position_update, Some(first));
    for _ in 0..2 {
        assert_eq!(
            crate::wire_translate::state_to_snapshot(&state).entities[0].position_update,
            Some(first)
        );
    }
    let mut metadata = entity.clone();
    metadata.name = Some("Renamed".into());
    metadata.position_update = None;
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: metadata,
        pos_present: false,
    });
    assert_eq!(state.entities[0].position_update, Some(first));
    let mut metadata = state.entities[0].clone();
    metadata.position_update = Some(PositionUpdate {
        counter: 123,
        previous_counter: Some(999),
        revision: 999,
        keeps_server_height: false,
    });
    assert!(!state.apply_event(&AgentEvent::EntityUpserted {
        entity: metadata,
        pos_present: false
    }));
    let repeated = state.entities[0].clone();
    assert!(state.apply_event(&position(repeated)));
    assert_eq!(
        state.entities[0].position_update,
        Some(PositionUpdate {
            counter: 8190,
            previous_counter: Some(8190),
            revision: 2,
            keeps_server_height: false,
        })
    );
    for counter in [0, 53] {
        entity.position_update = Some(PositionUpdate {
            counter,
            previous_counter: None,
            revision: 0,
            keeps_server_height: false,
        });
        state.apply_event(&position(entity.clone()));
    }
    let latest = PositionUpdate {
        counter: 53,
        previous_counter: Some(0),
        revision: 4,
        keeps_server_height: false,
    };
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).entities[0].position_update,
        Some(latest)
    );
    let mut legacy_json = serde_json::to_value(&state.entities[0]).unwrap();
    legacy_json
        .as_object_mut()
        .unwrap()
        .remove("position_update");
    assert_eq!(
        serde_json::from_value::<Entity>(legacy_json)
            .unwrap()
            .position_update,
        None
    );
    entity.position_update = None;
    state.apply_event(&position(entity.clone()));
    assert_eq!(state.entities[0].position_update, None);
    state.apply_event(&AgentEvent::EntityRemoved { id: entity.id });
    entity.position_update = Some(latest);
    state.apply_event(&position(entity));
    assert_eq!(state.entities[0].position_update.unwrap().revision, 1);
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(state.entities.is_empty());
}

#[test]
fn self_vitals_readiness_requires_complete_self_attributes_even_when_all_zero() {
    let mut s = SessionState {
        char_id: Some(42),
        stage: Stage::InZone,
        ..Default::default()
    };
    s.apply_event(&AgentEvent::PartyTableReset {
        members: vec![ffxi_proto::decode::GroupTblEntry {
            unique_no: 42,
            act_index: 1,
            party_no: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            zone_no: 230,
        }],
    });
    assert!(!s.self_vitals_ready);
    assert_eq!((s.party[0].hp, s.party[0].mp, s.party[0].tp), (0, 0, 0));
    s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: party_member(43, "Other", 1200),
    });
    assert!(!s.self_vitals_ready);
    let zero = s.party[0].clone();
    assert!(s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: zero.clone()
    }));
    assert!(s.self_vitals_ready);
    assert!(!s.apply_event(&AgentEvent::PartyMemberUpdated { member: zero }));
    s.apply_event(&AgentEvent::PartyTableReset { members: vec![] });
    assert!(s.self_vitals_ready);
    assert_eq!(s.party.len(), 1);
    s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: party_member(42, "Self", 34),
    });
    assert!(s.self_vitals_ready);
    assert_eq!((s.party[0].hp, s.party[0].mp, s.party[0].tp), (34, 50, 0));
}

#[test]
fn self_vitals_readiness_resets_without_reusing_retained_rows() {
    let fresh = || {
        let mut s = SessionState {
            char_id: Some(42),
            stage: Stage::InZone,
            ..Default::default()
        };
        s.apply_event(&AgentEvent::PartyMemberUpdated {
            member: party_member(42, "Self", 34),
        });
        assert!(s.self_vitals_ready);
        s
    };
    let mut s = fresh();
    let connected = |id| AgentEvent::Connected {
        account_id: 0,
        char_id: id,
        character: "Self".into(),
        zone_id: 230,
    };
    s.apply_event(&connected(42));
    assert!(
        s.self_vitals_ready,
        "same-self snapshot notification preserves acquisition"
    );
    s.apply_event(&connected(43));
    assert!(!s.self_vitals_ready);
    s.apply_event(&AgentEvent::PartyMemberUpdated {
        member: party_member(42, "OldSelf", 99),
    });
    assert!(!s.self_vitals_ready);
    s.apply_event(&connected(42));
    assert!(
        !s.self_vitals_ready,
        "retained row does not revive readiness"
    );

    for event in [
        AgentEvent::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "test".into(),
        },
        AgentEvent::StageChanged {
            stage: Stage::Disconnected,
        },
        AgentEvent::StageChanged { stage: Stage::Idle },
        AgentEvent::StageChanged {
            stage: Stage::Authenticating,
        },
        AgentEvent::StageChanged {
            stage: Stage::LobbyHandshake,
        },
        AgentEvent::StageChanged {
            stage: Stage::MapBootstrap,
        },
        AgentEvent::StageChanged {
            stage: Stage::Zoning,
        },
        AgentEvent::Reconnected { downtime_ms: 1 },
        AgentEvent::EntityRemoved { id: 42 },
    ] {
        let mut s = fresh();
        assert!(s.apply_event(&event));
        assert!(!s.self_vitals_ready, "{event:?}");
        s.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        s.apply_event(&AgentEvent::PartyTableReset { members: vec![] });
        assert!(!s.self_vitals_ready, "{event:?}");
        assert!(s.apply_event(&AgentEvent::PartyMemberUpdated {
            member: party_member(42, "Self", 34),
        }));
        assert!(s.self_vitals_ready);
    }
}

#[test]
fn self_vitals_acquire_during_bootstrap_but_not_after_session_loss() {
    let mut s = SessionState {
        char_id: Some(42),
        stage: Stage::Zoning,
        ..Default::default()
    };
    let event = AgentEvent::PartyMemberUpdated {
        member: party_member(42, "Self", 34),
    };
    s.apply_event(&event);
    assert!(s.self_vitals_ready);
    s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Zoning,
    });
    assert!(s.self_vitals_ready);
    s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::InZone,
    });
    assert!(s.self_vitals_ready);
    s.apply_event(&AgentEvent::EntityRemoved { id: 43 });
    assert!(s.self_vitals_ready);
    s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    s.apply_event(&event);
    assert!(!s.self_vitals_ready);
    s.apply_event(&AgentEvent::Connected {
        account_id: 0,
        char_id: 0,
        character: String::new(),
        zone_id: 0,
    });
    s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::InZone,
    });
    let mut zero_id = party_member(0, "", 34);
    zero_id.mp = 0;
    s.apply_event(&AgentEvent::PartyMemberUpdated { member: zero_id });
    assert!(!s.self_vitals_ready);
}

#[test]
fn legacy_session_json_does_not_assume_self_vitals_are_ready() {
    let s = SessionState {
        char_id: Some(42),
        self_vitals_ready: true,
        party: vec![party_member(42, "Self", 34)],
        ..Default::default()
    };
    let mut value = serde_json::to_value(&s).unwrap();
    value.as_object_mut().unwrap().remove("self_vitals_ready");
    let old: SessionState = serde_json::from_value(value).unwrap();
    assert!(!old.self_vitals_ready);
    assert_eq!(old.party, s.party);
}

#[test]
fn legacy_session_json_without_the_freeze_flag_reads_unfrozen() {
    let s = SessionState {
        self_frozen: true,
        ..Default::default()
    };
    let mut value = serde_json::to_value(&s).unwrap();
    value.as_object_mut().unwrap().remove("self_frozen");
    let old: SessionState = serde_json::from_value(value).unwrap();
    assert!(!old.self_frozen);
}

fn learned_catalog_state() -> SessionState {
    SessionState {
        account_id: Some(2),
        char_id: Some(42),
        stage: Stage::InZone,
        spells_known: vec![1],
        job_abilities_known: vec![16],
        weaponskills_known: vec![32],
        pet_abilities_known: vec![3],
        spells_known_received: true,
        command_data_received: true,
        job_traits_known: Some(vec![7]),
        ..Default::default()
    }
}

#[test]
fn learned_receipts_distinguish_first_empty_complete_replacement_and_legacy_traits() {
    let mut state = SessionState::default();
    assert!(!state.spells_known_received && !state.command_data_received);
    assert_eq!(state.job_traits_known, None);
    let spells = AgentEvent::SpellsKnownUpdated { ids: vec![] };
    assert!(state.apply_event(&spells));
    assert!(state.spells_known_received);
    assert!(!state.apply_event(&spells));
    let commands = AgentEvent::CommandDataUpdated {
        weapon_skills: vec![],
        job_abilities: vec![],
        pet_abilities: vec![],
        traits: Some(vec![]),
    };
    assert!(state.apply_event(&commands));
    assert!(state.command_data_received);
    assert_eq!(state.job_traits_known, Some(vec![]));
    assert!(!state.apply_event(&commands));
    assert!(state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![1, 9] }));
    assert!(state.apply_event(&AgentEvent::CommandDataUpdated {
        weapon_skills: vec![32],
        job_abilities: vec![16],
        pet_abilities: vec![3],
        traits: Some(vec![7, 255]),
    }));
    assert_eq!(state.spells_known, [1, 9]);
    assert_eq!(state.weaponskills_known, [32]);
    assert_eq!(state.job_abilities_known, [16]);
    assert_eq!(state.pet_abilities_known, [3]);
    assert_eq!(state.job_traits_known, Some(vec![7, 255]));
    let legacy: AgentEvent = serde_json::from_value(serde_json::json!({
        "type":"command_data_updated", "weapon_skills":[16], "job_abilities":[], "pet_abilities":[]
    }))
    .unwrap();
    assert!(state.apply_event(&legacy));
    assert!(!state.command_data_received);
    assert_eq!(state.job_traits_known, None);
    assert_eq!(state.weaponskills_known, [16]);
    assert!(state.job_abilities_known.is_empty() && state.pet_abilities_known.is_empty());
    assert!(!state.apply_event(&legacy));
}

#[test]
fn learned_receipt_lifecycle_preserves_same_identity_zoning_but_invalidates_login_and_disconnect() {
    let connected = AgentEvent::Connected {
        account_id: 2,
        char_id: 42,
        character: "Self".into(),
        zone_id: 100,
    };
    let mut state = learned_catalog_state();
    state.apply_event(&connected);
    for stage in [Stage::Zoning, Stage::MapBootstrap, Stage::InZone] {
        state.apply_event(&AgentEvent::StageChanged { stage });
        assert!(state.spells_known_received && state.command_data_received);
        assert_eq!(state.job_traits_known, Some(vec![7]));
    }
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 101,
        myroom: None,
        mog_zone_flag: false,
    });
    state.apply_event(&connected);
    assert!(state.spells_known_received && state.command_data_received);
    assert_eq!(state.job_traits_known, Some(vec![7]));
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
    ] {
        let mut state = learned_catalog_state();
        state.stage = stage;
        state.diagnostics.stage = Some(stage);
        assert!(state.apply_event(&AgentEvent::StageChanged { stage }));
        assert!(!state.spells_known_received && !state.command_data_received);
        assert_eq!(state.job_traits_known, None);
        assert_eq!(state.spells_known, [1]);
        assert_eq!(state.weaponskills_known, [32]);
    }
    for (account_id, char_id) in [(3, 42), (2, 43), (2, 0), (0, 43)] {
        let mut state = learned_catalog_state();
        state.apply_event(&AgentEvent::Connected {
            account_id,
            char_id,
            character: "Other".into(),
            zone_id: 100,
        });
        assert!(!state.spells_known_received && !state.command_data_received);
        assert_eq!(state.job_traits_known, None);
        assert_eq!(state.spells_known, [1]);
        assert_eq!(state.job_abilities_known, [16]);
    }
    let mut state = learned_catalog_state();
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into()
    }));
    assert!(!state.spells_known_received && !state.command_data_received);
    assert_eq!(state.job_traits_known, None);
    state.apply_event(&connected);
    assert!(!state.spells_known_received && !state.command_data_received);
}

#[test]
fn legacy_session_json_keeps_missing_learned_receipts_and_traits_unknown() {
    let state = learned_catalog_state();
    let mut value = serde_json::to_value(&state).unwrap();
    for key in [
        "spells_known_received",
        "command_data_received",
        "job_traits_known",
    ] {
        value.as_object_mut().unwrap().remove(key);
    }
    let old: SessionState = serde_json::from_value(value).unwrap();
    assert!(!old.spells_known_received && !old.command_data_received);
    assert_eq!(old.job_traits_known, None);
    assert_eq!(old.spells_known, state.spells_known);
    assert_eq!(old.weaponskills_known, state.weaponskills_known);
}

#[test]
fn readonly_snapshot_connected_replay_preserves_known_account_and_learned_receipts() {
    let mut state = learned_catalog_state();
    for event in [
        AgentEvent::Connected {
            account_id: 0,
            char_id: 42,
            character: "Self".into(),
            zone_id: 100,
        },
        AgentEvent::StageChanged {
            stage: Stage::InZone,
        },
        AgentEvent::PositionChanged {
            pos: Position::default(),
        },
        AgentEvent::Diagnostics {
            diagnostics: Diagnostics {
                stage: Some(Stage::InZone),
                ..Default::default()
            },
        },
    ] {
        state.apply_event(&event);
    }
    assert_eq!(state.account_id, Some(2));
    assert_eq!(state.char_id, Some(42));
    assert!(state.spells_known_received && state.command_data_received);
    assert_eq!(state.job_traits_known, Some(vec![7]));
    state.account_id = None;
    state.apply_event(&AgentEvent::Connected {
        account_id: 2,
        char_id: 42,
        character: "Self".into(),
        zone_id: 100,
    });
    assert_eq!(state.account_id, Some(2));
    assert!(state.spells_known_received && state.command_data_received);
    state.apply_event(&AgentEvent::Connected {
        account_id: 0,
        char_id: 43,
        character: "Other".into(),
        zone_id: 100,
    });
    assert_eq!(state.account_id, None);
    assert!(!state.spells_known_received && !state.command_data_received);
    assert_eq!(state.job_traits_known, None);
    assert_eq!(state.spells_known, [1]);
}

fn status_receipt_state() -> SessionState {
    SessionState {
        char_id: Some(7),
        account_id: Some(1),
        stage: Stage::InZone,
        ..Default::default()
    }
}

#[test]
fn genuine_status_receipt_distinguishes_zero_and_preserves_legacy_mount_guard() {
    use ffxi_proto::decode::animation::CHOCOBO;
    let zero = AgentEvent::SelfServerStatus {
        status: 0,
        mount_id: 0,
    };
    let mut state = status_receipt_state();
    assert_eq!(state.received_self_server_status, None);
    assert!(state.apply_event(&zero));
    assert_eq!(state.received_self_server_status, Some(0));
    assert!(!state.apply_event(&zero));
    assert!(state.apply_event(&AgentEvent::SelfServerStatus {
        status: 1,
        mount_id: 0
    }));
    assert_eq!(state.received_self_server_status, Some(1));
    state.received_self_server_status = None;
    state.apply_event(&AgentEvent::TargetChanged { target_id: None });
    assert_eq!(state.received_self_server_status, None);
    state.apply_event(&AgentEvent::CsMountArmed {
        status: CHOCOBO,
        mount_id: 2,
    });
    assert_eq!(state.received_self_server_status, None);
    assert!(state.apply_event(&zero));
    assert_eq!(state.received_self_server_status, Some(0));
    assert_eq!(
        (state.self_server_status, state.self_mount_id),
        (CHOCOBO, 2)
    );
    assert!(state.cs_mount_armed);
    assert!(!state.apply_event(&zero));
    state.apply_event(&AgentEvent::TargetChanged { target_id: None });
    state.apply_event(&AgentEvent::CsMountArmed {
        status: CHOCOBO,
        mount_id: 3,
    });
    assert_eq!(state.received_self_server_status, Some(0));
    assert!(state.apply_event(&AgentEvent::SelfServerStatus {
        status: CHOCOBO,
        mount_id: 3
    }));
    assert_eq!(state.received_self_server_status, Some(CHOCOBO));
    assert!(!state.cs_mount_armed);
}

#[test]
fn status_receipt_requires_bound_self_and_active_stage() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
    ] {
        for id in [None, Some(0), Some(7)] {
            let mut state = SessionState {
                char_id: id,
                stage,
                ..Default::default()
            };
            state.apply_event(&AgentEvent::SelfServerStatus {
                status: 1,
                mount_id: 0,
            });
            let qualified = id == Some(7)
                && matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
            assert_eq!(state.received_self_server_status, qualified.then_some(1));
            assert_eq!(state.self_server_status, 1);
        }
    }
}

#[test]
fn status_receipt_lifecycle_preserves_replays_but_clears_context_loss() {
    for (account, character, preserve) in [
        (0, 7, true),
        (1, 7, true),
        (2, 7, false),
        (0, 8, false),
        (1, 0, false),
    ] {
        let mut state = status_receipt_state();
        state.received_self_server_status = Some(0);
        state.apply_event(&AgentEvent::Connected {
            account_id: account,
            char_id: character,
            character: "Self".into(),
            zone_id: 100,
        });
        assert_eq!(state.received_self_server_status, preserve.then_some(0));
    }
    let mut state = status_receipt_state();
    state.account_id = None;
    state.received_self_server_status = Some(0);
    state.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: 7,
        character: "Self".into(),
        zone_id: 100,
    });
    assert_eq!(state.received_self_server_status, Some(0));
    for from in [Stage::MapBootstrap, Stage::Zoning, Stage::InZone] {
        for to in [
            Stage::Idle,
            Stage::Authenticating,
            Stage::LobbyHandshake,
            Stage::Disconnected,
            Stage::MapBootstrap,
            Stage::Zoning,
            Stage::InZone,
        ] {
            let mut state = status_receipt_state();
            state.stage = from;
            state.received_self_server_status = Some(0);
            state.apply_event(&AgentEvent::StageChanged { stage: to });
            let preserve = to == Stage::InZone
                || (from == to && matches!(to, Stage::MapBootstrap | Stage::Zoning));
            assert_eq!(
                state.received_self_server_status,
                preserve.then_some(0),
                "{from:?} -> {to:?}"
            );
        }
    }
    for event in [
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::EntityRemoved { id: 7 },
        AgentEvent::Disconnected {
            reason: "fixture".into(),
        },
    ] {
        let mut state = status_receipt_state();
        state.received_self_server_status = Some(0);
        assert!(!state.self_vitals_ready && state.entities.is_empty());
        assert!(state.apply_event(&event));
        assert_eq!(state.received_self_server_status, None);
    }
    let mut state = status_receipt_state();
    state.received_self_server_status = Some(0);
    state.apply_event(&AgentEvent::EntityRemoved { id: 8 });
    assert_eq!(state.received_self_server_status, Some(0));
}

#[test]
fn status_receipt_legacy_state_json_defaults_unknown() {
    let mut json = serde_json::to_value(status_receipt_state()).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("received_self_server_status");
    let state: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(state.received_self_server_status, None);
}

#[test]
fn derived_attack_status_does_not_create_or_overwrite_genuine_receipt() {
    for receipt in [None, Some(0)] {
        let mut state = status_receipt_state();
        state.received_self_server_status = receipt;
        state.apply_event(&AgentEvent::ReactorGoalChanged {
            goal: ReactorGoalSnapshot::Engaging {
                target_id: 99,
                attack_issued: true,
            },
        });
        assert!(state.apply_event(&AgentEvent::TargetChanged {
            target_id: Some(99)
        }));
        assert_eq!(
            state.self_server_status,
            ffxi_proto::decode::animation::ATTACK
        );
        assert_eq!(state.received_self_server_status, receipt);
    }
}

#[test]
fn repeated_inactive_stage_still_clears_status_receipt() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
    ] {
        let mut state = status_receipt_state();
        state.stage = stage;
        state.diagnostics.stage = Some(stage);
        state.received_self_server_status = Some(0);
        assert!(state.apply_event(&AgentEvent::StageChanged { stage }));
        assert_eq!(state.received_self_server_status, None);
        assert!(!state.apply_event(&AgentEvent::StageChanged { stage }));
    }
}

#[test]
fn mount_catalog_acquisition_requires_active_bound_actor_and_replaces_complete_source() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
    ] {
        for id in [None, Some(0), Some(7)] {
            let mut state = SessionState {
                char_id: id,
                stage,
                ..Default::default()
            };
            let qualified = id == Some(7)
                && matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
            assert_eq!(
                state.apply_event(&AgentEvent::MountsKnownUpdated { ids: vec![] }),
                qualified
            );
            assert_eq!(state.mounts_known, qualified.then(Vec::new));
            assert!(!state.apply_event(&AgentEvent::MountsKnownUpdated { ids: vec![] }));
            assert_eq!(
                state.apply_event(&AgentEvent::MountsKnownUpdated {
                    ids: vec![0, 7, 8, 63]
                }),
                qualified
            );
            assert_eq!(state.mounts_known, qualified.then(|| vec![0, 7, 8, 63]));
            assert!(!state.apply_event(&AgentEvent::MountsKnownUpdated {
                ids: vec![0, 7, 8, 63]
            }));
            assert_eq!(
                state.apply_event(&AgentEvent::MountsKnownUpdated { ids: vec![2] }),
                qualified
            );
            assert_eq!(state.mounts_known, qualified.then(|| vec![2]));
        }
    }
}

#[test]
fn mount_catalog_is_actor_scoped_across_map_and_scene_lifetimes() {
    for from in [Stage::MapBootstrap, Stage::Zoning, Stage::InZone] {
        for to in [
            Stage::MapBootstrap,
            Stage::Zoning,
            Stage::InZone,
            Stage::Idle,
            Stage::Authenticating,
            Stage::LobbyHandshake,
            Stage::Disconnected,
        ] {
            let mut state = SessionState {
                char_id: Some(7),
                stage: from,
                mounts_known: Some(vec![0, 63]),
                weaponskills_known: vec![32],
                ..Default::default()
            };
            state.apply_event(&AgentEvent::StageChanged { stage: to });
            let retained = matches!(to, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
            assert_eq!(
                state.mounts_known,
                retained.then(|| vec![0, 63]),
                "{from:?} -> {to:?}"
            );
            assert_eq!(state.weaponskills_known, [32]);
        }
    }
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
    ] {
        let mut state = SessionState {
            stage,
            mounts_known: Some(vec![]),
            ..Default::default()
        };
        state.apply_event(&AgentEvent::StageChanged { stage });
        assert_eq!(state.mounts_known, None);
    }
    let mut state = SessionState {
        char_id: Some(7),
        stage: Stage::InZone,
        mounts_known: Some(vec![1]),
        ..Default::default()
    };
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 101,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(state.mounts_known, Some(vec![1]));
    state.apply_event(&AgentEvent::EntityRemoved { id: 7 });
    assert_eq!(state.mounts_known, Some(vec![1]));
    state.apply_event(&AgentEvent::Disconnected {
        reason: "fixture".into(),
    });
    assert_eq!(state.mounts_known, None);
}

#[test]
fn mount_catalog_connected_replay_preserves_actor_but_replacement_clears() {
    for (previous_account, account, character, preserve) in [
        (Some(1), 0, 7, true),
        (Some(1), 1, 7, true),
        (None, 1, 7, true),
        (Some(1), 2, 7, false),
        (Some(1), 0, 8, false),
        (Some(1), 1, 0, false),
    ] {
        let mut state = SessionState {
            char_id: Some(7),
            account_id: previous_account,
            stage: Stage::InZone,
            mounts_known: Some(vec![0, 63]),
            ..Default::default()
        };
        state.apply_event(&AgentEvent::Connected {
            account_id: account,
            char_id: character,
            character: "Self".into(),
            zone_id: 100,
        });
        assert_eq!(state.mounts_known, preserve.then(|| vec![0, 63]));
        if account == 0 && character == 7 {
            assert_eq!(state.account_id, previous_account);
        }
    }
}

#[test]
fn mount_catalog_is_not_manufactured_by_current_mount_or_legacy_json() {
    let mut state = SessionState {
        char_id: Some(7),
        stage: Stage::InZone,
        ..Default::default()
    };
    state.apply_event(&AgentEvent::CsMountArmed {
        status: ffxi_proto::decode::animation::CHOCOBO,
        mount_id: 1,
    });
    state.apply_event(&AgentEvent::SelfServerStatus {
        status: ffxi_proto::decode::animation::CHOCOBO,
        mount_id: 1,
    });
    assert_eq!(state.mounts_known, None);
    let mut json = serde_json::to_value(&state).unwrap();
    json.as_object_mut().unwrap().remove("mounts_known");
    let legacy: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.mounts_known, None);
    let event = AgentEvent::MountsKnownUpdated { ids: vec![0, 63] };
    let event: AgentEvent = serde_json::from_value(serde_json::to_value(event).unwrap()).unwrap();
    assert!(state.apply_event(&event));
    assert_eq!(state.mounts_known, Some(vec![0, 63]));
}

fn magic_receipt_state() -> SessionState {
    SessionState {
        char_id: Some(7),
        account_id: Some(1),
        zone_id: Some(100),
        stage: Stage::InZone,
        ..Default::default()
    }
}

#[test]
fn the_next_zone_in_replaces_the_login_form_word() {
    let mut state = magic_receipt_state();
    let form = |form_word| AgentEvent::SelfLoginFormReceived {
        char_id: 7,
        form_word,
    };
    assert!(state.apply_event(&form(31)));
    state.apply_event(&AgentEvent::Connected {
        account_id: 0,
        char_id: 7,
        character: "Self".into(),
        zone_id: 101,
    });
    assert_eq!(state.received_self_login_form, None);
    assert!(state.apply_event(&form(0)));
    assert_eq!(state.received_self_login_form, Some(0));
}

#[test]
fn magic_source_receipts_are_independent_qualified_and_zero_is_dirty_once() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
    ] {
        for bound in [None, Some(0), Some(7), Some(8)] {
            let mut state = SessionState {
                char_id: bound,
                stage,
                ..Default::default()
            };
            let qualified = bound == Some(7)
                && matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
            let form = AgentEvent::SelfLoginFormReceived {
                char_id: 7,
                form_word: 0,
            };
            assert_eq!(state.apply_event(&form), qualified);
            assert_eq!(state.received_self_login_form, qualified.then_some(0));
            assert_eq!(state.received_clistatus_main_job, None);
            assert!(!state.apply_event(&form));
            let job = AgentEvent::SelfCliStatusMainJobReceived {
                char_id: 7,
                main_job: 0,
            };
            assert_eq!(state.apply_event(&job), qualified);
            assert_eq!(state.received_clistatus_main_job, qualified.then_some(0));
            assert!(!state.apply_event(&job));
            assert_eq!(
                state.apply_event(&AgentEvent::SelfLoginFormReceived {
                    char_id: 7,
                    form_word: 0x8000
                }),
                qualified
            );
            assert_eq!(
                state.apply_event(&AgentEvent::SelfCliStatusMainJobReceived {
                    char_id: 7,
                    main_job: 23
                }),
                qualified
            );
            assert_eq!(state.received_self_login_form, qualified.then_some(0x8000));
            assert_eq!(state.received_clistatus_main_job, qualified.then_some(23));
        }
    }
    let mut state = magic_receipt_state();
    assert!(!state.apply_event(&AgentEvent::SelfLoginFormReceived {
        char_id: 0,
        form_word: 1
    }));
    assert!(
        !state.apply_event(&AgentEvent::SelfCliStatusMainJobReceived {
            char_id: 0,
            main_job: 23
        })
    );
}

#[test]
fn magic_receipt_lifecycle_is_current_zone_and_preserves_same_context_replays() {
    for (account, character, zone, preserve) in [
        (0, 7, 100, true),
        (1, 7, 100, true),
        (2, 7, 100, false),
        (0, 8, 100, false),
        (1, 0, 100, false),
        (0, 7, 101, false),
    ] {
        let mut state = magic_receipt_state();
        state.received_self_login_form = Some(0);
        state.received_clistatus_main_job = Some(1);
        state.apply_event(&AgentEvent::Connected {
            account_id: account,
            char_id: character,
            character: "Self".into(),
            zone_id: zone,
        });
        assert_eq!(
            (
                state.received_self_login_form,
                state.received_clistatus_main_job
            ),
            (preserve.then_some(0), preserve.then_some(1))
        );
    }
    let mut state = magic_receipt_state();
    state.account_id = None;
    state.received_self_login_form = Some(31);
    state.received_clistatus_main_job = Some(23);
    state.apply_event(&AgentEvent::Connected {
        account_id: 1,
        char_id: 7,
        character: "Self".into(),
        zone_id: 100,
    });
    assert_eq!(
        (
            state.received_self_login_form,
            state.received_clistatus_main_job
        ),
        (Some(31), Some(23))
    );
    for from in [Stage::MapBootstrap, Stage::Zoning, Stage::InZone] {
        for to in [
            Stage::Idle,
            Stage::Authenticating,
            Stage::LobbyHandshake,
            Stage::Disconnected,
            Stage::MapBootstrap,
            Stage::Zoning,
            Stage::InZone,
        ] {
            let mut state = magic_receipt_state();
            state.stage = from;
            state.received_self_login_form = Some(0);
            state.received_clistatus_main_job = Some(1);
            state.apply_event(&AgentEvent::StageChanged { stage: to });
            let preserve = to == Stage::InZone
                || (from == to && matches!(to, Stage::MapBootstrap | Stage::Zoning));
            assert_eq!(
                (
                    state.received_self_login_form,
                    state.received_clistatus_main_job
                ),
                (preserve.then_some(0), preserve.then_some(1)),
                "{from:?} -> {to:?}"
            );
        }
    }
    for event in [
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "fixture".into(),
        },
        AgentEvent::EntityRemoved { id: 7 },
    ] {
        let mut state = magic_receipt_state();
        state.received_self_login_form = Some(0);
        state.received_clistatus_main_job = Some(0);
        assert!(state.apply_event(&event));
        assert_eq!(
            (
                state.received_self_login_form,
                state.received_clistatus_main_job
            ),
            (None, None)
        );
    }
    let mut state = magic_receipt_state();
    state.received_self_login_form = Some(0);
    state.received_clistatus_main_job = Some(1);
    state.apply_event(&AgentEvent::EntityRemoved { id: 8 });
    assert_eq!(
        (
            state.received_self_login_form,
            state.received_clistatus_main_job
        ),
        (Some(0), Some(1))
    );
}

#[test]
fn magic_receipts_legacy_json_defaults_unknown_and_legacy_job_does_not_substitute() {
    let mut state = magic_receipt_state();
    state.apply_event(&AgentEvent::CharStatsUpdated {
        stats: CharStatsRaw::default(),
    });
    state.apply_event(&AgentEvent::JobInfoUpdated {
        info: JobInfoState {
            mjob_no: 23,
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
        },
    });
    assert_eq!(
        (
            state.received_self_login_form,
            state.received_clistatus_main_job
        ),
        (None, None)
    );
    let mut json = serde_json::to_value(&state).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("received_self_login_form");
    json.as_object_mut()
        .unwrap()
        .remove("received_clistatus_main_job");
    let state: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(
        (
            state.received_self_login_form,
            state.received_clistatus_main_job
        ),
        (None, None)
    );
}

#[test]
fn repeated_inactive_stage_clears_independent_mode_receipts_once() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
    ] {
        let mut state = magic_receipt_state();
        state.stage = stage;
        state.diagnostics.stage = Some(stage);
        state.received_self_login_form = Some(0);
        state.received_clistatus_main_job = Some(0);
        assert!(state.apply_event(&AgentEvent::StageChanged { stage }));
        assert_eq!(
            (
                state.received_self_login_form,
                state.received_clistatus_main_job
            ),
            (None, None)
        );
        assert!(!state.apply_event(&AgentEvent::StageChanged { stage }));
    }
}

#[test]
fn self_effect_receipt_requires_current_actor_stage_and_publishes_complete_empty_once() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::Disconnected,
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
    ] {
        for bound in [None, Some(0), Some(7), Some(8)] {
            let mut state = SessionState {
                char_id: bound,
                stage,
                ..Default::default()
            };
            let qualified = bound == Some(7)
                && matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
            let empty = AgentEvent::SelfStatusEffectsReceived {
                char_id: 7,
                effects: [None; 32],
            };
            assert_eq!(state.apply_event(&empty), qualified);
            assert_eq!(
                state.received_self_status_effects,
                qualified.then_some([None; 32])
            );
            assert!(!state.apply_event(&empty));
            let mut effects = [None; 32];
            effects[0] = Some(0);
            effects[4] = Some(511);
            effects[5] = Some(511);
            effects[31] = Some(1023);
            assert_eq!(
                state.apply_event(&AgentEvent::SelfStatusEffectsReceived {
                    char_id: 7,
                    effects
                }),
                qualified
            );
            assert_eq!(
                state.received_self_status_effects,
                qualified.then_some(effects)
            );
        }
    }
    let mut state = magic_receipt_state();
    assert!(!state.apply_event(&AgentEvent::SelfStatusEffectsReceived {
        char_id: 0,
        effects: [None; 32]
    }));
}

#[test]
fn self_effect_receipt_uses_conservative_context_lifetime_without_icon_or_mode_coupling() {
    for (account, character, zone, preserve) in [
        (0, 7, 100, true),
        (1, 7, 100, true),
        (2, 7, 100, false),
        (0, 8, 100, false),
        (1, 0, 100, false),
        (0, 7, 101, false),
    ] {
        let mut state = magic_receipt_state();
        state.received_self_status_effects = Some([None; 32]);
        state.apply_event(&AgentEvent::Connected {
            account_id: account,
            char_id: character,
            character: "Self".into(),
            zone_id: zone,
        });
        assert_eq!(
            state.received_self_status_effects,
            preserve.then_some([None; 32])
        );
    }
    for from in [
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
        Stage::Idle,
        Stage::Disconnected,
    ] {
        for to in [
            Stage::Idle,
            Stage::Authenticating,
            Stage::LobbyHandshake,
            Stage::Disconnected,
            Stage::MapBootstrap,
            Stage::Zoning,
            Stage::InZone,
        ] {
            let mut state = magic_receipt_state();
            state.stage = from;
            state.diagnostics.stage = Some(from);
            state.received_self_status_effects = Some([None; 32]);
            assert!(state.apply_event(&AgentEvent::StageChanged { stage: to }) || from == to);
            let preserve = to == Stage::InZone
                || (from == to && matches!(to, Stage::MapBootstrap | Stage::Zoning));
            assert_eq!(
                state.received_self_status_effects,
                preserve.then_some([None; 32]),
                "{from:?}->{to:?}"
            );
            if !preserve {
                assert!(!state.apply_event(&AgentEvent::StageChanged { stage: to }));
            }
        }
    }
    for event in [
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "fixture".into(),
        },
        AgentEvent::EntityRemoved { id: 7 },
    ] {
        let mut state = magic_receipt_state();
        state.received_self_status_effects = Some([None; 32]);
        assert!(state.apply_event(&event));
        assert_eq!(state.received_self_status_effects, None);
        assert_eq!(state.received_clistatus_main_job, None);
        assert_eq!(state.received_self_login_form, None);
    }
    let mut state = magic_receipt_state();
    let mut effects = [None; 32];
    effects[0] = Some(47);
    effects[31] = Some(583);
    state.received_self_status_effects = Some(effects);
    state.apply_event(&AgentEvent::EntityRemoved { id: 8 });
    state.apply_event(&AgentEvent::StatusTimerSlotsReceived {
        slots: vec![(229, 0)],
    });
    state.apply_event(&AgentEvent::SelfLoginFormReceived {
        char_id: 7,
        form_word: 31,
    });
    state.apply_event(&AgentEvent::SelfCliStatusMainJobReceived {
        char_id: 7,
        main_job: 23,
    });
    state.apply_event(&AgentEvent::CsMountArmed {
        status: ffxi_proto::decode::animation::MOUNT,
        mount_id: 3,
    });
    state.apply_event(&AgentEvent::TargetChanged { target_id: None });
    assert_eq!(state.received_self_status_effects, Some(effects));
    let mut json = serde_json::to_value(&state).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("received_self_status_effects");
    let legacy: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.received_self_status_effects, None);
}

fn effect_slots(ids: &[Option<u16>]) -> [Option<u16>; 32] {
    std::array::from_fn(|slot| ids.get(slot).copied().flatten())
}

/// The trial server sends 777 in 0x063 and 521 in 0x037; the reference ribbon
/// shows icon 521 without a timer.
#[test]
fn the_ribbon_takes_ids_from_the_effect_slots_and_timers_from_equal_slots() {
    const E: u32 = 1_800_000_000;
    let cases: [(&[Option<u16>], &[(u16, u32)], &[u16], &[u32]); 5] = [
        (&[Some(521)], &[(777, E)], &[521], &[0]),
        (&[Some(40)], &[(40, E)], &[40], &[E]),
        (
            &[Some(40), Some(512), Some(521)],
            &[(40, E), (768, E), (777, E)],
            &[40, 512, 521],
            &[E, 0, 0],
        ),
        (&[None, Some(40)], &[(40, E), (255, 0)], &[40], &[0]),
        (&[Some(511), Some(0)], &[], &[511], &[0]),
    ];
    for (effects, timers, icons, expiries) in cases {
        let received = AgentEvent::SelfStatusEffectsReceived {
            char_id: 7,
            effects: effect_slots(effects),
        };
        let timed = AgentEvent::StatusTimerSlotsReceived {
            slots: timers.to_vec(),
        };
        for order in [[&received, &timed], [&timed, &received]] {
            let mut state = magic_receipt_state();
            for event in order {
                state.apply_event(event);
            }
            assert_eq!(state.status_icons, icons);
            assert_eq!(state.status_icon_expiries, expiries);
        }
    }
}

#[test]
fn timer_slots_alone_show_no_icon() {
    let mut state = magic_receipt_state();
    state.received_self_status_effects = None;
    assert!(!state.apply_event(&AgentEvent::StatusTimerSlotsReceived {
        slots: vec![(40, 9)],
    }));
    assert!(state.status_icons.is_empty());
}

#[test]
fn genuine_effect_receipt_survives_legacy_mount_status_suppression() {
    let mut state = magic_receipt_state();
    state.cs_mount_armed = true;
    state.self_server_status = ffxi_proto::decode::animation::MOUNT;
    state.received_self_status_effects = None;
    state.apply_event(&AgentEvent::SelfStatusEffectsReceived {
        char_id: 7,
        effects: [None; 32],
    });
    state.apply_event(&AgentEvent::SelfServerStatus {
        status: 0,
        mount_id: 0,
    });
    assert_eq!(
        state.self_server_status,
        ffxi_proto::decode::animation::MOUNT
    );
    assert_eq!(state.received_self_status_effects, Some([None; 32]));
}

fn recast_update(epoch: u64, revision: u64) -> AgentEvent {
    AgentEvent::SpellRecastsUpdated {
        update: kuluu_snapshot::SpellRecastUpdate {
            actor_id: 7,
            epoch,
            revision,
            projection: Some(kuluu_snapshot::SpellRecastSnapshot {
                actor_id: 7,
                zone_id: 100,
                epoch,
                revision,
                source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
                entries: vec![kuluu_snapshot::SpellRecastEntry {
                    spell_id: 1,
                    state: kuluu_snapshot::SpellRecastState::Received {
                        next_seconds: 5,
                        basis: kuluu_snapshot::SpellRecastBasis::ReceivedDuration,
                    },
                }],
            }),
        },
    }
}

#[test]
fn recast_projection_is_versioned_qualified_and_directly_adapted() {
    let mut state = SessionState {
        char_id: Some(7),
        zone_id: Some(100),
        stage: Stage::InZone,
        ..Default::default()
    };
    assert!(state.apply_event(&recast_update(10, 1)));
    assert!(!state.apply_event(&recast_update(10, 1)));
    assert!(!state.apply_event(&recast_update(9, 99)));
    let expected = state.spell_recasts.clone();
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).spell_recasts,
        expected
    );
    for mismatch in 0..5 {
        let AgentEvent::SpellRecastsUpdated { mut update } = recast_update(10, 2) else {
            unreachable!()
        };
        match mismatch {
            0 => update.actor_id = 8,
            1 => update.projection.as_mut().unwrap().actor_id = 8,
            2 => update.projection.as_mut().unwrap().zone_id = 101,
            3 => update.projection.as_mut().unwrap().epoch = 11,
            _ => update.projection.as_mut().unwrap().revision = 3,
        }
        assert!(!state.apply_event(&AgentEvent::SpellRecastsUpdated { update }));
        assert_eq!(state.spell_recasts, expected);
    }
    assert!(state.apply_event(&recast_update(10, 2)));
    let mut json = serde_json::to_value(SessionState::default()).unwrap();
    json.as_object_mut().unwrap().remove("spell_recasts");
    assert!(serde_json::from_value::<SessionState>(json)
        .unwrap()
        .spell_recasts
        .is_none());
}

#[test]
fn recast_context_loss_keeps_stale_epoch_rejected_and_snapshot_replay_preserves() {
    let seed = SessionState {
        account_id: Some(1003),
        char_id: Some(7),
        zone_id: Some(100),
        stage: Stage::InZone,
        ..Default::default()
    };
    let mut live = seed.clone();
    live.apply_event(&recast_update(10, 1));
    for event in [
        AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 100,
        },
        AgentEvent::StageChanged {
            stage: Stage::InZone,
        },
        AgentEvent::EntityRemoved { id: 8 },
    ] {
        live.apply_event(&event);
        assert!(live.spell_recasts.is_some());
    }
    for event in [
        AgentEvent::EntityRemoved { id: 7 },
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 100,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::StageChanged {
            stage: Stage::Zoning,
        },
        AgentEvent::StageChanged {
            stage: Stage::MapBootstrap,
        },
        AgentEvent::StageChanged { stage: Stage::Idle },
        AgentEvent::StageChanged {
            stage: Stage::Authenticating,
        },
        AgentEvent::StageChanged {
            stage: Stage::LobbyHandshake,
        },
        AgentEvent::StageChanged {
            stage: Stage::Disconnected,
        },
        AgentEvent::Disconnected {
            reason: "test".into(),
        },
        AgentEvent::Connected {
            account_id: 1004,
            char_id: 7,
            character: "Self".into(),
            zone_id: 100,
        },
        AgentEvent::Connected {
            account_id: 0,
            char_id: 8,
            character: "Other".into(),
            zone_id: 100,
        },
    ] {
        let mut state = live.clone();
        state.apply_event(&event);
        assert!(state.spell_recasts.is_none(), "{event:?}");
        state.char_id = Some(7);
        state.zone_id = Some(100);
        state.stage = Stage::InZone;
        assert!(!state.apply_event(&recast_update(10, 999)));
        assert!(state.apply_event(&recast_update(11, 1)));
    }
}

fn admission_jobs() -> kuluu_snapshot::CliStatusJobContext {
    kuluu_snapshot::CliStatusJobContext {
        main_job: 3,
        main_level: 255,
        sub_job: 23,
        sub_level: 0,
    }
}

fn admission_receipt_events(char_id: u32) -> [AgentEvent; 3] {
    [
        AgentEvent::SelfCliStatusJobsReceived {
            char_id,
            jobs: admission_jobs(),
        },
        AgentEvent::SelfAbilityRecastsReceived { char_id },
        AgentEvent::SelfJobSupplementReceived {
            char_id,
            operands: [65535; 24],
        },
    ]
}

fn assert_admission_receipts(state: &SessionState, present: bool) {
    assert_eq!(
        state.received_clistatus_jobs,
        present.then_some(admission_jobs())
    );
    assert_eq!(state.ability_recasts_received, present);
    assert_eq!(
        state.received_miscdata_job_operands,
        present.then_some([65535; 24])
    );
}

#[test]
fn admission_receipts_require_current_nonzero_actor_and_active_map_stage() {
    for stage in [
        Stage::Idle,
        Stage::Authenticating,
        Stage::LobbyHandshake,
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
        Stage::Disconnected,
    ] {
        for current in [None, Some(0), Some(7), Some(8)] {
            for recipient in [0, 7, 8] {
                let mut state = SessionState {
                    char_id: current,
                    stage,
                    ..Default::default()
                };
                let qualifies = recipient != 0
                    && current == Some(recipient)
                    && matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone);
                for event in admission_receipt_events(recipient) {
                    assert_eq!(state.apply_event(&event), qualifies);
                    assert!(!state.apply_event(&event));
                }
                assert_admission_receipts(&state, qualifies);
            }
        }
    }
}

#[test]
fn tuple_and_compatible_main_byte_are_atomic_and_legacy_events_never_invent_levels() {
    let mut state = magic_receipt_state();
    let legacy = |main_job| AgentEvent::SelfCliStatusMainJobReceived {
        char_id: 7,
        main_job,
    };
    assert!(state.apply_event(&legacy(3)));
    assert_eq!(state.received_clistatus_jobs, None);
    let mut jobs = admission_jobs();
    assert!(state.apply_event(&AgentEvent::SelfCliStatusJobsReceived { char_id: 7, jobs }));
    assert_eq!(state.received_clistatus_main_job, Some(jobs.main_job));
    assert_eq!(state.received_clistatus_jobs, Some(jobs));
    assert!(!state.apply_event(&legacy(jobs.main_job)));
    for (main_level, sub_job, sub_level) in [(0, 23, 0), (0, 255, 0), (0, 255, 255)] {
        jobs.main_level = main_level;
        jobs.sub_job = sub_job;
        jobs.sub_level = sub_level;
        assert!(state.apply_event(&AgentEvent::SelfCliStatusJobsReceived { char_id: 7, jobs }));
        assert_eq!(state.received_clistatus_jobs, Some(jobs));
        assert_eq!(state.received_clistatus_main_job, Some(jobs.main_job));
        assert!(!state.apply_event(&legacy(jobs.main_job)));
    }
    assert!(state.apply_event(&legacy(255)));
    assert_eq!(state.received_clistatus_jobs, None);
    assert_eq!(state.received_clistatus_main_job, Some(255));
    assert!(!state.apply_event(&legacy(255)));
}

#[test]
fn admission_receipts_follow_conservative_context_resets_and_replay_retention() {
    for (account, actor, zone, preserve) in [
        (0, 7, 100, true),
        (1, 7, 100, true),
        (2, 7, 100, false),
        (0, 8, 100, false),
        (1, 0, 100, false),
        (0, 7, 101, false),
    ] {
        let mut state = magic_receipt_state();
        for event in admission_receipt_events(7) {
            state.apply_event(&event);
        }
        state.apply_event(&AgentEvent::Connected {
            account_id: account,
            char_id: actor,
            character: "Self".into(),
            zone_id: zone,
        });
        assert_admission_receipts(&state, preserve);
    }
    for from in [
        Stage::MapBootstrap,
        Stage::Zoning,
        Stage::InZone,
        Stage::Idle,
        Stage::Disconnected,
    ] {
        for to in [
            Stage::Idle,
            Stage::Authenticating,
            Stage::LobbyHandshake,
            Stage::Disconnected,
            Stage::MapBootstrap,
            Stage::Zoning,
            Stage::InZone,
        ] {
            let mut state = magic_receipt_state();
            for event in admission_receipt_events(7) {
                state.apply_event(&event);
            }
            state.stage = from;
            state.diagnostics.stage = Some(from);
            state.apply_event(&AgentEvent::StageChanged { stage: to });
            let preserve = to == Stage::InZone
                || (from == to && matches!(to, Stage::MapBootstrap | Stage::Zoning));
            assert_admission_receipts(&state, preserve);
        }
    }
    for event in [
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 101,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "fixture".into(),
        },
        AgentEvent::EntityRemoved { id: 7 },
    ] {
        let mut state = magic_receipt_state();
        for event in admission_receipt_events(7) {
            state.apply_event(&event);
        }
        assert!(state.apply_event(&event));
        assert_admission_receipts(&state, false);
    }
}

#[test]
fn legacy_vectors_and_other_receipts_do_not_populate_or_clear_admission_sources() {
    for present in [false, true] {
        let mut state = magic_receipt_state();
        if present {
            for event in admission_receipt_events(7) {
                state.apply_event(&event);
            }
        }
        for event in [
            AgentEvent::JobInfoUpdated {
                info: JobInfoState {
                    mjob_no: 23,
                    sjob_no: 3,
                    unlocked: u32::MAX,
                    sub_job_unlocked: true,
                    job_levels: [255; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
                    equip_lock_slots: 0,
                    mastery_rank: 0,
                    can_thumbs_up_mentor: 0,
                    mentor_rank: 0,
                    job_mastery_flags: 0,
                    job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
                },
            },
            AgentEvent::PartyMemberUpdated {
                member: party_member(7, "Self", 100),
            },
            AgentEvent::CommandDataUpdated {
                weapon_skills: vec![1],
                job_abilities: vec![2],
                pet_abilities: vec![3],
                traits: Some(vec![4]),
            },
            AgentEvent::AbilityRecastsUpdated {
                recasts: vec![(1, 999)],
                charge_adjustments: vec![(1, -1)],
            },
            AgentEvent::AbilityRecastsUpdated {
                recasts: vec![],
                charge_adjustments: vec![],
            },
            AgentEvent::StatusTimerSlotsReceived {
                slots: vec![(47, 0)],
            },
            AgentEvent::SelfServerStatus {
                status: 1,
                mount_id: 0,
            },
            AgentEvent::SelfStatusEffectsReceived {
                char_id: 7,
                effects: [None; 32],
            },
            AgentEvent::EntityRemoved { id: 8 },
        ] {
            state.apply_event(&event);
            assert_admission_receipts(&state, present);
        }
        assert!(state.command_data_received);
    }
}

#[test]
fn admission_state_json_defaults_do_not_derive_tuple_levels_from_legacy_main() {
    let mut state = magic_receipt_state();
    state.received_clistatus_main_job = Some(3);
    for event in admission_receipt_events(7) {
        state.apply_event(&event);
    }
    let mut json = serde_json::to_value(&state).unwrap();
    for key in [
        "received_clistatus_jobs",
        "ability_recasts_received",
        "received_miscdata_job_operands",
    ] {
        json.as_object_mut().unwrap().remove(key);
    }
    let legacy: SessionState = serde_json::from_value(json).unwrap();
    assert_eq!(legacy.received_clistatus_main_job, Some(3));
    assert_admission_receipts(&legacy, false);
    for event in admission_receipt_events(7) {
        let decoded: AgentEvent =
            serde_json::from_value(serde_json::to_value(&event).unwrap()).unwrap();
        let mut state = magic_receipt_state();
        assert!(state.apply_event(&decoded));
    }
}

#[test]
fn admission_zero_tuple_and_words_are_present_receipts() {
    let mut state = magic_receipt_state();
    let jobs = kuluu_snapshot::CliStatusJobContext {
        main_job: 0,
        main_level: 0,
        sub_job: 0,
        sub_level: 0,
    };
    for event in [
        AgentEvent::SelfCliStatusJobsReceived { char_id: 7, jobs },
        AgentEvent::SelfJobSupplementReceived {
            char_id: 7,
            operands: [0; 24],
        },
        AgentEvent::SelfAbilityRecastsReceived { char_id: 7 },
    ] {
        assert!(state.apply_event(&event));
        assert!(!state.apply_event(&event));
    }
    assert_eq!(state.received_clistatus_jobs, Some(jobs));
    assert_eq!(state.received_clistatus_main_job, Some(0));
    assert_eq!(state.received_miscdata_job_operands, Some([0; 24]));
    assert!(state.ability_recasts_received);
}

#[test]
fn self_chat_receipt_wire_tag_and_received_zero_survive_serialization() {
    let event = AgentEvent::SelfChatSource {
        self_id: 7,
        epoch: 9,
        update: crate::chat_sources::ChatReceiptUpdate::Bypass(0),
    };
    let value = serde_json::to_value(&event).unwrap();
    assert_eq!(value["type"], "self_chat_source");
    assert_eq!(value["self_id"], 7);
    assert_eq!(value["epoch"], 9);
    assert_eq!(value["update"], serde_json::json!({"Bypass": 0}));
    let decoded: AgentEvent = serde_json::from_value(value).unwrap();
    assert!(matches!(
        decoded,
        AgentEvent::SelfChatSource {
            self_id: 7,
            epoch: 9,
            update: crate::chat_sources::ChatReceiptUpdate::Bypass(0),
        }
    ));
}

#[test]
fn blue_receipt_event_and_snapshot_keep_atomic_sources_separate() {
    use kuluu_snapshot::{
        BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
    };
    let source = SelfBlueMagicSources {
        self_id: 7,
        zone_id: 231,
        epoch: 900,
        revision: 2,
        jobs: Some(CurrentJobPair {
            main: 16,
            sub: 1,
            origin: CurrentJobOrigin::Login,
        }),
        tables: [
            BlueMagicTableSource::ReceivedBlue {
                selected: [255; 20],
                opaque_prefix: Some([0xa5, 0x5a]),
            },
            BlueMagicTableSource::Unknown,
        ],
    };
    let event = AgentEvent::SelfBlueMagicSource {
        zone_id: 231,
        source: Box::new(source),
    };
    let value = serde_json::to_value(&event).unwrap();
    assert_eq!(value["type"], "self_blue_magic_source");
    let decoded: AgentEvent = serde_json::from_value(value).unwrap();
    let mut state = SessionState {
        char_id: Some(7),
        zone_id: Some(231),
        zone_generation: 5,
        stage: Stage::Zoning,
        ..Default::default()
    };
    state.apply_event(&AgentEvent::BlueMagicContextStarted {
        context: 900,
        self_id: 7,
    });
    assert!(state.apply_event(&decoded));
    assert!(!state.apply_event(&decoded));
    let snapshot = crate::wire_translate::state_to_snapshot(&state);
    assert_eq!(
        snapshot.self_blue_magic_sources,
        state.self_blue_magic_sources
    );
    let source = snapshot.self_blue_magic_sources.unwrap();
    assert_eq!(source.zone_id, 231);
    assert_eq!(source.selected_index(0, 19), Some(255));
    assert!(snapshot.self_chat_sources.is_none());
    assert!(snapshot.received_clistatus_jobs.is_none());
    assert!(!snapshot.ability_recasts_received);
}

/// A toggle follows the word the server last reported, as the reference's
/// bare `/anon` and `/mentor` did (docs/social-status-observations.json).
#[test]
fn a_flag_toggle_raises_a_lowered_flag_and_lowers_a_raised_one() {
    let flag = ConfigFlag::Anonymous;
    assert!(FlagChange::Toggle.raises(flag, 0));
    assert!(FlagChange::Toggle.raises(flag, ConfigFlag::Away.bits()));
    assert!(!FlagChange::Toggle.raises(flag, flag.bits() | ConfigFlag::Away.bits()));
    assert!(FlagChange::Raise.raises(flag, flag.bits()));
    assert!(!FlagChange::Lower.raises(flag, 0));
}

#[test]
fn initialized_npc_appearance_survives_partial_updates_and_wire_projection() {
    use ffxi_proto::decode::LookData;
    let mut state = SessionState::default();
    for look in [
        Some(LookData::InitializedAppearance { modelid: 1977 }),
        None,
        Some(LookData::InitializedAppearance { modelid: 1978 }),
        Some(LookData::Appearance { modelid: 1978 }),
        Some(LookData::Standard { modelid: 1978 }),
    ] {
        let previous = state.entities.first().and_then(|e| e.look);
        let mut entity = make_test_entity(42, Some("Pet"), EntityKind::Pet);
        entity.look = look;
        state.apply_event(&AgentEvent::EntityUpserted {
            entity,
            pos_present: true,
        });
        let expected = look.or(previous).unwrap();
        assert_eq!(state.entities[0].look, Some(expected));
        assert_eq!(
            crate::wire_translate::state_to_snapshot(&state).entities[0].look,
            Some(crate::wire_translate::look_to_wire(expected))
        );
    }
}

#[test]
fn player_pet_update_replaces_only_that_players_relationship() {
    let mut state = SessionState::default();
    let update = |owner, pet| AgentEvent::EntityPetSet {
        owner_act_index: owner,
        pet_act_index: pet,
    };
    assert!(state.apply_event(&update(1026, Some(63))));
    assert!(!state.apply_event(&update(1026, Some(63))));
    assert!(state.apply_event(&update(1027, Some(64))));
    assert!(state.apply_event(&update(1026, Some(1809))));
    assert_eq!(
        state.entity_masters,
        std::collections::BTreeMap::from([(64, 1027), (1809, 1026)])
    );
    assert!(state.apply_event(&update(1026, None)));
    assert_eq!(
        state.entity_masters,
        std::collections::BTreeMap::from([(64, 1027)])
    );
    assert!(!state.apply_event(&update(1026, None)));
}

#[test]
fn removed_pet_owner_index_cannot_name_a_replacement_player() {
    let mut state = SessionState::default();
    let mut owner = make_test_entity(16, Some("Surveyfoun"), EntityKind::Pc);
    owner.act_index = 1026;
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: owner,
        pos_present: true,
    });
    state.apply_event(&AgentEvent::EntityPetSet {
        owner_act_index: 1026,
        pet_act_index: Some(63),
    });
    state.apply_event(&AgentEvent::EntityPetSet {
        owner_act_index: 1027,
        pet_act_index: Some(64),
    });
    assert!(state.apply_event(&AgentEvent::EntityRemoved { id: 16 }));
    let mut replacement = make_test_entity(17, Some("Replacement"), EntityKind::Pc);
    replacement.act_index = 1026;
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: replacement,
        pos_present: true,
    });
    assert_eq!(
        state.entity_masters,
        std::collections::BTreeMap::from([(64, 1027)])
    );
}

#[test]
fn player_pet_relationships_end_at_zone_and_disconnect_boundaries() {
    for boundary in [
        AgentEvent::ZoneChanged {
            from: Some(100),
            to: 230,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: "trial".into(),
        },
    ] {
        let mut state = SessionState::default();
        state.apply_event(&AgentEvent::EntityPetSet {
            owner_act_index: 1026,
            pet_act_index: Some(1809),
        });
        state.apply_event(&boundary);
        assert!(crate::wire_translate::state_to_snapshot(&state)
            .entity_masters
            .is_empty());
    }
}

#[test]
fn conquest_receipts_preserve_unknown_and_clear_on_disconnect() {
    use kuluu_snapshot::{ConquestControl, ConquestData};
    let mut state = SessionState::default();
    let mut controls = [ConquestControl::Neutral; 19];
    controls[0] = ConquestControl::Unknown(7);
    let data = ConquestData {
        besieged: None,
        ranks: [1, 2, 3],
        controls,
        influence: [0; 19],
        current_shares: [0; 4],
        points: 0,
        tally_days: 146,
    };
    let event = AgentEvent::ConquestUpdated { data };
    assert!(state.conquest_world.is_none());
    assert!(state.conquest_points.is_none());
    assert!(state.apply_event(&event));
    let snapshot = crate::wire_translate::state_to_snapshot(&state);
    let world = snapshot.conquest_world.unwrap();
    let points = snapshot.conquest_points.unwrap();
    assert_eq!(world.controls[0], ConquestControl::Unknown(7));
    assert_eq!(world.tally_days, 146);
    assert_eq!(points.value, 0);
    assert_eq!(world.receipt, points.receipt);
    assert!(state.apply_event(&event));
    assert_ne!(
        state.conquest_world.as_ref().unwrap().receipt,
        world.receipt
    );
    // Each arrival clears the data, also one into the current zone.
    for _ in 0..2 {
        assert!(state.apply_event(&event));
        state.apply_event(&AgentEvent::ZoneChanged {
            from: None,
            to: 100,
            myroom: None,
            mog_zone_flag: false,
        });
        assert_eq!(state.zone_id, Some(100));
        assert!(state.conquest_world.is_none());
        assert!(state.conquest_points.is_none());
    }
    assert!(state.apply_event(&event));
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into()
    }));
    assert!(state.conquest_world.is_none());
    assert!(state.conquest_points.is_none());
}

/// The Member List contract: 0x0E1 marks the query pending, the search
/// answer or its failure replaces it, and a zero party id has no rows.
#[test]
fn party_member_list_follows_the_party_id_and_search_answer() {
    let mut s = SessionState::default();
    assert_eq!(s.party_member_list, PartyMemberList::Idle);
    assert!(s.apply_event(&AgentEvent::PartyGroupId { group_id: 15 }));
    assert_eq!(
        s.party_member_list,
        PartyMemberList::Pending { group_id: 15 }
    );
    let members = vec![ffxi_proto::search::SearchPlayer {
        name: "Surveyfoun".into(),
        id: Some(16),
        ..Default::default()
    }];
    assert!(s.apply_event(&AgentEvent::PartyMemberListResults {
        group_id: 15,
        members: members.clone(),
    }));
    assert_eq!(
        s.party_member_list,
        PartyMemberList::Rows {
            group_id: 15,
            members
        }
    );
    assert!(s.apply_event(&AgentEvent::PartyMemberListUnavailable { group_id: 15 }));
    assert_eq!(
        s.party_member_list,
        PartyMemberList::Unavailable { group_id: 15 }
    );
    assert!(s.apply_event(&AgentEvent::PartyGroupId { group_id: 0 }));
    assert_eq!(
        s.party_member_list,
        PartyMemberList::Rows {
            group_id: 0,
            members: Vec::new()
        }
    );
}

/// A new Member List request drops the rows of the last one, and the snapshot
/// carries the answer with each row's anonymity and leader flag.
#[test]
fn party_member_list_snapshot_projects_rows_and_resets_on_request() {
    use ffxi_proto::search::{player_flag, MainSub, SearchPlayer};
    let mut s = SessionState::default();
    let members = vec![
        SearchPlayer {
            name: "Anon".into(),
            flags1: player_flag::IN_PARTY | player_flag::ANONYMOUS,
            ..Default::default()
        },
        SearchPlayer {
            name: "Shown".into(),
            nation: Some(0),
            jobs: Some(MainSub { main: 19, sub: 4 }),
            levels: Some(MainSub { main: 99, sub: 49 }),
            race: Some(1),
            rank: Some(1),
            flags1: player_flag::IN_PARTY | player_flag::PARTY_LEADER,
            ..Default::default()
        },
    ];
    s.apply_event(&AgentEvent::PartyGroupId { group_id: 15 });
    s.apply_event(&AgentEvent::PartyMemberListResults {
        group_id: 15,
        members,
    });
    let snap = crate::wire_translate::state_to_snapshot(&s);
    assert_eq!(
        snap.party_member_list.state,
        kuluu_snapshot::PartyMemberListState::Rows
    );
    let rows = &snap.party_member_list.rows;
    assert!(rows[0].anonymous && !rows[0].leader && rows[0].jobs.is_none());
    assert!(!rows[1].anonymous && rows[1].leader);
    assert_eq!(rows[1].jobs, Some((19, 4)));
    assert_eq!(rows[1].levels, Some((99, 49)));

    assert!(s.apply_event(&AgentEvent::PartyMemberListRequested));
    let snap = crate::wire_translate::state_to_snapshot(&s);
    assert_eq!(snap.party_member_list, Default::default());
}

/// The Link List rows carry the two party bits that colour a member's name.
#[test]
fn linkshell_roster_snapshot_carries_each_members_party_state() {
    use ffxi_proto::search::{player_flag, SearchPlayer};
    let member = |flags1| SearchPlayer {
        flags1,
        ..Default::default()
    };
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::LinkshellRosterRequested {
        shell_id: 9,
        request: 1,
    });
    s.apply_event(&AgentEvent::LinkshellRosterResults {
        shell_id: 9,
        request: 1,
        members: vec![
            member(0),
            member(player_flag::IN_PARTY),
            member(player_flag::IN_PARTY | player_flag::PARTY_LEADER),
        ],
    });
    let rows = crate::wire_translate::state_to_snapshot(&s)
        .linkshell_roster
        .rows;
    let standing: Vec<_> = rows
        .iter()
        .map(|row| (row.in_party, row.party_leader))
        .collect();
    assert_eq!(standing, [(false, false), (true, false), (true, true)]);
}

/// The zone-in packet's visited set reaches the snapshot, and surviving a
/// zone change is what lets the Search area list count regions after one.
#[test]
fn visited_zones_reach_the_snapshot_and_survive_a_zone_change() {
    let mut s = SessionState::default();
    let mut bits = vec![0u8; 38];
    bits[28] = 0b0000_0111;
    assert!(s.apply_event(&AgentEvent::ZonesVisitedReceived { bits: bits.clone() }));
    assert!(
        !s.apply_event(&AgentEvent::ZonesVisitedReceived { bits: bits.clone() }),
        "an unchanged set is no news"
    );
    assert!(s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(107),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    }));
    let snapshot = crate::wire_translate::state_to_snapshot(&s);
    assert!(snapshot.zone_visited(224) && snapshot.zone_visited(226));
    assert!(!snapshot.zone_visited(227));
    assert_eq!(snapshot.zones_visited, bits);
}

/// Only the pending revision's answer lands; the snapshot carries the
/// server's count and the rows. A zone change drops the answer.
#[test]
fn player_search_accepts_only_the_pending_revision_and_ends_with_the_zone() {
    use ffxi_proto::search::{player_flag, MainSub, SearchPlayer};
    use kuluu_snapshot::{PlayerSearchScope, PlayerSearchState};
    let mut s = SessionState::default();
    let players = vec![
        SearchPlayer {
            name: "Surveynat".into(),
            zone: Some(107),
            flags1: player_flag::ANONYMOUS,
            ..Default::default()
        },
        SearchPlayer {
            name: "Surveyfivn".into(),
            zone: Some(248),
            jobs: Some(MainSub { main: 20, sub: 3 }),
            levels: Some(MainSub { main: 99, sub: 49 }),
            race: Some(1),
            nation: Some(0),
            rank: Some(1),
            ..Default::default()
        },
    ];
    let answer = |revision, scope| AgentEvent::PlayerSearchResults {
        revision,
        scope,
        total: 2,
        players: players.clone(),
    };
    let area = PlayerSearchScope::CurrentArea;
    assert!(!s.apply_event(&answer(1, area)), "no query is pending");
    assert!(s.apply_event(&AgentEvent::PlayerSearchRequested {
        revision: 2,
        scope: area
    }));
    assert!(!s.apply_event(&answer(1, area)), "an older revision");
    assert!(
        !s.apply_event(&answer(2, PlayerSearchScope::World)),
        "another scope"
    );
    assert!(s.apply_event(&answer(2, area)));
    let snap = crate::wire_translate::state_to_snapshot(&s).player_search;
    assert_eq!(
        (snap.state, snap.revision, snap.total),
        (PlayerSearchState::Rows, 2, 2)
    );
    assert!(snap.rows[0].anonymous && snap.rows[0].jobs.is_none());
    assert_eq!(snap.rows[1].jobs, Some((20, 3)));
    assert_eq!(snap.rows[1].nation_rank, Some(1));

    assert!(s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(107),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    }));
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&s).player_search,
        Default::default()
    );

    assert!(s.apply_event(&AgentEvent::PlayerSearchRequested {
        revision: 3,
        scope: area
    }));
    assert!(s.apply_event(&AgentEvent::PlayerSearchUnavailable {
        revision: 3,
        scope: area
    }));
    let snap = crate::wire_translate::state_to_snapshot(&s).player_search;
    assert_eq!(snap.state, PlayerSearchState::Unavailable);
    assert!(snap.rows.is_empty());
}

/// Only the pending request's answer lands. A late answer for a replaced
/// request or another shell changes nothing, and the snapshot carries the
/// rows with their identity, zone and anonymity.
#[test]
fn linkshell_roster_accepts_only_the_pending_request() {
    use ffxi_proto::search::{player_flag, MainSub, SearchPlayer};
    let mut s = SessionState::default();
    let members = vec![
        SearchPlayer {
            name: "Anon".into(),
            id: Some(9),
            zone: Some(246),
            flags1: player_flag::ANONYMOUS,
            ..Default::default()
        },
        SearchPlayer {
            name: "Shown".into(),
            id: Some(11),
            zone: Some(230),
            nation: Some(0),
            jobs: Some(MainSub { main: 3, sub: 3 }),
            levels: Some(MainSub { main: 99, sub: 49 }),
            race: Some(1),
            rank: Some(1),
            ..Default::default()
        },
    ];
    let answer = |shell_id, request| AgentEvent::LinkshellRosterResults {
        shell_id,
        request,
        members: members.clone(),
    };
    assert!(!s.apply_event(&answer(5, 1)), "no request is pending");
    assert!(s.apply_event(&AgentEvent::LinkshellRosterRequested {
        shell_id: 5,
        request: 2
    }));
    assert!(!s.apply_event(&answer(5, 1)), "an older request");
    assert!(!s.apply_event(&answer(6, 2)), "another shell");
    assert!(s.apply_event(&answer(5, 2)));
    let snap = crate::wire_translate::state_to_snapshot(&s).linkshell_roster;
    assert_eq!((snap.shell_id, snap.request), (5, 2));
    assert_eq!(snap.state, kuluu_snapshot::LinkshellRosterState::Rows);
    assert!(snap.rows[0].anonymous && snap.rows[0].jobs.is_none());
    assert_eq!(snap.rows[0].zone, Some(246));
    assert_eq!(snap.rows[1].id, Some(11));
    assert_eq!(snap.rows[1].jobs, Some((3, 3)));
    assert_eq!(snap.rows[1].nation_rank, Some(1));
    assert!(!s.apply_event(&answer(5, 2)), "the answer already landed");

    assert!(s.apply_event(&AgentEvent::LinkshellRosterRequested {
        shell_id: 5,
        request: 3
    }));
    assert!(s.apply_event(&AgentEvent::LinkshellRosterUnavailable {
        shell_id: 5,
        request: 3
    }));
    let snap = crate::wire_translate::state_to_snapshot(&s).linkshell_roster;
    assert_eq!(
        snap.state,
        kuluu_snapshot::LinkshellRosterState::Unavailable
    );
    assert!(snap.rows.is_empty());
}

fn augment_slot(index: u8, item_no: u16, quantity: u32) -> InventoryUpdate {
    InventoryUpdate::SlotChanged {
        slot: ItemSlot {
            index,
            item_no,
            quantity,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            price: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
        },
    }
}

fn apply_inventory(state: &mut SessionState, update: InventoryUpdate) {
    state.apply_event(&AgentEvent::InventoryUpdated {
        container: 0,
        update,
    });
}

fn augments_changed(index: u8, item_no: u16, words: Option<[u16; 5]>) -> InventoryUpdate {
    InventoryUpdate::EquipmentDetailChanged {
        index,
        item_no,
        words,
        escutcheon: None,
        augment_header: None,
        help_line: None,
        signature: None,
    }
}

#[test]
fn escutcheon_progress_refreshes_and_only_survives_the_same_occupied_slot() {
    let mut state = SessionState::default();
    let item = 26423;
    for (hundredths, penalty) in [(8333, 5), (8666, 4)] {
        let progress = kuluu_snapshot::EscutcheonProgress {
            hundredths,
            penalty,
            objective: 2,
        };
        apply_inventory(&mut state, augment_slot(5, item, 1));
        apply_inventory(
            &mut state,
            InventoryUpdate::EquipmentDetailChanged {
                index: 5,
                item_no: item,
                words: None,
                escutcheon: Some(progress),
                augment_header: None,
                help_line: None,
                signature: None,
            },
        );
        apply_inventory(&mut state, augment_slot(5, item, 1));
        let snapshot = crate::wire_translate::state_to_snapshot(&state);
        assert_eq!(snapshot.item_escutcheons.len(), 1);
        assert_eq!(snapshot.item_escutcheons[0].progress, progress);
        assert!(snapshot.item_augments.is_empty());
    }
    apply_inventory(&mut state, augment_slot(5, 12289, 1));
    assert!(state.item_escutcheons.is_empty());
}

#[test]
fn a_signature_follows_its_instance_until_the_slot_empties() {
    let mut state = SessionState::default();
    let names = kuluu_snapshot::ItemSignatureNames {
        name: Some("Shadecrafter".into()),
        furnishing_name: None,
    };
    apply_inventory(&mut state, augment_slot(5, 12289, 1));
    apply_inventory(
        &mut state,
        InventoryUpdate::EquipmentDetailChanged {
            index: 5,
            item_no: 12289,
            words: None,
            escutcheon: None,
            augment_header: None,
            help_line: None,
            signature: Some(names.clone()),
        },
    );
    // ITEM_LIST carries no extdata: the same item keeps its signature.
    apply_inventory(&mut state, augment_slot(5, 12289, 1));
    let published = crate::wire_translate::state_to_snapshot(&state).item_signatures;
    assert_eq!(published.len(), 1);
    assert_eq!((published[0].slot, published[0].item), (5, 12289));
    assert_eq!(published[0].names, names);
    apply_inventory(&mut state, augment_slot(5, 12289, 0));
    assert!(state.item_signatures.is_empty());
}

#[test]
fn augments_follow_their_instance_through_item_list_replacement_and_removal() {
    const CAP: u16 = 12448;
    let words = [(10 << 11) | 1, (15 << 11) | 9, (3 << 11) | 23, 0, 0];
    let mut state = SessionState::default();
    apply_inventory(&mut state, augment_slot(5, CAP, 1));
    apply_inventory(&mut state, augments_changed(5, CAP, Some(words)));
    let published = crate::wire_translate::state_to_snapshot(&state).item_augments;
    assert_eq!(published.len(), 1);
    assert_eq!((published[0].slot, published[0].item), (5, CAP));
    assert_eq!(published[0].words, words);

    // ITEM_LIST carries no extdata: the same item keeps its augments.
    apply_inventory(&mut state, augment_slot(5, CAP, 1));
    assert_eq!(state.item_augments.len(), 1, "same item, no extdata");

    // An authoritative plain ITEM_ATTR for the same item clears them.
    apply_inventory(&mut state, augments_changed(5, CAP, None));
    assert!(state.item_augments.is_empty(), "plain extdata");

    apply_inventory(&mut state, augments_changed(5, CAP, Some(words)));
    apply_inventory(&mut state, augment_slot(5, 12449, 1));
    assert!(state.item_augments.is_empty(), "another item in the slot");

    apply_inventory(&mut state, augments_changed(5, 12449, Some(words)));
    apply_inventory(&mut state, augment_slot(5, 12449, 0));
    assert!(state.item_augments.is_empty(), "emptied slot");
}

#[test]
fn augments_publish_in_container_and_slot_order() {
    let words = [1, 0, 0, 0, 0];
    let mut state = SessionState::default();
    for (container, index) in [(1, 2), (0, 9), (0, 3)] {
        state.apply_event(&AgentEvent::InventoryUpdated {
            container,
            update: augments_changed(index, 100, Some(words)),
        });
    }
    let order: Vec<_> = state
        .item_augments
        .iter()
        .map(|a| (a.container, a.slot))
        .collect();
    assert_eq!(order, [(0, 3), (0, 9), (1, 2)]);
}

#[cfg(test)]
mod automaton_tests {
    use super::*;

    fn automaton() -> kuluu_snapshot::SelfAutomaton {
        kuluu_snapshot::SelfAutomaton {
            sub: false,
            opaque_prefix: [0; 2],
            set: [1, 0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            unlocked_heads: 0b10,
            unlocked_frames: 1,
            unlocked_attachments: [0; 8],
            name: "Mk.IV".into(),
            hp: [10, 10],
            mp: [5, 5],
            skills: [[0, 388]; 3],
            attributes: [90; 7],
        }
    }

    #[test]
    fn automaton_receipt_is_kept_until_the_job_zone_or_session_changes() {
        let mut state = SessionState::default();
        let event = AgentEvent::SelfAutomatonUpdated {
            automaton: Box::new(automaton()),
        };
        assert!(state.apply_event(&event));
        assert!(
            !state.apply_event(&event),
            "an identical receipt changes nothing"
        );
        assert_eq!(state.self_automaton, Some(automaton()));
        assert_eq!(
            crate::wire_translate::state_to_snapshot(&state).self_automaton,
            Some(automaton())
        );
        // A job change away from PUP discards the set.
        let info = JobInfoState {
            mjob_no: 3,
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
        };
        assert!(state.apply_event(&AgentEvent::JobInfoUpdated { info }));
        assert_eq!(state.self_automaton, None);
        // A disconnect discards it too.
        state.apply_event(&event);
        state.apply_event(&AgentEvent::Disconnected {
            reason: String::new(),
        });
        assert_eq!(state.self_automaton, None);
    }
}

#[test]
fn roe_active_log_replaces_the_log_and_clears_on_disconnect() {
    let mut state = SessionState::default();
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).roe_active_log,
        None
    );
    let mut slots = vec![kuluu_snapshot::RoeLogSlot::default(); 64];
    slots[62] = kuluu_snapshot::RoeLogSlot { id: 3106, count: 0 };
    let log = kuluu_snapshot::RoeActiveLog { slots };
    let event = AgentEvent::RoeActiveLogReceived { log: log.clone() };
    assert!(state.apply_event(&event));
    assert!(
        state.apply_event(&event),
        "a repeat still counts as an arrival"
    );
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).roe_active_log_arrivals,
        2
    );
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).roe_active_log,
        Some(log)
    );
    let empty = kuluu_snapshot::RoeActiveLog {
        slots: vec![kuluu_snapshot::RoeLogSlot::default(); 64],
    };
    assert!(state.apply_event(&AgentEvent::RoeActiveLogReceived { log: empty.clone() }));
    assert_eq!(state.roe_active_log, Some(empty));
    state.apply_event(&AgentEvent::Disconnected {
        reason: String::new(),
    });
    assert_eq!(state.roe_active_log, None);
}

fn roe_log_of(slots: &[(usize, u16, u32)]) -> kuluu_snapshot::RoeActiveLog {
    let mut log = kuluu_snapshot::RoeActiveLog {
        slots: vec![kuluu_snapshot::RoeLogSlot::default(); 64],
    };
    for &(slot, id, count) in slots {
        log.slots[slot] = kuluu_snapshot::RoeLogSlot { id, count };
    }
    log
}

fn roe_page(page: u16, byte0: u8) -> AgentEvent {
    let mut bits = vec![0u8; 128];
    bits[0] = byte0;
    AgentEvent::RoeCompletedPageReceived { page, bits }
}

#[test]
fn the_roe_current_list_orders_slot_63_then_42_then_0_to_29() {
    let log = roe_log_of(&[
        (5, 100, 0),
        (0, 101, 1),
        (29, 102, 2),
        (30, 103, 0),
        (43, 104, 0),
        (42, 105, 3),
        (63, 106, 4),
    ]);
    let order: Vec<(usize, u16)> = log
        .current_slots()
        .into_iter()
        .map(|(slot, entry)| (slot, entry.id))
        .collect();
    assert_eq!(order, [(63, 106), (42, 105), (0, 101), (5, 100), (29, 102)]);
}

#[test]
fn the_roe_objective_list_is_ready_only_after_all_three_packets() {
    let mut state = SessionState::default();
    let currencies = AgentEvent::RoeCurrenciesReceived {
        currencies: kuluu_snapshot::RoeCurrencies {
            sparks: 100,
            ..Default::default()
        },
    };
    let log = AgentEvent::RoeActiveLogReceived {
        log: roe_log_of(&[(0, 1, 0)]),
    };
    assert!(state.apply_event(&currencies));
    assert!(!state.roe.ready);
    state.apply_event(&log);
    assert!(!state.roe.ready, "the completed set has not arrived");
    for page in 0..3 {
        state.apply_event(&roe_page(page, 0));
        assert!(!state.roe.ready, "page {page} is not the last");
    }
    state.apply_event(&roe_page(3, 0));
    assert!(state.roe.ready);
    assert!(state.roe.completed_ready);
    let snapshot = crate::wire_translate::state_to_snapshot(&state);
    assert!(snapshot.roe.ready);
    assert_eq!(snapshot.roe.currencies.map(|c| c.sparks), Some(100));
    state.apply_event(&roe_page(0, 0b10));
    assert!(!state.roe.ready, "page 0 starts a new set");
    assert!(state.roe.is_completed(1));
    assert!(!state.roe.is_completed(0));
    state.apply_event(&roe_page(3, 0));
    assert!(state.roe.ready);
}

#[test]
fn the_quest_log_replaces_one_area_and_survives_a_zone_change() {
    let mut state = SessionState::default();
    let connected = |char_id, zone_id| AgentEvent::Connected {
        account_id: 1,
        char_id,
        character: "Fixture".into(),
        zone_id,
    };
    state.apply_event(&connected(7, 230));
    let page = |completed, area, byte| {
        let mut bits = [0u8; kuluu_snapshot::QUEST_AREA_BYTES];
        bits[0] = byte;
        AgentEvent::QuestLogReceived {
            completed,
            area,
            bits,
        }
    };
    assert!(state.apply_event(&page(false, 0, 1)));
    assert!(!state.apply_event(&page(false, 0, 1)));
    assert!(state.apply_event(&page(true, 0, 2)));
    assert!(state.apply_event(&page(false, 0, 4)));
    assert!(!state.apply_event(&page(false, 11, 1)));
    assert_eq!(state.quest_log.current[0].map(|bits| bits[0]), Some(4));
    assert_eq!(state.quest_log.completed[0].map(|bits| bits[0]), Some(2));
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert!(state.quest_log.current[0].is_some());
    state.apply_event(&connected(8, 231));
    assert_eq!(state.quest_log, Default::default());
    state.apply_event(&page(false, 0, 1));
    state.apply_event(&AgentEvent::Disconnected {
        reason: String::new(),
    });
    assert_eq!(state.quest_log, Default::default());
}

#[test]
fn the_roe_state_clears_on_zone_change_and_disconnect() {
    let setup = |state: &mut SessionState| {
        state.apply_event(&AgentEvent::RoeCurrenciesReceived {
            currencies: Default::default(),
        });
        state.apply_event(&AgentEvent::RoeActiveLogReceived {
            log: roe_log_of(&[]),
        });
        state.apply_event(&roe_page(3, 0));
        assert!(state.roe.ready);
    };
    let mut state = SessionState::default();
    setup(&mut state);
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(state.roe, Default::default());
    assert_eq!(state.roe_active_log, None);
    setup(&mut state);
    state.apply_event(&AgentEvent::Disconnected {
        reason: String::new(),
    });
    assert_eq!(state.roe, Default::default());
    assert_eq!(state.roe_active_log, None);
}

#[test]
fn event_status_release_sets_status_zero() {
    use ffxi_proto::decode::animation::{EVENT, NONE};
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: EVENT,
        mount_id: 0,
    });
    assert_eq!(s.self_server_status, EVENT);
    assert!(s.apply_event(&AgentEvent::EventStatusReleased));
    assert_eq!(s.self_server_status, NONE);
    assert!(s.event_status_released);
}

#[test]
fn event_byte_after_release_keeps_status_zero_until_event_ends() {
    use ffxi_proto::decode::animation::{ATTACK, EVENT, NONE};
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: EVENT,
        mount_id: 0,
    });
    s.apply_event(&AgentEvent::EventStatusReleased);

    // The 0x037 that follows the 0x052 still carries the event byte.
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: EVENT,
        mount_id: 0,
    });
    assert_eq!(s.self_server_status, NONE, "the event byte must not return");
    assert!(s.event_status_released);

    // The event ends, so the next event byte applies normally.
    s.apply_event(&AgentEvent::EventEnded);
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: EVENT,
        mount_id: 0,
    });
    assert_eq!(s.self_server_status, EVENT);

    // A different byte after a release also ends the hold.
    s.apply_event(&AgentEvent::EventStatusReleased);
    s.apply_event(&AgentEvent::SelfServerStatus {
        status: ATTACK,
        mount_id: 0,
    });
    assert_eq!(s.self_server_status, ATTACK);
    assert!(!s.event_status_released);
}

/// Applies the recorded s2c 0x075 case `id` from
/// docs/objective-utility-0x075-observations-20261201.json.
fn apply_objective_case(state: &mut SessionState, id: &str) {
    let record: serde_json::Value = serde_json::from_str(include_str!(
        "../../../docs/objective-utility-0x075-observations-20261201.json"
    ))
    .unwrap();
    let hex = record["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["id"] == id)
        .and_then(|case| case["packet_hex"].as_str())
        .unwrap();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let packet = ffxi_proto::decode::ObjectiveUtility::decode(&bytes[4..]).unwrap();
    state.apply_event(&AgentEvent::ObjectiveUtilityReceived {
        packet: Box::new(packet),
        countdown_ends_unix_ms: 9_000,
    });
}

#[test]
fn objective_utility_applies_each_packet_by_its_flags() {
    use kuluu_snapshot::{ObjectiveHelp, ObjectiveProgressView, ObjectiveScoreboardView};
    let rows = |state: &SessionState| match &state.objective.progress {
        ObjectiveProgressView::Rows(rows) => rows
            .iter()
            .map(|row| (row.name.clone(), row.percent, row.bar))
            .collect::<Vec<_>>(),
        other => panic!("rows expected, got {other:?}"),
    };
    let mut state = SessionState::default();

    apply_objective_case(&mut state, "help-over-rows");
    let countdown = state.objective.countdown.unwrap();
    assert_eq!((countdown.ends_unix_ms, countdown.warn_secs), (9_000, 60));
    assert_eq!(
        rows(&state),
        [("Motivation".into(), 75, true), ("Pep".into(), 30, true)]
    );
    let phase = Some(ObjectiveHelp {
        title: 12,
        description: 1,
    });
    assert_eq!(state.objective.help, phase);

    // No countdown flag closes the box; a new union replaces the rows.
    apply_objective_case(&mut state, "rows-ffff");
    assert_eq!(state.objective.countdown, None);
    assert_eq!(rows(&state).len(), 6);
    assert_eq!(rows(&state)[5].0, "Row Six Sixteen!");
    assert_eq!(state.objective.help, phase);

    apply_objective_case(&mut state, "rows-fffe");
    assert_eq!(rows(&state)[1], ("Pep".into(), 0, false));

    // Mode 0 closes the countdown and progress but leaves help.
    apply_objective_case(&mut state, "clear-empty");
    assert_eq!(state.objective.progress, ObjectiveProgressView::None);
    assert_eq!(state.objective.help, phase);
    apply_objective_case(&mut state, "help-close");
    assert_eq!(state.objective.help, None);

    // The fence follows every packet; the gate keeps its last flagged value.
    apply_objective_case(&mut state, "fence-red");
    let fence = state.objective.fence.unwrap();
    assert_eq!((fence.radius, fence.blue), (8.0, false));
    assert_eq!(state.objective.gate_id, Some(13));
    apply_objective_case(&mut state, "fence-blue");
    let fence = state.objective.fence.unwrap();
    assert_eq!((fence.radius, fence.blue), (3.0, true));
    apply_objective_case(&mut state, "fence-removed-by-countdown");
    assert_eq!(state.objective.fence, None);
    assert_eq!(state.objective.gate_id, Some(13));
    assert!(state.objective.countdown.is_some());

    apply_objective_case(&mut state, "scoreboard-override");
    assert_eq!(
        state.objective.progress,
        ObjectiveProgressView::Scoreboard(ObjectiveScoreboardView {
            marchland_score: 3,
            stronghold_score: 15,
            marchland_fill: 500,
            stronghold_fill: 250,
            stronghold_override: true,
        })
    );
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).objective,
        state.objective
    );
}

#[test]
fn objective_utility_clears_on_zone_change() {
    let mut state = SessionState::default();
    apply_objective_case(&mut state, "zone-change");
    assert!(state.objective.countdown.is_some() && state.objective.help.is_some());
    assert!(state.objective.fence.is_some());
    assert!(state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    }));
    assert_eq!(state.objective, kuluu_snapshot::ObjectiveView::default());
}

/// The s2c 0x0CC message prints as the two reference lines: the header with
/// its slot, shell name and poster, then the message with the local post time.
/// Slot 1 uses log mode 205 and slot 2 uses log mode 217.
#[test]
fn linkshell_message_renders_the_two_lines_with_the_local_post_time() {
    use chrono::TimeZone;
    let posted_unix = chrono::Local::now()
        .offset()
        .with_ymd_and_hms(2026, 11, 12, 23, 46, 28)
        .single()
        .unwrap()
        .timestamp() as u32;
    let first = ffxi_proto::decode::LinkshellMessage {
        slot: 1,
        message: "Survey message".into(),
        posted_unix,
        poster: "Surveyref".into(),
        shell: Some("Surveyls".into()),
        op_type: 0,
        status: 0,
        write_level: 0,
    };
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::LinkshellMessage {
        message: first.clone()
    }));
    assert_eq!(s.chat.len(), 2);
    assert_eq!(s.chat[0].text, "[1]< Surveyls: Surveyref >");
    assert_eq!(s.chat[1].text, "  Survey message (2026, Nov. 12 23:46:28)");
    for line in &s.chat {
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(205)
            }
        );
    }

    let second = ffxi_proto::decode::LinkshellMessage {
        slot: 2,
        message: "Second message".into(),
        poster: "Surveysixr".into(),
        shell: Some("Surveyl2".into()),
        ..first
    };
    assert!(s.apply_event(&AgentEvent::LinkshellMessage { message: second }));
    assert_eq!(s.chat[2].text, "[2]< Surveyl2: Surveysixr >");
    assert_eq!(s.chat[3].text, "  Second message (2026, Nov. 12 23:46:28)");
    for line in &s.chat[2..] {
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(217)
            }
        );
    }
}

/// The s2c 0x0CC forms without a message name who may write one, or refuse. An
/// event from before `op_type` existed reads as a message form.
#[test]
fn linkshell_message_results_name_the_write_level_or_the_refusal() {
    use ffxi_proto::decode::LinkshellMessage;
    let answer = |op_type: u16, status: u8, write_level: u8| {
        let mut s = SessionState::default();
        let changed = s.apply_event(&AgentEvent::LinkshellMessage {
            message: LinkshellMessage {
                slot: 2,
                message: String::new(),
                posted_unix: 0,
                poster: String::new(),
                shell: Some("Shell".into()),
                op_type,
                status,
                write_level,
            },
        });
        assert_eq!(changed, !s.chat.is_empty());
        s.chat.first().map(|line| {
            let ChatChannel::GameMessage { log_mode } = line.channel else {
                panic!("wrong channel");
            };
            (log_mode.unwrap(), line.text.clone())
        })
    };
    let result = LinkshellMessage::OP_RESULT;
    for (level, start) in [
        (0, "Only the linkshell holder"),
        (1, "Only linkshell or pearlsack holders"),
        (2, "All members"),
    ] {
        let (mode, text) = answer(result, 0, level).unwrap();
        assert_eq!(mode, 205);
        assert!(text.starts_with(start), "{text}");
    }
    assert_eq!(answer(result, 0, 3), None);
    let denied = Some((
        123,
        "You are not authorized to perform that action.".to_owned(),
    ));
    let failed = Some((123, "An error occurred.".to_owned()));
    assert_eq!(answer(result, 3, 2), denied);
    assert_eq!(answer(1, 3, 2), denied);
    assert_eq!(answer(LinkshellMessage::OP_REQUEST, 3, 2), failed);
    assert_eq!(answer(result, 1, 2), failed);

    let older: AgentEvent = serde_json::from_value(serde_json::json!({
        "type": "linkshell_message",
        "message": {"slot": 1, "message": "m", "posted_unix": 0, "poster": "p", "shell": null},
    }))
    .unwrap();
    let AgentEvent::LinkshellMessage { message } = older else {
        panic!("wrong variant");
    };
    assert_eq!(message.op_type, 0);
}

#[test]
fn own_search_comment_survives_zone_and_clears_on_disconnect_and_new_character() {
    let mut state = SessionState::default();
    let lines = [String::new(), String::new(), "three".to_owned()];
    state.apply_event(&AgentEvent::Connected {
        account_id: 7,
        char_id: 9,
        character: "Survey".into(),
        zone_id: 230,
    });
    assert!(state.apply_event(&AgentEvent::SearchCommentUpdated {
        lines: lines.clone(),
    }));
    assert_eq!(state.own_search_comment, lines);
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).own_search_comment,
        lines
    );
    state.apply_event(&AgentEvent::Connected {
        account_id: 7,
        char_id: 9,
        character: "Survey".into(),
        zone_id: 100,
    });
    assert_eq!(state.own_search_comment, lines, "a zone keeps the comment");
    state.apply_event(&AgentEvent::Connected {
        account_id: 7,
        char_id: 10,
        character: "Other".into(),
        zone_id: 230,
    });
    assert_eq!(
        state.own_search_comment,
        [String::new(), String::new(), String::new()]
    );

    state.apply_event(&AgentEvent::SearchCommentUpdated {
        lines: lines.clone(),
    });
    assert!(state.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    }));
    assert_eq!(
        state.own_search_comment,
        [String::new(), String::new(), String::new()]
    );
}

/// A zone change drops the map marker masks, so the next preview asks again.
#[test]
fn zone_change_clears_the_map_marker_masks() {
    let mut s = SessionState::default();
    assert!(s.apply_event(&AgentEvent::MapMarkerMasksReceived {
        words: [1; ffxi_proto::map_marker_masks::MASK_WORDS],
    }));
    assert!(s.map_marker_masks.is_some());
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    assert_eq!(s.map_marker_masks, None);
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&s).map_marker_masks,
        None
    );
}

#[test]
fn the_hold_after_a_job_choice_reaches_the_snapshot_until_it_ends() {
    let mut state = SessionState::default();
    for held in [true, false] {
        assert!(state.apply_event(&AgentEvent::MoogleMenuHeld { held }));
        assert_eq!(
            crate::wire_translate::state_to_snapshot(&state).moogle_menu_held,
            held
        );
    }
}

#[test]
fn a_style_lock_set_changes_no_session_state() {
    let mut state = SessionState::default();
    assert!(!state.apply_event(&AgentEvent::StyleLockSet { on: true }));
}

/// The Chocobet window is event-scoped, and card data fills only an open card.
#[test]
fn chocobet_window_fills_from_list_packets_and_clears_with_the_event() {
    use kuluu_snapshot::{ChocobetEntrant, ChocobetKind, ChocobetListUpdate, ChocobetView};
    let open = AgentEvent::ChocobetWindow {
        window: Some(ChocobetView {
            kind: ChocobetKind::Racecard,
            ..Default::default()
        }),
    };
    let stats = AgentEvent::ChocobetList {
        list: ChocobetListUpdate::Stats {
            start: 0,
            entrants: vec![ChocobetEntrant {
                ranks: [1, 2, 3, 4],
                ..Default::default()
            }],
        },
    };
    let names = AgentEvent::ChocobetList {
        list: ChocobetListUpdate::Names {
            start: 0,
            names: vec!["Probe1".to_string()],
        },
    };
    let mut s = SessionState::default();
    assert!(!s.apply_event(&stats), "no window, nothing to fill");
    for clearer in [
        AgentEvent::EventEnded,
        AgentEvent::CutsceneEnded,
        AgentEvent::Disconnected {
            reason: "test".to_string(),
        },
    ] {
        assert!(s.apply_event(&open));
        assert!(s.apply_event(&stats));
        assert!(s.apply_event(&names));
        let row = &s.chocobet.as_ref().unwrap().entrants[0];
        assert_eq!((row.name.as_str(), row.ranks), ("Probe1", [1, 2, 3, 4]));
        s.apply_event(&clearer);
        assert!(s.chocobet.is_none());
    }
}

fn campaign_part(zone_offset: u8, completes_table: bool, notes: i32) -> AgentEvent {
    AgentEvent::CampaignInfluenceReceived {
        zone_offset,
        completes_table,
        allied_notes: notes,
        controlled: [1, 2, 3, 4],
        nations: Default::default(),
        zones: (0..13u16)
            .take(26usize.saturating_sub(usize::from(zone_offset)))
            .map(|i| kuluu_snapshot::CampaignZone {
                fortifications: u16::from(zone_offset) + i,
                ..Default::default()
            })
            .collect(),
    }
}

#[test]
fn campaign_parts_assemble_and_only_a_completing_part_refreshes() {
    let mut s = SessionState::default();
    s.apply_event(&campaign_part(0, false, 10));
    let block = s.campaign.clone().expect("stored without a refresh");
    assert_eq!(block.refresh, 0);
    assert_eq!(block.zones[12].map(|z| z.fortifications), Some(12));
    assert_eq!(block.zones[13], None);
    s.apply_event(&campaign_part(13, true, 10));
    let block = s.campaign.clone().unwrap();
    assert_eq!(block.refresh, 1);
    assert_eq!(block.zones[25].map(|z| z.fortifications), Some(25));
    s.apply_event(&campaign_part(26, true, 99));
    let header = s.campaign.clone().unwrap();
    assert_eq!((header.refresh, header.allied_notes), (2, 99));
    assert_eq!(header.zones, block.zones);
}

#[test]
fn campaign_block_lasts_across_zoning_and_ends_at_logout() {
    let mut s = SessionState::default();
    s.apply_event(&campaign_part(13, true, 1));
    s.apply_event(&AgentEvent::StageChanged {
        stage: Stage::Zoning,
    });
    let held = s.campaign.clone().expect("the block stays");
    assert_eq!((held.refresh, held.allied_notes), (1, 1));
    assert!(held.zones.iter().all(Option::is_none));
    s.apply_event(&AgentEvent::Disconnected {
        reason: String::new(),
    });
    assert!(s.campaign.is_none());
}

#[test]
fn server_weather_arriving_during_an_event_waits_for_the_event_end() {
    let weather = |weather_number| AgentEvent::WeatherUpdated {
        weather_number,
        transition_minutes: 5,
    };
    let mut s = SessionState::default();
    s.apply_event(&weather(1));
    s.apply_event(&AgentEvent::CutsceneStarted { event_id: 227 });
    assert!(!s.apply_event(&weather(2)));
    assert!(!s.apply_event(&weather(13)));
    assert_eq!(s.current_weather, Some(1));
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(s.current_weather, Some(13));
    assert_eq!(s.current_weather_transition_minutes, 5);
    assert_eq!(s.pending_weather, None);

    s.apply_event(&AgentEvent::CutsceneStarted { event_id: 227 });
    s.apply_event(&weather(2));
    s.apply_event(&AgentEvent::ZoneChanged {
        from: Some(102),
        to: 101,
        myroom: None,
        mog_zone_flag: false,
    });
    s.apply_event(&AgentEvent::CutsceneEnded);
    assert_eq!(s.current_weather, None);
}

#[test]
fn a_knock_out_during_an_event_waits_for_the_event_end() {
    let ko = AgentEvent::DeathTimerUpdated {
        seconds_until_homepoint: Some(3600),
    };
    let start = AgentEvent::CutsceneStarted { event_id: 862 };
    let mut s = SessionState::default();
    s.apply_event(&start);
    s.apply_event(&ko);
    s.self_server_status = ffxi_proto::decode::animation::DEATH;
    assert!(s.event_ko_deferred());
    assert_eq!(
        s.presented_server_status(),
        ffxi_proto::decode::animation::NONE
    );
    assert!(s.apply_event(&AgentEvent::CutsceneEnded));
    assert!(!s.event_ko_deferred());
    assert_eq!(
        s.presented_server_status(),
        ffxi_proto::decode::animation::DEATH
    );

    s.apply_event(&start);
    assert!(
        !s.event_ko_deferred(),
        "a K.O. that precedes the event is presented through it"
    );
}

#[test]
fn a_request_to_join_prints_once_in_three_minutes_and_its_end_only_when_listed() {
    let mut s = SessionState::default();
    let ask = |id: u32, name: &str| AgentEvent::PartyRequestReceived {
        id,
        index: 0x400,
        name: name.into(),
    };
    let stop = |name: &str| AgentEvent::PartyRequestStopped { name: name.into() };
    let received = "You have received a request to join your party from Two.";
    assert!(s.apply_party_requests(&ask(2, "Two"), 1_000));
    assert_eq!(s.chat[0].text, received);
    assert!(matches!(
        s.chat[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(135)
        }
    ));
    s.apply_party_requests(&ask(2, "Two"), 180_999);
    assert_eq!(s.chat.len(), 1);
    s.apply_party_requests(&ask(2, "Two"), 360_999);
    assert_eq!(s.chat.len(), 2, "the quiet time starts at the last request");

    assert!(!s.apply_party_requests(&stop("Three"), 361_000));
    assert!(s.apply_party_requests(&stop("Two"), 361_000));
    assert!(s.party_requests.is_empty());
    assert_eq!(s.chat.len(), 3);
    assert_eq!(
        s.chat[2].text,
        "Two has stopped requesting to join your party."
    );
    s.apply_party_requests(&ask(2, "Two"), 361_500);
    assert_eq!(s.chat[3].text, received, "a new request prints at once");

    s.blacklist.push(ffxi_proto::blacklist::BlacklistEntry {
        id: 4,
        name: "Four".into(),
    });
    assert!(!s.apply_party_requests(&ask(4, "Four"), 362_000));
    assert_eq!(s.chat.len(), 4);
    assert_eq!(s.party_requests.len(), 1);
}

#[test]
fn the_treasure_setting_lasts_until_the_login_ends() {
    let mut s = SessionState::default();
    let set = |name: Option<&str>| AgentEvent::PartyQuartermasterChanged {
        name: name.map(Into::into),
    };
    assert!(s.apply_event(&set(Some("Two"))));
    assert!(!s.apply_event(&set(Some("Two"))));
    assert_eq!(s.party_quartermaster.as_deref(), Some("Two"));
    s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    assert_eq!(s.party_quartermaster, None);
}

#[test]
fn party_requests_keep_one_entry_per_sender_and_clear_on_disconnect() {
    let mut s = SessionState::default();
    let request = |id: u32, name: &str| AgentEvent::PartyRequestReceived {
        id,
        index: 0x400,
        name: name.into(),
    };
    for event in [request(7, "One"), request(9, "Two"), request(7, "One")] {
        assert!(s.apply_event(&event));
    }
    let ids: Vec<u32> = s.party_requests.iter().map(|row| row.id).collect();
    assert_eq!(ids, [9, 7]);
    assert!(s.apply_event(&AgentEvent::PartyRequestsRemoved { id: Some(9) }));
    assert!(!s.apply_event(&AgentEvent::PartyRequestsRemoved { id: Some(9) }));
    assert_eq!(s.party_requests.len(), 1);
    s.apply_event(&AgentEvent::PartyRequestsRemoved { id: None });
    assert!(s.party_requests.is_empty());
    s.apply_event(&request(7, "One"));
    s.apply_event(&AgentEvent::Disconnected {
        reason: "test".into(),
    });
    assert!(s.party_requests.is_empty());
}

#[test]
fn a_talk_locks_control_until_its_answer_or_target_loss() {
    const NPC: u32 = 7;
    let talk = AgentEvent::TalkSent { target_id: NPC };
    let pending = kuluu_snapshot::ControlLock {
        locked: true,
        pending_talk: Some(NPC),
    };

    let mut s = SessionState::default();
    assert!(
        !s.control_lock.locked,
        "a Talk that is not sent sets nothing"
    );
    s.apply_event(&talk);
    assert_eq!(s.control_lock, pending);

    for release in [
        AgentEvent::ControlReleased,
        AgentEvent::EntityRemoved { id: NPC },
        AgentEvent::ZoneChanged {
            from: Some(82),
            to: 83,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::Disconnected {
            reason: String::new(),
        },
    ] {
        s.apply_event(&talk);
        s.apply_event(&release);
        assert_eq!(s.control_lock, Default::default(), "{release:?}");
    }

    s.apply_event(&talk);
    s.apply_event(&AgentEvent::EntityRemoved { id: NPC + 1 });
    assert_eq!(s.control_lock, pending);
}

#[test]
fn an_event_end_releases_the_lock_unless_the_event_kept_it() {
    let control = |locked| AgentEvent::CutsceneCue {
        cue: crate::state::CutsceneCue::PlayerControl { locked },
    };
    let keep = AgentEvent::CutsceneCue {
        cue: crate::state::CutsceneCue::PresentationKeep,
    };
    let start = AgentEvent::CutsceneStarted { event_id: 214 };

    for (script, held) in [
        (vec![control(false)], false),
        (vec![control(true)], false),
        (vec![control(true), keep.clone()], true),
        (vec![control(false), keep.clone()], false),
        (vec![keep.clone()], true),
    ] {
        let mut s = SessionState::default();
        s.apply_event(&AgentEvent::TalkSent { target_id: 7 });
        s.apply_event(&start);
        assert_eq!(s.control_lock.pending_talk, None);
        for event in &script {
            s.apply_event(event);
        }
        s.apply_event(&AgentEvent::CutsceneEnded);
        assert_eq!(s.control_lock.locked, held, "{script:?}");
        // 0x052 mode 0 frees what a kept event left behind.
        s.apply_event(&AgentEvent::ControlReleased);
        assert!(!s.control_lock.locked);
    }
}

#[test]
fn a_reset_position_releases_a_kept_control_lock() {
    use ffxi_proto::decode::PosMode;
    let moved = |mode: PosMode| AgentEvent::ForcedMove {
        mode: mode as u8,
        target: crate::state::Position::default(),
        duration_ms: 0,
    };

    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::CutsceneStarted { event_id: 214 });
    for cue in [
        crate::state::CutsceneCue::PlayerControl { locked: true },
        crate::state::CutsceneCue::PresentationKeep,
    ] {
        s.apply_event(&AgentEvent::CutsceneCue { cue });
    }
    s.apply_event(&AgentEvent::CutsceneEnded);

    for mode in [PosMode::Normal, PosMode::Event, PosMode::Materialize] {
        s.apply_event(&moved(mode));
        assert!(s.control_lock.locked, "{mode:?}");
    }
    s.apply_event(&moved(PosMode::Reset));
    assert!(!s.control_lock.locked);
}

const FURROW_DOOR: u32 = 7;

fn furrow_door(animation: u8) -> AgentEvent {
    let mut door = make_test_entity(FURROW_DOOR, None, EntityKind::Npc);
    door.look = Some(ffxi_proto::decode::LookData::Door {
        size: 2,
        door_id: None,
    });
    door.npc_state = Some(ffxi_proto::decode::NpcState {
        animation,
        ..Default::default()
    });
    AgentEvent::EntityUpserted {
        entity: door,
        pos_present: true,
    }
}

/// An event opens a shut door and ends. `keep` is the event's 0xAC keep flag on that door.
fn end_an_event_that_opens_a_door(keep: bool) -> SessionState {
    use crate::event_dialog::{CutsceneScope, EventSessionExit, ResolvedCue};
    use ffxi_proto::decode::animation::{CLOSE_DOOR, OPEN_DOOR};

    let mut s = SessionState::default();
    s.apply_event(&furrow_door(CLOSE_DOOR));
    let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
    let mut scope = CutsceneScope::default();
    scope.start(1012, &tx);
    let actor = CutsceneActor::Entity {
        server_id: FURROW_DOOR,
    };
    scope.push(
        ResolvedCue::Scene(CutsceneCue::Mount {
            target: actor,
            status_event: OPEN_DOOR,
            mount_id: None,
        }),
        &tx,
    );
    if keep {
        scope.push(
            ResolvedCue::ActorRetention {
                actor,
                change: ffxi_event::cue::ActorRetention::Keep,
            },
            &tx,
        );
    }
    scope.end(EventSessionExit::ScriptEnded, &tx);
    while let Ok(event) = rx.try_recv() {
        s.apply_event(&event);
    }
    s
}

fn door_animation(s: &SessionState) -> u8 {
    s.entities[s.entity_index[&FURROW_DOOR]]
        .npc_state
        .expect("the door has a state")
        .animation
}

/// The status cue alone gives the yellow chocobo, and the part words replace it.
#[test]
fn the_mount_cues_of_an_event_npc_reach_its_wire_mount() {
    use crate::event_dialog::{CutsceneScope, ResolvedCue};
    use ffxi_proto::decode::animation::{CHOCOBO, NONE};
    use kuluu_snapshot::Mount;
    const RIDER: u32 = 17_063_953;
    let mut s = SessionState::default();
    s.apply_event(&AgentEvent::EntityUpserted {
        entity: make_test_entity(RIDER, None, EntityKind::Npc),
        pos_present: true,
    });
    let target = CutsceneActor::Entity { server_id: RIDER };
    let status = |status_event| {
        ResolvedCue::Scene(CutsceneCue::Mount {
            target,
            status_event,
            mount_id: None,
        })
    };
    let bird = |race, models| Some(Mount::EventChocobo { race, models });
    let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
    let mut scope = CutsceneScope::default();
    scope.start(210, &tx);
    for (cue, mount) in [
        (status(CHOCOBO), bird(32, [0; 5])),
        (
            ResolvedCue::ChocoboMount {
                target,
                race: 33,
                models: [1, 2, 3, 0, 4],
            },
            bird(33, [1, 2, 3, 0, 4]),
        ),
        (status(NONE), None),
    ] {
        scope.push(cue, &tx);
        while let Ok(event) = rx.try_recv() {
            s.apply_event(&event);
        }
        let entity = &s.entities[s.entity_index[&RIDER]];
        assert_eq!(
            crate::wire_translate::entity_to_wire_in(&s, entity).mount,
            mount
        );
    }
}

/// The reference stores the event status of a kept entity as its server status at the event end
/// (docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json, `rule_b_door_status`).
#[test]
fn a_kept_door_keeps_the_event_status_after_the_event_end() {
    use ffxi_proto::decode::animation::{CLOSE_DOOR, OPEN_DOOR};
    let mut s = end_an_event_that_opens_a_door(true);
    assert_eq!(door_animation(&s), OPEN_DOOR);

    let AgentEvent::EntityUpserted { mut entity, .. } = furrow_door(CLOSE_DOOR) else {
        unreachable!()
    };
    entity.npc_state = None;
    s.apply_event(&AgentEvent::EntityUpserted {
        entity,
        pos_present: true,
    });
    assert_eq!(door_animation(&s), OPEN_DOOR, "no animation in that update");

    s.apply_event(&furrow_door(CLOSE_DOOR));
    assert_eq!(door_animation(&s), CLOSE_DOOR);
}

#[test]
fn an_unkept_door_keeps_its_server_status_after_the_event_end() {
    assert_eq!(
        door_animation(&end_an_event_that_opens_a_door(false)),
        ffxi_proto::decode::animation::CLOSE_DOOR
    );
}

#[test]
fn connected_before_login_leaves_the_zone_unknown() {
    let mut state = SessionState::default();
    let connected = |zone_id| AgentEvent::Connected {
        account_id: 0,
        char_id: 7,
        character: "Tester".into(),
        zone_id,
    };
    state.apply_event(&connected(0));
    assert_eq!(state.zone_id, None);
    assert_eq!(
        crate::wire_translate::state_to_snapshot(&state).zone_id,
        None
    );
    state.apply_event(&connected(230));
    assert_eq!(state.zone_id, Some(230));
}

#[test]
fn a_client_error_stays_out_of_the_baseline_chat_log() {
    let mut state = SessionState::default();
    state.apply_event(&AgentEvent::Error {
        message: "[delivery] Recipient check still pending.".into(),
    });
    let line = state.chat.last().expect("the error is kept");
    assert_eq!(line.channel, ChatChannel::Debug);
}

#[test]
fn the_event_end_closes_the_text_roll() {
    let mut state = SessionState::default();
    let open = AgentEvent::EventTextRollChanged {
        roll: Some(kuluu_snapshot::EventTextRoll::default()),
    };
    assert!(state.apply_event(&open));
    assert!(state.event_text_roll.is_some());
    assert!(state.apply_event(&AgentEvent::CutsceneEnded));
    assert_eq!(state.event_text_roll, None);
}

use super::*;

#[test]
fn zoneline_trigger_fires_once_on_entry_and_latches() {
    let mut r = Reactor::new(ReactorConfig::default());
    r.observe_event(&connected(1));
    r.state.zone_id = Some(230);

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: -5.0,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out1 = r.tick();
    assert!(
        !out1
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "must not fire while outside any trigger"
    );

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out2 = r.tick();
    assert!(
        out2.derived_events
            .iter()
            .any(|e| matches!(e, AgentEvent::ZoneLineEntered { line_id: 845493882 })),
        "entry announces the west-exit line"
    );
    assert!(
        !out2
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "the request waits out the hold"
    );
    let req = request_after_hold(&mut r);
    assert_eq!(req, 845493882, "should match the west-exit line_id");

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out3 = r.tick();
    assert!(
        !out3
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "must not re-fire while still inside same trigger"
    );

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: -5.0,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out4 = r.tick();
    assert!(
        !out4
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "must not fire on leave"
    );

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out5 = r.tick();
    assert!(
        out5.derived_events
            .iter()
            .any(|e| matches!(e, AgentEvent::ZoneLineEntered { .. })),
        "re-entry must start a fresh hold"
    );
    assert_eq!(request_after_hold(&mut r), 845493882);
}

/// Ticks until the held zone-line request goes out and returns its line,
/// checking that it waited [`ZONE_LINE_REQUEST_DELAY`] and was sent once.
fn request_after_hold(r: &mut Reactor) -> u32 {
    let tick = ReactorConfig::default().tick;
    let mut waited = std::time::Duration::ZERO;
    loop {
        waited += tick;
        let out = r.tick();
        let sent: Vec<u32> = out
            .commands
            .iter()
            .filter_map(|c| match c {
                AgentCommand::RequestZoneChange { line_id } => Some(*line_id),
                _ => None,
            })
            .collect();
        if let [line_id] = sent[..] {
            assert!(waited >= crate::reactor::ZONE_LINE_REQUEST_DELAY);
            assert!(waited < crate::reactor::ZONE_LINE_REQUEST_DELAY + tick * 2);
            return line_id;
        }
        assert!(sent.is_empty(), "one request per entry");
        assert!(
            waited < std::time::Duration::from_secs(3),
            "the request never went out"
        );
    }
}

/// A zone change while the request is held drops it: the old map
/// connection's line never reaches the new one.
#[test]
fn a_zone_change_drops_a_held_zone_line_request() {
    let mut r = Reactor::new(ReactorConfig::default());
    r.observe_event(&connected(1));
    r.state.zone_id = Some(230);
    let at_gate = Vec3 {
        x: -113.372,
        y: -57.418,
        z: -4.075,
    };
    r.observe_event(&upsert(
        1,
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: -5.0,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    r.tick();
    r.observe_event(&upsert(1, at_gate, 100, EntityKind::Pc, 1));
    r.tick();
    r.observe_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 100,
        myroom: None,
        mog_zone_flag: false,
    });
    for _ in 0..60 {
        assert!(!r
            .tick()
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })));
    }
}

#[test]
fn zoneline_trigger_seeds_on_zone_change_no_immediate_refire() {
    let mut r = Reactor::new(ReactorConfig::default());
    r.observe_event(&connected(1));

    r.zoneline_trigger_latched = Some(812855930);

    r.observe_event(&AgentEvent::ZoneChanged {
        from: Some(100),
        to: 230,
        myroom: None,
        mog_zone_flag: false,
    });
    r.state.zone_id = Some(230);
    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));

    let out1 = r.tick();
    assert!(
        !out1
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "must not fire on first tick after ZoneChanged (spawn-inside grace)"
    );
    assert_eq!(
        r.zoneline_trigger_latched,
        Some(845493882),
        "seed should adopt the spawn-inside trigger as the baseline latch"
    );

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: -5.0,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out2 = r.tick();
    assert!(
        !out2
            .commands
            .iter()
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "walking off the seeded trigger must not fire"
    );

    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let out3 = r.tick();
    assert!(
        out3.derived_events
            .iter()
            .any(|e| matches!(e, AgentEvent::ZoneLineEntered { .. })),
        "deliberate re-entry after seeding must fire"
    );
    assert_eq!(request_after_hold(&mut r), 845493882);
}

#[test]
fn mog_house_prefix_sets_agree_across_crates() {
    // ffxi-dat and kuluu-nav each classify MH lines from their own copy of the
    // LSB prefix pair (0x05e_maprect.cpp GP_CLI_COMMAND_MAPRECT::process mogEntrancePrefix); check_zoneline_trigger
    // correlates the two by rect_id == line_id, so the sets must stay equal.
    assert_eq!(
        [
            ffxi_dat::zone_interaction::MOG_HOUSE_PREFIX_CLASSIC.as_bytes(),
            ffxi_dat::zone_interaction::MOG_HOUSE_PREFIX_WOTG.as_bytes(),
        ],
        [
            ffxi_zone::zonelines::MOG_HOUSE_TAG_PREFIXES[0].as_slice(),
            ffxi_zone::zonelines::MOG_HOUSE_TAG_PREFIXES[1].as_slice(),
        ]
    );
}

#[test]
fn zoneline_trigger_inert_inside_mog_house() {
    let mut r = Reactor::new(ReactorConfig::default());
    r.observe_event(&connected(1));
    r.observe_event(&AgentEvent::ZoneChanged {
        from: Some(230),
        to: 230,
        myroom: Some(crate::state::MyRoomInfo {
            model: 257,
            sub_map: 0,
            exit_bit: 1,
        }),
        mog_zone_flag: false,
    });
    r.state.zone_id = Some(230);

    // Town west-exit trigger coords; must not fire from inside the MH.
    r.observe_event(&upsert(
        1,
        Vec3 {
            x: -113.372,
            y: -57.418,
            z: -4.075,
        },
        100,
        EntityKind::Pc,
        1,
    ));
    let first = r.tick();
    let second = r.tick();
    assert!(
        !first
            .commands
            .iter()
            .chain(second.commands.iter())
            .any(|c| matches!(c, AgentCommand::RequestZoneChange { .. })),
        "town zonelines must be inert while myroom is Some"
    );
}

/// The retail zone-230 residence-door trigger
/// (src=zmr0, center (164.933,-5.547,164.792), yaw 3.93, size 12×8×2 —
/// verified against the install in ffxi-dat::zone_interaction tests).
fn zmr0_rect() -> ffxi_dat::zone_interaction::ZoneInteraction {
    ffxi_dat::zone_interaction::ZoneInteraction {
        position: [164.933, -5.547, 164.792],
        rect_class: ffxi_dat::zone_interaction::RECT_CLASS_HIT_CHECKED,
        orientation: [0.0, 3.93, 0.0],
        size: [12.0, 8.0, 2.0],
        source_id: ffxi_dat::datid::DatId(*b"zmr0"),
        dest_id: Some(ffxi_dat::datid::DatId(*b"zmr1")),
        param: 253,
        terrain_flags: 0,
        map_id: 1,
        elevator_bottom_y: -5.547,
        elevator_top_y: -5.547,
    }
}

#[test]
fn dat_rect_wide_axis_in_short_axis_out() {
    let rect = zmr0_rect();
    // Box center (state axes: x, ground z, vertical y).
    let center = Vec3 {
        x: 164.933,
        y: 164.792,
        z: -5.547,
    };
    assert!(rect.contains(to_native(center)));

    // 4y along the door's wide (12y) axis — bearing 135° in ground space.
    let wide = Vec3 {
        x: center.x - 2.83,
        y: center.y + 2.83,
        ..center
    };
    assert!(rect.contains(to_native(wide)), "wide axis half-extent is 6");

    // 3y along the walk-through (2y-deep) axis — bearing 225°.
    let deep = Vec3 {
        x: center.x - 2.12,
        y: center.y - 2.12,
        ..center
    };
    assert!(
        !rect.contains(to_native(deep)),
        "walk axis half-extent is 1"
    );

    // The lua exit reposition point (159.5, 160) sits ~7.2y out — outside,
    // so leaving the MH cannot re-trigger the door.
    let exit_spawn = Vec3 {
        x: 159.5,
        y: 160.0,
        z: -2.0,
    };
    assert!(!rect.contains(to_native(exit_spawn)));

    // Vertical extent is centered: ±4y around the box center (-5.547).
    let above = Vec3 { z: -2.0, ..center };
    assert!(rect.contains(to_native(above)));
    let far_above = Vec3 { z: 3.0, ..center };
    assert!(!rect.contains(to_native(far_above)));
}

/// The 200ms reactor tick is 40x retail's frame period, so a run-speed step
/// can clear a 2-unit-deep trigger entirely. Retail sweeps the segment
/// instead of sampling the endpoint, which is why this has to hit.
/// The retail segment sweep is unverified.
#[test]
fn dat_rect_sweep_catches_a_tick_that_steps_over_the_door() {
    let rect = zmr0_rect();
    let center = Vec3 {
        x: 164.933,
        y: 164.792,
        z: -5.547,
    };
    let (dx, dy) = (1.77, 1.77);
    let before = Vec3 {
        x: center.x + dx,
        y: center.y + dy,
        ..center
    };
    let after = Vec3 {
        x: center.x - dx,
        y: center.y - dy,
        ..center
    };
    assert!(!rect.contains(to_native(before)));
    assert!(!rect.contains(to_native(after)));
    assert!(rect.crossed_by(to_native(before), to_native(after)));
}

/// A reactor in zone 230 whose only zone line is [`zmr0_rect`], with the
/// player standing at `pos`, and the two points either side of the door
/// that a straight move between them sweeps through.
fn reactor_at_the_zmr0_door() -> (Reactor, Vec3, Vec3, Vec3) {
    let mut r = Reactor::new(ReactorConfig::default());
    r.observe_event(&connected(1));
    r.state.zone_id = Some(230);
    r.zoneline_rect_cache = Some((230, vec![zmr0_rect()]));
    let center = Vec3 {
        x: 164.933,
        y: 164.792,
        z: -5.547,
    };
    let before = Vec3 {
        x: center.x + 1.77,
        y: center.y + 1.77,
        ..center
    };
    let after = Vec3 {
        x: center.x - 1.77,
        y: center.y - 1.77,
        ..center
    };
    r.observe_event(&upsert(1, before, 100, EntityKind::Pc, 1));
    assert!(!entered_zone_line(&r.tick()));
    (r, center, before, after)
}

fn entered_zone_line(out: &TickOutput) -> bool {
    out.derived_events
        .iter()
        .any(|e| matches!(e, AgentEvent::ZoneLineEntered { .. }))
}

#[test]
fn an_event_holds_the_zone_line_check_until_its_end() {
    let (mut r, center, _, _) = reactor_at_the_zmr0_door();
    r.observe_event(&AgentEvent::CutsceneStarted { event_id: 1 });
    r.observe_event(&upsert(1, center, 100, EntityKind::Pc, 1));
    assert!(
        !entered_zone_line(&r.tick()),
        "no check while the event runs"
    );
    r.observe_event(&AgentEvent::CutsceneEnded);
    assert!(
        entered_zone_line(&r.tick()),
        "an event that leaves the player inside a line trips it at its end"
    );
}

#[test]
fn an_event_end_does_not_sweep_the_event_relocation() {
    let (mut r, _, _, after) = reactor_at_the_zmr0_door();
    r.observe_event(&AgentEvent::CutsceneStarted { event_id: 1 });
    r.observe_event(&upsert(1, after, 100, EntityKind::Pc, 1));
    assert!(!entered_zone_line(&r.tick()));
    r.observe_event(&AgentEvent::CutsceneEnded);
    assert!(
        !entered_zone_line(&r.tick()),
        "only the end point is tested"
    );
}

#[test]
fn a_server_position_set_is_not_swept_but_the_next_walk_is() {
    let (mut r, _, before, after) = reactor_at_the_zmr0_door();
    r.observe_event(&AgentEvent::ForcedMove {
        mode: 0,
        target: Position {
            pos: after,
            heading: 0,
            speed: 25,
            speed_base: 25,
        },
        duration_ms: 1000,
    });
    r.reactor_override = None;
    assert!(!entered_zone_line(&r.tick()), "the jump is a point test");
    r.observe_event(&upsert(1, before, 100, EntityKind::Pc, 1));
    assert!(entered_zone_line(&r.tick()), "a walk back sweeps the door");
}

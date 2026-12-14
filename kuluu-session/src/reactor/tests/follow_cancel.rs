use super::*;

fn follow_fixture(leader_x: f32) -> Reactor {
    let mut r = Reactor::new(step_test_cfg());
    r.observe_event(&connected(1));
    r.observe_event(&upsert(1, Vec3::default(), 100, EntityKind::Pc, 1));
    r.observe_event(&upsert(
        2,
        Vec3 {
            x: leader_x,
            y: 0.0,
            z: 0.0,
        },
        100,
        EntityKind::Pc,
        2,
    ));
    r.handle_command(AgentCommand::Follow {
        target_id: 2,
        distance: 1.0,
    });
    r
}

fn leader_at(x: f32) -> AgentEvent {
    upsert(2, Vec3 { x, y: 0.0, z: 0.0 }, 100, EntityKind::Pc, 2)
}

fn follow_canceled_lines(events: &[AgentEvent]) -> usize {
    events
        .iter()
        .filter(|e| {
            matches!(e, AgentEvent::ChatLine { line }
            if line.text == "Follow canceled."
                && line.channel == ChatChannel::GameMessage { log_mode: Some(121) })
        })
        .count()
}

#[test]
fn follow_keeps_a_leader_that_warps_but_stays_published() {
    let mut r = follow_fixture(5.0);
    for x in [12.0, 61.0, 5.0, 200.0] {
        let out = r.observe_event(&leader_at(x));
        assert_eq!(follow_canceled_lines(&out), 0);
    }
    assert!(matches!(r.current_goal(), Goal::Following { .. }));
}

#[test]
fn follow_cancels_when_the_leader_leaves_the_entity_list() {
    let mut r = follow_fixture(5.0);
    let out = r.observe_event(&AgentEvent::EntityRemoved { id: 2 });
    assert_eq!(follow_canceled_lines(&out), 1);
    assert!(matches!(r.current_goal(), Goal::Idle));
    assert!(r.tick().commands.is_empty(), "the follow step stops");
    let again = r.observe_event(&AgentEvent::EntityRemoved { id: 2 });
    assert_eq!(follow_canceled_lines(&again), 0, "one line per follow");
}

#[test]
fn follow_on_an_unpublished_leader_waits() {
    let mut r = Reactor::new(step_test_cfg());
    r.observe_event(&connected(1));
    r.handle_command(AgentCommand::Follow {
        target_id: 2,
        distance: 1.0,
    });
    let out = r.observe_event(&upsert(1, Vec3::default(), 100, EntityKind::Pc, 1));
    assert_eq!(follow_canceled_lines(&out), 0);
    assert!(matches!(r.current_goal(), Goal::Following { .. }));
}

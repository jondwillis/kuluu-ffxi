use super::*;

const PLAYER: u32 = 2;
const NPC: u32 = 3;
const MARKER: u32 = 4;

/// The model id of a home point's invisible body.
const MARKER_MODEL: u16 = 51;
const NPC_MODEL: u16 = 1000;

fn actor(id: u32, kind: EntityKind, modelid: Option<u16>, status: u8) -> AgentEvent {
    let pos = Vec3 {
        x: 5.0,
        y: 0.0,
        z: 0.0,
    };
    let mut ev = upsert(id, pos, 100, kind, id as u16);
    if let AgentEvent::EntityUpserted { entity, .. } = &mut ev {
        entity.look = modelid.map(|modelid| ffxi_proto::decode::LookData::Standard { modelid });
        entity.status = status;
    }
    ev
}

fn fixture() -> Reactor {
    let mut r = Reactor::new(step_test_cfg());
    r.observe_event(&connected(1));
    r.observe_event(&upsert(1, Vec3::default(), 100, EntityKind::Pc, 1));
    r.observe_event(&actor(PLAYER, EntityKind::Pc, None, 0));
    r.observe_event(&actor(NPC, EntityKind::Npc, Some(NPC_MODEL), 0));
    r.observe_event(&actor(MARKER, EntityKind::Npc, Some(MARKER_MODEL), 0));
    r
}

fn follow(r: &mut Reactor, target_id: u32) -> CommandRouting {
    r.handle_command(AgentCommand::Follow {
        target_id,
        distance: 1.0,
    })
}

fn lines(events: &[AgentEvent]) -> Vec<(String, ChatChannel)> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ChatLine { line } => Some((line.text.clone(), line.channel.clone())),
            _ => None,
        })
        .collect()
}

fn refused_line() -> Vec<(String, ChatChannel)> {
    vec![(
        "You cannot perform that action while participating in Conflict.".to_string(),
        ChatChannel::GameMessage {
            log_mode: Some(123),
        },
    )]
}

fn canceled_line() -> Vec<(String, ChatChannel)> {
    vec![(
        "Follow canceled.".to_string(),
        ChatChannel::GameMessage {
            log_mode: Some(121),
        },
    )]
}

fn following(r: &Reactor, id: u32) -> bool {
    matches!(r.current_goal(), Goal::Following { target_id, .. } if *target_id == id)
}

#[test]
fn follow_refuses_a_marker_class_npc_with_the_reference_line() {
    let mut r = fixture();
    let out = follow(&mut r, MARKER);
    assert_eq!(lines(&out.derived_events), refused_line());
    assert!(out.forward.is_none());
    assert!(matches!(r.current_goal(), Goal::Idle));
}

#[test]
fn a_refused_follow_keeps_the_earlier_one() {
    let mut r = fixture();
    follow(&mut r, PLAYER);
    follow(&mut r, MARKER);
    assert!(following(&r, PLAYER));
}

#[test]
fn follow_accepts_a_player_and_a_normal_npc() {
    for id in [PLAYER, NPC] {
        let mut r = fixture();
        let out = follow(&mut r, id);
        assert_eq!(lines(&out.derived_events), Vec::new());
        assert!(following(&r, id));
    }
}

#[test]
fn follow_refuses_a_hidden_actor() {
    let mut r = fixture();
    r.observe_event(&actor(
        NPC,
        EntityKind::Npc,
        Some(NPC_MODEL),
        kuluu_snapshot::status_type::INVISIBLE,
    ));
    let out = follow(&mut r, NPC);
    assert_eq!(lines(&out.derived_events), refused_line());
    assert!(matches!(r.current_goal(), Goal::Idle));
}

#[test]
fn a_followed_actor_that_hides_or_turns_marker_class_ends_the_follow() {
    for changed in [
        actor(
            NPC,
            EntityKind::Npc,
            Some(NPC_MODEL),
            kuluu_snapshot::status_type::INVISIBLE,
        ),
        actor(NPC, EntityKind::Npc, Some(MARKER_MODEL), 0),
    ] {
        let mut r = fixture();
        follow(&mut r, NPC);
        let out = r.observe_event(&changed);
        assert_eq!(lines(&out), canceled_line());
        assert!(matches!(r.current_goal(), Goal::Idle));
    }
}

#[test]
fn a_followed_actor_that_disappears_ends_the_follow() {
    let mut r = fixture();
    follow(&mut r, NPC);
    let out = r.observe_event(&AgentEvent::EntityRemoved { id: NPC });
    assert_eq!(lines(&out), canceled_line());
    assert!(matches!(r.current_goal(), Goal::Idle));
}

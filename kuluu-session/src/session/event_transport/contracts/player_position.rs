//! Scripted moves of the player: the drawn pose during an event, and the
//! position the event end leaves.

use super::*;

pub(super) async fn nested_player_position_contract() {
    const OP_FACE: u8 = 0x39;
    const OP_SNAP: u8 = 0x37;
    const OP_REQUEST: u8 = 0x27;
    const OP_SLEEP: u8 = 0x6F;
    const FINAL_COORDS: [u32; 4] = [41_000, 52_000, 6_000, 0];
    const OP_MODE: u8 = 0x38;
    const RETURN_PLAYER: u32 = 3;
    for (master_moves, returns) in [(false, false), (true, false), (false, true)] {
        let mut master = Vec::new();
        if returns {
            master.push(OP_MODE);
            operand(&mut master, REFERENCE + 9);
        }
        if master_moves {
            master.push(OP_SNAP);
            for index in 0..4 {
                operand(&mut master, REFERENCE + index);
            }
        }
        message(&mut master, 4);
        master.push(OP_FACE);
        operand(&mut master, REFERENCE + 8);
        master.push(OP_EXECEND);
        let child_offset = master.len() as u16;
        master.push(OP_SNAP);
        for index in 5..9 {
            operand(&mut master, REFERENCE + index);
        }
        master.push(OP_TASK_END);
        let mut references = vec![1_000, 2_000, 3_000, 0, 0];
        references.extend(FINAL_COORDS);
        references.push(RETURN_PLAYER);
        let player = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![EVENT, 0],
            event_offsets: vec![0, child_offset],
            event_data: master,
            references,
        };
        let mut sibling = vec![OP_SLEEP, OP_REQUEST, 0];
        sibling.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        sibling.extend([1, OP_TASK_END]);
        let mut owner = block(sibling, vec![]);
        owner.actor = NPC + 1;
        let mut host = Host::new(
            EventDat {
                blocks: vec![player, owner],
            },
            FARE,
        )
        .await;
        for _ in 0..4 {
            let step = host.step(Drive::Tick(TICK));
            assert!(!matches!(step.advance, Advance::Ended { .. }));
        }
        assert!(
            host.dialog.controls_player_position(),
            "nested player child owns movement"
        );
        assert!(!super::super::super::should_release_on_walkaway(
            true,
            host.dialog.controls_player_position(),
            Some(super::super::super::EVENT_WALKAWAY_YALMS + 1.0),
        ));
        assert!(matches!(
            host.dialog.step(Drive::Choice(0), &DrivePermit(())),
            Advance::Waiting
        ));
        assert!(matches!(
            host.step(Drive::Tick(0.0)).advance,
            Advance::Waiting
        ));
        let step = host.step(Drive::Tick(0.0));
        assert!(matches!(step.advance, Advance::Ended { .. }));
        // The event end adopts the drawn position, unless the mode word
        // returns the player to where the event began.
        let sent: Vec<_> = packets(&step).iter().map(|p| p.opcode).collect();
        let authored = Vec3 {
            x: 41.0,
            y: 52.0,
            z: 6.0,
        };
        if returns {
            assert_eq!(sent, [map::c2s::EVENT_END]);
            assert_eq!(host.position, INITIAL);
        } else {
            assert_eq!(sent, [map::c2s::POS, map::c2s::EVENT_END]);
            assert_eq!(host.position.pos, authored);
        }
        host.dialog.clear();
        assert!(
            host.dialog.take_drawn_release(),
            "the tick ends the drawn pose once the event is gone"
        );
        assert!(!host.dialog.take_drawn_release(), "released once");
        let shown: Vec<_> = std::iter::from_fn(|| host.receiver.try_recv().ok())
            .filter_map(|event| match event {
                AgentEvent::SelfDrawnPositionChanged { pos } => pos,
                _ => None,
            })
            .collect();
        let last = shown.last().expect("the snap is shown");
        assert!(
            last.pos == authored,
            "the snap is drawn at the authored position"
        );
    }
}

pub(super) async fn timed_prompt_nested_movement_contract() {
    const OP_SNAP: u8 = 0x37;
    const OP_REQUEST: u8 = 0x27;
    const OP_SLEEP: u8 = 0x6F;
    const OP_SMOVE: u8 = 0x31;
    const OP_SPEED: u8 = 0x32;
    let mut program = Vec::new();
    message(&mut program, 0);
    message(&mut program, 1);
    program.push(OP_EXECEND);
    let child_offset = program.len() as u16;
    program.push(OP_SNAP);
    for _ in 0..4 {
        operand(&mut program, REFERENCE + 2);
    }
    program.push(OP_SPEED);
    operand(&mut program, REFERENCE + 5);
    program.extend([OP_SMOVE, 0]);
    for index in [3, 2, 2, 4] {
        operand(&mut program, REFERENCE + index);
    }
    program.extend([OP_SMOVE, 1, OP_TASK_END]);
    let player = EventBlock {
        actor: ZONE_PLAYER_ACTOR,
        event_ids: vec![EVENT, 0],
        event_offsets: vec![0, child_offset],
        event_data: program,
        references: vec![3, 0, 0, 41_000, 600, 40],
    };
    let mut request = vec![OP_SLEEP, OP_REQUEST, 0];
    request.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
    request.extend([1, OP_TASK_END]);
    let mut owner = block(request, vec![]);
    owner.actor = NPC + 1;
    let mut host = Host::new(
        EventDat {
            blocks: vec![player, owner],
        },
        FARE,
    )
    .await;
    for _ in 0..4 {
        assert!(matches!(
            host.step(Drive::Tick(TICK)).advance,
            Advance::Waiting
        ));
    }
    assert!(
        host.dialog.controls_player_position(),
        "child SLEEP and REQSET run during narration"
    );
    let before = host.position;
    while host.receiver.try_recv().is_ok() {}
    let step = host.step(Drive::Tick(1.0));
    assert!(
        matches!(step.advance, Advance::Waiting),
        "timed frame remains displayed"
    );
    let drawn: Vec<_> = std::iter::from_fn(|| host.receiver.try_recv().ok())
        .filter_map(|event| match event {
            AgentEvent::SelfDrawnPositionChanged { pos } => pos,
            _ => None,
        })
        .collect();
    assert!(
        drawn.last().is_some_and(|pos| pos.pos.x > 0.0),
        "nested player movement advances the drawn player during narration"
    );
    // The reference keeps the real player in place through a scripted walk
    // (zone 102 event 205).
    assert_eq!(host.position, before, "the real position is unchanged");
    assert!(packets(&step)
        .iter()
        .all(|packet| packet.opcode != map::c2s::POS));
    assert!(host.dialog.drawn_self().is_some(), "the walk stays drawn");
    let step = host.step(Drive::Tick(4.0));
    assert!(matches!(step.advance, Advance::Waiting));
    // The higher-priority player task preempts the root until its walk finishes.
    let frame = (0..15)
        .find_map(|_| {
            let step = host.step(Drive::Tick(1.0));
            match step.advance {
                Advance::Frame(frame) => Some(frame),
                Advance::Waiting => None,
                _ => panic!("the root must resume after the player task retires"),
            }
        })
        .expect("the bounded walk must release the root dialog task");
    assert_eq!(frame.auto_advance, None);
    assert!(matches!(
        host.step(Drive::Tick(1.0)).advance,
        Advance::Waiting
    ));
}

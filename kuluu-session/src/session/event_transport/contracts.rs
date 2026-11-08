use super::*;
use crate::event_bus::EventSender;
use crate::map_client::MapClient;
use crate::state::ActionKind;
use ffxi_dat::event_dat::{EventBlock, EventDat, ZONE_PLAYER_ACTOR};
use ffxi_proto::{decode::PosMode, framing, map};

const PLAYER: u32 = 17_455_719;
/// The retail NPC these fixtures key off; other session tests name the same
/// actor, so the id is importable rather than re-typed.
pub(crate) const NPC: u32 = 17_793_078;
const INDEX: u16 = 54;
const EVENT: u16 = 221;
const ZONE: u16 = 248;
const TEXT_ZONE: u16 = 230;
const TICK: f32 = 0.2;
const FARE: i32 = 100;
const SCRIPT_FARE: i32 = 200;
const INITIAL: Position = Position {
    pos: Vec3 {
        x: 1.25,
        y: -2.5,
        z: 3.75,
    },
    heading: 32,
    speed: 0,
    speed_base: 0,
};
const ACCEPTED: Position = Position {
    pos: Vec3 {
        x: 44.125,
        y: -61.25,
        z: 8.5,
    },
    heading: 96,
    speed: 0,
    speed_base: 0,
};

// research/XiEvents/OpCodes/0x0002.md CodeIF; 0x0003.md; 0x001D.md CodeMESSAGE.
const OP_IF: u8 = 0x02;
const OP_SET: u8 = 0x03;
const OP_MESSAGE: u8 = 0x1D;
const OP_MESSAGE_WAIT: u8 = 0x23;
const OP_END: u8 = 0x21;
const OP_REQUEST_WAIT: u8 = 0x29;
const OP_POSITION: u8 = 0x47;
const COMPARE_LESS: u8 = 4;
/// The position fixture's heading, in event units; the value coincides with
/// ffxi-event's motion band edge, which is unrelated.
const HEADING_EVENT_UNITS_PINNED: u32 = 3072;
const WORK_GIL: u16 = 0x1002;
const WORK_FARE: u16 = 0x1003;
const REFERENCE: u16 = 0x8000;

fn operand(program: &mut Vec<u8>, value: u16) {
    program.extend(value.to_le_bytes());
}
fn message(program: &mut Vec<u8>, index: u16) {
    program.push(OP_MESSAGE);
    operand(program, REFERENCE + index);
    program.push(OP_MESSAGE_WAIT);
}

fn block(program: Vec<u8>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor: NPC,
        event_ids: vec![EVENT],
        event_offsets: vec![0],
        event_data: program,
        references,
    }
}

fn affordability_dat() -> EventDat {
    let mut program = Vec::new();
    message(&mut program, 0);
    program.push(OP_IF);
    operand(&mut program, WORK_GIL);
    operand(&mut program, WORK_FARE);
    program.push(COMPARE_LESS);
    let jump = program.len();
    operand(&mut program, 0);
    program.push(OP_SET);
    operand(&mut program, WORK_FARE);
    operand(&mut program, REFERENCE + 3);
    message(&mut program, 1);
    program.push(OP_END);
    let poor = program.len() as u16;
    program[jump..jump + 2].copy_from_slice(&poor.to_le_bytes());
    message(&mut program, 2);
    program.push(OP_END);
    EventDat {
        blocks: vec![block(program, vec![0, 1, 2, SCRIPT_FARE as u32])],
    }
}

fn position_dat(child: bool) -> EventDat {
    let mut program = vec![OP_POSITION, 0];
    for reference in 0..4 {
        operand(&mut program, REFERENCE + reference);
    }
    program.extend([OP_POSITION, 1, OP_END]);
    let movement = block(
        program,
        vec![
            33_762,
            (-31_432i32) as u32,
            (-2_558i32) as u32,
            HEADING_EVENT_UNITS_PINNED,
        ],
    );
    if !child {
        return EventDat {
            blocks: vec![movement],
        };
    }
    let mut root = vec![OP_REQUEST_WAIT, 0];
    root.extend(ffxi_event::ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
    root.extend([1, OP_END]);
    let mut child = movement;
    child.actor = ZONE_PLAYER_ACTOR;
    child.event_ids = vec![0, u16::MAX];
    child.event_offsets = vec![0, 1];
    child.event_data.insert(0, OP_END);
    EventDat {
        blocks: vec![block(root, vec![]), child],
    }
}

/// research/XiEvents/OpCodes/0x0026.md: the event parks on a yield-forever
/// with nothing that can move it, so the session's liveness check must cancel
/// it.
fn stall_dat() -> EventDat {
    EventDat {
        blocks: vec![block(vec![0x26], vec![])],
    }
}

// vendor/server/src/map/packets/s2c/0x034_eventnum.h GP_SERV_COMMAND_EVENTNUM.
fn trigger(gil: i32) -> crate::event_dialog::EventTrigger {
    let mut body = [0u8; 48];
    body[0..4].copy_from_slice(&NPC.to_le_bytes());
    body[4..8].copy_from_slice(&gil.to_le_bytes());
    body[8..12].copy_from_slice(&FARE.to_le_bytes());
    body[36..38].copy_from_slice(&INDEX.to_le_bytes());
    body[38..40].copy_from_slice(&ZONE.to_le_bytes());
    body[40..42].copy_from_slice(&EVENT.to_le_bytes());
    body[44..46].copy_from_slice(&TEXT_ZONE.to_le_bytes());
    super::super::event_trigger(&framing::SubPacket {
        opcode: map::s2c::EVENTNUM,
        sequence: 0,
        data: &body,
    })
    .unwrap()
}

struct Host {
    dialog: DialogSession,
    pending: Vec<(u32, u16, u16)>,
    sequence: u16,
    position: Position,
    events: EventSender,
    receiver: tokio::sync::broadcast::Receiver<AgentEvent>,
    map: MapClient,
}
impl Host {
    /// Offline fixture socket: an ephemeral UDP bind with no server behind
    /// it; a tag send from Begin::AwaitServerAck just drops.
    async fn new(dat: EventDat, gil: i32) -> Self {
        let (events, receiver) = crate::event_bus::EventSender::channel(64);
        let map = MapClient::connect_with_local_sync(
            std::net::SocketAddr::from(([127, 0, 0, 1], 9)),
            [0u8; 20],
            "0.0.0.0:0",
        )
        .unwrap();
        let mut host = Self {
            dialog: crate::event_dialog::tests::contract_session(dat, ZONE, TEXT_ZONE),
            pending: vec![],
            sequence: u16::MAX,
            position: INITIAL,
            events,
            receiver,
            map,
        };
        host.begin(gil).await;
        host
    }
    async fn begin(&mut self, gil: i32) {
        self.dialog
            .set_player_position(event_position(self.position));
        let mut automatic = vec![];
        super::super::begin_server_event(
            &mut self.map,
            &mut self.sequence,
            0,
            ZONE,
            &mut self.dialog,
            trigger(gil),
            &self.events,
            &mut crate::event_dialog::CutsceneScope::default(),
            &mut self.pending,
            &mut automatic,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
        .await;
        assert!(
            automatic.is_empty(),
            "contract fixture must be driven, not auto-released"
        );
    }
    fn step(&mut self, drive: Drive) -> PreparedStep {
        prepare(
            &mut self.dialog,
            drive,
            ZONE,
            &mut self.pending,
            &mut self.sequence,
            &mut self.position,
            &self.events,
        )
        .unwrap()
    }
    fn packet(&mut self, opcode: u16, data: &[u8]) {
        receive(
            &mut self.dialog,
            &framing::SubPacket {
                opcode,
                sequence: 0,
                data,
            },
            PLAYER,
            self.position,
        );
    }
    fn event_ack(&mut self) {
        self.packet(
            map::s2c::EVENTUCOFF,
            &map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes(),
        );
    }
    fn position_ack(&mut self, player: u32, mode: PosMode) {
        if player == PLAYER && mode == PosMode::Clear {
            self.position = Position {
                pos: Vec3 {
                    x: -444.0,
                    y: 333.0,
                    z: 222.0,
                },
                ..INITIAL
            };
        }

        // vendor/server/src/map/packets/s2c/0x065_wpos2.h GP_SERV_COMMAND_WPOS2.
        let mut body = [0u8; 24];
        body[0..4].copy_from_slice(&ACCEPTED.pos.x.to_le_bytes());
        body[4..8].copy_from_slice(&ACCEPTED.pos.z.to_le_bytes());
        body[8..12].copy_from_slice(&ACCEPTED.pos.y.to_le_bytes());
        body[12..16].copy_from_slice(&player.to_le_bytes());
        body[18] = mode as u8;
        body[19] = ACCEPTED.heading;
        self.packet(map::s2c::WPOS2, &body);
    }
    fn waiting(&mut self) {
        let step = self.step(Drive::Tick(TICK));
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(packets(&step)
            .iter()
            .all(|p| p.opcode != map::c2s::EVENT_END));
        assert!(!self.pending.is_empty());
    }
    fn request(&mut self) {
        let step = self.step(Drive::Tick(TICK));
        assert!(matches!(step.advance, Advance::Waiting));
        let packets = packets(&step);
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].opcode, map::event_position_wire::OPCODE);
        assert_eq!(
            self.position, INITIAL,
            "requested position is not accepted yet"
        );
    }
}
fn packets(step: &PreparedStep) -> Vec<framing::SubPacket<'_>> {
    framing::walk_sub_packets(&step.payload)
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}
fn float(body: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(body[offset..offset + 4].try_into().unwrap())
}

async fn numeric_contract() {
    for gil in [0, FARE - 1, FARE, 1_300_000, i32::MAX] {
        let mut host = Host::new(affordability_dat(), gil).await;
        let initial = std::iter::from_fn(|| host.receiver.try_recv().ok())
            .find_map(|event| {
                if let AgentEvent::EventDialog { dialog } = event {
                    Some(dialog)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(initial.nums[0..2], [gil, FARE]);
        assert!(initial
            .prompt
            .as_ref()
            .unwrap()
            .contains(&format!("Balance {gil}, fare {FARE}")));
        let step = host.step(Drive::Choice(0));
        let Advance::Frame(frame) = step.advance else {
            panic!("missing decision frame")
        };
        let expected_fare = if gil < FARE { FARE } else { SCRIPT_FARE };
        assert_eq!(frame.nums[0..2], [gil, expected_fare]);
        assert!(frame.prompt.as_ref().unwrap().contains(if gil < FARE {
            "Insufficient:"
        } else {
            "Accepted:"
        }));
        assert!(frame
            .prompt
            .as_ref()
            .unwrap()
            .contains(&format!("fare {expected_fare}")));
    }
}
async fn nested_player_position_contract() {
    const OP_FACE: u8 = 0x39;
    const OP_SNAP: u8 = 0x37;
    const OP_REQUEST: u8 = 0x27;
    const OP_SLEEP: u8 = 0x6F;
    const FINAL_COORDS: [u32; 4] = [41_000, 52_000, 6_000, 0];
    for master_moves in [false, true] {
        let mut master = Vec::new();
        if master_moves {
            master.push(OP_SNAP);
            for index in 0..4 {
                operand(&mut master, REFERENCE + index);
            }
        }
        message(&mut master, 4);
        master.push(OP_FACE);
        operand(&mut master, REFERENCE + 8);
        master.push(OP_END);
        let child_offset = master.len() as u16;
        master.push(OP_SNAP);
        for index in 5..9 {
            operand(&mut master, REFERENCE + index);
        }
        master.push(OP_END);
        let mut references = vec![1_000, 2_000, 3_000, 0, 0];
        references.extend(FINAL_COORDS);
        let player = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![EVENT, 0],
            event_offsets: vec![0, child_offset],
            event_data: master,
            references,
        };
        let mut sibling = vec![OP_SLEEP, OP_REQUEST, 0];
        sibling.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        sibling.extend([1, OP_END]);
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
        assert!(!super::super::should_release_on_walkaway(
            true,
            host.dialog.controls_player_position(),
            Some(super::super::EVENT_WALKAWAY_YALMS + 1.0),
        ));
        let step = host.step(Drive::Choice(0));
        assert!(matches!(step.advance, Advance::Ended { .. }));
        let packets = packets(&step);
        let position = packets
            .iter()
            .rev()
            .find(|p| p.opcode == map::c2s::POS)
            .unwrap();
        assert_eq!(
            [
                float(position.data, 0),
                float(position.data, 4),
                float(position.data, 8)
            ],
            [41.0, 6.0, 52.0]
        );
    }
}

async fn timed_prompt_nested_movement_contract() {
    const OP_SNAP: u8 = 0x37;
    const OP_REQUEST: u8 = 0x27;
    const OP_SLEEP: u8 = 0x6F;
    const OP_SMOVE: u8 = 0x31;
    const OP_SPEED: u8 = 0x32;
    let mut program = Vec::new();
    message(&mut program, 0);
    message(&mut program, 1);
    program.push(OP_END);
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
    program.extend([OP_SMOVE, 1, OP_END]);
    let player = EventBlock {
        actor: ZONE_PLAYER_ACTOR,
        event_ids: vec![EVENT, 0],
        event_offsets: vec![0, child_offset],
        event_data: program,
        references: vec![3, 0, 0, 41_000, 600, 40],
    };
    let mut request = vec![OP_SLEEP, OP_REQUEST, 0];
    request.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
    request.extend([1, OP_END]);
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
    let step = host.step(Drive::Tick(1.0));
    assert!(
        matches!(step.advance, Advance::Waiting),
        "timed frame remains displayed"
    );
    assert!(
        host.position.pos.x > before.pos.x,
        "nested player movement advances during narration"
    );
    assert!(packets(&step)
        .iter()
        .any(|packet| packet.opcode == map::c2s::POS));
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

async fn acknowledgement_contract() {
    for child in [false, true] {
        for position_first in [false, true] {
            for mode in [PosMode::Event, PosMode::Clear] {
                let mut host = Host::new(position_dat(child), 1_300_000).await;
                host.request();
                host.position_ack(PLAYER + 1, PosMode::Event);
                host.waiting();
                if position_first {
                    host.position_ack(PLAYER, mode);
                    host.position_ack(PLAYER, mode);
                } else {
                    host.event_ack();
                    host.event_ack();
                }
                host.waiting();
                if position_first {
                    assert_eq!(
                        host.position,
                        if mode == PosMode::Event {
                            ACCEPTED
                        } else {
                            INITIAL
                        }
                    );
                    host.position = Position {
                        pos: Vec3 {
                            x: -999.0,
                            y: 777.0,
                            z: 555.0,
                        },
                        ..INITIAL
                    };
                    host.event_ack();
                } else {
                    host.position_ack(PLAYER, mode);
                }
                let step = host.step(Drive::Tick(TICK));
                let step = if child {
                    // The caller polls absence after the child retires on this pass.
                    assert!(matches!(step.advance, Advance::Waiting));
                    assert!(packets(&step)
                        .iter()
                        .all(|packet| packet.opcode != map::c2s::EVENT_END));
                    host.step(Drive::Tick(TICK))
                } else {
                    step
                };
                assert!(matches!(step.advance, Advance::Ended { .. }));
                let packets = packets(&step);
                assert_eq!(
                    packets.iter().map(|p| p.opcode).collect::<Vec<_>>(),
                    [map::c2s::POS, map::c2s::EVENT_END]
                );
                let expected = if mode == PosMode::Event {
                    ACCEPTED
                } else {
                    INITIAL
                };
                assert_eq!(
                    [
                        float(packets[0].data, 0),
                        float(packets[0].data, 4),
                        float(packets[0].data, 8)
                    ],
                    [expected.pos.x, expected.pos.z, expected.pos.y]
                );
                assert_eq!(packets[0].data[16], expected.heading);
                assert_eq!(host.position, expected);
                assert_eq!(packets[1].sequence, packets[0].sequence.wrapping_add(1));
                assert_eq!(step.datagram_id, packets[1].sequence);
                assert_eq!(
                    u32::from_le_bytes(packets[1].data[0..4].try_into().unwrap()),
                    NPC
                );
                assert_eq!(
                    u16::from_le_bytes(packets[1].data[8..10].try_into().unwrap()),
                    INDEX
                );
                assert_eq!(
                    u16::from_le_bytes(packets[1].data[14..16].try_into().unwrap()),
                    EVENT
                );
                assert!(host.pending.is_empty());
                assert!(host.dialog.active_end().is_none());
            }
        }
    }
}
async fn server_reply_contract() {
    // research/XiEvents/OpCodes/0x00B2.md CodeREQPBX.
    const OP_DELIVERY: u8 = 0xB2;
    for show_message in [false, true] {
        let mut host = if show_message {
            let mut program = vec![OP_DELIVERY, 1];
            message(&mut program, 0);
            program.push(OP_END);
            Host::new(
                EventDat {
                    blocks: vec![block(program, vec![0])],
                },
                FARE,
            )
            .await
        } else {
            let mut dat = position_dat(false);
            let program = &mut dat.blocks[0].event_data;
            assert_eq!(program.pop(), Some(OP_END));
            program.extend([OP_DELIVERY, 1, OP_END]);
            let mut host = Host::new(dat, FARE).await;
            host.request();
            host.position_ack(PLAYER, PosMode::Event);
            host.event_ack();
            assert!(matches!(
                host.step(Drive::Tick(TICK)).advance,
                Advance::AwaitServerAck(_)
            ));
            host
        };
        assert_eq!(
            host.dialog.pending_tag(),
            Some(ffxi_event::PendingTag::DeliveryOpen)
        );
        // vendor/server/src/map/packets/s2c/0x04b_pbx_result.h GP_SERV_COMMAND_PBX_RESULT.
        let mut body = [0u8; 16];
        body[0] = map::pbx::command::DELI_OPEN;
        body[8] = map::pbx::result::OK;
        let packet = framing::SubPacket {
            opcode: map::s2c::PBX_RESULT,
            sequence: 0,
            data: &body,
        };
        assert!(server_ack_matches(&mut host.dialog, &packet));
        let step = host.step(Drive::ServerAck);
        let emitted = packets(&step);
        if show_message {
            assert!(matches!(step.advance, Advance::Frame(_)));
            assert!(emitted.is_empty());
        } else {
            assert!(matches!(step.advance, Advance::Ended { .. }));
            assert_eq!(
                emitted.iter().map(|p| p.opcode).collect::<Vec<_>>(),
                [map::c2s::POS, map::c2s::EVENT_END]
            );
            assert_eq!(step.datagram_id, emitted[1].sequence);
            assert!(host.pending.is_empty());
        }
        assert!(!server_ack_matches(&mut host.dialog, &packet));
    }
}

async fn submap_reply_contract() {
    const OP_SUBMAP: u8 = 0xA6;
    const MAP_NUMBER: u32 = 400;
    let mut program = vec![OP_SUBMAP, 0, OP_SUBMAP, 2];
    operand(&mut program, WORK_GIL);
    message(&mut program, 0);
    program.push(OP_END);
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(program, vec![0])],
        },
        FARE,
    )
    .await;
    assert_eq!(
        host.dialog.pending_tag(),
        Some(ffxi_event::PendingTag::SubMapNum)
    );
    let generic_body = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
    let generic_ack = framing::SubPacket {
        opcode: map::s2c::EVENTUCOFF,
        sequence: 0,
        data: &generic_body,
    };
    assert!(!server_ack_matches(&mut host.dialog, &generic_ack));
    assert_eq!(
        host.dialog.pending_tag(),
        Some(ffxi_event::PendingTag::SubMapNum)
    );
    let request = super::super::codec::build_subpacket_reqsubmapnum(0);
    let request = framing::walk_sub_packets(&request).next().unwrap().unwrap();
    assert_eq!(request.opcode, map::c2s::REQSUBMAPNUM);
    let body = MAP_NUMBER.to_le_bytes();
    let packet = framing::SubPacket {
        opcode: map::s2c::REQSUBMAPNUM,
        sequence: 0,
        data: &body,
    };
    assert!(server_ack_matches(&mut host.dialog, &packet));
    let step = host.step(Drive::ServerAck);
    let Advance::Frame(frame) = step.advance else {
        panic!("submap reply did not resume")
    };
    assert_eq!(frame.nums[0], MAP_NUMBER as i32);
    assert!(!server_ack_matches(&mut host.dialog, &packet));
}

async fn submap_reply_cancellation_diagnostic_contract() {
    const OP_SUBMAP: u8 = 0xA6;
    const OP_UNSUPPORTED_FRIENDPASS: u8 = 0x87;
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(
                vec![OP_SUBMAP, 0, OP_UNSUPPORTED_FRIENDPASS, 0, OP_END],
                vec![],
            )],
        },
        FARE,
    )
    .await;
    let body = 0u32.to_le_bytes();
    let packet = framing::SubPacket {
        opcode: map::s2c::REQSUBMAPNUM,
        sequence: 0,
        data: &body,
    };
    assert!(server_ack_matches(&mut host.dialog, &packet));
    let step = host.step(Drive::ServerAck);
    let Advance::Ended { error, .. } = step.advance else {
        panic!("unsupported reply continuation did not cancel")
    };
    assert!(error.is_some());
    let (events, mut receiver) = crate::event_bus::EventSender::channel(16);
    let mut scope = crate::event_dialog::CutsceneScope::default();
    super::finish_server_ack(error, &mut scope, &events);
    assert!(matches!(receiver.try_recv(), Ok(AgentEvent::Error { .. })));
    assert!(matches!(receiver.try_recv(), Ok(AgentEvent::EventEnded)));
}

async fn registration_reply_contract() {
    const OP_REGISTRATION: u8 = 0xA7;
    const OP_TAG: u8 = 0x43;
    const RESULT: u16 = 4;
    for result_first in [true, false] {
        let mut program = vec![OP_REGISTRATION, 0, OP_REGISTRATION, 1];
        operand(&mut program, WORK_GIL);
        program.extend([OP_TAG, 0, OP_TAG, 1]);
        message(&mut program, 0);
        program.push(OP_END);
        let mut host = Host::new(
            EventDat {
                blocks: vec![block(program, vec![0])],
            },
            FARE,
        )
        .await;
        let generic = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
        let generic_packet = framing::SubPacket {
            opcode: map::s2c::EVENTUCOFF,
            sequence: 0,
            data: &generic,
        };
        // vendor/server/src/map/packets/s2c/0x0bf_registration.h GP_SERV_COMMAND_REGISTRATION::PacketData.
        let mut body = [0; 24];
        body[2..4].copy_from_slice(&RESULT.to_le_bytes());
        body[8..12].copy_from_slice(&(u32::from(INDEX) + 1).to_le_bytes());
        assert!(!server_ack_matches(
            &mut host.dialog,
            &framing::SubPacket {
                opcode: map::s2c::REGISTRATION,
                sequence: 0,
                data: &body,
            }
        ));
        body[8..12].copy_from_slice(&u32::from(INDEX).to_le_bytes());
        let result_packet = framing::SubPacket {
            opcode: map::s2c::REGISTRATION,
            sequence: 0,
            data: &body,
        };
        let packets = if result_first {
            [&result_packet, &generic_packet]
        } else {
            [&generic_packet, &result_packet]
        };
        assert!(!server_ack_matches(&mut host.dialog, packets[0]));
        assert!(server_ack_matches(&mut host.dialog, packets[1]));
        let step = host.step(Drive::ServerAck);
        assert!(matches!(
            step.advance,
            Advance::AwaitServerAck(ffxi_event::PendingTag::SendTag { .. })
        ));
        assert!(!server_ack_matches(&mut host.dialog, &result_packet));
        assert!(server_ack_matches(&mut host.dialog, &generic_packet));
        let release = host.step(Drive::ServerAck);
        assert!(matches!(release.advance, Advance::Waiting));
        assert!(release.payload.is_empty());
        let step = host.step(Drive::Tick(0.0));
        let Advance::Frame(frame) = step.advance else {
            panic!("second request did not resume")
        };
        assert_eq!(frame.nums[0], i32::from(RESULT));
    }
}

async fn progressing_child_wait_does_not_timeout_contract() {
    const OP_WAIT: u8 = 0x1C;
    const WAIT_FRAMES: u32 = 1200;
    let mut child = block(vec![OP_WAIT, 0, 0x80, OP_END], vec![WAIT_FRAMES]);
    child.actor = ZONE_PLAYER_ACTOR;
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(vec![OP_END], vec![]), child],
        },
        FARE,
    )
    .await;
    host.waiting();
    host.dialog
        .age_liveness_for_test(std::time::Duration::from_secs(10));
    host.waiting();
}

async fn owner_child_server_acknowledgement_contract() {
    const OP_WAIT: u8 = 0x1C;
    const OP_SEND_TAG: u8 = 0x43;
    const WAIT_FRAMES: u32 = 1;
    let mut program = vec![OP_WAIT];
    operand(&mut program, REFERENCE);
    program.extend([OP_SEND_TAG, 0, OP_SEND_TAG, 1]);
    message(&mut program, 1);
    program.push(OP_END);
    let mut child = block(program, vec![WAIT_FRAMES, 0]);
    child.actor = ZONE_PLAYER_ACTOR;
    let mut master = vec![OP_SET];
    operand(&mut master, WORK_FARE);
    operand(&mut master, REFERENCE);
    master.push(OP_END);
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(master, vec![0]), child],
        },
        FARE,
    )
    .await;
    let release = host.step(Drive::Tick(TICK));
    assert!(matches!(release.advance, Advance::Waiting));
    assert!(packets(&release).is_empty());
    let step = host.step(Drive::Tick(0.0));
    assert!(matches!(
        step.advance,
        Advance::AwaitServerAck(ffxi_event::PendingTag::SendTag { end_para: 0 })
    ));
    pending_tag_wire_contract(&mut host).await;
    let generic_ack = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
    assert!(server_ack_matches(
        &mut host.dialog,
        &framing::SubPacket {
            opcode: map::s2c::EVENTUCOFF,
            sequence: 0,
            data: &generic_ack,
        }
    ));
    let release = host.step(Drive::ServerAck);
    assert!(matches!(release.advance, Advance::Waiting));
    assert!(packets(&release).is_empty());
    let step = host.step(Drive::Tick(0.0));
    assert!(matches!(step.advance, Advance::Frame(_)));
    let step = host.step(Drive::Choice(0));
    assert!(matches!(step.advance, Advance::Ended { .. }));
    assert!(host.dialog.active_end().is_none());
}

// vendor/server/src/map/packets/s2c/0x00a_login.h GP_SERV_COMMAND_LOGIN and GP_SERV_POS_HEAD.
async fn pending_tag_wire_contract(host: &mut Host) {
    use ffxi_proto::decode::ServerLogin;
    const LOGIN_BODY_LEN: usize = ServerLogin::WEATHER_NUMBER_OFFSET;
    const STATUS_EVENT_PINNED_VALUE: u8 = 4;
    const STATUS_PINNED_OFFSET: usize = 27;
    const ZONE_PINNED_OFFSET: usize = 44;
    const EVENT_ZONE_PINNED_OFFSET: usize = 0x5E;
    const EVENT_ID_PINNED_OFFSET: usize = 0x60;
    const PLAYER_INDEX_PINNED_VALUE: u16 = 1024;
    const EVENT_ZONE_PINNED_VALUE: u16 = 231;
    const EVENT_ID_PINNED_VALUE: u16 = 878;
    const SEED: [u8; 20] = [0; 20];
    let mut login_body = vec![0; LOGIN_BODY_LEN];
    login_body[..4].copy_from_slice(&PLAYER.to_le_bytes());
    login_body[4..6].copy_from_slice(&PLAYER_INDEX_PINNED_VALUE.to_le_bytes());
    login_body[STATUS_PINNED_OFFSET] = STATUS_EVENT_PINNED_VALUE;
    login_body[ZONE_PINNED_OFFSET..ZONE_PINNED_OFFSET + 4]
        .copy_from_slice(&u32::from(EVENT_ZONE_PINNED_VALUE).to_le_bytes());
    login_body[EVENT_ZONE_PINNED_OFFSET..EVENT_ZONE_PINNED_OFFSET + 2]
        .copy_from_slice(&EVENT_ZONE_PINNED_VALUE.to_le_bytes());
    login_body[EVENT_ID_PINNED_OFFSET..EVENT_ID_PINNED_OFFSET + 2]
        .copy_from_slice(&EVENT_ID_PINNED_VALUE.to_le_bytes());
    let login = ServerLogin::decode(&login_body).unwrap();
    let event = login.zone_in_event.unwrap();
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    host.map = MapClient::connect_with_local(address, SEED, "127.0.0.1:0")
        .await
        .unwrap();
    let previous = crate::map_client::BOOTSTRAP_SUB_SYNC;
    let mut sequence = previous.wrapping_add(1);
    super::super::send_pending_tag(
        &mut host.map,
        &mut sequence,
        previous,
        login.zone_no,
        login.unique_no,
        login.act_index,
        event.event_para,
        &ffxi_event::PendingTag::SendTag { end_para: 0 },
    )
    .await;
    let mut bytes = vec![0; map::MAX_DATAGRAM];
    let (size, peer) = server.recv_from(&mut bytes).await.unwrap();
    bytes.truncate(size);
    let decoded = host.map.decode_datagram(bytes, address).unwrap();
    let header = u16::from_le_bytes(decoded[..2].try_into().unwrap());
    let packet = framing::walk_sub_packets(&decoded[framing::FFXI_HEADER_SIZE..])
        .next()
        .unwrap()
        .unwrap();
    // vendor/server/src/map/map_networking.cpp MapNetworking::parse.
    assert!(previous < packet.sequence && packet.sequence <= header);
    assert_eq!(packet.opcode, map::c2s::EVENT_END);
    assert_eq!(
        u32::from_le_bytes(packet.data[..4].try_into().unwrap()),
        login.unique_no
    );
    assert_eq!(
        u16::from_le_bytes(packet.data[8..10].try_into().unwrap()),
        login.act_index
    );
    assert_eq!(
        u16::from_le_bytes(packet.data[10..12].try_into().unwrap()),
        map::c2s::event_end_mode::UPDATE_PENDING
    );
    assert_eq!(
        u16::from_le_bytes(packet.data[12..14].try_into().unwrap()),
        event.event_num
    );
    assert_eq!(
        u16::from_le_bytes(packet.data[14..16].try_into().unwrap()),
        event.event_para
    );
    let ack_body = map::event_position_wire::EVENT_RECV_PENDING.to_le_bytes();
    let ack_size = framing::subpacket_size_words(framing::SUBPACKET_HEADER_SIZE + ack_body.len());
    let mut ack = framing::subpacket_header_word(map::s2c::EVENTUCOFF, ack_size)
        .to_le_bytes()
        .to_vec();
    ack.extend(previous.to_le_bytes());
    ack.extend(ack_body);
    let sender = MapClient::connect_with_local(peer, SEED, "127.0.0.1:0")
        .await
        .unwrap();
    sender.send_encrypted(&ack, previous, header).await.unwrap();
    let received = host.map.recv_decrypted().await.unwrap();
    let ack = framing::walk_sub_packets(&received[framing::FFXI_HEADER_SIZE..])
        .next()
        .unwrap()
        .unwrap();
    assert!(server_ack_matches(&mut host.dialog, &ack));
}

async fn abort_contract() {
    let mut replaced = Host::new(position_dat(false), FARE).await;
    replaced.begin(FARE).await;
    replaced.request();

    for queued_ack in [false, true] {
        let mut host = Host::new(position_dat(true), FARE).await;
        if queued_ack {
            host.request();
            host.position_ack(PLAYER, PosMode::Event);
        }
        let step = host.step(Drive::Cancel);
        assert!(matches!(step.advance, Advance::Ended { .. }));
        assert_eq!(
            packets(&step).iter().map(|p| p.opcode).collect::<Vec<_>>(),
            [map::c2s::EVENT_END]
        );
        assert_eq!(host.position, INITIAL);
        assert!(host.dialog.drain_scene_actions(&DrivePermit(())).is_empty());
    }
    let mut host = Host::new(position_dat(false), FARE).await;
    host.request();
    host.position_ack(PLAYER, PosMode::Event);
    host.packet(
        map::s2c::EVENTUCOFF,
        &map::eventucoff_mode::CANCEL_EVENT.to_le_bytes(),
    );
    assert!(host.dialog.active_end().is_none());
    assert!(host.dialog.drain_scene_actions(&DrivePermit(())).is_empty());
    host.begin(FARE).await;
    host.request();
    assert_eq!(host.position, INITIAL);
}

/// Every [`ActionKind`] paired with the answer
/// vendor/server/src/map/packets/c2s/0x01a_action.cpp
/// GP_CLI_COMMAND_ACTION::validate gives it under BlockedState::InEvent.
fn action_kinds() -> Vec<(ActionKind, bool)> {
    vec![
        (ActionKind::Attack, true),
        (
            ActionKind::CastMagic {
                spell_id: 1,
                pos_x: 0.0,
                pos_y: 0.0,
                pos_z: 0.0,
            },
            true,
        ),
        (ActionKind::JobAbility { ability_id: 1 }, true),
        (ActionKind::Shoot, true),
        (ActionKind::Weaponskill { skill_id: 1 }, true),
        (ActionKind::MonsterSkill { skill_id: 1 }, true),
        (ActionKind::Fish, true),
        (ActionKind::Mount { mount_id: 0 }, true),
        (ActionKind::Talk, false),
        (ActionKind::AttackOff, false),
        (ActionKind::Help, false),
        (ActionKind::HomepointMenu { status_id: 0 }, false),
        (ActionKind::Assist, false),
        (ActionKind::RaiseMenu { accept: true }, false),
        (ActionKind::ChangeTarget, false),
        (ActionKind::ChocoboDig, false),
        (ActionKind::Dismount, false),
        (ActionKind::TractorMenu { accept: true }, false),
        (ActionKind::SendResRdy, false),
        (ActionKind::Quarry, false),
        (ActionKind::Sprint, false),
        (ActionKind::Scout, false),
        (ActionKind::Blockaid { status_id: 0 }, false),
    ]
}

/// Drive a fixture event to its end, asserting it emits 0x05B EVENT_END and
/// releases the in-event state.
/// vendor/server/src/map/packets/c2s/0x05b_eventend.cpp
fn end_event(host: &mut Host) {
    let step = host.step(Drive::Cancel);
    assert!(matches!(step.advance, Advance::Ended { .. }));
    assert_eq!(
        packets(&step).iter().map(|p| p.opcode).collect::<Vec<_>>(),
        [map::c2s::EVENT_END]
    );
    assert!(
        !super::super::in_event(&host.dialog, &host.pending),
        "EVENT_END released the event"
    );
}

/// vendor/server/src/map/packets/c2s/0x01a_action.cpp
/// GP_CLI_COMMAND_ACTION::validate refuses Attack, CastMagic, JobAbility,
/// Shoot, Weaponskill, MonsterSkill, Fish and Mount while the character is
/// InEvent, so the client must not spend a 0x01A on one until its 0x05B
/// EVENT_END has gone out.
async fn action_event_gate_contract() {
    const ACTION_ID: std::ops::Range<usize> = 10..12;

    let mut host = Host::new(position_dat(true), FARE).await;
    let open = super::super::in_event(&host.dialog, &host.pending);
    assert!(open, "the fixture event is open before its EVENT_END");
    for (kind, blocked) in action_kinds() {
        let encoded = super::super::build_subpacket_action(0, NPC, INDEX, &kind, open);
        assert_eq!(encoded.is_err(), blocked, "{kind:?} while InEvent");
        if let Ok(packet) = encoded {
            assert_eq!(
                u16::from_le_bytes(packet[ACTION_ID].try_into().unwrap()),
                kind.action_id()
            );
        }
    }

    end_event(&mut host);
    let released = super::super::in_event(&host.dialog, &host.pending);
    for (kind, _) in action_kinds() {
        let packet = super::super::build_subpacket_action(0, NPC, INDEX, &kind, released)
            .unwrap_or_else(|reason| panic!("{kind:?} after EVENT_END: {reason}"));
        assert_eq!(
            framing::walk_sub_packets(&packet)
                .next()
                .unwrap()
                .unwrap()
                .opcode,
            map::c2s::ACTION
        );
    }
}

/// vendor/server/src/map/packets/c2s/0x03a_item_stack.cpp
/// GP_CLI_COMMAND_ITEM_STACK::validate refuses the sort while InEvent and
/// accepts only a container id PacketValidator::isValidContainer admits.
async fn item_stack_gate_contract() {
    use ffxi_proto::map::container;
    const CATEGORY: std::ops::Range<usize> = 4..8;

    let mut host = Host::new(position_dat(true), FARE).await;
    let open = super::super::in_event(&host.dialog, &host.pending);
    assert!(open, "the fixture event is open before its EVENT_END");
    for container in 0..=container::MAX_CONTAINER_ID {
        assert!(
            super::super::build_subpacket_item_stack(0, container, open).is_err(),
            "container {container} while InEvent"
        );
    }

    end_event(&mut host);
    let released = super::super::in_event(&host.dialog, &host.pending);
    for container in 0..container::MAX_CONTAINER_ID {
        let packet = super::super::build_subpacket_item_stack(0, container, released)
            .unwrap_or_else(|reason| panic!("container {container}: {reason}"));
        assert_eq!(
            u32::from_le_bytes(packet[CATEGORY].try_into().unwrap()),
            u32::from(container)
        );
    }
    for container in [container::MAX_CONTAINER_ID, u8::MAX] {
        assert!(
            super::super::build_subpacket_item_stack(0, container, released).is_err(),
            "container {container} is not a storage the server owns"
        );
    }
}

/// vendor/server/src/map/packets/c2s/0x015_pos.cpp GP_CLI_COMMAND_POS::process
/// discards the update when x, y or z is not finite.
fn pos_finite_contract() {
    const HEADING: u8 = 192;
    const FINITE: [f32; 3] = [33.762, -31.432, -2.558];

    let packet = build_subpacket_pos(0, FINITE[0], FINITE[1], FINITE[2], HEADING, 0)
        .expect("a finite position is sendable");
    assert_eq!(
        [float(&packet, 4), float(&packet, 12), float(&packet, 8)],
        FINITE
    );

    for poison in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..FINITE.len() {
            let mut coords = FINITE;
            coords[axis] = poison;
            assert!(
                build_subpacket_pos(0, coords[0], coords[1], coords[2], HEADING, 0).is_none(),
                "{poison} on axis {axis} must not reach the wire"
            );
        }
    }
}

/// A stalled event cancels itself in the tick that detects the stall: the
/// 0x05B carries the cancel EndPara and the cutscene scope closes as a cancel
/// in the same tick.
/// vendor/server/src/map/packets/c2s/0x05b_eventend.cpp
async fn stall_contract() {
    let mut host = Host::new(stall_dat(), FARE).await;
    host.waiting();
    host.dialog
        .age_liveness_for_test(std::time::Duration::from_secs(3));
    let step = host.step(Drive::Tick(TICK));
    let Advance::Ended {
        end_para, error, ..
    } = &step.advance
    else {
        panic!("the stalled event must end");
    };
    assert_eq!(*end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
    let Some(line) = error else {
        panic!("the stall must carry the cancel line");
    };
    assert!(
        line.starts_with("Cutscene error: event 221 in zone 248 stalled at 0x26"),
        "{line}"
    );
    assert!(line.contains("no opcode can advance"), "{line}");
    assert!(line.ends_with("; cancelled."), "{line}");

    // The 0x05B that ends the event server-side rides the same tick, with the
    // cancel EndPara in its choice word.
    let end = packets(&step)
        .into_iter()
        .find(|p| p.opcode == map::c2s::EVENT_END)
        .expect("the stall ends the event server-side");
    assert_eq!(
        u32::from_le_bytes(end.data[4..8].try_into().unwrap()),
        ffxi_event::EVENT_CANCELLED_END_PARA,
        "the 0x05B carries the cancel EndPara"
    );
    assert!(host.pending.is_empty());
    assert!(host.dialog.active_end().is_none());

    // The keepalive closes the scope as a cancel in the same tick.
    let mut scope = crate::event_dialog::CutsceneScope::default();
    scope.start(
        crate::event_dialog::agent_event_id(NPC, EVENT),
        &host.events,
    );
    scope.end(
        crate::event_dialog::EventSessionExit::Cancelled,
        &host.events,
    );
    let drained = std::iter::from_fn(|| host.receiver.try_recv().ok()).collect::<Vec<_>>();
    assert!(
        drained
            .iter()
            .any(|event| matches!(event, AgentEvent::CutsceneEnded)),
        "CutsceneEnded follows the cancel: {drained:?}"
    );
}

/// bootstrap_acceptance_contract blocks on its own current-thread runtime,
/// so it must run outside an active tokio context.
#[test]
fn ferry_and_bootstrap_contracts_hold() {
    super::super::tests::ferry_packet_state_contract();
    super::super::tests::bootstrap_acceptance_contract();
    super::super::tests::bootstrap_enterzone_contract();
}

#[tokio::test]
async fn event_state_contract() {
    numeric_contract().await;
    nested_player_position_contract().await;
    timed_prompt_nested_movement_contract().await;
    acknowledgement_contract().await;
    server_reply_contract().await;
    submap_reply_contract().await;
    submap_reply_cancellation_diagnostic_contract().await;
    registration_reply_contract().await;
    progressing_child_wait_does_not_timeout_contract().await;
    owner_child_server_acknowledgement_contract().await;
    abort_contract().await;
    action_event_gate_contract().await;
    item_stack_gate_contract().await;
    pos_finite_contract();
    stall_contract().await;
}

#[tokio::test]
async fn overlapping_server_triggers_preserve_the_original_event() {
    for opcode in [map::s2c::EVENT, map::s2c::EVENTSTR, map::s2c::EVENTNUM] {
        for different in [false, true] {
            let mut host = Host::new(affordability_dat(), FARE).await;
            while host.receiver.try_recv().is_ok() {}
            let original = host.dialog.active_end();
            let pending = host.pending.clone();
            let sequence = host.sequence;
            let mut body = vec![0; 108];
            let actor = NPC + u32::from(different);
            let event = EVENT + u16::from(different);
            body[..4].copy_from_slice(&actor.to_le_bytes());
            let offset = if opcode == map::s2c::EVENTNUM { 36 } else { 4 };
            body[offset..offset + 2].copy_from_slice(&INDEX.to_le_bytes());
            body[offset + 2..offset + 4].copy_from_slice(&ZONE.to_le_bytes());
            body[offset + 4..offset + 6].copy_from_slice(&event.to_le_bytes());
            if opcode != map::s2c::EVENTSTR {
                body[offset + 8..offset + 10].copy_from_slice(&TEXT_ZONE.to_le_bytes());
            }
            let trigger = super::super::event_trigger(&framing::SubPacket {
                opcode,
                sequence: 0,
                data: &body,
            })
            .unwrap();
            let mut scope = crate::event_dialog::CutsceneScope::default();
            scope.start(
                crate::event_dialog::agent_event_id(NPC, EVENT),
                &host.events,
            );
            while host.receiver.try_recv().is_ok() {}
            let mut automatic = vec![];
            super::super::begin_server_event(
                &mut host.map,
                &mut host.sequence,
                0,
                ZONE,
                &mut host.dialog,
                trigger,
                &host.events,
                &mut scope,
                &mut host.pending,
                &mut automatic,
                &std::collections::HashMap::new(),
                &std::collections::HashMap::new(),
            )
            .await;
            assert_eq!(host.dialog.active_end(), original, "opcode {opcode:#x}");
            assert_eq!(host.pending, pending);
            assert!(automatic.is_empty());
            assert_eq!(host.sequence, sequence);
            assert!(host.receiver.try_recv().is_err());
            scope.start(0, &host.events);
            assert!(
                host.receiver.try_recv().is_err(),
                "the existing scope stays open"
            );
            let decision = host.step(Drive::Choice(0));
            assert!(matches!(decision.advance, Advance::Frame(_)));
            let end = host.step(Drive::Choice(0));
            assert!(matches!(end.advance, Advance::Ended { end_para: 0, .. }));
            let encoded = packets(&end);
            assert_eq!(encoded.len(), 1);
            assert_eq!(encoded[0].opcode, map::c2s::EVENT_END);
            assert_eq!(
                u32::from_le_bytes(encoded[0].data[..4].try_into().unwrap()),
                NPC
            );
            assert!(host.pending.is_empty());
            assert!(prepare(
                &mut host.dialog,
                Drive::Tick(TICK),
                ZONE,
                &mut host.pending,
                &mut host.sequence,
                &mut host.position,
                &host.events,
            )
            .is_none());
            host.begin(FARE).await;
            assert_eq!(host.dialog.active_end(), original);
            assert_eq!(host.pending, pending);
        }
    }
}

#[tokio::test]
async fn rejected_trigger_does_not_drain_existing_cues_or_send_another_tag() {
    for tag in [false, true] {
        let mut program = vec![0x6F, 0x67, 0, 0, 0, 0];
        if tag {
            program.extend([0x43, 0, 0x43, 1]);
        } else {
            message(&mut program, 0);
        }
        program.push(OP_END);
        let mut host = Host::new(
            EventDat {
                blocks: vec![block(program, vec![0])],
            },
            FARE,
        )
        .await;
        while host.receiver.try_recv().is_ok() {}
        let release = host.dialog.step(Drive::Tick(1.0), &DrivePermit(()));
        assert!(matches!(release, Advance::Waiting));
        assert!(host.dialog.take_cues().is_empty());
        let advance = host.dialog.step(Drive::Tick(0.0), &DrivePermit(()));
        if tag {
            assert!(matches!(advance, Advance::AwaitServerAck(_)));
        } else {
            assert!(matches!(advance, Advance::Frame(_)));
        }
        let pending = host.pending.clone();
        let sequence = host.sequence;
        let traffic = host.map.traffic_totals();
        let mut automatic = vec![];
        super::super::begin_server_event(
            &mut host.map,
            &mut host.sequence,
            0,
            ZONE,
            &mut host.dialog,
            trigger(FARE),
            &host.events,
            &mut crate::event_dialog::CutsceneScope::default(),
            &mut host.pending,
            &mut automatic,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
        .await;
        assert_eq!(host.map.traffic_totals(), traffic);
        assert_eq!(host.sequence, sequence);
        assert_eq!(host.pending, pending);
        assert!(automatic.is_empty());
        assert!(host.receiver.try_recv().is_err());
        assert!(matches!(
            host.dialog.take_cues().as_slice(),
            [ResolvedCue::Scene(crate::state::CutsceneCue::HudHide {
                hide: true
            })]
        ));
        assert!(host.dialog.take_cues().is_empty());
    }
}

#[tokio::test]
async fn actor_placement_packets_supply_dispatch_order_before_the_next_pass() {
    let mut source = vec![0x6F, 0x27, 8];
    source.extend((NPC + 1).to_le_bytes());
    source.extend([1, OP_END]);
    let mut child = vec![OP_END, 0x67, 0, 0, 0, 0, OP_END];
    let mut target = block(std::mem::take(&mut child), vec![]);
    target.actor = NPC + 1;
    target.event_ids = vec![0xffff, 0xffff];
    target.event_offsets = vec![0, 1];
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(source, vec![]), target],
        },
        FARE,
    )
    .await;
    while host.receiver.try_recv().is_ok() {}
    let mut body = [0; 40];
    body[..4].copy_from_slice(&(NPC + 1).to_le_bytes());
    body[4..6].copy_from_slice(&1u16.to_le_bytes());
    host.packet(map::s2c::CHAR_NPC, &body);
    let first = host.step(Drive::Tick(1.0));
    assert!(matches!(first.advance, Advance::Waiting));
    assert!(
        first.cues.is_empty(),
        "the earlier target waits for another pass"
    );
    let insertion = host.step(Drive::Tick(TICK));
    assert!(matches!(insertion.advance, Advance::Waiting));
    assert!(insertion.cues.is_empty());
    let second = host.step(Drive::Tick(TICK));
    assert!(matches!(second.advance, Advance::Ended { .. }));
    assert!(matches!(
        second.cues.as_slice(),
        [ResolvedCue::Scene(crate::state::CutsceneCue::HudHide {
            hide: true
        })]
    ));
}

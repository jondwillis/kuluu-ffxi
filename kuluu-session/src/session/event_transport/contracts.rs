use super::*;
use crate::event_bus::EventSender;
use crate::map_client::MapClient;
use crate::state::{ActionKind, ChatChannel, ChatLine};
use crate::test_support::ZONE;
use ffxi_dat::event_dat::{EventBlock, EventDat, ZONE_PLAYER_ACTOR};
use ffxi_proto::{decode::PosMode, framing, map};

const PLAYER: u32 = 17_455_719;
/// The retail NPC these fixtures key off; other session tests name the same
/// actor, so the id is importable rather than re-typed.
pub(crate) const NPC: u32 = 17_793_078;
pub(super) const INDEX: u16 = 54;
pub(super) const EVENT: u16 = 221;
// The fixtures send EventNum2 equal to EventNum, as LSB does.
const TEXT_ZONE: u16 = ZONE;
pub(super) const TICK: f32 = 0.2;
pub(super) const FARE: i32 = 100;
const SCRIPT_FARE: i32 = 200;
pub(super) const INITIAL: Position = Position {
    pos: Vec3 {
        x: 1.25,
        y: -2.5,
        z: 3.75,
    },
    heading: 32,
    speed: 0,
    speed_base: 0,
};
pub(super) const ACCEPTED: Position = Position {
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
pub(super) const OP_EXECEND: u8 = 0x21;
const OP_TASK_END: u8 = 0;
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

pub(super) fn block(program: Vec<u8>, references: Vec<u32>) -> EventBlock {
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
    program.push(OP_EXECEND);
    let poor = program.len() as u16;
    program[jump..jump + 2].copy_from_slice(&poor.to_le_bytes());
    message(&mut program, 2);
    program.push(OP_EXECEND);
    EventDat {
        blocks: vec![block(program, vec![0, 1, 2, SCRIPT_FARE as u32])],
    }
}

fn position_dat(child: bool) -> EventDat {
    let mut program = vec![OP_POSITION, 0];
    for reference in 0..4 {
        operand(&mut program, REFERENCE + reference);
    }
    program.extend([OP_POSITION, 1, OP_EXECEND]);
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
    root.extend([1, OP_EXECEND]);
    let mut child = movement;
    child.actor = ZONE_PLAYER_ACTOR;
    child.event_ids = vec![0, u16::MAX];
    child.event_offsets = vec![0, 1];
    child.event_data.insert(0, OP_TASK_END);
    *child.event_data.last_mut().unwrap() = OP_TASK_END;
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

pub(super) struct Host {
    pub(super) dialog: DialogSession,
    pending: Vec<(u32, u16, u16)>,
    sequence: u16,
    position: Position,
    events: EventSender,
    pub(super) receiver: tokio::sync::broadcast::Receiver<AgentEvent>,
    map: MapClient,
}
impl Host {
    /// Offline fixture socket with no server behind its ephemeral UDP bind.
    pub(super) async fn new(dat: EventDat, gil: i32) -> Self {
        // Every declared directory actor is a controlled current-identity fixture.
        let actors: Vec<(u32, u16)> = dat
            .blocks
            .iter()
            .map(|block| (block.actor, (block.actor & 0x3ff) as u16))
            .collect();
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
        for (actor, table_position) in actors {
            host.dialog.note_actor_table_position(actor, table_position);
        }
        host.begin(gil).await;
        host
    }
    async fn begin(&mut self, gil: i32) {
        self.dialog
            .set_player_position(event_position(self.position));
        let mut automatic = vec![];
        let mut ctx = super::super::MapConnectionContext::for_test(self.events.clone(), 0);
        ctx.current_zone_id = ZONE;
        ctx.self_pos = self.position;
        ctx.pending_event_end = std::mem::take(&mut self.pending);
        super::super::begin_server_event(
            &mut self.map,
            &mut self.sequence,
            0,
            &mut self.dialog,
            trigger(gil),
            &mut ctx,
            &mut automatic,
        )
        .await;
        self.ready_with(&mut ctx).await;
        self.position = ctx.self_pos;
        self.pending = ctx.pending_event_end;
        assert!(
            automatic.is_empty(),
            "contract fixture must be driven, not auto-released"
        );
    }
    /// Run the session's next event tick when it still owes the readiness update.
    /// The tick carries the production event period, as `drive_event_tick` does.
    async fn ready_with(&mut self, ctx: &mut super::super::MapConnectionContext) {
        if !self.dialog.readiness_pending() {
            return;
        }
        let step = prepare(
            &mut self.dialog,
            Drive::Tick(super::super::EVENT_TICK_PERIOD.as_secs_f32()),
            ZONE,
            &ctx.pending_event_end,
            &mut self.sequence,
            &mut ctx.self_pos,
            &self.events,
        )
        .unwrap();
        let (advance, cues, dialogs) = step
            .send(
                &mut self.map,
                0,
                &mut self.dialog,
                &mut ctx.pending_event_end,
            )
            .await
            .unwrap();
        super::super::publish_event_step(
            advance,
            cues,
            dialogs,
            ctx,
            &mut self.dialog,
            &self.events,
        );
    }
    /// The readiness tick after [`publication_begin`], which admits without it.
    async fn ready(&mut self) {
        let mut ctx = super::super::MapConnectionContext::for_test(self.events.clone(), 0);
        ctx.current_zone_id = ZONE;
        ctx.self_pos = self.position;
        ctx.pending_event_end = std::mem::take(&mut self.pending);
        self.ready_with(&mut ctx).await;
        self.position = ctx.self_pos;
        self.pending = ctx.pending_event_end;
    }
    pub(super) fn step(&mut self, drive: Drive) -> PreparedStep {
        prepare(
            &mut self.dialog,
            drive,
            ZONE,
            &self.pending,
            &mut self.sequence,
            &mut self.position,
            &self.events,
        )
        .unwrap()
    }
    pub(super) fn packet(&mut self, opcode: u16, data: &[u8]) {
        receive(
            &mut self.dialog,
            &mut Default::default(),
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
        assert!(
            self.map.traffic_totals().0 > 0,
            "initial actions were submitted before begin output"
        );
        assert!(
            packets(&step).is_empty(),
            "a held request must not be submitted again"
        );
        assert_eq!(
            self.position, INITIAL,
            "requested position is not accepted yet"
        );
    }
}
pub(super) fn packets(step: &PreparedStep) -> Vec<framing::SubPacket<'_>> {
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
        assert!(matches!(step.advance, Advance::Waiting));
        let step = host.step(Drive::Tick(0.0));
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
        master.push(OP_EXECEND);
        let child_offset = master.len() as u16;
        master.push(OP_SNAP);
        for index in 5..9 {
            operand(&mut master, REFERENCE + index);
        }
        master.push(OP_TASK_END);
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
        assert!(!super::super::should_release_on_walkaway(
            true,
            host.dialog.controls_player_position(),
            Some(super::super::EVENT_WALKAWAY_YALMS + 1.0),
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
        // The reference keeps the real player where it stood through authored
        // snaps (paired readback, Port Bastok event 306 and Jugner Forest
        // event 31): no scripted POS goes out and the real position is kept.
        assert!(
            packets(&step).iter().all(|p| p.opcode != map::c2s::POS),
            "an authored snap sends no c2s POS"
        );
        assert_eq!(host.position, INITIAL, "the real position is unchanged");
        assert!(
            host.dialog.snap_shown(),
            "the drawn player is off the real one"
        );
        host.dialog.clear();
        assert!(
            host.dialog.take_snap_release(),
            "the tick republishes the real position once the event is gone"
        );
        assert!(!host.dialog.take_snap_release(), "released once");
        let shown: Vec<_> = std::iter::from_fn(|| host.receiver.try_recv().ok())
            .filter_map(|event| match event {
                AgentEvent::PositionChanged { pos } => Some(pos),
                _ => None,
            })
            .collect();
        let last = shown.last().expect("the snap is shown");
        assert!(
            (last.pos.x - 41.0).abs() < 0.001
                && (last.pos.y - 52.0).abs() < 0.001
                && (last.pos.z - 6.0).abs() < 0.001,
            "the snap is drawn at the authored position"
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
            AgentEvent::PositionChanged { pos } => Some(pos),
            _ => None,
        })
        .collect();
    assert!(
        drawn.last().is_some_and(|pos| pos.pos.x > 0.0),
        "nested player movement advances the drawn player during narration"
    );
    // The walk starts from an authored snap, so like the snap it moves only
    // the drawn player: the reference kept the real player in place through
    // such a walk (zone 102 event 205).
    assert_eq!(host.position, before, "the real position is unchanged");
    assert!(packets(&step)
        .iter()
        .all(|packet| packet.opcode != map::c2s::POS));
    assert!(host.dialog.snap_shown(), "the walk keeps the snap drawn");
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
                assert!(matches!(step.advance, Advance::Waiting));
                let step = host.step(Drive::Tick(0.0));
                // The released 0x47 poll steps past and yields.
                assert!(matches!(step.advance, Advance::Waiting));
                let step = host.step(Drive::Tick(0.0));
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
                assert_eq!(host.pending.len(), 1);
                step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
                    .await
                    .unwrap();
                assert!(host.pending.is_empty());
                assert!(host.dialog.active_end().is_none());
            }
        }
    }
}
async fn server_reply_contract() {
    // docs/event-delivery-clock-readiness-providers-20261220.md, mode 1.
    const OP_DELIVERY: u8 = 0xB2;
    for show_message in [false, true] {
        let mut host = if show_message {
            let mut program = vec![OP_DELIVERY, 1];
            message(&mut program, 0);
            program.push(OP_EXECEND);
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
            assert_eq!(program.pop(), Some(OP_EXECEND));
            program.extend([OP_DELIVERY, 1, OP_EXECEND]);
            let mut host = Host::new(dat, FARE).await;
            host.request();
            host.position_ack(PLAYER, PosMode::Event);
            host.event_ack();
            assert!(matches!(
                host.step(Drive::Tick(TICK)).advance,
                Advance::Waiting
            ));
            host
        };
        // B2 mode 1 only polls the service: no open request leaves and no
        // server answer is awaited, so a not-ready service holds without a tag.
        assert_eq!(host.dialog.pending_tag(), None);
        for readiness in [
            ffxi_event::DeliveryReadiness::ServiceAbsent,
            ffxi_event::DeliveryReadiness::NotReady,
        ] {
            host.dialog.set_delivery_readiness(readiness);
            for _ in 0..3 {
                let step = host.step(Drive::Tick(TICK));
                assert!(matches!(step.advance, Advance::Waiting));
                assert!(packets(&step).is_empty(), "no delivery open request");
            }
        }
        host.dialog
            .set_delivery_readiness(ffxi_event::DeliveryReadiness::Ready);
        if show_message {
            let mut shown = false;
            for _ in 0..3 {
                let step = host.step(Drive::Tick(TICK));
                assert!(packets(&step).is_empty());
                shown |= matches!(step.advance, Advance::Frame(_));
            }
            assert!(shown, "a ready service releases the poll");
        } else {
            let mut ended = None;
            for _ in 0..3 {
                let step = host.step(Drive::Tick(TICK));
                if matches!(step.advance, Advance::Ended { .. }) {
                    ended = Some(step);
                    break;
                }
            }
            let step = ended.expect("a ready service releases the poll");
            assert_eq!(
                packets(&step).iter().map(|p| p.opcode).collect::<Vec<_>>(),
                [map::c2s::POS, map::c2s::EVENT_END]
            );
            step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
                .await
                .unwrap();
            assert!(host.pending.is_empty());
        }
    }
}

/// A 0x10E REQSUBMAPNUM reply with `data` as its body.
fn submap_reply(data: &[u8]) -> framing::SubPacket<'_> {
    framing::SubPacket {
        opcode: map::s2c::REQSUBMAPNUM,
        sequence: 0,
        data,
    }
}

async fn submap_reply_contract() {
    const OP_SUBMAP: u8 = 0xA6;
    const MAP_NUMBER: u32 = 400;
    let mut program = vec![OP_SUBMAP, 0, OP_SUBMAP, 2];
    operand(&mut program, WORK_GIL);
    message(&mut program, 0);
    program.push(OP_EXECEND);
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
    let packet = submap_reply(&body);
    assert!(server_ack_matches(&mut host.dialog, &packet));
    let step = host.step(Drive::ServerAck);
    assert!(matches!(step.advance, Advance::Waiting), "case 2 yields");
    let step = host.step(Drive::Tick(0.0));
    let Advance::Frame(frame) = step.advance else {
        panic!("submap reply did not resume")
    };
    assert_eq!(frame.nums[0], MAP_NUMBER as i32);
    assert!(!server_ack_matches(&mut host.dialog, &packet));
}

#[tokio::test]
async fn submap_rejected_reply_preserves_result_during_dialogue() {
    rejected_submap_reply_preserves_result(false).await;
}

#[tokio::test]
async fn submap_rejected_reply_preserves_result_during_another_request() {
    rejected_submap_reply_preserves_result(true).await;
}

async fn rejected_submap_reply_preserves_result(other_request: bool) {
    const OP_SUBMAP: u8 = 0xA6;
    const ACCEPTED_MAP: u32 = 77;
    let mut program = vec![OP_SUBMAP, 0];
    if other_request {
        program.extend([0x43, 0, 0x43, 1]);
    } else {
        program.extend([OP_SUBMAP, 2]);
        operand(&mut program, WORK_GIL);
        message(&mut program, 0);
    }
    program.extend([OP_SUBMAP, 2]);
    operand(&mut program, WORK_GIL);
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(program, vec![0])],
        },
        FARE,
    )
    .await;
    assert!(!server_ack_matches(
        &mut host.dialog,
        &submap_reply(&[1, 2, 3])
    ));
    assert_eq!(
        host.dialog.pending_tag(),
        Some(ffxi_event::PendingTag::SubMapNum)
    );
    let body = ACCEPTED_MAP.to_le_bytes();
    assert!(server_ack_matches(&mut host.dialog, &submap_reply(&body)));
    let step = host.step(Drive::ServerAck);
    if other_request {
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(matches!(
            host.dialog.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { .. })
        ));
    } else {
        assert!(matches!(step.advance, Advance::Waiting), "case 2 yields");
        let step = host.step(Drive::Tick(0.0));
        let Advance::Frame(frame) = step.advance else {
            panic!("accepted submap reply did not publish dialogue");
        };
        assert_eq!(frame.nums[0], ACCEPTED_MAP as i32);
        assert_eq!(host.dialog.pending_tag(), None);
    }
    for body in [&999u32.to_le_bytes()[..], &[1, 2, 3][..]] {
        assert!(!server_ack_matches(&mut host.dialog, &submap_reply(body)));
    }
    let step = if other_request {
        assert!(matches!(
            host.dialog.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { .. })
        ));
        let release = host.step(Drive::ServerAck);
        release
            .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .unwrap();
        host.step(Drive::Tick(0.0))
    } else {
        let dismissal = host.step(Drive::Choice(0));
        assert!(matches!(dismissal.advance, Advance::Waiting));
        host.step(Drive::Tick(0.0))
    };
    // The second case-2 read steps past and yields before the message.
    assert!(matches!(step.advance, Advance::Waiting), "case 2 yields");
    let step = host.step(Drive::Tick(0.0));
    let Advance::Frame(frame) = step.advance else {
        panic!("event did not continue after rejected submap reply");
    };
    assert_eq!(frame.nums[0], ACCEPTED_MAP as i32);
}

async fn submap_reply_cancellation_diagnostic_contract() {
    const OP_SUBMAP: u8 = 0xA6;
    const OP_MAP_QUERY: u8 = 0xD4;
    const UNKNOWN_CASE: u8 = 0x06;
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(
                vec![
                    OP_SUBMAP,
                    0,
                    OP_MAP_QUERY,
                    UNKNOWN_CASE,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    OP_EXECEND,
                ],
                vec![],
            )],
        },
        FARE,
    )
    .await;
    let body = 0u32.to_le_bytes();
    let packet = submap_reply(&body);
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
        program.push(OP_EXECEND);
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
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(matches!(
            host.dialog.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { .. })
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
    let mut child = block(vec![OP_WAIT, 0, 0x80, OP_TASK_END], vec![WAIT_FRAMES]);
    child.actor = ZONE_PLAYER_ACTOR;
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(vec![OP_TASK_END], vec![]), child],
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
    const WAIT_FRAMES: u32 = 1 + 2 * READINESS_WAIT_UNITS;
    let mut program = vec![OP_WAIT];
    operand(&mut program, REFERENCE);
    program.extend([OP_SEND_TAG, 0, OP_SEND_TAG, 1]);
    message(&mut program, 1);
    program.push(OP_EXECEND);
    let mut child = block(program, vec![WAIT_FRAMES, 0]);
    child.actor = ZONE_PLAYER_ACTOR;
    let mut master = vec![OP_SET];
    operand(&mut master, WORK_FARE);
    operand(&mut master, REFERENCE);
    master.push(OP_TASK_END);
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
    assert!(matches!(step.advance, Advance::Waiting));
    assert_eq!(
        host.dialog.pending_tag(),
        Some(ffxi_event::PendingTag::SendTag { end_para: 0 })
    );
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
    step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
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
    let payload = encode_pending_tag(
        sequence,
        (login.unique_no, login.act_index, event.event_para),
        login.zone_no,
        &ffxi_event::PendingTag::SendTag { end_para: 0 },
    );
    sequence = sequence.wrapping_add(1);
    PreparedStep {
        advance: Advance::Waiting,
        cues: Vec::new(),
        dialogs: Vec::new(),
        payload,
        datagram_id: super::super::datagram_header_id(sequence),
        scope: None,
        completion: None,
        replay_actions: Vec::new(),
        cancel_policy_update: None,
    }
    .send(&mut host.map, previous, &mut host.dialog, &mut host.pending)
    .await
    .unwrap();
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
    // 0x52 case 2 with another key is not admitted; with the event's key the
    // receipt only stores the request. The driver cancels after its actor pass
    // and the next pass submits the cancelled result.
    let mut host = Host::new(position_dat(false), FARE).await;
    host.request();
    host.position_ack(PLAYER, PosMode::Event);
    for key in [0, u32::from(EVENT) | 0x1_0000, u32::from(EVENT)] {
        host.packet(
            map::s2c::EVENTUCOFF,
            &(map::eventucoff_mode::CANCEL_EVENT | key << 8).to_le_bytes(),
        );
        assert!(host.dialog.active_end().is_some(), "receipt never closes");
    }
    let step = host.step(Drive::Tick(TICK));
    assert!(matches!(step.advance, Advance::Waiting));
    assert!(packets(&step)
        .iter()
        .all(|p| p.opcode != map::c2s::EVENT_END));
    let step = host.step(Drive::Tick(TICK));
    let Advance::Ended { end_para, .. } = step.advance else {
        panic!("the reset pass ends the event");
    };
    assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
    // Like any driver completion, the final position report precedes EVENT_END.
    let opcodes: Vec<_> = packets(&step).iter().map(|p| p.opcode).collect();
    assert_eq!(opcodes.last(), Some(&map::c2s::EVENT_END));
    assert_eq!(
        opcodes
            .iter()
            .filter(|&&op| op == map::c2s::EVENT_END)
            .count(),
        1
    );
    assert!(host.dialog.drain_scene_actions(&DrivePermit(())).is_empty());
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
async fn end_event(host: &mut Host) {
    let step = host.step(Drive::Cancel);
    assert!(matches!(step.advance, Advance::Ended { .. }));
    assert_eq!(
        packets(&step).iter().map(|p| p.opcode).collect::<Vec<_>>(),
        [map::c2s::EVENT_END]
    );
    assert!(super::super::in_event(&host.dialog, &host.pending));
    step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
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

    end_event(&mut host).await;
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

    end_event(&mut host).await;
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
    step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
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

/// `71 12` opens a number request and the poll `71 11` stores the reply in
/// `Work_Zone[1]`, the end parameter. The request publishes a text-entry
/// frame, the reply resumes the script, and an empty reply cancels as 0.
async fn text_input_contract() {
    let program = vec![
        0x71, 0x12, 0x00, 0x80, 0x01, 0x80, 0x71, 0x11, 0x01, 0x10, OP_EXECEND,
    ];
    for (reply, end_para) in [("47", 47), ("", 0), ("12ab", 12)] {
        let dat = EventDat {
            blocks: vec![block(program.clone(), vec![1, 3])],
        };
        let mut host = Host::new(dat, FARE).await;
        let frame = std::iter::from_fn(|| host.receiver.try_recv().ok())
            .find_map(|event| match event {
                AgentEvent::EventDialog { dialog } => Some(dialog),
                _ => None,
            })
            .expect("the request publishes a frame");
        assert!(frame.text_entry && frame.choices.is_empty());
        assert_eq!(frame.prompt.as_deref(), Some("Enter number:"));
        assert!(host.dialog.text_input_target().is_some());

        let held = host.step(Drive::Tick(TICK));
        assert!(matches!(held.advance, Advance::Waiting));
        assert!(host.dialog.text_input_target().is_some());

        let answered = host.step(Drive::Text(reply.into()));
        assert!(matches!(answered.advance, Advance::Waiting));
        assert!(host.dialog.text_input_target().is_none());
        assert!(
            host.dialog.take_frame_closed(),
            "the answer closes the input bar"
        );
        let end = host.step(Drive::Tick(0.0));
        assert!(matches!(
            end.advance,
            Advance::Ended { end_para: got, error: None, .. } if got == end_para
        ));
    }

    let dat = EventDat {
        blocks: vec![block(program, vec![0, 3])],
    };
    let mut host = Host::new(dat, FARE).await;
    host.dialog.clear();
    assert!(host.dialog.text_input_target().is_none());
}

#[tokio::test]
async fn event_state_contract() {
    numeric_contract().await;
    text_input_contract().await;
    super::string_input::string_input_contract().await;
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

/// An s2c event trigger of the given opcode whose actor and event shift by
/// `different`, for driving overlapping-admission rejections while another
/// event is active.
fn overlap_trigger(opcode: u16, different: bool) -> crate::event_dialog::EventTrigger {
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
    super::super::event_trigger(&framing::SubPacket {
        opcode,
        sequence: 0,
        data: &body,
    })
    .unwrap()
}

/// The exact overlap warning text, pinned literally so the test cannot drift
/// with the production constant.
const OVERLAP_WARNING_TEXT: &str = "Another event was called while current event was running.";

/// Pop the one local warning a rejected overlap publishes. The exact shape is
/// the live-observed contract in docs/event-overlap-live-observations.json
/// (`observable_warning_contract`): a game message in chat mode 191,
/// with no sender, no server timestamp, and no spans.
fn take_overlap_warning(host: &mut Host, context: &str) -> ChatLine {
    let line = match host.receiver.try_recv() {
        Ok(AgentEvent::ChatLine { line }) => line,
        other => panic!("{context}: expected one overlap warning, got {other:?}"),
    };
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(191)
        },
        "{context}"
    );
    assert_eq!(line.sender, "", "{context}");
    assert_eq!(line.text, OVERLAP_WARNING_TEXT, "{context}");
    assert_eq!(line.server_ts, 0, "{context}");
    assert!(line.spans.is_empty(), "{context}");
    line
}

#[tokio::test]
async fn rejected_overlap_trigger_publishes_the_observed_warning() {
    for opcode in [map::s2c::EVENT, map::s2c::EVENTSTR, map::s2c::EVENTNUM] {
        for different in [false, true] {
            let context = format!("opcode {opcode:#x} different {different}");
            let mut host = Host::new(affordability_dat(), FARE).await;
            let mut accepted = Vec::new();
            while let Ok(event) = host.receiver.try_recv() {
                accepted.push(event);
            }
            assert!(
                !accepted.iter().any(|event| matches!(
                    event,
                    AgentEvent::ChatLine { line } if line.text == OVERLAP_WARNING_TEXT
                )),
                "{context}: an accepted trigger emits no overlap warning"
            );
            let mut scope = crate::event_dialog::CutsceneScope::default();
            scope.start(
                crate::event_dialog::agent_event_id(NPC, EVENT),
                &host.events,
            );
            while host.receiver.try_recv().is_ok() {}
            let mut automatic = vec![];
            {
                let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
                ctx.current_zone_id = ZONE;
                ctx.self_pos = host.position;
                ctx.pending_event_end = std::mem::take(&mut host.pending);
                std::mem::swap(&mut ctx.cutscene, &mut scope);
                super::super::begin_server_event(
                    &mut host.map,
                    &mut host.sequence,
                    0,
                    &mut host.dialog,
                    overlap_trigger(opcode, different),
                    &mut ctx,
                    &mut automatic,
                )
                .await;
                std::mem::swap(&mut ctx.cutscene, &mut scope);
                host.position = ctx.self_pos;
                host.pending = ctx.pending_event_end;
            }
            take_overlap_warning(&mut host, &context);
            assert!(
                host.receiver.try_recv().is_err(),
                "{context}: exactly one warning per rejected receipt"
            );
        }
    }
}

#[tokio::test]
async fn overlapping_server_triggers_preserve_the_original_event() {
    for opcode in [map::s2c::EVENT, map::s2c::EVENTSTR, map::s2c::EVENTNUM] {
        for different in [false, true] {
            let context = format!("opcode {opcode:#x} different {different}");
            let mut host = Host::new(affordability_dat(), FARE).await;
            while host.receiver.try_recv().is_ok() {}
            let original = host.dialog.active_end();
            let pending = host.pending.clone();
            let sequence = host.sequence;
            let trigger = overlap_trigger(opcode, different);
            let mut scope = crate::event_dialog::CutsceneScope::default();
            scope.start(
                crate::event_dialog::agent_event_id(NPC, EVENT),
                &host.events,
            );
            while host.receiver.try_recv().is_ok() {}
            let mut automatic = vec![];
            {
                let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
                ctx.current_zone_id = ZONE;
                ctx.self_pos = host.position;
                ctx.pending_event_end = std::mem::take(&mut host.pending);
                std::mem::swap(&mut ctx.cutscene, &mut scope);
                super::super::begin_server_event(
                    &mut host.map,
                    &mut host.sequence,
                    0,
                    &mut host.dialog,
                    trigger,
                    &mut ctx,
                    &mut automatic,
                )
                .await;
                std::mem::swap(&mut ctx.cutscene, &mut scope);
                host.position = ctx.self_pos;
                host.pending = ctx.pending_event_end;
            }
            assert_eq!(host.dialog.active_end(), original, "opcode {opcode:#x}");
            assert_eq!(host.pending, pending);
            assert!(automatic.is_empty());
            assert_eq!(host.sequence, sequence);
            take_overlap_warning(&mut host, &context);
            assert!(
                host.receiver.try_recv().is_err(),
                "{context}: nothing but the one warning"
            );
            scope.start(0, &host.events);
            assert!(
                host.receiver.try_recv().is_err(),
                "the existing scope stays open"
            );
            let dismissal = host.step(Drive::Choice(0));
            assert!(matches!(dismissal.advance, Advance::Waiting));
            let decision = host.step(Drive::Tick(0.0));
            assert!(matches!(decision.advance, Advance::Frame(_)));
            assert!(matches!(
                host.dialog.step(Drive::Choice(0), &DrivePermit(())),
                Advance::Waiting
            ));
            assert!(matches!(
                host.step(Drive::Tick(0.0)).advance,
                Advance::Waiting
            ));
            let end = host.step(Drive::Tick(0.0));
            assert!(matches!(end.advance, Advance::Ended { end_para: 0, .. }));
            let encoded = packets(&end);
            assert_eq!(encoded.len(), 1);
            assert_eq!(encoded[0].opcode, map::c2s::EVENT_END);
            assert_eq!(
                u32::from_le_bytes(encoded[0].data[..4].try_into().unwrap()),
                NPC
            );
            end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
                .await
                .unwrap();
            assert!(host.pending.is_empty());
            assert!(prepare(
                &mut host.dialog,
                Drive::Tick(TICK),
                ZONE,
                &host.pending,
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
        program.push(OP_EXECEND);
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
            assert!(matches!(advance, Advance::Waiting));
        } else {
            assert!(matches!(advance, Advance::Frame(_)));
        }
        let pending = host.pending.clone();
        let sequence = host.sequence;
        let traffic = host.map.traffic_totals();
        let mut automatic = vec![];
        {
            let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
            ctx.current_zone_id = ZONE;
            ctx.self_pos = host.position;
            ctx.pending_event_end = std::mem::take(&mut host.pending);
            super::super::begin_server_event(
                &mut host.map,
                &mut host.sequence,
                0,
                &mut host.dialog,
                trigger(FARE),
                &mut ctx,
                &mut automatic,
            )
            .await;
            host.position = ctx.self_pos;
            host.pending = ctx.pending_event_end;
        }
        assert_eq!(host.map.traffic_totals(), traffic);
        assert_eq!(host.sequence, sequence);
        assert_eq!(host.pending, pending);
        assert!(automatic.is_empty());
        take_overlap_warning(&mut host, "tagged rejection");
        assert!(
            host.receiver.try_recv().is_err(),
            "nothing but the one warning"
        );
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
    // Preserve the intentionally earlier table position with a compatible full identity.
    const TARGET: u32 = NPC - 53;
    let mut source = vec![0x6F, 0x27, 8];
    source.extend(TARGET.to_le_bytes());
    source.extend([1, OP_TASK_END]);
    let mut child = vec![OP_TASK_END, 0x67, 0, 0, 0, 0, OP_EXECEND];
    let mut target = block(std::mem::take(&mut child), vec![]);
    target.actor = TARGET;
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
    body[..4].copy_from_slice(&TARGET.to_le_bytes());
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
    assert!(matches!(second.advance, Advance::Waiting));
    assert!(matches!(
        second.cues.as_slice(),
        [ResolvedCue::Scene(crate::state::CutsceneCue::HudHide {
            hide: true
        })]
    ));
    assert!(matches!(
        host.step(Drive::Tick(0.0)).advance,
        Advance::Ended { .. }
    ));
}

fn pending_outbox_host(dat: EventDat) -> (Host, std::net::UdpSocket) {
    let listener = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    listener
        .set_read_timeout(Some(std::time::Duration::from_millis(50)))
        .unwrap();
    let (events, receiver) = crate::event_bus::EventSender::channel(64);
    let map = MapClient::connect_with_local_sync(
        listener.local_addr().unwrap(),
        [0u8; 20],
        "127.0.0.1:0",
    )
    .unwrap();
    (
        Host {
            dialog: crate::event_dialog::tests::contract_session(dat, ZONE, TEXT_ZONE),
            pending: vec![],
            sequence: 0,
            position: INITIAL,
            events,
            receiver,
            map,
        },
        listener,
    )
}

fn pending_outbox_no_datagram(listener: &std::net::UdpSocket) {
    let mut bytes = [0; 4096];
    let error = listener.recv(&mut bytes).unwrap_err();
    assert!(
        matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
        "{error}"
    );
}

#[tokio::test]
async fn pending_outbox_submits_once_across_repeated_polls() {
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![block(vec![0x43, 0, 0x43, 1, OP_EXECEND], vec![])],
    });
    host.begin(FARE).await;
    let mut bytes = [0; 4096];
    // The initialization pass and the readiness pass each submit their output once.
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    for _ in 0..3 {
        let step = host.step(Drive::Tick(0.0));
        assert!(step.payload.is_empty());
        let (advance, _, _) = step
            .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .unwrap();
        assert!(matches!(advance, Advance::Waiting));
        pending_outbox_no_datagram(&listener);
    }
    assert!(host.dialog.has_pending_tag());
    println!(
        "candidate: one SENDTAG execution produced one UDP datagram; three polls produced none"
    );
}

#[tokio::test]
async fn pending_outbox_sends_before_a_nonpoll_yield() {
    let mut program = vec![0x43, 0, 0x56];
    program.extend(NPC.to_le_bytes());
    program.extend([0x43, 1, OP_EXECEND]);
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![])],
    });
    host.begin(FARE).await;
    let mut bytes = [0; 4096];
    // The initialization pass and the readiness pass each submit their output once.
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    let step = host.step(Drive::Tick(0.0));
    assert!(step.payload.is_empty());
    step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn pending_outbox_keeps_frame_publication_and_request_submission_in_the_same_pass() {
    let mut program = vec![0x43, 0];
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0])],
    });
    host.begin(FARE).await;
    let mut bytes = [0; 4096];
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    let mut frame = false;
    while let Ok(event) = host.receiver.try_recv() {
        if matches!(event, AgentEvent::EventDialog { .. }) {
            frame = true;
        }
    }
    assert!(frame);
    assert!(host.dialog.has_pending_tag());
    assert!(host.step(Drive::Tick(0.0)).payload.is_empty());
}

#[tokio::test]
async fn pending_outbox_preserves_identical_consecutive_commands() {
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![block(
            vec![0x43, 0, 0x43, 1, 0x43, 0, 0x43, 1, OP_EXECEND],
            vec![],
        )],
    });
    host.begin(FARE).await;
    let mut bytes = [0; 4096];
    // The initialization pass and the readiness pass each submit their output once.
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    let release = host.step(Drive::ServerAck);
    assert!(release.payload.is_empty());
    release
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    let next = host.step(Drive::Tick(0.0));
    let encoded = packets(&next);
    assert_eq!(encoded.len(), 1);
    assert_eq!(encoded[0].opcode, map::c2s::EVENT_END);
    assert_eq!(
        u32::from_le_bytes(encoded[0].data[4..8].try_into().unwrap()),
        0
    );
    next.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    let poll = host.step(Drive::Tick(0.0));
    assert!(poll.payload.is_empty());
    poll.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    pending_outbox_no_datagram(&listener);
}

#[test]
fn actor_retention_release_requests_the_current_table_index() {
    use ffxi_event::ActorLookup;
    let (events, _) = crate::event_bus::EventSender::channel(8);
    let mut dialog = DialogSession::new(None, String::new());
    dialog.note_actor_table_position(NPC, 0x512);
    let mut seq = 7;
    let mut position = INITIAL;
    let payload = encode_scene_actions(
        vec![
            SceneAction::RequestActor(ActorLookup(NPC)),
            SceneAction::RequestActor(ActorLookup(NPC + 1)),
        ],
        (NPC, INDEX, EVENT),
        ZONE,
        &mut seq,
        &mut position,
        &events,
        &mut dialog,
    );
    let packets = framing::walk_sub_packets(&payload)
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(packets.len(), 1);
    assert_eq!((packets[0].opcode, packets[0].sequence), (0x16, 7));
    assert_eq!(packets[0].data, &[0x12, 0x05, 0, 0]);
    assert_eq!(seq, 8);
}

#[test]
fn pending_outbox_keeps_commands_and_positions_in_execution_order() {
    use ffxi_event::PendingTag;
    let (events, _) = crate::event_bus::EventSender::channel(16);
    let mut sequence = 10;
    let mut position = INITIAL;
    let payload = encode_scene_actions(
        vec![
            SceneAction::PendingTag(PendingTag::SendTag { end_para: 1 }),
            SceneAction::PlayerPosition(event_position(ACCEPTED)),
            SceneAction::PendingTag(PendingTag::SendTag { end_para: 2 }),
        ],
        (NPC, INDEX, EVENT),
        ZONE,
        &mut sequence,
        &mut position,
        &events,
        &mut DialogSession::new(None, String::new()),
    );
    let packets = framing::walk_sub_packets(&payload)
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(
        packets
            .iter()
            .map(|packet| packet.opcode)
            .collect::<Vec<_>>(),
        vec![map::c2s::EVENT_END, map::c2s::POS, map::c2s::EVENT_END]
    );
    assert_eq!(
        packets
            .iter()
            .map(|packet| packet.sequence)
            .collect::<Vec<_>>(),
        vec![10, 11, 12]
    );
    assert_eq!(position, ACCEPTED);
}

#[tokio::test]
async fn pending_outbox_preserves_requests_from_multiple_actors() {
    let mut root = vec![OP_SET];
    operand(&mut root, 0x1001);
    operand(&mut root, REFERENCE);
    root.extend([0x43, 0, 0x43, 1, OP_EXECEND]);
    let mut other_program = vec![OP_SET];
    operand(&mut other_program, 0x1001);
    operand(&mut other_program, REFERENCE);
    other_program.extend([0x43, 0, 0x43, 1, OP_EXECEND]);
    let mut other = block(other_program, vec![99]);
    other.actor = NPC + 1;
    let dat = EventDat {
        blocks: vec![block(root, vec![42]), other],
    };
    let (mut host, _listener) = pending_outbox_host(dat);
    host.dialog.set_player_position(event_position(INITIAL));
    assert!(matches!(
        host.dialog.begin(trigger(FARE)).unwrap(),
        crate::event_dialog::Begin::Waiting
    ));
    let prepared = prepare_initial(
        &mut host.dialog,
        (NPC, INDEX, EVENT),
        ZONE,
        &mut host.sequence,
        &mut host.position,
        &host.events,
    );
    let encoded = packets(&prepared);
    assert_eq!(
        encoded
            .iter()
            .map(|packet| u32::from_le_bytes(packet.data[4..8].try_into().unwrap()))
            .collect::<Vec<_>>(),
        [42, 99],
        "initialization runs each entry zero"
    );
    let ready = host.step(Drive::Tick(0.0));
    assert_eq!(
        packets(&ready)
            .iter()
            .map(|packet| u32::from_le_bytes(packet.data[4..8].try_into().unwrap()))
            .collect::<Vec<_>>(),
        [42, 99],
        "the readiness tick runs each selected entry"
    );
    let again = prepare_initial(
        &mut host.dialog,
        (NPC, INDEX, EVENT),
        ZONE,
        &mut host.sequence,
        &mut host.position,
        &host.events,
    );
    assert!(again.payload.is_empty());
}

#[tokio::test]
async fn pending_outbox_failed_initial_submission_cancels_before_showing_a_frame() {
    let mut program = vec![0x43, 0, 0x67, 0, 0, 0, 0];
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0])],
    });
    host.map =
        MapClient::connect_with_local_sync("[::1]:9".parse().unwrap(), [0u8; 20], "127.0.0.1:0")
            .unwrap();
    host.dialog.set_player_position(event_position(INITIAL));
    let mut automatic = vec![];
    let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
    ctx.current_zone_id = ZONE;
    ctx.self_pos = host.position;
    ctx.pending_event_end = std::mem::take(&mut host.pending);
    super::super::begin_server_event(
        &mut host.map,
        &mut host.sequence,
        0,
        &mut host.dialog,
        trigger(FARE),
        &mut ctx,
        &mut automatic,
    )
    .await;
    host.position = ctx.self_pos;
    host.pending = ctx.pending_event_end;
    assert!(host.dialog.active_end().is_none());
    assert!(host.dialog.take_cues().is_empty());
    assert!(host.pending.is_empty());
    assert_eq!(
        automatic,
        vec![(NPC, INDEX, EVENT, ffxi_event::EVENT_CANCELLED_END_PARA)]
    );
    let mut error = false;
    while let Ok(event) = host.receiver.try_recv() {
        assert!(!matches!(event, AgentEvent::EventDialog { .. }));
        if matches!(event, AgentEvent::Error { .. }) {
            error = true;
        }
    }
    assert!(error);
}

#[test]
fn pending_outbox_clear_discards_unsubmitted_commands() {
    let mut session = crate::event_dialog::tests::contract_session(
        EventDat {
            blocks: vec![block(vec![0x43, 0, 0x43, 1, OP_EXECEND], vec![])],
        },
        ZONE,
        TEXT_ZONE,
    );
    assert!(matches!(
        session.begin(trigger(FARE)).unwrap(),
        crate::event_dialog::Begin::Waiting
    ));
    session.clear();
    let (events, _) = crate::event_bus::EventSender::channel(16);
    let mut sequence = 0;
    let mut position = INITIAL;
    assert!(prepare_initial(
        &mut session,
        (NPC, INDEX, EVENT),
        ZONE,
        &mut sequence,
        &mut position,
        &events
    )
    .payload
    .is_empty());
}

fn publication_message(program: &mut Vec<u8>, index: u16) {
    program.push(OP_MESSAGE);
    operand(program, REFERENCE + index);
}

async fn publication_begin(host: &mut Host) -> Vec<(u32, u16, u16, u32)> {
    let mut automatic = vec![];
    host.dialog.set_player_position(event_position(INITIAL));
    let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
    ctx.current_zone_id = ZONE;
    ctx.self_pos = host.position;
    ctx.pending_event_end = std::mem::take(&mut host.pending);
    super::super::begin_server_event(
        &mut host.map,
        &mut host.sequence,
        0,
        &mut host.dialog,
        trigger(FARE),
        &mut ctx,
        &mut automatic,
    )
    .await;
    host.position = ctx.self_pos;
    host.pending = ctx.pending_event_end;
    automatic
}

#[tokio::test]
async fn bootstrap_message_and_sendtag_reach_the_initial_session_step_once() {
    let mut program = Vec::new();
    publication_message(&mut program, 0);
    program.extend([0x43, 0, 0x43, 1]);
    let selected = program.len() as u16;
    program.extend([0x43, 1, OP_EXECEND]);
    let mut actor = block(program, vec![0]);
    actor.event_ids = vec![0, EVENT];
    actor.event_offsets = vec![0, selected];
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![actor],
    });

    assert!(publication_begin(&mut host).await.is_empty());
    let mut order = Vec::new();
    while let Ok(event) = host.receiver.try_recv() {
        match event {
            AgentEvent::EventStart { .. } => order.push("start"),
            AgentEvent::EventDialog { .. } => order.push("dialog"),
            _ => {}
        }
    }
    assert_eq!(order, ["start", "dialog"]);
    let mut bytes = [0; 4096];
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    assert!(host.dialog.has_pending_tag());
    let poll = host.step(Drive::Tick(0.0));
    assert!(poll.dialogs.is_empty());
    assert!(poll.payload.is_empty());
    poll.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    pending_outbox_no_datagram(&listener);

    host.dialog.clear();
    assert!(!host.dialog.has_pending_tag());
    assert!(host.dialog.take_published_dialogs().is_empty());
}

#[tokio::test]
async fn message_publication_begin_emits_every_frame_after_one_start() {
    let mut program = vec![];
    publication_message(&mut program, 0);
    publication_message(&mut program, 1);
    program.extend([0x23, OP_EXECEND]);
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0, 1])],
    });
    let _automatic = publication_begin(&mut host).await;
    let mut order = Vec::new();
    let mut take = |host: &mut Host| {
        while let Ok(event) = host.receiver.try_recv() {
            match event {
                AgentEvent::EventStart { .. } => order.push("start"),
                AgentEvent::EventDialog { .. } => order.push("dialog"),
                _ => {}
            }
        }
    };
    take(&mut host);
    host.ready().await;
    take(&mut host);
    assert_eq!(order, ["start", "dialog", "dialog", "dialog", "dialog"]);
    let step = host.step(Drive::Tick(0.0));
    assert!(step.dialogs.is_empty());
    assert!(matches!(step.advance, Advance::Waiting));
}

fn take_published_prompt_prefixes(host: &mut Host) -> Vec<String> {
    let mut prefixes = Vec::new();
    while let Ok(event) = host.receiver.try_recv() {
        if let AgentEvent::EventDialog { dialog } = event {
            let prompt = dialog.prompt.unwrap();
            prefixes.push(prompt.split_whitespace().next().unwrap().to_owned());
        }
    }
    prefixes
}

#[tokio::test]
async fn selecting_the_initial_entry_publishes_both_passes_to_the_session() {
    let speaking = |actor, string| EventBlock {
        actor,
        event_ids: vec![EVENT],
        event_offsets: vec![0],
        event_data: vec![OP_MESSAGE, 0, 0x80, OP_MESSAGE_WAIT],
        references: vec![string],
    };
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![speaking(NPC, 0), speaking(NPC + 1, 1)],
    });
    host.dialog.note_actor_table_position(NPC + 1, INDEX + 1);
    assert!(publication_begin(&mut host).await.is_empty());
    assert_eq!(
        take_published_prompt_prefixes(&mut host),
        ["Balance", "Accepted:"],
        "initialization publishes each entry zero"
    );
    host.ready().await;
    assert_eq!(
        take_published_prompt_prefixes(&mut host),
        ["Balance", "Accepted:"],
        "the readiness tick publishes each selected entry"
    );
    assert!(host.step(Drive::Tick(0.0)).dialogs.is_empty());
    host.dialog.clear();
    assert!(host.dialog.take_published_dialogs().is_empty());
}

/// The participant load begins an event inside the event tick. That tick runs
/// only the initialization update, and the next event tick runs readiness.
#[tokio::test]
async fn participant_load_begin_holds_the_first_selected_frame_to_the_next_event_tick() {
    let speaking = |actor, string| EventBlock {
        actor,
        event_ids: vec![EVENT],
        event_offsets: vec![0],
        event_data: vec![OP_MESSAGE, 0, 0x80, OP_MESSAGE_WAIT],
        references: vec![string],
    };
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![speaking(NPC, 0), speaking(NPC + 1, 1)],
    });
    host.dialog.note_actor_table_position(NPC + 1, INDEX + 1);
    assert!(publication_begin(&mut host).await.is_empty());
    assert_eq!(
        take_published_prompt_prefixes(&mut host),
        ["Balance", "Accepted:"]
    );
    for began_this_tick in [true, false] {
        let mut ctx = super::super::MapConnectionContext::for_test(host.events.clone(), 0);
        ctx.current_zone_id = ZONE;
        ctx.self_pos = host.position;
        ctx.pending_event_end = std::mem::take(&mut host.pending);
        super::super::drive_event_tick(
            &mut host.map,
            &mut host.sequence,
            0,
            &mut host.dialog,
            &mut ctx,
            &host.events.clone(),
            began_this_tick,
        )
        .await
        .unwrap();
        host.position = ctx.self_pos;
        host.pending = ctx.pending_event_end;
        if began_this_tick {
            assert!(host.dialog.readiness_pending());
            assert!(take_published_prompt_prefixes(&mut host).is_empty());
        }
    }
    assert!(!host.dialog.readiness_pending());
    assert_eq!(
        take_published_prompt_prefixes(&mut host),
        ["Balance", "Accepted:"],
        "the next event tick publishes each selected entry"
    );
    host.dialog.clear();
}

#[tokio::test]
async fn participant_bootstrap_frames_precede_the_roots_selected_frame() {
    let mut root = block(
        vec![
            OP_MESSAGE,
            0,
            0x80,
            OP_MESSAGE_WAIT,
            OP_MESSAGE,
            1,
            0x80,
            OP_MESSAGE_WAIT,
        ],
        vec![0, 1],
    );
    root.event_ids = vec![0, EVENT];
    root.event_offsets = vec![0, 4];
    let mut other = block(
        vec![OP_MESSAGE, 0, 0x80, OP_MESSAGE_WAIT, OP_MESSAGE_WAIT],
        vec![2],
    );
    other.actor = NPC + 1;
    other.event_ids = vec![0, EVENT];
    other.event_offsets = vec![0, 4];
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![root, other],
    });
    assert!(publication_begin(&mut host).await.is_empty());
    assert_eq!(
        take_published_prompt_prefixes(&mut host),
        ["Balance", "Insufficient:"]
    );
    host.ready().await;
    assert_eq!(take_published_prompt_prefixes(&mut host), ["Accepted:"]);
    assert!(host.step(Drive::Tick(0.0)).dialogs.is_empty());
    host.dialog.clear();
    assert!(host.dialog.take_published_dialogs().is_empty());
}

#[tokio::test]
async fn initial_event_clock_reaches_the_selected_wait_before_its_first_tick() {
    let mut actor = block(
        vec![
            0x1c,
            0,
            0x80,
            0x1c,
            1,
            0x80,
            OP_MESSAGE,
            2,
            0x80,
            OP_MESSAGE_WAIT,
        ],
        vec![2 + READINESS_WAIT_UNITS, 99, 1],
    );
    actor.event_ids = vec![0, EVENT];
    actor.event_offsets = vec![0, 3];
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![actor],
    });
    host.begin(FARE).await;
    assert!(matches!(
        host.step(Drive::Tick(1.0 / 60.0)).advance,
        Advance::Waiting
    ));
    let step = host.step(Drive::Tick(0.0));
    let Advance::Frame(frame) = step.advance else {
        panic!("expected the line after the selected wait");
    };
    assert!(frame.prompt.unwrap().starts_with("Accepted"));
}

#[tokio::test]
async fn message_publication_survives_initial_completion_request() {
    let mut program = vec![OP_SET];
    operand(&mut program, 0x1001);
    operand(&mut program, REFERENCE + 1);
    publication_message(&mut program, 0);
    program.push(OP_EXECEND);
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0, 42])],
    });
    let automatic = publication_begin(&mut host).await;
    let mut order = Vec::new();
    while let Ok(event) = host.receiver.try_recv() {
        match event {
            AgentEvent::EventStart { .. } => order.push("start"),
            AgentEvent::EventDialog { .. } => order.push("dialog"),
            _ => {}
        }
    }
    assert_eq!(order, ["start", "dialog"]);
    assert_eq!(automatic, [(NPC, INDEX, EVENT, 42)]);
    assert!(host.dialog.active_end().is_none());
    assert!(host.dialog.take_published_dialogs().is_empty());
}

#[tokio::test]
async fn message_publication_failure_withholds_the_complete_frame_batch() {
    let mut program = vec![];
    publication_message(&mut program, 0);
    publication_message(&mut program, 1);
    program.extend([0x43, 0, 0x43, 1, OP_EXECEND]);
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0, 1])],
    });
    host.map =
        MapClient::connect_with_local_sync("[::1]:9".parse().unwrap(), [0u8; 20], "127.0.0.1:0")
            .unwrap();
    let _automatic = publication_begin(&mut host).await;
    assert!(host.dialog.active_end().is_none());
    assert!(host.dialog.take_published_dialogs().is_empty());
    while let Ok(event) = host.receiver.try_recv() {
        assert!(!matches!(event, AgentEvent::EventDialog { .. }));
    }
}

#[tokio::test]
async fn message_publication_prepared_step_keeps_earlier_frames_before_the_final_frame() {
    let mut program = vec![0x1c];
    operand(&mut program, REFERENCE + 2);
    publication_message(&mut program, 0);
    publication_message(&mut program, 1);
    program.extend([OP_MESSAGE_WAIT, OP_EXECEND]);
    let (mut host, _listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0, 1, 1 + 2 * READINESS_WAIT_UNITS])],
    });
    host.begin(FARE).await;
    let release = host.step(Drive::Tick(1.0));
    assert!(matches!(release.advance, Advance::Waiting));
    assert!(release.dialogs.is_empty());
    let step = host.step(Drive::Tick(0.0));
    assert_eq!(step.dialogs.len(), 1);
    assert!(matches!(step.advance, Advance::Frame(_)));
    let (advance, _cues, dialogs) = step
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    let Advance::Frame(last) = advance else {
        panic!("missing final frame");
    };
    let mut targets = std::collections::HashMap::new();
    targets.insert(INDEX, NPC);
    let mut names = std::collections::HashMap::new();
    names.insert(NPC, "Test speaker".to_string());
    let scope = crate::event_dialog::CutsceneScope::default();
    super::super::publish_event_dialogs(
        dialogs,
        &host.events,
        &scope,
        &targets,
        &names,
        &crate::event_dialog::ItemWording::default(),
    );
    let _ = host.events.send(AgentEvent::EventDialog { dialog: *last });
    let mut frames = 0;
    while let Ok(event) = host.receiver.try_recv() {
        if let AgentEvent::EventDialog { .. } = event {
            frames += 1;
        }
    }
    assert_eq!(frames, 2);
    assert!(host.step(Drive::Tick(0.0)).dialogs.is_empty());
}

fn completion_submission_dat() -> EventDat {
    let mut program = vec![];
    message(&mut program, 0);
    publication_message(&mut program, 1);
    publication_message(&mut program, 1);
    program.extend([0x4e, 1]);
    program.extend(NPC.to_le_bytes());
    program.push(OP_SET);
    operand(&mut program, 0x1001);
    operand(&mut program, REFERENCE + 2);
    program.extend([0x43, 0, OP_EXECEND]);
    EventDat {
        blocks: vec![block(program, vec![0, 1, 42])],
    }
}

fn completion_submission_request(host: &mut Host) {
    assert!(matches!(
        host.dialog.step(Drive::Choice(0), &DrivePermit(())),
        Advance::Waiting
    ));
    assert!(matches!(
        host.dialog.step(Drive::Tick(0.0), &DrivePermit(())),
        Advance::Frame(_)
    ));
    assert!(!host.dialog.completion_is_prepared());
}

fn completion_submission_prepare(host: &mut Host, drive: Drive) -> Option<PreparedStep> {
    prepare(
        &mut host.dialog,
        drive,
        ZONE,
        &host.pending,
        &mut host.sequence,
        &mut host.position,
        &host.events,
    )
}

fn completion_submission_broken_map() -> MapClient {
    MapClient::connect_with_local_sync("[::1]:9".parse().unwrap(), [0u8; 20], "127.0.0.1:0")
        .unwrap()
}

fn completion_submission_good_map(listener: &std::net::UdpSocket) -> MapClient {
    MapClient::connect_with_local_sync(listener.local_addr().unwrap(), [0u8; 20], "127.0.0.1:0")
        .unwrap()
}

#[tokio::test]
async fn completion_submission_failure_retains_scope_and_replays_the_complete_output() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    host.map = completion_submission_broken_map();
    completion_submission_request(&mut host);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    assert!(matches!(end.advance, Advance::Ended { end_para: 42, .. }));
    assert_eq!(end.dialogs.len(), 1);
    assert_eq!(end.cues.len(), 1);
    assert_eq!(
        packets(&end)
            .iter()
            .map(|packet| packet.opcode)
            .collect::<Vec<_>>(),
        [map::c2s::EVENT_END, map::c2s::EVENT_END]
    );
    let Err(error) = end
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
    else {
        panic!("the UDP family mismatch must fail");
    };
    assert!(error.to_string().contains("UDP send_to"));
    assert_eq!(host.map.traffic_totals().0, 0);
    assert_eq!(host.dialog.active_end(), Some((NPC, INDEX, EVENT)));
    assert_eq!(host.pending, [(NPC, INDEX, EVENT)]);
    assert!(!host.dialog.completion_is_prepared());
    let retry = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    assert_eq!(retry.dialogs.len(), 1);
    assert_eq!(retry.cues.len(), 1);
    assert_eq!(packets(&retry).len(), 2);
    host.map = completion_submission_good_map(&listener);
    let (advance, cues, dialogs) = retry
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    assert!(matches!(advance, Advance::Ended { end_para: 42, .. }));
    assert_eq!(cues.len(), 1);
    assert_eq!(dialogs.len(), 1);
    let mut bytes = [0; 4096];
    let size = listener.recv(&mut bytes).unwrap();
    let decoded = host
        .map
        .decode_datagram(bytes[..size].to_vec(), listener.local_addr().unwrap())
        .unwrap();
    let packets = framing::walk_sub_packets(&decoded[framing::FFXI_HEADER_SIZE..])
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(packets.len(), 2);
    assert!(packets
        .iter()
        .all(|packet| packet.opcode == map::c2s::EVENT_END));
    assert!(packets
        .iter()
        .all(|packet| u32::from_le_bytes(packet.data[4..8].try_into().unwrap()) == 42));
    assert_eq!(
        packets
            .iter()
            .map(|packet| u16::from_le_bytes(packet.data[10..12].try_into().unwrap()))
            .collect::<Vec<_>>(),
        [
            map::c2s::event_end_mode::UPDATE_PENDING,
            map::c2s::event_end_mode::END
        ]
    );
    assert!(host.dialog.active_end().is_none());
    assert!(host.pending.is_empty());
    assert!(completion_submission_prepare(&mut host, Drive::Tick(0.0)).is_none());
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_allows_only_one_prepared_completion_owner() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    completion_submission_request(&mut host);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    assert!(completion_submission_prepare(&mut host, Drive::Tick(0.0)).is_none());
    assert_eq!(host.pending.len(), 1);
    assert!(host.dialog.begin(trigger(FARE)).is_err());
    end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    let mut bytes = [0; 4096];
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    assert!(completion_submission_prepare(&mut host, Drive::Choice(0)).is_none());
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_clear_rejects_a_stale_batch_before_transmission() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    completion_submission_request(&mut host);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    host.dialog.clear();
    assert!(end
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .is_err());
    assert_eq!(host.pending, [(NPC, INDEX, EVENT)]);
    assert!(host.dialog.active_end().is_none());
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_replacement_with_identical_identity_rejects_old_output() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    completion_submission_request(&mut host);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    host.dialog.clear();
    host.pending.clear();
    host.begin(FARE).await;
    assert!(end
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .is_err());
    assert_eq!(host.dialog.active_end(), Some((NPC, INDEX, EVENT)));
    assert_eq!(host.pending, [(NPC, INDEX, EVENT)]);
    assert!(!host.dialog.completion_is_prepared());
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_repeated_failures_keep_one_end_intent() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    host.map = completion_submission_broken_map();
    completion_submission_request(&mut host);
    for drive in [Drive::Tick(0.0), Drive::Tick(0.0), Drive::ServerAck] {
        let end = completion_submission_prepare(&mut host, drive).unwrap();
        assert_eq!(end.dialogs.len(), 1);
        assert_eq!(end.cues.len(), 1);
        assert_eq!(packets(&end).len(), 2);
        assert!(end
            .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .is_err());
        assert_eq!(host.pending, [(NPC, INDEX, EVENT)]);
    }
    host.map = completion_submission_good_map(&listener);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    let mut bytes = [0; 4096];
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_consumes_only_its_exact_pending_identity() {
    let (mut host, listener) = pending_outbox_host(completion_submission_dat());
    host.begin(FARE).await;
    let other = [(NPC, INDEX + 1, EVENT), (NPC + 1, INDEX, EVENT)];
    let own = host.pending.pop().unwrap();
    host.pending.extend([other[0], own, other[1]]);
    completion_submission_request(&mut host);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    assert_eq!(host.pending, other);
    let mut bytes = [0; 4096];
    assert!(listener.recv(&mut bytes).unwrap() > 0);
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn completion_submission_failed_cancellation_retries_the_cancel_result() {
    let mut program = vec![];
    message(&mut program, 0);
    program.push(OP_EXECEND);
    let (mut host, listener) = pending_outbox_host(EventDat {
        blocks: vec![block(program, vec![0])],
    });
    host.begin(FARE).await;
    host.map = completion_submission_broken_map();
    let end = completion_submission_prepare(&mut host, Drive::Cancel).unwrap();
    assert!(matches!(
        end.advance,
        Advance::Ended {
            end_para: ffxi_event::EVENT_CANCELLED_END_PARA,
            ..
        }
    ));
    assert!(end
        .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .is_err());
    assert!(host.dialog.active_end().is_some());
    host.map = completion_submission_good_map(&listener);
    let end = completion_submission_prepare(&mut host, Drive::Tick(0.0)).unwrap();
    assert!(matches!(
        end.advance,
        Advance::Ended {
            end_para: ffxi_event::EVENT_CANCELLED_END_PARA,
            ..
        }
    ));
    end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
        .await
        .unwrap();
    let mut bytes = [0; 4096];
    let size = listener.recv(&mut bytes).unwrap();
    let decoded = host
        .map
        .decode_datagram(bytes[..size].to_vec(), listener.local_addr().unwrap())
        .unwrap();
    let packet = framing::walk_sub_packets(&decoded[framing::FFXI_HEADER_SIZE..])
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(
        u32::from_le_bytes(packet.data[4..8].try_into().unwrap()),
        ffxi_event::EVENT_CANCELLED_END_PARA
    );
    assert!(host.dialog.active_end().is_none());
    assert!(host.pending.is_empty());
    pending_outbox_no_datagram(&listener);
}

#[tokio::test]
async fn shared_cancel_policy_publication_updates_only_held_frame_metadata() {
    let mut root = vec![0x27, 8];
    root.extend((NPC + 1).to_le_bytes());
    root.push(0);
    message(&mut root, 0);
    root.push(OP_TASK_END);
    let child = EventBlock {
        actor: NPC + 1,
        event_ids: vec![65535],
        event_offsets: vec![0],
        references: vec![1],
        event_data: vec![0x1C, 0, 0x80, 0x42, 0x1C, 0, 0x80, 0x2E, 0],
    };
    let mut host = Host::new(
        EventDat {
            blocks: vec![block(root, vec![0]), child],
        },
        FARE,
    )
    .await;
    let mut state = crate::state::SessionState::default();
    while let Ok(event) = host.receiver.try_recv() {
        state.apply_event(&event);
    }
    let initial = state.dialog.clone().expect("initial frame");
    let mut policies = Vec::new();
    for _ in 0..8 {
        let step = host.step(Drive::Tick(0.02));
        assert!(matches!(step.advance, Advance::Waiting));
        assert!(step.cues.is_empty());
        assert!(step.dialogs.is_empty());
        assert!(
            host.receiver.try_recv().is_err(),
            "metadata must wait for submission"
        );
        let (advance, cues, dialogs) = step
            .send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .unwrap();
        assert!(matches!(advance, Advance::Waiting));
        assert!(cues.is_empty() && dialogs.is_empty());
        while let Ok(event) = host.receiver.try_recv() {
            let AgentEvent::EventCancelPolicyChanged { cancel_armed, .. } = &event else {
                panic!("replayed frame or cue: {event:?}")
            };
            policies.push(*cancel_armed);
            assert!(state.apply_event(&event));
            let mut expected = initial.clone();
            expected.cancel_armed = *cancel_armed;
            assert_eq!(state.dialog, Some(expected));
            let snapshot = crate::wire_translate::state_to_snapshot(&state);
            assert_eq!(snapshot.dialog.unwrap().cancel_armed, *cancel_armed);
        }
    }
    assert_eq!(policies, vec![false, true]);
    let stale = AgentEvent::EventCancelPolicyChanged {
        event_id: initial.event_id,
        npc_id: initial.npc_id + 1,
        act_index: initial.act_index,
        event_para: initial.event_para,
        cancel_armed: false,
    };
    assert!(!state.apply_event(&stale));
    assert_eq!(state.dialog, Some(initial));
    state.apply_event(&AgentEvent::DialogDismissed);
    assert!(!state.apply_event(&stale));
    assert!(state.dialog.is_none());
}

#[tokio::test]
async fn shared_cancel_policy_rechecks_back_without_blocking_explicit_cancel() {
    for explicit in [false, true] {
        let mut root = vec![0x27, 8];
        root.extend((NPC + 1).to_le_bytes());
        root.push(0);
        message(&mut root, 0);
        root.push(OP_TASK_END);
        let dat = EventDat {
            blocks: vec![
                block(root, vec![0]),
                EventBlock {
                    actor: NPC + 1,
                    event_ids: vec![65535],
                    event_offsets: vec![0],
                    references: vec![1],
                    event_data: vec![0x1C, 0, 0x80, 0x42, 0x1C, 0, 0x80, 0x2E, 0],
                },
            ],
        };
        let mut host = Host::new(dat, FARE).await;
        let mut disarmed = false;
        for _ in 0..4 {
            let step = host.step(Drive::Tick(0.02));
            disarmed = matches!(
                &step.cancel_policy_update,
                Some((
                    _,
                    AgentEvent::EventCancelPolicyChanged {
                        cancel_armed: false,
                        ..
                    }
                ))
            );
            step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
                .await
                .unwrap();
            if disarmed {
                break;
            }
        }
        assert!(disarmed);
        let back = host.step(Drive::BackCancel);
        assert!(matches!(back.advance, Advance::Waiting));
        assert!(back.payload.is_empty() && back.completion.is_none());
        assert!(back.cues.is_empty() && back.dialogs.is_empty());
        back.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .unwrap();
        assert!(host.dialog.active_end().is_some());
        if !explicit {
            for _ in 0..4 {
                let step = host.step(Drive::Tick(0.02));
                step.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
                    .await
                    .unwrap();
            }
        }
        let end = host.step(if explicit {
            Drive::Cancel
        } else {
            Drive::BackCancel
        });
        assert!(matches!(
            end.advance,
            Advance::Ended {
                end_para: ffxi_event::EVENT_CANCELLED_END_PARA,
                ..
            }
        ));
        assert!(!end.payload.is_empty());
        end.send(&mut host.map, 0, &mut host.dialog, &mut host.pending)
            .await
            .unwrap();
        assert!(host.dialog.active_end().is_none());
    }
}

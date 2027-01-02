use super::*;
use ffxi_proto::decode::PosHead;

/// Every battle-line expectation below is the no-install wording, so these
/// shadow the real entry points with the basic-message table absent: what a
/// session composes with one is pinned against a real install in
/// `tests/install_conformance.rs`.
fn decode_battle_message(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
    is_029: bool,
) -> Option<ChatLine> {
    super::decode_battle_message(
        data,
        name_cache,
        kind_cache,
        is_029,
        None,
        0,
        &super::PartyRoster::default(),
    )
    .into_iter()
    .next()
}

fn decode_battle2_action(
    data: &[u8],
    name_cache: &std::collections::HashMap<u32, String>,
    kind_cache: &std::collections::HashMap<u32, CachedEntityKind>,
) -> Vec<ChatLine> {
    super::decode_battle2_action(
        data,
        name_cache,
        kind_cache,
        None,
        0,
        &super::PartyRoster::default(),
    )
}

fn build_battle2_line(
    message_num: u16,
    names: BattleNames<'_>,
    amount: u32,
    action_id: u32,
    category: u8,
) -> Option<ChatLine> {
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = action_id as i64;
    numbers[MES_PARAM_MAIN_VALUE] = amount as i64;
    super::build_battle2_line(
        None,
        message_num,
        names,
        amount,
        action_id,
        category,
        numbers,
    )
    .into_iter()
    .next()
}

/// Drives the real [`handle_sub_packet`] arm for `opcode` and returns the
/// events it emitted, in emission order.
fn sub_packet_events(opcode: u16, body: &[u8]) -> Vec<AgentEvent> {
    sub_packet_events_with_names(
        opcode,
        body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
    )
}

/// s2c 0x0AD reaches the snapshot and survives a zone change; the tail of the
/// 0x84-byte packet is not read.
#[test]
fn maze_unlocks_reach_the_snapshot() {
    use crate::state::SessionState;
    use crate::wire_translate::state_to_snapshot;

    let mut body = [0xffu8; 128];
    body[..72].fill(0);
    body[0] = 0b11;
    body[8] = 0b111;
    let events = sub_packet_events(ffxi_proto::map::s2c::DUNGEON, &body);
    let mut state = SessionState::default();
    for event in &events {
        assert!(state.apply_event(event));
    }
    let unlocks = state_to_snapshot(&state).maze_unlocks.expect("decoded");
    assert_eq!(unlocks.vouchers, 0b11);
    assert_eq!(unlocks.runes[0], 0b111);
    assert_eq!(unlocks.runes[1..], [0; 7]);
    assert!(sub_packet_events(ffxi_proto::map::s2c::DUNGEON, &body[..68]).is_empty());
}

#[test]
fn equipped_npc_partial_packets_preserve_folded_and_published_appearance() {
    use crate::state::SessionState;
    use crate::wire_translate::{look_to_wire, state_to_snapshot};
    use ffxi_proto::decode::LookData;

    const ID: u32 = 0x0100_0701;
    const INDEX: u16 = 0x0701;
    let packet = |kind: u16, flags: u8, face: u8| {
        let mut body = [0u8; 80];
        body[..4].copy_from_slice(&ID.to_le_bytes());
        body[4..6].copy_from_slice(&INDEX.to_le_bytes());
        body[6] = flags;
        body[44..46].copy_from_slice(&kind.to_le_bytes());
        body[46] = face;
        body[47] = 3;
        for (slot, gear) in [101u16, 202, 303, 404, 505, 606, 707, 808]
            .into_iter()
            .enumerate()
        {
            body[48 + slot * 2..50 + slot * 2].copy_from_slice(&gear.to_le_bytes());
        }
        body
    };
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let apply = |state: &mut SessionState, body: &[u8]| {
        let mut kinds = held_actors(state);
        for event in sub_packet_events_with_kind_cache(
            ffxi_proto::map::s2c::CHAR_NPC,
            body,
            &names,
            0,
            &mut kinds,
        ) {
            state.apply_event(&event);
        }
    };
    // Kind 7 takes race from the first header byte, the face byte here.
    let appearance = |kind, face| LookData::Equipped {
        face,
        race: if kind == 7 { face } else { 3 },
        head: 101,
        body: 202,
        hands: 303,
        legs: 404,
        feet: 505,
        main: 606,
        sub: 707,
        ranged: 808,
    };

    for kind in [1, 7] {
        let mut state = SessionState::default();
        let mut initial = packet(kind, 0x57, 7);
        initial[20] = 1;
        initial[64..71].copy_from_slice(b"Initial");
        initial[26] = 83;
        apply(&mut state, &initial);
        assert_eq!(state.entities[0].look, Some(appearance(kind, 7)));
        assert_eq!(state.entities[0].hp_pct, Some(83));

        let mut ordinary = packet(kind, 0x09, 99);
        ordinary[47] = 99;
        ordinary[48..64].copy_from_slice(b"RenamedOverGear\0");
        ordinary[8..12].copy_from_slice(&12.5f32.to_le_bytes());
        ordinary[28] = 3;
        apply(&mut state, &ordinary);
        assert_eq!(state.entities[0].name.as_deref(), Some("RenamedOverGear"));
        assert_eq!(state.entities[0].pos.x, 12.5);
        assert_eq!(state.entities[0].status, 3);
        assert_eq!(state.entities[0].hp_pct, Some(83));
        assert_eq!(state.entities[0].look, Some(appearance(kind, 7)));

        let mut position = packet(kind, 0x01, 98);
        position[47] = 98;
        position[48..64].fill(0xFF);
        position[8..12].copy_from_slice(&25.0f32.to_le_bytes());
        apply(&mut state, &position);
        let snapshot = state_to_snapshot(&state);
        let entity = snapshot
            .entities
            .iter()
            .find(|entity| entity.id == ID)
            .unwrap();
        assert_eq!(entity.look, Some(look_to_wire(appearance(kind, 7))));
        assert_eq!(entity.name.as_deref(), Some("RenamedOverGear"));
        assert_eq!(entity.pos.x, 25.0);
        assert_eq!(entity.status, 0);

        let replacement = packet(kind, 0x10, 8);
        apply(&mut state, &replacement);
        assert_eq!(state.entities[0].look, Some(appearance(kind, 8)));
        assert_eq!(state.entities[0].pos.x, 25.0);
        apply(&mut state, &packet(kind, 0x10, 9)[..63]);
        assert_eq!(state.entities[0].look, Some(appearance(kind, 8)));

        for flags in [0x09, 0x01, 0x10] {
            let mut fresh = SessionState::default();
            apply(&mut fresh, &packet(kind, flags, 7));
            assert!(fresh.entities.is_empty(), "flags {flags:#04x}");
        }
        let mut fresh = SessionState::default();
        apply(&mut fresh, &packet(kind, 0x57, 7)[..63]);
        assert_eq!(fresh.entities[0].look, None);

        let mut despawn = packet(kind, 0x20, 7);
        despawn[28] = 2;
        apply(&mut state, &despawn);
        assert!(state.entities.is_empty());
    }
}

/// Battle-message events of one sub packet, then the level-up events its hold releases.
fn held_level_up_events(
    opcode: u16,
    body: &[u8],
    target_present: bool,
) -> (Vec<AgentEvent>, Vec<AgentEvent>) {
    let target = u32::from_le_bytes(body[4..8].try_into().unwrap());
    let mut kinds = std::collections::HashMap::new();
    if target_present {
        kinds.insert(target, CachedEntityKind::from(EntityKind::Mob));
    }
    let mut chat = ChatReceiptScope::new(false);
    let immediate = sub_packet_events_in_scope(
        opcode,
        body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        0,
        &mut kinds,
        &mut NpcNameResolver::new(None),
        &mut chat,
    );
    // The hold starts when the packet is handled, so this stamp is no earlier.
    let received = std::time::Instant::now();
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let wait = if target_present {
        super::level_up_hold::PRESENT_HOLD
    } else {
        super::level_up_hold::ABSENT_HOLD
    };
    let present = |id| kinds.contains_key(&id);
    chat.level_ups_mut()
        .release(received + wait / 2, present, &tx);
    assert!(rx.try_recv().is_err(), "released before the hold ended");
    chat.level_ups_mut().release(received + wait, present, &tx);
    let released = std::iter::from_fn(|| rx.try_recv().ok()).collect();
    (immediate, released)
}

#[test]
fn level_up_battle_packets_preserve_the_leveling_caster_through_viewer_dispatch() {
    // vendor/server/src/map/packets/s2c/0x029_battle_message.h PacketData;
    // vendor/server/src/map/packets/s2c/0x02d_battle_message2.h PacketData;
    // vendor/server/src/map/utils/charutils.cpp DistributeExperiencePoints;
    // vendor/server/src/map/enums/msg_basic.h MsgBasic::LevelUp.
    const TEST_PINNED_LEVEL_UP_MESSAGE: u16 = 9;
    const TEST_PINNED_BATTLE_BODY_LEN: usize = 24;
    const TEST_PINNED_MESSAGE_OFFSET: usize = 20;
    const LEVELING_CASTER: u32 = 0x1234_5678;
    const DEFEATED_TARGET: u32 = 0x8765_4321;
    let mut body = [0u8; TEST_PINNED_BATTLE_BODY_LEN];
    body[..4].copy_from_slice(&LEVELING_CASTER.to_le_bytes());
    body[4..8].copy_from_slice(&DEFEATED_TARGET.to_le_bytes());
    body[TEST_PINNED_MESSAGE_OFFSET..TEST_PINNED_MESSAGE_OFFSET + 2]
        .copy_from_slice(&TEST_PINNED_LEVEL_UP_MESSAGE.to_le_bytes());
    let is_level_up = |event: &AgentEvent| matches!(event, AgentEvent::LevelUp { .. });
    for opcode in [
        ffxi_proto::map::s2c::BATTLE_MESSAGE,
        ffxi_proto::map::s2c::BATTLE_MESSAGE2,
    ] {
        for present in [true, false] {
            // The level-up presentation waits; nothing of it is sent on receipt.
            let (immediate, released) = held_level_up_events(opcode, &body, present);
            assert!(immediate.is_empty(), "{immediate:?}");
            let level_ups: Vec<_> = released
                .into_iter()
                .filter(is_level_up)
                .filter_map(crate::wire_translate::event_to_viewer_event)
                .collect();
            assert_eq!(level_ups.len(), 1);
            assert!(matches!(
                level_ups[0],
                kuluu_snapshot::ViewerEvent::LevelUp {
                    player_id: LEVELING_CASTER
                }
            ));
        }
        assert!(
            !sub_packet_events(opcode, &body[..TEST_PINNED_MESSAGE_OFFSET])
                .iter()
                .any(is_level_up)
        );
        let mut unrelated = body;
        unrelated[TEST_PINNED_MESSAGE_OFFSET..TEST_PINNED_MESSAGE_OFFSET + 2].fill(0);
        assert!(!sub_packet_events(opcode, &unrelated)
            .iter()
            .any(is_level_up));
    }
}

/// The held set of docs/level-up-presentation-reference-observations-20261207.md, and
/// message 45, which the reference queues with them but presents at once.
#[test]
fn each_held_battle_message_waits_and_message_45_does_not() {
    const BODY_LEN: usize = 24;
    let is_line = |event: &AgentEvent| matches!(event, AgentEvent::ChatLine { .. });
    for (message, held) in [
        (1u16, true),
        (9, true),
        (11, true),
        (45, false),
        (50, true),
        (719, true),
        (811, true),
        (813, true),
    ] {
        let mut body = [0u8; BODY_LEN];
        body[..4].copy_from_slice(&0x1234_5678u32.to_le_bytes());
        body[4..8].copy_from_slice(&0x8765_4321u32.to_le_bytes());
        body[20..22].copy_from_slice(&message.to_le_bytes());
        for opcode in [
            ffxi_proto::map::s2c::BATTLE_MESSAGE,
            ffxi_proto::map::s2c::BATTLE_MESSAGE2,
        ] {
            for present in [false, true] {
                let (immediate, released) = held_level_up_events(opcode, &body, present);
                assert_eq!(!immediate.iter().any(is_line), held, "{message}");
                assert_eq!(released.iter().any(is_line), held, "{message}");
            }
        }
    }
}

fn sub_packet_events_with_names(
    opcode: u16,
    body: &[u8],
    names: &ffxi_dat::autotranslate_names::InstalledNames,
) -> Vec<AgentEvent> {
    sub_packet_events_for_actor(opcode, body, names, 0)
}

fn sub_packet_events_for_actor(
    opcode: u16,
    body: &[u8],
    names: &ffxi_dat::autotranslate_names::InstalledNames,
    self_char_id: u32,
) -> Vec<AgentEvent> {
    sub_packet_events_with_kind_cache(
        opcode,
        body,
        names,
        self_char_id,
        &mut std::collections::HashMap::new(),
    )
}

fn sub_packet_events_with_kind_cache(
    opcode: u16,
    body: &[u8],
    names: &ffxi_dat::autotranslate_names::InstalledNames,
    self_char_id: u32,
    kinds: &mut std::collections::HashMap<u32, CachedEntityKind>,
) -> Vec<AgentEvent> {
    sub_packet_events_with_npc_names(
        opcode,
        body,
        names,
        self_char_id,
        kinds,
        &mut NpcNameResolver::new(None),
    )
}

/// The events of a partial s2c 0x0D for a player the session already holds.
fn held_pc_events(body: &[u8]) -> Vec<AgentEvent> {
    let id = u32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    let mut kinds = std::collections::HashMap::from([(id, CachedEntityKind::from(EntityKind::Pc))]);
    sub_packet_events_with_kind_cache(
        ffxi_proto::map::s2c::CHAR_PC,
        body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        0,
        &mut kinds,
    )
}

fn sub_packet_events_with_npc_names(
    opcode: u16,
    body: &[u8],
    names: &ffxi_dat::autotranslate_names::InstalledNames,
    self_char_id: u32,
    kinds: &mut std::collections::HashMap<u32, CachedEntityKind>,
    npc_names: &mut NpcNameResolver,
) -> Vec<AgentEvent> {
    sub_packet_events_in_scope(
        opcode,
        body,
        names,
        self_char_id,
        kinds,
        npc_names,
        &mut ChatReceiptScope::new(false),
    )
}

fn sub_packet_events_in_scope(
    opcode: u16,
    body: &[u8],
    names: &ffxi_dat::autotranslate_names::InstalledNames,
    self_char_id: u32,
    kinds: &mut std::collections::HashMap<u32, CachedEntityKind>,
    npc_names: &mut NpcNameResolver,
    chat: &mut ChatReceiptScope,
) -> Vec<AgentEvent> {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx.clone(), self_char_id);
    std::mem::swap(&mut ctx.kind_cache, kinds);
    std::mem::swap(&mut ctx.npc_name_resolver, npc_names);
    handle_sub_packet(
        &framing::SubPacket {
            opcode,
            sequence: 0,
            data: body,
        },
        &mut ctx,
        names,
        chat,
    );
    std::mem::swap(&mut ctx.kind_cache, kinds);
    std::mem::swap(&mut ctx.npc_name_resolver, npc_names);
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

/// The marker follows the General (0x04) block of s2c 0x0D and ignores the Model (0x10) block
/// (docs/reference-citation-protocol-decode-contracts.json).
#[test]
fn char_pc_monstrosity_follows_the_general_block() {
    const SEND_FLAGS: usize = 6;
    const GENERAL: u8 = 0x04;
    const MODEL: u8 = 0x10;
    const FLAGS: std::ops::Range<usize> = 0x3A..0x3C;
    for (send_flag, word, expected) in [
        (GENERAL, 0x8001u16, Some(true)),
        (GENERAL, 0, Some(false)),
        (MODEL, 0x8001, None),
        (MODEL, 0, None),
        (GENERAL | MODEL, 0x8001, Some(true)),
    ] {
        let mut body = [0u8; FLAGS.end];
        body[0] = 1;
        body[SEND_FLAGS] = send_flag;
        body[FLAGS].copy_from_slice(&word.to_le_bytes());
        let marker = held_pc_events(&body)
            .into_iter()
            .find_map(|event| match event {
                AgentEvent::EntityUpserted { entity, .. } => {
                    Some(entity.monstrosity.map(|plate| plate.is_monstrosity()))
                }
                _ => None,
            });
        assert_eq!(
            marker,
            Some(expected),
            "send_flag {send_flag:#04x} word {word:#06x}"
        );
    }
}

/// A team code reaches an already listed player on a General-only s2c 0x0D.
#[test]
fn a_general_only_update_carries_a_new_team_code_to_the_snapshot() {
    use crate::state::SessionState;
    use crate::wire_translate::state_to_snapshot;
    const SEND_FLAGS: usize = 6;
    const GENERAL: u8 = 0x04;
    // The team byte is the second byte of the third flag word.
    const TEAM_BYTE: usize = 37;
    const BODY_LEN: usize = 0x3C;
    const FIRST_TEAM_CODE: u8 = 0x22;

    let mut state = SessionState::default();
    for code in [0, FIRST_TEAM_CODE] {
        let mut body = [0u8; BODY_LEN];
        body[0] = 1;
        body[SEND_FLAGS] = GENERAL;
        body[TEAM_BYTE] = code;
        for event in &held_pc_events(&body) {
            state.apply_event(event);
        }
        let snapshot = state_to_snapshot(&state);
        let player = snapshot
            .entities
            .iter()
            .find(|entity| entity.id == 1)
            .expect("listed player");
        assert_eq!(player.char_flags.allegiance, code);
    }
}

#[test]
// vendor/server/src/map/packets/entity_update.cpp CEntityUpdatePacket::updateWith
// vendor/server/src/map/packets/s2c/0x00a_login.h GP_SERV_COMMAND_LOGIN
pub(super) fn ferry_packet_state_contract() {
    use crate::state::SessionState;
    use crate::wire_translate::state_to_snapshot;
    use kuluu_snapshot::{EntityLook, Voyage};

    const SHIP: u32 = 17_793_088;
    const SHIP_INDEX: u16 = 64;
    const BODY_LEN: usize = 68;
    const SEND_FLAGS: usize = 6;
    const UPDATE_COMBAT: u8 = 7;
    const STATUS: usize = 28;
    const ANIMATION: usize = 27;
    const LOOK: usize = 44;
    const SELECTOR: usize = 48;
    const ANIMATION_START: usize = 52;
    const SHIP_MODEL: u16 = 4;
    const SELECTOR_VALUE: u32 = 14;
    const TIMESTAMP: u32 = 0x1200_3400;
    const ARRIVE: u8 = 18;
    const DEPART: u8 = 19;
    const DISAPPEAR: u8 = 2;
    const LOGIN_LEN: usize = 122;
    const LOGIN_ZONE: usize = 44;
    const VOYAGE_START: usize = 116;
    const VOYAGE_DURATION: usize = 120;
    const VOYAGE_FLAGS: usize = 35;
    const ROUTE_FLAGS: usize = 38;
    const REVERSE: u8 = 4;
    const ROUTE: u8 = 2;
    const ROUTE_SHIFT: u8 = 3;
    const JOURNEY_ZONE: u32 = 228;
    const DURATION: u16 = 897;

    let mut body = [0u8; BODY_LEN];
    body[..4].copy_from_slice(&SHIP.to_le_bytes());
    body[4..6].copy_from_slice(&SHIP_INDEX.to_le_bytes());
    body[SEND_FLAGS] = UPDATE_COMBAT;
    body[LOOK..LOOK + 2].copy_from_slice(&SHIP_MODEL.to_le_bytes());
    body[SELECTOR..SELECTOR + 4].copy_from_slice(&SELECTOR_VALUE.to_le_bytes());
    let mut state = SessionState::default();
    for (animation, status, timestamp) in
        [(ARRIVE, 0, TIMESTAMP), (DEPART, DISAPPEAR, TIMESTAMP + 1)]
    {
        body[ANIMATION] = animation;
        body[STATUS] = status;
        body[ANIMATION_START..ANIMATION_START + 4].copy_from_slice(&timestamp.to_le_bytes());
        let events = sub_packet_events(ffxi_proto::map::s2c::CHAR_NPC, &body);
        assert!(!events
            .iter()
            .any(|event| matches!(event, AgentEvent::EntityRemoved { .. })));
        for event in events {
            state.apply_event(&event);
        }
        let snapshot = state_to_snapshot(&state);
        let ship = snapshot
            .entities
            .iter()
            .find(|entity| entity.id == SHIP)
            .unwrap();
        assert_eq!(
            ship.look,
            Some(EntityLook::Transport {
                size: SHIP_MODEL,
                model_id: Some(SELECTOR_VALUE),
                animation_start: Some(timestamp),
                travel_secs: None,
            })
        );
        assert_eq!(ship.animation, animation);
        assert_eq!(ship.is_invisible(), status == DISAPPEAR);
    }

    let mut login = [0u8; LOGIN_LEN];
    login[LOGIN_ZONE..LOGIN_ZONE + 4].copy_from_slice(&JOURNEY_ZONE.to_le_bytes());
    login[VOYAGE_START..VOYAGE_START + 4].copy_from_slice(&TIMESTAMP.to_le_bytes());
    login[VOYAGE_DURATION..VOYAGE_DURATION + 2].copy_from_slice(&DURATION.to_le_bytes());
    login[VOYAGE_FLAGS] = REVERSE;
    login[ROUTE_FLAGS] = ROUTE << ROUTE_SHIFT;
    let events = sub_packet_events(ffxi_proto::map::s2c::LOGIN, &login);
    let zone_at = events
        .iter()
        .position(|event| matches!(event, AgentEvent::ZoneChanged { .. }))
        .unwrap();
    let voyage_at = events
        .iter()
        .position(|event| matches!(event, AgentEvent::VoyageSynced { .. }))
        .unwrap();
    assert!(voyage_at > zone_at);
    for event in events {
        state.apply_event(&event);
    }
    assert_eq!(
        state_to_snapshot(&state).voyage,
        Some(Voyage {
            start: TIMESTAMP,
            duration: DURATION,
            reverse: true,
            route: ROUTE,
        })
    );
    assert!(state.entities.iter().all(|entity| entity.id != SHIP));
    login[VOYAGE_START..].fill(0);
    for event in sub_packet_events(ffxi_proto::map::s2c::LOGIN, &login) {
        state.apply_event(&event);
    }
    assert_eq!(state_to_snapshot(&state).voyage, None);
}

/// s2c 0x058 ASSIST is the server's retarget push (`/assist`, engage,
/// auto-target-after-kill); the dispatch must turn `AssistNo` into the client's
/// new target (vendor/server/src/map/packets/s2c/0x058_assist.h).
#[test]
fn assist_packet_retargets_to_assist_no() {
    use ffxi_proto::decode::Assist;

    let mut body = vec![0u8; Assist::SIZE];
    body[Assist::UNIQUE_NO_OFFSET..Assist::UNIQUE_NO_OFFSET + 4]
        .copy_from_slice(&0x0100_0F42u32.to_le_bytes());
    body[Assist::ASSIST_NO_OFFSET..Assist::ASSIST_NO_OFFSET + 4]
        .copy_from_slice(&0x0100_07D1u32.to_le_bytes());
    body[Assist::ACT_INDEX_OFFSET..Assist::ACT_INDEX_OFFSET + 2]
        .copy_from_slice(&0x0442u16.to_le_bytes());

    let mut kinds =
        std::collections::HashMap::from([(0x0100_07D1, CachedEntityKind::from(EntityKind::Mob))]);
    let events = sub_packet_events_with_kind_cache(
        ffxi_proto::map::s2c::ASSIST,
        &body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        0,
        &mut kinds,
    );
    assert!(
        matches!(
            events.as_slice(),
            [AgentEvent::TargetChanged {
                target_id: Some(0x0100_07D1),
            }]
        ),
        "{events:?}"
    );

    let unloaded = sub_packet_events(ffxi_proto::map::s2c::ASSIST, &body);
    assert!(unloaded.is_empty(), "{unloaded:?}");
}

/// LSB builds the packet over a zeroed buffer and leaves `AssistNo` at 0 when
/// the target went away (`CCharEntity::OnChangeTarget` with a null target,
/// 0x058_assist.cpp GP_SERV_COMMAND_ASSIST::GP_SERV_COMMAND_ASSIST), so 0 must not be reported as entity 0.
#[test]
fn assist_packet_reports_a_zero_assist_no_as_no_target() {
    let events = sub_packet_events(
        ffxi_proto::map::s2c::ASSIST,
        &[0u8; ffxi_proto::decode::Assist::SIZE],
    );
    assert!(
        matches!(
            events.as_slice(),
            [AgentEvent::TargetChanged { target_id: None }]
        ),
        "{events:?}"
    );
}

#[test]
fn assist_packet_rejects_a_truncated_body() {
    let events = sub_packet_events(
        ffxi_proto::map::s2c::ASSIST,
        &[0u8; ffxi_proto::decode::Assist::SIZE - 1],
    );
    assert!(events.is_empty(), "{events:?}");
}

#[test]
fn death_menu_packet_emits_the_server_offer() {
    use ffxi_proto::decode::DeathMenuOffer;

    const DEATH_MENU_BODY_SIZE: usize = 8;
    const DEATH_MENU_TRACTOR_TYPE: u16 = 2;
    let mut body = [0u8; DEATH_MENU_BODY_SIZE];
    body[0..4].copy_from_slice(&0x0102_0304u32.to_le_bytes());
    body[4..6].copy_from_slice(&0x0506u16.to_le_bytes());
    body[6..8].copy_from_slice(&DEATH_MENU_TRACTOR_TYPE.to_le_bytes());

    let events = sub_packet_events(ffxi_proto::map::s2c::DEATH_MENU, &body);
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::DeathMenuUpdated {
            offer: Some(DeathMenuOffer::Tractor),
        }]
    ));
}

/// s2c 0x05B mode 3 starts `pop0` and mode 6 `pop1` on any entity. The player gets the pop as
/// well as the position; another entity's position is not applied.
#[test]
fn a_pop_position_starts_the_pop_routine_of_its_entity() {
    const PLAYER: u32 = 0x1234;
    const NPC: u32 = 17_842_642;
    let events = |id: u32, mode: u8| {
        let mut body = [0u8; 24];
        body[12..16].copy_from_slice(&id.to_le_bytes());
        body[18] = mode;
        sub_packet_events_for_actor(
            ffxi_proto::map::s2c::WPOS,
            &body,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            PLAYER,
        )
    };
    for (mode, expected) in [(3, *b"pop0"), (6, *b"pop1")] {
        assert!(matches!(
            events(NPC, mode).as_slice(),
            [AgentEvent::ActorPop { actor_id: NPC, routine }] if *routine == expected
        ));
        assert!(matches!(
            events(PLAYER, mode).as_slice(),
            [AgentEvent::ForcedMove { .. }, AgentEvent::ActorPop { actor_id: PLAYER, routine }]
                if *routine == expected
        ));
    }
    for mode in [0, 1, 2, 5, 8, 9, 10] {
        assert!(events(NPC, mode).is_empty(), "mode {mode}");
    }
}

#[test]
fn placement_mode_7_drops_the_own_sub_area_only() {
    const PLAYER: u32 = 0x1234;
    let events = |id: u32| {
        let mut body = [0u8; 24];
        body[12..16].copy_from_slice(&id.to_le_bytes());
        body[18] = ffxi_proto::decode::POS_MODE_DROPS_SUB_AREA;
        sub_packet_events_for_actor(
            ffxi_proto::map::s2c::WPOS,
            &body,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            PLAYER,
        )
    };
    assert!(matches!(
        events(PLAYER).as_slice(),
        [AgentEvent::ForcedMove { .. }, AgentEvent::SubAreaDropped]
    ));
    assert!(events(PLAYER + 1).is_empty());
}

#[test]
fn death_menu_packet_rejects_a_truncated_body() {
    let events = sub_packet_events(ffxi_proto::map::s2c::DEATH_MENU, &[0; 7]);
    assert!(events.is_empty());
    assert!(
        !first_decode_err(ffxi_proto::map::s2c::DEATH_MENU),
        "the decode failure must have passed through the warning dedup gate"
    );
}

/// `ZoneChanged` clears `SessionState::current_weather`, so the LOGIN arm
/// must emit the 0x00A zone-in weather *after* it. Reversed, a zoning
/// character renders the default sky until the next 0x057 — which LSB only
/// sends on a weather change (vendor/server/src/map/zone.cpp CZone::SetWeather).
#[test]
fn login_emits_zone_in_weather_after_the_zone_change() {
    const WEATHER_NUMBER: u16 = 4;
    use ffxi_proto::decode::ServerLogin;

    let mut body = vec![0u8; ServerLogin::WEATHER_OFFSET_TIME_OFFSET + 4];
    body[ServerLogin::WEATHER_NUMBER_OFFSET..ServerLogin::WEATHER_NUMBER_OFFSET + 2]
        .copy_from_slice(&WEATHER_NUMBER.to_le_bytes());

    let events = sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body);
    let zone_at = events
        .iter()
        .position(|e| matches!(e, AgentEvent::ZoneChanged { .. }))
        .expect("LOGIN emits ZoneChanged");
    let weather_at = events
            .iter()
            .position(
                |e| matches!(e, AgentEvent::WeatherUpdated { weather_number, transition_minutes: 0 } if *weather_number == WEATHER_NUMBER),
            )
            .expect("LOGIN emits the zone-in weather");
    assert!(
        weather_at > zone_at,
        "WeatherUpdated must follow ZoneChanged, got {events:?}"
    );
}

/// A 0x00A with ZoneNo 286, MapNumber 104 and ZoneSubNo 1000 draws zone 104's
/// terrain, keeps zone 286 for the zone id, and keys the dialog overlay on the
/// sub number. An ordinary login (MapNumber equal to ZoneNo, or 0) sends no area.
#[test]
fn login_map_number_selects_the_area_and_zone_no_keeps_the_zone() {
    let login = |map: u16| {
        let mut body = vec![0u8; 0x100];
        body[44..48].copy_from_slice(&286u32.to_le_bytes());
        body[0x3E..0x3E + 2].copy_from_slice(&map.to_le_bytes());
        body[0x9A..0x9A + 2].copy_from_slice(&1000u16.to_le_bytes());
        sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body)
    };
    let events = login(104);
    let zone_at = events
        .iter()
        .position(|e| matches!(e, AgentEvent::ZoneChanged { to: 286, .. }))
        .expect("the zone stays ZoneNo");
    let area_at = events
        .iter()
        .position(|e| matches!(e, AgentEvent::ZoneAreaSynced { area_zone: 104 }))
        .expect("MapNumber names the area");
    assert!(
        area_at > zone_at,
        "the area follows the clearing ZoneChanged"
    );

    for map in [286, 0] {
        assert!(
            !login(map)
                .iter()
                .any(|e| matches!(e, AgentEvent::ZoneAreaSynced { .. })),
            "MapNumber {map} is the zone's own area"
        );
    }
}

/// `ZoneChanged` clears `SessionState::death_homepoint_secs`, and 0x037
/// CHAR_STATUS only arrives on a status *change*, so a character who zoned in
/// still KO'd depends on the LOGIN arm re-publishing the timer afterwards.
#[test]
fn login_emits_the_homepoint_timer_after_the_zone_change_only_while_ko() {
    use ffxi_proto::decode::{dead_counter_seconds_until_homepoint, PosHead, ServerLogin};

    /// An arbitrary counter, converted by the decoder's own formula rather than a
    /// second copy of it here.
    const DEAD_COUNTER: u32 = 129_600;
    const FULL_HP_PCT: u8 = 100;
    let remaining = dead_counter_seconds_until_homepoint(DEAD_COUNTER);
    assert!(remaining > 0, "the fixture must describe a live countdown");

    let mut body = vec![0u8; ServerLogin::DEAD_COUNTER_OFFSET + 4];
    body[ServerLogin::DEAD_COUNTER_OFFSET..ServerLogin::DEAD_COUNTER_OFFSET + 4]
        .copy_from_slice(&DEAD_COUNTER.to_le_bytes());

    body[PosHead::HPP_OFFSET] = FULL_HP_PCT;
    assert!(
        !sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body)
            .iter()
            .any(|e| matches!(e, AgentEvent::DeathTimerUpdated { .. })),
        "a living character carries the same counter and must publish no timer"
    );

    body[PosHead::HPP_OFFSET] = 0;
    let events = sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body);
    let zone_at = events
        .iter()
        .position(|e| matches!(e, AgentEvent::ZoneChanged { .. }))
        .expect("LOGIN emits ZoneChanged");
    let timer_at = events
        .iter()
        .position(|e| {
            matches!(
                e,
                AgentEvent::DeathTimerUpdated {
                    seconds_until_homepoint: Some(secs),
                } if *secs == remaining
            )
        })
        .expect("LOGIN emits the zone-in homepoint timer");
    assert!(
        timer_at > zone_at,
        "DeathTimerUpdated must follow ZoneChanged, got {events:?}"
    );
}

/// A 0x051 body whose GrapIDTbl does not decode must go through
/// [`warn_decode_err`] like every sibling arm — dropped silently, a wrong
/// body-offset assumption looks exactly like "self kept the launcher seed"
/// with nothing in the log. Observed through the dedup gate, which
/// `warn_decode_err` consumes for the opcode it logs.
#[test]
fn grap_list_decode_failure_is_logged() {
    use ffxi_proto::decode::LookData;
    use ffxi_proto::map::s2c;

    let body = vec![0u8; LookData::GRAP_LIST_TBL_OFFSET + LookData::GRAP_ID_TBL_LEN];
    assert!(
        LookData::decode_grap_list(&body).is_none(),
        "a zeroed GrapIDTbl is the undecodable case"
    );
    assert!(
        sub_packet_events(s2c::GRAP_LIST, &body).is_empty(),
        "no look is published from an undecodable body"
    );
    assert!(
        !first_decode_err(s2c::GRAP_LIST),
        "the failure must have been reported, consuming the dedup gate"
    );
}

#[test]
fn decode_err_dedup_is_per_opcode() {
    // Opcodes chosen well outside the retail range so parallel tests that
    // exercise real decode paths cannot race on the same entries.
    const DEDUP_OPCODE_A_PINNED: u16 = 0xFFFE;
    const DEDUP_OPCODE_B_PINNED: u16 = 0xFFFD;
    assert!(
        first_decode_err(DEDUP_OPCODE_A_PINNED),
        "first failure must pass the gate"
    );
    assert!(
        !first_decode_err(DEDUP_OPCODE_A_PINNED),
        "repeat failure for the same opcode must be deduped"
    );
    assert!(
        first_decode_err(DEDUP_OPCODE_B_PINNED),
        "dedup must be per-opcode, not global"
    );
}

#[test]
fn origin_seed_with_valid_fallback_is_repaired() {
    let dest = v(-16.039, -132.804, -4.217);
    assert_eq!(
        apply_zoneline_spawn_fallback(v(0.0, 0.0, 0.0), Some(dest)),
        dest,
        "origin seed must be replaced by the baked destination"
    );
}

#[test]
fn sane_seed_is_never_overridden() {
    let server = v(573.0, -326.6, -1.1);
    let dest = v(-16.039, -132.804, -4.217);
    assert_eq!(
        apply_zoneline_spawn_fallback(server, Some(dest)),
        server,
        "a non-origin server seed must win over the fallback"
    );
}

#[test]
fn origin_seed_without_fallback_stays_origin() {
    assert_eq!(
        apply_zoneline_spawn_fallback(v(0.0, 0.0, 0.0), None),
        v(0.0, 0.0, 0.0)
    );
}

#[test]
fn origin_fallback_does_not_replace_origin_seed() {
    assert_eq!(
        apply_zoneline_spawn_fallback(v(0.0, 0.0, 0.0), Some(v(0.2, -0.1, 0.0))),
        v(0.0, 0.0, 0.0)
    );
}

#[test]
fn myroom_login_keeps_forced_origin_seed() {
    // vendor/server/scripts/globals/moghouse.lua moghouseZoneLines setPos(0, 0, 0, 192):
    // the MH origin spawn is authoritative, not a bad seed to repair.
    let town_side = v(162.591, -4.103, 162.423);
    assert_eq!(
        spawn_seed_pos(v(0.0, 0.0, 0.0), Some(town_side), true),
        v(0.0, 0.0, 0.0),
        "MYROOM login must not be desynced to the town-side to_pos"
    );
    assert_eq!(
        spawn_seed_pos(v(0.0, 0.0, 0.0), Some(town_side), false),
        town_side,
        "outside MYROOM the origin repair still applies"
    );
}

/// A far (>snap) self-position carrier snaps us to the server in steady state, but
/// during the post-zone-in settle window (`refuse_snap`) it is an out-of-order /
/// duplicate position from around the transition and must keep our local seed instead
/// of yanking us into another zone's coordinate space ("same spot, different zone").
#[test]
fn far_carrier_snaps_in_steady_state_but_not_during_settle() {
    let local = v(-15.0, -132.8, -4.2);
    let stale = v(579.5, -305.1, -1.9);

    assert!(
        matches!(
            reconcile_self_pos(local, stale, false),
            SelfPosReconcile::Snap
        ),
        "steady state: a far carrier snaps to the server"
    );
    assert!(
        matches!(
            reconcile_self_pos(local, stale, true),
            SelfPosReconcile::KeepLocal
        ),
        "settle window: a far (out-of-order) carrier keeps our local seed"
    );

    let near = v(-14.0, -132.8, -4.2);
    assert!(
        matches!(
            reconcile_self_pos(local, near, true),
            SelfPosReconcile::KeepLocal
        ),
        "close carrier keeps local regardless of settle window"
    );
}

/// Pins the XIM doorOffset branches (AssetViewer.kt): 2F interiors
/// shift the door 3.15 yalms along native z, the [S]-city/Adoulin bases shift
/// along x.
#[test]
fn mh_door_pos_applies_xim_per_model_offsets() {
    assert_eq!(mh_door_pos(257), v(0.0, -8.0, -1.0), "classic 1F");
    assert_eq!(mh_door_pos(745), v(-0.5, -8.0, -1.0), "San d'Oria [S]");
    assert_eq!(mh_door_pos(219), v(-1.0, -8.0, -1.0), "Windurst [S]");
    assert_eq!(mh_door_pos(292), v(-1.0, -8.0, -1.0), "Adoulin");
    assert_eq!(mh_door_pos(199), v(-1.15, -8.0, -1.0), "Bastok [S]");
    for model in 615..=618 {
        let pos = mh_door_pos(model);
        assert_eq!((pos.x, pos.z), (0.0, -1.0), "2F model {model}");
        assert!(
            (pos.y - (-8.0 - 3.15)).abs() < 1e-5,
            "2F model {model} ground offset, got {}",
            pos.y
        );
    }
}

#[test]
fn myroom_job_packet_layout_matches_lsb_struct() {
    let buf = build_subpacket_myroom_job(0xBEEF, Some(5), Some(13));
    assert_eq!(buf.len(), 8, "4 hdr + MainJobIndex + SupportJobIndex + pad");
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::MYROOM_JOB,
        "opcode MYROOM_JOB"
    );
    assert_eq!(id_and_size >> 9, 2, "size_words");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(buf[4], 5, "MainJobIndex");
    assert_eq!(buf[5], 13, "SupportJobIndex");
    assert_eq!(&buf[6..8], &[0, 0], "padding00");

    let keep = build_subpacket_myroom_job(0, None, None);
    assert_eq!(&keep[4..6], &[0, 0], "None → 0 = keep current job");
}

/// The reference's own bytes for `/wave`, `/wave` at a player and `/panic motion`
/// (docs/untargeted-emote-observations-20261223.json).
#[test]
fn emote_packets_match_the_reference_bytes() {
    let cases = [
        ((0x0101, 0, 0, 8, 0), "5d080101000000000000080000000000"),
        (
            (0x017C, 0x12, 0x402, 8, 0),
            "5d087c01120000000204080000000000",
        ),
        ((0x0194, 0, 0, 0x1D, 2), "5d0894010000000000001d0200000000"),
    ];
    for ((sync, unique_no, act_index, number, mode), want) in cases {
        let got: String = build_subpacket_motion(sync, unique_no, act_index, number, mode, 0)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(got, want);
    }
}

/// Pins the c2s 0x05D GP_CLI_COMMAND_MOTION layout
/// (vendor/server/src/map/packets/c2s/0x05d_motion.h): Mode at byte 11,
/// BEFORE Param — the s2c 0x05A layout puts Mode after Param, so a
/// transposition between the two must fail here.
#[test]
fn motion_packet_layout_matches_lsb_struct() {
    use ffxi_proto::map::emote;
    let buf = build_subpacket_motion(
        0xBEEF,
        0x0100_0F43,
        0x0443,
        emote::BELL,
        emote::mode::MOTION,
        emote::BELL_NOTE_MIN,
    );
    assert_eq!(
        buf.len(),
        16,
        "hdr + UniqueNo + ActIndex + Number/Mode/Param/pad"
    );
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::MOTION,
        "opcode"
    );
    assert_eq!(id_and_size >> 9, 4, "size_words");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(
        u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
        0x0100_0F43,
        "UniqueNo"
    );
    assert_eq!(u16::from_le_bytes([buf[8], buf[9]]), 0x0443, "ActIndex");
    assert_eq!(buf[10], emote::BELL, "Number");
    assert_eq!(buf[11], emote::mode::MOTION, "Mode precedes Param (c2s)");
    assert_eq!(
        u16::from_le_bytes([buf[12], buf[13]]),
        emote::BELL_NOTE_MIN,
        "Param"
    );
    assert_eq!(&buf[14..16], &[0, 0], "padding00");
}

/// c2s 0x114 MAP_MARKERS is header-only (4 bytes, 1 word).
#[test]
fn map_markers_req_is_header_only() {
    let buf = build_subpacket_map_markers_req(0x2345);
    assert_eq!(buf.len(), 4);
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::MAP_MARKERS
    );
    assert_eq!(id_and_size >> 9, 1, "size_words");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x2345, "sync");
}

/// c2s 0x11D is 12 bytes: id, entity index, two zero bytes. c2s 0x113 is 12 bytes: the
/// mode word and the chair number.
#[test]
fn jump_and_chair_requests_carry_their_words() {
    let jump = build_subpacket_jump(1, 0x0102_0304, 0x0506);
    assert_eq!(
        u16::from_le_bytes([jump[0], jump[1]]) & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::JUMP
    );
    assert_eq!(&jump[4..], &[4, 3, 2, 1, 6, 5, 0, 0]);
    let chair = build_subpacket_sitchair(1, 2, 9);
    assert_eq!(
        u16::from_le_bytes([chair[0], chair[1]]) & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::SITCHAIR
    );
    assert_eq!(&chair[4..], &[2, 0, 0, 0, 9, 0, 0, 0]);
}

/// c2s 0x119 GP_CLI_COMMAND_EMOTE_LIST is header-only (4 bytes, 1 word).
#[test]
fn emote_list_req_is_header_only() {
    let buf = build_subpacket_emote_list_req(0x1234);
    assert_eq!(buf.len(), 4);
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::EMOTE_LIST
    );
    assert_eq!(id_and_size >> 9, 1, "size_words");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234, "sync");
}

// Citation: vendor/server/src/map/packets/c2s/0x0f4_tracking_list.h — the
// wide-scan list request carries uint32 SendFlg and LSB only frames a reply
// when SendFlg == 1. A drive-by edit that zeroed/dropped it would silently
// stop wide-scan from ever populating.
#[test]
fn tracking_list_req_carries_sendflg_one() {
    let buf = build_subpacket_tracking_list(0x1234);
    assert_eq!(buf.len(), 8);
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::TRACKING_LIST
    );
    assert_eq!(id_and_size >> 9, 2, "size_words");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234, "sync");
    assert_eq!(
        u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
        ffxi_proto::map::tracking::SEND_FLG_REQUEST,
        "SendFlg must be 1",
    );
    assert_eq!(ffxi_proto::map::tracking::SEND_FLG_REQUEST, 1);
}

/// Mirrors the LSB 0x05D validator gate order (0x05d_motion.cpp).
#[test]
fn emote_send_block_mirrors_lsb_validator() {
    use ffxi_proto::map::emote;
    assert_eq!(emote_send_block_reason(8, emote::mode::ALL, 0, false), None);
    assert!(
        emote_send_block_reason(8, emote::mode::ALL, 0, true).is_some(),
        "blockedBy InEvent"
    );
    assert!(
        emote_send_block_reason(8, 3, 0, false).is_some(),
        "oneOf<EmoteMode>"
    );
    assert!(
        emote_send_block_reason(39, emote::mode::ALL, 0, false).is_some(),
        "39 is a gap in the Emote enum"
    );
    assert!(
        emote_send_block_reason(emote::BELL, emote::mode::ALL, 5, false).is_some(),
        "bell note below 0x06"
    );
    assert_eq!(
        emote_send_block_reason(emote::BELL, emote::mode::ALL, emote::BELL_NOTE_MAX, false),
        None
    );
}

#[test]
fn an_event_text_entry_prompt_is_not_logged_as_speech() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let items = crate::event_dialog::ItemWording::default();
    let mut dialog = crate::state::DialogState {
        prompt: Some("Enter number:".into()),
        text_entry: true,
        ..Default::default()
    };
    emit_event_speech_to_chat(&tx, &dialog, &items);
    assert!(
        rx.try_recv().is_err(),
        "the prompt is the input bar's label"
    );
    dialog.text_entry = false;
    emit_event_speech_to_chat(&tx, &dialog, &items);
    assert!(matches!(rx.try_recv(), Ok(AgentEvent::ChatLine { .. })));
}

#[test]
fn event_speech_with_a_log_mode_logs_as_that_game_message() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let items = crate::event_dialog::ItemWording::default();
    let mut dialog = crate::state::DialogState {
        prompt: Some("Your  will be consumed.".into()),
        npc_name: Some("Temenos Furnace".into()),
        log_mode: std::num::NonZeroU8::new(123),
        ..Default::default()
    };
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(123)
        }
    );
    assert_eq!(line.text, "Your  will be consumed.");
    dialog.log_mode = None;
    dialog.npc_name = None;
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(line.channel, ChatChannel::Say);
}

#[test]
fn event_speech_with_a_speaker_logs_as_prefixed_mode_152() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let items = crate::event_dialog::ItemWording::default();
    let mut dialog = crate::state::DialogState {
        prompt: Some("Good tidings to you.".into()),
        npc_name: Some("Andreine".into()),
        ..Default::default()
    };
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(152)
        }
    );
    assert_eq!(line.text, "Andreine : Good tidings to you.");
    assert!(rx.try_recv().is_err(), "one visible line");

    dialog.npc_name = Some(String::new());
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(line.channel, ChatChannel::Say);
    assert_eq!(line.text, "Good tidings to you.");

    // An actor whose name is empty still speaks.
    dialog.speaker_index = Some(4);
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(152)
        }
    );
    assert_eq!(line.text, " : Good tidings to you.");
}

#[test]
fn a_continuation_segment_logs_without_the_speaker_name() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let items = crate::event_dialog::ItemWording::default();
    let shown = "But before that...\nMy stomach-womach demands recompense!";
    let dialog = crate::state::DialogState {
        prompt: Some(shown.into()),
        npc_name: Some("Tuffle-Buffle".into()),
        appended_from: "But before that...\n".len() as u32,
        continues_message: true,
        ..Default::default()
    };
    emit_event_speech_to_chat(&tx, &dialog, &items);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("the speech logs a chat line");
    };
    assert_eq!(line.text, "My stomach-womach demands recompense!");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(152)
        }
    );
}

#[test]
fn event_speech_colours_the_item_it_names() {
    let text = "Oh, and take this. It's an adventurer coupon.\nArva should give you money for it.";
    let spans = event_speech_item_spans(
        text,
        &[0, 0, 0, 0, 0, 0, 0, 536],
        &crate::event_dialog::ItemWording::default(),
    );
    let kinds: Vec<(&str, crate::state::ChatSpanKind)> =
        spans.iter().map(|s| (s.text.as_str(), s.kind)).collect();
    assert_eq!(
        kinds[1],
        ("adventurer coupon", crate::state::ChatSpanKind::Item)
    );
    assert_eq!(
        spans.iter().map(|s| s.text.as_str()).collect::<String>(),
        text
    );
    assert!(event_speech_item_spans(
        "Hello.",
        &[536],
        &crate::event_dialog::ItemWording::default()
    )
    .is_empty());
}

/// Unity join dialogue (zone 230 entry 16179): the objective name logs as an
/// Objective span (kuluu-next-yxn4.130).
#[test]
fn event_speech_colours_the_objective_it_names() {
    let text = "Why, sweetie--is that All for One you have set there?";
    let start = text.find("All").unwrap() as u32;
    let colors = [kuluu_snapshot::ChoiceColorRun {
        start,
        end: start + "All for One".len() as u32,
        code: kuluu_snapshot::CHOICE_RUN_OBJECTIVE,
    }];
    let spans = event_speech_spans(
        text,
        &[0, 5],
        &crate::event_dialog::ItemWording::default(),
        &colors,
    );
    let kinds: Vec<_> = spans.iter().map(|s| (s.text.as_str(), s.kind)).collect();
    assert_eq!(
        kinds[1],
        ("All for One", crate::state::ChatSpanKind::Objective)
    );
    assert_eq!(
        spans.iter().map(|s| s.text.as_str()).collect::<String>(),
        text
    );
}

/// Keturah's keyword runs: each `{SetColor:5}` run becomes a Highlight span,
/// and the spans still cover the plain text (kuluu-next-yxn4.84).
#[test]
fn event_speech_colours_keyword_runs() {
    let text = "That's right, I'm talking about the all new, completely original \u{201c}Chocobo Hot and Cold Game\u{201d}!";
    let run = |word: &str| {
        let start = text.find(word).unwrap();
        kuluu_snapshot::ChoiceColorRun {
            start: start as u32,
            end: (start + word.len()) as u32,
            code: 5,
        }
    };
    let spans = event_speech_spans(
        text,
        &[],
        &crate::event_dialog::ItemWording::default(),
        &[run("new"), run("original")],
    );
    let coloured: Vec<(&str, crate::state::ChatSpanKind)> = spans
        .iter()
        .filter(|s| s.kind != crate::state::ChatSpanKind::Text)
        .map(|s| (s.text.as_str(), s.kind))
        .collect();
    assert_eq!(
        coloured,
        [
            ("new", crate::state::ChatSpanKind::Highlight),
            ("original", crate::state::ChatSpanKind::Highlight),
        ]
    );
    let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(joined, text);
}

/// The reference's request for actor index 2: 16 04, sequence, 02 00 00 00.
#[test]
fn actor_request_carries_the_index_after_the_header() {
    let buf = build_subpacket_actor_request(0x0040, 2);
    assert_eq!(buf, [0x16, 0x04, 0x40, 0x00, 0x02, 0x00, 0x00, 0x00]);
}

#[test]
fn door_menu_picks_encode_zmrq_maprect_pairs() {
    use crate::local_menu::{Advance, LocalMenuSession, HOME_ROW};
    use crate::state::MyRoomInfo;

    let room = MyRoomInfo {
        model: 257,
        sub_map: 0,
        exit_bit: 1,
    };
    let mut menu = LocalMenuSession::new();
    let frame = menu.open_mh_destinations(&room, None);
    let idx = frame
        .choices
        .iter()
        .position(|c| c == HOME_ROW)
        .expect(HOME_ROW);
    let Advance::Exit(kind) = menu.advance(Some(idx as u32)) else {
        panic!("{HOME_ROW} must be a terminal exit");
    };
    let (bit, mode) = kind.wire_pair();
    let buf = build_subpacket_maprect_mh_exit(7, bit, mode);
    assert_eq!(&buf[4..8], b"zmrq", "RectID fourcc");
    assert_eq!(buf[22], 1, "MyRoomExitBit for {HOME_ROW}");
    assert_eq!(buf[23], 0, "MyRoomExitMode for {HOME_ROW}");
    assert_eq!(u32::from_le_bytes(*b"zmrq"), ZMRQ_LE);
}

/// The only bytes the reference writes for a crossed zone line are the header and the line id
/// (docs/charts/packet-request-bytes.md, Zone line request).
#[test]
fn a_zone_line_request_holds_the_line_id_only() {
    let packet = codec::build_subpacket_maprect(0x50, u32::from_le_bytes(*b"z2s4"));
    assert_eq!(
        packet,
        b"\x5e\x0c\x50\x00z2s4\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"
    );
}

/// The three c2s 0x05E payloads the reference sent from a San d'Oria Mog House
/// (docs/mog-house-change-floors-c2s-observations-20261215.json), byte for byte.
#[test]
fn mog_house_exit_matches_the_reference_payloads() {
    use crate::state::MogHouseExit;
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let cases = [
        (
            0x50,
            MogHouseExit::Mog2F { exit_bit: 1 },
            "5e0c50007a6d72710000000000000000000000000000017d",
        ),
        (
            0x52,
            MogHouseExit::Mog1F { exit_bit: 1 },
            "5e0c52007a6d72710000000000000000000000000000017e",
        ),
        (
            0x98,
            MogHouseExit::Home { exit_bit: 1 },
            "5e0c98007a6d727100000000000000000000000000000100",
        ),
    ];
    for (sync, kind, want) in cases {
        let (bit, mode) = kind.wire_pair();
        assert_eq!(
            hex(&build_subpacket_maprect_mh_exit(sync, bit, mode)),
            want,
            "{kind:?}"
        );
    }
}

#[test]
fn baked_zoneline_resolves_bastok_mines_destination() {
    let to_pos = ffxi_zone::to_pos_for_line(813314682)
        .expect("line 813314682 (S. Gustaberg → Bastok Mines) must exist");
    let dest = v(to_pos[0], to_pos[1], to_pos[2]);
    assert!(
        apply_zoneline_spawn_fallback(v(0.0, 0.0, 0.0), Some(dest)) == dest,
        "baked to_pos {to_pos:?} should be treated as a valid destination"
    );
}

const DYNAMIC_TARGID: u16 = 0x712;

#[test]
fn equipped_look_is_a_mob_only_with_the_monster_flag() {
    assert_eq!(classify_char_npc(Some(1), false, true), EntityKind::Mob);
    assert_eq!(
        classify_char_npc(Some(1), false, false),
        EntityKind::Npc,
        "trusts, fellows and plain NPCs have status NORMAL"
    );
    assert_eq!(
        classify_char_npc(Some(1), true, true),
        EntityKind::Npc,
        "an equipped pet of a player was not observed"
    );
}

#[test]
fn standard_model_with_monster_flag_is_a_mob() {
    for look in [0u16, 5, 6] {
        assert_eq!(classify_char_npc(Some(look), false, true), EntityKind::Mob);
    }
}

#[test]
fn standard_model_without_monster_flag_is_an_npc() {
    for look in [0u16, 5, 6] {
        assert_eq!(classify_char_npc(Some(look), false, false), EntityKind::Npc);
    }
}

/// A spawned dynamic NPC sends status NORMAL, a dynamic mob UPDATE. A diving mob sends status
/// NORMAL on an update without a position.
#[test]
fn a_dynamic_entity_takes_its_kind_from_the_monster_flag() {
    const SPAWN: u8 = 0x0F;
    const GENERAL_ONLY: u8 = 0x04;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let kind_after = |kinds: &mut _, body: Vec<u8>| {
        sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, kinds)
            .into_iter()
            .find_map(|event| match event {
                AgentEvent::EntityUpserted { entity, .. } => Some(entity.kind),
                _ => None,
            })
    };

    let mut npc = std::collections::HashMap::new();
    assert_eq!(
        kind_after(&mut npc, worm_body(SPAWN, 0, 0, 0)),
        Some(EntityKind::Npc)
    );

    let mut mob = std::collections::HashMap::new();
    assert_eq!(
        kind_after(&mut mob, worm_body(SPAWN, 1, 0, 0)),
        Some(EntityKind::Mob)
    );
    assert_eq!(
        kind_after(&mut mob, worm_body(GENERAL_ONLY, 0, 0, 0)),
        Some(EntityKind::Mob)
    );
}

#[test]
fn pc_owned_standard_model_is_a_pet() {
    assert_eq!(classify_char_npc(Some(0), true, true), EntityKind::Pet);
}

#[test]
fn chocobo_models_are_npcs_and_furniture_is_other() {
    assert_eq!(classify_char_npc(Some(7), false, true), EntityKind::Npc);
    assert_eq!(classify_char_npc(Some(7), false, false), EntityKind::Npc);
    for door_size in [2u16, 3, 4] {
        assert_eq!(
            classify_char_npc(Some(door_size), false, true),
            EntityKind::Other
        );
    }
    assert_eq!(classify_char_npc(None, false, true), EntityKind::Other);
}

/// A 0x0E CHAR_NPC body crafted exactly as LSB writes it —
/// vendor/server/src/map/packets/entity_update.cpp `updateWith`, sub.data base = LSB 0x04:
/// `[26]` hpp (LSB 0x1E), `[27]` animation (LSB 0x1F), `[28]` status (LSB 0x20, written on
/// EVERY update regardless of mask), `[29..33)` m_flags u32 (LSB 0x21, UPDATE_HP only),
/// `[39]` namevis (LSB 0x2B, UPDATE_HP only).
fn worm_body(send_flag: u8, status: u8, m_flags: u32, namevis: u8) -> Vec<u8> {
    // 48 bytes: PosHead::SIZE_WITH_BT_TARGET (44) plus the look-size word at
    // sub.data[0x2C..0x2E] (LSB 0x30, entity_update.cpp `ref<uint16>(0x30)`),
    // which classify_char_npc needs to see Some(0) = standard mob mesh.
    let mut b = vec![0u8; 48];
    b[0..4].copy_from_slice(&1000u32.to_le_bytes());
    b[4..6].copy_from_slice(&DYNAMIC_TARGID.to_le_bytes());
    b[6] = send_flag;
    b[8..12].copy_from_slice(&1.5f32.to_le_bytes());
    b[12..16].copy_from_slice(&(-2.0f32).to_le_bytes());
    b[16..20].copy_from_slice(&0.0f32.to_le_bytes());
    b[24] = 5;
    b[PosHead::HPP_OFFSET] = 100;
    b[28] = status;
    b[29..33].copy_from_slice(&m_flags.to_le_bytes());
    b[39] = namevis;
    b[44] = 0;
    b[45] = 0;
    b
}

/// The table of actors a session holding `state` would have.
fn held_actors(
    state: &crate::state::SessionState,
) -> std::collections::HashMap<u32, CachedEntityKind> {
    state
        .entities
        .iter()
        .map(|entity| (entity.id, EntityKind::Npc.into()))
        .collect()
}

fn feed_worm(s: &mut crate::state::SessionState, body: &[u8]) {
    let mut kinds = held_actors(s);
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for ev in sub_packet_events_with_kind_cache(
        ffxi_proto::map::s2c::CHAR_NPC,
        body,
        &names,
        0,
        &mut kinds,
    ) {
        if matches!(ev, AgentEvent::EntityUpserted { .. }) {
            s.apply_event(&ev);
        }
    }
}

fn worm_entity(s: &crate::state::SessionState) -> &crate::state::Entity {
    s.entities
        .iter()
        .find(|e| e.id == 1000)
        .expect("worm present")
}

/// The worm's full dive/surface cycle as LSB drives it (mob_controller.cpp CMobController::DoRoamTick):
/// spawn above ground -> dive (name hidden + untargetable; status stays NORMAL for the first
/// 3 s) -> move underground (status INVISIBLE piggybacks on POS ticks) -> surface (one UPDATE_HP
/// packet carries status=UPDATE(1) with the flag cleared; name stays hidden ~2 more seconds).
/// The surfaced worm must be targetable again — this is the "stale targeting info" regression.
#[test]
fn worm_dive_surface_lifecycle_stays_targetable_after_emerging() {
    /// The untargetable bit of the m_flags word.
    const FLAG_UNTARGETABLE: u32 = 2048;

    let mut s = crate::state::SessionState::default();

    feed_worm(&mut s, &worm_body(0x0F, 0, 0, 0));
    assert_eq!(worm_entity(&s).status, 0);
    assert!(
        crate::wire_translate::entity_to_wire(worm_entity(&s)).is_targetable(),
        "spawned worm must be targetable"
    );

    feed_worm(&mut s, &worm_body(0x04, 0, FLAG_UNTARGETABLE, 0x08));
    assert!(
        !crate::wire_translate::entity_to_wire(worm_entity(&s)).is_targetable(),
        "diving worm must be untargetable"
    );

    feed_worm(&mut s, &worm_body(0x01, 3, 0, 0));
    assert_eq!(
        worm_entity(&s).status,
        3,
        "POS-only tick must refresh status"
    );
    assert!(
        !crate::wire_translate::entity_to_wire(worm_entity(&s)).is_targetable(),
        "underground worm must stay untargetable"
    );

    feed_worm(&mut s, &worm_body(0x04, 1, 0, 0x08));
    assert_eq!(worm_entity(&s).status, 1);
    assert!(
        crate::wire_translate::entity_to_wire(worm_entity(&s)).is_targetable(),
        "surfaced worm must be targetable again (stale-info regression)"
    );

    feed_worm(&mut s, &worm_body(0x01, 1, 0, 0));
    assert!(
        crate::wire_translate::entity_to_wire(worm_entity(&s)).is_targetable(),
        "surfaced worm must stay targetable while roaming"
    );
}

/// End-to-end HP chain for the delta bridge: when a mob takes damage, LSB sets UPDATE_HP on
/// its next 0x00E (battle_entity.cpp `addHP` -> updatemask |= UPDATE_HP; entity_update.cpp
/// writes HPP at 0x1E under that bit and broadcasts to every char who spawned the entity).
/// The fold must mark the entity pending so the O(changed) delta carries the new hpp — this
/// is what drives the live nameplate HP bar. Regression: "HP bars never move".
#[test]
fn hp_update_packet_marks_entity_pending_with_new_hpp() {
    let mut s = crate::state::SessionState::default();

    feed_worm(&mut s, &worm_body(0x0F, 0, 0, 0));
    assert_eq!(worm_entity(&s).hp_pct, Some(100), "spawn carries hpp");
    let spawn_pos = worm_entity(&s).pos;
    let (upserts, _) = s.take_pending_entities();
    assert!(
        upserts.contains(&1000),
        "spawn must be pending for the delta bridge"
    );

    let mut body = worm_body(0x04, 0, 0, 0);
    body[PosHead::HPP_OFFSET] = 42;
    feed_worm(&mut s, &body);
    assert_eq!(
        worm_entity(&s).hp_pct,
        Some(42),
        "UPDATE_HP tick must apply the new hpp"
    );
    assert_eq!(
        worm_entity(&s).pos,
        spawn_pos,
        "HP-only tick must not move the entity"
    );
    let (upserts, _) = s.take_pending_entities();
    assert!(
        upserts.contains(&1000),
        "the HP change must reach the delta bridge as a pending upsert"
    );

    feed_worm(&mut s, &worm_body(0x01, 0, 0, 0));
    assert_eq!(
        worm_entity(&s).hp_pct,
        Some(42),
        "POS-only tick must not clobber hpp"
    );
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

#[test]
fn entity_names_show_spaces_for_underscores() {
    assert_eq!(entity_display_name("Forest_Hare"), "Forest Hare");
    assert_eq!(entity_display_name("Shadenative"), "Shadenative");
}

/// A pet renamed through 0x067 keeps the wire name, and a 0x068 sync names
/// the pet state only, not the entity.
#[test]
fn renamed_and_synced_pet_names_stay_verbatim() {
    const PET_TARGID: u16 = 0x0123;
    let mut set_name = vec![0u8; 0x28];
    set_name[0] = ffxi_proto::decode::EntitySetName::SUB_TYPE;
    set_name[2..4].copy_from_slice(&PET_TARGID.to_le_bytes());
    set_name[4..8].copy_from_slice(&0x0100_0123u32.to_le_bytes());
    set_name[0x10..0x10 + 8].copy_from_slice(b"Re_named");
    let mut pet_sync = vec![0u8; 0x28];
    pet_sync[8..10].copy_from_slice(&PET_TARGID.to_le_bytes());
    pet_sync[0x14..0x14 + 10].copy_from_slice(b"Carbu_ncle");
    let entity_names = |events: &[AgentEvent]| -> Vec<String> {
        events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::EntityPatched { name, .. } => name.clone(),
                _ => None,
            })
            .collect()
    };

    let renamed = sub_packet_events(ffxi_proto::map::s2c::ENTITY_UPDATE1, &set_name);
    assert_eq!(entity_names(&renamed), ["Re_named"]);

    let synced = sub_packet_events(ffxi_proto::map::s2c::ENTITY_UPDATE2, &pet_sync);
    assert!(entity_names(&synced).is_empty());
    assert!(synced.iter().any(|event| matches!(
        event,
        AgentEvent::OwnPetSynced { pet: Some(pet), .. }
            if pet.name.as_deref() == Some("Carbu_ncle")
    )));
}

#[test]
fn a_wide_scan_wire_name_stays_verbatim() {
    let mut body = vec![0u8; 24];
    body[8..16].copy_from_slice(b"Scan_Mob");
    let events = sub_packet_events(ffxi_proto::map::s2c::TRACKING_LIST, &body);
    assert!(events.iter().any(|event| matches!(
        event,
        AgentEvent::WidescanEntryReceived { entry } if entry.name == "Scan_Mob"
    )));
}

/// 1793 is 0x701, which shares its low ten bits with row 769, and 0x400 shares
/// them with the leading `none` record.
#[test]
fn a_wide_scan_npc_takes_the_zone_row_with_the_low_ten_bits_of_its_index() {
    const NPC: u32 = 1;
    let mut resolver = npc_name_resolver(0, &[(0, "none"), (769, "Old_Marker")]);
    let mut name_of = |act_index: u16| -> Option<String> {
        let mut body = vec![0u8; 24];
        let packed = u32::from(act_index) | (NPC << 24);
        body[..4].copy_from_slice(&packed.to_le_bytes());
        sub_packet_events_with_npc_names(
            ffxi_proto::map::s2c::TRACKING_LIST,
            &body,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            0,
            &mut std::collections::HashMap::new(),
            &mut resolver,
        )
        .into_iter()
        .find_map(|event| match event {
            AgentEvent::WidescanEntryReceived { entry } => Some(entry.name),
            _ => None,
        })
    };
    assert_eq!(name_of(1793).as_deref(), Some("Old Marker"));
    assert_eq!(name_of(0x400).as_deref(), Some("none"));
    assert_eq!(name_of(2).as_deref(), Some(""));
}

/// 0x067 carries the master's act index at body offset 8; zero names none.
#[test]
fn set_name_reports_the_master_index() {
    let masters = |master: u16| -> Vec<Option<u16>> {
        let mut body = vec![0u8; 0x28];
        body[0] = ffxi_proto::decode::EntitySetName::SUB_TYPE;
        body[2..4].copy_from_slice(&0x0123u16.to_le_bytes());
        body[8..10].copy_from_slice(&master.to_le_bytes());
        sub_packet_events(ffxi_proto::map::s2c::ENTITY_UPDATE1, &body)
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::EntityMasterSet {
                    act_index: 0x0123,
                    master_act_index,
                } => Some(master_act_index),
                _ => None,
            })
            .collect()
    };
    assert_eq!(masters(0x0400), [Some(0x0400)]);
    assert_eq!(masters(0), [None]);
}

#[test]
fn only_the_developer_policy_releases_on_a_timer_or_movement() {
    assert!(!EventEndPolicy::Immediate.dev_release());
    assert!(!EventEndPolicy::PlayerDriven.dev_release());
    assert!(EventEndPolicy::PlayerDrivenWithDevRelease.dev_release());
    assert!(!EventEndPolicy::Immediate.player_driven());
    assert!(EventEndPolicy::PlayerDriven.player_driven());
}

/// The baseline holds an event with nothing on screen: no grace timer and no
/// walk-away input reach the flush, so no 0x05B is built.
#[test]
fn the_baseline_policy_never_flushes_an_unplayed_event() {
    let mut pending = vec![PINNED_EVENT];
    let flush = flush_pending_event_end(
        flush_inputs(EventEndPolicy::PlayerDriven.player_driven(), false, false),
        &mut pending,
        None,
        FLUSH_ZONE,
        FLUSH_SEQ,
    );
    assert!(flush.is_none());
    assert_eq!(pending, vec![PINNED_EVENT]);
}

#[test]
fn walkaway_release_only_with_dev_release_past_threshold() {
    assert!(!should_release_on_walkaway(
        false,
        false,
        Some(EVENT_WALKAWAY_YALMS + 1.0)
    ));
    assert!(!should_release_on_walkaway(true, false, None));
    assert!(!should_release_on_walkaway(
        true,
        false,
        Some(EVENT_WALKAWAY_YALMS - 0.1)
    ));
    assert!(should_release_on_walkaway(
        true,
        false,
        Some(EVENT_WALKAWAY_YALMS + 0.1)
    ));
}

const PINNED_EVENT: (u32, u16, u16) = (0x0100_02FF, 7, 0x0123);
const ID_FLIP: u16 = 0xFF;
const FLUSH_ZONE: u16 = 230;
const FLUSH_SEQ: u16 = 0x0044;

fn flush_inputs(user_driven: bool, watchdog_fires: bool, walked_away: bool) -> EventEndFlushInputs {
    EventEndFlushInputs {
        user_driven,
        watchdog_fires,
        walked_away,
        tag_in_flight: false,
    }
}

/// The auto-release that would otherwise fire every tick in !user_driven
/// must not drain the event whose pending tag is mid-transaction.
#[test]
fn a_tag_in_flight_holds_the_flush_even_in_agent_mode() {
    let flushes = |tag_in_flight: bool| {
        let mut pending = vec![PINNED_EVENT];
        flush_pending_event_end(
            EventEndFlushInputs {
                user_driven: false,
                watchdog_fires: true,
                walked_away: true,
                tag_in_flight,
            },
            &mut pending,
            Some(PINNED_EVENT),
            FLUSH_ZONE,
            FLUSH_SEQ,
        )
        .is_some()
    };

    assert!(
        flushes(false),
        "no tag in flight: the release policy is unchanged"
    );
    assert!(
        !flushes(true),
        "a tag in flight holds the event open for OnEventUpdate"
    );
}

#[test]
fn grace_watchdog_spares_a_dialog_the_player_is_reading() {
    const USER: bool = true;
    const WATCHDOG: bool = true;
    const WALKED: bool = true;
    let open = Some(PINNED_EVENT);

    let flushes = |inputs: EventEndFlushInputs, active: Option<(u32, u16, u16)>| {
        let mut pending = vec![PINNED_EVENT];
        flush_pending_event_end(inputs, &mut pending, active, FLUSH_ZONE, FLUSH_SEQ).is_some()
    };

    assert!(!flushes(flush_inputs(USER, WATCHDOG, !WALKED), open));
    assert!(!flushes(flush_inputs(USER, !WATCHDOG, !WALKED), open));
    assert!(!flushes(flush_inputs(USER, !WATCHDOG, !WALKED), None));

    assert!(flushes(flush_inputs(USER, WATCHDOG, !WALKED), None));
    assert!(flushes(flush_inputs(USER, WATCHDOG, WALKED), open));
    assert!(flushes(flush_inputs(USER, !WATCHDOG, WALKED), open));

    for active in [None, open] {
        for watchdog in [false, true] {
            assert_eq!(
                flushes(flush_inputs(!USER, watchdog, !WALKED), active),
                active.is_none()
            );
        }
    }

    let mut empty = Vec::new();
    assert!(flush_pending_event_end(
        flush_inputs(!USER, WATCHDOG, !WALKED),
        &mut empty,
        None,
        FLUSH_ZONE,
        FLUSH_SEQ
    )
    .is_none());
}

#[test]
fn agent_mode_keeps_the_server_event_until_the_vm_finishes() {
    let mut pending = vec![PINNED_EVENT];
    assert!(flush_pending_event_end(
        flush_inputs(false, false, false),
        &mut pending,
        Some(PINNED_EVENT),
        FLUSH_ZONE,
        FLUSH_SEQ,
    )
    .is_none());
    assert_eq!(pending, vec![PINNED_EVENT]);
    assert!(take_pending_event_end(
        &mut pending,
        PINNED_EVENT.0,
        PINNED_EVENT.2
    ));
}

#[test]
fn walking_away_clears_the_vm_dialog_it_released() {
    let mut pending = vec![PINNED_EVENT];
    let flush = flush_pending_event_end(
        flush_inputs(true, false, true),
        &mut pending,
        Some(PINNED_EVENT),
        FLUSH_ZONE,
        FLUSH_SEQ,
    )
    .expect("walking away releases the pinned event");
    assert!(flush.clear_dialog);

    let other = (
        PINNED_EVENT.0 ^ u32::from(ID_FLIP),
        PINNED_EVENT.1,
        PINNED_EVENT.2,
    );
    let mut pending = vec![PINNED_EVENT];
    let flush = flush_pending_event_end(
        flush_inputs(true, false, true),
        &mut pending,
        Some(other),
        FLUSH_ZONE,
        FLUSH_SEQ,
    )
    .expect("walking away releases the pinned event");
    assert!(
        !flush.clear_dialog,
        "a dialog the flush did not release must keep running"
    );
}

#[test]
fn a_pinned_event_is_owed_exactly_one_event_end() {
    let (unique_no, act_index, event_id) = PINNED_EVENT;
    let mut pending = vec![PINNED_EVENT];
    assert!(take_pending_event_end(&mut pending, unique_no, event_id));
    assert!(!take_pending_event_end(&mut pending, unique_no, event_id));

    let mut pending = vec![PINNED_EVENT];
    assert!(!take_pending_event_end(
        &mut pending,
        unique_no,
        event_id ^ ID_FLIP
    ));
    assert_eq!(pending, vec![(unique_no, act_index, event_id)]);
}

/// Pre-GAMEOK drain (break_on_idle=false): keep reading until the self
/// position seed (CHAR_PC) lands. The s2c 0x00A LOGIN
/// (vendor/server/src/map/packets/s2c/0x00a_login.cpp) is tracked but is not
/// a break condition — it rides a second datagram behind the zone-in burst
/// and is processed opportunistically by the keepalive loop.
#[test]
fn flood_drain_waits_for_self_pos_seed() {
    assert!(
        !should_break_flood(false, false) && should_break_flood(false, true),
        "unseeded pre-GAMEOK drain must wait; a seeded one may break"
    );
    assert!(
        should_break_flood(true, false) && should_break_flood(true, true),
        "quiescence drain breaks on idle unconditionally"
    );
}

fn magic_on_target() -> crate::state::ActionKind {
    crate::state::ActionKind::CastMagic {
        spell_id: 1,
        pos_x: 0.0,
        pos_y: 0.0,
        pos_z: 0.0,
    }
}

/// Face targets from docs/remote-caster-mw00-control-implement-084c-w332-20261224.json:
/// own index 1024 after a self Cure with nothing selected, the rabbit 7 for Dia on it.
#[test]
fn a_self_cast_faces_the_own_index() {
    assert_eq!(
        face_target_after_action(0, &magic_on_target(), 1024, Some(1024)),
        1024
    );
}

#[test]
fn a_cast_on_the_selected_mob_faces_the_mob() {
    assert_eq!(
        face_target_after_action(7, &magic_on_target(), 7, Some(1024)),
        7
    );
}

#[test]
fn a_cursor_on_the_player_faces_the_own_index() {
    assert_eq!(face_target_after_selection(0, 101, 101, 1024), 1024);
    assert_eq!(face_target_after_selection(1024, 101, 101, 0), 0);
    assert_eq!(face_target_after_selection(7, 100, 101, 1024), 7);
}

/// The same record: MoveFlame 2 from a standing player. A moving player was not recorded.
#[test]
fn a_standing_player_sends_move_flame_two() {
    let here = v(60.0, 262.0, -62.0);
    assert_eq!(move_flame(Some(here), here), 2);
    assert_eq!(move_flame(Some(here), v(61.0, 262.0, -62.0)), 0);
    assert_eq!(move_flame(None, here), 0);
}

#[test]
fn running_player_sends_a_position_every_410_ms_not_every_tick() {
    let start = std::time::Instant::now();
    let mut cadence = send_cadence::SendCadence::default();
    let mut sends = 0;
    for tick in 0..100u64 {
        let now = start + std::time::Duration::from_millis(tick * 100);
        if cadence.due(now) {
            sends += 1;
            cadence.sent(now, 1);
        }
    }
    assert!((24..=26).contains(&sends), "10 s of running sent {sends}");
}

#[test]
fn reconcile_self_pos_keep_local_under_2_yalms() {
    let local = v(0.0, 0.0, 0.0);
    let server = v(1.0, 1.0, 0.5);
    assert_eq!(
        reconcile_self_pos(local, server, false),
        SelfPosReconcile::KeepLocal,
    );
}

#[test]
fn reconcile_self_pos_rubberband_between_2_and_10() {
    let local = v(0.0, 0.0, 0.0);
    let server = v(3.0, 4.0, 0.0);
    match reconcile_self_pos(local, server, false) {
        SelfPosReconcile::Rubberband { target } => {
            assert_eq!(target, server);
        }
        other => panic!("expected Rubberband, got {other:?}"),
    }
}

#[test]
fn reconcile_self_pos_snap_above_10_yalms() {
    let local = v(0.0, 0.0, 0.0);
    let server = v(12.0, 5.0, 0.0);
    assert_eq!(
        reconcile_self_pos(local, server, false),
        SelfPosReconcile::Snap,
    );
}

#[test]
fn reconcile_self_pos_boundaries() {
    let local = v(0.0, 0.0, 0.0);
    let just_inside = v(2.0, 0.0, 0.0);
    assert_eq!(
        reconcile_self_pos(local, just_inside, false),
        SelfPosReconcile::KeepLocal,
    );

    let edge = v(10.0, 0.0, 0.0);
    assert!(matches!(
        reconcile_self_pos(local, edge, false),
        SelfPosReconcile::Rubberband { .. },
    ));
}

#[test]
fn lerp_toward_advances_at_capped_step() {
    let (next, reached) = lerp_toward(v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0), 5.0);
    assert!(!reached);
    assert!((next.x - 5.0).abs() < 1e-3);
}

#[test]
fn lerp_toward_clamps_to_target_on_overshoot() {
    let (next, reached) = lerp_toward(v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), 5.0);
    assert!(reached);
    assert_eq!(next, v(2.0, 0.0, 0.0));
}

#[test]
fn event_end_writes_csid_to_event_para_field() {
    let buf = build_subpacket_event_end(
        0x1234,
        0xDEADBEEF,
        0x4242,
        230,
        535,
        0,
        ffxi_proto::map::c2s::event_end_mode::END,
    );
    assert_eq!(buf.len(), 20, "header(4) + body(16)");

    assert_eq!(&buf[4..8], &0xDEADBEEFu32.to_le_bytes(), "UniqueNo");
    assert_eq!(&buf[8..12], &0u32.to_le_bytes(), "EndPara (choice=0)");
    assert_eq!(&buf[12..14], &0x4242u16.to_le_bytes(), "ActIndex");
    assert_eq!(&buf[14..16], &0u16.to_le_bytes(), "Mode (End=0)");

    assert_eq!(
        &buf[18..20],
        &535u16.to_le_bytes(),
        "EventPara MUST carry the CSID — LSB validator reads from here",
    );

    assert_eq!(
        &buf[16..18],
        &230u16.to_le_bytes(),
        "EventNum carries the zone id (retail echoes LOGIN EventNum, \
             0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN); LSB's 0x05B handler never reads it",
    );
}

/// The UpdatePending mode byte of a pending-tag round-trip: same 0x05B shape
/// as End, Mode=1 instead of 0 (GP_CLI_COMMAND_EVENTEND_MODE,
/// vendor/server/src/map/packets/c2s/0x05b_eventend.h).
#[test]
fn event_end_writes_update_pending_mode_byte() {
    let buf = build_subpacket_event_end(
        0x1234,
        0xDEADBEEF,
        0x4242,
        230,
        535,
        7,
        ffxi_proto::map::c2s::event_end_mode::UPDATE_PENDING,
    );
    assert_eq!(
        &buf[8..12],
        &7u32.to_le_bytes(),
        "EndPara (Work_Zone[1] at send time)"
    );
    assert_eq!(
        &buf[14..16],
        &ffxi_proto::map::c2s::event_end_mode::UPDATE_PENDING.to_le_bytes(),
        "Mode = UpdatePending"
    );
}

/// Pins the c2s 0x060 GP_CLI_COMMAND_PASSWARDS layout
/// (vendor/server/src/map/enums/packet_c2s.h; docs/census/packet-handlers.json):
/// UniqueNo u32, ActIndex u16, padding u16, String[16].
#[test]
fn event_string_reply_writes_passwards_layout() {
    let mut text = [0u8; 16];
    text[..10].copy_from_slice(b"Surveytwon");
    let buf = build_subpacket_passwards(0x1234, 0xDEADBEEF, 0x4242, &text);
    assert_eq!(buf.len(), 28, "header(4) + body(24)");
    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::PASSWARDS
    );
    assert_eq!(id_and_size >> 9, 7, "size_words = 28/4");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234, "sync");
    assert_eq!(&buf[4..8], &0xDEADBEEFu32.to_le_bytes(), "UniqueNo");
    assert_eq!(&buf[8..10], &0x4242u16.to_le_bytes(), "ActIndex");
    assert_eq!(&buf[10..12], &[0, 0], "padding");
    assert_eq!(&buf[12..28], &text, "String[16]");
}

/// Pins the c2s 0x05C GP_CLI_COMMAND_EVENTENDXZY layout against
/// vendor/server/src/map/packets/c2s/0x05c_eventendxzy.h: x/y/z f32, UniqueNo
/// u32, EndPara u32, EventNum u16, EventPara u16, ActIndex u16, Mode u8,
/// dir i8. Note EventNum/EventPara precede ActIndex here, unlike 0x05B.
#[test]
fn event_end_xzy_writes_lsb_layout() {
    let buf = build_subpacket_event_end_xzy(
        0x1234,
        (0xDEADBEEF, 0x4242, 535),
        230,
        9,
        [1.5, -2.25, 3.75],
        63,
    );
    assert_eq!(buf.len(), 32, "header(4) + body(28)");

    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::EVENT_END_XZY
    );
    assert_eq!(id_and_size >> 9, 8, "size_words = 32/4");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234, "sync");

    assert_eq!(&buf[4..8], &1.5f32.to_le_bytes(), "x");
    assert_eq!(&buf[8..12], &(-2.25f32).to_le_bytes(), "y");
    assert_eq!(&buf[12..16], &3.75f32.to_le_bytes(), "z");
    assert_eq!(&buf[16..20], &0xDEADBEEFu32.to_le_bytes(), "UniqueNo");
    assert_eq!(&buf[20..24], &9u32.to_le_bytes(), "EndPara (Work_Zone[1])");
    assert_eq!(&buf[24..26], &230u16.to_le_bytes(), "EventNum (zone)");
    assert_eq!(&buf[26..28], &535u16.to_le_bytes(), "EventPara (event id)");
    assert_eq!(&buf[28..30], &0x4242u16.to_le_bytes(), "ActIndex");
    assert_eq!(
        buf[30], 1,
        "Mode = UpdatePending (the only mode the validator accepts)"
    );
    assert_eq!(buf[31], 63, "dir");
}

/// Pins the c2s 0x064 GP_CLI_COMMAND_SCENARIOITEM layout against
/// vendor/server/src/map/packets/c2s/0x064_scenarioitem.h: UniqueNo u32 @4,
/// LookItemFlag u32[16] @8, ActIndex u16 @72, TableIndex u16 @74.
#[test]
fn scenario_item_packet_layout_matches_lsb_struct() {
    let mut look = [0u32; decode::ScenarioItem::WORDS];
    look[0] = 0b101;
    look[15] = 0x8000_0001;
    let buf = build_subpacket_scenario_item(0x1234, 0xDEAD_BEEF, 0x4242, 6, &look);
    assert_eq!(buf.len(), 76, "header(4) + body(72)");

    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::SCENARIO_ITEM
    );
    assert_eq!(id_and_size >> 9, 19, "size_words = 76/4");
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234, "sync");

    assert_eq!(&buf[4..8], &0xDEAD_BEEFu32.to_le_bytes(), "UniqueNo");
    assert_eq!(&buf[8..12], &0b101u32.to_le_bytes(), "LookItemFlag[0]");
    assert_eq!(
        &buf[68..72],
        &0x8000_0001u32.to_le_bytes(),
        "LookItemFlag[15]"
    );
    assert_eq!(&buf[72..74], &0x4242u16.to_le_bytes(), "ActIndex");
    assert_eq!(&buf[74..76], &6u16.to_le_bytes(), "TableIndex");
}

/// vendor/server/src/map/packets/c2s/0x064_scenarioitem.cpp GP_CLI_COMMAND_SCENARIOITEM::process keyItemId —
/// keyItemId = TableIndex*512 + i*32 + bit; the fold must be its inverse.
#[test]
fn mark_seen_bits_round_trip_through_ids_from_flags() {
    let mut flags = [0u32; decode::ScenarioItem::WORDS];
    assert!(fold_seen_ids_into_look_flags(
        1,
        &[513, 512 + 95, 3],
        &mut flags
    ));
    assert_eq!(flags[0], 1 << 1, "id 513 = table 1 bit 1");
    assert_eq!(flags[2], 1 << 31, "id 607 = word 2 bit 31");
    assert_eq!(
        decode::ScenarioItem::ids_from_flags(1, &flags),
        vec![513, 607],
        "round-trips through the tested decode oracle; id 3 (table 0) ignored"
    );
    assert!(
        !fold_seen_ids_into_look_flags(1, &[513], &mut flags),
        "already-set bits report no change"
    );
}

/// vendor/server/src/map/packets/c2s/0x064_scenarioitem.cpp PacketValidator —
/// UniqueNo must equal char id and ActIndex must equal targid, ActIndex 0
/// is always rejected, and the send is blocked while InEvent; every
/// blocked case must skip without mutating local seen-state.
#[test]
fn mark_seen_requires_self_targid() {
    assert!(mark_seen_send_block_reason(false, None, true).is_err());
    assert!(mark_seen_send_block_reason(true, Some(0x123), true).is_err());
    assert!(
        mark_seen_send_block_reason(false, Some(0x123), false).is_err(),
        "table without a received 0x055 must not synthesize an empty update"
    );
    assert_eq!(
        mark_seen_send_block_reason(false, Some(0x123), true),
        Ok(0x123)
    );
}

/// A 0x02A-shaped [`ZoneMessage`], the way `emit_zone_message_chat` builds
/// one: the speaker is dropped when the hide-name flag is set.
fn tnw(mes_num: u16, num: [i32; 4], name: &str) -> ZoneMessage {
    let hidden = mes_num & decode::MESNUM_HIDE_NAME_FLAG != 0;
    ZoneMessage {
        message_index: mes_num & !decode::MESNUM_HIDE_NAME_FLAG,
        speaker: (!hidden && !name.is_empty()).then(|| name.to_string()),
        actor: (!name.is_empty()).then(|| name.to_string()),
        nums: num.to_vec(),
        chat_mode: 0x8E,
    }
}

#[test]
fn zone_message_requests_the_sound_of_each_cue() {
    let cue = ffxi_dat::dmsg::MESSAGE_CUE_MARKER_PREFIX;
    let text = format!("The battle commences!{cue}1}}{cue}3}}");
    let sent: Vec<_> = zone_message_sounds(Some(&text), &[0, 21, 0, 23])
        .into_iter()
        .map(|event| match event {
            AgentEvent::MessageSound { se_id } => se_id,
            other => panic!("expected a sound request, got {other:?}"),
        })
        .collect();
    assert_eq!(sent, [21, 23]);
    assert!(zone_message_sounds(None, &[21]).is_empty());
}

#[test]
fn zone_line_string_code_prints_the_packet_string_and_keeps_the_comma() {
    let line = |name: &str| {
        zone_message_chat_line(
            &tnw(11011 | decode::MESNUM_HIDE_NAME_FLAG, [0; 4], name),
            &tnw(11011 | decode::MESNUM_HIDE_NAME_FLAG, [0; 4], name).nums,
            Some("Hi there! I'm {LineString}, your friendly".to_string()),
            ChatChannel::System,
            &crate::event_dialog::DialogPlayer::named("Zeid"),
            &crate::event_dialog::ItemWording::default(),
        )
        .text
    };
    assert_eq!(line("Survey"), "Hi there! I'm Survey, your friendly");
    assert_eq!(line(""), "Hi there! I'm , your friendly");
}

/// Ballista 7384 and Brenner 7602 as the synthetic injections send them: a team number past the
/// last alternative and an unfilled string slot both print nothing
/// (docs/ak76-conflict-text-paired-observations-20261202.json S7c, S8c).
#[test]
fn zone_name_placeholders_out_of_range_or_unfilled_print_nothing() {
    let line = |raw: &str, nums: [i32; 4]| {
        let msg = tnw(7384 | decode::MESNUM_HIDE_NAME_FLAG, nums, "");
        zone_message_chat_line(
            &msg,
            &msg.nums,
            Some(raw.to_string()),
            ChatChannel::System,
            &crate::event_dialog::DialogPlayer::named("Zeid"),
            &crate::event_dialog::ItemWording::default(),
        )
        .text
    };
    assert_eq!(
        line(
            "The {Choice:0}[Wyverns/Griffons] have defeated the {Choice:1}[Wyverns/Griffons]!",
            [75, 60, 0, 0]
        ),
        "The  have defeated the !"
    );
    assert_eq!(
        line(
            "Petras from {ChocoboName:0} and recovers {Num:1} HP!",
            [2, 300, 0, 0]
        ),
        "Petras from  and recovers 300 HP!"
    );
}

#[test]
fn a_zone_line_names_a_party_member_by_number() {
    let msg = tnw(23 | decode::MESNUM_HIDE_NAME_FLAG, [0; 4], "");
    let player = crate::event_dialog::DialogPlayer {
        numbered_names: vec![(1, "Volker".into())],
        ..crate::event_dialog::DialogPlayer::named("Zeid")
    };
    let line = zone_message_chat_line(
        &msg,
        &msg.nums,
        Some("{NumberedMemberName:0} meets {NumberedMemberName:1}.".to_string()),
        ChatChannel::System,
        &player,
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.text, "Zeid meets Volker.");
}

/// The learned-Trust line. Bits above the low 16 do not belong to the spell id.
#[test]
fn a_zone_line_names_the_spell_of_its_parameter() {
    let line = |spell: i32| {
        let msg = tnw(7030 | decode::MESNUM_HIDE_NAME_FLAG, [spell, 0, 0, 0], "");
        zone_message_chat_line(
            &msg,
            &msg.nums,
            Some("You learned Trust: {SpellName:0}!".to_string()),
            ChatChannel::System,
            &crate::event_dialog::DialogPlayer::named("Zeid"),
            &crate::event_dialog::ItemWording::default(),
        )
        .text
    };
    let trust = ffxi_vocab::spell_names::lookup(896).expect("a built-in Trust name");
    let expected = format!("You learned Trust: {trust}!");
    assert_eq!(line(896), expected);
    assert_eq!(line(0x1_0000 + 896), expected);
    assert_eq!(line(0xffff), "You learned Trust: !");
}

#[test]
fn talknumwork_resolves_key_item_marker_from_zone_text() {
    // Key item 1 = Zeruhn Report (vendor/server/data/enums/key_item.yaml).
    let line = zone_message_chat_line(
        &tnw(6438 | decode::MESNUM_HIDE_NAME_FLAG, [1, 0, 0, 0], ""),
        &tnw(6438 | decode::MESNUM_HIDE_NAME_FLAG, [1, 0, 0, 0], "").nums,
        Some("Obtained key item: {KeyItem:0}.".to_string()),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.text, "Obtained key item: Zeruhn Report.");
    assert_eq!(line.channel, ChatChannel::System);
    assert_eq!(line.sender, "");
}

/// Zone-230 KEYITEM_OBTAINED is located by content: LSB text ids are identity
/// DAT entry indexes, but the physical index moves with the client build
/// (horizonxi-2023 6437, retail-2026-09 6442 — pinned per KNOWN_CLIENTS row in
/// ffxi-dat dmsg::tests::real_zone230_keyitem_obtained_decodes_marker).
const ZONE230_KEYITEM_OBTAINED_PREFIX: &str = "Obtained key item:";
const ZONE230: u16 = 230;

fn test_dat_root() -> Option<ffxi_dat::DatRoot> {
    ffxi_dat::archive::open_test_install()
}

/// Full 0x02A chat composition against the installed game DAT: the zone string's
/// inline key-item tag must decode to `{KeyItem:0}` and resolve through
/// `num[0]` (pre-fix this line rendered "Obtained key item: {Auto:128}3\u{FFFD}.").
/// Key item 1 = Zeruhn Report (vendor/server/data/enums/key_item.yaml).
/// Self-skips without game files.
#[test]
fn talknumwork_composes_real_keyitem_line_from_zone_dat() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let file_id = ffxi_dat::zone_dat::string_dat_file_id(ZONE230);
    let loc = root.resolve(file_id).expect("string DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
    let dat = ffxi_dat::dmsg::StringDat::parse(&bytes).expect("zone 230 dialog table parses");
    let index = dat
        .first_entry_starting_with(ZONE230_KEYITEM_OBTAINED_PREFIX)
        .unwrap_or_else(|| {
            panic!(
                "no {ZONE230_KEYITEM_OBTAINED_PREFIX:?} entry in a {}-entry table",
                dat.len()
            )
        });
    let index = u16::try_from(index).expect("dialog index fits a MesNum");
    let mut ds =
        crate::event_dialog::DialogSession::new(Some(std::sync::Arc::new(root)), "Tester".into());
    let zone_text = ds
        .zone_text(ZONE230, usize::from(index))
        .expect("zone 230 string DAT must load");
    assert!(zone_text.starts_with(ZONE230_KEYITEM_OBTAINED_PREFIX));
    let line = zone_message_chat_line(
        &tnw(index | decode::MESNUM_HIDE_NAME_FLAG, [1, 0, 0, 0], ""),
        &tnw(index | decode::MESNUM_HIDE_NAME_FLAG, [1, 0, 0, 0], "").nums,
        Some(zone_text),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Tester"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.text, "Obtained key item: Zeruhn Report.");
    assert_eq!(line.channel, ChatChannel::System);
}

#[test]
fn a_speakerless_zone_line_keeps_the_channel_of_its_dialog_entry() {
    let zone = ChatChannel::GameMessage {
        log_mode: Some(0xA1),
    };
    let line = zone_message_chat_line(
        &tnw(100 | decode::MESNUM_HIDE_NAME_FLAG, [7, 0, 0, 0], ""),
        &tnw(100 | decode::MESNUM_HIDE_NAME_FLAG, [7, 0, 0, 0], "").nums,
        Some("Count {Num:0}.".to_string()),
        zone,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.channel, zone);
    let spoken = zone_message_chat_line(
        &tnw(100, [7, 0, 0, 0], "Trion"),
        &tnw(100, [7, 0, 0, 0], "Trion").nums,
        Some("Count {Num:0}.".to_string()),
        zone,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(spoken.channel, zone);
    assert_eq!(spoken.sender, "");
    assert_eq!(spoken.text, "Trion : Count 7.");
}

#[test]
fn talknumwork_shows_speaker_name_when_not_hidden() {
    let line = zone_message_chat_line(
        &tnw(100, [7, 0, 0, 0], "Trion"),
        &tnw(100, [7, 0, 0, 0], "Trion").nums,
        Some("{SpeakerName} counts {Num:0}.".to_string()),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.sender, "");
    assert_eq!(line.channel, ChatChannel::System);
    assert_eq!(line.text, "Trion : Trion counts 7.");
}

#[test]
fn talknumwork_degrades_to_placeholder_without_zone_strings() {
    let line = zone_message_chat_line(
        &tnw(6438 | decode::MESNUM_HIDE_NAME_FLAG, [512, 0, 0, 0], ""),
        &tnw(6438 | decode::MESNUM_HIDE_NAME_FLAG, [512, 0, 0, 0], "").nums,
        None,
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert!(
        line.text.contains("6438") && line.text.contains("512"),
        "placeholder must expose the masked index and params: {}",
        line.text
    );
    assert_eq!(line.channel, ChatChannel::Debug);
}

/// The clamming result line: the article slot and the item take the install's
/// log wording.
#[test]
fn a_zone_message_item_prints_its_article_and_log_name() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    // Item 5123 is the jacknife of the survey's clamming trial.
    let line = zone_message_chat_line(
        &tnw(7273 | decode::MESNUM_HIDE_NAME_FLAG, [5123, 0, 0, 0], ""),
        &tnw(7273 | decode::MESNUM_HIDE_NAME_FLAG, [5123, 0, 0, 0], "").nums,
        Some("You find {ItemArticle:0} {Item:0} and toss it into your bucket.".to_string()),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &items,
    );
    assert_eq!(
        line.text,
        "You find a jacknife and toss it into your bucket."
    );
}

fn armed_cast(total_ms: u32) -> Option<CastInFlight> {
    Some(CastInFlight {
        lock_until: std::time::Instant::now() + std::time::Duration::from_millis(5_000),
        bar: Some(CastBar {
            name: "Poison".into(),
            total_ms,
            record_ms: total_ms,
            started_at: None,
        }),
        server_finished: false,
    })
}

/// Observed from the reference's last outgoing 0x01A after `/refa Shantotto`:
/// action 0 with a one in the first buffer word, to the Trust's id and index.
#[test]
fn trust_release_encodes_as_the_reference_request() {
    let packet = build_subpacket_action(
        0x0294,
        0x0106_4801,
        0x0701,
        &crate::state::ActionKind::TrustRelease,
        false,
    )
    .expect("release encodes");
    let hex: String = packet.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "1a0e9402014806010107000001000000000000000000000000000000"
    );
}

/// Observed from the reference's outgoing 0x01A on Enter at the Chocobo row of
/// the Mount list (docs/mount-petcommand-observation-implement-0013-w32-20261212.json):
/// the player as target, action 0x1A, the mount number in the first buffer word.
#[test]
fn mount_encodes_as_the_reference_request() {
    let hex = |mount_id: u32| {
        let packet = build_subpacket_action(
            0x00F2,
            0x11,
            0x0400,
            &crate::state::ActionKind::Mount { mount_id },
            false,
        )
        .expect("mount encodes");
        packet
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    assert_eq!(
        hex(0),
        "1a0ef2001100000000041a0000000000000000000000000000000000"
    );
    assert_eq!(
        hex(9),
        "1a0ef2001100000000041a0009000000000000000000000000000000"
    );
}

/// Observed on Enter at Stay of a charmed pet's Pet Command list: a job
/// ability, id 73, to the player.
#[test]
fn pet_command_stay_encodes_as_the_reference_request() {
    let packet = build_subpacket_action(
        0x00F8,
        0x11,
        0x0400,
        &crate::state::ActionKind::JobAbility { ability_id: 73 },
        false,
    )
    .expect("stay encodes");
    let hex: String = packet.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "1a0ef800110000000004090049000000000000000000000000000000"
    );
}

/// Participant cues open no cutscene session. They wait for one, and a begin
/// that never opens one drops them.
#[test]
fn participant_cues_wait_for_an_open_cutscene_session() {
    use crate::event_dialog::ResolvedCue;
    use crate::state::CutsceneCue;
    const ACTOR: u32 = 0x0100_4001;
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let participant = ResolvedCue::Scene(CutsceneCue::EventParticipant { server_id: ACTOR });
    assert!(is_participant_cue(&participant));
    assert!(!is_participant_cue(&ResolvedCue::Scene(
        CutsceneCue::HudHide { hide: true }
    )));
    let mut cutscene = crate::event_dialog::CutsceneScope::default();
    let mut participants = vec![participant];
    push_participant_cues(&mut cutscene, &mut participants, &tx);
    assert_eq!(participants.len(), 1);
    assert!(!cutscene.is_open());
    assert!(rx.try_recv().is_err(), "a closed scope sends nothing");
    cutscene.start(ACTOR, &tx);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentEvent::CutsceneStarted { .. })
    ));
    push_participant_cues(&mut cutscene, &mut participants, &tx);
    assert!(participants.is_empty());
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentEvent::CutsceneCue {
            cue: CutsceneCue::EventParticipant { server_id: ACTOR }
        })
    ));
}

/// A 0x028 body from `actor` to `targets`, each target with no result.
fn battle2_body(actor_id: u32, targets: &[u32]) -> Vec<u8> {
    let mut w = BattleBitWriter::new(8);
    w.write(u64::from(actor_id), 32);
    w.write(targets.len() as u64, 6);
    w.write(0, 4);
    w.write(0, 4);
    w.write(0, 32);
    w.write(0, 32);
    for target in targets {
        w.write(u64::from(*target), 32);
        w.write(0, 4);
    }
    w.into_bytes()
}

/// The defeat line moves ahead of the killer's action or an action on the
/// defeated character, not ahead of an unrelated action after it.
#[test]
fn a_defeat_message_skips_an_unrelated_later_action() {
    use ffxi_proto::framing::SubPacket;
    use ffxi_proto::map::s2c;
    const DEFEATED: u32 = 7;
    const KILLER: u32 = 0x0100_4001;
    const HEALER: u32 = 0x0100_4003;
    const BYSTANDER: u32 = 9;
    const BYSTANDER_TARGET: u32 = 0x0100_4002;
    let mut defeat = vec![0u8; 24];
    defeat[0..4].copy_from_slice(&KILLER.to_le_bytes());
    defeat[4..8].copy_from_slice(&DEFEATED.to_le_bytes());
    defeat[20..22].copy_from_slice(&battle_log_mode::MSG_PLAYER_DEFEATED_BY.to_le_bytes());
    let killing = battle2_body(KILLER, &[DEFEATED]);
    let on_defeated = battle2_body(HEALER, &[BYSTANDER_TARGET, DEFEATED]);
    let unrelated = battle2_body(BYSTANDER, &[BYSTANDER_TARGET]);
    fn sub(opcode: u16, data: &[u8]) -> SubPacket<'_> {
        SubPacket {
            opcode,
            sequence: 0,
            data,
        }
    }
    let datas = |subs: Vec<SubPacket<'_>>| subs.iter().map(|s| s.data.to_vec()).collect::<Vec<_>>();
    let ordered = battle_log_mode::log_order(vec![
        sub(s2c::BATTLE2, &killing),
        sub(s2c::BATTLE2, &unrelated),
        sub(s2c::BATTLE_MESSAGE, &defeat),
    ]);
    assert_eq!(
        datas(ordered),
        [defeat.clone(), killing.clone(), unrelated.clone()]
    );
    let ordered = battle_log_mode::log_order(vec![
        sub(s2c::BATTLE2, &on_defeated),
        sub(s2c::BATTLE2, &unrelated),
        sub(s2c::BATTLE_MESSAGE, &defeat),
    ]);
    assert_eq!(
        datas(ordered),
        [defeat.clone(), on_defeated, unrelated.clone()]
    );
    let ordered = battle_log_mode::log_order(vec![
        sub(s2c::BATTLE2, &unrelated),
        sub(s2c::BATTLE_MESSAGE, &defeat),
    ]);
    assert_eq!(datas(ordered), [unrelated, defeat]);
}

fn battle2_self(action_kind: u8, cmd_arg: u32) -> Battle2Header {
    battle2_actor(0xCAFE, action_kind, cmd_arg)
}

fn battle2_actor(actor_id: u32, action_kind: u8, cmd_arg: u32) -> Battle2Header {
    let mut w = BattleBitWriter::new(8);
    w.write(u64::from(actor_id), 32);
    w.write(0, 6);
    w.write(0, 4);
    w.write(u64::from(action_kind), 4);
    w.write(u64::from(cmd_arg), 32);
    w.write(0, 32);
    w.write(0, 32);
    decode_battle2_header(&w.into_bytes()).expect("header decodes")
}

/// The bar is armed at send but unstarted; it only starts when the server's
/// own MagicStart arrives (vendor/server/src/map/ai/states/magic_state.cpp CMagicState::CMagicState),
/// so it cannot lead the cast pose and the "starts casting" line by a round trip.
/// The FourCCs are the literal LSB constants (vendor/server/src/map/enums/four_cc.h FourCC BlueMagicCast).
#[test]
fn self_cast_bar_starts_on_magic_start_not_on_send() {
    const CABK: u32 = 0x6B626163;
    const SPBK: u32 = 0x6B627073;
    const POISON_CAST_MS: u32 = 1000;

    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let mut cast = armed_cast(POISON_CAST_MS);
    assert!(
        rx.try_recv().is_err(),
        "arming the gate must not announce a cast"
    );

    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, CABK),
        &mut cast,
        &tx,
    );
    match rx.try_recv().expect("MagicStart starts the bar") {
        AgentEvent::SelfCastStarted { name, total_ms } => {
            assert_eq!(name, "Poison");
            assert_eq!(total_ms, POISON_CAST_MS);
        }
        other => panic!("expected SelfCastStarted, got {other:?}"),
    }
    assert!(rx.try_recv().is_err(), "exactly one start event");

    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, CABK),
        &mut cast,
        &tx,
    );
    assert!(
        rx.try_recv().is_err(),
        "a repeat MagicStart re-starts nothing"
    );

    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, SPBK),
        &mut cast,
        &tx,
    );
    assert!(matches!(
        rx.try_recv().expect("interrupt ends the bar"),
        AgentEvent::SelfCastEnded { interrupted: true }
    ));
    assert!(cast.is_none(), "an interrupt clears the in-flight action");
}

/// MagicFinish ends the bar once the gauge length has passed.
#[test]
fn self_cast_bar_ends_on_magic_finish() {
    const CAWH: u32 = 0x68776163;

    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let mut cast = armed_cast(1000);
    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, CAWH),
        &mut cast,
        &tx,
    );
    let _started = rx.try_recv().expect("start");
    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_FINISH, 0),
        &mut cast,
        &tx,
    );
    assert!(
        rx.try_recv().is_err() && cast.is_some(),
        "a finish inside the gauge leaves the bar to the lock timer"
    );
    cast.as_mut().unwrap().lock_until = std::time::Instant::now();
    apply_self_battle2_to_cast(
        0xCAFE,
        &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_FINISH, 0),
        &mut cast,
        &tx,
    );
    assert!(matches!(
        rx.try_recv().expect("finish ends the bar"),
        AgentEvent::SelfCastEnded { interrupted: false }
    ));
    assert!(cast.is_none());
}

/// A move after the server's MagicFinish ends the running gauge as complete;
/// a move before it ends the gauge as an interruption.
#[test]
fn a_move_after_magic_finish_ends_the_bar_as_complete() {
    const CAWH: u32 = 0x68776163;

    for finished in [false, true] {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
        let mut cast = armed_cast(1000);
        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, CAWH),
            &mut cast,
            &tx,
        );
        let _started = rx.try_recv().expect("start");
        if finished {
            apply_self_battle2_to_cast(
                0xCAFE,
                &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_FINISH, 0),
                &mut cast,
                &tx,
            );
            assert!(rx.try_recv().is_err() && cast.is_some());
        }
        end_cast_on_move(&mut cast, &tx);
        match rx.try_recv().expect("the move ends the bar") {
            AgentEvent::SelfCastEnded { interrupted } => assert_eq!(interrupted, !finished),
            other => panic!("expected SelfCastEnded, got {other:?}"),
        }
        assert!(cast.is_none());
    }
}

#[test]
fn self_cast_bar_ignores_unknown_start_routines() {
    for argument in [
        0,
        u32::from_le_bytes(*b"zzzz"),
        u32::from_le_bytes(*b"ca\xff\xff"),
        u32::from_le_bytes(*b"sp\0\0"),
    ] {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
        let mut cast = armed_cast(10_000);
        let original_lock = cast.as_ref().unwrap().lock_until;
        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_START, argument),
            &mut cast,
            &tx,
        );
        let armed = cast
            .as_ref()
            .expect("unknown routine preserves the request");
        assert!(
            armed.bar.as_ref().unwrap().started_at.is_none(),
            "unknown routine {argument:#010x} must not start the bar"
        );
        assert_eq!(armed.lock_until, original_lock);
        assert!(rx.try_recv().is_err());

        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_self(
                ffxi_vocab::magic::CATEGORY_MAGIC_START,
                u32::from_le_bytes(*b"cabk"),
            ),
            &mut cast,
            &tx,
        );
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentEvent::SelfCastStarted { .. }
        ));
        assert!(cast.as_ref().unwrap().lock_until > original_lock);
        cast.as_mut().unwrap().lock_until = std::time::Instant::now();
        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_self(ffxi_vocab::magic::CATEGORY_MAGIC_FINISH, 0),
            &mut cast,
            &tx,
        );
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentEvent::SelfCastEnded { interrupted: false }
        ));
        assert!(cast.is_none());
        assert!(rx.try_recv().is_err());
    }
}

#[test]
fn self_cast_bar_preserves_active_state_for_unrelated_receipts() {
    const START: u32 = u32::from_le_bytes(*b"cabk");
    const INTERRUPT: u32 = u32::from_le_bytes(*b"spbk");
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let mut cast = armed_cast(10_000);
    let original_lock = cast.as_ref().unwrap().lock_until;
    for (category, argument) in [(8, START), (8, INTERRUPT), (4, 0)] {
        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_actor(0xBABE, category, argument),
            &mut cast,
            &tx,
        );
        let armed = cast.as_ref().unwrap();
        assert!(armed.bar.as_ref().unwrap().started_at.is_none());
        assert_eq!(armed.lock_until, original_lock);
        assert!(rx.try_recv().is_err());
    }
    apply_self_battle2_to_cast(0xCAFE, &battle2_self(8, START), &mut cast, &tx);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentEvent::SelfCastStarted { .. }
    ));
    let started = cast.as_ref().unwrap().bar.as_ref().unwrap().started_at;
    let lock = cast.as_ref().unwrap().lock_until;
    for (actor, category, argument) in [
        (0xBABE, 8, START),
        (0xBABE, 8, INTERRUPT),
        (0xBABE, 4, 0),
        (0xCAFE, 8, START),
        (0xCAFE, 8, u32::from_le_bytes(*b"zzzz")),
        (0xCAFE, 1, 0),
    ] {
        apply_self_battle2_to_cast(
            0xCAFE,
            &battle2_actor(actor, category, argument),
            &mut cast,
            &tx,
        );
        let active = cast.as_ref().unwrap();
        assert_eq!(active.bar.as_ref().unwrap().started_at, started);
        assert_eq!(active.lock_until, lock);
        assert!(rx.try_recv().is_err());
    }
    apply_self_battle2_to_cast(0xCAFE, &battle2_self(8, INTERRUPT), &mut cast, &tx);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentEvent::SelfCastEnded { interrupted: true }
    ));
    assert!(cast.is_none());
    assert!(rx.try_recv().is_err());
}

#[test]
fn self_cast_bar_receipts_do_not_create_or_release_nonspell_actions() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let lock = std::time::Instant::now() + std::time::Duration::from_secs(5);
    for armed in [false, true] {
        let mut cast = armed.then_some(CastInFlight {
            lock_until: lock,
            bar: None,
            server_finished: false,
        });
        for (category, argument) in [
            (8, u32::from_le_bytes(*b"cabk")),
            (8, u32::from_le_bytes(*b"spbk")),
            (8, 0),
            (4, 0),
        ] {
            apply_self_battle2_to_cast(0xCAFE, &battle2_self(category, argument), &mut cast, &tx);
            assert_eq!(cast.is_some(), armed);
            if let Some(action) = &cast {
                assert!(action.bar.is_none());
                assert_eq!(action.lock_until, lock);
            }
            assert!(rx.try_recv().is_err());
        }
    }
}

/// A 0x036 line takes its speaker from the entity it names, unless the
/// hide-name flag is set or the entity has no known name.
#[test]
fn a_talknum_line_is_attributed_to_its_named_entity() {
    const NPC: u32 = 0x0100_E00A;
    let names = std::collections::HashMap::from([(NPC, "Lucretia".to_string())]);
    let sender_of = |entity: u32, mes_num: u16| {
        let mut ds = crate::event_dialog::DialogSession::new(None, "Tester".into());
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        let mut body = vec![0u8; decode::TalkNum::SIZE];
        body[0..4].copy_from_slice(&entity.to_le_bytes());
        body[6..8].copy_from_slice(&mes_num.to_le_bytes());
        emit_zone_message_chat(
            ffxi_proto::map::s2c::TALKNUM,
            &body,
            &mut ds,
            231,
            &names,
            &tx,
        );
        let AgentEvent::ChatLine { line } = rx.try_recv().expect("the line must emit") else {
            panic!("expected ChatLine");
        };
        line.sender
    };
    assert_eq!(sender_of(NPC, 42), "Lucretia");
    let hidden = 42 | decode::TalkNumWork::MESNUM_HIDE_NAME_FLAG;
    assert_eq!(sender_of(NPC, hidden), "");
    assert_eq!(sender_of(NPC + 1, 42), "");
}

/// A 0x02A line with an empty name field takes its speaker from the entity
/// it names. A name in the packet wins, and the hide-name flag hides both.
#[test]
fn a_talknumwork_line_without_a_name_is_attributed_to_its_entity() {
    const NPC: u32 = 0x0100_E637;
    let names = std::collections::HashMap::from([(NPC, "Ostalie".to_string())]);
    let sender_of = |mes_num: u16, name: &[u8]| {
        let mut ds = crate::event_dialog::DialogSession::new(None, "Tester".into());
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        let mut body = vec![0u8; decode::TalkNumWork::SIZE];
        body[0..4].copy_from_slice(&NPC.to_le_bytes());
        body[22..24].copy_from_slice(&mes_num.to_le_bytes());
        body[26..26 + name.len()].copy_from_slice(name);
        emit_zone_message_chat(
            ffxi_proto::map::s2c::TALKNUMWORK,
            &body,
            &mut ds,
            230,
            &names,
            &tx,
        );
        let AgentEvent::ChatLine { line } = rx.try_recv().expect("the line must emit") else {
            panic!("expected ChatLine");
        };
        line.sender
    };
    assert_eq!(sender_of(42, b""), "Ostalie");
    assert_eq!(sender_of(42, b"Azette"), "Azette");
    let hidden = 42 | decode::TalkNumWork::MESNUM_HIDE_NAME_FLAG;
    assert_eq!(sender_of(hidden, b""), "");
}

/// A 0x027 line with Flags bit 0 names its speaker from the UniqueNo entity,
/// and String1 stays the string slot; the hide-name flag hides the speaker.
#[test]
fn a_talknumwork2_line_with_lookup_flag_takes_its_speaker_from_the_entity() {
    const NPC: u32 = 0x010E_63EA;
    let names = std::collections::HashMap::from([(NPC, "Moozo-Koozo".to_string())]);
    let line_of = |mes_num: u16, flags: u8, name: &[u8]| {
        let mut ds = crate::event_dialog::DialogSession::new(None, "Tester".into());
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        let mut body = vec![0u8; decode::TalkNumWork2::SIZE];
        body[0..4].copy_from_slice(&NPC.to_le_bytes());
        body[6..8].copy_from_slice(&mes_num.to_le_bytes());
        body[10] = flags;
        body[28..28 + name.len()].copy_from_slice(name);
        emit_zone_message_chat(
            ffxi_proto::map::s2c::TALKNUMWORK2,
            &body,
            &mut ds,
            230,
            &names,
            &tx,
        );
        let AgentEvent::ChatLine { line } = rx.try_recv().expect("the line must emit") else {
            panic!("expected ChatLine");
        };
        line
    };
    let visible = line_of(8994, decode::TalkNumWork2::FLAG_LOOKUP_NAME, b"Bardprobe");
    assert_eq!(visible.sender, "Moozo-Koozo");
    let hidden = line_of(
        8994 | decode::TalkNumWork::MESNUM_HIDE_NAME_FLAG,
        0,
        b"Bardprobe",
    );
    assert_eq!(hidden.sender, "");
    // Without the lookup flag String1 names the speaker.
    let named = line_of(8994, 0, b"Bardprobe");
    assert_eq!(named.sender, "Bardprobe");
}

/// The zone-message path resolves `{Title:N}` and keeps the packet string as
/// the `{ChocoboName:0}` slot, as reference 0x027 message 8994 prints.
#[test]
fn talknumwork2_zone_text_resolves_the_title_and_string_slot() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    if root.profile().name() != "retail-2026-11" {
        eprintln!("skipping: entry numbers observed on retail-2026-11 only");
        return;
    }
    let wording = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let msg = ZoneMessage {
        message_index: 8994,
        speaker: Some("Moozo-Koozo".to_string()),
        actor: Some("Bardprobe".to_string()),
        nums: vec![0, 0, 0, 0, 0, 0, 0, 0],
        chat_mode: 0x8E,
    };
    let line = zone_message_chat_line(
        &msg,
        &msg.nums,
        Some(
            "{Title:0}, a hero of our time! The name of {ChocoboName:0} throughout the world will chime"
                .to_string(),
        ),
        ChatChannel::GameMessage {
            log_mode: Some(msg.chat_mode),
        },
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &wording,
    );
    assert_eq!(line.sender, "");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(142)
        }
    );
    assert_eq!(
        line.text,
        "Moozo-Koozo : N/A, a hero of our time! The name of Bardprobe throughout the world will chime"
    );
}

/// A speaker-bearing zone message logs in its packet mode (142 for Type 0)
/// with the speaker prefix inside the text, as reference 0x027 message 8990
/// and the Geas Fete showText line 7711 print it.
#[test]
fn speaker_zone_messages_log_mode_142_with_the_prefix_in_the_text() {
    let cases = [
        ("Moozo-Koozo", "This starving artist, your gil feeds"),
        ("???", "A monster appears!"),
    ];
    for (name, text) in cases {
        let msg = ZoneMessage {
            message_index: 0,
            speaker: Some(name.to_string()),
            actor: None,
            nums: Vec::new(),
            chat_mode: 0x8E,
        };
        let line = zone_message_chat_line(
            &msg,
            &msg.nums,
            Some(text.to_string()),
            ChatChannel::GameMessage {
                log_mode: Some(msg.chat_mode),
            },
            &crate::event_dialog::DialogPlayer::named("Zeid"),
            &crate::event_dialog::ItemWording::default(),
        );
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(142)
            },
            "{name}"
        );
        assert_eq!(line.sender, "");
        assert_eq!(line.text, format!("{name} : {text}"));
        assert_eq!(line.spans[0].text, format!("{name} : {text}"));
        assert_eq!(line.spans[0].kind, crate::state::ChatSpanKind::Text);
    }

    let hidden = ZoneMessage {
        message_index: 0,
        speaker: None,
        actor: None,
        nums: Vec::new(),
        chat_mode: 0x8E,
    };
    let line = zone_message_chat_line(
        &hidden,
        &hidden.nums,
        Some("A monster appears!".to_string()),
        ChatChannel::GameMessage {
            log_mode: Some(hidden.chat_mode),
        },
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.text, "A monster appears!");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(142)
        }
    );
}

/// A zone message buffered during the zone-in flood must replay as a chat
/// line once the keepalive loop's DialogSession exists — degrading to the
/// placeholder without a DAT, never dropping silently.
#[test]
fn buffered_flood_talknumwork_replays_as_chat_line() {
    let mut ds = crate::event_dialog::DialogSession::new(None, "Tester".into());
    let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
    let mut body = vec![0u8; decode::TalkNumWork::SIZE];
    body[22..24].copy_from_slice(&42u16.to_le_bytes());
    emit_zone_message_chat(
        ffxi_proto::map::s2c::TALKNUMWORK,
        &body,
        &mut ds,
        230,
        &Default::default(),
        &tx,
    );
    let AgentEvent::ChatLine { line } = rx.try_recv().expect("replay must emit an event") else {
        panic!("expected ChatLine");
    };
    assert!(
        line.text.contains("zone message 42"),
        "no-DAT replay degrades to the placeholder: {}",
        line.text
    );
}

/// Humilitie's ferry line (Selbina zone text 7031) shows its speaker, so it
/// prints only while the timekeeper is loaded.
#[test]
fn a_named_talknumwork_line_waits_for_a_loaded_speaker() {
    use ffxi_proto::map::s2c;
    const HUMILITIE: u32 = 0x010F_8001;
    const INDEX: u16 = 1;
    const FERRY_ARRIVING: u16 = 7031;

    let packet = |unique_no: u32, mes_num: u16, flag: u8, name: &str| {
        let mut body = vec![0u8; decode::TalkNumWork::SIZE];
        body[0..4].copy_from_slice(&unique_no.to_le_bytes());
        body[20..22].copy_from_slice(&INDEX.to_le_bytes());
        body[22..24].copy_from_slice(&mes_num.to_le_bytes());
        body[25] = flag;
        body[26..26 + name.len()].copy_from_slice(name.as_bytes());
        body
    };
    let named = packet(HUMILITIE, FERRY_ARRIVING, 0, "");
    let hidden = packet(
        HUMILITIE,
        FERRY_ARRIVING | decode::TalkNumWork::MESNUM_HIDE_NAME_FLAG,
        0,
        "",
    );
    let own_name = packet(0, FERRY_ARRIVING, 1, "Humilitie");

    let mut kinds = std::collections::HashMap::new();
    let absent = |body: &[u8], kinds: &std::collections::HashMap<u32, CachedEntityKind>| {
        zone_line_speaker_absent(s2c::TALKNUMWORK, body, kinds)
    };
    assert!(absent(&named, &kinds));
    assert!(!absent(&hidden, &kinds));
    assert!(absent(&own_name, &kinds));

    kinds.insert(
        HUMILITIE,
        CachedEntityKind {
            act_index: INDEX,
            ..CachedEntityKind::from(EntityKind::Npc)
        },
    );
    assert!(!absent(&named, &kinds));
    assert!(!absent(&own_name, &kinds));
    assert!(absent(
        &packet(HUMILITIE + 1, FERRY_ARRIVING, 0, ""),
        &kinds
    ));
}

#[test]
fn a_zone_line_held_at_zone_in_needs_its_speaker_when_it_arrives() {
    use ffxi_proto::map::s2c;
    const SPEAKER: u32 = 0x010F_8001;
    const INDEX: u16 = 1;
    let mut line = vec![0u8; decode::TalkNumWork::SIZE];
    line[0..4].copy_from_slice(&SPEAKER.to_le_bytes());
    line[20..22].copy_from_slice(&INDEX.to_le_bytes());

    let (tx, _rx) = crate::event_bus::EventSender::channel(4);
    let mut ctx = MapConnectionContext::for_test(tx, 0);
    ctx.hold_zone_line(s2c::TALKNUMWORK, &line);
    ctx.kind_cache.insert(
        SPEAKER,
        CachedEntityKind {
            act_index: INDEX,
            ..CachedEntityKind::from(EntityKind::Npc)
        },
    );
    assert!(ctx.flood_zone_messages.is_empty());

    ctx.hold_zone_line(s2c::TALKNUMWORK, &line);
    assert_eq!(ctx.flood_zone_messages, [(s2c::TALKNUMWORK, line)]);
}

#[test]
fn a_zone_line_ahead_of_its_speaker_in_one_datagram_is_dropped() {
    use ffxi_proto::framing::SubPacket;
    use ffxi_proto::map::s2c;
    const SPEAKER: u32 = 0x010F_8001;
    const INDEX: u16 = 1;
    let mut line = vec![0u8; decode::TalkNumWork::SIZE];
    line[0..4].copy_from_slice(&SPEAKER.to_le_bytes());
    line[20..22].copy_from_slice(&INDEX.to_le_bytes());
    let mut speaker = vec![0u8; 0x40];
    speaker[0..4].copy_from_slice(&SPEAKER.to_le_bytes());
    speaker[4..6].copy_from_slice(&INDEX.to_le_bytes());

    let kept = |packets: [(u16, &[u8]); 2]| {
        let mut subs = packets
            .map(|(opcode, data)| SubPacket {
                opcode,
                sequence: 0,
                data,
            })
            .to_vec();
        drop_lines_before_their_speaker(&mut subs, &Default::default());
        subs.iter().map(|sub| sub.opcode).collect::<Vec<_>>()
    };
    assert_eq!(
        kept([(s2c::TALKNUMWORK, &line), (s2c::CHAR_NPC, &speaker)]),
        [s2c::CHAR_NPC]
    );
    assert_eq!(
        kept([(s2c::CHAR_NPC, &speaker), (s2c::TALKNUMWORK, &line)]),
        [s2c::CHAR_NPC, s2c::TALKNUMWORK]
    );
}

#[test]
fn a_sub_packet_numbered_at_or_below_the_previous_datagram_is_dropped() {
    use ffxi_proto::framing::SubPacket;
    let kept = |previous, numbers: &[u16]| {
        let mut subs: Vec<_> = numbers
            .iter()
            .map(|&sequence| SubPacket {
                opcode: 0,
                sequence,
                data: &[],
            })
            .collect();
        drop_already_taken_sub_packets(&mut subs, previous);
        subs.iter().map(|sub| sub.sequence).collect::<Vec<_>>()
    };
    assert_eq!(kept(Some(100), &[99, 100, 101, 102]), [101, 102]);
    assert_eq!(kept(Some(0xFFFF), &[0xFFFE, 0xFFFF, 0]), [0]);
    assert_eq!(kept(None, &[0, 100]), [0, 100]);
    // 0x7FFF and 0x8000 ahead are kept; 0x8001 ahead is 0x7FFF behind, so it is taken.
    assert_eq!(kept(Some(100), &[0x8063, 0x8064, 0x8065]), [0x8063, 0x8064]);
    assert_eq!(
        kept(Some(0x9000), &[0x0FFF, 0x1000, 0x1001]),
        [0x0FFF, 0x1000]
    );
}

/// The three newly-handled family members must each reach chat. Every LSB
/// fishing line arrives on one of them
/// (vendor/server/src/map/utils/fishingutils.cpp), so a silently-unhandled
/// opcode here is a whole feature going quiet.
#[test]
fn every_zone_message_opcode_emits_a_chat_line() {
    use ffxi_proto::map::s2c;
    const MES_NUM: u16 = 7265;

    for (opcode, size, mes_num_off) in [
        (s2c::TALKNUM, decode::TalkNum::SIZE, 6),
        (s2c::TALKNUMWORK2, decode::TalkNumWork2::SIZE, 6),
        (s2c::TALKNUMNAME, decode::TalkNumName::SIZE, 6),
        (s2c::TALKNUMWORK, decode::TalkNumWork::SIZE, 22),
    ] {
        assert!(
            ZONE_MESSAGE_OPCODES.contains(&opcode),
            "{opcode:#05X} is not routed to the zone-message handler"
        );
        let mut ds = crate::event_dialog::DialogSession::new(None, "Tester".into());
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        let mut body = vec![0u8; size];
        body[mes_num_off..mes_num_off + 2].copy_from_slice(&MES_NUM.to_le_bytes());
        emit_zone_message_chat(opcode, &body, &mut ds, 230, &Default::default(), &tx);

        let AgentEvent::ChatLine { line } = rx
            .try_recv()
            .unwrap_or_else(|e| panic!("{opcode:#05X} emitted nothing: {e}"))
        else {
            panic!("expected ChatLine");
        };
        assert!(
            line.text.contains(&MES_NUM.to_string()),
            "{opcode:#05X} placeholder must expose the index: {}",
            line.text
        );
    }
}

/// LSB's fishing catch constructor sets the hide-name flag and puts the
/// fish id in Num1[0], so the line renders unattributed with the item name
/// substituted. vendor/server/src/map/packets/s2c/0x027_talknumwork2.cpp
#[test]
fn talknumwork2_substitutes_the_caught_item() {
    let msg = ZoneMessage {
        message_index: 7267,
        speaker: None,
        actor: Some("Kuluu".to_string()),
        nums: vec![4304, 1, 0, 0],
        chat_mode: 0x8E,
    };
    let line = zone_message_chat_line(
        &msg,
        &msg.nums,
        Some("{PlayerName} caught {Item:0}!".to_string()),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Kuluu"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.channel, ChatChannel::System);
    assert!(
        line.text.starts_with("Kuluu caught ") && !line.text.contains("{Item:0}"),
        "item marker must resolve: {}",
        line.text
    );

    // Retail colours the item name apart from the rest of the line, so the
    // substitution must survive as its own span rather than being flattened
    // into the surrounding text.
    // The retail colouring is unverified here.
    let item: Vec<&crate::state::ChatSpan> = line
        .spans
        .iter()
        .filter(|s| s.kind == crate::state::ChatSpanKind::Item)
        .collect();
    assert_eq!(item.len(), 1, "spans: {:?}", line.spans);
    assert!(!item[0].text.contains("caught"), "{:?}", item[0]);
    assert!(
        line.spans.iter().any(|s| s.text.contains("Kuluu caught")),
        "surrounding text stays plain: {:?}",
        line.spans
    );
}

#[test]
#[ignore = "requires the installed retail dialog DATs"]
fn selbina_fishing_lines_resolve_at_the_pin_base_with_installed_dat() {
    use ffxi_proto::fishing_messages::kind;
    const SELBINA: u16 = 248;
    const SERVER_BASE: u16 = 6578;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut dialog =
        crate::event_dialog::DialogSession::new(Some(std::sync::Arc::new(root)), "Observer".into());
    for (message, expected) in [
        (kind::GIVEUP, "You give up."),
        (kind::HOOKED_SMALL_FISH, "Something caught the hook!"),
        (kind::LINEBREAK, "Your line breaks."),
    ] {
        let crate::event_dialog::FishingChat::Line { text, offset } = dialog.fishing_chat(
            SELBINA,
            SERVER_BASE + u16::from(message),
            ffxi_proto::map::s2c::TALKNUM,
        ) else {
            panic!("fishing offset {message} must resolve to a line")
        };
        assert_eq!(offset, message);
        assert!(text.starts_with(expected), "{text}");
    }
}

#[test]
#[ignore = "requires the installed retail dialog DATs"]
fn ferry_fishing_chat_replays_reported_catches_with_installed_dat() {
    const FERRY_ZONE: u16 = 220;
    const REPORTED_CATCH: u16 = 7288;
    // The capture's server sat at an era no LSB pin matches: zone 220's
    // fishing base is 7241 on horizonxi-2023, 7254 on retail-2026-09 and
    // 7250 in the pinned LSB, so the base has to be learned from the wire.
    const SERVER_BASE: u16 = 7249;
    const NUM1_START: usize = 12;
    const STRING1_START: usize = 28;
    const MESNUM_START: usize = 6;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let root = std::sync::Arc::new(root);
    let mut dialog = crate::event_dialog::DialogSession::new(Some(root), "Observer".into());
    let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
    for (item, name) in [(4451i32, "Silver Shark"), (5128, "Cone Calamary")] {
        let mut body = vec![0; decode::TalkNumWork2::SIZE];
        body[MESNUM_START..MESNUM_START + 2].copy_from_slice(
            &(REPORTED_CATCH | decode::TalkNumWork::MESNUM_HIDE_NAME_FLAG).to_le_bytes(),
        );
        body[NUM1_START..NUM1_START + 4].copy_from_slice(&item.to_le_bytes());
        body[NUM1_START + 4..NUM1_START + 8].copy_from_slice(&1i32.to_le_bytes());
        body[STRING1_START..STRING1_START + 6].copy_from_slice(b"Angler");
        emit_zone_message_chat(
            ffxi_proto::map::s2c::TALKNUMWORK2,
            &body,
            &mut dialog,
            FERRY_ZONE,
            &Default::default(),
            &tx,
        );
        let AgentEvent::ChatLine { line } = rx.try_recv().unwrap() else {
            panic!("catch must emit chat")
        };
        assert!(line.text.starts_with("Angler caught "), "{}", line.text);
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(142)
            }
        );
        assert!(line.text.contains(name), "{}", line.text);
        assert!(!line.text.contains('{'), "{}", line.text);
        assert!(line
            .spans
            .iter()
            .any(|s| s.kind == crate::state::ChatSpanKind::Item));
        println!("{}", line.text);
    }
    let crate::event_dialog::FishingChat::Line { text, .. } = dialog.fishing_chat(
        FERRY_ZONE,
        SERVER_BASE + u16::from(ffxi_proto::fishing_messages::kind::KEEN_ANGLERS_SENSE),
        ffxi_proto::map::s2c::TALKNUMWORK,
    ) else {
        panic!("keen angler message must use the learned server base")
    };
    let line = zone_message_chat_line(
        &ZoneMessage {
            message_index: SERVER_BASE,
            speaker: None,
            actor: None,
            nums: vec![4451, 3, 3, 3],
            chat_mode: 0x8E,
        },
        &ZoneMessage {
            message_index: SERVER_BASE,
            speaker: None,
            actor: None,
            nums: vec![4451, 3, 3, 3],
            chat_mode: 0x8E,
        }
        .nums,
        Some(text),
        ChatChannel::System,
        &crate::event_dialog::DialogPlayer::named("Observer"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert!(line.text.contains("Silver Shark"), "{}", line.text);
    assert!(!line.text.contains('{'), "{}", line.text);
    println!("{}", line.text);
}

/// The Esc cancel EndPara crosses the wire exactly as LSB's
/// utils.EVENT_CANCELLED_OPTION (vendor/server/scripts/utils/utils.lua).
#[test]
fn event_end_cancel_writes_lsb_cancel_option() {
    let buf = build_subpacket_event_end(
        0x1234,
        0xDEADBEEF,
        0x4242,
        230,
        535,
        ffxi_event::EVENT_CANCELLED_END_PARA,
        ffxi_proto::map::c2s::event_end_mode::END,
    );
    assert_eq!(&buf[8..12], &0x4000_0000u32.to_le_bytes(), "EndPara");
}

#[test]
fn eventucoff_mode_strips_packed_event_id() {
    use ffxi_proto::map::eventucoff_mode;
    let packed = eventucoff_mode::CANCEL_EVENT | (535u32 << 8);
    assert_eq!(
        eventucoff_mode_of(&packed.to_le_bytes()),
        Some(eventucoff_mode::CANCEL_EVENT)
    );
    assert_eq!(eventucoff_mode_of(&[2, 0]), None, "truncated body");
}

#[test]
fn eventucoff_control_keeps_the_full_24_bit_key() {
    let packed = ffxi_proto::map::eventucoff_mode::CANCEL_EVENT | (65543u32 << 8);
    let control = eventucoff_control(&packed.to_le_bytes()).unwrap();
    assert_eq!(control.case, ffxi_event::SERVER_CANCEL_CASE);
    assert_eq!(control.key, 65543, "not truncated to event id 7");
}

/// CancelEvent belongs to the event driver; the shared handler must not end
/// the event, drop submissions or close the cutscene on receipt.
#[test]
fn eventucoff_cancel_event_receipt_is_inert_in_the_shared_handler() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let packed = ffxi_proto::map::eventucoff_mode::CANCEL_EVENT | (535u32 << 8);
    handle_eventucoff(&packed.to_le_bytes(), &tx);
    assert!(rx.try_recv().is_err());
}

#[test]
fn eventucoff_fishing_emits_fishing_ended() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    handle_eventucoff(
        &ffxi_proto::map::eventucoff_mode::FISHING.to_le_bytes(),
        &tx,
    );
    assert!(matches!(rx.try_recv(), Ok(AgentEvent::FishingEnded)));
}

/// EventRecvPending follows every processed 0x05B
/// (vendor/server/src/map/packets/c2s/0x05b_eventend.cpp GP_CLI_COMMAND_EVENTEND::process) and can land
/// after a chained event's 0x032 trigger — it must not clear anything.
#[test]
fn eventucoff_recv_pending_ack_is_inert() {
    const EVENT_RECV_PENDING: u32 = 1;
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    handle_eventucoff(&EVENT_RECV_PENDING.to_le_bytes(), &tx);
    assert!(rx.try_recv().is_err());
}

#[test]
fn event_actor_load_admits_only_the_loading_event_key() {
    let trigger = EventTrigger {
        mode: 0,
        event_zone: 1,
        table_id: 1,
        unique_no: 0x0100_0001,
        act_index: 1,
        event_id: 7,
        params: vec![],
        npc_name: None,
    };
    let mut load = EventActorLoad::new(trigger, vec![None], std::time::Instant::now());
    assert!(!load.receive_server_cancel(65543));
    assert!(!load.receive_server_cancel(8));
    assert_eq!(load.server_cancel, None);
    assert!(load.receive_server_cancel(7));
    assert!(
        !load.receive_server_cancel(8),
        "a mismatch keeps the admitted key"
    );
    assert_eq!(load.server_cancel, Some(7));
}

#[test]
fn tell_packet_layout_matches_phoenix_struct() {
    let buf = build_subpacket_tell(0xABCD, "Vanari", "hi");
    assert_eq!(buf.len(), 24, "total = 4 hdr + 20 body, padded to mul-of-4");

    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        codec::CHAT_NAME,
        "opcode"
    );
    assert_eq!(id_and_size >> 9, 6, "size_words");
    let sync = u16::from_le_bytes([buf[2], buf[3]]);
    assert_eq!(sync, 0xABCD, "sync passed through");

    // The server's PacketValidator requires unknown00 == 3 (0x0b6_chat_name.cpp);
    // a 0 here is what silently dropped every tell / customMenu reply.
    assert_eq!(buf[4], 3, "unknown00 == 3 (server-required)");
    assert_eq!(buf[5], 0, "unknown01");
    assert_eq!(&buf[6..12], b"Vanari", "recipient name");
    assert!(buf[12..21].iter().all(|&b| b == 0), "sName NUL-padded");
    assert_eq!(&buf[21..23], b"hi", "message body");
    assert_eq!(buf[23], 0, "trailing NUL");
}

#[test]
fn tell_packet_truncates_oversize_inputs() {
    let long_name = "a".repeat(50);
    let buf = build_subpacket_tell(0, &long_name, "x");

    // sName is char[15] read via asStringFromUntrustedSource(sName,
    // sizeof(sName)) (0x0b6_chat_name.cpp GP_CLI_COMMAND_CHAT_NAME::process recipientName), so a full unterminated
    // 15-byte field is legal on the wire.
    assert_eq!(&buf[6..21], &[b'a'; 15][..], "first 15 chars of name");
    assert_eq!(&buf[21..22], b"x", "message follows the full sName field");
}

#[test]
fn tell_packet_carries_full_fifteen_char_name() {
    let name = "Abcdefghijklmno";
    assert_eq!(name.len(), crate::session::codec::CHAT_NAME_SNAME_LEN);
    let buf = build_subpacket_tell(0, name, "hi");

    assert_eq!(&buf[6..21], name.as_bytes(), "all 15 name bytes carried");
    assert_eq!(&buf[21..23], b"hi", "message body");
    assert_eq!(buf[23], 0, "trailing NUL");
}

/// Text bytes between `start` and the first NUL of a chat or tell sub-packet.
fn wire_text(buf: &[u8], start: usize) -> &[u8] {
    let end = buf[start..].iter().position(|&b| b == 0).unwrap() + start;
    &buf[start..end]
}

#[test]
fn chat_and_tell_keep_ascii_at_the_byte_limit() {
    let exact = "a".repeat(127);
    let over = "a".repeat(140);
    assert_eq!(
        wire_text(&build_subpacket_chat(0, 0, &exact), 6),
        exact.as_bytes()
    );
    assert_eq!(
        wire_text(&build_subpacket_chat(0, 0, &over), 6),
        &over.as_bytes()[..127]
    );
    let tell = build_subpacket_tell(0, "Vanari", &over);
    assert_eq!(wire_text(&tell, 21), &over.as_bytes()[..127]);
}

#[test]
fn chat_and_tell_never_split_a_two_byte_character() {
    // 126 ASCII bytes leave one byte for a two-byte accented letter.
    let text = format!("{}étail", "a".repeat(126));
    let chat = build_subpacket_chat(0, 0, &text);
    let tell = build_subpacket_tell(0, "Vanari", &text);
    for sent in [wire_text(&chat, 6), wire_text(&tell, 21)] {
        assert_eq!(sent, "a".repeat(126).as_bytes());
    }
    // A character ending exactly on the limit is kept whole.
    let text = format!("{}éb", "a".repeat(125));
    let sent = build_subpacket_chat(0, 0, &text);
    assert_eq!(
        wire_text(&sent, 6),
        [b"a".repeat(125), vec![0x85, 0xC8]].concat()
    );
}

#[test]
fn tell_recipient_never_splits_a_multibyte_character() {
    let name = format!("{}é", "a".repeat(14));
    let buf = build_subpacket_tell(0, &name, "hi");
    assert_eq!(&buf[6..20], "a".repeat(14).as_bytes());
    assert_eq!(buf[20], 0, "partial character is not written");
}

#[test]
fn chat_truncation_reports_sent_and_total_characters() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    report_chat_truncation("short", &tx);
    assert!(rx.try_recv().is_err(), "no notice within the limit");
    report_chat_truncation(&format!("{}ééé", "a".repeat(126)), &tx);
    match rx.try_recv() {
        Ok(AgentEvent::Error { message }) => {
            assert!(message.contains("126 of 129"), "{message}")
        }
        other => panic!("expected truncation notice, got {other:?}"),
    }
}

#[test]
fn item_use_packet_layout_matches_phoenix_struct() {
    let buf = build_subpacket_item_use(0xBEEF, 0x12345678, 0x0042, 0x00, 7);
    assert_eq!(buf.len(), 20);

    let id_and_size = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        id_and_size & framing::SUBPACKET_OPCODE_MASK,
        codec::ITEM_USE,
        "opcode"
    );
    assert_eq!(id_and_size >> 9, 5, "size_words");
    let sync = u16::from_le_bytes([buf[2], buf[3]]);
    assert_eq!(sync, 0xBEEF, "sync passed through");

    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        0x12345678,
        "UniqueNo (recipient)"
    );
    assert_eq!(
        u32::from_le_bytes(buf[8..12].try_into().unwrap()),
        0,
        "ItemNum must be 0 — server-validated (mustEqual 0)"
    );
    assert_eq!(
        u16::from_le_bytes(buf[12..14].try_into().unwrap()),
        0x0042,
        "ActIndex (recipient)"
    );
    assert_eq!(buf[14], 7, "PropertyItemIndex (slot)");
    assert_eq!(buf[15], 0, "padding00");
    assert_eq!(
        u32::from_le_bytes(buf[16..20].try_into().unwrap()),
        0,
        "Category = LOC_INVENTORY"
    );
}

#[test]
fn event_0x032_decodes_full_layout() {
    let mut data = vec![0u8; 16];
    data[0..4].copy_from_slice(&0x1234_5678u32.to_le_bytes());
    data[4..6].copy_from_slice(&7u16.to_le_bytes());
    data[6..8].copy_from_slice(&42u16.to_le_bytes());
    data[8..10].copy_from_slice(&3u16.to_le_bytes());
    data[10..12].copy_from_slice(&1u16.to_le_bytes());
    data[12..14].copy_from_slice(&5u16.to_le_bytes());
    data[14..16].copy_from_slice(&9u16.to_le_bytes());

    let d = decode_event_0x032(&data).expect("decoded");
    assert_eq!(d.npc_id, 0x1234_5678);
    assert_eq!(d.act_index, 7);
    assert_eq!(d.event_num, 42);
    assert_eq!(d.event_para, 3);
    assert_eq!(d.mode, 1);
    assert_eq!(d.event_num2, 5);
    assert_eq!(d.event_para2, 9);
    assert!(d.strings.is_empty());
    assert!(d.nums.is_empty());
    assert_eq!(d.event_id, ((0x1234_5678u64 << 16) | 42u64) as u32);
}

/// An event that lands in the zone-in flood waits for the event VM. It opens
/// no raw-packet dialog and no completion, so the keepalive loop can begin
/// it and send the script's own 0x05B.
#[test]
fn zone_in_flood_event_is_queued_for_the_event_vm() {
    const PLAYER: u32 = 16;
    const PLAYER_INDEX: u16 = 1024;
    const AIRSHIP_ZONE: u16 = 223;
    const ARRIVAL_EVENT: u16 = 100;
    let mut data = vec![0u8; 16];
    data[0..4].copy_from_slice(&PLAYER.to_le_bytes());
    data[4..6].copy_from_slice(&PLAYER_INDEX.to_le_bytes());
    data[6..8].copy_from_slice(&AIRSHIP_ZONE.to_le_bytes());
    data[8..10].copy_from_slice(&ARRIVAL_EVENT.to_le_bytes());
    data[12..14].copy_from_slice(&AIRSHIP_ZONE.to_le_bytes());
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx.clone(), PLAYER);
    ctx.current_zone_id = AIRSHIP_ZONE;
    ctx.self_act_index = Some(PLAYER_INDEX);
    ctx.name_cache.insert(PLAYER, "Tester".to_string());
    handle_sub_packet(
        &framing::SubPacket {
            opcode: ffxi_proto::map::s2c::EVENT,
            sequence: 0,
            data: &data,
        },
        &mut ctx,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        &mut ChatReceiptScope::new(false),
    );
    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    assert!(
        !events.iter().any(|ev| matches!(
            ev,
            AgentEvent::EventDialog { .. } | AgentEvent::EventStart { .. }
        )),
        "no raw-packet dialog: {events:?}"
    );
    assert!(ctx.pending_event_end.is_empty());
    assert!(ctx.mog.zone_in_event_queued());
    let [trigger] = ctx.mog.zone_in_triggers.as_slice() else {
        panic!("one queued trigger: {:?}", ctx.mog.zone_in_triggers);
    };
    assert_eq!(
        (
            trigger.event_zone,
            trigger.unique_no,
            trigger.act_index,
            trigger.event_id
        ),
        (AIRSHIP_ZONE, PLAYER, PLAYER_INDEX, ARRIVAL_EVENT)
    );
    assert_eq!(trigger.npc_name.as_deref(), Some("Tester"));
}

#[test]
fn event_0x033_extracts_strings_and_data() {
    let mut data = vec![0u8; 108];
    data[0..4].copy_from_slice(&100u32.to_le_bytes());
    data[4..6].copy_from_slice(&1u16.to_le_bytes());
    data[6..8].copy_from_slice(&50u16.to_le_bytes());
    data[10..12].copy_from_slice(&8u16.to_le_bytes());

    data[12..16].copy_from_slice(b"Selh");

    data[28..34].copy_from_slice(b"Bastok");

    data[76..80].copy_from_slice(&100i32.to_le_bytes());
    data[80..84].copy_from_slice(&200i32.to_le_bytes());

    let d = decode_event_0x033(&data).expect("decoded");
    assert_eq!(d.strings, vec!["Selh".to_string(), "Bastok".to_string()]);
    assert_eq!(d.nums.len(), 8);
    assert_eq!(d.nums[0], 100);
    assert_eq!(d.nums[1], 200);
    assert_eq!(d.nums[2], 0);
}

#[test]
fn event_0x033_copies_numbers_only_with_mode_bit_3() {
    let mut data = vec![0u8; 108];
    data[76..80].copy_from_slice(&100i32.to_le_bytes());
    for (mode, first) in [(0u16, 0), (0x0001, 0), (0x0008, 100), (0x0009, 100)] {
        data[10..12].copy_from_slice(&mode.to_le_bytes());
        let d = decode_event_0x033(&data).expect("decoded");
        assert_eq!(d.nums[0], first, "mode {mode:#x}");
    }
}

#[test]
fn event_0x034_extracts_nums_and_param_block() {
    let mut data = vec![0u8; 48];
    data[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());

    data[4..8].copy_from_slice(&(-5i32).to_le_bytes());
    data[8..12].copy_from_slice(&1234i32.to_le_bytes());

    data[36..38].copy_from_slice(&3u16.to_le_bytes());
    data[38..40].copy_from_slice(&77u16.to_le_bytes());
    data[40..42].copy_from_slice(&2u16.to_le_bytes());
    data[42..44].copy_from_slice(&1u16.to_le_bytes());

    let d = decode_event_0x034(&data).expect("decoded");
    assert_eq!(d.npc_id, 0xDEAD_BEEF);
    assert_eq!(d.act_index, 3);
    assert_eq!(d.event_num, 77);
    assert_eq!(d.event_para, 2);
    assert_eq!(d.mode, 1);
    assert_eq!(d.nums.len(), 8);
    assert_eq!(d.nums[0], -5);
    assert_eq!(d.nums[1], 1234);
}

/// A HorizonXI server's renumbered id for the Pashhow Marshlands outpost
/// vendor; LSB's vendor/server/sql/npc_list.sql has Tahmasp at 0x0106D290.
const PASHHOW_CONQUEST_BANNER: u32 = 0x0106_D291;
const PASHHOW_CONQUEST_BANNER_ACT_INDEX: u16 = 657;
const PASHHOW_ZONE: u16 = 109;
/// Tahmasp's vendorEvent in
/// vendor/server/scripts/zones/Pashhow_Marshlands/npcs/Tahmasp.lua, dispatched
/// by vendor/server/scripts/globals/conquest.lua xi.conquest.vendorOnTrigger.
const OUTPOST_VENDOR_EVENT: u16 = 32756;
/// The vendor dialog reads its strings from Southern San d'Oria's table.
const OUTPOST_VENDOR_EVENT_NUM2: u16 = 230;

// The conquest outpost vendor: LSB's conquest.lua xi.conquest.vendorOnTrigger
// calls startEvent(OUTPOST_VENDOR_EVENT, nation, fee, 0, fee / 10, getCP(), 0, 0, 0),
// packed into num[0..7] by 0x034_eventnum.cpp
// GP_SERV_COMMAND_EVENTNUM::GP_SERV_COMMAND_EVENTNUM. Dropping those on the
// floor leaves every {Num:N} marker in the vendor dialog unresolved.
#[test]
fn event_trigger_0x034_carries_params_and_the_redirected_text_table() {
    const NATION: i32 = 1;
    const FEE: i32 = 300;
    const CP: i32 = 4200;

    let mut data = vec![0u8; 48];
    data[0..4].copy_from_slice(&PASHHOW_CONQUEST_BANNER.to_le_bytes());
    data[4..8].copy_from_slice(&NATION.to_le_bytes());
    data[8..12].copy_from_slice(&FEE.to_le_bytes());
    data[20..24].copy_from_slice(&CP.to_le_bytes());
    data[36..38].copy_from_slice(&PASHHOW_CONQUEST_BANNER_ACT_INDEX.to_le_bytes());
    data[38..40].copy_from_slice(&PASHHOW_ZONE.to_le_bytes());
    data[40..42].copy_from_slice(&OUTPOST_VENDOR_EVENT.to_le_bytes());
    data[44..46].copy_from_slice(&OUTPOST_VENDOR_EVENT_NUM2.to_le_bytes());

    let sub = framing::SubPacket {
        opcode: ffxi_proto::map::s2c::EVENTNUM,
        sequence: 0,
        data: &data,
    };
    let t = event_trigger(&sub).expect("trigger");
    assert_eq!(t.unique_no, PASHHOW_CONQUEST_BANNER);
    assert_eq!(t.act_index, PASHHOW_CONQUEST_BANNER_ACT_INDEX);
    assert_eq!(
        t.event_id, OUTPOST_VENDOR_EVENT,
        "EventPara is the script id, not EventNum"
    );
    assert_eq!(t.event_zone, PASHHOW_ZONE);
    assert_eq!(
        t.table_id,
        OUTPOST_VENDOR_EVENT_NUM2 + 1000,
        "an EventNum2 other than EventNum selects the shared table EventNum2+1000"
    );
    assert_eq!(t.params[0], NATION);
    assert_eq!(t.params[1], FEE);
    assert_eq!(t.params[4], CP);
}

// 0x033 has no EventNum2 field at all, so it takes EventNum rather than a zero
// that would select the shared table 1000.
#[test]
fn event_trigger_without_an_event_num2_field_keeps_event_num() {
    let mut data = vec![0u8; 108];
    data[6..8].copy_from_slice(&109u16.to_le_bytes());
    let sub = framing::SubPacket {
        opcode: ffxi_proto::map::s2c::EVENTSTR,
        sequence: 0,
        data: &data,
    };
    let t = event_trigger(&sub).expect("trigger");
    assert_eq!(t.event_zone, 109);
    assert_eq!(t.table_id, 109);
}

#[test]
fn battle_message_0x029_substitutes_user_target_amount() {
    use std::collections::HashMap;

    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
    data[4..8].copy_from_slice(&0x2222_2222u32.to_le_bytes());
    data[8..12].copy_from_slice(&12u32.to_le_bytes());
    data[12..16].copy_from_slice(&0u32.to_le_bytes());
    data[16..18].copy_from_slice(&3u16.to_le_bytes());
    data[18..20].copy_from_slice(&4u16.to_le_bytes());
    data[20..22].copy_from_slice(&1u16.to_le_bytes());

    let mut cache = HashMap::new();
    cache.insert(0x1111_1111u32, "Sylvie".to_string());
    cache.insert(0x2222_2222u32, "Mandy".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert_eq!(line.channel, ChatChannel::Battle);
    assert_eq!(line.sender, "Sylvie");
    assert!(line.text.contains("Sylvie"));
    assert!(line.text.contains("Mandy"));
    assert!(line.text.contains("12"));
    assert_eq!(
        line.battle,
        Some(kuluu_snapshot::BattleResultMeta {
            packet: kuluu_snapshot::BattlePacketKind::Message,
            message_id: 1,
            source_id: 0x1111_1111,
            target_id: 0x2222_2222,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        })
    );
}

#[test]
fn battle_message_0x02d_uses_reordered_data_offsets() {
    use std::collections::HashMap;

    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&1u32.to_le_bytes());
    data[4..8].copy_from_slice(&2u32.to_le_bytes());
    data[8..10].copy_from_slice(&7u16.to_le_bytes());
    data[10..12].copy_from_slice(&8u16.to_le_bytes());
    data[12..16].copy_from_slice(&999u32.to_le_bytes());
    data[16..20].copy_from_slice(&0u32.to_le_bytes());
    data[20..22].copy_from_slice(&1u16.to_le_bytes());

    let cache = HashMap::new();
    let line = decode_battle_message(&data, &cache, &HashMap::new(), false).expect("decoded");
    assert!(
        line.text.contains("999"),
        "expected amount=999 from offsets [12..16], got: {}",
        line.text
    );
    assert_eq!(
        line.battle,
        Some(kuluu_snapshot::BattleResultMeta {
            packet: kuluu_snapshot::BattlePacketKind::Message2,
            message_id: 1,
            source_id: 1,
            target_id: 2,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        })
    );
}

#[test]
fn battle_message_falls_back_to_hex_id_for_unknown_actor() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    data[4..8].copy_from_slice(&0u32.to_le_bytes());
    data[8..12].copy_from_slice(&5u32.to_le_bytes());
    data[20..22].copy_from_slice(&1u16.to_le_bytes());
    let line =
        decode_battle_message(&data, &HashMap::new(), &HashMap::new(), true).expect("decoded");
    assert_eq!(line.sender, "#DEADBEEF");
    assert!(line.text.contains("<no one>") || line.text.contains("#DEADBEEF"));
}

#[test]
fn battle_message_97_routes_player_to_tar_and_target_to_cas() {
    use std::collections::HashMap;

    let killer_id = 0xAAAA_AAAAu32;
    let victim_id = 0xBBBB_BBBBu32;

    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&killer_id.to_le_bytes());
    data[4..8].copy_from_slice(&victim_id.to_le_bytes());
    data[20..22].copy_from_slice(&97u16.to_le_bytes());

    let mut cache = HashMap::new();
    cache.insert(killer_id, "Orcish_Fodder".to_string());
    cache.insert(victim_id, "Vanari".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");

    assert_eq!(line.sender, "Vanari");

    let v_pos = line.text.find("Vanari").expect("victim in text");
    let o_pos = line.text.find("Orcish_Fodder").expect("killer in text");
    assert!(
        v_pos < o_pos,
        "victim must precede killer in the rendered template, got: {}",
        line.text
    );
}

#[test]
fn battle_message_6_defeats_strips_baked_article_for_pc_subject() {
    use crate::state::EntityKind;
    use std::collections::HashMap;

    let pc_id = 0x0100_0001u32;
    let mob_id = 0x0100_0700u32;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&pc_id.to_le_bytes());
    data[4..8].copy_from_slice(&mob_id.to_le_bytes());
    data[20..22].copy_from_slice(&6u16.to_le_bytes());

    let mut names = HashMap::new();
    names.insert(pc_id, "Atti".to_string());
    names.insert(mob_id, "Tunnel Worm".to_string());
    let mut kinds = HashMap::new();
    kinds.insert(pc_id, EntityKind::Pc.into());
    kinds.insert(mob_id, EntityKind::Mob.into());

    let line = decode_battle_message(&data, &names, &kinds, true).expect("decoded");
    assert_eq!(
        line.text, "Atti defeats Tunnel Worm.",
        "PC subject must not carry the baked article, got: {}",
        line.text
    );
    assert!(
        !line.text.starts_with("The "),
        "leading article leaked: {}",
        line.text
    );
}

#[test]
fn battle_message_6_defeats_keeps_article_for_mob_subject() {
    use crate::state::EntityKind;
    use std::collections::HashMap;

    let mob_a = 0x0100_0700u32;
    let mob_b = 0x0100_0701u32;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&mob_a.to_le_bytes());
    data[4..8].copy_from_slice(&mob_b.to_le_bytes());
    data[20..22].copy_from_slice(&6u16.to_le_bytes());

    let mut names = HashMap::new();
    names.insert(mob_a, "Goblin Smithy".to_string());
    names.insert(mob_b, "Forest Hare".to_string());
    let mut kinds = HashMap::new();
    kinds.insert(mob_a, EntityKind::Mob.into());
    kinds.insert(mob_b, EntityKind::Mob.into());

    let line = decode_battle_message(&data, &names, &kinds, true).expect("decoded");
    assert_eq!(
        line.text, "The Goblin Smithy defeats Forest Hare.",
        "got: {}",
        line.text
    );
}

/// Model of LSB's c2s dispatch window
/// (vendor/server/src/map/map_networking.cpp MapNetworking::parse): subpacket
/// dispatched iff `client_packet_id < sync <= header`, then
/// `client_packet_id = header`. Feeds it bundles built the way the
/// session builds them (one sync per subpacket, header from
/// [`datagram_header_id`]) and asserts nothing is ever skipped —
/// multi-subpacket bundles are the case most exposed to a header
/// counter that drifts from the subpacket syncs, which silently
/// deafens the server to the session.
#[test]
fn datagram_header_keeps_every_subpacket_inside_the_server_window() {
    let mut client_packet_id: u16 = crate::map_client::BOOTSTRAP_SUB_SYNC;
    let mut sub_seq: u16 = crate::map_client::BOOTSTRAP_SUB_SYNC.wrapping_add(1);

    for bundle_len in [1usize, 1, 2, 1, 3, 1, 1, 5, 2, 1] {
        let mut syncs = Vec::new();
        for _ in 0..bundle_len {
            syncs.push(sub_seq);
            sub_seq = sub_seq.wrapping_add(1);
        }
        let header = datagram_header_id(sub_seq);
        assert_eq!(header, *syncs.last().unwrap());
        for sync in syncs {
            assert!(
                client_packet_id < sync && sync <= header,
                "sync {sync} outside server window ({client_packet_id}, {header}]"
            );
        }
        client_packet_id = header;
    }
}

#[test]
fn battle_message_8_exp_gain_substitutes_hash_marker() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[12..16].copy_from_slice(&420u32.to_le_bytes());
    data[16..20].copy_from_slice(&0u32.to_le_bytes());
    data[20..22].copy_from_slice(&8u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "hello".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), false).expect("decoded");
    assert!(
        line.text.contains("420") && !line.text.contains('#'),
        "expected '#' to be replaced with 420, got: {}",
        line.text
    );
    assert!(line.text.contains("hello"));
}

#[test]
fn battle_message_38_skill_gain_substitutes_skill_and_x() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[8..12].copy_from_slice(&48u32.to_le_bytes());
    data[12..16].copy_from_slice(&3u32.to_le_bytes());
    data[20..22].copy_from_slice(&38u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "hello".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");

    assert!(
        line.text.contains("Fishing") && line.text.contains("rises 0.3 points"),
        "expected '<skill>'→Fishing and 'X'→0.3 (decimal), got: {}",
        line.text
    );
}

#[test]
fn battle_message_53_skill_level_up_renders_x_as_integer() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[8..12].copy_from_slice(&1u32.to_le_bytes());
    data[12..16].copy_from_slice(&12u32.to_le_bytes());
    data[20..22].copy_from_slice(&53u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "hello".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert!(
        line.text.contains("level 12") && !line.text.contains("1.2"),
        "expected integer level, got: {}",
        line.text
    );
}

#[test]
fn battle_message_253_exp_chain_substitutes_two_hashes_in_order() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[12..16].copy_from_slice(&320u32.to_le_bytes());
    data[16..20].copy_from_slice(&5u32.to_le_bytes());
    data[20..22].copy_from_slice(&253u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "hello".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), false).expect("decoded");
    assert!(
        line.text.contains("chain 5!") && line.text.contains("gains 320"),
        "expected 'chain 5!' and 'gains 320', got: {}",
        line.text
    );
    assert!(
        !line.text.contains('#'),
        "stray '#' remained: {}",
        line.text
    );
}

#[test]
fn substitute_battle_x_marker_respects_token_boundary() {
    let s = substitute_battle_placeholders(
        "reaches level X. BoXing.",
        BattleNames {
            cas: "cas",
            tar: "tar",
            cas_articleless: false,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        7,
        53,
        None,
    );
    assert!(s.contains("reaches level 7"), "got: {s}");
    assert!(s.contains("BoXing"), "within-word X must survive, got: {s}");
}

#[test]
fn battle_message_2_magic_damage_resolves_spell_name() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xBEEFu32.to_le_bytes());
    data[8..12].copy_from_slice(&144u32.to_le_bytes());
    data[12..16].copy_from_slice(&0u32.to_le_bytes());
    data[20..22].copy_from_slice(&2u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert!(
        line.text.contains("Daisy")
            && line.text.contains("Mandragora")
            && line.text.contains("Fire")
            && !line.text.contains("<spell>")
            && !line.text.contains("spell #"),
        "expected resolved spell name in: {}",
        line.text
    );
}

#[test]
fn battle_message_565_obtains_gil_override_appends_unit() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[8..12].copy_from_slice(&4u32.to_le_bytes());
    data[12..16].copy_from_slice(&0u32.to_le_bytes());
    data[20..22].copy_from_slice(&565u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Mithy".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert_eq!(line.text, "Mithy obtains 4 gil.", "got: {}", line.text);
}

#[test]
fn battle2_self_ja_uses_ability_line_resolves_from_override() {
    // msg 116 (Boost/Warcry "uses" line) is absent from LSB's msg_basic.h; the
    // FALLBACK_TEMPLATES entry must fill it so a self JA-finish (category 6) still logs.
    let line = build_battle2_line(
        116,
        BattleNames {
            cas: "Nicotine",
            tar: "Nicotine",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        39,
        6,
    )
    .expect("msg 116 must resolve via override");
    assert!(
        line.text.contains("uses") && line.text.contains("Boost"),
        "got: {}",
        line.text
    );
}

/// The whole battle path against a real install: an id the scrape cannot serve
/// ("The <player> uses .." in msg_basic.h) must come out of the client's own
/// basic-message table instead, with the ability named and no elision left.
/// Row-keyed wording is pinned in ffxi-dat tests/mesbasic.rs; this pins the
/// wiring. Self-skips without game files.
#[test]
fn a_job_ability_line_is_composed_from_the_installed_table() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicDat::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let table = MesBasicTables::from_dat(table);
    // Boost is ability 39 (vendor/server/sql/abilities.sql), whose message1 is
    // the elided UsesJobAbility line.
    const BOOST: u32 = 39;
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = BOOST as i64;
    let lines = super::build_battle2_line(
        Some(&table),
        100,
        BattleNames {
            cas: "Daisy",
            tar: "Daisy",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        BOOST,
        JOB_ABILITY_FINISH_CATEGORY,
        numbers,
    );
    assert_eq!(lines.len(), 1, "got: {lines:?}");
    assert_eq!(lines[0].text, "Daisy uses Boost.");
    assert_eq!(lines[0].channel, ChatChannel::Battle);
    assert_eq!(lines[0].sender, "Daisy");
    assert_eq!(
        lines[0]
            .spans
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>(),
        lines[0].text,
        "span text must reconstruct the line"
    );
}

#[test]
fn captured_time_left_message_uses_seconds_and_reference_mode() {
    let Some(root) = test_dat_root() else {
        return;
    };
    let Some(table) = MesBasicDat::open(&root) else {
        return;
    };
    let table = MesBasicTables::from_dat(table);
    let packet = [
        8, 0, 0, 0, 8, 0, 0, 0, 0x4d, 0x0e, 0, 0, 0, 0, 0, 0, 0, 4, 0, 4, 0xca, 0, 0, 0,
    ];
    let lines = super::decode_battle_message(
        &packet,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        true,
        Some(&table),
        8,
        &super::PartyRoster::default(),
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Time left: (1:01:01)");
    assert_eq!(
        lines[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(209)
        }
    );
}

/// A BATTLE_MESSAGE2 body as the server sent the Trust summon: message 711 with
/// the speech table entry index in the first data word.
fn trust_party_packet(speaker_id: u32, index: u32) -> Vec<u8> {
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&speaker_id.to_le_bytes());
    data[4..8].copy_from_slice(&23u32.to_le_bytes());
    data[12..16].copy_from_slice(&index.to_le_bytes());
    data[20..22].copy_from_slice(&711u16.to_le_bytes());
    data
}

/// Message 704 names the objective through the install's objective table and
/// logs on mode 121. Reference frame ro13.png keeps the curly quotes and
/// colours the objective name. Self-skips without game files, or on a client
/// whose objective table is not read.
#[test]
fn a_roe_start_message_names_the_objective_on_mode_121() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    if !ffxi_dat::roe_objective::ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
        eprintln!(
            "skipping: no objective table for client {}",
            root.profile().name()
        );
        return;
    }
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&23u32.to_le_bytes());
    data[4..8].copy_from_slice(&23u32.to_le_bytes());
    data[8..12].copy_from_slice(&1u32.to_le_bytes());
    data[20..22].copy_from_slice(&704u16.to_le_bytes());
    let names = std::collections::HashMap::new();
    let kinds = std::collections::HashMap::new();
    let lines = super::decode_battle_message(
        &data,
        &names,
        &kinds,
        true,
        Some(&tables),
        23,
        &super::PartyRoster::default(),
    );
    assert_eq!(lines.len(), 1, "got: {lines:?}");
    assert_eq!(
        lines[0].text,
        "You have undertaken \u{201C}First Step Forward.\u{201D}"
    );
    assert_eq!(
        lines[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
    assert_eq!(
        lines[0]
            .spans
            .iter()
            .map(|span| (span.text.as_str(), span.kind))
            .collect::<Vec<_>>(),
        vec![
            ("You have undertaken \u{201C}", ChatSpanKind::Text),
            ("First Step Forward", ChatSpanKind::Objective),
            (".\u{201D}", ChatSpanKind::Text),
        ]
    );
}

/// One Records of Eminence BATTLE_MESSAGE2 body: `message` with `record` in
/// the first parameter word.
fn roe_message_lines(tables: &MesBasicTables, message: u16, record: u32) -> Vec<ChatLine> {
    basic_message_lines(tables, message, [record, 0])
}

/// The lines of one BATTLE_MESSAGE body with both parameter words given.
fn basic_message_lines(tables: &MesBasicTables, message: u16, words: [u32; 2]) -> Vec<ChatLine> {
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&23u32.to_le_bytes());
    data[4..8].copy_from_slice(&23u32.to_le_bytes());
    data[8..12].copy_from_slice(&words[0].to_le_bytes());
    data[12..16].copy_from_slice(&words[1].to_le_bytes());
    data[20..22].copy_from_slice(&message.to_le_bytes());
    super::decode_battle_message(
        &data,
        &std::collections::HashMap::new(),
        &std::collections::HashMap::new(),
        true,
        Some(tables),
        23,
        &super::PartyRoster::default(),
    )
}

/// Messages 706, 758 and 759 name key item 1 (the Zeruhn report) from their own
/// parameter, and 782 names row 1974 of the augment text. Self-skips without
/// game files.
#[test]
fn reward_and_condition_messages_print_their_names() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let text = |message, words| -> Vec<String> {
        basic_message_lines(&tables, message, words)
            .into_iter()
            .map(|line| line.text)
            .collect()
    };
    assert_eq!(
        text(706, [1, 0]),
        ["You have obtained the Zeruhn report as a special reward!"]
    );
    assert_eq!(
        text(758, [4112, 1])[1],
        "\u{2192}Obtained key item: Zeruhn report."
    );
    let lines = basic_message_lines(&tables, 759, [0, 1]);
    assert_eq!(lines[0].text, "You already have key item: Zeruhn report.");
    assert!(lines[0]
        .spans
        .iter()
        .any(|span| span.text == "Zeruhn report" && span.kind == ChatSpanKind::KeyItem));
    assert_eq!(
        text(782, [1974, 0]),
        ["The bonus condition for increasing the Craftsmanship has changed to Craft on Darksday!"]
    );
    assert!(text(782, [60000, 0]).is_empty(), "a row past the table");
}

/// Messages 690 (record 1 and timed record 4017), 697 and 698 name the record
/// through the install table and log on mode 127; an unknown record keeps the
/// line without a raw placeholder. Self-skips without game files.
#[test]
fn roe_completion_and_record_lines_name_the_record_on_mode_127() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let lines = roe_message_lines(&tables, 690, 1);
    assert_eq!(lines.len(), 1, "got: {lines:?}");
    assert_eq!(
        lines[0].text,
        "You have completed the following Records of Eminence objective: First Step Forward."
    );
    let lines = roe_message_lines(&tables, 697, 1);
    assert_eq!(lines[0].text, "Records of Eminence: First Step Forward.");
    let lines = roe_message_lines(&tables, 690, 4017);
    assert!(
        lines[0].text.ends_with("objective: Vanquish Undead."),
        "got: {lines:?}"
    );
    let lines = roe_message_lines(&tables, 690, 65000);
    assert_eq!(lines.len(), 1, "an unknown record keeps its line");
    assert!(!lines[0].text.contains('\u{1}'), "got: {lines:?}");
}

/// The speech the trust's own table gives a summon (entry 1) and a farewell
/// (entry 11) prints as "(Name) line" on the trust-speech log mode; an unused
/// slot, or no table, prints nothing rather than the placeholder. Self-skips without game files.
#[test]
fn a_trust_party_message_prints_the_speakers_own_line() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let names: std::collections::HashMap<u32, String> = [
        (100, "Shantotto".to_string()),
        (101, "Kupipi".to_string()),
        (102, "Rock Lizard".to_string()),
    ]
    .into();
    let kinds = std::collections::HashMap::new();
    let decode = |speaker: u32, index: u32, tables: Option<&MesBasicTables>| {
        super::decode_battle_message(
            &trust_party_packet(speaker, index),
            &names,
            &kinds,
            false,
            tables,
            23,
            &super::PartyRoster::default(),
        )
    };

    let summon = decode(100, 1, Some(&tables));
    assert_eq!(summon.len(), 1, "got: {summon:?}");
    assert_eq!(
        summon[0].text,
        "(Shantotto) It's far too late for your foes to make amends, and with me at your side, they'll meet untimely ends!"
    );
    assert_eq!(summon[0].sender, "Shantotto");
    assert_eq!(
        summon[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(210)
        }
    );
    let kupipi = decode(101, 201, Some(&tables));
    assert_eq!(
        kupipi[0].text,
        "(Kupipi) You can entrust e~verything to the meticulous Kupipi!"
    );
    let farewell = decode(100, 11, Some(&tables));
    assert_eq!(farewell.len(), 1, "got: {farewell:?}");
    assert!(farewell[0].text.starts_with("(Shantotto) "));
    assert!(!farewell[0].text.contains("Special lookup"));

    assert!(decode(100, 2, Some(&tables)).is_empty(), "unused slot");
    assert!(decode(100, 1, None).is_empty());
}

/// A two-clause entry is two log lines, not one wrapped one. Unverified lead:
/// does the reference split it so?
/// Self-skips without game files.
#[test]
fn a_two_clause_entry_becomes_two_chat_lines() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicDat::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let table = MesBasicTables::from_dat(table);
    const BOOST: u32 = 39;
    const DAMAGE: u32 = 42;
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = BOOST as i64;
    numbers[MES_PARAM_MAIN_VALUE] = DAMAGE as i64;
    let lines = super::build_battle2_line(
        Some(&table),
        317,
        BattleNames {
            cas: "Daisy",
            tar: "Rock Lizard",
            cas_articleless: true,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        DAMAGE,
        BOOST,
        JOB_ABILITY_FINISH_CATEGORY,
        numbers,
    );
    assert_eq!(lines.len(), 2, "got: {lines:?}");
    assert_eq!(lines[0].text, "Daisy uses Boost.");
    assert_eq!(lines[1].text, "The Rock Lizard takes 42 points of damage.");
}

/// Msg 116 has no msg_basic.h enumerator at all, so without the installed table
/// the line only exists because FALLBACK_TEMPLATES carries it. With one, both
/// clauses come from the client's own wording. Self-skips without game files.
#[test]
fn an_id_the_scrape_does_not_know_still_composes_from_the_install() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicDat::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let table = MesBasicTables::from_dat(table);
    const BOOST: u32 = 39;
    assert!(
        ffxi_vocab::msg_basic::lookup(116).is_none(),
        "the scrape gained an entry for 116; this test no longer proves what it says"
    );
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = BOOST as i64;
    let lines = super::build_battle2_line(
        Some(&table),
        116,
        BattleNames {
            cas: "Daisy",
            tar: "Daisy",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        BOOST,
        JOB_ABILITY_FINISH_CATEGORY,
        numbers,
    );
    assert_eq!(lines.len(), 2, "got: {lines:?}");
    assert_eq!(lines[0].text, "Daisy uses Boost.");
    assert_eq!(lines[1].text, "Daisy's attacks are enhanced.");
}

/// vendor/server/src/map/enums/action/category.h ActionCategory ItemFinish.
const ITEM_FINISH_CATEGORY: u8 = 5;

/// LSB sends an item's finish line as MsgBasic::ItemUse with the item id in the
/// target's param, the packet's value slot (vendor/server/src/map/ai/states/item_state.cpp
/// CItemState::Update); the install's entry reads that slot and names the item
/// through the item DAT's chat-log spelling. Self-skips without game files.
#[test]
fn an_item_use_line_names_the_item_from_the_item_dat() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    // vendor/server/sql/item_basic.sql hatchling_shield.
    const HATCHLING_SHIELD: u32 = 28652;
    // vendor/server/src/map/enums/msg_basic.h MsgBasic ItemUse.
    const ITEM_USE: u16 = 28;
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = HATCHLING_SHIELD as i64;
    numbers[MES_PARAM_MAIN_VALUE] = HATCHLING_SHIELD as i64;
    let lines = super::build_battle2_line(
        Some(&tables),
        ITEM_USE,
        BattleNames {
            cas: "Daisy",
            tar: "Daisy",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        HATCHLING_SHIELD,
        HATCHLING_SHIELD,
        ITEM_FINISH_CATEGORY,
        numbers,
    );
    assert_eq!(lines.len(), 1, "got: {lines:?}");
    assert_eq!(lines[0].text, "Daisy uses a hatchling shield.");
    assert!(
        lines[0]
            .spans
            .iter()
            .any(|s| s.kind == ChatSpanKind::Item && s.text == "hatchling shield"),
        "the item name is its own span: {:?}",
        lines[0].spans
    );
}

/// vendor/server/src/map/enums/action/category.h ActionCategory AbilityFinish.
const JOB_ABILITY_FINISH_CATEGORY: u8 = 6;

#[test]
fn fallback_templates_only_shadow_msg_basic_deliberately() {
    for &(id, template) in FALLBACK_TEMPLATES {
        match ffxi_vocab::msg_basic::lookup(id) {
            None => assert!(
                !DELIBERATE_SHADOWS.contains(&id),
                "id {id} is listed as a deliberate shadow but the scrape has no entry to shadow"
            ),
            Some(scraped) => {
                assert_ne!(
                    template, scraped,
                    "id {id} silently shadows an identical scraped msg_basic value"
                );
                assert!(
                    DELIBERATE_SHADOWS.contains(&id),
                    "id {id} overrides scraped msg_basic {scraped:?} without a DELIBERATE_SHADOWS listing"
                );
            }
        }
    }
}

#[test]
fn battle_rejection_ids_route_to_the_main_log() {
    for &id in BATTLE_REJECTION_IDS {
        assert_eq!(
            battle_line_channel(id),
            ChatChannel::System,
            "id {id} must reach the main log"
        );
    }
}

#[test]
fn battle_result_and_state_ids_stay_on_the_battle_tab() {
    for id in [1u16, 2, 3, 6, 8, 9, 15, 38, 53, 97, 203, 253] {
        assert_eq!(
            battle_line_channel(id),
            ChatChannel::Battle,
            "id {id} must stay on the Battle tab"
        );
    }
}

/// A rejection id with no msg_basic template would be dropped by
/// template_for_id, hiding the refusal again; fail the build on scrape drift.
#[test]
fn battle_rejection_ids_all_resolve_in_the_scrape() {
    for &id in BATTLE_REJECTION_IDS {
        assert!(
            ffxi_vocab::msg_basic::lookup(id).is_some(),
            "id {id} has no msg_basic template"
        );
    }
}

#[test]
fn battle_message_5_unable_to_see_routes_to_the_main_log() {
    use std::collections::HashMap;

    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
    data[4..8].copy_from_slice(&0x2222_2222u32.to_le_bytes());
    data[20..22].copy_from_slice(&5u16.to_le_bytes());

    let mut cache = HashMap::new();
    cache.insert(0x1111_1111u32, "Sylvie".to_string());
    cache.insert(0x2222_2222u32, "Mandy".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert_eq!(line.channel, ChatChannel::System);
    assert!(line.text.contains("Mandy"), "got: {}", line.text);
}

#[test]
fn battle_message_4_out_of_range_routes_to_the_main_log() {
    use std::collections::HashMap;

    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
    data[4..8].copy_from_slice(&0x2222_2222u32.to_le_bytes());
    data[20..22].copy_from_slice(&4u16.to_le_bytes());

    let mut cache = HashMap::new();
    cache.insert(0x1111_1111u32, "Sylvie".to_string());
    cache.insert(0x2222_2222u32, "Mandy".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert_eq!(line.channel, ChatChannel::System);
    assert!(line.text.contains("Mandy"), "got: {}", line.text);
}

#[test]
fn substitute_status_placeholder_resolves_effect_name() {
    let s = substitute_battle_placeholders(
        "gains the effect of <status>.",
        BattleNames {
            cas: "cas",
            tar: "tar",
            cas_articleless: false,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        40,
        0,
        186,
        None,
    );
    assert!(
        s.contains("Protect") && !s.contains("<status>") && !s.contains("status #"),
        "expected resolved status name in: {s}"
    );
}

#[test]
fn battle_message_43_readies_weaponskill_substitutes_entity() {
    use std::collections::HashMap;
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&0xCAFEu32.to_le_bytes());
    data[4..8].copy_from_slice(&0u32.to_le_bytes());
    data[8..12].copy_from_slice(&1u32.to_le_bytes());
    data[12..16].copy_from_slice(&0u32.to_le_bytes());
    data[20..22].copy_from_slice(&43u16.to_le_bytes());
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert!(
        line.text.contains("Daisy readies Combo") && !line.text.contains("<entity>"),
        "expected '<entity>' → Daisy and skill 1 → the weapon skill Combo, got: {}",
        line.text
    );
}

/// The modifier field of a 0x028 result prints its words before that result,
/// once for each result. Self-skips without game files.
#[test]
fn battle2_result_words_print_before_their_own_result() {
    let Some(tables) = test_dat_root().and_then(|root| MesBasicTables::open(&root)) else {
        eprintln!("skipping: no basic-message table");
        return;
    };
    const CASTER: u32 = 7;
    const TARGET: u32 = 8;
    const STONE: u64 = 159;
    const CASTS_FOR_DAMAGE: u64 = 2;
    const RESIST: u64 = 0b10;
    let mut w = BattleBitWriter::new(8);
    w.write(u64::from(CASTER), 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(u64::from(ffxi_vocab::magic::CATEGORY_MAGIC_FINISH), 4);
    w.write(STONE, 32);
    w.write(0, 32);
    w.write(u64::from(TARGET), 32);
    w.write(2, 4);
    for modifier in [RESIST, 0] {
        w.write(0, 3 + 2 + 12 + 5 + 5);
        w.write(9, 17);
        w.write(CASTS_FOR_DAMAGE, 10);
        w.write(modifier, 31);
        w.write(0, 1);
        w.write(0, 1);
    }
    let names = std::collections::HashMap::from([
        (CASTER, "Daisy".to_string()),
        (TARGET, "Oldman".to_string()),
    ]);
    let kinds = std::collections::HashMap::from(
        [CASTER, TARGET].map(|id| (id, CachedEntityKind::from(EntityKind::Pc))),
    );
    let lines = super::decode_battle2_action(
        &w.into_bytes(),
        &names,
        &kinds,
        Some(&tables),
        0,
        &super::PartyRoster::default(),
    );
    let results: Vec<&str> = lines
        .iter()
        .map(|line| line.text.as_str())
        .filter(|text| text.contains("9 points"))
        .collect();
    assert_eq!(
        results,
        [
            "Resist! Oldman takes 9 points of damage.",
            "Oldman takes 9 points of damage."
        ]
    );
}

/// Monster TP move names come from the install's ROM/27/80.DAT entry
/// `skill id - 256`, keyed by the action packet's skill id. Self-skips
/// without game files.
#[test]
fn battle2_mob_tp_move_names_come_from_the_install_table() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let names = BattleNames {
        cas: "Goobbue Farmer",
        tar: "Oldman",
        cas_articleless: false,
        tar_articleless: true,
        cas_female: false,
        tar_female: false,
        cas_plural: false,
        tar_plural: false,
    };
    // MobSkillFinish (11) carries the skill id in cmd_arg and the damage in
    // param, so a Goobbue's Uppercut (mob skill 584) for 160 damage must not
    // log "skill #160".
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = 584;
    numbers[MES_PARAM_MAIN_VALUE] = 160;
    let lines = super::build_battle2_line(Some(&tables), 185, names, 160, 584, 11, numbers);
    let text: String = lines.iter().map(|l| l.text.as_str()).collect();
    assert!(
        text.contains("uses Uppercut") && text.contains("160 points"),
        "got: {lines:?}"
    );
    // Whirl Claws is mob skill 259 (entry 3).
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = 259;
    let lines = super::build_battle2_line(Some(&tables), 185, names, 0, 259, 11, numbers);
    assert!(
        lines.iter().any(|l| l.text.contains("uses Whirl Claws")),
        "got: {lines:?}"
    );
    // SkillStart (7) puts the skill id in param instead (mobskill_state.cpp
    // CState). Jug pet skill 3840 is "Foot Kick" at entry 3584, not LSB's
    // foot_kick_jugpet.
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_MAIN_VALUE] = 3840;
    let lines = super::build_battle2_line(Some(&tables), 43, names, 3840, 0, 7, numbers);
    assert!(
        lines.iter().any(|l| l.text.contains("readies Foot Kick")),
        "got: {lines:?}"
    );
    assert!(
        lines.iter().all(|l| !l.text.contains("Jugpet")),
        "got: {lines:?}"
    );
}

#[test]
fn battle2_mob_tp_move_without_an_install_does_not_print_a_server_name() {
    // Without the install table no game name exists; the server identifier
    // "Foot Kick Jugpet" must not stand in for it.
    let line = build_battle2_line(
        43,
        BattleNames {
            cas: "HareFamiliar",
            tar: "Forest Hare",
            cas_articleless: false,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        3840,
        0,
        7,
    )
    .expect("msg 43 must resolve");
    assert!(
        line.text.contains("readies skill #3840"),
        "got: {}",
        line.text
    );
    assert!(!line.text.contains("Jugpet"), "got: {}", line.text);
}

#[test]
fn battle2_mob_magic_start_says_starts_casting() {
    // MagicStart (8) carries msg 327 with the spell id in param
    // (vendor/server/src/map/ai/states/magic_state.cpp CMagicState::init).
    let line = build_battle2_line(
        327,
        BattleNames {
            cas: "Goblin Tinkerer",
            tar: "Oldman",
            cas_articleless: false,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        4,
        0,
        8,
    )
    .expect("msg 327 must resolve");
    assert!(
        line.text.contains("starts casting Cure"),
        "got: {}",
        line.text
    );
}

#[test]
fn battle2_plain_job_ability_names_the_ability() {
    // Sneak Attack (abilityId 44) has abilities.sql message1 = 0, so LSB falls back to
    // msg 100 — whose LSB comment is "The <player> uses .." and needs the override.
    let line = build_battle2_line(
        100,
        BattleNames {
            cas: "Oldman",
            tar: "Oldman",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        44,
        6,
    )
    .expect("msg 100 must resolve via override");
    assert_eq!(line.text, "Oldman uses Sneak Attack.", "got: {}", line.text);
}

#[test]
fn battle2_ability_start_readies_names_the_ability() {
    // msg 326 rides AbilityStart (10), where param is an ability id, not a weapon skill.
    let line = build_battle2_line(
        326,
        BattleNames {
            cas: "Oldman",
            tar: "Goobbue Farmer",
            cas_articleless: true,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        52,
        0,
        10,
    )
    .expect("msg 326 must resolve");
    assert!(line.text.contains("readies Charm"), "got: {}", line.text);
}

struct BattleBitWriter {
    data: Vec<u8>,
    pos: usize,
}

impl BattleBitWriter {
    fn new(start_bit: usize) -> Self {
        Self {
            data: vec![0u8; 1024],
            pos: start_bit,
        }
    }
    fn write(&mut self, value: u64, bits: u32) {
        let byte_offset = self.pos / 8;
        let bit_in_byte = self.pos % 8;
        let total_bits = bits as usize + bit_in_byte;
        let mask = if bits == 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        let shifted = (value & mask) << bit_in_byte;
        let cover = total_bits.div_ceil(8);
        const BYTE_MASK: u64 = 0xFF;
        for i in 0..cover {
            self.data[byte_offset + i] |= ((shifted >> (i * 8)) & BYTE_MASK) as u8;
        }
        self.pos += bits as usize;
    }
    fn into_bytes(self) -> Vec<u8> {
        let used = self.pos.div_ceil(8);
        self.data[..used].to_vec()
    }
}

// vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — an off-by-one-field read here
// silently hands the recast timer ("Action info") back as an entity id.
#[test]
fn battle2_header_reports_primary_target() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(8, 4);
    w.write(220, 32);
    w.write(0xFFFF, 32);
    w.write(0xBEEFu64, 32);
    w.write(0, 4);
    // The reader widens a 32-bit read to a 64-bit fetch, so the tail needs slack; a real
    // packet always carries the target's result blocks here.
    w.write(0, 32);
    w.write(0, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.actor_id, 0xCAFE);
    assert_eq!(h.action_kind, 8);
    assert_eq!(h.action_id, 220);
    assert_eq!(h.primary_target_id, Some(0xBEEF));

    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(0, 6);
    w.write(0, 4);
    w.write(8, 4);
    w.write(220, 32);
    w.write(0xFFFF, 32);
    w.write(0, 32);
    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.primary_target_id, None);
}

// vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack — resolution(3), kind(2),
// animation(12) open every result block. A basic attack never sets `action.actionid`
// (vendor/server/src/map/entities/battle_entity.cpp CBattleEntity::OnAttack), so these bits are the ONLY
// per-swing data: an off-by-one here picks the wrong swing routine and the wrong hit
// reaction, i.e. the wrong sound or none.
const BATTLE2_PARRIED_LEFT_ATTACK: ffxi_proto::melee::MeleeResult =
    ffxi_proto::melee::MeleeResult {
        resolution: ffxi_proto::melee::ActionResolution::Parry,
        animation: ffxi_proto::melee::AttackAnimation::LeftAttack,
        info: ffxi_proto::melee::ActionInfo::NONE,
        hit_distortion: ffxi_proto::melee::HitDistortion::None,
        knockback: ffxi_proto::melee::KnockbackLevel::None,
    };

fn battle2_single_result_body() -> Vec<u8> {
    let (resolution, animation, _info, _hit_distortion, _knockback) =
        BATTLE2_PARRIED_LEFT_ATTACK.to_wire();
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(ffxi_proto::melee::CATEGORY_BASIC_ATTACK as u64, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    w.write(u64::from(resolution), 3);
    w.write(0, 2);
    w.write(u64::from(animation), 12);
    w.write(0, 32);
    w.write(0, 32);
    w.into_bytes()
}

/// Three targets carry their first result: a hit with two results, a resist with an add-effect
/// block, and one without a result. One target carries each result of a finish.
#[test]
fn battle2_targets_carry_one_entry_per_target_or_per_result() {
    const ACTOR: u32 = 0xCAFE;
    fn write_result(w: &mut BattleBitWriter, resolution: u64, value: u64, added_effect: bool) {
        let (kind, animation, info, hit_distortion, knockback) = (0, 987, 4, 2, 1);
        for (field, bits) in [
            (resolution, 3),
            (kind, 2),
            (animation, 12),
            (info, 5),
            (hit_distortion, 2),
            (knockback, 3),
            (value, 17),
            (0, 10),
            (0, 31),
        ] {
            w.write(field, bits);
        }
        w.write(u64::from(added_effect), 1);
        if added_effect {
            for bits in [6, 4, 17, 10] {
                w.write(1, bits);
            }
        }
        w.write(0, 1);
    }
    use ffxi_proto::melee::{CATEGORY_BASIC_ATTACK, CATEGORY_SKILL_FINISH};
    let action = |category: u8, targets: &[(u32, &[(u64, u64, bool)])]| {
        let mut w = BattleBitWriter::new(8);
        w.write(u64::from(ACTOR), 32);
        w.write(targets.len() as u64, 6);
        for (field, bits) in [(0, 4), (u64::from(category), 4), (0, 32), (0, 32)] {
            w.write(field, bits);
        }
        for (target, results) in targets {
            w.write(u64::from(*target), 32);
            w.write(results.len() as u64, 4);
            for (resolution, value, added_effect) in *results {
                write_result(&mut w, *resolution, *value, *added_effect);
            }
        }
        w.into_bytes()
    };
    let body = |targets: &[(u32, &[(u64, u64, bool)])]| action(CATEGORY_SKILL_FINISH, targets);
    let hit: (u32, &[_]) = (1, &[(0, 100, false), (1, 7, false)]);
    let first_of = |target_id, resolution, value| kuluu_snapshot::ActionTargetResult {
        target_id,
        resolution,
        info: 4,
        hit_distortion: 2,
        value,
    };
    let (actor_id, targets) =
        decode_battle2_targets(&body(&[hit, (2, &[(1, 50, true)]), (3, &[])])).unwrap();
    assert_eq!(actor_id, ACTOR);
    assert_eq!(
        targets,
        [
            first_of(1, 0, 100),
            first_of(2, 1, 50),
            kuluu_snapshot::ActionTargetResult {
                target_id: 3,
                ..Default::default()
            },
        ]
    );
    let sent = crate::wire_translate::event_to_viewer_event(AgentEvent::ActionTargets {
        actor_id,
        targets: targets.clone(),
    });
    assert!(matches!(
        sent,
        Some(kuluu_snapshot::ViewerEvent::ActionTargets { actor_id: ACTOR, targets: sent })
            if sent == targets
    ));
    let one_hit: (u32, &[_]) = (1, &[(0, 100, false)]);
    assert_eq!(decode_battle2_targets(&body(&[one_hit])), None);
    assert_eq!(
        decode_battle2_targets(&body(&[hit])),
        Some((ACTOR, vec![first_of(1, 0, 100), first_of(1, 1, 7)]))
    );
    let swings = action(CATEGORY_BASIC_ATTACK, &[hit]);
    assert_eq!(decode_battle2_targets(&swings), None);
    let on_second_only = body(&[one_hit, (2, &[(0, 50, true)])]);
    assert!(decode_battle2_additional_effect(&on_second_only).is_none());
    let ids: Vec<u32> = (1..=18).collect();
    let (_, all) = decode_battle2_targets(&battle2_body(ACTOR, &ids)).unwrap();
    assert!(all.iter().map(|t| t.target_id).eq(ids.iter().copied()));
    let (_, walked) = battle2_actor_and_targets(&battle2_body(ACTOR, &ids)).unwrap();
    assert_eq!(walked, ids);
    let struck: Vec<_> = ids.iter().map(|id| (*id, one_hit.1)).collect();
    let (_, knocked) = decode_battle2_knockbacks(&body(&struck)).unwrap();
    assert!(
        knocked.iter().map(|hit| hit.target_id).eq(ids),
        "18 targets"
    );
}

#[test]
fn battle2_basic_attack_reports_resolution_and_swing_animation() {
    let h = decode_battle2_header(&battle2_single_result_body()).unwrap();
    assert_eq!(h.action_kind, ffxi_proto::melee::CATEGORY_BASIC_ATTACK);
    assert_eq!(h.action_id, 0, "a basic attack carries no cmd_arg");
    assert_eq!(h.primary_target_id, Some(0xBEEF));
    assert_eq!(h.first_result, Some(BATTLE2_PARRIED_LEFT_ATTACK));
}

// The outcome bits after animation(12): info(5), hitDistortion(2), knockback(3) in LSB write
// order (vendor/server/src/map/packets/s2c/0x028_battle2.cpp). A hand-packed critical left-attack
// with level-2 knockback must come back split, not lumped into one 5-bit "scale".
#[test]
fn battle2_result_outcome_bits_roundtrip() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(ffxi_proto::melee::CATEGORY_BASIC_ATTACK as u64, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    // Bit layout per vendor/server/src/map/packets/s2c/0x028_battle2.cpp:
    w.write(0, 3); // resolution: Hit
    w.write(1, 2); // kind
    w.write(1, 12); // animation: LeftAttack
    w.write(2, 5); // info: CriticalHit
    w.write(3, 2); // hitDistortion: Heavy
    w.write(2, 3); // knockback: level 2
    w.write(0, 17); // param
    w.write(67, 10); // messageID: AttackCrit
    w.write(0, 31); // modifier
    w.write(0, 1); // no proc block
    w.write(0, 1); // no reaction block

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    let outcome = h
        .first_outcome
        .expect("a result block decodes its outcome bits");
    assert_eq!(outcome.to_wire(), (2, 3, 2), "CriticalHit, Heavy, level 2");
    assert!(outcome.is_critical());
    let r = h.first_result.expect("a basic-attack result decodes");
    assert_eq!(r.resolution, ffxi_proto::melee::ActionResolution::Hit);
    assert_eq!(r.animation, ffxi_proto::melee::AttackAnimation::LeftAttack);
}

// A non-basic-attack category whose result block happens to carry low resolution/animation
// bits (e.g. a spell's animation id 1) must not decode as a melee swing — the gate is the
// category, not the bit ranges.
#[test]
fn battle2_non_basic_category_reports_no_melee_result() {
    let (resolution, animation, _info, _hit_distortion, _knockback) =
        BATTLE2_PARRIED_LEFT_ATTACK.to_wire();
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(4, 4);
    w.write(220, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    w.write(u64::from(resolution), 3);
    w.write(0, 2);
    w.write(u64::from(animation), 12);
    w.write(0, 32);
    w.write(0, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.action_kind, 4);
    assert_eq!(h.primary_target_id, Some(0xBEEF));
    assert_eq!(h.first_result, None);
    assert_eq!(
        h.first_outcome,
        Some(ffxi_proto::melee::ResultOutcome {
            info: ffxi_proto::melee::ActionInfo::NONE.bits(),
            hit_distortion: ffxi_proto::melee::HitDistortion::None.to_wire(),
            knockback: ffxi_proto::melee::KnockbackLevel::None.to_wire(),
        }),
        "the outcome is read for every category even though the swing pair is gated off",
    );
}

// The same 12 bits, uninterpreted, key the caster's effect DAT for every non-attack
// category. Sneak Attack rides AbilityFinish (6) as cmd_arg 44 / animation 17, and it is
// 17 the renderer needs: 0x113C+44 is an unrelated ability's routine.
#[test]
fn battle2_header_reports_the_raw_animation_index() {
    const SNEAK_ATTACK_ABILITY_ID: u64 = 44;
    const SNEAK_ATTACK_ANIMATION: u64 = 17;

    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(6, 4);
    w.write(SNEAK_ATTACK_ABILITY_ID, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(SNEAK_ATTACK_ANIMATION, 12);
    w.write(0, 32);
    w.write(0, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.action_id, SNEAK_ATTACK_ABILITY_ID as u32);
    assert_eq!(h.animation, Some(SNEAK_ATTACK_ANIMATION as u16));
    assert_eq!(h.first_result, None, "category 6 is not a melee swing");
}

#[test]
fn battle2_animation_is_absent_without_a_result() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(6, 4);
    w.write(44, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(0, 4);
    w.write(0, 32);
    w.write(0, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.animation, None);
}

// A target that carries no result blocks must not read the packet tail as a resolution:
// resolution 0 is `Hit` and animation 0 is `RightAttack`, so a fabricated pair arms the
// victim's flinch + impact SE for a swing that may have missed.
#[test]
fn battle2_target_without_results_reports_no_resolution() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(ffxi_proto::melee::CATEGORY_BASIC_ATTACK as u64, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(0, 4);
    w.write(0xFFFF_FFFFu64, 32);
    w.write(0xFFFF_FFFFu64, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.first_result, None);
}

#[test]
fn battle2_body_without_target_block_reports_no_resolution() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(0, 6);
    w.write(0, 4);
    w.write(ffxi_proto::melee::CATEGORY_BASIC_ATTACK as u64, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0, 32);

    let h = decode_battle2_header(&w.into_bytes()).unwrap();
    assert_eq!(h.primary_target_id, None);
    assert_eq!(h.first_result, None);
}

#[test]
fn battle2_truncated_result_block_reports_no_resolution() {
    let full = battle2_single_result_body();
    let mut saw_target_without_result = false;
    for len in 0..full.len() {
        let Some(h) = decode_battle2_header(&full[..len]) else {
            continue;
        };
        assert!(
            h.first_result.is_none() || h.first_result == Some(BATTLE2_PARRIED_LEFT_ATTACK),
            "prefix of {len} bytes fabricated {:?}",
            h.first_result
        );
        saw_target_without_result |= h.primary_target_id.is_some() && h.first_result.is_none();
    }
    assert!(
        saw_target_without_result,
        "no prefix ran out of bits inside the result block"
    );
}

#[test]
fn battle2_single_hit_emits_damage_line() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(0, 4);
    w.write(0, 32);
    w.write(0, 32);

    w.write(0xBEEFu64, 32);
    w.write(1, 4);

    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(42, 17);
    w.write(1, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);

    let data = w.into_bytes();
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());

    let lines = decode_battle2_action(&data, &cache, &HashMap::new());
    assert_eq!(lines.len(), 1, "expected one line, got: {:?}", lines);
    let l = &lines[0];
    assert_eq!(l.channel, ChatChannel::Battle);
    assert!(
        l.text.contains("Daisy") && l.text.contains("Mandragora") && l.text.contains("42"),
        "expected damage line, got: {}",
        l.text
    );
}

#[test]
fn battle2_magic_damage_substitutes_spell_from_cmd_arg() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(4, 4);
    w.write(144, 32);
    w.write(0, 32);
    w.write(0xBEEF, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(87, 17);
    w.write(2, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);

    let data = w.into_bytes();
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());

    let lines = decode_battle2_action(&data, &cache, &HashMap::new());
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    assert!(
        l.text.contains("Daisy") && l.text.contains("Fire") && l.text.contains("87"),
        "expected casts/Fire/87 in: {}",
        l.text
    );
}

/// A finish packet with one magic-damage result on each of `targets`, or a start packet with
/// msg 327 when `category` is 8.
fn battle2_results_body(category: u8, message: u16, targets: &[u32]) -> Vec<u8> {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(targets.len() as u64, 6);
    w.write(0, 4);
    w.write(u64::from(category), 4);
    w.write(144, 32);
    w.write(0, 32);
    for &target in targets {
        w.write(u64::from(target), 32);
        w.write(1, 4);
        w.write(0, 3);
        w.write(0, 2);
        w.write(0, 12);
        w.write(0, 5);
        w.write(0, 5);
        w.write(87, 17);
        w.write(u64::from(message), 10);
        w.write(0, 31);
        w.write(0, 1);
        w.write(0, 1);
    }
    w.into_bytes()
}

// The viewer holds a finish packet's lines until the caster's routine reaches each result,
// so every finish line names its packet and result; a start line prints on arrival.
#[test]
fn battle2_finish_lines_carry_their_action_and_result_index() {
    use std::collections::HashMap;
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());
    cache.insert(0xBEEEu32, "Hare".to_string());

    let lines = decode_battle2_action(
        &battle2_results_body(4, 2, &[0xBEEF, 0xBEEE]),
        &cache,
        &HashMap::new(),
    );
    let tags: Vec<_> = lines.iter().map(|l| l.result.unwrap()).collect();
    assert_eq!(tags.len(), 2, "{lines:?}");
    assert_eq!(
        tags.iter()
            .map(|t| (t.actor_id, t.target_id, t.action_kind, t.index))
            .collect::<Vec<_>>(),
        vec![(0xCAFE, 0xBEEF, 4, 0), (0xCAFE, 0xBEEE, 4, 1)]
    );
    assert_eq!(tags[0].action, tags[1].action);

    let again = decode_battle2_action(
        &battle2_results_body(4, 2, &[0xBEEF]),
        &cache,
        &HashMap::new(),
    );
    assert_ne!(again[0].result.unwrap().action, tags[0].action);

    let start = decode_battle2_action(
        &battle2_results_body(8, 327, &[0xBEEF]),
        &cache,
        &HashMap::new(),
    );
    assert!(!start.is_empty());
    assert!(start.iter().all(|l| l.result.is_none()), "{start:?}");

    // Every action result carries its packet, message, actors and slot.
    let meta = |line: &ChatLine| line.battle.expect("battle meta");
    assert_eq!(
        meta(&lines[0]),
        kuluu_snapshot::BattleResultMeta {
            packet: kuluu_snapshot::BattlePacketKind::Action,
            message_id: 2,
            source_id: 0xCAFE,
            target_id: 0xBEEF,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        }
    );
    assert_eq!(meta(&lines[1]).target_id, 0xBEEE);
    assert_eq!(
        meta(&start[0]),
        kuluu_snapshot::BattleResultMeta {
            packet: kuluu_snapshot::BattlePacketKind::Action,
            message_id: 327,
            source_id: 0xCAFE,
            target_id: 0xBEEF,
            slot: kuluu_snapshot::BattleResultSlot::Main,
        }
    );
}

#[test]
fn battle2_additional_effect_and_reaction_lines_carry_their_slots() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(4, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEF, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(42, 17);
    w.write(1, 10);
    w.write(0, 31);
    // Additional-effect block: message 185.
    w.write(1, 1);
    w.write(0, 6);
    w.write(0, 4);
    w.write(9, 17);
    w.write(185, 10);
    // Reaction block: message 67.
    w.write(1, 1);
    w.write(0, 6);
    w.write(0, 4);
    w.write(5, 14);
    w.write(67, 10);

    let data = w.into_bytes();
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());
    let lines = decode_battle2_action(&data, &cache, &HashMap::new());
    assert_eq!(lines.len(), 3, "{lines:?}");
    let slots: Vec<_> = lines
        .iter()
        .map(|l| {
            let meta = l.battle.expect("battle meta");
            assert_eq!(meta.packet, kuluu_snapshot::BattlePacketKind::Action);
            assert_eq!((meta.source_id, meta.target_id), (0xCAFE, 0xBEEF));
            (meta.message_id, meta.slot)
        })
        .collect();
    assert_eq!(
        slots,
        vec![
            (1, kuluu_snapshot::BattleResultSlot::Main),
            (185, kuluu_snapshot::BattleResultSlot::AdditionalEffect),
            (67, kuluu_snapshot::BattleResultSlot::Reaction),
        ]
    );
}

#[test]
fn battle2_starts_casting_resolves_spell_from_param() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(8, 4);
    w.write(0x68776163, 32);
    w.write(0, 32);
    w.write(0xBEEF, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(144, 17);
    w.write(327, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);

    let data = w.into_bytes();
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());

    let lines = decode_battle2_action(&data, &cache, &HashMap::new());
    assert_eq!(lines.len(), 1);
    let l = &lines[0];
    assert!(
        l.text.contains("Daisy") && l.text.contains("Fire") && !l.text.contains("spell #"),
        "expected resolved 'Fire' (not a raw spell # fallback) in: {}",
        l.text
    );
}

#[test]
fn battle2_drops_results_with_zero_message_id() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(0, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEF, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(0, 17);
    w.write(0, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);
    let data = w.into_bytes();
    let lines = decode_battle2_action(&data, &HashMap::new(), &HashMap::new());
    assert!(lines.is_empty(), "expected drop, got: {:?}", lines);
}

#[test]
fn battle2_bitwriter_matches_lsb_pack_byte_layout() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    let bytes = w.into_bytes();
    assert_eq!(bytes[0], 0x00, "workSize slot reserved at byte 0");
    assert_eq!(
        &bytes[1..5],
        &[0xFE, 0xCA, 0x00, 0x00],
        "actor_id LE-packed at byte 1..5 — if this fails, BitWriter \
             no longer matches LSB packBitsBE; do NOT flip BitReader to \
             compensate"
    );
}

#[test]
fn battle2_decoder_pins_worksize_prefix_convention() {
    use std::collections::HashMap;
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFE, 32);
    w.write(1, 6);
    w.write(0, 4);
    w.write(0, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEF, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 5);
    w.write(42, 17);
    w.write(1, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);

    let mut data = w.into_bytes();

    let bitstream_bits = data.len() * 8 - 8;
    data[0] = bitstream_bits.div_ceil(8) as u8;

    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    cache.insert(0xBEEFu32, "Mandragora".to_string());

    let lines = decode_battle2_action(&data, &cache, &HashMap::new());
    assert_eq!(
        lines.len(),
        1,
        "wire-shape regression: expected 1 line from a body with 1-byte workSize prefix, got: {:?}",
        lines
    );
    let l = &lines[0];
    assert!(
            l.text.contains("Daisy") && l.text.contains("Mandragora") && l.text.contains("42"),
            "decoded line lost actor/target/damage — check that start-bit 8 is preserved at session.rs:decode_battle2_action; got: {}",
            l.text
        );
}

#[test]
fn battle_message_unknown_id_returns_none() {
    let mut data = vec![0u8; 24];
    data[20..22].copy_from_slice(&0xFFFFu16.to_le_bytes());
    let empty = std::collections::HashMap::new();
    let empty_kinds = std::collections::HashMap::new();
    assert!(decode_battle_message(&data, &empty, &empty_kinds, true).is_none());
}

fn check_message(message_num: u16, data1: u32, data2: u32, cas: u32, tar: u32) -> Vec<u8> {
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&cas.to_le_bytes());
    data[4..8].copy_from_slice(&tar.to_le_bytes());
    data[8..12].copy_from_slice(&data1.to_le_bytes());
    data[12..16].copy_from_slice(&data2.to_le_bytes());
    data[20..22].copy_from_slice(&message_num.to_le_bytes());
    data
}

#[test]
fn check_mob_even_even_renders_difficulty_and_level() {
    use std::collections::HashMap;
    let data = check_message(174, 53, 64 + 4, 1, 2);
    let mut cache = HashMap::new();
    cache.insert(1u32, "Daisy".to_string());
    cache.insert(2u32, "Goblin".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert_eq!(line.sender, "Daisy");
    assert!(
        line.text.contains("Goblin")
            && line.text.contains("Lv. 53")
            && line.text.contains("Even Match"),
        "missing core check fields: {}",
        line.text
    );
    assert!(
        !line.text.to_ascii_lowercase().contains("defense")
            && !line.text.to_ascii_lowercase().contains("evasion"),
        "even/even should suppress def/eva phrase: {}",
        line.text
    );
}

#[test]
fn check_mob_decomposes_def_and_eva_offsets() {
    use std::collections::HashMap;
    let cache: HashMap<u32, String> = [(2u32, "Mob".to_string())].into_iter().collect();
    let cases: &[(u16, Option<&str>, Option<&str>)] = &[
        (170, Some("high defense"), Some("high evasion")),
        (171, None, Some("high evasion")),
        (172, Some("low defense"), Some("high evasion")),
        (173, Some("high defense"), None),
        (174, None, None),
        (175, Some("low defense"), None),
        (176, Some("high defense"), Some("low evasion")),
        (177, None, Some("low evasion")),
        (178, Some("low defense"), Some("low evasion")),
    ];
    for &(msg, def_phrase, eva_phrase) in cases {
        let data = check_message(msg, 25, 64 + 3, 1, 2);
        let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
        for (label, phrase) in [("def", def_phrase), ("eva", eva_phrase)] {
            if let Some(p) = phrase {
                assert!(
                    line.text.contains(p),
                    "msg {msg} missing {label} phrase {p:?}: {}",
                    line.text
                );
            } else {
                let unwanted = match label {
                    "def" => "defense",
                    _ => "evasion",
                };
                assert!(
                    !line.text.to_ascii_lowercase().contains(unwanted),
                    "msg {msg} should not mention {unwanted}: {}",
                    line.text
                );
            }
        }
    }
}

#[test]
fn check_mob_renders_all_difficulty_tiers() {
    use std::collections::HashMap;
    let cache: HashMap<u32, String> = [(2u32, "Mob".to_string())].into_iter().collect();
    let tiers = [
        (0u32, "Too Weak"),
        (1, "Incredibly Easy Prey"),
        (2, "Easy Prey"),
        (3, "Decent Challenge"),
        (4, "Even Match"),
        (5, "Tough"),
        (6, "Very Tough"),
        (7, "Incredibly Tough"),
    ];
    for (tier, expected) in tiers {
        let data = check_message(174, 50, 64 + tier, 1, 2);
        let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
        assert!(
            line.text.contains(expected),
            "tier {tier} expected {expected:?}: {}",
            line.text
        );
    }
}

#[test]
fn checkparam_renders_acc_att_pairs() {
    use std::collections::HashMap;
    let cache: HashMap<u32, String> = [(1u32, "Daisy".to_string())].into_iter().collect();
    for (msg, label) in [
        (712u16, "Main weapon"),
        (713, "Auxiliary weapon"),
        (714, "Ranged weapon"),
        (715, "Evasion"),
    ] {
        let data = check_message(msg, 321, 654, 1, 1);
        let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
        assert!(
            line.text.contains("321") && line.text.contains("654"),
            "msg {msg}: missing numeric pair in {}",
            line.text
        );
        assert!(
            line.text.contains(label),
            "msg {msg}: missing label {label:?} in {}",
            line.text
        );
    }
}

#[test]
fn checkparam_aux_and_ranged_handle_unequipped_slot() {
    use std::collections::HashMap;
    let cache: HashMap<u32, String> = [(1u32, "Daisy".to_string())].into_iter().collect();
    for msg in [713u16, 714] {
        let data = check_message(msg, 0, 0, 1, 1);
        let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
        assert!(
            line.text.to_ascii_lowercase().contains("none equipped"),
            "msg {msg} with (0,0) should read \"none equipped\", got: {}",
            line.text
        );
    }
}

/// /check lines come from the install's basic-message table: two lines, the
/// difficulty phrase read from the skill-name table, and no level. Self-skips
/// without game files.
#[test]
fn check_lines_are_composed_from_the_installed_tables() {
    use std::collections::HashMap;
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    const HARE: u32 = 0x0106_4002;
    let names: HashMap<u32, String> =
        [(1u32, "Me".to_string()), (HARE, "Forest Hare".to_string())].into();
    let kinds = HashMap::new();
    let decode = |message: u16, data1: u32, data2: u32| -> Vec<String> {
        super::decode_battle_message(
            &check_message(message, data1, data2, 1, HARE),
            &names,
            &kinds,
            true,
            Some(&tables),
            1,
            &super::PartyRoster::default(),
        )
        .into_iter()
        .map(|l| {
            assert_eq!(
                l.channel,
                ChatChannel::GameMessage {
                    log_mode: Some(191)
                },
                "{}",
                l.text
            );
            l.text
        })
        .collect()
    };
    let tiers = [
        "too weak to be worthwhile",
        "like incredibly easy prey",
        "like easy prey",
        "like a decent challenge",
        "like an even match",
        "tough",
        "very tough",
        "incredibly tough",
    ];
    for (tier, phrase) in tiers.iter().enumerate() {
        let first = format!("The Forest Hare seems {phrase}.");
        assert_eq!(decode(174, 105, 64 + tier as u32), [first]);
    }
    for message in 170..=178u16 {
        let lines = decode(message, 105, 71);
        assert_eq!(lines[0], "The Forest Hare seems incredibly tough.");
        assert!(lines.len() <= 2, "{message}: {lines:?}");
        assert!(lines.iter().all(|l| !l.contains("105")), "{lines:?}");
    }
    assert_eq!(
        decode(170, 3, 64),
        [
            "The Forest Hare seems too weak to be worthwhile.",
            "It seems to have high evasion and defense."
        ]
    );
    assert_eq!(
        decode(175, 3, 64),
        [
            "The Forest Hare seems too weak to be worthwhile.",
            "It seems to have low defense."
        ]
    );
    assert_eq!(
        decode(178, 3, 64)[1],
        "It seems to have low evasion and defense."
    );
}

/// The player's skill-up lines name the skill as the install's table writes
/// it, lower case, and take mode 129, as the reference printed them in the
/// paired kills of docs/combat-war1-hare-paired-lines-f3aa-w13-20261214.json.
/// Self-skips without game files.
#[test]
fn own_skill_up_lines_use_the_installed_skill_names_in_mode_129() {
    use std::collections::HashMap;
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let names: HashMap<u32, String> = [(1u32, "Me".to_string())].into();
    let kinds: HashMap<u32, CachedEntityKind> = [(1u32, EntityKind::Pc.into())].into();
    let decode = |message: u16, skill: u32, value: u32| -> Vec<(String, ChatChannel)> {
        super::decode_battle_message(
            &check_message(message, skill, value, 1, 1),
            &names,
            &kinds,
            true,
            Some(&tables),
            1,
            &super::PartyRoster::default(),
        )
        .into_iter()
        .map(|l| (l.text, l.channel))
        .collect()
    };
    let mode_129 = ChatChannel::GameMessage {
        log_mode: Some(129),
    };
    assert_eq!(
        decode(38, 1, 1),
        [(
            "Me's hand-to-hand skill rises 0.1 points.".to_string(),
            mode_129
        )]
    );
    assert_eq!(
        decode(38, 29, 3),
        [("Me's evasion skill rises 0.3 points.".to_string(), mode_129)]
    );
    assert_eq!(
        decode(53, 53, 40),
        [(
            "Me's leatherworking skill reaches level 40.".to_string(),
            mode_129
        )]
    );
}

/// /checkparam lines: the header names the checked player and each pair is
/// "A: n / B: n." from the table. Self-skips without game files.
#[test]
fn checkparam_lines_are_composed_from_the_installed_table() {
    use std::collections::HashMap;
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let names: HashMap<u32, String> = [(1u32, "Surveythrr".to_string())].into();
    let kinds = HashMap::new();
    let decode = |message: u16, data1: u32, data2: u32| -> Vec<String> {
        super::decode_battle_message(
            &check_message(message, data1, data2, 1, 1),
            &names,
            &kinds,
            true,
            Some(&tables),
            1,
            &super::PartyRoster::default(),
        )
        .into_iter()
        .map(|l| l.text)
        .collect()
    };
    assert_eq!(decode(733, 0, 0), ["Surveythrr:"]);
    assert_eq!(decode(731, 0, 0), ["Average item level: 0."]);
    assert_eq!(
        decode(712, 59, 66),
        ["Primary Accuracy: 59 / Primary Attack: 66."]
    );
    assert_eq!(
        decode(713, 0, 0),
        ["Auxiliary Accuracy: 0 / Auxiliary Attack: 0."]
    );
    assert_eq!(
        decode(714, 0, 0),
        ["Ranged Accuracy: 0 / Ranged Attack: 0."]
    );
    assert_eq!(decode(715, 353, 270), ["Evasion: 353 / Defense: 270."]);
}

#[test]
fn check_impossible_to_gauge_uses_mob_placeholder() {
    use std::collections::HashMap;
    let data = check_message(249, 0, 0, 1, 2);
    let mut cache = HashMap::new();
    cache.insert(1u32, "Daisy".to_string());
    cache.insert(2u32, "King Behemoth".to_string());

    let line = decode_battle_message(&data, &cache, &HashMap::new(), true).expect("decoded");
    assert!(
        line.text.contains("King Behemoth")
            && line.text.to_ascii_lowercase().contains("impossible"),
        "{}",
        line.text
    );
}

// 0x009 body: UniqueNo u32 @0, ActIndex u16 @4, MesNo u16 @6, Attr u8 @8
// (vendor/server/src/map/packets/s2c/0x009_message.h GP_SERV_COMMAND_MESSAGE UniqueNo).
fn std_message_body(unique_no: u32, mes_no: u16) -> Vec<u8> {
    let mut data = vec![0u8; 12];
    data[0..4].copy_from_slice(&unique_no.to_le_bytes());
    data[6..8].copy_from_slice(&mes_no.to_le_bytes());
    data
}

#[test]
fn examine_message_renders_checker_name() {
    use std::collections::HashMap;
    let mut cache = HashMap::new();
    cache.insert(0xCAFEu32, "Daisy".to_string());
    let line = decode_std_message_examine(&std_message_body(0xCAFE, MSG_STD_EXAMINE), &cache)
        .expect("Examine decodes");
    assert_eq!(line.text, "Daisy examines you.");
    assert_eq!(line.sender, "Daisy");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(208)
        }
    );
}

#[test]
fn std_message_reads_its_text_parameters() {
    let mut data = std_message_body(0, 232);
    data.truncate(9);
    data.extend_from_slice(b"Para0 4148 Para1 2\0\0");
    assert_eq!(std_message_params(&data), [4148, 2, 0, 0]);
    assert_eq!(std_message_params(&std_message_body(0, 232)), [0; 4]);
    assert_eq!(std_message_params(&[0u8; 4]), [0; 4]);
}

/// The s2c 0x009 body the pinned reference received for a bare `/random`.
const DICE_REPLY_BODY: &str =
    "00000000000058000073747269 6e67322053757276657972656620737472696e673320333634000000000000";

fn hex_bytes(hex: &str) -> Vec<u8> {
    let hex: String = hex.split_whitespace().collect();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// The refusal of `/unity` outside Unity chat reaches the client as the
/// eight-byte s2c 0x009 body `00 00 00 00 00 00 1e 01` (docs/command-sweep-20261111-b.json,
/// kuluu-next-1yjl.18). It carries message 286, which the system-message
/// table resolves, so no path may print the body as text.
#[test]
fn unity_refusal_body_is_message_286() {
    let data = hex_bytes("0000000000001e01");
    assert_eq!(std_message_number(&data), Some(286));
    assert_eq!(std_message_text_params(&data), StdMessageParams::default());
    assert_eq!(std_message_party_text(&data), None);
}

#[test]
fn std_message_reads_its_string_parameters() {
    let data = hex_bytes(DICE_REPLY_BODY);
    assert_eq!(std_message_number(&data), Some(88));
    let params = std_message_text_params(&data);
    assert_eq!(params.numbers, [0; 4]);
    assert_eq!(params.strings[2].as_deref(), Some("Surveyref"));
    assert_eq!(params.strings[3].as_deref(), Some("364"));
    assert!(params.strings[0].is_none());
}

#[test]
fn dice_request_is_the_header_and_one_zero_word() {
    let packet = build_subpacket_dice(0x2e, 0);
    assert_eq!(packet, [0xa2, 0x04, 0x2e, 0x00, 0, 0, 0, 0]);
}

/// The two bodies the reference sent for `/volunteer`, without and with an NPC
/// target (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json).
#[test]
fn volunteer_requests_match_the_reference_bytes() {
    assert_eq!(
        build_subpacket_volunteer(0x00a8, "Looking for party"),
        hex_bytes("1e0ca8004c6f6f6b696e6720666f72207061727479000000")
    );
    assert_eq!(
        build_subpacket_volunteer(0x017a, "Need a healer T1 Lucretia"),
        hex_bytes("1e107a014e6565642061206865616c6572205431204c75637265746961000000")
    );
}

#[test]
fn installed_lockstyle_refusal_names_each_item() {
    let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
        return;
    };
    let root = std::sync::Arc::new(ffxi_dat::DatRoot::open(dir).expect("install"));
    let mut sysmes = treasure::SysMesResolver::new(Some(root));
    let lines: Vec<_> = [16450u32, 16535]
        .iter()
        .flat_map(|&item| {
            let message = decode::SystemMessage {
                para: item,
                para2: 0,
                message_id: 294,
            };
            sysmes.system_message(&message, "Surveyfoun").expect("line")
        })
        .collect();
    for line in &lines {
        println!("{:?} {}", line.channel, line.text);
        assert!(
            line.text.ends_with(" was unable to be locked."),
            "{}",
            line.text
        );
    }
    assert_eq!(lines.len(), 2);
}

#[test]
fn installed_dice_reply_composes_the_roll_line() {
    let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
        return;
    };
    let root = std::sync::Arc::new(ffxi_dat::DatRoot::open(dir).expect("install"));
    let mut sysmes = treasure::SysMesResolver::new(Some(root));
    let data = hex_bytes(DICE_REPLY_BODY);
    let params = std_message_text_params(&data);
    let message = decode::SystemMessage {
        para: 0,
        para2: 0,
        message_id: 88,
    };
    let lines = sysmes
        .system_message_with_strings(&message, "Shadenative", &params.strings, [0; 2])
        .expect("installed entry 88");
    let text: Vec<_> = lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(text, ["Dice roll! Surveyref rolls 364!"]);
    assert_eq!(
        lines[0].channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
}

/// The `!where` reply carries x, y, z and heading as unsigned words.
#[test]
fn installed_compass_line_prints_signed_coordinates() {
    let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
        return;
    };
    let root = std::sync::Arc::new(ffxi_dat::DatRoot::open(dir).expect("install"));
    let mut sysmes = treasure::SysMesResolver::new(Some(root));
    let mut data = vec![0u8; 9];
    data.extend_from_slice(b"Para0 4294967236 Para1 0 Para2 12 Para3 64\0");
    let params = std_message_text_params(&data);
    assert_eq!(params.numbers, [0xFFFF_FFC4, 0, 12, 64]);
    let [para, para2, para3, para4] = params.numbers;
    let message = decode::SystemMessage {
        para,
        para2,
        message_id: 239,
    };
    let lines = sysmes
        .system_message_with_strings(&message, "Shadenative", &params.strings, [para3, para4])
        .expect("installed entry 239");
    assert_eq!(lines[0].text, "The compass reads: X:-60 Y:0 Z:12 (64).");
}

#[test]
fn shop_buy_reply_gives_the_row_and_the_count() {
    assert_eq!(decode_shop_buy(&[1, 0, 0, 0, 2, 0, 0, 0]), Some((1, 2)));
    assert_eq!(decode_shop_buy(&[1, 0, 0]), None);
}

#[test]
fn non_examine_std_message_is_not_synthesized() {
    let cache = std::collections::HashMap::new();
    assert!(decode_std_message_examine(&std_message_body(1, 88), &cache).is_none());
    assert!(decode_std_message_examine(&[0u8; 4], &cache).is_none());
}

#[test]
fn miscdata_status_icons_keeps_every_slot_in_place() {
    let mut data = vec![0u8; 4 + 64 + 128];
    data[0..2].copy_from_slice(&0x0009u16.to_le_bytes());

    data[4..6].copy_from_slice(&33u16.to_le_bytes());

    data[6..8].copy_from_slice(&0x00FFu16.to_le_bytes());

    data[8..10].copy_from_slice(&12u16.to_le_bytes());

    let slots = decode_miscdata_status_icons(&data, 0, 0).expect("decoded");
    assert_eq!(slots.len(), 32);
    assert_eq!(slots[..4], [(33, 0), (0xFF, 0), (12, 0), (0, 0)]);
}

#[test]
fn a_status_packet_sends_the_earlier_icon_event_beside_the_slots() {
    use crate::state::{SessionState, Stage};
    let mut data = vec![0u8; 4 + 64 + 128];
    data[0..2].copy_from_slice(&0x0009u16.to_le_bytes());
    for (slot, icon) in [33u16, 0x00FF, 12].into_iter().enumerate() {
        data[4 + 2 * slot..6 + 2 * slot].copy_from_slice(&icon.to_le_bytes());
    }
    let events = sub_packet_events(ffxi_proto::map::s2c::MISCDATA, &data);
    let slots = events
        .iter()
        .position(|event| matches!(event, AgentEvent::StatusTimerSlotsReceived { .. }))
        .expect("timer slots");
    let sent = serde_json::to_value(&events[slots + 1]).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({"type": "status_icons_updated", "icons": [33, 12], "expiries": [0, 0]})
    );

    let mut state = SessionState {
        char_id: Some(7),
        stage: Stage::InZone,
        ..Default::default()
    };
    state.apply_event(&AgentEvent::SelfStatusEffectsReceived {
        char_id: 7,
        effects: std::array::from_fn(|slot| (slot == 0).then_some(521)),
    });
    for event in &events {
        state.apply_event(event);
    }
    assert_eq!(state.status_icons, [521], "the ribbon keeps the 0x037 ids");
}

#[test]
fn the_earlier_player_search_commands_still_read_and_answer() {
    use kuluu_snapshot::PlayerSearchScope;
    let read = |json: &str| serde_json::from_str::<AgentCommand>(json).expect("command");
    assert!(matches!(
        read(r#"{"cmd":"player_search_ids","revision":3,"ids":[18,19]}"#),
        AgentCommand::PlayerSearchIds { revision: 3, ids } if ids == [18, 19]
    ));
    let AgentCommand::PlayerSearchEmptyList { revision, scope } =
        read(r#"{"cmd":"player_search_empty_list","revision":4,"scope":"World"}"#)
    else {
        panic!("player_search_empty_list");
    };
    let mut state = crate::state::SessionState::default();
    for event in empty_player_search(revision, scope) {
        assert!(state.apply_event(&event));
    }
    let view = crate::wire_translate::state_to_snapshot(&state).player_search;
    assert_eq!((view.revision, view.scope), (4, PlayerSearchScope::World));
    assert_eq!(view.state, kuluu_snapshot::PlayerSearchState::Rows);
    assert!(view.rows.is_empty());
}

#[test]
fn status_icon_expiry_recovers_remaining_seconds() {
    let now_unix = 1_700_000_000u64;
    let vana_now = (now_unix - super::VANA_EPOCH_UNIX) as u32;
    let remaining = 300u32;
    let timestamp = vana_now.wrapping_add(remaining).wrapping_mul(60);
    let expiry = super::status_icon_expiry_unix(timestamp, vana_now, now_unix);
    assert_eq!(expiry as u64, now_unix + remaining as u64);
    assert_eq!(
        super::status_icon_expiry_unix(0x7FFF_FFFF, vana_now, now_unix),
        0
    );
    assert_eq!(super::status_icon_expiry_unix(0, vana_now, now_unix), 0);
    // A timestamp far past the cap (the server packet overflow writes icon ids
    // into the first timestamp) clamps to the cap the reference shows as "99h".
    let overflowed = vana_now.wrapping_mul(60).wrapping_add(60 * 500_000);
    assert_eq!(
        super::status_icon_expiry_unix(overflowed, vana_now, now_unix) as u64,
        now_unix + kuluu_snapshot::MAX_STATUS_TIMER_SECS as u64
    );
}

#[test]
fn a_status_icon_timestamp_behind_the_client_clock_has_expired() {
    let now_unix = 1_700_000_000u64;
    for vana_now in [100_000u32, 788_000_000] {
        let expiry = |late: u32| {
            let timestamp = vana_now.wrapping_sub(late).wrapping_mul(60);
            super::status_icon_expiry_unix(timestamp, vana_now, now_unix)
        };
        for late in [1, 2, 59, 60, 61, 3600] {
            assert_eq!(
                expiry(late) as u64,
                now_unix,
                "{late} s late at clock {vana_now}"
            );
        }
    }
}

#[test]
fn status_icon_expiry_follows_a_server_clock_ahead_of_the_wall_clock() {
    let now_unix = 1_794_418_548u64;
    let synced = std::time::Instant::now();
    let mut clock = super::ServerVanaClock::default();
    clock.sync(784_610_905, synced);
    let vana_now = clock.now(synced + std::time::Duration::from_secs(10));
    assert_eq!(vana_now, 784_610_915);
    let timestamp = vana_now.wrapping_add(45).wrapping_mul(60);
    assert_eq!(
        super::status_icon_expiry_unix(timestamp, vana_now, now_unix) as u64,
        now_unix + 45
    );
}

#[test]
fn abil_recast_decodes_running_timers() {
    const TIMER_SECS: u16 = 120;
    let mut data = vec![0u8; 8 * 31 + 8];
    data[0..2].copy_from_slice(&TIMER_SECS.to_le_bytes());
    data[3] = 5; // TimerId (Provoke recast group)
    data[8..10].copy_from_slice(&0u16.to_le_bytes()); // second slot ready -> skipped
    data[11] = 7;
    let before = kuluu_snapshot::recast_now_unix();
    let recasts = super::decode_abil_recast(&data);
    let after = kuluu_snapshot::recast_now_unix();
    assert_eq!(recasts.len(), 1);
    assert_eq!(recasts[0].0, 5);
    // Expiry must be stamped with recast_now_unix() — the clock every consumer
    // (gate + display) reads.
    assert!(recasts[0].1 >= before + TIMER_SECS as u32);
    assert!(recasts[0].1 <= after + TIMER_SECS as u32);
}

#[test]
fn abil_recast_keeps_the_mount_wait_under_its_own_group() {
    use ffxi_proto::decode::AbilRecast;
    let mut data = vec![0u8; AbilRecast::COMPLETE_SOURCE_SIZE];
    assert_eq!(super::decode_abil_recast(&data), []);
    data[AbilRecast::MOUNT_RECAST_OFFSET] = 60;
    let recasts = super::decode_abil_recast(&data);
    assert_eq!(recasts.len(), 1);
    assert_eq!(recasts[0].0, AbilRecast::MOUNT_RECAST_GROUP);
}

#[test]
fn abil_recast_charge_adjustment_reaches_the_viewer_snapshot() {
    let mut data = vec![0u8; 8 * 31 + 8];
    data[0..2].copy_from_slice(&116u16.to_le_bytes());
    data[3] = 231;
    data[4..6].copy_from_slice(&(-75i16).to_le_bytes());
    data[8..10].copy_from_slice(&30u16.to_le_bytes());
    data[11] = 5;
    let mut state = crate::state::SessionState::default();
    state.apply_event(&AgentEvent::AbilityRecastsUpdated {
        recasts: super::decode_abil_recast(&data),
        charge_adjustments: super::decode_abil_charge_adjustments(&data),
    });
    let snapshot = crate::wire_translate::state_to_snapshot(&state);
    assert_eq!(snapshot.ability_charge_adjustments, vec![(231, -75)]);
    assert_eq!(snapshot.ability_recasts.len(), 2);
}

/// A dictionary phrase that reads like an item name looks no item up; the
/// item token does.
#[test]
fn a_received_item_token_reports_its_id_and_not_its_name() {
    let mut data = vec![0u8; 4 + 15];
    data.extend([0xFD, 0x07, 0x02, 0x40, 0x97, 0xFD]);
    data.extend([0xFD, 0x02, 0x02, 0x01, 0x01, 0xFD]);
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    super::decode_chat_text(&data[4 + 15..], &names);
    let (event_tx, mut rx) = crate::event_bus::EventSender::channel(4);
    super::report_item_lookups(&event_tx, [Some(&names.item_lookups)]);
    let Ok(AgentEvent::ItemNamesLookedUp { ids }) = rx.try_recv() else {
        panic!("no lookup report");
    };
    assert_eq!(ids, vec![0x4097]);
    assert!(matches!(
        crate::wire_translate::event_to_viewer_event(AgentEvent::ItemNamesLookedUp { ids }),
        Some(kuluu_snapshot::ViewerEvent::ItemNamesLookedUp { .. })
    ));
}

#[test]
fn miscdata_status_icons_rejects_wrong_type() {
    let mut data = vec![0u8; 4 + 64 + 128];
    data[0..2].copy_from_slice(&0x0005u16.to_le_bytes());

    data[4..6].copy_from_slice(&33u16.to_le_bytes());
    assert!(decode_miscdata_status_icons(&data, 0, 0).is_none());
}

#[test]
fn miscdata_status_icons_truncated_returns_none() {
    let data = vec![0u8; 10];
    assert!(decode_miscdata_status_icons(&data, 0, 0).is_none());
}

#[test]
fn shop_list_decodes_rows_by_their_own_shop_index() {
    let mut data = vec![0u8; 4 + 12 * 3];
    data[0..2].copy_from_slice(&5u16.to_le_bytes());

    data[4..8].copy_from_slice(&100u32.to_le_bytes());
    data[8..10].copy_from_slice(&4096u16.to_le_bytes());
    data[10] = 7;

    data[16..20].copy_from_slice(&99999u32.to_le_bytes());
    data[20..22].copy_from_slice(&256u16.to_le_bytes());
    data[22] = 2;

    let page = decode_shop_list(&data).expect("decoded");
    assert_eq!(page.offset_index, 5);
    assert!(!page.last, "Flags bit 0 clear means more pages follow");
    assert_eq!(page.rows.len(), 3, "every wire row is decoded");
    assert_eq!(page.rows[0].price, 100);
    assert_eq!(page.rows[0].item_no, 4096);
    assert_eq!(
        page.rows[0].shop_index, 7,
        "the row's own ShopIndex byte places it; ShopItemOffsetIndex is not read"
    );
    assert_eq!(page.rows[1].item_no, 256);
    assert_eq!(page.rows[1].price, 99999);
    assert_eq!(page.rows[1].shop_index, 2);
    assert_eq!(
        page.rows[2].item_no, 0,
        "the all-zero padding row still decodes"
    );
}

/// Drives the real [`handle_sub_packet`] shop arms over one `ShopSession`, so
/// a multi-packet stock and the window's lifetime are exercised the way the
/// wire delivers them rather than through the decoders alone.
fn shop_session_events(packets: &[(u16, Vec<u8>)]) -> (ShopSession, Vec<AgentEvent>) {
    shop_session_events_from(
        ShopSession {
            last_talk_target: 0x0100_0007,
            ..Default::default()
        },
        packets,
    )
}

fn shop_session_events_from(
    mut shop: ShopSession,
    packets: &[(u16, Vec<u8>)],
) -> (ShopSession, Vec<AgentEvent>) {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx.clone(), 0);
    ctx.shop_session = std::mem::take(&mut shop);
    for (opcode, body) in packets {
        handle_sub_packet(
            &framing::SubPacket {
                opcode: *opcode,
                sequence: 0,
                data: body,
            },
            &mut ctx,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            &mut ChatReceiptScope::new(false),
        );
    }
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    (ctx.shop_session, out)
}

fn shop_open_body(expected: u16) -> Vec<u8> {
    let mut body = vec![0u8; 4];
    body[0..2].copy_from_slice(&expected.to_le_bytes());
    body
}

fn shop_list_body(offset: u16, last: bool, rows: &[(u16, u32, u8)]) -> Vec<u8> {
    let mut body = vec![0u8; 4 + 12 * rows.len()];
    body[0..2].copy_from_slice(&offset.to_le_bytes());
    body[2] = if last { 0x89 } else { 0x00 };
    for (i, (item_no, price, shop_index)) in rows.iter().enumerate() {
        let off = 4 + i * 12;
        body[off..off + 4].copy_from_slice(&price.to_le_bytes());
        body[off + 4..off + 6].copy_from_slice(&item_no.to_le_bytes());
        body[off + 6] = *shop_index;
    }
    body
}

/// vendor/server/src/map/lua/lua_base_entity.cpp sendMenu case 2 pushes
// The third shop row's item number; the value coincides with the event-VM
// work-gil const, which is unrelated.
const SHOP_ITEM_THIRD_NO_PINNED: u16 = 4098;

/// SHOP_OPEN then SHOP_LIST; vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp
/// splits stock past 19 rows across pages, the last flagged 0x89.
#[test]
fn a_two_page_shop_opens_once_and_lists_every_row() {
    let (shop, events) = shop_session_events(&[
        (ffxi_proto::map::s2c::SHOP_OPEN, shop_open_body(3)),
        (
            ffxi_proto::map::s2c::SHOP_LIST,
            shop_list_body(0, false, &[(4096, 100, 0), (4097, 200, 1)]),
        ),
        (
            ffxi_proto::map::s2c::SHOP_LIST,
            shop_list_body(2, true, &[(SHOP_ITEM_THIRD_NO_PINNED, 300, 2)]),
        ),
    ]);

    let open = shop.open.expect("window open");
    assert!(open.opened);
    assert!(open.complete);
    assert_eq!(open.expected_items, 3);
    assert_eq!(open.vendor_id, 0x0100_0007, "the NPC we talked to");
    assert_eq!(
        open.items
            .iter()
            .map(|i| (i.shop_index, i.item_no, i.price))
            .collect::<Vec<_>>(),
        vec![
            (0, 4096, 100),
            (1, 4097, 200),
            (2, SHOP_ITEM_THIRD_NO_PINNED, 300),
        ]
    );

    let updates = events
        .iter()
        .filter(|e| matches!(e, AgentEvent::ShopUpdated { .. }))
        .count();
    assert_eq!(updates, 3, "open plus one per page");
}

/// The shop table lives in GC_ZONE (research/XIClient GC_ZONE::gcShop), so
/// crossing a zoneline takes the vendor and their stock with it. The LOGIN
/// is decoded far enough to reach the shop teardown; a zero body still
/// names a zone.
#[test]
fn a_zone_change_closes_the_shop() {
    let mut login = vec![0u8; 0x100];
    login[0..4].copy_from_slice(&1u32.to_le_bytes());
    let (shop, events) = shop_session_events(&[
        (ffxi_proto::map::s2c::SHOP_OPEN, shop_open_body(1)),
        (
            ffxi_proto::map::s2c::SHOP_LIST,
            shop_list_body(0, true, &[(4096, 100, 0)]),
        ),
        (ffxi_proto::map::s2c::LOGIN, login),
    ]);

    assert!(shop.open.is_none(), "the window did not survive the zone");
    assert!(
        events.iter().any(|e| matches!(e, AgentEvent::ShopClosed)),
        "close is announced so the viewer drops its window"
    );
}

#[test]
fn shop_pages_merge_by_shop_index_in_any_order() {
    let page = |offset: u16, last: bool, rows: &[(u16, u32, u8)]| {
        let mut data = vec![0u8; 4 + 12 * rows.len()];
        data[0..2].copy_from_slice(&offset.to_le_bytes());
        data[2] = if last { 0x89 } else { 0x00 };
        for (i, (item_no, price, shop_index)) in rows.iter().enumerate() {
            let off = 4 + i * 12;
            data[off..off + 4].copy_from_slice(&price.to_le_bytes());
            data[off + 4..off + 6].copy_from_slice(&item_no.to_le_bytes());
            data[off + 6] = *shop_index;
        }
        decode_shop_list(&data).expect("decoded")
    };

    let mut shop = ShopState::default();
    merge_shop_page(&mut shop, page(0, false, &[(4097, 200, 4), (4096, 100, 1)]));
    assert!(!shop.complete);
    merge_shop_page(
        &mut shop,
        page(2, true, &[(SHOP_ITEM_THIRD_NO_PINNED, 300, 2)]),
    );

    assert!(shop.complete, "Flags 0x89 marks the final page");
    let listed: Vec<(u8, u16)> = shop
        .items
        .iter()
        .map(|i| (i.shop_index, i.item_no))
        .collect();
    assert_eq!(
        listed,
        vec![(1, 4096), (2, SHOP_ITEM_THIRD_NO_PINNED), (4, 4097)]
    );
}

#[test]
fn a_zero_shop_row_clears_its_slot() {
    let mut data = vec![0u8; 4 + 12 * 2];
    data[2] = 0x89;
    data[4..8].copy_from_slice(&100u32.to_le_bytes());
    data[8..10].copy_from_slice(&4096u16.to_le_bytes());
    data[10] = 3;
    data[4 + 12 + 6] = 3;

    let mut shop = ShopState::default();
    merge_shop_page(&mut shop, decode_shop_list(&data[..16]).expect("decoded"));
    assert_eq!(shop.items.len(), 1);
    merge_shop_page(&mut shop, decode_shop_list(&data).expect("decoded"));
    assert!(shop.items.is_empty(), "the all-zero row emptied slot 3");
}

#[test]
fn shop_rows_past_the_client_table_are_dropped() {
    let over = crate::state::SHOP_TABLE_CAPACITY as u8;
    let mut data = vec![0u8; 4 + 12];
    data[4..8].copy_from_slice(&1u32.to_le_bytes());
    data[8..10].copy_from_slice(&4096u16.to_le_bytes());
    data[10] = over;

    let mut shop = ShopState::default();
    merge_shop_page(&mut shop, decode_shop_list(&data).expect("decoded"));
    assert!(shop.items.is_empty());
}

#[test]
fn shop_sell_decodes_the_type_and_count() {
    let mut body = vec![0u8; 12];
    body[0..4].copy_from_slice(&250u32.to_le_bytes());
    body[4] = 9;
    body[5] = 1;
    body[8..12].copy_from_slice(&3u32.to_le_bytes());
    let sale = decode_shop_sell(&body).expect("decoded");
    assert_eq!(
        (sale.price, sale.item_index, sale.sale_type, sale.count),
        (250, 9, 1, 3)
    );
    body[5] = 0;
    let appraisal = decode_shop_sell(&body).expect("decoded");
    assert_eq!(
        (
            appraisal.price,
            appraisal.item_index,
            appraisal.sale_type,
            appraisal.count
        ),
        (250, 9, 0, 3)
    );
}

#[test]
fn a_completed_sale_packet_prints_the_shop_sell_line_for_the_inventory_item() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx, 0);
    ctx.sysmes_resolver = treasure::SysMesResolver::new(Some(std::sync::Arc::new(root)));
    ctx.mog
        .hold(ffxi_proto::map::container::LOC_INVENTORY, 9, 858);
    let mut send = |sale_type: u8, count: u32| {
        let mut body = vec![0u8; 12];
        body[0..4].copy_from_slice(&250u32.to_le_bytes());
        body[4] = 9;
        body[5] = sale_type;
        body[8..12].copy_from_slice(&count.to_le_bytes());
        handle_sub_packet(
            &framing::SubPacket {
                opcode: ffxi_proto::map::s2c::SHOP_SELL,
                sequence: 0,
                data: &body,
            },
            &mut ctx,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            &mut ChatReceiptScope::new(false),
        );
    };
    send(1, 1);
    send(1, 12);
    let lines: Vec<String> = std::iter::from_fn(|| rx.try_recv().ok())
        .map(|ev| match ev {
            AgentEvent::ChatLine { line } => line.text,
            other => panic!("unexpected event {other:?}"),
        })
        .collect();
    assert_eq!(
        lines,
        [
            "You sell a wolf hide to the shop.",
            "You sell 12 wolf hides to the shop."
        ]
    );
}

#[test]
fn a_shop_close_packet_pops_the_list_and_keeps_the_stock() {
    let (shop, events) = shop_session_events(&[
        (ffxi_proto::map::s2c::SHOP_OPEN, shop_open_body(2)),
        (
            ffxi_proto::map::s2c::SHOP_LIST,
            shop_list_body(0, true, &[(4096, 100, 0), (4097, 200, 1)]),
        ),
        (ffxi_proto::map::s2c::SHOP_CLOSE, vec![0u8; 4]),
        (ffxi_proto::map::s2c::SHOP_CLOSE, vec![0u8; 4]),
    ]);
    let open = shop.open.expect("the window stays open");
    assert!(open.opened);
    assert_eq!(
        open.list_reset, 2,
        "the screen returns to the picker per packet"
    );
    assert_eq!(
        open.items
            .iter()
            .map(|i| (i.shop_index, i.item_no, i.price))
            .collect::<Vec<_>>(),
        vec![(0, 4096, 100), (1, 4097, 200)],
        "the rows stay for a later Buy selection"
    );
    assert!(
        events.iter().any(|e| matches!(
            e,
            AgentEvent::ShopUpdated { shop } if shop.list_reset == 2 && shop.items.len() == 2
        )),
        "the viewer is told to return to the picker"
    );
    assert!(
        !events.iter().any(|e| matches!(e, AgentEvent::ShopClosed)),
        "the window is not closed"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AgentEvent::ChatLine { .. })),
        "no chat line is printed"
    );
}

#[test]
fn shop_open_reports_the_expected_row_count() {
    let mut body = vec![0u8; 4];
    body[0..2].copy_from_slice(&37u16.to_le_bytes());
    assert_eq!(decode_shop_open(&body), Some(37));
    assert_eq!(decode_shop_open(&body[..1]), None);
}

#[test]
fn buffcancel_packet_layout_matches_server_struct() {
    let buf = build_subpacket_buffcancel(0x1234, 40);
    assert_eq!(buf.len(), 8);
    let hdr = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        codec::BUFFCANCEL,
        "opcode"
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        2,
        "size in words"
    );
    assert_eq!(
        u16::from_le_bytes(buf[4..6].try_into().unwrap()),
        40,
        "BuffNo"
    );
    assert_eq!(&buf[6..8], &[0u8; 2], "padding00");
}

#[test]
fn shop_buy_packet_layout_matches_server_struct() {
    let buf = build_subpacket_shop_buy(0xABCD, 5, 12, 3);
    assert_eq!(buf.len(), 16);
    let hdr = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::SHOP_BUY
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        4
    );
    assert_eq!(u32::from_le_bytes(buf[4..8].try_into().unwrap()), 5, "qty");
    assert_eq!(
        u16::from_le_bytes(buf[8..10].try_into().unwrap()),
        12,
        "shop_no"
    );
    assert_eq!(
        u16::from_le_bytes(buf[10..12].try_into().unwrap()),
        3,
        "shop_index zero-extended to u16"
    );
    assert_eq!(buf[12], 0, "PropertyItemIndex = LOC_INVENTORY");
    assert_eq!(&buf[13..16], &[0u8; 3], "padding");
}

#[test]
fn shop_sell_req_packet_layout_matches_server_struct() {
    let buf = build_subpacket_shop_sell_req(0xABCD, 7, 4096, 11);
    assert_eq!(buf.len(), 12, "header (4) + body (8)");
    let hdr = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::SHOP_SELL_REQ,
        "opcode in low 9 bits"
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        3,
        "size_words=3"
    );
    assert_eq!(
        u16::from_le_bytes([buf[2], buf[3]]),
        0xABCD,
        "sync echoed in header"
    );
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        7,
        "ItemNum"
    );
    assert_eq!(
        u16::from_le_bytes(buf[8..10].try_into().unwrap()),
        4096,
        "ItemNo"
    );
    assert_eq!(buf[10], 11, "ItemIndex");
    assert_eq!(buf[11], 0, "padding");
}

#[test]
fn shop_sell_set_packet_layout_matches_server_struct() {
    let buf = build_subpacket_shop_sell_set(0xBEEF);
    assert_eq!(buf.len(), 8, "header (4) + body (4)");
    let hdr = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::SHOP_SELL_SET,
        "opcode in low 9 bits"
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        2,
        "size_words=2"
    );
    assert_eq!(
        u16::from_le_bytes([buf[2], buf[3]]),
        0xBEEF,
        "sync echoed in header"
    );
    assert_eq!(
        u16::from_le_bytes([buf[4], buf[5]]),
        1,
        "SellFlag must be 1 to pass the server validator"
    );
    assert_eq!(&buf[6..8], &[0u8; 2], "padding");
}

#[test]
fn shop_sell_decode_reads_price_slot_count() {
    let mut body = vec![0u8; 12];
    body[0..4].copy_from_slice(&1250u32.to_le_bytes());
    body[4] = 9;
    body[8..12].copy_from_slice(&12u32.to_le_bytes());
    let sell = decode_shop_sell(&body).expect("decoded");
    assert_eq!(
        (sell.price, sell.item_index, sell.sale_type, sell.count),
        (1250, 9, 0, 12)
    );
    assert_eq!(decode_shop_sell(&body[..11]), None, "short body rejected");
}

#[test]
fn event_decoders_reject_short_bodies() {
    assert!(decode_event_0x032(&[0u8; 15]).is_none());
    assert!(decode_event_0x033(&[0u8; 107]).is_none());
    assert!(decode_event_0x034(&[0u8; 47]).is_none());
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The packets the pinned reference sent for these commands, sync included
/// (docs/option-command-observations.json).
#[test]
fn option_packets_equal_the_reference_bytes() {
    use crate::state::ConfigFlag;
    for (flag, raise, sync, want) in [
        (
            ConfigFlag::NoAutoTarget,
            true,
            0x0062,
            "dc0a620000400000000000000000000001000000",
        ),
        (
            ConfigFlag::NoAutoTarget,
            false,
            0x006b,
            "dc0a6b0000400000000000000000000002000000",
        ),
        (
            ConfigFlag::Anonymous,
            true,
            0x001d,
            "dc0a1d0004000000000000000000000001000000",
        ),
        (
            ConfigFlag::Anonymous,
            false,
            0x0028,
            "dc0a280004000000000000000000000002000000",
        ),
        (
            ConfigFlag::HideHeadgear,
            true,
            0x006f,
            "dc0a6f0000000008000000000000000001000000",
        ),
        (
            ConfigFlag::Away,
            true,
            0x00af,
            "dc0aaf0002000000000000000000000001000000",
        ),
        (
            ConfigFlag::Away,
            false,
            0x00cb,
            "dc0acb0002000000000000000000000002000000",
        ),
        (
            ConfigFlag::Mentor,
            true,
            0x0103,
            "dc0a030100000002000000000000000001000000",
        ),
        (
            ConfigFlag::CancelNewAdventurer,
            true,
            0x006c,
            "dc0a6c0000000004000000000000000001000000",
        ),
    ] {
        assert_eq!(
            hex(&codec::build_subpacket_config_flags(
                sync,
                flag.bits(),
                raise
            )),
            want
        );
    }
    assert_eq!(
        hex(&codec::build_subpacket_chat_filters(
            0x00b6,
            0,
            0x0001,
            0x0019_0000
        )),
        format!(
            "db14b600{}0100000000001900{}",
            "00".repeat(8),
            "00".repeat(20)
        )
    );
    assert_eq!(
        hex(&codec::build_subpacket_job_mastery_display(0x00b5, false)),
        "1b05b50000000000"
    );
    assert_eq!(
        hex(&codec::build_subpacket_job_mastery_display(0x00c0, true)),
        "1b05c00001000100"
    );
    assert_eq!(
        hex(&codec::build_subpacket_job_mastery_zone_entry(0x0011, true)),
        "1b05110001000000"
    );
    assert_eq!(
        hex(&codec::build_subpacket_job_mastery_zone_entry(
            0x0012, false
        )),
        "1b05120000000000"
    );
    for (status_id, sync, want) in [
        (
            2,
            0x0026,
            "1a0e2600070000000004180002000000000000000000000000000000",
        ),
        (
            1,
            0x002f,
            "1a0e2f00070000000004180001000000000000000000000000000000",
        ),
        (
            0,
            0x0040,
            "1a0e4000070000000004180000000000000000000000000000000000",
        ),
    ] {
        let kind = crate::state::ActionKind::Blockaid { status_id };
        let packet = build_subpacket_action(sync, 7, 0x0400, &kind, false).unwrap();
        assert_eq!(hex(&packet), want);
    }
    let packet = codec::build_subpacket_chat_filters(1, 0x8765_4321, 0x4000_0010, 0x12_0000);
    assert_eq!(packet[8..12], 0x8765_4321u32.to_le_bytes());
    assert_eq!(packet[12..16], 0x4000_0010u32.to_le_bytes());
    assert_eq!(packet[16..20], 0x12_0000u32.to_le_bytes());
}

/// The login the reference trials ran under: every expansion registered and
/// installed.
fn full_login() -> crate::lobby_client::LoginMasks {
    crate::lobby_client::LoginMasks {
        server: crate::lobby_client::LobbyKey {
            excode_server: 0x0FFF,
            ..Default::default()
        },
        installed: 0x0FFF,
    }
}

fn record(time: u32, byte: u8) -> crate::search_record::SearchRecord {
    crate::search_record::SearchRecord { time, byte }
}

/// What `/seacomup` without a word registers.
const BARE_SEACOMUP: ffxi_proto::map::search_comment::Origin =
    ffxi_proto::map::search_comment::Origin::Slash {
        genre: ffxi_proto::map::search_comment::Genre::Others,
        subtype: ffxi_proto::map::search_comment::Subtype::Other,
    };

/// The search comment packets of the reference trial, sync and session time
/// included (docs/social-status-observations.json).
#[test]
fn search_comment_packets_equal_the_reference_bytes() {
    let tail = "0000000013def56a57494e01ff0f0000ff0f000073000000";
    let empty = codec::build_subpacket_search_comment(
        0x0100,
        &Default::default(),
        full_login(),
        record(0x6af5_de13, 1),
        BARE_SEACOMUP,
    );
    assert_eq!(hex(&empty), format!("e04c0001{}{tail}", "00".repeat(124)));

    let lines = [
        "The quick brown fox jumps over the lazy ".to_owned(),
        String::new(),
        "ccc".to_owned(),
    ];
    let packet = codec::build_subpacket_search_comment(
        0x0100,
        &lines,
        full_login(),
        record(0x6af5_de13, 1),
        BARE_SEACOMUP,
    );
    let mut text = format!("{:<40}{:<40}{:<43}", lines[0], "", "ccc").into_bytes();
    text.push(0);
    assert_eq!(hex(&packet), format!("e04c0001{}{tail}", hex(&text)));
    assert_eq!(packet.len(), 152);
}

/// The account word at 140 is the lobby's 0x05 expansion word, and the word at
/// 144 is the installed mask, not a constant.
#[test]
fn search_comment_carries_the_login_masks() {
    for (registered, features) in [(0x0FF7, 0xFD), (0x0FFF, 0x01)] {
        let login = crate::lobby_client::LoginMasks {
            server: crate::lobby_client::LobbyKey {
                excode_server: registered,
                excode_server2: features,
                key: 0,
            },
            installed: 0x0FFF,
        };
        let packet = codec::build_subpacket_search_comment(
            1,
            &Default::default(),
            login,
            record(0x6ad8_1341, 8),
            BARE_SEACOMUP,
        );
        assert_eq!(packet[139], 8, "the byte does not follow the features");
        assert_eq!(packet[140..144], registered.to_le_bytes());
        assert_eq!(packet[144..148], 0x0FFF_u32.to_le_bytes());
    }
}

/// The menu-origin packets of the recorded reference trial, sync and session
/// time included.
#[test]
fn menu_search_comment_packets_equal_the_reference_bytes() {
    use ffxi_proto::map::search_comment::{Genre, Origin, Subtype};
    let origin = Origin::Menu {
        genre: Genre::ExpParty,
        subtype: Subtype::SeekParty,
    };
    let after_escape = "e04c7e0120202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020207468726565202020202020202020202020202020202020202020202020202020202020202020202020202000000000004113d86a57494e08ff0f0000ff0f000011000000";
    let lines = [String::new(), String::new(), "three".to_owned()];
    let packet = codec::build_subpacket_search_comment(
        0x017e,
        &lines,
        full_login(),
        record(0x6ad8_1341, 8),
        origin,
    );
    assert_eq!(hex(&packet), after_escape);

    let cleanup = "e04cc20100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000004113d86a57494e08ff0f0000ff0f000011000000";
    let empty = codec::build_subpacket_search_comment(
        0x01c2,
        &Default::default(),
        full_login(),
        record(0x6ad8_1341, 8),
        origin,
    );
    assert_eq!(hex(&empty), cleanup);
}

/// The type each genre and subtype row carries, per
/// docs/charts/packet-requests-not-sent.md#search-comment-types.
#[test]
fn each_menu_origin_carries_its_comment_type() {
    use ffxi_proto::map::search_comment::{Genre, Origin, Subtype};
    let kind = |origin| {
        let lines = Default::default();
        let packet =
            codec::build_subpacket_search_comment(1, &lines, full_login(), record(0, 1), origin);
        u32::from_le_bytes(packet[148..152].try_into().unwrap())
    };
    let mut kinds = Vec::new();
    for genre in Genre::ALL {
        let subtypes = genre
            .only_subtype()
            .map_or(Subtype::ALL.to_vec(), |only| vec![only]);
        for subtype in subtypes {
            let sent = kind(Origin::Menu { genre, subtype });
            assert_eq!(Genre::from_comment_type(sent), Some(genre));
            kinds.push(sent);
        }
    }
    assert_eq!(
        kinds,
        [
            0x11, 0x12, 0x13, 0x21, 0x22, 0x23, 0x31, 0x32, 0x33, 0x41, 0x42, 0x43, 0x51, 0x52,
            0x53, 0x61, 0x73
        ]
    );
    assert_eq!(kind(BARE_SEACOMUP), 0x73);
}

/// The reference sent `ea 04 <sync> <mode>` with mode 0 for `/sit`, 1 for
/// `/sit on` and 2 for `/sit off`.
#[test]
fn sit_packet_carries_the_mode_word() {
    for (mode, want) in [
        (HealMode::Toggle, 0u8),
        (HealMode::On, 1),
        (HealMode::Off, 2),
    ] {
        let buf = build_subpacket_sit(0x0014, mode);
        assert_eq!(buf, [0xEA, 0x04, 0x14, 0x00, want, 0, 0, 0]);
    }
}

#[test]
fn camp_packet_layout_matches_server_struct() {
    for (mode, want) in [
        (HealMode::Toggle, 0u32),
        (HealMode::On, 1),
        (HealMode::Off, 2),
    ] {
        let buf = build_subpacket_camp(0xBEEF, mode);
        assert_eq!(buf.len(), 8, "header (4) + body (4)");
        let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
        assert_eq!(
            hdr_word & framing::SUBPACKET_OPCODE_MASK,
            codec::CAMP,
            "opcode in low 9 bits"
        );
        assert_eq!(
            (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
            2,
            "size_words=2"
        );
        assert_eq!(
            u16::from_le_bytes([buf[2], buf[3]]),
            0xBEEF,
            "sync echoed in header"
        );
        assert_eq!(
            u32::from_le_bytes(buf[4..8].try_into().unwrap()),
            want,
            "Mode LE for {mode:?}"
        );
    }
}

#[test]
fn gameok_packet_layout_matches_server_struct() {
    let buf = build_subpacket_gameok(0xBEEF);
    assert_eq!(buf.len(), 12, "header (4) + body (8)");
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::GAMEOK,
        "opcode in low 9 bits"
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        3,
        "size_words=3"
    );
    assert_eq!(
        u16::from_le_bytes([buf[2], buf[3]]),
        0xBEEF,
        "sync echoed in header"
    );
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        0,
        "ClientState must be 0 to pass the server validator"
    );
    assert_eq!(
        u32::from_le_bytes(buf[8..12].try_into().unwrap()),
        0,
        "DebugClientFlg/unused must be 0 to pass the server validator"
    );
}

#[test]
fn battlefield_request_bytes_match_the_reference() {
    let buf = build_subpacket_battlefield_req(3);
    assert_eq!(buf, [0x12, 0x05, 0x03, 0x00, 0, 0, 0, 0]);
}

#[test]
fn equip_inspect_packet_layout_matches_server_struct() {
    let buf = build_subpacket_equip_inspect(0xABCD, 0x1234_5678, 42, 1);
    assert_eq!(buf.len(), 16, "header (4) + body (12)");

    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        codec::EQUIP_INSPECT,
        "opcode in low 9 bits"
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        4,
        "size_words=4"
    );
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        0x1234_5678,
        "UniqueNo LE"
    );
    assert_eq!(
        u32::from_le_bytes(buf[8..12].try_into().unwrap()),
        42,
        "ActIndex zero-extended to u32 LE"
    );
    assert_eq!(buf[12], 1, "Kind=CheckName");
    assert_eq!(&buf[13..16], &[0u8; 3], "padding00");
}

#[test]
fn bazaar_packet_layouts_match_server_structs() {
    // GP_CLI_COMMAND_BAZAAR_LIST (vendor/server/src/map/packets/c2s/0x105_bazaar_list.cpp).
    let list = build_subpacket_bazaar_list(0xABCD, 0x1234_5678, 42);
    assert_eq!(list.len(), 12, "header (4) + body (8)");
    let hdr = u16::from_le_bytes([list[0], list[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::BAZAAR_LIST,
        "opcode BAZAAR_LIST"
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        3,
        "size_words=3"
    );
    assert_eq!(u16::from_le_bytes([list[2], list[3]]), 0xABCD, "sync");
    assert_eq!(
        u32::from_le_bytes(list[4..8].try_into().unwrap()),
        0x1234_5678,
        "UniqueNo LE"
    );
    assert_eq!(u16::from_le_bytes([list[8], list[9]]), 42, "ActIndex LE");
    assert_eq!(&list[10..12], &[0u8; 2], "padding00");

    // GP_CLI_COMMAND_BAZAAR_BUY (vendor/server/src/map/packets/c2s/0x106_bazaar_buy.cpp).
    let buy = build_subpacket_bazaar_buy(0xBEEF, 7, 12);
    assert_eq!(buy.len(), 12, "header (4) + body (8)");
    let hdr = u16::from_le_bytes([buy[0], buy[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::BAZAAR_BUY,
        "opcode BAZAAR_BUY"
    );
    assert_eq!(buy[4], 7, "BazaarItemIndex");
    assert_eq!(&buy[5..8], &[0u8; 3], "padding00");
    assert_eq!(
        u32::from_le_bytes(buy[8..12].try_into().unwrap()),
        12,
        "BuyNum LE"
    );

    // GP_CLI_COMMAND_BAZAAR_EXIT (vendor/server/src/map/packets/c2s/0x104_bazaar_exit.cpp) is header-only.
    let exit = build_subpacket_bazaar_exit(0x0042);
    assert_eq!(exit.len(), 4, "header only");
    let hdr = u16::from_le_bytes([exit[0], exit[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::BAZAAR_EXIT,
        "opcode BAZAAR_EXIT"
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        1,
        "size_words=1"
    );
    assert_eq!(u16::from_le_bytes([exit[2], exit[3]]), 0x0042, "sync");
}

fn opcode_and_words(buf: &[u8]) -> (u16, u16) {
    let hdr = u16::from_le_bytes([buf[0], buf[1]]);
    (
        hdr & framing::SUBPACKET_OPCODE_MASK,
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
    )
}

#[test]
fn own_bazaar_packet_layouts_match_server_structs() {
    use ffxi_proto::map::c2s;
    // GP_CLI_COMMAND_BAZAAR_CLOSE (c2s/0x10b_bazaar_close.h): AllListClearFlg u32 = 0.
    let close = build_subpacket_bazaar_close(0x0101);
    assert_eq!(close.len(), 8);
    assert_eq!(opcode_and_words(&close), (c2s::BAZAAR_CLOSE, 2));
    assert_eq!(u16::from_le_bytes([close[2], close[3]]), 0x0101, "sync");
    assert_eq!(&close[4..8], &[0u8; 4], "AllListClearFlg");

    // GP_CLI_COMMAND_BAZAAR_ITEMSET (c2s/0x10a_bazaar_itemset.h).
    let set = build_subpacket_bazaar_itemset(0x0102, 5, 99_999_999);
    assert_eq!(set.len(), 12);
    assert_eq!(opcode_and_words(&set), (c2s::BAZAAR_ITEMSET, 3));
    assert_eq!(set[4], 5, "ItemIndex");
    assert_eq!(&set[5..8], &[0u8; 3], "padding00");
    assert_eq!(
        u32::from_le_bytes(set[8..12].try_into().unwrap()),
        99_999_999,
        "Price LE"
    );

    // GP_CLI_COMMAND_BAZAAR_OPEN (c2s/0x109_bazaar_open.h) is header-only.
    let open = build_subpacket_bazaar_open(0x0103);
    assert_eq!(open.len(), 4);
    assert_eq!(opcode_and_words(&open), (c2s::BAZAAR_OPEN, 1));

    // GP_CLI_COMMAND_INSPECT_MESSAGE (c2s/0x0de_inspect_message.h): u8[123] + padding.
    let text = [b'a'; 130];
    let message = build_subpacket_bazaar_message(0x0104, &text);
    assert_eq!(message.len(), 128);
    assert_eq!(opcode_and_words(&message), (c2s::INSPECT_MESSAGE, 32));
    assert!(
        message[4..127].iter().all(|b| *b == b'a'),
        "message is cut at 123 bytes"
    );
    assert_eq!(message[127], 0, "padding00");
    let short = build_subpacket_bazaar_message(0x0105, b"Survey");
    assert_eq!(&short[4..10], b"Survey");
    assert!(short[10..].iter().all(|b| *b == 0));
}

#[test]
fn equip_set_packet_layout_matches_server_struct() {
    // GP_CLI_COMMAND_EQUIP_SET (vendor/server/src/map/packets/c2s/0x050_equip_set.h):
    // PropertyItemIndex(u8), EquipKind(u8), Category(u8).
    let buf = build_subpacket_equip_set(0xBEEF, 7, 10, 0);
    assert_eq!(buf.len(), 8, "header (4) + body (4)");
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::EQUIP_SET,
        "opcode EQUIP_SET"
    );
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(buf[4], 7, "PropertyItemIndex = container_index (slotID)");
    assert_eq!(buf[5], 10, "EquipKind = equip_slot (Waist)");
    assert_eq!(buf[6], 0, "Category = container (LOC_INVENTORY)");
}

#[test]
fn equipset_packet_holds_the_count_and_one_entry_per_slot() {
    let entry = |container_index, equip_slot, container| crate::state::EquipSetEntry {
        container_index,
        equip_slot,
        container,
    };
    let buf = build_subpacket_equipset(0xBEEF, &[entry(7, 1, 0), entry(0, 2, 0), entry(3, 5, 8)]);
    assert_eq!(buf.len(), 0x48);
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::EQUIPSET_SET
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        18
    );
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(buf[4..8], [3, 0, 0, 0], "count and padding");
    assert_eq!(buf[8..20], [7, 1, 0, 0, 0, 2, 0, 0, 3, 5, 8, 0]);
    assert!(buf[20..].iter().all(|b| *b == 0));
}

#[test]
fn equipset_packet_stops_at_sixteen_entries() {
    let entries = [crate::state::EquipSetEntry {
        container_index: 1,
        equip_slot: 2,
        container: 0,
    }; 20];
    let buf = build_subpacket_equipset(1, &entries);
    assert_eq!((buf.len(), buf[4]), (0x48, 16));
}

#[test]
fn item_stack_packet_layout_matches_server_struct() {
    // GP_CLI_COMMAND_ITEM_STACK (vendor/server/src/map/packets/c2s/0x03a_item_stack.h):
    // a single u32 Category (container id) after the 4-byte subpacket header.
    let buf = build_subpacket_item_stack(0xCAFE, 0, false).unwrap();
    assert_eq!(buf.len(), 8, "header (4) + Category u32 (4)");
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::ITEM_STACK,
        "opcode ITEM_STACK"
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        2,
        "size_words = 2 (8 bytes)"
    );
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xCAFE, "sync");
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        0,
        "Category = container (LOC_INVENTORY = 0)"
    );

    let buf = build_subpacket_item_stack(0, 1, false).unwrap();
    assert_eq!(u32::from_le_bytes(buf[4..8].try_into().unwrap()), 1);
}

#[test]
fn item_move_packet_layout_matches_server_struct() {
    // GP_CLI_COMMAND_ITEM_MOVE (vendor/server/src/map/packets/c2s/0x029_item_move.h):
    // ItemNum u32, Category1 u8, Category2 u8, ItemIndex1 u8, ItemIndex2 u8.
    let buf = build_subpacket_item_move(0xBEEF, 12, 0, 1, 7, None);
    assert_eq!(buf.len(), 12, "header (4) + ItemNum (4) + 4 bytes");
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::ITEM_MOVE,
        "opcode ITEM_MOVE"
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        3,
        "size_words = 3 (12 bytes)"
    );
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        12,
        "ItemNum = quantity"
    );
    assert_eq!(buf[8], 0, "Category1 = from LOC_INVENTORY");
    assert_eq!(buf[9], 1, "Category2 = to LOC_MOGSAFE");
    assert_eq!(buf[10], 7, "ItemIndex1 = from slot");
    // The server treats ItemIndex2 < 82 as a stack-merge target; 0xFF asks
    // for a free slot (0x029_item_move.cpp process).
    assert_eq!(buf[11], 0xFF, "ItemIndex2 = auto slot");

    let buf = build_subpacket_item_move(0, 1, 2, 0, 3, Some(9));
    assert_eq!(buf[11], 9, "explicit ItemIndex2 = stack merge slot");
}

#[test]
fn item_dump_packet_layout_matches_server_struct() {
    // GP_CLI_COMMAND_ITEM_DUMP (vendor/server/src/map/packets/c2s/0x028_item_dump.h):
    // ItemNum u32, Category u8, ItemIndex u8; packet_system.cpp packetSizeRange
    // accepts exactly sizeof rounded up to four = 12 bytes.
    let buf = build_subpacket_item_dump(0xBEEF, 12, 0, 7);
    assert_eq!(buf.len(), 12, "header (4) + ItemNum (4) + 2 bytes + pad");
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::ITEM_DUMP,
        "opcode ITEM_DUMP"
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        3,
        "size_words = 3 (12 bytes)"
    );
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0xBEEF, "sync");
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        12,
        "ItemNum = quantity"
    );
    assert_eq!(buf[8], 0, "Category = LOC_INVENTORY");
    assert_eq!(buf[9], 7, "ItemIndex = slot");
    assert_eq!(&buf[10..12], &[0, 0], "padding");
}

/// Pins every 0x04D encoding to LSB's PacketValidator rules
/// (vendor/server/src/map/packets/c2s/0x04d_pbx.cpp validate): a field the
/// validator mustEquals is hard-coded, unused numerics are -1, and
/// Result/ResParam1-3 are zero — any drift is a silent server-side drop.
#[test]
fn pbx_packet_layout_matches_lsb_validator() {
    use crate::state::{DeliveryBoxNo, DeliveryBoxOp as Op};
    use ffxi_proto::map::pbx::{boxno, command};

    let fields = |op: &Op| {
        let buf = build_subpacket_pbx(0xBEEF, op);
        assert_eq!(buf.len(), 32, "GP_CLI_COMMAND_PBX is 32 bytes");
        let hdr = u16::from_le_bytes(buf[0..2].try_into().unwrap());
        assert_eq!(
            hdr & framing::SUBPACKET_OPCODE_MASK,
            ffxi_proto::map::c2s::PBX,
            "opcode PBX"
        );
        assert_eq!(
            (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
            8,
            "size_words = 8"
        );
        assert_eq!(&buf[12..16], &[0, 0, 0, 0], "Result/ResParam1-3 zero");
        (
            buf[4],
            buf[5] as i8,
            buf[6] as i8,
            buf[7] as i8,
            i32::from_le_bytes(buf[8..12].try_into().unwrap()),
            buf[16..32].to_vec(),
        )
    };

    let no_name = vec![0u8; 16];

    let (cmd, b, pw, iw, st, name) = fields(&Op::PostOpen);
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::POST_OPEN, boxno::NONE, -1, -1, -1)
    );
    assert_eq!(name, no_name);

    let (cmd, b, pw, iw, st, _) = fields(&Op::Work {
        box_no: DeliveryBoxNo::Incoming,
    });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::WORK, boxno::INCOMING, -1, -1, -1)
    );

    let (cmd, b, pw, iw, st, _) = fields(&Op::Check {
        box_no: DeliveryBoxNo::Outgoing,
    });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::CHECK, boxno::OUTGOING, -1, -1, -1)
    );

    // Recv: BoxNo pinned Incoming, ItemWorkNo pinned 1.
    let (cmd, b, pw, iw, st, _) = fields(&Op::Recv { slot: 3 });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::RECV, boxno::INCOMING, 3, 1, -1)
    );

    let (cmd, b, pw, iw, st, name) = fields(&Op::Set {
        slot: 2,
        inventory_slot: 11,
        quantity: 12,
        recipient: "Atti".into(),
    });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::SET, boxno::OUTGOING, 2, 11, 12)
    );
    assert_eq!(&name[..5], b"Atti\0", "NUL-terminated TargetName");

    let (cmd, b, pw, iw, st, _) = fields(&Op::Send { slot: 2 });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::SEND, boxno::OUTGOING, 2, -1, -1)
    );

    let (cmd, b, pw, ..) = fields(&Op::Cancel { slot: 4 });
    assert_eq!((cmd, b, pw), (command::CANCEL, boxno::OUTGOING, 4));

    let (cmd, b, pw, ..) = fields(&Op::Accept { slot: 5 });
    assert_eq!((cmd, b, pw), (command::ACCEPT, boxno::INCOMING, 5));

    let (cmd, b, pw, ..) = fields(&Op::Reject { slot: 6 });
    assert_eq!((cmd, b, pw), (command::REJECT, boxno::INCOMING, 6));

    let (cmd, b, pw, ..) = fields(&Op::Get {
        box_no: DeliveryBoxNo::Outgoing,
        slot: 7,
    });
    assert_eq!((cmd, b, pw), (command::GET, boxno::OUTGOING, 7));

    let (cmd, b, pw, ..) = fields(&Op::Clear {
        box_no: DeliveryBoxNo::Incoming,
        slot: 0,
    });
    assert_eq!((cmd, b, pw), (command::CLEAR, boxno::INCOMING, 0));

    let (cmd, b, pw, iw, st, name) = fields(&Op::Query {
        recipient: "Nicotine".into(),
    });
    assert_eq!(
        (cmd, b, pw, iw, st),
        (command::QUERY, boxno::NONE, -1, -1, -1)
    );
    assert_eq!(&name[..9], b"Nicotine\0");

    let (cmd, b, ..) = fields(&Op::Confirm);
    assert_eq!((cmd, b), (command::CONFIRM, boxno::NONE));

    let (cmd, b, ..) = fields(&Op::DeliOpen);
    assert_eq!((cmd, b), (command::DELI_OPEN, boxno::NONE));

    // PostClose: BoxNo pinned None regardless of which box is closing.
    let (cmd, b, ..) = fields(&Op::PostClose {
        box_no: DeliveryBoxNo::Outgoing,
    });
    assert_eq!((cmd, b), (command::POST_CLOSE, boxno::NONE));

    // A 15-char name (FFXI max) still leaves its NUL terminator in place.
    let (.., name) = fields(&Op::Query {
        recipient: "Abcdefghijklmnop".into(),
    });
    assert_eq!(name[15], 0, "TargetName[15] stays NUL");
}

#[test]
fn item_stack_throttle_is_per_container() {
    use std::time::{Duration, Instant};
    let mut last = std::collections::HashMap::new();
    let t0 = Instant::now();
    assert!(item_stack_allowed(&mut last, 0, t0), "first send passes");
    assert!(
        !item_stack_allowed(&mut last, 0, t0 + Duration::from_millis(500)),
        "second within the interval is throttled"
    );
    assert!(
        item_stack_allowed(&mut last, 1, t0 + Duration::from_millis(500)),
        "a different container is independent"
    );
    assert!(
        item_stack_allowed(&mut last, 0, t0 + ITEM_STACK_MIN_INTERVAL),
        "passes again once the interval has elapsed"
    );
}

#[test]
fn item_stack_interval_clears_server_window() {
    // LSB trips at faster than 1/sec; the client margin must stay >= 1s.
    assert!(ITEM_STACK_MIN_INTERVAL >= std::time::Duration::from_secs(1));
}

#[test]
fn equip_set_unequip_uses_zero_slot_index() {
    // LSB unequips a slot when PropertyItemIndex (slotID) is 0, regardless of
    // container: vendor/server/src/map/utils/charutils.cpp EquipItem
    // ("slotID of zero = unequip"). The re-select-to-unequip path encodes this.
    let buf = build_subpacket_equip_set(0, 0, 10, 0);
    assert_eq!(buf[4], 0, "slotID 0 = unequip");
    assert_eq!(buf[5], 10, "still targets the equip slot being cleared");
}

#[test]
fn item_use_with_nonzero_category_writes_full_u32() {
    let buf = build_subpacket_item_use(0, 0, 0, 8, 0);
    assert_eq!(
        u32::from_le_bytes(buf[16..20].try_into().unwrap()),
        8,
        "Category u32 LE"
    );
}

/// The s2c 0x017 data word of an Assist line is mastery rank then mentor rank.
#[test]
fn chat_std_decoder_prefixes_the_assist_rank_icon() {
    use ffxi_proto::assist_channel::RankIcon;
    use ffxi_proto::map::chat_kind as k;
    let decode = |kind: u8, attr: u8, ranks: [u8; 2]| {
        let mut body = vec![0u8; 4 + 15];
        body[..4].copy_from_slice(&[kind, attr, ranks[0], ranks[1]]);
        body[4..9].copy_from_slice(b"Daisy");
        body.extend_from_slice(b"hi\0");
        decode_chat_std(&body, &ffxi_proto::autotranslate::FrozenNames)
            .expect("well-formed body")
            .sender
    };
    let marker = RankIcon::new(2, 6).marker();
    assert_eq!(decode(k::ASSIST_J, 0, [6, 2]), format!("{marker}Daisy"));
    assert_eq!(decode(k::ASSIST_E, 1, [6, 2]), format!("[GM]{marker}Daisy"));
    assert_eq!(decode(k::ASSIST_J, 0, [0, 0]), "Daisy");
    assert_eq!(decode(k::SAY, 0, [6, 2]), "Daisy");
}

#[test]
fn chat_std_decoder_maps_each_channel() {
    use ffxi_proto::map::chat_kind as k;
    let cases = [
        (k::SAY, ChatChannel::Say),
        (k::SHOUT, ChatChannel::Shout),
        (k::TELL, ChatChannel::Tell),
        (k::PARTY, ChatChannel::Party),
        (k::LINKSHELL, ChatChannel::Linkshell),
        (k::YELL, ChatChannel::Yell),
        (k::UNITY, ChatChannel::Unity),
        (k::ASSIST_J, ChatChannel::AssistJ),
        (k::ASSIST_E, ChatChannel::AssistE),
        (
            k::SYSTEM_1,
            ChatChannel::GameMessage {
                log_mode: Some(200),
            },
        ),
        (
            k::SYSTEM_2,
            ChatChannel::GameMessage {
                log_mode: Some(200),
            },
        ),
        (
            k::SYSTEM_3,
            ChatChannel::GameMessage {
                log_mode: Some(121),
            },
        ),
        (k::EMOTION, ChatChannel::Emote),
        (k::NS_PARTY, ChatChannel::Party),
        (k::LINKSHELL2, ChatChannel::Linkshell2),
        (200u8, ChatChannel::Other),
    ];
    for (kind, expected) in cases {
        let mut body = vec![0u8; 4 + 15];
        body[0] = kind;
        body.extend_from_slice(b"Hello there");
        body.push(0);
        let line = decode_chat_std(&body, &ffxi_proto::autotranslate::FrozenNames)
            .expect("decoder accepts well-formed body");
        assert_eq!(line.channel, expected, "kind {kind} → {expected:?}");
        assert_eq!(line.text, "Hello there");
    }
}

#[test]
fn chat_std_decoder_extracts_sender_and_message() {
    let mut body = vec![0u8; 4 + 15];
    body[0] = ffxi_proto::map::chat_kind::SAY;
    body[4..10].copy_from_slice(b"Sylvie");

    body.extend_from_slice(b"hi all");
    body.push(0);
    let line = decode_chat_std(&body, &ffxi_proto::autotranslate::FrozenNames).unwrap();
    assert_eq!(line.sender, "Sylvie");
    assert_eq!(line.text, "hi all");
    assert_eq!(line.channel, ChatChannel::Say);
}

#[test]
fn chat_std_attr_tags_gm_caps_text_and_drops_message_references() {
    let build = |attr: u8, text: &[u8]| {
        let mut body = vec![0u8; 4 + 15];
        body[0] = ffxi_proto::map::chat_kind::SAY;
        body[1] = attr;
        body[4..10].copy_from_slice(b"Sylvie");
        body.extend_from_slice(text);
        body.push(0);
        decode_chat_std(&body, &ffxi_proto::autotranslate::FrozenNames)
    };
    assert_eq!(build(0x01, b"hi").unwrap().sender, "[GM]Sylvie");
    assert_eq!(build(0x00, b"hi").unwrap().sender, "Sylvie");
    // Bits other than 0 and 3 are never tested.
    assert_eq!(build(0x16, b"hi").unwrap().sender, "Sylvie");
    assert_eq!(build(0, &[b'a'; 200]).unwrap().text.len(), 150);
    assert!(build(0x08, b"short").is_none());
    assert!(build(0x08, &[b'a'; 60]).is_none());
}

#[test]
fn chat_std_decoder_rejects_truncated_body() {
    assert!(decode_chat_std(&[0u8; 5], &ffxi_proto::autotranslate::FrozenNames).is_none());
    assert!(decode_chat_std(&[0u8; 18], &ffxi_proto::autotranslate::FrozenNames).is_none());
    assert!(decode_chat_std(&[0u8; 19], &ffxi_proto::autotranslate::FrozenNames).is_some());
}

fn chat_std_body(kind: u8, sender: &str, message: &str) -> Vec<u8> {
    let mut body = vec![0u8; 4 + 15];
    body[0] = kind;
    let s = sender.as_bytes();
    body[4..4 + s.len()].copy_from_slice(s);
    body.extend_from_slice(message.as_bytes());
    body.push(0);
    body
}

#[test]
fn ns_chat_kind_blanks_sender() {
    // NS_SAY carries a sender name in the packet (server contract). The decoder
    // drops it so the HUD omits the prefix. Unverified lead: does the reference
    // show the text unattributed?
    let body = chat_std_body(
        ffxi_proto::map::chat_kind::NS_SAY,
        "Oldman",
        "You can set this.",
    );
    let line = decode_chat_std(&body, &ffxi_proto::autotranslate::FrozenNames).unwrap();
    assert_eq!(line.sender, "");
    assert_eq!(line.text, "You can set this.");
    assert_eq!(line.channel, ChatChannel::Say);
    // A plain SAY from the same NPC keeps its attribution.
    let say = chat_std_body(ffxi_proto::map::chat_kind::SAY, "Oldman", "hi");
    assert_eq!(
        decode_chat_std(&say, &ffxi_proto::autotranslate::FrozenNames)
            .unwrap()
            .sender,
        "Oldman"
    );
}

fn gm_prompt(text: &str) -> Option<Option<kuluu_snapshot::GmTellPrompt>> {
    let body = chat_std_body(MESSAGE_GMPROMPT, "Oldman", text);
    decode_gm_prompt(&body, &ffxi_proto::autotranslate::FrozenNames)
}

#[test]
fn gm_prompt_decodes_quoted_and_plain_tokens_from_any_sender() {
    let quoted = gm_prompt(r#""Set this as your current home point?""Yes""No""#)
        .flatten()
        .expect("prompt");
    assert_eq!(quoted.sender, "Oldman");
    assert_eq!(quoted.title, "Set this as your current home point?");
    assert_eq!(quoted.choices, ["Yes", "No"]);
    let plain = gm_prompt("Survey Yes\t\"No thanks\"")
        .flatten()
        .expect("prompt");
    assert_eq!(plain.title, "Survey");
    assert_eq!(plain.choices, ["Yes", "No thanks"]);
}

#[test]
fn gm_prompt_keeps_eight_choices_and_needs_one() {
    let many = gm_prompt("T 1 2 3 4 5 6 7 8 9").flatten().expect("prompt");
    assert_eq!(many.choices.len(), 8);
    assert_eq!(gm_prompt("Title"), Some(None));
    assert_eq!(gm_prompt(r#""""Yes""#), Some(None));
    let say = chat_std_body(0, "Oldman", "Survey Yes No");
    assert!(decode_gm_prompt(&say, &ffxi_proto::autotranslate::FrozenNames).is_none());
}

// Mirror the server's HandleCustomMenu extraction (luautils.cpp NA path):
// find `: Result (`, take the tail, drop the trailing `)`.
fn server_extract_result(selection: &str) -> Option<String> {
    let pos = selection.find(GM_TELL_RESULT_MARKER)?;
    let mut tail = selection[pos + GM_TELL_RESULT_MARKER.len()..].to_string();
    tail.pop(); // trailing ')'
    Some(tail)
}

#[test]
fn the_earlier_custom_menu_command_still_answers_the_prompt() {
    let reply = |json: &str| {
        let Ok(AgentCommand::CustomMenuRespond { title, option }) = serde_json::from_str(json)
        else {
            panic!("custom_menu_respond");
        };
        let AgentCommand::GmTellAnswer {
            sender,
            title,
            outcome,
        } = custom_menu_answer(title, option)
        else {
            panic!("gm_tell_answer");
        };
        assert_eq!(sender, CUSTOM_MENU_SENDER);
        gm_tell_reply("Zeid", &title, &outcome)
    };
    assert_eq!(
        reply(r#"{"cmd":"custom_menu_respond","title":"GM","option":"Yes"}"#),
        "GMTELL(Zeid): Question(GM): Result (Yes)"
    );
    assert_eq!(
        reply(r#"{"cmd":"custom_menu_respond","title":"GM","option":null}"#),
        "GMTELL(Zeid): Question(GM): Result (Canceled.)"
    );
}

#[test]
fn gm_tell_reply_text_for_pick_cancel_and_full_slots() {
    use kuluu_snapshot::GmTellOutcome;
    let pick = gm_tell_reply("Zeid", "Survey", &GmTellOutcome::Picked("Yes".into()));
    assert_eq!(pick, "GMTELL(Zeid): Question(Survey): Result (Yes)");
    assert_eq!(server_extract_result(&pick).as_deref(), Some("Yes"));
    let cancel = gm_tell_reply("Zeid", "Survey", &GmTellOutcome::Canceled);
    assert_eq!(cancel, "GMTELL(Zeid): Question(Survey): Result (Canceled.)");
    assert_eq!(
        server_extract_result(&cancel).as_deref(),
        Some(GM_TELL_CANCEL)
    );
    assert_eq!(
        gm_tell_reply("Zeid", "Survey", &GmTellOutcome::SlotsFull),
        "Currently four GMTELL's have been received. This GMTELL was invalidated."
    );
}

#[test]
fn system_message_substitutes_seconds() {
    let raw = "Executing logout in <seconds> seconds. Cancel healing to remain logged in.";
    let s = substitute_system_placeholders(raw, 30, 0);
    assert_eq!(
        s,
        "Executing logout in 30 seconds. Cancel healing to remain logged in.",
    );
}

#[test]
fn system_message_unknown_id_falls_through() {
    let line = build_system_message_line(decode::SystemMessage {
        para: 7,
        para2: 42,
        message_id: 0xBEEF,
    });
    assert!(line.text.contains("msg #48879"), "{}", line.text);
    assert!(line.text.contains("para=7,42"), "{}", line.text);
    assert_eq!(line.channel, ChatChannel::Debug);
}

#[test]
fn system_message_executing_logout_full_line() {
    let line = build_system_message_line(decode::SystemMessage {
        para: 25,
        para2: 0,
        message_id: 7,
    });
    assert!(
        line.text.starts_with("Executing logout in 25 seconds."),
        "{}",
        line.text
    );
    assert!(matches!(line.channel, ChatChannel::System));
}

#[test]
pub(super) fn bootstrap_acceptance_contract() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            for scenario in [
                BootstrapReply::Silent,
                BootstrapReply::MalformedLogin,
                BootstrapReply::OtherLoginWithSelfPosition,
                BootstrapReply::SelfPositionOnly,
                BootstrapReply::SelfLogin,
                BootstrapReply::DelayedSelfLogin,
            ] {
                bootstrap_scenario(scenario).await;
            }
        });
}

const FIXTURE_PLAYER_PINNED: u32 = 17_455_719;
const FIXTURE_SEED: [u8; 20] = [0; 20];
const FIXTURE_POSITION: [f32; 3] = [2.15, -2.1, 3.25];
const BOOTSTRAP_DATAGRAMS: usize = 1;

/// The login resend task (retry word 1) may add datagrams to the bootstrap
/// while a fake server stays silent; fixtures count only the bootstrap and
/// post-bootstrap traffic.
fn is_login_resend(datagram: &[u8]) -> bool {
    let word = framing::FFXI_HEADER_SIZE + 6;
    datagram.len() == map_client::BOOTSTRAP_DATAGRAM_SIZE && datagram[word..word + 2] == [1, 0]
}
const FIXTURE_CASE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

/// The sub-packets the map server takes from one client datagram: those above
/// the datagram number it took last and not above this one
/// (vendor/server/src/map/map_networking.cpp MapNetworking::parse). `taken`
/// then holds this datagram's number, which the reply acknowledges.
fn server_takes<'a>(datagram: &'a [u8], taken: &mut u16) -> Vec<framing::SubPacket<'a>> {
    let number = framing::Header::read(&datagram[..framing::FFXI_HEADER_SIZE]).id_and_size;
    let packets = framing::walk_sub_packets(&datagram[framing::FFXI_HEADER_SIZE..])
        .flatten()
        .filter(|packet| packet.sequence > *taken && packet.sequence <= number)
        .collect();
    *taken = number;
    packets
}

/// Sends `packets` as the server does, with the number of their datagram in each sub-packet.
async fn server_sends(peer: &MapClient, packets: &[u8], number: u16, ack: u16) {
    let mut packets = packets.to_vec();
    crate::inbound_injection::number_sub_packets(&mut packets, number.to_le_bytes());
    peer.send_encrypted(&packets, number, ack).await.unwrap();
}

fn fixture_packet(opcode: u16, body: &[u8]) -> Vec<u8> {
    let words = framing::subpacket_size_words(body.len() + framing::SUBPACKET_HEADER_SIZE);
    let mut out = build_subpacket_header(opcode, words, 1).to_vec();
    out.extend(body);
    out
}

/// A self 0x00A / 0x00D body (vendor/server/src/map/packets/s2c/0x00a_login.cpp):
/// unique_no, send flags, and the three position floats in wire order
/// (x, height, north).
fn login_fixture_body(player: u32, position: [f32; 3]) -> Vec<u8> {
    const LOGIN_BODY_LEN: usize = 48;
    const SEND_FLAGS: usize = 6;
    const POSITION_X: usize = 8;
    const POSITION_HEIGHT: usize = 12;
    const POSITION_NORTH: usize = 16;
    let mut body = vec![0; LOGIN_BODY_LEN];
    body[..4].copy_from_slice(&player.to_le_bytes());
    body[SEND_FLAGS] = 1;
    for (offset, value) in [POSITION_X, POSITION_HEIGHT, POSITION_NORTH]
        .into_iter()
        .zip(position)
    {
        body[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    body
}

fn fixture_config() -> Config {
    Config {
        search_port: crate::search_client::SEARCH_PORT,
        server: "127.0.0.1".into(),
        map_host_override: None,
        auth_port: 0,
        data_port: 0,
        view_port: 0,
        user: "bootstrap-fixture".into(),
        password: String::new(),
        char_selection: CharSelection::Id(FIXTURE_PLAYER_PINNED),
        initial_state: None,
        playonline_session: None,
        event_end: EventEndPolicy::PlayerDrivenWithDevRelease,
        dat_root: None,
        casting_time: Default::default(),
        music: Default::default(),
        event_ground: Default::default(),
        style_lock: Default::default(),
        job_mastery: Default::default(),
        background_aspect: Default::default(),
        chocobo_race_data: None,
    }
}

fn fixture_bootstrap() -> BootstrapArgs<'static> {
    BootstrapArgs {
        char_id: FIXTURE_PLAYER_PINNED,
        char_name: "Bootstrap",
        account_name: "bootstrap-fixture",
        ticket: [0; 16],
        version: 0,
        platform: *b"WIN\0",
        cli_lang: 0,
    }
}

#[derive(Debug, Clone, Copy)]
enum BootstrapReply {
    Silent,
    MalformedLogin,
    OtherLoginWithSelfPosition,
    SelfPositionOnly,
    SelfLogin,
    DelayedSelfLogin,
}

/// Drives one bootstrap scenario against a fake map server. The bootstrap
/// does not gate on the s2c 0x00A LOGIN (vendor/server/src/map/packets/s2c/0x00a_login.cpp);
/// it is tracked for voyage timing and processed opportunistically, so a
/// requested disconnect completes cleanly regardless of the scenario, and the
/// fake server's cooperation drives its behavior, not the acceptance. The
/// session claims InZone / blowfish-Accepted and seeds a position only when
/// a self position seed lands, so acceptance is pinned by the saw_in_zone /
/// saw_accepted / saw_seed assertions below. Both map clients bind an
/// ephemeral local port so tests do not inherit the FFXI_MAP_LOCAL_PORT
/// Docker/WSL2 DNAT pin, which would collide on the pinned port. Post-
/// bootstrap packets (GROUP_LIST_REQ, CLISTATUS) are sent unconditionally, so
/// every scenario sends more than the two bootstraps.
async fn bootstrap_scenario(scenario: BootstrapReply) {
    use ffxi_proto::map::s2c;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use std::time::Duration;

    const PLAYER: u32 = FIXTURE_PLAYER_PINNED;
    const SEED: [u8; 20] = FIXTURE_SEED;
    const POSITION: [f32; 3] = FIXTURE_POSITION;
    const EXPECTED_BOOTSTRAPS: usize = BOOTSTRAP_DATAGRAMS;
    const CASE_TIMEOUT: Duration = FIXTURE_CASE_TIMEOUT;
    const DELAYED_LOGIN: Duration = Duration::from_millis(900);

    let packet = fixture_packet;
    let server_cooperates = matches!(
        scenario,
        BootstrapReply::SelfLogin | BootstrapReply::DelayedSelfLogin
    );
    let position_seeded = matches!(
        scenario,
        BootstrapReply::OtherLoginWithSelfPosition
            | BootstrapReply::SelfPositionOnly
            | BootstrapReply::SelfLogin
            | BootstrapReply::DelayedSelfLogin
    );
    let self_body = login_fixture_body(PLAYER, POSITION);
    let login = packet(s2c::LOGIN, &self_body);
    let self_position = packet(s2c::CHAR_PC, &self_body);
    let initial = match scenario {
        BootstrapReply::Silent => None,
        BootstrapReply::MalformedLogin => Some(packet(s2c::LOGIN, &[0; 4])),
        BootstrapReply::OtherLoginWithSelfPosition => {
            let mut wrong = self_body.clone();
            wrong[..4].copy_from_slice(&(PLAYER + 1).to_le_bytes());
            let mut payload = packet(s2c::LOGIN, &wrong);
            payload.extend(&self_position);
            Some(payload)
        }
        BootstrapReply::SelfPositionOnly | BootstrapReply::DelayedSelfLogin => Some(self_position),
        BootstrapReply::SelfLogin => Some(login.clone()),
    };
    // A server that never answers the bootstrap has not placed the character,
    // so the zone-in requests wait for its first datagram.
    let answered = initial.is_some();
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let outgoing = Arc::new(AtomicUsize::new(0));
    let observed = outgoing.clone();
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer = None;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            let count = observed.fetch_add(1, Ordering::SeqCst) + 1;
            if count <= EXPECTED_BOOTSTRAPS {
                assert_eq!(size, map_client::BOOTSTRAP_DATAGRAM_SIZE);
                let payload = &bytes[framing::FFXI_HEADER_SIZE
                    ..framing::FFXI_HEADER_SIZE + map_client::GP_CLI_LOGIN_SIZE];
                let sent = framing::walk_sub_packets(payload).next().unwrap().unwrap();
                assert_eq!(sent.opcode, ffxi_proto::map::c2s::LOGIN);
            }
            if count == 1 {
                peer = Some(
                    MapClient::connect_with_local(client, SEED, "0.0.0.0:0")
                        .await
                        .unwrap(),
                );
                if let Some(ref payload) = initial {
                    peer.as_ref()
                        .unwrap()
                        .send_encrypted(payload, 1, 0)
                        .await
                        .unwrap();
                }
                if matches!(scenario, BootstrapReply::DelayedSelfLogin) {
                    tokio::time::sleep(DELAYED_LOGIN).await;
                    peer.as_ref()
                        .unwrap()
                        .send_encrypted(&login, 2, 0)
                        .await
                        .unwrap();
                }
            } else if !matches!(scenario, BootstrapReply::Silent) {
                if server_cooperates {
                    peer.as_ref()
                        .unwrap()
                        .send_encrypted(&[], count as u16 + 1, 0)
                        .await
                        .unwrap();
                } else {
                    server.send_to(&[0], client).await.unwrap();
                }
            }
        }
    });
    let mut map = MapClient::connect_with_local(address, SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    let _auth = crate::auth_client::AuthSession {
        account_id: 1,
        session_hash: [0; 16],
        auth_code: crate::auth_client::LobbyAuthCode::NONE,
        playonline: None,
    };
    let bootstrap = fixture_bootstrap();
    let (commands, mut command_rx) = mpsc::channel(1);
    commands.send(AgentCommand::Disconnect).await.unwrap();
    let (events, mut event_rx) = crate::event_bus::EventSender::channel(256);
    let outcome = tokio::time::timeout(
        CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await
    .expect("bootstrap must complete within its bounded deadline");
    tokio::task::yield_now().await;
    // The fake counts the zone-in datagram only after the I/O driver wakes it.
    // On a loaded host one yield is not enough, so wait a bounded time for it.
    let settle_until = tokio::time::Instant::now() + Duration::from_secs(2);
    while answered
        && outgoing.load(Ordering::SeqCst) <= EXPECTED_BOOTSTRAPS
        && tokio::time::Instant::now() < settle_until
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    if matches!(scenario, BootstrapReply::DelayedSelfLogin) {
        // The fake server sleeps while it holds the delayed login. The zone-in
        // requests go out in one datagram, so the session now ends before the
        // fake reads any of them; let it count what the session sent.
        tokio::time::sleep(DELAYED_LOGIN + Duration::from_millis(300)).await;
    }
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.is_ok(), "{scenario:?}: {outcome:?}");
    let mut saw_in_zone = false;
    let mut saw_accepted = false;
    let mut saw_seed = false;
    while let Ok(event) = event_rx.try_recv() {
        match event {
            AgentEvent::StageChanged {
                stage: Stage::InZone,
            } => saw_in_zone = true,
            AgentEvent::Diagnostics { diagnostics } => {
                saw_accepted |= diagnostics.blowfish_status == Some(BlowfishStatus::Accepted);
            }
            AgentEvent::EntityUpserted {
                entity,
                pos_present: true,
            } if entity.id == PLAYER => {
                saw_seed |= entity.pos
                    == Vec3 {
                        x: POSITION[0],
                        y: POSITION[2],
                        z: POSITION[1],
                    };
            }
            _ => {}
        }
    }
    assert_eq!(saw_in_zone, position_seeded, "{scenario:?}");
    assert_eq!(saw_accepted, position_seeded, "{scenario:?}");
    assert_eq!(saw_seed, position_seeded, "{scenario:?}");
    assert_eq!(
        outgoing.load(Ordering::SeqCst) > EXPECTED_BOOTSTRAPS,
        answered,
        "{scenario:?}: zone-in requests follow the bootstraps only after a reply"
    );
}

/// The map server ignores a login that beats its pending session, as LSB
/// does (`recv_parse` logs "no session or pending session"). The session
/// must recover through the retry-1 resend and reach the self position seed.
#[test]
pub(super) fn login_race_recovers_through_the_resend() {
    use ffxi_proto::map::s2c;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let self_position = fixture_packet(
                s2c::CHAR_PC,
                &login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION),
            );
            let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let address = server.local_addr().unwrap();
            let ignored = Arc::new(AtomicUsize::new(0));
            let resends = Arc::new(AtomicUsize::new(0));
            let (ignored_seen, resends_seen) = (ignored.clone(), resends.clone());
            let fake = tokio::spawn(async move {
                let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
                let mut peer: Option<MapClient> = None;
                let mut stamp = 1u16;
                loop {
                    let (size, client) = server.recv_from(&mut bytes).await.unwrap();
                    let datagram = &bytes[..size];
                    if size == map_client::BOOTSTRAP_DATAGRAM_SIZE && !is_login_resend(datagram) {
                        ignored_seen.fetch_add(1, Ordering::SeqCst);
                        continue;
                    }
                    if is_login_resend(datagram) {
                        resends_seen.fetch_add(1, Ordering::SeqCst);
                        if peer.is_none() {
                            let connected =
                                MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                                    .await
                                    .unwrap();
                            connected
                                .send_encrypted(&self_position, stamp, 0)
                                .await
                                .unwrap();
                            peer = Some(connected);
                        }
                        continue;
                    }
                    stamp = stamp.wrapping_add(1);
                    peer.as_ref()
                        .unwrap()
                        .send_encrypted(&[], stamp, 0)
                        .await
                        .unwrap();
                }
            });
            let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
                .await
                .unwrap();
            let cfg = fixture_config();
            let bootstrap = fixture_bootstrap();
            let (commands, mut command_rx) = mpsc::channel(1);
            commands.send(AgentCommand::Disconnect).await.unwrap();
            let (events, mut event_rx) = crate::event_bus::EventSender::channel(256);
            let outcome = tokio::time::timeout(
                FIXTURE_CASE_TIMEOUT,
                run_map_session(
                    MapSessionArgs {
                        cfg: &cfg,
                        bootstrap: &bootstrap,
                        cert_sha256: None,
                        iteration: 1,
                        world_name: "",
                        login: Default::default(),
                        spawn_fallback: None,
                        event_tx: &events,
                        spell_table: None,
                        spell_metadata: SpellMetadata::Missing,
                        event_work: Default::default(),
                        emote_files: Default::default(),
                        main_job: Default::default(),
                    },
                    &mut map,
                    &mut command_rx,
                    &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
                    &mut ChatReceiptScope::new(true),
                ),
            )
            .await
            .expect("the session ends within its bounded deadline");
            fake.abort();
            assert!(
                fake.await.unwrap_err().is_cancelled(),
                "fake map server panicked"
            );
            assert!(outcome.is_ok(), "{outcome:?}");
            assert_eq!(ignored.load(Ordering::SeqCst), 1, "one retry-0 login");
            assert_eq!(
                resends.load(Ordering::SeqCst),
                1,
                "the first answer stops the resends"
            );
            assert!(map.login_answered());
            let mut saw_in_zone = false;
            let mut saw_seed = false;
            while let Ok(event) = event_rx.try_recv() {
                match event {
                    AgentEvent::StageChanged {
                        stage: Stage::InZone,
                    } => saw_in_zone = true,
                    AgentEvent::EntityUpserted {
                        entity,
                        pos_present: true,
                    } if entity.id == FIXTURE_PLAYER_PINNED => {
                        saw_seed |= entity.pos
                            == Vec3 {
                                x: FIXTURE_POSITION[0],
                                y: FIXTURE_POSITION[2],
                                z: FIXTURE_POSITION[1],
                            };
                    }
                    _ => {}
                }
            }
            assert!(saw_in_zone, "the resend reaches InZone");
            assert!(saw_seed, "the resend reaches the self position seed");
        });
}

#[test]
pub(super) fn bootstrap_enterzone_contract() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(enterzone_in_gameok_reply());
}

/// LSB answers 0x00C GAMEOK with 0x008 ENTERZONE (vendor/server/src/map/packets/
/// c2s/0x00c_gameok.cpp GP_CLI_COMMAND_GAMEOK::process), which the bootstrap's
/// post-send drain consumes before the keepalive loop exists. The loop must
/// still send exactly one 0x011 ZONE_TRANSITION and then 0x01A SendResRdy,
/// the request LSB spawns the Mog House Moogle on (SpawnConditionalNPCs).
/// Both map clients bind an ephemeral local port so the test does not inherit
/// the FFXI_MAP_LOCAL_PORT Docker/WSL2 DNAT pin, which would make both sides
/// of the loopback bind the same port.
async fn enterzone_in_gameok_reply() {
    use ffxi_proto::map::{c2s, s2c};
    use std::sync::{Arc, Mutex};

    const ACTION_ID: std::ops::Range<usize> = 6..8;
    let send_res_rdy = crate::state::ActionKind::SendResRdy.action_id();

    let login = fixture_packet(
        s2c::LOGIN,
        &login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION),
    );
    let enterzone = fixture_packet(s2c::ENTERZONE, &[0; 4]);
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let sent: Arc<Mutex<Vec<(u16, u16)>>> = Arc::new(Mutex::new(Vec::new()));
    let observed = sent.clone();
    let (commands, mut command_rx) = mpsc::channel(1);
    let release = commands.clone();
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0usize;
        let mut released = false;
        let mut taken = 0;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let connected = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                connected.send_encrypted(&login, 1, 0).await.unwrap();
                peer = Some(connected);
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            for sub in server_takes(&datagram, &mut taken) {
                // For 0x053 the second field is its mode byte, for 0x11B its flag.
                let action = if sub.opcode == c2s::ACTION {
                    u16::from_le_bytes(sub.data[ACTION_ID].try_into().unwrap())
                } else if sub.opcode == c2s::LOCK_STYLE {
                    u16::from(sub.data[1])
                } else if sub.opcode == c2s::JOB_MASTERY_DISPLAY {
                    u16::from(sub.data[0])
                } else {
                    0
                };
                observed.lock().unwrap().push((sub.opcode, action));
            }
            let stamp = (count - 1) as u16;
            let reply: &[u8] = if count == BOOTSTRAP_DATAGRAMS + 1 {
                &enterzone
            } else {
                &[]
            };
            server_sends(peer, reply, stamp, taken).await;
            let done = observed
                .lock()
                .unwrap()
                .iter()
                .any(|&(opcode, action)| opcode == c2s::ACTION && action == send_res_rdy);
            if done && !released {
                released = true;
                let _ = release.send(AgentCommand::Disconnect).await;
            }
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    cfg.style_lock.set(FIXTURE_PLAYER_PINNED, true);
    cfg.job_mastery.set(FIXTURE_PLAYER_PINNED, false);
    let _auth = crate::auth_client::AuthSession {
        account_id: 1,
        session_hash: [0; 16],
        auth_code: crate::auth_client::LobbyAuthCode::NONE,
        playonline: None,
    };
    let bootstrap = fixture_bootstrap();
    let (events, _event_rx) = crate::event_bus::EventSender::channel(256);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await
    .expect("a bootstrap 0x008 must still lead to 0x011 and SendResRdy");
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.is_ok(), "{outcome:?}");
    let sent = sent.lock().unwrap().clone();
    let gameok = sent
        .iter()
        .position(|&(opcode, _)| opcode == c2s::GAMEOK)
        .expect("GAMEOK");
    let transitions: Vec<usize> = sent
        .iter()
        .enumerate()
        .filter(|(_, &(opcode, _))| opcode == c2s::ZONE_TRANSITION)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(transitions.len(), 1, "one 0x011 per zone-in: {sent:?}");
    let res_rdy = sent
        .iter()
        .position(|&(opcode, action)| opcode == c2s::ACTION && action == send_res_rdy)
        .expect("SendResRdy");
    assert!(
        gameok < transitions[0] && transitions[0] < res_rdy,
        "GAMEOK, then ZONE_TRANSITION, then SendResRdy: {sent:?}"
    );
    let style_locks: Vec<(usize, u16)> = sent
        .iter()
        .enumerate()
        .filter(|(_, &(opcode, _))| opcode == c2s::LOCK_STYLE)
        .map(|(index, &(_, mode))| (index, mode))
        .collect();
    let unity = sent
        .iter()
        .position(|&(opcode, _)| opcode == c2s::UNITY_CHAT_SETTING)
        .expect("0x118");
    assert_eq!(
        style_locks
            .iter()
            .map(|&(_, mode)| mode)
            .collect::<Vec<_>>(),
        [u16::from(ffxi_proto::map::style_lock::ON_SILENT)],
        "one 0x053 with the saved lock on: {sent:?}"
    );
    assert!(
        unity < style_locks[0].0 && style_locks[0].0 < res_rdy,
        "0x053 goes after 0x118 and before 0x01A: {sent:?}"
    );
    let job_mastery: Vec<(usize, u16)> = sent
        .iter()
        .enumerate()
        .filter(|(_, &(opcode, _))| opcode == c2s::JOB_MASTERY_DISPLAY)
        .map(|(index, &(_, flag))| (index, flag))
        .collect();
    assert_eq!(
        job_mastery
            .iter()
            .map(|&(_, flag)| flag)
            .collect::<Vec<_>>(),
        [0],
        "one 0x11B with the saved flag off: {sent:?}"
    );
    assert!(
        unity < job_mastery[0].0 && job_mastery[0].0 < style_locks[0].0,
        "0x11B goes after 0x118 and before 0x053: {sent:?}"
    );
}

#[test]
fn a_slow_zone_load_still_completes_the_zone_in() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            // 250 ms and 2 s land inside the bootstrap drain; 8.6 s outlasts it.
            for delay_ms in [250, 2_000, 8_600] {
                slow_zone_load(std::time::Duration::from_millis(delay_ms)).await;
            }
        });
}

/// After a zone change the previous zone's last datagram can arrive under the
/// old key, and a slow zone load delays the server's first zone-in datagram.
/// The server ignores GAMEOK until that load ends. The session must send
/// GAMEOK once, after the zone-in datagram and with its ack, then send one
/// 0x011 and claim InZone once.
async fn slow_zone_load(delay: std::time::Duration) {
    use ffxi_proto::map::{c2s, s2c};
    use std::sync::{Arc, Mutex};

    const OLD_SEED: [u8; 20] = [7; 20];
    const LOGIN_STAMP: u16 = 1;

    let login = fixture_packet(
        s2c::LOGIN,
        &login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION),
    );
    let enterzone = fixture_packet(s2c::ENTERZONE, &[0; 4]);
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    // (opcode, ack of the carrying datagram)
    let sent: Arc<Mutex<Vec<(u16, u16)>>> = Arc::new(Mutex::new(Vec::new()));
    let observed = sent.clone();
    let (commands, mut command_rx) = mpsc::channel(1);
    let release = commands.clone();
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0usize;
        let mut stamp = LOGIN_STAMP;
        let mut released = false;
        let mut taken = 0;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let previous_zone = MapClient::connect_with_local(client, OLD_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                previous_zone.send_encrypted(&[], 9, 0).await.unwrap();
                let loaded = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                let login = login.clone();
                peer = Some(
                    MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                        .await
                        .unwrap(),
                );
                tokio::spawn(async move {
                    tokio::time::sleep(delay).await;
                    loaded.send_encrypted(&login, LOGIN_STAMP, 0).await.unwrap();
                });
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            let ack = framing::Header::read(&datagram[..framing::FFXI_HEADER_SIZE]).sync_in;
            let mut gameok = false;
            for sub in server_takes(&datagram, &mut taken) {
                gameok |= sub.opcode == c2s::GAMEOK;
                observed.lock().unwrap().push((sub.opcode, ack));
            }
            stamp += 1;
            let reply: &[u8] = if gameok { &enterzone } else { &[] };
            server_sends(peer, reply, stamp, taken).await;
            let done = observed
                .lock()
                .unwrap()
                .iter()
                .any(|&(opcode, _)| opcode == c2s::ZONE_TRANSITION);
            if done && !released {
                released = true;
                let _ = release.send(AgentCommand::Disconnect).await;
            }
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    cfg.style_lock.set(FIXTURE_PLAYER_PINNED, false);
    let _auth = crate::auth_client::AuthSession {
        account_id: 1,
        session_hash: [0; 16],
        auth_code: crate::auth_client::LobbyAuthCode::NONE,
        playonline: None,
    };
    let bootstrap = fixture_bootstrap();
    let (events, mut event_rx) = crate::event_bus::EventSender::channel(1024);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await
    .unwrap_or_else(|_| panic!("{delay:?}: the zone-in must reach 0x011"));
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.is_ok(), "{delay:?}: {outcome:?}");
    let sent = sent.lock().unwrap().clone();
    // Nothing is sent before the zone-in datagram, so every c2s carries an
    // ack of at least its stamp.
    assert!(
        sent.iter().all(|&(_, ack)| ack >= LOGIN_STAMP),
        "{delay:?}: a c2s went out before the zone-in datagram: {sent:?}"
    );
    let gameoks = sent
        .iter()
        .filter(|&&(opcode, _)| opcode == c2s::GAMEOK)
        .count();
    assert_eq!(gameoks, 1, "{delay:?}: {sent:?}");
    let transitions = sent
        .iter()
        .filter(|&&(opcode, _)| opcode == c2s::ZONE_TRANSITION)
        .count();
    assert_eq!(transitions, 1, "{delay:?}: {sent:?}");
    let style_locks = sent
        .iter()
        .filter(|&&(opcode, _)| opcode == c2s::LOCK_STYLE)
        .count();
    assert_eq!(style_locks, 1, "{delay:?}: {sent:?}");
    let mut in_zone = 0;
    while let Ok(event) = event_rx.try_recv() {
        if matches!(
            event,
            AgentEvent::StageChanged {
                stage: Stage::InZone
            }
        ) {
            in_zone += 1;
        }
    }
    assert_eq!(in_zone, 1, "{delay:?}: InZone once");
}

#[test]
fn party_moghouse_flag_never_announces_a_mog_house_transition() {
    const MOGHOUSE_FLG_ATTR: usize = 21;
    const MOGHOUSE_FLG_LIST: usize = 23;
    const ATTR_LEN: usize = 32;
    const LIST_LEN: usize = 52;

    for (opcode, len, flag_at) in [
        (
            ffxi_proto::map::s2c::GROUP_ATTR,
            ATTR_LEN,
            MOGHOUSE_FLG_ATTR,
        ),
        (
            ffxi_proto::map::s2c::GROUP_LIST,
            LIST_LEN,
            MOGHOUSE_FLG_LIST,
        ),
    ] {
        let mut body = vec![0u8; len];
        body[flag_at] = 1;

        let events = sub_packet_events(opcode, &body);
        assert!(
            events.iter().any(
                |e| matches!(e, AgentEvent::PartyMemberUpdated { member } | AgentEvent::PartyListReceived { member } if member.in_mog_house)
            ),
            "{opcode:#05X}: the wire flag still reaches the party member"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::ChatLine { .. })),
            "{opcode:#05X}: only the 0x00A myroom cluster may announce a Mog House transition"
        );
    }
}

#[test]
fn mog_transition_lines_are_devhud_only() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
    let mut was = false;
    note_mog_transition(true, &mut was, &tx);
    note_mog_transition(true, &mut was, &tx);
    note_mog_transition(false, &mut was, &tx);

    let mut texts = Vec::new();
    while let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() {
        assert_eq!(line.channel, ChatChannel::Debug);
        assert!(line.text.is_ascii(), "{}", line.text);
        texts.push(line.text);
    }
    assert_eq!(texts.len(), 2, "an unchanged state announces nothing");
}

#[test]
fn bag_capacity_line_is_devhud_only() {
    const MAIN_BAG_WIRE_CAP: u8 = 31;
    // vendor/server/src/map/packets/s2c/0x01c_item_max.cpp GP_SERV_COMMAND_ITEM_MAX
    const ITEM_MAX_BODY_LEN: usize = 96;

    let mut body = vec![0u8; ITEM_MAX_BODY_LEN];
    body[0] = MAIN_BAG_WIRE_CAP;

    let lines: Vec<_> = sub_packet_events(ffxi_proto::map::s2c::ITEM_MAX, &body)
        .into_iter()
        .filter_map(|e| match e {
            AgentEvent::ChatLine { line } => Some(line),
            _ => None,
        })
        .collect();

    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].channel, ChatChannel::Debug);
    assert_eq!(
        lines[0].text,
        format!("Bag capacities: c0={}", MAIN_BAG_WIRE_CAP - 1)
    );
    assert!(lines[0].text.is_ascii(), "{}", lines[0].text);
}

#[test]
fn item_attr_publishes_the_slot_without_a_chat_line() {
    // vendor/server/src/map/packets/s2c/0x020_item_attr.cpp GP_SERV_COMMAND_ITEM_ATTR
    const ITEM_ATTR_BODY_LEN: usize = 37;
    let mut body = vec![0u8; ITEM_ATTR_BODY_LEN];
    body[0..4].copy_from_slice(&6u32.to_le_bytes());
    body[8..10].copy_from_slice(&4376u16.to_le_bytes());
    body[10] = 0;
    body[11] = 30;

    let events = sub_packet_events(ffxi_proto::map::s2c::ITEM_ATTR, &body);
    assert!(
        events.iter().any(|event| matches!(
            event,
            AgentEvent::InventoryUpdated {
                container: 0,
                update: InventoryUpdate::SlotChanged { slot, .. },
            } if slot.index == 30 && slot.item_no == 4376 && slot.quantity == 6
        )),
        "got: {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, AgentEvent::ChatLine { .. })),
        "got: {events:?}"
    );
    assert!(!sub_packet_events(
        ffxi_proto::map::s2c::ITEM_ATTR,
        &body[..ITEM_ATTR_BODY_LEN - 1]
    )
    .iter()
    .any(|event| matches!(event, AgentEvent::ChatLine { .. })));
}

#[test]
fn item_max_publishes_storage_facts_without_replacing_normalized_capacities() {
    let mut body = vec![0; 96];
    body[0] = 31;
    body[4] = 31;
    body[5] = 30;
    body[32..34].copy_from_slice(&31u16.to_le_bytes());
    let mut state = crate::state::SessionState::default();
    for event in sub_packet_events(ffxi_proto::map::s2c::ITEM_MAX, &body) {
        state.apply_event(&event);
    }
    assert_eq!(state.inventory.containers[&0].capacity, 30);
    assert_eq!(state.inventory.containers[&4].capacity, 0);
    let facts = state.storage_access.unwrap();
    assert_eq!(facts.legacy_display_capacities[4], 30);
    assert!(facts.satchel_selectable);
    assert!(!facts.locker_access);
    assert!(
        !sub_packet_events(ffxi_proto::map::s2c::ITEM_MAX, &body[..95])
            .iter()
            .any(|event| matches!(event, AgentEvent::StorageAccessUpdated { .. }))
    );
}

/// A frame with a speaker resolves to that entity's name; a speakerless frame
/// gets a blank header; an unresolvable index prints the missing-entity marker
/// rather than guessing the trigger NPC. Unverified lead: do the blank header
/// and the marker match the reference?
#[test]
fn a_speaker_the_server_never_sent_takes_its_name_from_the_zone_list() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut resolver = super::NpcNameResolver::new(Some(std::sync::Arc::new(root)));
    let scope = crate::event_dialog::CutsceneScope::default();
    let mut target_cache = std::collections::HashMap::new();
    let mut name_cache = std::collections::HashMap::new();
    target_cache.insert(0x0400u16, 7u32);
    name_cache.insert(7u32, "Shadecheck".to_string());
    resolver.seed_zone(4, &mut target_cache, &mut name_cache);

    // Slot 413 is Rhalo Davigoh in install 30261006_0; other installs list
    // another actor there, so the expectation comes from the same list.
    let listed = target_cache.get(&413).and_then(|id| name_cache.get(id));
    let Some(listed) = listed.cloned() else {
        eprintln!("skipping: this install lists no actor in zone 4 slot 413");
        return;
    };
    let mut d = crate::state::DialogState {
        speaker_index: Some(413),
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some(listed.as_str()));
    assert!(!listed.contains('_'));

    let mut d = crate::state::DialogState {
        speaker_index: Some(0x0400),
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some("Shadecheck"));

    let mut d = crate::state::DialogState {
        speaker_index: Some(0x0FFE),
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some("???"));
}

#[test]
fn speaker_attribution_resolves_the_frame_speaker_not_the_trigger() {
    let scope = crate::event_dialog::CutsceneScope::default();
    let mut target_cache: std::collections::HashMap<u16, u32> = std::collections::HashMap::new();
    target_cache.insert(7u16, 0x010E_60D5u32);
    let mut name_cache: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
    name_cache.insert(0x010E_60D5u32, "Curilla".to_string());

    let mut d = crate::state::DialogState {
        npc_name: None,
        speaker_index: Some(7),
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some("Curilla"));

    let mut d = crate::state::DialogState {
        npc_name: None,
        speaker_index: None,
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some(""));

    let mut d = crate::state::DialogState {
        npc_name: None,
        speaker_index: Some(99),
        ..Default::default()
    };
    super::attribute_event_speaker(&mut d, &scope, &target_cache, &name_cache);
    assert_eq!(d.npc_name.as_deref(), Some("???"));
}

/// Zone 230 event 3526: the zone name DAT gives cutscene-only actor
/// 0x010E615D (index 349) the name "???". The script renames it with 0xB5
/// case 0 before its 0x2B lines and later resets it to "???". The speaker
/// prefix follows the latest rename, and a zone change drops it (Bead
/// kuluu-next-yxn4.13 notes).
#[test]
fn speaker_attribution_reads_the_latest_event_rename_first() {
    use crate::event_dialog::{CutsceneScope, EventSessionExit, ResolvedCue};
    use crate::state::{CutsceneActor, CutsceneCue};
    const PIEUJE: u32 = 0x010E_615D;
    let (tx, _rx) = crate::event_bus::EventSender::channel(16);
    let rename = |scope: &mut CutsceneScope, name: &[u8]| {
        let mut slot = [0u8; 16];
        slot[..name.len()].copy_from_slice(name);
        scope.push(
            ResolvedCue::Scene(CutsceneCue::EntityName {
                actor: CutsceneActor::Entity { server_id: PIEUJE },
                name: slot,
            }),
            &tx,
        );
    };
    let mut targets = std::collections::HashMap::new();
    let mut names = std::collections::HashMap::new();
    targets.insert(349u16, PIEUJE);
    names.insert(PIEUJE, "???".to_string());
    targets.insert(7u16, 0x010E_60D5u32);
    names.insert(0x010E_60D5u32, "Urbiolaine".to_string());
    let no_targets = std::collections::HashMap::new();
    let speaker = |scope: &CutsceneScope, targets: &_, index: Option<u16>| {
        let mut d = crate::state::DialogState {
            speaker_index: index,
            ..Default::default()
        };
        super::attribute_event_speaker(&mut d, scope, targets, &names);
        d.npc_name.unwrap_or_default()
    };
    let mut scope = CutsceneScope::default();

    assert_eq!(speaker(&scope, &targets, Some(349)), "???");
    rename(&mut scope, b"Pieuje");
    assert_eq!(speaker(&scope, &targets, Some(349)), "Pieuje");
    // An index absent from the entity caches still takes the rename.
    assert_eq!(speaker(&scope, &no_targets, Some(349)), "Pieuje");
    // Other speakers and speakerless lines are unchanged.
    assert_eq!(speaker(&scope, &targets, Some(7)), "Urbiolaine");
    assert_eq!(speaker(&scope, &targets, None), "");
    // The rename outlives the event; the script's own reset ends it.
    scope.end(EventSessionExit::ScriptEnded, &tx);
    assert_eq!(speaker(&scope, &targets, Some(349)), "Pieuje");
    rename(&mut scope, b"???");
    assert_eq!(speaker(&scope, &targets, Some(349)), "???");
    // A zone change drops every rename.
    rename(&mut scope, b"Pieuje");
    scope.end(EventSessionExit::ZoneChanged, &tx);
    assert_eq!(speaker(&scope, &no_targets, Some(349)), "???");
}

#[test]
fn system_chat_kinds_log_under_the_system_message_header() {
    use ffxi_proto::map::chat_kind as k;
    let events = |kind: u8| {
        let mut body = vec![0u8; 19];
        body[0] = kind;
        body.extend_from_slice(b"Key item 101 was given to Shadenative.\n\0");
        sub_packet_events(ffxi_proto::map::s2c::CHAT, &body)
    };
    let texts = |kind: u8| {
        events(kind)
            .into_iter()
            .filter_map(|e| match e {
                AgentEvent::ChatLine { line } => Some((line.channel, line.text)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let violet = ChatChannel::GameMessage {
        log_mode: Some(200),
    };
    for kind in [k::SYSTEM_1, k::SYSTEM_2] {
        assert_eq!(
            texts(kind),
            vec![
                (violet, "----== SystemMessage ==----".to_owned()),
                (violet, "Key item 101 was given to Shadenative.".to_owned()),
            ],
        );
    }
    // Kind 29 carries mode 121 and no header.
    assert_eq!(
        texts(k::SYSTEM_3),
        vec![(
            ChatChannel::GameMessage {
                log_mode: Some(121)
            },
            "Key item 101 was given to Shadenative.".to_owned()
        )],
    );
}

/// The client writes its own outgoing Tell to the log itself, so a Tell in a
/// packet is always one from another player.
#[test]
fn only_a_received_tell_publishes_its_cue() {
    use ffxi_proto::map::chat_kind as k;
    let cues = |kind: u8| {
        let mut body = vec![0u8; 19];
        body[0] = kind;
        body[4..9].copy_from_slice(b"Other");
        body.extend_from_slice(b"hello\0");
        sub_packet_events(ffxi_proto::map::s2c::CHAT, &body)
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::TellReceived { from, text } => Some((from, text)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(cues(k::TELL), [("Other".to_owned(), "hello".to_owned())]);
    assert!(cues(k::SAY).is_empty());
    assert!(cues(k::PARTY).is_empty());
}

#[test]
fn chat_packet_resolves_autotranslate_from_the_install() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let expected = match root.profile().name() {
        "horizonxi-2023" => "\u{E010}Onion Greataxe\u{E011} \u{E010}Zeruhn report\u{E011}",
        "retail-2026-09" => "\u{E010}Mandau\u{E011} \u{E010}Zeruhn report\u{E011}",
        _ => return,
    };
    let names = ffxi_dat::autotranslate_names::InstalledNames::open_from_root(&root);
    // vendor/server/src/map/packets/s2c/0x017_chat_std.h GP_SERV_COMMAND_CHAT_STD::PacketData.
    const CHAT_TEXT_OFFSET: usize = 19;
    let mut body = vec![0; CHAT_TEXT_OFFSET];
    body.extend_from_slice(&[
        0xFD, 0x07, 0x02, 0x47, 0x5F, 0xFD, b' ', 0xFD, 0x15, 0x02, 0xFF, 0x01, 0xFD, 0,
    ]);
    let events = sub_packet_events_with_names(ffxi_proto::map::s2c::CHAT, &body, &names);
    assert!(
        matches!(events.as_slice(), [AgentEvent::ChatLine { line }] if line.text == expected),
        "{events:?}"
    );
}

#[test]
fn shop_appraisals_use_the_latest_slot_and_quantity() {
    let mut shop = ShopSession::default();
    let request = |quantity, item_index| PendingShopAppraisal {
        item_no: 4096,
        quantity,
        item_index,
    };
    shop.pending_sell = Some(request(1, 1));
    shop.pending_sell = Some(request(12, 1));
    assert_eq!(shop.appraisal_request(1).unwrap().quantity, 12);
    assert_eq!(shop.appraisal_request(1).unwrap().quantity, 12);
    shop.retire_appraisals();
    assert!(shop.appraisal_request(1).is_none());
    shop.pending_sell = Some(request(10, 2));
    assert!(shop.appraisal_request(1).is_none());
    let second = shop.appraisal_request(2).unwrap();
    assert_eq!((second.item_index, second.quantity), (2, 10));
}

#[test]
fn shop_missing_appraisals_do_not_block_later_requests() {
    let mut shop = ShopSession::default();
    for item_index in [1, 1, 2] {
        shop.retire_appraisals();
        shop.pending_sell = Some(PendingShopAppraisal {
            item_no: 4096,
            quantity: 1,
            item_index,
        });
        assert_eq!(
            shop.appraisal_request(item_index).unwrap().item_index,
            item_index
        );
    }
}

#[test]
fn shop_raw_appraisal_ignores_other_slots_and_survives_duplicate_unit_quotes() {
    let body = |slot| {
        let mut packet = vec![0; 12];
        packet[..4].copy_from_slice(&20u32.to_le_bytes());
        packet[4] = slot;
        packet
    };
    let (shop, events) = shop_session_events_from(
        ShopSession {
            open: Some(ShopState::default()),
            pending_sell: Some(PendingShopAppraisal {
                item_no: 4096,
                quantity: 10,
                item_index: 2,
            }),
            ..Default::default()
        },
        &[
            (ffxi_proto::map::s2c::SHOP_SELL, body(1)),
            (ffxi_proto::map::s2c::SHOP_SELL, body(2)),
            (ffxi_proto::map::s2c::SHOP_SELL, body(2)),
        ],
    );
    let quotes: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::ShopSellAppraisal {
                item_index, count, ..
            } => Some((*item_index, *count)),
            _ => None,
        })
        .collect();
    assert_eq!(quotes, vec![(2, 10), (2, 10)]);
    let sale = shop.open.unwrap().pending_sale.unwrap();
    assert_eq!((sale.item_index, sale.count), (2, 10));
}

/// An equipped enchanted item is already permanently locked — 0x020's lockFlagFor
/// (vendor/server/src/map/packets/s2c/0x020_item_attr.cpp) answers NoDrop for anything
/// equipped — so a plain "is it locked" read cannot tell a use in flight from a
/// shield sitting on the arm. Only the NoSelect flag marks the slot as spoken for.
#[test]
fn only_the_no_select_flag_marks_a_slot_an_action_owns() {
    const NO_SELECT: u8 = ffxi_proto::decode::lock_flg::NO_SELECT;
    assert!(slot_unselectable(NO_SELECT));
    for other in 0..=u8::MAX {
        if other != NO_SELECT {
            assert!(!slot_unselectable(other), "lock flag {other:#04X}");
        }
    }
}

/// Two targets of one skill: the hit with a level is a knockback, the miss
/// with the same level is not (vendor/server/src/map/packets/s2c/0x028_battle2.cpp
/// GP_SERV_COMMAND_BATTLE2::pack field order; research/xim
/// EffectRoutineInstance.kt handleKnockBackRoutine skips a miss).
#[test]
fn battle2_knockbacks_collect_landed_levels_per_target() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(2, 6);
    w.write(2, 4);
    w.write(11, 4);
    w.write(0, 32);
    w.write(0, 32);

    for (target, resolution, level) in [(0xBEEFu64, 0u64, 3u64), (0xF00Du64, 1u64, 3u64)] {
        w.write(target, 32);
        w.write(1, 4);
        w.write(resolution, 3);
        w.write(0, 2);
        w.write(0, 12);
        w.write(0, 5);
        w.write(0, 2);
        w.write(level, 3);
        w.write(40, 17);
        w.write(1, 10);
        w.write(0, 31);
        w.write(0, 1);
        w.write(0, 1);
    }
    let data = w.into_bytes();

    let (actor_id, hits) = super::decode_battle2_knockbacks(&data).expect("one knockback");
    assert_eq!(actor_id, 0xCAFE);
    assert_eq!(
        hits,
        vec![crate::state::KnockbackHit {
            target_id: 0xBEEF,
            level: 3
        }]
    );
}

/// A dual-wield round: one basic-attack 0x028 with a right swing, then a left swing that missed.
fn two_swing_round(category: u64) -> Vec<u8> {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(category, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(2, 4);
    for (resolution, animation, info, value, proc) in
        [(0u64, 0u64, 0u64, 40u64, true), (1, 1, 0, 0, false)]
    {
        w.write(resolution, 3);
        w.write(0, 2);
        w.write(animation, 12);
        w.write(info, 5);
        w.write(0, 2);
        w.write(0, 3);
        w.write(value, 17);
        w.write(1, 10);
        w.write(0, 31);
        w.write(u64::from(proc), 1);
        if proc {
            w.write(1, 6);
            w.write(0, 4);
            w.write(12, 17);
            w.write(163, 10);
        }
        w.write(0, 1);
    }
    w.into_bytes()
}

#[test]
fn battle2_follow_up_swings_carry_the_results_after_the_first() {
    let (actor_id, target_id, swings) =
        super::decode_battle2_follow_up_swings(&two_swing_round(1)).expect("one follow-up swing");
    assert_eq!((actor_id, target_id), (0xCAFE, 0xBEEF));
    assert_eq!(
        swings,
        vec![kuluu_snapshot::FollowUpSwing {
            result: (1, 1),
            outcome: (0, 0, 0),
            value: 0,
        }]
    );
    assert!(super::decode_battle2_follow_up_swings(&two_swing_round(3)).is_none());
}

#[test]
fn battle2_result_reactions_cover_a_ranged_finish_and_no_other_finish() {
    let ranged = u64::from(ffxi_proto::melee::CATEGORY_RANGED_FINISH);
    let (actor_id, swings) = super::decode_battle2_result_reactions(&two_swing_round(ranged))
        .expect("a ranged add-effect");
    assert_eq!((actor_id, swings[0].add_effect_kind), (0xCAFE, 1));
    let skill = u64::from(ffxi_proto::melee::CATEGORY_SKILL_FINISH);
    assert!(super::decode_battle2_result_reactions(&two_swing_round(skill)).is_none());
}

#[test]
fn battle2_result_reactions_carry_the_tapped_add_effect_and_spikes_kinds() {
    // s2c 0x028 packets tapped on the reference, header included
    // (docs/reaction-effect-lookup-implement-084c-w519-20261225.json).
    let decode = |hex: &str| {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
            .collect();
        super::decode_battle2_result_reactions(&bytes[4..])
    };
    let kinds = |add_effect_kind, spikes_kind| {
        vec![kuluu_snapshot::ResultReaction {
            add_effect_kind,
            spikes_kind,
        }]
    };
    let enfire = "2814e807270d000000014418dd1a0c000000400f9041402000008304400000000080016400280700";
    let wind_knife =
        "28147307270d000000014418dd1a0c000000400f904140200010e305c01000000080030800180500";
    let blaze_spikes =
        "2814a606273d400601014418dd1a0c0000004003000040200000200040000000000003f000580000";
    let plain_hit = "28128107233d400601014418dd1a0c000000400300004020000000004000000000000000";
    assert_eq!(decode(enfire), Some((13, kinds(1, 0))));
    assert_eq!(decode(wind_knife), Some((13, kinds(3, 0))));
    assert_eq!(decode(blaze_spikes), Some((17186877, kinds(0, 1))));
    assert_eq!(decode(plain_hit), None);
}

#[test]
fn battle2_knockbacks_are_none_without_a_level() {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(1, 4);
    w.write(0, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(0, 12);
    w.write(0, 5);
    w.write(0, 2);
    w.write(0, 3);
    w.write(40, 17);
    w.write(1, 10);
    w.write(0, 31);
    w.write(0, 1);
    w.write(0, 1);
    assert!(super::decode_battle2_knockbacks(&w.into_bytes()).is_none());
}

/// One weapon-skill result body (vendor/server/src/map/packets/s2c/0x028_battle2.cpp
/// GP_SERV_COMMAND_BATTLE2::pack field order) whose first result carries `proc_kind` in an
/// add-effect block, or no block for `None`.
fn battle2_weapon_skill_with_proc(proc_kind: Option<u64>) -> Vec<u8> {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(1, 6);
    w.write(1, 4);
    w.write(3, 4);
    w.write(19, 32);
    w.write(0, 32);
    w.write(0xBEEFu64, 32);
    w.write(1, 4);
    w.write(0, 3);
    w.write(0, 2);
    w.write(34, 12);
    w.write(0, 5);
    w.write(0, 2);
    w.write(0, 3);
    w.write(591, 17);
    w.write(185, 10);
    w.write(0, 31);
    match proc_kind {
        Some(kind) => {
            w.write(1, 1);
            w.write(kind, 6);
            w.write(0, 4);
            w.write(383, 17);
            w.write(300, 10);
        }
        None => w.write(0, 1),
    }
    w.write(0, 1);
    w.into_bytes()
}

/// Gust Slash closing Detonation: the first result's add-effect kind 13 reaches the client.
#[test]
fn battle2_additional_effect_reads_the_first_result_proc_kind() {
    const DETONATION: u64 = 13;
    let effect =
        super::decode_battle2_additional_effect(&battle2_weapon_skill_with_proc(Some(DETONATION)))
            .expect("an add-effect block");
    assert_eq!(
        effect,
        crate::state::AdditionalEffect {
            actor_id: 0xCAFE,
            target_id: 0xBEEF,
            kind: DETONATION as u8,
        }
    );
}

#[test]
fn battle2_additional_effect_is_none_without_a_block_or_a_kind() {
    assert!(
        super::decode_battle2_additional_effect(&battle2_weapon_skill_with_proc(None)).is_none()
    );
    assert!(
        super::decode_battle2_additional_effect(&battle2_weapon_skill_with_proc(Some(0))).is_none()
    );
}

/// kuluu-next-r6z: the audit replay started InZone at 230, overflowed a
/// one-slot broadcast, lost ZoneChanged(234), and published 230 as live. The
/// real folder must see every zone, self-seed, inventory, and modal mutation
/// even when every observer subscription lags.
#[tokio::test]
async fn event_folder_applies_every_event_when_observers_overflow() {
    use crate::state::{
        DeliveryBoxNo, DeliveryBoxUpdate, Entity, EntityKind, InventoryUpdate, Position,
        SessionState, Stage, Vec3,
    };

    const SELF_ID: u32 = 7;
    let initial = SessionState {
        char_id: Some(SELF_ID),
        zone_id: Some(230),
        stage: Stage::InZone,
        ..SessionState::default()
    };
    let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
    let (events_tx, mut observer) = EventSender::channel(1);
    let fold_rx = events_tx.subscribe_fold();
    let (changes_tx, _changes_rx) = mpsc::unbounded_channel();

    let seed = Position {
        pos: Vec3 {
            x: 12.5,
            y: -3.0,
            z: 40.0,
        },
        heading: 64,
        ..Position::default()
    };
    for event in [
        AgentEvent::DeliveryBoxUpdated {
            box_no: DeliveryBoxNo::Incoming,
            update: DeliveryBoxUpdate::Opened,
        },
        AgentEvent::ZoneChanged {
            from: Some(230),
            to: 234,
            myroom: None,
            mog_zone_flag: false,
        },
        AgentEvent::EntityUpserted {
            entity: Entity {
                id: SELF_ID,
                act_index: 1,
                kind: EntityKind::Pc,
                name: Some("Self".into()),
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
                status: 0,
                char_flags: Default::default(),
                mount_id: None,
                monstrosity: None,
                costume: None,
                job_master_display: None,
                ballista_info: None,
            },
            pos_present: true,
        },
        AgentEvent::PositionChanged { pos: seed },
        AgentEvent::InventoryUpdated {
            container: 0,
            update: InventoryUpdate::Capacities {
                capacities: vec![80, 200],
            },
        },
        AgentEvent::StageChanged {
            stage: Stage::InZone,
        },
        AgentEvent::SetFps { max: 60 },
    ] {
        let _ = events_tx.send(event);
    }
    drop(events_tx);

    run_event_folder(fold_rx, state_tx, changes_tx).await;

    assert!(matches!(
        observer.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Lagged(6))
    ));
    let state = state_rx.borrow();
    assert_eq!(state.zone_id, Some(234));
    assert_eq!(state.stage, Stage::InZone);
    let self_entity = &state.entities[state.entity_index[&SELF_ID]];
    assert_eq!((self_entity.pos.x, self_entity.heading), (12.5, 64));
    assert_eq!(state.inventory.containers[&1].capacity, 200);
    assert_eq!(state.delivery_box.open, None, "zone change closes the box");
    assert_eq!(state.target_fps, 60);
}

/// s2c 0x0DC body from the reference capture.
fn party_invitation_body() -> Vec<u8> {
    let mut body = vec![0x06, 0, 0, 0, 0, 0, 0, 0];
    let mut name = [0u8; 16];
    name[..9].copy_from_slice(b"Launchtwo");
    body.extend_from_slice(&name);
    body.extend_from_slice(&[0u8; 4]);
    body
}

#[test]
fn party_invitation_decodes_the_inviter_name() {
    assert_eq!(
        decode_party_invitation(&party_invitation_body()).as_deref(),
        Some("Launchtwo")
    );
    assert_eq!(decode_party_invitation(&[0u8; 8]), None, "truncated body");
}

#[test]
fn party_invitation_text_follows_the_kind_byte() {
    let mut body = party_invitation_body();
    assert_eq!(
        party_invitation_text(&body, "Launchtwo"),
        "Launchtwo invites you to join a party."
    );
    body[7] = 5;
    assert_eq!(
        party_invitation_text(&body, "Launchtwo"),
        "Launchtwo invites you to form an alliance with their party."
    );
}

#[test]
fn party_request_line_names_the_leader_as_the_reference_draws_it() {
    let line = party_request_line("Surveyref");
    assert_eq!(
        line.text,
        "You have made a request to join Surveyref's party."
    );
    assert!(matches!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(135)
        }
    ));
}

#[test]
fn party_request_packet_carries_id_index_and_kind_zero() {
    let packet = codec::build_subpacket_party_request(0x0211, 9, 0x0400);
    assert_eq!(
        packet,
        vec![0x1c, 0x07, 0x11, 0x02, 9, 0, 0, 0, 0x00, 0x04, 0, 0]
    );
}

#[test]
fn party_invitation_line_uses_the_reference_log_mode() {
    let line = party_invitation_line(&party_invitation_body(), "Launchtwo");
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(135)
        }
    );
    assert_eq!(line.text, "Launchtwo invites you to join a party.");
}

#[test]
fn party_standard_messages_use_reference_text() {
    // s2c 0x009 body from the leader capture: UniqueNo 5, ActIndex 1024, MesNo 11.
    let declined = [5, 0, 0, 0, 0x00, 0x04, 0x0B, 0x00, 0];
    assert_eq!(
        std_message_party_text(&declined),
        Some("Your invitation was declined.")
    );
    assert_eq!(std_message_party_text(&[5, 0, 0, 0, 0, 4, 89, 0, 0]), None);
}

#[test]
fn party_invite_target_matches_known_names_but_never_self() {
    let mut names = std::collections::HashMap::new();
    names.insert(5, "Launchtwo".to_string());
    names.insert(6, "Readability".to_string());
    names.insert(17_191_506, "Readability".to_string());
    assert_eq!(party_invite_target("readability", &names, Some(5)), Some(6));
    assert_eq!(party_invite_target("Launchtwo", &names, Some(5)), None);
    assert_eq!(party_invite_target("Nobodyhere", &names, Some(5)), None);
}

#[test]
fn party_invite_present_names_pcs_in_the_zone_the_player_included() {
    let mut names = std::collections::HashMap::new();
    let mut kinds = std::collections::HashMap::new();
    for (id, index, kind, name) in [
        (9, 0x402, crate::state::EntityKind::Pc, "Surveyref"),
        (10, 0x400, crate::state::EntityKind::Pc, "Surveynat"),
        (17_191_506, 0x012, crate::state::EntityKind::Npc, "Amaura"),
    ] {
        names.insert(id, name.to_string());
        kinds.insert(
            id,
            CachedEntityKind {
                act_index: index,
                ..CachedEntityKind::from(kind)
            },
        );
    }
    // A name the client still holds for a character that left the zone.
    names.insert(8, "Shadenative".to_string());
    assert_eq!(
        party_invite_present("surveyNAT", &names, &kinds),
        Some((10, 0x400))
    );
    assert_eq!(
        party_invite_present("Surveyref", &names, &kinds),
        Some((9, 0x402))
    );
    assert_eq!(party_invite_present("Amaura", &names, &kinds), None);
    assert_eq!(party_invite_present("Shadenative", &names, &kinds), None);
}

/// The reference searched "Shade", was answered with one player, and sent no
/// invitation (docs/config-list-paging-and-pcmd-paired-implement-084c-w534-20261225.json).
#[test]
fn party_invite_search_match_needs_the_whole_name() {
    let players = [ffxi_proto::search::SearchPlayer {
        name: "Shadenative".to_string(),
        id: Some(8),
        ..Default::default()
    }];
    assert_eq!(party_invite_search_match("Shade", &players), None);
    assert_eq!(party_invite_search_match("Shadenative", &players), Some(8));
    assert_eq!(party_invite_search_match("shadeNATIVE", &players), Some(8));
    assert_eq!(party_search_name("shadeNATIVE"), "Shadenative");
}

/// The bytes the reference sent for `/pcmd kick shadenative extra` and
/// `/pcmd leader sHADEnative`, apart from the sequence word, and the cut of
/// a 20-letter name.
#[test]
fn party_kick_and_leader_match_the_reference_bytes() {
    let kick = build_subpacket_group_kick(0x0157, "shadenative");
    assert_eq!(
        kick,
        [
            &[0x71, 0x0e, 0x57, 0x01, 0, 0, 0, 0, 0, 0, 0, 0][..],
            b"Shadenative\0\0\0\0\0",
        ]
        .concat()
    );
    let leader = build_subpacket_group_leader(0x00f3, "sHADEnative");
    assert_eq!(
        leader,
        [
            &[0x77, 0x0c, 0xf3, 0x00][..],
            b"Shadenative\0\0\0\0\0",
            &[0, 0, 0, 0],
        ]
        .concat()
    );
    let long = build_subpacket_group_kick(0, "Abcdefghijklmnopqrst");
    assert_eq!(&long[12..28], b"Abcdefghijklmno\0");
}

/// kuluu-next-zdd.9.2: the Currencies requests are header-only (one word).
#[test]
fn currencies_requests_are_header_only() {
    for (page, opcode) in [
        (1, ffxi_proto::map::c2s::CURRENCIES_1),
        (2, ffxi_proto::map::c2s::CURRENCIES_2),
    ] {
        let buf = build_subpacket_currencies(0x1234, page);
        assert_eq!(buf.len(), 4);
        let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
        assert_eq!(hdr_word & framing::SUBPACKET_OPCODE_MASK, opcode);
        assert_eq!(
            (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
            1
        );
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x1234);
    }
}

/// The reference sent `1805xx00 01000000` for Active and `1805xx00 00000000`
/// for Inactive (docs/unity-info-observations-20261201.json).
#[test]
fn unity_chat_setting_matches_the_reference_bytes() {
    for (active, body) in [(true, [1, 0, 0, 0]), (false, [0, 0, 0, 0])] {
        let buf = build_subpacket_unity_chat_setting(0x00c5, active);
        assert_eq!(buf[..4], [0x18, 0x05, 0xc5, 0x00]);
        assert_eq!(buf[4..], body);
    }
}

/// The reference sent `be067d01 03012100 00000000` for Raise Max MP
/// (docs/merit-spend-packets-20261214.md).
#[test]
fn merit_spend_matches_the_reference_bytes() {
    let buf = build_subpacket_merit_spend(0x017d, 0x42, true);
    assert_eq!(
        buf,
        [0xbe, 0x06, 0x7d, 0x01, 0x03, 0x01, 0x21, 0x00, 0, 0, 0, 0]
    );
}

/// The reference sent `be069f00 02000000 00000000` for EXP and
/// `be06b100 02010000 00000000` for Limit Points in Mode Switch.
#[test]
fn merit_mode_matches_the_reference_bytes() {
    assert_eq!(
        build_subpacket_merit_mode(0x009f, false),
        [0xbe, 0x06, 0x9f, 0x00, 0x02, 0x00, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        build_subpacket_merit_mode(0x00b1, true),
        [0xbe, 0x06, 0xb1, 0x00, 0x02, 0x01, 0, 0, 0, 0, 0, 0]
    );
}

/// The reference sent `c104ef0108002169` for Max HP (category 8); the last two
/// bytes are its unwritten buffer, which Kuluu zeroes
/// (docs/lock-bundle-ak76-paired-observations-w103-20261203.json).
#[test]
fn alter_ego_spend_and_request_match_the_reference_layout() {
    assert_eq!(
        build_subpacket_alter_ego_spend(0x01ef, 8),
        [0xc1, 0x04, 0xef, 0x01, 0x08, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        build_subpacket_alter_ego_points_request(0x01ef),
        [0xc2, 0x02, 0xef, 0x01]
    );
}

/// The reference sent `c5084001 01040000 00000000 00000000` for a Celestite
/// (Defense) pick (docs/lock-bundle-ak76-c2s-paired-observations-20261204-w10.json)
/// and `c602ff00` on a first editor open with no table.
#[test]
fn celestite_register_and_request_match_the_reference_bytes() {
    assert_eq!(
        build_subpacket_celestite_register(0x0140, 0, [4, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        [0xc5, 0x08, 0x40, 0x01, 0x01, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        build_subpacket_celestite_request(0x00ff),
        [0xc6, 0x02, 0xff, 0x00]
    );
}

/// The reference sent `1c07d1030a00000000000100` for Cancel Request on the
/// character with id 10 (kuluu-next-0v2r.5).
#[test]
fn link_request_cancel_matches_the_reference_bytes() {
    let buf = build_subpacket_link_request_cancel(0x03d1, 10);
    assert_eq!(buf, [0x1c, 0x07, 0xd1, 0x03, 0x0a, 0, 0, 0, 0, 0, 0x01, 0]);
}

/// kuluu-next-2lr: 0x036 layout per LSB 0x036_item_transfer.h; gil is index 0.
#[test]
fn item_transfer_packs_the_offer() {
    let buf =
        build_subpacket_item_transfer(0x1234, 0x0100_2233, 0x0045, &[(0, 7), (5, 1)]).unwrap();
    assert_eq!(buf.len(), 64);
    let hdr_word = u16::from_le_bytes([buf[0], buf[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::ITEM_TRANSFER
    );
    assert_eq!(
        (hdr_word >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        16
    );
    assert_eq!(
        u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        0x0100_2233
    );
    assert_eq!(u32::from_le_bytes(buf[8..12].try_into().unwrap()), 7);
    assert_eq!(u32::from_le_bytes(buf[12..16].try_into().unwrap()), 1);
    assert_eq!(&buf[48..50], &[0, 5]);
    assert_eq!(u16::from_le_bytes([buf[58], buf[59]]), 0x0045);
    assert_eq!(buf[60], 2);
    assert!(build_subpacket_item_transfer(0, 1, 1, &[]).is_err());
    assert!(build_subpacket_item_transfer(0, 1, 1, &[(1, 1); 10]).is_err());
}

/// kuluu-next-f6s0.27.19.1: one mythril cup (304) offered to Michaela (unique no 17064140,
/// index 204). The expected bytes are the reference client's c2s 0x036 payload for the same
/// trade, captured with the packet tap on the local lock server. The inventory index and
/// sync word differ per character and session, so both are inputs here.
#[test]
fn item_transfer_matches_the_reference_single_cup_trade() {
    let reference = "3620ad00cc600401010000000000000000000000000000000000000000000000\
                     000000000000000000000000000000002a000000000000000000cc0001000000";
    let reference: Vec<u8> = (0..reference.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&reference[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(reference.len(), 64);
    let built = build_subpacket_item_transfer(0x00ad, 17_064_140, 204, &[(0x2a, 1)]).unwrap();
    assert_eq!(built, reference);
}

#[test]
fn login_preserves_local_player_size_without_interpreting_other_flags() {
    for (mask, expected) in [
        (1, Some(0)),
        (2, Some(1)),
        (4, Some(2)),
        (0, None),
        (3, None),
        (8, None),
    ] {
        for gender in [0, 0x80] {
            let mut body = [0u8; 48];
            let flags = ((mask | gender) << 8) | 0x55u32;
            body[28..32].copy_from_slice(&flags.to_le_bytes());
            let login = ffxi_proto::decode::ServerLogin::decode(&body).unwrap();
            assert_eq!(login.graph_size(), expected);
            let events = sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body);
            let entity = events
                .iter()
                .find_map(|event| match event {
                    AgentEvent::EntityUpserted { entity, .. } => Some(entity),
                    _ => None,
                })
                .expect("local player seeded from LOGIN");
            assert_eq!(
                entity.char_flags,
                expected.map(|graph_size| ffxi_proto::decode::CharFlags {
                    graph_size,
                    ..Default::default()
                })
            );
        }
    }
}

/// Packet byte 0x27 of s2c 0x00A is body 0x23.
#[test]
fn login_carries_the_own_no_ground_shadow_bit() {
    for (byte, expected) in [(0x02, true), (0x00, false)] {
        let mut body = [0u8; 48];
        body[0x1D] = 1;
        body[0x23] = byte;
        let events = sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body);
        let flags = events
            .iter()
            .find_map(|event| match event {
                AgentEvent::EntityUpserted { entity, .. } => entity.char_flags,
                _ => None,
            })
            .expect("local player seeded from LOGIN");
        assert_eq!((flags.graph_size, flags.no_ground_shadow), (0, expected));
        assert_eq!(
            crate::wire_translate::char_flags_to_wire(flags).no_ground_shadow,
            expected
        );
    }
}

#[test]
fn key_item_request_waits_for_late_table_in_the_actual_map_loop() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(key_item_late_table_scenario());
}

async fn key_item_late_table_scenario() {
    use ffxi_proto::map::{c2s, s2c};
    use std::sync::{Arc, Mutex};

    let mut body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
    body[4..6].copy_from_slice(&1024u16.to_le_bytes());
    let login = fixture_packet(s2c::LOGIN, &body);
    let enterzone = fixture_packet(s2c::ENTERZONE, &[0; 4]);
    let mut table_body = vec![0; decode::ScenarioItem::WORDS * 8 + 4];
    let mut owned = [0; decode::ScenarioItem::WORDS];
    let mut seen = owned;
    fold_seen_ids_into_look_flags(3, &[1738, 1740], &mut owned);
    fold_seen_ids_into_look_flags(3, &[1740], &mut seen);
    for (i, flags) in owned.into_iter().chain(seen).enumerate() {
        table_body[i * 4..i * 4 + 4].copy_from_slice(&flags.to_le_bytes());
    }
    table_body[128..130].copy_from_slice(&3u16.to_le_bytes());
    let table = fixture_packet(s2c::SCENARIO_ITEM, &table_body);
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let packets = Arc::new(Mutex::new(Vec::new()));
    let observed = packets.clone();
    let (commands, mut command_rx) = mpsc::channel(4);
    commands
        .send(AgentCommand::MarkKeyItemsSeen {
            table_index: 3,
            ids: vec![1738],
        })
        .await
        .unwrap();
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0;
        let mut ready_ticks = 0;
        let mut table_sent = false;
        let mut finished = false;
        let mut taken = 0;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let connected = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                connected.send_encrypted(&login, 1, 0).await.unwrap();
                peer = Some(connected);
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            for sub in server_takes(&datagram, &mut taken) {
                if sub.opcode == c2s::ACTION
                    && u16::from_le_bytes(sub.data[6..8].try_into().unwrap())
                        == crate::state::ActionKind::SendResRdy.action_id()
                {
                    ready_ticks = 1;
                }
                if sub.opcode == c2s::SCENARIO_ITEM {
                    assert!(
                        table_sent,
                        "no key-item update may precede the authoritative table"
                    );
                    observed.lock().unwrap().push(sub.data.to_vec());
                    if !finished {
                        finished = true;
                        commands.send(AgentCommand::Disconnect).await.unwrap();
                    }
                }
            }
            if ready_ticks > 0 {
                ready_ticks += 1;
            }
            let reply: &[u8] = if count == BOOTSTRAP_DATAGRAMS + 1 {
                &enterzone
            } else if ready_ticks >= 3 && !table_sent {
                table_sent = true;
                &table
            } else {
                &[]
            };
            server_sends(peer, reply, (count - 1) as u16, taken).await;
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    let _auth = crate::auth_client::AuthSession {
        account_id: 1,
        session_hash: [0; 16],
        auth_code: crate::auth_client::LobbyAuthCode::NONE,
        playonline: None,
    };
    let bootstrap = fixture_bootstrap();
    let (events, mut event_rx) = crate::event_bus::EventSender::channel(256);
    let mut pending = key_items::PendingKeyItemsSeen::new(bootstrap.char_id);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut pending,
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await;
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome
        .expect("queued mark-seen must resume when its late table arrives")
        .is_ok());
    let sent = packets.lock().unwrap();
    assert_eq!(sent.len(), 1);
    let body = &sent[0];
    assert_eq!(
        u32::from_le_bytes(body[..4].try_into().unwrap()),
        FIXTURE_PLAYER_PINNED
    );
    assert_eq!(u16::from_le_bytes(body[68..70].try_into().unwrap()), 1024);
    assert_eq!(u16::from_le_bytes(body[70..72].try_into().unwrap()), 3);
    let flags: [u32; decode::ScenarioItem::WORDS] =
        std::array::from_fn(|i| u32::from_le_bytes(body[4 + i * 4..8 + i * 4].try_into().unwrap()));
    assert_eq!(
        decode::ScenarioItem::ids_from_flags(3, &flags),
        [1738, 1740]
    );
    let mut local_seen = false;
    while let Ok(event) = event_rx.try_recv() {
        if let AgentEvent::KeyItemsUpdated {
            table_index: 3,
            seen_ids,
            ..
        } = event
        {
            local_seen |= seen_ids == [1738, 1740];
        }
    }
    assert!(
        local_seen,
        "successful send must publish the updated local seen state"
    );
}

/// Heal and Sit requests reach the wire through one gate, whoever asks: two of each in a burst
/// send one 0x0E8 and one 0x0EA.
#[test]
fn a_burst_of_rest_requests_sends_one_packet_of_each_kind() {
    run_rest_request_burst(ffxi_proto::decode::animation::NONE, 1);
}

/// While the own status is 4, `/heal`, its stop request and `/sit` send nothing.
#[test]
fn rest_requests_send_nothing_at_the_event_status() {
    run_rest_request_burst(ffxi_proto::decode::animation::EVENT, 0);
}

fn run_rest_request_burst(status: u8, packets_of_each: usize) {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(rest_request_burst_scenario(status, packets_of_each));
}

async fn rest_request_burst_scenario(status: u8, packets_of_each: usize) {
    use ffxi_proto::map::{c2s, s2c};
    use std::sync::{Arc, Mutex};

    const STATUS_OFFSET: usize = 27;
    let mut login_body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
    login_body[STATUS_OFFSET] = status;
    let login = fixture_packet(s2c::LOGIN, &login_body);
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let opcodes = Arc::new(Mutex::new(Vec::new()));
    let observed = opcodes.clone();
    let (commands, mut command_rx) = mpsc::channel(8);
    for command in [
        AgentCommand::Heal {
            mode: HealMode::Toggle,
        },
        AgentCommand::Heal {
            mode: HealMode::Off,
        },
        AgentCommand::Sit {
            mode: HealMode::Toggle,
        },
        AgentCommand::Sit {
            mode: HealMode::Off,
        },
        AgentCommand::RequestConquest,
    ] {
        commands.send(command).await.unwrap();
    }
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0;
        let mut taken = 0;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let connected = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                connected.send_encrypted(&login, 1, 0).await.unwrap();
                peer = Some(connected);
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            for sub in server_takes(&datagram, &mut taken) {
                observed.lock().unwrap().push(sub.opcode);
                if sub.opcode == c2s::CONQUEST {
                    commands.send(AgentCommand::Disconnect).await.unwrap();
                }
            }
            peer.send_encrypted(&[], count as u16, taken).await.unwrap();
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    let bootstrap = fixture_bootstrap();
    let (events, _event_rx) = crate::event_bus::EventSender::channel(256);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await;
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.expect("the session ends on Disconnect").is_ok());
    let opcodes = opcodes.lock().unwrap();
    for id in [codec::CAMP, codec::SIT] {
        assert_eq!(
            opcodes.iter().filter(|&&opcode| opcode == id).count(),
            packets_of_each,
            "0x{id:03X} in {opcodes:04X?}"
        );
    }
}

/// The server answers only a datagram and drops a silent player, so a held zone-in event keeps
/// the periodic datagram even when every earlier packet is acknowledged. It carries no position
/// and no SendResRdy.
#[tokio::test]
async fn a_held_zone_in_event_keeps_the_periodic_datagram() {
    use ffxi_proto::map::{c2s, s2c};
    use std::sync::{Arc, Mutex};

    const ACT_INDEX: u16 = 0x400;
    const ACT_INDEX_OFFSET: usize = 4;
    const STATUS_OFFSET: usize = 27;
    const EVENT_NUM_OFFSET: usize = 0x5E;
    const ZONE: u16 = 235;
    const HELD: std::time::Duration = std::time::Duration::from_secs(3);
    const LEAST_DATAGRAMS: usize = 4;

    let mut login_body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
    login_body.resize(decode::ServerLogin::WEATHER_NUMBER_OFFSET, 0);
    login_body[ACT_INDEX_OFFSET..ACT_INDEX_OFFSET + 2].copy_from_slice(&ACT_INDEX.to_le_bytes());
    login_body[STATUS_OFFSET] = ffxi_proto::decode::animation::EVENT;
    login_body[EVENT_NUM_OFFSET..EVENT_NUM_OFFSET + 2].copy_from_slice(&ZONE.to_le_bytes());
    let mut zone_in = fixture_packet(s2c::LOGIN, &login_body);
    zone_in.extend(fixture_packet(s2c::ENTERZONE, &[0; 4]));
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    // The opcodes of each datagram after the one that carries c2s 0x011.
    let held = Arc::new(Mutex::new(Vec::<Vec<u16>>::new()));
    let observed = held.clone();
    let (commands, mut command_rx) = mpsc::channel(8);
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0;
        let mut taken = 0;
        let mut transition_seen = false;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let connected = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                connected.send_encrypted(&zone_in, 1, 0).await.unwrap();
                peer = Some(connected);
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            let opcodes: Vec<u16> = server_takes(&datagram, &mut taken)
                .iter()
                .map(|sub| sub.opcode)
                .collect();
            if transition_seen {
                observed.lock().unwrap().push(opcodes);
            } else if opcodes.contains(&c2s::ZONE_TRANSITION) {
                transition_seen = true;
                let commands = commands.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(HELD).await;
                    let _ = commands.send(AgentCommand::Disconnect).await;
                });
            }
            peer.send_encrypted(&[], count as u16, taken).await.unwrap();
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    let bootstrap = fixture_bootstrap();
    let (events, _event_rx) = crate::event_bus::EventSender::channel(256);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                emote_files: Default::default(),
                main_job: Default::default(),
                event_work: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await;
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.expect("the session ends on Disconnect").is_ok());
    let held = held.lock().unwrap();
    assert!(held.len() >= LEAST_DATAGRAMS, "{held:04X?}");
    assert!(
        !held
            .iter()
            .flatten()
            .any(|opcode| [c2s::POS, c2s::ACTION].contains(opcode)),
        "{held:04X?}"
    );
}

#[tokio::test]
async fn event_folder_publishes_self_readiness_clear_without_losing_entity_fast_path() {
    use crate::state::{Entity, EntityKind, SessionState, Stage, Vec3};

    for (removed_id, present, expected_other_changed) in
        [(7, true, true), (7, false, true), (8, true, false)]
    {
        let mut initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            self_vitals_ready: true,
            ..Default::default()
        };
        if present {
            initial.apply_event(&AgentEvent::EntityUpserted {
                entity: Entity {
                    id: removed_id,
                    act_index: 1,
                    kind: EntityKind::Pc,
                    name: None,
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
        }
        initial.take_pending_entities();
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        events_tx
            .send(AgentEvent::EntityRemoved { id: removed_id })
            .unwrap();
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;

        let batch = changes_rx
            .try_recv()
            .expect("changed state must publish a batch");
        assert_eq!(batch.other_changed, expected_other_changed);
        assert!(batch.upserts.is_empty());
        assert_eq!(batch.removals.contains(&removed_id), present);
        assert_eq!(batch.removals.len(), usize::from(present));
        assert!(changes_rx.try_recv().is_err());
        assert_eq!(state_rx.borrow().self_vitals_ready, removed_id != 7);
        assert!(state_rx.borrow().entities.is_empty());
    }
}

#[test]
fn complete_learned_packets_emit_receipts_and_preserve_all_four_command_sets() {
    use crate::state::SessionState;
    use ffxi_proto::map::s2c;
    let mut state = SessionState::default();
    for event in sub_packet_events(s2c::MAGIC_DATA, &[0; 128]) {
        assert!(state.apply_event(&event));
    }
    assert!(state.spells_known_received && state.spells_known.is_empty());
    for event in sub_packet_events(s2c::COMMAND_DATA, &[0; 224]) {
        assert!(state.apply_event(&event));
    }
    assert!(state.command_data_received);
    assert_eq!(state.job_traits_known, Some(vec![]));
    let mut spells = [0u8; 128];
    spells[1] = 2;
    spells[127] = 128;
    for event in sub_packet_events(s2c::MAGIC_DATA, &spells) {
        state.apply_event(&event);
    }
    assert_eq!(state.spells_known, [9, 1023]);
    let mut commands = [0u8; 224];
    commands[0] = 2;
    commands[64] = 16;
    commands[128] = 64;
    commands[192] = 128;
    commands[223] = 128;
    for event in sub_packet_events(s2c::COMMAND_DATA, &commands) {
        state.apply_event(&event);
    }
    assert_eq!(state.weaponskills_known, [1]);
    assert_eq!(state.job_abilities_known, [4]);
    assert_eq!(state.pet_abilities_known, [6]);
    assert_eq!(state.job_traits_known, Some(vec![7, 255]));
    assert!(state.spells_known_received && state.command_data_received);
}

#[test]
fn truncated_learned_packets_do_not_create_receipts_or_replace_acquired_sets() {
    use crate::state::SessionState;
    use ffxi_proto::map::s2c;
    let mut state = SessionState::default();
    for (opcode, body) in [
        (s2c::MAGIC_DATA, vec![0u8; 127]),
        (s2c::COMMAND_DATA, vec![0u8; 223]),
    ] {
        assert!(sub_packet_events(opcode, &body).is_empty());
    }
    assert!(!state.spells_known_received && !state.command_data_received);
    assert_eq!(state.job_traits_known, None);
    state.apply_event(&AgentEvent::SpellsKnownUpdated { ids: vec![9] });
    state.apply_event(&AgentEvent::CommandDataUpdated {
        weapon_skills: vec![32],
        job_abilities: vec![16],
        pet_abilities: vec![3],
        traits: Some(vec![7]),
    });
    for opcode in [s2c::MAGIC_DATA, s2c::COMMAND_DATA] {
        for event in sub_packet_events(opcode, &[0; 2]) {
            state.apply_event(&event);
        }
    }
    assert!(state.spells_known_received && state.command_data_received);
    assert_eq!(state.spells_known, [9]);
    assert_eq!(state.weaponskills_known, [32]);
    assert_eq!(state.job_traits_known, Some(vec![7]));
}

#[tokio::test]
async fn first_empty_learned_packet_publishes_non_entity_change_batch() {
    use crate::state::SessionState;
    use ffxi_proto::map::s2c;
    for (opcode, bytes) in [(s2c::MAGIC_DATA, 128), (s2c::COMMAND_DATA, 224)] {
        let initial = SessionState::default();
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        let packet_events = sub_packet_events(opcode, &vec![0; bytes]);
        assert_eq!(packet_events.len(), 1);
        for event in packet_events {
            events_tx.send(event).unwrap();
        }
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        let batch = changes_rx
            .try_recv()
            .expect("first complete empty bitmap must publish");
        assert!(batch.other_changed);
        assert!(batch.upserts.is_empty() && batch.removals.is_empty());
        assert!(changes_rx.try_recv().is_err());
        let state = state_rx.borrow();
        if opcode == s2c::MAGIC_DATA {
            assert!(state.spells_known_received && state.spells_known.is_empty());
        } else {
            assert!(state.command_data_received);
            assert_eq!(state.job_traits_known, Some(vec![]));
        }
    }
}

#[tokio::test]
async fn event_folder_publishes_receipt_only_self_removal() {
    let initial = crate::state::SessionState {
        char_id: Some(7),
        stage: crate::state::Stage::InZone,
        received_self_server_status: Some(0),
        self_vitals_ready: false,
        ..Default::default()
    };
    let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
    let (events_tx, _observer) = EventSender::channel(1);
    let fold_rx = events_tx.subscribe_fold();
    let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
    events_tx.send(AgentEvent::EntityRemoved { id: 7 }).unwrap();
    drop(events_tx);
    run_event_folder(fold_rx, state_tx, changes_tx).await;
    let batch = changes_rx
        .try_recv()
        .expect("receipt clear must publish a full snapshot batch");
    assert!(batch.other_changed);
    assert!(batch.upserts.is_empty() && batch.removals.is_empty());
    assert!(changes_rx.try_recv().is_err());
    assert_eq!(state_rx.borrow().received_self_server_status, None);
    assert!(!state_rx.borrow().self_vitals_ready);
}

#[test]
fn mount_packet_dispatch_rejects_truncation_and_retains_padded_complete_ids() {
    use ffxi_proto::map::s2c;
    for len in 0..8 {
        assert!(sub_packet_events(s2c::MOUNT_DATA, &[0; 8][..len]).is_empty());
    }
    let events = sub_packet_events(s2c::MOUNT_DATA, &[0x81, 1, 0, 0, 0, 0, 0, 0x80, 255, 255]);
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0], AgentEvent::MountsKnownUpdated { ids } if ids == &[0, 7, 8, 63]));
}

#[tokio::test]
async fn mount_packet_folder_publishes_first_empty_and_complete_replacements_only() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    for (previous, body, expected, changed) in [
        (None, [0; 8], vec![], true),
        (Some(vec![]), [0; 8], vec![], false),
        (Some(vec![7]), [0; 8], vec![], true),
        (Some(vec![]), [1, 0, 0, 0, 0, 0, 0, 128], vec![0, 63], true),
        (
            Some(vec![0, 63]),
            [1, 0, 0, 0, 0, 0, 0, 128],
            vec![0, 63],
            false,
        ),
    ] {
        let initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            mounts_known: previous,
            ..Default::default()
        };
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        let events = sub_packet_events(s2c::MOUNT_DATA, &body);
        assert_eq!(events.len(), 1);
        for event in events {
            events_tx.send(event).unwrap();
        }
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        if changed {
            let batch = changes_rx
                .try_recv()
                .expect("complete changed mount catalog must publish");
            assert!(batch.other_changed);
            assert!(batch.upserts.is_empty() && batch.removals.is_empty());
        }
        assert!(changes_rx.try_recv().is_err());
        assert_eq!(state_rx.borrow().mounts_known, Some(expected));
    }
}

#[test]
fn login_form_dispatch_is_optional_self_qualified_and_follows_zone_invalidation() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::{decode::ServerLogin, map::s2c};
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for (received_actor, recipient) in [(7, 7), (8, 7), (0, 7), (7, 0)] {
        for form_word in [0u16, 31, 0x8000, u16::MAX] {
            let mut body = login_fixture_body(received_actor, [0.0; 3]);
            body.resize(ServerLogin::SELF_LOGIN_FORM_OFFSET + 2, 0);
            body[ServerLogin::SELF_LOGIN_FORM_OFFSET..].copy_from_slice(&form_word.to_le_bytes());
            let events = sub_packet_events_for_actor(s2c::LOGIN, &body, &names, recipient);
            let receipt = events
                .iter()
                .position(|event| matches!(event, AgentEvent::SelfLoginFormReceived { .. }));
            if received_actor == 7 && recipient == 7 {
                let receipt = receipt.expect("matching LOGIN must publish genuine form");
                let zone = events
                    .iter()
                    .position(|event| matches!(event, AgentEvent::ZoneChanged { .. }))
                    .unwrap();
                assert!(zone < receipt);
                let mut state = SessionState {
                    char_id: Some(7),
                    stage: Stage::InZone,
                    received_self_login_form: Some(1),
                    received_clistatus_main_job: Some(23),
                    ..Default::default()
                };
                for event in events {
                    state.apply_event(&event);
                }
                assert_eq!(state.received_self_login_form, Some(form_word));
                assert_eq!(state.received_clistatus_main_job, None);
            } else {
                assert_eq!(receipt, None);
            }
            body.pop();
            assert!(
                !sub_packet_events_for_actor(s2c::LOGIN, &body, &names, recipient)
                    .iter()
                    .any(|event| matches!(event, AgentEvent::SelfLoginFormReceived { .. }))
            );
        }
    }
}

#[test]
fn a_login_send_count_is_published_until_the_named_king_npcs_arrive() {
    use crate::state::SessionState;
    use ffxi_proto::map::s2c;
    const SEND_COUNT_AT: usize = 0xA8;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut body = login_fixture_body(7, [0.0; 3]);
    body.resize(SEND_COUNT_AT + 2, 0);
    body[SEND_COUNT_AT..].copy_from_slice(&2u16.to_le_bytes());
    let events = sub_packet_events_for_actor(s2c::LOGIN, &body, &names, 7);
    let mut state = SessionState {
        arrival_entities_awaited: 9,
        ..Default::default()
    };
    for event in &events {
        state.apply_event(event);
    }
    assert_eq!(state.arrival_entities_awaited, 2);
}

#[test]
fn blue_login_job_fields_require_accepted_self_and_follow_zone_invalidation() {
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for (actor, recipient) in [(7, 7), (8, 7), (0, 7), (7, 0)] {
        let mut body = login_fixture_body(actor, [0.0; 3]);
        body.resize(180, 0);
        body[44..48].copy_from_slice(&231u32.to_le_bytes());
        body[176] = 16;
        body[179] = 1;
        let events = sub_packet_events_for_actor(s2c::LOGIN, &body, &names, recipient);
        let receipt = events
            .iter()
            .position(|event| matches!(event, AgentEvent::SelfBlueMagicSource { .. }));
        if actor == 7 && recipient == 7 {
            let receipt = receipt.unwrap();
            let zone = events
                .iter()
                .position(|event| matches!(event, AgentEvent::ZoneChanged { .. }))
                .unwrap();
            assert!(zone < receipt);
            let AgentEvent::SelfBlueMagicSource { source, .. } = &events[receipt] else {
                unreachable!()
            };
            assert!(source.jobs.is_none());
            assert_eq!(
                source.tables[0],
                kuluu_snapshot::BlueMagicTableSource::Unknown
            );
        } else {
            assert!(receipt.is_none());
        }
        body.pop();
        let events = sub_packet_events_for_actor(s2c::LOGIN, &body, &names, recipient);
        for event in events {
            if let AgentEvent::SelfBlueMagicSource { source, .. } = event {
                assert!(source.jobs.is_none());
            }
        }
    }
    for length in [92, 127, 128] {
        let body = vec![0; length];
        let events = sub_packet_events_for_actor(s2c::JOB_INFO, &body, &names, 7);
        assert!(events
            .iter()
            .any(|event| matches!(event, AgentEvent::JobInfoUpdated { .. })));
        assert!(!events
            .iter()
            .any(|event| matches!(event, AgentEvent::SelfBlueMagicSource { .. })));
    }
}

#[tokio::test]
async fn complete_clistatus_job_zero_publishes_without_manufacturing_login_form() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for len in 0..82 {
        assert!(
            !sub_packet_events_for_actor(s2c::CLISTATUS, &vec![0; len], &names, 7)
                .iter()
                .any(|event| matches!(event, AgentEvent::SelfCliStatusMainJobReceived { .. }))
        );
    }
    assert!(
        !sub_packet_events_for_actor(s2c::CLISTATUS, &[0; 82], &names, 0)
            .iter()
            .any(|event| matches!(event, AgentEvent::SelfCliStatusMainJobReceived { .. }))
    );
    let mut positive = [0; 82];
    positive[8] = 23;
    let events = sub_packet_events_for_actor(s2c::CLISTATUS, &positive, &names, 7);
    assert!(events.iter().any(|event| matches!(
        event,
        AgentEvent::SelfCliStatusMainJobReceived {
            char_id: 7,
            main_job: 23
        }
    )));
    for previous in [None, Some(0)] {
        let initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            char_stats: Some(Default::default()),
            received_clistatus_main_job: previous,
            ..Default::default()
        };
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        for event in sub_packet_events_for_actor(s2c::CLISTATUS, &[0; 82], &names, 7) {
            events_tx.send(event).unwrap();
        }
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        let batch = changes_rx
            .try_recv()
            .expect("first complete zero job tuple must publish");
        assert!(batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty());
        assert!(changes_rx.try_recv().is_err());
        assert_eq!(state_rx.borrow().received_clistatus_main_job, Some(0));
        assert_eq!(state_rx.borrow().received_self_login_form, None);
    }
}

#[tokio::test]
async fn event_folder_publishes_mode_receipt_only_self_removal() {
    use crate::state::{SessionState, Stage};
    for (form, job) in [(Some(0), None), (None, Some(0)), (Some(31), Some(23))] {
        for removed in [7, 8] {
            let initial = SessionState {
                char_id: Some(7),
                stage: Stage::InZone,
                received_self_login_form: form,
                received_clistatus_main_job: job,
                ..Default::default()
            };
            assert!(
                !initial.self_vitals_ready
                    && initial.received_self_server_status.is_none()
                    && initial.entities.is_empty()
            );
            let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
            let (events_tx, _observer) = EventSender::channel(1);
            let fold_rx = events_tx.subscribe_fold();
            let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
            events_tx
                .send(AgentEvent::EntityRemoved { id: removed })
                .unwrap();
            drop(events_tx);
            run_event_folder(fold_rx, state_tx, changes_tx).await;
            if removed == 7 {
                let batch = changes_rx
                    .try_recv()
                    .expect("mode receipt clear must publish");
                assert!(
                    batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty()
                );
                assert_eq!(
                    (
                        state_rx.borrow().received_self_login_form,
                        state_rx.borrow().received_clistatus_main_job
                    ),
                    (None, None)
                );
            } else {
                assert_eq!(
                    (
                        state_rx.borrow().received_self_login_form,
                        state_rx.borrow().received_clistatus_main_job
                    ),
                    (form, job)
                );
            }
            assert!(changes_rx.try_recv().is_err());
        }
    }
}

fn self_effect_source_body(actor: u32) -> [u8; 80] {
    let mut body = [0; 80];
    body[..32].fill(255);
    body[32..36].copy_from_slice(&actor.to_le_bytes());
    body[38] = 100;
    body
}

#[test]
fn genuine_effect_dispatch_is_complete_self_qualified_and_precedes_legacy_status() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for (actor, recipient) in [(7, 7), (8, 7), (0, 7), (7, 0), (0, 0)] {
        let mut body = self_effect_source_body(actor);
        body[0] = 0;
        body[72] = 0xE4;
        body[79] = 0xC0;
        let events = sub_packet_events_for_actor(s2c::CHAR_STATUS, &body, &names, recipient);
        let effects = events
            .iter()
            .position(|event| matches!(event, AgentEvent::SelfStatusEffectsReceived { .. }));
        if actor == 7 && recipient == 7 {
            let position = effects.expect("complete self source must publish effects");
            let animation = events
                .iter()
                .position(|event| matches!(event, AgentEvent::SelfServerStatus { .. }))
                .unwrap();
            assert!(position < animation);
            let mut state = SessionState {
                char_id: Some(7),
                stage: Stage::InZone,
                cs_mount_armed: true,
                self_server_status: ffxi_proto::decode::animation::MOUNT,
                ..Default::default()
            };
            for event in &events {
                state.apply_event(event);
            }
            let slots = state.received_self_status_effects.unwrap();
            assert_eq!(&slots[..4], &[Some(0), Some(511), Some(767), Some(1023)]);
            assert_eq!(slots[31], Some(1023));
            assert_eq!(
                state.self_server_status,
                ffxi_proto::decode::animation::MOUNT
            );
        } else {
            assert_eq!(effects, None);
        }
        for len in 0..80 {
            assert!(!sub_packet_events_for_actor(
                s2c::CHAR_STATUS,
                &body[..len],
                &names,
                recipient
            )
            .iter()
            .any(|event| matches!(event, AgentEvent::SelfStatusEffectsReceived { .. })));
        }
    }
}

#[test]
fn self_char_status_sets_and_clears_the_own_invisible_flag() {
    use crate::state::SessionState;
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut state = SessionState {
        char_id: Some(7),
        ..Default::default()
    };
    state.apply_event(&AgentEvent::EntityUpserted {
        entity: crate::state::tests::make_test_entity(7, None, EntityKind::Pc),
        pos_present: true,
    });
    // Flags1 words with and without the invisible bit.
    let steps = [
        (7u32, 0x0064_8032u32, true),
        (8, 0x0064_0032, true),
        (7, 0x0064_0032, false),
        (8, 0x0064_8032, false),
    ];
    for (actor, flags1, invis) in steps {
        let mut body = self_effect_source_body(actor);
        body[0x28..0x2C].copy_from_slice(&flags1.to_le_bytes());
        for event in sub_packet_events_for_actor(s2c::CHAR_STATUS, &body, &names, 7) {
            state.apply_event(&event);
        }
        assert_eq!(
            state.entities[0].char_flags.is_some_and(|f| f.invis),
            invis,
            "actor {actor} flags {flags1:#x}"
        );
    }
}

#[test]
fn self_char_status_carries_the_own_hide_flag_to_the_snapshot() {
    use crate::state::SessionState;
    use crate::wire_translate::state_to_snapshot;
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut state = SessionState {
        char_id: Some(7),
        ..Default::default()
    };
    for (flags0, hide) in [(1u32, true), (0, false)] {
        let mut body = self_effect_source_body(7);
        body[0x24..0x28].copy_from_slice(&flags0.to_le_bytes());
        for event in sub_packet_events_for_actor(s2c::CHAR_STATUS, &body, &names, 7) {
            state.apply_event(&event);
        }
        assert_eq!(state_to_snapshot(&state).self_hide_flag, hide);
    }
}

#[test]
fn an_event_mode_word_goes_out_with_the_event_session() {
    use crate::state::CutsceneCue;
    let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
    let mut scope = crate::event_dialog::CutsceneScope::default();
    let mut modes = |scope: &mut crate::event_dialog::CutsceneScope, mode: Option<u16>| {
        match mode {
            Some(mode) => scope.set_server_mode(mode, &tx),
            None => scope.start(7, &tx),
        }
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|event| match event {
                AgentEvent::CutsceneCue {
                    cue: CutsceneCue::ServerMode { mode },
                } => Some(mode),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(modes(&mut scope, Some(0x010B)).is_empty(), "not open yet");
    assert_eq!(modes(&mut scope, None), [0x010B]);
    assert!(modes(&mut scope, Some(0x010B)).is_empty(), "unchanged");
    assert_eq!(modes(&mut scope, Some(0)), [0], "a chained event");
    scope.end(crate::event_dialog::EventSessionExit::ScriptEnded, &tx);
    assert!(modes(&mut scope, None).is_empty(), "the end drops the word");
}

#[tokio::test]
async fn genuine_complete_empty_effect_source_publishes_once_and_empties_the_ribbon() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for previous in [None, Some([None; 32])] {
        let initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            received_self_status_effects: previous,
            status_icons: if previous.is_none() {
                vec![47, 229]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        for _ in 0..2 {
            let source = sub_packet_events_for_actor(
                s2c::CHAR_STATUS,
                &self_effect_source_body(7),
                &names,
                7,
            );
            let event = source
                .into_iter()
                .find(|event| matches!(event, AgentEvent::SelfStatusEffectsReceived { .. }))
                .unwrap();
            events_tx.send(event).unwrap();
        }
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        if previous.is_none() {
            let batch = changes_rx
                .try_recv()
                .expect("first complete empty effects must publish");
            assert!(batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty());
        }
        assert!(changes_rx.try_recv().is_err());
        assert_eq!(
            state_rx.borrow().received_self_status_effects,
            Some([None; 32])
        );
        assert!(state_rx.borrow().status_icons.is_empty());
    }
}

#[tokio::test]
async fn effect_receipt_only_self_removal_forces_full_snapshot_publication() {
    use crate::state::{SessionState, Stage};
    for removed in [7, 8] {
        let initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            received_self_status_effects: Some([None; 32]),
            ..Default::default()
        };
        assert!(
            initial.entities.is_empty()
                && !initial.self_vitals_ready
                && initial.received_self_server_status.is_none()
                && initial.received_self_login_form.is_none()
                && initial.received_clistatus_main_job.is_none()
        );
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        events_tx
            .send(AgentEvent::EntityRemoved { id: removed })
            .unwrap();
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        if removed == 7 {
            let batch = changes_rx
                .try_recv()
                .expect("receipt-only self removal must publish");
            assert!(batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty());
            assert_eq!(state_rx.borrow().received_self_status_effects, None);
        } else {
            assert_eq!(
                state_rx.borrow().received_self_status_effects,
                Some([None; 32])
            );
        }
        assert!(changes_rx.try_recv().is_err());
    }
}

fn feed_recast_packet(
    opcode: u16,
    body: &[u8],
    tx: &EventSender,
    owner: &mut ReceivedSpellRecasts,
) {
    let mut ctx = MapConnectionContext::for_test(tx.clone(), 7);
    std::mem::swap(&mut ctx.spell_recasts, owner);
    handle_sub_packet(
        &framing::SubPacket {
            opcode,
            sequence: 0,
            data: body,
        },
        &mut ctx,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        &mut ChatReceiptScope::new(false),
    );
    std::mem::swap(&mut ctx.spell_recasts, owner);
}

fn recast_battle_body(actor: u32, kind: u8, id: u32, info: Option<u32>) -> Vec<u8> {
    let mut writer = BattleBitWriter::new(8);
    writer.write(u64::from(actor), 32);
    writer.write(0, 6);
    writer.write(0, 4);
    writer.write(u64::from(kind), 4);
    writer.write(u64::from(id), 32);
    if let Some(info) = info {
        writer.write(u64::from(info), 32);
    }
    writer.into_bytes()
}

#[test]
fn battle_header_preserves_complete_zero_and_five_separately_from_truncated_info() {
    for info in [None, Some(0), Some(5), Some(0xABCD0005)] {
        let header = decode_battle2_header(&recast_battle_body(7, 4, 1, info)).unwrap();
        assert_eq!(header.info, info);
        assert_eq!(
            (header.actor_id, header.action_kind, header.action_id),
            (7, 4, 1)
        );
    }
}

#[tokio::test]
async fn ordered_packet_recasts_survive_owner_transfer_and_publish_through_the_folder() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    use kuluu_snapshot::{SpellRecastBasis, SpellRecastState};
    use std::time::Duration;
    let (tx, mut observer) = EventSender::channel(64);
    let fold = tx.subscribe_fold();
    let mut owner =
        ReceivedSpellRecasts::new(7, spell_recasts::synthetic_metadata(5000), tx.clone());
    let mut login = login_fixture_body(7, [0.0; 3]);
    login[44..48].copy_from_slice(&100u32.to_le_bytes());
    feed_recast_packet(s2c::LOGIN, &login, &tx, &mut owner);
    owner.outgoing(1, 30_000, std::time::Instant::now());
    feed_recast_packet(
        s2c::CHAR_STATUS,
        &self_effect_source_body(7),
        &tx,
        &mut owner,
    );
    feed_recast_packet(
        s2c::BATTLE2,
        &recast_battle_body(7, 4, 1, Some(5)),
        &tx,
        &mut owner,
    );
    let observed: Vec<_> = std::iter::from_fn(|| observer.try_recv().ok()).collect();
    let effect = observed
        .iter()
        .position(|e| matches!(e, AgentEvent::SelfStatusEffectsReceived { .. }))
        .unwrap();
    let action = observed
        .iter()
        .position(|e| {
            matches!(
                e,
                AgentEvent::ActionStarted {
                    actor_id: 7,
                    action_kind: 4,
                    action_id: 1,
                    ..
                }
            )
        })
        .unwrap();
    let received = observed.iter().position(|e| matches!(e, AgentEvent::SpellRecastsUpdated { update } if update.projection.as_ref().is_some_and(|p| matches!(p.state(1), SpellRecastState::Received { next_seconds: 5, basis: SpellRecastBasis::ReceivedDuration })))).unwrap();
    assert!(effect < action && action < received);
    let mut received_state = SessionState {
        char_id: Some(7),
        zone_id: Some(100),
        stage: Stage::MapBootstrap,
        ..Default::default()
    };
    for event in &observed {
        received_state.apply_event(event);
    }
    let projection = crate::wire_translate::state_to_snapshot(&received_state)
        .spell_recasts
        .unwrap();
    assert_eq!(
        projection.state(1),
        SpellRecastState::Received {
            next_seconds: 5,
            basis: SpellRecastBasis::ReceivedDuration,
        }
    );
    let mut continuation_owner = owner;
    let after_finish = std::time::Instant::now();
    assert_eq!(
        continuation_owner.blocks_send(1, after_finish),
        Some(spell_recasts::SendBlock::ReceivedRecast)
    );
    continuation_owner.publish(after_finish + Duration::from_secs(5));
    assert_eq!(
        continuation_owner.blocks_send(1, after_finish + Duration::from_secs(5)),
        None
    );
    let (state_tx, state_rx) = tokio::sync::watch::channel(SessionState {
        char_id: Some(7),
        zone_id: Some(100),
        stage: Stage::MapBootstrap,
        ..Default::default()
    });
    let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
    drop(continuation_owner);
    drop(tx);
    run_event_folder(fold, state_tx, changes_tx).await;
    assert!(changes_rx.try_recv().unwrap().other_changed);
    // Owner teardown publishes a versioned clear after the received zero.
    assert!(state_rx.borrow().spell_recasts.is_none());
}

#[tokio::test]
async fn recast_only_self_removal_forces_full_snapshot_without_entity_changes() {
    use crate::state::{SessionState, Stage};
    use kuluu_snapshot::{SpellRecastSnapshot, SpellRecastSource};
    for removed in [7, 8] {
        let initial = SessionState {
            char_id: Some(7),
            zone_id: Some(100),
            stage: Stage::InZone,
            spell_recasts: Some(SpellRecastSnapshot {
                actor_id: 7,
                zone_id: 100,
                epoch: 1,
                revision: 1,
                source: SpellRecastSource::QualifiedOriginalCatalog,
                entries: vec![],
            }),
            ..Default::default()
        };
        assert!(!initial.self_vitals_ready && initial.entities.is_empty());
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events, _observer) = EventSender::channel(1);
        let fold = events.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        events
            .send(AgentEvent::EntityRemoved { id: removed })
            .unwrap();
        drop(events);
        run_event_folder(fold, state_tx, changes_tx).await;
        if removed == 7 {
            let changes = changes_rx
                .try_recv()
                .expect("scalar-only clear needs a full snapshot");
            assert!(
                changes.other_changed && changes.upserts.is_empty() && changes.removals.is_empty()
            );
            assert!(state_rx.borrow().spell_recasts.is_none());
        } else {
            assert!(changes_rx.try_recv().is_err());
            assert!(state_rx.borrow().spell_recasts.is_some());
        }
    }
}

/// The reply captured on the reference in zone 230
/// (docs/map-member-pins-cause-implement-084c-w593-20261226.json).
#[test]
fn a_map_member_reply_reaches_the_viewer() {
    let body = [
        0x0d, 0, 0, 0, 0xe6, 0, 0, 0, 0xcd, 0xcc, 0x2c, 0xc0, 0, 0, 0, 0x40, 0, 0, 0xa0, 0xc1,
    ];
    let events = sub_packet_events(ffxi_proto::map::s2c::MAP_GROUP, &body);
    let viewer: Vec<_> = events
        .into_iter()
        .filter_map(crate::wire_translate::event_to_viewer_event)
        .collect();
    let [kuluu_snapshot::ViewerEvent::MapGroupMember { id, zone, pos }] = viewer.as_slice() else {
        panic!("one member position expected, got {viewer:?}");
    };
    assert_eq!((*id, *zone), (13, 230));
    assert_eq!((pos.x, pos.y, pos.z), (-2.7, -20.0, 2.0));
}

#[test]
fn packet_fold_emits_atomic_job_context_before_legacy_compatibility_mirror() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    for jobs in [[0, 0, 0, 0], [255, 254, 253, 252], [3, 11, 1, 5]] {
        for len in [82, 108, 112] {
            let mut body = vec![0; len];
            body[8..12].copy_from_slice(&jobs);
            let events = sub_packet_events_for_actor(s2c::CLISTATUS, &body, &names, 7);
            let context = kuluu_snapshot::CliStatusJobContext {
                main_job: jobs[0],
                main_level: jobs[1],
                sub_job: jobs[2],
                sub_level: jobs[3],
            };
            assert!(
                matches!(events.first(), Some(AgentEvent::SelfCliStatusJobsReceived { char_id: 7, jobs }) if *jobs == context)
            );
            assert!(
                matches!(events.get(1), Some(AgentEvent::SelfCliStatusMainJobReceived { char_id: 7, main_job }) if *main_job == context.main_job)
            );
            let mut state = SessionState {
                char_id: Some(7),
                stage: Stage::InZone,
                ..Default::default()
            };
            assert!(state.apply_event(&events[0]));
            assert_eq!(state.received_clistatus_jobs, Some(context));
            assert_eq!(state.received_clistatus_main_job, Some(context.main_job));
            assert!(!state.apply_event(&events[1]));
        }
    }
    for len in 0..82 {
        assert!(
            !sub_packet_events_for_actor(s2c::CLISTATUS, &vec![0; len], &names, 7)
                .iter()
                .any(|e| matches!(e, AgentEvent::SelfCliStatusJobsReceived { .. }))
        );
    }
}

#[test]
fn packet_fold_qualifies_complete_ability_and_subtype_five_sources_independently() {
    use crate::state::{SessionState, Stage};
    use ffxi_proto::map::s2c;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let ready = |events: &[AgentEvent]| {
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::SelfAbilityRecastsReceived { char_id: 7 }))
    };
    for len in 0..256 {
        let events = sub_packet_events_for_actor(s2c::ABIL_RECAST, &vec![255; len], &names, 7);
        assert!(matches!(
            events.first(),
            Some(AgentEvent::AbilityRecastsUpdated { .. })
        ));
        assert!(!ready(&events));
    }
    for len in [256, 260] {
        for fill in [0, 255] {
            for recipient in [0, 7] {
                let events = sub_packet_events_for_actor(
                    s2c::ABIL_RECAST,
                    &vec![fill; len],
                    &names,
                    recipient,
                );
                assert!(matches!(
                    events.first(),
                    Some(AgentEvent::AbilityRecastsUpdated { .. })
                ));
                assert_eq!(ready(&events), recipient != 0);
            }
        }
    }
    let mut body = [0xA5; 156];
    body[..2].copy_from_slice(&5u16.to_le_bytes());
    let operands = std::array::from_fn(|job| [0u16, 255, 256, 550, 1200, 32768, 65535][job % 7]);
    for (job, word) in operands.iter().enumerate() {
        body[12 + 6 * job..14 + 6 * job].copy_from_slice(&word.to_le_bytes());
    }
    let mut state = SessionState {
        char_id: Some(7),
        stage: Stage::InZone,
        ..Default::default()
    };
    for event in sub_packet_events_for_actor(s2c::ABIL_RECAST, &[0; 256], &names, 7) {
        state.apply_event(&event);
    }
    for len in [152, 156] {
        let events = sub_packet_events_for_actor(s2c::MISCDATA, &body[..len], &names, 7);
        assert!(events.iter().any(|e| matches!(e, AgentEvent::SelfJobSupplementReceived { char_id: 7, operands: actual } if *actual == operands)));
        for event in events {
            state.apply_event(&event);
        }
    }
    for len in 0..152 {
        let events = sub_packet_events_for_actor(s2c::MISCDATA, &body[..len], &names, 7);
        assert!(!events
            .iter()
            .any(|e| matches!(e, AgentEvent::SelfJobSupplementReceived { .. })));
        for event in events {
            state.apply_event(&event);
        }
    }
    for subtype in [0u16, 9, 256, 261, 65535] {
        body[..2].copy_from_slice(&subtype.to_le_bytes());
        let events = sub_packet_events_for_actor(s2c::MISCDATA, &body, &names, 7);
        assert!(!events
            .iter()
            .any(|e| matches!(e, AgentEvent::SelfJobSupplementReceived { .. })));
        for event in events {
            state.apply_event(&event);
        }
    }
    for event in sub_packet_events_for_actor(s2c::ABIL_RECAST, &[0; 255], &names, 7) {
        state.apply_event(&event);
    }
    assert!(state.ability_recasts_received);
    assert_eq!(state.received_miscdata_job_operands, Some(operands));
    assert_eq!(state.received_clistatus_jobs, None);
    body[..2].copy_from_slice(&5u16.to_le_bytes());
    assert!(
        !sub_packet_events_for_actor(s2c::MISCDATA, &body, &names, 0)
            .iter()
            .any(|e| matches!(e, AgentEvent::SelfJobSupplementReceived { .. }))
    );
}

#[tokio::test]
async fn each_admission_receipt_alone_forces_full_publication_on_self_removal() {
    use crate::state::{SessionState, Stage};
    for kind in 0..3 {
        for removed in [7, 8] {
            let mut initial = SessionState {
                char_id: Some(7),
                stage: Stage::InZone,
                ..Default::default()
            };
            match kind {
                0 => {
                    initial.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                        main_job: 0,
                        main_level: 0,
                        sub_job: 0,
                        sub_level: 0,
                    })
                }
                1 => initial.ability_recasts_received = true,
                _ => initial.received_miscdata_job_operands = Some([0; 24]),
            }
            let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
            let (events_tx, _observer) = EventSender::channel(1);
            let fold_rx = events_tx.subscribe_fold();
            let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
            events_tx
                .send(AgentEvent::EntityRemoved { id: removed })
                .unwrap();
            drop(events_tx);
            run_event_folder(fold_rx, state_tx, changes_tx).await;
            if removed == 7 {
                let batch = changes_rx
                    .try_recv()
                    .expect("receipt-only clear must publish");
                assert!(
                    batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty()
                );
                let state = state_rx.borrow();
                assert_eq!(state.received_clistatus_jobs, None);
                assert!(!state.ability_recasts_received);
                assert_eq!(state.received_miscdata_job_operands, None);
            }
            assert!(changes_rx.try_recv().is_err());
        }
    }
}

#[tokio::test]
async fn first_admission_receipt_publishes_once_without_entity_changes() {
    use crate::state::{SessionState, Stage};
    for event in [
        AgentEvent::SelfCliStatusJobsReceived {
            char_id: 7,
            jobs: kuluu_snapshot::CliStatusJobContext {
                main_job: 0,
                main_level: 0,
                sub_job: 0,
                sub_level: 0,
            },
        },
        AgentEvent::SelfAbilityRecastsReceived { char_id: 7 },
        AgentEvent::SelfJobSupplementReceived {
            char_id: 7,
            operands: [0; 24],
        },
    ] {
        let initial = SessionState {
            char_id: Some(7),
            stage: Stage::InZone,
            ..Default::default()
        };
        let (state_tx, _state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        events_tx.send(event.clone()).unwrap();
        events_tx.send(event).unwrap();
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        let batch = changes_rx
            .try_recv()
            .expect("first source receipt must publish");
        assert!(batch.other_changed && batch.upserts.is_empty() && batch.removals.is_empty());
        assert!(changes_rx.try_recv().is_err());
    }
}

#[test]
fn received_preparation_value_survives_publication_and_truncation_without_using_animation() {
    for value in [0_u32, 1, 144, 65537, 131071] {
        let mut w = BattleBitWriter::new(8);
        for (number, bits) in [
            (3_u64, 32),
            (1, 6),
            (1, 4),
            (8, 4),
            (u64::from(u32::from_le_bytes(*b"cawh")), 32),
            (0, 32),
            (3, 32),
            (1, 4),
            (0, 3),
            (0, 2),
            (987, 12),
            (0, 5),
            (0, 2),
            (0, 3),
            (u64::from(value), 17),
        ] {
            w.write(number, bits);
        }
        let body = w.into_bytes();
        let header = decode_battle2_header(&body).unwrap();
        assert_eq!(header.animation, Some(987));
        assert_eq!(header.first_value, Some(value));
        let events = sub_packet_events(ffxi_proto::map::s2c::BATTLE2, &body);
        let receipt = events
            .into_iter()
            .find(|event| matches!(event, AgentEvent::ActionStarted { .. }))
            .unwrap();
        let wire = crate::wire_translate::event_to_viewer_event(receipt).unwrap();
        assert!(
            matches!(wire, kuluu_snapshot::ViewerEvent::ActionStarted { first_value: Some(received), animation: Some(987), .. } if received == value)
        );
        let encoded = serde_json::to_value(&wire).unwrap();
        let decoded: kuluu_snapshot::ViewerEvent = serde_json::from_value(encoded.clone()).unwrap();
        assert!(
            matches!(decoded, kuluu_snapshot::ViewerEvent::ActionStarted { first_value: Some(received), .. } if received == value)
        );
        let mut legacy = encoded;
        let fields = legacy["ActionStarted"].as_object_mut().unwrap();
        fields.remove("first_value");
        fields.remove("first_resolution");
        let decoded: kuluu_snapshot::ViewerEvent = serde_json::from_value(legacy).unwrap();
        assert!(matches!(
            decoded,
            kuluu_snapshot::ViewerEvent::ActionStarted {
                first_value: None,
                first_resolution: None,
                ..
            }
        ));
        for length in 0..body.len() {
            assert!(decode_battle2_header(&body[..length])
                .is_none_or(|header| header.first_value.is_none()));
        }
        let prefix = decode_battle2_header(&body[..body.len() - 1]).unwrap();
        assert_eq!(prefix.animation, Some(987));
        assert!(prefix.first_outcome.is_some());
    }
}

#[test]
fn battle_bit_reader_accepts_exact_spans_and_matches_independent_bitwise_oracle() {
    let bytes = [0x81_u8, 0x7e, 0xa5, 0x03, 0xfc, 0x49, 0x92, 0x6d];
    for start in 0..8 {
        for bits in 0..=32 {
            for length in 0..=bytes.len() {
                let expected = if bits == 0 || start + bits <= length * 8 {
                    Some((0..bits).fold(0_u64, |value, bit| {
                        value
                            | (u64::from((bytes[(start + bit) / 8] >> ((start + bit) % 8)) & 1)
                                << bit)
                    }))
                } else {
                    None
                };
                let mut reader = BattleBitReader::new(&bytes[..length], start);
                assert_eq!(
                    reader.read(bits as u32),
                    expected,
                    "start={start} bits={bits} length={length}"
                );
                assert_eq!(
                    reader.pos,
                    if expected.is_some() {
                        start + bits
                    } else {
                        start
                    }
                );
            }
        }
    }
}

fn load_trigger() -> crate::event_dialog::EventTrigger {
    crate::event_dialog::EventTrigger {
        mode: 0,
        event_zone: 234,
        table_id: 234,
        unique_no: 7,
        act_index: 0x400,
        event_id: 1,
        params: Vec::new(),
        npc_name: None,
    }
}

/// Plays a load against a server that answers each request at once, and
/// returns the requests in order. Each request waits for its step.
fn run_load_to_ready(
    participants: Vec<Option<u16>>,
    own: u16,
    already_present: &[u16],
) -> Vec<u16> {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), participants, start);
    let mut present: std::collections::HashSet<u16> = already_present.iter().copied().collect();
    let mut requests = Vec::new();
    for tick in 0..1000u32 {
        let now = start + SESSION_TICK_PERIOD * tick;
        match load.step(now, own, |index| present.contains(&index)) {
            EventLoadStep::Request(index) => {
                requests.push(index);
                present.insert(index);
            }
            EventLoadStep::Waiting => {}
            EventLoadStep::Ready => return requests,
            other => panic!("unexpected step {other:?}"),
        }
    }
    panic!("the load never became ready");
}

/// 15 absent participants, the player first: request k leaves at the first
/// periodic send plus 12 event ticks per step.
#[test]
fn participant_requests_follow_twelve_event_ticks() {
    let start = std::time::Instant::now();
    let participants: Vec<Option<u16>> = std::iter::once(None).chain((1..=14).map(Some)).collect();
    let mut load = EventActorLoad::new(load_trigger(), participants, start);
    let first_flush = 11;
    load.set_first_request_at(start + EVENT_TICK_PERIOD * first_flush);
    load.set_step_period(send_cadence::SEND_BASE_INTERVAL);
    let mut present = std::collections::HashSet::new();
    let mut requests = Vec::new();
    for tick in 0..400u32 {
        let now = start + EVENT_TICK_PERIOD * tick;
        if let EventLoadStep::Request(index) = load.step(now, 0x400, |i| present.contains(&i)) {
            requests.push((tick, index));
            present.insert(index);
        }
    }
    assert_eq!(requests.len(), 15);
    assert_eq!(requests[0], (11, 0x400));
    for (k, (tick, _)) in requests.iter().enumerate() {
        assert_eq!(*tick, first_flush + 12 * k as u32);
    }
}

/// The last participant arrives on tick R: the event begins on R+2 and its
/// first dispatch follows on R+3 through the readiness handoff.
#[test]
fn event_begins_three_ticks_after_last_participant() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![Some(5), Some(6)], start);
    let at = |tick: u32| start + EVENT_TICK_PERIOD * tick;
    let present_5 = |index: u16| index == 5;
    assert!(matches!(
        load.step(at(0), 0x400, present_5),
        EventLoadStep::Waiting | EventLoadStep::Request(6)
    ));
    let all = |_| true;
    let arrival = 20;
    assert_eq!(load.step(at(arrival), 0x400, all), EventLoadStep::Waiting);
    assert_eq!(
        load.step(at(arrival + 1), 0x400, all),
        EventLoadStep::Waiting
    );
    assert_eq!(load.step(at(arrival + 2), 0x400, all), EventLoadStep::Ready);
}

/// The walk requests absent participants one at a time in DAT order, the
/// player included, and skips the present ones (Bastok Mines event 1).
#[test]
fn event_load_requests_absent_participants_in_dat_order() {
    let participants = vec![None, Some(1), Some(2), Some(3), Some(0x49)];
    let requests = run_load_to_ready(participants, 0x400, &[2]);
    assert_eq!(requests, [0x400, 1, 3, 0x49]);
}

/// The 0x00A zone-in event of Bastok Markets event 0: the own index goes first, the
/// present actors are skipped, and the load is ready only after the last arrives
/// (docs/event-zone-in-participant-gate-bastok-opening-implement-9e1d-w6-20261215.json).
#[test]
fn zone_in_event_load_requests_the_own_index_first_then_dat_order() {
    let dat = [
        1u16, 28, 41, 19, 51, 42, 20, 37, 25, 22, 12, 6, 7, 43, 52, 54,
    ];
    let participants: Vec<Option<u16>> = std::iter::once(None)
        .chain(dat.iter().map(|index| Some(*index)))
        .collect();
    let requests = run_load_to_ready(participants, 1024, &[41, 20, 22]);
    assert_eq!(
        requests,
        [1024, 1, 28, 19, 51, 42, 37, 25, 12, 6, 7, 43, 52, 54]
    );
}

/// The login packet seeds the own entity without spawn flags, so the own index
/// stays absent until the own update arrives.
#[test]
fn the_login_seeded_own_entity_is_absent_until_its_update() {
    let mut kinds = std::collections::HashMap::new();
    kinds.insert(
        7,
        CachedEntityKind {
            act_index: 1024,
            ..CachedEntityKind::from(EntityKind::Pc)
        },
    );
    assert!(!entity_present(&kinds, 1024));
    kinds.get_mut(&7).unwrap().spawn_bits = 0x07;
    assert!(entity_present(&kinds, 1024));
}

/// Mog House event 30023: the Moogle at 141 is present, so the reference
/// requested the player and 142 to 145.
#[test]
fn event_load_does_not_request_present_participants() {
    let participants = vec![None, Some(141), Some(142), Some(143), Some(144), Some(145)];
    let requests = run_load_to_ready(participants, 0x400, &[141]);
    assert_eq!(requests, [0x400, 142, 143, 144, 145]);
}

/// Only the request walk takes the place of the periodic datagram. The start
/// pass, an unknown own index and a load for another zone let it go out.
#[test]
fn only_the_request_walk_holds_the_periodic_datagram() {
    let start = std::time::Instant::now();
    let zone = load_trigger().event_zone;
    let mut load = EventActorLoad::new(load_trigger(), vec![None, Some(141)], start);
    let only_own = |index: u16| index == 0x400;
    let everyone = |_: u16| true;
    assert!(load.requests_replace_periodic_datagram(zone, Some(0x400), only_own));
    assert!(!load.requests_replace_periodic_datagram(zone, None, only_own));
    assert!(!load.requests_replace_periodic_datagram(zone + 1, Some(0x400), only_own));
    load.schedule_start_pass(start, 0);
    assert_eq!(load.step(start, 0x400, everyone), EventLoadStep::Waiting);
    assert!(!load.requests_replace_periodic_datagram(zone, Some(0x400), everyone));
    load.zone_in = Some(zone + 1);
    assert!(load.requests_replace_periodic_datagram(zone + 1, Some(0x400), only_own));
    assert!(!load.requests_replace_periodic_datagram(zone, Some(0x400), only_own));
}

/// An event with every participant present needs no request.
#[test]
fn event_load_with_everyone_present_needs_no_request() {
    let load = EventActorLoad::new(
        load_trigger(),
        vec![Some(141), Some(142)],
        std::time::Instant::now(),
    );
    assert!(load.all_present(0x400, |index| index == 141 || index == 142));
    assert!(!load.all_present(0x400, |index| index == 141));
}

/// With every participant present, the event still waits for the start pass:
/// three participants begin on the fourth event frame, as `!cs 205` did.
#[test]
fn event_load_start_pass_runs_when_all_present() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![None, Some(141), Some(142)], start);
    load.schedule_start_pass(start, 0);
    assert_eq!(start_tick(&mut load, start), 2);
}

/// The original frame loop waits whole milliseconds until 0.06 x ms reaches 2.
#[test]
fn event_tick_period_is_the_34_ms_reference_frame() {
    assert_eq!(EVENT_TICK_PERIOD, std::time::Duration::from_millis(34));
}

/// Returns the first session tick on which `load` reports `Ready`.
#[test]
fn own_admission_reports_once_when_the_own_actor_arrives_or_the_load_is_ready() {
    let mut load = EventActorLoad::new(load_trigger(), vec![None], std::time::Instant::now());
    assert!(!load.take_own_admission(false, false), "own actor absent");
    assert!(load.take_own_admission(true, false), "own 0x00D arrived");
    assert!(!load.take_own_admission(true, true), "reported once");
    let mut ready = EventActorLoad::new(load_trigger(), vec![Some(5)], std::time::Instant::now());
    assert!(ready.take_own_admission(false, true), "ready without own");
}

fn start_tick(load: &mut EventActorLoad, start: std::time::Instant) -> u32 {
    let present = |_| true;
    (0..32)
        .find(|&tick| {
            load.step(start + EVENT_TICK_PERIOD * tick, 0x400, present) == EventLoadStep::Ready
        })
        .expect("the start pass ends")
}

/// Zone 230 event 821 names nine participants, and four of them (290 to
/// 293) spawned `CUTSCENE_ONLY`. The reference VM started on frame 6.
#[test]
fn event_load_start_pass_waits_a_frame_per_cutscene_only_participant() {
    let start = std::time::Instant::now();
    let participants = [None, Some(42), Some(44), Some(274), Some(179)]
        .into_iter()
        .chain((290..=293).map(Some))
        .collect();
    let mut load = EventActorLoad::new(load_trigger(), participants, start);
    let unbuilt = load.unbuilt_participants(0x400, |index| (290..=293).contains(&index));
    assert_eq!(unbuilt, 4);
    load.schedule_start_pass(start, unbuilt);
    assert_eq!(start_tick(&mut load, start), 6);
}

/// `!cs 205` names the player and two `CUTSCENE_ONLY` NPCs, 644 and 660.
/// The reference VM started on frame 4.
#[test]
fn event_load_start_pass_for_cs_205_ends_on_frame_four() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![None, Some(644), Some(660)], start);
    let unbuilt = load.unbuilt_participants(0x400, |index| index == 644 || index == 660);
    load.schedule_start_pass(start, unbuilt);
    assert_eq!(start_tick(&mut load, start), 4);
}

/// A participant that stays absent is requested again at the next step, and
/// the hold never times out.
#[test]
fn event_load_rerequests_an_absent_participant_at_the_next_step() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![Some(5), Some(6)], start);
    let none = |_: u16| false;
    let ms = std::time::Duration::from_millis;
    assert_eq!(load.step(start, 0x400, none), EventLoadStep::Waiting);
    assert_eq!(
        load.step(start + ms(408), 0x400, none),
        EventLoadStep::Request(5)
    );
    assert_eq!(
        load.step(start + ms(815), 0x400, none),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(start + ms(816), 0x400, none),
        EventLoadStep::Request(5)
    );
    assert_eq!(
        load.step(start + std::time::Duration::from_secs(600), 0x400, none),
        EventLoadStep::Request(5)
    );
}

/// Each request takes the place of the periodic datagram, so a lagging
/// server that stretches the send interval stretches the request step too.
#[test]
fn event_load_step_follows_the_send_interval() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![Some(5)], start);
    let none = |_: u16| false;
    let ms = std::time::Duration::from_millis;
    load.set_step_period(ms(650));
    assert_eq!(
        load.step(start + ms(408), 0x400, none),
        EventLoadStep::Request(5)
    );
    assert_eq!(
        load.step(start + ms(1057), 0x400, none),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(start + ms(1058), 0x400, none),
        EventLoadStep::Request(5)
    );
}

/// A fast answer does not bring the next request forward: the next absent
/// participant waits for the step to elapse.
#[test]
fn event_load_holds_the_next_request_until_the_step_elapses() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![Some(5), Some(6)], start);
    let ms = std::time::Duration::from_millis;
    assert_eq!(
        load.step(start + ms(408), 0x400, |_| false),
        EventLoadStep::Request(5)
    );
    let answered = |index: u16| index == 5;
    assert_eq!(
        load.step(start + ms(460), 0x400, answered),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(start + ms(815), 0x400, answered),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(start + ms(816), 0x400, answered),
        EventLoadStep::Request(6)
    );
}

/// Against the 100 ms session tick the median request spacing stays at the
/// 0.408 s step, within 0.05 s.
#[test]
fn event_load_median_step_is_the_reference_step() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![Some(5)], start);
    let mut sent = Vec::new();
    for tick in 0..200u32 {
        let now = start + SESSION_TICK_PERIOD * tick;
        if load.step(now, 0x400, |_| false) == EventLoadStep::Request(5) {
            sent.push(now);
        }
    }
    let mut gaps: Vec<f64> = sent
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64())
        .collect();
    gaps.sort_by(f64::total_cmp);
    let median = gaps[gaps.len() / 2];
    assert!((median - 0.408).abs() <= 0.05, "median {median}");
    // On exact time the step is 0.408 s.
    let mut exact = EventActorLoad::new(load_trigger(), vec![Some(5)], start);
    let first = start + std::time::Duration::from_millis(408);
    exact.step(first, 0x400, |_| false);
    assert_eq!(exact.next_at - first, std::time::Duration::from_millis(408));
}

/// The first request goes out one step after the trigger, not at once.
#[test]
fn event_load_first_request_waits_one_step() {
    let start = std::time::Instant::now();
    let mut load = EventActorLoad::new(load_trigger(), vec![None, Some(9)], start);
    let ms = std::time::Duration::from_millis;
    assert_eq!(load.step(start, 0x400, |_| false), EventLoadStep::Waiting);
    assert_eq!(
        load.step(start + ms(407), 0x400, |_| false),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(start + ms(408), 0x400, |_| false),
        EventLoadStep::Request(0x400)
    );
}

/// The present participants the walk passes delay the request that follows
/// them, not the one before. Event 2047 passes 51 between the player and
/// index 9: the reference took 1.2 to 1.65 s there, not 0.408 s.
#[test]
fn event_load_present_participants_delay_the_next_request() {
    let start = std::time::Instant::now();
    let step = std::time::Duration::from_millis(408);
    let mut participants = vec![None];
    participants.extend((100..151).map(Some));
    participants.push(Some(9));
    let mut load = EventActorLoad::new(load_trigger(), participants, start);
    let absent = |index: u16| index == 0x400 || index == 9;
    let present = |index: u16| !absent(index);
    assert_eq!(
        load.step(start + step, 0x400, present),
        EventLoadStep::Request(0x400)
    );
    let answered = |index: u16| index != 9;
    let ready_at = start + step * 2 + EVENT_PRESENT_PASS_COST * 51;
    assert_eq!(
        load.step(
            ready_at - std::time::Duration::from_millis(1),
            0x400,
            answered
        ),
        EventLoadStep::Waiting
    );
    assert_eq!(
        load.step(ready_at, 0x400, answered),
        EventLoadStep::Request(9)
    );
    let gap = (ready_at - (start + step)).as_secs_f64();
    assert!((1.2..=1.7).contains(&gap), "gap {gap}");
    // The pass is charged once: the request after it keeps the plain step.
    assert_eq!(load.next_at, ready_at + step);
}

/// A load that outlives its zone is dropped by the tick; a new event start
/// builds a fresh load with a new timer.
#[test]
fn event_load_starts_with_nothing_requested() {
    let start = std::time::Instant::now();
    let mut first = EventActorLoad::new(load_trigger(), vec![Some(5)], start);
    assert_eq!(
        first.step(start + std::time::Duration::from_millis(408), 0x400, |_| {
            false
        }),
        EventLoadStep::Request(5)
    );
    let mut second = EventActorLoad::new(load_trigger(), vec![Some(5)], start);
    assert_eq!(
        second.step(start + std::time::Duration::from_millis(408), 0x400, |_| {
            false
        }),
        EventLoadStep::Request(5)
    );
}

#[test]
fn entity_presence_needs_the_complete_spawn_flags() {
    let mut kinds = std::collections::HashMap::new();
    let mut entry = CachedEntityKind::from(EntityKind::Npc);
    entry.act_index = 9;
    entry.spawn_bits = 0x01;
    kinds.insert(1, entry);
    assert!(!entity_present(&kinds, 9));
    kinds.get_mut(&1).unwrap().spawn_bits |= 0x06;
    assert!(entity_present(&kinds, 9));
    assert!(!entity_present(&kinds, 10));
    kinds.remove(&1);
    assert!(!entity_present(&kinds, 9));
}

#[test]
fn cutscene_only_lookup_matches_the_actor_index() {
    let mut kinds = std::collections::HashMap::new();
    let mut entry = CachedEntityKind::from(EntityKind::Npc);
    entry.act_index = 290;
    kinds.insert(1, entry);
    assert!(!entity_cutscene_only(&kinds, 290));
    kinds.get_mut(&1).unwrap().cutscene_only = true;
    assert!(entity_cutscene_only(&kinds, 290));
    assert!(!entity_cutscene_only(&kinds, 291));
}

/// Zone 280 event 2047 names 90 participants and the last is index 142. The
/// load requests every absent one in order and ends on 142.
#[test]
fn mog_garden_event_2047_load_ends_on_index_142() {
    let Some(root) = test_dat_root() else { return };
    // Event 2047 names 90 participants on retail; the HorizonXI zone 280 event DAT names 88.
    if !ffxi_dat::archive::is_retail_test_install(&root) {
        return;
    }
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(280))
        .expect("event DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("event DAT readable");
    let dat = ffxi_dat::event_dat::EventDat::parse(&bytes).expect("event DAT parses");
    let participants: Vec<Option<u16>> = dat
        .actors_with_event(2047)
        .into_iter()
        .map(|actor| {
            (actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR).then_some((actor & 0x3FF) as u16)
        })
        .collect();
    assert_eq!(participants.len(), 90);
    let requests = run_load_to_ready(participants, 0x400, &[]);
    assert_eq!(requests.len(), 90);
    assert_eq!(requests[0], 0x400);
    assert_eq!(requests.last(), Some(&142));
}

#[test]
fn server_message_request_starts_at_zero_and_continues_from_an_offset() {
    let first = build_subpacket_server_message_request(0x0102, 0, 0);
    assert_eq!(first.len(), 24);
    let hdr_word = u16::from_le_bytes([first[0], first[1]]);
    assert_eq!(
        hdr_word & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::FRAGMENTS
    );
    assert_eq!(&first[4..8], &[1, 0, 1, 2]);
    assert_eq!(&first[8..24], &[0u8; 16]);

    let next = build_subpacket_server_message_request(0x0103, 77, 236);
    assert_eq!(next[4], 2);
    assert_eq!(i32::from_le_bytes(next[8..12].try_into().unwrap()), 77);
    assert_eq!(i32::from_le_bytes(next[16..20].try_into().unwrap()), 236);
}

/// The requests the reference sent for `/lockstyle off`, `/lockstyle`,
/// `/lockstyle on` (docs/action-shorthand-observations.json), and mode 1 for
/// `/lockstyle on` while its state was on
/// (docs/slash-command-november-retrial-observations.json).
#[test]
fn style_lock_request_matches_the_observed_bytes() {
    use crate::state::StyleLockMode;
    for (mode, byte) in [
        (StyleLockMode::Off, 0u8),
        (StyleLockMode::Query, 2),
        (StyleLockMode::On, 4),
        (StyleLockMode::OnSilent, 1),
        (StyleLockMode::Set, 4),
    ] {
        let buf = codec::build_subpacket_style_lock(0x0063, mode.as_u8(), false, &[]);
        let mut want = vec![0u8; 136];
        want[..6].copy_from_slice(&[0x53, 0x44, 0x63, 0x00, 0x00, byte]);
        assert_eq!(buf, want, "{mode:?}");
    }
}

/// The request the reference sent for `/lockstyleset 1` with a saved set of
/// body, hands and legs pieces.
#[test]
fn style_lock_set_request_matches_the_observed_bytes() {
    use crate::state::StyleLockItem;
    let piece = |index, item_no| StyleLockItem {
        container: 0,
        index,
        item_no,
    };
    let mut items = [StyleLockItem::default(); 9];
    items[5] = piece(3, 12631);
    items[6] = piece(4, 12754);
    items[7] = piece(2, 12883);
    let buf =
        codec::build_subpacket_style_lock(0x05b2, ffxi_proto::map::style_lock::SET, false, &items);
    let observed = "5344b2050903000000000000000000000001000000000000000200000000000000030000000000000004000000000000030500005731000004060000d2310000020700005332000000080000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
    let hex: String = buf.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, observed);
}

/// The request Edit Equip. Set > Options > Style Lock sent: the
/// `/lockstyleset` bytes with the flag after the mode set
/// (docs/macro-style-lock-and-active-set-save-paired-implement-084c-w231-20261224.json).
#[test]
fn style_lock_menu_request_matches_the_observed_bytes() {
    use crate::state::StyleLockItem;
    let piece = |index, item_no| StyleLockItem {
        container: 0,
        index,
        item_no,
    };
    let mut items = [StyleLockItem::default(); 9];
    items[0] = piece(0x11, 0x49af);
    items[3] = piece(0x15, 0x43a6);
    let buf =
        codec::build_subpacket_style_lock(0x00c8, ffxi_proto::map::style_lock::SET, true, &items);
    let observed = "5344c8000903010011000000af4900000001000000000000000200000000000015030000a6430000000400000000000000050000000000000006000000000000000700000000000000080000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
    let hex: String = buf.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, observed);
}

/// The requests the reference sent for the Open Mog and Close Mog rows
/// (docs/mog-house-services-observations.json).
#[test]
fn house_open_request_matches_the_observed_bytes() {
    assert_eq!(
        codec::build_subpacket_house_open(0x0063, true),
        [0xcb, 0x04, 0x63, 0x00, 0x01, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        codec::build_subpacket_house_open(0x0083, false),
        [0xcb, 0x04, 0x83, 0x00, 0x02, 0x00, 0x00, 0x00]
    );
}

/// The Remodel request the reference sent for the Bastokan style: Kind 5,
/// Param1 1, style 616.
#[test]
fn house_remodel_request_matches_the_observed_bytes() {
    assert_eq!(
        codec::build_subpacket_house_remodel(0x0063, ffxi_proto::map::myroom_remodel::BASTOKAN),
        [0xcb, 0x04, 0x63, 0x00, 0x05, 0x01, 0x68, 0x02]
    );
}

/// The request the reference sent on leaving the Layout view
/// (docs/mog-house-services-observations.json).
#[test]
fn layout_end_request_matches_the_observed_bytes() {
    let mut want = [0u8; 16];
    want[..4].copy_from_slice(&[0xfa, 0x08, 0xc4, 0x00]);
    assert_eq!(codec::build_subpacket_layout_end(0x00c4), want);
}

/// The Layout placements the reference sent, with the sequence bytes taken
/// from each (docs/mog-layout-reference-observations-20261216.json).
#[test]
fn layout_place_requests_match_the_observed_bytes() {
    let place = |sync, item, slot, column, row| {
        codec::build_subpacket_layout_place(
            sync,
            crate::furnishing::LayoutPlacement {
                floor: 0,
                container: 1,
                slot,
                item,
                column,
                level: 0,
                row,
                rotation: 0,
            },
        )
    };
    let hex = |bytes: Vec<u8>| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        hex(place(0x072e, 2, 1, 0, 9)),
        "fa082e07020001010000000900000000"
    );
    assert_eq!(
        hex(place(0x0859, 2, 1, 2, 8)),
        "fa085908020001010002000800000000"
    );
    assert_eq!(
        hex(place(0x08e6, 23, 2, 2, 10)),
        "fa08e608170002010002000a00000000"
    );
}

/// The reference put a Blue Pitcher on a Desk on the second floor: the level
/// byte holds the desk's height in level steps
/// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json).
#[test]
fn a_stacked_placement_carries_its_level() {
    let bytes = codec::build_subpacket_layout_place(
        0x0204,
        crate::furnishing::LayoutPlacement {
            floor: 1,
            container: 1,
            slot: 12,
            item: 91,
            column: 4,
            level: 5,
            row: 12,
            rotation: 0,
        },
    );
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, "fa0804025b000c010104050c00000000");
}

/// The Layout Remove and Remove All requests the reference sent.
#[test]
fn layout_remove_requests_match_the_observed_bytes() {
    assert_eq!(
        codec::build_subpacket_layout_remove(0x088e, 2, 1, 1),
        [0xfb, 0x04, 0x8e, 0x08, 0x02, 0x00, 0x01, 0x01]
    );
    assert_eq!(
        codec::build_subpacket_layout_remove(0x0963, 23, 2, 1),
        [0xfb, 0x04, 0x63, 0x09, 0x17, 0x00, 0x02, 0x01]
    );
}

/// The request the reference sent for `/itemsearch "Onion Sword"`.
#[test]
fn item_search_request_matches_the_observed_bytes() {
    let buf = codec::build_subpacket_item_search(0x0027, "Onion Sword");
    let mut want = vec![0u8; 72];
    want[..8].copy_from_slice(&[0x2c, 0x24, 0x27, 0x00, 0x01, 0x00, 0x00, 0x00]);
    want[8..19].copy_from_slice(b"Onion Sword");
    assert_eq!(buf, want);
}

/// A held item is found in each container that holds it; gil, an empty
/// slot and item 0 are not.
#[test]
fn item_search_reads_the_held_items() {
    let mut mog = SelfMogState::default();
    mog.hold(0, 0, 65535);
    mog.hold(0, 5, 16534);
    mog.hold(0, 6, 16534);
    mog.hold(8, 1, 16534);
    mog.hold(1, 1, 4096);
    assert_eq!(mog.containers_holding(16534), vec![0, 8]);
    assert_eq!(mog.containers_holding(65535), Vec::<u8>::new());
    assert_eq!(mog.containers_holding(0), Vec::<u8>::new());
    mog.hold(8, 1, 0);
    assert_eq!(mog.containers_holding(16534), vec![0]);
    assert_eq!(item_search_container_message(0), Some(276));
    assert_eq!(item_search_container_message(3), None);
    assert_eq!(item_search_container_message(9), Some(292));
    assert_eq!(item_search_container_message(12), Some(305));
    assert_eq!(item_search_container_message(16), Some(322));
    assert_eq!(item_search_container_message(17), Some(323));
}

#[test]
fn pc_pet_relationship_survives_position_updates_and_clears_with_zero() {
    let captured = "100000000204019e6b87cec3eda664c2061fcd4308008000323200000000000000000000000000000000000000000040000000000000000011070000";
    let mut body: Vec<u8> = captured
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    let associations = |opcode, body: &[u8]| {
        let events = if opcode == ffxi_proto::map::s2c::CHAR_PC {
            held_pc_events(body)
        } else {
            sub_packet_events(opcode, body)
        };
        events
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::EntityPetSet {
                    owner_act_index,
                    pet_act_index,
                } => Some((owner_act_index, pet_act_index)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        associations(ffxi_proto::map::s2c::CHAR_PC, &body),
        [(1026, Some(1809))]
    );
    assert!(associations(ffxi_proto::map::s2c::CHAR_NPC, &body).is_empty());
    assert!(associations(ffxi_proto::map::s2c::CHAR_PC, &body[..0x39]).is_empty());
    body[0x38..0x3a].fill(0);
    assert_eq!(
        associations(ffxi_proto::map::s2c::CHAR_PC, &body),
        [(1026, None)]
    );
    body[6] = 0x20;
    assert!(associations(ffxi_proto::map::s2c::CHAR_PC, &body).is_empty());
}

#[tokio::test]
async fn pet_or_owner_removal_publishes_ownership_cleanup_in_a_full_snapshot() {
    for own_pet in [false, true] {
        let mut initial = crate::state::SessionState::default();
        let mut body = [0u8; 60];
        body[0..4].copy_from_slice(&16u32.to_le_bytes());
        body[4..6].copy_from_slice(&1026u16.to_le_bytes());
        for event in held_pc_events(&body) {
            initial.apply_event(&event);
        }
        if own_pet {
            initial.self_pet_targid = Some(1026);
        } else {
            initial.entity_masters.insert(63, 1026);
        }
        initial.take_pending_entities();
        let (state_tx, state_rx) = tokio::sync::watch::channel(initial);
        let (events_tx, _observer) = EventSender::channel(1);
        let fold_rx = events_tx.subscribe_fold();
        let (changes_tx, mut changes_rx) = mpsc::unbounded_channel();
        events_tx
            .send(AgentEvent::EntityRemoved { id: 16 })
            .unwrap();
        drop(events_tx);
        run_event_folder(fold_rx, state_tx, changes_tx).await;
        assert!(changes_rx.try_recv().unwrap().other_changed);
        let state = state_rx.borrow();
        assert!(state.self_pet_targid.is_none() && state.entity_masters.is_empty());
    }
}

#[test]
fn pet_motion_retains_ownership_until_general_clear_or_despawn() {
    let packet = |hex: &str| {
        hex.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect::<Vec<u8>>()
    };
    let owned = packet("4040060140000f4e0dddcbc3a8bc6cc2ae05d243a51c00006428640000810000000b0008000100000000000000000c01466f726573745f48617265000000000000000000");
    let motion = packet("404006014000014e8442ccc3f0576bc21cead043da1c0000642800000000000000000000000000000000000000000c01000000000000000000000000000000000000000000000000000000000000000000000000");
    let mut kinds = std::collections::HashMap::new();
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut feed = |body: &[u8]| {
        sub_packet_events_with_kind_cache(
            ffxi_proto::map::s2c::CHAR_NPC,
            body,
            &names,
            0,
            &mut kinds,
        )
        .into_iter()
        .find_map(|event| match event {
            AgentEvent::EntityUpserted { entity, .. } => Some(entity.kind),
            _ => None,
        })
    };
    assert_eq!(feed(&owned), Some(EntityKind::Pet));
    assert_eq!(feed(&motion), Some(EntityKind::Pet));
    const GENERAL_ONLY: u8 = 0x04;
    let mut released = owned.clone();
    released[6] = GENERAL_ONLY;
    released[PET_OWNER_FLAGS_OFFSET] &= !PET_OWNED_BY_PC;
    assert_eq!(feed(&released), Some(EntityKind::Npc));
    let mut charmed = owned.clone();
    charmed[28] |= 1;
    assert_eq!(feed(&charmed), Some(EntityKind::Pet));
    assert_eq!(
        feed(&released),
        Some(EntityKind::Mob),
        "a charmed monster is a monster again when its owner releases it"
    );
    assert_eq!(feed(&owned), Some(EntityKind::Pet));
    let mut despawn = owned;
    despawn[6] = 0x20;
    assert_eq!(feed(&despawn), None);
    assert_eq!(feed(&motion), None);
}

/// c2s 0x10C, 0x10D and 0x10E share one 8-byte layout. The 0x10E fixture is
/// the packet the reference sent in the paired survey
/// (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json S6).
#[test]
fn roe_requests_carry_the_objective_id_after_the_header() {
    use ffxi_proto::map::c2s;
    assert_eq!(
        build_subpacket_roe_request(c2s::ROE_CLAIM, 0x032D, 0x042B),
        [0x0e, 0x05, 0x2d, 0x03, 0x2b, 0x04, 0x00, 0x00]
    );
    assert_eq!(
        build_subpacket_roe_request(c2s::ROE_START, 5, 1),
        [0x0c, 0x05, 0x05, 0x00, 0x01, 0x00, 0x00, 0x00]
    );
    assert_eq!(
        build_subpacket_roe_request(c2s::REMOVE_OBJECTIVE, 5, 1),
        build_subpacket_remove_objective(5, 1)
    );
}

/// The three RoE packets decode into events carrying the doc layouts' fields.
#[test]
fn roe_currency_and_completed_packets_become_events() {
    let mut currencies = [0u8; 16];
    currencies[0..4].copy_from_slice(&1500u32.to_le_bytes());
    currencies[4..6].copy_from_slice(&2u16.to_le_bytes());
    currencies[6..8].copy_from_slice(&3u16.to_le_bytes());
    let events = sub_packet_events(ffxi_proto::map::s2c::ROE_UNITY, &currencies);
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::RoeCurrenciesReceived { currencies }]
            if currencies.sparks == 1500 && currencies.deeds == 2 && currencies.plaudits == 3
    ));
    let mut page = [0u8; 132];
    page[1] = 0x04;
    page[128] = 2;
    let events = sub_packet_events(ffxi_proto::map::s2c::ROE_LOG, &page);
    assert!(matches!(
        events.as_slice(),
        [AgentEvent::RoeCompletedPageReceived { page: 2, bits }]
            if bits.len() == 128 && bits[1] == 0x04
    ));
}

#[test]
fn conquest_packet_emits_only_complete_semantic_receipts() {
    let mut body = [0_u8; 176];
    body[0] = 0b11_10_01;
    body[25] = 4;
    body[136] = 146;
    body[140..144].copy_from_slice(&12345_u32.to_le_bytes());
    let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx, 0);
    let mut events_of = |ctx: &mut MapConnectionContext, data: &[u8]| {
        handle_sub_packet(
            &framing::SubPacket {
                opcode: ffxi_proto::map::s2c::CONQUEST,
                sequence: 0,
                data,
            },
            ctx,
            &Default::default(),
            &mut ChatReceiptScope::new(false),
        );
        std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>()
    };
    ctx.conquest_awaiting = true;
    assert!(events_of(&mut ctx, &body[..175]).is_empty());
    assert!(
        ctx.conquest_awaiting,
        "a short packet does not answer the request"
    );
    let events = events_of(&mut ctx, &body);
    assert!(
        matches!(events.as_slice(), [AgentEvent::ConquestUpdated { data }]
        if data.ranks == [1, 2, 3]
            && data.controls[0] == kuluu_snapshot::ConquestControl::Beastmen
            && data.points == 12345
            && data.tally_days == 146)
    );
    assert!(
        events_of(&mut ctx, &body).is_empty(),
        "an unasked push is dropped"
    );
}

/// A whole session: a 0x05E before the request and one after its reply change nothing, so the
/// Region Info receipt that times the 120 s hold advances once.
#[tokio::test]
async fn only_the_reply_to_an_own_region_info_request_is_applied() {
    use ffxi_proto::map::{c2s, s2c};

    const POINTS_OFFSET: usize = 140;
    let conquest = |points: u32| {
        let mut body = [0_u8; 176];
        body[POINTS_OFFSET..POINTS_OFFSET + 4].copy_from_slice(&points.to_le_bytes());
        fixture_packet(s2c::CONQUEST, &body)
    };
    let mut zone_in = fixture_packet(
        s2c::LOGIN,
        &login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION),
    );
    zone_in.extend(conquest(1));
    let mut answer = conquest(2);
    answer.extend(conquest(3));
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let (commands, mut command_rx) = mpsc::channel(8);
    commands.send(AgentCommand::RequestConquest).await.unwrap();
    let fake = tokio::spawn(async move {
        let mut bytes = vec![0; ffxi_proto::map::MAX_DATAGRAM];
        let mut peer: Option<MapClient> = None;
        let mut count = 0;
        let mut taken = 0;
        loop {
            let (size, client) = server.recv_from(&mut bytes).await.unwrap();
            if is_login_resend(&bytes[..size]) {
                continue;
            }
            count += 1;
            if count == 1 {
                let connected = MapClient::connect_with_local(client, FIXTURE_SEED, "0.0.0.0:0")
                    .await
                    .unwrap();
                connected.send_encrypted(&zone_in, 1, 0).await.unwrap();
                peer = Some(connected);
            }
            if count <= BOOTSTRAP_DATAGRAMS {
                continue;
            }
            let peer = peer.as_ref().unwrap();
            let datagram = peer
                .decode_datagram(bytes[..size].to_vec(), client)
                .unwrap();
            let asked = server_takes(&datagram, &mut taken)
                .iter()
                .any(|sub| sub.opcode == c2s::CONQUEST);
            if asked {
                server_sends(peer, &answer, count as u16, taken).await;
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                commands.send(AgentCommand::Disconnect).await.unwrap();
            } else {
                peer.send_encrypted(&[], count as u16, taken).await.unwrap();
            }
        }
    });
    let mut map = MapClient::connect_with_local(address, FIXTURE_SEED, "0.0.0.0:0")
        .await
        .unwrap();
    let cfg = fixture_config();
    let bootstrap = fixture_bootstrap();
    let (events, mut event_rx) = crate::event_bus::EventSender::channel(256);
    let outcome = tokio::time::timeout(
        FIXTURE_CASE_TIMEOUT,
        run_map_session(
            MapSessionArgs {
                cfg: &cfg,
                bootstrap: &bootstrap,
                cert_sha256: None,
                iteration: 1,
                world_name: "",
                login: Default::default(),
                spawn_fallback: None,
                event_tx: &events,
                spell_table: None,
                spell_metadata: SpellMetadata::Missing,
                event_work: Default::default(),
                emote_files: Default::default(),
                main_job: Default::default(),
            },
            &mut map,
            &mut command_rx,
            &mut key_items::PendingKeyItemsSeen::new(bootstrap.char_id),
            &mut ChatReceiptScope::new(true),
        ),
    )
    .await;
    fake.abort();
    assert!(
        fake.await.unwrap_err().is_cancelled(),
        "fake map server panicked"
    );
    assert!(outcome.expect("the session ends on Disconnect").is_ok());
    let mut state = crate::state::SessionState::default();
    while let Ok(event) = event_rx.try_recv() {
        if matches!(event, AgentEvent::ConquestUpdated { .. }) {
            state.apply_event(&event);
        }
    }
    assert_eq!(
        state.conquest_points.map(|p| (p.value, p.receipt)),
        Some((2, 1))
    );
}

#[test]
fn conquest_request_has_the_observed_header_only_shape() {
    let bytes = build_subpacket_conquest(0x1234);
    assert_eq!(&bytes[2..], &[0x34, 0x12]);
    assert_eq!(
        u16::from_le_bytes([bytes[0], bytes[1]]),
        ffxi_proto::framing::subpacket_header_word(ffxi_proto::map::c2s::CONQUEST, 1)
    );
}

#[test]
fn remove_objective_matches_the_observed_packet() {
    let bytes = build_subpacket_remove_objective(0x05D2, 2987);
    assert_eq!(bytes, [0x0d, 0x05, 0xd2, 0x05, 0xab, 0x0b, 0x00, 0x00]);
}

#[test]
fn history_failure_maps_to_unavailable_without_error_text() {
    let err = anyhow::anyhow!("deadline has elapsed").context("AH history request timed out");
    let event = history_event(Err(err), true);
    assert!(
        matches!(event, AgentEvent::AuctionHistoryUnavailable),
        "a failed lookup carries no error text"
    );

    let mut state = crate::state::SessionState::default();
    state.apply_event(&event);
    assert_eq!(
        state.auction.history,
        crate::state::AuctionHistory::Unavailable
    );
}

#[test]
fn history_answer_maps_to_results() {
    let answer = ffxi_proto::search::AhHistory {
        item_id: 4096,
        open_listings: 0,
        category: 35,
        sales: Vec::new(),
    };
    let event = history_event(Ok(answer), false);
    let mut state = crate::state::SessionState::default();
    state.apply_event(&event);
    assert!(matches!(
        state.auction.history,
        crate::state::AuctionHistory::Empty(_)
    ));
}

#[tokio::test]
async fn unreachable_search_port_yields_unavailable() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let endpoint = crate::search_client::SearchEndpoint {
        host: "127.0.0.1".into(),
        port,
    };
    let result = crate::search_client::ah_history(&endpoint, 4096, true).await;
    assert!(result.is_err());
    assert!(matches!(
        history_event(result, true),
        AgentEvent::AuctionHistoryUnavailable
    ));
}

#[test]
fn bazaar_shopping_enter_logs_the_browse_line_in_mode_121() {
    let mut body = vec![0u8; 28];
    body[12..22].copy_from_slice(b"Surveynat\0");
    let line = decode_bazaar_shopping_line(&body).expect("enter prints a line");
    assert_eq!(
        line.text,
        "Surveynat begins to browse the merchandise in your bazaar."
    );
    assert_eq!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(121)
        }
    );
    assert!(decode_bazaar_shopping_line(&[0u8; 8]).is_none());
}

#[test]
fn bazaar_shopping_exit_and_end_states_log_the_leaves_line_in_mode_121() {
    for state in [1u8, 2, 3] {
        let mut body = vec![0u8; 28];
        body[12..22].copy_from_slice(b"Surveynat\0");
        body[4] = state;
        let line = decode_bazaar_shopping_line(&body).expect("exit or end prints a line");
        assert_eq!(line.text, "Surveynat leaves your bazaar.");
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(121)
            }
        );
        assert_eq!(line.sender, "Surveynat");
    }
}

#[test]
fn spell_display_name_prefers_the_install_name_with_its_punctuation() {
    let install: std::collections::HashMap<u16, String> =
        [(338u16, "Utsusemi: Ichi".to_string())].into();
    assert_eq!(
        super::spell_display_name(Some(&install), 338),
        "Utsusemi: Ichi"
    );
    // An id the install lacks, and an install-less run, use the built-in name.
    let built_in = ffxi_vocab::spell_names::lookup(1).expect("Cure present");
    assert_eq!(super::spell_display_name(Some(&install), 1), built_in);
    assert_eq!(super::spell_display_name(None, 1), built_in);
    assert_eq!(super::spell_display_name(None, 0xFFFF), "spell #65535");
}

#[test]
fn ability_display_name_prefers_the_install_name_with_its_apostrophe() {
    let install: std::collections::HashMap<u16, String> =
        [(114u16, "Corsair's Roll".to_string())].into();
    assert_eq!(
        super::ability_display_name(Some(&install), 114),
        "Corsair's Roll"
    );
    let built_in = ffxi_vocab::ability_names::lookup(16).expect("Mighty Strikes present");
    assert_eq!(super::ability_display_name(Some(&install), 16), built_in);
    assert_eq!(super::ability_display_name(None, 16), built_in);
}

/// Message 133 with ability id 1
/// (docs/ak76-conflict-text-paired-observations-20261202.json S9b).
#[test]
fn an_ability_without_a_name_prints_empty_text() {
    assert_eq!(ffxi_vocab::ability_names::lookup(1), None);
    assert_eq!(super::ability_display_name(None, 1), "");
}

/// The install names ability 1 "."; it reads as empty text.
#[test]
fn an_install_ability_named_with_a_period_reads_as_empty_text() {
    use ffxi_dat::command_text::{CommandOrdinal, OriginalCommandTextTable};
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let text = OriginalCommandTextTable::open(&root).expect("command text");
    assert_eq!(text.entry(CommandOrdinal(513)).map(|e| e.name), Some("."));
    let install = super::install_ability_names(&root);
    assert_eq!(super::ability_display_name(install.as_ref(), 1), "");
}

/// Weapon skill 147 keeps the colon the server's SQL name drops, also when a
/// monster uses it.
#[test]
fn weapon_skill_names_come_from_the_install_command_table() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let names = super::install_weapon_skill_names(&root).expect("command text");
    assert_eq!(names.get(&147).map(String::as_str), Some("Tachi: Kagero"));
    assert_eq!(names.get(&32).map(String::as_str), Some("Fast Blade"));
    assert!(!names.contains_key(&0));
    let Some(table) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    assert_eq!(
        super::mes_basic_resource_name(&table, sysmes::MesBasicResource::WeaponSkill, 147)
            .as_deref(),
        Some("Tachi: Kagero")
    );
}

/// Spell finish category of a 0x028 action packet (cast completes).
const SPELL_FINISH_CATEGORY: u8 = 4;

/// An enfeeble that lands is two lines from the install's table: the cast
/// line, then "The <target> is <adjective>." with the adjective read from the
/// status-effect name table, not the status noun. Self-skips without game
/// files.
#[test]
fn enfeeble_landed_lines_use_the_status_adjective_form() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    // Status ids: sleep 2, paralysis 4, bind 11, weight 12, slow 13.
    let cases: [(i64, &str); 5] = [
        (2, "asleep"),
        (4, "paralyzed"),
        (11, "bound"),
        (12, "weighed down"),
        (13, "slowed"),
    ];
    const PARALYZE: u32 = 58;
    {
        let message_num = 236u16;
        for (status, adjective) in cases {
            let mut numbers = [0i64; sysmes::PARAM_SLOTS];
            numbers[MES_PARAM_ACTION_ID] = PARALYZE as i64;
            numbers[1] = status;
            let lines = super::build_battle2_line(
                Some(&table),
                message_num,
                BattleNames {
                    cas: "Daisy",
                    tar: "Forest Hare",
                    cas_articleless: true,
                    tar_articleless: false,
                    cas_female: false,
                    tar_female: false,
                    cas_plural: false,
                    tar_plural: false,
                },
                status as u32,
                PARALYZE,
                SPELL_FINISH_CATEGORY,
                numbers,
            );
            let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
            let landed = format!("The Forest Hare is {adjective}.");
            assert_eq!(texts, ["Daisy casts Paralyze.", landed.as_str()]);
        }
    }
}

/// Message 237 ("receives the effect of") and the resist line keep their
/// wording; only the adjective form moved to the install table.
#[test]
fn resist_and_effect_gain_lines_are_unchanged() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let build = |message_num: u16| {
        let mut numbers = [0i64; sysmes::PARAM_SLOTS];
        numbers[MES_PARAM_ACTION_ID] = 216;
        numbers[1] = 12;
        super::build_battle2_line(
            Some(&table),
            message_num,
            BattleNames {
                cas: "Daisy",
                tar: "Forest Hare",
                cas_articleless: true,
                tar_articleless: false,
                cas_female: false,
                tar_female: false,
                cas_plural: false,
                tar_plural: false,
            },
            12,
            216,
            SPELL_FINISH_CATEGORY,
            numbers,
        )
        .iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
    };
    assert_eq!(
        build(85),
        ["Daisy casts Gravity.", "The Forest Hare resists the spell."]
    );
    let gain = build(237);
    assert_eq!(gain[0], "Daisy casts Gravity.");
    assert!(
        gain[1].starts_with("The Forest Hare receives the effect of "),
        "got: {gain:?}"
    );
}

/// Gain lines name the effect with the install table's noun and its case,
/// as the reference prints them: "gains the effect of stun." and
/// "encumbrance" for both Encumbrance ids. Self-skips without game files.
#[test]
fn gain_lines_use_the_install_status_noun() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    const TARGET_GAINS_EFFECT: u16 = 266;
    let cases: [(i64, &str); 6] = [
        (10, "stun"),
        (28, "terror"),
        (177, "encumbrance"),
        (259, "encumbrance"),
        (40, "Protect"),
        (251, "Food"),
    ];
    for (status, noun) in cases {
        let mut numbers = [0i64; sysmes::PARAM_SLOTS];
        numbers[MES_PARAM_MAIN_VALUE] = status;
        let lines = super::compose_mes_basic(
            Some(&table),
            TARGET_GAINS_EFFECT,
            BattleNames {
                cas: "Surveynat",
                tar: "Surveynat",
                cas_articleless: true,
                tar_articleless: true,
                cas_female: false,
                tar_female: false,
                cas_plural: false,
                tar_plural: false,
            },
            numbers,
            "Surveynat",
        )
        .expect("gain line composes");
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        let expected = format!("Surveynat gains the effect of {noun}.");
        assert_eq!(texts, [expected.as_str()], "status {status}");
    }
}

/// The job point result line names the category from the category id in
/// parameter 0 and the level in parameter 1 (docs/job-points-observations-20261223.md).
/// Self-skips without game files.
#[test]
fn job_point_result_line_names_the_category() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    let (message, data1, data2) = (720u16, 32u32, 1u32);
    let mut numbers = [0i64; sysmes::PARAM_SLOTS];
    numbers[MES_PARAM_ACTION_ID] = data1 as i64;
    numbers[MES_PARAM_MAIN_VALUE] = data2 as i64;
    let lines = super::build_battle2_line(
        Some(&tables),
        message,
        BattleNames {
            cas: "Daisy",
            tar: "Daisy",
            cas_articleless: true,
            tar_articleless: true,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        data1,
        data2,
        0,
        numbers,
    );
    let category = ffxi_dat::job_points::JobPointTable::open(&root);
    let name = category.category(1, 0).expect("WAR category 0").name;
    let text: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        text,
        [format!("Your {name} modification has risen to level 1.")]
    );
}

/// The Merit Points result lines name the category from the merit id half in
/// parameter 0 and the level in parameter 1, as the reference prints them
/// after a Raise or Lower. Self-skips without game files.
#[test]
fn merit_result_lines_name_the_category_and_level() {
    let Some(root) = test_dat_root() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(tables) = MesBasicTables::open(&root) else {
        eprintln!("skipping: install has no basic-message table");
        return;
    };
    for (message, data1, data2, expected) in [
        (
            380u16,
            0x20u32,
            1u32,
            "Your Max HP modification has risen to level 1.",
        ),
        (
            381,
            0x20,
            0,
            "Your Max HP modification has dropped to level 0.",
        ),
        (
            380,
            0x21,
            2,
            "Your Max MP modification has risen to level 2.",
        ),
    ] {
        let mut packet = vec![0u8; 24];
        packet[0..4].copy_from_slice(&1u32.to_le_bytes());
        packet[4..8].copy_from_slice(&1u32.to_le_bytes());
        packet[8..12].copy_from_slice(&data1.to_le_bytes());
        packet[12..16].copy_from_slice(&data2.to_le_bytes());
        packet[20..22].copy_from_slice(&message.to_le_bytes());
        let names = std::collections::HashMap::from([(1u32, "Daisy".to_string())]);
        let decoded = super::decode_battle_message(
            &packet,
            &names,
            &std::collections::HashMap::new(),
            true,
            Some(&tables),
            1,
            &super::PartyRoster::default(),
        );
        assert_eq!(decoded.len(), 1, "message {message}: {decoded:?}");
        assert_eq!(decoded[0].text, expected);
        let mode = if message == 380 { 132 } else { 123 };
        assert_eq!(
            decoded[0].channel,
            ChatChannel::GameMessage {
                log_mode: Some(mode)
            }
        );
    }
}

/// Every item the event line names is its own green span, in the line's own
/// wording (kuluu-next-yxn4.25).
#[test]
fn event_speech_colours_every_item_it_names() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let text = "I figure all I'll need is a good Orcish armor plate, a Quadav backscale, and a block of Yagudo caulk to have this fixed up good as new, kupo!";
    let spans = event_speech_item_spans(text, &[2757, 2758, 2759], &items);
    let green: Vec<&str> = spans
        .iter()
        .filter(|s| s.kind == crate::state::ChatSpanKind::Item)
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(
        green,
        [
            "Orcish armor plate",
            "Quadav backscale",
            "block of Yagudo caulk"
        ]
    );
    let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(joined, text);
}

/// A plural item name keeps one span over the whole word: the trailing "s"
/// belongs to the name, while trailing punctuation stays plain.
#[test]
fn event_speech_item_span_covers_the_whole_plural_word() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let green = |text: &str| -> Vec<String> {
        event_speech_item_spans(text, &[9277], &items)
            .into_iter()
            .filter(|s| s.kind == crate::state::ChatSpanKind::Item)
            .map(|s| s.text)
            .collect()
    };
    let plural = "you do not have enough silver A.M.A.N. vouchers to make the exchange";
    assert_eq!(green(plural), ["silver A.M.A.N. vouchers"]);
    let singular = "you do not have enough silver A.M.A.N. voucher.";
    assert_eq!(green(singular), ["silver A.M.A.N. voucher"]);
}

/// A plural-only item name in event speech is coloured: the Erudite Moogle
/// confirm line names a counted item through its plural log name.
#[test]
fn event_speech_colours_a_plural_item_name() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let text = "Purchase 12 pinches of pungent powder for 10 points?";
    let mut nums = vec![0i32; 35];
    nums[32] = 5724;
    nums[34] = 12;
    let spans = event_speech_item_spans(text, &nums, &items);
    let green: Vec<&str> = spans
        .iter()
        .filter(|s| s.kind == crate::state::ChatSpanKind::Item)
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(green, ["pinches of pungent powder"]);
    let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(joined, text);
}

/// The prize menu's parameters list the plain powder before its II and III, and
/// the confirm line keeps the suffix of the chosen one in the name's span.
#[test]
fn event_speech_chat_line_colours_a_suffixed_item_name_whole() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    for (chosen, name) in [
        (5724, "pinches of pungent powder"),
        (6535, "pinches of pungent powder II"),
        (6537, "pinches of pungent powder III"),
    ] {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
        let dialog = crate::state::DialogState {
            prompt: Some(format!("Purchase 12 {name} for 10 points?")),
            npc_name: Some("Erudite Moogle".into()),
            nums: vec![5724, 10, 6535, 10, 6537, 10, chosen, 10, 12],
            ..Default::default()
        };
        emit_event_speech_to_chat(&tx, &dialog, &items);
        let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
            panic!("the speech logs a chat line");
        };
        let green: Vec<&str> = line
            .spans
            .iter()
            .filter(|s| s.kind == crate::state::ChatSpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(green, [name]);
        let joined: String = line.spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, line.text);
    }
}

/// Azette's license line: the key item is the one coloured span, and the
/// zero parameters around it colour nothing.
#[test]
fn event_speech_zero_params_colour_nothing() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let text = "If you wish to ride a chocobo, you must possess a chocobo license and have a high enough job level.";
    let spans = event_speech_item_spans(text, &[0, 0, 0, 0, 0, 0, 0, 138], &items);
    let coloured: Vec<(&str, crate::state::ChatSpanKind)> = spans
        .iter()
        .filter(|s| s.kind != crate::state::ChatSpanKind::Text)
        .map(|s| (s.text.as_str(), s.kind))
        .collect();
    assert_eq!(
        coloured,
        [("chocobo license", crate::state::ChatSpanKind::KeyItem)]
    );
}

/// Unused item ids carry the log name ".", which an estimate's hour or minute
/// parameter can name; its closing full stop stays plain.
#[test]
fn event_speech_placeholder_item_names_colour_nothing() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let items = crate::event_dialog::ItemWording::new(Some(std::sync::Arc::new(root)));
    let text = "The ship bound for Mhaura will arrive in about 9 hours (20 minutes in Earth time).";
    assert!(event_speech_item_spans(text, &[9, 20], &items).is_empty());
}

/// The Pilgrim Moogle's Gaol line: the log colours the whole plural key-item
/// name "Moglophones II", not its singular stem "Moglophone".
#[test]
fn event_speech_colours_the_whole_plural_key_item_name() {
    let row = ffxi_dat::KeyItemText {
        category: 1,
        section: None,
        name: "Moglophone".to_string(),
        plural: "Moglophones II".to_string(),
        description: Vec::new(),
    };
    let items = crate::event_dialog::ItemWording::with_key_items(
        ffxi_dat::KeyItemTextTable::from_entries([(3234, row)].into_iter().collect()),
    );
    let text =
        "Moglophones II are designed to withstand the nefarious energies of...you-know-where.";
    let spans = event_speech_item_spans(text, &[3234], &items);
    let coloured: Vec<(&str, crate::state::ChatSpanKind)> = spans
        .iter()
        .filter(|s| s.kind != crate::state::ChatSpanKind::Text)
        .map(|s| (s.text.as_str(), s.kind))
        .collect();
    assert_eq!(
        coloured,
        [("Moglophones II", crate::state::ChatSpanKind::KeyItem)]
    );
}

fn refusal_029(cas: u32, message_num: u16) -> Vec<u8> {
    let mut data = vec![0u8; 24];
    data[0..4].copy_from_slice(&cas.to_le_bytes());
    data[4..8].copy_from_slice(&cas.to_le_bytes());
    data[20..22].copy_from_slice(&message_num.to_le_bytes());
    data
}

/// Escape refused with the area message must free the gate for the next spell.
#[test]
fn area_refusal_releases_an_unstarted_cast() {
    let mut cast = armed_cast(5_000);
    release_refused_cast(0xCAFE, &refusal_029(0xBEEF, 40), &mut cast);
    assert!(cast.is_some(), "another actor's refusal is not ours");
    release_refused_cast(0xCAFE, &refusal_029(0xCAFE, 40), &mut cast);
    assert!(cast.is_none(), "a refusal of ours releases the armed cast");
}

#[test]
fn wait_longer_and_started_casts_keep_the_gate() {
    let mut cast = armed_cast(5_000);
    release_refused_cast(
        0xCAFE,
        &refusal_029(0xCAFE, MSG_BASIC_WAIT_LONGER),
        &mut cast,
    );
    assert!(cast.is_some(), "wait longer answers a second request");
    cast.as_mut().unwrap().bar.as_mut().unwrap().started_at = Some(std::time::Instant::now());
    release_refused_cast(0xCAFE, &refusal_029(0xCAFE, 40), &mut cast);
    assert!(cast.is_some(), "a started cast stays locked");
}

/// The area line a zone-in announces, for each Mog House floor and for the
/// town. The Mog House line does not depend on login versus zone change.
#[test]
fn zone_in_announces_the_mog_house_floor_or_the_town() {
    fn area_lines(mog: SelfMogState, zone: u16, names: crate::area_line::AreaNames) -> Vec<String> {
        let sender = EventSender::new(16);
        let mut rx = sender.subscribe();
        let deferred = InZoneAnnouncement {
            area_names: names,
            welcome: None,
            cert_sha256: None,
        }
        .publish(&sender, &mog, zone, Diagnostics::default());
        assert!(deferred.is_none(), "zone {zone} is known at InZone");
        let mut lines = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if let AgentEvent::ChatLine { line } = ev {
                lines.push(line.text);
            }
        }
        lines
    }
    fn names(entries: &[(usize, &str)]) -> crate::area_line::AreaNames {
        let len = entries.iter().map(|(zone, _)| zone + 1).max().unwrap_or(0);
        let mut names = vec![String::new(); len];
        for &(zone, name) in entries {
            names[zone] = name.to_string();
        }
        crate::area_line::AreaNames::from_names(names)
    }
    let house = |sub_map| SelfMogState {
        in_myroom: true,
        myroom: Some(crate::state::MyRoomInfo {
            model: 1,
            sub_map,
            exit_bit: 0,
        }),
        ..SelfMogState::default()
    };
    assert_eq!(
        area_lines(house(1), 235, names(&[(235, "Bastok Markets")])),
        ["=== Area: Mog House 1F ==="]
    );
    assert_eq!(
        area_lines(
            house(decode::ServerLoginMyroom::SUB_MAP_2F),
            235,
            names(&[(235, "Bastok Markets")])
        ),
        ["=== Area: Mog House 2F ==="]
    );
    assert_eq!(
        area_lines(
            SelfMogState::default(),
            235,
            crate::area_line::AreaNames::default()
        ),
        ["=== Area: Bastok Markets ==="]
    );
    // A MYROOM login that is not a Mog House (the Feretory alias and the
    // MYROOM_NONE sentinel both leave `myroom` None) names its zone.
    let alias = SelfMogState {
        in_myroom: true,
        myroom: None,
        ..SelfMogState::default()
    };
    assert_eq!(
        area_lines(alias, 285, names(&[(285, "Feretory")])),
        ["=== Area: Feretory ==="]
    );
    assert_eq!(
        area_lines(
            SelfMogState::default(),
            132,
            names(&[(132, "Abyssea - La Theine")])
        ),
        ["=== Area: Abyssea - La Theine ==="]
    );
}

/// The Commands menu and s2c 0x02E share `SelfMogState::open_mog_menu`, so a
/// menu that earlier opened dim follows the current unlock and key item.
#[test]
fn the_mog_menu_rows_follow_the_session_state_that_opens_it() {
    use crate::local_menu::{Advance, LocalMenuSession, REMODEL_ROW};
    fn dim(frame: &crate::state::DialogState, label: &str) -> bool {
        let row = frame.choices.iter().position(|c| c == label).unwrap();
        frame.choice_colors.get(row).is_some_and(|runs| {
            runs.iter()
                .any(|run| run.code == kuluu_snapshot::CHOICE_RUN_UNAVAILABLE)
        })
    }
    let patio = ffxi_proto::map::myroom_remodel::PATIO_KEY_ITEM;
    let mut mog = SelfMogState {
        myroom: Some(crate::state::MyRoomInfo {
            model: 257,
            sub_map: 0,
            exit_bit: 0,
        }),
        nation: Some(0),
        ..SelfMogState::default()
    };
    let mut menu = LocalMenuSession::new();
    assert!(dim(&mog.open_mog_menu(&mut menu, 230), REMODEL_ROW));

    mog.mh_2f_unlocked = Some(true);
    for plan in [false, true] {
        if plan {
            let per_table = decode::ScenarioItem::WORDS * u32::BITS as usize;
            let bit = usize::from(patio) % per_table;
            mog.key_item_tables[usize::from(patio) / per_table].get_flags
                [bit / u32::BITS as usize] |= 1 << (bit % u32::BITS as usize);
        }
        let root = mog.open_mog_menu(&mut menu, 230);
        assert!(!dim(&root, REMODEL_ROW));
        let row = root.choices.iter().position(|c| c == REMODEL_ROW);
        let Advance::Frame(styles) = menu.advance(row.map(|r| r as u32)) else {
            panic!("Remodel opens the style list");
        };
        assert_eq!(styles.choices.len(), 5);
        assert_eq!(dim(&styles, "Mog Patio"), !plan);
    }
}

/// The self 0x00A LOGIN can land after GAMEOK (observed on xi-trial for
/// Feretory). InZone then holds the entry lines until the LOGIN carries the
/// zone id, instead of naming zone 0.
#[test]
fn a_late_zone_in_login_prints_the_entry_lines_with_its_zone() {
    let names = crate::area_line::AreaNames::from_names(
        (0..286)
            .map(|zone| {
                if zone == 285 {
                    "Feretory".to_string()
                } else {
                    String::new()
                }
            })
            .collect(),
    );
    let alias = SelfMogState {
        in_myroom: true,
        myroom: None,
        ..SelfMogState::default()
    };
    let welcome = ChatLine::plain(ChatChannel::ServerMessage, "", "<<< Welcome to Test! >>>");
    let sender = EventSender::new(16);
    let mut rx = sender.subscribe();
    let deferred = InZoneAnnouncement {
        area_names: names,
        welcome: Some(welcome.clone()),
        cert_sha256: None,
    }
    .publish(&sender, &alias, 0, Diagnostics::default())
    .expect("zone 0 defers the entry lines");
    while let Ok(event) = rx.try_recv() {
        assert!(
            !matches!(event, AgentEvent::ChatLine { .. }),
            "no entry line before the zone id"
        );
    }

    // 0x00A field offsets (vendor/server/src/map/packets/s2c/0x00a_login.h).
    const LOGIN_STATE: usize = 0x7C;
    const MYROOM_MAP_NUMBER: usize = 0xA6;
    const MYROOM_FERETORY: u16 = 0x02D9;
    let mut body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
    body.resize(0xAC, 0);
    body[44..48].copy_from_slice(&285u32.to_le_bytes());
    body[LOGIN_STATE..LOGIN_STATE + 4]
        .copy_from_slice(&decode::ServerLoginMyroom::LOGIN_STATE_MYROOM.to_le_bytes());
    body[MYROOM_MAP_NUMBER..MYROOM_MAP_NUMBER + 2].copy_from_slice(&MYROOM_FERETORY.to_le_bytes());
    let (tx, mut out) = EventSender::channel(64);
    let mut ctx = MapConnectionContext::for_test(tx, FIXTURE_PLAYER_PINNED);
    ctx.deferred_zone_lines = Some(deferred);
    handle_sub_packet(
        &framing::SubPacket {
            opcode: ffxi_proto::map::s2c::LOGIN,
            sequence: 0,
            data: &body,
        },
        &mut ctx,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        &mut ChatReceiptScope::new(false),
    );
    let mut lines = Vec::new();
    while let Ok(event) = out.try_recv() {
        if let AgentEvent::ChatLine { line } = event {
            if line.channel != ChatChannel::Debug {
                lines.push(line.text);
            }
        }
    }
    assert_eq!(
        lines,
        ["=== Area: Feretory ===", "<<< Welcome to Test! >>>"]
    );
    assert!(ctx.deferred_zone_lines.is_none());
    assert_eq!(ctx.current_zone_id, 285);
    assert!(ctx.mog.in_myroom);
    assert!(ctx.mog.myroom.is_none());
}

/// The login state alone reports a room login: the Feretory sends it with no Mog House, and the
/// same zone with a GAME login does not.
#[test]
fn a_room_login_reaches_the_snapshot_and_the_next_zone_in_clears_it() {
    use crate::wire_translate::state_to_snapshot;

    const LOGIN_STATE: usize = 0x7C;
    const MYROOM_MAP_NUMBER: usize = 0xA6;
    const MYROOM_FERETORY: u16 = 0x02D9;
    const FERETORY: u32 = 285;
    let login = |login_state: u32| {
        let mut body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
        body.resize(0xAC, 0);
        body[44..48].copy_from_slice(&FERETORY.to_le_bytes());
        body[LOGIN_STATE..LOGIN_STATE + 4].copy_from_slice(&login_state.to_le_bytes());
        body[MYROOM_MAP_NUMBER..MYROOM_MAP_NUMBER + 2]
            .copy_from_slice(&MYROOM_FERETORY.to_le_bytes());
        sub_packet_events(ffxi_proto::map::s2c::LOGIN, &body)
    };
    let mut state = crate::state::SessionState::default();
    for (login_state, room) in [
        (decode::ServerLoginMyroom::LOGIN_STATE_MYROOM, true),
        (decode::ServerLoginMyroom::LOGIN_STATE_GAME, false),
    ] {
        for event in login(login_state) {
            state.apply_event(&event);
        }
        let snapshot = state_to_snapshot(&state);
        assert_eq!(snapshot.zone_id, Some(FERETORY as u16));
        assert_eq!(snapshot.room_login, room);
        assert_eq!(snapshot.entered_by_room_login(), room);
        assert!(!snapshot.self_in_mog_house());
    }
}

#[test]
fn guild_request_packets_match_the_server_structs() {
    let buy = build_subpacket_guild_buy(0x1234, 848, 2);
    assert_eq!(buy.len(), 8, "header (4) + body (4)");
    let hdr = u16::from_le_bytes([buy[0], buy[1]]);
    assert_eq!(
        hdr & framing::SUBPACKET_OPCODE_MASK,
        ffxi_proto::map::c2s::GUILD_BUY
    );
    assert_eq!(
        (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
        2
    );
    assert_eq!(u16::from_le_bytes([buy[4], buy[5]]), 848, "ItemNo");
    assert_eq!(buy[6], 0, "PropertyItemIndex must be 0");
    assert_eq!(buy[7], 2, "ItemNum");

    for (sell, opcode) in [
        (false, ffxi_proto::map::c2s::GUILD_BUYLIST),
        (true, ffxi_proto::map::c2s::GUILD_SELLLIST),
    ] {
        let list = build_subpacket_guild_list_req(7, sell);
        assert_eq!(list.len(), 4, "header only");
        let hdr = u16::from_le_bytes([list[0], list[1]]);
        assert_eq!(hdr & framing::SUBPACKET_OPCODE_MASK, opcode);
        assert_eq!(
            (hdr >> framing::SUBPACKET_SIZE_WORDS_SHIFT) & framing::SUBPACKET_SIZE_WORDS_MASK,
            1
        );
    }
}

#[test]
fn battle_articles_follow_fresh_trust_receipts_and_despawn() {
    let mut body = [0_u8; 72];
    let actor = 0x0106_4040_u32;
    let target = 0x0106_4041_u32;
    body[..4].copy_from_slice(&actor.to_le_bytes());
    body[6] = 0x07;
    body[36] = 1;
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut kinds = std::collections::HashMap::new();
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(battle_name_is_articleless(actor, "", &kinds));
    assert_ne!(entity_kind(actor, &kinds), Some(EntityKind::Pc));
    assert!(!battle_name_is_articleless(target, "", &kinds));

    body[6] = 0x01;
    body[36] = 0;
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(battle_name_is_articleless(actor, "", &kinds));

    body[6] = 0x20;
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(!battle_name_is_articleless(actor, "", &kinds));
    body[6] = 0x04;
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(!battle_name_is_articleless(actor, "", &kinds));
}

/// The General update's proper-name bit decides the article for a mob, and a player that has no
/// update yet is named without one.
#[test]
fn battle_articles_follow_the_proper_name_bit_and_the_player_id_range() {
    let mut body = [0_u8; 72];
    let notorious = 0x0112_0042_u32;
    body[..4].copy_from_slice(&notorious.to_le_bytes());
    body[6] = 0x07;
    body[32..36].copy_from_slice(&PosHead::PROPER_NAME.to_le_bytes());
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let mut kinds = std::collections::HashMap::new();
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(battle_name_is_articleless(notorious, "Wepwawet", &kinds));
    assert_ne!(entity_kind(notorious, &kinds), Some(EntityKind::Pc));

    body[6] = 0x01;
    body[32..36].fill(0);
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(battle_name_is_articleless(notorious, "Wepwawet", &kinds));

    body[6] = 0x04;
    sub_packet_events_with_kind_cache(ffxi_proto::map::s2c::CHAR_NPC, &body, &names, 0, &mut kinds);
    assert!(!battle_name_is_articleless(notorious, "Wepwawet", &kinds));

    let uncached_player = 0x0000_1234;
    assert!(battle_name_is_articleless(
        uncached_player,
        "Surveyref",
        &kinds
    ));
}

/// The General update of an NPC or a character sets the plural mark; an update
/// without that part keeps it.
#[test]
fn the_plural_name_bit_follows_the_general_update() {
    let names = ffxi_dat::autotranslate_names::InstalledNames::default();
    let id = 0x0112_0042_u32;
    let mut kinds = std::collections::HashMap::new();
    let mut plural_after = |send_flag: u8, flags2: u32| {
        let mut body = [0_u8; 72];
        body[..4].copy_from_slice(&id.to_le_bytes());
        body[6] = send_flag;
        body[32..36].copy_from_slice(&flags2.to_le_bytes());
        let op = ffxi_proto::map::s2c::CHAR_NPC;
        sub_packet_events_with_kind_cache(op, &body, &names, 0, &mut kinds);
        is_plural(id, &kinds)
    };
    assert!(plural_after(0x07, PosHead::PLURAL_NAME));
    assert!(plural_after(0x01, 0));
    assert!(!plural_after(0x04, PosHead::PROPER_NAME));
}

#[test]
fn battle_article_policy_keeps_trust_and_target_roles_distinct() {
    let mut kinds = std::collections::HashMap::new();
    kinds.insert(
        10,
        CachedEntityKind {
            kind: EntityKind::Pet,
            trust: true,
            ..CachedEntityKind::from(EntityKind::Pet)
        },
    );
    kinds.insert(20, EntityKind::Mob.into());
    let text = substitute_battle_placeholders(
        "The <user> defeats the <target>.",
        BattleNames {
            cas: "Shantotto",
            tar: "Forest Hare",
            cas_articleless: battle_name_is_articleless(10, "", &kinds),
            tar_articleless: battle_name_is_articleless(20, "", &kinds),
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        0,
        6,
        None,
    );
    assert_eq!(text, "Shantotto defeats the Forest Hare.");
    let unknown = substitute_battle_placeholders(
        "The <user> defeats the <target>.",
        BattleNames {
            cas: "Unknown",
            tar: "Forest Hare",
            cas_articleless: battle_name_is_articleless(0x0106_4040, "", &kinds),
            tar_articleless: battle_name_is_articleless(20, "", &kinds),
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        0,
        6,
        None,
    );
    assert_eq!(unknown, "The Unknown defeats the Forest Hare.");
}

#[test]
fn trust_defeat_uses_installed_article_controls() {
    let Some(root) = test_dat_root() else { return };
    let Some(tables) = MesBasicTables::open(&root) else {
        return;
    };
    let mut kinds = std::collections::HashMap::new();
    kinds.insert(
        10,
        CachedEntityKind {
            kind: EntityKind::Pet,
            trust: true,
            ..CachedEntityKind::from(EntityKind::Pet)
        },
    );
    kinds.insert(20, EntityKind::Mob.into());
    let lines = super::build_battle2_line(
        Some(&tables),
        6,
        BattleNames {
            cas: "Shantotto",
            tar: "Forest Hare",
            cas_articleless: battle_name_is_articleless(10, "", &kinds),
            tar_articleless: battle_name_is_articleless(20, "", &kinds),
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0,
        0,
        0,
        [0; sysmes::PARAM_SLOTS],
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].text, "Shantotto defeats the Forest Hare.");
}

/// A battle message with no text anywhere logs nothing and is counted for
/// diagnostics instead.
#[test]
fn unknown_battle_message_is_counted_and_not_logged() {
    const NO_TEXT_ID: u16 = u16::MAX;
    assert!(super::fallback_template(NO_TEXT_ID).is_none());
    let mut data = [0u8; 28];
    data[0..4].copy_from_slice(&0x1111_1111u32.to_le_bytes());
    data[4..8].copy_from_slice(&0x1111_1111u32.to_le_bytes());
    data[20..22].copy_from_slice(&NO_TEXT_ID.to_le_bytes());
    let before = super::unrendered_battle_message_count();
    let empty = std::collections::HashMap::new();
    let empty_kinds = std::collections::HashMap::new();
    assert!(decode_battle_message(&data, &empty, &empty_kinds, true).is_none());
    assert!(super::unrendered_battle_message_count() > before);
}

// A character that logs in with HideHeadgear raised: the login packet's ConfData seeds the word,
// so the first bare /displayhead lowers the flag. A later 0x0B4 replaces the word; other packets
// leave it alone.
#[test]
fn login_conf_data_seeds_the_config_word_a_toggle_reads() {
    use crate::state::{ConfigFlag, FlagChange};
    let offset = decode::ServerLogin::CONF_DATA_OFFSET;
    let mut login = vec![0u8; offset + 12];
    login[offset..offset + 4].copy_from_slice(&ConfigFlag::HideHeadgear.bits().to_le_bytes());

    let mut word = 0;
    assert!(FlagChange::Toggle.raises(ConfigFlag::HideHeadgear, word));
    track_config_word(ffxi_proto::map::s2c::LOGIN, &login, &mut word);
    assert!(!FlagChange::Toggle.raises(ConfigFlag::HideHeadgear, word));

    track_config_word(ffxi_proto::map::s2c::CHAR_PC, &[0xFF; 64], &mut word);
    assert_eq!(word, ConfigFlag::HideHeadgear.bits());

    track_config_word(
        ffxi_proto::map::s2c::CONFIG_FLAGS,
        &0u32.to_le_bytes(),
        &mut word,
    );
    assert!(FlagChange::Toggle.raises(ConfigFlag::HideHeadgear, word));
}

/// The refusal observed on the trial server (system message 2 after a 0x05E
/// to a closed zone) answers the zone-line request; other system messages,
/// such as the shutdown countdown (35), do not.
#[test]
fn only_a_zone_line_refusal_answers_a_pending_maprect() {
    fn sysmes(opcode: u16, message_id: u16) -> bool {
        let mut data = [0u8; 12];
        data[8..10].copy_from_slice(&message_id.to_le_bytes());
        is_zone_change_denial(&framing::SubPacket {
            opcode,
            sequence: 0,
            data: &data,
        })
    }
    assert!(sysmes(ffxi_proto::map::s2c::SYSTEMMES, 2));
    assert!(sysmes(ffxi_proto::map::s2c::SYSTEMMES, 138));
    assert!(!sysmes(ffxi_proto::map::s2c::SYSTEMMES, 137));
    assert!(!sysmes(ffxi_proto::map::s2c::SYSTEMMES, 35));
    assert!(!sysmes(ffxi_proto::map::s2c::WPOS2, 2));
}

/// Agent chat text that would start a logout is refused in an event; other
/// text, arguments and commands are not.
#[test]
fn only_a_logout_start_is_refused_in_an_event() {
    for line in [
        "/logout",
        "/LOGOUT",
        "  /logout  ",
        "/logout on",
        "/logout ON",
    ] {
        assert!(is_logout_start(line), "{line}");
    }
    for line in [
        "/logout off",
        "/logout now",
        "/logout on off",
        "/shutdown",
        "/logoutx",
        "logout",
        "hello /logout",
        "",
    ] {
        assert!(!is_logout_start(line), "{line}");
    }
}

#[test]
fn roe_active_log_keeps_every_slot_in_order() {
    let mut body = vec![0u8; 256];
    body[43 * 4..43 * 4 + 4].copy_from_slice(&(2987u32 | (1 << 12)).to_le_bytes());
    body[62 * 4..62 * 4 + 4].copy_from_slice(&3106u32.to_le_bytes());
    let log = roe_active_log(&decode::RoeActiveLog::decode(&body).unwrap());
    assert_eq!(log.slots.len(), 64);
    assert_eq!(
        log.slots[43],
        kuluu_snapshot::RoeLogSlot { id: 2987, count: 1 }
    );
    assert_eq!(
        log.slots[62],
        kuluu_snapshot::RoeLogSlot { id: 3106, count: 0 }
    );
    assert_eq!(log.slots[0], kuluu_snapshot::RoeLogSlot::default());
}

/// Dremi's 0x00E spawn in Escha - Ru'Aun (zone 289), as the trial server sends
/// it: send_flag 0x57 with the name bit clear, an equipped Hume look, and no
/// untargetable or visibility-gate bit. The zone's NPC-name list is its only
/// name source. Without that name Kuluu drew no plate and `/target Dremi`
/// matched nothing, while the reference names and targets it
/// (docs/escha-provider-paired-observations-survey-131d-w43-20261205.json).
#[test]
fn nameless_npc_spawn_above_zone_255_is_named_from_the_dat_and_targetable() {
    const DREMI: u32 = 0x0112_12EF;
    // Zone 289's name list is file 86524 (ROM/337/66.DAT on 30261102_0). The
    // guard names the file directly, so a wrong file rule in the resolver
    // fails this test instead of skipping it.
    const RU_AUN_NAME_LIST_FILE_ID: u32 = 86_524;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    if root.resolve(RU_AUN_NAME_LIST_FILE_ID).is_err() {
        eprintln!("skipping: this install has no Escha - Ru'Aun NPC-name list");
        return;
    }
    // The Ru'Aun list names these slots on retail 30261102_0; the HorizonXI list differs.
    if !ffxi_dat::archive::is_retail_test_install(&root) {
        return;
    }
    let body = hex_bytes(
        "ef121201ef025700000020c1000008c20000e6c30100000032326400001b0000000000200000\
         00000000000001000a0204102320093009400c5000600070000000000000",
    );
    let events = sub_packet_events_with_npc_names(
        ffxi_proto::map::s2c::CHAR_NPC,
        &body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        0,
        &mut std::collections::HashMap::new(),
        &mut NpcNameResolver::new(Some(std::sync::Arc::new(root))),
    );
    let mut state = crate::state::SessionState::default();
    for event in &events {
        state.apply_event(event);
    }
    let entity = state
        .entities
        .iter()
        .find(|entity| entity.id == DREMI)
        .map(crate::wire_translate::entity_to_wire)
        .expect("the spawn upserts Dremi");

    assert_eq!(entity.name.as_deref(), Some("Dremi"));
    assert_eq!(entity.kind, kuluu_snapshot::EntityKind::Npc);
    assert!(entity.is_targetable());
    assert!(entity.is_cycle_candidate());
    assert!(!entity.overhead_name_hidden());
    assert!(!entity.is_invisible());
}

/// A static NPC in Escha - Ru'Aun (zone 289) whose 0x00E carries a wire name
/// takes its zone NPC-list name instead. The reference names the droplet point
/// `???` and draws `Register of Deeds` in full; the trial server sends the
/// script name `qm_droplet` and the name cut to the 16-byte wire field
/// (docs/transport-paired-observations-20261128.json case ruaun-droplet).
#[test]
fn named_npc_spawn_above_zone_255_takes_the_dat_name_over_the_wire_name() {
    const RU_AUN_NAME_LIST_FILE_ID: u32 = 86_524;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    if root.resolve(RU_AUN_NAME_LIST_FILE_ID).is_err() {
        eprintln!("skipping: this install has no Escha - Ru'Aun NPC-name list");
        return;
    }
    // The Ru'Aun list names these slots on retail 30261102_0; the HorizonXI list differs.
    if !ffxi_dat::archive::is_retail_test_install(&root) {
        return;
    }
    let mut resolver = NpcNameResolver::new(Some(std::sync::Arc::new(root)));
    let mut state = crate::state::SessionState::default();
    for (id, wire, expected) in [
        (17_961_728u32, &b"qm_droplet"[..], "???"),
        (17_961_712, &b"Register of Deed"[..], "Register of Deeds"),
    ] {
        let mut body = vec![0u8; 0x40];
        body[0..4].copy_from_slice(&id.to_le_bytes());
        let act_index = (id & 0x0FFF) as u16;
        body[4..6].copy_from_slice(&act_index.to_le_bytes());
        // Position, status, HP and name.
        body[6] = 0x0F;
        body[0x30..0x30 + wire.len()].copy_from_slice(wire);
        let events = sub_packet_events_with_npc_names(
            ffxi_proto::map::s2c::CHAR_NPC,
            &body,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            0,
            &mut std::collections::HashMap::new(),
            &mut resolver,
        );
        for event in &events {
            state.apply_event(event);
        }
        let name = state
            .entities
            .iter()
            .find(|entity| entity.id == id)
            .map(crate::wire_translate::entity_to_wire)
            .and_then(|entity| entity.name);
        assert_eq!(name.as_deref(), Some(expected), "npc {id}");
    }
}

/// Minimal 0x00E CHAR_NPC body: UniqueNo at 0, ActIndex at 4, SendFlg at 6,
/// look kind at 0x2C, name fields at 0x30 and 0x40 (packet offsets minus 4).
fn npc_update_body(
    unique_no: u32,
    act_index: u16,
    send_flag: u8,
    look_kind: u16,
    len: usize,
) -> Vec<u8> {
    let mut body = vec![0u8; len];
    body[0..4].copy_from_slice(&unique_no.to_le_bytes());
    body[4..6].copy_from_slice(&act_index.to_le_bytes());
    body[6] = send_flag;
    body[0x2C..0x2E].copy_from_slice(&look_kind.to_le_bytes());
    body
}

/// A zone NPC-name table whose records carry `(slot, name)`; each embedded id is
/// `compose_id(zone, slot)`.
fn npc_name_resolver(zone: u16, records: &[(u16, &str)]) -> NpcNameResolver {
    let max_slot = records.iter().map(|&(slot, _)| slot).max().unwrap_or(0);
    let record_size = ffxi_dat::npc_names::RECORD_SIZE;
    let mut bytes = vec![0u8; (usize::from(max_slot) + 1) * record_size];
    for &(slot, name) in records {
        let off = usize::from(slot) * record_size;
        bytes[off..off + name.len()].copy_from_slice(name.as_bytes());
        let id = ffxi_dat::compose_id(zone, slot);
        bytes[off + ffxi_dat::npc_names::NAME_LEN..off + record_size]
            .copy_from_slice(&id.to_le_bytes());
    }
    NpcNameResolver {
        root: None,
        current: Some(ffxi_dat::NpcNameTable::from_bytes(zone, bytes)),
        overlay: None,
    }
}

fn apply_npc_packet(
    state: &mut crate::state::SessionState,
    resolver: &mut NpcNameResolver,
    body: &[u8],
) -> Vec<AgentEvent> {
    let events = sub_packet_events_with_npc_names(
        ffxi_proto::map::s2c::CHAR_NPC,
        body,
        &ffxi_dat::autotranslate_names::InstalledNames::default(),
        0,
        &mut held_actors(state),
        resolver,
    );
    for event in &events {
        state.apply_event(event);
    }
    events
}

fn entity_name(state: &crate::state::SessionState, id: u32) -> Option<String> {
    state
        .entities
        .iter()
        .find(|entity| entity.id == id)
        .and_then(|entity| entity.name.clone())
}

/// Rule E: ActIndex 1000 is static, so a plain name at 0x34 is ignored and an
/// id with no zone NPC-list record resolves to `NPC`
/// (paired case turnclip-0x00e-spawn-2712).
#[test]
fn static_npc_0x00e_without_a_zone_record_falls_back_to_npc() {
    let id = ffxi_dat::compose_id(235, 1000);
    let mut resolver = npc_name_resolver(235, &[(2, "Horatius")]);
    let mut state = crate::state::SessionState::default();
    let mut body = npc_update_body(id, 1000, 0x1F, 0, 0x40);
    body[0x30..0x36].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(entity_name(&state, id).as_deref(), Some("NPC"));
}

/// Rule E: a zone NPC-list record wins over a plain packet name at 0x34.
#[test]
fn static_npc_0x00e_uses_the_zone_record_name_over_a_plain_packet_name() {
    let id = ffxi_dat::compose_id(235, 2);
    let mut resolver = npc_name_resolver(235, &[(2, "Horatius")]);
    let mut state = crate::state::SessionState::default();
    let mut body = npc_update_body(id, 2, 0x1F, 0, 0x40);
    body[0x30..0x36].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(entity_name(&state, id).as_deref(), Some("Horatius"));
}

/// Rule D: the 0x01 marker at 0x34 and text at 0x35 beat the zone record
/// (paired variant V2).
#[test]
fn static_npc_0x00e_rule_d_marker_name_overrides_the_zone_record() {
    let id = ffxi_dat::compose_id(235, 2);
    let mut resolver = npc_name_resolver(235, &[(2, "Horatius")]);
    assert_eq!(resolver.lookup(id), Some("Horatius"));
    let mut state = crate::state::SessionState::default();
    let mut body = npc_update_body(id, 2, 0x1F, 0, 0x40);
    body[0x30] = 0x01;
    body[0x31..0x37].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(entity_name(&state, id).as_deref(), Some("Turner"));
}

/// Rule E keeps an empty zone record name as is.
#[test]
fn static_npc_0x00e_empty_zone_record_yields_an_empty_name() {
    let id = ffxi_dat::compose_id(235, 98);
    let mut resolver = npc_name_resolver(235, &[(98, "")]);
    let mut state = crate::state::SessionState::default();
    let mut body = npc_update_body(id, 98, 0x1F, 0, 0x40);
    body[0x30..0x36].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(entity_name(&state, id).as_deref(), Some(""));
}

/// The 0x00E acceptance gate drops SendFlg 0 and ActIndex 0x400..0x6FF or
/// 0x900 and above before any entity state changes (paired variant V4).
#[test]
fn npc_0x00e_ignores_out_of_range_act_index_and_zero_send_flag() {
    let id = ffxi_dat::compose_id(235, 1280);
    let mut resolver = npc_name_resolver(235, &[(2, "Horatius")]);
    let mut kinds = std::collections::HashMap::new();
    for (act_index, send_flag) in [
        (1280u16, 0x1Fu8),
        (0x400, 0x1F),
        (0x6FF, 0x1F),
        (0x900, 0x1F),
        (1000, 0),
    ] {
        let mut body = npc_update_body(id, act_index, send_flag, 0, 0x40);
        body[0x30..0x36].copy_from_slice(b"Turner");
        let events = sub_packet_events_with_npc_names(
            ffxi_proto::map::s2c::CHAR_NPC,
            &body,
            &ffxi_dat::autotranslate_names::InstalledNames::default(),
            0,
            &mut kinds,
            &mut resolver,
        );
        assert!(
            events.is_empty(),
            "act_index {act_index:#x}, send_flag {send_flag:#x}: {events:?}"
        );
    }
    assert!(kinds.is_empty());
}

/// Every accepted 0x00E re-resolves a static actor, so a rule-D rename reverts
/// to the zone record or `NPC` when a later update lacks the marker (variant V5).
#[test]
fn static_npc_0x00e_reverts_to_the_zone_name_when_a_later_update_lacks_the_marker() {
    let mut resolver = npc_name_resolver(235, &[(2, "Horatius")]);
    let mut state = crate::state::SessionState::default();

    let npc_id = ffxi_dat::compose_id(235, 1000);
    let mut rename = npc_update_body(npc_id, 1000, 0x1F, 0, 0x40);
    rename[0x30] = 0x01;
    rename[0x31..0x37].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &rename);
    assert_eq!(entity_name(&state, npc_id).as_deref(), Some("Turner"));
    let position_only = npc_update_body(npc_id, 1000, 0x01, 0, 0x40);
    apply_npc_packet(&mut state, &mut resolver, &position_only);
    assert_eq!(entity_name(&state, npc_id).as_deref(), Some("NPC"));

    let dat_id = ffxi_dat::compose_id(235, 2);
    let mut rename = npc_update_body(dat_id, 2, 0x1F, 0, 0x40);
    rename[0x30] = 0x01;
    rename[0x31..0x37].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &rename);
    assert_eq!(entity_name(&state, dat_id).as_deref(), Some("Turner"));
    let position_only = npc_update_body(dat_id, 2, 0x01, 0, 0x40);
    apply_npc_packet(&mut state, &mut resolver, &position_only);
    assert_eq!(entity_name(&state, dat_id).as_deref(), Some("Horatius"));
}

/// Rule F: a dynamic update without a rule-A or rule-B packet name keeps the
/// previous name (variant V6 door kind).
#[test]
fn dynamic_npc_0x00e_keeps_the_previous_name_without_a_rule_a_or_b_name() {
    let id = ffxi_dat::compose_id(235, 2032);
    let mut resolver = npc_name_resolver(235, &[]);
    let mut state = crate::state::SessionState::default();
    let mut spawn = npc_update_body(id, 2032, 0x1F, 0, 0x40);
    spawn[0x30..0x36].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &spawn);
    assert_eq!(entity_name(&state, id).as_deref(), Some("Turner"));

    let mut door = npc_update_body(id, 2032, 0x1F, 2, 0x40);
    door[0x30..0x36].copy_from_slice(b"Turner");
    apply_npc_packet(&mut state, &mut resolver, &door);
    assert_eq!(entity_name(&state, id).as_deref(), Some("Turner"));

    let fresh = ffxi_dat::compose_id(235, 2033);
    let fresh_door = npc_update_body(fresh, 2033, 0x1F, 2, 0x40);
    apply_npc_packet(&mut state, &mut resolver, &fresh_door);
    assert_eq!(entity_name(&state, fresh), None);
}

/// Rules B and C read the equipped name at 0x44 for a look kind 1 update with
/// SendFlg 0x40, with no 0x18 marker.
#[test]
fn npc_0x00e_rules_b_and_c_read_the_equipped_name_slot() {
    for slot in [2032u16, 1000] {
        let id = ffxi_dat::compose_id(235, slot);
        let mut resolver = npc_name_resolver(235, &[]);
        let mut state = crate::state::SessionState::default();
        let mut body = npc_update_body(id, slot, 0x57, 1, 0x54);
        body[0x30..0x40].copy_from_slice(&[0x11u8; 0x10]);
        body[0x40..0x49].copy_from_slice(b"RuleBname");
        apply_npc_packet(&mut state, &mut resolver, &body);
        assert_eq!(
            entity_name(&state, id).as_deref(),
            Some("RuleBname"),
            "slot {slot}"
        );
    }
}

#[test]
fn articleless_pets_are_the_wyvern_and_the_scraped_avatars_less_the_exclusions() {
    const ARTICLELESS_AVATARS_PINNED_COUNT: usize = 13;
    let avatars: Vec<&str> = ffxi_vocab::spell_names::SUMMONING_AVATAR_NAMES
        .iter()
        .map(|&(_, name)| name)
        .filter(|name| pet_name_is_articleless(name))
        .collect();
    assert_eq!(
        avatars.len(),
        ARTICLELESS_AVATARS_PINNED_COUNT,
        "{avatars:?}"
    );
    assert!(pet_name_is_articleless(WYVERN_PET_NAME));
    for name in ARTICLED_AVATAR_NAMES {
        assert!(ffxi_vocab::spell_names::is_avatar_summon(name), "{name}");
        assert!(!pet_name_is_articleless(name), "{name}");
    }
}

#[test]
fn battle_articles_drop_for_wyvern_and_avatar_but_not_jug_pets() {
    let mut kinds = std::collections::HashMap::new();
    for id in [1, 2, 3] {
        kinds.insert(id, EntityKind::Pet.into());
    }
    kinds.insert(4, EntityKind::Mob.into());
    assert!(battle_name_is_articleless(1, "Wyvern", &kinds));
    assert!(battle_name_is_articleless(2, "Carbuncle", &kinds));
    assert!(!battle_name_is_articleless(3, "HareFamiliar", &kinds));
    assert!(!battle_name_is_articleless(4, "Forest Funguar", &kinds));
    let line = |cas: u32, cas_name: &str, tar: u32, tar_name: &str, text: &str| {
        substitute_battle_placeholders(
            text,
            BattleNames {
                cas: cas_name,
                tar: tar_name,
                cas_articleless: battle_name_is_articleless(cas, cas_name, &kinds),
                tar_articleless: battle_name_is_articleless(tar, tar_name, &kinds),
                cas_female: false,
                tar_female: false,
                cas_plural: false,
                tar_plural: false,
            },
            0,
            0,
            6,
            None,
        )
    };
    let hit = "The <user> hits the <target>.";
    assert_eq!(
        line(2, "Carbuncle", 4, "Forest Funguar", hit),
        "Carbuncle hits the Forest Funguar."
    );
    assert_eq!(
        line(
            4,
            "Forest Funguar",
            2,
            "Carbuncle",
            "The <user> misses the <target>."
        ),
        "The Forest Funguar misses Carbuncle."
    );
    assert_eq!(
        line(1, "Wyvern", 4, "Forest Funguar", hit),
        "Wyvern hits the Forest Funguar."
    );
    assert_eq!(
        line(
            4,
            "Forest Funguar",
            1,
            "Wyvern",
            "The <user> misses the <target>."
        ),
        "The Forest Funguar misses Wyvern."
    );
    assert_eq!(
        line(3, "HareFamiliar", 4, "Forest Funguar", hit),
        "The HareFamiliar hits the Forest Funguar."
    );
}

/// The zone-in cutscene of a LOGIN waits for the viewer's arrival report, but only in a
/// player-driven session, and never past the backstop.
#[test]
fn a_zone_in_event_waits_for_the_viewer_only_when_one_is_attached() {
    let mut hold = ZoneInHold::default();
    assert!(!hold.holds(false, true, false), "no zone-in event");
    hold.arrival_event = true;
    assert!(!hold.holds(true, false, false));
    assert!(
        hold.since.is_none(),
        "headless sessions never start the clock"
    );
    assert!(hold.holds(true, true, false));
    hold.arrival_ready = true;
    assert!(!hold.holds(true, true, false));
    hold.arrival_ready = false;
    hold.since = Some(
        std::time::Instant::now() - ZONE_IN_EVENT_HOLD_MAX - std::time::Duration::from_secs(1),
    );
    assert!(!hold.holds(true, true, false));
}

/// LSB names one King NPC and marks none, so the wait runs out instead.
#[test]
fn a_zone_in_event_waits_for_its_king_npcs_or_the_timeout() {
    let mut hold = ZoneInHold::default();
    assert!(!hold.awaits_king_npcs(0, 0), "no King NPC named");
    assert!(hold.king_since.is_none());
    assert!(hold.awaits_king_npcs(1, 0));
    assert!(!hold.awaits_king_npcs(1, 1), "the named NPC arrived");
    hold.king_since = Some(std::time::Instant::now() - ZONE_IN_KING_NPC_WAIT);
    assert!(!hold.awaits_king_npcs(1, 0), "the wait ran out");
}

#[test]
fn a_held_zone_in_event_withholds_the_npc_spawn_requests() {
    let mut hold = ZoneInHold::default();
    assert!(!hold.withholds_spawn_requests(false), "an ordinary arrival");
    assert!(!hold.withholds_spawn_requests(true), "the walk has begun");
    hold.walk_held = true;
    assert!(hold.withholds_spawn_requests(true));
    assert!(
        !hold.withholds_spawn_requests(false),
        "the load was dropped"
    );
}

/// The Manaclipper arrival: the placement release runs event 12, and the cutscene of event 10,
/// which s2c 0x034 starts when 12 ends, still waits for the arrival report.
#[test]
fn a_placement_release_runs_the_zone_in_event_and_holds_the_one_that_follows() {
    let mut hold = ZoneInHold {
        arrival_event: true,
        ..Default::default()
    };
    assert!(hold.holds(true, true, true));
    hold.placement_released = true;
    assert!(!hold.holds(true, true, true));
    assert!(hold.holds(false, true, false), "placed, so event 10 waits");
    assert!(
        !hold.holds(false, true, true),
        "still unplaced, so only an event can move the player"
    );
    hold.arrival_ready = true;
    assert!(!hold.holds(false, true, false));
}

/// The viewer reveals a loaded zone unless it knows an event is coming, and the script starts
/// only after c2s 0x011. So the event mode opens with the 0x00A, after the zone change that
/// ends the viewer's event mode. The server can deliver the 0x00A twice, and each delivery
/// must leave the viewer in the event mode.
#[test]
fn a_login_with_a_zone_in_event_opens_the_cutscene_after_the_zone_change() {
    const PLAYER: u32 = 7;
    const STATUS_OFFSET: usize = 27;
    const STATUS_EVENT: u8 = 4;
    const EVENT_NUM_OFFSET: usize = 0x5E;
    const ZONE: u16 = 235;
    let opened = |status: u8, event_num: u16, deliveries: usize| {
        let mut body = vec![0; decode::ServerLogin::WEATHER_NUMBER_OFFSET];
        body[..4].copy_from_slice(&PLAYER.to_le_bytes());
        body[STATUS_OFFSET] = status;
        body[EVENT_NUM_OFFSET..EVENT_NUM_OFFSET + 2].copy_from_slice(&event_num.to_le_bytes());
        let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
        let mut ctx = MapConnectionContext::for_test(tx, PLAYER);
        for _ in 0..deliveries {
            handle_sub_packet(
                &framing::SubPacket {
                    opcode: ffxi_proto::map::s2c::LOGIN,
                    sequence: 0,
                    data: &body,
                },
                &mut ctx,
                &ffxi_dat::autotranslate_names::InstalledNames::default(),
                &mut ChatReceiptScope::new(false),
            );
        }
        let cutscenes = std::iter::from_fn(|| rx.try_recv().ok())
            .filter(|event| {
                matches!(
                    event,
                    AgentEvent::ZoneChanged { .. } | AgentEvent::CutsceneStarted { .. }
                )
            })
            .map(|event| matches!(event, AgentEvent::CutsceneStarted { .. }))
            .collect::<Vec<_>>();
        (cutscenes, ctx.mog.zone_in_event_queued())
    };
    // The event id stays 0 throughout: it names a real event.
    assert_eq!(
        opened(STATUS_EVENT, ZONE, 2),
        (vec![false, true, false, true], true)
    );
    assert_eq!(opened(STATUS_EVENT, 0, 1), (vec![false], false));
    assert_eq!(opened(0, ZONE, 1), (vec![false], false));
}

/// Aht Urhgan Whitegate's zone-in cutscene 956 sends `EventNo` 0, so its script and text
/// come from the shared tables and not from the zone's own.
#[test]
fn a_zone_in_event_loads_the_tables_its_event_no_names() {
    const WHITEGATE: u16 = 50;
    let table = |event_no| {
        let event = decode::ZoneInEvent {
            event_num: WHITEGATE,
            event_no,
            event_para: 956,
            event_mode: 0,
            send_count: 0,
        };
        let trigger = zone_in_event_trigger(event, 7, 0x400);
        assert_eq!((trigger.event_zone, trigger.event_id), (WHITEGATE, 956));
        trigger.table_id
    };
    assert_eq!(table(0), 1000);
    assert_eq!(table(WHITEGATE), WHITEGATE);
}

fn zone_in_hud_cues(hide_hud: bool, zone_in: bool) -> Vec<crate::state::CutsceneCue> {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
    let mut scope = crate::event_dialog::CutsceneScope::default();
    if zone_in {
        scope.start_zone_in(7, hide_hud, &tx);
    } else {
        scope.start(7, &tx);
    }
    let mut cues = Vec::new();
    while let Ok(event) = rx.try_recv() {
        if let AgentEvent::CutsceneCue { cue } = event {
            cues.push(cue);
        }
    }
    cues
}

/// D4: the reference hides the HUD when the zone-in event has a nonzero EventNum and mode bit 0x80.
/// docs/event-hud-hide-triggers-paired-20261215.json
#[test]
fn a_zone_in_event_with_the_hide_bit_hides_the_hud_once() {
    let event = |event_num, event_mode| decode::ZoneInEvent {
        event_num,
        event_no: event_num,
        event_para: 0,
        event_mode,
        send_count: 0,
    };
    assert!(event(235, 0x83).hides_hud());
    assert_eq!(
        zone_in_hud_cues(true, true),
        [crate::state::CutsceneCue::HudHide { hide: true }]
    );
}

#[test]
fn a_zone_in_event_without_the_hide_bit_or_event_num_keeps_the_hud() {
    let event = |event_num, event_mode| decode::ZoneInEvent {
        event_num,
        event_no: event_num,
        event_para: 0,
        event_mode,
        send_count: 0,
    };
    assert!(!event(235, 0x03).hides_hud());
    assert!(!event(0, 0x83).hides_hud());
    assert!(zone_in_hud_cues(false, true).is_empty());
}

/// A server-started event never reads the bit: its path opens the session with no HUD cue.
#[test]
fn a_server_started_event_with_the_hide_bit_keeps_the_hud() {
    assert!(zone_in_hud_cues(false, false).is_empty());
}

#[test]
fn substitute_merit_message_names_category_and_level() {
    let s = substitute_battle_placeholders(
        "Your <merit> modification has risen to level <level>.",
        BattleNames {
            cas: "cas",
            tar: "tar",
            cas_articleless: false,
            tar_articleless: false,
            cas_female: false,
            tar_female: false,
            cas_plural: false,
            tar_plural: false,
        },
        0x20,
        1,
        380,
        None,
    );
    assert_eq!(s, "Your Max HP modification has risen to level 1.");
}

/// The reference's /point line names the 8-point compass sector of the
/// caster's heading (kuluu-next-f6s0.83.14): east 0, south 64, west 128.
#[test]
fn compass_word_names_the_eight_point_sector() {
    use super::battle_text::compass_word;
    let cases = [
        (0, "east"),
        (31, "southeast"),
        (64, "south"),
        (96, "southwest"),
        (128, "west"),
        (160, "northwest"),
        (192, "north"),
        (224, "northeast"),
        (250, "east"),
    ];
    for (heading, word) in cases {
        assert_eq!(compass_word(heading), word, "heading {heading}");
    }
}

/// A remote caster's /point direction comes from the last heading its entity
/// update carried (kuluu-next-f6s0.83.16).
#[test]
fn remote_caster_point_heading_is_the_last_cached_heading() {
    use super::battle_text::emote_caster_heading;
    let mut kinds = std::collections::HashMap::new();
    kinds.insert(
        20,
        CachedEntityKind {
            heading: Some(192),
            ..CachedEntityKind::from(EntityKind::Pc)
        },
    );
    kinds.insert(21, CachedEntityKind::from(EntityKind::Pc));
    assert_eq!(emote_caster_heading(21, 7, 64, &kinds), None);
    assert_eq!(emote_caster_heading(20, 7, 64, &kinds), Some(192));
    assert_eq!(emote_caster_heading(7, 7, 64, &kinds), Some(64));
    assert_eq!(emote_caster_heading(99, 7, 64, &kinds), None);
}

#[test]
fn style_lock_packet_sets_the_mode_and_nothing_else() {
    use ffxi_proto::map::style_lock::S2C_STATE;
    for (byte, on) in [(1u8, true), (0, false)] {
        let events = sub_packet_events(S2C_STATE, &[byte, 0, 0, 0]);
        assert!(
            matches!(events.as_slice(), [AgentEvent::StyleLockSet { on: got }] if *got == on),
            "{events:?}"
        );
    }
    assert!(sub_packet_events(S2C_STATE, &[2, 0, 0, 0]).is_empty());
}

/// A dynamic actor whose 0x00E carries the wire name `Synth_Soldier` keeps the
/// underscore, as the reference nameplate does. A static actor's zone-table
/// name still goes through the display conversion
/// (docs/entity-wire-name-underscore-observation-20261222.json).
#[test]
fn a_dynamic_0x00e_wire_name_keeps_its_underscore() {
    let id = ffxi_dat::compose_id(100, 0x7D0);
    let mut resolver = npc_name_resolver(100, &[(2, "Zone_Table_Name")]);
    let mut state = crate::state::SessionState::default();
    let mut body = npc_update_body(id, 0x7D0, 0x0F, 0, 0x40);
    body[0x30..0x30 + 13].copy_from_slice(b"Synth_Soldier");
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(entity_name(&state, id).as_deref(), Some("Synth_Soldier"));

    let static_id = ffxi_dat::compose_id(100, 2);
    let body = npc_update_body(static_id, 2, 0x1F, 0, 0x40);
    apply_npc_packet(&mut state, &mut resolver, &body);
    assert_eq!(
        entity_name(&state, static_id).as_deref(),
        Some("Zone Table Name")
    );
}

#[test]
fn aim_without_a_usable_ranged_weapon_is_refused() {
    let motion = |mes_num, param| ffxi_proto::decode::MotionMes {
        cas_unique_no: 1,
        tar_unique_no: 0,
        cas_act_index: 1,
        tar_act_index: 0,
        mes_num,
        param,
        mode: ffxi_proto::map::emote::mode::ALL,
        faith: Default::default(),
    };
    assert!(refused_emote(&motion(96, 65535)));
    assert!(!refused_emote(&motion(96, 17174)), "a bow and ammunition");
    assert!(!refused_emote(&motion(43, 65535)), "only /aim is refused");
}

/// s2c 0x02A, 0x027 and 0x05C zone text of Jugner Forest against the stored
/// reference chat (pin 4cb22de1, game 30261102_0; synthetic provider input).
mod ballista_zone_text {
    use super::*;
    use crate::event_dialog::DialogSession;
    use ffxi_proto::map::s2c;

    const ZONE: u16 = 104;
    const BASE_SURVEY: &str = include_str!("../../../docs/ballista-survey-131d-w118-20261205.json");
    const SLOT_SURVEY: &str =
        include_str!("../../../docs/ballista-match-survey-131d-w122-20261206.json");

    fn session() -> Option<DialogSession> {
        let root = ffxi_dat::archive::open_test_install()?;
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return None;
        }
        Some(DialogSession::new(
            Some(std::sync::Arc::new(root)),
            "Surveythrn".into(),
        ))
    }

    fn print(ds: &mut DialogSession, opcode: u16, body: &[u8]) -> String {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        emit_zone_message_chat(opcode, body, ds, ZONE, &Default::default(), &tx);
        loop {
            match rx.try_recv() {
                Ok(AgentEvent::ChatLine { line }) => return line.text,
                Ok(_) => {}
                Err(e) => panic!("no chat line: {e}"),
            }
        }
    }

    fn work(id: u16, num: [i32; 4], name: &str) -> Vec<u8> {
        let mut body = vec![0u8; decode::TalkNumWork::SIZE];
        for (i, n) in num.iter().enumerate() {
            body[4 + i * 4..8 + i * 4].copy_from_slice(&n.to_le_bytes());
        }
        let mes_num = id | decode::MESNUM_HIDE_NAME_FLAG;
        body[22..24].copy_from_slice(&mes_num.to_le_bytes());
        body[26..26 + name.len()].copy_from_slice(name.as_bytes());
        body
    }

    /// `values` are `(body offset, value)` pairs past the 0x027 header.
    fn work2(id: u16, values: &[(usize, i32)], name: &str) -> Vec<u8> {
        let mut body = vec![0u8; decode::TalkNumWork2::SIZE];
        let mes_num = id | decode::MESNUM_HIDE_NAME_FLAG;
        body[6..8].copy_from_slice(&mes_num.to_le_bytes());
        body[28..28 + name.len()].copy_from_slice(name.as_bytes());
        for &(at, value) in values {
            body[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        body
    }

    /// The reference chat read ends in a `1` that is not part of the line.
    fn reference_line(raw: &str) -> &str {
        raw.strip_suffix('1').unwrap_or(raw).trim()
    }

    fn id_nums(vector: &serde_json::Value) -> [i32; 4] {
        let mut num = [0; 4];
        for (slot, value) in vector.as_array().unwrap().iter().enumerate() {
            num[slot] = value.as_i64().unwrap() as i32;
        }
        num
    }

    #[test]
    fn every_surveyed_id_prints_the_reference_line_for_zero_and_filled_nums() {
        let Some(mut ds) = session() else { return };
        let survey: serde_json::Value = serde_json::from_str(BASE_SURVEY).unwrap();
        let mut wrong = Vec::new();
        for (set, num) in [
            ("param_zero", [0; 4]),
            ("params_11_22_33_44", [11, 22, 33, 44]),
        ] {
            let rows = survey["raw"][set].as_array().unwrap();
            assert_eq!(rows.len(), 66, "{set}");
            for row in rows {
                let id = row["id"].as_u64().unwrap() as u16;
                let want = reference_line(row["ref"].as_str().unwrap());
                let got = print(&mut ds, s2c::TALKNUMWORK, &work(id, num, ""));
                if got.trim() != want {
                    wrong.push(format!("{set} {id}: {got:?} != {want:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Abdhaljs Isle entry 7587 has a Selection code. The reference logs a
    /// 0x02A of it as the prompt and four option lines
    /// (docs/ak76-conflict-text-paired-observations-20261202.json S8b).
    #[test]
    fn a_menu_entry_zone_message_prints_its_prompt_and_four_options() {
        const ABDHALJS_ISLE: u16 = 44;
        const REPAIR_MENU: u16 = 7587;
        let Some(mut ds) = session() else { return };
        let (tx, mut rx) = crate::event_bus::EventSender::channel(4);
        emit_zone_message_chat(
            s2c::TALKNUMWORK,
            &work(REPAIR_MENU, [0; 4], ""),
            &mut ds,
            ABDHALJS_ISLE,
            &Default::default(),
            &tx,
        );
        let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
            panic!("no chat line");
        };
        let lines: Vec<&str> = line.text.lines().collect();
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(lines[0].ends_with('?'), "{lines:?}");
        assert!(lines.iter().all(|l| !l.is_empty() && !l.contains('{')));
    }

    #[test]
    fn a_nonzero_first_num_does_not_change_the_message() {
        let Some(mut ds) = session() else { return };
        for id in [7417, 7418, 7444, 7445, 7500] {
            let zero = ds.zone_chat_text(ZONE, id, &[0; 4]).expect("entry");
            for num in [[1, 0, 0, 0], [11, 22, 33, 44]] {
                let got = ds.zone_chat_text(ZONE, id, &num).expect("entry");
                assert_eq!(got, zero, "{id} {num:?}");
            }
        }
    }

    #[test]
    fn single_and_valid_parameter_slots_print_the_reference_lines() {
        let Some(mut ds) = session() else { return };
        let survey: serde_json::Value = serde_json::from_str(SLOT_SURVEY).unwrap();
        let vectors = &survey["stage2_valid_vectors"]["vectors"];
        let single = survey["stage1_single_slot"]["raw"].as_array().unwrap();
        let valid = survey["stage2_valid_vectors"]["raw"].as_array().unwrap();
        let mut wrong = Vec::new();
        let mut checked = 0;
        for row in single.iter().chain(valid) {
            let name = row["name"].as_str().unwrap();
            let (id, num) = if let Some(id) = name.strip_prefix("w122-v") {
                (id, id_nums(&vectors[id]))
            } else {
                let (id, slot) = name
                    .strip_prefix("w122-s")
                    .and_then(|rest| rest.split_once('-'))
                    .unwrap();
                let mut num = [0; 4];
                num[slot.parse::<usize>().unwrap()] = 1;
                (id, num)
            };
            let want = reference_line(row["ref"].as_str().unwrap());
            let got = print(
                &mut ds,
                s2c::TALKNUMWORK,
                &work(id.parse().unwrap(), num, ""),
            );
            checked += 1;
            if got.trim() != want {
                wrong.push(format!("{name} {num:?}: {got:?} != {want:?}"));
            }
        }
        assert!(checked > 0);
        assert!(wrong.is_empty(), "{checked} rows:\n{}", wrong.join("\n"));
    }

    #[test]
    fn score_slots_come_from_the_second_bank_and_the_pending_num_table() {
        let Some(mut ds) = session() else { return };
        let high_scorer = |side: &str, petras: i32| {
            format!("Contributing a total of {petras} Petras {side}, today's high scorer is Zed!")
        };
        let sandy = "to the San d'Orian forces";
        let cases = [
            (
                work2(7455, &[(92, 12), (96, 340)], ""),
                "You scored 12 Petras (340 Ballista points).".to_string(),
            ),
            (
                work2(7456, &[(92, 1)], ""),
                "You scored 1 Petra.".to_string(),
            ),
            (work2(7453, &[(104, 25)], "Zed"), high_scorer(sandy, 25)),
            (
                work2(7454, &[(104, 25)], "Zed"),
                high_scorer("for the Wyverns", 25),
            ),
            (
                work2(7455, &[(76, 99)], ""),
                "You scored 0 Petras (0 Ballista points).".to_string(),
            ),
            (work2(7453, &[(76, 99)], "Zed"), high_scorer(sandy, 0)),
        ];
        for (body, want) in cases {
            assert_eq!(print(&mut ds, s2c::TALKNUMWORK2, &body), want);
        }

        ds.apply_pending_num(&[0, 0, 0, 0, 12, 340, 0, 25]);
        assert_eq!(
            print(&mut ds, s2c::TALKNUMWORK, &work(7455, [0; 4], "")),
            "You scored 12 Petras (340 Ballista points)."
        );
        assert_eq!(
            print(&mut ds, s2c::TALKNUMWORK, &work(7453, [0; 4], "Zed")),
            high_scorer(sandy, 25)
        );
        ds.clear();
        assert_eq!(
            print(&mut ds, s2c::TALKNUMWORK, &work(7456, [0; 4], "")),
            "You scored 0 Petras."
        );
    }
}

#[test]
fn installed_gardening_lines_carry_the_moogle_as_speaker() {
    use crate::local_menu::MoogleLine;
    let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
        return;
    };
    let root = std::sync::Arc::new(ffxi_dat::DatRoot::open(dir).expect("install"));
    let mut sysmes = treasure::SysMesResolver::new(Some(root));
    let mut text = |entry| {
        sysmes
            .moogle_line(MoogleLine::Entry(entry))
            .expect("line")
            .0
            .text
    };
    for (entry, want) in [
        (61, "Choose a flowerpot, kupo."),
        (64, "There are seeds in this pot, kupo."),
        (66, "It's doing well, kupo.\u{266a}"),
        (71, "Kupo! This plant is ready to be picked, kupo!"),
        (74, "It's so dry and withered... I'm sorry, kupo..."),
        (84, "Use this crystal, kupo?"),
        (85, "Pick this, kupo?"),
        (86, "Make it into a dried flower, kupo?"),
        (139, "This plant has been dried, kupo."),
    ] {
        assert_eq!(text(entry), format!("Moogle : {want}"), "{entry}");
    }
}

#[test]
fn a_zone_line_draws_its_colour_five_run_highlighted() {
    use crate::state::ChatSpanKind;
    let msg = ZoneMessage {
        message_index: 7339,
        speaker: None,
        actor: None,
        nums: vec![3, 0, 0, 0],
        chat_mode: 146,
    };
    let line = zone_message_chat_line(
        &msg,
        &msg.nums,
        Some("{SetColor:5}Visitant Light Intensity{SetColor:1}\nPearlescent: {Num:0}".into()),
        ChatChannel::GameMessage {
            log_mode: Some(146),
        },
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    assert_eq!(line.text, "Visitant Light Intensity\nPearlescent: 3");
    let spans: Vec<_> = line
        .spans
        .iter()
        .map(|span| (span.text.as_str(), span.kind))
        .collect();
    assert_eq!(
        spans,
        [
            ("Visitant Light Intensity", ChatSpanKind::Highlight),
            ("\nPearlescent: 3", ChatSpanKind::Text)
        ]
    );
}

/// Zone 246 entry 9441 of game 30261102_0 sets the catalyst name in colour 2.
#[test]
fn a_zone_line_draws_its_colour_two_run_as_an_item() {
    use crate::state::ChatSpanKind;
    let msg = ZoneMessage {
        message_index: 9441,
        speaker: None,
        actor: None,
        nums: Vec::new(),
        chat_mode: 146,
    };
    let line = zone_message_chat_line(
        &msg,
        &msg.nums,
        Some("The {SetColor:2}MC-I-SR01{SetColor:1} will be used.".into()),
        ChatChannel::GameMessage {
            log_mode: Some(146),
        },
        &crate::event_dialog::DialogPlayer::named("Zeid"),
        &crate::event_dialog::ItemWording::default(),
    );
    let spans: Vec<_> = line
        .spans
        .iter()
        .map(|span| (span.text.as_str(), span.kind))
        .collect();
    assert_eq!(
        spans,
        [
            ("The ", ChatSpanKind::Text),
            ("MC-I-SR01", ChatSpanKind::Item),
            (" will be used.", ChatSpanKind::Text)
        ]
    );
}

#[test]
fn event_speech_draws_its_colour_two_and_three_runs_as_names() {
    use crate::state::ChatSpanKind;
    let run = |start, end, code| kuluu_snapshot::ChoiceColorRun { start, end, code };
    let spans = event_speech_spans(
        "a red b blue",
        &[],
        &crate::event_dialog::ItemWording::default(),
        &[run(2, 5, 2), run(8, 12, 3)],
    );
    let kinds: Vec<_> = spans.iter().map(|s| (s.text.as_str(), s.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("a ", ChatSpanKind::Text),
            ("red", ChatSpanKind::Item),
            (" b ", ChatSpanKind::Text),
            ("blue", ChatSpanKind::KeyItem),
        ]
    );
}

#[test]
fn zone_text_stays_behind_chat_and_ahead_of_battle_and_system_messages() {
    use ffxi_proto::map::s2c;
    assert!(super::zone_lines_print_before(s2c::MESSAGE));
    assert!(super::zone_lines_print_before(s2c::BATTLE_MESSAGE));
    assert!(super::zone_lines_print_before(s2c::BATTLE_MESSAGE2));
    assert!(super::zone_lines_print_before(s2c::EVENT));
    assert!(super::zone_lines_print_before(s2c::EVENTSTR));
    assert!(super::zone_lines_print_before(s2c::EVENTNUM));
    assert!(!super::zone_lines_print_before(s2c::CHAT));
}

#[test]
fn an_empty_zone_zero_event_start_prints_no_line() {
    let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
    let reason = crate::event_dialog::UndriveableReason::NoEventEntry;

    report_undriveable_event(&tx, 0, 0, None, reason);
    assert!(rx.try_recv().is_err());

    report_undriveable_event(&tx, 230, 0, None, reason);
    let Ok(AgentEvent::ChatLine { line }) = rx.try_recv() else {
        panic!("expected the skip marker line");
    };
    assert_eq!(line.channel, ChatChannel::Debug);
    assert!(
        line.text.contains(EVENT_AUTO_SKIPPED_MARKER),
        "{}",
        line.text
    );
    assert!(matches!(rx.try_recv(), Ok(AgentEvent::Error { .. })));
}

#[test]
fn party_request_removed_lines_read_as_the_reference() {
    use super::battle_text::party_request_removed_line;
    assert_eq!(
        party_request_removed_line(false).text,
        "The request has been deleted."
    );
    assert_eq!(
        party_request_removed_line(true).text,
        "All requests to join have been deleted."
    );
}

#[test]
fn position_update_heading_prefers_the_published_facing_of_this_zone() {
    use super::keepalive::position_heading;
    assert_eq!(position_heading(None, 231, 215), 215);
    assert_eq!(position_heading(Some((231, 251)), 231, 221), 251);
    assert_eq!(position_heading(Some((230, 188)), 231, 221), 221);
}

/// Party > Languages: the reference's c2s 0x0DB for French on and off
/// (docs/party-submenu-observations-implement-084c-w13-20261223.json), with the
/// config and filter words the 0x0B4 of that character carried.
#[test]
fn party_language_packets_equal_the_reference_bytes() {
    for (sync, mask, want) in [
        (
            0x00f0u16,
            0x0Au8,
            "db14f000000001000580000a0000000000001900000000000000000000000000000000000a000000",
        ),
        (
            0x0295,
            0x02,
            "db149502000001000580000a00000000000019000000000000000000000000000000000002000000",
        ),
    ] {
        let packet =
            codec::build_subpacket_party_languages(sync, 0x0A00_8005, [0, 0x0019_0000], mask);
        assert_eq!(hex(&packet), want);
    }
}

#[test]
fn a_monipulators_battle_lines_name_the_monster() {
    use ffxi_dat::client_profile::ITEM_BYTE_SHIFT;
    const SELF_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    // Species 0 of a monipulator item DAT: its item id, then its name at offset 8.
    let mut record = vec![0u8; 0x1400];
    record[..4].copy_from_slice(&0xF000u32.to_le_bytes());
    record[8..14].copy_from_slice(b"Rabbit");
    for byte in &mut record {
        *byte = byte.rotate_left(ITEM_BYTE_SHIFT);
    }
    let mut own = OwnMonster::with_tables(
        ffxi_dat::monipulator::MonipulatorTable::parse(record),
        vec![String::new(), "Abashed".to_string()],
    );
    let mut names = std::collections::HashMap::from([
        (SELF_ID, "Tester".to_string()),
        (OTHER_ID, "Friend".to_string()),
    ]);
    let before = names.clone();
    let mut line_names = |own: &mut OwnMonster| {
        own.with_line_names(SELF_ID, &mut names, |names| {
            (names[&SELF_ID].clone(), names[&OTHER_ID].clone())
        })
    };
    let named = |own: &str| (own.to_string(), "Friend".to_string());
    assert_eq!(line_names(&mut own), named("Tester"));
    own.note_status(0x8000, [0, 0]);
    assert_eq!(line_names(&mut own), named("Rabbit"));
    own.note_status(0x8000, [1, 0]);
    assert_eq!(line_names(&mut own), named("Abashed Rabbit"));
    own.note_status(0, [1, 0]);
    assert_eq!(line_names(&mut own), named("Tester"));
    assert_eq!(names, before);
}

/// The zone-in conditions of docs/charts/audio-event-and-zone-in-music.md, from a 0x00A body
/// and the last 0x061 main job to the requested songs and the snapshot.
#[test]
fn a_zone_in_applies_the_charted_music_overrides() {
    use crate::wire_translate::state_to_snapshot;
    use ffxi_proto::monstrosity::MONSTROSITY_JOB;

    const LOGIN_STATE: usize = 0x7C;
    const MYROOM_MAP_NUMBER: usize = 0xA6;
    const MUSIC_NUM: usize = 0x52;
    const SERVER_SONGS: [u16; 5] = [109, 110, 101, 103, 212];
    const MONSTER_SONGS: [u16; 5] = [109, 110, 70, 70, 212];
    let login = |login_state: u32, map_number: u16, form: u16, main_job: u8| {
        let mut body = login_fixture_body(FIXTURE_PLAYER_PINNED, FIXTURE_POSITION);
        body.resize(0xAC, 0);
        body[LOGIN_STATE..LOGIN_STATE + 4].copy_from_slice(&login_state.to_le_bytes());
        body[MYROOM_MAP_NUMBER..MYROOM_MAP_NUMBER + 2].copy_from_slice(&map_number.to_le_bytes());
        let form_at = decode::ServerLogin::SELF_LOGIN_FORM_OFFSET;
        body[form_at..form_at + 2].copy_from_slice(&form.to_le_bytes());
        for (index, song) in SERVER_SONGS.iter().enumerate() {
            let at = MUSIC_NUM + index * 2;
            body[at..at + 2].copy_from_slice(&song.to_le_bytes());
        }
        let (tx, mut rx) = crate::event_bus::EventSender::channel(64);
        let mut ctx = MapConnectionContext::for_test(tx, 0);
        ctx.main_job
            .store(main_job, std::sync::atomic::Ordering::Relaxed);
        handle_sub_packet(
            &framing::SubPacket {
                opcode: ffxi_proto::map::s2c::LOGIN,
                sequence: 0,
                data: &body,
            },
            &mut ctx,
            &Default::default(),
            &mut ChatReceiptScope::new(false),
        );
        let mut state = crate::state::SessionState::default();
        let mut songs = [0; 5];
        while let Ok(event) = rx.try_recv() {
            if let AgentEvent::MusicChanged { slot, track_id } = event {
                songs[usize::from(slot)] = track_id;
            }
            state.apply_event(&event);
        }
        (songs, state_to_snapshot(&state).mog_house_music)
    };
    let game = decode::ServerLoginMyroom::LOGIN_STATE_GAME;
    let room = decode::ServerLoginMyroom::LOGIN_STATE_MYROOM;
    let none = 0x01FF;
    let feretory = 0x02D9;

    assert_eq!(login(game, none, 0, 1), (SERVER_SONGS, false));
    assert_eq!(login(game, none, 31, 1), (MONSTER_SONGS, false));
    assert_eq!(
        login(game, none, 0, MONSTROSITY_JOB),
        (MONSTER_SONGS, false)
    );
    assert_eq!(login(room, feretory, 0, 1), (SERVER_SONGS, true));
    for state in [
        room,
        decode::ServerLoginMyroom::LOGIN_STATE_JOBEXIT,
        decode::ServerLoginMyroom::LOGIN_STATE_POLEXIT_MYROOM,
    ] {
        assert_eq!(login(state, 617, 0, 1), (SERVER_SONGS, true), "{state}");
        let own = decode::ServerLoginMyroom::MYROOM_OWN_MUSIC;
        assert_eq!(login(state, own, 0, 1), (SERVER_SONGS, false), "{state}");
    }
}

/// A weapon skill 0x028 whose targets carry the results named by their damage, each with a
/// knockback level and message 185.
fn battle2_skill_results(targets: &[(u32, &[u64])]) -> Vec<u8> {
    let mut w = BattleBitWriter::new(8);
    w.write(0xCAFEu64, 32);
    w.write(targets.len() as u64, 6);
    for (field, bits) in [(0, 4), (3, 4), (0, 32), (0, 32)] {
        w.write(field, bits);
    }
    for (target, values) in targets {
        w.write(u64::from(*target), 32);
        w.write(values.len() as u64, 4);
        for value in *values {
            for (field, bits) in [
                (0, 3),
                (0, 2),
                (0, 12),
                (0, 5),
                (0, 2),
                (1, 3),
                (*value, 17),
                (185, 10),
                (0, 31),
                (0, 1),
                (0, 1),
            ] {
                w.write(field, bits);
            }
        }
    }
    w.into_bytes()
}

#[test]
fn battle2_lines_and_knockbacks_take_the_first_result_of_each_of_several_targets() {
    let seen = |body: &[u8]| {
        let lines = decode_battle2_action(body, &Default::default(), &Default::default());
        let mut lines: Vec<_> = lines
            .iter()
            .filter_map(|line| line.result.map(|tag| (tag.target_id, tag.index)))
            .collect();
        // One result can compose more than one line.
        lines.dedup();
        let (_, hits) = super::decode_battle2_knockbacks(body).expect("knockbacks");
        let knocked: Vec<_> = hits.iter().map(|hit| hit.target_id).collect();
        (lines, knocked)
    };
    let several = battle2_skill_results(&[(1, &[141]), (2, &[142, 143])]);
    assert_eq!(seen(&several), (vec![(1, 0), (2, 1)], vec![1, 2]));
    let one = battle2_skill_results(&[(2, &[142, 143])]);
    assert_eq!(seen(&one), (vec![(2, 0), (2, 1)], vec![2, 2]));
}

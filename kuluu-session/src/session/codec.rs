use super::*;

// vendor/server/src/map/enums/packet_c2s.h GP_CLI_COMMAND_*
pub(crate) const ITEM_USE: u16 = 0x037;
pub(crate) const CHAT_NAME: u16 = 0x0B6;
pub(crate) const EQUIP_INSPECT: u16 = 0x0DD;
pub(crate) const CAMP: u16 = 0x0E8;
pub(crate) const SIT: u16 = 0x0EA;
pub(crate) const BUFFCANCEL: u16 = 0x0F1;
pub(crate) const GROUP_SOLICIT_REQ: u16 = 0x06E;
pub(crate) const GROUP_LEAVE: u16 = 0x06F;
pub(crate) const GROUP_BREAKUP: u16 = 0x070;
pub(crate) const GROUP_STRIKE: u16 = 0x071;
pub(crate) const GROUP_SOLICIT_RES: u16 = 0x074;
pub(crate) const GROUP_CHANGE2: u16 = 0x077;
/// vendor/server/src/map/enums/party_kind.h PartyKind::Party.
const PARTY_KIND_PARTY: u8 = 0;
/// PartyKind::Alliance in the same header.
pub(crate) const PARTY_KIND_ALLIANCE: u8 = 5;
/// The group kind byte of c2s 0x071 and 0x077 for linkshell No.1 (reference
/// capture, kuluu-next-mwmc.3.1.1).
const PARTY_KIND_LINKSHELL: u8 = 1;
/// GP_CLI_COMMAND_GROUP_CHANGE2_CHANGEKIND SetAllianceLeader.
const CHANGE_KIND_ALLIANCE_LEADER: u8 = 1;
/// GP_CLI_COMMAND_GROUP_CHANGE2_CHANGEKIND SetLevelSync and DisableLevelSync.
const CHANGE_KIND_LEVEL_SYNC_ON: u8 = 6;
const CHANGE_KIND_LEVEL_SYNC_OFF: u8 = 7;

// GP_CLI_COMMAND_GROUP_SOLICIT_REQ (0x06E): UniqueNo u32, ActIndex u16,
// Kind u8, padding u8. For an invitee present in the zone the reference sends
// the entity index, and the server resolves it there. For any other invitee it
// sends 0, and the server resolves the id across zones
// (0x06e_group_solicit_req.cpp;
// docs/config-list-paging-and-pcmd-paired-implement-084c-w534-20261225.json).
pub fn build_subpacket_group_invite(sync: u16, unique_no: u32, act_index: u16) -> Vec<u8> {
    let mut buf = build_subpacket_group_invite_kind(sync, unique_no, PARTY_KIND_PARTY);
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf
}

/// The same request with an explicit group kind (0 party, 5 alliance) and no
/// entity index.
pub fn build_subpacket_group_invite_kind(sync: u16, unique_no: u32, kind: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_SOLICIT_REQ, 3, sync));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[10] = kind;
    buf
}

// GP_CLI_COMMAND_GROUP_SOLICIT_RES (0x074): Res u8 (0 decline, 1 accept),
// padding u8[3].
pub fn build_subpacket_group_response(sync: u16, accept: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_SOLICIT_RES, 2, sync));
    buf[4] = u8::from(accept);
    buf
}

// GP_CLI_COMMAND_GROUP_LEAVE (0x06F) and GROUP_BREAKUP (0x070): Kind u8.
pub fn build_subpacket_group_leave(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_LEAVE, 2, sync));
    buf[4] = PARTY_KIND_PARTY;
    buf
}

pub fn build_subpacket_group_breakup(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_BREAKUP, 2, sync));
    buf[4] = PARTY_KIND_PARTY;
    buf
}

/// '/acmd leave': the party leave layout with the alliance kind (reference capture,
/// docs/level-sync-party-20261222.md).
pub fn build_subpacket_alliance_leave(sync: u16) -> Vec<u8> {
    let mut buf = build_subpacket_group_leave(sync);
    buf[4] = PARTY_KIND_ALLIANCE;
    buf
}

/// Party Leader > Alliance > Dissolve: the breakup layout with the alliance kind
/// (reference capture, docs/level-sync-party-20261222.md).
pub fn build_subpacket_alliance_breakup(sync: u16) -> Vec<u8> {
    let mut buf = build_subpacket_group_breakup(sync);
    buf[4] = PARTY_KIND_ALLIANCE;
    buf
}

/// A character name as the reference writes it into a party command: the
/// first letter upper case, the others lower case, cut to 15 bytes and
/// padded with NUL to 16 (reference capture, kuluu-next-1yjl.27).
fn party_command_name(name: &str) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (i, byte) in name.bytes().take(15).enumerate() {
        out[i] = if i == 0 {
            byte.to_ascii_uppercase()
        } else {
            byte.to_ascii_lowercase()
        };
    }
    out
}

/// The name `/pcmd add` asks the search server for, cased as the reference
/// cases a typed name.
pub(crate) fn party_search_name(name: &str) -> String {
    party_command_name(name)
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| char::from(*byte))
        .collect()
}

// GP_CLI_COMMAND_GROUP_STRIKE (0x071), `/pcmd kick <name>`: six zero bytes,
// Kind u8, padding u8, then the name. The reference sends it for any name,
// a party member or not (reference capture, kuluu-next-1yjl.27).
pub fn build_subpacket_group_kick(sync: u16, name: &str) -> Vec<u8> {
    build_subpacket_group_strike(sync, PARTY_KIND_PARTY, name)
}

/// Linkshell > Link List > Kick after Yes: the party kick layout with the
/// linkshell kind byte (reference capture, kuluu-next-mwmc.3.1.1).
pub fn build_subpacket_linkshell_kick(sync: u16, name: &str) -> Vec<u8> {
    build_subpacket_group_strike(sync, PARTY_KIND_LINKSHELL, name)
}

fn build_subpacket_group_strike(sync: u16, kind: u8, name: &str) -> Vec<u8> {
    let mut buf = vec![0u8; 28];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_STRIKE, 7, sync));
    buf[10] = kind;
    buf[12..28].copy_from_slice(&party_command_name(name));
    buf
}

// GP_CLI_COMMAND_GROUP_CHANGE2 (0x077), `/pcmd leader <name>`: the name,
// then four zero bytes. The reference sends it for any name (reference
// capture, kuluu-next-1yjl.27).
pub fn build_subpacket_group_leader(sync: u16, name: &str) -> Vec<u8> {
    let mut buf = vec![0u8; 24];
    buf[0..4].copy_from_slice(&build_subpacket_header(GROUP_CHANGE2, 6, sync));
    buf[4..20].copy_from_slice(&party_command_name(name));
    buf
}

/// '/acmd kick <name>': the party kick layout with the alliance kind.
pub fn build_subpacket_alliance_kick(sync: u16, name: &str) -> Vec<u8> {
    build_subpacket_group_strike(sync, PARTY_KIND_ALLIANCE, name)
}

/// '/acmd leader <name>': the party leader layout with the alliance kind and
/// the SetAllianceLeader change kind.
pub fn build_subpacket_alliance_leader(sync: u16, name: &str) -> Vec<u8> {
    let mut buf = build_subpacket_group_leader(sync, name);
    buf[20] = PARTY_KIND_ALLIANCE;
    buf[21] = CHANGE_KIND_ALLIANCE_LEADER;
    buf
}

/// Party > Level Sync after Yes, and 'Lvl. Sync Off' after Yes: the leader
/// layout with the change kind at byte 21 (vendor/server/src/map/packets/c2s/
/// 0x077_group_change2.h; bytes from a reference capture).
pub fn build_subpacket_group_level_sync(sync: u16, name: &str, on: bool) -> Vec<u8> {
    let mut buf = build_subpacket_group_leader(sync, name);
    buf[21] = if on {
        CHANGE_KIND_LEVEL_SYNC_ON
    } else {
        CHANGE_KIND_LEVEL_SYNC_OFF
    };
    buf
}

/// Linkshell > Link List > To Sack or To Pearl: the name, the linkshell kind
/// byte, the new rank byte, then two zero bytes (reference capture,
/// kuluu-next-mwmc.3.1.1).
pub fn build_subpacket_linkshell_rank(
    sync: u16,
    name: &str,
    rank: crate::state::LinkshellMemberRank,
) -> Vec<u8> {
    let mut buf = build_subpacket_group_leader(sync, name);
    buf[20] = PARTY_KIND_LINKSHELL;
    buf[21] = rank as u8;
    buf
}

// GP_CLI_COMMAND_BUFFCANCEL, vendor/server/src/map/packets/c2s/0x0f1_buffcancel.h:
// BuffNo u16 (the status icon id), padding u16. The server runs
// DelStatusEffectsByIcon(BuffNo) and blocks the packet only while InEvent
// (0x0f1_buffcancel.cpp); it does NOT re-check cancelability, so the caller
// gates on ffxi_vocab::status_effects::is_cancelable.
pub fn build_subpacket_buffcancel(sync: u16, buff_no: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(BUFFCANCEL, 2, sync));
    buf[4..6].copy_from_slice(&buff_no.to_le_bytes());
    buf
}

pub fn build_subpacket_shop_buy(sync: u16, qty: u32, shop_no: u16, shop_index: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 16];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SHOP_BUY,
        4,
        sync,
    ));
    buf[4..8].copy_from_slice(&qty.to_le_bytes());
    buf[8..10].copy_from_slice(&shop_no.to_le_bytes());
    buf[10..12].copy_from_slice(&(shop_index as u16).to_le_bytes());
    buf[12] = 0;
    buf
}

// GP_CLI_COMMAND_GUILD_BUY, vendor/server/src/map/packets/c2s/0x0aa_guild_buy.h:
// ItemNo u16, PropertyItemIndex u8 (the server requires 0), ItemNum u8 (1 to 99).
pub fn build_subpacket_guild_buy(sync: u16, item_no: u16, qty: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::GUILD_BUY,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&item_no.to_le_bytes());
    buf[7] = qty;
    buf
}

// GP_CLI_COMMAND_GUILD_SELL, vendor/server/src/map/packets/c2s/0x0ac_guild_sell.h:
// ItemNo u16, PropertyItemIndex u8 (the LOC_INVENTORY slot), ItemNum u8. The reference
// sent item 858, slot 42 and count 1 for one wolf hide.
pub fn build_subpacket_guild_sell(sync: u16, item_no: u16, slot: u8, qty: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::GUILD_SELL,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&item_no.to_le_bytes());
    buf[6] = slot;
    buf[7] = qty;
    buf
}

// GP_CLI_COMMAND_GUILD_BUYLIST and GP_CLI_COMMAND_GUILD_SELLLIST,
// vendor/server/src/map/packets/c2s/0x0ab_guild_buylist.h and 0x0ad_guild_selllist.h:
// header-only requests for the stock list of the open guild shop.
pub fn build_subpacket_guild_list_req(sync: u16, sell: bool) -> Vec<u8> {
    let id = if sell {
        ffxi_proto::map::c2s::GUILD_SELLLIST
    } else {
        ffxi_proto::map::c2s::GUILD_BUYLIST
    };
    build_subpacket_header(id, 1, sync).to_vec()
}

// GP_CLI_COMMAND_SHOP_SELL_REQ, vendor/server/src/map/packets/c2s/0x084_shop_sell_req.h:
// ItemNum u32, ItemNo u16, ItemIndex u8, padding u8. The server appraises the item in
// that LOC_INVENTORY slot, clamps ItemNum to the held quantity, parks it in the shop
// trade container, and answers with s2c 0x03D SHOP_SELL (0x084_shop_sell_req.cpp).
pub fn build_subpacket_shop_sell_req(sync: u16, qty: u32, item_no: u16, item_index: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SHOP_SELL_REQ,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&qty.to_le_bytes());
    buf[8..10].copy_from_slice(&item_no.to_le_bytes());
    buf[10] = item_index;
    buf
}

// GP_CLI_COMMAND_SHOP_SELL_SET, vendor/server/src/map/packets/c2s/0x085_shop_sell_set.h:
// SellFlag u16, padding u16. The server validator rejects the packet unless SellFlag
// equals 1 and a SHOP_SELL_REQ preceded it (0x085_shop_sell_set.cpp validate).
pub fn build_subpacket_shop_sell_set(sync: u16) -> Vec<u8> {
    const SELL_FLAG_CONFIRM: u16 = 1;
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SHOP_SELL_SET,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&SELL_FLAG_CONFIRM.to_le_bytes());
    buf
}

/// `Err` for what vendor/server/src/map/packets/c2s/0x01a_action.cpp
/// GP_CLI_COMMAND_ACTION::validate refuses under BlockedState::InEvent.
pub fn build_subpacket_action(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    kind: &crate::state::ActionKind,
    in_event: bool,
) -> Result<Vec<u8>, &'static str> {
    if in_event && kind.blocked_in_event() {
        return Err("busy with an event");
    }
    let mut buf = vec![0u8; 28];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ACTION,
        7,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf[10..12].copy_from_slice(&kind.action_id().to_le_bytes());
    let mut action_buf = [0u8; 16];
    kind.fill_action_buf(&mut action_buf);
    buf[12..28].copy_from_slice(&action_buf);
    Ok(buf)
}

// c2s 0x036 GP_CLI_COMMAND_ITEM_TRANSFER: UniqueNo u32 @4, ItemNumTbl u32[10] @8,
// PropertyItemIndexTbl u8[10] @48, ActIndex u16 @58, ItemNum u8 @60, pad @61..64
// (vendor/server/src/map/packets/c2s/0x036_item_transfer.h). The validator accepts
// 1..=9 entries; gil travels as inventory index 0 with the amount as its count.
pub fn build_subpacket_item_transfer(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    offer: &[(u8, u32)],
) -> Result<Vec<u8>, &'static str> {
    const MAX_ENTRIES: usize = 9;
    if offer.is_empty() || offer.len() > MAX_ENTRIES {
        return Err("trade offer must hold 1 to 9 entries");
    }
    let mut buf = vec![0u8; 64];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ITEM_TRANSFER,
        16,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    for (i, &(inv_slot, count)) in offer.iter().enumerate() {
        buf[8 + i * 4..12 + i * 4].copy_from_slice(&count.to_le_bytes());
        buf[48 + i] = inv_slot;
    }
    buf[58..60].copy_from_slice(&act_index.to_le_bytes());
    buf[60] = offer.len() as u8;
    Ok(buf)
}

// c2s 0x032 GP_CLI_COMMAND_TRADE_REQ: UniqueNo u32 @4, ActIndex u16 @8, pad
// @10..12 (LSB packets/c2s/0x032_trade_req.h).
pub(crate) fn build_subpacket_trade_req(sync: u16, unique_no: u32, act_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRADE_REQ,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf
}

// c2s 0x033 GP_CLI_COMMAND_TRADE_RES: Kind u32 @4, TradeCounter u16 @8, pad
// @10..12 (LSB packets/c2s/0x033_trade_res.h; LSB ignores TradeCounter).
pub(crate) fn build_subpacket_trade_res(sync: u16, kind: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRADE_RES,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&kind.to_le_bytes());
    buf
}

// c2s 0x034 GP_CLI_COMMAND_TRADE_LIST: ItemNum u32 @4, ItemNo u16 @8,
// ItemIndex u8 @10, TradeIndex u8 @11 (LSB packets/c2s/0x034_trade_list.h).
pub(crate) fn build_subpacket_trade_list(
    sync: u16,
    trade_index: u8,
    inv_index: u8,
    item_no: u16,
    count: u32,
) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRADE_LIST,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&count.to_le_bytes());
    buf[8..10].copy_from_slice(&item_no.to_le_bytes());
    buf[10] = inv_index;
    buf[11] = trade_index;
    buf
}

pub const C2S_ACTION_LOG_TARGET: &str = "c2s_action";

/// Call only after the transport reports the datagram written, so the line is
/// evidence the packet left the client, not merely that it was built.
pub fn log_action_sent(unique_no: u32, act_index: u16, kind: &crate::state::ActionKind) {
    tracing::debug!(
        target: C2S_ACTION_LOG_TARGET,
        opcode = ffxi_proto::map::c2s::ACTION,
        action_id = kind.action_id(),
        kind = ?kind,
        unique_no,
        act_index,
        "sent 0x01A ACTION"
    );
}

// c2s 0x05D GP_CLI_COMMAND_MOTION: UniqueNo u32 @4, ActIndex u16 @8, Number u8
// @10 (emote id), Mode u8 @11, Param u16 @12, pad u16 @14
// (vendor/server/src/map/packets/c2s/0x05d_motion.h GP_CLI_COMMAND_MOTION). Note the c2s Mode
// byte precedes Param, unlike the s2c 0x05A layout.
pub fn build_subpacket_motion(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    number: u8,
    mode: u8,
    param: u16,
) -> Vec<u8> {
    let mut buf = vec![0u8; 16];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MOTION,
        4,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf[10] = number;
    buf[11] = mode;
    buf[12..14].copy_from_slice(&param.to_le_bytes());
    buf
}

// c2s 0x119 GP_CLI_COMMAND_EMOTE_LIST — header only
// (vendor/server/src/map/packets/c2s/0x119_emote_list.h declares no payload).
pub fn build_subpacket_emote_list_req(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::EMOTE_LIST, 1, sync).to_vec()
}

/// c2s 0x112 battlefield request, kind 0: the header and four zero bytes. The
/// reference sends it in the zone-in burst and LSB answers nothing.
pub(crate) fn build_subpacket_battlefield_req(sync: u16) -> Vec<u8> {
    let mut buf = build_subpacket_header(ffxi_proto::map::c2s::BATTLEFIELD_REQ, 2, sync).to_vec();
    buf.resize(8, 0);
    buf
}

/// c2s 0x114 map marker mask request: the header alone.
pub fn build_subpacket_map_markers_req(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::MAP_MARKERS, 1, sync).to_vec()
}

/// c2s 0x11D jump request: the header, the character's id and entity index, and
/// two zero bytes.
pub(crate) fn build_subpacket_jump(sync: u16, id: u32, act_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(ffxi_proto::map::c2s::JUMP, 3, sync));
    buf[4..8].copy_from_slice(&id.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf
}

/// c2s 0x113 chair request: the header, the mode word and the chair number.
pub(crate) fn build_subpacket_sitchair(sync: u16, mode: u32, chair: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SITCHAIR,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&mode.to_le_bytes());
    buf[8..12].copy_from_slice(&chair.to_le_bytes());
    buf
}

/// c2s 0x0A2 dice request: the header and one zero word.
pub fn build_subpacket_dice(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(ffxi_proto::map::c2s::DICE, 2, sync));
    buf
}

// c2s 0x0F4 GP_CLI_COMMAND_TRACKING_LIST: uint32 SendFlg (must be 1). Requests
// the wide-scan list; the server frames the reply with 0x0F6 ListStart/ListEnd.
// vendor/server/src/map/packets/c2s/0x0f4_tracking_list.h.
pub fn build_subpacket_tracking_list(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRACKING_LIST,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&ffxi_proto::map::tracking::SEND_FLG_REQUEST.to_le_bytes());
    buf
}

// c2s 0x0F5 GP_CLI_COMMAND_TRACKING_START: uint32 ActIndex. Begins tracking one
// entity; the server then streams 0x0F5 position updates.
// vendor/server/src/map/packets/c2s/0x0f5_tracking_start.h.
pub fn build_subpacket_tracking_start(sync: u16, act_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRACKING_START,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&u32::from(act_index).to_le_bytes());
    buf
}

// c2s 0x0F6 GP_CLI_COMMAND_TRACKING_END: uint32 padding (Dammy). Stops tracking.
// vendor/server/src/map/packets/c2s/0x0f6_tracking_end.h.
pub fn build_subpacket_tracking_end(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::TRACKING_END,
        2,
        sync,
    ));
    buf
}

/// c2s 0x110 GP_CLI_COMMAND_FISHING_2 — the mini-game request the client streams while
/// fishing (check-hook, end-game, release, timeout). `mode`/`para`/`para2` follow the
/// LSB validator: vendor/server/src/map/packets/c2s/0x110_fishing_2.{h,cpp}.
pub fn build_subpacket_fishing(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    mode: crate::state::FishingMode,
    para: i32,
    para2: i32,
) -> Vec<u8> {
    let mut buf = vec![0u8; 20];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::FISHING_2,
        5,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..12].copy_from_slice(&para.to_le_bytes());
    buf[12..14].copy_from_slice(&act_index.to_le_bytes());
    buf[14] = mode as u8;
    buf[16..20].copy_from_slice(&para2.to_le_bytes());
    buf
}

pub fn build_subpacket_equip_inspect(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    kind: u8,
) -> Vec<u8> {
    let mut buf = vec![0u8; 16];
    buf[0..4].copy_from_slice(&build_subpacket_header(EQUIP_INSPECT, 4, sync));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());

    buf[8..12].copy_from_slice(&(act_index as u32).to_le_bytes());
    buf[12] = kind;

    buf
}

// GP_CLI_COMMAND_BAZAAR_LIST, vendor/server/src/map/packets/c2s/0x105_bazaar_list.h:
// UniqueNo u32, ActIndex u16, padding u16. The server rejects it while we still
// hold a BazaarID, so leave the previous bazaar first (0x105_bazaar_list.cpp validate).
pub fn build_subpacket_bazaar_list(sync: u16, unique_no: u32, act_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::BAZAAR_LIST,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf
}

// GP_CLI_COMMAND_BAZAAR_BUY, vendor/server/src/map/packets/c2s/0x106_bazaar_buy.h:
// BazaarItemIndex u8, padding u8[3], BuyNum u32. `index` is the seller-side
// LOC_INVENTORY slot from the s2c 0x105 row.
pub fn build_subpacket_bazaar_buy(sync: u16, index: u8, quantity: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::BAZAAR_BUY,
        3,
        sync,
    ));
    buf[4] = index;
    buf[8..12].copy_from_slice(&quantity.to_le_bytes());
    buf
}

// GP_CLI_COMMAND_BAZAAR_CLOSE, vendor/server/src/map/packets/c2s/0x10b_bazaar_close.h:
// AllListClearFlg u32, which the server requires to be 0.
pub fn build_subpacket_bazaar_close(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::BAZAAR_CLOSE,
        2,
        sync,
    ));
    buf
}

// GP_CLI_COMMAND_BAZAAR_ITEMSET, vendor/server/src/map/packets/c2s/0x10a_bazaar_itemset.h:
// ItemIndex u8 (LOC_INVENTORY slot), padding u8[3], Price u32.
pub fn build_subpacket_bazaar_itemset(sync: u16, index: u8, price: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::BAZAAR_ITEMSET,
        3,
        sync,
    ));
    buf[4] = index;
    buf[8..12].copy_from_slice(&price.to_le_bytes());
    buf
}

// GP_CLI_COMMAND_BAZAAR_OPEN, vendor/server/src/map/packets/c2s/0x109_bazaar_open.h:
// header only.
pub fn build_subpacket_bazaar_open(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::BAZAAR_OPEN, 1, sync).to_vec()
}

/// Bytes of the comment field in c2s 0x0DE.
pub const BAZAAR_MESSAGE_FIELD_LEN: usize = 123;

// GP_CLI_COMMAND_INSPECT_MESSAGE, vendor/server/src/map/packets/c2s/0x0de_inspect_message.h:
// sInspectMessage u8[123], padding u8. Bytes past the message stay zero.
pub fn build_subpacket_bazaar_message(sync: u16, message: &[u8]) -> Vec<u8> {
    let mut buf = vec![0u8; 128];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::INSPECT_MESSAGE,
        32,
        sync,
    ));
    let len = message.len().min(BAZAAR_MESSAGE_FIELD_LEN);
    buf[4..4 + len].copy_from_slice(&message[..len]);
    buf
}

// GP_CLI_COMMAND_BAZAAR_EXIT, vendor/server/src/map/packets/c2s/0x104_bazaar_exit.h:
// header only. Clears our BazaarID server-side and notifies the seller.
pub fn build_subpacket_bazaar_exit(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 4];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::BAZAAR_EXIT,
        1,
        sync,
    ));
    buf
}

// GP_CLI_COMMAND_REQSUBMAPNUM, vendor/server/src/map/packets/c2s/
// 0x0eb_reqsubmapnum.h: header only. The event VM's 0xA6 case 0 sends it to
// fetch the event's sub-map number; the server answers with s2c 0x10E when
// the char is npc-locked and with nothing otherwise
// (0x0eb_reqsubmapnum.cpp process).
pub fn build_subpacket_reqsubmapnum(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::REQSUBMAPNUM, 1, sync).to_vec()
}

/// c2s 0x058 GP_CLI_COMMAND_RECIPE (vendor/server/src/map/packets/c2s/
/// 0x058_recipe.h): 20 bytes, eight u16 fields from +0x04 in wire order.
/// Event opcode 0x8C sends it; the server answers with s2c 0x031.
pub fn build_subpacket_recipe(sync: u16, request: &ffxi_event::RecipeRequest) -> Vec<u8> {
    let mut buf = build_subpacket_header(ffxi_proto::map::c2s::RECIPE, 5, sync).to_vec();
    for field in [
        request.skill,
        request.level,
        request.param0,
        request.mode,
        request.param1,
        request.param2,
        request.param3,
        request.param4,
    ] {
        buf.extend_from_slice(&field.to_le_bytes());
    }
    buf
}

/// c2s 0x01B GP_CLI_COMMAND_FRIENDPASS (vendor/server/src/map/enums/
/// packet_c2s.h): 28 bytes. Event opcodes 0x87/0x88 write only the u16 mode at
/// +0x04; the server answers with s2c 0x059.
pub fn build_subpacket_world_pass(sync: u16, request: &ffxi_event::WorldPassRequest) -> Vec<u8> {
    let mut buf = build_subpacket_header(ffxi_proto::map::c2s::FRIENDPASS, 7, sync).to_vec();
    buf.resize(28, 0);
    buf[4..6].copy_from_slice(&request.mode.to_le_bytes());
    buf
}

pub fn build_subpacket_chocobo_race_req(sync: u16, param: i32, kind: u32) -> Vec<u8> {
    let mut buf = build_subpacket_header(ffxi_proto::map::c2s::CHOCOBO_RACE_REQ, 3, sync).to_vec();
    buf.extend_from_slice(&param.to_le_bytes());
    buf.extend_from_slice(&kind.to_le_bytes());
    buf
}

pub fn build_subpacket_reqlogout(sync: u16, mode: u16, kind: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::REQ_LOGOUT,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&mode.to_le_bytes());
    buf[6..8].copy_from_slice(&kind.to_le_bytes());
    buf
}

/// c2s 0x0DC as the reference sent it: a flag word, eight zero bytes, then 1
/// to raise the flags or 2 to lower them (docs/social-status-observations.json).
pub fn build_subpacket_config_flags(sync: u16, flags: u32, raise: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 20];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CONFIG_FLAGS,
        5,
        sync,
    ));
    buf[4..8].copy_from_slice(&flags.to_le_bytes());
    let operation: u32 = if raise { 1 } else { 2 };
    buf[16..20].copy_from_slice(&operation.to_le_bytes());
    buf
}

/// Encodes the whole player option state for a kind-zero 0x0DB request.
pub fn build_subpacket_chat_filters(sync: u16, config: u32, low: u32, high: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 40];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CHAT_FILTERS,
        10,
        sync,
    ));
    buf[8..12].copy_from_slice(&config.to_le_bytes());
    buf[12..16].copy_from_slice(&low.to_le_bytes());
    buf[16..20].copy_from_slice(&high.to_le_bytes());
    buf
}

/// c2s 0x0DB kind 1, Party > Languages: the config words as the other kinds
/// carry them, with the language mask as the parameter
/// (vendor/server/src/map/packets/c2s/0x0db_config_language.h, matched against
/// the captured reference bytes).
pub fn build_subpacket_party_languages(
    sync: u16,
    config: u32,
    words: [u32; 2],
    mask: u8,
) -> Vec<u8> {
    let mut buf = build_subpacket_chat_filters(sync, config, words[0], words[1]);
    buf[CONFIG_LANGUAGE_KIND_OFFSET] = CONFIG_LANGUAGE_KIND_PARTY;
    buf[CONFIG_LANGUAGE_PARAM_OFFSET..].copy_from_slice(&u32::from(mask).to_le_bytes());
    buf
}

const CONFIG_LANGUAGE_KIND_OFFSET: usize = 6;
const CONFIG_LANGUAGE_KIND_PARTY: u8 = 1;
const CONFIG_LANGUAGE_PARAM_OFFSET: usize = 36;

/// Characters in one line of the search comment.
pub const SEARCH_COMMENT_LINE_LEN: usize = 40;
/// Text bytes in the search comment packet, before its zero byte.
const SEARCH_COMMENT_TEXT_LEN: usize = 123;

/// c2s 0x0E0 as the reference sent it for `/seacomup`
/// (docs/social-status-observations.json). The three lines start at 0, 40 and
/// 80 of a space-padded text; an empty comment is all zero bytes. The tail
/// holds the [`crate::search_record`] time and byte, the account's expansion
/// word from the lobby's 0x05 and the installed mask of the 0x26
/// (docs/lock-bundle-2xn8-paired-observations-survey-2xn8-w44-20261204.json).
pub fn build_subpacket_search_comment(
    sync: u16,
    lines: &[String; 3],
    login: crate::lobby_client::LoginMasks,
    record: crate::search_record::SearchRecord,
) -> Vec<u8> {
    build_subpacket_search_comment_for(
        sync,
        lines,
        login,
        record,
        ffxi_proto::map::search_comment::Origin::Slash,
    )
    .expect("the slash origin has a wire form")
}

/// c2s 0x0E0 for a typed origin. The Search > Edit Comment flow with EXP Party
/// and Seek Party sends 0x11 at 148 in the recorded reference packet. Other
/// genre and subtype origins have no observed wire form yet.
pub fn build_subpacket_search_comment_for(
    sync: u16,
    lines: &[String; 3],
    login: crate::lobby_client::LoginMasks,
    record: crate::search_record::SearchRecord,
    origin: ffxi_proto::map::search_comment::Origin,
) -> Option<Vec<u8>> {
    use ffxi_proto::map::search_comment::{Genre, Origin, Subtype};
    let kind = match origin {
        Origin::Slash => 0x73_u32,
        Origin::Menu {
            genre: Genre::ExpParty,
            subtype: Subtype::SeekParty,
        } => 0x11_u32,
        Origin::Menu { .. } => return None,
    };
    let mut buf = vec![0u8; 152];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SEARCH_COMMENT,
        38,
        sync,
    ));
    if lines.iter().any(|line| !line.is_empty()) {
        let text = &mut buf[4..4 + SEARCH_COMMENT_TEXT_LEN];
        text.fill(b' ');
        for (index, line) in lines.iter().enumerate() {
            let start = index * SEARCH_COMMENT_LINE_LEN;
            let bytes = ffxi_proto::text::encode_within(line, SEARCH_COMMENT_LINE_LEN).0;
            text[start..start + bytes.len()].copy_from_slice(&bytes);
        }
    }
    buf[132..136].copy_from_slice(&record.time.to_le_bytes());
    buf[136..139].copy_from_slice(b"WIN");
    buf[139] = record.byte;
    buf[140..144].copy_from_slice(&login.server.excode_server.to_le_bytes());
    buf[144..148].copy_from_slice(&login.installed.to_le_bytes());
    buf[148..152].copy_from_slice(&kind.to_le_bytes());
    Some(buf)
}

/// c2s 0x11B as the reference sent it at login and every zone entry: the
/// stored flag in the first byte and zeros after it
/// (docs/observation-readings-reference-implement-084c-w468-20261225.json).
pub fn build_subpacket_job_mastery_zone_entry(sync: u16, shown: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::JOB_MASTERY_DISPLAY,
        2,
        sync,
    ));
    buf[4] = u8::from(shown);
    buf
}

/// c2s 0x11B as the reference sent it for `/jobmasterdisp`: `01 00 01 00` to
/// show the stars and four zero bytes to hide them
/// (docs/option-command-observations.json). The role of the third byte is
/// unobserved; both forms are copied whole.
pub fn build_subpacket_job_mastery_display(sync: u16, shown: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::JOB_MASTERY_DISPLAY,
        2,
        sync,
    ));
    if shown {
        buf[4] = 1;
        buf[6] = 1;
    }
    buf
}

pub fn build_subpacket_camp(sync: u16, mode: HealMode) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(CAMP, 2, sync));
    buf[4..8].copy_from_slice(&mode.as_u32().to_le_bytes());
    buf
}

/// c2s 0x0EA: sit on the ground. The mode word has the same values as the
/// rest request: 0 toggles, 1 sits, 2 stands.
pub fn build_subpacket_sit(sync: u16, mode: HealMode) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(SIT, 2, sync));
    buf[4..8].copy_from_slice(&mode.as_u32().to_le_bytes());
    buf
}

/// c2s 0x02C: the request word, then as much of the name as fits.
pub fn build_subpacket_item_search(sync: u16, name: &str) -> Vec<u8> {
    use ffxi_proto::map::{
        c2s::ITEM_SEARCH,
        item_search::{NAME_LEN, REQUEST_WORD},
    };
    let mut buf = vec![0u8; 8 + NAME_LEN];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ITEM_SEARCH,
        ((8 + NAME_LEN) / 4) as u16,
        sync,
    ));
    buf[4..8].copy_from_slice(&REQUEST_WORD.to_le_bytes());
    let bytes = name.as_bytes();
    let len = bytes.len().min(NAME_LEN - 1);
    buf[8..8 + len].copy_from_slice(&bytes[..len]);
    buf
}

/// c2s 0x0CB: open or close the player's Mog House to visitors.
pub fn build_subpacket_house_open(sync: u16, open: bool) -> Vec<u8> {
    use ffxi_proto::map::{c2s::MYROOM_OPEN, myroom_open};
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(MYROOM_OPEN, 2, sync));
    buf[4] = if open {
        myroom_open::OPEN
    } else {
        myroom_open::CLOSE
    };
    buf
}

/// c2s 0x0CB: remodel the second floor to `style`.
pub fn build_subpacket_house_remodel(sync: u16, style: u16) -> Vec<u8> {
    use ffxi_proto::map::{c2s::MYROOM_OPEN, myroom_remodel};
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(MYROOM_OPEN, 2, sync));
    buf[4] = myroom_remodel::KIND;
    buf[5] = myroom_remodel::PARAM1;
    buf[6..8].copy_from_slice(&style.to_le_bytes());
    buf
}

/// c2s 0x0FA as the reference sent it on leaving the Layout view with no
/// furnishing moved: a zero body.
pub fn build_subpacket_layout_end(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 16];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MYROOM_LAYOUT,
        4,
        sync,
    ));
    buf
}

/// c2s 0x0FA for a Layout placement of the furnishing in `container` `slot`
/// at the cell (docs/mog-layout-reference-observations-20261216.json). The
/// height byte is 0 on the floor and the surface's level on a surface
/// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json). The
/// server takes the floor byte as the floor the furnishing stands on.
pub fn build_subpacket_layout_place(
    sync: u16,
    edit: crate::furnishing::LayoutPlacement,
) -> Vec<u8> {
    let mut buf = build_subpacket_layout_end(sync);
    buf[4..6].copy_from_slice(&edit.item.to_le_bytes());
    buf[6] = edit.slot;
    buf[7] = edit.container;
    buf[8] = edit.floor;
    buf[9] = edit.column as u8;
    buf[10] = edit.level as u8;
    buf[11] = edit.row as u8;
    buf[12] = edit.rotation as u8;
    buf
}

/// c2s 0x0FB: Layout Remove of the placed furnishing in `container` `slot`.
pub fn build_subpacket_layout_remove(sync: u16, item: u16, slot: u8, container: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MYROOM_REMOVE,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&item.to_le_bytes());
    buf[6] = slot;
    buf[7] = container;
    buf
}

/// c2s 0x03B: dresses or undresses the mannequin in `container` `slot`. A
/// mannequin is dressed only with items in Storage
/// (vendor/server/src/map/packets/c2s/0x03b_subcontainer.cpp).
pub fn build_subpacket_mannequin_dress(
    sync: u16,
    dress: crate::furnishing::MannequinDress,
) -> Vec<u8> {
    let mut buf = vec![0u8; 32];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SUBCONTAINER,
        8,
        sync,
    ));
    buf[4..8].copy_from_slice(&(dress.kind as u32).to_le_bytes());
    buf[8..12].copy_from_slice(&u32::from(dress.container).to_le_bytes());
    buf[12] = dress.slot;
    buf[13] = dress.equip_slot;
    buf[16..20].copy_from_slice(&u32::from(ffxi_proto::map::container::LOC_STORAGE).to_le_bytes());
    buf[20] = dress.storage_slot;
    buf
}

/// c2s 0x0FC, 0x0FD, 0x0FE or 0x0FF for a Gardening request, laid out as the
/// reference sent them
/// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
/// Harvest and Dry were not captured: their layouts come from static reading
/// of the pinned FFXiMain senders (functions 0x100f0fb0 and 0x100f1010).
/// Sow and Feed share the 0x0FC sender. It ends with two container bytes, both
/// 1 in every observed sow; this sends the pot's first. The byte after the
/// 0x0FE container is 0 for Harvest and 1 for Empty Pot.
pub fn build_subpacket_gardening(
    sync: u16,
    request: crate::local_menu::GardeningRequest,
) -> Vec<u8> {
    use crate::local_menu::GardeningRequest;
    use ffxi_proto::map::c2s::{
        MYROOM_PLANT_DRY, MYROOM_PLANT_EMPTY, MYROOM_PLANT_EXAMINE, MYROOM_PLANT_SOW,
    };
    let (opcode, pot, len) = match request {
        GardeningRequest::Examine(pot) => (MYROOM_PLANT_EXAMINE, pot, 8),
        GardeningRequest::Add { pot, .. } => (MYROOM_PLANT_SOW, pot, 12),
        GardeningRequest::Harvest(pot) | GardeningRequest::Empty(pot) => {
            (MYROOM_PLANT_EMPTY, pot, 12)
        }
        GardeningRequest::Dry(pot) => (MYROOM_PLANT_DRY, pot, 8),
    };
    let mut buf = vec![0u8; len];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, (len / 4) as u16, sync));
    buf[4..6].copy_from_slice(&pot.item.to_le_bytes());
    match request {
        GardeningRequest::Add { item, .. } => {
            buf[6..8].copy_from_slice(&item.item.to_le_bytes());
            buf[8] = pot.slot;
            buf[9] = item.slot;
            buf[10] = pot.container;
            buf[11] = item.container;
        }
        GardeningRequest::Examine(_)
        | GardeningRequest::Harvest(_)
        | GardeningRequest::Empty(_)
        | GardeningRequest::Dry(_) => {
            buf[6] = pot.slot;
            buf[7] = pot.container;
        }
    }
    if matches!(request, GardeningRequest::Empty(_)) {
        buf[8] = 1;
    }
    buf
}

/// c2s 0x053. `/lockstyle` sends a mode with no items; a set request sends
/// one entry per equip slot, main to feet, and zeros for the rest. The
/// byte after the mode is 1 for a set sent from the equipment set menu and 0
/// for a typed request (docs/macro-style-lock-and-active-set-save-paired-implement-084c-w231-20261224.json).
pub fn build_subpacket_style_lock(
    sync: u16,
    mode: u8,
    from_menu: bool,
    items: &[crate::state::StyleLockItem],
) -> Vec<u8> {
    use ffxi_proto::map::{
        c2s::LOCK_STYLE,
        style_lock::{BODY_LEN, ENTRY_LEN},
    };
    let mut buf = vec![0u8; 4 + BODY_LEN];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        LOCK_STYLE,
        ((4 + BODY_LEN) / 4) as u16,
        sync,
    ));
    buf[4] = items.len() as u8;
    buf[5] = mode;
    buf[6] = u8::from(from_menu);
    let (entries, _) = buf[8..].as_chunks_mut::<ENTRY_LEN>();
    for (kind, (item, entry)) in items.iter().zip(entries).enumerate() {
        entry[0] = item.index;
        entry[1] = kind as u8;
        entry[2] = item.container;
        entry[4..6].copy_from_slice(&item.item_no.to_le_bytes());
    }
    buf
}

pub fn build_subpacket_item_use(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    category: u8,
    slot: u8,
) -> Vec<u8> {
    let mut buf = vec![0u8; 20];
    buf[0..4].copy_from_slice(&build_subpacket_header(ITEM_USE, 5, sync));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());

    buf[12..14].copy_from_slice(&act_index.to_le_bytes());
    buf[14] = slot;

    buf[16..20].copy_from_slice(&(category as u32).to_le_bytes());
    buf
}

pub fn build_subpacket_equip_set(
    sync: u16,
    container_index: u8,
    equip_slot: u8,
    container: u8,
) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::EQUIP_SET,
        2,
        sync,
    ));
    buf[4] = container_index;
    buf[5] = equip_slot;
    buf[6] = container;

    buf
}

/// Query stats after applying the gear action in the same ordered datagram.
pub(crate) fn build_equip_and_status_request(
    sync: u16,
    container_index: u8,
    equip_slot: u8,
    container: u8,
) -> (Vec<u8>, u16) {
    let mut payload = build_subpacket_equip_set(sync, container_index, equip_slot, container);
    payload.extend(build_subpacket_clistatus(sync.wrapping_add(1)));
    (payload, sync.wrapping_add(2))
}

/// GP_CLI_COMMAND_ITEM_STACK, vendor/server/src/map/packets/c2s/0x03a_item_stack.h:
/// `uint32_t Category` (container id) after the 4-byte subpacket header, so 8 bytes
/// total (size_words = 2). The server consolidates same-id partial stacks.
/// `Err` for what 0x03a_item_stack.cpp GP_CLI_COMMAND_ITEM_STACK::validate
/// refuses: blockedBy InEvent, and a Category
/// PacketValidator::isValidContainer rejects.
pub fn build_subpacket_item_stack(
    sync: u16,
    container: u8,
    in_event: bool,
) -> Result<Vec<u8>, &'static str> {
    if in_event {
        return Err("busy with an event");
    }
    if !ffxi_proto::map::container::is_valid(container) {
        return Err("not a valid container");
    }
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ITEM_STACK,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&(container as u32).to_le_bytes());

    Ok(buf)
}

// GP_CLI_COMMAND_TROPHY_ENTRY / GP_CLI_COMMAND_TROPHY_ABSENCE,
// vendor/server/src/map/packets/c2s/0x041_trophy_entry.h and
// 0x042_trophy_absence.h: TrophyItemIndex after the header, 8 bytes total
// (size_words = 2). The server rolls the lot value itself and ignores repeat
// lots/passes on a slot the player already acted on
// (0x041_trophy_entry.cpp / 0x042_trophy_absence.cpp process).
//
// The original lot request also carries the chosen main-bag slot in the byte
// after the pool index (docs/feature-census-treasure.json). A pass leaves it zero.
pub fn build_subpacket_trophy_lot(sync: u16, slot: u8, inventory_slot: u8) -> Vec<u8> {
    let mut buf = build_subpacket_trophy(ffxi_proto::map::c2s::TROPHY_ENTRY, sync, slot);
    buf[5] = inventory_slot;
    buf
}

/// GP_CLI_COMMAND_FRAGMENTS (c2s 0x04B) request for the server message from
/// `offset`. The field layout mirrors the reply
/// (vendor/server/src/map/packets/s2c/0x04d_fragments_servmes.h): Command 1
/// starts the message and 2 continues it, value1 1 selects the server message,
/// value2 is the language. The values the original client writes are not
/// observed; the server reads value1, value2, timestamp and offset.
pub fn build_subpacket_server_message_request(sync: u16, timestamp: i32, offset: i32) -> Vec<u8> {
    const SERVER_MESSAGE: u8 = 1;
    const LANGUAGE_ENGLISH: u8 = 2;
    let mut buf = vec![0u8; 24];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::FRAGMENTS,
        6,
        sync,
    ));
    buf[4] = if offset == 0 { 1 } else { 2 };
    buf[6] = SERVER_MESSAGE;
    buf[7] = LANGUAGE_ENGLISH;
    buf[8..12].copy_from_slice(&timestamp.to_le_bytes());
    buf[16..20].copy_from_slice(&offset.to_le_bytes());
    buf
}

/// GP_CLI_COMMAND_FRAGMENTS (c2s 0x04B) Fish Ranking request: 24 bytes with
/// the command at +4, result 0 at +5, selector at +6, argument at +7, then the
/// echoed timestamp, size total, offset and chunk size. Event opcode 0xB3
/// sends it; the server answers with s2c 0x04D kind 2 fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FishRankingPacket {
    pub command: u8,
    pub selector: u8,
    pub argument: u8,
    pub timestamp: i32,
    pub size_total: i32,
    pub offset: i32,
    pub data_size: i32,
}

pub fn build_subpacket_fish_ranking_request(sync: u16, packet: FishRankingPacket) -> Vec<u8> {
    let mut buf = vec![0u8; 24];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::FRAGMENTS,
        6,
        sync,
    ));
    buf[4] = packet.command;
    buf[5] = 0;
    buf[6] = packet.selector;
    buf[7] = packet.argument;
    buf[8..12].copy_from_slice(&packet.timestamp.to_le_bytes());
    buf[12..16].copy_from_slice(&packet.size_total.to_le_bytes());
    buf[16..20].copy_from_slice(&packet.offset.to_le_bytes());
    buf[20..24].copy_from_slice(&packet.data_size.to_le_bytes());
    buf
}

pub fn build_subpacket_trophy_pass(sync: u16, slot: u8) -> Vec<u8> {
    build_subpacket_trophy(ffxi_proto::map::c2s::TROPHY_ABSENCE, sync, slot)
}

fn build_subpacket_trophy(opcode: u16, sync: u16, slot: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, 2, sync));
    buf[4] = slot;
    buf
}

pub fn build_subpacket_item_move(
    sync: u16,
    quantity: u32,
    from_container: u8,
    to_container: u8,
    from_slot: u8,
    to_slot: Option<u8>,
) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ITEM_MOVE,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&quantity.to_le_bytes());
    buf[8] = from_container;
    buf[9] = to_container;
    buf[10] = from_slot;
    buf[11] = to_slot.unwrap_or(ITEM_MOVE_AUTO_SLOT);
    buf
}

// GP_CLI_COMMAND_ITEM_DUMP, vendor/server/src/map/packets/c2s/0x028_item_dump.h:
// ItemNum u32 @4, Category u8 @8, ItemIndex u8 @9; 12 bytes because
// packet_system.cpp packetSizeRange rounds sizeof up to four.
pub fn build_subpacket_item_dump(sync: u16, quantity: u32, container: u8, index: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ITEM_DUMP,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&quantity.to_le_bytes());
    buf[8] = container;
    buf[9] = index;
    buf
}

// GP_CLI_COMMAND_PBX, vendor/server/src/map/packets/c2s/0x04d_pbx.h: Command u8
// @4, BoxNo i8 @5, PostWorkNo i8 @6, ItemWorkNo i8 @7, ItemStacks i32 @8,
// Result/ResParam1-3 i8 @12-15 (the validator requires all four zero c2s),
// TargetName[16] @16 — 32 bytes (size_words = 8). Per-command field defaults
// mirror the LSB PacketValidator (0x04d_pbx.cpp validate): unused numeric
// fields are -1; Recv's ItemWorkNo must be 1; Set/Send/Cancel are pinned to the
// Outgoing box, Recv/Accept/Reject to Incoming, Query/Confirm/*Open/Close to
// BoxNo None.
pub fn build_subpacket_pbx(sync: u16, op: &crate::state::DeliveryBoxOp) -> Vec<u8> {
    use crate::state::DeliveryBoxOp as Op;
    use ffxi_proto::map::pbx::{boxno, command};
    type Fields<'a> = (u8, i8, i8, i8, i32, Option<&'a str>);
    let (cmd, box_no, post_work_no, item_work_no, item_stacks, name): Fields = match op {
        Op::Work { box_no } => (command::WORK, box_no.wire(), -1, -1, -1, None),
        Op::Set {
            slot,
            inventory_slot,
            quantity,
            recipient,
        } => (
            command::SET,
            boxno::OUTGOING,
            *slot as i8,
            *inventory_slot as i8,
            *quantity as i32,
            Some(recipient),
        ),
        Op::Send { slot } => (command::SEND, boxno::OUTGOING, *slot as i8, -1, -1, None),
        Op::Cancel { slot } => (command::CANCEL, boxno::OUTGOING, *slot as i8, -1, -1, None),
        Op::Check { box_no } => (command::CHECK, box_no.wire(), -1, -1, -1, None),
        Op::Recv { slot } => (command::RECV, boxno::INCOMING, *slot as i8, 1, -1, None),
        Op::Confirm => (command::CONFIRM, boxno::NONE, -1, -1, -1, None),
        Op::Accept { slot } => (command::ACCEPT, boxno::INCOMING, *slot as i8, -1, -1, None),
        Op::Reject { slot } => (command::REJECT, boxno::INCOMING, *slot as i8, -1, -1, None),
        Op::Get { box_no, slot } => (command::GET, box_no.wire(), *slot as i8, -1, -1, None),
        Op::Clear { box_no, slot } => (command::CLEAR, box_no.wire(), *slot as i8, -1, -1, None),
        Op::Query { recipient } => (command::QUERY, boxno::NONE, -1, -1, -1, Some(recipient)),
        Op::DeliOpen => (command::DELI_OPEN, boxno::NONE, -1, -1, -1, None),
        Op::PostOpen => (command::POST_OPEN, boxno::NONE, -1, -1, -1, None),
        Op::PostClose { .. } => (command::POST_CLOSE, boxno::NONE, -1, -1, -1, None),
    };
    let mut buf = vec![0u8; 32];
    buf[0..4].copy_from_slice(&build_subpacket_header(ffxi_proto::map::c2s::PBX, 8, sync));
    buf[4] = cmd;
    buf[5] = box_no as u8;
    buf[6] = post_work_no as u8;
    buf[7] = item_work_no as u8;
    buf[8..12].copy_from_slice(&item_stacks.to_le_bytes());
    if let Some(name) = name {
        let bytes = name.as_bytes();
        let n = bytes.len().min(15); // NUL terminator stays inside TargetName[16]
        buf[16..16 + n].copy_from_slice(&bytes[..n]);
    }
    buf
}

// GP_CLI_COMMAND_AUC (vendor/server/src/map/packets/c2s/0x04e_auc.h). The
// GP_AUC_PARAM union is 12 bytes, so sizeof = 60 — LSB's PacketSize gate —
// with the 40-byte Parcel left zeroed c2s (GP_CLI_COMMAND_AUC::validate
// requires Result/ResultStatus zero).
const AUC_SUBPACKET_LEN: usize = 60;
const AUC_COMMAND_OFFSET: usize = 4;
const AUC_WORK_INDEX_OFFSET: usize = 5;
const AUC_PARAM_PRICE_OFFSET: usize = 8;
const AUC_PARAM_WORD0_OFFSET: usize = 12;
const AUC_PARAM_WORD1_OFFSET: usize = 14;
const AUC_PARAM_STACKS_OFFSET: usize = 16;

fn build_subpacket_auc(sync: u16, command: decode::AuctionCommand, work_index: i8) -> Vec<u8> {
    let mut buf = vec![0u8; AUC_SUBPACKET_LEN];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::AUC,
        (AUC_SUBPACKET_LEN / 4) as u16,
        sync,
    ));
    buf[AUC_COMMAND_OFFSET] = command as u8;
    buf[AUC_WORK_INDEX_OFFSET] = work_index as u8;
    buf
}

fn write_auc_param(buf: &mut [u8], price: u32, word0: u16, word1: u16, stacks: u32) {
    buf[AUC_PARAM_PRICE_OFFSET..AUC_PARAM_PRICE_OFFSET + 4].copy_from_slice(&price.to_le_bytes());
    buf[AUC_PARAM_WORD0_OFFSET..AUC_PARAM_WORD0_OFFSET + 2].copy_from_slice(&word0.to_le_bytes());
    buf[AUC_PARAM_WORD1_OFFSET..AUC_PARAM_WORD1_OFFSET + 2].copy_from_slice(&word1.to_le_bytes());
    buf[AUC_PARAM_STACKS_OFFSET..AUC_PARAM_STACKS_OFFSET + 4]
        .copy_from_slice(&stacks.to_le_bytes());
}

/// AH open handshake (GP_CLI_COMMAND_AUC::validate pins AucWorkIndex to -1).
pub fn build_subpacket_auc_work_check(sync: u16) -> Vec<u8> {
    build_subpacket_auc(
        sync,
        decode::AuctionCommand::WorkCheck,
        decode::AUCTION_WORK_INDEX_NONE,
    )
}

/// Sales Status window open (auctionutils::OpenListOfSales).
pub fn build_subpacket_auc_info(sync: u16) -> Vec<u8> {
    build_subpacket_auc(
        sync,
        decode::AuctionCommand::Info,
        decode::AUCTION_WORK_INDEX_NONE,
    )
}

/// Fee quote before the sale confirm (GP_AUC_PARAM_ASKCOMMIT;
/// `item_work_index` is the LOC_INVENTORY slot).
pub fn build_subpacket_auc_ask_commit(
    sync: u16,
    commission: u32,
    item_work_index: u16,
    item_no: u16,
    stacks: u32,
) -> Vec<u8> {
    let mut buf = build_subpacket_auc(
        sync,
        decode::AuctionCommand::AskCommit,
        decode::AUCTION_WORK_INDEX_NONE,
    );
    write_auc_param(&mut buf, commission, item_work_index, item_no, stacks);
    buf
}

/// Sale confirm into slot `work_index` (0..=6); GP_AUC_PARAM_LOT.
pub fn build_subpacket_auc_lot_in(
    sync: u16,
    limit_price: u32,
    item_work_index: u16,
    stacks: u32,
    work_index: i8,
) -> Vec<u8> {
    let mut buf = build_subpacket_auc(sync, decode::AuctionCommand::LotIn, work_index);
    write_auc_param(&mut buf, limit_price, item_work_index, 0, stacks);
    buf
}

/// Bid against slot `work_index`; GP_AUC_PARAM_BID.
pub fn build_subpacket_auc_bid(
    sync: u16,
    bid_price: u32,
    item_no: u16,
    stacks: u32,
    work_index: i8,
) -> Vec<u8> {
    let mut buf = build_subpacket_auc(sync, decode::AuctionCommand::Bid, work_index);
    write_auc_param(&mut buf, bid_price, item_no, 0, stacks);
    buf
}

pub fn build_subpacket_auc_lot_cancel(sync: u16, work_index: i8) -> Vec<u8> {
    build_subpacket_auc(sync, decode::AuctionCommand::LotCancel, work_index)
}

pub fn build_subpacket_auc_lot_check(sync: u16, work_index: i8) -> Vec<u8> {
    build_subpacket_auc(sync, decode::AuctionCommand::LotCheck, work_index)
}

// c2s 0x100 GP_CLI_COMMAND_MYROOM_JOB: MainJobIndex u8 @4, SupportJobIndex u8 @5,
// u16 pad; 0 = keep the current job
// (vendor/server/src/map/packets/c2s/0x100_myroom_job.h GP_CLI_COMMAND_MYROOM_JOB).
pub fn build_subpacket_myroom_job(sync: u16, main_job: Option<u8>, sub_job: Option<u8>) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MYROOM_JOB,
        2,
        sync,
    ));
    buf[4] = main_job.unwrap_or(0);
    buf[5] = sub_job.unwrap_or(0);
    buf
}

// c2s 0x0F2 GP_CLI_COMMAND_SUBMAPCHANGE: State u16 @4, SubMapNumber u16 @6
// (vendor/server/src/map/packets/c2s/0x0f2_submapchange.h). Sent on every
// sub-area latch change so `PChar->loc.boundary` — and the next relog's
// restored interior — stay in sync (0x0f2_submapchange.cpp process).
pub(crate) fn build_subpacket_submapchange(sync: u16, state: u16, sub_map_number: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SUBMAPCHANGE,
        2,
        sync,
    ));
    buf[4..6].copy_from_slice(&state.to_le_bytes());
    buf[6..8].copy_from_slice(&sub_map_number.to_le_bytes());
    buf
}

pub(crate) fn build_subpacket_header(opcode: u16, size_words: u16, sync: u16) -> [u8; 4] {
    let id_and_size = framing::subpacket_header_word(opcode, size_words);
    let mut h = [0u8; 4];
    h[0..2].copy_from_slice(&id_and_size.to_le_bytes());
    h[2..4].copy_from_slice(&sync.to_le_bytes());
    h
}

/// c2s 0x102 for the automaton set: 4-byte header plus the 160-byte edit body (41 words).
pub fn build_subpacket_automaton_edit(
    sync: u16,
    edit: &ffxi_proto::automaton::SetEditRequest,
) -> Vec<u8> {
    build_subpacket_set_edit(sync, edit.body())
}

/// c2s 0x102 for the Blue Magic set.
pub fn build_subpacket_slot_edit(
    sync: u16,
    edit: &ffxi_proto::self_blue_magic::SlotEditRequest,
) -> Vec<u8> {
    build_subpacket_set_edit(sync, edit.body())
}

/// c2s 0x102 for a Monstrosity customization.
pub fn build_subpacket_monstrosity_edit(
    sync: u16,
    edit: &ffxi_proto::monstrosity::MonstrosityEditRequest,
) -> Vec<u8> {
    build_subpacket_set_edit(sync, edit.body())
}

fn build_subpacket_set_edit(sync: u16, body: &[u8; 160]) -> Vec<u8> {
    let mut buf = vec![0u8; 4 + body.len()];
    let size_words = (buf.len() / 4) as u16;
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::self_blue_magic::SLOT_EDIT_OPCODE,
        size_words,
        sync,
    ));
    buf[4..].copy_from_slice(body);
    buf
}

pub(crate) fn build_subpacket_gameok(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::GAMEOK,
        3,
        sync,
    ));
    buf
}

// c2s 0x061 GP_CLI_COMMAND_CLISTATUS: unknown00 u8 @4 (validated 0..=1), padded
// to a word. The server answers with SendLocalPlayerPackets — GROUP_ATTR for
// self, CLISTATUS, ... (vendor/server/src/map/packets/c2s/0x061_clistatus.cpp).
// Wire size is header(4) + body(4) = 8 bytes per the C++ struct
// (0x061_clistatus.h: unknown00 u8, padding00 u8, padding01 u16), so
// size_words must be 2 — declaring 1 makes LSB reject the packet at
// validation before dispatch.
pub(crate) fn build_subpacket_clistatus(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CLISTATUS,
        2,
        sync,
    ));
    buf
}

/// Material slots of c2s 0x096.
pub(crate) const COMBINE_SLOTS: usize = 8;

/// HashNo of c2s 0x096, over the materials in wire order. Read statically from
/// the reference request builder and equal to the two requests
/// in docs/synthesis-order-impl-syn-w25-20261205.json. The two crystal id
/// runs are folded onto the eight elemental ids before the product.
fn combine_hash(crystal: u16, materials: &[(u16, u8)]) -> u8 {
    let crystal = match crystal {
        0x196A..=0x1971 => crystal - 0x96A,
        0x108E..=0x1095 => crystal - 0x8E,
        _ => crystal,
    };
    let first = materials.first().map_or(0, |&(item_no, _)| item_no);
    let product = (materials.len() as u64 + 5) * (u64::from(first) + 7) * (u64::from(crystal) + 3);
    (product % 127) as u8
}

// GP_CLI_COMMAND_COMBINE_ASK (docs/synthesis-observations.md "Wire formats"):
// HashNo u8, padding u8, Crystal u16, CrystalIdx u8, Items u8,
// ItemNo u16[8], TableNo u8[8], padding u16. Materials past eight are dropped.
pub(crate) fn build_subpacket_combine_ask(
    sync: u16,
    crystal: u16,
    crystal_index: u8,
    materials: &[(u16, u8)],
) -> Vec<u8> {
    let mut buf = vec![0u8; 36];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::COMBINE_ASK,
        9,
        sync,
    ));
    buf[6..8].copy_from_slice(&crystal.to_le_bytes());
    buf[8] = crystal_index;
    let materials = &materials[..materials.len().min(COMBINE_SLOTS)];
    buf[4] = combine_hash(crystal, materials);
    buf[9] = materials.len() as u8;
    for (slot, &(item_no, index)) in materials.iter().enumerate() {
        buf[0x0A + 2 * slot..0x0C + 2 * slot].copy_from_slice(&item_no.to_le_bytes());
        buf[0x1A + slot] = index;
    }
    buf
}

pub(crate) fn build_subpacket_conquest(sync: u16) -> [u8; 4] {
    build_subpacket_header(ffxi_proto::map::c2s::CONQUEST, 1, sync)
}

/// c2s 0x10D, 8 bytes: the header, then the objective id as a u32. The layout
/// is one packet captured from the pinned reference after a full hold; the
/// word after the header is the objective id, not the log slot
/// (docs/vanabout-detail-hold-paired-observations-20261206-7bb2-p2.json).
pub fn build_subpacket_remove_objective(sync: u16, id: u16) -> [u8; 8] {
    let mut buf = [0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::REMOVE_OBJECTIVE,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&u32::from(id).to_le_bytes());
    buf
}

/// c2s 0x10C (undertake) and 0x10E (claim), 8 bytes each: the header, then the
/// objective id as a u32. Same layout as 0x10D, from the pinned reference
/// (docs/roe-data-sources-20261215.md section 2; 0x10E bytes
/// `0e052d032b040000` in the paired survey observation).
pub fn build_subpacket_roe_request(opcode: u16, sync: u16, id: u16) -> [u8; 8] {
    let mut buf = [0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, 2, sync));
    buf[4..8].copy_from_slice(&u32::from(id).to_le_bytes());
    buf
}

/// Linkshell slot 1 or 2 as the linkshell packets carry it.
fn linkshell_slot_number(second: bool) -> u8 {
    if second {
        2
    } else {
        1
    }
}

/// c2s 0x0C4, 28 bytes. Body: colour u16, inventory index, container, flag, three zero bytes,
/// a 15-byte name field and a last byte. Observed on the reference client (pin 4cb22de,
/// game 30261102_0; kuluu-next-mwmc.3).
fn build_subpacket_linkshell_item(
    sync: u16,
    colour: u16,
    index: u8,
    flag: u8,
    name: &[u8],
    last: u8,
) -> Vec<u8> {
    let mut buf = vec![0u8; 28];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINKSHELL_ITEM,
        7,
        sync,
    ));
    buf[4..6].copy_from_slice(&colour.to_le_bytes());
    buf[6] = index;
    buf[8] = flag;
    buf[12..12 + name.len()].copy_from_slice(name);
    buf[27] = last;
    buf
}

/// Names the unnamed shell at `index`. `rgb` holds three levels from 0 to 15.
pub(crate) fn build_subpacket_linkshell_name(
    sync: u16,
    index: u8,
    name: &[u8; 15],
    rgb: [u8; 3],
) -> Vec<u8> {
    let [r, g, b] = rgb.map(|level| u16::from(level & 15));
    build_subpacket_linkshell_item(sync, 0xF000 | r | g << 4 | b << 8, index, 1, name, 1)
}

/// Equips (`equip`) or removes the linkshell item at `index` for slot No.1 or No.2.
/// The reference client sends the text "dummy" in the name field, then bytes that vary
/// with nothing the trial changed. Kuluu sends zeros after the text.
pub(crate) fn build_subpacket_linkshell_equip(
    sync: u16,
    index: u8,
    second: bool,
    equip: bool,
) -> Vec<u8> {
    build_subpacket_linkshell_item(
        sync,
        0xF000,
        index,
        equip.into(),
        b"dummy",
        linkshell_slot_number(second),
    )
}

/// c2s 0x0E1, 144 bytes. The reference client sends it after each equip request.
/// Body byte 1 is 0x40 for slot No.2 and byte 3 is the inventory index; the rest is zero.
pub(crate) fn build_subpacket_linkshell_slot_request(
    sync: u16,
    index: u8,
    second: bool,
) -> Vec<u8> {
    let mut buf = vec![0u8; 144];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINKSHELL_SLOT_REQUEST,
        36,
        sync,
    ));
    buf[5] = if second { 0x40 } else { 0 };
    buf[7] = index;
    buf
}

/// c2s 0x0E2, 144 bytes: stores the message of the shell equipped as No.1.
/// Body byte 0 is 0x40, byte 3 is the inventory index of the shell, and the
/// text starts at body byte 12 (reference capture, pin 4cb22de, game
/// 30261102_0; slot No.2 is unobserved).
pub(crate) fn build_subpacket_linkshell_set_message(sync: u16, index: u8, text: &str) -> Vec<u8> {
    let mut buf = vec![0u8; 144];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINKSHELL_SET_MESSAGE,
        36,
        sync,
    ));
    buf[4] = 0x40;
    buf[7] = index;
    let bytes = ffxi_proto::text::encode_within(text, CHAT_TEXT_MAX_BYTES).0;
    buf[16..16 + bytes.len()].copy_from_slice(&bytes);
    buf
}

/// The packets one linkshell command sends, in order, with sync values from `sync` upward.
/// A name the encoder rejects sends nothing.
pub(crate) fn linkshell_requests(command: &crate::state::AgentCommand, sync: u16) -> Vec<Vec<u8>> {
    use crate::state::AgentCommand;
    match command {
        AgentCommand::LinkshellName { index, name, rgb } => {
            match ffxi_proto::self_chat::encode_linkshell_item_name(name) {
                Some(field) => vec![build_subpacket_linkshell_name(sync, *index, &field, *rgb)],
                None => {
                    tracing::warn!(name, "linkshell name rejected");
                    Vec::new()
                }
            }
        }
        AgentCommand::LinkshellEquip { index, second } => {
            vec![build_subpacket_linkshell_equip(sync, *index, *second, true)]
        }
        AgentCommand::LinkshellUnequip { index, second } => {
            vec![build_subpacket_linkshell_equip(
                sync, *index, *second, false,
            )]
        }
        AgentCommand::LinkshellCreatePearl { second } => {
            vec![build_subpacket_linkshell_create_pearl(sync, *second)]
        }
        AgentCommand::Translate { term, from } => {
            vec![build_subpacket_translate(sync, term, *from)]
        }
        AgentCommand::LinkshellMessage { index, second } => {
            vec![build_subpacket_linkshell_slot_request(
                sync, *index, *second,
            )]
        }
        AgentCommand::LinkshellSetMessage { index, text } => {
            vec![build_subpacket_linkshell_set_message(sync, *index, text)]
        }
        AgentCommand::LinkshellSetRank { name, rank } => {
            vec![build_subpacket_linkshell_rank(sync, name, *rank)]
        }
        AgentCommand::LinkshellKick { name } => vec![build_subpacket_linkshell_kick(sync, name)],
        _ => Vec::new(),
    }
}

/// c2s 0x02B, 72 bytes: the language bytes and the 64-byte term.
pub(crate) fn build_subpacket_translate(
    sync: u16,
    term: &str,
    from: ffxi_proto::translate::TermLanguage,
) -> Vec<u8> {
    let mut buf = vec![0u8; 4];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::translate::C2S_REQUEST,
        18,
        sync,
    ));
    buf.extend_from_slice(&ffxi_proto::translate::encode_request_body(term, from));
    buf
}

/// c2s 0x0C3, 8 bytes. Body byte 1 is the slot number of the equipped shell.
pub(crate) fn build_subpacket_linkshell_create_pearl(sync: u16, second: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINKSHELL_CREATE_PEARL,
        2,
        sync,
    ));
    buf[5] = linkshell_slot_number(second);
    buf
}

// c2s 0x10F / 0x115 GP_CLI_COMMAND_CURRENCIES_1 / _2: header only
// (vendor/server/src/map/packets/c2s/0x10f_currencies_1.h, 0x115_currencies_2.h).
pub(crate) fn build_subpacket_currencies(sync: u16, page: u8) -> Vec<u8> {
    let opcode = if page == 2 {
        ffxi_proto::map::c2s::CURRENCIES_2
    } else {
        ffxi_proto::map::c2s::CURRENCIES_1
    };
    let mut buf = vec![0u8; 4];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, 1, sync));
    buf
}

/// c2s 0x118: the Unity chat setting as body u32, 1 Active and 0 Inactive.
pub(crate) fn build_subpacket_unity_chat_setting(sync: u16, active: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::UNITY_CHAT_SETTING,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&u32::from(active).to_le_bytes());
    buf
}

/// c2s 0x03D: one Blacklist add or delete.
pub(crate) fn build_subpacket_blacklist_edit(
    sync: u16,
    account_id: u32,
    name: &str,
    op: ffxi_proto::blacklist::BlacklistOp,
) -> Vec<u8> {
    let mut buf = vec![0u8; 28];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::blacklist::C2S_EDIT,
        7,
        sync,
    ));
    buf[4..28].copy_from_slice(&ffxi_proto::blacklist::encode_edit_body(
        account_id, name, op,
    ));
    buf
}

/// c2s 0x0C1: spend alter ego points on one category.
pub(crate) fn build_subpacket_alter_ego_spend(sync: u16, category: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ALTER_EGO_SPEND,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&ffxi_proto::alter_ego::spend_body(category));
    buf
}

/// c2s 0x0C2: ask for the alter ego point table. Header only.
pub(crate) fn build_subpacket_alter_ego_points_request(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::ALTER_EGO_POINTS_REQUEST, 1, sync).to_vec()
}

/// c2s 0x0C5: register one type's Celestite slot list.
pub(crate) fn build_subpacket_celestite_register(sync: u16, kind: u8, slots: [u8; 10]) -> Vec<u8> {
    let mut buf = vec![0u8; 16];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CELESTITE_REGISTER,
        4,
        sync,
    ));
    buf[4..16].copy_from_slice(&ffxi_proto::trust_ascension::register_body(kind, slots));
    buf
}

/// c2s 0x0C6: ask for the Celestite table. Header only.
pub(crate) fn build_subpacket_celestite_request(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::CELESTITE_REQUEST, 1, sync).to_vec()
}

/// c2s 0x0BE: one merit Raise or Lower, sent after the second Yes.
pub(crate) fn build_subpacket_merit_spend(sync: u16, merit_id: u16, raise: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MERIT_SPEND,
        3,
        sync,
    ));
    buf[4..12].copy_from_slice(&ffxi_proto::progression::merit_spend_body(merit_id, raise));
    buf
}

/// c2s 0x0C0: asks for the job point levels. Header only.
pub(crate) fn build_subpacket_job_points_request(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::JOB_POINTS_REQUEST, 1, sync).to_vec()
}

/// c2s 0x0BF: one job point category raise.
pub(crate) fn build_subpacket_job_point_spend(sync: u16, id: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::JOB_POINT_SPEND,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&ffxi_proto::progression::job_point_spend_body(id));
    buf
}

/// c2s 0x0BE: the Mode Switch rows, EXP or Limit Points.
pub(crate) fn build_subpacket_merit_mode(sync: u16, limit: bool) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MERIT_SPEND,
        3,
        sync,
    ));
    buf[4..12].copy_from_slice(&ffxi_proto::progression::merit_mode_body(limit));
    buf
}

/// c2s 0x11C: Cancel Request of the Link character menu. Body u32 target
/// character id, then the observed tail 00 00 01 00.
pub(crate) fn build_subpacket_link_request_cancel(sync: u16, target_id: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINK_REQUEST_CANCEL,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&target_id.to_le_bytes());
    buf[10] = 1;
    buf
}

/// c2s 0x11C for `/partyrequestcmd add`: the leader's character id, their
/// entity index, then kind 0 (docs/party-request-packets-20261220.json).
pub(crate) fn build_subpacket_party_request(
    sync: u16,
    target_id: u32,
    target_index: u16,
) -> Vec<u8> {
    let mut buf = vec![0u8; 12];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::LINK_REQUEST_CANCEL,
        3,
        sync,
    ));
    buf[4..8].copy_from_slice(&target_id.to_le_bytes());
    buf[8..10].copy_from_slice(&target_index.to_le_bytes());
    buf
}

// c2s 0x076 GP_CLI_COMMAND_GROUP_LIST_REQ: Kind u8 @4 (validated == 0).
// Requests the full party table; the server answers with GROUP_TBL (0x0C8) +
// GROUP_LIST (0x0DD) for every member.
// Wire size is header(4) + body(4) = 8 bytes per the C++ struct
// (0x076_group_list_req.h: uint8_t Kind), so size_words must be 2 — declaring
// 1 makes LSB reject the packet at validation before dispatch.
pub(crate) fn build_subpacket_group_list_req(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::GROUP_LIST_REQ,
        2,
        sync,
    ));
    // Kind = 0 (the only valid value per LSB's validator).
    buf
}

/// c2s 0x078 GROUP_CHECKID, 4 bytes: the header alone (reference capture
/// `78 02 52 37`). Party > Member List sends it; s2c 0x0E1 answers.
pub(crate) fn build_subpacket_group_checkid(sync: u16) -> Vec<u8> {
    build_subpacket_header(ffxi_proto::map::c2s::GROUP_CHECKID, 1, sync).to_vec()
}

/// Pad `body` after the 4-byte header to a multiple of 4 bytes, keeping at
/// least one NUL after the text.
fn build_poll_packet(opcode: u16, sync: u16, first: u8, text: &[u8]) -> Vec<u8> {
    let len = (5 + text.len() + 1).div_ceil(4) * 4;
    let mut buf = vec![0u8; len];
    buf[0..4].copy_from_slice(&build_subpacket_header(opcode, (len / 4) as u16, sync));
    buf[4] = first;
    buf[5..5 + text.len()].copy_from_slice(text);
    buf
}

/// c2s 0x0A0 for `/nominate` and `/propose`: kind byte 5, then the argument
/// text unparsed. Bare, it is 8 bytes (reference capture, kuluu-next-1yjl.12).
pub(crate) fn build_subpacket_poll_propose(sync: u16, text: &str) -> Vec<u8> {
    let bytes = ffxi_proto::text::encode_within(text, 400).0;
    build_poll_packet(ffxi_proto::map::c2s::POLL_PROPOSE, sync, 5, &bytes)
}

/// c2s 0x0D2, asking for member positions in `zone` for the Full Map.
pub(crate) fn build_subpacket_map_group(sync: u16, zone: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::MAP_GROUP,
        2,
        sync,
    ));
    buf[4..8].copy_from_slice(&u32::from(zone).to_le_bytes());
    buf
}

/// c2s 0x0A1 for `/vote`: the choice byte, then the remembered proposer name.
/// With no name it is 8 bytes (reference capture, kuluu-next-1yjl.12).
pub(crate) fn build_subpacket_poll_vote(sync: u16, choice: u8, proposer: &str) -> Vec<u8> {
    build_poll_packet(
        ffxi_proto::map::c2s::POLL_VOTE,
        sync,
        choice,
        &ffxi_proto::text::encode(proposer),
    )
}

pub(crate) fn build_subpacket_zone_transition(sync: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ZONE_TRANSITION,
        2,
        sync,
    ));

    buf[4] = 2;
    buf
}

/// Byte budget for outgoing chat and tell text, before the NUL terminator.
pub(crate) const CHAT_TEXT_MAX_BYTES: usize = 127;

/// c2s 0x01E: the text from offset 4, zero-terminated and padded to a word
/// (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json
/// S1_S4_volunteer).
pub(crate) fn build_subpacket_volunteer(sync: u16, text: &str) -> Vec<u8> {
    let text = ffxi_proto::text::encode_within(text, CHAT_TEXT_MAX_BYTES).0;
    let total = 4 + ((text.len() + 1 + 3) & !3);
    let mut buf = vec![0u8; total];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::VOLUNTEER,
        (total / 4) as u16,
        sync,
    ));
    buf[4..4 + text.len()].copy_from_slice(&text);
    buf
}

pub(crate) fn build_subpacket_chat(sync: u16, kind: u8, text: &str) -> Vec<u8> {
    let str_bytes = ffxi_proto::text::encode_within(text, CHAT_TEXT_MAX_BYTES).0;
    let str_len = str_bytes.len();
    let body_unpadded = 2 + str_len + 1;
    let body_padded = (body_unpadded + 3) & !3;
    let total = 4 + body_padded;
    let size_words = (total / 4) as u16;

    let mut buf = vec![0u8; total];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CHAT,
        size_words,
        sync,
    ));
    buf[4] = kind;

    buf[6..6 + str_len].copy_from_slice(&str_bytes);

    buf
}

// GP_CLI_COMMAND_CHAT_NAME.sName is char[15] (vendor/server/src/map/packets/
// c2s/0x0b6_chat_name.h sName); LSB reads it via asStringFromUntrustedSource(
// sName, sizeof(sName)) (0x0b6_chat_name.cpp GP_CLI_COMMAND_CHAT_NAME::process recipientName), whose strnlen form tolerates
// a fully-populated unterminated field, so all 15 bytes are usable.
pub(crate) const CHAT_NAME_SNAME_LEN: usize = 15;
const CHAT_NAME_MESSAGE_OFFSET: usize = 4 + 1 + 1 + CHAT_NAME_SNAME_LEN;

pub(crate) fn build_subpacket_tell(sync: u16, recipient: &str, text: &str) -> Vec<u8> {
    let r_bytes = ffxi_proto::text::encode_within(recipient, CHAT_NAME_SNAME_LEN).0;
    let r_len = r_bytes.len();
    let t_bytes = ffxi_proto::text::encode_within(text, CHAT_TEXT_MAX_BYTES).0;
    let t_len = t_bytes.len();

    let body_unpadded = 1 + 1 + CHAT_NAME_SNAME_LEN + t_len + 1;
    let body_padded = (body_unpadded + 3) & !3;
    let total = 4 + body_padded;
    let size_words = (total / 4) as u16;

    let mut buf = vec![0u8; total];
    buf[0..4].copy_from_slice(&build_subpacket_header(CHAT_NAME, size_words, sync));
    // GP_CLI_COMMAND_CHAT_NAME.unknown00 must be 3 or the server rejects the
    // packet (PacketValidator .mustEqual(unknown00, 3), 0x0b6_chat_name.cpp);
    // the retail client always sends 3. Without it every tell — and the
    // customMenu reply — is silently dropped.
    // That retail always sends 3 is unverified; the 3 is a server contract.
    buf[4] = CHAT_NAME_UNKNOWN00;

    buf[6..6 + r_len].copy_from_slice(&r_bytes[..r_len]);

    buf[CHAT_NAME_MESSAGE_OFFSET..CHAT_NAME_MESSAGE_OFFSET + t_len].copy_from_slice(&t_bytes);
    buf
}

pub(crate) const CHAT_NAME_UNKNOWN00: u8 = 3;

// c2s 0x05B GP_CLI_COMMAND_EVENTEND (vendor/server/src/map/packets/c2s/
// 0x05b_eventend.h GP_CLI_COMMAND_EVENTEND): UniqueNo u32, EndPara u32, ActIndex u16,
// Mode u16 (GP_CLI_COMMAND_EVENTEND_MODE: 0 = End, 1 = UpdatePending),
// EventNum u16 (zone id; retail echoes the GP_SERV LOGIN EventNum,
// 0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN), EventPara u16 (the event id the validator matches
// against currentEvent->eventId, validation.cpp PacketValidator::isInEvent).
// The echo is a server contract; that retail does it is unverified.
pub(crate) fn build_subpacket_event_end(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    event_zone: u16,
    event_id: u16,
    choice: u32,
    mode: u16,
) -> Vec<u8> {
    let mut buf = vec![0u8; 20];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::EVENT_END,
        5,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..12].copy_from_slice(&choice.to_le_bytes());
    buf[12..14].copy_from_slice(&act_index.to_le_bytes());
    buf[14..16].copy_from_slice(&mode.to_le_bytes());

    buf[16..18].copy_from_slice(&event_zone.to_le_bytes());
    buf[18..20].copy_from_slice(&event_id.to_le_bytes());
    buf
}

// GP_CLI_COMMAND_PASSWARDS (vendor/server/src/map/enums/packet_c2s.h, 0x060;
// docs/census/packet-handlers.json): UniqueNo u32, ActIndex u16, padding u16,
// String[16]. The reference builds the same 28-byte packet from 0x71 case
// 0x01 with the event's unique id and act index and the window's 16-byte text
// buffer.
pub(crate) fn build_subpacket_passwards(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    text: &[u8; 16],
) -> Vec<u8> {
    const PACKET_BYTES: usize = 28;
    const PACKET_WORDS: u16 = (PACKET_BYTES / 4) as u16;
    let mut buf = vec![0u8; PACKET_BYTES];
    buf[..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::PASSWARDS,
        PACKET_WORDS,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    buf[8..10].copy_from_slice(&act_index.to_le_bytes());
    buf[12..28].copy_from_slice(text);
    buf
}

// vendor/server/src/map/packets/c2s/0x05c_eventendxzy.h GP_CLI_COMMAND_EVENTENDXZY.
pub(crate) fn build_subpacket_event_position(
    sync: u16,
    identity: (u32, u16, u16),
    event_zone: u16,
    end_para: u32,
    position: crate::state::Position,
) -> Vec<u8> {
    const PACKET_BYTES: usize = 32;
    const PACKET_WORDS: u16 = (PACKET_BYTES / 4) as u16;
    let (unique_no, act_index, event_id) = identity;
    let mut buf = vec![0; PACKET_BYTES];
    buf[..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::event_position_wire::OPCODE,
        PACKET_WORDS,
        sync,
    ));
    buf[4..8].copy_from_slice(&position.pos.x.to_le_bytes());
    buf[8..12].copy_from_slice(&position.pos.z.to_le_bytes());
    buf[12..16].copy_from_slice(&position.pos.y.to_le_bytes());
    buf[16..20].copy_from_slice(&unique_no.to_le_bytes());
    buf[20..24].copy_from_slice(&end_para.to_le_bytes());
    buf[24..26].copy_from_slice(&event_zone.to_le_bytes());
    buf[26..28].copy_from_slice(&event_id.to_le_bytes());
    buf[28..30].copy_from_slice(&act_index.to_le_bytes());
    buf[30] = ffxi_proto::map::event_position_wire::UPDATE_PENDING as u8;
    buf[31] = position.heading;
    buf
}

// c2s 0x05C GP_CLI_COMMAND_EVENTENDXZY (vendor/server/src/map/packets/c2s/
// 0x05c_eventendxzy.h): x/y/z f32, UniqueNo u32, EndPara u32, EventNum u16,
// EventPara u16, ActIndex u16, Mode u8, dir i8. The validator accepts only
// Mode 1 (UpdatePending) (GP_CLI_COMMAND_EVENTENDXZY::validate), and the
// server stores dir into position_t.rotation on its 0..=255 scale
// (GP_CLI_COMMAND_EVENTENDXZY::process).
pub(crate) fn build_subpacket_event_end_xzy(
    sync: u16,
    identity: (u32, u16, u16),
    event_zone: u16,
    end_para: u32,
    xyz: [f32; 3],
    dir: u8,
) -> Vec<u8> {
    let (unique_no, act_index, event_id) = identity;
    let [x, y, z] = xyz;
    let mut buf = vec![0u8; 32];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::EVENT_END_XZY,
        8,
        sync,
    ));
    buf[4..8].copy_from_slice(&x.to_le_bytes());
    buf[8..12].copy_from_slice(&y.to_le_bytes());
    buf[12..16].copy_from_slice(&z.to_le_bytes());
    buf[16..20].copy_from_slice(&unique_no.to_le_bytes());
    buf[20..24].copy_from_slice(&end_para.to_le_bytes());
    buf[24..26].copy_from_slice(&event_zone.to_le_bytes());
    buf[26..28].copy_from_slice(&event_id.to_le_bytes());
    buf[28..30].copy_from_slice(&act_index.to_le_bytes());
    buf[30] = ffxi_proto::map::c2s::event_end_mode::UPDATE_PENDING as u8;
    buf[31] = dir;
    buf
}

// Inverse of the s2c 0x055 id decode — LSB reads the bits back as
// keyItemId = TableIndex*512 + word*32 + bit (vendor/server/src/map/packets/
// c2s/0x064_scenarioitem.cpp GP_CLI_COMMAND_SCENARIOITEM::process keyItemId). Ids outside `table_index`'s range are
// ignored; returns whether any bit changed.
pub(crate) fn fold_seen_ids_into_look_flags(
    table_index: u16,
    ids: &[u16],
    look_flags: &mut [u32; decode::ScenarioItem::WORDS],
) -> bool {
    let word_bits = u32::BITS as usize;
    let mut changed = false;
    for id in ids {
        let global = *id as usize;
        if global / decode::ScenarioItem::BITS_PER_TABLE != table_index as usize {
            continue;
        }
        let local = global % decode::ScenarioItem::BITS_PER_TABLE;
        let mask = 1u32 << (local % word_bits);
        if look_flags[local / word_bits] & mask == 0 {
            look_flags[local / word_bits] |= mask;
            changed = true;
        }
    }
    changed
}

// LSB gates c2s 0x064 with blockedBy(InEvent) and silently drops it unless
// UniqueNo == char id and ActIndex == self targid (vendor/server/src/map/
// packets/c2s/0x064_scenarioitem.cpp PacketValidator), so an unseeded targid must skip
// the send; a table whose s2c 0x055 never arrived has only default-zeroed
// local flags, so marking against it would report the table empty. Ok carries
// the validated ActIndex.
pub(crate) fn mark_seen_send_block_reason(
    in_event: bool,
    self_act_index: Option<u16>,
    table_received: bool,
) -> Result<u16, &'static str> {
    if in_event {
        return Err("InEvent blocks 0x064");
    }
    let act_index = self_act_index.ok_or("self act_index not yet seeded")?;
    if !table_received {
        return Err("table's 0x055 not received this session");
    }
    Ok(act_index)
}

// c2s 0x064 GP_CLI_COMMAND_SCENARIOITEM (vendor/server/src/map/packets/c2s/
// 0x064_scenarioitem.h): UniqueNo u32, LookItemFlag u32[16], ActIndex u16,
// TableIndex u16. The server ORs every set LookItemFlag bit into the table's
// seen list and validates UniqueNo == char id, ActIndex == self targid,
// TableIndex < tables.size() (0x064_scenarioitem.cpp); blocked while InEvent.
pub(crate) fn build_subpacket_scenario_item(
    sync: u16,
    unique_no: u32,
    act_index: u16,
    table_index: u16,
    look_flags: &[u32; decode::ScenarioItem::WORDS],
) -> Vec<u8> {
    const TOTAL: usize = 4 + 4 + decode::ScenarioItem::WORDS * 4 + 2 + 2;
    let mut buf = vec![0u8; TOTAL];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::SCENARIO_ITEM,
        (TOTAL / 4) as u16,
        sync,
    ));
    buf[4..8].copy_from_slice(&unique_no.to_le_bytes());
    for (i, w) in look_flags.iter().enumerate() {
        let o = 8 + i * 4;
        buf[o..o + 4].copy_from_slice(&w.to_le_bytes());
    }
    buf[72..74].copy_from_slice(&act_index.to_le_bytes());
    buf[74..76].copy_from_slice(&table_index.to_le_bytes());
    buf
}

// GP_CLI_COMMAND_ITEM_MOVE, vendor/server/src/map/packets/c2s/0x029_item_move.h:
// ItemNum u32 @4, Category1 u8 @8, Category2 u8 @9, ItemIndex1 u8 @10,
// ItemIndex2 u8 @11 — 12 bytes (size_words = 3). An ItemIndex2 < 82 asks for a
// same-id stack merge into that slot; anything larger lets the server pick a free
// slot (0x029_item_move.cpp process), which retail requests with 0xFF (unverified).
pub(crate) const ITEM_MOVE_AUTO_SLOT: u8 = 0xFF;

pub(crate) fn build_subpacket_maprect(
    sync: u16,
    rect_id: u32,
    x: f32,
    y: f32,
    z: f32,
    act_index: u16,
) -> Vec<u8> {
    let mut buf = vec![0u8; 24];
    buf[0..4].copy_from_slice(&build_subpacket_header(0x05E, 6, sync));
    buf[4..8].copy_from_slice(&rect_id.to_le_bytes());
    buf[8..12].copy_from_slice(&x.to_le_bytes());
    buf[12..16].copy_from_slice(&y.to_le_bytes());
    buf[16..20].copy_from_slice(&z.to_le_bytes());
    buf[20..22].copy_from_slice(&act_index.to_le_bytes());

    buf
}

/// c2s 0x016: ask the server for one actor's data by its index. The second
/// word was 0 in all but one observed request; its meaning is unresolved
/// (docs/event-mines-opening-live-observations.json).
pub(crate) fn build_subpacket_actor_request(sync: u16, act_index: u16) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(0x016, 2, sync));
    buf[4..6].copy_from_slice(&act_index.to_le_bytes());
    buf
}

/// The RectID fourcc LSB matches for the universal MH exit
/// (vendor/server/src/map/packets/c2s/0x05e_maprect.cpp GP_CLI_COMMAND_MAPRECT::process isMogHouseExit). Emitted by
/// [`build_subpacket_maprect_mh_exit`]; also the `pending_maprect` line id.
pub(crate) const ZMRQ_LE: u32 = u32::from_le_bytes(*b"zmrq");

/// The Mog House exit request. The reference leaves the position and ActIndex
/// words zero for this RectID, wherever the player stands
/// (docs/mog-house-change-floors-c2s-observations-20261215.json).
pub(crate) fn build_subpacket_maprect_mh_exit(sync: u16, exit_bit: u8, exit_mode: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 24];
    buf[0..4].copy_from_slice(&build_subpacket_header(0x05E, 6, sync));

    buf[4..8].copy_from_slice(&ZMRQ_LE.to_le_bytes());
    buf[22] = exit_bit;
    buf[23] = exit_mode;
    buf
}

/// Client-side mirror of the LSB 0x05D validator: `blockedBy InEvent`,
/// `oneOf<EmoteMode>`, `range Number Point..=Aim` (0x05d_motion.cpp GP_CLI_COMMAND_MOTION::validate) and
/// the bell note range (:82). `None` = OK to send. The bell-equip and
/// job-unlock checks stay server-side (the client lacks lockstyle state).
pub(crate) fn emote_send_block_reason(
    emote_id: u8,
    mode: u8,
    param: u16,
    in_event: bool,
) -> Option<String> {
    use ffxi_proto::map::emote;
    if in_event {
        return Some("busy with an event".into());
    }
    if mode > emote::mode::MOTION {
        return Some(format!("invalid mode {mode}"));
    }
    if ffxi_vocab::emote_names::lookup(emote_id).is_none() {
        return Some(format!("unknown emote id {emote_id}"));
    }
    if emote_id == emote::BELL && !(emote::BELL_NOTE_MIN..=emote::BELL_NOTE_MAX).contains(&param) {
        return Some(format!(
            "bell note {param} out of range {}..={}",
            emote::BELL_NOTE_MIN,
            emote::BELL_NOTE_MAX
        ));
    }
    None
}

/// vendor/server/src/map/packets/c2s/0x015_pos.cpp GP_CLI_COMMAND_POS::process
/// discards the update when x, y or z is not finite.
pub(crate) fn build_subpacket_pos(
    sync: u16,
    x: f32,
    y: f32,
    z: f32,
    heading: u8,
    face_target: u16,
    move_flame: u16,
) -> Option<Vec<u8>> {
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return None;
    }
    let mut buf = vec![0u8; 32];
    buf[0..4].copy_from_slice(&build_subpacket_header(ffxi_proto::map::c2s::POS, 8, sync));
    buf[4..8].copy_from_slice(&x.to_le_bytes());
    buf[8..12].copy_from_slice(&z.to_le_bytes());
    buf[12..16].copy_from_slice(&y.to_le_bytes());
    buf[ffxi_proto::map::c2s::pos::MOVE_FLAME].copy_from_slice(&move_flame.to_le_bytes());
    buf[20] = heading;
    // GP_CLI_COMMAND_POS.facetarget (vendor/server/src/map/packets/c2s/0x015_pos.h): the targid
    // we're looking at, relayed by the server so other clients turn our head. +21
    // is the TargetMode/RunMode/GroundMode bitfield, left 0.
    buf[22..24].copy_from_slice(&face_target.to_le_bytes());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0);
    buf[24..28].copy_from_slice(&now.to_le_bytes());
    Some(buf)
}

#[cfg(test)]
mod tests {

    /// The 0x015 a standing caster sends after a self Cure, TimeNow aside
    /// (docs/remote-caster-mw00-control-implement-084c-w332-20261224.json).
    #[test]
    fn a_standing_position_update_matches_the_reference_bytes() {
        let packet = super::build_subpacket_pos(0x013c, 60.0, 262.0, -62.0, 192, 1024, 2)
            .expect("finite coordinates");
        assert_eq!(packet[..4], [0x15, 0x10, 0x3c, 0x01]);
        let body: String = packet[4..24].iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(body, "00007042000078c20000834300000200c0000004");
        assert_eq!(packet[28..], [0; 4]);
    }

    /// c2s 0x03B as the server reads it: kind, the mannequin's container, slot
    /// and equipment slot, then Storage and the item's slot
    /// (vendor/server/src/map/packets/c2s/0x03b_subcontainer.h).
    #[test]
    fn a_mannequin_dress_packet_names_the_doll_and_the_storage_item() {
        let packet = build_subpacket_mannequin_dress(
            1,
            crate::furnishing::MannequinDress {
                kind: crate::furnishing::DressKind::Equip,
                container: 1,
                slot: 11,
                equip_slot: 4,
                storage_slot: 8,
            },
        );
        assert_eq!(packet.len(), 32);
        assert_eq!(
            packet[..4],
            build_subpacket_header(ffxi_proto::map::c2s::SUBCONTAINER, 8, 1)
        );
        assert_eq!(packet[4..8], 1u32.to_le_bytes());
        assert_eq!(packet[8..12], 1u32.to_le_bytes());
        assert_eq!(packet[12..14], [11, 4]);
        assert_eq!(packet[16..20], 2u32.to_le_bytes());
        assert_eq!(packet[20], 8);
    }

    /// c2s 0x04B Fish Ranking request: 24 bytes, 6-word fragment header,
    /// command, zero result, selector, argument and four little-endian words.
    /// The bytes the reference sent, header sequence aside
    /// (docs/level-sync-party-20261222.md).
    #[test]
    fn group_commands_match_the_reference_capture() {
        let hex = |b: &[u8]| {
            b[4..]
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>()
        };
        let name = |tail: &str| format!("537572766579666f7572000000000000{tail}");
        assert_eq!(
            hex(&build_subpacket_alliance_leader(1, "surveyfour")),
            name("05010000")
        );
        assert_eq!(
            hex(&build_subpacket_alliance_kick(1, "surveyfour")),
            "000000000000050053757276657966 6f7572000000000000".replace(' ', "")
        );
        assert_eq!(hex(&build_subpacket_alliance_leave(1)), "05000000");
        assert_eq!(hex(&build_subpacket_alliance_breakup(1)), "05000000");
        let designee = "5375727665796669766e000000000000";
        assert_eq!(
            hex(&build_subpacket_group_level_sync(1, "Surveyfivn", true)),
            format!("{designee}00060000")
        );
        assert_eq!(
            hex(&build_subpacket_group_level_sync(1, "Surveyfivn", false)),
            format!("{designee}00070000")
        );
    }

    #[test]
    fn fish_ranking_request_matches_the_observed_bytes() {
        let packet = super::build_subpacket_fish_ranking_request(
            0x011c,
            super::FishRankingPacket {
                command: 1,
                selector: 2,
                argument: 4,
                timestamp: 0x0102_0304,
                size_total: 72,
                offset: 36,
                data_size: 180,
            },
        );
        let mut want = vec![0u8; 24];
        want[..4].copy_from_slice(&[0x4b, 0x0c, 0x1c, 0x01]);
        want[4] = 1;
        want[5] = 0;
        want[6] = 2;
        want[7] = 4;
        want[8..12].copy_from_slice(&0x0102_0304i32.to_le_bytes());
        want[12..16].copy_from_slice(&72i32.to_le_bytes());
        want[16..20].copy_from_slice(&36i32.to_le_bytes());
        want[20..24].copy_from_slice(&180i32.to_le_bytes());
        assert_eq!(packet, want);
    }

    /// The Gardening requests of the reference run with the pot in Mog Safe
    /// slot 1 and Herb Seeds in slot 2
    /// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
    #[test]
    fn gardening_requests_match_the_observed_bytes() {
        use crate::local_menu::{GardeningRequest, SeedStack};
        use kuluu_snapshot::GardeningPot;
        let pot = GardeningPot {
            container: 1,
            slot: 1,
            item: 217,
        };
        let seed = SeedStack {
            container: 1,
            slot: 2,
            item: 572,
        };
        let build = |request| super::build_subpacket_gardening(0x011c, request);
        assert_eq!(
            build(GardeningRequest::Examine(pot)),
            [0xfd, 0x04, 0x1c, 0x01, 0xd9, 0x00, 0x01, 0x01]
        );
        assert_eq!(
            build(GardeningRequest::Add { pot, item: seed }),
            [0xfc, 0x06, 0x1c, 0x01, 0xd9, 0x00, 0x3c, 0x02, 0x01, 0x02, 0x01, 0x01]
        );
        assert_eq!(
            build(GardeningRequest::Empty(GardeningPot { slot: 3, ..pot })),
            [0xfe, 0x06, 0x1c, 0x01, 0xd9, 0x00, 0x03, 0x01, 0x01, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            build(GardeningRequest::Harvest(pot)),
            [0xfe, 0x06, 0x1c, 0x01, 0xd9, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00]
        );
        assert_eq!(
            build(GardeningRequest::Dry(pot)),
            [0xff, 0x04, 0x1c, 0x01, 0xd9, 0x00, 0x01, 0x01]
        );
    }

    /// The captured Rabbit to Lapinion request: 164 bytes, header 02 53, job 0x17 at
    /// offset 8, mask 1 at 0x0A and species 0x0102 at 0x0C.
    #[test]
    fn monstrosity_species_edit_matches_the_captured_packet() {
        let edit = ffxi_proto::monstrosity::MonstrosityEdit {
            species: 0x0102,
            change_species: true,
            ..Default::default()
        };
        let packet = super::build_subpacket_monstrosity_edit(0x002a, &edit.encode().unwrap());
        let mut want = vec![0u8; 164];
        want[..4].copy_from_slice(&[0x02, 0x53, 0x2a, 0x00]);
        want[8] = 0x17;
        want[0x0A] = 1;
        want[0x0C..0x0E].copy_from_slice(&[0x02, 0x01]);
        assert_eq!(packet, want);
    }

    /// The observed reference packet for Venom Shell (relative index 1) set into slot 3:
    /// 164 bytes, id and size word 02 53, command at offset 4, job 16 at offset 8 and
    /// the index at offset 12 plus the slot.
    #[test]
    fn blue_magic_slot_edit_matches_the_observed_reference_layout() {
        let record = ffxi_proto::self_blue_magic::ExtendedJob {
            job: 16,
            table: 0,
            opaque_prefix: [0; 2],
            selected: [0; 20],
        };
        let packet = super::build_subpacket_slot_edit(0x1234, &record.slot_edit(2, 1).unwrap());
        assert_eq!(packet.len(), 164);
        assert_eq!(&packet[0..4], &[0x02, 0x53, 0x34, 0x12]);
        assert_eq!(packet[4], 1);
        assert_eq!(packet[8], 16);
        assert_eq!(packet[12 + 2], 1);
        assert_eq!(packet.iter().filter(|&&b| b != 0).count(), 7);

        let mut set = record;
        set.selected[0] = 5;
        let remove_all = super::build_subpacket_slot_edit(1, &set.remove_all().unwrap());
        assert_eq!(remove_all[4], 0);
        assert_eq!(remove_all[8], 16);
        assert_eq!(remove_all[12], 5);
    }

    /// One pool item with the first empty main-bag slot at 7, the fixture
    /// docs/feature-census-treasure.json names for the lot request.
    #[test]
    fn lot_request_carries_pool_and_inventory_slots_and_pass_only_the_pool_slot() {
        let lot = super::build_subpacket_trophy_lot(3, 0, 7);
        assert_eq!(lot.len(), 8);
        assert_eq!(&lot[4..6], &[0, 7]);
        let lot = super::build_subpacket_trophy_lot(4, 9, 1);
        assert_eq!(&lot[4..6], &[9, 1]);

        let pass = super::build_subpacket_trophy_pass(5, 9);
        assert_eq!(pass.len(), 8);
        assert_eq!(&pass[4..8], &[9, 0, 0, 0]);
    }

    #[test]
    fn equipment_batch_orders_status_after_equip_and_advances_both_sequences() {
        for (sequence, index, slot, container) in [(12, 5, 0, 0), (u16::MAX, 0, 5, 0)] {
            let (payload, next) = build_equip_and_status_request(sequence, index, slot, container);
            let packets: Vec<_> = ffxi_proto::framing::walk_sub_packets(&payload)
                .collect::<Result<_, _>>()
                .unwrap();
            assert_eq!(packets.len(), 2);
            assert_eq!(packets[0].opcode, ffxi_proto::map::c2s::EQUIP_SET);
            assert_eq!(packets[0].sequence, sequence);
            assert_eq!(packets[0].data, &[index, slot, container, 0]);
            assert_eq!(packets[1].opcode, ffxi_proto::map::c2s::CLISTATUS);
            assert_eq!(packets[1].sequence, sequence.wrapping_add(1));
            assert_eq!(packets[1].data, &[0, 0, 0, 0]);
            assert_eq!(next, sequence.wrapping_add(2));
        }
    }

    /// Body bytes after the 4-byte header, from the reference capture.
    fn body(packet: &[u8]) -> &[u8] {
        &packet[4..]
    }

    /// LSB c2s 0x032/0x033/0x034 layouts (kuluu-next-zdd.21).
    #[test]
    fn player_trade_packets_follow_the_lsb_layouts() {
        let req = build_subpacket_trade_req(1, 3, 0x403);
        assert_eq!((req[0], req[1], req.len()), (0x32, 0x06, 12));
        assert_eq!(body(&req), &[3, 0, 0, 0, 0x03, 0x04, 0, 0]);
        let res = build_subpacket_trade_res(1, 2);
        assert_eq!((res[0], res[1]), (0x33, 0x06));
        assert_eq!(body(&res), &[2, 0, 0, 0, 0, 0, 0, 0]);
        let list = build_subpacket_trade_list(1, 0, 0, 0xFFFF, 10);
        assert_eq!((list[0], list[1]), (0x34, 0x06));
        assert_eq!(body(&list), &[10, 0, 0, 0, 0xFF, 0xFF, 0, 0]);
        let item = build_subpacket_trade_list(1, 2, 5, 16_534, 1);
        assert_eq!(&body(&item)[4..], &[0x96, 0x40, 5, 2]);
    }

    #[test]
    fn party_packets_match_the_reference_capture() {
        let invite = build_subpacket_group_invite(0x26, 6, 0);
        assert_eq!(&invite[0..2], &[0x6E, 0x06]);
        assert_eq!(body(&invite), &[6, 0, 0, 0, 0, 0, 0, 0]);
        let decline = build_subpacket_group_response(0x29, false);
        assert_eq!(&decline[0..2], &[0x74, 0x04]);
        assert_eq!(body(&decline), &[0, 0, 0, 0]);
        let accept = build_subpacket_group_response(0x39, true);
        assert_eq!(body(&accept), &[1, 0, 0, 0]);
        let leave = build_subpacket_group_leave(0x41);
        assert_eq!(&leave[0..2], &[0x6F, 0x04]);
        assert_eq!(body(&leave), &[0, 0, 0, 0]);
        let breakup = build_subpacket_group_breakup(0x60);
        assert_eq!(&breakup[0..2], &[0x70, 0x04]);
        assert_eq!(body(&breakup), &[0, 0, 0, 0]);
    }

    #[test]
    fn group_checkid_matches_the_reference_capture() {
        assert_eq!(
            build_subpacket_group_checkid(0x3752),
            [0x78, 0x02, 0x52, 0x37]
        );
    }

    use super::*;
    use ffxi_proto::decode::{
        AUCTION_STACKS_SINGLE, AUCTION_STACKS_STACK, AUCTION_WORK_INDEX_NONE,
    };

    fn assert_auc_frame(buf: &[u8], sync: u16, command: decode::AuctionCommand) {
        assert_eq!(buf.len(), AUC_SUBPACKET_LEN, "sizeof(GP_CLI_COMMAND_AUC)");
        let hdr = u16::from_le_bytes([buf[0], buf[1]]);
        assert_eq!(
            hdr & ffxi_proto::framing::SUBPACKET_OPCODE_MASK,
            ffxi_proto::map::c2s::AUC,
            "opcode 0x04E"
        );
        assert_eq!(
            (hdr >> 9) as usize,
            AUC_SUBPACKET_LEN / 4,
            "size_words = 15"
        );
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), sync, "sync");
        assert_eq!(buf[AUC_COMMAND_OFFSET], command as u8, "Command");
        assert_eq!(buf[6], 0, "Result (GP_CLI_COMMAND_AUC::validate)");
        assert_eq!(buf[7], 0, "ResultStatus (GP_CLI_COMMAND_AUC::validate)");
        assert_eq!(&buf[20..AUC_SUBPACKET_LEN], &[0u8; 40], "Parcel unused c2s");
    }

    #[test]
    fn auc_ask_commit_layout_matches_server_struct() {
        let buf = build_subpacket_auc_ask_commit(0xBEEF, 9, 5, 4570, AUCTION_STACKS_STACK);
        assert_auc_frame(&buf, 0xBEEF, decode::AuctionCommand::AskCommit);
        assert_eq!(buf[AUC_WORK_INDEX_OFFSET] as i8, AUCTION_WORK_INDEX_NONE);
        assert_eq!(u32::from_le_bytes(buf[8..12].try_into().unwrap()), 9);
        assert_eq!(u16::from_le_bytes([buf[12], buf[13]]), 5);
        assert_eq!(u16::from_le_bytes([buf[14], buf[15]]), 4570);
        assert_eq!(
            u32::from_le_bytes(buf[16..20].try_into().unwrap()),
            AUCTION_STACKS_STACK
        );
    }

    #[test]
    fn auc_bid_layout_matches_server_struct() {
        let buf = build_subpacket_auc_bid(0x1234, 490, 17440, AUCTION_STACKS_SINGLE, 6);
        assert_auc_frame(&buf, 0x1234, decode::AuctionCommand::Bid);
        assert_eq!(buf[AUC_WORK_INDEX_OFFSET] as i8, 6);
        assert_eq!(u32::from_le_bytes(buf[8..12].try_into().unwrap()), 490);
        assert_eq!(u16::from_le_bytes([buf[12], buf[13]]), 17440);
        assert_eq!(u16::from_le_bytes([buf[14], buf[15]]), 0, "padding00");
        assert_eq!(
            u32::from_le_bytes(buf[16..20].try_into().unwrap()),
            AUCTION_STACKS_SINGLE
        );
    }

    #[test]
    fn submapchange_layout_matches_server_struct() {
        let buf =
            build_subpacket_submapchange(0x0102, ffxi_proto::map::submap::state::GENERAL, 400);
        assert_eq!(buf.len(), 8, "sizeof(GP_CLI_COMMAND_SUBMAPCHANGE) + header");
        let hdr = u16::from_le_bytes([buf[0], buf[1]]);
        assert_eq!(
            hdr & ffxi_proto::framing::SUBPACKET_OPCODE_MASK,
            ffxi_proto::map::c2s::SUBMAPCHANGE,
            "opcode 0x0F2"
        );
        assert_eq!((hdr >> 9) as usize, 2, "size_words");
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), 0x0102, "sync");
        assert_eq!(
            u16::from_le_bytes([buf[4], buf[5]]),
            ffxi_proto::map::submap::state::GENERAL,
            "State"
        );
        assert_eq!(u16::from_le_bytes([buf[6], buf[7]]), 400, "SubMapNumber");
    }

    #[test]
    fn recipe_request_places_each_field_at_its_wire_offset() {
        let request = ffxi_event::RecipeRequest {
            skill: 1,
            level: 8,
            param0: 3,
            mode: 2,
            param1: 4,
            param2: 16,
            param3: 5,
            param4: 6,
        };
        let buf = build_subpacket_recipe(9, &request);
        assert_eq!(buf.len(), 20);
        assert_eq!(buf[0], 0x58);
        assert_eq!(buf[1] >> 1, 5, "five 4-byte words");
        let word = |ofs: usize| u16::from_le_bytes([buf[ofs], buf[ofs + 1]]);
        assert_eq!(word(2), 9, "sync");
        for (ofs, value) in [
            (4, 1),
            (6, 8),
            (8, 3),
            (0x0A, 2),
            (0x0C, 4),
            (0x0E, 16),
            (0x10, 5),
            (0x12, 6),
        ] {
            assert_eq!(word(ofs), value, "+{ofs:#x}");
        }
    }

    #[test]
    fn chocobo_race_request_is_twelve_bytes_of_param_and_kind() {
        let buf = super::build_subpacket_chocobo_race_req(7, 3, 2);
        assert_eq!(buf.len(), 12);
        assert_eq!((buf[0], buf[1] >> 1), (0x9B, 3));
        assert_eq!(buf[4..8], 3i32.to_le_bytes());
        assert_eq!(buf[8..12], 2u32.to_le_bytes());
    }

    #[test]
    fn world_pass_request_places_the_mode_at_wire_offset_four() {
        let buf = build_subpacket_world_pass(9, &ffxi_event::WorldPassRequest { mode: 3 });
        assert_eq!(buf.len(), 28);
        assert_eq!(buf[0], 0x1B);
        assert_eq!(buf[1] >> 1, 7, "seven 4-byte words");
        let word = |ofs: usize| u16::from_le_bytes([buf[ofs], buf[ofs + 1]]);
        assert_eq!(word(2), 9, "sync");
        assert_eq!(word(4), 3, "+0x04 mode");
        assert!(
            buf[6..].iter().all(|&b| b == 0),
            "the handler writes no other bytes"
        );
    }

    #[test]
    fn submapchange_no_sub_area_sentinel_is_zero() {
        let buf = build_subpacket_submapchange(
            1,
            ffxi_proto::map::submap::state::GENERAL,
            ffxi_proto::map::submap::NO_SUB_AREA,
        );
        assert_eq!(u16::from_le_bytes([buf[6], buf[7]]), 0);
    }

    #[test]
    fn auc_work_check_pins_open_handshake() {
        let buf = build_subpacket_auc_work_check(0x0042);
        assert_auc_frame(&buf, 0x0042, decode::AuctionCommand::WorkCheck);
        assert_eq!(buf[AUC_WORK_INDEX_OFFSET] as i8, AUCTION_WORK_INDEX_NONE);
        assert_eq!(&buf[8..20], &[0u8; 12], "GP_AUC_PARAM unused");
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// Packets captured from the reference client.
    #[test]
    fn linkshell_message_requests_match_the_reference_capture() {
        use crate::state::AgentCommand;
        let ask = linkshell_requests(
            &AgentCommand::LinkshellMessage {
                index: 9,
                second: false,
            },
            0x02ee,
        );
        assert_eq!(ask.len(), 1);
        assert_eq!(ask[0].len(), 144);
        assert_eq!(&ask[0][..8], &[0xe1, 0x48, 0xee, 0x02, 0, 0, 0, 9]);
        let ask_second = linkshell_requests(
            &AgentCommand::LinkshellMessage {
                index: 12,
                second: true,
            },
            0x0206,
        );
        assert_eq!(&ask_second[0][..8], hex("e14806020040000c"));
        let set = linkshell_requests(
            &AgentCommand::LinkshellSetMessage {
                index: 9,
                text: "second text".into(),
            },
            0x02f7,
        );
        assert_eq!(&set[0][..8], &[0xe2, 0x48, 0xf7, 0x02, 0x40, 0, 0, 9]);
        assert_eq!(&set[0][16..27], b"second text");
        assert!(set[0][27..].iter().all(|b| *b == 0));
    }

    /// The capture of `/translate Cure` (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json).
    #[test]
    fn translate_request_matches_the_reference_capture() {
        use crate::state::AgentCommand;
        let sent = linkshell_requests(
            &AgentCommand::Translate {
                term: "Cure".into(),
                from: ffxi_proto::translate::TermLanguage::English,
            },
            0x011e,
        );
        let mut want = hex("2b241e010101000043757265");
        want.resize(72, 0);
        assert_eq!(sent, vec![want]);
    }

    #[test]
    fn linkshell_requests_match_the_reference_capture() {
        let name = ffxi_proto::self_chat::encode_linkshell_item_name("Abcdefgh").unwrap();
        assert_eq!(
            build_subpacket_linkshell_name(0x01d7, 12, &name, [5, 8, 7]),
            hex("c40ed70185f70c00010000006c20c41461c8fc000000000000000001")
        );
        // The capture holds 0b000000c014a8 after "dummy"; those bytes are not reproduced.
        assert_eq!(
            build_subpacket_linkshell_equip(0x0205, 12, true, true),
            hex("c40e050200f00c000100000064756d6d790000000000000000000002")
        );
        assert_eq!(
            build_subpacket_linkshell_equip(0x02e3, 7, false, true),
            hex("c40ee30200f007000100000064756d6d790000000000000000000001")
        );
        assert_eq!(
            build_subpacket_linkshell_equip(0x02da, 12, true, false),
            hex("c40eda0200f00c000000000064756d6d790000000000000000000002")
        );
        let second = build_subpacket_linkshell_slot_request(0x0206, 12, true);
        assert_eq!(second.len(), 144);
        assert_eq!(&second[..8], hex("e14806020040000c"));
        assert!(second[8..].iter().all(|byte| *byte == 0));
        let first = build_subpacket_linkshell_slot_request(0x02e4, 7, false);
        assert_eq!(&first[..8], hex("e148e40200000007"));
        assert_eq!(
            build_subpacket_linkshell_create_pearl(0x0210, true),
            hex("c304100200020000")
        );
        assert_eq!(
            build_subpacket_linkshell_create_pearl(1, false)[4..],
            [0, 1, 0, 0]
        );
        // The equip command sends only 0x0C4. The reference requests the
        // message with c2s 0x0E1 in answer to the server's s2c 0x0E0.
        let equip = linkshell_requests(
            &crate::state::AgentCommand::LinkshellEquip {
                index: 12,
                second: true,
            },
            0x0205,
        );
        assert_eq!(equip.len(), 1);
        assert_eq!(&equip[0][..8], hex("c40e050200f00c00"));
        let unnamed = crate::state::AgentCommand::LinkshellName {
            index: 12,
            name: "a b".into(),
            rgb: [7; 3],
        };
        assert!(linkshell_requests(&unnamed, 1).is_empty());
    }

    /// Bytes from docs/linkshell-rank-change-observations-20261123.json.
    #[test]
    fn linkshell_rank_and_kick_requests_match_the_reference_capture() {
        use crate::state::{AgentCommand, LinkshellMemberRank};
        let sack = AgentCommand::LinkshellSetRank {
            name: "Surveyfivr".into(),
            rank: LinkshellMemberRank::Pearlsack,
        };
        assert_eq!(
            linkshell_requests(&sack, 0x017a),
            vec![hex("770c7a015375727665796669767200000000000001020000")]
        );
        let pearl = AgentCommand::LinkshellSetRank {
            name: "Surveyfivr".into(),
            rank: LinkshellMemberRank::Linkpearl,
        };
        assert_eq!(
            linkshell_requests(&pearl, 0x03fc),
            vec![hex("770cfc035375727665796669767200000000000001030000")]
        );
        let kick = AgentCommand::LinkshellKick {
            name: "Surveyfivr".into(),
        };
        assert_eq!(
            linkshell_requests(&kick, 0x073d),
            vec![hex(
                "710e3d07000000000000010053757276657966697672000000000000"
            )]
        );
        // The party commands keep the party kind byte.
        assert_eq!(build_subpacket_group_kick(0x073d, "Surveyfivr")[10], 0);
        assert_eq!(build_subpacket_group_leader(1, "Surveyfivr")[20..], [0; 4]);
    }

    #[test]
    fn a_map_position_request_carries_the_zone() {
        assert_eq!(
            build_subpacket_map_group(0x00f2, 230),
            [0xd2, 0x04, 0xf2, 0x00, 230, 0, 0, 0]
        );
        // The reference's own request off the wire.
        assert_eq!(
            build_subpacket_map_group(0x00f6, 230),
            [0xd2, 0x04, 0xf6, 0x00, 0xe6, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn poll_requests_match_the_reference_capture() {
        assert_eq!(
            build_subpacket_poll_propose(0x00f2, ""),
            [0xa0, 0x04, 0xf2, 0x00, 5, 0, 0, 0]
        );
        let text = "\"Pick one\" Red Blue Green";
        let request = build_subpacket_poll_propose(0x012e, text);
        assert_eq!(request.len(), 32);
        assert_eq!(request[..2], [0xa0, 0x10]);
        assert_eq!(request[4], 5);
        assert_eq!(&request[5..5 + text.len()], text.as_bytes());
        assert_eq!(
            build_subpacket_poll_vote(0x00f2, 0, ""),
            [0xa1, 0x04, 0xf2, 0x00, 0, 0, 0, 0]
        );
        let vote = build_subpacket_poll_vote(0x012e, 1, "Shadecheck");
        assert_eq!(vote.len(), 16);
        assert_eq!(vote[..5], [0xa1, 0x08, 0x2e, 0x01, 1]);
        assert_eq!(&vote[5..15], b"Shadecheck");
    }

    #[test]
    fn alliance_invite_sets_the_alliance_kind_byte() {
        let party = build_subpacket_group_invite(0x0100, 14, 0);
        let alliance = build_subpacket_group_invite_kind(0x0100, 14, PARTY_KIND_ALLIANCE);
        assert_eq!(party[10], 0);
        assert_eq!(alliance[10], 5);
        assert_eq!(party[..10], alliance[..10]);
    }
}

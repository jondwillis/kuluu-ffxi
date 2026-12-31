mod event_query_wire {
    include!(concat!(env!("OUT_DIR"), "/event_query_wire.rs"));
}

include!(concat!(env!("OUT_DIR"), "/map_settings_table.rs"));

pub const MAX_DATAGRAM: usize = 2500;

pub mod c2s {
    pub const CONQUEST: u16 = 0x05A;
    pub const LOGIN: u16 = 0x00A;

    // Linkshell item requests. Layouts observed on the reference client (pin 4cb22de,
    // game 30261102_0); the session codec documents each body.
    pub const LINKSHELL_CREATE_PEARL: u16 = 0x0C3;
    pub const LINKSHELL_ITEM: u16 = 0x0C4;
    pub const LINKSHELL_SLOT_REQUEST: u16 = 0x0E1;
    /// Stores the shell message; the server answers with s2c 0x0CC.
    pub const LINKSHELL_SET_MESSAGE: u16 = 0x0E2;
    /// Asks for an actor that the client holds only in part; the server sends the actor again.
    pub const ACTOR_RESEND_REQUEST: u16 = 0x017;
    /// Asks for the player's abilities; the server answers with s2c 0x0AC.
    pub const ABILITY_LIST_REQUEST: u16 = 0x01C;
    /// Asks for the Unity rankings of one period; the server answers with s2c 0x110 and the
    /// s2c 0x063 type 7 blocks.
    pub const UNITY_RANKING_REQUEST: u16 = 0x116;
    /// Asks for the Records of Eminence totals; the server answers in the same way.
    pub const ROE_TOTALS_REQUEST: u16 = 0x117;
    /// Reports that the Help Desk's support request window opened.
    pub const SUPPORT_OPENED: u16 = 0x0D4;
    /// The report of the visited support questions, which is also the GM call.
    pub const GM_CALL: u16 = 0x0D3;
    /// The player deletes the shown GM answer.
    pub const GM_ANSWER_DELETE: u16 = 0x0D5;
    /// Asks the server to move a stuck character.
    pub const RESCUE: u16 = 0x0F0;
    /// Asks who may write the shell message.
    pub const LINKSHELL_MESSAGE_LEVEL_REQUEST: u16 = 0x0E4;

    // GP_CLI_COMMAND_CLISTATUS, vendor/server/src/map/packets/c2s/0x061_clistatus.h.
    // Requests the local player's status block; the server answers with
    // SendLocalPlayerPackets (charutils.cpp) — s2c GROUP_ATTR (0x0DF) for self +
    // CLISTATUS + ... This is how a solo player gets its own group entry after
    // zone-in/login: LSB pushes no 0x0DD/0x0DF to players without a party.
    pub const CLISTATUS: u16 = 0x061;

    // GP_CLI_COMMAND_CURRENCIES_1 / _2, vendor/server/src/map/packets/c2s/0x10f_currencies_1.h
    // and 0x115_currencies_2.h. Header-only requests sent when the Currencies or
    // Currencies 2 window opens; the server answers with s2c CURRENCIES_1 / _2.
    pub const CURRENCIES_1: u16 = 0x10F;
    pub const CURRENCIES_2: u16 = 0x115;

    // Unity chat setting. Observed on the reference client (pin 4cb22de, game 30261102_0):
    // Status > Unity > Unity Info sends one 8-byte packet with body u32 1 (Active) or 0
    // (Inactive). The server answers with s2c CLISTATUS carrying the new value.
    pub const UNITY_CHAT_SETTING: u16 = 0x118;

    // Sent by the pinned reference for Cancel Request in the Link character menu
    // (kuluu-next-0v2r.5): body u32 target character id, then 00 00 01 00.
    // `/partyrequestcmd add` sends the same id with the target's entity index
    // at +8 and kind 0 at +10 (docs/party-request-packets-20261220.json).
    pub const LINK_REQUEST_CANCEL: u16 = 0x11C;

    // Sent by the pinned reference after the second Yes of a merit Raise or Lower
    // (docs/merit-spend-packets-20261214.md); see [`crate::progression::merit_spend_body`].
    pub const MERIT_SPEND: u16 = 0x0BE;

    // Asks for the job point levels, answered in several s2c 0x08D. Empty body.
    pub const JOB_POINTS_REQUEST: u16 = 0x0C0;
    // Raises one job point category; see [`crate::progression::job_point_spend_body`].
    pub const JOB_POINT_SPEND: u16 = 0x0BF;
    // Alter ego points (docs/trust-ascension-spend-research-20261202.md). The
    // spend body is [`crate::alter_ego::spend_body`]; the request is the header
    // alone and is answered with s2c 0x08E.
    pub const ALTER_EGO_SPEND: u16 = 0x0C1;
    pub const ALTER_EGO_POINTS_REQUEST: u16 = 0x0C2;
    // Trust Ascension (docs/trust-ascension-research-20261202.md). The
    // registration body is [`crate::trust_ascension::register_body`]; the
    // request is the header alone and is answered with s2c 0x08F.
    pub const CELESTITE_REGISTER: u16 = 0x0C5;
    pub const CELESTITE_REQUEST: u16 = 0x0C6;

    pub const GAMEOK: u16 = 0x00C;
    pub const NETEND: u16 = 0x00D;
    pub const ZONE_TRANSITION: u16 = 0x011;
    pub const POS: u16 = 0x015;

    pub const ACTION: u16 = 0x01A;

    // GP_CLI_COMMAND_TRADE_REQ / _RES / _LIST (LSB c2s 0x032_trade_req.h,
    // 0x033_trade_res.h, 0x034_trade_list.h). Player trade: ask a player,
    // answer (Start, Cancel, Make), and set one offer slot (0 is gil).
    pub const TRADE_REQ: u16 = 0x032;
    pub const TRADE_RES: u16 = 0x033;
    pub const TRADE_LIST: u16 = 0x034;

    // GP_CLI_COMMAND_ITEM_TRANSFER, vendor/server/src/map/packets/c2s/0x036_item_transfer.h.
    // Submits an NPC trade offer: up to nine inventory slots (index 0 is gil).
    pub const ITEM_TRANSFER: u16 = 0x036;
    pub const EVENT_END: u16 = 0x05B;

    // GP_CLI_COMMAND_EVENTENDXZY, vendor/server/src/map/packets/c2s/
    // 0x05c_eventendxzy.h: x/y/z f32, UniqueNo u32, EndPara u32 (Work_Zone[1]),
    // EventNum/EventPara/ActIndex u16, Mode u8, dir i8. The validator accepts
    // only Mode 1 (UpdatePending); this packet never ends an event
    // (0x05c_eventendxzy.cpp GP_CLI_COMMAND_EVENTENDXZY::validate).
    pub const EVENT_END_XZY: u16 = 0x05C;

    // GP_CLI_COMMAND_PASSWARDS (vendor/server/src/map/enums/packet_c2s.h, 0x060):
    // UniqueNo u32, ActIndex u16, padding u16, String[16]
    // (docs/census/packet-handlers.json, "Event text entry reply"). The event
    // VM sends it from 0x71 case 0x01 for a typed event reply.
    pub const PASSWARDS: u16 = 0x060;

    /// Fields of c2s 0x015 (vendor/server/src/map/packets/c2s/0x015_pos.h), as byte ranges of
    /// the subpacket, header included.
    pub mod pos {
        pub const MOVE_FLAME: std::ops::Range<usize> = 18..20;
        /// MoveFlame of a standing player, as the pinned reference sends it
        /// (docs/remote-caster-mw00-control-implement-084c-w332-20261224.json). A moving
        /// player was not recorded.
        pub const MOVE_FLAME_STANDING: u16 = 2;
    }

    /// The `Mode` field of the c2s event-end packets.
    /// GP_CLI_COMMAND_EVENTEND_MODE, vendor/server/src/map/packets/c2s/0x05b_eventend.h.
    pub mod event_end_mode {
        /// End the event (OnEventFinish).
        pub const END: u16 = 0;
        /// Update a pending event state (OnEventUpdate); also the only Mode
        /// the `EVENT_END_XZY` validator accepts.
        pub const UPDATE_PENDING: u16 = 1;
    }

    // GP_CLI_COMMAND_MOTION, vendor/server/src/map/enums/packet_c2s.h.
    // Emote request: UniqueNo u32, ActIndex u16, Number u8 (emote id), Mode u8,
    // Param u16 (vendor/server/src/map/packets/c2s/0x05d_motion.h GP_CLI_COMMAND_MOTION).
    pub const MOTION: u16 = 0x05D;

    // Header-only request for the map marker registration masks; answered by
    // s2c 0x063 type 6. The pinned reference sent it on each map change.
    pub const MAP_MARKERS: u16 = 0x114;

    // Battlefield request, kind 0 (vendor/server/src/map/packets/c2s/0x112_battlefield_req.h).
    // The pinned reference sends it once after every zone-in.
    pub const BATTLEFIELD_REQ: u16 = 0x112;

    // GP_CLI_COMMAND_EMOTE_LIST, vendor/server/src/map/enums/packet_c2s.h.
    // Header-only request for the job-emote/chair unlock flags; answered by
    // s2c 0x11A (vendor/server/src/map/packets/c2s/0x119_emote_list.h).
    pub const EMOTE_LIST: u16 = 0x119;
    // GP_CLI_COMMAND_JUMP and GP_CLI_COMMAND_SITCHAIR
    // (vendor/server/src/map/enums/packet_c2s.h).
    pub const JUMP: u16 = 0x11D;
    pub const SITCHAIR: u16 = 0x113;

    // The `/random` dice request. The pinned reference sent it for a bare
    // `/random` with one zero payload word, eight bytes in all.
    pub const DICE: u16 = 0x0A2;

    pub const CHAT: u16 = 0x0B5;

    // The `/volunteer` offer: the text alone, from offset 4
    // (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json).
    pub const VOLUNTEER: u16 = 0x01E;

    pub const SHOP_BUY: u16 = 0x083;

    // GP_CLI_COMMAND_SHOP_SELL_REQ, vendor/server/src/map/packets/c2s/0x084_shop_sell_req.h.
    // Sell appraisal: ItemNum u32, ItemNo u16, ItemIndex u8 (LOC_INVENTORY slot), padding u8.
    // The server answers with s2c SHOP_SELL (0x03D) carrying the unit sale price.
    pub const SHOP_SELL_REQ: u16 = 0x084;

    // GP_CLI_COMMAND_SHOP_SELL_SET, vendor/server/src/map/packets/c2s/0x085_shop_sell_set.h.
    // Confirms the appraised sale: SellFlag u16, padding u16. Must follow SHOP_SELL_REQ
    // (0x085_shop_sell_set.cpp requiresPriorPacket) and SellFlag must equal 1 (mustEqual).
    pub const SHOP_SELL_SET: u16 = 0x085;

    // Guild shop requests. vendor/server/src/map/packets/c2s/0x0aa_guild_buy.h and siblings;
    // the server only honours them after s2c GUILD_OPEN named the vendor
    // (guildShopNpc_ must be set). GUILD_BUY: ItemNo u16, PropertyItemIndex u8 (must be 0),
    // ItemNum u8. GUILD_SELL: the same fields, PropertyItemIndex is the inventory slot.
    // GUILD_BUYLIST and GUILD_SELLLIST carry no body and ask for the stock list.
    pub const GUILD_BUY: u16 = 0x0AA;
    pub const GUILD_BUYLIST: u16 = 0x0AB;
    pub const GUILD_SELL: u16 = 0x0AC;
    pub const GUILD_SELLLIST: u16 = 0x0AD;

    // GP_CLI_COMMAND_DUNGEON_PARAM, vendor/server/src/map/enums/packet_c2s.h: the
    // edited Maze tabula (crate::maze::commit_body). LSB has no handler.
    pub const DUNGEON_PARAM: u16 = 0x0D8;

    // GP_CLI_COMMAND_FISHING_2, vendor/server/src/map/enums/packet_c2s.h. The current
    // mini-game uses 0x110; 0x066 (GP_CLI_COMMAND_FISHING) is the pre-overhaul system,
    // aliased to the same struct server-side.
    pub const FISHING_2: u16 = 0x110;
    pub const FISHING: u16 = 0x066;

    pub const EQUIP_SET: u16 = 0x050;

    // GP_CLI_COMMAND_EQUIPSET_SET, vendor/server/src/map/enums/packet_c2s.h: a
    // whole equipment set in one packet.
    pub const EQUIPSET_SET: u16 = 0x051;

    /// GP_CLI_COMMAND_EQUIPSET_CHECK: the equipment set editor asks whether a chosen piece
    /// goes with the rest of the set. The answer is [`super::s2c::EQUIPSET_VALID`].
    pub const EQUIPSET_CHECK: u16 = 0x052;

    // Item search: u32 1, then the typed name, 72 bytes with the header. The
    // server answers s2c 0x049 with the item number of that name
    // (docs/action-shorthand-observations.json).
    pub const ITEM_SEARCH: u16 = 0x02C;

    // Style lock request: an item count byte, a mode byte
    // ([`super::style_lock`]), then the item list, 136 bytes with the header.
    // The reference sends a zero count for /lockstyle
    // (docs/action-shorthand-observations.json).
    pub const LOCK_STYLE: u16 = 0x053;

    // Open or close the player's Mog House to visitors: one mode byte
    // ([`super::myroom_open`]) and three zero bytes
    // (docs/mog-house-services-observations.json).
    pub const MYROOM_OPEN: u16 = 0x0CB;

    // Mog House Layout. Leaving the view sends a zero body
    // (docs/mog-house-services-observations.json). A placement sends the item,
    // slot, container, column, level, row and rotation
    // (docs/mog-layout-reference-observations-20261216.json).
    pub const MYROOM_LAYOUT: u16 = 0x0FA;

    // Mog House Layout Remove: the item, slot and container of a placed
    // furnishing (docs/mog-layout-reference-observations-20261216.json).
    pub const MYROOM_REMOVE: u16 = 0x0FB;
    /// Dresses a placed mannequin.
    /// vendor/server/src/map/packets/c2s/0x03b_subcontainer.h.
    pub const SUBCONTAINER: u16 = 0x03B;

    // Mog House Gardening, with the flowerpot's item, slot and container
    // (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
    // Sow and Feed add the added item and its slot and two container bytes.
    // Examine and Dry have no more. Empty adds one byte 1 and three zero bytes,
    // Harvest four zero bytes. The pinned FFXiMain builds Dry and Harvest
    // (functions 0x100f1010 and 0x100f0fb0); no packet of either was captured.
    pub const MYROOM_PLANT_SOW: u16 = 0x0FC;
    pub const MYROOM_PLANT_EXAMINE: u16 = 0x0FD;
    pub const MYROOM_PLANT_EMPTY: u16 = 0x0FE;
    pub const MYROOM_PLANT_DRY: u16 = 0x0FF;

    // GP_CLI_COMMAND_MYROOM_JOB, vendor/server/src/map/packets/c2s/0x100_myroom_job.h.
    // Mog House job change: MainJobIndex u8, SupportJobIndex u8 (0 = keep current).
    pub const MYROOM_JOB: u16 = 0x100;

    // GP_CLI_COMMAND_ITEM_STACK, vendor/server/src/map/packets/c2s/0x03a_item_stack.h.
    // "Sort" for a container: the server consolidates same-id partial stacks.
    // Payload is a single u32 Category = container id (LOC_INVENTORY = 0).
    pub const ITEM_STACK: u16 = 0x03A;

    // GP_CLI_COMMAND_ITEM_MOVE, vendor/server/src/map/packets/c2s/0x029_item_move.h.
    // Moves ItemNum of Category1/ItemIndex1 into Category2; ItemIndex2 < 82 targets
    // a same-id stack merge into that slot, anything larger lets the server pick a
    // free slot (0x029_item_move.cpp process).
    pub const ITEM_MOVE: u16 = 0x029;

    // GP_CLI_COMMAND_ITEM_DUMP, vendor/server/src/map/packets/c2s/0x028_item_dump.h.
    // Throws ItemNum of Category/ItemIndex away (retail "Drop"); inventory drops
    // land in the recycle bin when the server enables it (0x028_item_dump.cpp
    // process).
    pub const ITEM_DUMP: u16 = 0x028;

    // GP_CLI_COMMAND_FRAGMENTS, vendor/server/src/map/enums/packet_c2s.h.
    // Requests one fragment of the server message.
    pub const FRAGMENTS: u16 = 0x04B;

    // GP_CLI_COMMAND_PBX, vendor/server/src/map/packets/c2s/0x04d_pbx.h.
    // Delivery box sub-protocol; see [`crate::map::pbx`] for the Command bytes.
    pub const PBX: u16 = 0x04D;

    // GP_CLI_COMMAND_SCENARIOITEM, vendor/server/src/map/packets/c2s/
    // 0x064_scenarioitem.h — mark key items seen (full LookItemFlag bitset
    // for one table; the server ORs each set bit).
    pub const SCENARIO_ITEM: u16 = 0x064;

    pub const REQ_LOGOUT: u16 = 0x0E7;

    // Raises or lowers flags of the character's config word. Sent by the
    // pinned reference for `/autotarget`, `/anon`, `/away` and their kin
    // (docs/social-status-observations.json).
    pub const CONFIG_FLAGS: u16 = 0x0DC;

    // The chat filter word. Sent by the pinned reference for `/yellsw` and
    // when Config > Chat Filters closes with Say ON
    // (docs/option-command-observations.json).
    pub const CHAT_FILTERS: u16 = 0x0DB;

    // Registers the search comment. Sent by the pinned reference for
    // `/seacomup` (docs/social-status-observations.json).
    pub const SEARCH_COMMENT: u16 = 0x0E0;

    // Sent by the pinned reference for `/jobmasterdisp off` and `on`
    // (docs/option-command-observations.json) and at every zone entry
    // (docs/observation-readings-reference-implement-084c-w468-20261225.json).
    pub const JOB_MASTERY_DISPLAY: u16 = 0x11B;

    // Sent by the pinned reference after a full hold on Yes in the Vana'Bout
    // removal prompt (docs/vanabout-detail-hold-paired-observations-20261206-7bb2-p2.json).
    pub const REMOVE_OBJECTIVE: u16 = 0x10D;

    // GP_CLI_COMMAND_ROE_START and _CLAIM, vendor/server/src/map/enums/packet_c2s.h.
    // Same 8-byte layout as REMOVE_OBJECTIVE (docs/roe-data-sources-20261215.md
    // section 2): undertake an objective, and claim its rewards.
    pub const ROE_START: u16 = 0x10C;
    pub const ROE_CLAIM: u16 = 0x10E;

    // vendor/server/src/map/packets/c2s/0x0eb_reqsubmapnum.h GP_CLI_COMMAND_REQSUBMAPNUM.
    pub const REQSUBMAPNUM: u16 = super::event_query_wire::C2S_REQSUBMAPNUM;

    // GP_CLI_COMMAND_RECIPE, vendor/server/src/map/packets/c2s/0x058_recipe.h.
    // Event opcode 0x8C sends it; the server answers with s2c RECIPE (0x031).
    // The number collides with s2c ASSIST; different directions, intentional.
    pub const RECIPE: u16 = 0x058;

    // GP_CLI_COMMAND_FRIENDPASS, vendor/server/src/map/enums/packet_c2s.h.
    // Event opcodes 0x87/0x88 send it; the server answers with s2c FRIENDPASS
    // (0x059). The number collides with s2c JOB_INFO; different directions,
    // intentional.
    pub const FRIENDPASS: u16 = 0x01B;

    // GP_CLI_COMMAND_SUBMAPCHANGE, vendor/server/src/map/packets/c2s/
    // 0x0f2_submapchange.h. Sent whenever the client crosses into a different
    // sub-area within the current zone (State/SubMapNumber below); the server
    // assigns SubMapNumber to PChar->loc.boundary and saves it, so an unsent
    // change desyncs the next relog's restored interior
    // (0x0f2_submapchange.cpp process).
    pub const SUBMAPCHANGE: u16 = 0x0F2;

    // GP_CLI_COMMAND_TRACKING_LIST, vendor/server/src/map/packets/c2s/0x0f4_tracking_list.h.
    // Wide-scan list request: uint32 SendFlg (must be 1, `crate::map::tracking::SEND_FLG_REQUEST`).
    pub const TRACKING_LIST: u16 = 0x0F4;

    // GP_CLI_COMMAND_TRACKING_START, vendor/server/src/map/packets/c2s/0x0f5_tracking_start.h.
    // Begin tracking one entity: uint32 ActIndex.
    pub const TRACKING_START: u16 = 0x0F5;

    // GP_CLI_COMMAND_TRACKING_END, vendor/server/src/map/packets/c2s/0x0f6_tracking_end.h.
    // Stop tracking: uint32 padding (Dammy).
    pub const TRACKING_END: u16 = 0x0F6;

    // GP_CLI_COMMAND_BAZAAR_EXIT, vendor/server/src/map/packets/c2s/0x104_bazaar_exit.h.
    // Header-only: leaves the bazaar we are browsing. The server clears our
    // BazaarID, so it must be sent before browsing another one
    // (0x105_bazaar_list.cpp validate mustEqual BazaarID.id 0).
    pub const BAZAAR_EXIT: u16 = 0x104;

    // GP_CLI_COMMAND_BAZAAR_LIST, vendor/server/src/map/packets/c2s/0x105_bazaar_list.h.
    // View a PC's bazaar: UniqueNo u32, ActIndex u16, padding u16. Answered by
    // one s2c 0x105 per priced slot.
    pub const BAZAAR_LIST: u16 = 0x105;

    // GP_CLI_COMMAND_BAZAAR_BUY, vendor/server/src/map/packets/c2s/0x106_bazaar_buy.h.
    // Buy from the bazaar we are browsing: BazaarItemIndex u8, padding u8[3],
    // BuyNum u32 (validator range 1..=99).
    pub const BAZAAR_BUY: u16 = 0x106;

    // GP_CLI_COMMAND_BAZAAR_OPEN, vendor/server/src/map/packets/c2s/0x109_bazaar_open.h
    // (XiPackets world/client/0x0109). Header only: leaves the Set Prices list
    // with at least one priced item, which opens the bazaar to customers.
    pub const BAZAAR_OPEN: u16 = 0x109;

    // GP_CLI_COMMAND_COMBINE_ASK (XiPackets world/client/0x0096): a crystal
    // synthesis request. HashNo u8, padding u8, Crystal u16, CrystalIdx u8,
    // Items u8 (1..=8), ItemNo u16[8], TableNo u8[8], padding u16. Layout and
    // validation: docs/synthesis-observations.md "Wire formats".
    pub const COMBINE_ASK: u16 = 0x096;

    // GP_CLI_COMMAND_CHOCOBO_RACE_REQ: Param u32 (board or race selector),
    // Kind u32 (1 toteboard, 2 entrant list). Sizes read from the pinned
    // client's senders (Bead kuluu-next-f6s0.27.8.1).
    pub const CHOCOBO_RACE_REQ: u16 = 0x09B;

    // GP_CLI_COMMAND_BAZAAR_ITEMSET, vendor/server/src/map/packets/c2s/0x10a_bazaar_itemset.h
    // (XiPackets world/client/0x010A). ItemIndex u8, padding u8[3], Price u32.
    // Price 0 takes the item off sale; the validator caps it at 99,999,999.
    pub const BAZAAR_ITEMSET: u16 = 0x10A;

    // GP_CLI_COMMAND_BAZAAR_CLOSE, vendor/server/src/map/packets/c2s/0x10b_bazaar_close.h
    // (XiPackets world/client/0x010B). AllListClearFlg u32, always 0. Sent on
    // entry to Set Prices: the server closes the bazaar to customers and only
    // accepts BAZAAR_ITEMSET after it.
    pub const BAZAAR_CLOSE: u16 = 0x10B;

    // GP_CLI_COMMAND_INSPECT_MESSAGE, vendor/server/src/map/packets/c2s/0x0de_inspect_message.h
    // (XiPackets world/client/0x00DE). The bazaar comment: sInspectMessage
    // u8[123], padding u8. The server stores the first 120 bytes.
    pub const INSPECT_MESSAGE: u16 = 0x0DE;

    // GP_CLI_COMMAND_TROPHY_ENTRY, vendor/server/src/map/packets/c2s/0x041_trophy_entry.h.
    // Cast lots on a pool item: TrophyItemIndex u8, PropertyItemIndex u8,
    // padding u8[2]. The server rolls the number itself — the client sends no
    // lot value (0x041_trophy_entry.cpp process).
    pub const TROPHY_ENTRY: u16 = 0x041;

    // GP_CLI_COMMAND_TROPHY_ABSENCE, vendor/server/src/map/packets/c2s/0x042_trophy_absence.h.
    // Pass on a pool item: TrophyItemIndex u8, padding u8.
    pub const TROPHY_ABSENCE: u16 = 0x042;

    // GP_CLI_COMMAND_AUC, vendor/server/src/map/packets/c2s/0x04e_auc.h.
    // Auction house sub-protocol; command bytes: [`crate::decode::AuctionCommand`].
    pub const AUC: u16 = 0x04E;

    // GP_CLI_COMMAND_GROUP_LIST_REQ, vendor/server/src/map/packets/c2s/0x076_group_list_req.h.
    // Requests the full party table; the server answers with GROUP_TBL (0x0C8) +
    // GROUP_LIST (0x0DD) for every member. The retail client sends this on zone-in
    // to guarantee the party HUD gets a clean refresh.
    pub const GROUP_LIST_REQ: u16 = 0x076;

    // GP_CLI_COMMAND_GROUP_CHECKID: header only (reference capture `78 02 52 37`).
    // Asks for the party id; the server answers with s2c GROUP_CHECKID (0x0E1).
    pub const GROUP_CHECKID: u16 = 0x078;

    // /nominate and /propose: u8 5, then the argument text verbatim, NUL
    // padded to 4 bytes (reference capture, kuluu-next-1yjl.12).
    pub const POLL_PROPOSE: u16 = 0x0A0;

    // Full Map member positions, vendor/server/src/map/packets/c2s/0x0d2_map_group.h:
    // the client's zone id as a u32. The server answers one s2c 0x0A0 per member.
    pub const MAP_GROUP: u16 = 0x0D2;

    // /vote: u8 choice (0 for none), then the remembered proposer name NUL
    // terminated and padded to 4 bytes (reference capture, kuluu-next-1yjl.12).
    pub const POLL_VOTE: u16 = 0x0A1;
}

/// Search comment categories and subtypes shown by the Search > Edit Comment
/// menu. The row labels come from the recorded reference frames; the strings
/// are not stored in the game install.
pub mod search_comment {
    /// Genres in the order shown by the Options list.
    #[derive(
        Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
    )]
    pub enum Genre {
        #[default]
        ExpParty,
        BattleContent,
        MissionsAndQuests,
        Item,
        Linkshell,
        LookingForFriends,
        Others,
    }

    impl Genre {
        pub const ALL: [Genre; 7] = [
            Genre::ExpParty,
            Genre::BattleContent,
            Genre::MissionsAndQuests,
            Genre::Item,
            Genre::Linkshell,
            Genre::LookingForFriends,
            Genre::Others,
        ];

        pub fn index(self) -> usize {
            Genre::ALL
                .iter()
                .position(|genre| *genre == self)
                .unwrap_or(0)
        }

        pub fn from_index(index: usize) -> Option<Genre> {
            Genre::ALL.get(index).copied()
        }

        /// The genre in a comment's type, whose high digit counts the genres
        /// from 1. EXP Party (0x11) and Others (0x73) were captured.
        pub fn from_comment_type(kind: u32) -> Option<Genre> {
            Genre::from_index((kind as usize >> 4).checked_sub(1)?)
        }

        /// The subtype a genre without a subtype list stands for. Enter on such a
        /// genre opens the editor at once.
        pub fn only_subtype(self) -> Option<Subtype> {
            match self {
                Genre::LookingForFriends => Some(Subtype::SeekParty),
                Genre::Others => Some(Subtype::Other),
                _ => None,
            }
        }

        /// The comment type c2s 0x0E0 carries: the genre in the high digit and
        /// the subtype in the low digit, both counted from 1.
        pub fn comment_type(self, subtype: Subtype) -> u32 {
            (self.index() as u32 + 1) << 4 | (subtype.index() as u32 + 1)
        }

        pub fn label(self) -> &'static str {
            match self {
                Genre::ExpParty => "EXP Party",
                Genre::BattleContent => "Battle Content",
                Genre::MissionsAndQuests => "Missions & Quests",
                Genre::Item => "Item",
                Genre::Linkshell => "Linkshell",
                Genre::LookingForFriends => "Looking for Friends",
                Genre::Others => "Others",
            }
        }

        /// The genre that the first word of `/seacomup` names, in any case
        /// (docs/charts/packet-requests-not-sent.md#search-comment-types).
        pub fn from_command_word(word: &str) -> Option<Genre> {
            const WORDS: [&str; 7] = [
                "expparty",
                "battlecontent",
                "mission&quest",
                "item",
                "linkshell",
                "lookingforfriends",
                "others",
            ];
            let row = WORDS.iter().position(|w| w.eq_ignore_ascii_case(word))?;
            Genre::from_index(row)
        }
    }

    /// Subtypes in the order shown by the Search list. The variants carry the
    /// EXP Party names; Item and Linkshell show other rows in the same places.
    #[derive(
        Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
    )]
    pub enum Subtype {
        #[default]
        SeekParty,
        FindMember,
        Other,
    }

    impl Subtype {
        pub const ALL: [Subtype; 3] = [Subtype::SeekParty, Subtype::FindMember, Subtype::Other];

        pub fn index(self) -> usize {
            Subtype::ALL
                .iter()
                .position(|subtype| *subtype == self)
                .unwrap_or(0)
        }

        pub fn from_index(index: usize) -> Option<Subtype> {
            Subtype::ALL.get(index).copied()
        }

        /// The row of `genre`'s list. The Item and Linkshell words follow the help
        /// lines of the install; their drawn words were not observed.
        pub fn label(self, genre: Genre) -> &'static str {
            match (self, genre) {
                (Subtype::SeekParty, Genre::Item) => "Sell",
                (Subtype::FindMember, Genre::Item) => "Buy",
                (Subtype::SeekParty, Genre::Linkshell) => "Seek Linkshell",
                (Subtype::SeekParty, _) => "Seek Party",
                (Subtype::FindMember, _) => "Find Member",
                (Subtype::Other, _) => "Other",
            }
        }
    }

    /// The menu path or slash command that issued a search comment.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
    pub enum Origin {
        /// `/seacomup`, with the genre and subtype it names.
        Slash { genre: Genre, subtype: Subtype },
        /// Search > Edit Comment with the chosen genre and subtype.
        Menu { genre: Genre, subtype: Subtype },
    }

    impl Origin {
        pub fn comment_type(self) -> u32 {
            let (Origin::Slash { genre, subtype } | Origin::Menu { genre, subtype }) = self;
            genre.comment_type(subtype)
        }
    }
}

/// Wide-scan (tracking) State bytes shared by the s2c 0x0F5/0x0F6 decoders and
/// the c2s 0x0F4 request flag.
pub mod tracking {
    // GP_TRACKING_POS_STATE, vendor/server/src/map/packets/s2c/0x0f5_tracking_pos.h.
    pub mod pos_state {
        pub const NONE: u8 = 0;
        pub const START: u8 = 1;
        pub const LOSE: u8 = 2;
        pub const END: u8 = 3;
    }

    // GP_TRACKING_STATE, vendor/server/src/map/packets/s2c/0x0f6_tracking_state.h.
    pub mod list_state {
        pub const NONE: u8 = 0x00;
        pub const LIST_START: u8 = 0x01;
        pub const LIST_END: u8 = 0x02;
        pub const END: u8 = 0x03;
        pub const ERR_ETC: u8 = 0x0A;
    }

    /// c2s 0x0F4 SendFlg must equal 1 to request the wide-scan list
    /// (vendor/server/src/map/packets/c2s/0x0f4_tracking_list.h SendFlg).
    pub const SEND_FLG_REQUEST: u32 = 1;

    // s2c 0x0F4 packed Type = objtype/2
    // (vendor/server/src/map/packets/s2c/0x0f4_tracking_list.cpp). The reference
    // names npc/mob rows from its zone name list by ActIndex and a CHAR row
    // from sName, and lists no row without that name
    // (docs/hud-audit-static-answers-implement-2d89-w136-20261228.json).
    pub mod kind {
        pub const CHAR: u8 = 0;
        pub const NPC: u8 = 1;
        pub const MOB: u8 = 2;
    }
}

/// c2s 0x0F2 SUBMAPCHANGE wire vocabulary
/// (vendor/server/src/map/packets/c2s/0x0f2_submapchange.h).
pub mod submap {
    /// GP_CLI_COMMAND_SUBMAPCHANGE_STATE (0x0f2_submapchange.h). `Event` requires
    /// an active `currentEvent` server-side (GP_CLI_COMMAND_SUBMAPCHANGE::validate)
    /// so ordinary free-roam sub-area crossings always send `General`.
    pub mod state {
        pub const GENERAL: u16 = 0x01;
        pub const EVENT: u16 = 0x02;
    }

    /// Retail clamps a negative ("no sub-area") boundary to 0 on the wire.
    pub const NO_SUB_AREA: u16 = 0;
}

/// Delivery box ("post box") wire vocabulary shared by c2s 0x04D and s2c 0x04B.
pub mod pbx {
    // GP_CLI_COMMAND_PBX_COMMAND, vendor/server/src/map/packets/c2s/0x04d_pbx.h.
    pub mod command {
        pub const WORK: u8 = 0x01;
        pub const SET: u8 = 0x02;
        pub const SEND: u8 = 0x03;
        pub const CANCEL: u8 = 0x04;
        pub const CHECK: u8 = 0x05;
        pub const RECV: u8 = 0x06;
        pub const CONFIRM: u8 = 0x07;
        pub const ACCEPT: u8 = 0x08;
        pub const REJECT: u8 = 0x09;
        pub const GET: u8 = 0x0A;
        pub const CLEAR: u8 = 0x0B;
        pub const QUERY: u8 = 0x0C;
        pub const DELI_OPEN: u8 = 0x0D;
        pub const POST_OPEN: u8 = 0x0E;
        pub const POST_CLOSE: u8 = 0x0F;
    }

    // GP_CLI_COMMAND_PBX_BOXNO, vendor/server/src/map/packets/c2s/0x04d_pbx.h.
    pub mod boxno {
        pub const NONE: i8 = -1;
        pub const INCOMING: i8 = 1;
        pub const OUTGOING: i8 = 2;
    }

    // s2c 0x04B Result byte, vendor/server/src/map/packets/s2c/0x04b_pbx_result.cpp
    // and utils/dboxutils.cpp push sites. OK/PENDING form the dual-push pattern
    // (the server answers most commands twice: Result=PENDING then Result=OK).
    pub mod result {
        pub const OK: u8 = 0x01;
        pub const PENDING: u8 = 0x02;
        /// TakeItemFromCell with a full inventory (dboxutils.cpp dboxutils::TakeItemFromCell).
        pub const INVENTORY_FULL: u8 = 0xB9;
        /// TakeItemFromCell transaction failure (dboxutils.cpp std::runtime_error).
        pub const TAKE_FAILED: u8 = 0xBA;
        /// SendNewItems/ReturnToSender transaction failure (dboxutils.cpp std::runtime_error,616).
        pub const DB_ERROR: u8 = 0xEB;
        /// Recipient check: the pinned client prints "try again" for it
        /// (docs/charts/session-unanswered-requests.md).
        pub const TRY_LATER: u8 = 0xFA;
        /// Recipient check: the pinned client prints "service unavailable".
        pub const SERVICE_UNAVAILABLE: u8 = 0xF9;
        /// ConfirmNameBeforeSending: recipient account not found (dboxutils.cpp dboxutils::ConfirmNameBeforeSending).
        pub const NO_SUCH_CHAR: u8 = 0xFB;
        /// Recipient's inflight queue at capacity (dboxutils.cpp dboxutils::SendConfirmation,582-583).
        pub const RECIPIENT_FULL: u8 = 0xFE;
        /// CancelSendingItem fallback, pushed as -1: "Delivery orders are
        /// currently backlogged." (dboxutils.cpp std::runtime_error).
        pub const BACKLOGGED: u8 = 0xFF;
    }

    // GP_POST_BOX_STATE::Stat values, vendor/server/src/map/packets/s2c/
    // 0x04b_pbx_result.cpp GP_SERV_COMMAND_PBX_RESULT::GP_SERV_COMMAND_PBX_RESULT.
    pub mod stat {
        /// Outgoing item staged in a slot, not yet dispatched (Set).
        pub const STAGED: u32 = 0x01;
        /// Outgoing item dispatched (Send / isSent).
        pub const SENT: u32 = 0x03;
        /// Cancel with message 0x02 (partial cancel state).
        pub const CANCEL_PENDING: u32 = 0x04;
        /// Outgoing item whose dispatch was canceled (back to sendable).
        pub const CANCELED: u32 = 0x05;
        /// Incoming item sitting in the inbox.
        pub const INCOMING: u32 = 0x07;
    }

    /// PostWorkNo slot range on both boxes (LSB PacketValidator range 0..8).
    pub const SLOT_COUNT: usize = 8;
}

// LSB CONTAINER_ID, vendor/server/src/map/item_container.h CONTAINER_ID LOC_INVENTORY.
pub mod container {
    pub const LOC_INVENTORY: u8 = 0;
    pub const LOC_MOGSAFE: u8 = 1;
    pub const LOC_STORAGE: u8 = 2;
    pub const LOC_TEMPITEMS: u8 = 3;
    pub const LOC_MOGLOCKER: u8 = 4;
    pub const LOC_MOGSATCHEL: u8 = 5;
    pub const LOC_MOGSACK: u8 = 6;
    pub const LOC_MOGCASE: u8 = 7;
    pub const LOC_WARDROBE: u8 = 8;
    pub const LOC_MOGSAFE2: u8 = 9;
    pub const LOC_WARDROBE2: u8 = 10;
    pub const LOC_WARDROBE3: u8 = 11;
    pub const LOC_WARDROBE4: u8 = 12;
    pub const LOC_WARDROBE5: u8 = 13;
    pub const LOC_WARDROBE6: u8 = 14;
    pub const LOC_WARDROBE7: u8 = 15;
    pub const LOC_WARDROBE8: u8 = 16;
    pub const LOC_RECYCLEBIN: u8 = 17;

    /// vendor/server/src/map/item_container.h CONTAINER_ID MAX_CONTAINER_ID.
    pub const MAX_CONTAINER_ID: u8 = LOC_RECYCLEBIN + 1;

    /// The container ids a c2s packet may name
    /// (vendor/server/src/map/packets/c2s/validation.cpp
    /// PacketValidator::isValidContainer).
    pub fn is_valid(id: u8) -> bool {
        id < MAX_CONTAINER_ID
    }

    /// Retail bag names as the item window shows them.
    pub fn name(id: u8) -> Option<&'static str> {
        Some(match id {
            LOC_INVENTORY => "Inventory",
            LOC_MOGSAFE => "Mog Safe",
            LOC_STORAGE => "Storage",
            LOC_TEMPITEMS => "Temporary",
            LOC_MOGLOCKER => "Mog Locker",
            LOC_MOGSATCHEL => "Mog Satchel",
            LOC_MOGSACK => "Mog Sack",
            LOC_MOGCASE => "Mog Case",
            LOC_WARDROBE => "Mog Wardrobe",
            LOC_MOGSAFE2 => "Mog Safe 2",
            LOC_WARDROBE2 => "Mog Wardrobe 2",
            LOC_WARDROBE3 => "Mog Wardrobe 3",
            LOC_WARDROBE4 => "Mog Wardrobe 4",
            LOC_WARDROBE5 => "Mog Wardrobe 5",
            LOC_WARDROBE6 => "Mog Wardrobe 6",
            LOC_WARDROBE7 => "Mog Wardrobe 7",
            LOC_WARDROBE8 => "Mog Wardrobe 8",
            LOC_RECYCLEBIN => "Recycle Bin",
            _ => return None,
        })
    }

    /// Only equipment/weapons may enter a wardrobe
    /// (vendor/server/src/map/packets/c2s/0x029_item_move.cpp isValidMovement).
    pub fn is_wardrobe(id: u8) -> bool {
        id == LOC_WARDROBE || (LOC_WARDROBE2..=LOC_WARDROBE8).contains(&id)
    }
}

// LSB ITEMID::GIL, vendor/server/src/map/items.h — never movable between
// containers (0x029_item_move.cpp isValidMovement).
pub const GIL_ITEM_NO: u16 = 65535;

pub mod reqlogout {

    pub mod mode {

        pub const TOGGLE: u16 = 0x00;

        pub const LOGOUT_ON: u16 = 0x01;

        pub const OFF: u16 = 0x02;

        pub const SHUTDOWN_ON: u16 = 0x03;
    }

    pub mod kind {

        pub const LOGOUT: u16 = 0x01;

        pub const SHUTDOWN: u16 = 0x03;
    }
}

pub mod action_id {
    pub const TALK: u16 = 0x00;
    pub const ATTACK: u16 = 0x02;
    pub const CAST_MAGIC: u16 = 0x03;
    pub const ATTACK_OFF: u16 = 0x04;
    pub const HELP: u16 = 0x05;
    pub const WEAPONSKILL: u16 = 0x07;
    pub const JOB_ABILITY: u16 = 0x09;
    pub const ASSIST: u16 = 0x0C;
    pub const FISH: u16 = 0x0E;
    pub const CHANGE_TARGET: u16 = 0x0F;
    pub const SHOOT: u16 = 0x10;
}

pub mod eventucoff_mode {
    // GP_SERV_COMMAND_EVENTUCOFF_MODE, vendor/server/src/map/packets/s2c/0x052_eventucoff.h.
    // CancelEvent packs the cancelled event id in the high bits
    // (0x052_eventucoff.cpp GP_SERV_COMMAND_EVENTUCOFF::GP_SERV_COMMAND_EVENTUCOFF), so match on the low byte.
    pub const MODE_MASK: u32 = 0xFF;
    /// The ack both c2s event-end process() functions push after handling a
    /// tag; clears the client's pending flag (0x05b_eventend.cpp,
    /// 0x05c_eventendxzy.cpp GP_CLI_COMMAND_EVENTEND*::process).
    pub const EVENT_RECV_PENDING: u32 = 1;
    /// Case 0: the plain release. It re-enables event cancellation.
    pub const RELEASE: u32 = 0;
    pub const CANCEL_EVENT: u32 = 2;
    /// Case 3: clear the client's open numeric or string input wait. The
    /// 0x060 PASSWARDS reply sends it after OnEventUpdate.
    pub const CANCEL_INPUT: u32 = 3;
    pub const FISHING: u32 = 4;
}

/// c2s 0x02C ITEM_SEARCH body.
pub mod item_search {
    /// The first body word in every request the reference sent.
    pub const REQUEST_WORD: u32 = 1;
    /// Bytes for the name after the request word; the last stays zero.
    pub const NAME_LEN: usize = 64;
}

/// Mode byte of c2s 0x0CB MYROOM_OPEN, as the reference sent it for the Open
/// Mog and Close Mog rows.
pub mod myroom_open {
    pub const OPEN: u8 = 1;
    pub const CLOSE: u8 = 2;
}

/// The second floor remodel request of c2s 0x0CB MYROOM_OPEN
/// (vendor/server/src/map/packets/c2s/0x0cb_myroom_is.h
/// GP_CLI_COMMAND_MYROOM_IS_KIND and GP_CLI_COMMAND_MYROOM_IS_PARAM2).
pub mod myroom_remodel {
    pub const KIND: u8 = 5;
    /// The Param1 byte the reference sent with [`KIND`]; Open and Close send 0.
    pub const PARAM1: u8 = 1;
    pub const SANDORIAN: u16 = 615;
    pub const BASTOKAN: u16 = 616;
    pub const WINDURSTIAN: u16 = 617;
    pub const MOG_PATIO: u16 = 618;
    /// The key item that makes the Mog Patio style selectable.
    pub const PATIO_KEY_ITEM: u16 = 3051;
}

/// Mode byte of c2s 0x053 LOCK_STYLE, as the reference sent it for
/// `/lockstyle off`, `/lockstyle` and `/lockstyle on`.
pub mod style_lock {
    pub const OFF: u8 = 0;
    /// Turns the lock on without a status line; the server answers nothing.
    /// The reference sent it for `/lockstyle on` while its own state was on,
    /// and at each zone entry while that state was on
    /// (docs/slash-command-november-retrial-observations.json).
    pub const ON_SILENT: u8 = 1;
    pub const QUERY: u8 = 2;
    /// The item entries of an equipment set, as `/lockstyleset N` sent them.
    pub const SET: u8 = 3;
    pub const ON: u8 = 4;
    /// Bytes after the header.
    pub const BODY_LEN: usize = 132;
    /// One item entry: index, equip kind, container, pad, item number, pad.
    pub const ENTRY_LEN: usize = 8;
    /// The equip slots a set's style covers, main to feet.
    pub const ITEM_COUNT: usize = 9;

    /// s2c 0x11B: the Style Lock mode, one u32 after the header. The reference
    /// read it into Config Misc. 3 and sent no reply
    /// (docs/lock-bundle-ak76-paired-observations-w103-20261203.json style-lock-0x11b).
    /// LSB defines no packet of this number, so it is not in [`super::s2c`].
    pub const S2C_STATE: u16 = 0x11B;

    /// Decodes the body of s2c 0x11B: byte 0 is 0 for Normal and 1 for
    /// Static. Other values were not observed and decode to `None`.
    pub fn decode_state(body: &[u8]) -> Option<bool> {
        match body.first()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_observed_packets_decode_to_normal_and_static() {
            assert_eq!(decode_state(&[0, 0, 0, 0]), Some(false));
            assert_eq!(decode_state(&[1, 0, 0, 0]), Some(true));
            assert_eq!(decode_state(&[2, 0, 0, 0]), None);
            assert_eq!(decode_state(&[]), None);
        }
    }
}

/// Who a c2s 0x0A0 proposal addresses (docs/charts/packet-request-bytes.md).
pub mod poll_audience {
    pub const PARTY: u8 = 1;
    pub const LINKSHELL: u8 = 2;
    pub const LINKSHELL2: u8 = 3;
    pub const SAY: u8 = 5;
    pub const SHOUT: u8 = 6;
}

/// Emote wire vocabulary shared by c2s 0x05D MOTION and s2c 0x05A MOTIONMES.
pub mod emote {
    // EmoteMode, vendor/server/src/map/enums/emote.h.
    pub mod mode {
        pub const ALL: u8 = 0;
        pub const TEXT: u8 = 1;
        pub const MOTION: u8 = 2;
    }

    // Emote ids referenced by name in code; the full table is the build-time
    // scrape of vendor/server/src/map/enums/emote.h
    // (`ffxi_vocab::emote_names::EMOTES`), and `pinned_ids_match_scraped_table`
    // guards these against it.
    pub const BELL: u8 = 73;
    pub const JOB: u8 = 74;
    /// The Param the client writes for an emote whose id fixes it. `/bell` and
    /// `/jobemote` take theirs from the argument, and every other emote sends 0
    /// (docs/charts/packet-request-bytes.md).
    pub const fn fixed_param(id: u8) -> Option<u16> {
        match id {
            43 => Some(1),
            65..=68 => Some(id as u16 - 63),
            96 => Some(0x35),
            _ => None,
        }
    }
    /// Server-initiated only ("Only used for HELM", emote.h) — no retail slash
    /// command, so keep them out of slash aliases and the emote-list menu.
    pub const HELM_ONLY: [u8; 3] = [40, 41, 42];

    /// /bell note Param range (vendor/server/src/map/packets/c2s/
    /// 0x05d_motion.cpp GP_CLI_COMMAND_MOTION::process: `Param < 0x06 || Param > 0x1e` is rejected).
    pub const BELL_NOTE_MIN: u16 = 0x06;
    pub const BELL_NOTE_MAX: u16 = 0x1E;
    /// The note a bare `/bell` rings: C4, Param 6 in the note table.
    pub const BELL_DEFAULT_NOTE: u16 = 6;

    /// Semitones of C, D, E, F, G, A and B above the C that starts their octave.
    const WHITE_KEYS: [u16; 7] = [0, 2, 4, 5, 7, 9, 11];
    /// Semitones of the keys between them.
    const BLACK_KEYS: [u16; 5] = [1, 3, 6, 8, 10];
    const OCTAVE: u16 = 12;
    /// C5, the highest bell note, in semitones above C3, the lowest.
    const BELL_TOP: u16 = 2 * OCTAVE;
    // The request Param numbers the keys in four groups: the white keys C4 to C5, the black keys
    // between them, the white keys C3 to B3, then the black keys between those.
    const BELL_UPPER_BLACK: u16 = BELL_NOTE_MIN + WHITE_KEYS.len() as u16 + 1;
    const BELL_LOWER_WHITE: u16 = BELL_UPPER_BLACK + BLACK_KEYS.len() as u16;
    const BELL_LOWER_BLACK: u16 = BELL_LOWER_WHITE + WHITE_KEYS.len() as u16;

    /// The wire Param of a bell note, given in semitones above C3.
    fn bell_param(semitone: u16) -> Option<u16> {
        let (octave, key) = (semitone / OCTAVE, semitone % OCTAVE);
        let place = |keys: &[u16]| keys.iter().position(|k| *k == key).map(|at| at as u16);
        let (white, black) = match octave {
            _ if semitone == BELL_TOP => return Some(BELL_UPPER_BLACK - 1),
            0 => (BELL_LOWER_WHITE, BELL_LOWER_BLACK),
            1 => (BELL_NOTE_MIN, BELL_UPPER_BLACK),
            _ => return None,
        };
        place(&WHITE_KEYS)
            .map(|at| white + at)
            .or_else(|| place(&BLACK_KEYS).map(|at| black + at))
    }

    /// Resolve a `/bell` word to its wire Param, ignoring ASCII case. A word is a letter, an
    /// octave digit and an optional `+` (sharp) or `-` (flat), for a pitch from C3 to C5, or a
    /// digit from 1 to 8 for a white key from C4 up.
    pub fn bell_note_param(arg: &str) -> Option<u16> {
        let (letter, octave, shift) = match *arg.as_bytes() {
            [digit @ b'1'..=b'8'] => return Some(BELL_NOTE_MIN + u16::from(digit - b'1')),
            [letter, octave] => (letter, octave, 0),
            [letter, octave, b'+'] => (letter, octave, 1),
            [letter, octave, b'-'] => (letter, octave, -1),
            _ => return None,
        };
        let degree = b"CDEFGAB"
            .iter()
            .position(|l| *l == letter.to_ascii_uppercase())?;
        let octave = u16::from(octave.checked_sub(b'3')?);
        let natural = octave.checked_mul(OCTAVE)? + WHITE_KEYS[degree];
        bell_param(natural.checked_add_signed(shift)?)
    }

    /// /jobemote Param = job id + 0x1E, so WAR(1) → 0x1F
    /// (vendor/server/src/map/packets/c2s/0x05d_motion.cpp GP_CLI_COMMAND_MOTION::process checks
    /// `jobs.unlocked & (1 << (Param - 0x1E))`).
    pub const JOB_PARAM_BASE: u16 = 0x1F;

    /// s2c MesNum for a job emote = 74 + (Param - 0x1F), giving 74..=95
    /// (vendor/server/src/map/packets/s2c/0x05a_motionmes.cpp GP_SERV_COMMAND_MOTIONMES::GP_SERV_COMMAND_MOTIONMES; the 22-job
    /// span WAR..RUN mirrors the 0x11A jobemotes_t bitfield).
    pub const JOB_MESNUM_BASE: u16 = 74;
    pub const JOB_MESNUM_MAX: u16 = 95;
}

pub mod chat_kind {
    pub const SAY: u8 = 0;
    pub const SHOUT: u8 = 1;
    pub const TELL: u8 = 3;
    pub const PARTY: u8 = 4;
    pub const LINKSHELL: u8 = 5;
    pub const SYSTEM_1: u8 = 6;
    pub const SYSTEM_2: u8 = 7;
    pub const EMOTION: u8 = 8;
    pub const NS_SAY: u8 = 13;
    pub const NS_SHOUT: u8 = 14;
    pub const NS_PARTY: u8 = 15;
    pub const NS_LINKSHELL: u8 = 16;
    pub const YELL: u8 = 26;
    pub const LINKSHELL2: u8 = 27;
    pub const NS_LINKSHELL2: u8 = 28;
    pub const SYSTEM_3: u8 = 29;
    pub const UNITY: u8 = 33;
    pub const ASSIST_J: u8 = 34;
    pub const ASSIST_E: u8 = 35;
}

/// The report types of [`c2s::GM_CALL`].
pub mod support_report {
    /// The questions read, without a call.
    pub const VISIT: u8 = 1;
    pub const CALL: u8 = 2;
    pub const NOTICE: u8 = 3;
}

pub mod s2c {
    /// One part of a GM's answer to a call.
    pub const GM_ANSWER: u16 = 0x0B6;
    pub const CONQUEST: u16 = 0x05E;
    // GP_SERV_COMMAND_DUNGEON, vendor/server/src/map/packets/s2c/0x0ad_dungeon.h:
    // the Maze voucher and rune unlock sets.
    pub const DUNGEON: u16 = 0x0AD;
    // GP_SERV_COMMAND_COMBINE_ANS, vendor/server/src/map/packets/s2c/0x06f_combine_ans.h:
    // the crafter's own synthesis result.
    pub const COMBINE_ANS: u16 = 0x06F;
    // GP_SERV_COMMAND_COMBINE_INF, vendor/server/src/map/packets/s2c/0x070_combine_inf.h:
    // another player's synthesis result, sent to the players near the crafter.
    pub const COMBINE_INF: u16 = 0x070;
    // GP_SERV_COMMAND_INFLUENCE, vendor/server/src/map/packets/s2c/0x071_influence_campaign.h.
    pub const INFLUENCE: u16 = 0x071;
    pub const ENTERZONE: u16 = 0x008;
    pub const MESSAGE: u16 = 0x009;
    pub const LOGIN: u16 = 0x00A;
    pub const LOGOUT: u16 = 0x00B;
    pub const CHAR_PC: u16 = 0x00D;
    pub const CHAR_NPC: u16 = 0x00E;
    // The objective utility: countdown box, progress rows, help line and fence
    // (docs/objective-utility-0x075-observations-20261201.json).
    pub const BATTLEFIELD: u16 = 0x075;
    // vendor/server/src/map/packets/s2c/0x069_chocobo_racing.h
    pub const CHOCOBO_RACING: u16 = 0x069;
    // vendor/server/src/map/packets/s2c/0x073_chocobo_toteboard.h
    pub const CHOCOBO_TOTEBOARD: u16 = 0x073;
    // vendor/server/src/map/packets/s2c/0x074_chocobo_list.h
    pub const CHOCOBO_LIST: u16 = 0x074;
    // GP_SERV_COMMAND_ENTITY_VIS, vendor/server/src/map/packets/s2c/0x077_entity_vis.h.
    pub const ENTITY_VIS: u16 = 0x077;

    pub const CHAR_STATUS: u16 = 0x037;

    // GP_SERV_COMMAND_EFFECT, vendor/server/src/map/packets/s2c/0x030_effect.h.
    pub const EFFECT: u16 = 0x030;

    // GP_SERV_COMMAND_DIG, vendor/server/src/map/packets/s2c/0x02f_dig.h.
    pub const DIG: u16 = 0x02F;

    // GP_SERV_COMMAND_SCHEDULOR, vendor/server/src/map/packets/s2c/0x038_schedulor.h.
    pub const SCHEDULOR: u16 = 0x038;

    // GP_SERV_COMMAND_MAPSCHEDULOR, vendor/server/src/map/packets/s2c/0x039_mapschedulor.h.
    pub const MAP_SCHEDULOR: u16 = 0x039;

    // GP_SERV_COMMAND_MAGICSCHEDULOR, vendor/server/src/map/packets/s2c/0x03a_magicschedulor.h.
    pub const MAGIC_SCHEDULOR: u16 = 0x03A;

    // GP_SERV_COMMAND_JOB_INFO, vendor/server/src/map/packets/s2c/0x01b_job_info.h.
    // Per-job levels + unlocked-jobs bitmask for the self character.
    pub const JOB_INFO: u16 = 0x01B;

    // GP_SERV_COMMAND_OPENMOGMENU, vendor/server/src/map/packets/s2c/0x02e_openmogmenu.h.
    // Header-only: tells the client to open the Mog House menu.
    pub const OPENMOGMENU: u16 = 0x02E;

    // GP_SERV_COMMAND_CLISTATUS, vendor/server/src/map/packets/s2c/0x061_clistatus.h.
    // Self-character stat block: HP/MP max, base+gear stats, attack/defense, resists, iLv.
    pub const CLISTATUS: u16 = 0x061;

    // GP_SERV_COMMAND_CLISTATUS2, vendor/server/src/map/packets/s2c/0x062_clistatus2.h.
    // Self-character skill table: combat, magic, and craft skill levels.
    pub const CLISTATUS2: u16 = 0x062;

    // GP_SERV_COMMAND_ITEM_TRADE_REQ / _RES / _LIST / _MYLIST,
    // vendor/server/src/map/packets/s2c/0x021-0x025. Player trade: a request,
    // a state change, and partner (0x023) or own (0x025) slot updates.
    pub const ITEM_TRADE_REQ: u16 = 0x021;
    pub const ITEM_TRADE_RES: u16 = 0x022;
    pub const ITEM_TRADE_LIST: u16 = 0x023;
    pub const ITEM_TRADE_MYLIST: u16 = 0x025;

    // GP_SERV_COMMAND_CURRENCIES_1 / _2, vendor/server/src/map/packets/s2c/0x113_currencies_1.h
    // and 0x118_currencies_2.h. Currency totals for the Currencies windows.
    pub const CURRENCIES_1: u16 = 0x113;
    pub const CURRENCIES_2: u16 = 0x118;

    // GP_SERV_COMMAND_ROE_ACTIVELOG, vendor/server/src/map/packets/s2c/
    // 0x111_roe_activelog.h. The whole Records of Eminence log.
    pub const ROE_ACTIVELOG: u16 = 0x111;

    // GP_SERV_COMMAND_UNITY and _ROE_LOG, vendor/server/src/map/packets/s2c/
    // 0x110_unity.h and 0x112_roe_log.h. Sparks, Deeds and Plaudits,
    // and one page of the completed-objective bit set.
    pub const ROE_UNITY: u16 = 0x110;
    pub const ROE_LOG: u16 = 0x112;

    // GP_SERV_COMMAND_FISH, vendor/server/src/map/enums/packet_s2c.h. Sent to start
    // the fishing mini-game with the hooked fish's stats.
    pub const FISH: u16 = 0x115;

    pub const CHAT: u16 = 0x017;

    // GP_SERV_COMMAND_MOTIONMES, vendor/server/src/map/enums/packet_s2c.h.
    // Emote broadcast (vendor/server/src/map/packets/s2c/0x05a_motionmes.h).
    pub const MOTIONMES: u16 = 0x05A;
    /// GP_SERV_COMMAND_JUMP: another player, or this one, used `/jump`.
    pub const JUMP: u16 = 0x11E;

    // GP_SERV_COMMAND_ASSIST, vendor/server/src/map/enums/packet_s2c.h.
    // Server-pushed retarget: the answer to a c2s ASSIST request and to every
    // other server-side target change (vendor/server/src/map/packets/s2c/
    // 0x058_assist.h, [`crate::decode::Assist`]).
    pub const ASSIST: u16 = 0x058;

    // GP_SERV_COMMAND_EMOTE_LIST, vendor/server/src/map/enums/packet_s2c.h.
    // Job-emote (u32) + chair (u16) unlock bitfields
    // (vendor/server/src/map/packets/s2c/0x11a_emote_list.h).
    pub const EMOTE_LIST: u16 = 0x11A;

    pub const ITEM_MAX: u16 = 0x01C;

    pub const ITEM_SAME: u16 = 0x01D;

    pub const ITEM_NUM: u16 = 0x01E;

    pub const ITEM_LIST: u16 = 0x01F;
    // Answer to c2s 0x02C: u32 item number (0 for no such name), then the
    // name as sent.
    pub const ITEM_SEARCH_RESULT: u16 = 0x049;

    pub const ITEM_ATTR: u16 = 0x020;
    // GP_SERV_COMMAND_ITEM_SUBCONTAINER, the gear of a placed mannequin.
    pub const ITEM_SUBCONTAINER: u16 = 0x026;

    pub const BATTLE2: u16 = 0x028;

    pub const BATTLE_MESSAGE: u16 = 0x029;
    pub const EVENT: u16 = 0x032;
    pub const EVENTSTR: u16 = 0x033;
    pub const EVENTNUM: u16 = 0x034;

    pub const BATTLE_MESSAGE2: u16 = 0x02D;

    pub const SHOP_LIST: u16 = 0x03C;

    // GP_SERV_COMMAND_SHOP_SELL, vendor/server/src/map/packets/s2c/0x03d_shop_sell.h.
    // Reply to c2s SHOP_SELL_REQ: Price u32 (per unit), PropertyItemIndex u8 (inventory
    // slot), Type u8 (0 = appraisal, 0x03d_shop_sell.cpp), padding u16, Count u32.
    pub const SHOP_SELL: u16 = 0x03D;

    pub const SHOP_OPEN: u16 = 0x03E;

    // Reply to a completed c2s SHOP_BUY: shop row index u16, two zero bytes,
    // count u32 (docs/shop-transaction-observations.json).
    pub const SHOP_BUY: u16 = 0x03F;

    // GP_SERV_COMMAND_SHOP_CLOSE: the server discards the open NPC shop's
    // stock list and the window returns to its Buy/Sell menu. Four unread
    // padding bytes (docs/packet-handlers-paired-observations-20261205-survey-131d-w25.json).
    pub const SHOP_CLOSE: u16 = 0x040;

    // Guild shop replies, vendor/server/src/map/packets/s2c/0x082_guild_buy.h through
    // 0x086_guild_open.h. GUILD_BUY and GUILD_SELL: ItemNo u16, Count u8 (stock now
    // held), Trade i8 (units moved; negative refuses). GUILD_BUYLIST and GUILD_SELLLIST:
    // 30 rows of ItemNo u16, Count u8, Max u8, Price i32, then Count u8 and Stat u8.
    // GUILD_OPEN: Stat u8 (0 open, 1 closed, 2 holiday), 3 padding bytes, Time u32.
    pub const GUILD_BUY: u16 = 0x082;
    pub const GUILD_BUYLIST: u16 = 0x083;
    pub const GUILD_SELL: u16 = 0x084;
    pub const GUILD_SELLLIST: u16 = 0x085;
    pub const GUILD_OPEN: u16 = 0x086;

    // GP_SERV_COMMAND_PBX_RESULT, vendor/server/src/map/packets/s2c/0x04b_pbx_result.h.
    // Delivery box reply; short (0x14) or full (0x58, with item payload) form.
    pub const PBX_RESULT: u16 = 0x04B;

    // GP_SERV_COMMAND_FRAGMENTS, vendor/server/src/map/packets/s2c/0x04d_fragments_servmes.h.
    // One fragment of the server message.
    pub const FRAGMENTS: u16 = 0x04D;

    // GP_SERV_COMMAND_AUC, vendor/server/src/map/packets/s2c/0x04c_auc.h.
    // Auction house reply, same body layout as c2s AUC
    // ([`crate::decode::Auction`]).
    pub const AUC: u16 = 0x04C;

    pub const MISCDATA: u16 = 0x063;

    // Merit levels and next costs, observed on the pinned reference
    // (docs/merit-spend-packets-20261214.md); see [`crate::progression::MeritEntry`].
    pub const MERIT_LIST: u16 = 0x08C;
    // The job point levels; see [`crate::progression::JobPointEntry`].
    pub const JOB_POINT_LEVELS: u16 = 0x08D;
    // Alter ego points, levels and next costs; see
    // [`crate::alter_ego::AlterEgoPoints`].
    pub const ALTER_EGO_POINTS: u16 = 0x08E;
    // Owned Celestite, slot levels and slot contents; see
    // [`crate::trust_ascension::CelestiteTable`].
    pub const CELESTITE_TABLE: u16 = 0x08F;

    pub const SYSTEMMES: u16 = 0x053;
    /// The items a style lock refused, vendor/server/src/map/packets/s2c/
    /// 0x11c_lockstyle_error.h.
    pub const LOCKSTYLE_ERROR: u16 = 0x11C;
    /// GP_SERV_COMMAND_EQUIPSET_VALID: the set that answers
    /// [`super::c2s::EQUIPSET_CHECK`], 16 pieces of four bytes.
    pub const EQUIPSET_VALID: u16 = 0x116;

    // The character's whole config word, sent at zone entry and after each
    // c2s CONFIG_FLAGS (docs/social-status-observations.json). The same
    // packet carries the linkshell bypass field read in `self_chat`.
    pub const CONFIG_FLAGS: u16 = 0x0B4;

    // GP_SERV_COMMAND_EVENTUCOFF, vendor/server/src/map/packets/s2c/0x052_eventucoff.h.
    // Mode 4 (Fishing) releases the fishing event lock — sent on a rejected cast or at the
    // end of fishing.
    pub const EVENTUCOFF: u16 = 0x052;

    // GP_SERV_COMMAND_TALKNUMWORK, vendor/server/src/map/packets/s2c/
    // 0x02a_talknumwork.h — zone-dialog message (lua messageSpecial) with
    // numeric params; MesNum indexes the zone dialog DAT.
    pub const TALKNUMWORK: u16 = 0x02A;

    // The rest of the TALKNUM family — same zone dialog DAT lookup, different
    // parameter payloads. LSB routes every fishing line through these
    // (vendor/server/src/map/utils/fishingutils.cpp).
    //
    // GP_SERV_COMMAND_TALKNUM, .../s2c/0x036_talknum.h — bare message id.
    pub const TALKNUM: u16 = 0x036;
    // GP_SERV_COMMAND_TALKNUMWORK2, .../s2c/0x027_talknumwork2.h — message id
    // plus 4+8 numeric params and two string params.
    pub const TALKNUMWORK2: u16 = 0x027;
    // GP_SERV_COMMAND_TALKNUMNAME, .../s2c/0x043_talknumname.h — message id
    // plus a 16-byte name.
    pub const TALKNUMNAME: u16 = 0x043;

    pub const SCENARIO_ITEM: u16 = 0x055;
    // GP_SERV_COMMAND_MISSION, vendor/server/src/map/packets/s2c/
    // 0x056_mission_other.h. Quest and mission logs, one port per packet.
    pub const MISSION: u16 = 0x056;

    // vendor/server/src/map/packets/s2c/0x057_weather.h
    pub const WEATHER: u16 = 0x057;

    pub const MUSIC: u16 = 0x05F;

    pub const MUSIC_VOLUME: u16 = 0x060;
    pub const EQUIP_CLEAR: u16 = 0x04F;
    pub const EQUIP_LIST: u16 = 0x050;
    pub const GRAP_LIST: u16 = 0x051;

    pub const WPOS: u16 = 0x05B;

    // These event opcodes are wire packet numbers, one namespace per direction:
    // c2s EVENT_END/EVENT_END_XZY (0x05B/0x05C) and s2c PENDINGNUM/PENDINGSTR
    // (0x05C/0x05D). The cross-direction hex collisions are intentional, and the
    // values are unrelated to the in-script bytecode opcodes OP_LOADEXTSCHEDULER
    // (0x5B) / OP_LOADEXTSCHEDULER2 (0x66) that ffxi-event::vm executes.

    // GP_SERV_PENDINGNUM, research/XiPackets/world/server/0x005C: int32 num[8]
    // the client copies into Work_Zone from index 2. The opcode number collides
    // with c2s EVENT_END_XZY; different directions, intentional.
    pub const PENDINGNUM: u16 = 0x05C;

    // GP_SERV_COMMAND_RECIPE, vendor/server/src/map/packets/s2c/0x031_recipe.h:
    // the answer to c2s RECIPE, which event opcode 0x8C reads from Work_Zone.
    pub const RECIPE: u16 = 0x031;

    // GP_SERV_COMMAND_FRIENDPASS, vendor/server/src/map/packets/s2c/
    // 0x059_friendpass.h: the answer to c2s FRIENDPASS, which event opcodes
    // 0x87/0x88 read from Work_Zone. The number collides with c2s EFFECTEND;
    // different directions, intentional.
    pub const FRIENDPASS: u16 = 0x059;

    // GP_SERV_PENDINGSTR (repurposed), research/XiPackets/world/server/0x005D:
    // int32 num[9] the client ignores plus four 16-byte strings copied into
    // PTR_EventStrings. The opcode number collides with c2s MOTION; different
    // directions, intentional.
    pub const PENDINGSTR: u16 = 0x05D;

    pub const WPOS2: u16 = 0x065;

    pub const MAGIC_DATA: u16 = 0x0AA;

    pub const COMMAND_DATA: u16 = 0x0AC;

    pub const MOUNT_DATA: u16 = 0x0AE;

    pub const ABIL_RECAST: u16 = 0x119;
    pub const ENTITY_UPDATE1: u16 = 0x067;
    pub const ENTITY_UPDATE2: u16 = 0x068;

    // GP_SERV_COMMAND_GROUP_TBL, vendor/server/src/map/packets/s2c/0x0c8_group_tbl.h.
    // Party definition: member IDs, targids, party numbers, zones, leader flags.
    // Sent before every GROUP_LIST burst as a "here is the full party roster" header.
    // The client should clear its party table on receipt and repopulate from the
    // subsequent GROUP_LIST (0x0DD) packets.
    pub const GROUP_TBL: u16 = 0x0C8;

    // GP_SERV_COMMAND_GROUP_EFFECTS, vendor/server/src/map/packets/s2c/0x076_group_effects.h:
    // the status icons of the other members of the recipient's party who are
    // in its zone, [`crate::decode::GroupEffects`].
    pub const GROUP_EFFECTS: u16 = 0x076;

    // GP_SERV_COMMAND_GROUP_SOLICIT_REQ, vendor/server/src/map/packets/s2c/0x0dc_group_solicit_req.h.
    // A party invitation: UniqueNo u32, ActIndex u16, AnonFlag u8, Kind u8,
    // sName[16] (the inviter's name) at body offset 8.
    pub const GROUP_SOLICIT_REQ: u16 = 0x0DC;

    pub const GROUP_LIST: u16 = 0x0DD;

    // The GROUP_LIST body layout, but it creates an absent party record and its ZoneNo is the
    // member's zone (reference observation, synthetic provider). LSB has no sender.
    pub const GROUP_LIST2: u16 = 0x0E2;

    // [`crate::decode::MapGroup`], vendor/server/src/map/packets/s2c/0x0a0_map_group.h.
    pub const MAP_GROUP: u16 = 0x0A0;

    // Another character asked to join your party,
    // [`crate::decode::PartyRequestReceived`]
    // (docs/party-request-packets-20261220.json).
    pub const PARTY_REQUEST_RECEIVED: u16 = 0x11D;

    // A poll started by /nominate or /propose, [`crate::decode::PollStart`]
    // (docs/party-poll-packets-20261219.json).
    pub const POLL_START: u16 = 0x078;

    // Poll results, current or final, [`crate::decode::PollResults`].
    pub const POLL_RESULTS: u16 = 0x079;

    // GP_SERV_COMMAND_GROUP_CHECKID: the party id, [`crate::decode::GroupCheckId`].
    pub const GROUP_CHECKID: u16 = 0x0E1;

    // The linkshell message, [`crate::decode::LinkshellMessage`].
    pub const LINKSHELL_MESSAGE: u16 = 0x0CC;

    // GP_SERV_COMMAND_BALLISTA, [`crate::decode::BallistaPacket`].
    pub const BALLISTA: u16 = 0x0E6;

    // The Ballista match HUD values, [`crate::decode::BallistaGaugesPacket`]
    // (docs/ballista-zone286-0x072-hud-observations-implement-084c-w362-20261225.json).
    pub const BALLISTA_GAUGES: u16 = 0x072;

    pub const GROUP_ATTR: u16 = 0x0DF;

    // GP_SERV_COMMAND_EQUIP_INSPECT, vendor/server/src/map/enums/packet_s2c.h.
    // /check answer for a PC target: EQUIPMENT batches then one GENERAL packet
    // (vendor/server/src/map/packets/c2s/0x0dd_equip_inspect.cpp GP_CLI_COMMAND_EQUIP_INSPECT::process).
    pub const EQUIP_INSPECT: u16 = 0x0C9;

    // GP_SERV_COMMAND_INSPECT_MESSAGE, vendor/server/src/map/packets/s2c/0x0ca_inspect_message.h.
    // The checked PC's bazaar message and title; pushed just ahead of the 0x0C9
    // batches and carrying no target id of its own.
    pub const INSPECT_MESSAGE: u16 = 0x0CA;

    // GP_SERV_COMMAND_BAZAAR_LIST, vendor/server/src/map/packets/s2c/0x105_bazaar_list.h.
    // One priced row of the bazaar we are browsing; re-pushed per row after each
    // purchase (0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process).
    pub const BAZAAR_LIST: u16 = 0x105;

    // GP_SERV_COMMAND_BAZAAR_BUY, vendor/server/src/map/packets/s2c/0x106_bazaar_buy.h.
    // Result of our c2s 0x106 purchase attempt (OK / ERR / END).
    pub const BAZAAR_BUY: u16 = 0x106;

    // GP_SERV_COMMAND_BAZAAR_CLOSE, vendor/server/src/map/packets/s2c/0x107_bazaar_close.h.
    // The browsed bazaar emptied (its last priced row sold) or closed.
    pub const BAZAAR_CLOSE: u16 = 0x107;

    // GP_SERV_COMMAND_BAZAAR_SHOPPING, vendor/server/src/map/packets/s2c/0x108_bazaar_shopping.h.
    // Another player entered (state 0) or left (1, 2) the seller's bazaar.
    pub const BAZAAR_SHOPPING: u16 = 0x108;

    // GP_SERV_COMMAND_BAZAAR_SELL, vendor/server/src/map/packets/s2c/0x109_bazaar_sell.h.
    // Another customer bought a row of the bazaar we are browsing.
    pub const BAZAAR_SELL: u16 = 0x109;

    // GP_SERV_COMMAND_BAZAAR_SALE, vendor/server/src/map/packets/s2c/0x10a_bazaar_sale.h.
    // A customer bought from our own bazaar; the seller's sale notice.
    pub const BAZAAR_SALE: u16 = 0x10A;

    // vendor/server/src/map/packets/s2c/0x10e_reqsubmapnum.h GP_SERV_COMMAND_REQSUBMAPNUM.
    pub const REQSUBMAPNUM: u16 = super::event_query_wire::S2C_REQSUBMAPNUM;

    // vendor/server/src/map/packets/s2c/0x0bf_registration.h GP_SERV_COMMAND_REGISTRATION.
    pub const REGISTRATION: u16 = super::event_query_wire::S2C_REGISTRATION;

    // GP_SERV_COMMAND_TRACKING_LIST, vendor/server/src/map/packets/s2c/0x0f4_tracking_list.h.
    // One wide-scan entry (ActIndex/Level/Type + relative x/z + sName[16]).
    pub const TRACKING_LIST: u16 = 0x0F4;

    // GP_SERV_COMMAND_TRACKING_POS, vendor/server/src/map/packets/s2c/0x0f5_tracking_pos.h.
    // Tracked-entity absolute position update (State Start/Lose).
    pub const TRACKING_POS: u16 = 0x0F5;

    // GP_SERV_COMMAND_TRACKING_STATE, vendor/server/src/map/packets/s2c/0x0f6_tracking_state.h.
    // Wide-scan list framing (ListStart/ListEnd).
    pub const TRACKING_STATE: u16 = 0x0F6;

    // GP_SERV_COMMAND_RES, vendor/server/src/map/enums/packet_s2c.h.
    // Updates the death menu to home-point-only, Raise/Reraise, or Tractor
    // (vendor/server/src/map/packets/s2c/0x0f9_res.h).
    pub const DEATH_MENU: u16 = 0x0F9;

    // GP_SERV_COMMAND_TROPHY_LIST, vendor/server/src/map/enums/packet_s2c.h.
    // One item (and/or gil) entering the treasure pool
    // (vendor/server/src/map/packets/s2c/0x0d2_trophy_list.h).
    pub const TROPHY_LIST: u16 = 0x0D2;

    // GP_SERV_COMMAND_TROPHY_SOLUTION, vendor/server/src/map/enums/packet_s2c.h.
    // An action taken against a pool item: lot, win, or loss
    // (vendor/server/src/map/packets/s2c/0x0d3_trophy_solution.h).
    pub const TROPHY_SOLUTION: u16 = 0x0D3;
}

#[cfg(test)]
mod tests {
    #[test]
    fn pinned_emote_ids_match_scraped_table() {
        use super::emote;
        assert_eq!(ffxi_vocab::emote_names::lookup(emote::BELL), Some("Bell"));
        assert_eq!(ffxi_vocab::emote_names::lookup(emote::JOB), Some("Job"));
        assert_eq!(
            emote::HELM_ONLY.map(ffxi_vocab::emote_names::lookup),
            [Some("Logging"), Some("Excavation"), Some("Harvesting")]
        );
    }

    #[test]
    fn bell_words_name_the_observed_params() {
        use super::emote::{bell_note_param, BELL_DEFAULT_NOTE, BELL_NOTE_MAX, BELL_NOTE_MIN};
        // Params of the paired Dream Bell trials.
        for (word, param) in [
            ("c4", BELL_DEFAULT_NOTE),
            ("c5", 13),
            ("a4+", 18),
            ("c3", 19),
            ("a3+", BELL_NOTE_MAX),
            ("1", 6),
            ("8", 13),
        ] {
            assert_eq!(bell_note_param(word), Some(param), "{word}");
            let upper = word.to_ascii_uppercase();
            assert_eq!(bell_note_param(&upper), Some(param), "{upper}");
        }
        for (sharp, flat) in [("c4+", "d4-"), ("e4+", "f4"), ("b3+", "c4"), ("b4", "c5-")] {
            assert_eq!(
                bell_note_param(sharp),
                bell_note_param(flat),
                "{sharp} {flat}"
            );
        }
        for bad in [
            "c6", "c5+", "d5", "c3-", "b2+", "c#4", "db4", "0", "9", "31", "30", "18", "h4", "",
        ] {
            assert_eq!(bell_note_param(bad), None, "{bad}");
        }
        // The reference takes 51 words, and they name every Param of the range.
        let mut params = Vec::new();
        for letter in 'a'..='z' {
            for octave in '0'..='9' {
                for accidental in ["", "+", "-"] {
                    params.extend(bell_note_param(&format!("{letter}{octave}{accidental}")));
                }
            }
        }
        params.extend(('0'..='9').filter_map(|digit| bell_note_param(&digit.to_string())));
        assert_eq!(params.len(), 51);
        params.sort_unstable();
        params.dedup();
        assert_eq!(params, Vec::from_iter(BELL_NOTE_MIN..=BELL_NOTE_MAX));
    }

    /// vendor/server/src/map/packets/s2c/0x05a_motionmes.cpp GP_SERV_COMMAND_MOTIONMES::GP_SERV_COMMAND_MOTIONMES —
    /// `MesNum = Emote::Job + (extra - 0x1F)`, so the s2c job-emote span must
    /// start at the scraped Emote::Job id and cover the 22-job jobemotes_t
    /// width (WAR..RUN, 0x11a_emote_list.h).
    #[test]
    fn job_mesnum_rebase_matches_lsb_broadcast() {
        use super::emote;
        assert_eq!(
            emote::JOB_MESNUM_BASE,
            u16::from(emote::JOB),
            "rebase starts at Emote::Job itself (WAR Param 0x1F adds 0)"
        );
        let run_job_id: u16 = 22;
        let run_param = emote::JOB_PARAM_BASE + run_job_id - 1;
        assert_eq!(
            emote::JOB_MESNUM_BASE + (run_param - emote::JOB_PARAM_BASE),
            emote::JOB_MESNUM_MAX,
            "RUN (job 22, top jobemotes_t bit) lands on JOB_MESNUM_MAX"
        );
    }
}

// vendor/server/src/map/packets/c2s/0x05c_eventendxzy.h GP_CLI_COMMAND_EVENTENDXZY.
pub mod event_position_wire {
    include!(concat!(env!("OUT_DIR"), "/event_position_wire.rs"));
}

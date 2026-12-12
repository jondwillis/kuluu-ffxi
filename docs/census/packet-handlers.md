# Packet handler discovery surface (kuluu-next-f6s0.66)

Census surface nine: the S2C packet ids the pinned reference client handles and the C2S ids it builds. Machine-readable form: `docs/census/packet-handlers.json`.

## Method and identity

Desk survey, no client launched. Reference: `reference/xi-on-anything` generated C for FFXiMain.dll 30261102_0, read as evidence only. Nothing was copied into Kuluu.

1. The receive loop masks the packet id with 0x1FF and calls two handler tables in one network object: stage 1 (offset +0x44730) and stage 2 (offset +0x442b4). Both reject ids from 0x11F up. The union of both tables is the handled set: 168 ids.
2. C2S ids come from call sites of the client send routine, which takes the id as its first stack argument: 189 sites, 153 distinct constant ids. LSB name 0x10E is reached by a jump from the shared Records of Eminence sender, so the surface has 154 C2S ids.
3. Text join (first pass): LSB names, `map::s2c::` and `map::c2s::` constants, the synthetic-provider registry and register text that names the id. Kept in the JSON as `text_join_disposition` and `text_join_links`.
4. Semantic join (2026-12-04): for each id, read the reference handler (S2C) or the send site and its caller (C2S) for the observable effect. Find the Kuluu handler or builder in `kuluu-session` (`session/mod.rs` dispatch, `codec.rs` builders and constants such as `SIT` and `BUFFCANCEL`, `chat_sources.rs`, `event_transport.rs`). Match the effect to scorecard rows and census gaps by feature. LSB names nominate only.
5. Every link ref in the JSON resolves verbatim against `docs/parity-scorecard/*.json` or `docs/feature-census-gaps/*.json`.

Dispositions: `observed` (a scorecard row or census gap exercises the effect), `shared-mechanism` (transport, session or generic mechanism), `alias` (same effect as `alias_of`), `gap` (no row; a filed or existing gap owns the trial), `excluded` (no player-visible effect, or no reachable sender in this build; `exclusion_reason`). Confidence is high when the handler and its effect were traced, medium when the effect is inferred from the handler and its callers, and low when the action or reply was not traced.

Limits. Exclusions for dead senders rule out direct calls and pointer tables only, not computed calls; they carry medium confidence. Handler field layouts stay with the per-feature Beads.

## Totals

| Direction | Text join (old) | Semantic join (new) | Confidence |
|---|---|---|---|
| S2C (168) | census-mapped 68, kuluu-handled-no-census-link 51, handler-cited-only 27, unmapped 22 | observed 105, shared-mechanism 15, alias 6, gap 20, excluded 22 | high 85, medium 83 |
| C2S (154) | census-mapped 65, kuluu-handled-no-census-link 35, unmapped 27, handler-cited-only 26, lsb-only-reference-never-sends 1 | observed 109, shared-mechanism 12, alias 4, gap 4, excluded 25 | high 53, medium 98, low 3 |

Kuluu coverage. Kuluu handles 97 S2C ids; the text join counted 93 through `map::s2c::` constants and missed 0x044, 0x0BF, 0x0E0, 0x10E. Kuluu sends 81 C2S ids; the text join counted 65 and missed 16: 0x016, 0x037, 0x05E, 0x06E, 0x06F, 0x070, 0x071, 0x074, 0x077, 0x0B6, 0x0DD, 0x0E8, 0x0EA, 0x0EB, 0x0F1, 0x102. The missed ids are built in `codec.rs` with codec constants or literal ids (for example `SIT` 0x0EA, `BUFFCANCEL` 0x0F1, `CAMP` 0x0E8, the tell builder 0x0B6 and the group builders 0x06E to 0x077).

## Filed gaps

Each gap groups the ids of one feature. Gaps are open until a paired trial scores them.

| Census gap | Ids | Owner |
|---|---|---|
| chat: Server raw text lines (s2c 0x012, 0x014 and 0x016) print in the chat log with the reference mode and colour | S2C 0x012, S2C 0x014, S2C 0x016 | kuluu-next-f6s0.66 |
| activities: Chocobo digging: dig motion on the chocobo for the digger and for a nearby observer (s2c 0x02F) | S2C 0x02F | kuluu-next-f6s0.66 |
| world-render: Server-triggered scheduler routines (s2c 0x038 actor routine on a target, 0x03A cast or use animation by action type) play on the named actor and target | S2C 0x038, S2C 0x03A | kuluu-next-f6s0.66 |
| vendor: Server-closed shop (s2c 0x040): the open shop window closes and its list clears without player input | S2C 0x040 | kuluu-next-tbel |
| slash-commands: /translate <term> with language arguments: request (c2s 0x02B) and the translated-term reply line (s2c 0x047) | S2C 0x047, C2S 0x02B | kuluu-next-1yjl |
| communication: Linkshell Concierge: recruitment listings (s2c 0x048) fill the concierge window with linkshell names and colours | S2C 0x048 | kuluu-next-f6s0.66 |
| audio: Server music volume fade (s2c 0x060): the playing track fades to the server-given volume | S2C 0x060 | kuluu-next-zm81 |
| craft: Another player's synthesis result lines (s2c 0x070): success with the item, break with the lost materials, and interruption | S2C 0x070 | kuluu-next-f6s0.66 |
| world-render: Server visibility list (s2c 0x077) hides zone actors outside the list and releases them when the list changes | S2C 0x077 | kuluu-next-f6s0.66 |
| bazaar: Two buyers browse one bazaar: the other buyer's purchase (s2c 0x109) prints its line and lowers or removes the row | S2C 0x109 | kuluu-next-tbel |
| equipment: /lockstyle or /lockstyleset with an item that cannot be locked: one refusal line per item (s2c 0x11C) | S2C 0x11C | kuluu-next-1yjl |
| slash-commands: /volunteer <text> with and without a target: request (c2s 0x01E) and the reply or refusal line | C2S 0x01E | kuluu-next-1yjl |
| quests-roe: Records of Eminence: claim a completable objective through its confirmation prompt (c2s 0x10E) | C2S 0x10E | kuluu-next-f6s0.21 |
| map: Full Map: server location markers requested on map open (c2s 0x112) draw as two points or up to ten numbered labels | C2S 0x112 | kuluu-next-rvly |
| map: Full Map: teleport-point markers (Home Point, Survival Guide, Waypoint and others) with registered state from the map-open request (c2s 0x114, s2c 0x063 type 6) | C2S 0x114 | kuluu-next-rvly.39 |
| world-render: Unsent s2c 0x054, 0x064 and 0x10F (synthetic provider) change nothing visible in the reference | S2C 0x054, S2C 0x064, S2C 0x10F | kuluu-next-f6s0.66 (scored 2026-12-08 by kuluu-next-f6s0.66.7: 0x054 and 0x10F no visible change; 0x064 ends the reference process) |

Other `gap` ids link an existing gap: S2C 0x039 (position-track MAPSCHEDULOR gap), 0x059 (Gold World Pass issuance), 0x069, 0x073 and 0x074 (Chocobo Circuit and National Chocobo Races), 0x0B6 (GM message window); C2S 0x09B (chocobo race card).

## Aliases and exclusions

- S2C aliases: 0x02D = 0x029; 0x033 = 0x032; 0x03B = 0x036; 0x04F = 0x050; 0x081 = 0x115; 0x0E2 = 0x0DD.
- C2S aliases: 0x052 = 0x051; 0x066 = 0x110. 0x0FE and 0x0FF follow their Gardening gap, which is an alias (2026-11-30).
- S2C excluded, operator or GM tool: 0x006, 0x013, 0x0B7.
- S2C excluded, empty or unregistered handler: 0x011, 0x024, 0x02B, 0x02C, 0x096, 0x097, 0x098, 0x099, 0x09A, 0x09B, 0x09C, 0x09D, 0x09E, 0x0FA.
- S2C excluded, no player-visible effect (no reader, or a report only): 0x054, 0x0AB, 0x0B5.
- S2C excluded, unreachable sender or dead path: 0x064, 0x10F.
- C2S excluded, unreachable sender or dead path: 0x00B, 0x02A, 0x035, 0x038, 0x039, 0x072, 0x073, 0x075, 0x082, 0x08C, 0x08D, 0x0C9, 0x0CA, 0x0CD, 0x0CE, 0x0CF, 0x0D0, 0x0D1, 0x0E9, 0x0EC, 0x101, 0x111, 0x11A.
- C2S excluded, no player-visible effect (no reader, or a report only): 0x00F.
- C2S excluded, operator or GM tool: 0x01F.

## Corrections to the text join

- Many old `census-mapped` links were word matches with no feature relation, for example Ballista rows on C2S 0x016, 0x017 and 0x0C9, and Celestite on C2S 0x0DD. The semantic join drops them; `text_join_links` keeps them for audit.
- C2S 0x10E was listed as never sent by the reference. The shared Records of Eminence sender reaches it by a jump.
- S2C 0x008 sets the visited-zone bitset that the Search area list reads.
- C2S 0x11D is /jump: a command-table entry sets a flag on the player actor and the next controller tick sends the packet. C2S 0x0C2 (no LSB name) is the Trust Ascension info request, sent when its menu opens.
- The reference sends these ids where rows or gaps exist but Kuluu does not: C2S 0x01B and 0x058 (event opcodes 0x87, 0x88 and 0x8C), 0x03B, 0x03C/0x03D (Assist channel mute), 0x051/0x052, 0x059, 0x063, 0x0A0/0x0A1. S2C 0x026, 0x030 and 0x031 have rows or gaps but no Kuluu handler.

## Next checks

1. Run each filed gap as a paired trial. Ids LSB cannot send (S2C 0x014, 0x016, 0x040) need a synthetic-provider recipe; record the layout from the handler first.
2. Done 2026-12-08 (kuluu-next-f6s0.66.7): injected S2C 0x054, 0x064 and 0x10F in a paired trial; the exclusions stand. Confirm the C2S dead-sender exclusions with a call trace.
3. Done 2026-12-12 for C2S 0x0D5, 0x0FE, 0x0FF, 0x114 and 0x117 (desk trace; see below). Still low: 0x01C (missing-entry branch not exercised), 0x10E and 0x112 (promoted by paired gaps 2026-12-08; sender action not re-read).
4. Live checks that the desk traces leave: 0x0D5 send and Help Desk close on a row-0 leaf answer (kuluu-next-zdd.107); 0x114 registered-marker visuals (kuluu-next-rvly.39); one 0x117 kind 0 per s2c 0x110 on Quests open (kuluu-next-f6s0.21).

## Desk traces of five C2S ids (2026-12-12)

Desk trace by implement-c262-w18 for kuluu-next-f6s0.66. Game 30261102_0, xi-on-anything generated C at the current pin, no client launched. Layouts are interoperability contracts with this provenance. Offsets count from the packet start; the 4-byte header holds the id and size.

- C2S 0x0D5 (12 bytes; +4 u32 = 0; +8 not written). The Help Desk support window (menu `faqmain`) sends it when its data is loaded and the player confirms row 0 of a question node that has no children. The client then clears its stored GM notice (the text that S2C 0x0B6 stores) and closes the Help Desk. A node with children descends instead. Which leaf text reaches this branch is not resolved.
- C2S 0x0FE (12 bytes; +4 u16 and +6 u8 from the pot record, +7 u8 pot value, +8 u8 flag). Yes on "Gather current plant yields?" sends flag 0 (Harvest). Yes on "Throw this away?" sends flag 1 (Empty Pot). The +4..+7 fields equal the Examine request C2S 0x0FD.
- C2S 0x0FF (8 bytes; the same +4..+7 fields). Yes on "Dry out this plant?" sends it (Dry Flowers).
- C2S 0x114 (4 bytes, header only). Each Full Map open sends it when the marker buffers exist. The S2C 0x063 type 6 reply stores 64 bytes of registration bitsets: Home Point +0x00, Survival Guide +0x10, Waypoint +0x20, Telepoint +0x30, Atmos(S) +0x34, Eschan Portal +0x38. The map draws marker records 0xF600+group from file 55504 for the shown zone and sub-map, each with a registered or unregistered parameter. Other categories (Beginner, ZoneChange, Atmos, Up, Down, Ethereal Ingress) count as registered. Kuluu has no such markers on the Full Map: gap owned by kuluu-next-rvly.39.
- C2S 0x117 (8 bytes; +4 u32 kind). After an S2C 0x110 arrives, the next Quests window activation sends kind 0 once. Kinds 1 and 2 are armed by S2C 0x111 and 0x112 but no caller sends them in this build.

Reason classes for the Kuluu differences: all five are `needs-fix`. Kuluu sends none of these ids. The owners are kuluu-next-zdd.107 (0x0D5), kuluu-next-f6s0.24.4.1 (0x0FE, 0x0FF), kuluu-next-rvly.39 (0x114) and kuluu-next-f6s0.21 (0x117, with the S2C 0x110 decode that arms it).

## S2C table

K = Kuluu handles the id. Conf = confidence (h, m, l).

| Id | LSB name | Feature | K | Disposition | Conf |
|---|---|---|---|---|---|
| 0x005 | PACKETCONTROL | Send pacing control (transport) |  | shared-mechanism | h |
| 0x006 | NARAKU | Server-triggered position trace upload (diagnostic) |  | excluded | h |
| 0x008 | ENTERZONE | Visited-zone set (Search area list) | y | observed | h |
| 0x009 | MESSAGE | Generic system message with named parameters | y | shared-mechanism | h |
| 0x00A | LOGIN | Zone-in / login state | y | shared-mechanism | h |
| 0x00B | LOGOUT | Zone-out / logout handshake | y | shared-mechanism | h |
| 0x00D | CHAR_PC | Player character entity update | y | shared-mechanism | h |
| 0x00E | CHAR_NPC | NPC / monster entity update | y | shared-mechanism | h |
| 0x011 | - | No-op (stage 2 only) |  | excluded | h |
| 0x012 | GM | Server text line to the chat log (GM text) |  | gap | m |
| 0x013 | GMCOMMAND | GM client command (remote diagnostics) |  | excluded | h |
| 0x014 | - | Server text line (unnamed) |  | gap | m |
| 0x016 | - | Server text line (unnamed) |  | gap | m |
| 0x017 | CHAT_STD | Player chat lines (say, shout, tell, party, linkshell, yell) | y | observed | h |
| 0x01B | JOB_INFO | Job levels and job state | y | observed | h |
| 0x01C | ITEM_MAX | Container capacities | y | observed | m |
| 0x01D | ITEM_SAME | Inventory load complete marker | y | shared-mechanism | m |
| 0x01E | ITEM_NUM | Item quantity change | y | observed | m |
| 0x01F | ITEM_LIST | Item slot placement | y | observed | m |
| 0x020 | ITEM_ATTR | Item full attributes (extdata) | y | observed | m |
| 0x021 | ITEM_TRADE_REQ | Incoming trade request | y | observed | h |
| 0x022 | ITEM_TRADE_RES | Trade state response | y | observed | h |
| 0x023 | ITEM_TRADE_LIST | Partner trade slot contents | y | observed | h |
| 0x024 | - | No-op |  | excluded | h |
| 0x025 | ITEM_TRADE_MYLIST | Own trade slot confirmation | y | observed | h |
| 0x026 | ITEM_SUBCONTAINER | Mannequin (furniture sub-container) display data |  | observed | m |
| 0x027 | TALKNUMWORK2 | Zone dialog line with speaker (TALKNUMWORK2) | y | observed | h |
| 0x028 | BATTLE2 | Action resolution (attacks, spells, abilities, items) | y | observed | h |
| 0x029 | BATTLE_MESSAGE | Basic battle message | y | observed | h |
| 0x02A | TALKNUMWORK | Zone dialog line with parameters (TALKNUMWORK) | y | observed | h |
| 0x02B | - | No-op |  | excluded | h |
| 0x02C | - | No-op |  | excluded | h |
| 0x02D | BATTLE_MESSAGE2 | Basic battle message, 32-bit parameter layout | y | alias | m |
| 0x02E | OPENMOGMENU | Open the Mog menu | y | observed | h |
| 0x02F | DIG | Chocobo dig motion |  | gap | m |
| 0x030 | EFFECT | Synthesis animation on an actor |  | observed | h |
| 0x031 | RECIPE | Guild recipe advice data |  | observed | m |
| 0x032 | EVENT | Event start (cutscene / NPC dialogue) | y | observed | h |
| 0x033 | EVENTSTR | Event start with string parameters | y | alias | m |
| 0x034 | EVENTNUM | Event start with numeric parameters | y | observed | h |
| 0x036 | TALKNUM | Zone dialog line (TALKNUM) | y | observed | h |
| 0x037 | SERVERSTATUS | Own character status (server status) | y | shared-mechanism | m |
| 0x038 | SCHEDULOR | Server-triggered actor scheduler routine |  | gap | m |
| 0x039 | MAPSCHEDULOR | Server-triggered zone (map) scheduler routine |  | gap | m |
| 0x03A | MAGICSCHEDULOR | Server-triggered magic, ability or item animation |  | gap | m |
| 0x03B | EVENTMES | NPC event message line (numbered, with optional speaker) |  | alias | m |
| 0x03C | SHOP_LIST | Vendor shop item list | y | observed | h |
| 0x03D | SHOP_SELL | Vendor sell price and sale result | y | observed | h |
| 0x03E | SHOP_OPEN | Vendor shop open | y | observed | h |
| 0x03F | SHOP_BUY | Vendor purchase result | y | observed | h |
| 0x040 | - | Server-initiated shop close |  | gap | m |
| 0x041 | BLACK_LIST | Blacklist (Mute list) contents |  | observed | m |
| 0x042 | BLACK_EDIT | Blacklist add/remove result |  | observed | m |
| 0x043 | TALKNUMNAME | Numbered NPC line with a substituted name | y | observed | h |
| 0x044 | EXTENDED_JOB | Job extended data (Blue Mage set spells, automaton, Monstrosity) | y | observed | h |
| 0x047 | TRANSLATE | /translate result |  | gap | m |
| 0x048 | LINK_CONCIERGE | Linkshell Concierge listings |  | gap | m |
| 0x049 | ITEMSEARCH | /itemsearch result | y | observed | h |
| 0x04B | PBX_RESULT | Delivery Box results | y | observed | h |
| 0x04C | AUC | Auction House results | y | observed | h |
| 0x04D | FRAGMENTS | Fragmented server message | y | observed | h |
| 0x04F | EQUIP_CLEAR | Equipment clear | y | alias | m |
| 0x050 | EQUIP_LIST | Equipment slot assignment | y | observed | h |
| 0x051 | GRAP_LIST | Own character look update | y | observed | h |
| 0x052 | EVENTUCOFF | Event and control lock release | y | shared-mechanism | m |
| 0x053 | SYSTEMMES | System message line | y | shared-mechanism | h |
| 0x054 | - | unidentified (0x054) |  | excluded | m |
| 0x055 | SCENARIOITEM | Key items | y | observed | h |
| 0x056 | MISSION | Quest and mission log |  | observed | m |
| 0x057 | WEATHER | Weather change | y | observed | h |
| 0x058 | ASSIST | /assist target | y | observed | h |
| 0x059 | FRIENDPASS | World Pass code in an NPC event |  | gap | m |
| 0x05A | MOTIONMES | Emote with motion | y | observed | h |
| 0x05B | WPOS | Server position set | y | observed | m |
| 0x05C | PENDINGNUM | Event numeric parameters | y | shared-mechanism | h |
| 0x05D | PENDINGSTR | Event string parameters | y | shared-mechanism | h |
| 0x05E | CONQUEST | Region Info (Conquest) data | y | observed | h |
| 0x05F | MUSIC | Background music slot change | y | observed | h |
| 0x060 | MUSICVOLUME | Server music volume fade | y | gap | m |
| 0x061 | CLISTATUS | Character status block | y | observed | h |
| 0x062 | CLISTATUS2 | Skill values | y | observed | h |
| 0x063 | MISCDATA | Miscellaneous data (job points, status icon timers, other tables) | y | observed | m |
| 0x064 | - | unidentified (0x064) |  | excluded | m |
| 0x065 | WPOS2 | Server position set (event/zone-line reset) | y | observed | h |
| 0x067 | ENTITY_UPDATE1 | Actor sync: char flags, pet link, master link and name (shared by 0x068) | y | shared-mechanism | h |
| 0x068 | ENTITY_UPDATE2 | Own pet sync: pet name, HP percent and pet link | y | observed | m |
| 0x069 | CHOCOBO_RACING | Chocobo racing data |  | gap | m |
| 0x06F | COMBINE_ANS | Own synthesis result | y | observed | h |
| 0x070 | COMBINE_INF | Another player's synthesis result lines | y | gap | m |
| 0x071 | INFLUENCE | Region Info: Campaign and Colonization data |  | observed | h |
| 0x072 | UNKNOWN_072 | Ballista/Conflict scoreboard and Map markers |  | observed | m |
| 0x073 | CHOCOBO_TOTEBOARD | Chocobo race tote board |  | gap | m |
| 0x074 | CHOCOBO_LIST | Chocobo race entrant list |  | gap | m |
| 0x075 | BATTLEFIELD | Server objective HUD: countdown, progress rows and area fence |  | observed | h |
| 0x076 | GROUP_EFFECTS | Party member status-effect icons |  | observed | m |
| 0x077 | ENTITY_VIS | Actor visibility list | y | gap | m |
| 0x078 | SWITCH_START | Poll start (/nominate) |  | observed | h |
| 0x079 | SWITCH_PROC | Poll progress and results (/vote tally) |  | observed | m |
| 0x081 | UNKNOWN_081 | Fishing start (legacy layout) |  | alias | m |
| 0x082 | GUILD_BUY | Guild shop buy result | y | observed | h |
| 0x083 | GUILD_BUYLIST | Guild shop buy list | y | observed | h |
| 0x084 | GUILD_SELL | Guild shop sell result | y | observed | h |
| 0x085 | GUILD_SELLLIST | Guild shop sell list | y | observed | h |
| 0x086 | GUILD_OPEN | Guild shop open or closed notice | y | observed | h |
| 0x08C | MERIT | Merit point categories |  | observed | m |
| 0x08D | JOB_POINTS | Job points per job |  | observed | m |
| 0x08E | GP_SERV_PACKET_ALTER_EGO_POINTS | Alter ego points (Trust Ascension) |  | observed | m |
| 0x096 | MYROOM_ENTER | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x097 | MYROOM_EXIT | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x098 | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x099 | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x09A | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x09B | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x09C | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x09D | - | Diary record (unreachable album) |  | excluded | m |
| 0x09E | - | Unregistered callback slot (no-op in this build) |  | excluded | m |
| 0x0A0 | MAP_GROUP | Full Map: party and alliance member positions |  | observed | h |
| 0x0AA | MAGIC_DATA | Learned spell list | y | observed | h |
| 0x0AB | FEAT_DATA | Unread 0x14-byte record |  | excluded | m |
| 0x0AC | COMMAND_DATA | Job ability, weapon skill and pet command list | y | observed | h |
| 0x0AD | DUNGEON | Maze Monger runes and vouchers |  | observed | m |
| 0x0AE | MOUNT_DATA | Owned mount list | y | observed | h |
| 0x0B4 | CONFIG | Server copy of config flags and chat filters | y | observed | m |
| 0x0B5 | FAQ_GMPARAM | Help Desk reply record (unread) |  | excluded | m |
| 0x0B6 | SET_GMMSG | GM notice message |  | gap | m |
| 0x0B7 | GMSCITEM | GM inspection dump |  | excluded | m |
| 0x0BF | REGISTRATION | Event script: server answer for an event registration wait | y | shared-mechanism | h |
| 0x0C8 | GROUP_TBL | Party and alliance roster | y | observed | h |
| 0x0C9 | EQUIP_INSPECT | Check window: equipment and linkshell of another player | y | observed | m |
| 0x0CA | INSPECT_MESSAGE | Check: examined player's title and bazaar message | y | observed | m |
| 0x0CC | LINKSHELL_MESSAGE | Linkshell message (/lsmes and zone-in display) |  | observed | m |
| 0x0D2 | TROPHY_LIST | Treasure pool entries | y | observed | m |
| 0x0D3 | TROPHY_SOLUTION | Treasure pool lot and result lines | y | observed | m |
| 0x0DC | GROUP_SOLICIT_REQ | Party/alliance invitation received | y | observed | h |
| 0x0DD | GROUP_LIST | Party list member details | y | observed | h |
| 0x0DE | GROUP_SOLICIT_NO | Invitation declined/cancelled result |  | observed | h |
| 0x0DF | GROUP_ATTR | Party list member HP/MP/TP and zone update | y | observed | h |
| 0x0E0 | GROUP_COMLINK | Linkshell equip slot state | y | observed | m |
| 0x0E1 | GROUP_CHECKID | Party/alliance group id for Member List search | y | observed | m |
| 0x0E2 | GROUP_LIST2 | Party list member details (allocating variant) |  | alias | m |
| 0x0E6 | BALLISTA | Ballista/Brenner instance status and lines |  | observed | m |
| 0x0F4 | TRACKING_LIST | Wide Scan list entries | y | observed | m |
| 0x0F5 | TRACKING_POS | Wide Scan tracked actor position | y | observed | m |
| 0x0F6 | TRACKING_STATE | Wide Scan list/track state | y | observed | m |
| 0x0F9 | RES | Revival prompt (Raise/Tractor/Home Point) | y | observed | h |
| 0x0FA | MYROOM_OPERATION |  |  | excluded | h |
| 0x105 | BAZAAR_LIST | Bazaar wares list (buyer) | y | observed | h |
| 0x106 | BAZAAR_BUY | Bazaar purchase result (buyer) | y | observed | h |
| 0x107 | BAZAAR_CLOSE | Bazaar closed by the seller (buyer) | y | observed | h |
| 0x108 | BAZAAR_SHOPPING | Seller notice: player starts/stops browsing | y | observed | h |
| 0x109 | BAZAAR_SELL | Bazaar: another buyer bought an item (buyer view) | y | gap | m |
| 0x10A | BAZAAR_SALE | Bazaar sale line (seller) |  | observed | h |
| 0x10E | REQSUBMAPNUM | Event script: sub-map number answer | y | shared-mechanism | h |
| 0x10F | - |  |  | excluded | m |
| 0x110 | UNITY | Plaudits/Unity header values |  | observed | m |
| 0x111 | ROE_ACTIVELOG | Records of Eminence: current objectives |  | observed | h |
| 0x112 | ROE_LOG | Records of Eminence: completion bitmap |  | observed | m |
| 0x113 | CURRENCIES_1 | Status > Currencies page | y | observed | h |
| 0x115 | FISH | Fishing fight (hooked fish) | y | observed | m |
| 0x116 | EQUIPSET_VALID | Equip. Set validity check |  | observed | m |
| 0x117 | EQUIPSET_RES | Equip. Set failure lines |  | observed | m |
| 0x118 | CURRENCIES_2 | Status > Currencies 2 page | y | observed | h |
| 0x119 | ABIL_RECAST | Ability recast timers | y | observed | h |
| 0x11A | EMOTE_LIST | Emote List window (job emotes, chairs) | y | observed | m |
| 0x11B | - | Style Lock server unlock/relock |  | observed | h |
| 0x11C | LOCKSTYLE_ERROR | Style Lock item refusal lines |  | gap | m |
| 0x11D | PARTYREQ | Party Request received/cleared |  | observed | m |
| 0x11E | JUMP | Observer view of another player's /jump |  | observed | m |

## C2S table

Sites = constant-id send call sites in the reference. K = Kuluu sends the id.

| Id | LSB name | Sites | Feature | K | Disposition | Conf |
|---|---|---|---|---|---|---|
| 0x00A | LOGIN | 3 | Map-server login handshake | y | shared-mechanism | h |
| 0x00B | - | 2 | None reachable (dead sender) |  | excluded | m |
| 0x00C | GAMEOK | 1 | Zone-in completion acknowledgement | y | shared-mechanism | m |
| 0x00D | NETEND | 1 | Zone-out / logout network end |  | shared-mechanism | m |
| 0x00F | CLSTAT | 1 | Client status blob sent with the search comment |  | excluded | m |
| 0x011 | ZONE_TRANSITION | 1 | Zone transition handshake | y | shared-mechanism | h |
| 0x015 | POS | 1 | Position and movement update | y | shared-mechanism | h |
| 0x016 | CHARREQ | 1 | Actor data request by index | y | shared-mechanism | m |
| 0x017 | CHARREQ2 | 1 | Actor id mismatch report |  | shared-mechanism | m |
| 0x01A | ACTION | 1 | Player action (engage, cast, ability, ground target, sprint/scout and others) | y | observed | h |
| 0x01B | FRIENDPASS | 4 | World Pass (Friend Pass) issue and inspection in an NPC event |  | observed | m |
| 0x01C | COMMAND_DATA_REQ | 1 | Abilities menu data request |  | observed | l |
| 0x01E | GM | 2 | /volunteer request |  | gap | m |
| 0x01F | GMCOMMAND | 1 | GM client command / debug input |  | excluded | m |
| 0x028 | ITEM_DUMP | 1 | Drop (discard) an item | y | observed | h |
| 0x029 | ITEM_MOVE | 1 | Move an item between containers | y | observed | h |
| 0x02A | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x02B | TRANSLATE | 1 | /translate term lookup |  | gap | m |
| 0x02C | ITEMSEARCH | 1 | /itemsearch | y | observed | h |
| 0x032 | TRADE_REQ | 1 | Player trade offer | y | observed | h |
| 0x033 | TRADE_RES | 4 | Player trade response (accept, cancel, OK, confirm) | y | observed | h |
| 0x034 | TRADE_LIST | 1 | Player trade slot offer | y | observed | h |
| 0x035 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x036 | ITEM_TRANSFER | 3 | Trade items to an NPC or point | y | observed | h |
| 0x037 | ITEM_USE | 2 | Use an item | y | observed | h |
| 0x038 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x039 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x03A | ITEM_STACK | 1 | Sort and stack inventory | y | observed | m |
| 0x03B | SUBCONTAINER | 3 | Mannequin equip and placement |  | observed | m |
| 0x03C | BLACK_LIST | 1 | Blacklist list request |  | observed | m |
| 0x03D | BLACK_EDIT | 1 | Blacklist add and remove |  | observed | m |
| 0x041 | TROPHY_ENTRY | 1 | Treasure pool lot | y | observed | h |
| 0x042 | TROPHY_ABSENCE | 1 | Treasure pool pass | y | observed | h |
| 0x04B | FRAGMENTS | 1 | Server message request | y | observed | m |
| 0x04D | PBX | 1 | Delivery Box | y | observed | h |
| 0x04E | AUC | 1 | Auction House | y | observed | h |
| 0x050 | EQUIP_SET | 1 | Equip one item | y | observed | h |
| 0x051 | EQUIPSET_SET | 2 | Equip. Set apply |  | observed | m |
| 0x052 | EQUIPSET_CHECK | 1 | Equip. Set validity check |  | alias | m |
| 0x053 | LOCKSTYLE | 2 | Style Lock | y | observed | h |
| 0x058 | RECIPE | 5 | Guild recipe advice query |  | observed | m |
| 0x059 | EFFECTEND | 2 | Synthesis animation end |  | observed | m |
| 0x05A | REQCONQUEST | 1 | Conquest information request | y | observed | m |
| 0x05B | EVENTEND | 2 | Event end / update reply | y | shared-mechanism | h |
| 0x05C | EVENTENDXZY | 1 | Event end with position | y | shared-mechanism | m |
| 0x05D | MOTION | 1 | Emote | y | observed | h |
| 0x05E | MAPRECT | 1 | Zone-line crossing request | y | observed | h |
| 0x060 | PASSWARDS | 1 | Event text entry reply |  | observed | m |
| 0x061 | CLISTATUS | 1 | Character status refresh request | y | shared-mechanism | m |
| 0x063 | DIG | 1 | Chocobo dig completion |  | observed | m |
| 0x064 | SCENARIOITEM | 1 | Key item seen marker | y | observed | h |
| 0x066 | FISHING | 1 | Fishing (older state machine) |  | alias | m |
| 0x06E | GROUP_SOLICIT_REQ | 1 | Party or alliance invite | y | observed | h |
| 0x06F | GROUP_LEAVE | 1 | Leave party or alliance | y | observed | h |
| 0x070 | GROUP_BREAKUP | 1 | Disband party or alliance | y | observed | h |
| 0x071 | GROUP_STRIKE | 2 | Kick from party, alliance or linkshell | y | observed | h |
| 0x072 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x073 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x074 | GROUP_SOLICIT_RES | 1 | Invite response (/join, /decline) | y | observed | h |
| 0x075 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x076 | GROUP_LIST_REQ | 1 | Party table request | y | shared-mechanism | m |
| 0x077 | GROUP_CHANGE2 | 1 | Leader or rank change (party, alliance, linkshell) | y | observed | h |
| 0x078 | GROUP_CHECKID | 1 | Member List request | y | observed | h |
| 0x082 | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x083 | SHOP_BUY | 1 | Vendor buy | y | observed | h |
| 0x084 | SHOP_SELL_REQ | 1 | Vendor sell price request | y | observed | h |
| 0x085 | SHOP_SELL_SET | 1 | Vendor sell confirm | y | observed | h |
| 0x08C | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x08D | - | 1 | None reachable (dead sender) |  | excluded | m |
| 0x096 | COMBINE_ASK | 1 | Synthesis request | y | observed | h |
| 0x09B | CHOCOBO_RACE_REQ | 2 | Chocobo race card and race data request |  | gap | m |
| 0x0A0 | SWITCH_PROPOSAL | 1 | Poll: /nominate |  | observed | m |
| 0x0A1 | SWITCH_VOTE | 1 | Poll: /vote |  | observed | m |
| 0x0A2 | DICE | 1 | /random | y | observed | h |
| 0x0AA | GUILD_BUY | 1 | Guild shop buy | y | observed | h |
| 0x0AB | GUILD_BUYLIST | 1 | Guild shop buy list request | y | observed | h |
| 0x0AC | GUILD_SELL | 1 | Guild shop sell | y | observed | h |
| 0x0AD | GUILD_SELLLIST | 1 | Guild shop: sell price list request | y | observed | m |
| 0x0B5 | CHAT_STD | 1 | Chat: send say/shout/party/linkshell line | y | observed | m |
| 0x0B6 | CHAT_NAME | 1 | Chat: send /tell | y | observed | h |
| 0x0B7 | ASSIST_CHANNEL | 1 | Assist channel moderation: Warn, Thumbs Up, Mute and Mute List delete |  | observed | m |
| 0x0BE | MERITS | 1 | Merit Points: raise, lower and mode switch |  | observed | m |
| 0x0BF | JOB_POINTS_SPEND | 1 | Job Points: spend a point |  | observed | m |
| 0x0C0 | JOB_POINTS_REQ | 1 | Job Points: data request on menu open |  | observed | m |
| 0x0C1 | ALTER_EGO_POINTS | 1 | Trust Ascension: spend alter ego points |  | observed | m |
| 0x0C2 | - | 1 | Trust Ascension: info data request |  | observed | m |
| 0x0C3 | GROUP_COMLINK_MAKE | 1 | Linkshell: Create Pearl | y | observed | h |
| 0x0C4 | GROUP_COMLINK_ACTIVE | 1 | Linkshell: activate or equip a shell or pearl | y | observed | m |
| 0x0C9 | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0CA | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0CB | MYROOM_IS | 1 | Mog House: Open Mog / Close Mog | y | observed | h |
| 0x0CD | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0CE | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0CF | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0D0 | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0D1 | - | 2 | none (unreachable sender) |  | excluded | m |
| 0x0D2 | MAP_GROUP | 1 | Map: party member position request |  | observed | m |
| 0x0D3 | FAQ_GMCALL | 4 | Help Desk: GM call / support request |  | observed | m |
| 0x0D4 | FAQ_GMPARAM | 1 | Help Desk: support parameter request |  | observed | m |
| 0x0D5 | ACK_GMMSG | 1 | Help Desk: a leaf answer on the first row acknowledges the stored GM notice and closes the Help Desk |  | observed | m |
| 0x0D8 | DUNGEON_PARAM | 1 | Maze Monger: voucher and rune selection |  | observed | m |
| 0x0DB | CONFIG_LANGUAGE | 1 | Config: chat filter state | y | observed | h |
| 0x0DC | CONFIG | 1 | Option commands: on/off toggles (/anon, /blockaid and similar) | y | observed | m |
| 0x0DD | EQUIP_INSPECT | 1 | Check (/check) a target | y | observed | h |
| 0x0DE | INSPECT_MESSAGE | 1 | Bazaar: Edit Comment | y | observed | h |
| 0x0E0 | SET_USERMSG | 2 | Search comment: set or update | y | observed | m |
| 0x0E1 | GET_LSMSG | 1 | Linkshell message: read | y | observed | m |
| 0x0E2 | SET_LSMSG | 2 | Linkshell message: set or clear |  | observed | m |
| 0x0E4 | GET_LSPRIV | 1 | Linkshell message: permission level |  | observed | m |
| 0x0E7 | REQLOGOUT | 1 | /logout and /shutdown | y | observed | h |
| 0x0E8 | CAMP | 2 | /heal (rest) | y | observed | h |
| 0x0E9 | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0EA | SIT | 1 | /sit | y | observed | h |
| 0x0EB | REQSUBMAPNUM | 1 | Event VM: sub-map number query | y | shared-mechanism | m |
| 0x0EC | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x0F0 | RESCUE | 1 | Help Desk: rescue (stuck) request |  | observed | m |
| 0x0F1 | BUFFCANCEL | 1 | Status: manual cancel of an enhancement | y | observed | h |
| 0x0F2 | SUBMAPCHANGE | 1 | Map: sub-map (floor) change | y | observed | m |
| 0x0F4 | TRACKING_LIST | 1 | Wide Scan: list request | y | observed | m |
| 0x0F5 | TRACKING_START | 1 | Wide Scan: start tracking | y | observed | m |
| 0x0F6 | TRACKING_END | 1 | Wide Scan: stop tracking | y | observed | m |
| 0x0FA | MYROOM_LAYOUT | 2 | Mog House: place furniture | y | observed | m |
| 0x0FB | MYROOM_BANKIN | 1 | Mog House: put furniture away |  | observed | m |
| 0x0FC | MYROOM_PLANT_ADD | 1 | Gardening: plant seeds or feed a crystal |  | observed | m |
| 0x0FD | MYROOM_PLANT_CHECK | 1 | Gardening: Examine a pot |  | observed | m |
| 0x0FE | MYROOM_PLANT_CROP | 1 | Gardening: Harvest (flag 0) or Empty Pot (flag 1) on a planted pot |  | alias | h |
| 0x0FF | MYROOM_PLANT_STOP | 1 | Gardening: Dry Flowers on a planted pot |  | alias | h |
| 0x100 | MYROOM_JOB | 2 | Mog House: Change Jobs | y | observed | h |
| 0x101 | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x102 | EXTENDED_JOB | 1 | Job set editors: Blue Magic, automaton, Monstrosity | y | observed | m |
| 0x104 | BAZAAR_EXIT | 1 | Bazaar: leave a browsed bazaar | y | observed | m |
| 0x105 | BAZAAR_LIST | 1 | Bazaar: request a seller's wares | y | observed | h |
| 0x106 | BAZAAR_BUY | 1 | Bazaar: buy an item | y | observed | m |
| 0x109 | BAZAAR_OPEN | 1 | Bazaar: open price setting | y | observed | m |
| 0x10A | BAZAAR_ITEMSET | 1 | Bazaar: set or clear an item price | y | observed | m |
| 0x10B | BAZAAR_CLOSE | 1 | Bazaar: close price setting (open for business) | y | observed | m |
| 0x10C | ROE_START | 1 | Records of Eminence: undertake an objective |  | observed | m |
| 0x10D | ROE_REMOVE | 1 | Records of Eminence: remove an objective |  | observed | m |
| 0x10E | ROE_CLAIM | 0 | Records of Eminence: claim a completed objective |  | observed | l |
| 0x10F | CURRENCIES_1 | 1 | Status > Currencies page request | y | observed | h |
| 0x110 | FISHING_2 | 1 | Fishing: cast, fight and result actions | y | observed | m |
| 0x111 | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x112 | BATTLEFIELD_REQ | 3 | Map: server-provided location markers |  | observed | l |
| 0x113 | SITCHAIR | 1 | /sitchair |  | observed | m |
| 0x114 | MAP_MARKERS | 1 | Full Map: teleport-point markers and their registered state |  | gap | m |
| 0x115 | CURRENCIES_2 | 1 | Status > Currencies 2 page request | y | observed | h |
| 0x116 | UNITY_MENU | 1 | Status > Unity > Ranking Info request |  | observed | m |
| 0x117 | UNITY_QUEST | 1 | Quests window: request a Unity and Plaudits refresh after a new s2c 0x110 |  | observed | m |
| 0x118 | UNITY_TOGGLE | 1 | Unity chat Active/Inactive | y | observed | m |
| 0x119 | EMOTE_LIST | 1 | Emote List request | y | observed | m |
| 0x11A | - | 1 | none (unreachable sender) |  | excluded | m |
| 0x11B | MASTERY_DISPLAY | 1 | /jobmasterdisp | y | observed | m |
| 0x11C | PARTY_REQUEST | 1 | Party Request: add or remove a request |  | observed | m |
| 0x11D | JUMP | 1 | /jump |  | observed | m |

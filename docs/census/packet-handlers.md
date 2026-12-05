# Packet handler discovery surface (kuluu-next-f6s0.66)

Census surface nine: the S2C packet ids the pinned reference client handles and the C2S ids it builds. Machine-readable form: `docs/census/packet-handlers.json`.

## Method and identity

Desk survey, no client launched. Reference: `reference/xi-on-anything` generated C for FFXiMain.dll 30261102_0, read as evidence only. Nothing was copied.

1. The receive loop in the generated C masks the packet id with 0x1FF and calls two handler tables held in one network object: stage 1 (offset +0x44730) and stage 2 (offset +0x442b4). Both reject ids from 0x11F up.
2. Stage-2 handlers are registered with a store routine that takes (id, handler). Constant-argument call sites: 108. Stage-1 handlers use the sibling store routine: 87 call sites, 85 distinct ids. Ids 0xB5 and 0xB6 are stored twice; the second handler argument is not a constant (register or zero), so a runtime replacement exists.
3. When no stage-1 handler exists the loop logs an error path. The union of both tables is therefore the handled set.
4. C2S ids come from call sites of the client send routine, which takes the id as its first stack argument. 189 sites, all with a constant id, 153 distinct ids.
5. Joins: LSB `PacketS2C` and `PacketC2S` enums (nominate names only), `ffxi-proto/src/map.rs` constants referenced from `kuluu-session` and `kuluu` (Kuluu reference), `scripts/synthetic-provider/registry.json` (packet recipes), and every record in `docs/feature-census-gaps/*.json`, `docs/parity-scorecard/*.json` and `docs/reference-citation-*-contracts.json` that names the id (hex near packet, s2c, opcode or handler words) or the LSB name.

Limits. The id join is textual and the census registers do not index by packet, so `unmapped` means no register text names the id or LSB name, not that no feature uses it. Kuluu reference counts only `map::s2c::` and `map::c2s::` constants; codec constants such as `SIT` and `BUFFCANCEL` in `kuluu-session/src/session/codec.rs` are missed. Ids 0x005 to 0x00B and similar appear only in stage 1, so they are pre-session or control messages. LSB class files exist for all but 7 ids that LSB defines but implements through shared entity classes (0x00D, 0x00E, 0x037, 0x067, 0x068, 0x072, 0x081). Handler field layouts were not read here; layouts stay with the per-feature Beads.

## Totals


- S2C ids handled by the reference: 168 (stage 1 only 60, stage 2 only 83, both 25).
- LSB defines 150 S2C ids; all 150 have a reference handler. The reference also handles 18 ids that LSB never names (listed below).
- S2C dispositions: census-mapped 68, kuluu-handled-no-census-link 51, handler-cited-only 27, unmapped 22.
- C2S ids the reference builds: 153 distinct, 189 send sites. LSB defines 130; 24 reference-sent ids have no LSB name (below); LSB name 0x10E REQSUBMAPNUM is never sent by the reference at a constant-id site.
- C2S dispositions: census-mapped 65, kuluu-handled-no-census-link 35, unmapped 27, handler-cited-only 26, lsb-only-reference-never-sends 1.

Disposition meanings: `census-mapped` has a gap, scorecard row or citation record naming the id or LSB name (links in the JSON). `handler-cited-only` appears only in a reference-citation record. `kuluu-handled-no-census-link` has a Kuluu decoder or builder but no register text names it. `unmapped` has neither.

## S2C ids the reference handles that LSB never names

Ids: 0x011, 0x014, 0x016, 0x024, 0x02B, 0x02C, 0x040, 0x054, 0x064, 0x098, 0x099, 0x09A, 0x09B, 0x09C, 0x09D, 0x09E, 0x10F, 0x11B.

LSB cannot send them, so no LSB trial produces them. Route for every one: the synthetic provider. `!inject` pushes a raw s2c packet file to the commanding character (`docs/synthetic-provider.md`), so a recipe can be authored once the handler layout is observed in the reference. Only 0x11B has a registry recipe today. Retail-only is not needed unless the layout cannot be recovered from the handler; none has been tried. Fourteen of them (all except 0x024, 0x02B, 0x02C and 0x11B, which are stage-1 only) have a stage-2 handler only, so the handler body is the only evidence.

## C2S ids the reference sends that LSB never names

0x00B, 0x02A, 0x035, 0x038, 0x039, 0x072, 0x073, 0x075, 0x082, 0x08C, 0x08D, 0x0C2, 0x0C9, 0x0CA, 0x0CD, 0x0CE, 0x0CF, 0x0D0, 0x0D1, 0x0E9, 0x0EC, 0x101, 0x111, 0x11A.

Several (0x0CD to 0x0D1, 0x0C2) sit in the 0xC0-0xD5 block that LSB names for other ids. LSB receives and ignores unknown ids, so the observable is the reference client's outgoing bytes, captured by the reference platform layer. Route: reference-side capture of the trigger, then a Kuluu-owned builder. LSB-never-receives means no server response is expected; use the synthetic provider only if a reply packet is needed.

## Proposed new gaps (unmapped S2C handlers)

No register edit was made. Each row needs a census gap with an owner Bead; the nearest existing Bead is named where one exists.

| S2C ids | Feature candidate | Nearest existing work |
|---|---|---|
| 0x013 GMCOMMAND, 0x0B7 GMSCITEM | GM-only. Retail-only reason: GM tools are outside the player baseline. Excluded unless a GM trial is wanted. | - |
| 0x02F DIG | Chocobo digging result and animation. | check f6s0.29 gathering |
| 0x03A MAGICSCHEDULOR | Spell scheduling data. Layout unknown; observe handler and the trigger. | - |
| 0x041 BLACK_LIST | Blacklist (/blacklist) list. | communication gaps |
| 0x08D JOB_POINTS | Job Points data window and stats. | f6s0.17 jobs |
| 0x096 MYROOM_ENTER, 0x097 MYROOM_EXIT, 0x0FA MYROOM_OPERATION | Mog House enter, exit and furniture operation. | f6s0.24 |
| 0x099, 0x09A, 0x09D, 0x09E (no LSB name) | Four handled ids with no name anywhere in the cheap sources. Needs handler reading to name the feature. | - |
| 0x0E2 GROUP_LIST2 | Extended party list (alliance members). | party gaps |
| 0x10A BAZAAR_SALE | Seller-side bazaar sale notice. | bazaar gaps |
| 0x10F (no LSB name) | Stage-2 handler with no LSB name. Needs handler reading. | - |
| 0x112 ROE_LOG | Records of Eminence progress log. | f6s0.21.5 |
| 0x116 EQUIPSET_VALID, 0x117 EQUIPSET_RES | Equipment sets menu validity and result. | equipment gaps |
| 0x11C LOCKSTYLE_ERROR | Lockstyle error line. | equipment gaps |
| 0x11D PARTYREQ | Party request packet. | party gaps |
| 0x11E JUMP | Jump packet (client jump). | movement gaps |

Nearest-work column is a nomination from names only; check each Bead before linking. The 27 C2S ids with no census text (see JSON, `disposition: unmapped`) are proposed together as one gap per feature family once the trigger is known; the 24 non-LSB C2S ids above lead the list because no LSB fixture can tell what they mean.

## Next checks

1. Read the stage-2 handler for each of the 18 non-LSB S2C ids and the four unnamed ones, record layout and observable effect, and name the feature. Evidence only, then file one gap each.
2. Pair the unnamed C2S ids with the reference actions that send them (capture at the platform layer around the call site).
3. Run `scripts/synthetic_provider.py` recipes for any S2C id whose layout is recorded, and score paired.
4. Re-run the join when the census gap register changes; `docs/census/packet-handlers.json` keeps the per-id links.

## S2C table

Stage: B = stage-1 handler, A = stage-2 handler. K = Kuluu references the id. SP = synthetic provider registry names it.

| Id | LSB name | Stage | K | SP | Disposition |
|---|---|---|---|---|---|
| 0x005 | PACKETCONTROL | B |  |  | handler-cited-only |
| 0x006 | NARAKU | B |  |  | handler-cited-only |
| 0x008 | ENTERZONE | B | y |  | census-mapped |
| 0x009 | MESSAGE | B | y | y | census-mapped |
| 0x00A | LOGIN | B | y |  | kuluu-handled-no-census-link |
| 0x00B | LOGOUT | BA | y |  | kuluu-handled-no-census-link |
| 0x00D | CHAR_PC | BA | y | y | census-mapped |
| 0x00E | CHAR_NPC | BA | y | y | census-mapped |
| 0x011 | - | A |  |  | census-mapped |
| 0x012 | GM | B |  |  | census-mapped |
| 0x013 | GMCOMMAND | B |  |  | unmapped |
| 0x014 | - | A |  |  | handler-cited-only |
| 0x016 | - | A |  |  | handler-cited-only |
| 0x017 | CHAT_STD | B | y | y | census-mapped |
| 0x01B | JOB_INFO | A | y | y | kuluu-handled-no-census-link |
| 0x01C | ITEM_MAX | B | y |  | kuluu-handled-no-census-link |
| 0x01D | ITEM_SAME | B | y |  | kuluu-handled-no-census-link |
| 0x01E | ITEM_NUM | BA | y |  | kuluu-handled-no-census-link |
| 0x01F | ITEM_LIST | BA | y |  | kuluu-handled-no-census-link |
| 0x020 | ITEM_ATTR | BA | y |  | kuluu-handled-no-census-link |
| 0x021 | ITEM_TRADE_REQ | BA | y |  | kuluu-handled-no-census-link |
| 0x022 | ITEM_TRADE_RES | BA | y |  | kuluu-handled-no-census-link |
| 0x023 | ITEM_TRADE_LIST | BA | y |  | census-mapped |
| 0x024 | - | B |  |  | census-mapped |
| 0x025 | ITEM_TRADE_MYLIST | B | y |  | kuluu-handled-no-census-link |
| 0x026 | ITEM_SUBCONTAINER | B |  |  | handler-cited-only |
| 0x027 | TALKNUMWORK2 | A | y | y | census-mapped |
| 0x028 | BATTLE2 | A | y | y | census-mapped |
| 0x029 | BATTLE_MESSAGE | A | y | y | kuluu-handled-no-census-link |
| 0x02A | TALKNUMWORK | A | y | y | census-mapped |
| 0x02B | - | B |  |  | handler-cited-only |
| 0x02C | - | B |  |  | census-mapped |
| 0x02D | BATTLE_MESSAGE2 | A | y |  | kuluu-handled-no-census-link |
| 0x02E | OPENMOGMENU | A | y |  | census-mapped |
| 0x02F | DIG | A |  |  | unmapped |
| 0x030 | EFFECT | A |  |  | census-mapped |
| 0x031 | RECIPE | A |  |  | handler-cited-only |
| 0x032 | EVENT | A | y |  | census-mapped |
| 0x033 | EVENTSTR | A | y |  | census-mapped |
| 0x034 | EVENTNUM | A | y |  | census-mapped |
| 0x036 | TALKNUM | A | y | y | kuluu-handled-no-census-link |
| 0x037 | SERVERSTATUS | A | y | y | census-mapped |
| 0x038 | SCHEDULOR | A |  | y | census-mapped |
| 0x039 | MAPSCHEDULOR | A |  |  | census-mapped |
| 0x03A | MAGICSCHEDULOR | A |  |  | unmapped |
| 0x03B | EVENTMES | A |  |  | handler-cited-only |
| 0x03C | SHOP_LIST | BA | y |  | kuluu-handled-no-census-link |
| 0x03D | SHOP_SELL | BA | y |  | kuluu-handled-no-census-link |
| 0x03E | SHOP_OPEN | BA | y |  | kuluu-handled-no-census-link |
| 0x03F | SHOP_BUY | BA | y |  | kuluu-handled-no-census-link |
| 0x040 | - | A |  |  | handler-cited-only |
| 0x041 | BLACK_LIST | B |  |  | unmapped |
| 0x042 | BLACK_EDIT | B |  |  | handler-cited-only |
| 0x043 | TALKNUMNAME | A | y | y | kuluu-handled-no-census-link |
| 0x044 | EXTENDED_JOB | B |  |  | census-mapped |
| 0x047 | TRANSLATE | B |  |  | handler-cited-only |
| 0x048 | LINK_CONCIERGE | A |  |  | handler-cited-only |
| 0x049 | ITEMSEARCH | B | y |  | kuluu-handled-no-census-link |
| 0x04B | PBX_RESULT | A | y |  | kuluu-handled-no-census-link |
| 0x04C | AUC | A | y |  | census-mapped |
| 0x04D | FRAGMENTS | A | y |  | census-mapped |
| 0x04F | EQUIP_CLEAR | B | y |  | census-mapped |
| 0x050 | EQUIP_LIST | B | y |  | kuluu-handled-no-census-link |
| 0x051 | GRAP_LIST | A | y |  | kuluu-handled-no-census-link |
| 0x052 | EVENTUCOFF | A | y |  | census-mapped |
| 0x053 | SYSTEMMES | A | y | y | census-mapped |
| 0x054 | - | A |  |  | handler-cited-only |
| 0x055 | SCENARIOITEM | A | y |  | kuluu-handled-no-census-link |
| 0x056 | MISSION | A |  |  | handler-cited-only |
| 0x057 | WEATHER | A | y |  | kuluu-handled-no-census-link |
| 0x058 | ASSIST | A | y |  | census-mapped |
| 0x059 | FRIENDPASS | A |  |  | handler-cited-only |
| 0x05A | MOTIONMES | A | y |  | census-mapped |
| 0x05B | WPOS | A | y |  | census-mapped |
| 0x05C | PENDINGNUM | A | y |  | census-mapped |
| 0x05D | PENDINGSTR | A | y | y | kuluu-handled-no-census-link |
| 0x05E | CONQUEST | A | y | y | census-mapped |
| 0x05F | MUSIC | A | y | y | census-mapped |
| 0x060 | MUSICVOLUME | A | y |  | kuluu-handled-no-census-link |
| 0x061 | CLISTATUS | A | y | y | census-mapped |
| 0x062 | CLISTATUS2 | A | y |  | kuluu-handled-no-census-link |
| 0x063 | MISCDATA | A | y |  | census-mapped |
| 0x064 | - | A |  |  | handler-cited-only |
| 0x065 | WPOS2 | A | y |  | census-mapped |
| 0x067 | ENTITY_UPDATE1 | A | y | y | census-mapped |
| 0x068 | ENTITY_UPDATE2 | A | y |  | kuluu-handled-no-census-link |
| 0x069 | CHOCOBO_RACING | B |  | y | census-mapped |
| 0x06F | COMBINE_ANS | B | y |  | census-mapped |
| 0x070 | COMBINE_INF | B | y |  | kuluu-handled-no-census-link |
| 0x071 | INFLUENCE | A |  | y | census-mapped |
| 0x072 | UNKNOWN_072 | A |  |  | handler-cited-only |
| 0x073 | CHOCOBO_TOTEBOARD | B |  | y | census-mapped |
| 0x074 | CHOCOBO_LIST | B |  | y | census-mapped |
| 0x075 | BATTLEFIELD | A |  | y | census-mapped |
| 0x076 | GROUP_EFFECTS | A |  |  | handler-cited-only |
| 0x077 | ENTITY_VIS | A | y |  | census-mapped |
| 0x078 | SWITCH_START | B |  |  | census-mapped |
| 0x079 | SWITCH_PROC | B |  |  | handler-cited-only |
| 0x081 | UNKNOWN_081 | A |  |  | handler-cited-only |
| 0x082 | GUILD_BUY | BA | y |  | kuluu-handled-no-census-link |
| 0x083 | GUILD_BUYLIST | B | y |  | census-mapped |
| 0x084 | GUILD_SELL | BA | y |  | census-mapped |
| 0x085 | GUILD_SELLLIST | B | y |  | census-mapped |
| 0x086 | GUILD_OPEN | BA | y |  | kuluu-handled-no-census-link |
| 0x08C | MERIT | B |  |  | handler-cited-only |
| 0x08D | JOB_POINTS | B |  |  | unmapped |
| 0x08E | GP_SERV_PACKET_ALTER_EGO_POINTS | B |  | y | census-mapped |
| 0x096 | MYROOM_ENTER | A |  |  | unmapped |
| 0x097 | MYROOM_EXIT | A |  |  | unmapped |
| 0x098 | - | A |  |  | handler-cited-only |
| 0x099 | - | A |  |  | unmapped |
| 0x09A | - | A |  |  | unmapped |
| 0x09B | - | A |  |  | handler-cited-only |
| 0x09C | - | A |  |  | handler-cited-only |
| 0x09D | - | A |  |  | unmapped |
| 0x09E | - | A |  |  | unmapped |
| 0x0A0 | MAP_GROUP | A |  |  | handler-cited-only |
| 0x0AA | MAGIC_DATA | B | y |  | census-mapped |
| 0x0AB | FEAT_DATA | B |  |  | census-mapped |
| 0x0AC | COMMAND_DATA | B | y |  | kuluu-handled-no-census-link |
| 0x0AD | DUNGEON | B |  | y | census-mapped |
| 0x0AE | MOUNT_DATA | B | y |  | kuluu-handled-no-census-link |
| 0x0B4 | CONFIG | BA | y |  | census-mapped |
| 0x0B5 | FAQ_GMPARAM | B |  |  | census-mapped |
| 0x0B6 | SET_GMMSG | B |  |  | census-mapped |
| 0x0B7 | GMSCITEM | A |  |  | unmapped |
| 0x0BF | REGISTRATION | A |  |  | census-mapped |
| 0x0C8 | GROUP_TBL | B | y |  | kuluu-handled-no-census-link |
| 0x0C9 | EQUIP_INSPECT | B | y | y | census-mapped |
| 0x0CA | INSPECT_MESSAGE | BA | y |  | kuluu-handled-no-census-link |
| 0x0CC | LINKSHELL_MESSAGE | B |  |  | census-mapped |
| 0x0D2 | TROPHY_LIST | B | y |  | kuluu-handled-no-census-link |
| 0x0D3 | TROPHY_SOLUTION | B | y |  | kuluu-handled-no-census-link |
| 0x0DC | GROUP_SOLICIT_REQ | BA | y | y | census-mapped |
| 0x0DD | GROUP_LIST | B | y |  | census-mapped |
| 0x0DE | GROUP_SOLICIT_NO | B |  | y | census-mapped |
| 0x0DF | GROUP_ATTR | B | y |  | kuluu-handled-no-census-link |
| 0x0E0 | GROUP_COMLINK | B |  |  | handler-cited-only |
| 0x0E1 | GROUP_CHECKID | B | y |  | census-mapped |
| 0x0E2 | GROUP_LIST2 | B |  |  | unmapped |
| 0x0E6 | BALLISTA | A |  | y | census-mapped |
| 0x0F4 | TRACKING_LIST | B | y |  | kuluu-handled-no-census-link |
| 0x0F5 | TRACKING_POS | B | y |  | kuluu-handled-no-census-link |
| 0x0F6 | TRACKING_STATE | BA | y |  | kuluu-handled-no-census-link |
| 0x0F9 | RES | A | y |  | kuluu-handled-no-census-link |
| 0x0FA | MYROOM_OPERATION | A |  |  | unmapped |
| 0x105 | BAZAAR_LIST | B | y |  | kuluu-handled-no-census-link |
| 0x106 | BAZAAR_BUY | BA | y |  | kuluu-handled-no-census-link |
| 0x107 | BAZAAR_CLOSE | BA | y |  | kuluu-handled-no-census-link |
| 0x108 | BAZAAR_SHOPPING | BA | y |  | kuluu-handled-no-census-link |
| 0x109 | BAZAAR_SELL | BA | y |  | kuluu-handled-no-census-link |
| 0x10A | BAZAAR_SALE | B |  |  | unmapped |
| 0x10E | REQSUBMAPNUM | A |  |  | handler-cited-only |
| 0x10F | - | A |  |  | unmapped |
| 0x110 | UNITY | A |  | y | census-mapped |
| 0x111 | ROE_ACTIVELOG | A |  | y | census-mapped |
| 0x112 | ROE_LOG | A |  |  | unmapped |
| 0x113 | CURRENCIES_1 | A | y | y | kuluu-handled-no-census-link |
| 0x115 | FISH | A | y | y | census-mapped |
| 0x116 | EQUIPSET_VALID | B |  |  | unmapped |
| 0x117 | EQUIPSET_RES | B |  |  | unmapped |
| 0x118 | CURRENCIES_2 | A | y | y | census-mapped |
| 0x119 | ABIL_RECAST | A | y |  | kuluu-handled-no-census-link |
| 0x11A | EMOTE_LIST | A | y |  | kuluu-handled-no-census-link |
| 0x11B | - | B |  | y | census-mapped |
| 0x11C | LOCKSTYLE_ERROR | B |  |  | unmapped |
| 0x11D | PARTYREQ | BA |  |  | unmapped |
| 0x11E | JUMP | A |  |  | unmapped |

## C2S table

Sites = constant-id send call sites in the reference. K = Kuluu references the id through `map::c2s::`.

| Id | LSB name | Sites | K | Disposition |
|---|---|---|---|---|
| 0x00A | LOGIN | 3 | y | census-mapped |
| 0x00B | - | 2 |  | handler-cited-only |
| 0x00C | GAMEOK | 1 | y | kuluu-handled-no-census-link |
| 0x00D | NETEND | 1 |  | census-mapped |
| 0x00F | CLSTAT | 1 |  | handler-cited-only |
| 0x011 | ZONE_TRANSITION | 1 | y | census-mapped |
| 0x015 | POS | 1 | y | kuluu-handled-no-census-link |
| 0x016 | CHARREQ | 1 |  | census-mapped |
| 0x017 | CHARREQ2 | 1 |  | census-mapped |
| 0x01A | ACTION | 1 | y | census-mapped |
| 0x01B | FRIENDPASS | 4 |  | unmapped |
| 0x01C | COMMAND_DATA_REQ | 1 |  | handler-cited-only |
| 0x01E | GM | 2 |  | handler-cited-only |
| 0x01F | GMCOMMAND | 1 |  | handler-cited-only |
| 0x028 | ITEM_DUMP | 1 | y | census-mapped |
| 0x029 | ITEM_MOVE | 1 | y | kuluu-handled-no-census-link |
| 0x02A | - | 1 |  | census-mapped |
| 0x02B | TRANSLATE | 1 |  | handler-cited-only |
| 0x02C | ITEMSEARCH | 1 | y | census-mapped |
| 0x032 | TRADE_REQ | 1 | y | kuluu-handled-no-census-link |
| 0x033 | TRADE_RES | 4 | y | census-mapped |
| 0x034 | TRADE_LIST | 1 | y | census-mapped |
| 0x035 | - | 1 |  | census-mapped |
| 0x036 | ITEM_TRANSFER | 3 | y | census-mapped |
| 0x037 | ITEM_USE | 2 |  | census-mapped |
| 0x038 | - | 1 |  | census-mapped |
| 0x039 | - | 1 |  | handler-cited-only |
| 0x03A | ITEM_STACK | 1 | y | census-mapped |
| 0x03B | SUBCONTAINER | 3 |  | handler-cited-only |
| 0x03C | BLACK_LIST | 1 |  | census-mapped |
| 0x03D | BLACK_EDIT | 1 |  | census-mapped |
| 0x041 | TROPHY_ENTRY | 1 | y | kuluu-handled-no-census-link |
| 0x042 | TROPHY_ABSENCE | 1 | y | kuluu-handled-no-census-link |
| 0x04B | FRAGMENTS | 1 | y | kuluu-handled-no-census-link |
| 0x04D | PBX | 1 | y | census-mapped |
| 0x04E | AUC | 1 | y | kuluu-handled-no-census-link |
| 0x050 | EQUIP_SET | 1 | y | kuluu-handled-no-census-link |
| 0x051 | EQUIPSET_SET | 2 |  | census-mapped |
| 0x052 | EQUIPSET_CHECK | 1 |  | census-mapped |
| 0x053 | LOCKSTYLE | 2 | y | census-mapped |
| 0x058 | RECIPE | 5 |  | handler-cited-only |
| 0x059 | EFFECTEND | 2 |  | handler-cited-only |
| 0x05A | REQCONQUEST | 1 | y | census-mapped |
| 0x05B | EVENTEND | 2 | y | census-mapped |
| 0x05C | EVENTENDXZY | 1 | y | census-mapped |
| 0x05D | MOTION | 1 | y | kuluu-handled-no-census-link |
| 0x05E | MAPRECT | 1 |  | census-mapped |
| 0x060 | PASSWARDS | 1 |  | handler-cited-only |
| 0x061 | CLISTATUS | 1 | y | kuluu-handled-no-census-link |
| 0x063 | DIG | 1 |  | census-mapped |
| 0x064 | SCENARIOITEM | 1 | y | kuluu-handled-no-census-link |
| 0x066 | FISHING | 1 |  | handler-cited-only |
| 0x06E | GROUP_SOLICIT_REQ | 1 |  | census-mapped |
| 0x06F | GROUP_LEAVE | 1 |  | census-mapped |
| 0x070 | GROUP_BREAKUP | 1 |  | handler-cited-only |
| 0x071 | GROUP_STRIKE | 2 |  | census-mapped |
| 0x072 | - | 1 |  | handler-cited-only |
| 0x073 | - | 1 |  | census-mapped |
| 0x074 | GROUP_SOLICIT_RES | 1 |  | census-mapped |
| 0x075 | - | 1 |  | census-mapped |
| 0x076 | GROUP_LIST_REQ | 1 | y | kuluu-handled-no-census-link |
| 0x077 | GROUP_CHANGE2 | 1 |  | census-mapped |
| 0x078 | GROUP_CHECKID | 1 | y | census-mapped |
| 0x082 | - | 1 |  | handler-cited-only |
| 0x083 | SHOP_BUY | 1 | y | census-mapped |
| 0x084 | SHOP_SELL_REQ | 1 | y | kuluu-handled-no-census-link |
| 0x085 | SHOP_SELL_SET | 1 | y | kuluu-handled-no-census-link |
| 0x08C | - | 1 |  | handler-cited-only |
| 0x08D | - | 1 |  | unmapped |
| 0x096 | COMBINE_ASK | 1 | y | census-mapped |
| 0x09B | CHOCOBO_RACE_REQ | 2 |  | census-mapped |
| 0x0A0 | SWITCH_PROPOSAL | 1 |  | handler-cited-only |
| 0x0A1 | SWITCH_VOTE | 1 |  | unmapped |
| 0x0A2 | DICE | 1 | y | kuluu-handled-no-census-link |
| 0x0AA | GUILD_BUY | 1 | y | census-mapped |
| 0x0AB | GUILD_BUYLIST | 1 | y | census-mapped |
| 0x0AC | GUILD_SELL | 1 | y | census-mapped |
| 0x0AD | GUILD_SELLLIST | 1 | y | kuluu-handled-no-census-link |
| 0x0B5 | CHAT_STD | 1 | y | census-mapped |
| 0x0B6 | CHAT_NAME | 1 |  | census-mapped |
| 0x0B7 | ASSIST_CHANNEL | 1 |  | census-mapped |
| 0x0BE | MERITS | 1 |  | unmapped |
| 0x0BF | JOB_POINTS_SPEND | 1 |  | handler-cited-only |
| 0x0C0 | JOB_POINTS_REQ | 1 |  | unmapped |
| 0x0C1 | ALTER_EGO_POINTS | 1 |  | census-mapped |
| 0x0C2 | - | 1 |  | unmapped |
| 0x0C3 | GROUP_COMLINK_MAKE | 1 | y | kuluu-handled-no-census-link |
| 0x0C4 | GROUP_COMLINK_ACTIVE | 1 | y | census-mapped |
| 0x0C9 | - | 1 |  | census-mapped |
| 0x0CA | - | 1 |  | handler-cited-only |
| 0x0CB | MYROOM_IS | 1 | y | census-mapped |
| 0x0CD | - | 1 |  | unmapped |
| 0x0CE | - | 1 |  | unmapped |
| 0x0CF | - | 1 |  | unmapped |
| 0x0D0 | - | 1 |  | unmapped |
| 0x0D1 | - | 2 |  | unmapped |
| 0x0D2 | MAP_GROUP | 1 |  | handler-cited-only |
| 0x0D3 | FAQ_GMCALL | 4 |  | handler-cited-only |
| 0x0D4 | FAQ_GMPARAM | 1 |  | handler-cited-only |
| 0x0D5 | ACK_GMMSG | 1 |  | unmapped |
| 0x0D8 | DUNGEON_PARAM | 1 |  | census-mapped |
| 0x0DB | CONFIG_LANGUAGE | 1 | y | census-mapped |
| 0x0DC | CONFIG | 1 | y | census-mapped |
| 0x0DD | EQUIP_INSPECT | 1 |  | census-mapped |
| 0x0DE | INSPECT_MESSAGE | 1 | y | census-mapped |
| 0x0E0 | SET_USERMSG | 2 | y | census-mapped |
| 0x0E1 | GET_LSMSG | 1 | y | census-mapped |
| 0x0E2 | SET_LSMSG | 2 |  | unmapped |
| 0x0E4 | GET_LSPRIV | 1 |  | unmapped |
| 0x0E7 | REQLOGOUT | 1 | y | kuluu-handled-no-census-link |
| 0x0E8 | CAMP | 2 |  | handler-cited-only |
| 0x0E9 | - | 1 |  | unmapped |
| 0x0EA | SIT | 1 |  | unmapped |
| 0x0EB | REQSUBMAPNUM | 1 |  | handler-cited-only |
| 0x0EC | - | 1 |  | handler-cited-only |
| 0x0F0 | RESCUE | 1 |  | unmapped |
| 0x0F1 | BUFFCANCEL | 1 |  | unmapped |
| 0x0F2 | SUBMAPCHANGE | 1 | y | kuluu-handled-no-census-link |
| 0x0F4 | TRACKING_LIST | 1 | y | kuluu-handled-no-census-link |
| 0x0F5 | TRACKING_START | 1 | y | kuluu-handled-no-census-link |
| 0x0F6 | TRACKING_END | 1 | y | kuluu-handled-no-census-link |
| 0x0FA | MYROOM_LAYOUT | 2 | y | kuluu-handled-no-census-link |
| 0x0FB | MYROOM_BANKIN | 1 |  | unmapped |
| 0x0FC | MYROOM_PLANT_ADD | 1 |  | census-mapped |
| 0x0FD | MYROOM_PLANT_CHECK | 1 |  | census-mapped |
| 0x0FE | MYROOM_PLANT_CROP | 1 |  | census-mapped |
| 0x0FF | MYROOM_PLANT_STOP | 1 |  | handler-cited-only |
| 0x100 | MYROOM_JOB | 2 | y | kuluu-handled-no-census-link |
| 0x101 | - | 1 |  | unmapped |
| 0x102 | EXTENDED_JOB | 1 |  | census-mapped |
| 0x104 | BAZAAR_EXIT | 1 | y | kuluu-handled-no-census-link |
| 0x105 | BAZAAR_LIST | 1 | y | kuluu-handled-no-census-link |
| 0x106 | BAZAAR_BUY | 1 | y | kuluu-handled-no-census-link |
| 0x109 | BAZAAR_OPEN | 1 | y | kuluu-handled-no-census-link |
| 0x10A | BAZAAR_ITEMSET | 1 | y | kuluu-handled-no-census-link |
| 0x10B | BAZAAR_CLOSE | 1 | y | kuluu-handled-no-census-link |
| 0x10C | ROE_START | 1 |  | census-mapped |
| 0x10D | ROE_REMOVE | 1 |  | census-mapped |
| 0x10E | ROE_CLAIM | 0 |  | lsb-only-reference-never-sends |
| 0x10F | CURRENCIES_1 | 1 | y | kuluu-handled-no-census-link |
| 0x110 | FISHING_2 | 1 | y | census-mapped |
| 0x111 | - | 1 |  | census-mapped |
| 0x112 | BATTLEFIELD_REQ | 3 |  | unmapped |
| 0x113 | SITCHAIR | 1 |  | unmapped |
| 0x114 | MAP_MARKERS | 1 |  | unmapped |
| 0x115 | CURRENCIES_2 | 1 | y | kuluu-handled-no-census-link |
| 0x116 | UNITY_MENU | 1 |  | census-mapped |
| 0x117 | UNITY_QUEST | 1 |  | unmapped |
| 0x118 | UNITY_TOGGLE | 1 | y | census-mapped |
| 0x119 | EMOTE_LIST | 1 | y | kuluu-handled-no-census-link |
| 0x11A | - | 1 |  | unmapped |
| 0x11B | MASTERY_DISPLAY | 1 | y | kuluu-handled-no-census-link |
| 0x11C | PARTY_REQUEST | 1 |  | unmapped |
| 0x11D | JUMP | 1 |  | unmapped |

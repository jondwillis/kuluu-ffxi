# A.M.A.N. Trove: static research (census gaps 558 and 559)

Worker survey-e1c4-zz19, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.22`.
Static research only. No client was launched.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game
  `30261102_0`. DAT files from `build/game-installs/30261102_0`,
  resolved through `ROMn/FTABLEn.DAT` and `VTABLEn.DAT`. Method "DAT".
  No generated C is quoted. Function addresses appear only in open
  questions.
- Zone dialog files (XOR `0x80` text, Kuluu reader
  `ffxi-dat/src/dmsg.rs`):

  | Zone | File | Path | Entries | sha256 |
  |---|---|---|---|---|
  | Horlais Peak (139) | 6559 | `ROM/24/76.DAT` | 8008 | `794879f1b620f5b79edbdbdf0063519e734fdba6e7cc60282498f34bab90f7c3` |
  | Waughroon Shrine (144) | 6564 | `ROM/24/81.DAT` | 7776 | `41d23e8185beb4c8660418cdb267bcef8b3db50cb0e8604845fb2a3b546d49dc` |
  | Balga's Dais (146) | 6566 | `ROM/24/83.DAT` | 7730 | `78ebcdbeffc975a083a559e92a3816e9c39cd508c96a9424f84815b45237ad0b` |

- Event files, id `5820 + zone` (`EVENT_DAT_LO_OFFSET`,
  `ffxi-dat/src/event_locate.rs`): Horlais 5959 `ROM/20/76.DAT`
  (sha256 prefix `e42c1dc0b65de22b`), Waughroon 5964 `ROM/20/81.DAT`
  (`3279ec49ff0446d0`), Balga 5966 `ROM/20/83.DAT` (`06bf73f7741bf746`).
- NPC name lists, id `6720 + zone`: Horlais `ROM/26/76.DAT`
  (`11a5acec3ccc82f4`), Waughroon `ROM/26/81.DAT` (`a00811a0a81f2db7`),
  Balga `ROM/26/83.DAT` (`c98f1927995b7a99`).
- Official update note (feature existence and rules, not client
  behavior): SE forum thread 63504, "November 10, 2025 (JST) Version
  Update",
  https://forum.square-enix.com/ffxi/threads/63504-November-10-2025-%28JST%29-Version-Update
  - Venus Orb raises the chance of a rainbow chest. Mars Orb gives a
    chance that the final chest stays wooden.
  - The final chest can change appearance, except mimics.
  - Venus Orb raises the odds of "thud" and "loud thud" results.
  - "Upon opening a treasure chest, a sound effect based on the size of
    the sound will now be played."
  - Rainbow chest = "impossible to gauge thud" (new). Metal chest =
    "loud thud".
  - New spoils, including Trove-exclusive equipment.
  - Hint message timing and chances were revised. New hint types were
    added.
  - The note does not mention the exit choice, the Terminal Coffer or a
    gold chest.
- Deployed trial server image: container `xi-trial-map-1`, LSB
  `73e015192696e3208d0e3af46215db8fc79fb49c` (2026-10-19). Same image
  family as the `xi-survey` lock server (LSB `73e01519`). Read with
  `docker exec` on the Mac mini. Staging evidence only.
- LSB upstream `scripts/globals/aman_trove.lua` and
  `aman_trove_mars.lua`
  (https://raw.githubusercontent.com/LandSandBoat/server/base/scripts/globals/aman_trove.lua).
  Staging hint only. It is not a correctness authority. Its own TODOs
  say several models and the hint lines are unconfirmed.
- Prior passes reused: Bead `kuluu-next-f6s0.27.22` notes (survey-unch94
  dialog hash; survey-c8a2-xd deployed `battlefield.lua` sha256
  `b27b738c...`), child `kuluu-next-f6s0.27.22.1` (tier-line fixture),
  `docs/battlefield-time-limit-box-20261202.md` (0x075 box,
  `kuluu-next-ucg3.4`), Bead `kuluu-next-yxn4.3` (entry menu), Bead
  `kuluu-next-8lvn` (chest close). The h37 spec
  (`artifacts/survey-485f/h37/spec.md`) is not on this host.
- Correction: an earlier pass (h8) said the image has no `MARS_ORB`
  enum. The deployed image has `MARS_ORB = 9275` and `VENUS_ORB = 9276`
  in `scripts/enum/item.lua` (lines 4410-4411), and `item_basic` rows
  for both.

## Identities

### Arenas and battlefield ids

The Trove uses the standard Burning Circle arenas. The entry menu is
dialog 7611 "Which battlefield will you enter?", one row per battlefield
id, "None" first. Menu index = battlefield id minus the zone base.

| Zone | Base id | Mars row (id) | Venus row (id) | Entry actor | Exit actors |
|---|---|---|---|---|---|
| Horlais Peak 139 | 0 | 24 (24) | 25 (25) | 17347120 | 17347121-123 |
| Waughroon Shrine 144 | 64 | 25 (89) | 26 (90) | 17367784 | 17367785-787 |
| Balga's Dais 146 | 96 | 24 (120) | 25 (121) | 17375822 | 17375823-825 |

Row text: "A.M.A.N. Trove (Mars)." and "A.M.A.N. Trove (Venus)." Dialog 7611
ends with five "." rows after the named rows (see `kuluu-next-yxn4.3`).

Event blocks (event DAT): the entry actor has event 32000. The first
exit actor has 32003, 32000 and 32001. The other exit actors have 32003.
The zone block (actor `0x7ffffff0`) has 32000-32004. No chest, crate or
coffer actor has an event block. A chest open is an animation and a
message, not an event.

### Chest actors (NPC name lists)

| Zone | Chest O'Plenty | Terminal Coffer | Coffer O'Plenty |
|---|---|---|---|
| Horlais | 17347035-066 (30) | 17347045, 056, 067, 078, 089, 100 | 17347068-099 (30) |
| Waughroon | 17367698-729 | 17367708-763 (6) | 17367731-762 |
| Balga | 17375737-768 | 17375747-802 (6) | 17375770-801 |

Each arena has 10 chests and 1 Terminal Coffer. The Terminal Coffer ids
sit inside the chest ranges (every eleventh id). In the deployed LSB
data, Chest O'Plenty is a mob (pool 6868, mimic family, model 967,
`animation_sub` 4, scripted spawn, level 99). Coffer O'Plenty is pool
6869, model 966. Terminal Coffer is an NPC with model 969, status
`cutscene_only`. These are server data, not client facts.

### Dialog lines (identical text in the three zones)

Horlais id shown. Waughroon = Horlais - 232. Balga = Horlais - 278.

| Horlais | Text | Codes |
|---|---|---|
| 7547 | "There is a crack in the <item>. It no longer contains a monster." | item = param 3 |
| 7548 | "A crack has formed on the <item>, and the beast inside has been unleashed!" | item = param 3 |
| 7610 | "Entering the battlefield for <list>!" | list = 7611 row, param 1 |
| 7611 | "Which battlefield will you enter?" | selection list |
| 7989 | "You hear an impossible to gauge thud of massive spoils!" | `1F 79`, `0E 00`, prompt |
| 7990 | "You hear a loud thud, as if a large amount of spoils spontaneously appeared." | `1F 79`, `0E 00`, prompt |
| 7991 | thud line | `1F 79`, `0E 00`, prompt |
| 7992 | noise line | `1F 79`, `0E 00`, prompt |
| 7993 | "You receive <num0> gil as a bonus reward!" | no prompt |
| 7994-7996 | "You feel like there's an impossible-to-gauge thud left to be made!" / "." / "...?" variants | `0E 00` |
| 7997-7999 | "huge sound left to be made!" with the same three endings | `0E 00` |
| 8000 | "Looks like your intuition was incorrect." | |
| 8001 | "It's even better than you anticipated!" | |

`1F 79` sets log mode `0x79` (121). The `0E 00` pair is an unknown
control code. Zone-wide, `0E n` appears only on these 12 lines (n = 0),
on "The battle commences! Enter via the ..." lines in zones 102, 162,
230, 234, 239, 243, 247, 248 and 249 (n = 1), Upper Jeuno 244 #13806
"Or maybe not!" (n = `0x1E`) and zone 210 #9238 (n = 0). The official
note adds a size-based sound on chest open. Hypothesis: `0E n` is an
in-text sound cue. Kuluu drops it (see Kuluu state).

## Flows

### Entry (gap 558)

1. Trade Mars Orb (9275) or Venus Orb (9276) to the entry Burning
   Circle. Both items are EX and RARE.
2. Server starts event 32000 on the entry actor. Param 4 is a bitmask of
   visible menu indices. Bits 24 and 25 (Horlais, Balga) or 25 and 26
   (Waughroon) select the Trove rows.
3. The client shows 7611 with the visible rows. The c2s `0x05B` update
   carries the option. Bits 0-3 = arena request, bits 4-8 = menu index.
4. Server replies with s2c `0x05C` (result, index, skip flags, clear
   time, party size) and an event string (the battlefield name).
5. On "enter" the event ends (s2c `0x052`). The server sends the
   required-item line: 7548 "A crack has formed..." for a fresh orb, or
   7547 "There is a crack..." for a used orb. Then 7610 "Entering the
   battlefield for A.M.A.N. Trove (Mars)!". These are s2c `0x02A`
   (message with number parameters).
6. s2c `0x075` opens the countdown box. The LSB staging hint uses a
   30-minute limit (Duration 1800).
7. The battlefield status icon arrives with the character update (as in
   other battlefields).

Packet order on entry for a generic battlefield (Kuluu receipt log,
Charming Trio, `docs/battlefield-time-limit-box-20261202.md`):
`0x029 0x02a x4 0x075 0x05c`. Trove entry is expected to match; it is
unobserved.

### Exit choice (gap 558)

1. Talk to an exit Burning Circle. Server starts event 32003 (the
   generic "Leave the battlefield?" Yes/No).
2. "Yes" (option 4 in the LSB hint) leaves the battlefield. The arena
   exits through the generic leave path: s2c `0x075` clear, then the
   warp out.
3. After the Terminal Coffer opens, the LSB hint sets the battlefield to
   won with a 4-second delay to exit. The win cutscene is event 32001
   on the first exit actor.
4. Time-up and wipe use the generic loss path (`0x075` clear, then
   `0x052`). Trove-specific failure text is not in the dialog file.

Nothing in the DAT shows a Trove-only exit menu. "Choose whether to
exit" is the generic 32003 prompt.

### Chest interaction (gap 559)

No chest has an event block, so the client side is: target, talk (c2s
`0x01A` action 0), then server packets.

| Step | Server packet | Client effect |
|---|---|---|
| Open a chest | s2c `0x038` FourCC `open` on the chest actor | crate-open glow animation |
| Result size | s2c `0x02A` 7989-7992 (or Waughroon/Balga equivalents) to all in the arena | log line in mode 121 colour, possible size sound (`0E 00`) |
| Chest changes look (final chests) | s2c `0x00E` entity update with a new model id (LSB hint: 969 metal/gold look, 2426 rainbow) | model swap on a live actor |
| Opened chest leaves | s2c `0x038` FourCC `kesu` (LSB hint: 15 s), then despawn (`0x00E` despawn flag, 18 s) | vanish animation, actor removed |
| Unopened chests vanish | `kesu`, despawn after 3 s | same |
| Mimic reveal | `0x00E` with mimic model (LSB hint: 258 Mars, 259 Venus), status change, `animation_sub` 4 to 5, claim; s2c `0x028` "Ka-thwack" | chest becomes an engaged enemy |
| Mimic dies | normal mob death; LSB hint: Venus mimic grants title Mimic Masher (1031) | |
| Terminal Coffer appears | `0x00E` status change from hidden to normal | coffer actor shows |
| Coffer opens | `open`, coffer tier line (`0x02A`), treasure pool adds (s2c `0x0D2`), pool lots (`0x0D3`) | rewards best tier first |
| Gil bonus (rare) | `0x02A` 7993 with num0 (LSB hint: 1/1000, 5,000,000 gil) to the opener | log line, no prompt |
| Hints | 7994-8001 (`0x02A`) | LSB does not send these |

The "best tier first" pool order, the odds, and the mimic triggers are
server rules. Kuluu presents what the packets say.

## Kuluu state

Source check on `main` at `8070d648`. Symbols are cited with paths;
line numbers are approximate and change with edits.

Present:

- **Zone messages (s2c `0x02A`/`0x036`).** Decoders `TalkNumWork` and
  `TalkNum` in `ffxi-proto/src/decode/messages.rs`. Session path
  `emit_zone_message_chat` in `kuluu-session/src/session/mod.rs`
  resolves text through `DialogSession::zone_chat_text`
  (`kuluu-session/src/event_dialog.rs`). That returns the entry's log
  mode from `Dmsg::log_mode` (`ffxi-dat/src/dmsg.rs`). With no mode, the
  fallback is `ZONE_MESSAGE_DEFAULT_LOG_MODE = 142`.
- **Log mode 121 colour.** `game_message_color` in
  `kuluu-render/src/hud/chat_panel.rs` maps 121 to `ECHO_TEXT_COLOR`
  (255, 255, 218). The tier lines would take this colour. Unverified
  against the reference for these lines.
- **Generic events.** Events 32000, 32001 and 32003 run through the
  event VM from the zone event DAT, with no battlefield-specific code.
  Menu hide mask: `EventChoice.hide_mask` in `ffxi-event/src/vm.rs`,
  applied in `ffxi-event/src/runner.rs`. s2c `0x05C`/`0x05D` go to
  `apply_pending_num`/`apply_pending_str` in `event_dialog.rs`. The
  presenter is `BaselineEventDialogPlugin`
  (`kuluu-render/src/hud/event_query.rs`).
- **Entity update (s2c `0x00E`).** Handler arm
  `op @ (CHAR_PC | CHAR_NPC)` in `session/mod.rs`. A new look replaces
  the old one in the state merge (`kuluu-session/src/state.rs`).
  `sync_entity_looks_system` (`kuluu-render/src/scene.rs`) and
  `dispatch_look_driven_models` (`kuluu-render/src/look_resolver.rs`)
  reload the model when the signature changes. `poll_load_actor_tasks`
  (`kuluu-render/src/ffxi_actor_render.rs`) despawns the old root and
  publishes `ActorLookPublished`, which restarts the arrival fade. So a
  mid-life swap reloads, but with a fade the reference may not show.
- **Status and visibility.** `status_type`, `is_invisible`,
  `status_selectable` in `kuluu-snapshot/src/lib.rs`. `EntityRecord`
  (`kuluu-render/src/entity_table.rs`) keeps a `CUTSCENE_ONLY` spawn
  hidden until revealed; mobs are excluded from the DISAPPEAR reveal.
- **Animation sub.** Sub 4 maps to `init`, sub 5 to `ini1`
  (`SPECIAL_ROUTINE_TABLE`, `next_special_pose` in
  `ffxi-actor/src/actor_state.rs`). A pose applies only if the model
  ships the routine.
- **Treasure pool.** `TrophyList`/`TrophySolution`
  (`ffxi-proto/src/decode/treasure.rs`), `handle_trophy_list`
  (`kuluu-session/src/session/treasure.rs`), plugins
  `TreasurePoolListPlugin`, `TreasureRollPlugin`,
  `TreasureWindowPlugin`. Treasure pool rows are matched
  (`kuluu-next-e8yk`).
- **Despawn.** `EntityRemoved` on the despawn flag removes non-mobs at
  once with no fade. `BaselineCorpseFadePlugin` fades mob corpses only.

Absent:

- **s2c `0x038` (entity animation, FourCC).** No constant, decoder or
  arm. It falls to the "unhandled sub-packet" trace arm in
  `session/mod.rs`. So `open` and `kesu` do nothing. The Shami's Trove
  row that scored the chest-open animation as matched used an event
  scheduler path, not `0x038`; check that before reuse.
- **s2c `0x075`.** No constant, decoder or state
  (`kuluu-next-ucg3.4`, `kuluu-next-ucg3.20`).
- **Dialog code `0x0E`.** `decode_dialog_entry` (`ffxi-dat/src/dmsg.rs`)
  drops it through its default arm and does not consume the parameter.
  For n = 0 the next byte is also dropped (not printable). For n = 1 the
  next byte is `CC_INLINE_TAG` (`0x01`), dropped as a malformed tag. For
  n = `0x1E` (Upper Jeuno #13806) the next byte is `CC_SET_COLOR`, which
  consumes one more byte. That is a misparse risk.
- **Chat-line sounds.** `SystemSfxTable::reference_baseline`
  (`kuluu-render/src/audio.rs`) has UI sounds only. No path plays a
  sound from a message.
- **Trove content.** No source match for Trove, Chest O'Plenty, Terminal
  Coffer, mimic reveal or Ka-thwack. None is needed if the generic
  owners cover the packets.

## Mechanisms

One per independently implementable piece. Most pieces reuse generic
owners. Trove content itself needs no Trove-specific client plugin.

| # | Mechanism | Gap | Kuluu today | Owner and boundary |
|---|---|---|---|---|
| M1 | Entry menu Trove rows | 558 | generic VM, extra "." row bug | `BaselineEventDialogPlugin` + `ffxi-event` runner (`kuluu-next-yxn4.3`) |
| M2 | Entry lines 7547/7548/7610 | 558 | generic `0x02A` path | zone message path, no change |
| M3 | 30-minute countdown box | 558 | absent | `0x075` decoder (`kuluu-next-ucg3.20`) and box (`kuluu-next-ucg3.4`) |
| M4 | Exit prompt, win and loss exits | 558 | generic | event VM, no change |
| M5 | Tier lines and gil bonus line | 559 | generic, colour mapped | zone message path and `ChatPanelPlugin` |
| M6 | Dialog `0x0E` sound cue | 559 | dropped | `ffxi-dat` decoder + new message-cue event to `AudioPlugins` |
| M7 | Entity animation `0x038` (`open`, `kesu`) | 559 | absent | new decode + actor animation request plugin |
| M8 | Mid-life model swap | 559 | reloads with arrival fade | look resolver; arrival fade policy |
| M9 | Mimic reveal and Ka-thwack | 559 | generic battle path | existing combat and nameplate owners |
| M10 | Terminal Coffer reveal and despawn | 559 | status path exists | `EntityRecord` visibility rules |
| M11 | Coffer rewards in the treasure pool | 559 | matched rows | treasure plugins, no change |
| M12 | Hint lines 7994-8001 | 559 | generic path | zone message path; server provider absent |

Detail:

1. **M1 Entry menu.** Contract: 7611 lists only rows whose bits are set
   in event 32000 param 4. Trove rows are indices 24/25 (Horlais,
   Balga) and 25/26 (Waughroon). Owner: the hide-mask resolver in
   `ffxi-event/src/runner.rs`; the presenter is
   `BaselineEventDialogPlugin`. The extra "." row and the index shift
   after empty-row filtering are `kuluu-next-yxn4.3`. Reuse that fix; no
   Trove code. Order: VM query, then presenter. Cleanup: menu closes on
   event end. Check: mask with only bits 24/25 shows "None", Mars and
   Venus in that order and nothing else; the c2s `0x05B` option carries
   index 24 or 25 in bits 4-8.
2. **M2 Entry lines.** Contract: `0x02A` 7548 or 7547 with the orb as
   param 3, then 7610 with the battlefield name. Owner: existing zone
   message path. No boundary change. Check: Kuluu prints the same two
   lines with the orb name and "A.M.A.N. Trove (Mars)".
3. **M3 Countdown.** Contract: `0x075` Flags `0x01` opens the box with
   Duration minus elapsed; a clear closes it. Owner: the single `0x075`
   decoder (`kuluu-next-ucg3.20`) and a battlefield countdown plugin in
   `HudRegion::StatusIcons` (`kuluu-next-ucg3.4`). No Trove code. Order:
   decode on receipt, present after `ServerVanaClock` update. Cleanup:
   clear on the `0x075` clear, zone change and session end. Check: box
   shows about 29:59 after entry and closes at exit.
4. **M4 Exit.** Contract: exit circle 32003 Yes/No; Yes leaves. Win
   plays 32001 after the coffer opens (LSB hint: 4 s delay). Time-up and
   wipe use the generic loss order. Owner: event VM. No boundary change.
   Check: the matched generic rows hold inside the Trove arena.
5. **M5 Tier lines.** Contract: `0x02A` 7989-7992 sent to every member;
   log mode 121; text ends with a prompt code that the chat log must not
   show. 7993 shows the gil value in num0 and has no prompt. Owner:
   zone message path, `game_message_color` in `ChatPanelPlugin`. No
   boundary change. Order: after the `0x038` open (server order;
   unobserved). Check: the four lines in Kuluu match reference text,
   colour and wrap; 7993 prints "5000000" in the reference number style.
6. **M6 Sound cue.** Contract (hypothesis): `0E n` in dialog text plays
   sound n when the line is shown. Owner: `ffxi-dat` decoder exposes
   cues next to text (like `log_mode`); the session emits a
   message-cue event; an audio plugin in `AudioPlugins` maps n to a
   sound. Make the cue table data, not code. Order: the cue plays when
   the line enters the chat log. Cleanup: none (one-shot). Profile:
   baseline once observed. Until then, decode and consume the parameter
   byte so `0E 1E` does not consume a colour byte. Check: the reference
   plays a sound for 7989 and none for a line without `0E`; Kuluu plays
   the same sound once.
7. **M7 Entity animation.** Contract: s2c `0x038` names an actor and a
   four-character routine. `open` plays the crate-open glow; `kesu`
   plays the vanish. Owner: new `ffxi-proto` decoder, session event
   `EntityAnimation { actor, fourcc }`, and a render plugin that queues
   the routine on the actor through the scheduler runtime. This also
   serves other server-driven animations. Order: after entity spawn;
   drop for unknown actors. Cleanup: cancel on actor despawn. Check:
   `!exec` `entityAnimationPacket('open')` on a spawned Chest O'Plenty
   opens it in both clients; `kesu` fades it. Relates to
   `kuluu-next-8lvn` (chest close timing).
8. **M8 Model swap.** Contract: `0x00E` with a new model id on a live
   actor swaps the model in place. Owner: `look_resolver.rs` and
   `ffxi_actor_render.rs`. Decide whether `ActorLookPublished` from a
   swap should restart the arrival fade; the reference behavior is
   unobserved. Order: look sync, then model load. Cleanup: old root
   despawn (exists). Check: `setModelId(969)` then `(2426)` on a chest
   gives the same look and transition in both clients. Confirm 2426
   resolves in Kuluu.
9. **M9 Mimic.** Contract: the chest becomes an enemy: new model,
   status update, `animation_sub` 5, claim, battle action "Ka-thwack"
   (`0x028`). Owner: existing entity, nameplate, claim and combat owners.
   Possible gap: a mob that changes from passive to claimed while
   keeping its id; check nameplate colour and targetability refresh.
   Check: reveal shows the same name colour, engage state and action
   text in both clients.
10. **M10 Terminal Coffer.** Contract: the coffer is hidden until the
    chests are done, then shows and can be targeted; it vanishes at
    mimic reveal. Owner: `EntityRecord` and `status_selectable`. Open
    question 9 covers the status path. Check: the coffer appears and
    becomes targetable at the same step in both clients.
11. **M11 Rewards.** Contract: `0x0D2` entries in send order, `0x0D3`
    results. Owner: treasure plugins. No boundary change. Check: pool
    order and lot lines match after the coffer opens.
12. **M12 Hint lines.** Contract: `0x02A` 7994-8001, same path as M5.
    Owner: zone message path. Needs a synthetic sender because LSB sends
    none. Check: each id prints the same text and colour in both
    clients.

Composition checks: M6 and M7 add new owners; the baseline profile must
include them, and omitting them must leave chat and entity spawn
unchanged. M8 must not change arrival fades for new spawns.

## Proposed scorecard rows

Family `content` unless stated. Each row needs a paired trial.

- content: A.M.A.N. Trove: entry menu shows the Mars and Venus rows after an orb trade (Horlais Peak)
- content: A.M.A.N. Trove: entry menu Trove rows in Waughroon Shrine and Balga's Dais
- content: A.M.A.N. Trove: entry lines for a fresh orb (crack formed, entering)
- content: A.M.A.N. Trove: entry line for a cracked orb (no longer contains a monster)
- content: A.M.A.N. Trove: 30-minute time-limit box on entry
- content: A.M.A.N. Trove: exit circle Leave the battlefield prompt and Yes exit
- content: A.M.A.N. Trove: chest open animation and arena-wide tier line
- content: A.M.A.N. Trove: tier-line colour (log mode 121) for the four sizes
- content: A.M.A.N. Trove: size sound on chest open
- content: A.M.A.N. Trove: final chest changes to the metal or rainbow look
- content: A.M.A.N. Trove: opened and unopened chests vanish
- content: A.M.A.N. Trove: mimic reveal, Ka-thwack and engagement
- content: A.M.A.N. Trove: Terminal Coffer appears, opens and fills the treasure pool
- content: A.M.A.N. Trove: gil bonus line without a prompt
- content: A.M.A.N. Trove: remaining-outcome hint lines
- content: A.M.A.N. Trove: win exit after the coffer opens
- content: A.M.A.N. Trove: time-up expulsion
- npc: Greyson: A.M.A.N. Trove orb and voucher exchange (gap 565, separate)

## Staging recipe

Verdict: the deployed trial server and the `xi-survey` lock server
cannot run the Trove as delivered. They can stage parts of it.

What the deployed image has (LSB `73e01519`):

- Items 9275/9276 (`item_basic`, `enum/item.lua:4410-4411`). GM
  `!additem 9275` and `!additem 9276` work.
- Battlefield id constants 24/25 only
  (`globals/battlefield.lua:130-131`, marked "Incomplete").
- Chest O'Plenty and Coffer O'Plenty mobs and Terminal Coffer NPCs in
  the Horlais zone data. Entry and exit Burning Circles.
- Horlais text ids 7547, 7548, 7610. Title `MIMIC_MASHER` 1031.
- Animations `open` (`OPEN_CRATE_GLOW`) and `kesu` (`STATUS_DISAPPEAR`)
  and `UPDATE_ALL_MOB`.

What it lacks:

- No Trove battlefield scripts in `Horlais_Peak`, `Waughroon_Shrine` or
  `Balgas_Dais`. No `globals/aman_trove.lua`.
- No battlefield id constants for 89/90/120/121. No `bcnm_info` rows.
- No `ENABLE_AMAN_TROVE` setting.
- No Horlais text ids for 7989-8001 and no `TERMINAL_COFFERS` table.
- No Ka-thwack skill constant in `scripts/enum`.
- No Greyson script.

A GM with visible GM level 3 or more sees all rows in the entry menu
(param 4 = `0x0FFFFFFF`), so rows 24/25 can show. Entry then fails,
because no battlefield content is registered for those ids.

Options, cheapest first:

1. **Text and look only (existing fixture).** Bead
   `kuluu-next-f6s0.27.22.1`, lock bundle `kuluu-next-9mxi`. In Horlais
   Peak, send `!exec player:messageSpecial(7989)` through 8001 one at a
   time. This checks colour, wrapping, the `0E 00` code and the 7993
   number. Add `!exec` calls that spawn a Chest O'Plenty, send
   `open`/`kesu` with `entityAnimationPacket`, and call `setModelId`
   with `UPDATE_ALL_MOB` to check the look swap and vanish. Each `!exec`
   is at most 136 bytes, GM permission 4.
2. **Lua overlay on `xi-survey`.** Overlay upstream
   `globals/aman_trove.lua`, `Horlais_Peak/bcnms/aman_trove_mars.lua`
   and `aman_trove_venus.lua`. Add to the overlay: the Horlais text ids
   (7989-8001), a `TERMINAL_COFFERS` table, `ENABLE_AMAN_TROVE = 1`,
   and a Ka-thwack id. Restart the map process. Use upstream as a
   staging hint only. Waughroon and Balga also need id constants and
   their own text offsets.
3. **Derived image.** `scripts/synthetic_provider.py build-image` from
   an LSB revision that contains the Trove. This changes many unrelated
   scripts. Record the revision and digest, and use it only on
   `xi-survey`.

Procedure for 2 or 3:

1. Lease `xi-survey` and two trial accounts with `scripts/lease.py`.
   Stop on "held by". Record the bead in the lock note.
2. Give one character an orb with `!additem 9275`. Zone to Horlais Peak
   (`!zone 139`).
3. In both clients, trade the orb to Burning Circle 17347120. Capture
   the menu, the entry lines, the box and the packet log.
4. Open chests in order. Capture each tier line, animation, model swap
   and vanish. Force outcomes with `!exec` on the battlefield local
   variables if the overlay exposes them.
5. Open the Terminal Coffer. Capture the pool window and the exit.
6. Repeat with 9276. Run a time-up case with `!setbattlefieldtime 1`.
7. Record host, game hash, reference commit, server image and overlay
   hashes, settings and scenario. Use the launcher baseline profile.

## Newly discovered gaps

- Dialog control code `0E n`. Kuluu drops it. It is likely a sound cue
  (official note), used on the Trove lines and "The battle commences!"
  lines in nine zones. Needs reference observation and an audio owner.
- Remaining-outcome hint lines 7994-8001 have no server provider in LSB.
  A synthetic fixture can send them. When the retail server sends them
  is unknown.
- The deployed image has no Trove ids for Waughroon (89/90) or Balga
  (120/121). Gap 558 reachability names them as upstream ids only.
- The h8 statement "no MARS_ORB enum" is wrong for the deployed image.
- s2c `0x038` entity animation has no Kuluu decoder or handler. All
  server-driven `open`/`kesu` animations are lost, not only Trove ones.
- A mid-life model swap restarts the Kuluu arrival fade. The reference
  transition is unobserved.

## Open questions

1. What does `0E n` do in the pinned client? Which sound plays for
   n = 0, 1 and `0x1E`? Does it play once per line or per recipient?
2. Is the size sound tied to the message line or to the `open`
   animation? The official note says "upon opening".
3. Which model ids does retail use for the metal and rainbow looks? The
   LSB hint marks 969 as unconfirmed. Does model 2426 resolve in the
   pinned client?
4. Does the model swap play any transition, or is it a plain swap?
5. When do hint lines 7994-8001 appear: before the next open, after a
   result, or at the coffer?
6. Does the Venus entry differ from Mars in any client-visible way
   besides the row and item name?
7. Does the time limit really equal 30 minutes (0x075 Duration 1800)?
8. Does retail show any Trove-specific line on time-up or wipe? The
   dialog file has none.
9. The Terminal Coffer has status `cutscene_only` in LSB data. How does
   retail make it targetable after the last chest?

## Greyson event parameters

Decoded statically by survey-5ef9-w29 on 2026-12-03 (Bead
`kuluu-next-f6s0.27.22.3`). No client was launched. Unobserved until a
paired trial runs the presets.

Sources (game 30261102_0):

- Event DAT `ROM/21/54.DAT`, SHA256
  `94a10cf70dffa1de440dfe728ed7d327520842626bd0643bd18908c0ce3b3956`.
  Block 231, actor 17781000 (Greyson). Directory: 65535 at `0x000`,
  20082 at `0x001`, 20083 at `0x01F`, 20084 at `0x1AB`, 20085 at
  `0x666`. Offsets are into the block's `EventData`.
- Dialog `ROM/25/54.DAT` (file 6665), SHA256
  `ed04190977b5eb3a266dbf5ab4f257491ea15e5c05c198840f586420b973375b`.
  Lines 11039 to 11111.

Operand rules used: `0x1002`-`0x1009` are packet params p0-p7
(Work_Zone[2..9]); `0x1000` is the menu choice; `0x1001` is the event-end
option (EndPara); `0x1700`+n is message param 8+n; `0x8000`|i is entry i of
the block reference table. `0x02` IF jumps when its test fails, so the
code after it runs when the stated condition holds.

The server selects the event. No param gates which event runs.

| Event | Role | Params read |
| --- | --- | --- |
| 20082 | Refusal 11039 ("come back when you have a little more experience ... Records of Eminence") | None |
| 20083 | First meeting, explanation pages 11040-11066 | None. `0x02F` sets p0 = 9277 (the voucher item) for the item name |
| 20084 | Menu 11068 and the exchange and purchase flows | p0, p1, p2 (copied to locals at `0x1AB`-`0x1B5`) |
| 20085 | 11110 "I have received a total of N vouchers" | p0 (`0x666`, printed as message param 1 at `0x677`) |

Menu 11068 (QUERY at `0x1CF`) has ten rows and hide mask 0. No param
hides a row. Rows: 0 Nothing (end), 1 Exchanging vouchers, 2 Purchasing
vouchers, 3 A.M.A.N. Trove, 4 Orbs, 5 Obtaining vouchers, 6 Rainbow chests,
7 Belligerent bangs, 8 Previously used orbs, 9 You. Rows 3 to 9 print
fixed pages. Row 5 prints the monthly limit 5 from a constant (`0x4CF`).

Event 20084 param table:

| Slot | Meaning | Values and gates | Provenance (block offset, opcode) |
| --- | --- | --- | --- |
| p0 | Vouchers held | Printed in orb list 11069 ("You have N vouchers", message param 8) | `0x1AB` `03` L0 = p0; `0x1F4` `03` param 8 = L0; QUERY 11069 at `0x203` |
| p0 | Same | Mars orb (9275, row 1): trade when p0 >= 6, else 11071 | `0x1F9` param 9 = 6; `0x233` `02` kind 4 (L0 vs 6), success 11072 at `0x241` |
| p0 | Same | Venus orb (9276, row 2): trade when p0 >= 10, else 11071 | `0x1FE` param 10 = 10; `0x294` `02` kind 4 (L0 vs 10) |
| p0 | Same | Purchase: refuse with 11111 (cannot carry) when p0 + bought > 9999 | `0x327` `0B` INC, `0x32A` `02` kind 5 vs 9999; buy-all `0x389` `07` ADD, `0x38E` |
| p0 | Same | New total after purchase printed in 11078 (message param 1) | `0x341` and `0x3B5` `03` p1 = L1 |
| p1 | Vouchers bought this month | Purchase rows run when p1 < 5, else 11075 (monthly limit) | `0x1B0` L2 = p1; `0x317` and `0x36A` `02` kind 3 (L2 vs 5) |
| p1 | Same | 11073 row 2 prints "(5 - p1 remaining)" (message param 9); buy-all buys 5 - p1 | `0x2E8`-`0x2F2` L3 = 5 - L2, param 9 = L3 |
| p2 | Gil on hand | Buy one: needs p2 >= 100000, else 11074 | `0x1B5` L4 = p2; `0x2E3` param 8 = 100000; `0x31F` `02` kind 4 |
| p2 | Same | Buy all: needs p2 >= 100000 x (5 - p1), else 11074; then confirm 11076 | `0x372`-`0x37C` param 10 = 100000 x L3; `0x381` `02` kind 4; QUERY 11076 at `0x396` |
| p3-p7 | Not read | None | No operand `0x1005`-`0x1009` in block 231 |

The event overwrites p0 and p1 with item ids (9275, 9276, 9277) before
each message that names an item. Message param 30 (`0x1716`) holds the
orb chosen for the 11070 confirmation (`0x21E`, `0x27F`).

Event-end option (Work_Zone[1], sent at EXECEND `0x664`):

| Value | Set at | Meaning |
| --- | --- | --- |
| 0 | (initial) | No transaction |
| 1 | `0x23C` | Trade for a Mars orb |
| 2 | `0x29D` | Trade for a Venus orb |
| 3 | `0x333` | Buy one voucher |
| 4 | `0x3A7` | Buy all remaining vouchers |

The event has no SENDTAG. The client decides every branch from p0-p2 and
the player's choices. The server acts only on the end option. So the
menu can be driven by params alone.

Fixture presets in `greyson-talk-20082-20085` (selector `synS`; probe
values, not retail values):

| synS | Event | p0, p1, p2 | Expected client branch |
| --- | --- | --- | --- |
| 0 | 20082-20085 cycle | 0, 0, 0 | Earlier zero-param base case |
| 1 | 20084 | 12, 0, 1500000 | Mars and Venus deal 11072; buy one 11077/11078 total 13; buy all 5 for 500000, total 17 |
| 2 | 20084 | 7, 1, 1000000 | Mars deal; Venus 11071; 11073 shows 4 remaining; buy all 4 for 400000 |
| 3 | 20084 | 3, 5, 50000 | Both orbs 11071; both purchase rows 11075; 0 remaining |
| 4 | 20084 | 0, 2, 50000 | Buy one and buy all 11074; 3 remaining |
| 5 | 20084 | 9999, 0, 1500000 | Buy one and buy all 11111 |
| 6 | 20085 | 12, 0, 0 | 11110 with a total of 12 vouchers |

Open: the message param 8 in 11069 uses plural code `7F 92 08`; Kuluu's
plural handling for that code is not checked here.

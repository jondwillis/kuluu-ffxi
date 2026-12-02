# Einherjar: reservation and Glowing Lamp entry (census gap 494)

Worker survey-e1c4-zz47, 2026-12-02. Owner Bead `kuluu-next-f6s0.27`.
Scenario: "Einherjar: enter Wings I-III through a reservation and Glowing
Lamp admission".
Static research only. No client was launched.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Host: Mac mini. Kuluu source read at `cc93a731`.
- Reference pin `reference/xi-on-anything` at `4cb22de`, no local
  changes. Game `30261102_0` (FFXiMain `d809ebe33301`).
- DAT data from `build/game-installs/30261102_0`. Event DAT = 5820 +
  zone, dialog DAT = 6420 + zone. Zone 78 Hazhalm Testing Grounds:
  event DAT 5898 (`ROM4/0/83.DAT`, sha256 prefix `5f73ed0b181a`), dialog
  DAT 6498 (`ROM4/1/23.DAT`, sha256 prefix `b6a1fe921283`).
- Chamber name table: file 55472 (`ROM/185/78.DAT`, sha256 prefix
  `a03182e05843`), a `d_msg` file with 11 entries.
- Item data: `ffxi-dat` `item_dat` (layout `retail-2026-0x1400`).
- Method "VM-trace": the Kuluu event VM (`ffxi-event` `DialogRunner`)
  ran each event against the real DAT. A throwaway probe chose menu
  rows, set p0..p7, answered updates and answered the registration wait.
  The probe was deleted and is outside Git. VM-trace shows the event
  script's contract. It does not show reference rendering or timing.
- Recomp reading (behaviour only): the item help extra-line routine
  near `0x1013f3be` (lamp and Perpetual Hourglass), the generic
  exdata check `0x100fe490`, the text category table at `0x10372df0`,
  the text file loader near `0x10155100`, and the date-time formatter
  `0x101ca5a0`. No generated code is quoted.
- LSB upstream `76de4fbc` is a staging hint and event id source only:
  `scripts/zones/Hazhalm_Testing_Grounds/npcs/_260.lua`, `IDs.lua`,
  `Zone.lua`, `scripts/globals/einherjar/*.lua`, and
  `src/map/items/exdata/glowing_lamp.{h,cpp}`. Local `vendor/server`
  holds only `IDs.lua`. Its text ids match the pinned dialog DAT.
- Prior passes reused: census gap 494 `survey_2026_12_01_h8`,
  `static_pass_h19`, `static_pass_h37`; synthetic-provider fixture
  `einherjar-runtime-enable` (bundle `kuluu-next-4y3c`).

## Actors and events (zone 78 event DAT)

| Actor | Block | Events | Role |
| --- | --- | --- | --- |
| 17097343 (Entry Gate `_260`) | 25 | 2, 19 | Reservation (2). 19 is unknown. |
| 2147483632 (zone block) | 0x7ffffff0 | 3, 4, 5, 32000-32004 | Entry (3), eject warp (4), temp-item picker (5) |
| 17097331 | | 17 | Unknown (likely Odin or The Rider Cometh) |
| 17097389 | | 18 | Unknown |
| 17097390-17097394 | | 19 | Unknown |
| 17097353-17097378 | | 6, 7, 9-16 | Chamber objects (crates, likely) |

The server starts event 3 on the gate NPC. The gate block has no event 3,
so the client must fall back to the zone block. Kuluu already does this:
`EventDat::block_for_event` tries the own block, then the zone block
(`ffxi-dat/src/event_dat.rs`).

## Event 2: reservation (Smoldering Lamp trade)

Parameters as LSB sends them: p0 0, p1 mercenary rank, p2 KO expel
minutes (3), p3 re-entry hours (20), p4 0, p5 chamber hide mask, p6
item 5413, p7 item 5414.

| Step | Text (dialog id) | Rows | Default |
| --- | --- | --- | --- |
| 1 | "Record time and destination on the Smoldering Lamp?" (8054) | none | |
| 2 | "Select option:" (8055) | Confirm destination. / Cancel recording. / Confirm entry conditions. / Confirm re-entry conditions. / Confirm battle conditions. | row 1 (Cancel recording.) |
| 3 | "Select" (8056) | Quit. then one row per visible chamber | row 0 (Quit.) |
| 4 | "Gathering data..." (8064), unprompted | none | |

Chamber list. The menu holds 12 rows: Quit., Rossweisse's, Grimgerde's,
Siegrune's, Helmwige's, Schwertleite's, Waltraute's, Ortlinde's,
Gerhilde's, Brunhilde's Chamber, Odin's Chamber, Odin's Chamber II.
Bit n of p5 hides chamber row n (choice id n). VM-trace:

| p5 | Visible chamber rows |
| --- | --- |
| 0xFF0 | 1-3 (Wing I) |
| 0xF80 (expected) | 1-6 (Wings I-II) |
| 0xC00 | 1-9 (Wings I-III) |
| 0x000 | 1-11 (adds Odin's Chamber and Odin's Chamber II) |

Paths (VM-trace):

| Input | Client output | End option |
| --- | --- | --- |
| Cancel recording. | Event ends | 0x40000000 |
| Confirm destination. > Quit. | Back to step 2 | |
| Confirm destination. > chamber n | Step 4, then an update with option n and a registration wait | |
| registration result 4 (accepted) | Event ends | 0x40 + n (65 for chamber 1, 73 for chamber 9, 75 for chamber 11) |
| registration result 3 (refused) | Event ends | 0x30 + n (49 for chamber 1) |
| Confirm entry conditions. | 8086-8095, 10 lines, back to step 2 | |
| Confirm re-entry conditions. | 8109 ({Num:3} hours), 8110, 8111, back to step 2 | |
| Confirm battle conditions. | 8112, 8113, 8114, 8116 ({Num:2} minutes), back to step 2 | |

The registration wait is event opcode 0xA7. Kuluu's VM arms
`PendingTag::Registration` with the chosen chamber as end option. The
session sends a `0x05B` update-pending with that option. It accepts the
s2c `0x0BF` result when its act index matches the event. It also
accepts a `0x052` pending release (`kuluu-session/src/session/event_transport.rs`).
LSB answers with an update (`0x05C`) and `instanceEntry` 4 or 3.

On a refusal LSB also sends one of these before result 3:
CHAMBER_OCCUPIED 8067, COULD_NOT_GATHER_DATA 8065, or
ITEM_CANNOT_BE_OBTAINED 6387.
On end option 65-74 LSB sends GLOWING_LAMP_OBTAINED 8068,
CLAIM_RELINQUISH 8085 (with item 5414 and the reservation timeout) and
ITEM_OBTAINED 6395.

## Event 3: entry (Glowing Lamp trade)

Parameters: p0 = 0x1D + chamber id, p1 mercenary rank (LSB), p2..p7 as
event 2. The script subtracts 0x1E from p0 and uses the result as the
0-based chamber list index. VM-trace: p0 30 gives Rossweisse's Chamber;
p0 38 gives Brunhilde's Chamber.

| Step | Text (dialog id) | Rows | Default |
| --- | --- | --- | --- |
| 1 | "Preparing teleport to Hazhalm Testing Grounds - {chamber}." (8057) | none | |
| 2 | "Proceed to {chamber}?" (8058) | Yes. / Not yet. / Confirm entry conditions. / Confirm re-entry conditions. / Confirm battle conditions. | row 1 (Not yet.) |

| Input | Client output | End option |
| --- | --- | --- |
| Not yet. | Event ends | 0 |
| Yes. | Fade cues (scheduler 5013 "main", 30904 "fdo1"), then a position request (event opcode SendXzy), then 30904 "fdi1" and 5014 "main" | 1 |
| Confirm entry conditions. | 8086-8095, back to step 2 | |
| Confirm re-entry conditions. | 8109-8111, back to step 2 | |
| Confirm battle conditions. | 8112-8116 (includes 8115 with {Num:1} minutes), back to step 2 | |

Teleport targets from the SendXzy payload:

| Chamber | x | y | z | dir |
| --- | --- | --- | --- | --- |
| 1 Rossweisse | 446.0 | -10.0 | -217.354 | 159 |
| 9 Brunhilde | -130.0 | 286.0 | -7.354 | 31 |

The event, not the server, moves the player. LSB `onChamberEnter` has no
`setPos`. Kuluu's VM and transport already send SendXzy as a `0x05C`
position request.

Event 3 battle conditions add line 8115 ("falls below six ... {Num:1}
minutes"). Event 2 battle conditions skip it. LSB puts the mercenary
rank in p1, so 8115 would show the rank as minutes on LSB.

## Event 4: ejection warp

No text. Fade cues as event 3, then SendXzy to (498.0, -22.0, -226.5)
dir 0. End option 0. LSB starts it after LAMP_POWER_FADED 8071 on
exit, and on zone-in past the gate without a valid reservation.

## Event 5: temporary item picker

"What do you take?" (VM-trace with all parameters 0) shows one row,
"Nothing." (default 0). The parameters that add item rows were not
traced. The player is locked during the event. Chamber
temporary items use it (dialog 7998-8000). It is outside this gap's
entry path.

## Gate trigger (no trade)

LSB sends ENTRY_PROHIBITED 8060 ({Num:0} days) when locked out, else
GATE_FIRMLY_CLOSED 7232. The gate event 19 starts with a Mount cue and
then waits on a cue the probe did not answer. Its purpose is unknown.

## Text surface

All lines are zone 78 dialog ids, sent by the server as zone messages.
Log mode is from the dialog DAT. "None" means the default mode.

| Id | LSB name | Text summary | Mode |
| --- | --- | --- | --- |
| 6387 | ITEM_CANNOT_BE_OBTAINED | cannot obtain {Item:0}, sort inventory | None |
| 6395 | ITEM_OBTAINED | Obtained: {Item:0}. | None |
| 6398 | KEYITEM_OBTAINED | Obtained key item: {KeyItem:0}. | None |
| 7232 | GATE_FIRMLY_CLOSED | The gate is firmly closed... | None |
| 8059 | FEATHERS_CONSUMED | All valkyrie feathers consumed | |
| 8060 | ENTRY_PROHIBITED | entry prohibited {Num:0} more days | |
| 8061 | MIN_LEVEL_ENTRY | level {Num} entry floor | |
| 8062 | RESERVATION_LOCKOUT | reservation prohibited {Num:0} days | |
| 8063 | MIN_LEVEL_RESERVATION | level {Num} reservation floor | |
| 8064 | (event) | Gathering data... | |
| 8065 | COULD_NOT_GATHER_DATA | Could not gather the sufficient data. | |
| 8066 | (unused by LSB) | Item trade has failed. | |
| 8067 | CHAMBER_OCCUPIED | another expedition is occupying {Choice:0}; list is 1-based (empty first entry) | |
| 8068 | GLOWING_LAMP_OBTAINED | Time and destination have been recorded on your {Item}. | |
| 8069 | MISSING_FEATHERS | items required for entry missing | |
| 8070 | REQUIREMENTS_UNMET | You do not meet the requirements for entry. | |
| 8071 | LAMP_POWER_FADED | The power of the {Item} has faded... | 141 |
| 8072 | (unused by LSB) | A communication error has occurred. | |
| 8073 | TOO_MANY_ADVENTURERS | too many adventurers in the chamber | |
| 8074 | TIMEOUT_WARNING | "----== Warning! ==----" ... {Num} minutes | 141 |
| 8075 | TIMEOUT_WARNING_SECONDS | same, seconds | 141 |
| 8076 | EXPEDITION_INCAPACITATED_WARN | all incapacitated, teleport in {Num} minutes | |
| 8077 | EXPEDITION_INCAPACITATED | all incapacitated, teleporting | |
| 8078, 8079 | (none in LSB) | fewer than six members: warning and teleport | |
| 8080 | CHAMBER_CLEARED | {Choice:1} has been cleared, teleport in {Num:0} minutes; list 0-based | |
| 8081 | MEMBERS_ENGAGED_IN_BATTLE | entry denied, members in battle | |
| 8082 | AMPOULES_OBTAINED | {Num} ampoules of viscous therion ichor | |
| 8083 | GROUP_LEADER_NOT_YET_ENTERED | entry denied, leader not in | |
| 8084 | (event rules) | Battlefield status trade rule | |
| 8085 | CLAIM_RELINQUISH | claim through {Item:0} relinquished after {Num:1} minutes | |
| 8086-8116 | (event rules) | entry, re-entry and battle conditions | |

In-chamber flavour lines (server-sent): 8001-8003 aura and creature
lines, 8008-8011 Dendainsonne lines (mode 15), 8012-8047 Odin and
valkyrie lines (8030 and 8031 form a countdown), 8048-8053 the
feather-name quiz. 8005-8007 are debug lines. 8117-8137 belong to
another mission.

## Glowing Lamp item

| Item | Name | Description | Notes |
| --- | --- | --- | --- |
| 5413 | Smoldering Lamp | "A thin trail of smoke slowly rises from this ornate bronze lamp." | Trade item for event 2 |
| 5414 | Glowing Lamp | "An eerie light radiates forth from the dark flame within this ornate bronze lamp." | Flags 0x3440, type 7 (usable) |

Exdata layout (interoperability contract; provenance: recomp item help
reader and LSB `glowing_lamp.h`, which agree):

| Offset | Size | Field |
| --- | --- | --- |
| +0 | u16 | 0x1D + chamber id (0 = void) |
| +2 | low 2 bits | state: 1 or 2 = live; any other value = void |
| +8 | u32 | reservation end time |
| +12 | u32 | reservation start time |

Client item help, extra line (recomp `0x1013f3be` area, behaviour only):

- The help shows one extra line for items 5414 and 4237 (Perpetual
  Hourglass).
- For the lamp, the line is `<NAME : DATETIME>`. NAME comes from the
  chamber name table, entry (exdata +0 minus 0x1D, floored at 0).
- The table is text category 0x19. The category table at `0x10372df0`
  pairs category 0x19 with text object `0x10579830`. The loader near
  `0x101551b5` fills that object from file 55472 (`ROM/185/78.DAT`).
  The file holds: 0 "unknown", 1 Rossweisse, 2 Grimgerde, 3 Siegrune,
  4 Helmwige, 5 Schwertleite, 6 Waltraute, 7 Ortlinde, 8 Gerhilde,
  9 Brunhilde, 10 Odin.
- DATETIME is exdata +8 (end time) through the formatter `0x101ca5a0`
  with flags 5. Bit 1 selects a four-digit year. Bit 4 selects a
  month-text variant. Bit 8 is clear, so seconds show. The date order
  and 12/24-hour clock follow the player's region settings. A zero or
  invalid time shows `----/--/-- --:--:--`.
- When the state bits are not 1 or 2, the line draws in grey.
- The hourglass uses a zone name from exdata +0x10 in place of the
  chamber name.
- The generic exdata check `0x100fe490` and its siblings skip items
  0x1525 and 0x1526 (both lamps), the hourglasses 0x108C and 0x108D,
  and the linkshell family 0x200-0x203. These items take no inscription
  or signature handling.

## In-chamber presentation

The client has no Einherjar-specific packet handler. Inside a chamber it
shows:

- Zone messages from the table above: time warnings at 10 and 5 minutes
  (8074) and 30 seconds (8075), mode 141; clear (8080); incapacitation
  (8076, 8077); expiry (8071).
- Music: LSB sets slots ZONE_DAY, ZONE_NIGHT, COMBAT_SOLO and
  COMBAT_PARTY to track 0x8F on entry and to 0 on exit (`0x05F`).
- Event 4 on expiry, then AMPOULES_OBTAINED 8082.
- Key items through generic KEYITEM_OBTAINED 6398 (feathers, Mark of
  the Einherjar).
- No status icon and no `0x075` countdown in LSB. Retail is
  unconfirmed (open question 3).

## Server rules versus client presentation

Server rules (not client contracts; staging only):

- Reservation needs main level 60 or more, ToAU "Immortal Sentries"
  completed, and no lockout. Refusals: 8063, 8070, 8062.
- Entry needs a live lamp for an active chamber, the same checks, the
  leader inside, no battle in progress, and fewer than 36 players.
- Chamber visibility (p5) follows feather key items: Wing II opens with
  all Wing I feathers; the Mark opens Wing III (mask 0xC00). LSB does not
  implement Odin.
- Timers: 30 minute limit, 3 minute reservation timeout, 5 minute clear
  extra time, 3 minute KO expel, 20 hour re-entry. All are LSB settings.
- Lamp copies on use, voiding, and loot distribution are server rules.

Client presentation (Kuluu must match):

- Event 2 and event 3 menus, defaults, chamber masking and end options.
- The registration wait and its two end-option bases.
- The event 3 and event 4 fade and teleport sequence.
- Zone message text, parameters and log modes.
- The Glowing Lamp help line, its grey void state and its date format.
- Music slot changes.

## Kuluu today (read-only, `cc93a731`)

| Surface | State |
| --- | --- |
| Event block fallback for event 3 | Present (`block_for_event`) |
| Event 2/3 menus, masks and defaults | Present in the VM (VM-trace above) |
| Registration wait `0xA7` and s2c `0x0BF` | Present (`PendingTag::Registration`, `event_transport.rs`) |
| SendXzy position request | Present |
| Zone message text with `{Choice}`, `{Num}` and `{Item}` | Generic path present; mode 141 routing unchecked |
| Music slots `0x05F` | Present (`AgentEvent::MusicChanged`) |
| Glowing Lamp and Perpetual Hourglass help line | Absent. `kuluu-render/src/hud/item_detail.rs` renders only the charge line |

## Contracts

1. Event 2 start: p5 bit n hides chamber row n. Other parameters feed
   only `{Num}` and `{Item}` fields.
2. Event 2 menus: 8055 default row 1; 8056 default row 0; Quit returns
   to 8055.
3. Event 2 end options: cancel 0x40000000; accepted 0x40 + n; refused
   0x30 + n.
4. Registration: after picking chamber n, send `0x05B` update-pending
   with option n, show 8064, then wait for `0x0BF` (result 4 or 3).
5. Event 3 start: p0 = 0x1D + chamber id. 8058 default row 1. Yes ends
   with 1 after a SendXzy to the chamber position; Not yet ends with 0.
6. Event 4: SendXzy to (498, -22, -226.5), end option 0.
7. Glowing Lamp exdata: layout above. Help line `<NAME : DATETIME>`;
   grey when state is not 1 or 2.
8. Chamber name table: file 55472, entries 0..10.

## Mechanisms

Each mechanism reuses existing plugins. None needs an Einherjar plugin.

1. **Reservation event (event 2).** Owner: session event dialog and
   `ffxi-event` VM. Contracts 1-3. Check: p5 0xFF0 shows Quit + three
   chambers; Cancel recording sends 0x40000000.
2. **Registration wait.** Owner: session event transport. Contract 4.
   Already present. Check: the packet log shows the update-pending with
   option n, then `0x0BF`, then the end option 0x41 or 0x31.
3. **Entry event and teleport (event 3).** Owner: event VM, scene
   cues and position transport. Contract 5. Check: Yes fades out, moves
   the player to (446, -10, -217.354) for chamber 1, and fades in.
4. **Ejection warp (event 4).** Same owner. Contract 6.
5. **Zone message lines.** Owner: chat log zone-message routing. Check:
   8074 and 8075 use mode 141; 8067 uses its 1-based list; 8080 its
   0-based list.
6. **Glowing Lamp help line.** Owner: `kuluu-render` item detail
   (`hud/item_detail.rs`), with an exdata decoder in `ffxi-proto` or
   `ffxi-dat`. Contracts 7 and 8. New code. Share the routine with the
   Perpetual Hourglass. Check: a live lamp shows
   `<Rossweisse : date time>`; a void lamp shows the line in grey.
7. **Music slots.** Owner: audio music plugin. Already present. Check:
   entry switches four slots to track 0x8F; exit restores them.

Lifecycle: the event dialog owner releases menus and pending waits on
event end. The item detail owner derives the help line from current
inventory exdata. It keeps no Einherjar state.

## Proposed scorecard rows

- content: Einherjar reservation menu, rows and default (event 2)
- content: Einherjar chamber list masking for Wing I, Wings I-II and Wings I-III
- content: Einherjar entry, re-entry and battle conditions text
- content: Einherjar reservation accepted, Glowing Lamp obtained lines
- content: Einherjar reservation refused (chamber occupied) line and end
- content: Einherjar lamp entry confirm, default Not yet (event 3)
- content: Einherjar teleport into chamber with fade
- content: Einherjar time warnings at 10 min, 5 min and 30 s
- content: Einherjar expiry, ejection warp and ampoules line
- content: Einherjar gate trigger closed and lockout lines
- items: Glowing Lamp help line with chamber and end time
- items: void Glowing Lamp help line in grey
- audio: Einherjar chamber music on entry and restore on exit

## Staging recipe (future paired trial)

- Lock server xi-survey. Lease a pair first, then run
  `python3 scripts/synthetic_provider.py lock acquire --note kuluu-next-4y3c`.
- Apply fixture `einherjar-runtime-enable` to both characters (leader A,
  member B):
  - `!exec xi.einherjar.settings.EINHERJAR_ENABLED = true`
  - main level 60 or more
  - `!addmission toau immortal_sentries`, then
    `!completemission toau immortal_sentries`
  - `!additem 5413 1` on A
  - `!zone 78`, then `!pos 486 -227.6 -20 78` (Entry Gate)
- Optional, untested: `!exec xi.einherjar.settings.EINHERJAR_TIME_LIMIT = 11`
  makes the 10-minute warning arrive about one minute after entry.
- Wing variants: for Wings I-II, give A the three Wing I feather key
  items. For Wings I-III, give the Mark of the Einherjar. Use the LSB
  key item ids from `xi.einherjar.chambers`.
- Cases:
  1. A trades 5413 to the gate. Walk every 8055 row, then reserve
     chamber 1. Capture 8068, 8085 and 6395.
  2. Open the Glowing Lamp help in both clients. Capture the line.
  3. A trades 5414. Pick Not yet, then Yes. Capture the fade and teleport.
  4. A uses the lamp to make a copy and trades it to B. B enters.
  5. Wait for the warnings. Capture 8074, 8075, 8071, event 4 and 8082.
  6. After the reservation timeout, open a void lamp help line.
  7. Refusals: B reserves chamber 1 while A holds it (8067, end 0x31).
     Set B below level 60 (8063). Talk to the gate without a trade
     (7232, or 8060 after a visit).
- Capture both clients with the packet log on. Compare text, rows,
  defaults, end options, positions and music slots.
- Run `lock release` when done.

## Newly discovered gaps

- Perpetual Hourglass (4237) help line with a zone name and time. It
  shares the lamp routine. No census row names it.
- Lines 8078 and 8079 (fewer than six members). LSB does not send them.
- LSB `reservation.lua` uses `CHAMBER_FULL`, which `IDs.lua` lacks. The
  intended id is probably TOO_MANY_ADVENTURERS 8073. This is a server
  defect that blocks the full-chamber refusal on LSB.
- Events 17, 18 and 19 (gate and other actors). Possibly Odin or The
  Rider Cometh. No census row covers them.
- Event 5 temporary item picker and chamber temporary items (7998-8000).
- Feather-name quiz (8048-8053) and Odin chamber lines (8012-8047).

## Open questions

1. What does retail send in event 3 p1? Line 8115 reads it as minutes.
   LSB sends the mercenary rank.
2. What is the epoch of the lamp end time, and how does the reference
   render DATETIME in English? Read the help line in the reference.
3. Does retail show a countdown or status icon inside a chamber? LSB
   sends neither. Needs a retail capture or another authority.
4. How does Odin's Chamber II (chamber 11) render in the lamp help line?
   The name table has only 11 entries (0..10), so the client likely
   shows Odin or reads past the table.
5. What does gate event 19 show? The probe stopped at an unanswered cue
   after a Mount cue.
6. What end option does the reference send for chamber 10 and 11
   refusals? The VM pattern gives 0x30 + n.

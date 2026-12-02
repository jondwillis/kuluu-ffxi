# Vana'Bout: static research (census gap 526)

Worker survey-e1c4-zz13, 2026-12-02. Owner Bead `kuluu-next-f6s0.21.4`.
Static research only. No client was launched.
Every claim below is source-derived and unobserved. A paired trial must
still score each proposed row.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game
  `30261102_0`. Generated C in `generated/all/funcs_*.c` was read as
  evidence. Only function addresses are cited here. Method "recomp".
- DAT data from `build/game-installs/30261102_0`, resolved through
  `ROMn/FTABLEn.DAT` and `VTABLEn.DAT`. Method "DAT".
  - Menu labels: file 55653 (`ROM/165/77.DAT`, d_msg, 526 entries).
    Kuluu reads this file as `MENU_LABEL_FILE_ID` in
    `ffxi-dat/src/menu_text.rs`.
  - RoE objectives: file 55672 (`ROM/307/16.DAT`). Format below.
  - Mhaura (zone 249) dialog file 6669 (`ROM/25/58.DAT`) and event file
    6069 (`ROM/21/58.DAT`).
- Prior passes reused:
  - Bead `kuluu-next-f6s0.21.4.1`, comment survey-e1c4-xv (s2c `0x110`
    handler and the RoE header draw).
  - Bead `kuluu-next-f6s0.27.32`, comment survey-aabd-r3 (Coordinator
    Moogle event 404).
  - Census gap 526 h39 note. The h39 spec
    (`artifacts/survey-485f/h39/spec.md`) is not on this host.
  - `scripts/synthetic-provider/registry.json` (s2c `0x111` layout and
    the RoE fixtures).
- Official pages (feature existence and rules, not client behavior):
  - PlayOnline news 2405 (Round 2, 2024-05-16 to 05-30): "You can find
    the event under Vana'Bout in the Quest Menu". Plaudits come from
    special RoE objectives. "The more plaudits you accumulate during the
    challenge period, the more rewards you can choose from!"
  - PlayOnline news 2511 (Round 7, 2025-11-18 to 12-01): daily
    objectives can be cancelled. Overall rewards at 100/125/150%.
  - SE forum thread t-63590 (NOC_NA, 2025-11-21): Round 7 thresholds
    changed. Gold 1200 to 1140, Silver 700 to 640, Bronze 200 to 140.
  - The official November 2026 digest cited on `kuluu-next-f6s0.21.4`:
    2026-11-22 07:00 PST to 12-03 06:59 PST. Two daily and seven
    time-based objectives. Silver, Gold and Limit tiers. Hold to cancel.
- Community hint only (bg-wiki): personal rewards come from Coordinator
  Moogle in Mhaura (G-8), one pick per tier. Not an authority.
- LSB `vendor/server` is a staging hint only. Its s2c `0x110` writer
  fills bytes `0x0E`-`0x13` with `0xFF`. It has no Vana'Bout provider.

## Surface

### Records of Eminence window (Quests > Records of Eminence)

Root list (recomp `f_10234fa0`): labels 109 "Current", 110 "Objective
List", then 520 "Vana'Bout" with icon `0x23`. The Vana'Bout row is
element id 5.

Row state (recomp `f_10234f20`):

- If any of slots 43-62 in the active log is non-zero and RoE data is
  ready (`0x10087160`, flag bit 1 of `0x1048199c`), element 5 gets state
  `0xB`. Focus default goes to element 5.
- Otherwise element 5 gets state 5, and focus default goes to element 4.
- Bit 1 of `0x1048199c` is set by the s2c `0x110` handler (xv).
- The visual meaning of states 5 and `0xB` is not confirmed. State 5 is
  most likely dim or disabled.

Page title (recomp `f_102335b0`, keyed on window mode `[+0x68]`):

- Mode 2: "Current" with `"%s %d/%d"`, maximum 30.
- Mode 4: 520 "Vana'Bout".
- Other modes: 110 "Objective List".

Header block (recomp `f_10234b70`, xv): 108 "Records of Eminence", 120
"Sparks", 121 "Unity Accolades", 122 "Deeds", then the Vana'Bout block.

- 521 "Plaudits" and its value are always drawn, colour `0x80808080`.
- Only the 520 "Vana'Bout" caption with icon `0x23` is gated by
  `0x1011a050(5) == 5`, that is, element 5 in state 5. This seems to
  show the caption when the row is inactive. A live check must confirm
  it.
- The Plaudits getter `0x102321a0` has one caller, this header. No other
  client window shows Plaudits.

### Vana'Bout list (mode 4)

- Rows come from active-log slots 43-62 (registry `0x111`).
  - Slots 43-52: removable objectives (the "(VB)" records).
  - Slots 53-62: fixed objectives (the "(VBD)" records). Selection gives
    no action.
- Names come from the RoE objective DAT (below).
- Selecting a removable row shows 115 "Remove objective?" only when
  `0x102321b0(id)` is true. That function scans slots 43-52.

### Menu labels used (file 55653)

| Id | Text (short) |
|---|---|
| 108 | Records of Eminence |
| 109 / 110 | Current / Objective List |
| 114 | No current objectives |
| 115 | Remove objective? |
| 116 | progress reset warning |
| 117 | Receive rewards? |
| 120 / 121 / 122 | Sparks / Unity Accolades / Deeds |
| 129 / 130 | Number Required / Number Completed |
| 131 / 132 | Rewards: / (Not Repeatable) |
| 520 / 521 | Vana'Bout / Plaudits |
| 525 | "Deselecting the objective will clear your progress. Select and hold Yes to proceed." |

### RoE objective DAT (file 55672)

- Fixed stride `0x1400` bytes. Record k starts at `k * 0x1400`. 4087
  records.
- Every byte is rotated right by 5 bits.
- Header u32 values: `0xE000 + id`, date `YYYYMMDD`, timed flag,
  required count, sparks, EXP, unknown, accolades.
- From offset `0x20` the layout is d_msg-like: a field count, then
  (offset, type) pairs. Strings have a 28-byte prefix. Fields: short
  name, integer, full name, ".", description, "".
- Plaudits appear only inside the description: "Special Reward: N
  plaudits." No header field carries them.
- Some descriptions (3105, 3106) also hold "Quest Details:" text with
  NPC and item hints. This matches the Round 7 news on objective
  details.

Vana'Bout records in this build (date 20261110):

| Id | Name | Required | Sparks / EXP | Plaudits |
|---|---|---|---|---|
| 2987 | Thanks and Come Again! (VB) | 3 | 1000 / 5000 | 25 |
| 2988 | Here We Go Again (VB) | 1 | 1000 / 5000 | 30 |
| 2990 | Waking from a Dream (VB) | 1 | 1000 / 5000 | 25 |
| 2991 | Mog Garden: Pond (VB) | 3 | 1000 / 5000 | 30 |
| 2992 | Mog Garden: Ocean (VB) | 3 | 1000 / 5000 | 30 |
| 2995 | Mighty Sortie (VB) | 1000 | 1000 / 5000 | 30 |
| 2999 | A Time for Dominion (VB) | 1 | 1000 / 5000 | 50 |
| 3064 | Domain Invasion (VBD) | 80 | 500 / 2500 | 20 |
| 3077 | A Flawless Technique (VBD) | 2 | 500 / 2500 | 20 |
| 3089 | Stock and Awe (VBD) | 1 | 500 / 2500 | 30 |
| 3090 | Materiel Storm (VBD) | 1 | 500 / 2500 | 30 |
| 3095 | Donations (VBD) | 1 | 500 / 2500 | 30 |
| 3105 | The Darksmith (VBD) | 1 | 500 / 2500 | 20 |
| 3106 | Lizard Skins (VBD) | 1 | 500 / 2500 | 20 |

The other ids in 2985-2999 and 3061-3108 are unnamed placeholders.
Record 4045 "For VB" is a helper record. Records 1093-1109 (Trust
Ascension) have the same date. These are the same 14 ids as fixture
`roe-activelog-0x111-slots-43-62`.

### Coordinator Moogle (Mhaura, zone 249)

- Actor 17797321, event table `[65535, 404, 405]` (DAT). Event 405 is a
  debug path (text 8437).
- Dialog texts 8405-8440 (DAT):
  - 8408 menu: check or receive personal rewards, overall rewards,
    view or register plaudit rankings, "What is Vana'Bout?", nothing.
  - 8413: plaudits reset at round end.
  - 8414: objectives "can be viewed from the Vana'Bout section of the
    Records of Eminence objectives menu."
  - 8415: no special objectives.
  - 8416: "Personal Rewards: ({n} pl.)", then Limit, Gold and Silver
    rows with "{n}+ plaudits", then Back.
  - 8417: EXP, exemplar or JP amount change.
  - 8418: tier reward list. Rows: deeds, exemplar, EXP, JP, ten item
    rows, three key-item rows, with "unav." or "rcvd." marks.
  - 8419 over-cap warning. 8420 one reward per category.
  - 8421-8424: "Receive {n} deeds / exemplar / EXP / JP?" Yes or No.
  - 8425-8427 item and key-item confirms. 8428 "The {ki} is currently
    selected."
  - 8429 overall rewards. 8430-8436 rankings.
- Event 404 parameters (r3): p0 bits 0-7 round, bits 8-10 phase, bits
  16-31 count. p1 bits 0-5 RoE objective check (499 shows 8406). The
  personal reward branch is not fully traced.

Personal reward selection is an NPC event in the generic event dialog.
No client window performs it.

### Zone notices (Mhaura dialog file)

- 6495 "Vana'Bout Records of Eminence objectives have been updated."
- 6496 "Vana'Bout No. {n} has commenced!"
- 6497 "Vana'Bout No. {n} has concluded."

These are zone dialog ids. Other zones likely hold the same lines at
other ids. The server sender is not identified.

## Contracts

1. s2c `0x110`, size 20 (xv, handler `0x10099070`):
   - Sparks = low 24 bits of u32 at 4.
   - Deeds = u16 at 8. Plaudits = u16 at `0x0A`.
   - Bytes `0x0C`-`0x13` are stored. Their use is unknown.
   - Sets bit 1 of `0x1048199c` (RoE data ready).
   - Fixture encoding: `100b0000000000000000d2040000000000000000`
     (Plaudits 1234).
2. s2c `0x111` (registry, handler `0x100990e0`): 64 u32 words. Word =
   record id (low 12 bits) | count << 12. Current list = slots 63, 42,
   then 0-29. Vana'Bout list = slots 43-62.
3. c2s RoE sender `0x10098fe0(kind, id)` (recomp): size 8, u32 at 4 =
   `id & 0xFFFF`.
   - kind 0: `0x10D` remove. kind 1: `0x10C` start. kind 2: `0x10E`
     claim.
4. Vana'Bout removal (recomp `f_10233f80`, `0x10234050`):
   - Removable row: 115 Yes/No (`0x10212440`). Yes opens a second
     dialog through `0x10212520` with text 525 and hold mode on
     (`[dlg+0x40] = 1`). Hold mode plays UI sounds "0002" and "0003"
     (`0x10037b90`, `0x10037bf0`).
   - A completed hold calls `0x10098fe0(0, id)`: c2s `0x10D`.
   - Other rows with progress above 0 show 116 first. Rows with no
     progress send at once.
   - Hold duration is not found. It involves `0x1011ced0` and
     `[0x10579340]+0x24`.
5. Coordinator Moogle: generic s2c `0x032`/`0x034` start, c2s `0x05B`
   updates, s2c `0x05C` replies, c2s `0x05B` end. No Vana'Bout packet.
6. Zone notices: server-sent zone message ids 6495-6497. The packet
   (`0x027`, `0x02A` or `0x036`) is not identified.

## Mechanisms

Owner of 1-6: the Records of Eminence window under the Quests window,
planned by `kuluu-next-f6s0.21.1`. Kuluu has no Quests window, no RoE
window and no `0x110`/`0x111` decode today. Proposed boundary: an
`EminencePlugin` in the baseline profile, with a `RoeState` resource and
a `RoeSet::{Decode, Project, Present}` system order.

1. **Unity points decode (s2c `0x110`).** Owner: session packet decode
   into `RoeState { sparks, deeds, plaudits, ready }`. Do not change
   `CurrencyPresentationPlugin` (`kuluu-render/src/hud/currencies.rs`,
   s2c `0x113`/`0x118`). Ordering: `RoeSet::Decode` after packet
   receive. Cleanup: keep across zones, reset on logout. Check: fixture
   `roe-plaudits-0x110` gives plaudits 1234; `-zero` gives 0.
2. **Active log decode (s2c `0x111`).** Owner: `RoeState.log` with a
   partition helper. Slots 43-52 are removable, 53-62 fixed. Shared
   with gap 519 and `kuluu-next-f6s0.21.1`. Ordering: `RoeSet::Decode`.
   Cleanup: as 1. Check: `roe-activelog-0x111-slots-43-62` gives 7
   removable and 7 fixed rows in slot order; `-empty` gives none.
3. **Objective name and detail data.** Owner: a new `ffxi-dat` RoE
   objective reader for file 55672, with ROR-5 decode, stride `0x1400`,
   header fields and text fields. Ordering: asset load, before
   `RoeSet::Project`. Cleanup: none. Check: ids 2987 and 3064 decode to
   the names and counts in the table above.
4. **Root row and header block.** Owner: RoE window presenter. Contract:
   row 520 with icon `0x23` after 109 and 110. Active when any slot
   43-62 is set and `ready`; else inactive. Header shows 108, 120, 121,
   122, then 521 with the plaudits value. The 520 caption follows the
   observed gate. Ordering: `RoeSet::Present`. Cleanup: despawn on
   window close. Check: empty log shows the inactive row; slots 43-62
   show the active row; the Plaudits value equals `0x110`.
5. **Vana'Bout list page (mode 4).** Owner: RoE window presenter.
   Contract: title 520, one row per non-zero slot 43-62, names from 3.
   Ordering: `RoeSet::Present`. Cleanup: rebuild on each `0x111`.
   Check: 14 rows in slot order with fixture names.
6. **Objective detail.** Owner: RoE window presenter. Contract: full
   name, description with "Special Reward: N plaudits.", 129 Number
   Required, 131 Rewards with sparks and EXP. Whether 130 Number
   Completed shows for VB rows is open. Check: id 2995 shows Required
   1000 and 30 plaudits.
7. **Removal flow.** Owner: RoE window input and the shared Yes/No
   dialog. Needs a hold-to-confirm Yes mode in the dialog owner.
   Contract: 115, then 525 with hold Yes, then c2s `0x10D` id. Slots
   53-62 give no prompt. No local removal; the next `0x111` rebuilds the
   list. Ordering: input before `RoeSet::Present`. Cleanup: close both
   dialogs on window close or zone. Check: packet log shows one `0x10D`
   with the row id only after a full hold; a short hold sends nothing.
8. **Zone notices.** Owner: existing zone message path (dialog text by
   zone). No new code if the generic path resolves ids 6495-6497.
   Check: a synthetic message with id 6496 and n = 7 in Mhaura shows
   "Vana'Bout No. 7 has commenced!".
9. **Coordinator Moogle rewards.** Owner: event VM and dialog plugins,
   tracked by `kuluu-next-f6s0.27.32` (gap 527). Gap 526 covers the
   personal tier list (8416, 8418) and confirms (8421-8428). Check:
   event 404 with a plaudit count shows tier rows and the reward list
   marks.

## Proposed scorecard rows

Family `quests-roe` unless stated.

- quests-roe: Vana'Bout root row inactive with no slots 43-62 set
- quests-roe: Vana'Bout root row active with slots 43-62 set
- quests-roe: RoE header Plaudits value from s2c 0x110
- quests-roe: RoE header Plaudits value 0 with zero fixture
- quests-roe: RoE header Vana'Bout caption gate
- quests-roe: Vana'Bout list names 14 objectives in slot order
- quests-roe: Vana'Bout objective detail required count and special-reward plaudits
- quests-roe: Vana'Bout removable row prompt 115 then hold dialog 525
- quests-roe: Vana'Bout hold-confirm sends c2s 0x10D with objective id
- quests-roe: Vana'Bout short hold sends nothing
- quests-roe: Vana'Bout fixed row (slots 53-62) gives no action
- quests-roe: Vana'Bout objectives updated, commenced and concluded notices
- npc: Coordinator Moogle personal rewards tier list and reward selection confirm

## Staging recipe

xi-trial (LSB) sends `0x110` and `0x111` but has no Vana'Bout objectives
and no plaudits. Use the synthetic provider.

1. Lease the lock server `xi-survey` and a trial account with
   `scripts/lease.py`. Stop on "held by".
2. Load lock bundle `kuluu-next-ak76`.
3. Inject in this order after zone-in: `roe-plaudits-0x110`, then
   `roe-activelog-0x111-slots-43-62`. For the inactive case use
   `roe-activelog-0x111-empty` and `roe-plaudits-0x110-zero`.
4. In both clients open Quests > Records of Eminence. Capture the root
   list, the header, the Vana'Bout page and one detail per row type.
5. Select a VB row. Capture 115 and 525. Hold Yes to completion and
   record c2s `0x10D` in the packet log. Repeat with a short hold.
6. For notices, inject a zone message with id 6496 in Mhaura (zone 249).
7. For Coordinator Moogle, use the 27.32 recipe: overlay
   `Coordinator_Moogle.lua`, synE 404, synP0 `5 + (4 << 8)`. LSB scripts
   are a staging hint only.
8. Record host, game hash, reference commit, settings and fixture ids.
   Use the launcher baseline profile.

## Newly discovered gaps

- Hold-to-confirm Yes dialog: duration, progress display and sounds
  "0002"/"0003". Shared UI behavior, not RoE-only.
- Plaudit rankings: view and register (Coordinator Moogle 8430-8436).
- Vana'Bout zone notices 6495-6497 (round start, end, update).
- RoE objective DAT reader (file 55672) is absent from `ffxi-dat`. All
  RoE rows need it, not only Vana'Bout.
- Plaudits are absent from the Kuluu Currencies list. The recomp shows
  no Currencies caller of the Plaudits getter, so this is likely
  correct. Verify live.

## Open questions

1. What is the hold duration, and is there a visible progress cue?
2. What do element states 5 and `0xB` look like? Does the 520 header
   caption show only when the row is inactive?
3. Which server event sends `0x110`, and do bytes `0x0C`-`0x13` change
   any display?
4. Do Vana'Bout rows show 130 Number Completed or a progress count?
5. Which event 404 parameters drive the personal tier list (8416) and
   the "unav."/"rcvd." marks (8418)?
6. Which packet carries notices 6495-6497, and do other zones use other
   ids?
7. Do the unnamed placeholder ids (2985, 2986, 2989 and others) mean
   the server picks a subset per round, with names filled by a later
   DAT patch?

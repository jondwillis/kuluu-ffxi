# Vana'Bout row unlock: static research

Worker survey-e1c4-zz66, 2026-12-02. Owner Bead `kuluu-next-f6s0.21.4.2`
(parent `kuluu-next-f6s0.21.4`). Static research only. No client was
launched. Every claim is source-derived and unobserved until a paired
trial scores it.

Question: in the Quests window, what makes the Vana'Bout row enabled
rather than dim? Trial hold_zz60
(`docs/ak76-lock-bundle-paired-observations-20261202.json`) injected only
`roe-plaudits-0x110` (Plaudits 789). The row stayed dim, so the list and
the detail never opened.

## Answer

The row is enabled when the client has received at least one s2c `0x111`
(RoE active log) and any of log slots 43-62 has a non-zero record id
(low 12 bits of the word). Nothing else gates it: s2c `0x110` (Sparks,
Deeds, Plaudits, Unity bytes), s2c `0x112`, key items, unity state, time
and server flags are not read.

hold_zz60 injected `0x110` only. The LSB server's own `0x111` has zero in
slots 43-62, so the predicate was false and the row was dim. The existing
fixture `roe-activelog-0x111-slots-43-62` already satisfies the predicate.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game
  `30261102_0`. Generated C `generated/all/funcs_*.c` read as evidence.
  Jump and colour tables read from `generated/FFXiMain.unpacked.dll`
  (sha256 `9ffe724c...5143869`). Installed `FFXiMain.dll` sha256
  `d809ebe3...e7d48fb`. Method "recomp".
- DAT: `build/game-installs/30261102_0/ROM/165/77.DAT` (file 55653,
  d_msg, 526 entries). Method "DAT".
- Prior research: `docs/vanabout-research-20261202.md` (zz13). Registry
  fixtures `roe-activelog-0x111-*` and `roe-plaudits-0x110*`.
- Dumps (not committed): `artifacts/zz66/vanabout-row-trace-listing.txt`
  (instruction listing of the functions below),
  `artifacts/zz66/77dat-ids.txt`, `artifacts/zz66/dll-tables.txt`.

## RoE receive flags (one word, guest `0x1048199c`)

| Mask | Set by | Meaning |
|---|---|---|
| `0x1` | s2c `0x110` handler `0x10099070` | Unity points received |
| `0x2` | s2c `0x111` handler `0x100990e0` | Active log received |
| `0x4` | s2c `0x112` handler `0x10099150`, page 3; page 0 clears it | Completion flags complete |
| `0x8` | `0x10087180(1)` from the `0x111` handler | Slot 63 record changed |

Correction to zz13: that note says the `0x110` handler sets the bit that
the row test reads. It does not. The row test `0x10087160` returns
`(flags >> 1) & 1`, mask `0x2`, which only `0x111` sets. The registry
says "bit 1" for `0x110` and "bit 2" for `0x111`; those are 1-based.

Handler registration (`0x10094682`-`0x100946da`): `0x056`, `0x075`,
`0x077`, `0x076`, `0x110`, `0x111`, `0x112`.

## Packet fields

- s2c `0x110`, size 20: u32 at 4 (Sparks, stored whole; the header shows
  the low 24 bits), u16 at 8 (Deeds), u16 at `0x0A` (Plaudits), 8 bytes at
  `0x0C`. Not read by the row predicate.
- s2c `0x111`, size 260: 64 u32 words from offset 4, copied to the log
  (guest `0x10481690`). Word = record id (bits 0-11) | count << 12.
  - Slot k is at packet offset `4 + 4k`. Slots 43-62 are packet offsets
    `0xB0`-`0xFF`.
  - Predicate: `(word & 0xFFF) != 0` for any k in 43..62. The count is
    ignored. A word `0x00001000` (id 0, count 1) does not count.
- s2c `0x112`, size >= `0x86`: 128 bytes at 4, page u16 at `0x84` (0-3).
  Byte offset `page * 128`. Not read by the predicate. Read by the list
  row colour (below).

## Quests window root (guest window object `[0x1066a084]`)

- Open gate (`0x10230c80`): byte `0x1048103f` must be 1. The s2c `0x056`
  quest-log handler (`0x10098ad0`) sets it when all quest-log pages have
  arrived. hold_zz60 opened the window, so this was met.
- Five rows (row draw `0x10234fa0`), labels from 77.DAT:
  - row 0: 59 "Current"; row 1: 60 "Completed" (quest log modes 0 and 1).
  - row 2: 109 "Current", drawn as `"%s          %d/%d"`, maximum 30.
  - row 3: 110 "Objective List". Drawing it also draws the RoE header
    (`0x10234b70`).
  - row 4: 520 "Vana'Bout", icon `0x23`. Menu element id 5.
- Row-state function `0x10234f20`. It runs once at window build and again
  at the start of every row draw:
  1. If the active log is received (mask `0x2`) and any slot 43-62 id is
     non-zero: set element 5 to state `0xB` and put the default cursor on
     element 5. Skip if already `0xB`.
  2. Otherwise set element 5 to state 5 and put the default cursor on
     element 4 (Objective List). Skip if already 5.
- State 5 is the dim state. The row draw picks colour index 1 from table
  `0x103871c4`, which is `0x80404040` (dark grey), for row 4 in state 5.
  State `0xB` draws the row in the caller's normal colour.
- Select handler (`0x102316d0`, event 5): it opens the list window
  `[0x1066a088]` with mode = cursor row (`0x10231d50`). Mode 4 is the
  Vana'Bout list. The menu framework did not open the dim row in
  hold_zz60. The code path that refuses selection of a state-5 element
  was not traced.
- Header caption (`0x10234b70`): the 520 caption with icon `0x23` is drawn
  only when element 5 is in state 5. 521 "Plaudits" and the `0x110` value
  are always drawn in `0x80808080`.
- No help or refusal text id for the dim row is set by this window's
  code. No refusal line is expected; a live trial must confirm help-bar
  text and any sound.

## Vana'Bout list (mode 4)

- Open (`0x10232cf0`): sets the draw callback `0x10232d30`, cursor row 0.
- Build (`0x10232310`). It runs only when mask `0x2` is set, no prompt is
  open (`[win+0x64] == 0`) and the list is not already built
  (`[win+0x8f] == 0`):
  - Row count = number of slots 43-62 with a non-zero id. Rows are
    compacted in slot order. Each row stores `0xE000 + id`.
  - The framework call takes a second argument 8. It is probably the
    visible row count, so 14 rows would scroll. Unconfirmed.
- Live rebuild: the `0x111` callback `0x10230980` clears the built flag
  and rebuilds the list when the list window is in mode 2 or 4. It does
  not touch the root window.
- Row draw (`0x10232d30`) per row:
  - Objective record lookup by `0xE000 + id` (`0x1015cfb0`, file 55672).
    No record: the row is left blank and the count still includes it.
  - Name text from the record (`0x10232860`).
  - Progress text `"%d/%d"`: count from the log word (bits 12-31) over the
    record's required count (`[rec+0x1564]`), with a gauge clamped at 1.0
    (`0x10232970`).
- Row colour (`0x10232750`), in order:
  1. Mode 4 only: if mask `0x4` is set, the `0x112` bit for the id is set
     and the record's repeat field (`[rec+0x1560]`) is 0: `0x80804040` when
     count != required, else `0x80404040`.
  2. Count >= required: `0x80909040`.
  3. Id equals slot 63 or slot 42: `0x805050a0`.
  4. Id is in the log: `0x80509050`.
- Select (`0x10233d80`, mode 4):
  - Slots 43-52 with a DAT record and not completed-non-repeatable: Yes/No
    115 "Remove objective?" next to the row. Yes runs `0x10233f80`: 525
    "Deselecting the objective will clear your progress. Select and hold
    Yes to proceed." with hold mode. A completed hold sends c2s `0x10D`.
  - Slots 53-62, or no DAT record: no action.

Predicted list with `roe-activelog-0x111-slots-43-62` (required counts
from zz13; colours assume no `0x112` completion bit for these ids):

| Slot | Id | Count/Req | Colour class |
|---|---|---|---|
| 43 | 2987 | 1/3 | in log (green) |
| 44 | 2988 | 2/1 | completable (yellow) |
| 45 | 2990 | 3/1 | completable |
| 46 | 2991 | 4/3 | completable |
| 47 | 2992 | 5/3 | completable |
| 48 | 2995 | 6/1000 | in log |
| 49 | 2999 | 7/1 | completable |
| 53 | 3064 | 1/80 | in log |
| 54 | 3077 | 1/2 | in log |
| 55-59 | 3089, 3090, 3095, 3105, 3106 | 1/1 | completable |

## DAT text (file 55653, `ROM/165/77.DAT`)

| Id | Text |
|---|---|
| 59 / 60 | Current / Completed |
| 108 | Records of Eminence |
| 109 / 110 | Current / Objective List |
| 111 | Set objective? |
| 114 | No current objectives. |
| 115 | Remove objective? |
| 116 | Your progress will be reset if you cancel this objective. Are you sure? |
| 117 | Receive rewards? |
| 129 / 130 | Number Required / Number Completed |
| 520 | Vana'Bout (Shift-JIS right quote) |
| 521 | Plaudits |
| 525 | Deselecting the objective will clear your progress. Select and hold Yes to proceed. |

## Fixture readiness

Ready. `roe-activelog-0x111-slots-43-62` satisfies the predicate (ids in
slots 43-49 and 53-59). No registry change is needed for the main trial.
Its staging note says to inject with Records of Eminence open. That works
only if the root list redraws after the packet. Inject before opening the
Quests window to be safe.

Proposed boundary fixtures (not added to `registry.json`). The first
tests that the count is ignored and slot 62 is in range. The second tests
that a count without an id does not unlock.

```json
[
  {
    "id": "roe-activelog-0x111-vanabout-unlock-slot62-count0",
    "kind": "packet-injection",
    "census_gaps": ["Vana'Bout: active objectives, Plaudits and personal reward selection"],
    "owner_bead": "kuluu-next-f6s0.21.4.2",
    "packet": {
      "direction": "s2c",
      "opcode": "0x111",
      "name": "GP_SERV_COMMAND_ROE_ACTIVELOG",
      "size": 260,
      "fields": [
        {
          "offset": 4,
          "type": "bytes",
          "name": "records[64] u32 (Id low 12 bits, Count high 20 bits)",
          "value": "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000220c000000000000"
        }
      ]
    },
    "layout_source": "Pinned row-state 0x10234f20: element 5 (77.DAT 520) state 0xB when 0x111 received (0x1048199c mask 2, test 0x10087160) and any log word in slots 43-62 has (word & 0xfff) != 0; count bits ignored. xi-on-anything 4cb22de (game 30261102_0); read 2026-12-02 by survey-e1c4-zz66 (docs/vanabout-row-unlock-research-20261202.md).",
    "values_note": "Slot 62 = record 3106 'Lizard Skins (VBD)' with count 0. All other slots zero.",
    "staging": {
      "note": "Any zone, idle, Quests window closed. Inject, then open main menu > Quests.",
      "restore": "Zone or relog; or inject roe-activelog-0x111-empty."
    },
    "limits": "Client row state and list only. Slot 62 is a fixed row, so selection sends nothing.",
    "expected_reference": "Vana'Bout row enabled with the cursor on it; header 520 caption absent; Vana'Bout list shows one row 'Lizard Skins (VBD)' 0/1.",
    "cleanup": "Zone or relog; or inject roe-activelog-0x111-empty.",
    "trials": [],
    "provenance": "synthetic provider (not LSB-produced behaviour)",
    "lock_bundle": "kuluu-next-ak76"
  },
  {
    "id": "roe-activelog-0x111-vanabout-countonly-slot43",
    "kind": "packet-injection",
    "census_gaps": ["Vana'Bout: active objectives, Plaudits and personal reward selection"],
    "owner_bead": "kuluu-next-f6s0.21.4.2",
    "packet": {
      "direction": "s2c",
      "opcode": "0x111",
      "name": "GP_SERV_COMMAND_ROE_ACTIVELOG",
      "size": 260,
      "fields": [
        {
          "offset": 4,
          "type": "bytes",
          "name": "records[64] u32 (Id low 12 bits, Count high 20 bits)",
          "value": "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"
        }
      ]
    },
    "layout_source": "As roe-activelog-0x111-vanabout-unlock-slot62-count0.",
    "values_note": "Slot 43 = 0x00001000 (id 0, count 1). All other slots zero. Negative boundary.",
    "staging": {
      "note": "Any zone, idle, Quests window closed. Inject, then open main menu > Quests.",
      "restore": "Zone or relog; or inject roe-activelog-0x111-empty."
    },
    "limits": "Client row state only.",
    "expected_reference": "Vana'Bout row dim; cursor default on Objective List; header shows the 520 caption.",
    "cleanup": "Zone or relog; or inject roe-activelog-0x111-empty.",
    "trials": [],
    "provenance": "synthetic provider (not LSB-produced behaviour)",
    "lock_bundle": "kuluu-next-ak76"
  }
]
```

## Lock-server trial recipe (kuluu-next-f6s0.21.4.2)

1. Run `python3 scripts/hub_push.py --sync`. Lease `xi-survey`, two trial
   accounts and the build directory with `scripts/lease.py`. Stop on
   "held by".
2. Launch the reference with the launcher baseline profile and
   `--reference-root`. Launch Kuluu with `scripts/run-client.py`, Minimum
   graphics, 30 FPS. Verify effective settings. Record host, game hash,
   reference commit, Kuluu sha256 and repo head.
3. Both characters idle in a town. No combat, no pending event, no RoE
   progress, so the server sends no new `0x111`.
4. Baseline: open main menu > Quests. Capture the root (row 4 dim) and the
   cursor row. Close Quests fully.
5. Type `!inject synthetic/roe-plaudits-0x110.bin`, then
   `!inject synthetic/roe-activelog-0x111-slots-43-62.bin`.
6. Open main menu > Quests. Capture:
   - root row 4 state and cursor default (expected: enabled, cursor on
     Vana'Bout);
   - the header with Plaudits 789 and whether the 520 caption shows.
7. Select Vana'Bout. Capture the title, the 14 rows, the visible row
   count, scrolling, `"%d/%d"` text, gauges and colours. Compare with the
   table above.
8. Move to each row type and capture any detail or help pane. Select slot
   43 (2987): capture 115. Answer Yes: capture 525 and the hold cue. Do
   not complete the hold; release early and record that no c2s `0x10D`
   is sent. Answer No on a second try.
9. Select slot 53 (3064): record no action.
10. Live-rebuild check: with the list open, inject
    `roe-activelog-0x111-empty`. Record that the list empties. Back out to
    the root and record whether row 4 turns dim without reopening.
11. Boundary checks (if the proposed fixtures are added): inject each with
    Quests closed, then open Quests and record the row state.
12. Restore: zone or relog so the server resends `0x110` and `0x111`.
    Release the leases.

Captures per step: one frame from each client and the packet log. Record
the fixture sha256 prefixes in the observation JSON.

## Separately implementable Kuluu mechanisms

Owner: the planned `EminencePlugin` (`kuluu-next-f6s0.21.1`), `RoeState`
resource, `RoeSet::{Decode, Project, Present}`.

1. RoE receive flags in `RoeState`: `unity_received` (`0x110`),
   `log_received` (`0x111`), `completion_complete` (`0x112` page 3 sets,
   page 0 clears), `slot63_changed`. Check: unit tests per packet.
2. Vana'Bout availability predicate: a pure function,
   `log_received && slots[43..=62].any(|w| w & 0xFFF != 0)`. Check: tests
   with the fixtures above and the count-only negative case.
3. Root row state and default cursor: dim row and cursor on Objective List
   when false; enabled row and cursor on Vana'Bout when true. Recompute on
   each root redraw or on `RoeState` change. Header 520 caption only when
   the row is dim.
4. Quests window open gate on quest-log completeness (`0x056`). Shared
   with the Quests window owner.
5. Vana'Bout list projection: compact non-empty slots 43-62 in slot
   order. Rebuild on `0x111` while the list is open. Rows without a DAT
   record stay blank.
6. List row presentation: `"%d/%d"` count over required, gauge clamped at
   1.0, colour classes (completed non-repeatable, completable, pinned
   slot 63/42, in log).
7. Mode 4 select rules: slots 43-52 prompt 115 then hold 525; slots
   53-62 and missing records do nothing.

## Open questions

1. Does the root list redraw while open, so that a `0x111` received with
   Quests open changes row 4 at once? Step 10 answers this.
2. What does the framework do on Enter over a state-5 row: silence, a
   buzzer, or help text? The refusing code path was not traced.
3. Is the list's second argument 8 the visible row count?
4. Does a separate detail or description pane exist for mode 4 rows? This
   trace found only the row name, progress and the removal prompt.
5. Does the LSB server resend `0x111` during an idle session? A resend
   would reset slots 43-62 to zero.
6. Which record field is `[rec+0x1560]` (repeat flag) in the file 55672
   header layout?

## Provenance

- Reference `reference/xi-on-anything` `4cb22de`, game `30261102_0`.
- Functions: `0x10234f20` (row state), `0x10087160` (mask `0x2` test),
  `0x10099070` (`0x110`), `0x100990e0` (`0x111`), `0x10099150` (`0x112`),
  `0x10098ad0` (`0x056`), `0x10094682` (registration), `0x10230c80`
  (root build), `0x10230980` (`0x111` callback), `0x10234fa0` (root row
  draw), `0x102316d0` (root select), `0x10231d50` (mode switch, table
  `0x10231ddc`), `0x10232cf0` (mode 4 open), `0x10232310` (list build),
  `0x10232d30` (row draw), `0x10232750` (row colour), `0x10232970`
  (progress), `0x10233d80` (list select), `0x10233f80` (removal Yes),
  `0x102321b0` (removable test, slots 43-52), `0x10234b70` (header),
  `0x10223c00` (colour table `0x103871c4`).
- Guest data: flags `0x1048199c`, log `0x10481690` (64 words), slots
  43-62 `0x1048173c`-`0x10481788`, completion bits `0x10481790`, Quests
  gate `0x1048103f`.
- DAT: `ROM/165/77.DAT` (file 55653), objective records `ROM/307/16.DAT`
  (file 55672).

# Lock bundle kuluu-next-j5tt run sheet: successor to 9mxi (five open gaps, one local-server hold)

Author: survey-131d-w259, 2026-12-06. File-only. Nothing here was run. No client, lease, server or lock was used.
Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. The runner writes `docs/lock-bundle-j5tt-paired-observations-<actor>-<date>.json` and comments on the member Beads. It edits no scorecard and no census file.
Sources: [9mxi run sheet](lock-bundle-9mxi-runsheet-20261203.md) (zone blocks Z1, Z3, Z6, Z8, Z11), [leg I](lock-bundle-9mxi-legI-runsheet-20261204.md), [leg J](lock-bundle-9mxi-legJ-runsheet-20261204.md), [leg K](lock-bundle-9mxi-legK-runsheet-20261204.md), [leg L](lock-bundle-9mxi-legL-runsheet-20261204.md), [leg M](lock-bundle-9mxi-legM-runsheet-20261204.md), [4y3c p104 sheet](lock-bundle-4y3c-runsheet-survey-67d9-p104-20261205.md), and the Bead notes of each member.
Bundle: `kuluu-next-j5tt` (label `lock-bundle`). Closed predecessor: `kuluu-next-9mxi` (closed 2026-12-04). Server: one ephemeral local slot, never the shared lock:
`python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-j5tt`.

## 0. Members, readiness and order

Census scenarios are quoted exactly. Match them by text, not by index.

| Leg | Member Bead | Census scenario (exact) | Readiness | Zone | Min |
| --- | --- | --- | --- | --- | --- |
| L1 | `kuluu-next-f6s0.27.1.1` | Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them | READY. Fixture `valentione-spawn-230` (commit `2221007e`) is complete. No Kuluu change is needed to observe | 230 | 15 |
| L2 | `kuluu-next-f6s0.27.10` | Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | READY for the quantity step. Opcode `0x71` landed and paired (casket, 45323124). Overlay `qm5.lua` of 4ce9-w55 is the fixture `rabao-segment-exchange-2001`. The Mog Segment balance row waits for `kuluu-next-f6s0.27.10.1`. A real foray stays retail-only | 247 | 25 |
| L3 | `kuluu-next-f6s0.27.19.1` | Chocobo Racing: combine same-type race trophies into one display | READY with a rezone between trades. Kuluu `0x036` is byte-equal to the reference (bc7c7193). The remaining fault is the fixture or server: it drops a second consecutive Trade until a zone-in | 70 | 30 |
| L4 | `kuluu-next-f6s0.27.27.1` | Adoulin notorious monsters: reward-box eligibility, opening and expiry | WAITS for a Kuluu fix. `07cfdf55` did not reap routine generator `hik0`; p156 re-trial still shows the quad. Run only after a commit that reaps `hik0` on owner despawn | 261 | 15 |
| L5 | `kuluu-next-f6s0.32.7.3` | Ancestry Moogle: inspect equipment affected by a gender change | WAITS for a Kuluu fix. Needs `kuluu-next-f6s0.32.7.4` (scene backdrop) and the `.3` preview, ghost and camera code. The inspection paths of this gap already matched (w47, w79, p149) | 236 | 40 |

Order: P0, L1, L2, L3 (ready, zones 230, 247, 70), then L4 (261) and L5 (236) only when their gate in section 4 passes, then P9.
Ready legs total about 70 min. With P0 (25) and P9 (10) the hold is about 105 min. With L4 and L5 it is about 160 min. Request `--ttl 4h`.
If a gate fails, skip that leg and say so in the evidence JSON. Do not run a leg to re-confirm a known difference.

Gate check at P0 (all read-only):

- L4: `git log --oneline -20 -- kuluu-render/src/particle*` and `git log --all --oneline --grep 'hik0'`. Run L4 only when a commit after `bd43bb09` names `f6s0.27.27.1` or `hik0` and `bd show kuluu-next-f6s0.27.27.1` notes a landed fix.
- L5: `bd show kuluu-next-f6s0.32.7.4` and `bd show kuluu-next-f6s0.32.7.3` must both show a landed commit in their notes. Check the commit is an ancestor of HEAD.

## 1. Before the hold (P0)

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py status`. Stop on a loaded host.
2. Build once: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Copy the binary to `build/<actor>/kuluu` and launch with `--executable`.
3. Static checks at no lock cost: `python3 scripts/runsheet_check.py docs/lock-bundle-9mxi-successor-runsheet-survey-131d-w259-20261206.md kuluu-next-j5tt`; `luac -p` on the four fixture overlays named below.
4. Leases: `python3 scripts/lease.py acquire --pool pair`, one `reference-port:<n>`, one key-drive port. Record each id. Exit 75 means queued: wait, never bypass.
5. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 4h --note kuluu-next-j5tt`. Record slot and host. All fixtures stage at acquire.
6. Restart the map once so `synvalentione` and `synadoulinbox` load: `docker compose -p <slot project> restart map`. Check the map log has no `error` or `Cannot open`.
7. Creds: `python3 scripts/synthetic_provider.py local <N> creds <login>.json build/<actor>/ref.json` and `nat.json`.
8. Launch settings: baseline profile, 1280x720, same Clipping Plane. Launch both clients with `--character`:
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/<actor>/ref.json --character <ref> --server-ports <ports>`
   - Kuluu: `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --executable build/<actor>/kuluu --credentials build/<actor>/nat.json --character <nat> --server-ports <ports>`
   - Record both PIDs.

Rules for every leg: same inputs on both clients, reference first. GM lines 2 s apart, one per line, each under 115 bytes. Set a heading with `place` or by turning. Read a frame after each step; never chain Enter counts. Selectors reset on a zone change: set them after each `!pos`. After an event ends wait 3 s, re-set the selector, then Talk again (leg M harness note). Stop each client by `/shutdown`; if it ignores it for 20 s, `kill <pid>` once and `ps -p <pid>`. Never `pkill -f`. Lock release resets the database.

## 2. Ready legs

### L1. Valentione NPC readback, zone 230, 15 min

Member `kuluu-next-f6s0.27.1.1`. Fixture `valentione-spawn-230` (command overlay `synvalentione`, mounted in the server command folder). Bead notes: LSB `73e01519` has no `Valentione_Single` script, so the NPCs are inert. Earlier "not spawned" was the reference entities command dropping nameless actors. w41 matched the dynamic decoration; only the six published actors are open.

| Step | Inputs (reference, then Kuluu) | Capture | Expected |
| --- | --- | --- | --- |
| L1.1 | `!zone 230`; `!pos -150 -2 60 230` twice; face east | Frame; reference `game.entity(530,'Name')` and `'Render.Flags0'` | Baseline: actor 530 hidden |
| L1.2 | `!synvalentione` (one per client, own session) | Frames of model 1293 near (-160.3, -2.0, 54.3) | Decorations appear |
| L1.3 | Reference readback: `game.entity(<id>,'Name')`, `'ServerId'`, `'Render.Flags0'` for 17719826, 17719827, 17719656, 17719657, 17719658, 17719659. Kuluu: agent entity query for the same ids, then agent `talk` with id and index | Table of six rows per client; frame of the NPCs | Reference: each id spawned or not (earlier list showed 1 of 6, so read each id). Kuluu: Tab never selects them, so use `talk` by id and index and record the result |
| L1.4 | `!synvalentione dyn` | Frame | One extra model 1293 NPC 2 yalms east (matched in w41, one control frame) |
| L1.5 | `!synvalentione off` | Frame; both readbacks again | All hidden |

Scores: the gap's published-NPC readback; the one scorecard row `world-render: Valentione dynamic decoration (!synvalentione dyn): red lantern over the Southern San d'Oria stairs (synthetic provider, not LSB-produced behaviour)` is a control. Proposed new rows (family `npc`): `Valentione NPCs 17719826, 17719827, 17719656-17719659: spawn state readback after !synvalentione (synthetic provider)`; `Valentione NPC Talk by id is accepted or refused the same way (synthetic provider)`.
Kuluu readiness: runs for what 0x00E carries. A Kuluu Tab or target difference is a finding for a new Bead, not a fixture fault.
Restore: `!synvalentione off` (mandatory; the running map keeps the overlay until restart).

### L2. Rabao Mog Segment exchange quantity step, zone 247, 25 min

Member `kuluu-next-f6s0.27.10`. Fixture `rabao-segment-exchange-2001`, actor 17789079 (script `qm5`), overlay `qm5.lua` mounted under Rabao/npcs in the server zone scripts. Pose `!pos 3 8 117.5 247` twice. Reference: control `target` index 151, Return. Kuluu: Tab to id 17789079, Return. Prior pairing: `docs/lock-bundle-mixed2-paired-observations-20261203-w55.json` (menu, list, prompt text matched; Kuluu stalled at `0x71`) and `docs/content-odyssey-reive-observations-survey-67d9-p37-20261205.json` (amplifier item and status 629 matched).
Check first that qm5.lua exists in the map container under the Rabao npcs folder (`docker exec <slot map container> ls` on that folder).
Packet capture: reference `python3 scripts/reference_packet_tap.py --direction c2s --ids 0x05B --payload`; Kuluu `KULUU_TRACE_OUT_IDS=0x05B`.

| Step | Inputs | Capture | Expected |
| --- | --- | --- | --- |
| L2.1 | `!exec player:setLocalVar('synS',1)`; `!exec player:setLocalVar('synU',2)` (balance 1500, all rows visible); Talk (event 2001) | Frame of the query | Menu rows as in w55 (matched control) |
| L2.2 | Down 4 times to Mog Segment exchange list; Return; pick the first item row (`You may purchase up to 1.`) | Frame of `Enter number:` | Prompt text matched in w55. New: Kuluu must now show the prompt (yxn4.7 landed) |
| L2.3 | Type `1`, Return | Frame; c2s `0x05B` bytes from both | Both send the end option carrying the quantity. Record the bytes. The overlay has no purchase reply, so record what each client shows after the send. Never infer a purchase result |
| L2.4 | Repeat L2.2 and type `0` or cancel with Escape | Frame; c2s bytes | Cancel path and its option |
| L2.5 | `synU` 4 (balance 150000), same row, read the cap line, type 99 | Frame; c2s bytes | Cap text (message 12211) and the capped quantity |
| L2.6 | `synU` 1 (balance 0), same row | Frame | Refusal or empty-balance variant |
| L2.7 | Open Status, Currencies 2 on both | Frame | Reference shows the balance (`!addcurrency` is not needed: the balance is the staged `mog_segments`). Kuluu has no Mog Segment row (`kuluu-next-f6s0.27.10.1`, open): record `different`, cause that Bead, do not retry |

Scores: reuse `npc: Pilgrim Moogle exchange row asks for a quantity with the Enter number prompt` (re-trial, was different for yxn4.7). Proposed new rows (family `npc`): `Pilgrim Moogle exchange: quantity entry sends the typed amount in the 0x05B end option (synthetic provider)`; `Pilgrim Moogle exchange: cancel at the quantity prompt (synthetic provider)`; `Pilgrim Moogle exchange: cap line 12211 at balance 150000 (synthetic provider)`.
Unrun by design, record `unpaired (retail-only)`: purchase settlement, amplifier inventory change, three-battle counter, real Gaol foray. Gaol line 7259 is already scored (jo28-w35); do not repeat.
Restore: `synS`, `synU` to 0.

### L3. Michaela trophy Trade, zone 70, 30 min

Member `kuluu-next-f6s0.27.19.1`. Fixtures `michaela-talk-404-405` and `michaela-trophy-trade-staging`; Michaela 17064140, index 204. Pose `!zone 70`, `!pos -319.4 0 -527 70`. Staging: offline SQL `UPDATE item_basic SET flags=flags&~32768 WHERE itemid IN (307,308)` then a map restart (9mxi P0 step 9) only when the trophies 307, 308 are traded; cups 303 to 305 need no SQL.
State of the Bead: byte-equal `0x036` (impl-pair-w246, implement-cc5-p2). Both clients showed 405 text only after a rezone plus `player:setLocalVar('syntheticTrophy',1)`. Without a rezone the server ignores the next NPC Trade, silently. So the "Kuluu always starts 404" claim is a fixture or server effect. This leg finds the cause, then scores the second Trade.
Reference Trade route: `python3 scripts/reference_trade.py --index 204 --slot ROW --slot ROW --pos "-319.4 0 -527 70"`. Kuluu: agent `npc_trade`. Capture `0x036` as in the Bead.

| Step | Inputs | Capture | Expected |
| --- | --- | --- | --- |
| L3.1 | `!additem 303 1` twice, `!additem 304 1`. In the staged `Michaela.lua` (slot copy only) add a print in `onTrade` of `trade:getItemId(0)` and in `onEventFinish` of the event id. Restart the map | Map log | Log lines per Trade |
| L3.2 | Trade one gold cup (303) in both | Frame; log | Event 404 greeting and menu, both clients (matched control) |
| L3.3 | End the event. Without a rezone, Trade one mythril cup (304) | Frame; map log; `confirmTrade` or `tradeComplete` lines | Expected: silent drop in both. The log names the cause (`onEventFinish` not run, or a trade still open). Record it |
| L3.4 | Rezone (`!pos` to another zone, then back), `!exec player:setLocalVar('syntheticTrophy',1)`, Trade one mythril cup | Frames; c2s `0x036` bytes | Event 405 engraving text with the cup name in both (matched in cc5-p2; the item name differs by character item, gold cup vs mythril cup, so compare the template and the name source) |
| L3.5 | Repeat L3.2 and L3.4 with a two-item mixed Trade (303 with 304) | Frame | Mixed route parameter p2 = 1; event text |
| L3.6 | If the L3.3 log shows the server keeps a trade open: record the cause; propose the overlay fix (call `player:tradeComplete()` or a state clear) as a fixture change, do not commit it from this leg | Notes | Fixture fault named |

Scores: reuse `activities: Chocobo Racing: Michaela event 405 engraving text with zero item parameters (synthetic provider)` and `npc: Michaela synthetic event 405 engraving confirmation`. Proposed new rows: `Chocobo Racing: second Trade to Michaela starts the 405 engraving text with the traded item name (synthetic provider)`; `Chocobo Racing: consecutive Trade without a rezone is dropped by the synthetic server (fixture behaviour, not client)`. If L3.3 shows both clients behave the same, move the Bead to the synthetic-provider fixture owner and retitle it. No Kuluu change is needed for the Trade packet.
Restore: remove the slot-local print; `!delitem` the cups; lock release resets `item_basic` and inventory.

## 3. Gated legs

### L4. Treasure Box removed with the lid open, zone 261, 15 min (gate: hik0 reap fix landed)

Member `kuluu-next-f6s0.27.27.1`. Fixture `adoulin-nm-box-ceizak-5005`, actor 17846757, overlay `NPC[1e5].lua` and command `synadoulinbox`. Method from the p104 sheet, C2 and C3, and p156.
Kuluu check first: build at a commit with the fix; the agent `particle_census` action (no id) must be available.

| Step | Inputs | Capture | Expected |
| --- | --- | --- | --- |
| L4.1 | `!zone 261`; `!synadoulinbox`; on a client that got no item 1065 use `!exec player:setLocalVar('synE', 5005)` | Frame | Box visible 2.5 yalms ahead, model 969 |
| L4.2 | Talk (index 485); wait 2.4 s so the lid is open | Frames at 1 s and 3 s | Lid opens with glow in both (matched, w112, p104) |
| L4.3 | `!synadoulinbox off` with the lid open | Frames 3 s and 15 s later, crop at the box spot (433.5, 0.335, 178.0) | Reference draws nothing. Kuluu: no pale quad |
| L4.4 | Kuluu agent `particle_census` at +3 s, +15 s, +60 s | Generator `hik0` rows: emitting, live particles, instances | `hik0` gone at +60 s. If it stays with emitting 0 and one live particle, the fix is not in the build: stop and comment |
| L4.5 | Repeat L4.2 to L4.4 once | Same | Two valid pairs as in p156 |

Scores: `content: Adoulin Treasure Box (Ceizak Battlegrounds 5005, model 969) removed with lid open: box disappears (synthetic provider)`. Eligibility, key use, expiry, rewards: `unpaired (not producible)`.
Restore: `!synadoulinbox off`.

### L5. Ancestry Moogle preview rows, Port Bastok 236, 40 min (gate: `.4` and `.3` landed)

Member `kuluu-next-f6s0.32.7.3`. Fixture `ancestry-moogle-talk-479-480`, actor 17744239. Research [ancestry-moogle-research-20261202.md](ancestry-moogle-research-20261202.md) section 3 (menu tree) and section 12. Operand trace: [ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md](ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md). Reference frames: `docs/ancestry-moogle-paired-observations-20261202.json` and `docs/ancestry-moogle-survey-131d-w140-20261205.json`. Scene backdrop: zone-300 model DAT (file id 83935), see `kuluu-next-f6s0.32.7.4`.
Never answer Yes at the confirm query 12251.

| Step | Inputs | Capture | Expected |
| --- | --- | --- | --- |
| L5.1 | `!zone 236`; `!pos 52 8.5 -223.5 236`; `!exec player:setLocalVar('synS',4)` (event 479 with race 5, face 3, size 2, hair 1, 3600 s left); Talk | Frames of entry lines, fade, scene | Fade to the daylight grassland scene; player alone at origin |
| L5.2 | Menu row 0 Select race: each of 8 rows | Frame per race (model, scale, song) | Preview model swaps; "Previous Race" ghost at the side. Scale per race and size table |
| L5.3 | Row 1 face: faces 1 to 8; row 2 hair A and B | Frame per row | Head swap. The face submenu pulls the camera onto the head (w140): record the close-up |
| L5.4 | Row 3 size: Small, Medium, Large | Frame per row | Rescale by the percent table |
| L5.5 | Row 5 display settings 12241: all seven rows | Frame per row | Ghost translucent, hidden, overlapped, side by side; edits translucent |
| L5.6 | Row 4 camera toggle on and off | Frames | Hint 12234; offset camera; full-body view returns on toggle off |
| L5.7 | Row 6 confirm: No at 12250, repeat and No at 12251 | Frames | Back to the menu. Never Yes |
| L5.8 | Row 7 exit with edits: Yes at 12236 | Frames; c2s `0x05B` option | Restore, zone reload, option `0x40000000` |

Scores: the nine `lobby: Ancestry Moogle ...` rows that are `missing` or `different` (owner `kuluu-next-f6s0.32.7.3`); the census gap `Ancestry Moogle: inspect equipment affected by a gender change` has its blocker note on the same Bead. Re-run L5 only after the code lands; the inspection list paths (synI 1 to 3, 99, 100) are already matched and are not repeated here.
Restore: selectors `synS` 0.

## 4. After the hold (P9)

1. Both clients `/shutdown`; SIGTERM an owned PID only after 20 s; `ps -p`.
2. `!synvalentione off` and `!synadoulinbox off` were sent. `python3 scripts/synthetic_provider.py local <N> lock release`.
3. `python3 scripts/lease.py release --all`; delete the staged creds copies.
4. Write `docs/lock-bundle-j5tt-paired-observations-<actor>-<date>.json` (identity block: host, pin, game hash, Kuluu commit and binary SHA-256, settings). Comment on each member Bead and on `kuluu-next-j5tt`. Close nothing; the coordinator scores.

## 5. Census proposals (for the coordinator; this sheet edits no census file)

| Scenario text | Field | Value |
| --- | --- | --- |
| Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | `needs` | `kuluu-next-j5tt` (leg L2; the gap lost its `needs` when 9mxi closed) |
| Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray | `blocker_note` | Quantity step runs in `kuluu-next-j5tt` L2 on the 4ce9-w55 qm5 overlay; the Mog Segment balance row needs `kuluu-next-f6s0.27.10.1`; foray and counter stay retail-only |
| Valentine's Day: town decorations and Valentione NPCs appear when the server spawns them | `needs` | `kuluu-next-f6s0.27.1.1` (unchanged); `blocker_note`: runs in `kuluu-next-j5tt` L1 |
| Chocobo Racing: combine same-type race trophies into one display | `blocker_note` | Kuluu `0x036` is byte-equal; the second consecutive Trade is dropped by the server until a zone-in (fixture). `kuluu-next-j5tt` L3 finds the cause and scores the 405 text |
| Adoulin notorious monsters: reward-box eligibility, opening and expiry | `blocker_note` | Waits for a Kuluu fix that reaps routine generator `hik0` on owner despawn; then `kuluu-next-j5tt` L4 |
| Ancestry Moogle: inspect equipment affected by a gender change | `blocker_note` | Needs `kuluu-next-f6s0.32.7.4` and `.3`; operand trace in `docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md`; then `kuluu-next-j5tt` L5 |

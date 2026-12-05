# Lock hold run sheet: Mog Garden net, flotsam and Chacharoon's cheer (gap group mog-garden-provider)

Author: survey-131d-r21, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Label for every result: `synthetic provider (not LSB-produced behaviour)`. The overlays, the award and the hide are Lua files in the slot, not LSB code.
Bundle: `kuluu-next-43ya`. Members: `kuluu-next-f6s0.24.8` (net and flotsam), `kuluu-next-f6s0.27.9` (cheer). Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/lock-bundle-survey-131d-r21-paired-observations-<date>-<actor>.json` and comments on each member Bead and on `kuluu-next-43ya`.
It does not edit the scorecard, the gap files or the census.
Builds on: [r6 sheet](lock-bundle-survey-131d-r6-runsheet-adoulin-chacharoon-20261205.md) (hold shape, launch lines, the required NPC reveal),
[43ya w22 sheet](lock-bundle-43ya-runsheet-w22-20261204.md) (GM rows, legs), [leg H sheet](lock-bundle-43ya-legH-runsheet-20261204.md) (net award and flotsam finish),
and `build/survey-131d-w15/preset.py` (git-ignored; per-preset Talk loop, `REPOS` re-zone and reveal). The Adoulin box in the r6 sheet is not part of this hold.

## 1. Gaps this sheet covers (scenario text, verbatim)

1. Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result (`kuluu-next-f6s0.24.8`)
2. Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection (`kuluu-next-f6s0.24.8`)
3. Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars (`kuluu-next-f6s0.27.9`)

What earlier holds already paired (do not repeat except where a row below says "re-pair for the delta"):

| Branch | Evidence |
| --- | --- |
| Net: rank line, bait line (synS 2), Raise the net? query, Trade of a bait item (synT 1, 2) and a non-bait item | [w34](lock-bundle-43ya-legC-paired-observations-survey-a0a0-w34-20261204.json), [w38](lock-bundle-43ya-legE-paired-observations-survey-a0a0-w38-20261204.json) |
| Net: catch award after Yes (Obtained line, net scene) | [w80](lock-bundle-43ya-legH-paired-observations-survey-a0a0-w80-20261204.json) |
| Flotsam: Talk, Pick it up., 7413 Posthaste and Wait, zero reply | [w60](lock-bundle-43ya-legG-paired-observations-survey-a0a0-w60-20261204.json) |
| Flotsam: end 1 award and hide, end 2 discard and hide | w80 |
| Chacharoon: menu round trip (synS 1, 3), cheer row and rank query at synS 5 with no reply | [9mxi leg G](lock-bundle-9mxi-legG-paired-observations-20261204.json), [w27](lock-bundle-43ya-paired-observations-survey-43ya-w27-20261204.json) |
| Chacharoon: result scenes 2047 to 2074 | [w15](lock-bundle-survey-131d-r6-paired-observations-20261205-survey-131d-w15.json) (growth is a separate gap, owner `kuluu-next-f6s0.18.61`; not in this hold) |

Still unpaired, so this hold runs them:

- Net: Trade 1004 refusal with p0 0 (synT 3), the No answer, the inventory delta of a catch, and a repeat collection (revisit).
- Flotsam: Wait and Leave it be (actor state unchanged), revisit of a hidden actor after a reveal, the `synHide 1` repeat collection, and inventory deltas.
- Chacharoon: the update reply after the cheer row (synU 1, 2, 3 and the free reply 99), the rank follow-up, replace and stop lines (messages 8618 to 8628), and the stars readback.

Not producible by the overlays (record `unpaired (not producible)` with these causes, do not retry): retail once-a-day limit and day reset of the net and flotsam (the overlay has no day state),
a real shining-star balance and cost (no star state; the reply slot that carries it is not named, `probe_variant` in the registry), creature growth.

## 2. Fixtures, actors and server scripts

| Fixture | Overlay (mounted into the map container) | Actor id (index) | Standing `!pos` | Actor position |
| --- | --- | --- | --- | --- |
| `mog-garden-coastal-net-1005` | `Coastal_Fishing_Net.lua` | 17924149 (53) | `!pos 18 1.883 -28 280` | 19.474, 1.883, -30.474 |
| `mog-garden-flotsam-1065` | `Flotsam.lua` | 17924150 (54) | `!pos 10.722 1.5 -18.4 280` | 10.722, 1.5, -20.362 |
| `mog-garden-chacharoon-1075` | `Chacharoon.lua` | 17924231 (135), second 17924232 (136) | `!pos -9 0.4 8 280` | -10.496, 0.362, 9.656 |

Ids come from the slot's `data/zones/mog_garden/npcs.yaml` (script names `Coastal_Fishing_Net`, `Flotsam`, `Chacharoon`; index is id minus 17924096).
the slot server `mog_garden.lua` global script `onInitialize` sets every Mog Garden NPC to `DISAPPEAR` and unhides only Green Thumb Moogle, Mog Dinghy and Porter Moogle.
So all four actors are hidden after any map restart. Send the reveal after every zone-in and after every map restart (111 bytes, under the 115 limit):

    !exec for _,i in ipairs({17924149,17924150,17924231,17924232}) do GetNPCByID(i):setStatus(xi.status.NORMAL) end

Status is server-wide, so one character's reveal shows the actor to both, but a client already in the zone may need a re-zone to draw it.
The flotsam end handler hides the actor again (`DISAPPEAR`) for both clients, so reveal again before each client's flotsam run.
Overlay selectors (per-player local variables, cleared by every zone reload, so resend after every `!pos`): `synS` Talk preset, `synT` Trade preset, `synU` update reply preset (99 = free values `synU0` to `synU7`),
`synReward` item for an award (default 4306), `synHide` 1 keeps the flotsam visible after collection.
Net presets: Talk 1 rank 2 no bait, 2 rank 2 bait 4466. Trade 1 and 2 pass the traded item as p0 (p1 0 or 4466), 3 passes p0 0 (refusal).
Flotsam: Talk 1, 2 (start p0 is not read); update 1 reply p0 4466 every time, 2 reply zero, 3 reply 4466 once then zero.
Chacharoon: Talk 1 zero params, 2 p0 1, 3 p1 1, 4 p2 1, 5 p0 bit 20 (the cheer row appears as the ninth row); update 1 all zero, 2 p1 1, 3 p2 1.

## 3. Before the hold (no client running)

1. `export BEADS_ACTOR=survey-131d-r21-<n>`; `python3 scripts/hub_push.py --sync`; `python3 scripts/host_capacity.py`. Busy host: `python3 scripts/host_capacity.py reserve --actor $BEADS_ACTOR --pair --ttl 2h`; exit 75 means wait.
2. `python3 scripts/cargo.py build`. Record the commit and `shasum -a 256 target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note kuluu-next-43ya`, then `python3 scripts/lease.py acquire reference-port:<port> --ttl 30m` and a free key-drive port. Renew with `--ttl 30m` at every block.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note kuluu-next-43ya`. Note slot N, the ports and the baseline checksum line. Local server only. Never `server:lock` or `xi-trial`.
5. Credentials: `python3 scripts/synthetic_provider.py local N creds <login>.json build/survey-131d-r21/creds/ref.json`, the same for `nat.json`. `!exec` needs gmlevel 4: check with `... local N sql "SELECT charid,charname,gmlevel FROM chars WHERE charname IN ('<ref>','<nat>')"` and raise it offline if lower.
6. Place both characters (offline only): `python3 scripts/synthetic_provider.py local N place <ref> mog-garden-coastal-net-1005`, the same for `<nat>`. The later `!pos` lines move them. Record chars-before.
7. Restart the map once so the three overlays load: `docker compose -p <slot project> restart map`, then wait until `local N status` answers. No client may be logged in. All four actors are hidden afterwards.
   Check the overlay later with the first Talk: a missing overlay gives no event.
8. Launch the reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/survey-131d-r21/creds/ref.json --character <ref> --server-ports <ports>`.
9. Launch Kuluu (private HOME): `FFXI_KEY_DRIVE=127.0.0.1:<kport> FFXI_AGENT_LISTEN=/tmp/<actor>.sock FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/survey-131d-r21/creds/nat.json --character <nat> --server-ports <ports>`.
   `FFXI_AGENT_LISTEN` is mandatory (without it GM lines fail on the Kuluu side). Attach one client only to the agent socket. After an unclean exit wait 90 s before the next login. Do not pass `--server`.
10. Drive setup for every command below: `P="python3 scripts/pair_drive.py --ref-port <port> --agent /tmp/<actor>.sock --key-drive <kport>"`. `$P --side ref ...` drives the reference, `--side kuluu` Kuluu.
    GM lines: one at a time, 3 s apart, `python3 scripts/slash_line.py reference --port <port> '<line>'` or `... kuluu --key-drive <kport> '<line>'`. Each character sends its own `!pos`, `!exec` and `synX` lines.

Reading text. The reference chat comes from the control `chat_log` (mode 190 holds event text after the Enter presses; if empty, read the chat box in a `capture` frame, w38). **Kuluu chat lines have no query (no `chat_log`, `kuluu-next-j48h`): read them from screenshots**:
`$P --side kuluu capture --name <scenario>-kul --out <abs dir>`, then open the PNG. The agent `event_dialog` and `event_start` lines in the agent log may support the screenshot, but the screenshot is the record.
A reference line prints three times in its chat box; count once. Reference packets: control `lua` with `xi.packets.last(true,0x5b)` (client update or end) and `xi.packets.last(false,0x5c)` (server reply).
Reference target: `target` with the actor index (53, 54 or 135), then wait 2 s and press `Enter` once; an `Enter` after a failed target opens /tell, so confirm status first. A `!pos` in the same zone reloads it (about 15 s) and makes the target take again.

## 4. One script order

Reference first, Kuluu second, for each scenario (the actor is one server object, and a hide or award is global). Park the other client at its last position, not near the actor.
Step labels name the scenarios in section 5. Stop and write `blocked` with the cause on the first infrastructure fault (client crash, login refusal); do not run the later steps without a healthy pair.

| Order | Step | Both clients |
| --- | --- | --- |
| 1 | Zone in | `!pos 18 1.883 -28 280` on each, wait 20 s for the zone-in. Reveal line once. `!additem 17396 4` on each (bait stack for the Trade). Free-slot check below |
| 2 | N1 | net Trade refusal, `synT 3` |
| 3 | N2 | net Talk, answer No, then check no award |
| 4 | N3 | net Talk, answer Yes, award and inventory delta |
| 5 | N4 | net Talk again, answer Yes (revisit) |
| 6 | Move | `!pos 10.722 1.5 -18.4 280` on each, resend the reveal after the zone-in |
| 7 | F1 | flotsam Wait branch, `synU 3` |
| 8 | F2 | flotsam Leave it be |
| 9 | F3 | flotsam collect, `synU 2` (end 1), award and hide |
| 10 | F4 | revisit of the hidden actor, then reveal and Talk again |
| 11 | F5 | flotsam Posthaste, `synU 3` (end 2), no award, hide |
| 12 | F6 | flotsam `synHide 1` repeat collection |
| 13 | Move | `!pos -9 0.4 8 280` on each, resend the reveal after the zone-in |
| 14 | C1 to C3 | Chacharoon cheer row with `synU 1`, `2`, `3` (the update reply) |
| 15 | C4 | rank query follow-up per reply (Rank 1-7 monsters.), then C5 stop row (No more cheering.) |
| 16 | C6 | free reply probes `synU 99` |
| 17 | Cleanup | section 6 |

Free-slot check (both characters, step 1): `local N sql "SELECT COUNT(*) FROM char_inventory WHERE charid=<id> AND location=0"` must leave 2 free bag slots. w80 saw the full-bag refusal ("You cannot obtain ...") on Kuluu. Free slots with `!exec player:delItem(<id>,1)` if not.
Inventory readback for every award: `local N sql "SELECT itemid,quantity FROM char_inventory WHERE charid=<id> AND itemid=4306"` before and after (item 4306 is the default `synReward`).

## 5. Scenarios

Each row: fixture, ordered inputs (reference, then Kuluu), expected output, `pair_drive` steps. `S` is the capture directory `<abs dir>/<scenario>`.
`$P compare` rows use `--loose --require-match`. State paths come from `pair_state`: `menu` and `cursor.label` on the reference, `menu_stack.top.title` and `cursor.label` on Kuluu; compare `menu=menu_stack.top.title` and `cursor.label`.
Golden names are recorded on the reference (`$P --side ref golden NAME --path ...`) and checked on Kuluu (`$P --side kuluu golden NAME --path ...`), reference first.

### Net, fixture `mog-garden-coastal-net-1005`, actor 17924149, index 53, position `!pos 18 1.883 -28 280`

| ID | Inputs, same on both | Expected output | `pair_drive` steps |
| --- | --- | --- | --- |
| N1 Trade p0 0 refusal | `!pos` and reveal. `!exec player:setLocalVar('synT',3)` (send after the zone-in, 19 s into the reference trade script, w38). Reference: `python3 scripts/reference_trade.py --port <port> --index 53 --slot <little worm row> --pos "18 1.883 -28 280"`. Kuluu: agent `npc_trade` with `target_id` 17924149, `target_index` 53, `offer` `[[<inventory slot of the stack>,1]]`, then key `enter`. Read the row and slot first from the Trade list. The reference route is in `kuluu-next-17g0` | `You cannot use that here.` (message 7405), no item taken. The pond gave the same line in leg F, so a difference is a finding | `$P --side ref capture --name n1-ref --out S`, then kuluu; `$P compare --path menu=menu_stack.top.title --loose`; read the line from the capture frames (Kuluu) and `chat_log` (reference); golden `mog-net-trade-refusal-menu` |
| N2 Talk, No | `synS 1`, Talk. Rank line, then `Raise the net?` Yes./No. with the cursor on Yes. Choose `down`, `enter` (No) | `This net is rank 2.`, query, then the event ends with no `Obtained` line and no item delta (cancel result 0x40000000) | `capture` at the query and after the end, both sides; reference `xi.packets.last(true,0x5b)` shows end param cancel; sql delta 0; golden `mog-net-raise-query` over `menu` |
| N3 Talk, Yes (catch, inventory delta) | `synS 1`, Talk, `enter` on Yes | `This net is rank 2.`, query, net scene (fade about 2 s), `Obtained: Giant donko.`, sql shows +1 of 4306. Re-pair for the delta: w80 paired the line | `capture` at 0.5, 2 and 4 s after Yes on each side; read the Obtained line in the Kuluu frame; sql before and after; `compare` of `menu` after the end |
| N4 Revisit | `synS 1`, Talk, Yes again, right after N3 | Same query and a second Obtained line (the overlay has no daily limit; retail once-a-day is `unpaired (not producible)`). Net actor stays drawn | `capture`; `$P compare --path 'entities[id=17924149].id'` shows the actor still present in both; sql delta +1 more |

### Flotsam, fixture `mog-garden-flotsam-1065`, actor 17924150, index 54, position `!pos 10.722 1.5 -18.4 280`

Reveal before each client's step (an end handler hides the actor for everyone). After every `!pos` resend `synS` and `synU`.

| ID | Inputs, same on both | Expected output | `pair_drive` steps |
| --- | --- | --- | --- |
| F1 Wait | `synS 1`, `synU 3`. Talk, `enter` through `Something has washed ashore.`, query `What will you do?` Pick it up./Leave it be., `enter` on Pick it up., query `Dispose of the <item>?` Posthaste./Wait. I need that still. (default Wait), `enter` on Wait | Event ends with cancel; no Obtained, no dispose line, actor still visible and targetable. Paired in w60; re-pair for the actor state | `capture` at each query; `compare --path menu=menu_stack.top.title`; after the end `compare --path 'entities[id=17924150].id'`; golden `mog-flotsam-wait-query` |
| F2 Leave it be | `synU 2`, Talk, choose Leave it be. (`down`, `enter`) | Cancel; no Obtained; actor stays | `capture`; presence compare as F1 |
| F3 Collect (end 1) | reveal, `synU 2`, Talk, `enter` on Pick it up. | Reply p0 zero ends the event. `Obtained: Giant donko.`, sql +1 of 4306, actor hidden, cannot be targeted | `capture` before and 1 s after; sql delta; golden `mog-flotsam-hidden` on `entities[id=17924150].id` (reference entity list still reports index 54 after the hide; w80 note; Kuluu emits `entity_removed`, so state the difference as a note and score the visible result) |
| F4 Revisit | After F3 try `target` index 54 and Talk on both (nothing opens). Then reveal and `synS 1`, Talk again | Hidden actor: no event. After the reveal the actor can be collected again (the overlay keeps no day state; retail shore rule is `unpaired (not producible)`) | `capture`; `wait 'entities[id=17924150].id'` with a timeout of 8 s as the presence check |
| F5 Posthaste (end 2) | reveal, `synU 3`, Talk, Pick it up., `enter` on Posthaste | `You dispose of the <item>.` (7414), no Obtained, no sql delta, actor hidden | `capture` at the query and after; sql delta 0; presence compare as F3 |
| F6 `synHide 1` | reveal, `!exec player:setLocalVar('synHide',1)`, `synU 2`, collect twice in a row | Each collection gives an Obtained line; the actor stays visible | `capture` after each; sql delta +2; presence compare |

### Chacharoon cheer, fixture `mog-garden-chacharoon-1075`, actor 17924231, index 135, position `!pos -9 0.4 8 280`

Open: `synS 5`, Talk. The ninth row is the cheer row (w27). The event update after that row is answered by the overlay with `synU`: 0 sends no reply. Scenes C1 to C3 each re-Talk; set `synU` after the zone-in and before the Talk, and leave the zone between scenes only if the actor stops responding (reveal again then).

| ID | Inputs, same on both | Expected output | `pair_drive` steps |
| --- | --- | --- | --- |
| C1 Reply all zero | `synS 5`, `synU 1`, Talk, `enter` through 8607, query 8609, move to the cheer row (`menu-goto` on Kuluu; `down` count on the reference), `enter` | `Ohhhhhh best cheering here! ...`, `Let me show good thing to you!`, update sent, reply p0 to p6 all zero, then the rank query `Select your cheering pleasure.` (No changes., Rank 1-7 monsters., No more cheering.). w27 saw this at synU 0 with no reply; record whether the reply changes the text, the rows or the cursor | `capture` at the cheer line, the wait and the rank query; reference `xi.packets.last(true,0x5b)` and `last(false,0x5c)`; `compare --path menu=menu_stack.top.title --path cursor.label`; golden `mog-chach-cheer-rank-synU1` |
| C2 Reply p1 1 (cheer key item) | `synU 2`, repeat C1 | The cheer line may move to the key-item form (8616 `Today's happy cheer is ...`). Record the line and any extra rows | as C1; golden `mog-chach-cheer-rank-synU2` |
| C3 Reply p2 1 (stored state) | `synU 3`, repeat C1 | Record the rank query rows and any new line | as C1; golden `mog-chach-cheer-rank-synU3` |
| C4 Rank 1-7 monsters. | in C1, C2 and C3 at the rank query: `down`, `enter` (row 2) | Next lines from messages 8618 to 8628: cheer key-item list, cost, replace, insufficient stars, or none. Record exactly what opens, per reply | `capture` per page; `compare` per page; read text from screenshots on Kuluu |
| C5 No more cheering. (stop) | rank query, `down`, `down`, `enter` (row 3) | Stop line or confirmation query; record the text, the end and the reference `0x5b` end parameter | `capture`; `compare` |
| C6 Free reply probes | `!exec player:setLocalVar('synU',99)` with `!exec player:setLocalVar('synU<k>',50)` for one slot k in 0, 3, 4, 5, 6 (one at a time, others 0), repeat C1 and C4 | Looks for a replace, cost or insufficient line. At most 5 probes, stop after 2 with no change in either client and record `unpaired (not producible)`: the star balance and cost slot is not named in the registry | `capture`; `compare`; record the reference `0x5c` payload per probe |

If the Kuluu client does not send the update or does not resume after the reply (wait over 10 s at status 4), record the elapsed time, press `escape` once, and note it as a difference candidate; the scorer assigns the reason class.

## 6. Cleanup and evidence

1. Reset selectors on both characters (one at a time, 3 s apart): `!exec player:setLocalVar('synS',0)`, `synT`, `synU`, `synHide`. Remove added items: `!delitem 17396` and `!delitem 4306` as needed. Hand-check chars-before with sql.
2. Both clients `/shutdown` (SIGTERM an owned pid only after 45 s, record it; never `pkill -f`). Confirm both sessions are gone.
3. `python3 scripts/synthetic_provider.py local N lock release`. Paste the checksum line.
4. `python3 scripts/lease.py release --all`; `BEADS_ACTOR=$BEADS_ACTOR python3 scripts/host_capacity.py release --actor $BEADS_ACTOR`.
5. Evidence file `docs/lock-bundle-survey-131d-r21-paired-observations-<date>-<actor>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair), per scenario ID the inputs sent, the lines read (source: `chat_log` or screenshot), frame paths, packets, sql deltas, verdict (matched, different, unpaired) and cause for each non-run step.
   Comment the path on `kuluu-next-f6s0.24.8`, `kuluu-next-f6s0.27.9` and `kuluu-next-43ya`.

Hold length: about 100 minutes (net 20, flotsam 30, Chacharoon 40, setup and cleanup 10). Request `--ttl 3h`.

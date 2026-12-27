# Packet injects in one local-server hold: master levels, Alter Ego Points, Ballista Petra, PC 0x038 sounds, two-fragment login notice

Author: survey-b64a-w6, 2026-12-26. File-only preparation. No client, server or lease was used.
Beads: `kuluu-next-f6s0.78`, `.27.70.8`, `.27.2.15`, `.66.27`, `.32.3`.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Label all evidence `synthetic provider (not LSB-produced behaviour)`.
Every "expect" line is a prediction from static data. It is not an observation.
Setup, leases, creds, launch, targeting and cleanup follow section 3 and section 6 of
[npc-event-overlays-survey-b64a-w3-20261226.md](npc-event-overlays-survey-b64a-w3-20261226.md). Only the differences are below.

## 1. Already answered by a scorecard row (do not re-run)

| Branch | Row |
| --- | --- |
| `.27.2.15` typed `/sprint` and `/scout` with PetraCount 0 and 3 | instances: "send c2s 0x01A actions 0x16 and 0x17 regardless of Petra count" and the `/sprint` allegiance 0 refusal. |
| `.27.70.8` human character outside the Mog House | status: "Alter Ego Points outside the Mog House and the c2s 0x0C1 spend request". |
| `.78` Master Levels window and panel with no per-job data | status: the "Status > Master Levels with 0x061 ..." rows. |
| `.32.3` one-fragment login notice | session: "Login-time 0x04D server message (one fragment) printed once after login". |
| `.66.27` lc00 sound on a PC | Kuluu paired with a stored reference value (`docs/s2c-038-lc00-kuluu-check-implement-b978-w39-20261223.json`). Use lc00 as the positive control only. |

## 2. Not producible in this hold

- Enter on a category before any s2c 0x08E, paired (`.27.70.8`). LSB `73e01519` sends 0x08E on every zone-in
  (`src/map/packets/c2s/0x00c_gameok.cpp`), and `!inject` cannot withhold it.
  The reference half is producible by instrumentation (A3 below).
  Kuluu has no way to drop its received table. A paired run needs a derived image (shim) that omits that push.
  It is not `retail-only`: no unknown input is involved. Kuluu's behaviour is pinned by
  `alter_ego_points/tests.rs` (no table: no question; dim columns).

Every other branch is ready. No branch needs content that is unknown to us. Two meanings are unknown and are probed:
`job_mastery_flags` of 0x01B, and the list that draws the Petra column.

## 3. Hold and staging (only a server start can validate these)

1. `python3 scripts/synthetic_provider.py local any lock acquire --why inject --settings login-servmes-0x04d-two-fragments --note kuluu-next-f6s0.78`.
   The settings overlay only sets the login notice, so the other sections can share the hold. No second server start is needed.
   It was never run. If the map service does not start, release, acquire without `--settings`, and move section L to its own start at the end.
   Check: `docker exec <local map container> printenv XI_MAIN_SERVER_MESSAGE` prints the 334-character text.
2. Use `local N ...` for `creds`, `sql`, `render` and `shim`. A bare `render` goes to the shared host.
3. Sound branch only: the reference needs a clone patched with `scripts/reference-patches/silent-sound-diagnostics.patch`
   (see that directory's README). The laptop has none now. Launch it with `FFXI_SOUND_LOG=1 ... --reference-root <clone> --silent-audio --timing`.
   Launch Kuluu with `--sound` and `RUST_LOG=info,audio=info`, master volume 0 in a private HOME (method of the w410 sound survey).
   If the clone is not ready, run section S in a later hold. Do not score sound from an unpatched reference.
4. Before the first login, both characters offline:
   `python3 scripts/synthetic_provider.py local N sql "UPDATE chars SET pos_zone=230, moghouse=charid WHERE charname IN ('Surveythrr','Surveythrn');"`
   This is the recorded Mog House staging of `docs/survey-131d-w109-lock-trials-20261205.json`. Unchecked on this image.
5. Reference packet tap: `python3 scripts/reference_packet_tap.py --port <ref> install --direction c2s --ids 0x0C1,0x0C2,0x01A --payload`.
   Kuluu env: `KULUU_TRACE_OUT_IDS=0x0C1,0x0C2,0x01A` (hex).

Run order: L, A, M, S, B. Only B leaves zone 230.

## L. Login notice in two fragments (`.32.3`)

Script `L-login`, immediately after both first zone-ins. Read the Kuluu `chat_log` and the reference chat log.

| Compare | Expect (prediction) |
| --- | --- |
| Joined text | One purple message with the whole `XI_MAIN_SERVER_MESSAGE`, ending "the word FINISHED." Source: registry fixture layout (LSB `0x04d_fragments_servmes`), Kuluu `server_message.rs`. |
| Line breaks | The text holds no newline. Only window wrapping; record wrap positions. |
| Print count | Once. A second print, or a print of the first 236 bytes alone, is a difference. |
| Order | Area line, "<<< Welcome to ... >>>", then the notice, as in the one-fragment row. |

## A. Alter Ego Points (`.27.70.8`)

Run note (survey-b64a-w8, 2026-12-26): the reference sends c2s 0x061 when Status opens, and LSB's answer restores the main job.
Inject a job-byte 0x061 after Status is open, then open the window under test. Read `[0x104867f0]` to confirm it.

Staging from each client, 2 s apart: `!addkeyitem 3361`, `!addkeyitem 3375`, `!changejob WAR 99`.
If `!changejob` moves a character out of the Mog House, redo step 3.4 with the clients stopped.
Then run `A-alter-ego` (injects `trust-ascension-points-0x08e`: Points 50, Max HP 3 of 60, cost 4).
Open Status (last row of page 1) > Trust Ascension > Alter Ego Points (row 1) > the first group.

| Step | Stage | Inputs | Compare | Expect (prediction, `docs/trust-ascension-spend-research-20261202.md`) |
| --- | --- | --- | --- | --- |
| A1 control | Human, Mog House | Enter on Max HP, then No | question, default, tap | Both ask; default No; no 0x0C1. |
| A2 monipulator, inside | Render once: `local N render master-level-locked-0x061 --set 12:u8=23 --set 13:u8=99 --name mon-0x061`; `!inject synthetic/mon-0x061.bin` on each client. Close all menus first, reopen. | Enter on Max HP | column tones, NEXT cost, question or refusal line, tap, Status row dim state | Reference: rows dim with no NEXT; Enter refuses and asks nothing (S1: edit flag needs Mog House and not 0x10097d50; main job 23 makes it true). Kuluu: asks the question, because `alter_ego_points.rs` tests only the Mog House. Suspected difference. |
| A2b | Same | Trust Ascension > a type row (equipment editor) | editable or not | Both refuse editing: Kuluu tests both in `trust_ascension/mod.rs`. |
| A2c monipulator, outside | Leave the Mog House (exit door, or `!zone 231` then `!zone 230`), inject `mon-0x061` again | Enter on Max HP | same | Both refuse (message 178 "cannot be used outside of your Mog House"). |

Check that the predicate took: the Status page dims Master Levels, Combat Skills and Magic Skills for a monipulator.
If the reference does not, the 0x061 job byte did not reach the predicate. Then use `!monstrosity` (outside only; it reloads the zone) and note
that the inside case then needs the 0x00A word, which `!inject` cannot set. Restore: zone once; the server resends 0x061.

A3, reference only, before any 0x08E. Right after a fresh zone-in, with no inject, in the control-port `lua` call:

```lua
local a = xi.memory.read_uint32(0x104e0f48) + 0x40e65
local v = xi.memory.read_uint8(a)
xi.memory.write_uint8(a, v - (math.floor(v / 16) % 2) * 16)
```

Address and bit 0x10 come from `docs/trust-ascension-research-20261202.md` F5. The binding names are read from `lua_xi.c`; unchecked live.
Open the list and press Enter on a category, inside the Mog House. Expect: the client sends c2s 0x0C2 (this proves the flag is clear; LSB does not answer),
all columns are dim with no cost, and Enter does nothing. Record it as reference-only instrumentation. Run A3 before A1, or after a zone change.

## M. Master Levels rows (`.78`)

1. Staging, each client: `!changejob MNK 99`, `!changejob WHM 99`, `!changejob BLM 99`, `!changejob RUN 99`, `!changejob WAR 99`. Then zone once.
2. Capture the reference 0x01B after the zone-in: control-port `lua` `xi.packets.last(false,0x1B)`. Keep the hex.
3. Render two files from that base (the packet holds no character id, so both clients use them):
   `local N render master-levels-0x01b-probe --base <hex> --set 104:u32=0 --name ml-flags0`
   `local N render master-levels-0x01b-probe --base <hex> --set 104:u32=0x0040001e --name ml-flags1`
   Probe levels: WAR 10, MNK 20, WHM 0, BLM 50, RUN 1. Flags bits 1, 2, 3, 4, 22 are a guess at a per-job bit; the meaning is unknown.
4. Run `M-master-levels` (M0 control). Then, with the window closed, per variant:
   `!inject synthetic/master-level-unlocked-0x061.bin`, `!inject synthetic/ml-flags0.bin`, open Status > Master Levels, capture, close; repeat with `ml-flags1`.
   Inject 0x061 before each variant: a server 0x061 can relock the row.
5. Also inject `ml-flags1` with the window open. Record whether it redraws.

| Compare | Expect (prediction) |
| --- | --- |
| M0 window | Title bar over an empty body in both (matched row). |
| Rows | Reference: a row per job with a nonzero level (WAR, MNK, BLM, RUN), maybe also WHM at 0. Record job names, order, column count, colours and the number format. Kuluu: stays empty (`status_panel.rs` draws no rows and does not decode 0x01B levels). Source for "rows exist": only the LSB field name `job_mastery_levels`. |
| flags0 against flags1 | Unknown. Record any change in rows or colour. |

Restore: zone once.

## S. lc00, lc01, lc02 sounds on a PC (`.66.27`)

1. Stand both characters 3 yalms apart in zone 230, camera on both. Read both ids and indexes from the Kuluu `state` or reference `lua`.
2. Render with the reference character as caster and target (`<id>`, `<idx>`), three files:
   `local N render sched-0x038-routine --set 4:u32=<id> --set 8:u32=<id> --set 12:u32=808477548 --set 16:u16=<idx> --set 18:u16=<idx> --name s-lc00`
   and the same with `825254764 --name s-lc01` and `842031980 --name s-lc02`.
3. Run `S-sound`. Both clients inject the same file, so one client hears its own PC and the other hears another PC.
4. Render again with the Kuluu character's id and index, under the same names, and run `S-sound` again.

Compare per injection: `se` ids and offsets from the reference `[sound] open` lines and Kuluu `sfx requested se_id` lines. Also record the clips on screen.
Expect (prediction): lc00 requests se 21005 about 1.2 to 1.65 s after the send in both (stored value).
lc01 and lc02: the face DAT generators `sefl` and `sehp` name Sep ids that only the global effect directory holds.
The reference probably plays them (low confidence); Kuluu is silent (`docs/s2c-038-lc00-kuluu-check-implement-b978-w39-20261223.json`).
The face model selects the DAT: record each character's race and face. Ignore footsteps and ambient `se2109`.

## B. Ballista Petra (`.27.2.15`)

1. `!pos -594 -7.76 -442 104`, then `!changejob WAR 99` if needed. Do not zone between B3 and B0; allegiance resets.
2. Before the first inject, form a party of the two characters. Run `B-ballista-petra3`, do the walk below, then `B-ballista-petra0` and the same walk.
3. Walk, capturing each screen in both clients:
   - Commands menu with no target, every page (`+` and `-`). Look for Sprint and Scout entries.
   - Target self, Enter: the action menu and its Abilities submenu.
   - On each Sprint or Scout entry found: cursor on it (row tone, help line 598 or 597), then Enter once. Record the line and the `0x01A` tap.
   - Lists for the Petra column: the party window (own row and member row), target window, `/sea all` results, `/blist`, and any list the menus above open.
4. Control: `!setallegiance 0` with petra3 once; repeat the Commands walk. Restore `!setallegiance 1`.

| Compare | Expect (prediction, `docs/ballista-brenner-match-research-20261202.md` 2.3, 2.4, 8) |
| --- | --- |
| Sprint entry, PetraCount 3 | Reference refuses or dims it (gate 0x1012c5ea returns code 0x17; zone text 7389 "You can no longer use Sprint"). The typed command still sends (matched row), so the gate is likely on the menu path only. |
| Sprint entry, PetraCount 0 | Usable. |
| Scout entry | Usable in both counts. |
| Kuluu | No Sprint or Scout menu entry found in source. If the reference shows one, this is a difference. |
| Petra column | The widget object (`0x10663ab8`) is created at start-up beside other session windows, so a HUD list is the first candidate. If no screen shows icon and count, record that; do not score the column. |

## 4. After the hold

Remove the packet tap before the reference stops. `local N lock release` drops the database, so no row restore is needed.

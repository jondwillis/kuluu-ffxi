# Event VM opcodes: runsheet for the five unscored gaps (kuluu-next-f6s0.67)

Author: survey-67d9-w45, 2026-12-06. File-only preparation. No client, server or lease was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Earlier pair: [p105 observations](event-vm-opcodes-paired-survey-67d9-p105-20261206.json). It scored items 0x93, map 0xA8 and event 104. These five stayed open.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`. Kuluu: baseline menu profile, 30 FPS cap.
Event ids come from a linear opcode sweep of the local event DATs, so each id is a hypothesis until a pair shows its effect.
Fixtures are `gm-command` entries in the [registry](../scripts/synthetic-provider/registry.json). None needs a Lua overlay or a packet.

## 0. Common method

| Item | Value |
| --- | --- |
| Gate | `python3 scripts/host_capacity.py reserve --actor <actor> --pair`. Exit 75 means queue. Then `python3 scripts/hub_push.py --sync` |
| Lease | `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.67`. Acquire alone and stop on `held by` |
| Clients | `scripts/run-reference.py` and `scripts/run-client.py --menu-profile baseline`, one pair of leased characters. Stop at the first setup failure |
| Driver | `python3 scripts/pair_drive.py --ref-port P --agent SOCK --key-drive PORT`; scratch under `build/<actor>/` |
| GM lines | 2 s apart, under 120 bytes, sent with `pair_drive.py chat "LINE"` |
| Zone hop | `chat "!zone Z"`, `wait "zone.id==Z" --side ref --timeout 60`, then sleep 12 s. The reference shows a Downloading banner before an event can start |
| Capture | `capture --name N --out DIR` at +1, +3 and +6 s after the event line, plus `state --path menu` and `state --path chat` |
| Fresh start | One event per login for zone 243. Before the event line, check that no cutscene, menu or Nuria is on screen in both clients |
| Release | Stop clients by own PID, `local N lock release`, release the capacity reservation |

Result record: `docs/event-vm-opcodes-remaining-paired-<date>.json`, one entry per section below, with frame hashes and the identity block of the p105 file.
Never write a result as matched from one run. Every different row needs a reason class and a Bead.

## 1. Wind override 0x97 and weather 0xAE sub 0

Gap: "world-render: Event wind override (event opcode 0x97) and event weather change (0xAE sub 0) apply during the event and restore after it".
Fixture: `event-vm-wind-ev857-z237`. Zone 237 (Metalworks), zone master event 857, the Cid welcome-back scene both clients already play.
Readout Bead `kuluu-next-f6s0.67.6` is built (reference scene wind pair; Kuluu not modelled). Gap `needs` names it.

Readout: `python3 scripts/reference_readback.py --port PORT --wind` or pair_drive scene path `env.wind.a`, `env.wind.b`, `env.wind.saved.active`.
Reading (November image, static; the live read is still to do): the `0x97` handler saves the pair once, writes two operands to the environment words at +0x138 and +0x13C, and a restore helper writes the saved pair back at event end.
`saved.active` is 1 during the event. The values are raw u32 words (`a_f` and `b_f` give the f32 view; the unit is not established). Kuluu reads `not_modelled` in every field.

Reference rule from the handler reading: the first `0x97` saves the zone wind pair for restore, then stores two operand values as the new pair.
The restore comes at event end. A wind change draws nothing the frames can show, so the readout decides the row.

Steps once the readout exists:
1. Hop to zone 237 on both sides (section 0). Read the wind pair at rest.
2. `!cs 857`. Read the pair at +2 s, +6 s and at the last line of the scene.
3. After the scene ends, read the pair at +10 s. It must equal the rest value.
4. Capture frames at +1, +3 and +6 s for the scene timing; p105 saw the reference start about 8 s after Kuluu.
5. Weather half: the `0xAE` sub 0 effect is visible as fog. Look for a fog change in the event frames. If none shows, find an event whose sweep hit is `0xAE` with a weather operand and repeat; the `0x77` precedent is Beaucedine event 151 in [effects-cutscene-paired-observations](effects-cutscene-paired-observations-20261202.json).

Expected: reference pair differs during the event and returns after it. Kuluu reads `not_modelled`, which scores different and needs-fix with a new defect Bead.
Open check: event 857 may use `0x97` with the rest values. Then read the pair in another zone event from the sweep (`ROM/20/49.DAT`, `ROM/20/41.DAT`).

## 2. Actor render flags 0x33 (and 0x2F to 0xC0 set)

Gap: "npc: Event actor render flags, blink, speech-frame stop and event-model swap (event opcodes 0x2F to 0xC0 set) change the actor as in the reference".
Fixture: `event-vm-renderflag-ev60-z143`. Zone 143, zone master event 60 (`0x33`, operand byte decides set or clear).
Readout Bead `kuluu-next-f6s0.67.7` is built (reference actor flag word; Kuluu not modelled). Gap `needs` names it.

Readout: `python3 scripts/reference_readback.py --port PORT --actor-flags --index N` or pair_drive path `actors[index=N].flags` and `actors[index=N].event_bit`.
It lists loaded actor slots only. Kuluu rows come from its entity list, indexed by the low 12 bits of the entity id, with flags `not_modelled`.
Reading (November image, static): `0x33` takes the actor index from the event object, maps it through the actor table, and copies operand bit 0 into bit 0x200000 of the record word at +0x120. The effect of that bit is not yet named. Live toggling is still to do.

p105 saw no visible change in 6 s on either side, and Kuluu ended the event at once. So frames cannot decide the row.
Handler reading: `0x33` sets or clears one bit (0x200000) in the flag word of the event actor. The Bead names what the bit shows.

Steps once the readout exists:
1. Hop to zone 143. Read the flag word of the actor index that the event addresses.
2. `!cs 60`. Read the word at +0.5 s, +2 s and after the event.
3. Capture frames at +1, +3 and +6 s as in p105.
4. If the Bead finds a sibling opcode with a visible effect (hidden actor, model swap, blink), run that event as a second leg and capture it in both clients.

Expected: the reference word changes and may restore. Kuluu reads `not_modelled`. A visible leg scores presentation; the flag leg scores the state.

## 3. Motion queue clear 0xD3

Gap: "npc: Event actor motion and orientation setters (event opcodes 0x91, 0xD3, 0xD8 and 0xAE subs 1 to 10) take effect on the actor".
Fixture: `event-vm-motion-ev10098-z243`. Zone 243, NPC block event 10098 (`0xD3`). No readout is missing; the p105 failure was the start state.

Why p105 was inconclusive: event 104 in the same zone waits without ending (Nuria stands at the stairs). The reference stayed in that scene and showed it again when `!cs 10098` followed, with two player models overlapping.
`!cs` sends a bare event id. It reads no progress variable, so no server variable resets the event. The reset is a clean client event state.

Steps:
1. Fresh login of both clients. Do not send `!cs 104` in this session; run section 3 before anything else in zone 243.
2. Hop to zone 243 and sleep 12 s. Capture a frame on each side and read `state --path menu`. Continue only if no cutscene, menu or Nuria shows.
3. `!cs 10098`. Capture at +1, +3, +6 and +12 s. Record the first line of text and the end state (Enter if a prompt shows).
4. If the reference shows the Nuria scene again, the start was not clean. Log out, relaunch the reference, and repeat once. Two failures: record the case and stop.
5. Alternate when zone 243 stays unclean: the sweep lists `0xD3` in event 15005 of `ROM/20/39.DAT` (zone 102). Run it only after a fresh login and name the event id in the record.

Expected: Kuluu plays an airship scene with the line "The airship Endymion is all fueled up and going through a final flight check." (p105). Score by comparing the reference scene start, line, camera and end state. The opcode itself is not isolated by a frame.

## 4. Sound concurrency raise 0xD9

Gap: "audio: Event sound-effect concurrency raise (event opcode 0xD9) lets up to 20 sound effects play at once".
Fixture: `event-vm-sfxlimit-ev974-z230`. Zone 230, NPC block event 974 (actor 17719764). Alternates: zone 235 event 560, zone 238 event 1033.
Blocked on the readout Bead `kuluu-next-f6s0.67.8` (peak concurrent sound count; reference flag). Gap `needs` names it.

Launch (audio): reference on the instrumented root with `FFXI_SOUND_LOG=1 python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-audio --silent-audio ...`; wait for `verified silent audio sink startup`.
Kuluu with `--sound`, private `audio.json` master volume 0, `RUST_LOG=info,audio=info`. Normalise both logs with `scripts/audio-event-log.py`. Method precedent: [se-mixer observations](se-mixer-reference-observations-20261201.md).

Steps once the readout exists:
1. Hop to zone 230. Record 10 s of idle logs as the baseline.
2. `!cs 974`. Record until the event ends. Keep the line timestamp for `--since-ms` and `--until-ms`.
3. Run the peak summary on each log over the event window. Read the reference flag before, during and after.
4. Repeat on an alternate event if the peak stays low (the event may not play enough effects).

Expected: the reference flag is set by the event; its peak can reach 20. Kuluu has no voice cap, so its peak is the unlimited value. A peak that stays below the default cap proves nothing; say so in the record.

## 5. Mog House menu 0x85

Gap: "mog-house: Event opens the Mog House menu (event opcode 0x85), or the layout menu in one state".
Fixture: `event-vm-moghouse-menu-z230-1`. No readout is missing. The menu rows were paired before (row "Mog House menu: rows and help text", matched), so this trial adds the event-owned path and the second state.

Staging, per [GM notes](trial-server-gm-notes.md) and the [Trust dismissal runsheet](trust-mog-house-dismissal-runsheet-survey-a0a0-w50-20261204.md) step 2:
1. With both clients offline, save the character rows, then `local N sql`: set `chars.moghouse` to the character's own id, `pos_zone` 230, position 0 0 0. Restore with UPDATE at the end, never DELETE.
2. Log in. Both characters stand in their own Mog House in zone 230.
3. Talk to the Moogle (id 17719437, index 141 in the [first-talk record](event-mog-house-first-talk-observations.json)). Reference: control `action` with the id. Kuluu: Tab to the Moogle, then Enter.
   Event 30023 plays on the first talk of a new character. Use a character that has seen it, or clear it with the first-talk record's steps, so the talk opens the menu.
4. Capture the menu, the rows with their order, the help text, and `state --path menu` on both sides.
5. Second state ("in one state" uses the layout menu): repeat the talk after each of these, one at a time, and record whether the menu differs: (a) an Open Mog house, (b) the layout mode entered from the menu, (c) a visitor's Moogle. The reference condition is not identified; any difference found names the state.

Expected: both clients open the same menu with the same rows. A differing row in a state is a finding. The unpaired states stay in the gap `state` until a pair shows them.

## 6. Gap handling after the trials

| Gap | Pair result | Action |
| --- | --- | --- |
| Wind | reference changes, Kuluu not modelled | score different needs-fix, file a Kuluu defect Bead, keep the weather half in the state |
| Render flags | reference word changes | same as wind |
| Motion | clean start paired | score the scene; name the opcode only if a frame isolates it |
| Audio | reference raises the cap | score different if Kuluu has no cap, with a Kuluu defect Bead |
| Mog House | same rows | score matched for the event path; keep unfound states in the parent state |

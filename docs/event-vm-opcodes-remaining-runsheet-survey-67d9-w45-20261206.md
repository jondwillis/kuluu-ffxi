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
Fixture: `event-vm-wind-ev857-z237`. Zone 237 (Metalworks), zone master event 857. A sweep by implement-cc5-w41 found no `0x97` in event 857, so repoint the fixture (witnesses below).
Readout Bead `kuluu-next-f6s0.67.6` is built for wind and weather (reference values; Kuluu `not_modelled` or `not_exposed`). Gap `needs` names it.

Readout: `python3 scripts/reference_readback.py --port PORT --wind` and `--weather`, or pair_drive scene paths:
- Wind: `env.wind.a`, `env.wind.b`, `env.wind.saved.active`.
- Weather: `env.weather.tag`, `env.weather.weather`, `env.weather.weight`, `env.weather.objects`, `env.weather.server.weather`, `env.weather.server.tag`, `env.weather.server.pending`.

Reading (November image, static; the live read is still to do):
- `0x97` saves the pair once, writes two operands to the environment words at +0x138 and +0x13C, and a restore helper writes the saved pair back at event end. `saved.active` is 1 during the event. The values are raw u32 words (`a_f` and `b_f` give the f32 view; the unit is not established).
- `0xAE` sub 0 calls the environment set-weather directly with a weather operand and an offset operand. It does not change the server weather globals that packet 0x057 sets.
- The environment keeps a weather object list, newest first. `env.weather.tag` is the newest tag; `server.tag` is the tag of the last applied 0x057 weather. After an event change they can differ.
- Weather has no restore at event end. Only `0x78` (instant set back to `server.weather`), a new 0x057 or a zone change replaces it.
- Kuluu applies 0x057 weather but no key-drive query exposes it, so the server fields read `not_exposed`. Every other Kuluu field reads `not_modelled`.

Witnesses from the opcode sweep (hypotheses until a pair shows the effect):

| Opcode | Zone | Event | Note |
| --- | --- | --- | --- |
| `0x97` | 231 | 9 | First choice |
| `0x97` | 245 | 9, 10 | Alternates |
| `0x97` | 233 | 44 | Alternate |
| `0xAE` sub 0 | 17 | 32001 | Weather operand 16 |
| `0xAE` sub 0 | 210 | 191 | Alternate |

Steps:
1. Hop to the witness zone on both sides (section 0). Read `--wind` and `--weather` at rest.
2. `!cs EVENT`. Read both at +2 s, +6 s and at the last line of the scene.
3. After the scene ends, read both at +10 s. The wind pair must equal the rest value. Record whether the weather tag stays on the event value.
4. Capture frames at +1, +3 and +6 s for the scene timing; p105 saw the reference start about 8 s after Kuluu.
5. Repeat once. Then check that a wrong pin fails closed (edit a signature word in a scratch copy of the pin).

Expected: the reference wind pair differs during the event and returns after it. The reference weather tag moves to the event weather and the server tag stays. Kuluu reads `not_modelled`, which scores different and needs-fix with a new defect Bead.

Live result (implement-cc5-p39, 2026-12-07, evidence [readback pair](event-vm-opcodes-readback-paired-implement-cc5-p39-20261207.json)):
- Zone 231 `!cs 9`, three reference runs, one paired. Rest `a=4 b=10`, `saved.active` false. The pair stays at rest for about 5 s after the line (the scene must reach the opcode). From 5 to 6 s it reads `a=0 b=1`, `saved.active` true, saved pair `4,10`. It holds while the scene waits at its dialog. When the dialog ends it returns to `a=4 b=10` and `saved.active` false at once. It is unchanged 10 s later. Same result every run.
- The weather leg did not isolate. Event 9 does not touch the weather list. Zone 231 server weather moved from suny to clod during run 1 on its own (`server.pending` true, then applied, offset 10), so `tag` and `server.tag` moved together.
- Zone 17 event 32001 (40 s of reads, then Enter taps) and zone 210 event 191 (26 s) show no change: tag suny, one object, server fields unchanged. Either the event does not reach `0xAE` sub 0 from this start state, or its weather operand equals the current weather. The weather half stays unpaired.
- Kuluu: every wind and weather field reads `not_modelled`, and the server weather fields read `not_exposed`. Wind scores different, needs-fix (`kuluu-next-f6s0.67.12`).
- Reference `!cs 9` waits at a dialog; the Kuluu scene needed Enter too. Press Enter on both sides before the 10 s read.

## 2. Actor render flags 0x33 (and 0x2F to 0xC0 set)

Gap: "npc: Event actor render flags, blink, speech-frame stop and event-model swap (event opcodes 0x2F to 0xC0 set) change the actor as in the reference".
Fixture: `event-vm-renderflag-ev60-z143`. Zone 143, zone master event 60. Its `0x33` has operand 0, so it clears the bit. Zone 102 event 205 runs `0x33` with operand 1 and sets it.
Readout Bead `kuluu-next-f6s0.67.7` is built (reference actor flag words; Kuluu not modelled). Gap `needs` names it.

Readout: `python3 scripts/reference_readback.py --port PORT --actor-flags --index N` or pair_drive paths `actors[index=N].flags`, `actors[index=N].event_bit`, `actors[index=N].floor_snap_hold` and `actors[index=N].words.0x120` to `words.0x12c`.
It lists loaded actor slots only. Kuluu rows come from its entity list, indexed by the low 12 bits of the entity id, with every flag field `not_modelled`.

Reading (November image, static; the effect is inferred, not yet confirmed live):
- `0x33` takes the actor index from the event object, maps it through the actor table, and copies operand bit 0 into bit 0x200000 of the record word at +0x120.
- Bit 0x200000 has no reader of its own. A predicate reads the union of +0x120 bits 0x200000 and 0x100000 and +0x128 bit 0x4000. The readout calls it `floor_snap_hold`.
- While the union holds, the event placement opcodes `0x1F`, `0x31`, `0x36`, `0x37` and `0xBA` keep the height they set. Otherwise they snap the actor to the collision floor.
- The union is also copied into one bit of an outgoing 0x20-byte packet.
- So 0x33 lets an event place an actor off the floor, for example on a ledge or in the air. The frames show it only when a later placement opcode moves that actor.

Sibling opcodes (one bit each; "target" is an actor that an operand names):

| Opcode | Actor | Word, bit | Static reader effect |
| --- | --- | --- | --- |
| `0x2F` | target | +0x120, 0x80000 | Read in one render path, gated by a global flag |
| `0x61` | event actor | +0x128, 0x1 | One reader; effect not named |
| `0x74` | event actor | +0x124, bit 31 | Two readers; no event in the sweep uses it |
| `0x7C` | target with +0x120 bit 0x200 | +0x128, 0x20000 | Gates a countdown timer on the record |
| `0x84` | event actor | +0x12C, 0x1 (set only) | One-shot: a frame update acts once, then clears it |
| `0x86` | target with +0x120 bit 0x200 | +0x12C, 0x8 | Read in one render path, gated by the same global flag as `0x2F` |
| `0x92` | target | +0x12C, 0x10000 | One reader; effect not named |
| `0x94` | target | +0x12C, 0x20000 | Two readers; effect not named |
| `0xA4` | event actor | +0x12C, 0x4000000 | Forces an entity multiplier to 1.0 |
| `0xA5` | event actor | +0x12C, 0x800 | No reader found |
| `0xC0` | event actor | +0x12C, 0x1000 | Passed to a model method each frame |

Witnesses from the opcode sweep: `0x33` set zone 102 event 205; `0x33` clear zone 143 event 60.
Zone 87 event 164 runs `0x92`, `0x94`, `0x7B`, `0x81` and `0x7C` on actor index 465.
Others: `0x2F` zone 273 event 7, `0x84` zone 233 event 0, `0x86` zone 252 event 189, `0x61` zone 26 event 544, `0xA4` zone 87 event 19, `0xA5` zone 245 event 10050, `0xC0` zone 165 event 32000.

Steps:
1. Hop to zone 102. Read the flag words of the actor index that event 205 addresses.
2. `!cs 205`. Read the words at +0.5 s, +2 s and after the event. Record `event_bit` and `floor_snap_hold`.
3. Capture frames at +1, +3 and +6 s. Look for the actor standing off the floor.
4. Repeat with zone 143 event 60 for the clear.
5. Run zone 87 event 164 for the sibling bits, and read `words.0x128` and `words.0x12c`.
6. To confirm the floor effect, toggle bit 0x200000 live with a write-capable probe while a placement opcode runs. That needs a separate probe; the readout is read-only.

Expected: the reference word changes and may restore. Kuluu reads `not_modelled`. A visible leg scores presentation; the flag leg scores the state.

Live result (implement-cc5-p39, 2026-12-07, same evidence file):
- Zone 102 `!cs 205`: the event loads actor index 644. At load its `+0x120` word is `0x40d74380` (bit `0x100000` set, `0x200000` clear, `floor_snap_hold` true). Then `0x40774380` (`event_bit` true, `0x100000` still set), then `0x40744380`. In the paired run it reads `0x40774380` at +2 s and `0x40744380` from +6 s, unchanged 10 s after the scene. So op `0x33` sets bit `0x200000` and the event never clears it. `floor_snap_hold` was already true through `0x100000`, so no floor effect shows on this actor. The second reference run began with the actors already loaded, so it shows no change; hop zones between runs.
- At +6 s every other loaded NPC gains bit `0x800000` in `+0x120` and loses bits in `+0x124` (for example `0x40400200/0x800` to `0x40c00000/0x0`). That is cutscene-wide state, not `0x33`.
- Zone 143 `!cs 60`: two runs. Event actors 6, 8 and 17 appear. No slot shows `event_bit` true at any time. The clear leaves the bit clear. The actor that `0x33` addresses was not identified.
- Zone 87 `!cs 164`: actor 465 loads about 2 s after the line (`+0x120` = `0x40400381`). Its `+0x12C` word gains `0x10000` (op `0x92`) and `0x20000` (op `0x94`) between +2 s and +6 s. `+0x12C` bit `0x200000` differs between runs, so it is not event-owned. The scene waits at a dialog.
- The reference frames show no visible actor change for any of these bits. The floor effect is still static only.
- Kuluu: every flag field reads `not_modelled`. Score different, needs-fix for the flag word. A Kuluu defect Bead for the flag state is filed with this pair.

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

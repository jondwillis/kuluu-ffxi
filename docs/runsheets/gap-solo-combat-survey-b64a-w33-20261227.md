# Open solo-combat census gaps

Author: survey-b64a-w33, 2026-12-27. Desk work. No client, server, lease or slot was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `build/lsb-server` HEAD `73e01519`. Every "Expect" line is a prediction, except where it says "recorded".
"Unchecked" marks a fact that only a live step can confirm.

## Contents

- [Before dispatch](#before-dispatch)
- [Settled by stored evidence](#settled-by-stored-evidence)
- [Login A: shared server, zone:100 lease](#login-a-shared-server-zone100-lease)
- [Login B: shared server, no lease](#login-b-shared-server-no-lease)
- [Login C: shared server, zone:146 lease](#login-c-shared-server-zone146-lease)
- [Login D: local server](#login-d-local-server)
- [Mac mini only](#mac-mini-only)
- [Kuluu re-checks in the same logins](#kuluu-re-checks-in-the-same-logins)

## Before dispatch

- Merge state: `implement-084c-stage39` and `-stage40` were unmerged on 2026-12-27. Build Kuluu from `main` after the merge.
  They hold the flinch, knockback-clip and flinch-strength rows and fixes that this sheet cites.
- Claim the owner Bead of each gap, lease the pair, and snapshot every row that you stage.
- Script start: `scripts/pair_drive.py preflight`. Keep GM lines at 115 bytes or less, 2 s apart.
- Time results need a quiet host and `--timing` on both launchers. Marked **quiet** below. Distances and states do not.
- "Recorded value" goldens: record from the reference side with `pair_drive.py golden <name> --path ...`.
  Clip, colour and frame results have no `pair_drive` path. File the trace or frames under `artifacts/<actor>/<name>/`.

| Login | Server | Gaps | Client minutes (estimate) |
| --- | --- | --- | --- |
| A | shared, `zone:100` | 5 | 50 |
| B | shared | 3 | 30 |
| C | shared, `zone:146` | 1 | 25 |
| D | local `--why db` | 3 | 25, plus about 100 for the 52-family queue |
| M | shared, Mac mini | 2 | 25 |

## Settled by stored evidence

Do not plan a trial for these. Rows are on `implement-084c-stage40`, in `docs/parity-scorecard/combat.json`.

| Gap (combat) | Row status | Evidence |
| --- | --- | --- |
| Knockback and stand-up motion clips when knocked back from front and from behind | different, needs-fix (`kuluu-next-dwfc.7.4`) | `artifacts/implement-084c-w775/kb_rear_ref_reftr.json`, `kb_rear2_kultr.json`, `docs/knockback-self-heading-paired-observations-20261226.json` |
| Flinch overlay dfi6 on an Elvaan female body: joint rotation size | different, needs-fix, row "Flinch strength on a player by hit size" (`kuluu-next-2sv12`) | `artifacts/implement-084c-w790/flinch_480.json`, `flinch_900.json`, `artifacts/implement-084c-w775/cmp_body.jpg` |

Not in this sheet's set, also scored there: "Knockback shove of another actor" is matched
(`artifacts/implement-084c-w775/kb_front.json`). `main` still shows that gap open.

## Login A: shared server, zone:100 lease

`BEADS_ACTOR=<A> python3 scripts/lease.py acquire zone:100 --ttl 30m --note kuluu-next-f6s0.35.13`. Renew for a long run.
Stand at `!pos 147 -49.7 116 100`. Forest Hare `17186880`: `!mobhere 17186880`, then
`pair_drive.py hold-mob 17186880 X Y Z` about 4 yalms from the characters. Hold it again after any respawn.
`M` below means `local m=GetMobByID(17186880)`. Order: A1, A2, A3, A4, A5. A5 changes jobs most, so it is last.
Restore at the end: `M:setUnkillable(false) m:setHP(0)`, jobs, gear, items, position. Release the lease.

### A1. Authored-path knockback (`kuluu-next-dwfc.7.10`), **quiet** for time

- Fact, from a DAT scan of 30261102_0: mob skill 1035 `heavy_strike_ulli` (animation 736) has an authored knockback stage in `main`,
  frame 44: velocity 12, damper 0.125, timer 0, not reversed. LSB sends level 1 (`mob_skills.knockback`), range 7.
- Inputs: each character alone, 4 yalms from the hare, facing it. Start the sampler, then send
  `!exec GetMobByID(17186880):useMobAbility(1035,player)`. The skill starts up to 25 s later (w129).
  `python3 docs/runsheet-scripts/displacement_sample_survey_b64a_w33.py --ref-port <P> --key-drive <K> --seconds 40 --out kb.json`
  Send one line from each client so that each one is the victim once. Hold `numpad8` in a third run to check the lock.
- Compare: distance, seconds, direction from the hare. Golden `knockback-authored-1035` (distance, after the shove, as `player.position.*`).
- Expect: 1.58 y in about 0.53 s. The level-1 table row gives 1.41 y in 0.78 s, so the two paths differ.
  A reference result of 1.41 y means that the reference ignores this stage.
- Unchecked: that the routine reaches frame 44 when the hare has no clip for this skill. The sampler has not run live.
- Score: matched when distance and time are each within 0.9 to 1.1.

### A2. Death collapse for a kill by weapon skill (`kuluu-next-gyh8.4`), **quiet**

- Fixture: `!changejob WAR 99`, `!capallskills`, `!additem 16535` (Bronze Sword), `/equip main "Bronze Sword"`.
  `!exec M:setUnkillable(true)`, engage, `!tp 3000`. Unchecked: `/ws` appears without a zone change after `!capallskills`.
- Traces: `motion_trace.py reference --port <P> install --ids 17186880` and `kuluu start --ids 17186880`.
  Tap `reference_packet_tap.py --port <P> install --direction s2c --ids 0x028,0x00E`.
- Inputs: `!exec M:setUnkillable(false) m:setHP(1)`, then at once `/ws "Fast Blade" <t>`. If an auto-attack kills first, respawn and repeat.
- Compare: `ded0` start against the 0x00E death status, and the number of `ded0` starts.
- Expect: reference one `ded0`, held until the weapon skill routine ends. Kuluu before the spell-kill fix: two starts (recorded for spells, 3 of 3).
- Score: matched when Kuluu plays one collapse within 10 percent of the reference delay. Golden file `death-collapse-ws`.

### A3. Petrified pose after Petro Eyes (`kuluu-next-f6s0.35.13`)

- This is case 2b of `paired-groups-implement-084c-w807-20261227.md` (stage39). Run it here once.
- Inputs: both characters engaged and facing the hare (the skill is a gaze). `!exec GetMobByID(17186880):useMobAbility(648,player)`.
  Duration is 420 s. Take the skill on one character while the other watches, then swap. A resist: repeat.
  Capture 3 s of frames while petrified, then `!exec player:delStatusEffect(xi.effect.PETRIFICATION)` and 3 s more.
- Compare: status 7 in the state, then pose change between frames, own and remote; tint. Golden file `petrify-mobskill-pose`.
- Expect (one reference note, survey-8409-l, frames lost): the pose freezes with no tint. Kuluu has no status freeze.
  The GM-added status does not freeze either client (matched row). So the result depends on the action packet.
- Score: matched when both clients freeze, or both move, own and remote.

### A4. Flinch admission while casting, swinging, and on a monster from behind (`kuluu-next-dwfc.7.4`)

- Recorded already (do not repeat): idle, front and behind clips on a player; no flinch at level 0.
- Fixture: `!exec M:setUnkillable(true) m:setDamage(480)`, so that a hit gives reaction level 2 or more (w790 used 480).
  Unchecked: the damage for a level on this character's HP. Cure the character between runs.
- Traces: `motion_trace.py` on both player ids and on `17186880`, both sides.
- Case 1, casting: `!changejob WHM 99`, `!addspell 4`. `/ma "Cure IV" <me>` (cast 2.5 s) until a hit lands during a cast. Three hits.
- Case 2, swinging: engage and attack; take three hits that land during an attack clip.
- Case 3, mob from behind: `!exec M:setBehavior(xi.behavior.NO_TURN)`, move behind the hare, attack. Read the hare's clips.
  Unchecked: `NO_TURN` holds the heading of an engaged mob. Restore with `!exec M:setBehavior(0)` if it was 0 before.
- Compare: for each hit, clip id on slot 5 (or none). Golden file `flinch-admission`.
- Expect (static reading, `kuluu-next-dwfc.7.4`): the reference admits by status, not by idle slots, and picks `dbm?`/`dbi?` from behind.
- Score: matched when each case shows the same clip or no clip on both.

### A5. Compass dots for target and pet, and NIN range (`kuluu-next-rvly.37`)

- These are cases 2c and 2d of `paired-groups-implement-084c-w807-20261227.md`.
- 2c: `!changejob SMN 75`, `!addspell 296`, summon Carbuncle. Target a PC, then the held hare. Capture the compass in each state.
- 2d: `!changejob NIN 75`; then `!changejob WAR 75` and `!changesjob THF 37`. Open and close the map after each change.
  Stand 26, 30, 34 and 38 yalms from the hare on flat ground. Capture at each.
- Compare: which dots draw, and their colour. Frames only. Golden file `compass-target-pet-nin`.
- Expect: Kuluu draws pet yellow, mob red, no target tint, NIN to 36 yalms and THF to 28.8. Reference unknown.
- Score: matched when the same dots draw in the same colour class at each pose.

## Login B: shared server, no lease

Own characters and unmoved NPCs only. Order: B1, B2, B3.

### B1. Echo colour over a very dark background (`kuluu-next-jyaae`)

- Fixture: `!changejob WHM 99`, `!addspell 1`, `!additem 13754` (Black Cotehardie), equip the body. Unchecked: the race and job may wear it.
  Stand in a dim spot (King Ranperre's Tomb `242 7.2 340`, zone 190, recorded 40-90 per channel; the black cloth is darker).
  Camera behind the character, so that the echo falls over the back.
- First capture an idle frame. Require the pixels under the number to be below 40 per channel on both. Move or turn until they are.
- Inputs: `!hp 100`, `/ma "Cure" <me>`, capture frames every 0.1 s for 2 s (`burst_capture.py`).
- Compare: background mean and echo mean of a 9x9 block, as `docs/popup-echo-blend-observations-implement-084c-w359-20261225.json`.
  Golden file `popup-echo-dark`.
- Expect: over (25,27,17) the reference gives about (46,78,206) if it adds in sRGB. Kuluu drew (64,125,244) (recorded).
- Score: matched when each echo channel is within 30. Restore gear, job and position.

### B2. Monstrosity defeat prompt (`kuluu-next-f6s0.27.23.11`)

- Recorded reference half (`docs/monstrosity-paired-observations-20261202.json` step 13): K.O. window, `Retry in the same area?`,
  `Time Limit: 59:53`, Retry and Cancel; Retry sends c2s `0x01A` category `0x0B` param 2 and the zone reloads.
  Cancel is not exercised, so the reference is still needed once.
- Fixture: snapshot the character rows (jobs, monstrosity data, position). In a town run `!addallmonstrosity`.
  Go to `!pos 147 -49.7 116 100`, run `!monstrosity` (`ENABLE_MONSTROSITY = 1` in the default settings; unchecked on the live server).
- Inputs on both: `!hp 0`; capture the window; choose Retry. `!hp 0` again; choose Cancel; record what follows.
  Tap: `reference_packet_tap.py --port <P> install --direction c2s --ids 0x01A --payload`.
- Compare: window rows, help text, Time Limit, sent packet bytes. Golden `monstrosity-defeat-prompt`, paths `menu_stack`, `chat`.
- Expect: Kuluu has no `mp_dead` variant and shows the ordinary K.O. prompt.
- Score: matched when text, rows and both packets agree. Restore: `!monstrosity` to leave, then compare the snapshot.

### B3. Compass vertical gate (`kuluu-next-rvly.37`)

Run D2 of `gap-solo-town-survey-b64a-w16-20261227.md` (zone 236, golden `compass-vertical`). It needs no change.

## Login C: shared server, zone:146 lease

### C1. First Burning Circle trade after a win or loss exit (`kuluu-next-f6s0.27.11`)

- Fixture: `lease.py acquire zone:146 --ttl 30m --note kuluu-next-f6s0.27.11`. `!pos 299 -124 338 146`
  (entry `17375822` at `298.9 -124.1 341.3`). `!additem 1551` (Cloudy Orb). One character at a time, solo, level cap 20.
- Win: trade the orb, enter. Kill the three mobs:
  `!exec for _,m in pairs(player:getBattlefield():getMobs(true,true))do m:setHP(0)end` (arguments unchecked).
  Open the Armoury Crate and let the exit warp run.
- Loss: trade a fresh orb, enter, `!hp 0`. The exit comes about 189 s later (recorded).
- After each exit: no zone change, no relog. `!additem 1551`, walk to the circle, trade with `pair_drive.py trade` (`reference_trade.py`)
  and Kuluu's trade window.
- Compare: event released (the character can walk), first trade response, `menu_stack`, `chat`. Golden `battlefield-trade-after-exit`.
- Expect (November, `artifacts/parity-survey-e366p`): the server refused Kuluu's trades as InEvent after a win, not after a loss.
  The reference is expected to open the entry menu at the first trade.
- Score: matched when both open the menu at the first trade after both exits.
- Restore: orbs, position, `char_points` or exp if the loss cost any.

## Login D: local server

One hold: `BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why db`.
`local N lock release` drops the database and restores the Lua state. Order: D1, D2, D3.
Label D1 leg B and D3 results `synthetic provider (not LSB-produced behaviour)`.

### D1. Pull on the player (`kuluu-next-dwfc.7.10`), **quiet** for time

- Fact, from the DAT scan: mob skill 2893 `powder_keg` (animation 2031) has a reversed authored stage in `tgtr`: velocity 12, timer 0.
  LSB sends level 0 for it. Kuluu sends no shove event at level 0 (`kuluu-session` `battle_text.rs`).
  No scripted skill with a reversed stage sends a level above 0. Skills 3675, 2871 and 2859 are reversed but have no script.
- Fixture: held hare as in Login A (lazy server: zone 100 loads at first entry). Stand 5 yalms from it.
- Leg A, stock: `!exec GetMobByID(17186880):useMobAbility(2893,player)` with the sampler of A1.
- Leg B, level 1: first
  `!exec xi.actions.mobskills.powder_keg.onMobWeaponSkill=function(m,t,s,a)a:knockback(t:getID(),1)return 0 end`
  then the same line as leg A. Unchecked: the assignment from `!exec` reaches the running script table.
- Compare: distance toward the hare, seconds, held `numpad8` adds nothing. Golden `pull-reversed-2893`.
- Expect leg B: 1.58 y toward the mob in about 0.53 s on both. Leg A: unknown on the reference; Kuluu does not move.
  If the reference moves in leg A, file a needs-fix bug.
- Score: matched when leg B is within 0.9 to 1.1 and leg A agrees.
- Also record the input lock of `!exec GetMobByID(17186880):drawIn(player,0,0)` from 8 yalms (recorded distance, lock not measured).

### D2. Name colour during the Raise get-up (`kuluu-next-f6s0.114`), **quiet**

- Inputs: camera close and level on the own name. Send `python3 scripts/ko_revive_fixture.py --delay-ms 3000` output as one chat line
  from the client, wait for the prompt, press Enter. The fixture is for local servers only.
- Record: `reference_packet_tap.py --port <P> install --direction s2c --ids 0x037 --payload`; `motion_trace.py` on the own id, both sides;
  `burst_capture.py` of the name from Enter to 6 s after.
- Compare: frame where the name leaves grey, against the 0x037 status change and the get-up clip end. Golden file `raise-name-colour`.
- Expect (two recorded runs): the reference stays grey through the get-up; Kuluu turns blue while it plays.
- Score: matched when the colour change is within 0.3 s of the reference's, measured from the status change.
  If it differs, set needs-fix and state the reference rule.

### D3. Monster-family signature actions (`kuluu-next-w7r7`)

- Queue: `docs/runsheet-scripts/signature-queue-survey-b64a-w33.tsv`, 52 families. Columns:
  family, model, mob skill id, skill animation, skill range, script name, all models of the family with a row.
  Regenerate: `python3 docs/runsheet-scripts/signature_queue_survey_b64a_w33.py --server build/lsb-server`.
  `--unreachable` lists the families with no scripted skill: they stay open with that reason.
  Some names are one family twice (`atmo`, `atmo Atomos`). Check the existing rows before you run a line.
- Fixture: `synthetic_provider.py local N synmob --zone 270 --model 400` (one map restart). `!zone 270`.
- For each line, from the reference side: `!synmob off`, `!synmob <model>`, target it on both, wait until it engages,
  `!mobskill <skill>` (it uses the GM's target). Trace the mob id and capture 6 s on both.
- Compare: ready pose clip, skill clip, effect present, combat line. Golden file `signature-<family>`.
- Expect: the same generic motion codes on both. Differences appear in effects and in multi-part models.
- Score: one row for each family. A family with no visible action on both is `matched` with that note.
- Unchecked: that a level 1 dynamic mob uses every skill (range, TP and target flags).

## Mac mini only

These need the instrumented reference sound log at `/Volumes/Kuluu/src/xi-ref-audio` (on the mini, per `kuluu-next-zm81.6`).

### M1. K.O. cues when a raise is accepted early (`kuluu-next-zm81.6`), **quiet**, local server

- Run the recorded next check of `kuluu-next-zm81.6` (survey-b64a-w4):
  `FFXI_SOUND_LOG=1 run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-audio --silent-audio`,
  `run-client.py --sound --master-volume 0.001` with `RUST_LOG=info,audio=info`,
  `pd chat "$(python3 scripts/ko_revive_fixture.py --delay-ms 200)"`, Enter on the prompt.
- It can share a hold with D2.
- Compare: cue ids, music 111 start or absence. Golden `ko-revive-before-cue`, path `audio`.
- Expect: a revive before the cue time cancels the death voice and music 111 on both (Kuluu: unit test only).
- Score: matched when the same cues and music start.

### M2. Level-up cue gain and pan (`kuluu-next-zm81.6`)

Run A7 of `gap-two-client-survey-b64a-w14-20261227.md` (two clients, second yaw, SE volume 50).

## Kuluu re-checks in the same logins

These are not census gaps. Run them on a build with the stage39 and stage40 fixes; the reference half is recorded.

- Login A, A1 setup: `useMobAbility(424,player)` with the hare behind: expect `bb00`/`bb10` and an unchanged heading.
- Login A, A4 setup: a 3 point hit from behind plays no `dbi6`; a light hit (1 to 9 percent of HP) barely moves the body.

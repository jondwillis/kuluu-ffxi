# Stage 50 on-screen checks

Author: implement-d433-w317, 2026-12-27. Nothing here was run or built. No Rust of stage 50 is compiled yet.
Build: branch `implement-d433-w317`. It covers every Bead with a commit in `c79fb2f44..HEAD`.
Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives `KD`, `AS`, `$BIN`, the probe, score and golden commands.
Here `OUT` is `artifacts/<actor>/s50`. `LOG` is the Kuluu log.
`artifacts/` paths are in the main checkout. Not on this host: the frames of implement-084c-w762, w773, w786 and survey-b64a-w117.
A row that says "differs" moves to matched only from a paired comparison within 0.9.

The Beads of implement-d433-w316 (f6s0.132, 1yjl.131.1, fk50.234, zdd.159, 7m8.27.30) are not on this base. Their checks follow later.

Missing charts: `docs/charts/trust-hidden-alter-ego-effects.md` and `docs/charts/combat-hip-cloth.md` are in no commit or worktree.
The checks for 1yjl.20.5 and dwfc.5.2.1 rest on the Bead text.

## Before the first launch: compile and tests

- `cargo.py check --workspace --tests`.
- `-p kuluu-render-ui --lib command_range` (hzud1).
- `-p kuluu-render-world --lib -- sub_target target_cursor` (hzud1).
- `-p kuluu --lib -- attack_st held typed_cursor` (hzud1); `-p kuluu --lib call_for_help` (1yjl.132).
- `-p kuluu-render-windows --lib party_frame` (f6s0.37.22); `-p kuluu-render-windows --lib grid` (l05qz).
- `-p kuluu-render-actors --lib cutscene_actor_state` (1yjl.20.5).
- `-p kuluu-render-effects --lib -- releasing_a_model_clears_its_auto_run_generators an_actorless_disappear_record routine_auto_run` (1yjl.20.5).
- `-p kuluu-render-actors --lib -- only_a_dual_wielder_adds_a_block a_class_zero_dual_wielder weapon_anchor_writers battle_motion_blocks` (dwfc.5.2.1).
- f6s0.111: the `footstep.rs` tests `a_step_is_measured_from_the_eye_and_stays_centred`, `no_step_starts_thirty_yalms_or_more_from_the_eye`.
- f6s0.131: the session tests in `event_transport/contracts`, among them `cancel_waits_for_the_pending_tag`.
- zdd.6.15, .16, .17: the `party_menu.rs` tests named in each Bead's last note.

## Launches

| L | Server | Clients | Flags | Order | Time (estimate) |
| --- | --- | --- | --- | --- | --- |
| 1 | shared | pair K and LIVE R, two `headless_partner.py` H1 H2 | `--timing`, `KULUU_TRACE_OUT_IDS=0x05B,0x070,0x0DC` | hzud1 menu prompts, hzud1 rest, party marker, Call for Help, map, hidetrust, party menus | 60 min |
| 2 | shared, `zone:<id>` lease | pair, LIVE R | `--timing` | hip cloth: trouser body, then robe body | 30 min |
| 3 | shared | Kuluu only | `--timing --sound --master-volume 0.001`, `RUST_LOG=info,audio::sfx=debug` | footstep volume | 10 min |
| 4 | shared through `fault_proxy.py` | pair, LIVE R, one proxy each | default | event Escape under a blackhole | 20 min |

K is the Kuluu character. R is the reference character. Keep GM lines 2 s apart (3 s for a partner).

## L1: shared pair

### 1. hzud1 menu prompts (run first)

- Census: no scorecard row covers menu prompts. The two-arrow change for them rests on a code read. No stored frame exists.
- Inputs: zone 100, K and R target a Forest Hare. Open the Magic menu, pick Cure, then Escape; pick Dia, then Escape. Open Items, pick a usable item (Potion), then Escape.
- Question: does the reference keep the main arrow under the sub arrow, and where does the cursor open?
- Expected (Kuluu): two arrows; record the start actor of each of the three prompts.
- If the reference shows one arrow for a menu prompt, revert that part of commit 33f8243ea and keep the typed-line part.

### 2. hzud1 typed lines

- a: target a Forest Hare; `/attack <st>`, Escape; `/ma "Dia" <st>`, Escape. Expected: the cursor opens on self in both.
- b: target the partner; `/attack <st>` at 24.9 and 25.1 yalms. Expected: blue, then red; the main arrow shows under the sub arrow.
- c: `/ma "Cure" <st>` on the partner at 24.7 and 25.1 yalms. Expected: yellow, then red.
- Rows (differ): `targeting` "/attack <st> with a monster as main target: default sub-target candidate", "/attack <st> sub-target arrow turns red past attack range", "Sub-target cursor on the main target: the main target arrow stays drawn under it".
- Stored half: `artifacts/implement-d433-w311/hzud1/` (`mob_cand.png`, `arrows.png`, `arrow_zoom.png`, `s24.9_ref.png`, `s25.1_ref.png`) and `docs/landed-checks-implement-d433-w311-20261227.json` on this branch.
- Also record: at what distance a large monster's `/attack <st>` arrow turns red; where `/ws "Fast Blade" <st>` opens with a monster main target; the Switch Target cursor colour past 25 yalms.
- At risk (`targeting` unless noted): "/attack <st> while not engaged opens the sub-target cursor", "<stnpc> initial creature selection",
  "<stpc> sub-target: cursor starts on self, Tab moves to the next player, Enter confirms", "Escape cancels a sub-target pick and leaves no target",
  "Sub-target cursor: Cure <st> starts on the caster and Tab candidate order",
  "Sub-target cursor (/ma \"Dia\" <st>) start position: no main target, three Forest Hares within 5 yalms",
  "Sub-target cursor with Target Cursor keys bound to T (up), G (down), B (left) and M (right)",
  "Switch Target sub-target cursor on another mob: the main target keeps its own cursor",
  "Switch Target sub-target cursor open: the engaged Commands list and help bar stay drawn",
  "In-range sub-target arrow colour (Cure <stnpc> on a monster or NPC)", `macros` "Macro lines: <st> and <stpc> open a sub-target pick".

### 3. f6s0.37.22 party row marker

- Inputs: H1 invites R and K. `/ma "Cure" <stpt>` with the other member at 20, 24.7 and 26 yalms.
- Expected: marker blue, yellow, red in both. Also record whether the main arrow stays during the `<stpt>` cursor (Kuluu draws none).
- Census gap: `party` "Party row cursor marker colour beyond the command's range and at its limit".
- Stored half: none. Needs the LIVE reference.
- At risk: `targeting` "Party sub-target cursor <stpt> on a typed line: party rows, start row, Up and Down wrap, Left and Right, Escape, Enter casts on an in-zone member" (same cast).

### 4. 1yjl.132 Call for Help

- Inputs: engaged on a held mob. Commands list, Right on Disengage, Right again, Right, Enter. Then `/blockhelp on` and reopen the list.
- Expected: Right toggles both ways; Enter sends one 0x01A action 0x05 and the list stays open, on success and on refusal. With the block on, the row is Disengage.
- Row (differs): `menus-level-2` "Right on Disengage in the engaged Commands list shows Call for Help".
- Stored half: `artifacts/implement-d433-w306/disengage/` (`r_seq.png`, `r_seq2.png`, `r_enter2_ref.png`).
- At risk: `combat` "Call for Help line 'X calls for help!' seen by the other client", "/help while engaged with /blockhelp on",
  "Disengage from the engaged command menu: stance, gauge and Target box return"; `communication` "/help with /blockhelp on, not engaged".

### 5. l05qz map column

- Inputs: zone 100, `!pos` to x -1800, then x -3000; read the compass clock grid. Then a column past Z if the zone allows.
- Expected: `@-11` and `8-11` in both; past Z prints `[` (not observed in the reference yet).
- Row (differs): `map` "Grid cell label for a position off the map sheet".
- Stored half: `artifacts/implement-d433-w311/l05qz/offs.png`.
- At risk: `ui` "Compass map grid label in Bibiki Bay (multi-map zone)".

### 6. 1yjl.20.5 /hidetrust unload

- Inputs: H1 calls an alter ego with a visible lasting effect (Cornelia). K and R type `/hidetrust on`, wait 10 s, then `/hidetrust off`.
  Then with the option on, K calls its own alter ego.
- Expected: no body, name or effect while on; the body returns on off. K's own alter ego appears with its call-in effect.
  If it appears without the effect, the entity arrived before the party list and was released once; record it.
- Record (unknowns): how long emitted particles stay after `on`; after `off`, whether the effect returns and whether the body fades in or replays its init.
  Kuluu clears at once and builds a new model, so init and auto-run start again.
- Census gap: `trust` "/hidetrust on: a lasting effect on the hidden alter ego". Burst both clients for the unknowns.
- Stored half: none for the effect. `docs/stage38-checks-sheet2-implement-084c-w786-20261227.json` covers the body.
- At risk: `trust` "/hidetrust on: another player's alter ego, West Ronfaure"; `targeting` "/hidetrust on with the other alter ego targeted and locked",
  "/ignoretrust on: Tab target cycle past another player's alter ego"; `slash-commands` "/hidetrust with no argument, outdoors".
- Also at risk: event-end releases now end auto-run generators. Cheap check: golden `event-keep-mog-garden-susuroon` if in zone.

### 7. Party menus (zdd.6.16, zdd.6.17, zdd.6.15)

- zdd.6.16: K is leader of K plus H1. Target H1, Party > Rmv. Member. Expected: pointer on H1's row (second). With no target: first row. Same for Chg. Leader.
  Gap: `party` "Party menu Chg. Leader and Rmv. Member: the member pick result, request sent, lines and party list".
  At risk: `party` "Party menu Chg. Leader and Rmv. Member: member pick, request sent, list and party window after it".
- zdd.6.17: K solo. H1 sends a join request. Party > Autogroup, Enter. Expected: 'Really reset request history?', No selected, no packet yet.
  Yes prints 'All requests to join have been deleted.' and sends 0x0DC. No sends 0x0DC only.
  Also press Escape with the question up: does it close, and does one 0x0DC (offset 0x10 = 1) leave? Kuluu sends nothing.
  Gap: `party` "Party menu Autogroup row when solo: toggle result, chat line, row label and flag".
  At risk: `party` "Party menu Autogroup row when solo: toggle, row label and flag".
- zdd.6.15: K leads a party with no alliance. Target H1, Party > Alliance > Dissolve. Expected: no 0x070, the Alliance rows close, no line.
  Then form an alliance with H2's party, K as alliance leader: one 0x070 Kind 5.
  Gap: `party` "Party menu Alliance > Dissolve: confirmation, request sent, lines and party list on both sides".
  Row (differs): `party` "Party menu in an alliance: Disband dim, and the Dissolve row of a leader that does not lead the alliance".
  At risk: `party` "'/acmd breakup' dissolves the alliance and removes the list".
- Stored half: `docs/party-alliance-observations-implement-084c-w773-20261226.json`, `docs/party-menu-observations.json`. Chart: `docs/charts/party-menu-actions.md`.

## L2: hip cloth (dwfc.5.2.1)

- Fixture: Hume male K and R, NIN or DNC, two weapons of main motion class 0, a held monster under a zone lease.
  The class is byte 3 of the weapon model's info chunk. Find the item before the launch; this sheet does not name one.
- Inputs: trouser body, engage, side camera burst through two swings of each hand; repeat with a robe body.
- Expected: the same swing pose in both; the hip cloth moves in the main swing.
- Gap: `combat` "Hip cloth of a trouser body and a robe body in the battle stance and swings, with one weapon and with two". Also run one weapon.
- Also record: whether a reference swing plays a slot-6 motion (`motion_trace.py reference`, 20 swings, a clip name ending in 6).
- Stored half: none. Needs the LIVE reference.
- At risk: `combat` "Dual wield: swing routine and engaged idle with a dagger in the Sub slot (WAR99/NIN49)", "Dual wield: second weapon in the Sub slot with /equip sub".

## L3: footstep volume (f6s0.111)

- Inputs: flat ground, camera behind K. Set the eye 6.0 back and 2.0 up, run; then 12.0 back and 4.0 up, run.
- Expected: index 101, then 61, pan 64 both. Walking has base 101, so about 80 and 49.
- Gap: `audio` "Own-character footstep volume index at two camera distances". Row (unverified): same name.
- Stored half: `docs/open-world-paired-observations-survey-b64a-w18-20261227.json`. Chart: `docs/charts/audio-own-footstep-volume.md`.
  Scoring needs a paired reading on a host with `xi-ref-audio`; without one, record the Kuluu indices on the Bead.
- At risk, because other actors' steps also changed: `audio` "Motion footsteps of other actors (mobs and other PCs) play as they move near the player",
  "Orc footstep step sound id and volume index against distance", "Sound effect ids for footsteps and weapon swing",
  "Engage: footstep sound as the player blends into the battle stance". Cheap check: one Orc walking past at two distances.

## L4: event Escape (f6s0.131)

- Fixture: `fault_proxy.py` with a UDP map forward for each client; zone 230 Home Point #1.
- Inputs: Other settings, `ctl --blackhole s2c 60`, Enter on "Select by expansion", Escape three times, Enter.
- Expected in both: the player stays held, compass and clock stay hidden, no 0x05B END leaves, and the "What will you do?" menu returns after the fault.
- Row (differs): `npc` "NPC event with an unacknowledged update: Escape".
- Stored half: not on this host (`artifacts/survey-b64a-w117/f6s0.18.28-held.png`). Needs the LIVE reference.
- At risk: `npc` "NPC event with an unacknowledged update: held screen, walk input, sends to the server",
  "Survival Guide: Escape at chapter, region, destination and fee lists ends the event with no payment",
  "Event message window: Ctrl+Escape closes it and ends the event";
  `communication` "Linkshell Concierge listing: Escape returns to 'What do you desire?', a second Escape ends the event".

## Cannot decide here

| Check | Missing |
| --- | --- |
| f6s0.111 scoring | a host with `xi-ref-audio` |
| f6s0.111 Large model and Orc cadence | owned by f6s0.129; not in this stage |
| dwfc.5.2.1 slot-6 motions | evidence that one plays |
| 1yjl.20.5 unknowns | the L1 step 6 bursts |

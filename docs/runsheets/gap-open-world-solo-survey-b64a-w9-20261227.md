# Open world-zones and solo-field gaps: shared server or plain local server with GM moves

Author: survey-b64a-w9, 2026-12-27. File-only preparation. No client, server, lease or build was used.
It also holds the three Chocobo Circuit gaps of `transport-schedules`, which need no ship.
The ship, airship and lift gaps are in [gap-open-transport-survey-b64a-w9-20261227.md](gap-open-transport-survey-b64a-w9-20261227.md).
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519` (`git show HEAD:<path>`; the checkout is sparse).
Every "Expect" line is a prediction from the named source. It is not an observation.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Lease a pair, claim the owner Bead, snapshot the two `chars` rows. Reference and Kuluu use separate characters.
- Start the script with `pair_drive.py preflight`. Keep GM lines 2 s apart. `!pos` takes `x y z zone`.
- Targeting: `scripts/reference_target.py --port <ref> --name "<name>"` and Kuluu `/target <name>`.
- State paths below are `pair_drive.py` paths. `zone`, `menu`, `cursor.row`, `menu_stack.top.label`, `chat`, `entities[name=X].pos.x`.
- Record a `golden` only from the reference side of a paired run.
- Restore: close menus, `!delkeyitem` or `!delitem` for granted items, restore job and position, read back.

## Run order

A is anywhere or Southern San d'Oria. B to H each need one zone trip. L is one local-server hold.
Skip a block that does not fit; no block depends on another.

## A. No zone change (start in Southern San d'Oria, 230)

### A1. Blue Magic Set Spells choices (`kuluu-next-xfr0.9`)
Gap: "jobs: Blue Magic Set Spells: choosing a spell already set in another slot, ...".
- Start: any field or town. `!changejob BLU 8`, then `!addspell` 524, 577, 599, 603, 597, 547, 567.
- Source: spell ids, levels and set points from `sql/spell_list.sql` and `sql/blue_spell_list.sql`.
  Sandspin 524 (lv 1, 2 pt), Foot Kick 577 (1, 2), Queasyshroom 599 (8, 2), Wild Oats 603 (4, 3),
  Sprout Smack 597 (4, 2), Cocoon 547 (8, 1), Helldive 567 (16, 2). The 10-point maximum at BLU8 is
  from `docs/blue-magic-set-spells-observations.md` (old pin; unchecked on this pin).
- Inputs: Magic > Blue Magic > keypad Add > Set Spells. Remove All > Yes. Set 524, 577, 599, 603 in slots 1 to 4 (9 points).
  (1) in slot 5 choose 524 again. (2) in slot 5 choose 597 (11 points). (3) in slot 5 choose 567 (above level).
- Compare: `menu`, `cursor.row`, `chat`, the slot list and points in a capture, and c2s `0x102` (`reference_packet_tap.py`, Kuluu `KULUU_TRACE_OUT_IDS=0x102`).
- Golden: `blue-set-already-set`, `blue-set-over-points`, `blue-set-over-level` with paths `menu`, `cursor.row`.
- Expect: unknown in the reference. Row dimming by level is a matched jobs row, so (3) is likely dim and refused.
- Restore: Remove All, `!changejob` back.

### A2. Magic Auto-sort over Phalanx to Enaero (`kuluu-next-zdd.29.39`)
- Start: `!changejob RDM 99`, `!addspell` 100, 101, 102, 103, 104, 105, 106 (Enfire to Enwater, Phalanx; `sql/spell_list.sql`).
- Inputs: Magic > White Magic (the list that holds them) > keypad Add > Auto > Yes. Page the full list.
- Compare: `menu`, `cursor.row`, help line and every row. Golden `magic-autosort-enspells`, paths `menu`, `cursor.row`.
- Expect: unknown order. Yes applies the sort with focus kept (matched menus-level-2 row). Rank-0 spells are an `intentional` row; do not score them.
- Restore: Manual order is per character; restore the job.

### A3. Status icon label change instants (`kuluu-next-f6s0.49`)
- Start: anywhere. `!addeffect PROTECT 10 150` on each character (`commands/addeffect.lua`: effect, power, seconds).
- Inputs: `pair_drive.py burst` from 130 s remaining to 55 s, 1 frame per 0.5 s, with a timestamp per frame.
  Capture the published expiry from s2c `0x063` (reference `reference_packet_tap.py`, direction s2c).
- Compare: the remaining time at which "2m" becomes "1m" and "1m" becomes seconds.
- Expect (Bead note): Kuluu floors whole minutes from 60 to 3599 s. Reference instants unknown.
- Restore: `!deleffect PROTECT` (command exists; unchecked argument form).

### A4. Own run and walk clip rate under Gravity (`kuluu-next-fk50.21`)
- Start: move to an open field first if in town (run block B1 and do this there). `!addeffect WEIGHT 50 120` (`xi.effect.WEIGHT`).
- Inputs: run 5 s on a straight line, toggle walk, walk 5 s. Keys by preset (`numpad8`). Then the same with no effect.
- Compare: stride frequency from a burst, self speed from the `0x00D` speed fields. `--timing` on both launchers.
- Expect (fk50.11 note): the clip rate follows speed over base speed. Gravity is unobserved.

### A5. Costume assets with IMGINFO flag 0x81 (`kuluu-next-dr9d`)
Gap: "world-render: Surfaces drawn from textures with IMGINFO flag 0x80 or 0x81".
- Source: desk scan `docs/imginfo-flag-scan-survey-b64a-w9-20261227.json`. No installed Img chunk has flag 0x80.
  Models 1, 2, 3, 5, 6, 7 (`ROM/3/3.DAT` to `ROM/3/5.DAT`) and 417 (`ROM/5/61.DAT`) hold 0x81 textures.
  Model to file is `1300 + model` for ids under 1500 (`ffxi-dat` resource ranges).
- Inputs: fixed camera, front view. `!costume 1`, capture; `!costume 417`, capture; `!costume 100` as control (unchecked that it has no 0x81); `!costume 0`.
- Compare: captured pixels and alpha edges, `entities[name=<self>].costume`. Golden `imginfo81-costume-417`, path `entities[name=<self>].costume`.
- Expect: Kuluu decodes 0x81 as palettized (`texture.rs`). A colour or transparency difference is possible.
  Unchecked: whether each model draws with `!costume`. If one does not, use `synmob` with that model on the local server.

### A6. Peer actor after event 4001 (`kuluu-next-f6s0.18.4.5`)
Gap: "npc: Event opcode 0x7A case 4 deferred request".
- Start: `!pos 106 4 53 230`. Mystrix 17719641 is at (106, 4, 56); peer 17719642 (Treasure_Coffer) at (106, 4, 57.5) (`npcs.yaml`).
- Inputs: target Mystrix, Enter; answer each query with its default row; then stand 15 s.
- Compare: `chat`, `entities[name=Treasure Coffer].anim` every second during and after the event.
- Expect (`docs/event-deferred-opcode-verification.json`): a tag 2 request on the peer runs after EXECEND reset.
  Unchecked: that the talk starts 4001 (the script has intro 4000 and cooldown 4005). Record the started csid.
  If it is not 4001, use `!exec player:startEvent(4001)` with Mystrix targeted (unchecked that the client binds the actor).

## B. West Ronfaure (100)

### B1. Footsteps of an Orc and a Large model (`kuluu-next-f6s0.111`)
- Start: `!gotoid 17186886` (Orcish Fodder spawn, `mobs.yaml`; `commands/gotoid.lua` accepts a spawned mob id).
- Inputs: stand 8 yalms from it for 30 s while it roams; repeat at 4 and 16 yalms. Reference with the w62 method
  (`docs/other-actor-footstep-rule-reference-observations-implement-0e8f-w62-20261224.json`, sound log build). Kuluu `--sound`, `RUST_LOG=info,audio::footstep=debug`.
- Compare: sound id, cadence, volume index by distance. `audio.cue_start_count` needs a calibrated `audio` step; else compare logs.
- Expect: Orcish step se115006 (Bead note; never observed). Volume follows the confirmed law (matched audio row).
- Large model: unchecked choice. Pick an actor whose Kuluu footstep debug line shows the Large movement type, then repeat.
- Restore: none.

### B2. Own footstep volume at two camera distances (`kuluu-next-f6s0.111`)
- Start: an empty flat spot (for example `!pos 147 -49.7 116 100`, used by earlier particle trials).
- Inputs: zoom fully in (third person), run 5 s on a line; zoom fully out, run the same line.
- Compare: volume index of own steps in the reference sound log and Kuluu requests.
- Expect (Bead note): Kuluu attenuates own steps by distance. The reference routine has no self test.

### B3. Camera transition interrupted by V or zoom (`kuluu-next-wws.1`)
- Start: same field. `--timing` on both.
- Inputs: hold `numpad8`; press `v`, 0.3 s later press `v` again. Repeat: press `v`, then hold the zoom key 0.3 s after.
- Compare: camera eye and FOV per frame (Kuluu `world_input.camera`, reference `scripts/camera_view.py`).
- Expect: settled entry takes 0.8 s (Bead note, 2026-10-29). Interrupted case unknown.
  Note: another part of wws.1 is open (target switch and loss); see the Bead notes before you add a row.

## C. Port San d'Oria and the San d'Oria interiors

### C1. Off-mesh placement (`kuluu-next-f6s0.62`)
- Start: from zone 230 (the case needs a cross-zone move). Camera default.
- Inputs: `!pos 60.5 -16 -125 232`. No movement input for 10 s. Capture 1 frame per second.
- Compare: `zone`, position, first grounded frame, sent `0x015` positions.
- Source: position from the survey trial named in the Bead. Expect: unknown; the Carpenters' Landing case is matched.

### C2. Sub-area swap when you leave an interior (`kuluu-next-7r2t`)
- Start: `!pos 27.24 0 6.76 231`. Source: `m6f9` sub-area trigger, centre (27.24, -2.55, 6.76), yaw 0.79 rad,
  size 13 x 5 x 10, param 357, read from `ROM/1/32.DAT` in this survey. Unchecked: the floor height and the walk line.
- Inputs: walk into the building until the interior draws, turn, walk out on the same line until the shell returns. `walk` with fixed waypoints.
- Compare: position at the swap frame on the way in and on the way out; captures.
- Expect (`ffxi-dat/src/sub_area.rs`, inference): the interior stays until the player is clear of triggers and shell margin.

### C3. Zone placements on a second floor, part 1 (`kuluu-next-fk50.157`)
- Start: Southern San d'Oria, a multi-floor pose. Unchecked: no recorded position; choose an upper walkway and record it.
- Inputs: fixed third-person camera with the eye over a different floor than the feet.
- Compare: Kuluu `zone_lod` readout against the reference draw log (`docs/zone-collision-visibility-list-implement-3471-w128-20261220.json`).

## D. Zone line and Mog House timing (230 and 100) (`kuluu-next-yxn4.141`)
- Start: the method of `docs/zone-login-send-time-observation-implement-d433-w79-20261225.json` (walked 230 to 100, 100 to 230, Mog House entry).
  The reference half is stored (3.17 to 3.26 s). Only the Kuluu half is missing. A live reference is not needed.
- Inputs: walk each line 3 times with `KULUU_TRACE` packet timestamps.
- Compare: s2c `0x00B` to s2c `0x00A`, and black-frame count (30 FPS burst).
- Expect (code reading): Kuluu about 2.0 s. The difference is `undecided` until the user rules (Bead). Do not classify it needs-fix.
- Restore: none.

## E. Bastok Markets (235) and Gusgen Mines (196): chocobo Dig row (`kuluu-next-zdd.32.26`)
- Reference half stored: `docs/quick-commands-observations.json` `mounted_contexts` (old pin `feca21f`): self list is Chat, Dismount in both.
- Start: `!pos 0 0 -0.01 235`, then `!pos 45 -340 -67.875 196` (positions from the Bead's state receipts). `!mount 0` in each.
- Inputs: F1, Enter; page every row. In Gusgen select an enemy (`/targetnpc`), Enter.
- Compare: `menu_stack.top.label`, `cursor.label`, row list. Golden from record: `pair_drive.py golden dig-row-town --from-record <spec of the stored rows>`.
- Expect (implement-084c-w455): Kuluu omits Dig where the floor rule refuses. City streets were checked for `/dig` only.
- Restore: `!mount 1` is not dismount; use Commands > Dismount.

## F. Other single-zone trips

### F1. Dangueubert without badge (`kuluu-next-f6s0.24.15`)
- Start: `!pos 5 -0.15 -134 256`; actor 17826074 at (5.015, -0.15, -136.65) (`npcs.yaml`). Character without the Pioneer's Badge key item.
- Inputs: target, Enter; page to the end; open every row that does not accept; Escape.
- Compare: `chat`, `menu`, `cursor.row`. Golden `dangueubert-no-badge`.
- Expect: event 546 (`Western_Adoulin/DefaultActions.lua`); `missions/soa/1_5_Pioneer_Registration.lua` can replace it. Text unknown.
- Restore: none. Record the mission state of each character.

### F2. Runic Portal refusals (`kuluu-next-f6s0.20.3`)
- Start: `!pos 125 -4.213 62.5 50` (recorded in `docs/npc-exchange-paired-observations-20261201.json`); portal at (125, -4.213, 64.4).
- Inputs: (1) with no permit and `char_unlocks.runic_portal` 0 (own fixture row, offline), talk and page.
  (2) `!addkeyitem LEBROS_ASSAULT_ORDERS`, keep the path bit unset, talk.
- Compare: `chat`, `menu`, zone and position. Golden `runic-no-permit`, `runic-wrong-orders`.
- Expect (`npcs/Runic_Portal.lua`): (1) event 101 opens with permit 0 and no path; rows unknown.
  (2) "Confirming" line, then the refusal message `4627 + 2`, no event.
- Restore: `!delkeyitem LEBROS_ASSAULT_ORDERS`; restore `runic_portal`.

### F3. Pursuivant return (`kuluu-next-f6s0.27.12`)
- Start: `!pos -403.762 -3.037 -412.8 44`. Pursuivant 16957467 at (-403.762, -3.037, -414.794) (`npcs.yaml`, status normal).
  Also 16957468 (-491.961, -3.007, -519.341) and 16957469 (-228.742, -3.038, -518.318).
  The earlier trial looked at the position in the script comment, which is not a spawn point.
- Inputs: target Pursuivant, Enter; default row; talk again; choose travel.
- Compare: `menu`, `cursor.row`, `chat`, `zone`, arrival position. Golden `pursuivant-event3`.
- Expect: event 3; option 1 moves to 244 (-0.135, 0, 22.88) (`Pursuivant.lua`). Unchecked: that the actor publishes.

### F4. La Theine weather on one tick (`kuluu-next-n3hr`)
- Start: `!pos 383 41.718 272 102` (matched placement row). Natural weather.
- Inputs: record s2c `0x057` on both (tap, `KULUU_TRACE`); capture after zone-in and at the next natural change.
- Compare: `env.weather.server.weather`, `env.weather.weather`, drawn rain in captures.
- Expect: both draw the `0x057` id. A change may take long: park after 20 minutes. `!setweather` on a local server is the faster route.

### F5. Visibility list on Mount Zhayolm (`kuluu-next-fk50.157`, part 2)
- Start: `!pos 682 -24 363 61` (`docs/lock-bundle-8nbt-paired-observations-w90-20261203.json`).
- Inputs: third person, turn until the eye stands over a different collision object than the feet.
- Compare: as C3.

## G. Chocobo Circuit (70)

### G1. Event 210 runner colour and parts (`kuluu-next-f6s0.27.5.4`)
- Method and position of `docs/chocobo-grandstand-paired-implement-084c-w734-20261226.json`: `!pos -60 -15 -120 70`, then
  `!exec player:setPos(...)` with rotation 64. A race starts at slot second 359 of the 900 s slot.
- Inputs: face the track; capture 2 frames per second from 376 to 607.
- Compare: each runner chocobo's colour, beak, feet and tail at matched seconds.
- Expect (Bead static read): the reference applies appearance words from `0x7E` case 3; Kuluu drops them, so a colour difference is likely.
- `needs` cleared: riders now draw chocobos (matched activities row "Chocobo race scene, zone 70 event 210").

### G2. Chocobet explanation and ticket disposal (`kuluu-next-f6s0.27.6.1`)
- Start: `!pos -311.232 -4 -428 70`; clerk Laujaquetemps 17064070 at (-311.232, -4, -430.437). `!setgil 200000`.
- Source: `docs/chocobet-research-20261202.md` (stock LSB counter, observed live there on 2026-12-22).
- Inputs: (1) Talk > "Get an explanation"; page 9470 to 9478. (2) Buy 1 quill before slot second 47 on a pair.
  After second 555 trade item 2479. On a loser choose keep, trade again, choose dispose.
- Compare: `chat`, `menu`, `cursor.row`, item 2479 count. Golden `chocobet-explain`, `chocobet-loser`.
- Expect: 9492, 9493, then 9486, 9494, query 9495. A winner needs another race. Expired (672 races) is unchecked; a clock move on a local server may produce it.
- The event 232 branch is a separate gap; it needs `kuluu-next-f6s0.27.8.7`.
- Restore: `!delitem 2479` (unchecked), gil.

## H. Zone sample (`kuluu-next-f6s0.73`)
- Inputs per zone: `!zone <id>` on both, hold `!setweather 1` only on a local server, capture the arrival frame at 10 s, record music track.
- Sample (ids from `sql/zone_settings.sql`): 100, 235, 238, 116 (original towns and field); 103, 110, 112, 197, 147, 153 (original high level);
  250, 123, 176 (Zilart); 26, 32 (Promathia); 48, 51, 54 (Aht Urhgan); 80, 89 (Wings); 218 (Abyssea); 256, 260, 267 (Adoulin); 243, 288 (later).
- Compare: `zone`, `env.weather.weather`, captures, music log. Unchecked: some `!zone` arrivals can be off mesh; record and continue.
- Record the list and one paired row per zone.

## L. Local server holds

### L1. Clipping Plane 12 in zone 291 (`kuluu-next-vxne.15.2`), `--why weather`
- Pose of `docs/zone291-dome-ridge-clipping-paired-observations-implement-084c-w11-20261223.json`:
  `!exec player:setPos(-250,-85,430,123,291)`, weather 1, look-rot 123, pitch 0.1.
- Inputs: reference Clipping Plane 12 (distance 5 in `/localsettings` terms per the gap), Kuluu `clipping_plane 12`. Read both back with `config.<option>`.
- Compare: en_ya ridge present or culled; draw log against Kuluu `zone_lod`.
- Expect (same record): the reference culls the ridge at 364 to 370 yalms view depth; Kuluu likely keeps it (source reading).
- Restore: set both back to 25. The reference keeps the value per character.

### L2. Ru'Aun droplet travel beyond the first hop (`kuluu-next-f6s0.20.10`), `--why overlay`
- Overlay `escha-ruaun-ids-text` mounts with the lock hold. Zone 289.
- Offline: `char_unlocks.eschan_portals = UNHEX('00FF7F00')` (bits 8 to 22, 4-byte little-endian). `!addcurrency escha_silt 1000`.
- Start: Portal #2 (-274.5, -40.5, -377.5), then #15 (-1.2, -52, -580.5); #1 is (10, -34, -463). `!addtempitem 9148` after each final `!pos`.
- Inputs: droplet row, No at the confirm, open again (droplet kept), Yes. Repeat from #15.
- Compare: `menu`, `cursor.row`, arrival position, temporary items, silt.
- Expect (`globals/teleports/eschan_portals.lua`): No sends option 0 and keeps the item; #2 goes to #3 and #15 wraps to #1. The client chooses the destination.
- Restore: the hold release drops the database.

## Not ready (needs an open Bead)

| Gap | Needs |
| --- | --- |
| Mog Garden furrow, grove and vein harvest results | `kuluu-next-f6s0.24.15.2` result-event overlay |
| Chocobo race desk race run from event 427 | `kuluu-next-f6s0.27.8.7` |
| Chocobo race veteran service desks (17063942 at (-499.592, 0, -366.55), 17063944, 17063946) | `kuluu-next-f6s0.27.8.7` |
| Chocobet cash-in announcement (event 232) | `kuluu-next-f6s0.27.8.7` |
| Brenner instruction subjects | `kuluu-next-f6s0.27.12.2` |
| Monstrosity menu windows | `kuluu-next-f6s0.27.23.21` |
| Event MOVE2 leg preempted | `kuluu-next-f6s0.18.11.8.8.1` |
| Undeclared placeholder shell link | `kuluu-next-7r2t.1`: list the zones first |
| File-specific motion rewrite | `kuluu-next-16kj.1`: identify the file ids first |

## Held by another session at writing

`kuluu-next-5gx.2`, `.f6s0.30.19`, `.f6s0.37.9`, `.fk50.198`, `.fozq`, `.lwfe`, `.zf1e`. Check `bd show` again before use.

# Two-client spell-cast fixture runsheet (survey-131d-n537, 2026-12-09)

Not run: no client was launched. The first paired worker proves each step and comments the result on the fixture Bead.
Evidence for the failures: `docs/spell-cast-residual-survey-131d-w531-20261209.json` and the w528 and w531 comments on `kuluu-next-ekhs`.

## Why recipe F1 fails here

`docs/two-client-social-fixtures-20261203.md` F1 holds one GM-spawned mob for melee lines. A cast pair needs more:

- The mob must stay put for two clients over several casts.
- `!spawnmob` and `!mobhere` mobs roam, even with `NO_MOVE`. A re-spawn then makes `setPos` land on the wrong mob.
- Kuluu drops held mobs from its entity list. The reference keeps them.
- A hit from one client claims the mob. The other client gets "You cannot attack that target."

Fix: use `synmob` (`docs/synthetic-provider.md`, "Dynamic mob with a chosen model"). It makes static dynamic mobs that do not roam. Give each client its own mob.

## Runsheet

Run on a local slot after `local N lock acquire`. Use one leased pair (reference and Kuluu). Do each step from one character at a time.

### 1. Staging (once, before any mob)

1. Stage both characters with `!changejob NIN 99` and `!changesjob WAR 49`. SQL `char_stats.mjob` alone leaves HP 39.
2. Run `!addallspells` on both.
3. Blue spell set: stage `set_blue_spells` by SQL (Bead `kuluu-next-xfr0`).
4. Tools for ninjutsu: `!additem 1164 12`, `!additem 1173 12`, `!additem 2553 12` (Hyoton, Raiton, Monomi per spell_list).
5. Zone change: `!zone 100` on both. The reference spell list refreshes only after a zone change. Check with `/ma "Hyoton: Ichi"` giving no command error.
6. Do the zone change BEFORE the mob spawn. A zone change despawns mobs and puts both characters at the zone default point.

### 2. One synmob per client

Zone: West Ronfaure (100), or any zone without `mob_spawn_points` rows.
The model must differ per client so each side can tell its mob in capture. Positions must be 40 yalms or more apart so neither mob is in the other client's claim or sight.

1. Dry run first: `python3 scripts/synthetic_provider.py local N synmob --zone 100 --model M1 --dry-run`.
2. Reference mob: put the reference character at position A (`!pos`). Run `synmob --zone 100 --model M1 --pos A`, then `!synmob` from that character. The mob appears 4 yalms east.
3. `synmob` restarts the map and drops both sessions. Plan the order: run both `synmob` seeds (M1, then M2 with another model) and the restart BEFORE the step 1.5 zone change. Then zone in once and call `!synmob` from each character at its own position B.
4. Confirm each mob has a distinct entity id and index. Record both. Check each client lists its own mob (Kuluu may drop held mobs; synmob mobs are not held, so this must be re-observed).
5. Level 1 mobs die from one cast. Use `!exec GetMobByID(id):setUnkillable(true)` if the first cast must not kill, and remove it for the kill sample.

Pitfall: `synmob` makes one pool per zone (`990000+Z`). A second model re-run changes the model of the first. If both mobs need models at once, use the same model and tell them apart by position and id, or seed one mob per run and keep the other client's mob out of the capture.

### 3. Targeting

- Kuluu: Tab did not pick its own mob. Use the agent socket `action` with kind `cast_magic`, `spell_id`, `target_id` and `target_index` of its own mob. This needs no local target (`docs/kuluu-agent-socket.md`). Use `set_cursor_target {zone_id,target_index}` to aim the camera and `path_to` to stand about 4 yalms away.
- Reference: `python3 scripts/reference_target.py --port PORT --index I --wait 20` worked at 6 yalms for index 446. It returned `called:false` for index 445 and at 2 yalms. Rule: stand 4 to 6 yalms away, face the mob, send the index from the entity list (not from the id), and re-run once if `called:false`. If it still fails, use `!exec` to read the index and move 1 yalm. Then `/ma "Spell" <t>`.
- Verify the target by chat line ("starts casting ... on" the named mob) before each capture.

### 4. Cast and capture

1. Cast order: Hyoton: Ichi, Raiton: Ichi, Monomi: Ichi (self), Metallic Body (self blue), Slow, Sleep, Blind.
2. One client per capture run (frame rate drops when both capture). Reference: `scripts/capture_windows.py`. Kuluu: `scripts/capture_keydrive.py`. Align on the 0x028 cast-start packet.
3. Both sides cast on their own mob in the same session, so a row is one paired trial. Use the saved graphics profile for the timing pair.

### 5. Kill and reset without respawn drift

1. After a sample: `!synmob off` from the owner. This despawns the mob. Do not use `!despawnmob` plus `!mobhere`; that path drifted.
2. For the next sample: `!synmob` again from the same position. Do not call `setPos` on any mob.
3. If a mob died: it respawns by `!synmob`, not by the zone timer. Do not rely on the original spawn.
4. Release: `local N lock release` restores the database baseline.

## Acceptance

Both clients each hold one static mob, cast at it by the rules above, and one cast is captured on both sides in one session.

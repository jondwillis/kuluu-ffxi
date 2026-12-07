# Run sheet: fishing residual branches (release delay, server-set results, camera while reeling)

Author: survey-131d-w257, 2026-12-06. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Beads: kuluu-next-f6s0.29.20 (no Release for a server-set result), kuluu-next-dwfc.2.5 (per-result release table), kuluu-next-f6s0.29.21 (camera moves while reeling), kuluu-next-f6s0.29.22 (camera per preset survey).
Gap: craft "Release delay for rod break, monster and fsh7-9 results and other races".
Static evidence: [fishing-release-rule-survey-131d-w257-20261206.json](fishing-release-rule-survey-131d-w257-20261206.json).
Shared staging, input rules and measurement: [fishing-release-delay-runsheet-survey-131d-r23-20261205.md](fishing-release-delay-runsheet-survey-131d-r23-20261205.md). This sheet lists only what differs.
Pins: reference `4cb22de1` baseline, game `30261102_0`. Provider: `lsb` local slot.

## What the static evidence settles

- The reference sends Release (c2s 0x110 mode 4) when the result routine fsh2..fsh6 ends. It does not wait for fsh7..fsh9; it stops them.
- Result routine lengths at 60 Hz, identical for all 8 races: 58 4.867 s, 59 4.133 s, 60 4.133 s, 61 3.300 s, 62 2.733 s.
- A server-set result (58-62) during the fight goes directly to the release phase. The client sends no mode 3 first.
- Status 1-4 sends Release at once. Status 0 or 5-55 tears down with no Release.
- A natural 61 is cleared by the server at about 2.8 s, before fsh5 ends. The reference then sends no Release.
- Measured reference idle = routine + about 0.9 s for all five results.

So these branches need no trial: fsh7-9 release delay (none exists) and a full race grid (the data is race-independent). One race spot check is enough (Leg D).

## Leg 0: pre-check, no launch

1. `git log --oneline -5 -- kuluu-session/src/fishing.rs` and `grep -n "FINISH_SECS\|fn finish_delay\|fn on_phase" kuluu-session/src/fishing.rs`.
2. Record which of these are in the build:
   - 3b653fe20 (ROD_BREAK_FINISH_SECS 4.85), merged as 96a5f0e70. Needed for Leg A.
   - The f6s0.29.20 fix: `on_phase` accepts `Some(2..=6)` in `Fighting` (and `Waiting`). Needed for Leg B Kuluu side.
   - A 61 entry in `finish_delay` (about 3.75 s). Without it Leg B 61 is expected to read about 3.7 s against 4.1-4.2 s.
3. Build or pick the Kuluu executable. Record its sha256 and the HEAD it was built from. Copy it to a path no build touches; use `run-client.py --executable`.
4. Do not reuse `build/survey-131d-w236/kuluu-bin` (sha256 895d5bdb...). It predates 3b653fe20.

## Leg A: natural rod break (59), Kuluu re-trial

Reference cells exist: natural 59 idle 4.97-5.19 s (w225/w236). Only the Kuluu side needs a re-trial on a build at or after 96a5f0e70.
1. Shared staging (r23), Hume M, West Ronfaure bank, Willow rod 17391, Little Worm 17396, skill 48=200.
2. Rod fixture for 59: rod 17391 ranks 0 (w44: 5 rod breaks in about 120 casts). Revert after the leg.
3. Kuluu: `kuluu_fish_bot.py --left left --right right` under Standard, or `--left numpad4 --right numpad6` under Compact 2. Enter at fish_hp 0.
4. Measure result 59 to status 0 from agent `self_server_status`. Record the c2s 0x110 mode 4 time.
5. Expected: Kuluu 5.2-5.35 s (4.85 + turnaround 0.3-0.5). Matched if within 0.5 s of the reference 5.0 s mean. n of 3 or more.

## Leg B: server-set 59 and 61 mid-fight, both clients

Run the Kuluu side only after Leg 0 shows the f6s0.29.20 fix. Reference: 59 forced 4.78-5.34 s (n=4), 61 forced 4.10-4.21 s (n=2). Take one more reference 61 to reach n=3.
1. Real cast on each client. Wait for s2c 0x115 and status 57 (fight).
2. At 1.0 s into the fight: `!exec player:setAnimation(59)` (then 61 in a later cast). Open chat with `/`, then Backspace, before the typed `!` line. Keep the line under 130 bytes.
3. Press no keys after the inject.
4. Record per client: result status time, c2s 0x110 mode 4 time (reference packet tap; Kuluu agent or server log), status 0 time, fight HUD close time, chat line.
5. Expected reference: no c2s 0x110 mode 3 after the inject; mode 4 at about routine end (59 about 4.1 s, 61 about 3.3 s); idle at 59 about 5.0 s, 61 about 4.2 s.
6. Expected Kuluu after the fix: fight HUD closes at the result; Release; idle within 0.5 s of the reference. No mode 3 sent after the inject.
7. Kill monster spawns after a 61: `!exec for i=17186817,17186821 do local m=GetMobByID(i) if m then m:setHP(0) end end`.

## Leg C: natural monster (61), no-Release check

Rows already matched on timing (ref 2.84 s n=6, Kuluu 2.78 s n=10). This leg checks the packet contract only.
1. Fixture `fishing-stage` monster route: mobid 17186819, rarity 60000, areaid 1 ([synthetic-provider.md](synthetic-provider.md) "Forced fishing results").
2. Reference packet tap and Kuluu server-side packet log on. Cast until one natural 61 per client. Use `reference_fishing_arrow_clock.py --enter-after-zero-ms 1000` on the reference so Enter reaches the catch attempt; do not use `--enter-after-hook-ms` (it ends as 60).
3. Expected on both: status 61, then status 0 at about 2.8 s from the server, and no c2s 0x110 mode 4 after the 61.
4. If Kuluu sends mode 4 after a natural 61, file it under f6s0.29.20 as a needs-fix difference (packet, not timing).

## Leg D: one other-race spot check

The DATs predict identical delays. One spot check confirms the routine clock.
1. Galka (race 8) or Tarutaru (race 5) trial pair: `provision_trial_pair.py --race N` if the pool lacks one.
2. Run Leg B for 59 only, n=2 per client. Expected reference idle about 5.0 s, same as Hume M.
3. If the reference differs by more than 0.3 s from Hume M, record it and reopen the race clause of the gap.

## Leg E: camera while reeling, matched keys per preset

The w236 camera row compared different keys. The reference reeled with numpad6/numpad4 (arrow-clock default `--dir-keys`), most likely under its Compact 2 baseline. Kuluu reeled with ArrowLeft/ArrowRight under Standard, where the arrows are also camera yaw. Re-run with the same keys and the same Keyboard Size on both clients.

Camera reads: reference `scripts/reference_readback.py --sun` camera eye (read-only); Kuluu key-drive `world_input` `camera.chase_yaw`, `chase_pitch`, `chase_distance`. Sample about every 0.3 s from 5 s before the cast to 3 s after idle.

Reference Keyboard Size: option `keyboard_size` 0x42 (Full=0, Compact 1=1, Compact 2=2; default 2). Change it with Config > Misc. 2 (navigation rules in [input-bindings-runsheet-survey-131d-w253-20261206.md](input-bindings-runsheet-survey-131d-w253-20261206.md)). Capture the Misc. 2 frame before each sub-leg. Restore Compact 2 at the end.
Kuluu preset: Config > Misc. 2 Keyboard Size, or `keybinds.json`. Kuluu `Standard` maps to the reference Full layout.

| Sub-leg | Keyboard Size | Reel keys | Extra mid-fight input | Expected reference |
| --- | --- | --- | --- | --- |
| E1 | Compact 2 both | numpad4/numpad6 | ArrowLeft hold 0.5 s once | Eye still under reel input; ArrowLeft moves the eye, no reel score (gwz6, w98 w5-arrow-keys) |
| E2 | Full / Standard | first try numpad4/numpad6, then ArrowLeft/ArrowRight | none | Unobserved. Record which keys score (fishing_progress) and whether the eye moves |
| E3 | Compact 1 | ArrowLeft/ArrowRight | none | Unobserved. Record score and eye |

Per sub-leg, per client, one bite with c150 on the reference and the bot on Kuluu with the same key names. Record yaw and pitch before, min, max and after.
Also record Kuluu pitch with no up/down keys pressed. w236 saw pitch rise to 0.137 rad with only left/right input; its cause is open.

Decision for f6s0.29.21:
- If reference E2 reels on arrows and the eye stays still, the Kuluu fix is to stop camera yaw from reel-bound keys during the fight.
- If reference E2 reels only on numpad keys, the Kuluu fix is the Standard reel binding, not the camera system.
- E1 must stay matched after either fix: a non-reel camera key still moves the camera mid-fight.

## Evidence record and cleanup

Write `docs/fishing-paired-observations-<actor>-<date>.json` with the Leg 0 identities, fixtures, every sample, and rows with status and reason class.
Comment the path on dwfc.2.5 (Leg A, D), f6s0.29.20 (Leg B, C) and f6s0.29.21/f6s0.29.22 (Leg E).
Do not mark a row matched from a build that lacks the fix it tests, or from forced-against-natural pairs.
Cleanup: rod 17391 ranks and `fishing_mob` rarity/areaid reverted; reference Keyboard Size back to Compact 2 (capture it); Kuluu preset back to its starting value; `/shutdown` both clients; end only your own PIDs; `local N lock release`; `lease.py release --all`; `host_capacity.py release --actor <actor>`.

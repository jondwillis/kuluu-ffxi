# Lock hold run sheet: Adoulin Treasure Box open motion and Chacharoon result scenes

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-131d-r6, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`: the box, the events and the parameters come from overlays.
Server: one ephemeral local slot (`local any lock acquire`). Never the shared `server:lock` or `xi-trial`. Pins: reference `4cb22de1` baseline, game `30261102_0`.
Scorer: the coordinator. The runner writes `docs/lock-bundle-survey-131d-r6-paired-observations-<date>-<actor>.json` and comments on each Bead. It does not edit the scorecard or the census.
Earlier recipes: [9mxi sheet](lock-bundle-9mxi-runsheet-20261203.md) section Z8 (box), [43ya sheet](lock-bundle-43ya-runsheet-20261203.md) item 7 (Chacharoon),
[mixed2 sheet](lock-bundle-mixed2-runsheet-20261203.md) B9 rows 364 and 365.

## Members and compatibility

| Block | Bead | Gap quoted | Fixture | Zone |
| --- | --- | --- | --- | --- |
| B | kuluu-next-vjqy | "Adoulin notorious monsters: reward-box eligibility, opening and expiry" (motion only) | `adoulin-nm-box-ceizak-5005`, command `!synadoulinbox` | 261 Ceizak Battlegrounds |
| R | kuluu-next-r0hz | "Monster rearing: choose a creature and parenting style, then observe its growth" (owner `kuluu-next-f6s0.27.9`, fixture `kuluu-next-fczk`) | `mog-garden-chacharoon-1075` | 280 Mog Garden |

One slot serves both. Starting state: the baseline database, natural clock, both characters at any level 99 position. Neither block moves the clock or the weather. Both overlays are Lua files mounted into the map container, so they need one map restart after the slot stages them. The two blocks use different zones and different per-player variables (`synS`, B uses none), so they do not interfere. Run B first, then R.
Acceptance of the hold: B, the box opens and the event ends in both clients, with motion frames paired (eligibility, key use and expiry stay `unpaired (not producible)`). R, for each of the 13 presets, a record of whether the result scene draws a creature, a growth stage or an effect, in both clients.

## Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime`; `python3 scripts/host_capacity.py`.
   If the host is busy: `python3 scripts/host_capacity.py reserve --actor <actor> --pair --ttl 90m`; exit 75 means wait.
2. Build once with `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`. Do not rebuild while a client runs.
3. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note survey-131d-r6-box-chacharoon`, plus `reference-port:<port>` and a key-drive port. Renew with `--ttl 30m` at each block.
4. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 2h --note survey-131d-r6-box-chacharoon`. Note slot N, the ports and the baseline checksum line.
5. Restart the map once so both overlays and the `synadoulinbox` command load. Use the slot's compose project name that the acquire line prints:
   `docker compose -p <slot project> restart map`. Wait until the map answers (`python3 scripts/synthetic_provider.py local N status`). No client may be logged in during the restart.
   Check with `python3 scripts/synthetic_provider.py local N sql "SELECT 1"` and later by `!synadoulinbox` printing a reply (a missing command prints nothing).
6. Credentials: `python3 scripts/synthetic_provider.py local N creds <login>.json build/survey-131d-r6/creds/ref.json`, and the same for `nat.json`. Logins carry the `xs` prefix; take them from the pair lease and `local N creds`.
7. Read chars-before: `python3 scripts/synthetic_provider.py local N sql "SELECT charid,charname,pos_zone,pos_x,pos_y,pos_z,rot FROM chars WHERE charname IN (...)"`.
8. Launch with the printed `--server-ports`:
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials build/survey-131d-r6/creds/ref.json --character <ref char> --server-ports <ports>`.
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_UNFOCUSED_CONTINUOUS=1 python3 scripts/run-client.py --graphics-profile saved --menu-profile baseline --credentials build/survey-131d-r6/creds/nat.json --character <nat char> --server-ports <ports>`. Private HOME per Kuluu client.
   `FFXI_AGENT_LISTEN` is mandatory: without it `pair_drive` GM lines fail on the Kuluu side. After an unclean exit wait 90 s before relogin.

GM line rules: one line at a time, 3 s apart, every `!exec` under 115 bytes. Send with `python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`. Each character runs its own GM lines (the box command and `synS` act on the sender).

## Block B: Treasure Box open motion (kuluu-next-vjqy)

Command `synadoulinbox` (permission 4) places box actor 17846757 2.5 yalms in front of the sender, shows it, and adds Orvail Box Key 1065 if missing. Talk starts event 5005 with zero parameters (event DAT ROM9/5/58.DAT). The box is a single server actor, so run the reference first and the Kuluu client second, with the other parked in the same zone.

1. Both characters: `!zone 261` (the command refuses elsewhere). Wait for zone-in in both. Move the characters a few yalms apart.
2. Reference: `!synadoulinbox`. Read the chat reply `Box shown in front of you. Talk to it (event 5005).` Face the box (the command places it at the sender's heading).
3. Talk to the box in the reference (target it, then key `Enter`). Capture the opening motion with `scripts/capture_windows.py` at 30 fps for 5 s on saved graphics, plus the event start and end packets (`xi.packets.last(false,0x32)` and the event-end line). Record whether text, a menu or a reward appears (expected: no dialogue, event ends). (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
4. Reference: `!synadoulinbox off`. Reply `Box hidden.`
5. Kuluu: `!synadoulinbox`, face the box, Talk (event 5005). Same capture at 30 fps for 5 s; the agent socket `event_start` log records the event id and end. Then `!synadoulinbox off`.
6. Compare: open motion present, motion length, event end time, no dialogue. Eligibility, key use, zone re-check, expiry and rewards: record `unpaired (not producible)`.
   Style reference rows: `content: Shami's Trove Crate (452) and Chest (453) Talk: chest-open animation, no dialogue, event ends (synthetic provider)`.
7. Cleanup: `!synadoulinbox off` on both (one at a time), `!delitem 1065` on both. A `lock release` resets the database but not the running map, so the `off` is mandatory.

## Block R: Chacharoon result scenes, presets 6 to 18 (kuluu-next-r0hz)

Fixture `mog-garden-chacharoon-1075`: talk presets chosen by the per-player variable `synS`. Presets 1 to 5 are the menu round trip (already paired). Presets 6 to 18 start result scenes directly with zero parameters on the first actor 17924231:

| synS | Event | synS | Event | synS | Event |
| --- | --- | --- | --- | --- | --- |
| 6 | 2047 | 11 | 2055 | 16 | 2061 |
| 7 | 2048 | 12 | 2056 | 17 | 2066 |
| 8 | 2050 | 13 | 2057 | 18 | 2074 |
| 9 | 2051 | 14 | 2058 | | |
| 10 | 2052 | 15 | 2059 | | |

1. Both characters: `!pos -9 0.4 8 280` (Mog Garden, heading 0, one zone argument; wait for the zone-in). Chacharoon is actor 17924231. Park the Kuluu character once the reference runs a preset.
   **Required reveal (kuluu-next-rcdn):** the server hides every Mog Garden NPC at zone init (`xi.mog_garden.onInitialize` sets `DISAPPEAR` on all, then unhides only Green Thumb Moogle, Mog Dinghy and Porter Moogle). Chacharoon is absent on any fresh slot or after any map restart. After the zone-in, run on one character: `!exec for _, i in ipairs({17924231, 17924232}) do GetNPCByID(i):setStatus(xi.status.NORMAL) end`. Status is server-wide, so one run covers both clients, but a client already in the zone may need to leave and re-enter to draw her. Repeat after every map restart. Confirm she is listed (actor 17924231, index 135) before step 2.
2. For each N in 6 to 18, reference first: `!exec player:setLocalVar('synS',N)`; Talk Chacharoon 17924231; capture 3 frames at start, the middle and the end of the scene (`python3 scripts/pair_drive.py capture --out <abs dir>`), note the event end, and note whether a creature, a growth stage or an effect draws. Read back `printToPlayer` is not needed; the event id in `xi.packets.last(false,0x32)` proves the preset.
3. Repeat the same N in Kuluu (`scripts/slash_line.py kuluu ...`, Talk by `/target` then Enter; the agent `event_start` log gives the event id). Record the same four facts.
   If a scene does not end (stuck event), record the elapsed time, press Escape once, and note it; if the client hangs, relaunch after the 90 s wait, and mark the rest by number as not run.
4. Table per N: event id seen in each client, creature drawn (yes, no), growth stage visible, effect drawn, scene length in s, verdict (matched, different, unverified). A scene both clients draw as a black or empty screen is a valid finding.
5. Cleanup: `!exec player:setLocalVar('synS',0)` on both characters (zoning clears local variables too), leave zone 280 with `!zone 230` or the original `!pos`.

## Evidence JSON

`docs/lock-bundle-survey-131d-r6-paired-observations-<date>-<actor>.json`: identity (host, slot, ports, game, reference pin and app SHA, Kuluu commit and executable SHA, effective settings, pair), per block the readbacks, event ids and packets, frame paths, per-preset table (R), verdicts and causes for anything not run, cleanup readbacks and the `lock release` checksum line.

## Cleanup

1. Box off, key removed, `synS` reset, both characters back to chars-before.
2. Both clients `/shutdown` (SIGTERM an owned pid only after 45 s, record it). Confirm both sessions are gone.
3. `python3 scripts/synthetic_provider.py local N lock release`. Paste the checksum line.
4. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`.
5. Comment results on `kuluu-next-vjqy` and `kuluu-next-r0hz`.

## Not runnable yet

- Box eligibility, key use, zone re-check, expiry and rewards: server rules, retail-only residual.
- Chacharoon creature drawing needs server state (a creature, stars, growth). The presets give only zero parameters, so a scene that depends on parameters may differ from retail; record it as such.

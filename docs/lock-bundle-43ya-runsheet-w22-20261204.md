# Lock bundle kuluu-next-43ya run sheet, refresh: fellow and Mog Garden event overlays

Author: survey-runsheet-w22, 2026-12-04. File-only preparation. Nothing here was run. No client, lease or lock was used.
Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock image `3177d4f6` (LSB `73e01519`).
Bundle: `kuluu-next-43ya`. Scorer: the coordinator. Do not edit the scorecard or the gap file.
Write results to `docs/lock-bundle-43ya-paired-observations-<date>.json` and comment on each member Bead.
Base sheets: [43ya run sheet](lock-bundle-43ya-runsheet-20261203.md) (GM line table G01 to G30, fixture mount table, block tables)
and [leg B sheet](lock-bundle-43ya-legB-runsheet-20261204.md). This sheet lists only what is still unpaired after the holds of
2026-12-04 and gives the leg order and exact lines. G-numbers below are rows of the GM line table in the base sheet.
Prior evidence, do not repeat:
`docs/lock-bundle-43ya-paired-observations-survey-5ef9-w89-20261204.json` (furrow synS 1, net synS 1, flotsam synS 1),
`docs/lock-bundle-43ya-paired-observations-survey-a0a0-w17-20261204.json` (Rendezvous Point styles, headwear, fashion; Ajahkeem; first grove, first vein, pond dredger synS 1),
`docs/lock-bundle-9mxi-legG-paired-observations-20261204.json` (Chacharoon menu round trip with presets 1 and 3).

## 1. Open gaps that name this bundle in `needs` (scenario text, verbatim)

1. Mog Garden: gathering actors other than the first furrow (more furrows, groves, veins, pond dredger) and furrow Trade (leg 3, residual of leg 1 and 2)
2. Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result (legs 5; Trade half now needs `kuluu-next-17g0`, see section 3)
3. Mog Garden: flotsam item-in-p0 Posthaste query and shore state after collection (leg 6)
4. Monster rearing: choose a creature and parenting style, then observe its growth (leg 8)
5. Monster rearing: select, replace and stop Chacharoon’s cheer using shining stars (leg 7)
6. Mog Garden: furrow presets 2-8, grove, vein and pond Trade presets, and the second and later furrows, groves and veins (legs 1 to 4)

The Fellow Points gap is scored (2026-12-03, survey-4ce9-w52). The Rendezvous Point gaps were paired in survey-a0a0-w17. Optional tier B legs are in section 6.

## 2. Prerequisite check (repository state, 2026-12-04)

| Need | Exists | Where or owner |
| --- | --- | --- |
| Furrow overlay (3 actors) | yes | `scripts/synthetic-provider/fixtures/mog-garden-furrow-1012-1014/` |
| Grove overlay (8 actors, 4 files) | yes | `scripts/synthetic-provider/fixtures/mog-garden-grove-1017-1032/` |
| Vein overlay (8 actors, 4 files) | yes | `scripts/synthetic-provider/fixtures/mog-garden-vein-1041-1056/` |
| Pond Dredger overlay | yes | `scripts/synthetic-provider/fixtures/mog-garden-pond-dredger-1003/` |
| Coastal net overlay | yes | `scripts/synthetic-provider/fixtures/mog-garden-coastal-net-1005/` |
| Flotsam overlay | yes | `scripts/synthetic-provider/fixtures/mog-garden-flotsam-1065/` |
| Chacharoon overlay | yes | `scripts/synthetic-provider/fixtures/mog-garden-chacharoon-1075/` |
| Registry entries for all of the above | yes | `scripts/synthetic-provider/registry.json` (each fixture has presets and `limits`) |
| Kuluu NPC Trade driver | yes | agent `npc_trade` (named in `kuluu-next-17g0`) |
| Reference NPC Trade driver | NO | `kuluu-next-17g0` (open task, P3, from survey-a0a0-w24). Tried: chat `/trade`, text plus keys, Escape and Enter. No Trade window opened |
| Flotsam query 7413 (item in p0) | NO | synS 2 gives the same output as synS 1 in both clients. Parameter mapping unknown. Owner of the overlay: `kuluu-next-f6s0.24.21` (open). Comment added by this worker |
| Shore state after collection, catch result, creature growth, cheer result scenes 2047 to 2074 | NO | Need a server day-state the provider cannot produce. Fixture `limits` say so. Not a trial; the gap stays `partial` |
| Chacharoon cheer row (8616, 8617) | untested | Presets 1 and 3 do not reach it. Leg 7 tries synS 2, 4 and 5 and synU 1 to 3. If none reach it, the owner is `kuluu-next-f6s0.27.9` (overlay row hide mask) |

No new overlay or fixture is needed to run legs 1 to 3 and 7. Legs 4 and 5 (Trade) are blocked for the reference half only.

## 3. Bead changes by this worker

- Gap `Mog Garden: coastal fishing net bait and Trade 1004 lines and the catch result`: `needs` changed from `kuluu-next-43ya` to `kuluu-next-17g0`.
  Reason: the bait line is paired (survey-4ce9-w56); what remains (Trade 1004 synT 1 to 3 and the catch) cannot run without a reference Trade route.
  Bundle 43ya then holds five open gaps. Once `kuluu-next-17g0` closes, set `needs` back to `kuluu-next-43ya`.
- The Trade half of gap 6 (furrow, grove, vein and pond Trade presets) has the same blocker. Its Talk half is runnable now, so it keeps `needs` = `kuluu-next-43ya`.
  The coordinator may split the gap into a Talk gap and a Trade gap needing `kuluu-next-17g0`.
- No Bead is created. Reused: `kuluu-next-17g0` (reference Trade), `kuluu-next-f6s0.24.21` (overlay mechanism), `kuluu-next-f6s0.27.9` (Chacharoon owner).

## 4. Server and client commands (local slot)

Stop at `held by` or exit code 75. Touch no fixture before the lock holds.

    export BEADS_ACTOR=<actor>
    python3 scripts/hub_push.py --sync
    python3 scripts/host_capacity.py
    python3 scripts/cargo.py build
    python3 scripts/lease.py acquire --pool pair
    python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note kuluu-next-43ya
    python3 scripts/synthetic_provider.py local <N> creds <login>.json build/synthetic-provider/creds/ref.json
    python3 scripts/synthetic_provider.py local <N> creds <login>.json build/synthetic-provider/creds/nat.json
    python3 scripts/synthetic_provider.py local <N> sql "SELECT charid, charname, gmlevel FROM chars WHERE charname IN ('<ref>','<nat>')"
    python3 scripts/synthetic_provider.py local <N> place <ref> mog-garden-furrow-1012-1014
    python3 scripts/synthetic_provider.py local <N> place <nat> mog-garden-furrow-1012-1014
    mkdir -p "$HOME/Library/Application Support/kuluu"

`!exec` needs `gmlevel` 4 or more. Raise it offline if lower. `place` refuses an online character. Use the ports that acquire prints. Reference, then Kuluu:

    XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --reference-root reference/xi-on-anything --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports <ports>
    KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_AGENT_LISTEN=/tmp/<actor>.sock FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports <ports>

Do not pass `--server`. Record both PIDs, the Kuluu commit and the SHA-256 of `target/debug/kuluu`. Baseline profile, 1280x720, same settings in both clients.
End: reset every `syn*` variable to 0, stop each client by its own PID (`kill <pid>`, `kill -9 <pid>` after 10 s; never `pkill -f`), wait 45 s before a relaunch,
release the leases, `python3 scripts/synthetic_provider.py local <N> lock release`.

## 5. GM lines (3 s apart; every line under 130 bytes; byte counts are UTF-8)

| Row | Line | Bytes | Use |
| --- | --- | --- | --- |
| G02 | `!exec for i=17924128,17924150 do local n=GetNPCByID(i) if n then n:setStatus(0) end end` | 87 | Reveal every garden actor. Send once first, wait 5 s |
| G03 | `!pos 3 0.1 2.053 280` | 20 | Furrows (actor 17924128 at 5.136 0.1 2.053) |
| G04 | `!pos -12 0.5 0.9 280` | 20 | Groves 17924131 and 17924132 |
| G05 | `!pos 8 -1.6 17.7 280` | 20 | Mineral veins 17924139 and 17924140 |
| G06 | `!pos 0.5 1.0 11.889 280` | 23 | Pond Dredger 17924147 |
| G07 | `!pos 18 1.883 -28 280` | 21 | Coastal Fishing Net 17924149 |
| G08 | `!pos 10.722 1.5 -18.4 280` | 25 | Flotsam 17924150 |
| G09 | `!pos -9 0.4 8 280` | 17 | Chacharoon 17924231. 2026-12-04 w89: actor not in range here. Read `!pos` in the client and walk toward the actor |
| G10 | `!exec player:setLocalVar('synS',<N>)` | 34 | Talk preset N (one digit) |
| G11 | `!exec player:setLocalVar('synT',<N>)` | 34 | Trade preset N |
| G12 | `!exec player:setLocalVar('synU',<N>)` | 34 | Update reply preset N |
| G13 | `!additem 4096 4` | 15 | Trade stock (Kuluu half only until `kuluu-next-17g0` closes) |

`!pos` takes `x y z zone` and no heading. After `!pos` send the `synS` line again (a zone reload clears local variables) and read the chat log before the capture.
Reference chat lines can drop right after `!pos`. Reference targeting works for the first tries after a zone change; if it fails, send `!pos`, resend the preset, retry target and Enter with Escape between.

## 6. Legs in run order (one hold)

Both clients, same input, same order. Reference first. After G02 and the first `!pos`, send G10 for each row, Talk, capture a frame per prompt in both clients, cancel the query.
Reference packets: `xi.packets.last(false,0x32)`, `xi.packets.last(true,0x5b)`, `xi.packets.last(false,0x5c)` in a control-port `lua` call. Kuluu: frames plus `event_dialog` lines in its log.

| Leg | Gap number | Pose | Ordered inputs | Capture and evidence file names | Status |
| --- | --- | --- | --- | --- | --- |
| 1 Furrow Talk presets 2 to 8 | 6 | G03; Talk to 17924128 | G10 with 2, 3, 4, 5, 6, 7, 8, Talk each time; read rank line, stage line, time line (hours and minutes for 5400 s; minutes only for 1800 s) and the `What will you do?` rows | `furrow-s<N>-ref.png`, `furrow-s<N>-kul.png`, chat log text | runnable now. Preset 1 paired |
| 2 Grove and vein presets | 6 | G04 (grove 17924132); G05 (vein 17924139) | grove G10 with 2 to 5; vein G10 with 2, 3. Grove rows Prune / Multiple prunings / Nothing: choose Nothing. Vein: read the serum and last-excavation lines (7385, 7387, 7386) | `grove-s<N>-*.png`, `vein-s<N>-*.png` | runnable now. Preset 1 paired for both. Pond synS 2 (bait line) is paired for the net, not the pond: run G06 with G10 2 once |
| 3 Second and later actors | 1, 6 | furrow 17924129 and 17924128; grove 17924133; vein 17924140 | G10 with 1, Talk each. Compare the text with leg 1 and 2 rows for the first actor | `actor-<id>-*.png` | runnable now |
| 4 Trade presets | 6 | G03, G04, G05, G06 | G13 once. G11 with 1 to 4 (furrow), 1 and 2 (grove, vein), 1 to 3 (pond); trade the first item | Kuluu only until `kuluu-next-17g0` closes. Record the reference as `blocked`. `trade-<actor>-t<N>-kul.png` | BLOCKED (reference) |
| 5 Net Trade and catch | 2 | G07 | G11 with 1, 2, 3; G10 with 2 for the bait line (already paired) | as leg 4 | BLOCKED (reference). Catch result not producible |
| 6 Flotsam item in p0 | 3 | G08 | G10 with 2 (p0 item 4466); Talk; look for query 7413 `Posthaste` / `Wait`. Both clients showed no query on 2026-12-03 | `flotsam-s2-*.png` | one more try only if the mapping of p0 is learned first. Comment on `kuluu-next-f6s0.24.21`. Shore state after collection is not producible |
| 7 Chacharoon cheer | 5 | G09 (walk until the actor is in range) | G10 with 2, then 4, then 5, Talk each time and read the rows for the cheer row (event 8616, then rank 8617). When a row appears: choose it, G12 with 1, 2, 3 in turn, read `xi.packets.last(false,0x5c)` | `chach-s<N>-*.png` | runnable. If no row shows, record `not reachable` and name `kuluu-next-f6s0.27.9` |
| 8 Chacharoon growth | 4 | G09 | Talk with G10 1, read the creature and parenting rows (already paired by 9mxi leg G) | none new | growth not producible. Treat the gap as `partial`; no trial in this hold |

Cleanup: G10, G11 and G12 with 0 on each character.

Order rationale: legs 1 to 3 use one `!pos` set per actor group (furrow, grove, vein, pond), so walk once per group. Leg 7 last because the actor needs a walk.
Estimated hold: about 90 minutes for legs 1 to 3 and 7. Request `--ttl 3h`.

Optional tier B legs (no gap; members `kuluu-next-f6s0.27.15.2` and `kuluu-next-f6s0.27.51.2`): other-city Rendezvous Points and the Z102 speech Type 2 chat mode,
rows G14 to G31 of the base sheet. Run them after leg 7 only if time remains.

## 7. Result record

Per leg: gap number, preset, both identities (host, slot, Kuluu commit and SHA-256, reference pin, game hash), effective settings, frame names, text read from the chat log,
verdict (matched, different, unpaired, blocked) with a reason class for each difference. Comment the result path on the member Beads
(`kuluu-next-f6s0.24.15`, `kuluu-next-f6s0.24.8`, `kuluu-next-f6s0.27.9`) and on `kuluu-next-43ya`.

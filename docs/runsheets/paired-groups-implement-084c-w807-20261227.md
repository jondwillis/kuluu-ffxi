# Unrun paired groups: six one-session sheets

Author: implement-084c-w807, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Reference pin `4cb22de1`, game `30261102_0`, baseline profile, 1280x720. Kuluu `--menu-profile baseline`.
Sources: the P3 audit (`implement-084c-w771`, groups 4, 6, 7, 8), the P4 audit (`implement-084c-w779`, groups 1 and 2),
and the four event fixtures of `event-overlay-batch-implement-084c-w782-20261227.md`.
That w782 sheet is on `implement-084c-stage39`. It is not on `main`.

Most cases already have inputs in a `survey-b64a` sheet. This file does not repeat them. It groups them by server,
gives the deltas and corrections, and adds inputs where no sheet has them.

## Contents

- [Before dispatch](#before-dispatch)
- [Tolerance and stored halves](#tolerance-and-stored-halves)
- [Sheet 1: two clients in Southern San d'Oria](#sheet-1-two-clients-in-southern-san-doria)
- [Sheet 2: West Ronfaure lease](#sheet-2-west-ronfaure-lease)
- [Sheet 3: solo, shared server](#sheet-3-solo-shared-server)
- [Sheet 4: camera, ferry and floor](#sheet-4-camera-ferry-and-floor)
- [Sheet 5: private database](#sheet-5-private-database)
- [Sheet 6: event overlays](#sheet-6-event-overlays)
- [Cannot run yet, or needs a special host](#cannot-run-yet-or-needs-a-special-host)
- [Dropped Beads](#dropped-beads)

## Before dispatch

- `survey-b64a` workers are active and own the sheets cited below. Run `bd show <id>` for every Bead first. Skip a claimed one.
- Short names: W14 = `gap-two-client-survey-b64a-w14`, W16S = `gap-shared-server-survey-b64a-w16`,
  W16T = `gap-solo-town-survey-b64a-w16`, W16L = `gap-local-server-survey-b64a-w16`,
  W9T = `gap-open-transport-survey-b64a-w9`, W782 = `event-overlay-batch-implement-084c-w782`. All are `docs/runsheets/<name>-2026122*.md`.
- Follow the "Common steps" of the cited sheet. Claim the Beads, lease the pair and snapshot every row that you stage.
- Scorecard: each case names its family and the gap scenario by a short form. Score with `scripts/scorecard_store.py set`.
  Read the full scenario text in `docs/feature-census-gaps/<family>.json`.

| Sheet | Server | Cases | Beads | Clients (reference + Kuluu + headless) |
| --- | --- | --- | --- | --- |
| 1 | shared | 4 | 4 | 1 + 1 + 1 |
| 2 | shared, `zone:100` lease | 5 | 3 | 1 + 1 + 0 |
| 3 | shared | 4 | 4 | 1 + 1 + 0 |
| 4 | shared, quiet host | 3 | 3 | 1 + 1 + 0 |
| 5 | local, `--why db` | 2 | 2 | 1 + 1 + 0 |
| 6 | local, `--why overlay` | 8 | 4 | 1 + 1 + 0 |

## Tolerance and stored halves

- Rows, order, default row, text, channel and whether a thing draws: exact.
- Sent packet bytes that carry a choice or an identity: exact.
- Times, distances and sizes: within 10 percent of the reference. A label change instant: within one sample (0.5 s).
- Every case is paired unless its "Stored" cell says `Kuluu only`.

## Sheet 1: two clients in Southern San d'Oria

Shared server. Any leased pair, any race and job. Stage order: linkshell, then party.
W14 section B gives the linkshell staging (items 512, 513, 514, 515; slot 16 is No.1, slot 17 is No.2).

| Id | Bead, scorecard family and gap | Inputs | Expected reading | Stored |
| --- | --- | --- | --- | --- |
| 1a | `kuluu-next-qml0`, communication, New Linkshell row dimming | W14 B1, three cases | Reference unknown. A shell in No.1 dims the row (observed, `artifacts/linkshell-568a`). Record dim or not for each case. | none for these cases |
| 1b | `kuluu-next-mwmc.3.8`, communication, No.2 Link List member menu | W14 B2 | Reference unknown. Kuluu offers only Tell on No.2. Record rows per rank and the `0x071` and `0x077` bytes. | none |
| 1c | `kuluu-next-ucg3.14`, hud, party frame job icon slot | W14 C1. Jobs: two different main jobs, so the icons differ | Kuluu draws placeholder text. Record slot content, position and size (`ink_metrics.py`). | none |
| 1d | `kuluu-next-f6s0.24.20`, mog-house, visit with Open Mog off | W14 C2 (two branches) | Off gives no host row. The bit-only branch prints the zone's "house not open" text (`moghouse.lua`, unobserved). | none |

- The third client (headless) serves only the Pearlsack-holder case of 1b (`scripts/headless_partner.py`). Skip it when no slot is free.
- 1c also asks whether the icon hides with the job column off. No sheet names that setting. Record it as open if you do not find it.

## Sheet 2: West Ronfaure lease

`BEADS_ACTOR=<A> python3 scripts/lease.py acquire zone:100 --ttl 30m --note kuluu-next-f6s0.35.13`. Stand at `!pos 147 -49.7 116 100`.
On exit 3, use a local server with `--why zone-busy`. Case 2e is in zone 236 and needs no lease.

| Id | Bead, scorecard family and gap | Characters and inputs | Expected reading | Stored |
| --- | --- | --- | --- | --- |
| 2a | `kuluu-next-p9lu`, vendor, held target during a shop window | Any job. `!mobhere 17186880`, `pair_drive.py hold-mob 17186880 X Y Z`, target it. `!exec xi.shop.general(player, {{4096, 10}})`. Read `target.id`, then close the shop and read it again. | Kuluu cleared the target (w56). The reference keeps it, from a trial note only. | none |
| 2b | `kuluu-next-f6s0.35.13`, status, petrified pose | Two characters; each takes the skill once while the other watches. Engage, then `!exec GetMobByID(17186880):useMobAbility(648,player)`. Capture 3 s petrified and through release (Stona or wear-off), own and remote. | Seen once: the pose freezes, no grey tint. Kuluu has no status freeze. Status-only effect 7 is already matched and does not freeze; do not redo it. | pose note only, frames absent; pair it |
| 2c | `kuluu-next-rvly.37`, hud, target and pet dots | `!changejob SMN 75`, `!addspell 296`, summon Carbuncle. Target a PC, then the held mob. Capture the compass in each state. | Kuluu tints: pet yellow, party magenta, mob red, no target tint. All four are unobserved in the reference. | none |
| 2d | `kuluu-next-rvly.37`, hud, mob dot range as NIN | `!changejob NIN 75`, then `!changejob WAR 75` with `!changesjob THF 37`. Open and close the map after each change. Hold the mob; stand 26, 30, 34 and 38 yalm from it. | Kuluu: NIN draws to 36 yalm, THF to 28.8. The reference was not observed with NIN. | none |
| 2e | `kuluu-next-rvly.37`, hud, compass vertical gate | W16T D2, zone 236 | Unknown. Record which dots draw and their alpha. | none |

- 2a corrects W16S C1: its stock `{4096, 0}` fails, because `xi.shop.general` reads a list of `{item, price}` pairs.
- 2b: `17186880` is a Forest Hare. Re-stage NO_MOVE and unkillable after any map restart.
- 2d: choose flat ground. A large height difference meets the gate of 2e.

## Sheet 3: solo, shared server

One pair. Each case restores job, position and rows before the next.

| Id | Bead, scorecard family and gap | Characters and inputs | Expected reading | Stored |
| --- | --- | --- | --- | --- |
| 3a | `kuluu-next-f6s0.49`, status, label hour form | `!addeffect PROTECT 10 5430` on each; sample 40 s across 5400 s left. Then `!addeffect PROTECT 10 3630`; sample 40 s across 3600 s. Tap the expiry: `reference_packet_tap.py --port <ref> install --direction s2c --ids 0x063 --payload`. | Kuluu rounds hours to nearest: `2h` to `1h` below 5400 s, then `1h` to `59m` below 3600 s. Reference unknown. The 2m, 60 s and minute instants are matched; skip W9 A3. | `1h` on Light Arts is a note only; pair it |
| 3b | `kuluu-next-f6s0.24.35`, mog-house, Remodel list | Own house, second floor open. W16S D, row "Remodel list residual": No changes; No at "Make changes?"; row while the house is open; cursor on reopen; c2s `0x0CB` Param1. | Kuluu returns to the Moogle menu, returns to the list, dims the row, and sends Param1 0. All chosen without observation. | none |
| 3c | `kuluu-next-f6s0.24.17`, mog-house, Nomad Moogle services | W16S A4: `!pos 17 -15.7 58 249`, any job with a support job | Reference unknown. Root rows are matched; do not rescore them. | root rows only |
| 3d | `kuluu-next-dwfc.4.40`, combat, Light Shot same race | Hume male (race 1) COR 99, Troll Gun, Light Card 2182, La Theine (102). `/ja "Light Shot" <t>` on an awake mob, 3 casts, 30 FPS or more, from the back. | Gun gone 2.60 to 2.76 s after the sword hide; empty-hands gap 0.35 to 0.45 s. | `Kuluu only`: values on `kuluu-next-dwfc.4.38` and the re-read note |

- 3b: the sixth point of the Bead (row without the second floor) is matched by the `kuluu-next-f6s0.24.6` row. Do not run it.
- 3d: the frames of the reference half (`artifacts/survey-19ec-cor1/capB3`) are not on this host. Use the recorded values.
  W16S B3 asks for two Hume males; the reference half is not needed again. All sampled zone 102 mobs were asleep in w68.
  Move a mob only under `zone:102`. A full 30-slot bag makes `!additem` fail: `!exec player:changeContainerSize(0, 50)`.

## Sheet 4: camera, ferry and floor

Shared server. Start only at load under 8 with both clients at 29 FPS or more. `--timing` on both launchers.

| Id | Bead, scorecard family and row | Characters and inputs | Expected reading | Stored |
| --- | --- | --- | --- | --- |
| 4a | `kuluu-next-wws.34`, movement, "Camera rest distance after a wall stop in Selbina (22.9, 82.5)" | Hume male pair, zone 248. `!exec player:setPos(18,-14.56,92,56)`, wait 5 s, `numpad8` 3.0 s, `numpad4` 2.3 s, still 9 s. Repeat until each client has 5 stops within 0.3 yalm. Log eye azimuth and distance. | Near is under 1.6 yalm. At one azimuth, rest distance agrees within 10 percent and the near share agrees. | numbers in `docs/camera-wall-stop-rest-distance-implement-d433-w149-20261226.json`; too few at one hold; pair it |
| 4b | `kuluu-next-f6s0.30.21`, world-render, docked ferry wake | W9T T2: arrive 60 s or more after docking, `!pos 46 1.04 -47.5 248`, look-rot 121, one frame a second for 40 s | Kuluu draws foam from about 18 to 24 s. Reference unknown. | none |
| 4c | `kuluu-next-w7r7.169`, no row | Zone 105. `!pos` to (-701, 116) then (-700, 116), height about -15, and `!hp 0`. Read the local actor x, z and stored normal in both clients. | Reference 2.9 degrees at both, or the point is off the edge. Kuluu emulation gives 39.5 at (-700, 116). | none |

- 4a: expect about one useful stop in four runs.
- 4b: the shared server runs the ferry. Times are in the W9T schedule. A transport hold that runs W9T can take this case.
- 4c: no committed tool reads actor `+0xD4` and `+0x160`. It needs a one-off read through the control port `lua` action
  (`xi.memory`, as in `scripts/reference_menu.py`). Run it last, or skip it.

## Sheet 5: private database

`BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why db --from trial`.

| Id | Bead, scorecard family and gap | Inputs | Expected reading | Stored |
| --- | --- | --- | --- | --- |
| 5a | `kuluu-next-8k3`, delivery, two quick entries and a missing reply | W14 D5, with the map-link launch lines of W16L "Hold 2". One proxy serves one client: run the reference, restart the proxy, run Kuluu. Missing reply: `fault_proxy.py ctl --sock /tmp/fp-<A>.sock --blackhole s2c 8`, then 60. | Kuluu keeps one request in flight, newest waiting wins, 5 s deadline. Record c2s order, text and give-up time. | none |
| 5b | `kuluu-next-1yjl.83`, communication, `/lsmes` month names | W14 F1, January to October | Format `text (2026, Dec. 15 7:32:32)`. Kuluu month names for these ten are guesses. | Nov. and Dec. only; skip them |

- 5a: the blackhole argument is in seconds. It drops all server traffic for that time, so keep the session in mind.
- 5a: run 5b first. The proxy changes `zone_settings` for the whole private database.

## Sheet 6: event overlays

Label each result `synthetic provider (not LSB-produced behaviour)`.
`BEADS_ACTOR=<A> python3 scripts/synthetic_provider.py local any lock acquire --why overlay --zones 230,235,237 --from trial`.
Characters Surveythrr (reference) and Surveythrn (Kuluu), private copies. Surveythrr was saved in zone 261:
move it with `local <N> place Surveythrr <fixture>` before login.

| Id | Bead | W782 rows | Fixture and first position | Expected reading | Stored |
| --- | --- | --- | --- | --- | --- |
| 6a | `kuluu-next-f6s0.27.54` | E1, E2 | `elite-training-bastok-markets-694-695`, zone 235 | `Ask about which? (100 pt.)` (15245); the 15248 prize list; same rows, order and default | trap lines only |
| 6b | `kuluu-next-f6s0.27.55` | S1 | `smithy-moogle-talk-1057`, zone 237 | First trade: 11506, then every line of 11507 to 11524 | first two lines, both 1059 branches |
| 6c | `kuluu-next-f6s0.28.17.1` | R1, R2, R3, R4 | `erudite-moogle-talk-3637-3638`, zone 230 | Lines 16732 to 16747; 16767; 16769; reply, new star and lower balance | some chat lines and lists |
| 6d | `kuluu-next-f6s0.28.19` | T1 | `curator-moogle-talk-1061`, zone 237 | Trade opens the 1061 list; the bag does not change | Talk and Trade start 1061 |

- 6a: after each map start run `!exec GetNPCByID(17740021):setPos(-292,-12,-76,0)`, then `:setUntargetable(false)`, then `:setStatus(0)`.
  Set `synE` 695 and `synP1` 100. The `setUntargetable` step has not been tried.
- 6c: run the registry `event_actor_commands` (actor 17719720) after each map start. Issue a second in-zone `!pos` to fix the height.
- 6b: the fixture cycles on each trade. Use the first trade of a fresh zone-in in each client.

## Cannot run yet, or needs a special host

| Case | Reason |
| --- | --- |
| `kuluu-next-zdd.7.4` delayed search comment (W14 F2) | The lobby tells the client the search port. `run-reference.py --server-ports` takes auth, data and view only, so no flag routes the reference search link through a proxy. Unchecked: which search server a reference on a private slot reaches. |
| `kuluu-next-zdd.7.4` plugin omission check | It needs a build with `PlayerCommentPlugin` left out of `provider_menu.rs`. No build in this lane. The 40-character re-compare is done: `kuluu-next-zdd.7.14` passed it (w575). |
| `kuluu-next-w7r7.169` | No committed reader for the two actor fields (4c). |
| `kuluu-next-wws.34`, `.f6s0.30.21` | Quiet host (sheet 4). |
| `kuluu-next-mwmc.3.8`, Pearlsack-holder branch | Third client. |

No case here needs a focused window.

## Dropped Beads

| Reason | Beads |
| --- | --- |
| Held by `survey-b64a-w*` | `zdd.29.39`, `f6s0.28.3`, `f6s0.28.23`, `bls`, `maa`, `vl4f`, `zdd.110`, `oloio`, `dwfc.15`, `fk50.157` |
| Held by `implement-d433` | `f6s0.30.20` |
| Closed | `29v`, `f6s0.29.9`, `f6s0.52`, `fk50.87` |

W14 A1 (`29v`) and A2 (`fk50.87`) still list closed Beads.

# Provider gap staging recipes (2026-12-02)

Survey desk pass by `survey-485f-h83`. Scope: open census gaps in the provider fixture groups.
Goal: give the next lock-server holder a runnable recipe for each gap, or a stated retail-only reason.

## Provenance

| Item | Value |
|---|---|
| Reference pin | `reference/xi-on-anything` 4cb22de |
| Game | 30261102_0 |
| Recomp evidence | `build/reference-november/generated/all/funcs_010.c` (0x00D handler `f_10099ae0_body`) |
| LSB server | `vendor/server` 73e015192696e3208d0e3af46215db8fc79fb49c (2026-10-19) |
| Registry | `scripts/synthetic-provider/registry.json` at f5187829 |
| Gap list | `docs/feature-census-gaps.json` at f5187829, open gaps from `scripts/next_batch.py` |
| Host | Kuluu desk host, static reading only |

No client was launched. No lease was taken. No server state changed.

Files read:

- `docs/synthetic-provider.md`, `docs/feature-census.md`, `.agents/skills/bead-cycle/SKILL.md`
- `docs/conflict-nameplate-colour-research-20261202.md`, `docs/conflict-nameplate-paired-observations-20261202.json` (via the f6s0.27.2.11 comments)
- `docs/adventuring-fellow-points-summon-research-20261202.md`, `docs/fellow-marker-fixtures-zz72-20261202.md`, `docs/fellow-marker-lock-paired-observations-zz73-20261202.json`
- `docs/network-indicator-research-20261202.md` (lines 141-182)
- `docs/geas-fete-research-20261202.md`, `docs/orvail-odyssey-segment-research-20261202.md`
- `docs/pol-stub-handle-research-20261202.md`, `scripts/pol-stub/*`, `docs/lobby-expansion-notices-research-20261202.md`
- `docs/trial-staging-recipes-20261201.json`
- `vendor/server/sql/item_usable.sql:2662`, `item_equipment.sql:4567`, `item_basic.sql:12537` (Signal Pearl rows)
- `vendor/server/src/map/zone_entities.cpp:223` (TYPE_FELLOW spawn commented out)
- `ffxi-proto/src/decode/entity.rs` (0x00D flag word names only)
- Beads: the owner Bead of each gap, the lock bundles listed below, and their `tracks` lists.

## Lock bundles

| Bundle | Purpose |
|---|---|
| kuluu-next-2xn8 | lobby and World Pass |
| kuluu-next-vw15 | server clock and rankings |
| kuluu-next-yzry | combat log |
| kuluu-next-8nbt | time and weather lighting (in progress, held by implement-d353-water; not changed) |
| kuluu-next-43ya | fellow and Mog Garden |
| kuluu-next-9mxi | event-overlay NPCs |
| kuluu-next-ak76 | packet injection |
| kuluu-next-4y3c | content fixtures |
| kuluu-next-jo28 | 0x075 HUD |

## Per-gap routes

Route codes: **covered** = a current recipe exists on a bundle member. **(1)** server module or GM staging.
**(2)** event overlay or packet injection. **(3)** retail-only.

| Gap | Scenario (short) | Group | Owner | Route | Runnable Bead and bundle |
|---|---|---|---|---|---|
| 150 | National Chocobo Races | chocobo-racing-synthetic | f6s0.27.8 | covered | f6s0.27.8, f6s0.27.8.1 in 9mxi |
| 160 | Mog House Orchestrion | mog-house-furnished | zm81.14 | covered (xi-trial, no lock) | `mog-house-orchestrion` in `docs/trial-staging-recipes-20261201.json` |
| 220 | Ballista match | unsupported-content-provider | f6s0.27.2.2 | covered | f6s0.27.2.2 in ak76 |
| 221 | Besieged announcements and gauges | unsupported-content-provider | f6s0.27.60 | covered | f6s0.27.60 in 4y3c |
| 222 | Campaign battle | unsupported-content-provider | f6s0.27.61 | covered | `camp-0x071-z00/z13/hdr` and `campaign-battle-lines-82` in 4y3c |
| 223 | Delve, Skirmish, Coalition | unsupported-content-provider | f6s0.27.59 | covered | `coalition-task-delegator-2007`, `delve-forri-porri-7600`, `skirmish-ornery-dhole-7599` in 4y3c |
| 227 | Maze Monger | unsupported-content-provider | f6s0.27.58 | covered | `maze-0x0ad-vouchers-runes` and `maze-picker-shopfront-20001` in 4y3c |
| 231 | Odyssey, Sortie, Domain Invasion gauges | unsupported-content-provider | f6s0.27.64 | covered | f6s0.27.64 in jo28 |
| 272 | Lobby expansion notices | session-account-service | f6s0.32.3 | covered | f6s0.32.13 in 2xn8 |
| 286 | Conflict nameplate colours | trial-allegiance-staging | f6s0.27.2 | **(2)** packet injection | f6s0.27.2.11 added to ak76 |
| 294 | Master Level Sync | retail-only-content | f6s0.27.2 | covered (ran 2026-11-30) | jo28 |
| 304 | NPC title selection | event-dialogue | yxn4.29 | covered | yxn4.29 in 9mxi |
| 313 | Trust Ascension Faith Points | retail-only-content | f6s0.27.2.5 | covered | f6s0.27.2.5 in ak76 and 4y3c |
| 368 | Odyssey Mog Segment award | unsupported-content-provider | f6s0.27.10 | covered, plus **(3)** for line 7249 | jo28 |
| 375 | Ballista Scout, Sprint, Rook | unsupported-content-provider | f6s0.27.2.2 | covered | ak76 |
| 377 | Brenner Flamme and burners | brenner-provider | f6s0.27.12.1 | covered | ak76 |
| 385 | Venture Roll | npc-minigames | f6s0.27.13 | covered | 9mxi |
| 394 | Airship timetable attendants | transport-schedules | f6s0.30.6 | covered | f6s0.30.6 in vw15 (held by survey-uncharted95) |
| 398 | Gold World Pass | gold-world-pass | f6s0.32.5 | covered | 2xn8 plus xi-trial recipe |
| 411 | Fellow combat style | fellow-provider | f6s0.27.15 | covered | 43ya |
| 412 | Fellow headwear | fellow-provider | f6s0.27.15 | covered | 43ya |
| 440 | Geas Fete admission, encounter, rewards | escha-provider | f6s0.27.18 | covered | f6s0.27.18, f6s0.27.18.1 in 9mxi |
| 441 | Escha Vorseal | escha-provider | f6s0.27.17 | covered | 9mxi (held by survey-uncharted95) |
| 442 | Domain Invasion elvorseal | escha-provider | f6s0.27.16 | covered | jo28 |
| 488 | Fellow Points exchange | fellow-provider | f6s0.27.51 | covered | 43ya |
| 489 | Fellow summon and Allied Tag refusal | fellow-provider | f6s0.27.2 | covered for **(2)**, plus **(3)** for the refusal | f6s0.27.2.7 in 43ya |
| 497 | Temenos ??? marker colour | update-specific-zones | fk50.46 | covered | ak76 (held by survey-uncharted95) |
| 498 | Besieged Level 12 beastmen | unsupported-content-provider | f6s0.27.60 | covered | 4y3c |
| 501 | Trust Ascension alter ego points | retail-only-content | f6s0.27.70 | covered | f6s0.27.70.6 in ak76 |
| 512 | POL handle association | lobby-roster (POL stub) | f6s0.32.1 | covered | f6s0.32.1.2 in 2xn8 |
| 515 | Orvail Box Key | vendor-exchange-synthetic | f6s0.28.14 | covered | 9mxi |
| 526 | Vana'Bout | quest-progression | f6s0.21.4 | covered | f6s0.21.4.2 in ak76 |
| 529 | Erudite Moogle | vendor-exchange-synthetic | f6s0.28.17 | covered | 9mxi |
| 531 | Mog Cowboy | vendor-exchange-synthetic | f6s0.28.18 | covered | 9mxi |
| 545 | Ancestry Moogle | vendor-exchange-synthetic | f6s0.28.22 | covered | 9mxi (held by survey-uncharted95) |
| 571 | Check window Ballista chevrons | unsupported-content-provider | f6s0.27.2 | covered | f6s0.27.2.6 in ak76 |
| 572 | Network percentage under loss and delay | network-private-proxy | ucg3.19 | **(1)** private backend plus proxy | ucg3.19.3 added to ak76 |
| 576 | Valentine decorations and NPCs | seasonal-event-provider | f6s0.27.1 | **(1)** GM staging | new f6s0.27.1.1 added to 9mxi |
| 597 | Fellow speech lines | fellow-provider | f6s0.27.51.2 | covered | 43ya |
| 598 | Fellow Points recall row | fellow-provider | f6s0.27.51.1 | covered | 43ya |
| 599 | Fellow party refusal lines | fellow-provider | f6s0.27.2 | covered | 43ya |

## Gap 286: Conflict nameplate colours (route 2, packet injection)

The xi-trial part is paired (97f90558). Lock-server steps remain: allegiance 0x20..0x2B, value 7 (D6),
BallistaInfo, and the seeking flag with a team allegiance. The live server cannot set these.

### Recomp inputs (pin 4cb22de)

- Allegiance: packet byte 0x29, Flags3 bits 8..15. Written only when SendFlg bit 0x04 is set.
- BallistaInfo: packet byte 0x32. `0x10099cf0: mov dl, byte ptr [esi + 0x32]`, then `0x10099d02: mov byte ptr [ecx + 0x294], dl`.
  It is written on every update that is not a despawn.
- Seeking: actor `0x124` bit 0x100000 comes from packet u32 at 0x20 bit 11 (`0x1009a28d..0x1009a2b3`).
  Kuluu names this bit `Flags1.lfg`. Actor bit 0x200000 comes from u32 at 0x24 bit 31 (`0x1009a2b9..0x1009a2df`).
- Colour and glyph rules: research doc sections F5 and F6.

### Prerequisite: registry fixtures

`!inject` needs one registry fixture per packet, and the registry has no templating.
Before the trial, add these `packet-injection` fixtures with owner `kuluu-next-f6s0.27.2.11` and lock bundle `kuluu-next-ak76`.
Copy the layout of `ballista-0x00d-self-gatebreach-on-team3`.

Common fields for every fixture (s2c 0x00D, size 124):

| Offset | Type | Field | Value |
|---|---|---|---|
| 4 | u32 | UniqueNo of the **remote** character | char id of the remote |
| 8 | u16 | ActIndex of the remote | read from the observer capture after login |
| 10 | u8 | SendFlg | 4 (General block only) |
| 30 | u8 | HP percent | 100 |

Read the remote ActIndex from the reference control port (`game.entity(<idx>,'ServerId')`) or from Kuluu `entity_upserted`.

| Fixture id (proposed) | Flags1 u32 @32 | Flags3 u32 @40 | BallistaInfo u8 @50 | Expected colour row | Expected primary glyph |
|---|---|---|---|---|---|
| `nameplate-0x00d-remote-alleg-0x20` | 0 | 0x2000 | 0 | 18 | 0xA6 |
| `nameplate-0x00d-remote-alleg-0x21` | 0 | 0x2100 | 0 | 19 | 0xA7 |
| `nameplate-0x00d-remote-alleg-0x28` | 0 | 0x2800 | 0 | 0 (plain PC) | default PC glyph |
| `nameplate-0x00d-remote-alleg-7` | 0 | 0x0700 | 0 | previous row kept (D6) | seed glyph (type 0) |
| `nameplate-0x00d-remote-alleg6-bi0` | 0 | 0x0600 | 0 | 22 | 0xA4 (control) |
| `nameplate-0x00d-remote-alleg6-bi1` .. `-bi7` | 0 | 0x0600 | 1..7 | 18, 19, 20, 21, 22, 21, 22 | 0x9E, 0x9F, 0xA0, 0xA3, 0xA4, 0xA5 or 0xA3, 0xA5 or 0xA4 |
| `nameplate-0x00d-remote-alleg2-seek` | 0x800 | 0x0200 | 0 | 18 (team beats seeking) | 0x9E primary, seeking secondary (D8) |

Base allegiance 6 makes BallistaInfo 1..4 differ from the base colour and glyph.
BallistaInfo only applies when allegiance is in 2..0x63 and not in 0x28..0x2B.
Expected values are the static prediction, not observations.

### Steps

1. `BEADS_ACTOR=<holder> python3 scripts/synthetic_provider.py lock acquire`. Lease two lock accounts. Stop on "held by".
2. Log in both characters to one zone, in view. Do not zone after staging.
3. Stage the server allegiance so normal updates agree: `!setallegiance 6 <remote>`.
   For the 0x20, 0x21, 0x28 and 7 rows, also capture the remote with `!setallegiance 3 <remote>` first. This gives the D6 "previous colour".
4. Keep the remote still. A real General update restores the server allegiance. Any update clears BallistaInfo.
5. On the observer, inject each fixture: `python3 scripts/synthetic_provider.py inject-command <id>`, then type the printed `!inject` line.
   Capture the remote nameplate within 2 s. Re-inject if a real update arrives first.
6. Run the same sequence with the Kuluu observer. `!inject` sends only to the character who types it.
7. Also record the target window name colour with the remote targeted, and the minimap dot colour (open questions).
8. Restore `!setallegiance 1 <remote>` and `!setallegiance 1 <observer>`. Run `lock release`.

Output: extend `docs/conflict-nameplate-paired-observations-<date>.json` with one row per fixture.

## Gap 489: Adventuring Fellow summon and Allied Tag refusal (route 2 plus route 3)

Split the gap:

| Part | Route | Reason |
|---|---|---|
| Fellow actor spawn presentation | (2) packet injection | LSB has no fellow entity: `zone_entities.cpp:223` comments out TYPE_FELLOW. |
| Signal Pearl use, client side | (1) GM staging on the lock server | LSB has the item rows. It has no item script. |
| Allied Tag refusal message id | (3) retail-only | The server chooses the message. LSB has no ALLIED_TAGS logic. The pinned DATs hold no fellow-specific refusal text. |
| Eligible past-area list | (3) retail-only | Server-side rule; not in the client. |

LSB rows for Signal Pearl 14810: usable (activation 3 s, 1 charge, use delay 10 s, reuse 21600 s); equip slots 6144 (both ears); flags EX and RARE.

Steps, inside the 43ya hold (owner f6s0.27.2.7):

1. In zone 102, inject `fellow-0x00e-spawn-zone102` on the observer. Capture name, model, nameplate and the Talk help lines 626/627.
2. `!additem 14810` on the observer. Equip it in an ear slot. Wait more than 10 s.
3. Type `/item "Signal Pearl" <me>`. Record the client lines, the item-use animation and any countdown.
   The server reply is LSB behaviour, not retail evidence. Record it as such.
4. Repeat steps 1 to 3 in Kuluu.
5. Unequip and `!delitem 14810`. Inject the despawn fixture if one exists. Lock release resets the database.

Candidate generic lines from the research doc: basic 40, 445, 801, 316; system 256. Compare the line ids, not only the text.

## Gap 572: network percentage under loss and delay (route 1, private backend plus proxy)

The recipe is `docs/network-indicator-research-20261202.md` lines 141-182 (survey-e1c4-zb, 517e8d0a).
The lock-trial Bead `kuluu-next-ucg3.19.3` repeats it. It was in no bundle.

Summary:

1. `lock acquire`, two lock accounts, and `python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-ucg3.19.3`.
2. Place both characters at zone 230, (159, -2, 158.7), heading 227.
3. `python3 scripts/synthetic_provider.py sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310;"`.
4. Run `scripts/fault_proxy.py` with the doc's JSON schedule: downstream loss 0.2, 0.6 and 0.9; delay 200 then 1000 ms;
   both directions 300 +/- 250 ms; upstream loss 0.5; 25 s upstream and downstream blackholes.
5. Run the reference first, then Kuluu, through the same schedule. Capture the HUD every 1 s or faster.
6. Optional: a 90 s blackhole for the disconnect time, and a zone-line walk for the reset.
7. Stop the proxy, `lock release`, release the port and accounts. Confirm that `zone_settings` is restored.

Bundle order: run it last in the ak76 hold. Step 3 rewrites `zone_settings` for every zone, so other fixtures must finish first.

## Gap 576: Valentine decorations and Valentione NPCs (route 1, GM staging)

Source: survey-485f-h19 comment on f6s0.27.1 (2026-12-02) and gap triage `static_pass_h19`.
The earlier w12 "actor 530 never spawned" result was a measurement artifact. Kuluu received the 0x00E.
The reference control `entities` command drops actors with an empty name or `Render.Flags0 == 0`.

The owner Bead f6s0.27.1 covers four other content entries. A narrow child, `kuluu-next-f6s0.27.1.1`, now owns this run.

Steps, in the 9mxi hold (zone 230 is already in that bundle):

1. In Southern San d'Oria (230), for each id in 17719826, 17719827 and 17719656..17719659:
   `!exec GetNPCByID(<id>):setStatus(xi.status.NORMAL)`.
2. `!pos -160 -2 54 230`.
3. Reference check through the control port:
   `lua game.entity(530,'ServerId')`, `'Name'`, `'Render.Flags0'`, `'Movement.LocalPosition.X'`.
4. Capture model 1293 at (-160.3, -2.0, 54.3) and the Valentione NPCs in both clients.
5. Restore each id with `setStatus(xi.status.DISAPPEAR)`. Lock release resets the database.

## Proposed gap-state notes

Do not apply these from this pass. The register owner applies them.

- 222, 223: triage `provider` says no-provider. Registry fixtures exist in 4y3c. Propose `synthetic-provider`.
- 286: add `triage.lock_recipe` = this doc, section Gap 286; runnable Bead f6s0.27.2.11 (ak76).
- 368: split line 7249 (Sheol zone text) as retail-only. LSB has no Sheol zones. The balance and line 824 rows stay in jo28.
- 394: fixture `transport-timekeeper-clock` names closed bundle 3uul. Propose `kuluu-next-vw15`. The Bead is in vw15.
- 272: fixture `lobby-error-select` names 4y3c. The covering Bead f6s0.32.13 is in 2xn8. Confirm one bundle.
- 489: add gap 489 to `fellow-0x00e-spawn-zone102.census_gaps`. Mark the refusal id and area list retail-only.
- 572: add `triage.lock_bead` = ucg3.19.3 (ak76).
- 576: owner for the run is f6s0.27.1.1 (9mxi).

## Open questions

- 286: Does an injected General block with zero position bytes move the remote? SendFlg 0x04 excludes the position block. Confirm on the first fixture.
- 286: Does the reference minimap or target window use the name colour?
- 286: Which glyph does BallistaInfo 6 or 7 show? It depends on actor `0x29c`. Its writers are 0x0E6 mode 2 and 0x067/0x068.
- 489: Does the LSB server answer a scriptless usable item with a refusal message, or stay silent? Record either result.
- 545: The inspection event for the Ancestry Moogle is not identified. Sweep the seven presets.
- 572: The base send interval and disconnect timeout were not resolved statically.

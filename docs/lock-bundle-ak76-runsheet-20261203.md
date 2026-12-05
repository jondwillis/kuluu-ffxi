# Lock hold run sheet: synthetic packet-injection batch (bundle kuluu-next-ak76)

Author: survey-5ef9-w40, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-ak76-paired-observations-<date>.json` and comment on each member Bead below.
Format follows the [9mxi run sheet](lock-bundle-9mxi-runsheet-20261203.md). Sources: [synthetic provider](synthetic-provider.md), [GM notes](trial-server-gm-notes.md), [staging recipes](provider-gap-staging-recipes-20261202.md).
Earlier holds that settled parts of this bundle: `docs/ak76-lock1..4-paired-observations-20261202.json`, `docs/ak76-conflict-text-paired-observations-20261202.json`, `docs/lock-bundle-ak76-paired-observations-w103-20261203.json` (w103), `docs/lock-bundle-mixed2-paired-observations-20261203.json`.

## 0. Summary

| Item | Value |
| --- | --- |
| Open census gaps with `needs` = `kuluu-next-ak76` | 13 (gap 823 Style Lock is also tagged but already scored by w103; skip it) |
| READY | 13 (748 and 749 added by `kuluu-next-wlvu`, 697 by `kuluu-next-21nq`): gaps 697 (no block yet; see section 7), 748, 749, 228, 304, 305, 804 (219 half), 809, 843, 844, 845, 846, 860 (allegiance 8/9 and D3 half) |
| NOT READY | 0. Gap 697 became READY when `kuluu-next-21nq` closed. Section 7 |
| Held back inside READY gaps | gap 804 line 227 (`kuluu-next-f6s0.27.2.21`); gap 860 D5 (`kuluu-next-hyg2`); gap 845 reward selection (event 404, bundle `kuluu-next-57fz`) |
| Lock hold | about 4 h. Request `--ttl 5h`. Block times in section 5 |
| Blocks | P0, B1 Mog House, B2 zone 230, B3 zone 104, B4 zone 37, B5 network proxy (last, needs a client relaunch), P9 |
| Restarts | Clients start once in the Mog House and stay up for B1 to B4. B5 relaunches both clients once, through the proxy. No map restart: no Lua overlay is used |
| Overlap warning | At writing `server:lock` is held by `survey-4ce9-w41` (`mixed2-hold-leg-A-w41`, 13923 s left). Read its result file first. Queue with `lock acquire --wait-timeout` |

Kuluu legs: Trust Ascension, Quests (RoE and Vana'Bout) and the Ballista HUD have no Kuluu window today (w103: `missing, needs-fix`). Run the Kuluu leg anyway in the same order and record what appears. Each leg costs about 2 min.

## 1. Members

Gaps found with `python3 -c` on `docs/feature-census-gaps.json` (`needs` contains `kuluu-next-ak76`). Bundle tracks 32 Beads (`bd dep list kuluu-next-ak76`); the bundle has no children.

| Gap | Scenario | Owner Bead | Block | State |
| --- | --- | --- | --- | --- |
| 844 | Trust Ascension: Faith Points, Celestite registration and slot expansion | `f6s0.27.2.5` | B1 | READY |
| 305 | NPC allegiance team colour in nameplates | `f6s0.27.2` (fixtures `f6s0.27.2.23`) | B2 | READY |
| 304 | Ballista team codes 0x22..0x27 and 0x29..0x2B in nameplates | `f6s0.27.2` (trial `f6s0.27.2.11`) | B2 | READY |
| 860 | Target header icon: allegiance 8/9 0xA9 override and D3, D5 | `bobe` | B2 | READY (D5 split out) |
| 845 | Vana'Bout: personal reward selection and full-hold removal (c2s 0x10D) | `f6s0.21.4` (`f6s0.21.4.2`) | B2 | READY (reward selection split out) |
| 228 | Ballista/Conflict match: Petra, Gate Breach, chevrons and results | `f6s0.27.2.2` (`f6s0.27.2.20`) | B3 | READY |
| 804 | Check window: Ballista messages 219 and 227 with a full carrier | `f6s0.27.2.20` | B3 | READY for 219 |
| 809 | Breakga (spell 365) effect, cast by a monster | `dwfc.4.7` (fixture `okwg`) | B3 | READY |
| 846 | Temenos Limbus: markers 2424 and 2422 and the 2423 to 2424 in-place change | `fk50.46.1` | B4 | READY |
| 843 | Network indicator under jitter, upstream loss, blackholes and zone change | `ucg3.19.3` | B5 | READY |
| 748 | Ballista: Scout location with and without a Petra | `f6s0.27.2.2` | B3 (748/749 Sprint fixture) | READY |
| 749 | Ballista: Sprint location with and without a Petra | `f6s0.27.2.2` (`f6s0.27.2.15`) | B3 (748/749 Sprint fixture) | READY |
| 697 | Motion stage loop count and half-clip mode | `dwfc.5.10` | none (zone 235, about 5 min) | READY |

Settled already, do not repeat: Style Lock 0x11B (gap 823, w103); Scout line by Petra and allegiance (w103 `ballista-scout-petra`); Brenner Flamme state and zone-44 lines (gaps 402, 403, 780, 781, 783 scored; Bead `f6s0.27.12.1` has no open gap, so no Brenner block); Temenos 2423 colour, 1336 change and status 2/3/7 gate (w103 `temenos-marker-gate`); RoE slot 42 (w103); Trust AEP menus and 0x08F type editor (w103); Vana'Bout detail, hold prompt and fixed VBD row (w103); network loss 0.2 to 0.9 and delay 200 and 1000 ms (w103 `network-loss-delay`). Mog Tablet gaps (577, 578, 783) do not need this bundle.

## 2. Evidence summary and static checks (cost no lock time)

All run 2026-12-03 from the repository root.

- `python3 scripts/synthetic_provider.py --help` lists `stage seed up stop down status creds place inject-command render crowd encode sql shim build-image lock`. `lock --help` lists `acquire release baseline status`.
- `python3 scripts/synthetic_provider.py encode <id>` printed a packet for each of the 44 fixture ids used below. This is the dry run. `inject-command <id>` printed `!inject synthetic/<id>.bin` for each.
- `render <id> ... --out /tmp/x.bin` writes a local patched copy. It was run for `nameplate-0x00d-remote-alleg-0x20 --id 1 --index 2 --set 41:u8=8` (byte 0x29 became 0x08) and for `breakga-0x028-mob-cast --field 40:32=... --field 150:32=...`. Both wrote a file. Use `--out` for a dry check; omit it in the hold so the file lands in the staged packet directory.
- Tools exist: `scripts/fault_proxy.py` (`run`, `ctl`), `scripts/lease.py` (`acquire --pool pair`, `acquire <resource>`), `scripts/slash_line.py` (`reference`, `kuluu`), `scripts/reference_packet_tap.py` (`install`, `read`, `remove`), `scripts/run-reference.py`, `scripts/run-client.py`, `scripts/wait_for.py`, `scripts/hub_push.py`.
- `python3 scripts/test_synthetic_provider.py` is the registry validator (the provider has no `validate` subcommand). Run it before the hold; known failures are listed in the 9mxi sheet section 3.
- Not verifiable without the lock: the pos column names of `chars` (B1 staging reads `DESCRIBE chars` first), `!setallegiance 8` and `9` on the deployed image (2 to 6 are scored on `xi-trial`, same image digest), and `!changejob WAR 99` syntax (used unrun in the xi-trial groups sheet).

## 3. Before the hold (P0)

Stop on `held by` at any lease or lock command. Touch no fixture before the lock holds.

1. `export BEADS_ACTOR=<your actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6). Read `docs/lock-bundle-mixed2-paired-observations-<date>.json` and strike gaps it scored.
2. Build: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Leases: `python3 scripts/lease.py acquire --pool pair --note kuluu-next-ak76` (one reference and one Kuluu lock account), one `reference-port:<n>`, one `kuluu-keydrive-port:<n>`, and for B5 `python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-ucg3.19.3`. Record every lease id.
4. Take the lock: `python3 scripts/synthetic_provider.py lock acquire --ttl 5h --note kuluu-next-ak76`. Fixtures stage at acquire. Exit 75 from a launcher means the host gate queued the launch: wait, never bypass.
5. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/ref.json` and the same for `nat.json`.
6. Record ids, read only: `python3 scripts/synthetic_provider.py sql "SELECT charid, charname FROM chars WHERE charname IN ('<ref>','<nat>')"`. Then `sql "DESCRIBE chars"` for the position column names.
7. Offline staging (both clients stopped), `<char>` is each character name. Run each line for both characters:
   - Mog House (B1): `sql "UPDATE chars SET moghouse=charid, pos_zone=230 WHERE charname='<char>'"`, then set the three position columns to 0 (names from step 6).
   - Faith Points (B1, fixture `trust-ascension-celestite-0x08f-after-register` note): `sql "UPDATE char_points cp JOIN chars c ON c.charid=cp.charid SET cp.alter_ego_points=50 WHERE c.charname='<char>'"`, then read it back with `SELECT`.
8. Launch settings: baseline profile, 1280x720, no texture pack, addon or overlay, Kuluu Minimum graphics at 30 FPS. Record effective settings once.
9. Launch both clients (`--character`):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
   - Kuluu: `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002`
   - Record both PIDs. Install the packet tap on the reference: `python3 scripts/reference_packet_tap.py --port <port> install --ids 0x00D,0x037,0x053,0x08E,0x08F,0x0C9,0x0E6,0x110,0x111`.

### Rules for every block

- Both clients, same inputs, same order. Reference first, then Kuluu. One GM line per step, 2 s or more apart, each under 130 bytes.
- `!inject` reaches only the character who types it. Type each inject line in each client separately. Print lines with `python3 scripts/synthetic_provider.py inject-command <id> ...`.
- Type lines with `python3 scripts/slash_line.py reference --port <P> '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive <PORT> '<line>'`.
- If an injected line is missing in both clients, check `docker logs xi-survey-map-1 2>&1 | grep -i "Cannot open"`.
- Allegiance resets on zone change. Restore with `!setallegiance 1 <name>` for both characters at the end of B2 and B3.
- Stop each client with `/shutdown`; never `kill -9` or `pkill -f`. Read a frame after each step; do not chain key counts.
- Run ids: `game.entity(<idx>,'ServerId')` on the reference control port, Kuluu `entity_upserted` events. Capture ids once per zone after arrival.

## 4. GM and inject lines

| Id | Line | Use |
| --- | --- | --- |
| G01 | `!zone 230` | B2 (leave the Mog House; then a second in-zone `!pos` to fix height) |
| G02 | `!pos -86 2 -31 230` | B2 beside Ceraule (index 1) |
| G03 | `!setallegiance <n> <name>` | B2, B3 (n 2 to 6 scored on xi-trial; 8 and 9 unverified) |
| G04 | `!zone 104` then `!pos -594 -7.76 -442 104` | B3 Jugner Forest |
| G05 | `!zone 37` then `!pos 588 0.5 57.5 37` | B4 Temenos |
| G06 | `!changejob WAR 99`, `!addkeyitem 3361`, `!addkeyitem 3375` | B1 preconditions (Cipher Bracelet, Celestite Case) |
| G07 | `!delkeyitem 3375`, `!delkeyitem 3361` | B1 restore |

## 5. Blocks, in run order

Order rule: one zone entry per block; Mog House first because the client starts there; allegiance blocks inside one zone; network last because it needs a relaunch and rewrites `zone_settings` for every zone.

### B1. Mog House (zone 230 interior), 40 min. Gap 844

Members: `f6s0.27.2.5`, `0ott` (fixture), `f6s0.27.70.6` (menu leg, already paired; one control frame only). Research: [trust-ascension-research-20261202.md](trust-ascension-research-20261202.md), [trust-ascension-spend-research-20261202.md](trust-ascension-spend-research-20261202.md).

| Item | Detail |
| --- | --- |
| Packet to inject | s2c 0x08F (Celestite owned mask and type equipment), s2c 0x08E (points) |
| Payload source | Pinned handler `0x100e5290` reading (`trust-ascension-celestite-0x08f` `layout_source`). Reply is synthetic: LSB has no c2s 0x0C5 handler |
| Fixture | Both characters in the Mog House (P0 step 7), main job level 99, key items 3361 and 3375 (G06), Faith Points 50 |
| Commands | `inject-command trust-ascension-celestite-0x08f`, `... trust-ascension-celestite-0x08f-after-register`, `... trust-ascension-points-0x08e`, `... trust-ascension-points-0x08e-after-spend`, `... trust-ascension-equipment-0x08f-slots`, `... trust-ascension-points-0x08e-cleanup`, `... trust-ascension-equipment-0x08f-zero` |

Ordered inputs (reference then Kuluu each step):

1. G06 lines. Record the Status menu: Trust Ascension row enabled.
2. Inject `trust-ascension-celestite-0x08f` on the Status menu before opening Trust Ascension (LSB sends no 0x08F, nothing overwrites it).
3. Status > Trust Ascension > Celestite row > tank type > pick a Celestite for slot 0. Record the c2s 0x0C5 from the packet tap. This is the registration request.
4. Inject `trust-ascension-celestite-0x08f-after-register` (Equipped 2, 4). Reopen the Celestite row. Capture owned rows, equipped colour and help text.
5. Inject `trust-ascension-equipment-0x08f-slots`. Capture slot rows and the expansion lists (Support Lv1 to Lv6, Healer Lv1 to Lv5).
6. Faith Points: open Alter Ego Points and read the server's own 0x08E at login (50 staged by SQL). Inject `trust-ascension-points-0x08e`, then `-after-spend`, to see the refresh.
7. Cleanup: `-points-0x08e-cleanup`, `-equipment-0x08f-zero`, G07.

Expected reference: unknown, observe. w103 saw: the editor draws only from injected data; second Enter outside the Mog House prints refusal 70.DAT 178 and sends no 0x0C5. Captures: frame per step, packet tap (0x0C5, 0x0C1, 0x08E, 0x08F), Kuluu `kuluu/events.jsonl`. Expected Kuluu: no window (`f6s0.27.2.5.4`, `f6s0.27.70.4`); record only.
Restoration: G07; `!changejob` back is not needed (lock release resets `xidb`); zone out clears the client table.

### B2. Zone 230 Southern San d'Oria, 70 min. Gaps 305, 304, 860, 845

Leave the Mog House with G01, then `!pos` so the two characters stand about 2.4 yalms apart, each in the other's view (as in `docs/conflict-nameplate-paired-observations-20261202.json`). Do not zone again until B2 ends.

**N1 NPC allegiance (gap 305), 12 min.** Fixture group `npc-allegiance-0x00e-ceraule-a0` to `-a6` (`f6s0.27.2.23`). Source: [lock-fixtures-survey-5ef9-w13-20261203.md](lock-fixtures-survey-5ef9-w13-20261203.md) section 1.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| N1.1 | G02, target index 1 (`/targetnpc`) | Plate crop and target panel, baseline | NPC colour |
| N1.2 | `inject-command npc-allegiance-0x00e-ceraule-a2`, type, wait 3 s | Same | Unknown, observe. Static prediction: plate stays NPC colour, a nation glyph may prefix |
| N1.3 | `-a3`, `-a4`, `-a5`, `-a6` in order (continue only if `-a2` changed colour or glyph) | Same per value | Same |
| N1.4 | `-a0` (clear) | Same | Baseline |

Restoration: none (client-only). Packet is 0x00E for actor 17719297 index 1, allegiance byte at packet offset 41.

**N2 Remote team codes (gap 304) and header 0xA9 (gap 860 allegiance 8/9 and D3), 40 min.** Fixtures `nameplate-0x00d-remote-alleg-0x20`, `-0x21`, `-0x28`, `-7`, `nameplate-0x00d-remote-alleg6-bi0` to `-bi7`, `nameplate-0x00d-remote-alleg2-seek`. Recipe: [provider-gap-staging-recipes-20261202.md](provider-gap-staging-recipes-20261202.md) section "Gap 286" and [conflict-nameplate-colour-research-20261202.md](conflict-nameplate-colour-research-20261202.md) F5, F6. Settled already: codes 0x20, 0x21, 0x28, 7 paired earlier (gap 304 state); this block adds the codes the gap still lacks (0x22 to 0x27, 0x29 to 0x2B) plus the BallistaInfo and 0xA9 cases.

Render per observer, with the other character as the remote (ids from P0):
`python3 scripts/synthetic_provider.py render nameplate-0x00d-remote-alleg-0x20 --id <remote ServerId> --index <remote ActIndex> --set 41:u8=<code> --name ap-<code>-obs-<ref|nat>`
The `--set 41:u8=<code>` replaces the allegiance byte (Flags3 bits 8..15; verified by dry render). Codes: 0x22 to 0x27 and 0x29 to 0x2B for gap 304; 8 and 9 for gap 860.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| N2.1 | G03 `!setallegiance 6 <remote>` for the remote; observer targets it. Keep the remote still | Plate crop, target header and name colour, minimap dot | Control row (green, glyph 0xA4) |
| N2.2 | Inject the rendered `ap-0x22`, within 2 s capture. Repeat for 0x23 to 0x27, 0x29 to 0x2B (a real update restores the server value; re-inject if one arrives) | Same | Unknown, observe. Static prediction in the recipe table |
| N2.3 | `!setallegiance 8 <remote>` (watch for the GM reply); if refused, inject rendered `ap-8`. Then 9 | Target header glyph, plate | Header 0xA9 override (`bobe` precedence) |
| N2.4 | `!setallegiance 6 <remote>`, then render and inject `nameplate-0x00d-remote-alleg6-bi0` through `-bi7` (D3: BallistaInfo ranks above nation) | Plate and header | w34 mixed2 saw header shield/banner/emblem per BallistaInfo (member 797); here compare the plate, glyph and name colour |
| N2.5 | `nameplate-0x00d-remote-alleg2-seek` (team beats seeking) | Plate | 0x9E primary, seeking secondary |
| N2.6 | Restore `!setallegiance 1 <ref>` and `!setallegiance 1 <nat>` | none | none |

D5 (NPC away sub-values): READY. Fixtures `npc-away-0x00e-ceraule-s5`, `-s6`, `-s7` and the clear step `-s0` exist (`kuluu-next-hyg2`). Runsheet is in the notes of that Bead. Not run in the w54 hold.

**V1 RoE and Vana'Bout (gap 845), 25 min.** Fixtures `roe-plaudits-0x110`, `roe-activelog-0x111-slots-43-62`, `roe-activelog-0x111-vanabout-removed-slot43`, `roe-activelog-0x111-empty`, `roe-plaudits-0x110-zero`, `vanabout-plaudits-0x110`. Research: [vanabout-research-20261202.md](vanabout-research-20261202.md). w103 `vanabout-detail-removal` already paired the list, detail and the hold prompt up to an early release. This block adds the parts it did not run.

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| V1.1 | Quests > Records of Eminence open. Inject `roe-plaudits-0x110` then `roe-activelog-0x111-slots-43-62` | Header, Vana'Bout list | As w103 (Plaudits 789, Sparks 1234, Deeds 56) |
| V1.2 | Slot 43 Enter > Remove > Yes. Hold the confirm key for the full gauge (do not release early) | Frames at 25 %, 75 %, completion; packet tap for c2s 0x10D | Unknown, observe. LSB answers a real 0x10D with s2c 0x111 then 0x110, but not for slots 43-62 |
| V1.3 | After the 0x10D leaves, inject `roe-activelog-0x111-vanabout-removed-slot43` | List with slot 43 gone | The list rebuilds live |
| V1.4 | Cleanup: `roe-activelog-0x111-empty`, `roe-plaudits-0x110-zero` | none | Header zeros |

Kuluu leg: Quests prints "This command is not available yet." (w103). Record once, skip V1.2 on Kuluu. Not run: reward selection through Coordinator Moogle event 404 (fixture `coordinator-moogle-talk-404` is in bundle `kuluu-next-57fz`).

### B3. Zone 104 Jugner Forest, 60 min. Gaps 228, 804, 809

G04, then `!setallegiance 3 <name>` for both characters.

**C1 Ballista match HUD remainder (gap 228), 30 min.** Members `f6s0.27.2.20`, `f6s0.27.2.2`. Research: [ballista-brenner-match-research-20261202.md](ballista-brenner-match-research-20261202.md). Settled: S4 to S10 text and tokens, Gate Breach OFF and suppressed, Petra icon and Scout lines (earlier holds, w103).

| Step | Ordered inputs | Capture | Expected |
| --- | --- | --- | --- |
| C1.1 | Inject `ballista-0x0e6-mode2-scoreboard`; `/echo <gatebreach>` | HUD and chat | Scoreboard "x 3" (earlier hold) |
| C1.2 | Render per client with the self ids and position from the control port or Kuluu log: `render ballista-0x00d-self-full-gatebreach-on-team3 --id <self ServerId> --index <self ActIndex> --pos X Y Z --dir D --name gb-on-<ref|nat>`; type its `!inject` line; `/echo <gatebreach>` again | Chat, HUD, packet tap 0x00D | Gate Breach ON state. The earlier ids were wrong and wiped the player; use live ids |
| C1.3 | Same with `...-off-team3`, then `!setallegiance 5` and `...-on-team5` (suppression under 5 or 6) | Chat | Unknown, observe |
| C1.4 | Remote FlammeFlg: render `nameplate-0x00d-remote-alleg6-bi6` per observer, inject (glyph 0xA3 expected), then `render ballista-0x067-flammeflg-remote-set --set 6:u16=<remote ActIndex> --set 8:u32=<remote ServerId>`, inject (0xA5 expected), then `-remote-clear` | Plate crop | Glyph 0xA5 on the Flamme holder |
| C1.5 | `!setallegiance 1` on both | none | none |

**C2 Chevron check (gap 804, line 219), 15 min.** Fixtures `ballista-0x0c9-general-chevrons`, `-flags0`. Source: registry layout source and `f6s0.27.2.20`.

1. `!setallegiance 2` on both. Render `ballista-0x0c9-general-chevrons --set 4:u32=<checked ServerId> --set 8:u16=<checked ActIndex> --name chev-<ref|nat>`.
2. A `/check`s B. While the check window is open, A types the printed `!inject` line. Capture the window: chevron icon with "x 12", second icon (ChevronFlags bit 0), and the message 219 line "Chevrons earned Gold: 1 Mythril: 2 Silver: 3 Bronze: 4 Job: 5" (static prediction).
3. Repeat with `-flags0` as control.
4. Line 227 (`<name> checks your Ballista data.`) stays open: the 0x053 carrier leaves residue in the extra slots; `kuluu-next-f6s0.27.2.21` identifies the carrier. Optional probe only: `inject-command ballista-sysmes-227-0x053` on B and record what prints.
5. `!setallegiance 1` on both.

**K1 Mob-cast Breakga (gap 809), 15 min.** Fixture `breakga-0x028-mob-cast` (bead `okwg`). Source: LSB `0x028_battle2.cpp` layout, spell 365 animation 271 (census note w102).

1. Find a passive mob in view (a hare or similar, `!gotoname`, or `/target` in both). Read its ServerId on the reference control port, and the player's.
2. Render per viewer: `render breakga-0x028-mob-cast --field 40:32=<mob ServerId> --field 150:32=<own ServerId> --name breakga-<ref|nat>` (dry render verified).
3. Burst-capture (30 fps) in both clients, type the `!inject` line, record 5 s of frames at the target and the mob.
Expected reference: Breakga effect on the player, message 236 line with effect 7. Unknown for Kuluu. A recipe packet whose caster is not in view is dropped; if nothing shows, re-find the mob first.
Restoration: none (one-shot).

### B4. Zone 37 Temenos, 15 min. Gap 846

G05. Fixtures: `marker-gate-0x00e-std-2423-s0`, `sparkle-0x00e-2424-s0`, `sparkle-0x00e-2422-s0`, `sparkle-0x00e-despawn`. Order per [fellow-marker-fixtures-zz72-20261202.md](fellow-marker-fixtures-zz72-20261202.md). Do not use `temenos-qqq-0x00e` (reads model 0; its note says so).

1. Inject `marker-gate-0x00e-std-2423-s0` (spawn). Capture: amber sparkle.
2. Inject `sparkle-0x00e-2424-s0` in place (blue). Capture 3 s and 8 s later (w103 saw Kuluu keep the old sparkle for the 1336 change; compare here).
3. Inject `sparkle-0x00e-2422-s0` in place (green). Capture the same.
4. Inject `sparkle-0x00e-2423-anim1` if time remains. `/targetnpc` after each.
5. `sparkle-0x00e-despawn`.
Expected reference: unknown, observe. Restoration: none.

### B5. Network proxy, 40 min (last). Gap 843

Uses the residual schedule of [network-indicator-research-20261202.md](network-indicator-research-20261202.md) section 4 (jitter, upstream loss, blackholes). w103 already ran loss and delay. Tool: `scripts/fault_proxy.py` ([fault-proxy.md](fault-proxy.md)). Step 3 rewrites `zone_settings` for every zone, so nothing else can run after it.

1. Both clients: `/shutdown`. Stage both at the same spot in zone 230 with `place` (offline): `python3 scripts/synthetic_provider.py place <char> <fixture>`; use fixture `erudite-moogle-talk-3637-3638` for a known 230 spot, or set the position columns by `sql`.
2. Route: `python3 scripts/synthetic_provider.py sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310;"`.
3. Write `sched.json` (times from proxy start):
   `[{"at_s":60,"action":{"cmd":"set","dir":"both","key":"delay_ms","value":300}},{"at_s":60,"action":{"cmd":"set","dir":"both","key":"jitter_ms","value":250}},{"at_s":120,"action":{"cmd":"clear"}},{"at_s":150,"action":{"cmd":"set","dir":"c2s","key":"loss","value":0.5}},{"at_s":210,"action":{"cmd":"clear"}},{"at_s":240,"action":{"cmd":"blackhole","dir":"c2s","seconds":25}},{"at_s":300,"action":{"cmd":"blackhole","dir":"s2c","seconds":25}},{"at_s":360,"action":{"cmd":"clear"}}]`
4. Reference run: `python3 scripts/fault_proxy.py run --seed 1 --log /tmp/fp-ak76-ref.jsonl --sock /tmp/fp-ak76.sock --map udp:54310:<XI_SURVEY_HOST>:59430 --schedule sched.json`, then launch the reference at once with the P0 command. Capture the HUD every 1 s. Stop the proxy at 380 s.
5. Kuluu run with a fresh proxy and `--log /tmp/fp-ak76-kul.jsonl`; same schedule; record `NetStats` events (500 ms) and frames.
6. Optional: zone-line walk after the schedule ends, to see the reset.
7. Cleanup: stop the proxy, `/shutdown` both.

Expected reference: unknown for jitter and upstream loss; static prediction in the research doc (age of last fresh packet >= 10 s drops the percentage by 6 per 3 s). w103 showed Kuluu c2s rate fixed near 6.4/s whatever the loss.

### 748/749 Sprint fixture (READY, 15 min inside B3, after C1)

Finding (`kuluu-next-wlvu`): no character needs Sprint. Sprint and Scout are client-side Conflict slash commands (`/sprint`, `/scout`), not server abilities. Evidence:

- `xidb.abilities` (xi-trial, 616 rows, ids 16 to 970) has no row named sprint or scout. `/server/scripts/effects/sprint.lua` is an empty effect handler (status 161). The server has no grant path, and there is no `addability` command in `/server/scripts/commands`.
- The earlier failure used `/ja "Sprint" <me>`. That form is the wrong command. The reference answers plain `/sprint` and `/scout` outdoors locally, with system line 123 "You can only perform that action when participating in Conflict." and no action request (`docs/slash-command-november-retrial-observations.json`, commands `/sprint`, `/scout`; scorecard row "/sprint with no argument, outdoors").
- `!setallegiance` takes 0 to 6 (`/server/scripts/commands/setallegiance.lua`, permission 1, optional name). Values 8 and 9 are refused.

Recipe (no SQL, no job or level change, no staging to restore beyond allegiance). Character A is the reference character in Jugner Forest after G04:

| Step | Input | Capture | Expected |
| --- | --- | --- | --- |
| S0 | `!setallegiance 0` (control) then `/sprint` and `/scout` | Chat line, frame | Line 123 refusal on the reference (repeat of the November result); Kuluu "not supported yet" |
| S1 | `!setallegiance 3`, then `/sprint`, `/scout` with no Petra | Chat, frame, packet tap 0x01A | Observe: does the Conflict predicate hold from allegiance alone? If line 123 repeats, go to S2 anyway |
| S2 | Inject `ballista-0x0e6-mode2-petra0`, then `/sprint`, `/scout` | Chat, packet tap 0x01A | Observe: menu or chat entries and any action request |
| S3 | Inject `ballista-0x0e6-mode2-petra3`, `/echo <petra>`, then `/sprint`, `/scout` | Chat, frame, packet tap | Gate code 0x17 prediction: Sprint refused with message 7389 text "You can no longer use Sprint"; Scout allowed |
| S4 | Inject `-petra0` again, `/sprint`, `/scout` | Chat | Sprint available again (message 7390 inverse) |
| S5 | `!setallegiance 1 <name>` | none | Restore |

Inject lines are the G03/G04 and registry `inject-command` forms already used in C1. Each GM line is under 130 bytes. If S1 to S4 all give line 123, the predicate needs more than allegiance and PetraCount: record that as the observation and file one follow-up Bead for the Conflict predicate source (0x101cd920 in the research doc, not an address for Kuluu code). Sprint cannot be granted by SQL because the server ability table has no Sprint id.

### P9. After the hold

1. `python3 scripts/synthetic_provider.py lock release`. It resets `xidb` from the baseline and reports the checksum. Record "checksum verified" and confirm `zone_settings` is restored.
2. `python3 scripts/lease.py release --all`.
3. Write the observation JSON, comment on each member Bead, `bd update` this bundle's notes with the hold id.

## 6. Totals

| Block | Minutes | Gaps |
| --- | --- | --- |
| P0 | 35 | none |
| B1 | 40 | 844 |
| B2 | 77 | 305, 304, 860, 845 |
| B3 | 60 | 228, 804, 809 |
| B4 | 15 | 846 |
| B5 | 40 | 843 |
| P9 | 10 | none |
| Total | about 277 (4 h 37 min) | Request `--ttl 5h` |

If time runs out, drop in this order: N2.5, B4 steps 4 and 5, K1, C1.3, V1.2.

## 7. NOT READY members and held-back parts

| Gap or part | Missing piece | Bead |
| --- | --- | --- |
| 697 Motion stage loop count | Resolved. Kuluu draws the actor: model 2712 is the green-vest hume that w103 read as Horatius. The zero-filled dir32 changed the reference model, and the name was at 0x38. Both fixtures are fixed. Run in Bastok Markets at the fixture staging point: spawn, dir32, dir0, 3 s apart, camera close on the doorway actor | `kuluu-next-21nq` (closed) |
| 804 line 227 | No carrier gives the name parameter; 0x053 leaves residue | `kuluu-next-f6s0.27.2.21` (existing) |
| 860 D5 | No NPC away sub-value fixture and no named wire field | `kuluu-next-hyg2` (created) |
| 845 reward selection | Event 404 fixture runs in bundle `kuluu-next-57fz` | `kuluu-next-57fz` |

The census gap file was not edited: gap 697 keeps `needs` = `kuluu-next-ak76`. The coordinator may repoint it to the Bead above once that closes. Gaps 748 and 749 were set back to `kuluu-next-ak76` by `kuluu-next-wlvu`.

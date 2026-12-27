# Open small-group gaps that need a private server or a synthetic provider

Author: survey-b64a-w16, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519`. Every "Expect" line is a prediction from the named source.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Each hold is one `BEADS_ACTOR=<actor> python3 scripts/synthetic_provider.py local any lock acquire --why <cause>`.
- Lease a pair, claim the owner Bead, and use private account copies (`local N creds SOURCE OUT`). Launchers take the slot ports.
- Script start: `scripts/pair_drive.py preflight`. Overlay and injected behaviour is not LSB-produced; say so on each row.
- Targeting: `scripts/reference_target.py` and Kuluu `/target <name>`. Record a `golden` from the reference side only.
- Restore: `local N lock release` drops the private database. Stop any proxy first.

| Hold | `--why` | Gaps |
| --- | --- | --- |
| 1 | overlay | Fellow ×3, Adoulin ×2, Einherjar ×2, Harvest Festival, Vana'Bout hold |
| 2 | db | network proxy ×4 and Blue Magic no-reply (rewrites `zone_settings`; run last or alone) |
| 3 | db | fishing ×2 |
| P | none | lobby ×4 (`lobby_provider.py`, no LSB hold) |

## Hold 1. Overlays (`--why overlay`)

Acquire once with `--settings harvest-festival-2005-settings`. Event overlays mount from the registry fixtures (unchecked: how many mount together).

### 1a. Adventuring Fellow, three gaps (`kuluu-next-f6s0.27.15.3`)
- Fixture `rendezvous-point-talk-779-781`: actor 17723650 in Northern San d'Oria (231).
  Promyvion talk: actors Dem 16851305 (zone 18, event 53), Holla 16843081 (zone 16), Mea 16859510 (zone 20); research doc ids.
  Unchecked: no registry overlay exists for those three actors. `!cs 53` in zone 18 with the actor targeted is the first try.
- Inputs: Talk; page; open the battle menu, then combat signals and weapon skills; open quests and "Let's chat".
  The fixture has no update reply for the submenus. Extend the fixture first (file edit under its `overlay.file`), as the gap's reachability says.
  For the lost key item row, set the preset event with the key item bit (`synS` local var).
- Compare: `menu`, `cursor.row`, rows, default row, `chat`, c2s `0x05B`. Golden `fellow-battle-submenu`, `fellow-quests`, `fellow-promyvion`.
- Expect (`docs/adventuring-fellow-research-20261202.md`): text ids 13683 to 13743 (battle), 13949 quests menu.

### 1b. Adoulin, two gaps (`kuluu-next-f6s0.27.59.2`), zone 256
- `coalition-task-delegator-2007`: Task Delegator 17825848 at (-86.6, 3.324, 18.0). Params are all zero; set registered params in the overlay.
- `delve-forri-porri-7600` at (59.3, -0.75, -68.5) and `skirmish-ornery-dhole-7599` at (72.5, -0.75, -82.5); same change for eligible params.
- Inputs: talk; take the explanation; open the main menu and the assignment-type menu; Escape. Forri-Porri and Ornery Dhole: Proceed, read the header and every row.
- Compare: `menu`, `cursor.row`, header balance, rows. `!addcurrency mweya_plasm 4567`, `obsidian_fragment 3456`, `imprimaturs 7` first.
- Golden `adoulin-task-delegator`, `adoulin-forri`, `adoulin-dhole`.
- Expect: the reference header shows the balance. Unchecked: whether the balance arrives by event param or by `0x113`.

### 1c. Einherjar, two gaps
- Chamber list (`kuluu-next-f6s0.27.69.2`): run the commands of `einherjar-runtime-enable` (zone 78, gate 17097343 at (486, -227.6, -20)),
  or the `einherjar-entry-hazhalm` overlay. Grant the Wing II, Wing III and Odin feather mask key items (ids unchecked: read the research doc).
  Trade Smoldering Lamp 5413; page chambers; pick 10 and 11; record accept or refusal. Compare c2s `0x05B` option. Golden `einherjar-chambers`.
- Fade-in (`kuluu-next-f6s0.27.69.8`): quiet host (`host_capacity.py`), 5 Kuluu runs of event 4 with `--timing`; compare with the stored reference runs (1.08 to 1.17 s).
  No reference launch is needed.

### 1d. Harvest Festival (`kuluu-next-f6s0.27.35`), Southern San d'Oria (230)
- Start: `!additem 4510 4`, `!additem 17565` (Trick Staff), `!additem 13916` (Pumpkin Head); `!pos 70 2 -1 230`.
  NPCs: Machielle 17719303, Corua 17719304, Phamelise 17719305, Apairemant 17719306 (72.675, 2.000, -0.167), Pourette 17719493.
- Inputs: (1) frame each NPC, capture. (2) trade treats until a ghost or skeleton costume prints the hint (7401).
  (3) equip the Trick Staff, trade until the upgrade branch gives 17566. (4) fill the bag to 80 and trade: refusal line.
- Compare: model captures, `chat`, inventory, costume id. Golden `harvest-refusal`, `harvest-hint`.
- Expect (`globals/harvest_festivals.lua`, earlier record `docs/survey-485f-w25-...`): 33 percent reward roll; NPC models 46 to 50.
  Kuluu `/item` trade failed on 2026-12-01; use the trade window or agent `npc_trade`.

### 1e. Vana'Bout hold-to-confirm (`kuluu-next-f6s0.21.8`)
- Fixture `roe-activelog-0x111-vanabout-removed-slot43` (packet injection) and `vanabout-plaudits-0x110`; open the slot 43 objective, choose Remove.
- Inputs: hold Enter on Yes until it completes; repeat and release at half.
- Compare: gauge fraction against time (`scripts/burst_capture.py`), c2s `0x10D` time, sound requests (silent logs).
  Sound needs the reference sound build (see the shared-server sheet, "Needs more than the two clients").
- Expect: reference fills about 38 percent per second; ids 0002 and 0003 (static).

## Hold 2. Network faults (`--why db`)

Method: `docs/fault-proxy.md` and steps 1 to 4 of `docs/lock-bundle-ak76-runsheet-20261203.md`.
`UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310;`, then one `fault_proxy.py run --map udp:54310:<XI_SURVEY_HOST>:<slot data port>`.
Run the reference first, then Kuluu, through the same proxy. Lease `proxy-port:54310`. Unverified: the doc says live acceptance is open.

| Gap (Bead) | Start and inputs | Fault | Compare |
| --- | --- | --- | --- |
| Late event reply (`0mto`) | zone 291 Dremi menu of `docs/domain-invasion-dremi-menus-survey-67d9-p65-20261205.json`, event 9701; choose a row that sends an update | `ctl --set s2c.delay_ms=3000` just before the choice; repeat 8000 | `chat`, `menu`, time control returns |
| No pending session (`b6ax`) | log in from the lobby | `ctl --set c2s.delay_ms=5000` on the lobby TCP map, so the server makes the session late (unchecked) | `0x00A` count and interval from the proxy log, screen |
| Second client, one relay (`luq3`) | first client in zone; log the second in; swap the order | none; both go through one address | map log `bad packet`, both `connection` states |
| Release withheld (`f6s0.18.28`) | Home Point menu update in zone 230 | `ctl --blackhole s2c 60` right after the update is sent | Escape, held screen, c2s sends, screen after `--clear` |
| Blue Magic no reply (`xfr0.9`) | `!changejob BLU 75`, `!addspell 524`; Set Spells, add one | `ctl --blackhole s2c 30` before Enter | c2s `0x102` times (tap), editor rows. Kuluu assumes 1 s, 10 sends |

`luq3` also needs a second host on the same relay for the recorded failure shape; a same-host run tests only the port reuse.
Golden steps do not fit timing; record the proxy log and frames as evidence.

## Hold 3. Fishing (`--why db`)

- Stage with `synthetic_provider.py local N fishing-stage apply prep --char <name> --rod 17389 --bait 17395`
  (check `--help`; `--dry-run` prints the SQL). Selbina pier: `!zone 248`.
- Second rod and removal timing (`kuluu-next-f6s0.29.4`): a Tarutaru or Galka pair (`!racechange`), rod 17389 Bamboo, lugworm 17395.
  `/fish`, give up; `burst_capture.py` at 30 FPS from the status change to prop removal; also cast and fight once. Compare rod model and the prop's last frame.
- Pointer click in bite wait (`kuluu-next-dwfc.2.17`): needs a real pointer; see "Needs more than the two clients" in the shared sheet.
- Restore: `fishing-stage revert`, or release the hold.

## P. Lobby provider (`kuluu-next-f6s0.32.*`, `7m8.27.18`)

`python3 scripts/lobby_provider.py run --fixture <file> --listen <auth,data,view,search> [--select-error N]`; point both launchers at those ports.
The reference needs a loopback listen set it does not share with another worker.

| Gap | Fixture and inputs | Compare | Expect |
| --- | --- | --- | --- |
| Create and Delete after refused select (`f6s0.32.1.19`) | `multi-character.json --select-error 208`; select, OK, title, Create Character to the world stage; then Delete Character | world list, `menu`, rows | Kuluu passes on stage 26 (w682); the reference half is missing |
| Rename submit (`f6s0.32.6`) | `rename-required.json`; type an invalid name, a taken name (`replies.rename` stage 313), an accepted name; log in | box text, roster, login | unknown reference. Reference typing failed on 2026-12-01; verify the control port types first |
| Rename error 305 (`f6s0.32.12`) | same fixture with `rename_error 305` replying as case G of `docs/login-refusal-research-20261202.md` | refusal box, a 3115 follow-up, screen after OK | reference showed FFXI-3305 then the list |
| Progress bar (`7m8.27.18`, closed Bead) | refused name check and one list fetch on Kuluu only | name-check fill against 24/31; sign-in steps 14 to 21 of 21 | `docs/lobby-progress-bar-fill-20261226.json` holds the reference half. Code in main at `9014b7ff0` |

The progress bar row needs no reference launch: compare fresh Kuluu frames with the stored record and score it.

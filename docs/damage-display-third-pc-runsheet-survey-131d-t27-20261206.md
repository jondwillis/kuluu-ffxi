# Damage Display relation cells: third player character runsheet (kuluu-next-vxne.53)

Author: survey-131d-t27, 2026-12-06. File-only preparation. No client, server or lease was used. Nothing here was run live.
Serves residual cells of kuluu-next-vxne.26: Party->you, Party->party, Party->non-party PC, Non-party PC->any, Monster->non-party PC.
Evidence base: `docs/damage-display-party-survey-131d-w116-20261205.json` (Trust covers only Monster->party and Monster->you).
Pins: reference `4cb22de1`, game `30261102_0`, baseline profile.

## Existing third-participant support

- `scripts/headless_partner.py`: a windowless Kuluu session for one character, with an agent socket (`launch`, `send --chat/--json`, `stop`). It is the third participant. Its tests: `python3 -m unittest test_headless_partner` in `scripts/`.
- Party steps and agent lines (`party_invite`, `party_respond`, `engage`, `action` with `cast_magic`) are written in `docs/chat-filters-alliance-npc-runsheet-survey-67d9-w31-20261205.md`. Reuse them. Do not copy them here.
- New in this Bead: `!synpin <mobId> [distance]` (fixture `synpin-target-mob`, kuluu-next-dwfc.5.25) pins an unkillable mob in front of the GM in one 22-byte line.

## Accounts

| Id | Account | Role |
| --- | --- | --- |
| R | leased pair, reference side | observer, reference |
| K | leased pair, Kuluu side | observer, Kuluu |
| H | a third character with its own account, driven by `headless_partner.py` | the second player character |

H needs no pair lease on a local slot: slot accounts are private copies. Use `Lobbyrone` (`sv8ref1128`, charid 26) if it exists in the baseline (check with `local N sql`). If the pool has no spare account, provision one now (pre-authorized): `python3 scripts/provision_trial_pair.py --pairs 1 --note "Damage Display third PC"`. It prints new names and writes a private credential file. Use the reference-side account for H and leave the other account unused. Passwords are never printed; export credentials with `synthetic_provider.py local N creds <source> /abs/h.json` (mode 600).

## Fixture steps

1. Capacity (`python3 scripts/host_capacity.py`): a pair plus two Kuluu sessions (H counts as `kuluu`). Hold: `lease.py acquire --pool pair --note kuluu-next-vxne.53`, then `synthetic_provider.py local any lock acquire --note kuluu-next-vxne.53`. Record slot N, ports, host.
2. Stage the map command: `synthetic_provider.py stage`, then restart the slot map (the `synpin` command loads at map start). Check the file loaded: `!synpin` alone prints the usage line.
3. Before any login: `local N sql "update chars set gmlevel=5 where charid in (<R>,<K>,<H>)"`, and stand all three in West Ronfaure open ground with `update chars set pos_zone=100,pos_x=147,pos_y=-49.7,pos_z=116 ...`. Never use `!pos` to change zone.
4. Launch R and K as in `docs/config-chat-filters-1yjl20-runsheet-survey-131d-r22-20261205.md`. Launch H: `headless_partner.py launch --credentials /abs/h.json --character <H> --server-ports <auth,data,view,search> --socket /tmp/h1.sock`. Confirm with `send --json '{"cmd":"snapshot"}' --read 3`.
5. Job for H: `!changejob WHM 75`, `!mp 2000`, `!addallspells` (separate lines, 3 s apart). H casts Dia (spell 23) for hits on a mob.
6. Two states, each run with every cell below:
   - Party: R and K are each in a party with H (reference: R `/pcmd add <H>`; Kuluu cannot invite, so H sends `{"cmd":"party_invite","name":"<K>"}` and K accepts with `{"cmd":"party_respond","accept":true}`). Run R+H and K+H as two sub-runs, or use `/acmd` alliance if both are wanted at once. Confirm both party lists by capture.
   - Non-party: `/pcmd leave` on both sides; H stands 4 yalms from the observer in view.

## Stimuli per cell (pinned mob 17187262 Forest Funguar, 17187261 second mob)

Pin the mobs in front of the observer: `!synpin 17187262` from R (and K on its own slot character after R despawns it, or use 17187261 for K). Free them with `!synpin free <id>`.

- Party or non-party PC -> monster (H deals damage in the observer's view): H engages: `{"cmd":"engage","target_id":17187262}`, then `{"cmd":"action","target_id":17187262,"target_index":446,"kind":{"kind":"cast_magic","spell_id":23,"pos_x":0,"pos_y":0,"pos_z":0}}`. Observer reads the popup and log.
- Monster -> PC (H takes damage): `!exec GetMobByID(17187262):setAutoAttackEnabled(true)` then `!exec GetMobByID(17187262):updateEnmity(GetPlayerByName('<H>'))`; or `!mobskill 308 17187262`. Sent from H's own socket, `!exec GetMobByID(17187262):updateEnmity(player)` (47 bytes) needs no name. Re-pin with `!synpin` afterwards.
- PC -> PC (Party->you, Party->party, Party->non-party PC): no LSB duel route is known. Candidate: from H's socket `!exec GetPlayerByName('<observer>'):takeDamage(5,player,xi.attackType.MAGICAL,xi.damageType.FIRE)`. The server then sends a damage action or a HP change only; whether the client files it under a relation cell is the observation. A cell with no popup or line is `unobserved`, not matched. Record the attempt.
- Each cell: Effects relation toggle OFF, capture; ON, capture. Damage Display is Both for the first pass (popups plus log), then Log and Screen if time allows. Leave Config with four Esc presses before each sample (the reference applies a toggle only after the menu closes).

## Cleanup

`!synpin free <id>` for each pinned mob, `/shutdown` R and K, `headless_partner.py stop --socket /tmp/h1.sock`, wait 90 s before relogin, `local N lock release`, `lease.py release --all`, `host_capacity.py release --actor <actor>`. Scratch under `build/<actor>/`.

## Evidence

Write `docs/damage-display-third-pc-paired-observations-<actor>-<date>.json`: per cell and state, stimulus, line, popup, reference and Kuluu result, verdict (`matched`, `different`, `unobserved`), slot, host. Mark the pinned mob `synthetic provider (not LSB-produced behaviour)`. The coordinator scores rows.

## Open questions

- Whether `takeDamage` from a GM socket produces a client-visible damage event at all (PC -> PC cells). If not, those cells need a Ballista or Conflict route (fixture `ballista-0x00d-self-gatebreach-on-team3`) and a new Bead.
- Whether H launches and logs in as written (untested live, as in the w31 sheet).

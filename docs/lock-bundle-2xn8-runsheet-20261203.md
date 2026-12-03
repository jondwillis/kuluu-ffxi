# Lock hold run sheet: lobby roster, second world, Gold World Pass staging and POL-stub handle trials (bundle kuluu-next-2xn8)

Author: survey-5ef9-w26, 2026-12-03. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`. Gold World Pass and creation rows run on real LSB lock rows and carry `staged fixture, not retail behaviour`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to
`docs/lock-bundle-2xn8-paired-observations-<date>.json` and comment on each Bead below.
Format follows the [vw15 run sheet](lock-bundle-vw15-runsheet-20261203.md) and the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md) (its L2 block was the first plan for the expansion notices; this sheet replaces it).
Lock bundle: `kuluu-next-2xn8`. It has no children; members are the seven Beads it tracks.
Tools: [lobby provider](lobby-provider.md) (`scripts/lobby_provider.py`, Bead `kuluu-next-q8gx`), [POL stub research](pol-stub-handle-research-20261202.md) (`scripts/pol_stub.py`), [expansion notices research](lobby-expansion-notices-research-20261202.md), [synthetic provider](synthetic-provider.md).

## 0. Summary

| Item | Value |
| --- | --- |
| Blocking gate | P0 live check of the lobby provider (`kuluu-next-q8gx`, no client has ever run through it). If it fails, blocks L1, L2 and L4 do not run |
| Lock blocks | L1 roster and world list, L2 creation on a second world, L3 Gold World Pass one-time use and dealer capture, L4 expansion notices, L5 login-time 0x04D message, L6 POL handles |
| Lock hold total | 4 h 20 min (260 min) plus up to 35 min optional. Request `--ttl 5h` |
| Lock settings overlay | `--settings login-servmes-0x04d-one-fragment` at acquire (one fixture per hold) |
| Flagged | Kuluu Gold World Pass code entry, Kuluu POL handle layer, two-fragment 0x04D (next hold). See section 7 |

Order follows the bundle design: roster and world switch (L1), creation on the second world (L2), pass one-time use (L3), expansion notices (L4), the 0x04D login message (L5, rides the zone-ins of L1 to L4), POL handles (L6, last because it needs a different reference app).

## 1. Members and census gaps (matched by scenario text, indices at 2026-12-03)

Index is the 0-based position in `docs/feature-census-gaps.json` `gaps`. Re-derive it by text if the file changed. The mixed2 sheet called the expansion gap 273; it is 285 today.

| Member Bead | State | Role in this hold |
| --- | --- | --- |
| `kuluu-next-f6s0.32` | open (P2) | Parent of the title-to-zone-in family. L1 and L2 re-use its provider fixtures |
| `kuluu-next-f6s0.32.13` | open | Staged expansion masks. Block L4 |
| `kuluu-next-f6s0.32.5` | open | Gold World Pass dealer and one-time use. Block L3 |
| `kuluu-next-f6s0.32.1.2` | open | POL-stub live trial and the host patch. Block L6 |
| `kuluu-next-f6s0.32.3.3` | open | Login-time 0x04D fixture. Block L5 (live run still needed) |
| `kuluu-next-f6s0.32.3.2` | open | Maintenance and shutdown messages. 8, 35, 257-259 are matched (4ce9-w12). Only the 0x04D part remains: block L5 |
| `kuluu-next-f6s0.18.53` | open | Event VM opcode qualification. L3 step 8 captures the Ambleon 0x87 traffic on the reference. Observation only |

| Gap idx | Census scenario text (exact) | Owner | Status today | Block |
| --- | --- | --- | --- | --- |
| 281 | Create Character world stage with two worlds listed | `f6s0.32` | open | L2 |
| 282 | Create Character on a second world | `f6s0.32` | open, `needs` `kuluu-next-q8gx` | L2 |
| 284 | Character list: switch world from the roster | `f6s0.32` | open, `needs` `kuluu-next-q8gx` | L1 |
| 285 | Expansion entitlement and update notices in the lobby | `f6s0.32.3` | partial, `needs` `kuluu-next-2xn8` | L4 |
| 757 | Gold World Pass one-time use at character creation | `f6s0.32.5` | open | L3 |
| 551 | PlayOnline handle association: link a character to a handle, create and name a handle | `f6s0.32.1.2` | partial | L6 |
| 841 | Server maintenance notice: login-time 0x04D SERVER_MESSAGE shown after login | `f6s0.32.3` | open, `needs` `kuluu-next-2xn8` | L5 |
| 330 | Server maintenance or shutdown warning messages | `f6s0.32.3` | scored; 0x04D part is the residual 841 | L5 |

Re-trial only if the provider run in L1 shows a state change (all already scored on 2026-12-01 to 2026-12-03; do not repeat for their own sake):

| Gap idx | Census scenario text (exact) | Why it is touched |
| --- | --- | --- |
| 283 | Character list with several characters: switch character and world | L1 shows the same roster; world name and registered count are the open parts of its scored rows |
| 552 | Forced character rename at login (You need to change this character's name.) | `Renameme` in `roster-states.json` |
| 434 | World Transfer: resolve a destination name collision from the yellow roster entry | Same `Renameme` row |
| 605 | Character list: race-change eligibility marker on a roster entry | `Racechange` in `roster-states.json` |
| 280 | Character creation on another race, other worlds and Gold World Pass | Parent of 281, 282 (residuals) |
| 423, 424, 758 | Gold World Pass issuance and outstanding-pass inspection; rewards; Kuluu no-pass branch | Scored 2026-12-02. L3 reuses the same Ambleon staging for the one-time-use row only |
| 70, 398, 399 | Settings Management rows | Not stageable here (`kuluu-next-wg6q`). Out of scope |

## 2. Evidence already stored (do not repeat)

- Roster selection, camera pan, two-world roster paired through three scorecard rows (zz31 `84a96981`): selection and pan matched; world name and registered count open (gap 283 state).
- Hume, Elvaan, Tarutaru, Galka entries and the Galka stage to final confirm: paired (gap 280 state).
- Gold World Pass dealer menu, outstanding-pass inspection, expired quote, issuance, all milestone rewards and refusals: scored on `xi-trial` (`docs/gold-world-pass-*-paired-observations-20261202.json`). No-pass branch matched.
- Maintenance system messages 8, 35, 257-259: matched on the synthetic provider (`docs/lock-bundle-mixed-paired-observations-20261203.json`).
- Expansion banner masks on LSB defaults: observed `0x0FFF` (survey-8409-m); LSB shows 11 lit banners and never enforces `accounts.expansions`.

## 3. Before the hold (P0)

Run each step in order. Stop on `held by` at any lease or lock command. Touch no fixture before the lock holds.

1. `export BEADS_ACTOR=survey-5ef9-w26` (or your own actor); `python3 scripts/hub_push.py --sync`; `uptime` (load under 6).
2. `mkdir -p ~/Library/Application\ Support/kuluu`. Build: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Static checks that cost no lock time:
   - `python3 scripts/lobby_provider.py validate scripts/lobby-provider/*.json` (all six must print `ok`).
   - `python3 scripts/pol_stub.py validate scripts/pol-stub/*.json` (four fixtures, all `ok`).
   - `bd show kuluu-next-q8gx` and check its note for a later live result. Flags in section 7.
4. Patched reference tree for L6 (do before the lock; it is a build, not a lock use):
   - Copy the reference tree to a scratch path outside Git. Apply `scripts/pol-stub/host64-pol-status-server.patch` to it (`patch -p1 < scripts/pol-stub/host64-pol-status-server.patch` from the tree root). Build it the way `docs/hosts.md` and the reference-client skill describe. The submodule pin `reference/xi-on-anything` stays unchanged.
   - Check that the app log holds the marker `session with --server: game hosts stay on the server` (`run-reference.py` enforces the same marker and refuses an unpatched app).
   - If the build cannot be made in 20 min, drop L6 (see section 7) and record `unpaired (blocked: patched reference app)`.
5. Leases: `python3 scripts/lease.py acquire --pool pair` (an `sv*` pair; prefix the call with your own `BEADS_ACTOR`), one `reference-port:<n>`, one key-drive port, and `python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-q8gx` for the provider (the provider uses 54310 to 54313). Record every lease id.
6. Take the lock with the 0x04D setting overlay: `python3 scripts/synthetic_provider.py lock acquire --ttl 5h --settings login-servmes-0x04d-one-fragment --note kuluu-next-2xn8`. One settings fixture per hold, so `login-servmes-0x04d-two-fragments` waits for another hold (section 7). Check the overlay: `docker exec xi-survey-map-1 printenv XI_MAIN_SERVER_MESSAGE` prints the text.
7. `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/ref.json` and the same for `nat.json`.
8. Record ids once, read-only: `python3 scripts/synthetic_provider.py sql "SELECT charid, accid, charname FROM chars WHERE charid IN (<ref>,<nat>)"`. Save the output (charid, accid) for L3 and L6.
9. Launch settings: baseline profile, 1280x720, no texture pack, addon or overlay, same Clipping Plane, Kuluu Minimum graphics at 30 FPS. Record the effective settings once.

### P0 gate: lobby provider live check (blocks L1, L2, L4)

The provider (`kuluu-next-q8gx`) has passed only offline tests. Its live check is pending, so run it first and write the result before any block uses it.

1. `python3 scripts/lobby_provider.py run --fixture scripts/lobby-provider/roster-states.json --listen 54310,54311,54312,54313 --upstream 59431,59430,59001,59002 --log /tmp/lp-<actor>.jsonl` (stop on `held by` for the lease of step 5).
2. Reference first, stopping at the character list (leave out `--character`):
   `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --server-ports 54310,54311,54312`
3. Kuluu, also at the list (the reference flag takes three ports, Kuluu four; do not pass `--server`):
   `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --server-ports 54310,54311,54312,54313`
4. Pass conditions (all):
   - The log has one `session` line per client and one 0x20 `rewrite` line that lists the names `Otherworld`, `Renameme` and `Racechange` for each client.
   - Each client shows the three added rows and a two-entry world list.
   - Select `Otherworld` in each client: the client enters the zone of the real first character. The log has no `key_drift` and no `key_pad_timeout` line.
5. If the account profile does not match (the fixture uses `"*"`, so a match is not needed) or any condition fails: stop both clients (section 3 rules), copy the log lines to the result file, comment on `kuluu-next-q8gx`, and skip L1, L2 and L4. L3, L5 and L6 do not use the provider and still run. Budget 25 min of the 40-min P0 for this gate.
6. If it passes, stop both clients by `/shutdown`, keep the provider running only if L1 starts at once; otherwise stop it with Ctrl-C and release nothing yet.

### Rules for every block

- Both clients, same inputs, same order. GM lines are one command per line, sent once, at least 2 s apart (never closer), and each `!exec` line is under 130 bytes (the longest here is 34).
- After a cross-zone `!zone` or `!pos`, send a second in-zone `!pos`. `!immortal` and similar act on the current target: clear the target first.
- On every launch, omit `--server` on the Kuluu line. The ports carry the route (the provider or the lock relay). The reference line takes three ports and Kuluu four.
- Stop each client with `/shutdown` typed in the client, never `kill`. If a client ignores it for 20 s, record the PID and use `kill <pid>` as the last resort, then `ps -p <pid>`. Never `pkill -f`.
- Restart each client between expansion masks (the reference mask R accumulates; research open question 8).
- Typing GM lines: reference through control-port `chat_send`; Kuluu through the agent-socket chat command. `scripts/slash_line.py` is the fallback.
- If Kuluu frames come back white, capture through key-drive (`screenshot` command on `FFXI_KEY_DRIVE`).
- Lock release resets the database from baseline. Do not hand-restore rows that the release restores; the SQL restores below are for steps within the hold only.
- Provider checks for each lobby run: a `session` line per client, the 0x20 `rewrite` line with the fixture names, no `key_drift`, no `key_pad_timeout`. Discard a zone-in with either of the last two.

## 4. GM lines and SQL

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| Z1 | `!zone 232` | 9 | Port San d'Oria (Ambleon, event 710) |
| P1 | `!gotoname Ambleon` | 18 | Move to the dealer, then send one in-zone `!pos` |
| G1 | `!setgil 5000` | 13 | Dealer gil if the SQL gil update is skipped (the pass costs 1000) |

L3 staging SQL (run offline, both clients stopped; `<dealer>` is the reference character on the dealer side; `<nat>` and `<ref>` come from P0 step 8). Recipe source: `gwp-onetime-nopass` in `docs/trial-staging-recipes-20261202-w22.json`, with `gold-world-pass` in `docs/trial-staging-recipes-20261201.json`.

```
python3 scripts/synthetic_provider.py sql "SELECT * FROM char_world_passes WHERE inviter IN (<ref>,<nat>) OR invitee IN (<ref>,<nat>)"
python3 scripts/synthetic_provider.py sql "DELETE FROM char_world_passes WHERE code BETWEEN 9000000000+<ref>*100 AND 9000000009+<ref>*100"
python3 scripts/synthetic_provider.py sql "INSERT INTO char_world_passes (code,inviter,expiry,invitee,joined,invitee_claims,inviter_claims) VALUES (9000000004+<ref>*100,<ref>,UNIX_TIMESTAMP()+604800,NULL,0,0,0)"
python3 scripts/synthetic_provider.py sql "UPDATE char_inventory SET quantity=5000 WHERE charid IN (<ref>,<nat>) AND location=0 AND slot=0 AND itemId=65535"
```

Run the same INSERT with `<nat>` in place of `<ref>` for the Kuluu pair (its own `@base+4` row, so the two pairs never share a code). The SELECT is the pre-image; save it to `artifacts/survey-5ef9-w26/gwp-before.txt`. The first statement is read only. The column list was checked against the live table on 2026-12-02 by the w22 recipe; check it again with `SHOW COLUMNS FROM char_world_passes` before the INSERT.

Character-less account for the second creation (L3 step 5):

```
python3 scripts/synthetic_provider.py sql "INSERT INTO accounts (id,login,password,current_email,registration_email,timecreate,timelastmodify,status,priv) SELECT <new id>,'<new login>',password,'','',NOW(),NOW(),1,1 FROM accounts WHERE id=<nat accid>"
```

Take `<new id>` as the maximum `accounts.id` plus 1 (read it first) and `<new login>` as a new name of at most 15 letters that no account has. No `chars` row is added (lobby error 339 refuses another character on an account that already has one; `provision_trial_pair.py` always clones a character, so it is not used). Write its creds file by copying `nat.json` and changing the `user` field to the private login form that `creds` prints (`python3 scripts/synthetic_provider.py creds` adds a fixed prefix; read the file it writes for `nat`). The new password is the `nat` password. Credentials stay in `build/`, never in Git.

## 5. Order and why

L1, L2, L4 reuse one provider process per fixture and need no client restart cost beyond the launches. L3 does not use the provider, so it runs between the provider blocks to give the provider log time to be read and copied. L5 needs no extra launch: every zone-in of L1 to L4 prints the 0x04D notice once per login. L6 runs last because it launches the reference through `pol_stub.py` with the patched app and needs the reference alone.

Run order: P0, L1, L2, L3, L4, L5 (annotate during L1 to L4, plus one dedicated login), L6, P9.

## 6. Blocks

All expected results are `unknown, observe` unless a stored source is named.

### L1. Roster states and world list, `roster-states.json` 25 min

Gaps: 284 (primary). Touched, already scored: 283, 552, 434, 605.
Fixture: `scripts/lobby-provider/roster-states.json` (two worlds `Kuluuone` and `Kuluutwo`; added characters `Otherworld` on world 2, `Renameme` with rename bit0, `Racechange` with bit1; replies `rename`, `delete`, `world_pick`, `name_check`, `register` all `ok`). Start the provider as in P0 step 1 if it is not running.

| Step | Ordered inputs (reference first, then Kuluu) | Capture | Expected reference result |
| --- | --- | --- | --- |
| L1.1 | Open the character list. Read the rows, their order, the world name and the registered count | Frame of the list; the provider `rewrite` line | Rows in the fixture order; yellow `Renameme`; mark beside `Racechange` (stored: yellow row and gold star different, needs-fix) |
| L1.2 | Look for a world switch control on the roster: tab, cursor on `Otherworld`, any key the roster help shows | Frames of the roster help line; control-port state | No control (dormant 0x2B; static recomp answer). Record the screen as `no control` |
| L1.3 | Move the cursor across rows; read the world name for `Otherworld` | Frame per row | World name `Kuluutwo` for `Otherworld` (unknown, observe) |
| L1.4 | Select `Renameme`. Read the rename prompt, type a new name, read the result row | Frames, provider `local` 0x28 line | Stored: prompt matched in kind, different in colour (rows 552 and 434) |
| L1.5 | Select `Otherworld` and enter the world | Frame of the zone-in | The zone of the real first character (provider design). Log: no `key_drift` |
| L1.6 | In-world after zone-in: read the login notice (L5) | Chat log lines | 0x04D text once per login |

Scorecard rows (reuse): `lobby: Character list: 16-slot grid and character count lines` (missing), `lobby: Character list: rename-required entry drawn in yellow` (different), `lobby: Character list: race-change eligible entry shows a gold star` (different). Proposed (new, family `lobby`): `Character list: world switch control on the roster (none in the reference)`, `Character list: world name beside an other-world entry`.
Restore: stop the provider. No database change.

### L2. Creation on a second world, `two-worlds.json` 25 min

Gaps: 281, 282 (primary). Touched: 280.
Fixture: `scripts/lobby-provider/two-worlds.json` (two worlds; `Otherworld` on world 2; `name_check`, `register` and `world_pick` `ok`; creation default world 2; the new character enters the fixture roster and nothing is written to the database). Restart the provider with this fixture (`--fixture scripts/lobby-provider/two-worlds.json`, same ports, a new log path).

| Step | Ordered inputs | Capture | Expected reference result |
| --- | --- | --- | --- |
| L2.1 | Open Create Character on an empty slot. Type the name first (name text was lost on a retry in zz31), then reach the world stage | Frame of the world stage, both world names | Two worlds listed (unknown, observe; the reference lists 1 to 199 by name, skipping the character's own) |
| L2.2 | Pick `Kuluutwo`. Finish race, nation and confirm | Frame at each stage, the provider `local` 0x22 and 0x21 lines | Confirm line matches the stored `Register "<name>" and begin play?` row |
| L2.3 | After the registration message, read the roster | Frame; the next 0x20 `rewrite` line | New row with the new name; world name `Kuluutwo` when the reference sends a world name in 0x22 (Kuluu sends none, so its row always lands on `create.world_id` 2) |
| L2.4 | Select the new row | Frame of the zone-in | Real first character's zone |

Kuluu sends no world name in 0x22 (research: provider design note), so the world stage on Kuluu may not exist as a stage; record the screen. Scorecard rows (reuse): `access: Create Character: world and world-password stages` (missing). Proposed: `lobby: Create Character world stage lists both worlds`, `lobby: Create Character on a second world: new roster row and world name`.
Restore: stop the provider.

### L3. Gold World Pass one-time use and dealer capture 45 min

Gaps: 757 (primary). Touched: 423, 424, 758 (scored). Bead `kuluu-next-f6s0.32.5`; capture for `kuluu-next-f6s0.18.53`.
No provider. Both clients use the lock relay: reference `--server-ports 59431,59430,59001`, Kuluu `--server-ports 59431,59430,59001,59002`, no `--server`.

1. Stage the SQL of section 4 (clients stopped). Place both characters in zone 232: `python3 scripts/synthetic_provider.py sql "UPDATE chars SET pos_zone=232 WHERE charid IN (<ref>,<nat>)"`.
2. Launch both with `--character`. Z1 on both, then P1 and a second in-zone `!pos`.
3. Dealer side (reference first, then Kuluu): talk to Ambleon (event 710). Read the outstanding-pass line. Record the 10-digit code from the pass row (`9000000004+<ref>*100`).
4. Creation side, reference only. Stop the reference character client. Launch the reference with the character-less creds (section 4), lobby ports `59431,59430,59001`, no `--character`. Create Character, type the name, reach the pass field, type the code of step 3. Frame the result.
5. Expected first use: creation succeeds. Check the row: `python3 scripts/synthetic_provider.py sql "SELECT code,invitee FROM char_world_passes WHERE code=9000000004+<ref>*100"` (invitee set).
6. Second use: repeat step 4 with the same code on a second character-less account (add one more row, section 4). Expected (static, unverified): lobby error 316, 317 or 339. Record the code and the box text. Then expire the row (`UPDATE char_world_passes SET expiry=UNIX_TIMESTAMP()-60 WHERE code=9000000004+<ref>*100`) and an unknown code and repeat.
7. Kuluu creation leg: runs only if Kuluu has a pass field (section 7 flag). If not, record `unpaired (blocked: Kuluu has no Gold World Pass entry)` and run the Kuluu creation without a pass to record that Kuluu skips the stage.
8. Event VM capture for `f6s0.18.53` (reference only, 10 min): install the packet tap (`python3 scripts/reference_packet_tap.py --port <port> install --ids 0x01B,0x04D`, then `read`), talk to Ambleon, answer No then Yes at the quote, and read the s2c reply types. Expected (static, from the w22 recipe and the Bead note): begin replies UNAVAILABLE 0, ISSUED 1, NOT_ENOUGH_GIL 2, CONFIRM_PRICE 3; confirm replies UNAVAILABLE 5, ISSUED 6, NOT_ENOUGH_GIL 4. Record request kind and params per choice. No Kuluu leg: it cancels at opcode 0x87 (`kuluu-next-yxn4.65`).

Scorecard rows (reuse): `access: Create Character: world and world-password stages` (missing), `lobby: Create Character: invalid Gold World Pass shows FFXI-3316 'Incorrect Gold World Pass.' and returns to the world stage` (missing), `npc: Ambleon’s Gold World Pass price quote and purchase confirmation` (missing, needs `yxn4.65`). Proposed (new, family `npc`): `Gold World Pass one-time use: first creation with the code succeeds and marks the invitee`, `Gold World Pass reuse refusal at character creation (316, 317 or 339 box)`, `Gold World Pass expired code refusal at creation`.
Restore: `lock release` resets the database (passes, characters, accounts). Within the hold, nothing needs undoing. Save the post-state SELECT to `artifacts/survey-5ef9-w26/gwp-after.txt`.
Labels: `staged fixture, not retail behaviour`.

### L4. Expansion notices S1 to S13 (gap 285) 60 min (95 with optional)

Bead `kuluu-next-f6s0.32.13`. Source: scenario table S1 to S13 in the [research](lobby-expansion-notices-research-20261202.md#staged-paired-scenarios). One provider start per mask; both clients run at once on the same mask, then are stopped.
Fixtures: copies under `build/lobby-provider/` (not in the repository) of `scripts/lobby-provider/two-worlds.json` with `accounts."*".login` set per row, for example:

```
mkdir -p build/lobby-provider
python3 - <<'E'
import json
d = json.load(open('scripts/lobby-provider/two-worlds.json'))
d['accounts']['*']['login'] = {'expansions': 0x0FF7, 'features': 0xFD}
json.dump(d, open('build/lobby-provider/s3.json', 'w'), indent=2)
E
python3 scripts/lobby_provider.py validate build/lobby-provider/s3.json
```

Masks: s1 `0x0FFF`/`0xFD`, s2 `0x0001`, s3 `0x0FF7`, s5 `0x0FFD`, s7 `0x1FFF`; optional s4 `0x07FF`, s6 `0x0FDF`, s8 `0x3FFF`, s9 features `0x00`, `0x01`, `0xFC`. Start the provider per mask: `python3 scripts/lobby_provider.py run --fixture build/lobby-provider/<s>.json --listen 54310,54311,54312,54313 --upstream 59431,59430,59001,59002 --log /tmp/lp-<actor>-<s>.jsonl`. For S10 and S11 use `scripts/lobby-provider/lobby-error.json` with `--select-error 214` or `215`, then `--login-error 214` or `215`.

Per mask (about 6 min for a pair): launch both clients (P0 step 2 and 3 commands, no `--character`), screenshot the title screen, the login result and the Select Character screen. Read the reference words over the control port: `[0x10457B44]` (install mask I) and `[0x10457B48]` (account mask R). Stop both clients by `/shutdown`; stop the provider.

| Row | Mask run | Captures | Expected reference result |
| --- | --- | --- | --- |
| S1 | s1 | Title banners, feature icon, wardrobe icons, the Select Character screen | 11 lit banners, feature bit0 icon, six lit wardrobe icons |
| S2 | s2 | Title banners after login | 11 dim banners |
| S3 | s3 | Banners, Select Character | Banner k=2 dim, no 0xD7 box |
| S5 | s5 | Banners | Banners k=0 and 4..6 dim, others lit (RoZ gate) |
| S7 | s7 | Select Character screen | One 0xD7 box, then the roster |
| S10 | lobby-error, select 214, then 215 | The error box and the after-OK screen | FFXI-3214 (entry 24), FFXI-3215 (entry 25), one OK |
| S11 | login 214, then 215 | Same at login | Same boxes at login |
| S12 | s2, then relog to s1 without restart | Banners after the second login | R accumulation (needs-fix undecided, row g) |
| S13 | s3, zone in, set a search comment, read the packet log | Client 0x0E0 +0x8C and +0x90 | `0x0FF7` and `0x0FFF` |
| S4, S6, S8, S9 | optional | As in the research table | As in the research table |

Kuluu checks: the `Server expansions: ...` line on the roster (`expansions_line` in `char_list.rs`), banners on the title, the 0xD7 box, 214 and 215 text, the update banners. Record each as present or absent in the baseline profile. For S12 do a relog in one process on each client.
Scorecard rows (reuse): `lobby: Title screen: expansion banners and version text` (different), `lobby: Expansion area refusal messages 184/185 text and colour` (different), `lobby: Lobby refusal at character select: OK returns to the title menu with Select Character highlighted` (different), `lobby: Unregistered expansion area on a provider that does not enforce entitlement: the character still logs in to the area` (matched). Proposed (new, family `lobby`): `Title banner lit or dim by expansion mask`, `Title banner RoZ gate (banners k=4..6)`, `Mog Wardrobe icons by feature mask`, `Select Character 0xD7 expansion-not-installed notice`, `Lobby errors 3214 and 3215 at select and login`, `Expansion mask accumulation across a relogin`, `Search comment 0x0E0 masks under a staged mask`.
Restore: stop the provider; remove `build/lobby-provider/*.json` if the hold is the last use.

### L5. Login-time 0x04D server message (gap 841) 10 min (annotation on L1 to L4 plus one dedicated login)

Bead `kuluu-next-f6s0.32.3.3`; also `kuluu-next-f6s0.32.3.2` (gap 310 narrowing). The overlay `login-servmes-0x04d-one-fragment` was set at acquire (P0 step 6), so no extra staging is needed. The map server sends the notice at zone-in (c2s 0x04B then s2c 0x04D, text from `XI_MAIN_SERVER_MESSAGE`).

1. During each zone-in in L1 to L4, copy the chat lines that appear once per login.
2. Dedicated check at the start of L3: launch both clients with `--character`, in the same order, and read the notice lines once; then both type `/servmes` and read the re-fetch.
3. Compare: text, line breaks, colour, wording of the prefix, and that the notice shows once per login.

Expected: both clients print the same notice once per login (unknown for colour and prefix). The two-fragment join is not run (section 7).
Scorecard rows: new `Login-time 0x04D server message (one fragment) printed once after login`, and for `/servmes`: `/servmes re-fetches the login message`. Reuse nothing; the system-message row (330) stays scored.
Restore: none; `lock release` removes the overlay.

### L6. POL handle screens with the stub and the patched reference 40 min

Gap 551. Bead `kuluu-next-f6s0.32.1.2`. Reference only; Kuluu has no PlayOnline layer (the sign-in panel is host-only), so record `no Kuluu counterpart` in the result.
Preconditions: the patched reference app (P0 step 4), one reference lease and one `reference-port`.

Copy each fixture to scratch and set the leased character's roster values (content id, char id, world), because a mismatch makes state 14 fail with no record (a fixture error, not a result):

```
mkdir -p scratchpad/survey-5ef9-w26
cp scripts/pol-stub/one-slot.json scratchpad/survey-5ef9-w26/pol-one-slot.json
```

Edit `contents[0].content_id`, `char_id` and `world` in the copy (the lock database's `chars.charid` is the LSB content id; confirm against the roster entry bytes if state 14 fails). Repeat for `no-handle.json`, `three-slots-blanks.json` and `unlinked.json`. Then, for each fixture, one launch (10 min each):

```
python3 scripts/pol_stub.py run --fixture scratchpad/survey-5ef9-w26/pol-<name>.json \
  --log artifacts/survey-5ef9-w26/pol-<name>.jsonl -- \
  python3 scripts/run-reference.py --reference-profile baseline --accept-agreement \
  --credentials build/synthetic-provider/creds/ref.json --character <ref> \
  --server-ports 59431,59430,59001 --reference-root <patched reference tree> --pol-status stdio
```

(`run-reference.py` reads the password into `FFXI_PASSWORD`; it never shows on the command line.) Order: `one-slot`, `three-slots-blanks`, `no-handle`, `unlinked`. Capture frames of the character list and the entry result, the control-port state, and the stub log (one JSON line per request).

| Fixture | Expected (static; the trial decides) | Proposed row |
| --- | --- | --- |
| `one-slot` | Registered path: status request with handle 0 | `lobby: status request names handle and content index at character select` |
| `three-slots-blanks` | Status request names the selected character's handle; no `hnhead` list | `lobby: hn handle list with 1-3 handles and blanks` (expected absent) |
| `no-handle` | State 14 finds no record; entry error | `lobby: entry with no PlayOnline content record shows an error` |
| `unlinked` | Auto-link, no prompt; then an entry error from a host defect (the host's table does not change; not original behaviour) | `lobby: unlinked character auto-linked to first free handle, no prompt` |
| all | Does any layout open `hnhead` or the naming, Yes/No and Cancel screens? | `lobby: handle naming, Yes/No and Cancel dialogs` (expected unreachable) |

Answers to the open questions in the research doc go into the result file (hn* reachability, error 0x14b, list +0x64). If a layout opens an hn* screen, file one Kuluu lobby mechanism Bead per screen under `kuluu-next-f6s0.32.1` (LobbyPlugin owner), per the member Bead.
Restore: stop the app with `/shutdown`; the stub exits with the host. Remove the scratch fixtures. The lock reset covers the database. Offer the host patch upstream after the trial (member Bead).

## 7. Members and legs that cannot run (flags)

| Member or leg | Why | Needs (Bead) |
| --- | --- | --- |
| Lobby provider live result (blocks L1, L2, L4) | No client has run through it; step P0 is the first live check | `kuluu-next-q8gx` (in progress; lease expired 56 minutes before this sheet was written, assignee `survey-5ef9-w8`). Comment the P0 result there |
| L3 Kuluu leg: Gold World Pass code at character creation | No Kuluu field for the code: the 0x22 builder `build_view_name_check` fills only name and password (0x40-byte packet, no +0x50 pass); a grep of `kuluu` and `kuluu-session` for a pass field found none | Create a Bead: "Kuluu Create Character: Gold World Pass entry in the 0x22 name check (+0x50)". Row `lobby: Create Character: invalid Gold World Pass shows FFXI-3316 ...` is already missing |
| L3 Kuluu dealer purchase | Kuluu cancels Ambleon event 710 at opcode 0x87 before the quote | `kuluu-next-yxn4.65` (open, P2) and `kuluu-next-f6s0.18.53` |
| L6 Kuluu leg | No PlayOnline layer in Kuluu | None until an hn* screen is reached on the reference; then a `kuluu-next-f6s0.32.1` child per screen |
| L6 patched reference app | The pinned host routes `ffxi00.pol.com` through DNS under `--pol-status`; the patch is applied to a separate tree and not to the submodule | A reference build recipe (if P0 step 4 fails, a Bead "Build the POL-status reference tree for lock trials") |
| Two-fragment 0x04D (L5) | One settings fixture per lock hold | Next hold with `--settings login-servmes-0x04d-two-fragments` (`kuluu-next-f6s0.32.3.3` step 4) |
| Settings Management Server slot (gaps 70, 398, 399) | A gamecore storage stand-in is needed | `kuluu-next-wg6q` |
| Optional: L4 S4, S6, S8, S9 | Time only (about 35 min) | none |

If a flagged Kuluu leg cannot run, record `unpaired (blocked: <Bead>)` and do not record a missing feature without the reference result beside it.

## 8. After the hold (P9)

1. Stop both clients with `/shutdown`; confirm with `ps -p <pid>`. Stop the provider (Ctrl-C), `pol_stub` ends with the host. Never `pkill -f`.
2. `python3 scripts/synthetic_provider.py lock release`. Confirm the baseline checksum is verified. The release resets the database from baseline, including the passes and accounts staged in L3.
3. `python3 scripts/lease.py release <lease>` for each lease (the pair, the reference port, the key-drive port, `proxy-port:54310`). Never `--all`.
4. Write `docs/lock-bundle-2xn8-paired-observations-<date>.json`: per gap, status, reason class (`needs-fix`, `intentional`, `undecided`) and evidence paths (frames, provider and stub logs). Include host, game hash, reference commit, effective settings, fixture and settings overlay, the P0 gate result and the label `synthetic provider (not LSB-produced behaviour)`.
5. Comment the result path on `kuluu-next-2xn8` and on each member Bead (`kuluu-next-q8gx` too, with the P0 result).

## 9. Minutes

| Block | Minutes | Notes |
| --- | --- | --- |
| P0 Before the hold: steps, launch settings, the provider live gate | 40 | The gate takes 25 of the 40. Includes lock acquire and the `printenv` check |
| L1 Roster and world list | 25 | Gap 284 |
| L2 Creation on a second world | 25 | Gaps 281, 282 |
| L3 Gold World Pass one-time use and dealer capture | 45 | Gap 757; 10 of the 45 are the reference-only 0x87 capture |
| L4 Expansion notices | 60 | Five masks (s1, s2, s3, s5, s7), S10 to S13. Plus 35 optional for S4, S6, S8, S9 |
| L5 Login-time 0x04D | 10 | Annotation plus one dedicated login |
| L6 POL handles | 40 | Four fixtures at 10 min; needs the patched app |
| P9 Restore, release, record | 15 | |
| Total | 260 | 4 h 20 min. Up to 295 min with options. Request `--ttl 5h` |

If the P0 gate fails: skip L1, L2 and L4 (110 min), leaving 150 min for L3, L5 and L6. If the patched app is missing: skip L6 (40 min).

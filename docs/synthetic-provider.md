# Synthetic trial provider

Some census features need server input that the local LSB server never sends.
The synthetic provider supplies that input to both clients from an isolated LSB server.
Evidence from it is labelled `synthetic provider (not LSB-produced behaviour)`.
It never establishes LSB or retail server behaviour; it scores only how each client responds to the same input.

Tracker: `kuluu-next-f6s0.27.2.1`. Each census gap keeps its own owner Bead for observation and scoring.

## Parts

| Part | Path | Purpose |
| --- | --- | --- |
| Tool | `scripts/synthetic_provider.py` | Stage fixtures, seed the private database, run the lock lifecycle, place characters, print inject commands. |
| Compose project | `scripts/synthetic-provider/compose.yaml` | Project `xi-survey`, same image digest as `xi-trial`, tailnet ports. |
| Serverless tool | `scripts/serverless_provider.py` | Serve packet fixtures to clients with no LSB stack (see Serverless provider). |
| Registry | `scripts/synthetic-provider/registry.json` | Every fixture with its census gaps and layout source, and every no-provider gap with its fixture kind or the reason it is not yet producible. |
| Fixtures | `scripts/synthetic-provider/fixtures/<id>/` | Lua overlays. Packet recipes live in the registry and are encoded at stage time. |
| Staging root | `~/kuluu-synthetic-provider` (`XI_SURVEY_ROOT`) | Generated `.env` (mode 600), copied overlays, encoded packets, `overlays.compose.yaml`, `manifest.json`. Not in Git. |

The fixture directory sits under `scripts/` because the provider is trial harness, like `scripts/trial-server/`.
OrbStack mounts only internal-disk paths reliably, so the tool copies fixtures to the staging root before each start.

## Isolation from xi-trial

- The project has its own containers, network and database volume (`xi-survey_database`).
- It reads `xi-trial` only twice: a `mariadb-dump --single-transaction` of `xidb` at seed time, and the mesh volumes mounted read-only.
- It reuses `~/kuluu-trial/login.cert`, `login.key` and `map.lua` read-only, so the TLS pin and map settings match.
- Ports bind to the tailnet address `100.83.177.9` (`XI_SURVEY_HOST`): auth 59431, data 59430/tcp, view 59001, search 59002, map UDP 59430, database 34409.
  Set `XI_SURVEY_HOST=100.83.177.9` in the staging `.env`. `zone_settings.zoneip` then names the same address, so clients reach the map server directly.
- Seeding sets `zone_settings` to that address and port 59430, clears `accounts_sessions`, sets `gmlevel >= 1` and prefixes every login with `xs`.
  The private copy of `sv3ref1114` is `xssv3ref1114`. It never shares a name with a shared-server account, so shared account leases do not apply.

## Lock server lifecycle

The provider is the exclusive lock server. Use it for `!addtime`, zone interaction, and trials that need no other players.
It stays stopped until a worker holds the `server:lock` lease. One worker owns it at a time; others wait in a FIFO queue.
The old manual `up` and `down` commands and the `xi-survey-server` lease are superseded. `xi-survey-server` is now an alias of `server:lock`.

| Command | Effect |
| --- | --- |
| `lock acquire [--ttl 2h] [--wait-timeout 1h] [--note <bead>]` | Join the queue and take the lease. Restore the baseline when the stack runs or `lock.dirty` exists. Run the memory guard, start the stack, and probe login. A failed start stops the game services and releases the lease. |
| `lock release [--force]` | Needs the lease. Reset `xidb` from the baseline and verify its checksum, remove staged overlays and `lock.dirty`, stop the stack, and release the lease. Another holder blocks it. `--force` cleans an orphaned stack only when no one holds the lock. |
| `lock baseline [--force]` | Needs the lease. Stop the game services, then record the dump and table checksum through temporary files. `acquire` records it on a fresh volume. When the volume exists without a baseline, inspect it and run this with `--force` while no one holds the lock. |
| `lock status` | Show the holder, the queue, the baseline state, and the stack state. |

Memory guard: the VM has about 11.7 GiB and each map server needs about 2.8 GiB.
`acquire` refuses to start when the `docker stats` estimate of free memory is under 4.5 GiB, and when the RestartCount cannot be read. It also records the `xi-trial-map-1` RestartCount and fails when it rises.
Docker steps need the OrbStack host that runs `xi-trial`. When `docker inspect xi-trial-database-1` fails locally, the lock, stage, seed, up, stop, down, status, place and sql commands run over ssh on that host.
`KULUU_LOCK_SSH` names the ssh target (default `100.83.177.9`). `KULUU_LOCK_CLONE` names the clone there (default `/Volumes/Kuluu/src/kuluu`). `KULUU_LOCK_NO_FORWARD=1` disables forwarding.
`XI_SURVEY_HOST` comes from the environment, then the staging `.env`. `stage` writes `100.83.177.9` there when missing.
The relay `scripts/trial_relay.py` forwards loopback 59431, 59430, 59001, and 59002 to the lock server. Launchers keep `--server 127.0.0.1`.
Waits use `scripts/wait_for.py --timeout SECONDS --pid PID`. Beads with label `lock-bundle` share one acquisition; `scripts/next_batch.py` lists them with their members. Members are children or Beads the bundle links with a `tracks` dependency.

## Local server

Any host with Docker can start ephemeral copies of the lock server, one per slot. The Mac mini can too, beside `xi-trial`.
They are the default place for lock-server work, because they remove the wait for `server:lock`.
Use the Mac mini's `lock acquire` only when no host with a free paired slot can start a local server.
Hold each local server for one worker or bundle, and release it.

Put the word `local` before any command. A slot number may follow it; slot 0 is the default.

| Slot | Compose project | Staging root | Host lease | Ports |
| --- | --- | --- | --- | --- |
| 0 | `xi-local` | `~/kuluu-local-server` | `local-server` | the ports below |
| N (1 to 7) | `xi-local-N` | `~/kuluu-local-server-N` | `local-server:N` | each port below plus 10 × N |

`local any lock acquire` tries slots 0 to 7 in order and takes the first free one. It prints the slot and the client ports.
Name that slot in every later command, for example `local 2 place Surveythrr <fixture>` and `local 2 lock release`.
An acquire on a held slot exits 75 at once and does not queue. `local lock reap` without a slot reaps every slot.

| Command | Effect |
| --- | --- |
| `local lock acquire --why <cause> [--ttl 2h] [--note <bead>] [--settings <id>] [--zones <ids> \| --full \| --lazy] [--from <source>]` | The map server loads each zone at its first entry (lazy, no ships or transports) by default. Fishing on a lazy server prints wrong lines, such as synergy text: the server reads each zone's fishing message base at start-up only. Use `--full` for fishing. `--full` starts every zone; `--why weather` and `--why transport` select it unless `--lazy` is given. `--zones` loads only the named zones. `--why` names what needs a private stack: `time`, `weather`, `transport`, `restart`, `overlay`, `inject`, `db`, `empty-zone`, `zone-busy`, or `other`. Take the host lease. Start OrbStack when it is stopped. Copy the lock server's baseline and TLS pair from the mini, load the starting database, start the stack, and probe login. A failed start removes everything and frees the lease. |
| `local lock idle-reap [--minutes 20]` | Release each slot that has had no logged-in client for the limit, whoever holds it. Idle time is 0 while `accounts_sessions` has a row; otherwise it is the time since the newest character save, capped by the stack's age. The goal loop runs it every 15 min, and `local any lock acquire` runs it first. |
| `local N snapshot save <name> [--force]` | Save slot N's database as a snapshot on this host. Log clients out first: the game services stop and restart. |
| `local snapshot list`, `local snapshot delete <name>` | List or delete this host's snapshots in `~/kuluu-local-snapshots`. |
| `local lock release [--force]` | Remove the containers, the network, the database volume and the staging root, then free the lease. Stop OrbStack when acquire started it and no other container runs. |
| `local lock reap` | Remove a stack whose lease is gone, because its holder died or its time ended. `scripts/goal` runs it at launch. |
| `local lock status` | Show the leases, the stack state and whether staged files exist. |
| `local creds`, `local place`, `local sql`, `local inject-command`, `local shim` | The same commands on the local stack. |

- Ports are on loopback only, so no relay is needed: auth 57431, data and map UDP 57430, view 57001, search 57002, database 34509.
  Launch with `--server-ports 57431,57430,57001` for the reference and `--server-ports 57431,57430,57001,57002` for Kuluu.
  Slot N adds 10 × N to each port. The acquire prints the exact `--server-ports` values.
- `--from` picks the starting database. Slots do not share databases, so one slot's changes never reach another.
  - `baseline` (the default) restores the lock baseline and checks its table checksum.
  - A snapshot name restores that snapshot and checks the checksum recorded when it was saved.
  - `trial` streams a read-only, consistent dump of `xi-trial` through Docker context `xi-trial`, then makes the private `xs` accounts.
    Use it when a trial needs the current state of the shared characters. `xi-trial` is never written.
- Change the state after acquire with `local N place`, `local N sql`, or `--settings` overlays.
  Save a prepared state with `local N snapshot save`, so later holds and other workers on this host start from it.
  Snapshots stay on their host and out of Git. The zone address is set for each slot after the restore.
- How many slots fit depends on the host. Each acquire runs three guards and refuses when one fails:
  memory (4.5 GiB free in the Docker VM), disk (5 GiB free), and CPU.
  The CPU guard counts every running map server, `xi-trial` and `xi-survey` included, at 0.5 core each, against the Docker VM CPUs.
  Clients still need paired slots from `scripts/host_capacity.py`; a server alone does not make room for clients.
- A release stops Docker only when that slot's acquire started it and no other container runs. Otherwise Docker keeps running.
- The baseline is the mini's lock baseline, so the accounts are the same private `xs` copies. A shared account lease is not needed.
  The mini needs a recorded baseline (`lock baseline`) before a local acquire can copy it.
- The image digests equal the lock server's. Record `local server` and the host with the evidence, beside the synthetic label when it applies.
- On the host that runs `xi-trial`, acquire copies the baseline and TLS pair from its home directory, not over ssh.
  The slot mounts the `xi-trial` mesh volumes read-only. Its ports stay on loopback, so its clients run on that host.
- Two things stay on the host as a cache: the images and the mesh volumes `kuluu-local_navmeshes` and `kuluu-local_ximeshes` (768 MB).
  On other hosts, the first acquire copies the meshes through Docker context `xi-trial`. Remove them with `docker volume rm` when the host retires.
- Renew a long hold with `python3 scripts/lease.py renew local-server` (slot N: `local-server:N`). After the lease ends, any `local lock reap` removes the stack.
- The host capacity gate reads load and memory, so it sees the stack's map server without a separate count.

Measured on the MacBook (M1 Max, OrbStack with 1 CPU and 16 GiB), 2026-12-02, image `3177d4f6`:

- Acquire took 39 s with OrbStack stopped and the meshes cached. The first acquire, with the mesh copy, took 78 s. Release took 5 s.
- The idle map server used 36% to 62% of one core and 2.65 GiB; the whole stack used about 2.9 GiB.
- Kuluu `target/debug/kuluu` (main at f5187829 plus other sessions' uncommitted work) logged in as `xssv3nat1114`, character Surveythrn,
  with the pinned certificate and entered zone 103. `/shutdown` ended the client. The reference client was not run against it.
- After release no `xi-local` container, network or volume remained, and OrbStack was stopped again.

Two slots on the MacBook, 2026-12-03: slot 0 held a bundle while `local any lock acquire` skipped it and started slot 1.
Slot 1 started in 31 s with 12.8 GiB free before start. Its login probe passed on ports 57441, 57440 and 57011.
Its release removed only the `xi-local-1` stack and left slot 0 running. No client was run against slot 1.

Snapshots and sources on the MacBook (OrbStack with 3 CPUs), 2026-12-03: `--from trial` seeded slot 0 in 38 s with 46 `xs` accounts.
A marker `char_vars` row survived `local 0 snapshot save` and `local any lock acquire --from <snapshot>` into slot 1 (25 s).
Slot 1's zones pointed at its own port 57440 after the restore. No client was run against either slot.

On the Mac mini (Docker VM with 4 CPUs and 11.7 GiB), 2026-12-03: `local any lock acquire` started slot 0 beside `xi-trial` in 43 s.
It reported 8.7 GiB free and 1.0 of 4 cores needed. It mounted `xi-trial_navmeshes` and `xi-trial_ximeshes` read-only.
Release removed the slot. Every `xi-trial` container kept running, and both mesh volumes remained.

## Serverless provider

`scripts/serverless_provider.py` delivers packet fixtures with no LSB server, database, docker stack or `server:lock` lease.
Use it for a `packet-injection` fixture that needs only one character in an empty zone.
It refuses event overlays, shims, SQL staging, captured-packet fixtures, and packets that move the map session.
A fixture whose `staging` note names a second character, an NPC or a server state still needs the LSB provider.
The label is the same: `synthetic provider (not LSB-produced behaviour)`.

One process runs an independent loopback server for each client (default 2), so both clients get the same character and the same bytes.
It imports the sign-in, lobby and map legs from `tools/staticserver.py` in the pinned reference checkout (MIT).
It adds the data-port exchange that Kuluu waits for, the lobby key counter, the registry fixtures and the loopback checks.
It accepts only a random password that it writes to `~/kuluu-serverless-provider/client-N.json` at each start.

| Command | Effect |
| --- | --- |
| `run [--fixture ID]... [--after S] [--zone Z] [--pos x,y,z[,rot]] [--self-ids]` | Serve in the foreground and print the launcher options for each client. With `--after`, send the fixtures S seconds after the first zone-in. `--self-ids` writes the character's ids at offsets 4 and 8. |
| `inject ID...` | Send fixtures now to every client in the zone. Exit 1 when a client is not in the zone. |
| `status` | Show which clients are signed in and in the zone. |

In a client's chat, `!inject synthetic/<id>.bin`, `!zone <id>`, `!pos <x> <y> <z>` and `!where` act on that client only.
Ports: control 56430, client 0 from 56431, client 1 from 56441. Change them with `--base-port` and `--control-port` (before the command word).
Client 0 and client 1 are equal; give each client process its own number.

Status: the protocol tests pass (`scripts/test_serverless_provider.py`). No live client has signed in through it yet (kuluu-next-f6s0.76.2).

## Settings overlays

A `settings-overlay` fixture sets scalar LSB settings through `XI_<FILE>_<KEY>` variables on the map service. The stack already uses this for `XI_LOGIN_VER_LOCK`.
It is opt-in per hold: `lock acquire --settings harvest-festival-2005-settings`, or `XI_SURVEY_SETTINGS=<id>[,<id>]` for `stage` and `up`.
`lock release` removes the staged variables. Table settings (date windows such as `EGG_HUNT`) and dates fixed in an event script need a Lua overlay instead.
For Harvest Festival, check both map container variables with the registry command before pairing.
Verify activation on the first treat trade to Phamelise through her dialogue and the Costume effect.

The login server message is the same route. The client sends c2s 0x04B at zone-in and the map server answers with s2c 0x04D fragments of `xi.settings.main.SERVER_MESSAGE`.
`login-servmes-0x04d-one-fragment` and `login-servmes-0x04d-two-fragments` set `XI_MAIN_SERVER_MESSAGE` (one fragment, then two).
Name one of them in `lock acquire --settings`, then launch both clients. Each login prints the notice once. Do not select both.

## Recipe

```sh
export BEADS_ACTOR=<actor>
python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note <bead>   # queues, starts, probes login
python3 scripts/synthetic_provider.py creds survey3-ref-login.json "$PWD/build/synthetic-provider/creds/ref.json"
python3 scripts/synthetic_provider.py creds survey3-nat-login.json "$PWD/build/synthetic-provider/creds/nat.json"
python3 scripts/synthetic_provider.py place Surveythrr smithy-moogle-talk-1057   # character must be offline
XI_CONTROL_PORT=<leased> python3 scripts/run-reference.py \
  --reference-profile baseline --accept-agreement --credentials "$PWD/build/synthetic-provider/creds/ref.json" \
  --character Surveythrr --server-ports 59431,59430,59001
FFXI_KEY_DRIVE=127.0.0.1:<leased> python3 scripts/run-client.py --menu-profile baseline --credentials "$PWD/build/synthetic-provider/creds/nat.json" \
  --character Surveythrn --server-ports 59431,59430,59001,59002
python3 scripts/synthetic_provider.py inject-command std-message-324-master-level-sync   # type the printed line in each client
python3 scripts/synthetic_provider.py lock release   # reset the database, stop, free the lease
```

`inject-command` takes several fixture ids and prints one `!inject` line for each.
With `--delay <seconds>`, it prints one `!exec player:timer(...)` line that injects all of them after the delay.
Use the delay when a menu must be open first. Type the line, then open the menu. The command refuses a line over 136 bytes.
The `player:timer` binding is not verified on the lock server yet. Confirm it in the first trial that uses it.

`run-reference.py` uses the pinned build from `reference/baseline.json`. Do not pass `--reference-root reference/xi-on-anything`; that DLL does not match the pin.
`FFXI_KEY_DRIVE` sets the Kuluu key-drive port; lease it as `kuluu-keydrive-port:<port>`.
Use `--menu-profile baseline` for Kuluu. The default enhanced profile draws event text in the centred panel, which is an enhancement.
`sql "<statement>"` runs SQL on the private database only. Use it for fixture state, never on `xi-trial`.
Shut both clients down before `place`; the server overwrites the position at logout.
A `roe_active` list in a fixture's `staging` block makes `place` write those Records of Eminence into `chars.eminence`.
The next login makes them active. Lua cannot add a record, and an edit while online is lost at the zone-out save, so `place` refuses an online character.

## Add a fixture

1. Pick the gap from the registry `gaps` list. Read its owner Bead for the pinned event ids, text ids or packet contract.
2. Event overlay: confirm the actor is published (image `/server/data/zones/<zone>/npcs.yaml`) and has no script in the image.
   Write `fixtures/<id>/<Script_Name>.lua`. Start only original event ids with zero or minimal parameters.
   Write no dialogue text and no reward logic. Record the event source (pinned DAT path and hash) in `layout_source`.
3. Packet injection: add a `packet` recipe with `opcode`, `size` (multiple of 4) and typed `fields` (`u8`, `u16`, `u32`, `i32`, `f32`, `cstr`, `bytes`).
   Name the layout source: a pinned reference reading first, an LSB header or observed LSB capture next. XiPackets is a lead only.
   Mark arbitrary trial values in `values_note`.
4. Add the fixture to `fixtures`, set the gap's `fixture` field, and add a `staging` block when position matters.
5. Run `python3 scripts/test_synthetic_provider.py`, then `stage` (or `up`). Overlay changes need a map restart: `docker compose -p xi-survey restart map` after `stage`.
6. Pair both clients in the same session state. Record the fixture id, the label, the layout source and the server identity with the evidence.

## Packet delivery

The image (LSB `73e01519`) ships GM command `!inject <path>` (permission 1).
It calls `CLuaBaseEntity::injectPacket`, which reads header byte 1, reads twice that many bytes from the file relative to `/server`, and pushes the packet to the commanding character.
The tool writes packet files to `/server/synthetic/<id>.bin` with four bytes of zero padding.
The padding covers opcodes at or above 0x100, where byte 1 also carries the ninth opcode bit.
The packet goes only to the character who types the command. Two-client scenarios inject on each client separately.
The running map server bind-mounts the packet directory. `stage` empties it in place and keeps the directory, so a hold keeps its mount.
A copy older than this change replaced the directory. Every later `!inject` in that hold then failed with "Cannot open file" (survey-lock3, B4).
Check `docker logs xi-survey-map-1` for that message when an injected line is missing in both clients.

### Run-time values (`render`)

A static fixture cannot hold ids that the server assigns at login. `render <fixture>` writes a patched copy into the staged packet directory and prints its `!inject` line.

- `--id <ServerId> --index <ActIndex> [--pos X Y Z --dir D]` fill a 0x00D self or remote update.
- `--set OFFSET:TYPE=VALUE` overwrites one field. `--bit OFFSET:BIT=0|1` changes one bit and keeps the others.
  Type `cstr` writes ASCII text and one zero byte, for example `--set 30:cstr=Name` for the 0x02A string argument.
- `--field BITOFFSET:WIDTH=VALUE` overwrites a bit-packed field, for example the caster id of the 0x028 action (`40:32=<id>`) and the first target id (`150:32=<id>`) in `breakga-0x028-mob-cast`.
  Bits count from bit 0 of byte 0 and fill each byte from the low bit, like `packBitsBE` in the LSB source.
- `--base <hex>` starts from a captured packet instead of the recipe. Only recipe fields with `"probe": true` apply, then `--set` and `--bit`.
  A probe field with `"mask"` changes only the masked bits.
- `--name <name>` names the output. Use one name per character, for example `<fixture>--<character>`.

Capture a reference packet with the control-port `lua` call `xi.packets.last(false,0x37)`. Use the same base for both clients, with each character's own id.
`render` is forwarded to the shared host like `stage`, so the file lands in the staged directory of the lock server.

## Turn-in-place fixture (kuluu-next-w7xb)

Gap: "Motion stage loop count and half-clip mode (for example ROM/192/98.DAT main)" (owner dwfc.5.10).

- Model: NPC model 2712 is `ROM9/1/112.DAT` (file id 53007). Its `turn` directory holds `@tl0` (Motion stage loop byte 1, mode 1: first half) and `@tr0` (loop byte 1, mode 2: second half).
  Its 'turn' directory sits beside `idl0`, `wlk0` and `dft0`. `scripts/turn_clip_models.py --game build/game-installs/30261102_0` lists all 137 NPC model DATs with such stages.
- No open-zone NPC uses one: an `npc_list` and `mob_pools` scan of the LSB database finds only instance zones (Nyzul Isle 1534, 1540, 1589, 1592; Ruhotz Silvermines 2252 and mob 2255; Everbloom Hollow 2255; Ghoyus Reverie 1546).
  So the fixture injects the actor.
- Trigger: three 0x00E packets on one actor in Bastok Markets, no server support needed.
  Spawn with model 2712 and dir 0, then position-only updates to dir 32 and back to dir 0, so both turn senses occur.
  Use `render turnclip-0x00e-spawn-2712 --set 50:u16=1534` for a model that real NPCs use.

```sh
python3 scripts/synthetic_provider.py inject-command turnclip-0x00e-spawn-2712 turnclip-0x00e-dir32 turnclip-0x00e-dir0
```

Run on the lock server in each client at `!zone 235`, standing near Horatius. Type one line, wait 3 s, type the next.
Open question for the paired trial: the reference consumer that picks `@tl0` or `@tr0` is not located in the generated C.
A facing change on a stationary actor may not start it. If neither client shows a turn, try `!exec` with `npc:setPos(...)` on a real NPC through `scripts/commands`.
The loop byte with bit 7 (`ROM/192/98.DAT` main, file 58829) has no trigger yet; this fixture covers the mode nibble only.

## Crowd fixture (kuluu-next-gqop)

Gaps: `Character Models Displayed threshold` (kuluu-next-ctw2.3) and `Al Zahbi active-character crowd` (kuluu-next-fk50.44).
LSB caps the PC spawn list at 32 within 45 yalms and cannot create live PCs, so the fixture injects s2c 0x00D spawns for N fake PCs into each viewer.

- Layout: 124-byte 0x00D, SendFlg 0x1F (Pos, Status, Hp, Name, Look). Offsets are the ones of the live-trialed `pc-look-head-*` fixtures and the Kuluu decoder `ffxi-proto/src/decode/entity.rs`:
  UniqueNo 4, ActIndex 8, SendFlg 10, Dir 11, X 12, height 16, ground depth 20, Speed 28, SpeedBase 29, Hpp 30, ServerStatus 31, GrapIDTbl 72 (face | race<<8, slot i tagged i<<12), Name 90.
  No reference build was read for this fixture; the encoder is covered by `scripts/test_synthetic_provider.py` (`CrowdPackets`).
- Members: UniqueNo `--id-base` + n (default 900000), ActIndex 0x600 + n (up to 256). Race cycles 1..8, face changes every 8 members, head alternates bare and model 15, other slots bare. Names `Crowd001`.
  Equipment beyond the head is not varied. Positions are a golden-angle spiral of 1.5 yalm steps around `--center`. The direction byte is arbitrary.
- The packets exist only on the viewer's client. They are not server state, so the clients never see each other's crowd and `lock release` needs no cleanup.

```sh
python3 scripts/synthetic_provider.py lock acquire --ttl 2h --note kuluu-next-gqop
# in each client: !zone 48, then stand still and read the position, for example from the control-port status call
python3 scripts/synthetic_provider.py crowd --count 48 --center <X> <Y> <Z>   # run after acquire, because stage empties the packet directory
# type the printed "spawn:" line in each client; type "despawn:" or zone out to remove the crowd
```

Do not run `crowd` before `lock acquire` stages: `stage` empties `packets/`. The command is forwarded to the lock host like `render`, which needs this commit in that clone.
Run the spawn line in each client at the same position. Set Character Models Displayed to 25, 38 and 50 in each client and record which `Crowd` names draw.
Run the same in a control zone (for example `!zone 245`) for the Al Zahbi comparison.
Open questions for the first live run: whether `injectPacket` in a `!exec` loop delivers 48 packets in one go; whether the client draws a spawn without a sent 0x00E; whether the direction byte faces inward.

## Verified runs

- 2026-11-30, host Mac mini, image `3177d4f6`, reference pin `4cb22de` baseline profile, game `30261102_0`:
  Kuluu `22d82199` with `--menu-profile baseline`.
  - `smithy-moogle-talk-1057`: Talk on actor 17748198 starts event 1057 in both clients. One log line with an advance arrow; Enter closes it.
  - `std-message-324-master-level-sync`: both clients print system message 324 as two lines with the parameter substituted.
  - `group-solicit-no-reason0` (reference only): the pending-invite icon stayed and `/join` still joined. Reason 0 did not clear the invite.
  Paired verdicts and evidence paths are in `kuluu-next-f6s0.27.2.1`.

- 2026-11-30 batch 2, same pins: overlays for Michaela, Abyssea Campaign, Explorer Moogle and Dremi; packets 0x0DE Reasons 1, 2, 4, 0x08E and 0x111.
  Cycling overlays keep a per-player counter, so each client sees every event id in order.
  Frames are under `artifacts/synthetic-provider-wf/`. Verdicts are in `kuluu-next-f6s0.27.2.1`.

- 2026-11-30 batch 3: Smithy trade 1058, Curator Moogle 1061, 0x00D remote look, 0x017 chat, 0x02A zone messages, 0x0E6 Ballista. Frames in `artifacts/synthetic-provider-wj/`.
  Drive notes: chat commands in Kuluu need `/` then Backspace before the text; `scripts/event_dat_blocks.py` lists event ids per actor;
  `!zone <id>` and `!pos x y z <zone>` move a character without a relaunch. `!pos x y z` without the zone id did not move it in zone 103 on 2026-12-01.
  The reference died twice with SIGBUS during chat injections.

- 2026-12-01 batch 4 (survey-c8a2-ww): Ru'Aun first touch, Reisenjima tenth Ingress and Ethereal Droplet, Trisvain 3002, Rendezvous Point 779-781, Port Jeuno zone-in 324, Shami's Coffer 451.
  Frames are under `artifacts/synthetic-provider-ww/`. Rows are in `docs/synthetic-provider-paired-observations-20261201b.json`.
  Drive notes:
  - Reference chat: the control port `chat_send` call sends a line. After `target {"index":N}`, the first Enter often does nothing; press Enter again.
    Actor index is the actor id minus `0x1000000 + zone*4096`.
  - Reference event ids: `xi.packets.last(false,0x32)` in a `lua` call returns the last 0x032. The event id is a u16 at 0x0C.
    `xi.packets.last(true,0x5b)` returns the event end; its option is a u32 at offset 8.
  - Kuluu chat lines fade, and each screenshot costs about 2.5 s. Read `event_dialog` open, close and stall lines in the Kuluu log instead.
  - Reisenjima staging: Ingress registration blob `000080FF` plus key item 2893 (Scintillating Rhapsody) shows the tenth destination.
  - After a cross-zone `!pos`, issue a second in-zone `!pos` to fix the height. Otherwise the character can float out of NPC range.
  - `!exec <lua>` (permission 4) runs Lua on the map server; its output arrives as a system message. GM chat lines over 136 bytes are rejected.
  - Shami's Trove chests: `!exec` with `setStatus(0)` on the three chest NPCs shows them to both clients until the map restarts. No 0x00E injection is needed.
  - Fixture restore: `tables.txt` is space separated. `CREATE TEMPORARY TABLE ... LIKE chars` fails on its FULLTEXT index,
    so restore `chars` through a regular table (`tmpchars_ww`) and `UPDATE chars ... JOIN`. Use `LC_ALL=C` and `grep -a` on dumps.

## Shims (derived image)

Four server answers have no Lua or `!inject` route: c2s 0x05A (Region Info), the lobby character select, the fishing fight start (s2c 0x115) and the zone-in s2c 0x00A.
LSB makes them in C++ with its own data. `scripts/synthetic-provider/lsb/` holds small changes for the pinned LSB source:
four map modules (`synthetic_region_info.cpp`, `synthetic_fish_fight.cpp`, `synthetic_zone_map.cpp`, `synthetic_fish_result.cpp`) and a `data_session.cpp` patch. Each reads a file in `/server/synthetic`, so they need no restart.
Without that file they change nothing.

```sh
python3 scripts/synthetic_provider.py build-image xi-survey-shim:73e01519   # long: full LSB build, amd64
XI_SURVEY_SHIM_IMAGE=xi-survey-shim:73e01519 python3 scripts/synthetic_provider.py lock acquire --note <bead>
python3 scripts/synthetic_provider.py shim enable besieged-0x05e-region-info      # and colonization-0x071-mode3
python3 scripts/synthetic_provider.py shim enable lobby-error-select --code <N>   # loginErrors code
python3 scripts/synthetic_provider.py shim enable fishing-0x115-fight-serve-known  # or ...-golden-intuition100
python3 scripts/synthetic_provider.py shim enable ballista-zone286-0x00a-map104    # before the zone-in
python3 scripts/synthetic_provider.py shim status
python3 scripts/synthetic_provider.py shim disable                                # or lock release
```

- `build-image` needs a real LSB git checkout at `LSB_REVISION` in `build/lsb-server` (git-ignored) or `XI_LSB_SOURCE`.
  `vendor/server` is a tracked partial copy without history or Docker files and cannot build.
  Fetch: `git init build/lsb-server`, then `git fetch --depth 1 https://github.com/LandSandBoat/server.git 73e015192696e3208d0e3af46215db8fc79fb49c` and `git checkout FETCH_HEAD`.
- `besieged-0x05e-region-info` and `colonization-0x071-mode3` replace the matching LSB packet in the 0x05A reply. The other stays stock.
- A `fish-fight` fixture gives the body of every server 0x115 its fields. The server keeps its hook timing and catch, and takes the same values into its hooked-fish record.
- A `zone-map` fixture (kind `packet-rewrite`) adds a `<zone> <map> [<sub>]` line to `zone-map.cfg`. A 0x00A with that ZoneNo keeps ZoneNo and gets the installed MapNumber. EventNo and EventNum follow when they equal ZoneNo. It lets a client enter a zone whose area files are missing (zone 286).
  The client keys the zone dialog and NPC name files on ZoneNo, unless ZoneSubNo (u16 0x9E) is 1000..1299. So `<sub>` (fixture `zone_sub_no`) sets ZoneSubNo when LSB sent 0. Zone 286 uses 1000.
- The shim image differs from the pinned digest by these patches only. Record the tag with the evidence. It is untested until a lock trial builds it.
- `synthetic_fish_result.cpp` reads `fish-result.cfg`. `fishing-stage apply rodbreak` writes it (see Forced fishing results).
  `build-image` labels the image `kuluu.shim.modules=<module files>`. Images built before that label, such as `xi-survey-shim:73e01519`, lack this module.
- `lock release` deletes the shim files. Staging without `XI_SURVEY_SHIM_IMAGE` runs the pinned digest and `shim enable` refuses.

## Memory and the exit-134 crash loop

- Exit 134 on map, connect, world and search (2026-11-30): the database container (restart `no`) had stopped, while the app containers (`unless-stopped`) kept restarting.
  Each start failed with `Unknown server host 'database'` and aborted, 96 restarts in all. The database now also uses `unless-stopped`.
  Always end a session with `lock release`, which stops every container, and check `docker ps -a` for a looping project.
- The map server loads every zone assigned to it (300 by default) and needs several GB. On the 3 GB docker VM it and `xi-trial-map-1` were OOM-killed (exit 137).
  Limiting zones through `zone_settings.zoneip` does not work: the map runs in single-process mode (`map_port: 0`) and logs
  `Zones assigned to this process: 300` and `Loading 300 zones` whatever the rows say (tried 2026-12-01; the `zones` subcommand was removed).
  While the private map loaded, `xi-trial-map-1` restarted (RestartCount 11 to 12). Do not run the private stack while another worker needs xi-trial.
  Untried routes: a smaller private `zone_settings` table (delete rows, which breaks zoning), or a lower-memory image setting.
- 2026-12-01: the user raised the OrbStack VM to 7.8 GiB (`docker info` MemTotal 8394125312). `xi-trial-map-1` uses about 2.7 GiB.
  The lock lifecycle now applies the memory guard and the RestartCount check (see Lock server lifecycle).

## Static traces (survey-e1c4-wi)

Static research of reference `4cb22de` (`generated/FFXiMain.unpacked.dll`, `generated/all/funcs_*.c`) and game `30261102_0`, 2026-12-01.
No client ran. Addresses are guest addresses in that build. File paths are relative to the game install.

### Adventuring Fellow menu (gap index 288)

- The Status submenu handler `0x1014a1e0` maps item 12 to the layout `fe_main` (push at `0x1014a2e3`, opener `0x1014cb40`).
- `fe_main` is Trust Ascension, not the fellow menu. Its title help is 1096, "alter ego points". Rows 2-7 use help 1100-1105, "Change Celestite for ... alter egos".
- Its selection handler `0x1014cb50` opens `fp_cat` from row 1. Rows 2-7 pass category 0-5 to the `fe_equip` object.
- `fe_main`, `fe_equip`, `fe_inven`, `fp_cat`, `fp_cat2` and `fp_info` are new in the November game data.
- The layout `fellow` is in `ROM/119/51.DAT` at offset `0x2904a8`. It has 6 rows: help 626 Talk, 360 Magic, 359 Ability, 26 Item, 38 Trade and 627 Disband.
- No reference to `fellow` exists in the packed or unpacked DLL, as ASCII or UTF-16. No generated-C immediate encodes it.
- An install-wide search found the name only in layout archives (`ROM/0/1`, `118/111`, `91/15`, `178/14`, `176/75`, `119/51`). No event DAT names it.
- 108 of the 468 layout names in `51.DAT` have no DLL literal. The discovery audit already lists `layout.fellow` as an unreferenced resource.
- Fellow talk text exists only in the dialog tables of the five Rendezvous Point zones (50, 231, 236, 238 and 243).
  Fixture `rendezvous-point-talk-779-781` covers that path.
- Result: this build has no client path that opens a field fellow menu or a dismissal. A synthetic provider cannot produce it without a retail capture.
  Gap 288 stays `not-yet-producible`.

### Mog Segment award (gap index 368)

- Battle message `ROM/27/72.DAT` (file id 7027) entry 824 reads "[The ]<actor> gains <number> moogle segment[s]."
  The actor is the caster. The number is parameter index 1 (Data2), unlike experience (8) and capacity (718), which use index 0.
- The s2c 0x029 handler `0x1009e8d0` (registered at `0x100945c1`) prints only for loaded actors.
  ActIndexCas and ActIndexTar must name actors whose UniqueNo matches UniqueNoCas and UniqueNoTar.
- A static `!inject` file cannot carry a character's own UniqueNo and ActIndex. Fixture `battle-msg-824-moogle-segments` uses `!exec player:messageBasic(824, 0, 50)` instead.
- The Sheol dialog tables (file ids 68530-68537) hold "You receive N moogle segment[s] for a total of M." at index 7249 (7252 in 68537).
  A 0x02A line resolves against the current zone's table. LSB has no Sheol zones, so this line is not producible.
- Rabao (zone 247, file id 6667) holds Pilgrim Moogle lines: 12176 menu, 12274 "Segments owned", 12275 RP conversion query and 12280 "You receive N segments."
  These belong to the reinforcement point exchange, not to the Vortex award.
- The balance row needs the Currencies 2 page. Its menu init arms a one-shot callback and sends the request. The 0x118 handler `0x10099660` passes data only to an armed callback.
  A trial opens Status > Currencies 2 and stages `char_points` in SQL (fixture `currency-mog-segments-0x118`).
- The retail award trigger, and whether retail sends message 824, the Sheol line or both, remain unverified.

### Besieged state display (gap indexes 221, 498 and 564)

- The chat command table at `0x10356d00` uses 24-byte entries. `/besiegemap` and `/bmap` share command id `0x51`.
  `/regionmap` is `0x50`, `/campaignmap` is `0x52` and `/colonizationmap` is `0x53`.
- The dispatch table at `0x103581b8` maps `0x51` to `0x1007d330`. That handler opens the Region Info map `0x101e8f50` in mode 1.
  It acts only when two global UI objects exist and a busy flag is clear. The flag's meaning is not decoded.
- Mode 1 loads the map image file id 53416 (`ROM/161/34.DAT`) and a static table of 34 map markers at `0x103822b8`.
  Modes 0, 2 and 3 load file ids 5312, 53443 and 53569.
- The opener calls `0x101ea1d0`, which reaches the Region Info request `0x10098010` (c2s 0x05A). So `/bmap` also triggers the 0x05E shim answer.
- Layouts `beseige1` and `beseige2` show the Besieged block of 0x05E. The `besieged-0x05e-region-info` shim serves that block.
- No DLL string contains `morale` or `siege`, except `besiegemap`. No layout name other than `beseige1`, `beseige2` and `imperial` belongs to Besieged.
  Evidence of absence: the client has no separate morale gauge or battle HUD. The map and the 0x05E block are the only state display.
- Attack announcements are zone text in the Al Zahbi table (zone 48, file id 6468), indices 7773-7822.
  Examples: 7773 "Al Zahbi is under attack!", 7774-7776 breach lines, 7799 the Candescence loss and 7816 the victory line.
- The lines end without a prompt, which fits a zone broadcast. Fixtures `zone-msg-besieged-48-<index>` send them as 0x02A. The retail opcode is unverified.
- Index 7861 in the same table matches LSB `ITEM_DELIVERY_DIALOG`, so the pinned indices align with the LSB zone table.
- Imperial Standing gains use zone text, for example index 7760 "Your Imperial Standing has increased!". Battle message 54 in `ROM/27/72.DAT` is the Besieged points line.

## Static triage (survey-e1c4-wk)

Static triage of the open `unsupported-content-provider` gaps with provider `no-provider` or `unknown`, 2026-12-01.
Sources: reference `4cb22de`, game `30261102_0`, and the survey-485f-r1 handler map. No client ran.
Each gap has a `static_triage_2026_12_01` triage key with the class, evidence and covering rows.
Classes: (a) packet or command path with a fixture; (b) generic event or action path; (c) no client path; (d) undetermined.

### Packet paths (class a)

- Ballista scoreboard, Scout and Rook lines use s2c 0x0E6 (handler `0x100a21c0`). Trial `kuluu-next-f6s0.27.2.2` runs the existing fixtures.
- Ballista check-window chevrons use s2c 0x0C9 OptionFlag 1 (draw `0x10135380`). New trial `kuluu-next-f6s0.27.2.6` runs `ballista-0x0c9-general-chevrons`.
- Campaign Allied Notes use s2c 0x071 mode 2. Coalition ranks use 0x071 mode 3. Both stay in lock bundle `kuluu-next-4y3c`.

### Generic event and action paths (class b)

- Voidwatch, Proto-Waypoints, Limbus furnace and coffers, and Odyssey Rabao menus are event actors. No feature handler or layout exists.
- Campaign physicians and generals and Limbus notorious monsters use generic 0x00E entities and 0x028 actions.
- Reive momentum lines are zone dialog text. The reive gauge has no handler and no layout (class c).
- Moogle Amplifier is status effect 629 in `ROM/180/102.DAT`. It is not an item or a key item.
- Reinforcement-point lines are Sheol dialog text (file ids 68536 and 68537, lines 7251-7260). LSB has no Sheol zones.
- Adoulin notorious monster boxes are "Treasure Box" NPCs in the Adoulin field zones. Each has one Talk event, 5004-5007.
  The NPC name lists are file ids 86491 + zone - 256. The event DATs are file ids 84735 + zone.
- No box, key, expiry or eligibility text exists in those zones beyond the generic "It won't open." (7072).
- LSB places the Ceizak box (17846757) at the origin with no script. A probe overlay must also move the actor.

## Static triage (survey-e1c4-wl)

Static triage of the open `no-provider` gaps outside the unsupported-content and lobby groups, 2026-12-01.
Sources: reference `4cb22de` (`generated/all/funcs_*.c`, `generated/FFXiMain.unpacked.dll`) and game `30261102_0`. No client ran.
Each gap has a `static_triage_2026_12_01` triage key. The classes are the same as in the survey-e1c4-wk section.

### Shout/Yell spam filter (class a)

- The s2c 0x017 handler `0x100e37a0` reads Kind at 4, Attr at 5, a u16 at 6, the sender (15 bytes) at 8 and the text from 0x17.
- Attr bit 0 adds the `[GM]` tag. Attr bit 3 makes the text start with a hex block of 7 comma-separated fields (parser `0x100fda60`).
- No other Attr bit is read, and no packet field marks spam.
- Kinds 1, 0x1A, 0x22 and 0x23 go to the spam check `0x100da5e0`. Config 0xCE selects its mode: 0 off, 1 drop the line, 2 print category 9 message 0x159 instead.
- The check compares the sender and the normalised text with rules from the client files `prohibited.txt` and `allowed.txt` (loader `0x101bedf0`, UTF-8).
- When the files do not load, the config callback `0x1019d490` sets 0xCE back to 0. Tell (kind 3) never reaches the check.
- Fixtures `chat-shout-spam-rule-match` and `chat-tell-spam-rule-match` carry the token `kuluuspamprobe`. They are in lock bundle `kuluu-next-ak76`.
- Open points: the user-data folder of the rule files, the rule syntax, and the text of message 0x159.
- An Attr bit 3 line without a hex block leaves the parser output undefined. This can explain the reference SIGBUS in the attr-fe trials.

### Generic event paths (class b)

- Venture Roll: Lower Jeuno event DAT 6065, actors 17780925-17780927, events 10073-10075. Each event holds all game lines of dialog file 6665 (9606-9634).
- Crafting Escutcheon: Faulpie (17719379) events 3576, 3581 and 3582 in zone 230, dialog entries 16584-16589. The radius check is server-side.
- Dynamis-Divergence shared entry: one 688-byte event per city, menu "Enter D. <city> (Shared)?".
  Zone 230 actor 17720015 event 3636 (dialog 16695-16705). Zone 234 actor 17736064 event 691 (16728).
  Zone 239 actor 17756500 event 581 (10936). Zone 243 actor 17772869 event 10299 (16036).

### No client path (class c)

- Al Zahbi crowd: config 0x3C (Character Models Displayed) has one reader, `0x10082d70`. It sets the per-pass limit and resets the counter.
- The only consumer, `0x100cbde0`, exempts actors by per-actor flags and links only. It compares no zone id. The retail change is server-side.
- Login support gifts: no DAT or DLL string names them. The client shows only the generic obtain line.

### Undetermined (class d)

- Adventuring Fellow in past areas: unlock line 8386 is in dialog file 6518 (zone 98), used by actor 17179412 (events 109, 110, 113).
- No DAT or DLL string names an Allied Tag summon refusal. The server picks the refusal message, so a retail capture is needed.

## Known limits

- `!inject` covers map-server packets only. The lobby select error shim is the only lobby provider; login and friend-service behaviour needs another one.
- Overlays start events; they do not implement eligibility, trades, rewards or persistence.
- The map server watchdog kills the process when a zone load stalls the main tick. The compose file raises it to 120 s. Without that, zone changes crash the map server.
- Shami's Trove chest actors are hidden by default. Reveal them in memory with `!exec` and `setStatus(0)` (batch 4) before the overlays can run.
- The map server image can crash in a mob roam tick (`RoamRegion::contains`). Compose restarts it; connected clients then time out (FFXI-4001).
- On this slow emulated server, Kuluu's single 0x00A can arrive before the map server creates the pending session. Relaunch Kuluu if login fails.
- The npcs.yaml height for Smithy Moogle (0.2) is below the floor the client uses (2.0). Stage characters at the client floor height.

## Dynamic mob with a chosen model (`synmob-dynamic-mob`, kuluu-next-w7r7.17)

Use it in a zone that has no `mob_spawn_points` rows, where `!spawnmob` fails.
It is lock-server-only and runs on a local slot after `local N lock acquire`.

```
python3 scripts/synthetic_provider.py local N synmob --zone Z --model M [--pool P] [--pos x,y,z] [--dry-run]
```

- The tool copies stock pool `P` (default 2385, Leech) to pool `990000+Z` with model `M`. It then adds mob group `990000+Z` in zone `Z`.
- It restarts the map. `--no-restart` skips the restart; `--dry-run` prints the SQL only.
- The Lua command `!synmob` is installed when the slot is staged. It needs no hand edit of the staged files.
- `--pos` only adds a `!pos` line to the printed GM lines. The mob appears 4 yalms east of the GM.
- `!synmob` inserts one aggressive level 1 mob. `!synmob off` despawns it.
- `!synmob <model>` sets the model before the spawn, so one seeded group serves many models without a map restart.
- `!synmob hold [model]` inserts the mob idle: no enmity, not aggressive, fixed in place. Use it for every idle row.
  The aggressive forms engage at once. The reference draws no body for a model that has played no clip since it was built.
  A model that ships only `idl0` then shows nothing until it goes idle
  ([observations](monster-motionless-body-observations-20261220.json)).
- `!synmob skill <id>` makes every live `!synmob` mob use that mob skill on the GM. A held mob stays in place and gains no enmity.
  Use it for a skill aimed at an enemy: `!mobskill` alone takes the mob's battle target, and a held mob has none.
  Stand within the skill's range, or the server drops the request without a message.
  For a self-target skill, target the mob and use `!mobskill <id>`. Not run live yet.
- The model `M` is the 16-bit model id. Re-run the command with another `M` to change the model.
- `--race R [--face F]` adds one static mob for each player race to the zone's `mobs.yaml` in the map container.
  `!synmob r3,1036,2005,3066,4066,5066,610c` then spawns race 3 with hex slot words head to ranged. One seeding serves every race and gear set.
  A dynamic mob cannot carry gear: the server writes its name over the first look words. Race mobs have ids `0x1000000 + Z * 4096 + 1015 + R`.
  Seen live in Kuluu 2026-12-21 (local slot 0, zone 270): races 1 and 7 draw the armour and sword, also in combat. Clients name the mob `NPC`.
- A lock release restores the database baseline. Not run live yet: the next paired worker checks that the mob chases and dies in both clients.

## Aggressive mob in a city zone (`synaggro-mob-231`, kuluu-next-1xu0)

`mob_spawn_points` has no rows in zones 230 and 231, so `!spawnmob` has nothing to spawn there.
This lock-server-only fixture seeds one group and one spawn point, and the command `!synaggro` inserts a dynamic Goblin Digger beside the player.
Verified live 2026-12-05 (survey-67d9-p16, local slot 0): `hold` spawns the passive mob, `release` makes it attack, `off` despawns it.

Seed on the private database only, before the map restart (the command file loads at map start):

```sql
INSERT INTO mob_groups (groupid,poolid,zoneid,name,respawntime,spawntype,dropid,HP,MP,allegiance)
  SELECT 9231,poolid,231,'Goblin_Digger',0,0,0,0,0,0 FROM mob_pools WHERE name='Goblin_Digger' AND aggro=1 LIMIT 1;
INSERT INTO mob_spawn_points (mobid,spawnslotid,mobname,polutils_name,groupid,minLevel,maxLevel,pos_x,pos_y,pos_z,pos_rot)
  VALUES (17727400,0,'Goblin_Digger','Goblin Digger',9231,1,1,-182.0,1.7,203.9,0);
```

Check `SELECT COUNT(*) FROM mob_groups WHERE groupid=9231` returns 1. If it returns 0, no aggressive pool is named Goblin_Digger: pick another (`mob_pools.aggro=1`). The pool `Goblin_Thug` does not exist in the baseline; Goblin_Digger is pool 7668. Restart the map container after the seed (`docker restart xi-local-map-1` on slot 0, `xi-local-N-map-1` for N above 0).

Recipe: `!zone 231`, `!pos -188 1.7 198 231` twice, `!synaggro` (held, passive), open the shop on Arlenne (17723446), then `!synaggro release`.
Cleanup: `!synaggro off`, then `local N lock release`. The release restores the database baseline and removes both seeded rows.

## PC-vs-PC battle action (`synpvp-battle-action`, kuluu-next-vxne.54)

LSB has no player-versus-player melee outside Ballista and Conflict, and GM `takeDamage` changes HP without a battle action.
`!synpvp <attacker> <victim> [hit|miss] [damage]` fills that gap. It is lock-server-only and runs on a local slot.
It calls `injectActionPacket` on the attacker. LSB pushes one s2c 0x028 (category 1, melee) with the attacker as actor to every player in range of the attacker, the attacker included.
So both paired clients see one action when both are near the attacker. No HP, enmity or PvP flag changes.

Recipe for the Damage Display relation cells (third PC H as attacker, R and K as the paired pair, see `docs/damage-display-third-pc-runsheet-survey-131d-t27-20261206.md`):

1. `local any lock acquire`, then bring H, R and K to one zone and place. The command loads at map start, so it is present after the acquire.
2. Set the party state for the cell (party or non-party) as in the runsheet.
3. Type `!synpvp H K` (H attacks K), `!synpvp H K miss`, `!synpvp R K 12`, or `!synpvp K R` from any GM at permission 4.
   Party->you: attacker is a party member, victim is the observer. Non-party PC->you: attacker is not in the observer's party.
4. Read the popup and the line on both clients under each Damage Display and Effects setting.

Status: seen live on both clients 2026-12-06 (survey-131d-w224, local slot 0, kuluu-next-vxne.54).
The reference tap shows one 0x028 (size 36) with actor id 20 (H). The Kuluu agent shows `action_started` with `actor_id` 20 and a `combat_popups` Damage event.
The damage is the fourth word: `!synpvp A V hit 7`. A number as third word is ignored (damage 5).
Evidence: `docs/damage-display-pc-vs-pc-paired-survey-131d-w224-20261206.json`.

## Forced fishing results (`fishing-stage`)

LSB picks the catch in C++ from DB pools, so Lua cannot force a result. `fishing-stage` runs on a local slot only.
Every write refuses unless the command runs as `local N` (compose project `xi-local*`). `--dry-run` prints the plan and touches nothing.
Each `apply` saves what it changes in the slot `private/` directory. The matching `revert` writes it back and deletes the save.
`scripts/fishing_fixture.py` records the LSB reasons for each target.

```sh
python3 scripts/synthetic_provider.py local N fishing-stage apply prep --char NAME        # offline: free slots, bait 99, 2x99 spare bait, 3 spare rods
python3 scripts/synthetic_provider.py local N fishing-stage apply monster --char NAME     # offline: quest-NM fishing_mob rows, map restart
python3 scripts/synthetic_provider.py local N fishing-stage apply rodbreak                # needs a slot acquired with a labelled shim image
python3 scripts/synthetic_provider.py local N fishing-stage revert rodbreak|monster|prep  # monster restarts the map; monster and prep need NAME offline
```

- `monster` (status 61): every enabled `fishing_mob` row of `--zone` (default 100, West Ronfaure) becomes an NM tagged with quest `--quest` (default `0:254`, unused).
  The command sets that quest's current bit for each `--char`. LSB adds weight 1000 per such row, so about 90 percent or more of casts hook a crab.
  Ranking 0 removes the lose, snap and break rolls, so a won fight ends in 61. The crab then engages: despawn it before the next cast.
  It refuses a logged-in character, a completed quest, or a second apply before revert.
- `rodbreak` (status 59): writes `fish-result.cfg` for `synthetic_fish_result.cpp`. Every won fight then ends in LSB's own rod break.
  It refuses unless the slot manifest names a shim image whose `kuluu.shim.modules` label lists the module. Build a new tag with `build-image`.
- `prep`: removes unequipped items other than the rod and bait from the highest slot down, until `--free` (10) slots stay empty after the spares.
  It fills the equipped bait to 99 and adds `--spare-stacks` (2) stacks of 99 `--bait` (17396) and `--spare-rods` (3) `--rod` (17391).
  Revert removes the spares (and broken rods 485 in their slots), puts each removed item back in its slot and restores the bait count and a broken equipped rod.
- `mob-row` (the default target, legacy): raises one row's rarity and sets `areaid` 1. LSB reads the rarity only for NM rows, so on the stock plain rows it does not raise the monster rate (survey w93: about 20 casts, no 61).

The shipped fixtures `fishing-0x037-result-58-caught` to `fishing-0x037-result-62-*` inject a 0x037 status after a real 0x115 fight start.
They force the client leg only. The server does not release the cast, so a Kuluu release delay is unmeasured there.

fsh7-9 are arrow-phase nudge motions with no result status. A provider cannot force them. Observe them through `fishing_progress` arrow events.

Status: the `mob-row` route was staged by survey-67d9-w25 (commit 0caa30a9) and seen live by survey-131d-w16 and survey-67d9-p21. The `monster`, `rodbreak` and `prep` targets (2026-12-08, survey-8d0c-w97) are unit-tested only; no slot has run them, and the shim image with `synthetic_fish_result.cpp` is not built.

- 2026-12-07 Michaela event 405 option fix (kuluu-next-f6s0.27.19.5): the c2s 0x05B EndPara is 0 for the Yes row and 1 for the No row in both clients. `SETTLE_CONFIRM_OPTION` is now 0. The Esc value is uncaptured and cancels. Paired re-check: trade a same-type trophy and stand, choose Yes (expect the Delta line and inventory -2), then repeat with No (expect "Engraving cancelled", no change).

## Escha and Reisenjima portal fixtures (kuluu-next-f6s0.20.16)

Three server defects blocked the portal trials on the shared server. A local hold fixes them without touching `xi-trial`:

```sh
python3 scripts/synthetic_provider.py local any lock acquire --why overlay --note <bead>
python3 scripts/synthetic_provider.py local N stage-fixture eschan-portal-mask-blob-reisenjima-droplet
```

The overlays mount on every local hold. Only the SQL trigger needs `stage-fixture`.

| Defect | Cause | Fix |
|---|---|---|
| Ru'Aun portal: no text, map log error at `eschan_portals.lua:118` | Image `Escha_RuAun/IDs.lua` lacks `BLINDING_LIGHT_OBSCURES_YOUR_VISION` and `YOU_HAVE_USED` | Overlay fixture `escha-ruaun-ids-text` |
| Reisenjima droplet ??? 17969989 fires nothing | `npcs.yaml` binds script `qm`, and the image has no `Reisenjima/npcs/qm.lua` | Overlay `fixtures/geas-fete-qm-affi-register-9200-9708/Reis_qm.lua`, a copy of the image `qm_ethereal_droplet.lua` |
| `char_unlocks.eschan_portals` saved as ASCII text, read back wrong | C++ `charutils::SaveTeleport` binds a `uint32` to a blob column as text, while `extractFromBlob` reads raw bytes | `BEFORE UPDATE` trigger `eschan_portals_blob` rewrites digit-only text to 4 little-endian bytes. The real fix is a blob bind in `SaveTeleport` (LSB `73e0151`) |

The trigger does not repair rows that are already corrupt. Stage them with `UPDATE char_unlocks SET eschan_portals = UNHEX('<8 hex digits, little-endian>')`.

# Instance content residual run sheet (kuluu-next-f6s0.27.73, kuluu-next-f6s0.27.58)

Author: survey-a0a0-w49, 2026-12-04. Group: `trial-instance-content`. Evidence: [paired observations](instance-content-residual-observations-survey-a0a0-w49-20261204.json).
Earlier work: [w88 Salvage floor 2](trial-instance-paired-observations-survey-5ef9-w88-20261204.json), [Maze item path](maze-monger-paired-observations-20261202.json), [4y3c chunk 3](lock-bundle-4y3c-chunk3-paired-observations-20261203.json).
Label: local lock-server copy (synthetic provider baseline, GM commands). Not shared-server state.

## Scope

1. Salvage: Kuluu printed "The device doesn't respond..." once after the first floor 1 to floor 2 transfer (w88). Try to reproduce on fresh instances.
2. Maze tabula: R01 view-only mode, rune rotation key and the placement error sound, reference side. Kuluu has no picker, so its half is the `/item` refusal.

## Steps

1. Run `python3 scripts/hub_push.py --sync`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.27.73`. It took slot 3.
2. Lease the pair, `reference-port:54370` and `kuluu-key-drive:54371`. Write local credentials with `local 3 creds`.
3. Launch both clients through the gated runners with `--server-ports 57461,57460,57031` (Kuluu adds 57032). Use `--accept-agreement` for the reference.
4. Salvage: `!changejob RDM 75`, `!instance 7300`, `!exec player:getInstance():setLocalVar('stageComplete',1)`, `!pos 420 0 -340 73`, Up then Enter on "Use the device?". Leave with `!zone 230`. Repeat with fresh instances.
5. Maze: `!additem 28704`, `!additem 28672`, `!exec player:learnMazeVoucher(0)`, `!exec for i=0,8 do player:learnMazeRune(i) end`. Open each tabula from Items, then Use.
6. Rotation key: hold a rune, send one candidate key at a time, compare the held tile. Error sound: restart the reference on the audio root with `--silent-audio` and `FFXI_SOUND_LOG=1`, then read `[sound] open` and `play` lines per key.
7. Send `/shutdown` to both clients, release the local server with `local 3 lock release`, release every lease. The slot database is discarded, so no character restore is needed.

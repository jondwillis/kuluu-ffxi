# Outer Ra'Kaznar particle loop cleanup

Bead `kuluu-next-fk50.134`. Use the `effects-particle` fixture on an ephemeral local server. This is a synthetic-provider trial.

## Starting state

Use both baseline clients, pinned game `30261102_0`, and the November reference from the [w550 trial](negative-delay-d1s1-survey-131d-w550-20261209.json). Record the Kuluu executable hash. Lease the accounts and endpoints. Save the character rows before moving them. Enter zone 133 with `!zone 133`, wait for the in-zone readback on both clients, then send `!immortal`. Use the zone-in pose as w550 did. Keep both clients logged in for the whole comparison. No window focus is needed for the state probes.

## Static evidence

`ROM9/0/22.DAT`, SHA-256 `de2548fdcf1148bb17449dbe0a865194df2210b85ceb7ae43670785919356caf`, contains these stages in `/d_me/door/m_up`.

| Routine | Chunk offset | Relevant effect stages |
| --- | ---: | --- |
| `d1s0` | 9728992 | `+88` 0x73 starts `lop1`. |
| `lop1` | 9729296 | `+88` and `+104` 0x02 start `up20` and `up10`. Stage delays are 120 and 240 frames. |
| `d1s1` | 9729440 | `+152` 0x03 calls `d1kl` with delay −195. |
| `d1kl` | 9729136 | `+88` 0x5F stops `lop1`, and `+104` and `+120` 0x1E dampen `up20` and `up10`. |

w550 did run `d1s1` and saw `d1kl` start in the reference. The trial had no active `lop1` particles. The stage payloads identify which observable state to test. They do not establish the live particle tail.

## Paired sequence

1. Start the reference routine-name trace with `scripts/reference_scheduler_names.py --interval 0.05`. Record `lop1`, `d1s1` and `d1kl` events. Sample both particle censuses every 0.25 s or faster before and through the trigger sequence.
2. In one `scripts/pair_drive.py script`, send `!entityvisual d1s0` via the proven w550 `chat` route. Require a positive live or emitting state for each generator on both clients before proceeding. The two positive observations may fall on different samples. Allow at least two seconds between GM lines. Stop after 15 seconds if the fixture cannot reach this state. Retain the receipt and probe results.
3. Send `!entityvisual d1s1`. Align the reads to each client's trigger receipt. Compare whether `up10` and `up20` stop emitting and drain, then whether either emits again over the next 12 seconds. Record the last live sample and first quiet sample for each. Compare emission separately from the residual particle tail. Review a frame only if the state matches and appearance remains open.
4. If the signed delay prevents Kuluu from calling `d1kl`, record that difference on the existing hand-off row. Its owner is `kuluu-next-dwfc.5.8`. For a separate synthetic control, zone out and back without logging out. Repeat `d1s0` and require the active generators again. Send direct `!entityvisual d1kl` to both. Confirm that the reference starts `d1kl` before using this leg to isolate stop and dampen. Keep any Kuluu loop that could not be started out of the cleanup comparison.
5. Shut down the clients, check their exit, restore character rows with `UPDATE` and verify restoration. Release the local server and all owned leases.

## Readback and golden values

Reference uses `scripts/reference_particle_census.py --routines`, filtered to directory `m_up`. The same data is available from its read-only, pin-checked `census` adapter. Kuluu key-drive accepts `{"query":"particle_census","id":"m_up"}`. Keep the successful query status and exact `up10`/`up20` rows. The reference emission counter is `running`, and the Kuluu counter is `emitting`. Both expose `instances` and `live_particles`. Kuluu has no `lop1` routine-list readback in the w550 evidence.

Use `pair_drive.py` compare and golden steps on the deciding generator states. Harness Bead `kuluu-next-fk50.134.1` adds paired particle census paths before the trial. Use the paths its adapter exposes for `up10` and `up20` emission and live state. Treat an absent ID as quiet only after a successful census under the matched fixture. Capture positive activation before saving the eventual quiet golden. Missing data or a dead control connection cannot witness cleanup.

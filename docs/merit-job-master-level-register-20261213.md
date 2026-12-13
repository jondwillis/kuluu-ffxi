# Merit Points, Job Points and Master Levels register

Bead: kuluu-next-f6s0.23. Compiled 2026-12-13 from existing paired observations; no new trial was needed.
Every scenario in the Bead design already has a paired reference and Kuluu observation and a scorecard row.
Rows live in `docs/parity-scorecard/status.json`, `chat.json` and `combat.json`. Status values are the row values.

Reference: pin 4cb22de1, game 30261102_0 (later retrials on game DLL d809ebe3), baseline profile, 1280x720.
Kuluu: baseline menu profile, builds named in each row.
Fixtures: level 99 characters with key items Limit Breaker (606) and Job Breaker (2544), merit and job points set by GM commands.
Master Levels use the synthetic provider (not LSB-produced behaviour).
Frame paths are in each row's `evidence` field. Frames are not tracked in Git.

| Scenario | Status | Reason class | Owner Bead |
| --- | --- | --- | --- |
| Dim Merit Points row at level 99 without unlocks | different | needs-fix | kuluu-next-f6s0.23.1 |
| Status rows Merit Points and Job Points enabled with unlock key items | different | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: Categories and Mode Switch menu, sidebar readouts | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: category list, points panel, descriptions | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: refusal outside the Mog House | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: Raise and Lower menu, spend one point, Lower without refund | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: zero balance cases | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Points: open outdoors near Nomad Moogle | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Merit Mode Switch: EXP and Limit Points rows, change mode | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Job Points: job list, capacity and job point panel | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Job Points: job category rows with n/20 and description | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Job Points: spend a point, outdoor refusal | missing | needs-fix | kuluu-next-f6s0.23.1 |
| Limit point gain line at level 99 (text matches; colour and order differ) | different | needs-fix | kuluu-next-ynvc, kuluu-next-0x8c.3 |
| Capacity point gain line and job point earned line | matched | none | kuluu-next-ptu4 |
| Basic messages 380/381 and 720 outside the menus | different | needs-fix | kuluu-next-yxn4.74, kuluu-next-yxn4.75 |
| Master Levels row dim without the unlock | matched | none | kuluu-next-f6s0.23 |
| Master Levels with 0x061 locked, unlocked, highlighted, party of two (synthetic) | matched | none | kuluu-next-f6s0.64 |
| Master Level Sync message 324 (synthetic) | matched | none | kuluu-next-f6s0.27.2 |
| Master Levels screen with real server data | excluded (no LSB storage) | none | kuluu-next-g7j8.11 |
| Trust Ascension page with unlock | excluded | none | kuluu-next-f6s0.27.2 |

## Limits

- Merit and Job Point pages need the unlock key items. A level 99 character alone leaves them dim in both clients.
- Master Level screens come from the synthetic provider only; the LSB server has no master level storage.
- Capped EXP without Limit Breaker is not reachable on these fixtures.
- The Kuluu rows stay dim, so Kuluu frames for the opened pages do not exist. Child Bead f6s0.23.1 owns them.

## Fixture cleanup

Staging used UPDATE of `char_stats.mlvl`, `char_jobs`, genkai and merit values. The earlier trials recorded the original values
(`artifacts/parity-survey-20261111/fixture-level99-before.json`) and restored by UPDATE. This session ran no trial and started no client.

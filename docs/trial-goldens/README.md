# Trial goldens

Each `<name>.json` holds reference-client state values for one paired scenario.
`python3 scripts/pair_drive.py golden <name> --path P ...` writes it when the reference is attached.
With only Kuluu attached, the same command compares Kuluu against the stored values. Exit 6 means a difference.
`python3 scripts/pair_drive.py golden <name> --from-record SPEC` builds it from a stored observation record, with no reference.
Such a golden also holds `source` (the record and its reference identity) and optionally `keys`.
`recorded_at` is then the date of the record. The check does not send `keys`.
Write a spec as `R=K` when the two clients name the value differently, for example `player.position.z=published_self_pose.pos.z`.
A bare path is read on both sides, so Kuluu reports it missing when it has no such path.

- A golden records state, not frames. Appearance decisions still need a paired capture.
- Name a golden after its scorecard row, and cite the golden in the row's evidence.
- Re-record a golden when the reference pin or game build changes. Check `recorded_at` against the pin date.
- A golden match moves a row only for the paths it holds. It is a Kuluu check, not a new reference observation.

## Goldens that still compare the client status copy

These goldens compared the reference `player.status` (client copy) with Kuluu's server status.
Seven goldens now read `player.status_server` on the reference, matched to Kuluu `player.status` (kuluu-next-kbfc3).
Their evidence is `artifacts/implement-2d89/s56/checks/b87_statusserver/result.txt`, a paired read on stage 57 from 2026-12-28.

Moved, Kuluu-only check pending:

| Scenario state (stored value) | Goldens |
|---|---|
| Resting, 33 | `chat-nov-h-heal-w429`, `combat-nov-heal-status-w429`, `pad-left-thumb-heal-resting` |
| Idle after combat or raise, 0 | `combat-engage-defeat-hare`, `combat-rdm5-after-ws-kill-status`, `ko-raise-zone-stands-f6s0-20-2` |
| Knocked out, 3 | `own-ko-status-b64a` |

`ko-raise-zone-stands-f6s0-20-2`: the after-raise read was 3 first and 0 last, so wait for it before the check.

Still compare the client copy, with the reason:

| Golden | Reason |
|---|---|
| `config-engaged-menu-key-w471`, `engaged-menu-key-commands-w376`, `engaged-menu-key-commands-w72-26`, `lock-key-command-menu-open-d315r`, `shop-at-engage`, `targetnpc-attack-engage-hare` | Engaged, 1: not read (no monster in view). |
| `interaction-mounted-melee-hit-landed-w394`, `interaction-pairs-mounted-mob-engaged-w372`, `mounted-npc-talk-refusal-yxn4-5` | Mounted, stored 5: the paired read gave 85, and the stored value is not 85. Re-record the value first. |
| `interaction-pairs-fishing-menu-blocked-w372`, `interaction-pairs-fishing-menu-wait-w372` | Fishing, 56 and 57: not in the 0, 33, 85, 3 set and not read. |
| `npc-talk-out-of-range-yxn4-5` | Refused talk, no event, 0: not an idle-after-combat or raise scenario. Decide its scenario first. |
| `npc-event-ae-sub8-z290-ev100-end-w452`, `port-jeuno-abyssea-zone-in-324-yxn4-59`, `shamis-coffer-451-late-tag-ack-yxn4-58`, `startevent-bastok306-position-after-end`, `zone-master-cutscene-end-x9qz` | After an event ends, 0: the event group was not read. |
| `w370-ko-during-event-ref` | During an event, after a knockout, 0: the client copy can read 0 during an event while the server status differs. Not read. |

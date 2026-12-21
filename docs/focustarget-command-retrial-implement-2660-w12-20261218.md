# /focustarget command semantics and `<ft>` resolution re-trial

Bead: kuluu-next-zdd.112.
Scorecard (targeting): "/focustarget outside and inside a party: lines and command errors",
"/check <ft> with focus on resolves the focus target and opens the check window",
"Bare /focustarget with no target while focus is on prints a command error and keeps focus",
"/focustarget <name> while focus is on disables focus".

## Identity

- Reference: recorded frames in artifacts/survey-d4e1/w2/ref (pin 4cb22de, game 30261102_0,
  baseline) and docs/focustarget-search-paired-observations-20261201.json row_a_focustarget.
  No reference launch was needed for this re-trial.
- Kuluu: branch implement-2660-w12 commit de81687ce, target/debug/kuluu sha256
  cb278bce4bbc3cdeb617a6b7c8eb8f35bda079edbed4ff3822b08b720c365f85.
  Launched through scripts/run-client.py with --menu-profile baseline --chat-keep-visible,
  minimal-ui, 15 FPS, shared xi-trial server.
- Characters: Shadenative (char 8, actor) and Surveysixn (char 21, partner), both Kuluu clients,
  in one party in Southern San d'Oria (zone 230). Staged with `!pos 16 2.1 14 230` and
  `!pos 16 2.1 16.5 230`; party formed with `/pcmd add` and `/join`.
- Restore: positions restored by UPDATE to char 8 zone 107 (-450, 38.75, -149) rot 95 prevzone 235
  and char 21 zone 100 (46, 1.041, -47.5) rot 64 prevzone 249. Party and sessions cleared.
- Frames: build/implement-2660-w12/live/ (a01-enable, a02-check-ft, a03-bare-on,
  a04-focus-off, a05-off-check-ft, a06-refuse-npc, a07-refuse-solo; `_kuluu.png`).

## Observed lines

| Step | Input (focus state, target) | Kuluu result | Recorded reference |
| --- | --- | --- | --- |
| a01 | `/focustarget Surveysixn` (off, none) | `Focus targeting is enabled. (Surveysixn)`; label `<Surveysixn>` | c01/c02 |
| a02 | `/check <ft>` (on, none) | check window opens; `Surveysixn's title: New Adventurer` | c02-check-ft |
| a03 | bare `/focustarget` (on, none) | `>> /focustarget`, `...A command error occurred.`; label stays | c04-bare-focus |
| a04 | `/focustarget Surveysixn` (on, none) | `Focus targeting is disabled.`; label gone | c05-focus-again |
| a05 | `/check <ft>` (off, none) | `>> /check <ft>`, `...A command error occurred.`; no window | d01-off-check-ft |
| a06 | `/focustarget Maleme` (off, NPC target) | `Focus targeting can only be applied to other party members.` | solo refusal |
| a07 | `/focustarget Surveysixn` (off, after party leave) | `Focus targeting can only be applied to other party members.` | solo refusal |

The label position differs in this build (kuluu-next-f6s0.59 owns placement). Chat lines and
the check window match the recorded reference frames.

## Golden

No pair_drive golden was recorded: golden recording needs the reference attached, and the
recorded observation covers this scenario.

## Kuluu rule

- `resolve_target_token` maps `<ft>` and `<focust>` to `SlashFacts::focus_target`; with focus off
  it returns an error, so every command reports the command error.
- `/focustarget` with focus on: named argument clears focus; bare with a current target clears it;
  bare with no target is a command error and keeps focus. With focus off the existing enable and
  refusal rules apply.

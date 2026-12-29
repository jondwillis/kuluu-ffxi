# Lobby progress bar

Static reading of the game build 2026-11-02. No client run.

## Fill value during a lobby wait

Question: is the bar's fill a fixed value for each state, or does it move with time or bytes?

Rules:

- One routine drives every lobby wait. It shows the background and the bar, then waits for one network state after another.
- Fill = (weights of the stages already finished + the current stage's progress value) / total weight of the operation.
- The wait loop adds no time or byte term. Each frame it copies the network object's progress value and its status line.
  A stage starts with that value at 0, so the fill steps from stage to stage unless the network code raises it.
- After the last stage the fill is set to 100%, held for 10 frames, and the bar closes.
- Stage weights by state number: 1 = 21, 2 = 4, 3 = 22, 4 = 10, 5 = 2, 19 = 4, 20 = 10, 22 = 10, 23 = 2.
- Stages by operation type. A caller's flag adds one more state 19 stage after state 1, and 4 to the total.

| Type | Stages after state 1 | Total without flag |
|---|---|---|
| 0 | none | 21 |
| 1 | 3 | 43 |
| 2 | 5, 19, 2 | 31 |
| 3 | 20 (on one host condition), 4, 19, 2 | 39 or 49 |
| 4 | 20 | 31 |
| 5 | 22, 19, 2 | 39 |
| 6 | 23, 19, 2, 3 | 53 |

- Example: a type 1 wait shows 0%, then 49% after state 1, then 100%.

Inputs: operation type, the flag, the network state and its progress value.

Read from:

- Wait routine 0x1023CB60, stage wait 0x1023D170, weights 0x100DBAC0 (tables 0x100DBB0C and 0x100DBB24), stage start 0x100DB170.
- Callers 0x1023AD30 (types 4, 3), 0x1023C840 (2), 0x10241200 (1), 0x10244C00 (5), 0x10246240 (6), 0x1023FC20, 0x10246920, 0x10246C80 (0).
- Menu names `menu    ptcbgwin` 0x1038941C and `menu    netbar` 0x10389408.

Unknowns:

- Which operation type is the character-name check and which is the character-list fetch.
- Whether the network handlers raise the progress value inside a stage. Stage start writes 0, except 15 for state 6.
- The recorded name-check fill of about 85% fits type 3 after states 1, 20 and 4 (41 of 49, 84%). This mapping is inferred.
- How the bar's menu turns the fraction into pixels.

## Observed on the pinned reference (2026-12-28)

`docs/lobby-progress-bar-register-observation-20261228.json`, artifacts `artifacts/implement-5f9d-w27/lobbybar/`.
A reply-holding view proxy (4 s per reply) and a created character on a fresh local slot gave these type 3 values:

- The bar track is 256 px wide from x 511.5 to 767.5; the fill quad width is 256 times the fraction.
- The name check is type 4: 24 of 31 (198.19 px) under text 23, as in the 2026-12-26 record.
- On this run state 20 was absent (total 39). Under text 22, "Registering character data onto the lobby server.", the fill was 24 of 39 (157.54 px), held for the whole 0x21 wait.
- After the 0x21 reply the fill stepped through 33, 34 and 35 of 39 within about 0.2 s while 0x1F went out.
- Under text 8, "Acquiring character list.", the fill was 36 of 39 (236.31 px), held for the whole 0x20 wait.
- After the 0x20 reply the fill was 100% for about 10 frames at 30 FPS, then the box closed for the "Player data registered." notice.
- The type 3 state 20 condition saw 0x104cb5e0 = 2, +0x136ac = 0, +0x13690 = 298582024 and its socket field 4, so state 20 was skipped. The 49-step branch was not observed live.

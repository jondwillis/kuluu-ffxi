# Review rules

Automated and human reviewers read this file before they review a change on `kuluu-main`.
`AGENTS.md` is the authority. This file lists what a review checks, so that a review finds project defects and not only generic ones.

## Scope

- Review one unit of work: one worker merge, or the commits with one `Bead:` trailer.
- Report only defects and rule breaks. Do not report style that `rustfmt`, Clippy, or `scripts/check-source-shape.py` already checks.
- Give each finding a file, a line, the rule or behavior it breaks, and a concrete fix.
- Mark a finding as uncertain when you cannot prove it from the diff and the code around it.
- Report three findings at most for each unit, the most severe first. Report none when nothing is wrong.

## Always review in depth

Treat these paths as high risk. Read the code around the diff, not only the diff.

- The LSB wire boundary: `ffxi-proto/`, `kuluu-session/src/session/`, `kuluu-session/src/state.rs`, `kuluu-session/src/map_client.rs`, `kuluu-session/src/wire_translate.rs`.
- The event VM and dialog transport: `ffxi-event/`, `kuluu-session/src/event_dialog.rs`.
- `unsafe` code, `build.rs` files, and `lsb-scrape/`.
- The push scan and the build tools: `scripts/hub_push.py`, `scripts/cargo.py`, `scripts/cargo_provenance.py`, `scripts/build_storage.py`, `.githooks/`, `.github/`.
- Reference adapters, and any code that reads `reference/` or the original client binary.

## Project rules to check

1. **Fidelity.** A change that claims reference parity cites the recorded observation or Bead evidence. Passing tests do not prove parity. A parity row is matched only after a paired trial.
2. **Source rules.** No code is transcribed from recomp output, disassembly, or decompiled code. Guest addresses and binary layouts stay inside reference adapters.
3. **No game content in Git.** No game assets, generated game code, raw binary dumps, credentials, or retail text typed into source.
4. **Plugins.** Client behavior goes through a Bevy `Plugin` with one owner. A feature with no reference counterpart is an optional plugin outside the baseline profile. See `.agents/skills/client-plugins/SKILL.md`.
5. **Both targets build.** Shared code in `kuluu-render` must not use a module that is native-only. Gate it with `#[cfg(not(target_arch = "wasm32"))]`.
6. **Comments.** Comments follow `docs/comment-policy.md`. A citation names a symbol, not a line number.
7. **Constants.** A value with a meaning has a named constant. A value that comes from upstream data is scraped at build time, not typed by hand.
8. **Contracts.** `SceneSnapshot`, `AgentCommand`, and `AgentEvent` change only by addition.

## Rust, Bevy, and Tokio defects to look for

- A blocking call or a held `std::sync::Mutex` guard across an `.await`.
- An unbounded channel, or a channel send whose error is ignored where the receiver can stop.
- A panic, an index, or an `unwrap` on data that comes from the network or a DAT file.
- Integer overflow or truncation in wire and DAT decoding.
- A Bevy system that reads state before the system that writes it in the same frame, with no ordering.
- A `Query` conflict, or a resource that a system needs but no plugin inserts.
- An entity that is spawned without the cleanup that removes it.
- Floating-point equality on positions or times.

## Findings

- When the review has a Beads connection, file each finding as a Bead with the `review` label and a `discovered-from` link to the reviewed Bead.
- When it has no Beads connection, fix the finding on a branch, run the checks for that crate, and merge the fix into `kuluu-main`.
- A proposal for an improvement names a metric, its current value, and the expected value. Without a metric, do not make the proposal.

## Ledger

- The ledger is `ledger.jsonl` on the `review-ledger` branch. That branch holds only the ledger.
- `python3 scripts/review_triage.py` reads the ledger, starts after its newest `head`, and applies the budget. It leaves out units that already have a `quick` or `deep` row.
- The day budget is a Pacific calendar day. Each scheduled run gets an equal share of what is left of the day, so that every run reviews some units.
- `python3 scripts/review_ledger.py append` adds rows from standard input and pushes them. It never force-pushes.
- Add one row for each reviewed unit. Each row has `time` and `cost_usd`. A unit row has no `head`.
- Add one row with the new `head` only when the triage deferred no unit. Otherwise the deferred units fall out of the next range.

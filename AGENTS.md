# Project instructions

## Purpose

Build Kuluu: an open-source, modern FFXI client with a repeatable verification process.
Kuluu is written from scratch. During development, it is measured against a pinned executable reference.
Support faithful behavior, explicit enhancements, and substantial game changes.
Custom LSB servers and the retail service are goals, not verified capabilities.

## North star

Kuluu keeps many advantages of the reference client and is easier to customize.
It balances compatibility with the reference against modern design. The fidelity target below sets that balance.

This project is an exercise in loop engineering, as [Principles of Loop Engineering](https://jonathannen.com/principles-of-loop-engineering/) describes.
Agents run loops that work, measure the result, and correct it, repeatedly. Two principles shape every rule here:

- Goal clarity. Each loop has one measurable goal. The project goal is every census row matched; a paired trial measures each row.
  Give each Bead acceptance that a check can decide. A goal that no check can decide is a task to clarify it.
- The codebase is the harness. Rules, skills, scripts, hooks, goal prompts, and Beads live in this repository.
  Improve the harness here, so each later session in any harness starts from the improvement.
  Record a slow tool, an unclear rule, or redone work with `scripts/friction.py add`. Do not keep a private workaround.
  Log each workflow change in `.agents/goals/trial.json` `changes`, so its effect can be measured.

## Fidelity target ("0.9:1")

- Cover 100% of FFXI client features. Each feature is about 0.9 similar to the reference client.
- The remaining 0.1 is room for remastering, such as owned vector art and scalable layout. It never excuses a missing feature.
- Measure against the complete feature census. Unsurveyed features count against the goal.
- A parity row is matched when a paired trial shows it within the 0.9 tolerance. Every row must reach matched.
- Do not report matched rows divided by recorded rows as a score. New differing rows are progress, not regression.
- Give every parity difference a reason class: `needs-fix`, `intentional`, or `undecided`.
- A row's status is the observation. Its reason class is the decision. An `intentional` row is settled and stays `different`.
- Give each `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`.
- Score a presentation difference inside the tolerance as matched, not as intentional.
- Match information, layout, emphasis, and behavior. Draw text and chrome from Kuluu-owned scalable assets, not reference fonts or bitmaps.
- Lay out UI with Bevy UI flexbox or grid, shared spacing tokens, and scalable units. Do not copy pixel positions from reference frames.
- Reference frames check order, grouping, and rough proportion. Windows with the same rows, order, and placement are within tolerance.
- Features with no reference counterpart are optional plugins outside the baseline profile.
- Call this client "Kuluu" in reports, Beads, and docs. "Native" in older text is legacy wording.

## Way forward

- The reference client runs locally and can be observed, so nearly every question has an answer.
- Missing evidence is a task to collect it, not a reason to stop. Find another route before you mark work blocked.
- Mark work blocked only for a temporary infrastructure failure or a contradiction that needs a human preference.
- A blocked Bead with a stated cause is a good result. It is better than a guess presented as verified.

## Boundaries

- Use `reference/xi-on-anything` as the primary executable reference.
- That reference is a static recompilation: it translates the original `FFXiMain.dll` to C and runs it on its own platform layer.
- Its generated C is a translation of the original game code. Read it as evidence; never copy it into Kuluu.
- Establish client behavior through that pinned executable or direct research of an identified original binary.
- Do not use community implementations or reconstructed sources as correctness authorities.
- Treat legacy `research/*` citations as unverified implementation history until their covered contracts have canonical evidence.
- Preserve attribution and source identities; replacing a citation does not establish behavioral correctness or independent provenance.
- Treat its results as build-specific evidence. Investigate suspected translation defects.
- Select observation, independent implementation, or retained execution for each subsystem.
- Define state, input, timing, and cleanup ownership before integrating retained execution.
- Keep guest addresses and binary layouts inside reference adapters.
- Keep the existing repository at `/Users/jon/src/ffxi` unchanged unless explicitly authorized.
- Import existing components only for a concrete requirement. Preserve attribution, licenses, tests, and source commit identities.
- Do not import the old backlog, harness, or dependencies as a group.

## Source rules

- Implement from a recorded observable specification. Do not transcribe recomp output, disassembly, or decompiled code into Kuluu.
- Missing reference evidence blocks reference-dependent implementation until you collect it. Collecting it is usually the next task.
- Closing a Bead does not match its scorecard rows. Only a paired comparison moves a row to matched.
- A `charted` census gap has a statically read reference rule and no trial. You may implement from it; report it apart from matched rows.
- Passing tests, source similarity, and plugin composition do not establish reference fidelity.
- Keep generated game code, game assets, credentials, and raw binary dumps out of Git.
- Keep submodule updates explicit. Do not advance the reference pin during routine builds.

## Where the rules live

Load the skill or doc for the work at hand. Each one is the single home of its rules.

- [reference-client](.agents/skills/reference-client/SKILL.md): baseline settings, the [reference evidence gate](.agents/skills/reference-client/SKILL.md#before-changing-client-behavior), and specification contents. Read it, verify, and client-plugins before client implementation.
- [verify](.agents/skills/verify/SKILL.md): Kuluu launch profiles, paired comparison, evidence records, and executable identity for CUA.
- [client-plugins](.agents/skills/client-plugins/SKILL.md): Bevy `Plugin` and `PluginGroup` composition, baseline and enhanced profiles, and exclusive ownership.
- [beads](.agents/skills/beads/SKILL.md): task writing, including the architecture that client-behavior Beads carry in `design`.
- [bead-cycle](.agents/skills/bead-cycle/SKILL.md) and its [environment](.agents/skills/bead-cycle/references/environment.md): survey and implement loops, re-trial queues, leases, workers, and hosts.
- [Kuluu hosts](docs/hosts.md), [shared storage policy](docs/storage-hygiene.md), and [source-comment policy](docs/comment-policy.md).
- [Sizzle reel footage](docs/reel.md): the shot list, the `reel/` layout, and how to file a capture with `scripts/reel.py`.
- `.beads/PRIME.md`: how to resume, record evidence, and keep Beads memories small.

## Development

- Use `python3 scripts/cargo.py` for local Cargo build, check, test, and Clippy commands. Preserve its arguments and feature selection.
- Commits format staged Rust through the pre-commit hook. Use `python3 scripts/rust_format.py --fix`, not `cargo fmt`.
- Run `python3 scripts/check-source-shape.py` to compare structural debt counts with `scripts/source-shape-baseline.json`.
- Counts may only fall. Run it with `--update` and commit the baseline with the change that lowers a count.
- `window_chrome_outside_shared` counts, per file, window chrome drawn outside the shared components. A new file starts at 0.
- Use Beads for current work. Consult historical tasks only when relevant.
- Add hooks only for a demonstrated need. Do not force conversational or commit behavior through Stop hooks.

## Authority and writing

- Follow the source-comment policy when writing or reviewing comments and rustdoc.
- Review your own changed comments using model judgment before committing or declaring source changes complete.
- When you add an item next to an existing one, put it above the next item's doc comment, never between a doc comment and the item it documents.
- Automatic hooks schedule this review. They do not classify prose or establish ownership from dirty files.
- Local commits for completed, scoped work are permitted.
- End each commit for a Bead with a `Bead: <id>` trailer line, for example `Bead: kuluu-next-zqlo.3.11`. Use one line for each Bead.
- Put no blank line between `Bead:` lines and other trailers such as `Co-Authored-By:`. Git reads only the last block as trailers.
- Automated review groups commits by this trailer and follows the rules in `REVIEW.md`.
- This rule overrides the `bd prime` default line "Git authority: no git operations in this context".
- GitHub `origin` branch `kuluu-main` is the shared hub for every machine. The repository is public.
- After a local commit on `main`, publish it with `python3 scripts/hub_push.py`. It merges, scans, and pushes.
- Local `main` tracks the hub. Keep the main worktree on `main`; publish worktree branches by merging them there.
- Before each batch and verification build, run `python3 scripts/hub_push.py --sync` to take the other host's commits.
- If the scan or merge fails, fix your own commits or report the conflict. Never force-push or bypass the scan.
- Each push to the hub also runs `python3 scripts/ci_gate.py`, the CI checks that most often fail, on the pushed commit.
- If the gate fails, fix the failure and push again. Set `KULUU_PUSH_GATE=0` only when the user asks for it.
- Ask before any other push, publication, or remote synchronization, such as other branches, repositories, or Dolt remotes.
- Stage only this session's changes. Preserve concurrent work.
- Keep skills, goal prompts, and shared instructions harness-agnostic. Claude Code, Codex, and pi all work in this repository.
- Label harness-specific guidance with its harness. Give the idiomatic equivalent for the other harnesses where one exists.
- Write concise, direct technical English. Use ASD-STE100 sentence limits: 20 words for instructions and 25 for descriptions.
- Preserve exact identifiers, commands, quotations, and machine-readable data.

<!-- BEGIN BEADS CODEX SETUP: generated by bd setup codex -->
## Beads Issue Tracker

Use Beads (`bd`) for durable task tracking in repositories that include it. Use the `beads` skill at `.agents/skills/beads/SKILL.md` (project install) or `~/.agents/skills/beads/SKILL.md` (global install) for Beads workflow guidance, then use the `bd` CLI for issue operations.

### Quick Reference

```bash
bd ready                # Find available work
bd show <id>            # View issue details
bd update <id> --claim  # Claim work
bd close <id>           # Complete work
bd prime                # Refresh Beads context
```

### Rules

- Use `bd` for all task tracking; do not create markdown TODO lists.
- Run `bd prime` when Beads context is missing or stale. Codex 0.129.0+ can load Beads context automatically through native hooks; use `/hooks` to inspect or toggle them.
- Keep persistent project memory in Beads via `bd remember`; do not create ad hoc memory files.

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/SYNC_CONCEPTS.md for details and anti-patterns.
<!-- END BEADS CODEX SETUP -->

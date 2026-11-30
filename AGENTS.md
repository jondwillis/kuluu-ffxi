# Project instructions

## Purpose

Build a modern FFXI client with a pinned executable reference.
Support faithful behavior, explicit enhancements, and substantial game changes.
Custom LSB servers and the retail service are goals, not verified capabilities.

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

## Reference behavior gates

- Apply these gates even when a Bead omits them or says to compare only after implementation.
- Before client implementation, read the reference-client, verify, and client-plugins skills.
- The reference recomp host adds non-original graphics, fonts, and Config > Advanced options; its defaults are not a retail baseline.
- Use the launcher's baseline profile and verify effective settings before collecting reference evidence.
- Record enhancement, font, texture-pack, addon, and overlay provenance; revalidate observations captured with unknown or modified settings.
- Follow [the reference evidence gate](.agents/skills/reference-client/SKILL.md#before-changing-client-behavior) before changing affected behavior or extracting its plugin owner.
- Reuse applicable executable observations only after checking their identities, settings, scenarios, and coverage.
- Record the observed baseline, unresolved questions, and intended enhancements before editing affected implementation.
- Missing reference evidence blocks that implementation until you collect it. Collecting it is usually the next task.
- Preserve account ownership and permissions while obtaining evidence. A blocked login does not waive these gates.
- Implement from the recorded observable specification. Research and implementation can happen in the same session.
- Write Kuluu code from that specification, not by transcribing recomp output, disassembly, or decompiled code.
- Wire formats and file formats, such as packets and DATs, are interoperability contracts. Kuluu may encode them directly.
- Prefer deriving such layouts from data at build or run time when practical. Record their provenance either way.
- Close an implementation Bead on its tests and a Kuluu check against the recorded reference observation.
- Closing the Bead does not match its scorecard rows. Only a paired comparison moves a row to matched.
- Compare a new Kuluu capture with the stored reference evidence while the reference pin, game, settings, and scenario still apply.
- Run a live reference trial when stored evidence does not cover the scenario, and for timing, motion, audio, and packet order.
- Re-trial the rows of closed Beads in batches per family. `python3 scripts/parity_scorecard.py --check-beads` prints that queue.
- Keep unverified comparisons open on the scorecard. Passing tests, source similarity, and plugin composition do not establish reference fidelity.
- For host-only capabilities, document the absent reference counterpart and verify their contracts and unaffected baseline behavior.
- Harness, documentation, and build-only changes use their direct checks when they change no observable game behavior.

## Development

- Use `python3 scripts/cargo.py` for local Cargo build, check, test, and Clippy commands.
- The wrapper performs nonblocking cache maintenance before and after Cargo. Preserve its Cargo arguments and feature selection.
- Run `python3 scripts/target_hygiene.py` to inspect shared build storage. Add `--apply` for a manual cleanup pass.
- Run `python3 scripts/check-source-shape.py` to compare structural debt counts with `scripts/source-shape-baseline.json`.
- Counts may only fall. Run it with `--update` and commit the baseline with the change that lowers a count.
- Follow [the shared storage policy](docs/target-hygiene.md). Idle intermediate artifacts can be evicted; preserve final executables and runtime libraries.
- When storage is constrained, consider verified Sidecar offload and retirement of unused worktrees under that policy.
- Keep justified auxiliary targets discoverable below `target*` directories. Do not create isolated targets for routine builds.
- Avoid `cargo clean`, age-based dependency deletion, and separate target directories unless a concrete requirement justifies them.
- Use Beads for current work. Consult historical tasks only when relevant.
- Two hosts share Beads, leases, and the trial server on the Mac mini. [Kuluu hosts](docs/hosts.md) describes them.
- Lease shared trial accounts, ports, the server clock, and build directories with `scripts/lease.py`. The bead-cycle skill describes the rules.
- Record intended behavior and acceptance checks before implementation.
- Record the host, game hash, reference commit, local changes, settings, and scenario with evidence.
- Review source reuse separately from behavioral observation.
- Keep generated game code, game assets, credentials, and raw binary dumps out of Git.
- Keep submodule updates explicit. Do not advance the pin during routine builds.
- Keep reference changes small and suitable for upstream review.

## Client feature architecture

- Implement client features through Bevy `Plugin`s. Compose related features and selectable client profiles through `PluginGroup`s.
- Read [the client-plugins skill](.agents/skills/client-plugins/SKILL.md) when adding, composing, or replacing client behavior.
- Keep a reference baseline profile, scoped to observed behavior from the pinned executable reference.
- Make enhancements, quality-of-life features, and comprehensive behavior replacements explicit plugin selections.
- Expose semantic contracts and ordered system sets. Keep reference execution behind adapters.
- Give each exclusive behavior one active owner. Disable the previous owner before activating its replacement.
- Keep baseline and enhanced compositions independently verifiable. Preserve unrelated features during progressive replacement.

## Architecture in Beads

- Include architectural direction in `design` for client behavior tasks, including bugs and audit findings.
- Name the current owner, target plugin boundary, semantic contracts, system ordering, lifecycle cleanup, and profile selection where relevant.
- Identify existing plugin reuse or explain why no boundary change is needed.
- When behavior remains in central bootstrap or shared dispatch code, create scoped plugin extraction subtasks with concrete acceptance checks.
- Link those subtasks from the affected findings. Preserve current corrective work and record any deferred architectural acceptance separately.
- Require composition checks for exclusive ownership, optional feature omission, and preserved unrelated behavior.
- Use [the Beads skill](.agents/skills/beads/SKILL.md) for the task-writing workflow.

## Verification

- Default Kuluu UI/interaction verification to isolated Minimum graphics at 30 FPS with `scripts/run-client.py`.
- Use `--graphics-profile saved` with explicitly matched settings for 3D, timing, and before/after comparisons.
- Run checks relevant to the changed behavior.
- Inspect rendered output for visible changes. Compare timing and packets when relevant.
- Distinguish tested behavior, intended differences, and unresolved failures.
- Scope evidence to source versions and affected dependencies.
- Keep incomplete acceptance criteria open. Report blocked verification once with its cause.
- Add hooks only for a demonstrated need. Do not force conversational or commit behavior through Stop hooks.
- Reuse existing executables, app bundles, and application identities during verification, including CUA.
- Do not rename binaries or create binary copies solely to make CUA discover or target an application.
- Build or copy binaries only for a concrete source, build, packaging, or verification requirement. Record the reason in Beads.
- Preserve executable names and application identities unless the requested change requires different ones.
- Resolve CUA discovery failures through existing application identifiers, process ownership, and window inspection before changing artifacts.

## Authority and writing

- Follow [the source-comment policy](docs/comment-policy.md) when writing or reviewing comments and rustdoc.
- Review your own changed comments using model judgment before committing or declaring source changes complete.
- Automatic hooks schedule this review. They do not classify prose or establish ownership from dirty files.
- Local commits for completed, scoped work are permitted.
- This rule overrides the `bd prime` default line "Git authority: no git operations in this context".
- GitHub `origin` branch `kuluu-main` is the shared hub for every machine. The repository is public.
- After a local commit on `main`, publish it with `python3 scripts/hub_push.py`. It merges, scans, and pushes.
- Local `main` tracks the hub. Keep the main worktree on `main`; publish worktree branches by merging them there.
- Before each batch and verification build, run `python3 scripts/hub_push.py --sync` to take the other host's commits.
- If the scan or merge fails, fix your own commits or report the conflict. Never force-push or bypass the scan.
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

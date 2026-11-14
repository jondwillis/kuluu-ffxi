# Project instructions

## Purpose

Build a modern FFXI client with a pinned executable reference.
Support faithful behavior, explicit enhancements, and substantial game changes.
Custom LSB servers and the retail service are goals, not verified capabilities.

## Boundaries

- Use `reference/xi-on-anything` as the primary executable reference.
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
- The reference port includes non-original graphics, fonts, and Config > Advanced options; its defaults are not a retail baseline.
- Use the launcher's baseline profile and verify effective settings before collecting reference evidence.
- Record enhancement, font, texture-pack, addon, and overlay provenance; revalidate observations captured with unknown or modified settings.
- Follow [the reference evidence gate](.agents/skills/reference-client/SKILL.md#before-changing-client-behavior) before changing affected behavior or extracting its plugin owner.
- Reuse applicable executable observations only after checking their identities, settings, scenarios, and coverage.
- Record the observed baseline, unresolved questions, and intended enhancements before editing affected implementation.
- Missing reference evidence blocks that implementation; continue independent investigation or unrelated work.
- Preserve account ownership and permissions while obtaining evidence. A blocked login does not waive these gates.
- Implement independent behavior from the observable specification in a later session, separate from binary research.
- Verify matched scenarios in both clients before closing affected behavior acceptance.
- Keep unverified comparisons open. Passing tests, source similarity, and plugin composition do not establish reference fidelity.
- For host-only capabilities, document the absent reference counterpart and verify their contracts and unaffected baseline behavior.
- Harness, documentation, and build-only changes use their direct checks when they change no observable game behavior.

## Development

- Use `python3 scripts/cargo.py` for local Cargo build, check, test, and Clippy commands.
- The wrapper performs nonblocking cache maintenance before and after Cargo. Preserve its Cargo arguments and feature selection.
- Run `python3 scripts/target_hygiene.py` to inspect shared build storage. Add `--apply` for a manual cleanup pass.
- Run `python3 scripts/check-source-shape.py` to compare structural debt counts with `scripts/source-shape-baseline.json`.
- Counts may only fall. Run it with `--update` and commit the baseline with the change that lowers a count.
- Follow [the shared storage policy](docs/target-hygiene.md). Idle intermediate artifacts can be evicted; preserve final executables and runtime libraries.
- Keep justified auxiliary targets discoverable below `target*` directories. Do not create isolated targets for routine builds.
- Avoid `cargo clean`, age-based dependency deletion, and separate target directories unless a concrete requirement justifies them.
- Use Beads for current work. Consult historical tasks only when relevant.
- Record intended behavior and acceptance checks before implementation.
- Record the game hash, reference commit, local changes, settings, and scenario with evidence.
- Keep independent implementation separate from binary research. Implement from observable specifications in a later session.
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
- Ask before pushing, publishing, or synchronizing remotely.
- Stage only this session's changes. Preserve concurrent work.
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

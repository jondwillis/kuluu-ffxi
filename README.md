# Kuluu

A modern FFXI client based on the existing Kuluu application.
The pinned `xi-on-anything` reference supports observation and comparison.
Application behavior still requires verification against that reference.

> [!IMPORTANT]
> Kuluu is a new client, written from scratch, mostly by AI agents.
> It is not Square Enix's code. It contains no translated game code.
> During development, it depends on [XI on Anything](https://github.com/ff-on-anything/xi-on-anything), which takes the opposite approach.
> XI on Anything runs Square Enix's own client: the exact code from your install, translated to run on new hardware.
> Kuluu uses that faithful client as its measuring stick.
> It is a convenient reference, because it runs the original client on many platforms.
> Agents observe it, record what it does, and rebuild each feature in Kuluu.
> Each feature is then compared side by side against the reference.
> The target is about 0.9 similarity for every client feature.
> The remainder is room for a remaster, such as scalable UI and owned art.
>
> The result is an open-source client with a repeatable verification process.
> It keeps many advantages of XI on Anything, but it can be easier to customize.
> It balances compatibility with the original client against modern design.

## Loop engineering

This project is an exercise in ADLC and loop engineering.
See [Principles of Loop Engineering](https://jonathannen.com/principles-of-loop-engineering/).
Two principles from it guide the project:

- **Goal clarity.** Agents work in loops, and each loop has one measurable goal. The project goal is that every row of the feature census matches the reference.
  A survey loop compares Kuluu with the reference and records differences.
  An implement loop fixes the differences and hands each fix back for a paired re-trial.
- **The codebase is the harness.** Skills, hooks, scripts, goal prompts, and [Beads](https://github.com/gastownhall/beads) tasks live in this repository.
  Claude Code, Codex, and pi follow the same rules. A harness improvement helps every later session.

The [north star in `AGENTS.md`](AGENTS.md#north-star) states the goal and principles that the skills in `.agents/skills/` apply.

## Native client

```sh
cargo build --locked
python3 scripts/run-client.py
```

Development builds optimize application code at level 1 and dependencies at level 3.
The local launcher uses the reference retail install (`--game` overrides it), the trial server ports and starts muted. Pass `--sound` to enable audio.
Use `--credentials /absolute/private/file.json` to prefill credentials without putting passwords in process arguments.
The file must contain `user` and `password` fields and have mode `0600`.
The launcher requires the trusted certificate at `artifacts/network/login.cert`.

A direct `cargo run --locked` opens the existing application launcher with its saved server settings.
The application retains its Feathers UI, renderer, asset readers, and session implementation.
This import does not establish gameplay or retail-service compatibility.

See [baseline provenance and scope](docs/baseline-import.md).
The [minimal networking verification](docs/network-import.md) records the superseded prototype's successful login and character selection.

## Reference

Submodule: `reference/xi-on-anything`

Upstream: https://github.com/rubymatrix/xi-on-anything

Initial revision: `4dfbba806872dbc1c87c5064cef7af30fef5f014`

The Git submodule entry is the authoritative pin.
The submodule currently uses upstream directly; no hosted fork has been created.

Initialize the recorded revision:

```sh
git submodule update --init reference/xi-on-anything
```

Inspect the reference state:

```sh
git submodule status
git -C reference/xi-on-anything status --short
```

Follow the pinned upstream platform guide for game preparation and builds.
Use a local game install. Generated game code and assets must remain untracked.
Reference setup instructions do not establish runtime or service compatibility.

## Local reference session

Use the [reference-client skill](.agents/skills/reference-client/SKILL.md) for the local server and control workflow.
The project configures the `xi_reference` stdio MCP server from the pinned reference.
Its tools provide state, frame capture, input, and launch control.
Character selection supports an exact launch name through observed menus and bounded key commands.

```sh
python3 scripts/run-reference.py --accept-agreement
# Automatically enter an exact character on the selected account:
python3 scripts/run-reference.py --character Example --skip-agreement
```

This local launcher uses private credentials, windowed output, muted audio, and the loopback control port.
Use `--sound` to restore audio. Use `--no-accept-agreement` to keep the agreement interactive.
`FFXI_CHARACTER`, `FFXI_CREDENTIALS_FILE`, and `FFXI_ACCEPT_AGREEMENT=1` provide environment defaults.
Explicit arguments override environment defaults. Character targeting does not imply agreement consent.
Read the skill for installation paths, credential storage, trial ports, and verification limits.

Native Kuluu supports `python3 scripts/run-client.py --credentials /absolute/path/private-login.json --character Example`.
Environment defaults are `KULUU_CREDENTIALS_FILE` and `KULUU_CHARACTER`.
The executable supports `play --character Example` with those same variables.
See the [verify skill](.agents/skills/verify/SKILL.md) for session isolation and evidence requirements.

## Harness

`AGENTS.md` defines project policy.
`.agents/skills/beads/` provides the shared Beads workflow.
`.codex/` and `.claude/settings.json` contain native adapters and the [automatic comment-review hooks](docs/comment-review-hooks.md).
Claude's existing Beads startup hook remains in `.claude/settings.json`.
`.pi/settings.json` exposes the same Beads skill through Pi's native skill loader.
The installed Beads CLI has no `pi` setup recipe.
In Pi, use `/skill:beads` to load the workflow explicitly.
Run `bd prime` when task context is missing or stale.
No custom Stop hooks or legacy Kuluu skills are installed.
Comment hooks schedule review by the active model; they do not classify prose or force commits.

Open this directory as a separate Codex project or chat.
Automatic Beads context injection is disabled in `.codex/hooks.json`.
Beads task tracking remains available through its CLI and skill.
Reinstalling `bd setup codex` can restore its lifecycle hooks.
Review loaded hooks through `/hooks`.
User-level configuration can still apply.

Selected [build safeguards](docs/build-safeguards.md) run independently of agent hooks.
Use `python3 scripts/cargo.py` for local builds and checks with automatic [target cache maintenance](docs/storage-hygiene.md).
CI verifies the blocking-call policy and mandatory regression contracts.
Run `python3 scripts/check-installs.py --require-install` locally for conformance against registered game installations.

Check the generated integration:

```sh
bd setup codex --check
bd setup claude --check
bd where
bd list --json
```

## Task storage

Beads uses a fresh local embedded Dolt database with prefix `kuluu-next`.
The historical backlog has not been imported.
No Git remote or Dolt remote is configured for this repository.
Local task data needs a deliberate backup or remote setup before cross-machine use.

## Existing work

The existing repository remains at `/Users/jon/src/ffxi`.
Select components and evidence from it only when a current requirement needs them.
Record source commits and preserve licenses and attribution during imports.

---
name: verify
description: Verify this workspace's native Kuluu client against the local trial server, including direct named character launches and reference comparisons.
---

# Verify Kuluu

Use Beads for acceptance cases, session ownership, evidence, and unresolved checks.
Keep the legacy checkout unchanged. Do not import its harness or account defaults.

## Session ownership

Inspect active Beads work, running clients, and container ports before login.
Reserve one account per active client on each server, including reference clients.
Different characters on one account do not isolate sessions.
Use a separate provisioned test account when another session owns the default account.
Store credentials in an ignored private JSON file with `user` and `password`; use mode `0600`.
Never print passwords or pass them through command arguments.
Stop on an already-logged-in error. Preserve other clients and shared containers.

## Launch a named character

```sh
python3 scripts/run-client.py --credentials /absolute/path/private-login.json --character Example
```

The environment route also works:

```sh
KULUU_CREDENTIALS_FILE=/absolute/path/private-login.json KULUU_CHARACTER=Example python3 scripts/run-client.py
```

The native executable accepts `play --character Example` with the same environment variables.
Explicit character arguments override `KULUU_CHARACTER`.
Legacy positional `play USER PASSWORD CHARACTER` remains supported; avoid it for private credentials.
An explicit username must match the private file before its password can fill an omitted password.
Complete credentials and a character name enable automatic authentication and exact character selection.
Without complete credentials, the launcher remains interactive.
Missing names remain on character selection; no default character enters the world.
Native Kuluu has no agreement screen or `--skip-agreement` flag.
Use [reference-client](../reference-client/SKILL.md) for reference agreement options and character automation.

The wrapper mutes audio and uses the local certificate and retail installation.
Use `--sound`, `--game`, or `--executable` when the case requires another setting.
Inspect `docs/network-import.md` for certificate setup and stable native application identity.
Do not replace a running application's executable.

## Shut down owned clients

Shut down each client you launched when its required checks finish, including failed or interrupted checks.
Plan cleanup before launch and run it before reporting completion or switching to unrelated work.
Release held input before shutdown.
Use the in-game `/shutdown` command or the supported normal shutdown action.
For lobby sessions, use the normal application exit.
A logout to the lobby or a closed control connection does not establish process exit.
Verify that the exact owned process exits; wait for normal shutdown to finish.
If normal shutdown fails, inspect diagnostics before terminating only the owned process.
Record any forced exit and possible stale server reservation in Beads.
Never terminate another session's client or restart shared containers for cleanup.
Leave a client running only for a concrete remaining check or an explicit user request.
Record its owner, process identity, purpose, and shutdown responsibility in Beads before handing it off.
Report unresolved cleanup once, with its cause. Release the account reservation only after confirmed logout or shutdown.

## Observe and record

Define the expected character, zone, input, and visible outcome before launch.
Build the changed native binary with `cargo build -p kuluu --features native-window`.
Keep one input driver per client.
Use available native control diagnostics for session readiness and bounded actions.
Inspect a fresh screenshot for visible behavior; authentication alone does not establish zone entry.
Record source identity, build hashes, game hashes, settings, server image, scenario, and inspected artifacts in Beads.
Separate successful checks, intended differences, and unresolved failures.
Keep incomplete acceptance criteria open. Report the specific blocked case and diagnostic once.
Log out normally before releasing the account reservation.

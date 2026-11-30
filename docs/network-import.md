# Local login and character selection

Historical prototype evidence. The active application now uses [the existing Kuluu baseline](baseline-import.md).

The native client authenticates against the local trial server, lists existing characters, and submits a selected character.
Selection ends when the lobby returns its map handoff. UDP world entry and gameplay remain unconnected.

## Reused source

The import uses the old Kuluu JSON authentication transport, lobby client, lobby wire codec, MD5 wrapper, and relevant tests.
`network-import-manifest.json` records the original paths, source hashes, baseline revision, and destination hashes.
The source checkout remains unchanged.

Kuluu baseline: `277aaa1e509d49fc517db96c194d389cc0d0f4f4`.
Server source: `73e015192696e3208d0e3af46215db8fc79fb49c`.
These identify baselines; per-file hashes identify the actual working-tree inputs.

The JSON branch excludes binary authentication, PlayOnline sign-in, account creation, and password changes.
The lobby import excludes character creation and deletion.
Shared wire-code branches and their original tests remain; they do not establish retail support.
Server constants are translated snapshots of the recorded open-source headers and settings.
No game binaries, assets, legacy workspace crates, or legacy harness were imported.

Kuluu code remains attributed to the Kuluu contributors under GPL-3.0-or-later.
Server constants derive from LandSandBoat, copyright 2023 LandSandBoat Dev Teams, under GPL-3.0-or-later.
See the root `LICENSE` and `licenses/land-sand-boat.txt`.

## Adaptations

Imports point to local modules instead of old workspace crates.
Lobby version defaults to the recorded server source value, with `FFXI_CLIENT_VER` as an explicit override.
The expansion mask uses the recorded LSB flags; no installed assets are claimed or probed.
Authentication parsing rejects overflowing numeric fields and excludes response payloads from diagnostic errors.
Passwords remain masked, cannot be copied by the widget shortcut, and are removed from the form when login starts.
No account credentials or session keys are logged or saved by this client.

The old TLS verifier skipped handshake signature validation. That verifier was not imported.
The local server uses an X.509 v1 certificate, which rustls's certificate-based signature helper rejects.
The launcher derives its fingerprint and public key using Python's SSL support and the existing OpenSSL command.
Rustls requires the pinned certificate and verifies TLS 1.3 signatures using its existing raw-public-key helper.
TLS 1.2 is not enabled. This is explicit certificate pinning, not public-CA or hostname validation.
A changed server certificate requires updating the trusted local certificate file.

New integration code supplies a native login screen, accessible character buttons, and a single network worker.
The old launcher was also inspected. Its account stores, game-session handoff, and renderer dependencies were excluded.

## Ownership and cancellation

Bevy owns window state, input dispatch, and UI updates.
One Tokio task owns authentication and both lobby TCP sockets.
The window receives roster, failure, or handoff events through a channel.
Disconnect aborts that task, drops its sockets, and replaces the result channel to discard stale events.
Login and selection have bounded operations; the roster expires after 120 seconds.
Closing the application aborts the worker and shuts down its runtime.

The imported selection method consumes the lobby handle and returns the map handoff.
This milestone displays success and discards that handoff; no map socket is opened.
Disconnect after selection clears local state. Any pending server-side handoff expires under the server's policy.

## Run

Build once:

```sh
cargo build --locked
```

Acquire the shared trial server's public certificate through its container:

```sh
mkdir -p artifacts/network
docker --context xi-trial exec xi-trial-connect-1 cat /server/login.cert > artifacts/network/login.cert
```

Launch and enter account credentials in the window:

```sh
python3 scripts/run-client.py
```

For the existing private test credential file:

```sh
python3 scripts/run-client.py --credentials reference/xi-on-anything/build/milestone-evidence/local-login.json
# Enter a named character automatically:
python3 scripts/run-client.py --credentials /absolute/path/private-login.json --character Example
```

The optional JSON contains `user` and `password`. Its permissions must exclude group and other access, normally mode 0600.
The launcher passes its path, never its contents, to the process environment.
`KULUU_CREDENTIALS_FILE` and `KULUU_CHARACTER` provide environment defaults.
Explicit arguments override those defaults. Character names never fill account username or password fields.
The executable accepts `play --character Example` with private credentials from `KULUU_CREDENTIALS_FILE`.
Kuluu shows the agreement screen after sign-in. `KULUU_ACCEPT_AGREEMENT=1` accepts it; `scripts/run-client.py` sets that unless given `--no-accept-agreement`.
The default certificate is ignored local data under `artifacts/network`.
Python 3 and OpenSSL must be available.

Endpoints remain fixed to loopback: TLS auth 58431, lobby data 58430, and lobby view 58001.
`scripts/trial_relay.py` forwards them to the shared trial server; see [Kuluu hosts](hosts.md).
Use Enter in either field or the Sign in button. Select a character with its named button.
Disconnect returns to the login form. No account or character mutation controls are exposed.

## Stable CUA identity

Reuse `org.kuluu.local-client` and `artifacts/network/Kuluu Local.app` for native verification.
Keep its executable at `Contents/MacOS/kuluu-client` and its existing launcher at `Contents/MacOS/launcher`.
Close the app before replacing that executable with `target/debug/kuluu`.
Do not create new app names, bundle identifiers, or executable paths for verification runs.

## Verified on 2026-10-26

Build, formatting, and 53 tests passed on macOS arm64.
Preserved tests cover fragmented authentication replies, version rejection, packet fields, and owned-character selection.
Additional checks cover certificate pin mismatch, response timeouts, numeric overflow, and stale-result cancellation.
Live native login listed Cleanup; its button received a successful server handoff.
Native disconnect returned to login with an empty password field.
Evidence is in `artifacts/network`, including screenshots and `verification.json`.
The debug linker reports a large unwind-table warning; the native executable built and ran successfully.
Retail login, other servers, UDP map entry, and gameplay are unverified.

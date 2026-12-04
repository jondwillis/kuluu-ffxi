# POL-stub handle trial runsheet (survey-a0a0-w56, 2026-12-04)

Bead `kuluu-next-f6s0.32.1.2`, parent `kuluu-next-f6s0.32.1`. Results: `docs/pol-stub-handle-paired-observations-w56-20261204.json`.
Gap: "PlayOnline handle association: link a character to a handle, create and name a handle".

1. `python3 scripts/hub_push.py --sync`; `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.32.1`.
2. Copy `build/reference-november` to `build/reference-pol-stub`, apply `scripts/pol-stub/host64-pol-status-server.patch`, rebuild with the capstone venv: `build/p3ap-venv/bin/python tools/build_posix.py app --game <install>`.
3. `local N creds survey3-ref-login.json <out>` and the nat file for the leased pair; lease `proxy-port:54310` and `reference-port:54300`.
4. `python3 scripts/lobby_provider.py run --fixture scripts/lobby-provider/two-worlds.json --listen 54310,54311,54312,54313 --upstream <slot ports>`.
5. For each fixture (`one-slot`, `unlinked`, `no-handle`; set content_id, char_id to the charid, world 1): `python3 scripts/pol_stub.py run --fixture F --log L -- python3 scripts/run-reference.py --reference-root build/reference-pol-stub --pol-status stdio --server-ports 54310,54311,54312`. Drive Enter x3 on the control port and capture frames.
6. Open: `three-slots-blanks` fixture.
7. Stop clients and the provider by PID; `local N lock release`; release the leases.

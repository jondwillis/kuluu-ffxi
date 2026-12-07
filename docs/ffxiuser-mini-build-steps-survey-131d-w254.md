# Build steps: ffxiuser-dir reference on the Mac mini (kuluu-next-vufv)

Author: survey-131d-w254, 2026-12-06. Nothing here was built. Read-only checks ran over the documented ssh route (`jon@Jonathans-Mac-mini-8044.local`).

## Checked state on the mini

- `/Volumes/Kuluu/src/xi-ref-userdir` is at `5c2bf16` (patch commit) on top of `4cb22de`. Its worktree is clean.
- It holds `build/vfs_test` only. It has no `build/venv`, no `generated/`, no app bundle.
- The mini submodule `/Volumes/Kuluu/src/kuluu/reference/xi-on-anything` has `generated/` and `build/venv`, stamped build 2026-11-02 at the pin. Use it as the source. The mini has no `build/reference-november`.
- The mini runs macOS 15.3.1, Python 3.13.1. Game install: `/Volumes/Kuluu/src/kuluu/build/game-installs/30261102_0`.
- `/Volumes/Kuluu/src/xi-ref-vpad` is a working build from the same recipe (its `runtime.json` stamps 2026-11-02).

## Steps (run on the mini, in a build slot)

```sh
S=/Volumes/Kuluu/src/kuluu/reference/xi-on-anything
C=/Volumes/Kuluu/src/xi-ref-userdir
rsync -a "$S/generated/" "$C/generated/"
rsync -a --ignore-existing "$S/build/venv/" "$C/build/venv/"
cd "$C" && build/venv/bin/python tools/build_posix.py app --game /Volumes/Kuluu/src/kuluu/build/game-installs/30261102_0
```

- Wrap the build with the mini's build slot (`python3 scripts/cargo.py` shows the slot idiom; for a non-Cargo build take `python3 scripts/lease.py acquire build:xi-ref-userdir --ttl 30m`).
- If `venv` has absolute paths that break, recreate it as the vpad build does. Do not copy from the MacBook; it targets macOS 27.
- Check the stamp: `cat $C/build/runtime.json` must show `"build": "2026-11-02"`.

## Acceptance check (needs a client launch; run when a slot is free)

1. `python3 scripts/lease.py acquire reference-port:<port> --ttl 30m`.
2. `mkdir /tmp/ffxiuser-check && printf 'testword\n' > /tmp/ffxiuser-check/prohibited.txt`.
3. `python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-userdir --ffxiuser-dir /tmp/ffxiuser-check` with the usual `--credentials` and `--character` for a leased reference account. The log must show `[recomp] ffxiuser -> /tmp/ffxiuser-check`.
4. Record `shasum -a 256 "$C/build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI"`, the root path and the launch line in `scripts/reference-patches/README.md` (Term filter folder) and `docs/hosts.md`. Release the port lease.

# Platforms

This page lists each target OS, how Kuluu builds for it, and what was verified.
"Verified host" means a person or a trial ran Kuluu there. A CI build alone is not verification.
Release builds come from `.github/workflows/release.yml`.
Each leg builds `-p kuluu --no-default-features --features native-window`.
CI (`.github/workflows/ci.yml`) runs fmt, clippy, test, and a wasm build on Linux runners.

| Platform | Build route | Package | Renderer backend | Input | Verified host |
| --- | --- | --- | --- | --- | --- |
| macOS aarch64 | `python3 scripts/cargo.py build`; release leg on `macos-14` | `scripts/package-macos.sh`: `kuluu-<tag>-aarch64-macos.tar.gz`, ad hoc codesign | wgpu on Metal | Keyboard, mouse, gamepad | MacBook M1 Max and Mac mini M1 (see [hosts](../hosts.md)) |
| Linux x86_64 | Release leg on `ubuntu-latest`; `docker/build-linux.sh` on OrbStack | `scripts/package-linux.sh`: `kuluu-<tag>-x86_64-linux.tar.gz` with `install-local.sh` and a desktop entry. `packaging/linux/appimage.sh`: `Kuluu-<tag>-x86_64.AppImage` (CI artifact `linux-appimage`) at glibc 2.35 | wgpu default order (Vulkan expected); no override yet ([kva4.6](#planned-work)) | Keyboard, mouse, gamepad | Steam Deck only ([guide](steam-deck.md)) |
| Linux aarch64 | Release leg on `ubuntu-24.04-arm` | `kuluu-<tag>-aarch64-linux.tar.gz`, same script | Same as x86_64 | Same as x86_64 | None |
| Steam Deck | x86_64 Linux build, deployed over ssh with `scripts/deck.py` | AppImage, bare binary, or the Linux tarball; shipped Steam Input layout ([guide](steam-deck.md#controller-layout)) | Same as x86_64 | Gamepad and trackpads; Steam on-screen keyboard (unverified) | One Deck, 2026-12; Game Mode login incomplete ([guide](steam-deck.md)) |
| Windows x86_64 | Release leg on `windows-latest`, static CRT | `scripts/package-windows.py`: `kuluu-<tag>-x86_64-windows.zip` | wgpu default order | Keyboard, mouse, gamepad | None. The release leg launch-checks the packaged exe |
| Windows aarch64 | Release leg on `windows-11-arm` | `kuluu-<tag>-aarch64-windows.zip` | wgpu default order | Same as x86_64 | None. Same launch check |
| Browser (wasm viewer) | `trunk build --release` in `kuluu-viewer-wasm`; `.github/workflows/release-wasm.yml` | `kuluu-viewer-wasm-<tag>.zip` | Browser graphics API | Browser keyboard and mouse | None recorded. A viewer, not the full client |

## Notes

- The main window path is the `native-window` feature. The `dlss` feature is opt-in and absent from every release leg.
- `scripts/cargo.py` is the only local Cargo entry. The Linux container build uses plain Cargo inside Docker.
- The macOS 27 link sets no deployment target. See [hosts](../hosts.md) before you copy a MacBook build to another Mac.
- Linux AppImage: built on `ubuntu-22.04` (glibc 2.35, the SteamOS floor); `scripts/check_glibc_floor.py` fails above it. Starts from Game Mode on a Deck; the shipped layout is not applied there ([guide](steam-deck.md#controller-layout)).
- The reference client runs on macOS only here. Pair trials need a Mac.

## Planned work

These items are not available yet. Each has a Bead under the epic `kuluu-next-kva4`.

- `kuluu-next-kva4.5`: one `PlatformProfile` for per-OS seams and form-factor detection.
- `kuluu-next-kva4.6`: renderer backend order with a `KULUU_GFX` override.
- `kuluu-next-kva4.7`: install detection for Steam and Proton prefixes.

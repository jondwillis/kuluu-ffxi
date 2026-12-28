# Steam Deck

This guide covers Kuluu on a Steam Deck.
Status: the client starts on a Deck. A full Game Mode login with only the controller does not work yet.
See [Known gaps](#known-gaps).
Other platforms are in the [platform status table](README.md).

## Build or obtain

Use one of these routes:

- AppImage: `Kuluu-<tag>-x86_64.AppImage`, built by the `appimage` job of `.github/workflows/release.yml` (artifact `linux-appimage`).
  It is not yet in the release bundle. Run `chmod +x` on it and start it, or add it as a shortcut (see below).
  The binary needs glibc 2.35 or older, the SteamOS floor. `scripts/check_glibc_floor.py` fails the build above that.
  Build it locally on a Mac with `KULUU_LINUX_FLAVOR=floor KULUU_LINUX_APPIMAGE=1 docker/build-linux.sh`. The output is `build/deck-floor/Kuluu-x86_64.AppImage`.
  The build uses an Ubuntu 22.04 container (glibc 2.35) and not `cargo-zigbuild`, because the ALSA, udev, D-Bus, Wayland and X11 libraries need a target sysroot that zig does not provide.
  The AppImage bundles no system libraries. The Vulkan loader, ALSA, udev, Wayland and X11 come from SteamOS.
- Release tarball: the `kuluu-<tag>-x86_64-linux.tar.gz` asset of a release, built by `.github/workflows/release.yml`.
- Local build on an Apple Silicon Mac: `docker/build-linux.sh`. It builds in an amd64 container on OrbStack and writes `build/deck/kuluu`.
- CI artifact: `python3 scripts/deck.py deploy --run-id <id>` takes the `linux` artifact of a release run. It needs `gh`.

`scripts/deck.py deploy` copies the binary to the Deck over ssh, checks its hash, and keeps the previous one.
Options: `--build`, `--binary <path>`, `--run-id <id>`, `--archive <tarball>`.
[Kuluu hosts](../hosts.md#devices-under-test) lists the other commands and the ssh setup.

## Install in Desktop Mode

1. Switch to Desktop Mode.
2. Put the tarball on the Deck and unpack it. It holds `kuluu`, `install-local.sh`, `share/` (with the controller layout), and `THIRD_PARTY_NOTICES`.
3. Run `./install-local.sh`. It installs `~/.local/bin/kuluu` and a desktop entry (`io.github.jondwillis.kuluu`).
   A bare binary from `deck.py deploy` needs no install. Run it where it lies.
4. You also need a retail FFXI install that Kuluu can find. Proton prefix detection is planned ([kva4.7](#known-gaps)).

## Add the Steam shortcut

Game Mode starts only Steam entries. Register Kuluu as a non-Steam shortcut:

```sh
kuluu steam-shortcut install
kuluu steam-shortcut status
kuluu steam-shortcut remove
```

- `install` writes `shortcuts.vdf` for the most recent Steam account. Steam must be closed. The command offers to quit Steam and start it again.
- `install --yes` quits Steam without asking. `--force` writes while Steam runs. `--live` hands the path to the running Steam and skips the file edit.
- `--steam-dir <path>` and `--account <id>` pick another Steam install or account.
- The shortcut launch option is `play`. A backup of the old file is kept with the suffix `.kuluu-backup`.
- `status` shows which Steam install and account would change and whether the shortcut points at this binary.
- Run from an AppImage, `install` names the AppImage file (`$APPIMAGE`) in the shortcut, not the temporary mount path.
- `install` adds the Kuluu background, logo and covers to the Steam library page. It keeps any picture you set yourself. `--live` adds none.
- `remove` deletes the entry and the Kuluu pictures. It leaves your own pictures and the controller layout in place.
- The command refuses to quit Steam in Game Mode, because that ends the session. Run it in Desktop Mode.

## Controller layout

Kuluu ships `packaging/steamdeck/controller_neptune.vdf`, a Steam Input layout for the Deck.
`install` copies it to `Steam Controller Configs/.../controller_neptune.vdf` for the shortcut.
It looks beside the running binary: `controller_neptune.vdf`, `share/kuluu/`, then `../share/kuluu/` (the AppImage `usr/share/kuluu/`).
`install --layout <file>` uses another file instead. With no layout found, the command tells you to pick the Gamepad template in Steam.

Button map:

| Deck input | Output | Kuluu use |
| --- | --- | --- |
| A, B, X, Y | Gamepad A, B, X, Y | Confirm, cancel, main menu, active window |
| Left and right stick, with click | Gamepad sticks and L3, R3 | Move and camera; heal/lock-on, view toggle |
| D-pad, left trackpad | Gamepad d-pad | Menu cursor |
| L1, R1 | Gamepad bumpers | Autorun, screenshot |
| L2, R2 | Gamepad triggers | CTRL macro bar, open chat |
| Menu, View | Gamepad Start, Select | Logout (inert), hide windows |
| Right trackpad | Mouse; click is a left click | Pointer |
| L4 | Keyboard Left Ctrl | Hold for the Ctrl macro palette |
| R4 | Keyboard Left Alt | Hold for the Alt macro palette |
| L5 | Keyboard Space | Open chat (Standard keyboard preset) |
| R5 | Keyboard Enter | Confirm / enter a chat line |

Gamepad names above follow `PadBindings::retail` in `kuluu-render-ui/src/keybinds/pad.rs`.
The grips send keyboard keys, because a gamepad has no extra buttons for them. Keys follow the Standard keyboard preset.
### How Steam selects the layout

Observed on a Deck on 2026-12-25. Both paths are under `Steam Controller Configs/<id>/config/`.

- `configset_controller_neptune.vdf` needs `"kuluu" { "autosave" "1" }`. The key is the shortcut name in lower case.
  Steam then loads `kuluu/controller_neptune.vdf`. Without the entry it loads a template.
- `configset_<serial>.vdf`, named after the Deck's controller serial, wins over that file.
  Steam recorded `"kuluu" { "template" "controller_neptune_gamepad+mouse.vdf" }` there. Remove that entry.

`install` writes the first entry and removes a Deck template entry from the second.
The 2026-12-19 AppImage predates that step, so edit both files with Steam closed, or build a new AppImage.
The grip keys are unverified ([kva4.8](#known-gaps)).

## Launch in Game Mode

1. Return to Game Mode.
2. Open the library, then Non-Steam, then Kuluu.
3. Steam sets `SteamGameId`, `SteamAppId`, and `SteamDeck` for the process. Kuluu uses them to detect Steam.

## Text entry

Game Mode gives the client a gamepad and trackpads and no keyboard.
When a launcher text field is entered, Kuluu requests the Steam on-screen keyboard through `steam://open/keyboard` (`kuluu/src/view_native/launcher_ui/steam_keyboard.rs`).
The request has a 1.5 s cooldown, because a second request would close the keyboard.
This request is unverified on a Deck ([kva4.12](#known-gaps)).

Saved passwords use the OS keyring when one exists.
Game Mode has no keyring daemon, so Kuluu falls back to `secrets.json` in its config directory (mode 0600).
That file holds the password in plain text. Treat the Deck as the trust boundary.

## Logs

With no terminal, a Linux client writes its log to `kuluu.log` beside the executable. Each start replaces the file.
An AppImage writes it beside the `.AppImage` file (`$APPIMAGE`), because the executable is in a read-only mount.
Set `KULUU_LOG_FILE=<path>` to write elsewhere.
`python3 scripts/deck.py logs` copies the file from the deploy folder on the Deck.
To collect an AppImage run, keep the AppImage in that folder, or set `KULUU_DECK_DIR` to its folder.

## Known gaps

Tracked under the epic `kuluu-next-kva4`.

| Bead | Gap |
| --- | --- |
| `kuluu-next-kva4.5` | `PlatformProfile`: one owner for per-OS seams and form-factor detection |
| `kuluu-next-kva4.7` | Install detection for Steam and Proton prefixes and SD-card libraries |
| `kuluu-next-kva4.8` | The AppImage runs in Game Mode; grip keys and the rebuilt installer are unverified |
| `kuluu-next-kva4.11` | Launcher login: pad focus cannot reach the username and password fields; chip delete needs a deliberate press |
| `kuluu-next-kva4.12` | Verify the Steam on-screen keyboard request in Game Mode |
| `kuluu-next-kva4.13` | HorizonXI server profile does not match on the Deck |

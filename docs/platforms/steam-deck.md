# Steam Deck

This guide covers Kuluu on a Steam Deck.
Status: the client starts on a Deck. A full Game Mode login with only the controller does not work yet.
See [Known gaps](#known-gaps).
Other platforms are in the [platform status table](README.md).

## Build or obtain

There is no AppImage and no shipped Deck layout yet. Both are planned ([kva4.8](#known-gaps)).
Use one of these routes today:

- Release tarball: the `kuluu-<tag>-x86_64-linux.tar.gz` asset of a release, built by `.github/workflows/release.yml`.
- Local build on an Apple Silicon Mac: `docker/build-linux.sh`. It builds in an amd64 container on OrbStack and writes `build/deck/kuluu`.
- CI artifact: `python3 scripts/sync_to_deck.py --run-id <id>` takes the `linux` artifact of a release run.

`scripts/sync_to_deck.py` copies the binary to the Deck through the Syncthing folder `ffxi-deck`.
Options: `--build`, `--binary <path>`, `--run-id <id>`, `--archive <tarball>`.
Replacing Syncthing with ssh is planned ([kva4.9](#known-gaps)).

## Install in Desktop Mode

1. Switch to Desktop Mode.
2. Put the tarball on the Deck and unpack it. It holds `kuluu`, `install-local.sh`, `share/`, and `THIRD_PARTY_NOTICES`.
3. Run `./install-local.sh`. It installs `~/.local/bin/kuluu` and a desktop entry (`io.github.jondwillis.kuluu`).
   A bare binary from `sync_to_deck.py` needs no install. Run it where it lies.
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
- `remove` deletes the entry. It leaves the controller layout in place.
- The command refuses to quit Steam in Game Mode, because that ends the session. Run it in Desktop Mode.

## Controller template

`install --layout <file>` copies a Steam Input layout to `Steam Controller Configs/.../controller_neptune.vdf` for the shortcut.
Without it, the command prints a note: pick the Gamepad template under the shortcut's controller settings in Steam.
Kuluu ships no layout file yet ([kva4.8](#known-gaps)).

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
Set `KULUU_LOG_FILE=<path>` to write elsewhere.
Today the file comes back through the Syncthing folder. An ssh pull is planned ([kva4.9](#known-gaps)).

## Known gaps

Tracked under the epic `kuluu-next-kva4`.

| Bead | Gap |
| --- | --- |
| `kuluu-next-kva4.5` | `PlatformProfile`: one owner for per-OS seams and form-factor detection |
| `kuluu-next-kva4.7` | Install detection for Steam and Proton prefixes and SD-card libraries |
| `kuluu-next-kva4.8` | AppImage at the SteamOS glibc floor, shipped layout, and shortcut. Planned, not available |
| `kuluu-next-kva4.9` | Deck host registration and ssh deploy, launch, and log pull, replacing Syncthing |
| `kuluu-next-kva4.11` | Launcher login: pad focus cannot reach the username and password fields; chip delete needs a deliberate press |
| `kuluu-next-kva4.12` | Verify the Steam on-screen keyboard request in Game Mode |
| `kuluu-next-kva4.13` | HorizonXI server profile does not match on the Deck |

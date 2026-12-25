# Sizzle reel footage

The reel is a short video that shows Kuluu next to the reference client. It is edited later, by hand.
This file tells you how to collect its footage while parity work runs, and where the footage goes.
`scripts/reel.py` keeps the shot list and files each capture.

## Where it lives

- Footage lives in `reel/` of the main checkout, next to `artifacts/`. A worker in a worktree writes there too.
- Git ignores `reel/*`, as it ignores `artifacts/*`. Only `reel/.metadata_never_index` is tracked.
- Footage shows game imagery. The hub is public, so `scripts/hub_push.py` refuses any other `reel/` path.
- `artifacts/` stays the home of evidence. Copy a capture into the reel; do not cite `reel/` paths from a Bead or a scorecard row.
- The storage sweep does not tier or archive `reel/`. Check `python3 scripts/reel.py status` for its size.
- The shot list is tracked in `docs/reel-shots.json`, so every host films from one list. It holds text only.
  `reel/shots.json` holds what one host has filed for each shot: its status, takes and stills.
- Footage has one copy, on the host that filmed it. Make a second copy and check it before you remove any footage.

## Layout

```
reel/
  shots.json                           the shot list and the index of takes and stills
  footage/<shot>/<take>/take.json      identities, sizes, rates, sync offsets
  footage/<shot>/<take>/<side>/        camera originals: fNNNNNN.png or .jpg, timestamps.json, frames.ffconcat
  clips/<shot>__<take>__<side>.mov     one constant-rate movie per take side, from `reel.py encode`
  stills/<shot>/                       single frames and pairs
  rejected/<shot>/                     takes and stills that `reel.py drop` took off the list
  audio/                               sound captures
  edit/                                the editor's project files and exports
```

- A shot is one idea for the reel, for example `al-zahbi-orb`. Its id is lower-case words joined by hyphens.
- A take is one capture of a shot. Its id is the date and a number, for example `20261224-01`.
- A side is `kuluu` or `reference`. A paired take holds both sides, filmed in the same span.
- `take.json` gives `sync_offset_s`: the seconds each side starts after the earlier one. Slip the later clip by that value to align a pair.
- `frames.ffconcat` lists each frame with its real duration. An editor or ffmpeg then plays the sequence at true speed.

## Quality bar

- A side is `video` when its frames arrived at 24 fps or more and no gap is over 100 ms. Aim for 30 fps.
- At least 24 frames a second must also show a new picture. The window recorder delivers about 36 fps and repeats
  the last picture when a client draws slower, so a count of delivered frames passes a slow client.
  Pass `--static` for a shot whose picture holds still, such as an open menu.
- Other sides are `stills`. Their frames are kept for cutaways, and `encode` leaves them out.
- Film at full window size. Use `--scale 1` and `--quality 0.95` with the window recorder.
- Film only on a quiet host. Builds and other clients lower the frame rate; a busy host gave 7 to 11 fps.
- Match both clients before a paired take: position, heading, camera focal (`pair_drive.py preflight --match-focal`), Vana'diel time and weather.
- Use trial characters only. Keep GM lines, debug overlays and system dialogs out of frame.
- A window capture keeps the window title bar, and its rounded bottom corners show as black wedges.
  Leave both in the footage and crop them in the edit, so each take keeps its full picture.
- Hold each shot for 2 s before and after the action, so the editor has room to cut.

## Capture

1. Add the shot once: `python3 scripts/reel.py shot add <id> --title "..." --what "..." --fixture "..." --seconds 10 [--bead <id>] [--row "<scenario>"]`.
   It writes the shot to `docs/reel-shots.json`. Commit that file, so the other host gets the shot.
2. Stage both clients as the fixture says. Launch Kuluu with `run-client.py --fps-cap 60`.
3. Film each side with the tool that suits it. The verify skill gives their rules.
   - Reference: `python3 scripts/capture_windows.py --out DIR ref=pid:<pid> --seconds 12 --scale 1 --quality 0.95`.
   - Kuluu: `python3 scripts/capture_keydrive.py --port <FFXI_KEY_DRIVE> --out DIR --fps 30 --seconds 12 --burst`.
     The burst needs a visible window, so take the `focus:<host>` lease for the span.
   - Start both in the same second. `sync_offset_s` records what remains.
4. File the take: `python3 scripts/reel.py take <id> --capture DIR --kuluu DIR --kuluu-commit <rev> [--note "..."]`.
   `--capture` takes the window recorder's output directory. `--kuluu` and `--reference` take a frame directory.
   The command prints, for each side, the rate and whether it is `video` or `stills`.
   Add `--from SECONDS --to SECONDS` to file only the good part of a long capture. The source stays whole.
5. File single frames with `python3 scripts/reel.py still <id> FILE... --side kuluu|reference`.
   A second file with the same name gets a numbered name. The same file again adds no second entry.
6. Take a bad take or still off the list with `python3 scripts/reel.py drop <id> --take TAKE` or `--still FILE`.
   The files move to `reel/rejected/`. The command deletes nothing.

Existing evidence can enter the reel the same way. A stored burst in `artifacts/` is a take; a stored frame pair is two stills.

## Encode

`python3 scripts/reel.py encode [<shot>] [--codec prores|h264] [--fps 30]` writes one movie per `video` side into `reel/clips/`.
The default is ProRes 422 HQ at 30 fps, tagged BT.709. It needs a working `ffmpeg` on the host.
Each new picture keeps its real duration, so a movie plays at true speed and a pair stays in step.
Without it, import the frame sequences from `reel/footage/` into the editor as they are.

## What to film

Prefer shots where a viewer sees the point without a caption:

- A matched scene in both clients, side by side: a zone vista, a cutscene, a spell, a weather change.
- A fix, before and after, when a stored frame of the old build exists.
- What Kuluu adds inside the tolerance: sharp text and chrome at a large window size, UI scale, smooth frame pacing.
- Whole flows: launcher to zone-in, a fight from engage to the experience line, a menu tour.

`python3 scripts/reel.py shot list` prints each shot with its status: `planned`, `stills`, or `captured`.

# Reference candidate calibration sweep (2026-12-19)

Bead: `kuluu-next-kva4.3`. Worker: `platform-d3c4-w9`.
This sweep measures how the candidate reference differs from the november baseline on stored golden state paths.
It changes no scorecard row, golden, or identity. The decision to advance the baseline belongs to the user.

## Identities

| Side | Root | Commit | Game |
| --- | --- | --- | --- |
| Candidate | `/Users/jon/src/xi-ref-candidate` | `cee185c` (upstream v0.4.28 with the fork patches) | `30261102_0` |
| November baseline | `build/reference-november` (default launch) | `4cb22de` | `30261102_0` |

- Both launched with `scripts/run-reference.py`, baseline profile, divisor 4 (15 FPS), no audio device.
- The candidate launch applied the `candidate-classic` settings profile (Overall Quality Classic, `aa=0`, `FFXI_FX_FIX_PS2=0`, every mod off).
- Server: shared `xi-trial`. Account `jwref1102`, character Shadecheck (charid 7, WHM 99). No zone lease, no world-state command.

## Method

1. A stratified sample of `docs/trial-goldens/` was selected by family, from fixtures reachable with one leased character.
   Goldens that need server time, weather, a database fixture, a second character, or a local server were skipped.
2. The candidate was driven through each scenario with `scripts/pair_drive.py --side ref` and GM lines 2 s apart.
3. A check-only reader read the same reference paths and diffed them against the stored values with the golden's tolerance.
   It used `pair_drive.Pair.side_values` and `diff_values`, and wrote nothing to `docs/trial-goldens/`.
   `pair_drive.py golden NAME --side ref` was not used: with the reference attached it records over the golden.
4. Each mismatch that the setup did not explain was repeated on november with the same driver script.
   A mismatch that november repeats is fixture drift, not candidate drift.

## Per-family results

| Family | Checked | Match | Drift | Class of each difference |
| --- | --- | --- | --- | --- |
| Menus / `menu_stack` | 17 | 16 | 0 | 1 stale golden, same on november (c) |
| Config | 1 | 1 | 0 | - |
| Chat | 6 | 6 | 0 | - (raw readback, see below) |
| Status / combat | 7 | 7 | 0 | - |
| Entities | 1 | 1 | 0 | - |
| Position / movement | 9 | 8 | 0 | 1 fixture aim difference, same on november (c) |
| Particles | 2 | 2 | 0 | - |
| Scene / env (wind) | 2 | 2 | 0 | - |
| Total | 45 | 43 | 0 | 2 fixture or golden differences, both repeated on november |

Not comparable in this sweep (setup, not drift): `fish-no-rod-refusal-w301` (no fishing spot), `event-weather-ae-sub0-z85-ev2` (server weather rain 6, golden recorded at 1).
Not checkable by state replay: camera goldens (`camera.chase_yaw` has no reference state path; the values were entered by hand from motion logs).
Not sampled: clock and sun goldens (server time), audio and title goldens (local server or stored clips), synthetic-provider goldens.

### Goldens checked

- Menus: `main-menu-cursor-retained-after-escape-reopen-f6s0-87`, `menu-nov-root-{items,equipment,magic,abilities,status,map,linkshell,search,synth,region,party,trade}-w426`, `party-solo-menu-open-zdd51`, `menu-nov-p2-{bazaar,macros,config}-w434`.
- Config: `damage-display-both-default`.
- Chat: `chat-sysmes-317-92-0a-0c-{minutes,hour,empty-branch}`, `chat-zone-dialog-95-96-gm-home-7492`, `chat-dialog-code-0e-1e-upper-jeuno-13806`, `chat-quest-name-inline-0x81-nashmau-11281`.
- Status and combat: `pad-left-thumb-heal-resting`, `chat-nov-h-heal-w429`, `combat-nov-heal-status-w429`, `targetnpc-attack-engage-hare`, `engaged-menu-key-commands-w376`, `combat-engage-defeat-hare`, `combat-rdm5-after-ws-kill-status`.
- Entities: `high-zone-npc-names-adoulin-w115`.
- Position: `floorless-hold-gustaberg-106`, `woe-182-seed-z{50,56,12}-w17`, `zone47-arrival-push-wall-{1.7,1.2}`, `startevent-bastok306-position-after-end`, `event-end-cs205-player-pos-102`, `terrain-cathedral-corner-end-impl-cc-w-z`.
- Particles: `protect-self-cast-stages-implement-2660-w37`, `shell-self-cast-hexagram-scale-implement-2660-w37`.
- Scene: `event-vm-wind-ev9-z231-rest`, `event-vm-wind-ev9-z231-during`.

## Notable results

- **Collision push is bit-identical.** `zone47-arrival-push-wall-1.7` read (-1.8632, -1.65056) and `-1.2` read (-0.701325, -1.78986) on the candidate.
  These equal the november values to six digits. The x87 24-bit precision change at CreateDevice (`6d6c497`) did not move this collision path.
- **Corner walk: candidate equals november.** The open-loop camera aim (`camera_view.py --look-rot 228.8 --start-rot 14.3`, numpad8 3 s) did not reproduce the golden aim on either build.
  Three runs each: candidate (140.76, 145.76), (140.56, 145.76), (140.75, 145.73); november (140.56, 145.76), (140.56, 145.76), (140.77, 145.78).
  The golden end is (145.028, 143.025). The 0.2 yalm spread between runs is the same on both builds, and the stored evidence reports 0.17 for november.
- **Trade with no target.** The first candidate read kept the main menu open (depth 1) where the golden reads closed.
  At the same spot as the november run (zone 231, Arnau in range), the candidate opened the target window and matched. The first read had no target in range.
- **`menu-nov-root-party-w426`** reads closed in the golden; both builds open `prty1` (depth 1), as `party-solo-menu-open-zdd51` records. The w426 golden is stale.
- **Chat raw readback quirks are unchanged.** The candidate prepends `y` for mode 121 lines, appends `1` for the 7F 31 auto code, and writes U+FFFD for the 0x87B2/0x87B3 quotes.
  These are the november raw values recorded in `docs/text-expander-7f95-97-sysmes317-paired-observations-20261219.json`.
  The stored goldens hold the hand-corrected visible text, so a raw diff shows the quirk on both builds.
- **Particle stage presence matches.** Protect: `prot` bar0, spe0, and pik3 were live together in one sample. Shell: mah2, mah3, tam2, yur1, and bar0 were live together.
- **Address tables hold.** The menu, config, readback, and particle census readers all returned values on `cee185c` through the copied `4cb22de` PINS keys.

## Upstream changes and what this sweep covers

| Upstream change | Covered here | Observation |
| --- | --- | --- |
| x87 24-bit precision at CreateDevice (`6d6c497`) | Collision, event pose, floor hold | No drift; collision push bit-identical |
| True 60 fps hold (`b00977a`) | No | Sweep ran at 15 FPS; the 60 fps path did not run |
| Moves above 60 fps (`7645fd8`, `feb0371`, `83aa174`) | No | These apply only above 60 fps |
| Recompiler native paths (`_ftol`, matrices, skinning) | Inactive | The candidate log prints `[ftol] build 2026-11-02 has no ftol wrap`, `[mathfast] ... no matrix wraps`, `[kzpose] ... no kz_pose wrap`, and `feature frame60 off for build 2026-11-02` |
| Upstream `fx.txt` parser skips keys with digits | Tooling (c) | `fix_ps2` goes through `FFXI_FX_FIX_PS2`; the launcher sets it. Record the variable in the candidate identity profile |
| Rendering (FXAA, grading, Classic profile) | No | Goldens hold state, not frames. The candidate log prints `AA: FXAA at native size, temporal below it` under `aa=0`; a paired capture must show if AA is off |

## Incidents

- The first candidate launch hit lobby error FFXI-3101 ("Transmission error with lobby server"). The relaunch 90 s later logged in.
  The next launches logged in at once, so the error was transient.
- One forced stop on the candidate; `char_flags.disconnecting` for charid 7 was reset after the session row timed out. The other stops exited cleanly.

## Recommendation

**Advance with re-trials of listed families.** The sample shows no candidate drift on state paths at 15 FPS (43 of 45 match, 2 differences repeat on november).
Before the switch, re-trial these families on the candidate, because this sweep does not cover them:

1. Timing, motion, animation, and particle timing rows at `--timing` (30 FPS), and the performance rows at 60 FPS.
   The true 60 fps hold and the above-60 fps movement fixes run only there.
2. Appearance rows by paired capture: the Classic profile, FXAA, and grading are frame properties.
3. Camera rows with `motion_trace.py`, because camera goldens have no reference state path.
4. Weather, clock, and sun rows on a local server with fixed time and weather.

Fix two goldens independently of the decision: `menu-nov-root-party-w426` is stale, and `terrain-cathedral-corner-end-impl-cc-w-z` needs a closed-loop aim recipe (`--motionlog`) to replay.

## Next check

Run the families above on the candidate with the same check-only reader (`build/platform-d3c4-w9/gcheck.py` pattern).
Start with `woe-182`, `zone47`, and the corner walk at `--fps-divisor 1` (60 FPS), which exercise the 60 fps paths.

# World-render re-trial runsheet, 2026-12-22

This runsheet stages the three world-render rows left in the re-trial queue.
One paired worker runs all three in one hold.
It was prepared without a client launch or a build (actor implement-3471-w237).
The scenario text is copied from `scripts/scorecard_store.py`.

| # | Row (scenario) | Owner Bead | Stored reference half | Server |
|---|---|---|---|---|
| 1 | Actor model change by an s2c 0x00E with only SendFlg 0x01 set (model 2712 to 1534 and back): vanish gap and spawn shimmer (synthetic provider, not LSB-produced behaviour) | kuluu-next-fk50.113 (closed) | Partial: timing only, half scale | local slot |
| 2 | Monster family selh (model 3094) (group 764): model, idle, melee and motion clips (Cirdas Caverns synmob stand-in, synthetic provider, not LSB-produced behaviour) | kuluu-next-w7r7.116 (open) | No: trace missing, quantity unclear | local slot |
| 3 | Distortion fan (0x22) per-fan copy and offset on self-cast: Aquaveil, Barfira, Meditate | kuluu-next-fk50.31.6 (closed) | Partial: no matched effect age | shared |

Rows 1 and 2 are in `docs/parity-scorecard/world-render.json`, row 3 in `world-render.2.json`. All three are `different`, `needs-fix`.

## Hold plan

Use one client pair reservation for the whole hold. Run row 3 on the shared server first, then rows 1 and 2 on one local slot.

1. Build Kuluu at a main commit that contains `a337e0414` (`pair_drive.py preflight --match-focal`). Record the commit.
2. Lease `build:/Volumes/Kuluu/src/xi-ref-fog`. This clone has the `FFXI_DRAWLOG` patch (reference-client skill, Fog and light state per draw).
   Row 3 needs its draw log. Rows 1 and 2 run on the same build. Record it as a labelled local modification.
3. `host_capacity.py reserve --actor <actor> --pair`.
4. Row 3 (shared server, about 25 min). Stop both clients with `stop_client.py`.
5. `synthetic_provider.py local any lock acquire --why inject`. Then, before any login, run the row 2 synmob seed (it restarts the map).
6. Render the row 1 packets (`render` writes to the slot's `packets/`, which `stage` empties, so render after acquire).
7. Launch the pair on the slot. Row 1 (about 15 min), then row 2 (about 20 min).
8. Clean up (end of this file).

Launch every client of this hold with `--timing --fps-cap 60 --fps-divisor 1`. All three rows measure time or motion.
After each launch, run `python3 scripts/pair_drive.py preflight --match-focal` so both clients draw at the same focal.
Wait about 90 s between a client exit and the next login on the same account.

## Row 1: 0x00E SendFlg 0x01 model change (kuluu-next-fk50.113)

### Kuluu now

- Commits c10d28a22, d555108e2, 84894c76d (5 s publish timeout), d28288095 (wasm). Spec: commit 374f3f8c3.
- `crates/kuluu-render-actors/src/ffxi_actor_render.rs` inserts `LookChangeGap` when an NPC model file changes.
- Phases: Hold 0.7 s with the old model, Absent 0.8 s with no body and no nameplate, then the new look publishes.
  The arrival fade and the spawn shimmer then run, as for a zone arrival.
- The gap is fixed. It does not depend on model load time, direction, or a cached model.

### Stored reference half

`artifacts/ak76-w21/m1534/{ref,kul}` and `artifacts/ak76-w21/m2712/{ref,kul}` hold one capture per direction.
Each has `burst.json` with `offset_s` per frame from the send. The reference ran at 27 to 29 fps, scale 0.5 (640x374), on local slot 0, Bastok Markets.

Measured from the stored reference frames (crop 50x55+197+148, mean brightness, then by eye on a 5-frame strip):

| Direction | Old model last seen | Absent | Fade-in | Nameplate |
|---|---|---|---|---|
| 2712 to 1534 (first change) | 0.70 s | 0.75 to 1.56 s (0.84 s) | 1.59 to 1.95 s | hidden while absent, back at fade start |
| 1534 to 2712 (return) | 1.28 s | about one frame (1.34 s) | 1.37 to 1.84 s | hidden while absent |

- The fade is a plain alpha rise. No cyan rise is readable at half scale (blue minus red stays negative).
- The two directions differ. The return is to a model already loaded, so the absent phase may be model load time.
- Coverage: the stored half covers timing roughly. It does not cover the shimmer, and one capture per direction cannot separate load time.
  So run both clients fresh.

### Recomp evidence: what to check first

The 0x00E handler is `f_1009b550` in `reference/xi-on-anything/generated/all/funcs_010.c`.

- The look block runs only when SendFlg bit 0x10 is set (`test byte ptr [esi+0xa], 0x10` at 0x1009c976).
  For look kind 0 it compares the packet model word at 0x32 with the actor word at +0xFC, and on a change writes it and sets a rebuild bit.
- The SendFlg 0x01 block (from 0x1009ba02) reads position, direction and bytes 0x18, 0x1C, 0x1D. It reads no model word.
- Two other paths rebuild the actor: a UniqueNo different from actor+0x78 (destroy, then recreate at 0x10099a40),
  and `(SendFlg & mask) == mask` with mask 7 (0x17 for look kind 1 or 7).
- The fixture packet has the same UniqueNo (17740776) and SendFlg 0x01, so none of these paths explains the stored model change.

Before the timing captures, confirm what the reference received. After each inject, run the control-port `lua` call
`xi.packets.last(false,0x0E)` on the reference and record bytes 0x04..0x0B and 0x30..0x33.
If SendFlg is not 0x01 on arrival, record it on fk50.113. The row text then needs a correction before it is scored.

### Staging

- Server: the local slot from the hold plan (`--why inject`). Get credentials with `local N creds SOURCE OUT` for the slot pair.
- Zone and pose: Bastok Markets 235, `!pos -158.4 -4.839 -117 235` on both clients.
  The actor stands at (-155, -4.839, -114), about 4.5 yalms away. Turn each camera so the actor is near the screen centre.
- Packets (render after the slot is staged):

```
python3 scripts/synthetic_provider.py local N render turnclip-0x00e-spawn-2712 --name w237-spawn-2712 --out <abs>/w237-spawn-2712.bin
python3 scripts/synthetic_provider.py local N render turnclip-0x00e-dir32 --set 50:u16=1534 --name w237-m1534 --out <abs>/w237-m1534.bin
python3 scripts/synthetic_provider.py local N render turnclip-0x00e-dir32 --set 50:u16=2712 --name w237-m2712 --out <abs>/w237-m2712.bin
```

  Check each `.bin`: byte 0x0A is `01`, the u16 at 0x32 is `fe05` (1534) or `980a` (2712), UniqueNo bytes 0x04..0x07 are `e8b30e01`.
  The scratch render of 2026-12-22 gave exactly these bytes for 1534.
- Inject order (each `!inject synthetic/<name>.bin`, sent to both clients by `burst_capture.py --line`):
  1. `w237-spawn-2712` once. Wait 5 s and check that both clients draw the actor.
  2. Capture A: `w237-m1534` (cold change, first load of 1534).
  3. Capture B: `w237-m2712` (return).
  4. Capture C: `w237-m1534` (1534 now loaded once).
  5. Capture D: `w237-m2712`.
  Leave 8 s between captures so each fade ends.

### Capture

One `burst_capture.py` call per inject, at full scale, with no resend:

```
python3 scripts/burst_capture.py --out <evidence>/fk50-113/<A..D> --seconds 5 --lead 1 --window 4 --fps 60 --scale 1 \
  --ref ref=pid:<ref pid> --ref-port <ref port> --kuluu kul=pid:<kuluu pid> --agent-socket <socket> \
  --line '!inject synthetic/w237-m1534.bin'
```

`--fps 60` is a request. Record the achieved rate of each side from `burst.json`.

### Measure

For each capture and each client, from `offset_s` of the frames:

- `t_hold`: offset of the last frame with the old body.
- `t_absent`: time with no body. Also record whether the nameplate is hidden for that time.
- `t_fade`: from the first faint body frame to full brightness on the actor crop.
- Shimmer: present or absent. Use the actor crop mean of blue minus red during the fade, and view a 6-frame strip.
- End state: the new model, its idle pose, and its facing.

### Score

- Each time pair matches when the ratio of the smaller to the larger is at least 0.9, or the difference is at most 2 capture frames.
- The shimmer and the nameplate state match only when both clients agree.
- The row is matched only when all four captures match.
- If the reference absent time shrinks on captures C and D, the gap is load time. The fixed 0.8 s in Kuluu is then the cause.
  Record that on fk50.113 and keep the row `different`, `needs-fix`.

## Row 2: selh model 3094 (kuluu-next-w7r7.116)

### Kuluu now

- No fix has landed. Commit 840ff5bb4 re-trialled 60 synmob rows. kuluu-next-w7r7.44 (closed) owned the first difference.
- Kuluu w167 (commit 974253dfe): mob engaged and stopped, `btl0` held 11.5 s, loop starts at 0.37, 2.88, 5.45, 7.96, 10.56 s.
  The period is about 2.5 s. The mob did not attack in that trace, so it has no `at00`.
- w7r7.44 also records a wing colour difference: bright white and pink with an orange edge in the reference, dull lavender in Kuluu.

### Stored reference half

- `docs/monster-family-tier2-paired-observations-20261206-survey-131d-w268.json`, group 764:
  "different, wing colour and btl0 length (w7r7.44)". The text gives `btl0` 5.14 s against Kuluu 1.25 s, and `at00` 2.15 against 2.10 s.
- Its method says attack clip lengths are start to finish. So 5.14 s is probably a `btl0` segment between attacks, not a loop period.
- The w268 trace (`build/survey-131d-w268`) is not on this host, and `artifact_store.py locate` does not list it.
- Coverage: no. Capture both clients fresh.

### Staging

- Server: the same local slot. Seed before any login, because it restarts the map:

```
python3 scripts/synthetic_provider.py local N synmob --zone 270 --model 3094
```

  `--dry-run` printed pool 990270 copied from pool 2385 with the 3094 model words, mob group 990270, and a map restart.
- Both clients: `!zone 270` (Cirdas Caverns). Raise the player HP as w265 did (HP mod 30000), so the player lives through melee.
- `!synmob` spawns one aggressive level 1 mob about 4 yalms east of the GM. Get its id from
  `python3 scripts/pair_drive.py state --path entities` (a Synmob entity). The Kuluu entity query may not answer; the id is the same on both sides.

### Capture

motion_trace on the mob id only, on both clients:

```
python3 scripts/motion_trace.py reference --port <ref port> install --ids <mob id> --max 8192
python3 scripts/motion_trace.py kuluu --socket <socket> start --ids <mob id> --capacity 8192
... phase ...
python3 scripts/motion_trace.py reference --port <ref port> read --out <evidence>/w7r7-116/ref-<phase>.json
python3 scripts/motion_trace.py kuluu --socket <socket> read --out <evidence>/w7r7-116/kul-<phase>.json
```

Phases:

1. Engaged, no attack (30 s). Within 10 s of the spawn, send
   `!exec local m=GetMobByID(<id>);m:setMobMod(xi.mobMod.NO_MOVE,1)`, then `!pos` the player 6 yalms away.
   Check in the trace that the mob holds `btl0`, not `idl0`. If it disengages, use 4 yalms.
2. Melee (30 s). `!pos` the player back beside the mob. Expect at least 5 `at00` starts on each client.
3. Death (25 s). `!exec GetMobByID(<id>):setHP(0)`.

Also take one frame burst (scale 1) of the mob in phase 1 for the wing colour.
Score that colour on the wing-colour Bead, not on this row.

### Measure

From each trace layer: `clip`, `extent`, `rate`, `speed`, the loop events, and `loops_completed`.

- Phase 1: the `btl0` loop period (time between loop starts) and the extent in frames.
- Phase 2: the `at00` length (start to finish), and the `btl0` segment length between two `at00` starts.
- Phase 3: the death clip, its length, and the time until the body is removed.

### Score

- Each period or length matches when the smaller over the larger is at least 0.9 (median of at least 5 samples).
- The clip names in each phase must be the same on both clients.
- The row is matched only when the model, the `btl0`, `at00` and death quantities, and the clip order all match.
- If the phase 1 periods differ, record both `extent` and `rate x speed` on w7r7.116. They show if the clip data or the playback rate differs.

## Row 3: distortion fan 0x22 (kuluu-next-fk50.31.6)

### Kuluu now

- The row was matched at commits 241f2c8e3 and 2a20e081e. Commit 006811287 set it back to `different` until Barfira and Meditate fit.
- Commit d76fc018d pins the comparison focal at 242.
- Kuluu-only check at focal 242 (w178, commit 953a8aa78):
  Aquaveil 4 to 10 fans, 82 to 144 px, offset (+4.6, +4.4); Barfira one `ds00` copy of 268x254 px; Meditate copies 86 to 134 px, up to 44 fans.

### Stored reference half

`docs/screen-distortion-paired-observations-20261221.json`, class `fan_0x22`:

- Copy width 75 to 135 px (Aquaveil, Meditate) and 200 to 257 px (Barfira), centred on the effect element.
- Pairs per frame: Barfira 1, Aquaveil 6 to 9, Meditate 20 to 39 (20, 39, 5, 29 over four kept frames).
- Offset: fan centre minus copy centre (+4..+5, -3..-5) px at the default camera.
- Timing: Barfira first kept frame 9.2 s after the send; Meditate 5.6 to 7.8 s and 11.4 s; Aquaveil about 5.3 s.
- The draw logs of that trial and of w178 are not on this host.
- Coverage: partial. The ages of the reference frames are not matched to Kuluu frames, and the focal was not pinned.
  Meditate 39 against 44 fans gives 0.886. The Barfira width depends on effect age. Capture both clients again.

### Recomp evidence

`f_100426f0` (`reference/xi-on-anything/generated/all/funcs_004.c`, near line 57190) draws one fan element.
Its vertex loops compute the element's projected bounding box. It then calls the draw once for the copy (return 0x10042AFC)
and once for the quad (return 0x10042CAC), and returns. There is no loop around the pair.
So the copy width is the projected bounding box of one fan element, and the pairs per frame equal the live fan elements drawn.

### Staging

- Server: shared. Use the leased reference and Kuluu survey characters. Zeruhn Mines: `!pos -107.3 -1.32 18.3 172` on both.
- Jobs: `!changejob WHM 99` for Aquaveil and Barfira. `!changejob SAM 99` for Meditate. Restore the jobs after the trial
  (the 2026-12-21 trial restored reference WHM99/WAR49 and Kuluu WAR99/WHM49).
- Kuluu camera pitch -0.359, distance 4.0, as in the stored trial. Then `pair_drive.py preflight --match-focal`.
- Reference: launched from `/Volumes/Kuluu/src/xi-ref-fog` with `FFXI_DRAWLOG=<abs path>` and `--reference-root`.
- Cast each spell or ability 3 times on both clients at once. Refill MP and reset recasts between casts.
  Barfire cannot be cast (the client spell list does not refresh after `!addspell`). Use Barfira.

### Capture

Fix capture ages after the send: 1.0, 2.0, 3.0, 4.0, 5.5, 7.0, 9.0 and 11.0 s.

- Reference: at each age create `<FFXI_DRAWLOG path>.go` for one draw-log frame. Keep the pairs with returns 0x10042AFC and 0x10042CAC.
  Also run `python3 scripts/reference_particle_census.py --port <ref port> --id <generator id>` every 0.5 s for the live element count.
- Kuluu: at the same ages, key-drive `{"query":"effect_draws"}` on the agent socket.
  Keep the elements of class `screen-copy`, with `rect_px`, shift, age and `phase_slot`.
- Send key-drive lines and queries on one connection (Beads memory `keydrive-burst-same-connection`).

### Measure

For each effect and each age:

- Fan count per frame (pairs on the reference, `screen-copy` elements on Kuluu).
- Copy width and height in px, median and range.
- Copy-to-fan offset in px.
- The first and last age with any fan.

### Score

- Fan count, copy width and offset each match when the smaller over the larger is at least 0.9, at the same age (median of the 3 casts).
- Offsets under 8 px match within 2 px.
- The first and last fan age match within 0.9, or within 0.5 s.
- The row is matched only when all three effects match.

## Cleanup

1. `!synmob off` on the slot. Restore the jobs of the shared characters with `!changejob`.
2. End each client with `python3 scripts/stop_client.py --key-drive <port>` or `--reference-port <port>`.
   Confirm that no client of your binary path remains in `host_capacity.running_clients()`.
3. `local N lock release` (restores the slot database), then `lease.py release --all`, then `host_capacity.py release --actor <actor>`.
4. Score each row with `scripts/scorecard_store.py set`, citing `artifacts/<actor>/...` and the Kuluu commit.

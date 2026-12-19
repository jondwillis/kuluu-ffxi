# Reference pin update procedure

This procedure moves the pinned reference to a newer upstream commit.
It generalizes the one-off [November 2026 update](reference-november-update.md).
The old pin stays the scoring baseline until the user decides to switch.

## Why a rebase does not work

Upstream moved to `ff-on-anything/xi-on-anything` and rewrote its history (2026-12).
Our pin `4cb22de` has no merge-base with upstream `main`.
Upstream `0635c00` has the same content as our base `1c14ce7`.
An update therefore re-applies our fork patches onto a new branch. It does not rebase.

## Procedure

1. **Candidate branch.** Clone upstream in a standalone clone (the `xi-ref-candidate` pattern).
   Do not touch the `reference/xi-on-anything` submodule. Branch from the upstream tag or commit to test.
2. **Re-apply fork patches.** Apply each fork patch as its own commit, so a failure names one patch.
   Take the patches from the old pin and from `scripts/reference-patches`.
3. **Protect the old pin.** Tag it `kuluu-pin-november`. Never force-push `kuluu-pin`.
4. **Build in its own root.** Keep the old build root (`build/reference-november`) unchanged.
   Fix layout breakages as they appear. At v0.4.28 these are known:
   - `meta/builds.json` is now `recomp/meta/builds.json`.
   - `tools/xi_mcp.py` is now `tools/debug/xi_mcp.py`.
   - Upstream has its own `pad`, `warp`, and `time` control commands. Check for name clashes with fork commands.
   Select the candidate with `scripts/run-reference.py --reference-root <candidate root>`. A launch without it stays on the pin.
   The launcher reads either metadata path, and `scripts/pair_drive.py` finds either `xi_mcp.py`.
   The candidate host lacks the `--pol-status` patch, so `run-reference.py --pol-status` refuses a candidate root.
5. **Record a candidate identity.** Add the new identity to `docs/parity-scorecard/_meta.json` with status `candidate`.
   Rows keep their identity. A candidate never moves a row.
6. **Verify guest addresses.** Each `PINS` table holds guest addresses for one pin.
   Verify every address with a readback probe before you add the new commit key.
   The tables are:
   - `scripts/reference_readback.py`
   - `scripts/reference_menu.py`
   - `scripts/reference_title_clips.py`
   - `scripts/reference_recast.py`
   - `scripts/reference_fishing_arrow_clock.py`
   - `scripts/reference_particle_census.py`
   - `scripts/motion_trace.py`
   - `scripts/transport_pose_sampler.py`
   - `scripts/reference_model_draws.py` (`BASE_PIN`)
   - the menu pin in `scripts/pair_state.py`
7. **Parity settings profile.** Upstream defaults change rendering.
   Launch the candidate with Overall Quality Classic, `fix_ps2=0`, and `aa=0`.
   `run-reference.py` applies this `candidate-classic` profile to a baseline launch of a root in the upstream layout.
   It also turns off every native mod in `mods.cfg`. The upstream `fx.txt` parser skips keys with digits,
   so `fix_ps2` goes through `FFXI_FX_FIX_PS2`.
8. **Calibration sweep.** Replay the stored goldens on the candidate and classify the drift (`kuluu-next-kva4.3`).
9. **User decision.** The user decides whether the candidate replaces the baseline.
10. **Advance the pin.** Only after the decision, change all of these in one change:
    - the submodule gitlink
    - the `.gitmodules` branch
    - `reference/baseline.json`
    - the pins in `scripts/reference-patches`
    - the identity in `docs/feature-census-discovery-audit.json`

The last change makes the pin newer than the discovery audit.
That fires the survey trigger "reference pin newer than the discovery audit" in `scripts/next_batch.py` (about lines 425-456).
Plan the re-survey before you advance.

## Evidence scope

Evidence recorded on the old pin stays scoped to that pin and game build.
Re-observe a scenario on the candidate before you rely on it there.
The fork's mirror remote is listed in [Kuluu hosts](hosts.md).

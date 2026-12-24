# Phase 2 plan, implement-8d80-w37 batch

Branch `implement-8d80-w37` (contains `implement-8d80-w31`). Nothing on it is compiled or tested.
Beads: vxne.8.10, vxne.8.12, yxn4.17, dwfc.5.5, dwfc.24, dwfc.5.6.1, f6s0.27.8.3, f6s0.27.5.2,
f6s0.31.12, 0v2r.4, f6s0.31.11 (all `kuluu-next-`).

## Two tests still to write before the builds

- 0v2r.4: add a mode 151 case in `kuluu-render-windows/src/hud/chat_panel.rs`, beside
  `event_narration_and_visitant_light_lines_draw_white`. 151 is in no `game_message_color` arm that
  was read; check the default arm first. Commit f1ee6b71d records that the reference logs do not draw
  modes 150 and 151, while the Bead observation says the lines draw in their mode's colour. Settle
  what to pin from that; record it on the Bead if they conflict.
- f6s0.31.11: add an install-gated test on the Riftworn Pyxis model meshes for the material property
  that the fix relies on. Find the fix commit first. If none names the property, record that on the
  Bead and write no test.
- One commit for each, with its Bead trailer. 09c45cf7b is on the hub and on local main, and is
  already an ancestor of this branch.

## Commands

Set `BEADS_ACTOR`. Use `FFXI_DAT_PATH=/Volumes/Kuluu/src/kuluu/build/game-installs/30261102_0` so
the real-DAT tests do not skip.

1. `python3 scripts/cargo.py check --workspace --tests`
2. `python3 scripts/cargo.py test -p ffxi-dat -p ffxi-event -p ffxi-proto -p ffxi-vocab -p kuluu-session -p kuluu-render-effects -p kuluu-render-gfx -p kuluu-render-ui -p kuluu-render-windows -p kuluu --lib -- menu_layout scheduler particle_gen generator race_data language_code text:: chocobo_racing 0x069 particle_sim routine_light zone_point_lights input_mode item_screen macro_editor software_keyboard chat_panel camera_collision gamepad_input text_input::chat text_input::macros text_input::phrase_picker`
3. `python3 scripts/cargo.py test -p ffxi-event -p kuluu-render --test chocobo_race_scene --test yahse_airborne_seed`
4. `python3 scripts/cargo.py clippy -p ffxi-dat -p ffxi-event -p ffxi-proto -p ffxi-vocab -p kuluu-session -p kuluu-render-effects -p kuluu-render-gfx -p kuluu-render-actors -p kuluu-render-ui -p kuluu-render-windows -p kuluu-render-world -p kuluu-render -p kuluu --all-targets -- -D warnings -A clippy::disallowed_methods`
5. `python3 scripts/check-source-shape.py`; `python3 scripts/ci_gate.py --for-diff` and its wasm line.
6. Add the new f6s0.31.11 test to step 2 or 3 by its crate.

## Live checks (one client build; --timing for dwfc rows)

Shared server:

1. vxne.8.10 and vxne.8.12, any zone, no GM fixture: the steps in both Bead notes. Stored reference
   frames are cited there. Restore Software Keyboard to Off.
2. yxn4.17, party pair, `!addtreasure 12448`, 1280x720: the Option box against
   `artifacts/survey-e1c4-xc/ref/ref1280-poolwin.png`; click and hover Done; Escape.
3. f6s0.31.12, zone 7: `RUST_LOG=chase_cam=trace`, `!pos -551 -4 -7.5 7`; read frames from `snap=true`.
4. dwfc.5.5, zone 250: rerun `artifacts/implement-8d80-w21/kazham/census.py`; br00 and br02 must each
   keep one element at every distance (br00 has life 0, so the flag does not end it).
5. f6s0.27.5.2 and 27.8.3, zone 70: stand in the grandstand box over slot second 359 with
   `RUST_LOG=kuluu_session=debug KULUU_TRACE_IN_IDS=0x032,0x034,0x00E,0x069`; see the 27.5.2 note.

Local server (synthetic provider):

6. dwfc.24, zone 16: stand (-276.5, 0.54, 277.7), look-rot 128, inject s2c 0x038 open then clos on
   `_0g1`; luma against `artifacts/implement-8d80-w15/door_open_ref_kuluu_dd26cdfaf.jpg`; zone out
   and back, and it must be dark.
7. dwfc.5.5, zone 283 (night): census sd03, `!pos -40 -4.4 38 283`, `-40 -4.4 100`, back to 38.
8. dwfc.5.6.1, zone 165: `!cs 32004 1`, particle_census elements for 45 s.
9. dwfc.5.6.1 regression, three matched rows whose models have auto-run haze generators:
   - "Monster family Bomb (La Theine Plateau Grenade 17195387, model 280): held idle, chase-run
     locomotion and arrival melee" (ROM/172/71.DAT `g0y1`).
   - "Summoned Fire Spirit draws its full flame effect" (model 8, ROM/97/58.DAT `dis0`).
   - "Monster family acuex (Acuex model 2570): model, idle and melee" (ROM/326/110.DAT `dst1`,
     synmob). Spare: Atomos model 2325 (ROM/250/54.DAT `g002`, `g003`).
   These now gain a haze they did not draw before. Compare with their stored reference frames.

## Open points, not changed

- dwfc.24: driven lights match static lights by FourCC only. Two doors with one light name would
  share an id, and a same-named static light elsewhere in the zone would be replaced.
- vxne.8.10: a hardware Enter in the macro editor commits and moves to the next line, and the
  keyboard stays open. Only the keyboard's own Enter closes it. The reference observation does not
  say which Enter was used.
- vxne.8.10: `paint_keys` builds 81 legend strings on each frame while the keyboard is open.
- vxne.8.12: `update_edit_window` now respawns the text spans of seven fields on each change.

## Review coverage

All `*.rs` hunks of `git diff implement-8d80-w4...implement-8d80-w31` were read. Not reviewed: the
`docs/` changes. Read but with APIs only partly looked up (let the compiler decide):
`ffxi-event/tests/chocobo_race_scene.rs`, the `particle_sim.rs` haze test and
`particle_sim/haze.rs`, and the new tests in `text_input/macros.rs`.

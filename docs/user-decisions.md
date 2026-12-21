# User decisions

Standing decisions from the user. Each entry gives the decision and the reason. Do not reopen one without new evidence.

## Parity and scoring

- **Survey decisions (2026-11-14).**
  - Target panel: match the reference in baseline. The reference shows the Locked tag and orange frame while engaged, so keep both.
    Remove only Kuluu's Engaged row, and keep it in an enhancement plugin only.
  - `R` is the compact-layout auto-run key. It engages only while the character already moves. Kuluu must not auto-run from rest, because the reference does not.
  - Window shape differences with the same rows, order, and placement are accepted within 0.9 (intentional tolerance).
  - Friend List is not host-only. The reference opens To List, Messages, and Online Stat. in game, so build it.
  - The reference draws the HP/MP/TP gauge at upper left while engaged (`ref-sh96`), so that gauge is baseline.
  - Scorecard rows carry `reason_class`: `needs-fix`, `intentional`, or `undecided`.
- **Logoff may land on the launcher.** After logoff, Kuluu may show the launcher's character selection or server screen, or the state the launcher redirects to on an error.
  The reference lobby main menu is not required. Score such rows `intentional` (`remaster-presentation`). See `kuluu-next-zdd.92`.

## Launcher

- Match capabilities and informational display first: expansions list, character creation and deletion steps, notices, and error displays.
  Visual-only launcher changes (layout, styling, staged presentation) are low priority and may be blocked.
- Do not enable reference annoyances such as the user agreement screen by default yet.
  The agreement is opt-in only: `KULUU_SHOW_AGREEMENT=1` or `run-client.py --show-agreement`.

## Input and graphics

- The mouse pointer baseline follows the pinned reference: OS arrow, with visibility following the game.
  The original animated `.ani` cursor set is not baseline, because the reference port stubs it out (`kuluu-next-lg9`).
- Graphics presets choose the kind of rendering only. They never change `fps_cap`, which is a host setting like vsync, window mode, and UI scale.
  The preset axes are reference faithfulness (Reference/Enhanced, `fk50.36`), graphical fidelity, and energy impact (measured cost).
  Work: `kuluu-next-ctw2.2`, measurement `ctw2.2.1`.

## Contextual menus and rows

- Use one contextual menu path. Separate "no target selected" and "target selected" implementations were called "pretty terrible engineering"; there "should only be one".
  Unify the contextual presenter, navigation, and input, with state-dependent actions. Match reference behavior with Kuluu shared styling.
- Drop per-row pills everywhere. Menus use modern Bevy menu rows with outlined labels, one soft focus bar, and a side pointer. Do not revive the superseded pill design.
  `menu_list::MenuListPlugin` (`kuluu-render-windows/src/hud/menu_list.rs`) owns shared row drawing. Features keep their semantic navigation and row-hit contracts.

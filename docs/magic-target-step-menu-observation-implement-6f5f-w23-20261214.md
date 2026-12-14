# Magic spell target step: menu windows, help and outcomes

Bead: kuluu-next-zdd.29.78. Follow-up of kuluu-next-zdd.29.76, which keeps the Abilities category page drawn during an ability target step.

## Identity and setup

- Reference: build/reference-november (game 30261102_0), baseline profile, launched with `scripts/run-reference.py --accept-agreement`, account svref1111, character Surveyref, West Ronfaure.
- Kuluu: worktree build of branch worktree-agent-a624490abe71b5b98 (merged 1a1f29a47), `run-client.py --menu-profile baseline`, account svnat1111, character Surveynat.
- Fixture: both characters RDM99/BLM49 with Cure learned. The reference character read job 0 at login, so one `!changejob RDM 99` was sent to it. Its original job rows were already unrecoverable (see the fixture notes in docs/trial-characters.json). No other fixture change, nothing to revert.
- Frames (not tracked): build/implement-6f5f-w23/r1..r5_ref.png and k2..k5_kuluu.png.

## Ordered inputs and observations

Inputs: `numpad -` (Commands), Down Down, Enter (Magic), Enter (White Magic), Enter (Cure), then Escape, or Enter Enter.

| State | Reference | Kuluu |
| --- | --- | --- |
| Spell list (Cure highlighted) | Spell list at lower left, Options box (Sort, Auto, Manual), MP Cost 8 and Next boxes, help "Restores target's HP. ..." | same |
| Target step | No menu window drawn: no Commands root, no Magic Spells category, no spell list. Help bar title "Cure", text "Select target of spell." Target window shows the player. Window state lists menuwind, mgcmenu and magic hidden. | same: no menu windows, same help, Target window shows the player (input mode sub_target) |
| Cancel (Escape) | Returns to the spell list, Cure highlighted, help text as before | same |
| Confirm (Enter on the self target) | Casting starts ("starts casting Cure on ..."); the menu returns to the Magic Spells category page with White Magic highlighted and help "View list of white magic."; Casting Time gauge shown | same |

## Conclusion

A spell target step draws no parent menu, unlike an ability target step (Pet Command > Stay keeps the Abilities page drawn). Kuluu already shows this, so `InputMode::ability_target_parent` correctly returns None for the Magic route and needs no change. Only its doc comment was updated to cite this record.

Unobserved: a spell with a non-self target (a party member or an enemy), and the Black Magic or Ninjutsu lists. Layout differences from window scale are within the 0.9 tolerance.

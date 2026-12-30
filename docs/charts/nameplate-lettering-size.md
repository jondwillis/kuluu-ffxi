# Name over an actor: lettering size charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Lettering size on screen and screen settings

Gap: `Name lettering size and sharpness at other window aspect ratios and at one device pixel per logical pixel`.

### Question

How does the client set the width, height and position of the name over an actor?
Which screen values enter, and does the horizontal scale follow the vertical one?

### Rule

- The name is a row of flat, screen-facing quads, one for each character of the sheet `font    fontshp`.
- Each quad is the glyph's texel width and height, multiplied by two separate factors and the distance factor `s`.
- In background-target pixels, one glyph texel is `bgWidth * 3 / 1280 * s` wide and `bgHeight * 3 / 1280 * s` high.
- The background target is then stretched to the whole window, with no letterbox.
- So on screen one texel is `windowWidth * 3 / 1280 * s` wide and `windowHeight * 3 / 1280 * s` high.
- The text is laid out on a virtual screen of about 426.67 by 426.67 units, stretched to the window.
- The horizontal scale follows the window width only. It does not follow the vertical scale, at any aspect ratio.
  Width to height per texel is `windowWidth / windowHeight`: 1.33 at 4:3, 1.78 at 16:9.
- The background resolution does not change the size on screen. It changes the sharpness.
- The menu (overlay) resolution and the 3D projection's aspect scale do not enter. Device pixel density does not enter.
- Glyphs are sampled with linear magnify and minify filters into the background target.
- The string is centred on the projected anchor: the start is minus half the summed advances. The draw shifts both axes by -0.5 pixel.
- The anchor is the actor position plus a per-actor height offset (`+0x8c0`), projected with the current world transforms.
- The draw is skipped when the anchor is outside depth 0 to 1, or about 100 pixels past the target's width or height.
- The string is cut at 36 bytes.

### Inputs

- Background resolution width and height. Window width and height.
- Glyph metrics from the font sheet. The distance factor `s` of the next section.

### Where it was read

- Draw: `f_10086210`. Width factor from `f_10015680`, height factor from `f_10015690`, constant `0x1032bde0` (3/1280).
- Glyph metrics: `f_101219a0`, `f_10120f10` (size is rectangle edge difference minus 1). Sheet name at `0x1036df54`.
- Projection: `f_100276f0`, viewport mapping `f_100278e0`.
- The two getters read `+0x18` and `+0x1a` of the object at `0x10457aac`. `f_10010d20` fills them from `f_10016560`
  and creates the background target with that size. Window size is `+0x10`, `+0x12`.
- End of frame in `f_10011a00`: `f_1000c0b0` draws the background target from its full size to the full window.
- Filters: name pass `f_100817f0`, texture stage 0 states 16 and 17 set to linear.

### Unknowns

- That the name pass draws into the background target was not traced through the task list.
  The draw compares viewport coordinates with the background size, and no other target fits that.
- The glyph cell sizes in the font sheet, so the cap height in pixels was not computed.
- The filter of the stretch from the background target to the window, and so the on-screen sharpness.
- What background resolution the reference host supplies on a given setup.
- Special icon codes (`0x8e` to `0xa8`, `0xaa`, `0xad`) have their own scale factors. They were not charted.

## Lettering size with distance, past 10 yalms and during the target pulse

Gap: `Another player's name during the target pulse, and lettering past 10 yalms`.
The pulse half is in [the pulse chart](nameplate-target-pulse.md): players and NPCs use the same code.

### Question

At which distance does a name start to shrink, where does it stop, and at which distance does it disappear?

### Rule

- The distance that counts is `d`, the camera's view depth to the name anchor, in yalms. It is not the player's distance to the actor.
- The client takes the integer part of `4096 * z`, where `z` is the anchor's projected depth, from 0 to 1.
- Call it `D`. The factor is `s = 1` below 4020, and `(4100 - D) / 80` from 4020 up. It scales width, height and spacing.
- With near plane 0.1 and far plane 65535, this is about `s = min(1, 0.05 + 5.12 / d)`, in steps of 1/80.
- Full size holds to about 5.4 yalms. Then: 10 yalms 0.56, 20 yalms 0.31, 50 yalms 0.16, 100 yalms 0.11.
- The size stops near 0.06 far away. There is no other lower limit.
- This depth rule never hides a name: `D` cannot pass 4096, and the hide test needs more than 4100.
- A name is not drawn when its anchor is behind the camera, less than 1 yalm deep, or past the far plane.
- The factor does not change the opacity. It does not read the actor kind, so players and NPCs shrink alike.
- A one-draw flag (actor `+0x88` bit `0x400`) forces `s = 1` and is then cleared. The pulse flag (bit `0x4`) does not.
  The next section tells which names get it.

### Inputs

- View depth of the anchor. Near and far planes of the current projection.

### Where it was read

- `f_100830c0`: thresholds at `0x103591d4` (4020) and `0x103591d8` (4100).
- Depth: `f_10082fb0`, view matrix `+0x94`, projection `+0x154`, scale `0x1032e3d8` (4096.0).
- Name draw: `f_100d0510` passes the factor as the scale of `f_10086210`.
- Projection: `f_100153d0` sets near 0.1 and far 65535; `f_10015490` builds it through `f_102d99f6`.
- The camera update `f_10250f30` replaces only the two focal scales of that matrix.

### Unknowns

- The near and far planes in play. A second setter, `f_10015430`, has no direct caller.
  The distances above follow the near plane: a different value moves all of them in proportion.
- The name pass also skips an actor whose `+0x8c` value is below 0. What writes it was not followed.
- The distance at which the server or the client stops keeping the actor at all.

## Names that keep full size

Scenario: `Name over a sub-target candidate at 20.2 to 21.2 yalms and at 21.6 yalms, against the same name with no cursor`.

### Question

Which state gives a distant name the near size, which actors does it cover, and when does it end?

### Rule

- A marked actor's name is drawn with `s = 1` in place of the distance factor. This is the size that every name has within about 5.4 yalms.
- The mark holds for one draw. The client sets it again on each frame, so the size changes at once in both directions, with no transition.
- These actors are marked:
  - The candidate of the sub-target arrow, while a command waits for its target and the arrow is not red. Blue and yellow both count.
  - The member on the row of a `<stpt>` or `<stal>` cursor, while the row marker is not red.
  - Each actor inside the circle of a pending area spell, with Area Display ON.
    The circle test uses its own radius and a height gap of 8 yalms. It does not read the arrow's colour.
- A main target alone is never marked. The main target's name also stays small while the candidate is another actor.
- The mark reads no actor kind: players, NPCs, monsters and the player's own character use the same code.
- The mark reads no command kind. Each command only supplies the range record that colours the arrow.
  A command without a range record never colours the arrow red, so its candidate is marked at every distance.
- With Config > Target Expressions OFF no name is marked.
- Confirm, cancel, a move of the cursor and a step out of range end the mark.
- The factor scales every glyph quad of the string: the letters, their outline, and the icons such as the "?".
  It also scales the second string that is drawn with the name.
- The anchor does not change. It is projected before the factor applies, so the height above the head stays.
- The tests that hide a name run first. The mark does not show a name that is not drawn.
- The same writes set bit `0x200`, which keeps the brightness pulse of the actor's model going. See "Model pulse" below.

### Observed

- Stored reference frames, `/ma "Cure"`, 1280x720, West Ronfaure, two players:
  `<st>` at 20.2, 20.45 and 21.2 yalms and `<stpt>` at 21.2 yalms draw the name at full size. The "?" grows by the same factor.
  `<st>` at 21.6 yalms, and no cursor at 20.2 and 21.2 yalms, draw the distance size. A plain main target does too.
- The lasting model pulse needs the sub-target cursor and Target Expressions ON, also on an NPC and a monster
  (`docs/target-expressions-and-font-colour-paired-observations-implement-0e8f-w68-20261224.json`).
  An area spell pulses the members in its circle (`docs/area-cursor-monster-pulse-paired-observations-20261208.json`).
- Read from code only, for the name size: Target Expressions OFF, Area Display OFF, area members, NPC and monster candidates, and commands other than Cure.

### Where it was read

- Flag use and clear: `f_100d0510`, after the name colour call and before both text draws (`f_10086210`, `f_10086900`).
- Three writers set bits `0x600` of actor `+0x88`. A search for uses of `+0x88` found no other.
  - `f_10151770`, the draw of the Target window: needs its sub-target arrow (`+0xb8`) and a colour other than `0xe0d04040`.
    `f_10151660` shows that arrow while the target object has a pending pick (`+0xc4`). `f_1015aa10` sets the pick; `f_1015a5c0` clears it.
  - `f_102038c0`, the party row marker: needs an open party cursor (target object `+0x59`) and a colour other than `0xe0d04040`.
  - `f_1008f360`, called from the actor update `f_1008f740` for the circle (`f_1008f2f0`): needs area kind 2.
    Radius `f_1009aec0`, height gap squared `0x1032b98c` (64.0), member test `f_1008f500`.
- The Target window's draw returns before the mark while its field `+0x65` is set. The window then shows a fixed text.
  Three places set it: a fishing fight (`f_10088bd0`, text "Fish"), an event that writes the window's text (`f_100b0a00`, opcode `0xb4` case 2),
  and the job change menu (`f_1024db60`). `f_10151ee0` and `f_1024dcb0` clear it. No command cursor is expected in these states (inferred).
- Range colour: `f_10151b70` and `f_10151be0` (`docs/sub-target-range-colour-research-implement-d433-w345-20261228.md`).
- Switches: `f_10194e60(7)` reads bit 7 of option `0x99`, Target Expressions, where set is OFF.
  `f_101598c0` reads option `0xc0`, Area Display.

### Unknowns

- Which actors area kinds other than 2 cover. They mark nobody.

## Model pulse

Scenario: `Model of a sub-target candidate, a <stpt> row member and an area member, in and out of range`.

### Question

Which states start the brightness pulse of an actor's model, and when does it stop?

### Rule

- Two causes start the pulse. The mark of the section above is one. It keeps the pulse going for as long as it is set.
- The other cause is selection. An actor that becomes the target pulses three times, then stops.
  While a command waits for its target, the arrow's candidate is that target. The arrow's colour and Target Expressions are not read.
- The member on a `<stpt>` or `<stal>` row is not the target, so only the mark pulses it.
- Each actor has one pulse. The cursor's candidate inside an area circle gets one pulse, not one for each cause.
  Its phase starts when it becomes the candidate, and a later mark does not restart it.
- One pulse lasts 40 units of the frame time, which counts sixtieths of a second (0.67 s). It rises for one half and falls for the other.
  In the recorded series one pulse takes 0.72 s.
- When the mark ends, the pulse runs on to the end of its count: at most three pulses.

### Observed

- Stored reference series, `/ma "Cure" <stpt>`, 24 frames a step over about 10 s
  (`artifacts/implement-2d89/s56/checks/markpulse/`). Mean luminance of the member's trunk:
  26 to 57 at 20.2 yalms, 33 to 65 at 21.2 yalms, 35 to 36 at 21.6 yalms under a red marker.
- Stored reference frames, `/ma "Cure" <st>` at 21.6 yalms under a red arrow, about 1.6 s after the last cursor key
  (`artifacts/implement-2d89/s56/checks/subtarget/`):
  88.7 with the cursor and 79.4 without it. At 21.2 yalms the pair is 87.9 and 76.2. The name stays small at 21.6 yalms.
- Reference series of the same red candidate, trunk luminance against seconds from the first frame
  (`artifacts/implement-2d89/s56/checks/g198_candname/`): 55 at 0.0, 67 at 0.2, 49 at 0.4, 46 at 0.6, 64 at 0.8, 58 at 1.0, 40 at 1.2,
  then flat at 42 to the end of 6 s. A 0.72 s triangle fits it, with a cycle end at 1.25 s.
  The first frame came about 0.9 s after the last cursor key (from the script's waits), so the end is near the third cycle's.
- In the same record, series at 20.2 yalms fit a period of 0.72 s for `<st>` and `<stpt>` and keep pulsing for 6 s.
  Under a red `<stpt>` marker the model is flat.
- With Target Expressions OFF, the first two frames read 40 and 44 (at 0.0 and 1.0 s) and the later ones 33.
  This agrees with a selection pulse that does not read the option. Kuluu draws none there.
- With Target Expressions OFF, the model was flat from 2.5 s after the cursor opened in an older record
  (`docs/config-targeting-paired-observations-20261202.json`, case A). Three pulses take about 2 s.
- Read from code only: the pulses of a newly selected main target, the run-on after the mark, and Area Display OFF.

### Where it was read

- Pulse: `f_100cb4e0` from `0x100cb965`. Actor `+0x844` holds the time left, `+0x840` bits `0x6000000` the count, bit `0x4` "already started".
- Both causes read and write that one timer and count, so an actor cannot run two pulses.
- The target test there calls `f_101592c0`, entry 0 of the target object `0x10579924`. During a command cursor that entry holds the candidate:
  `f_1015aa10` saves the main target in entry 1, `f_10159110` writes the candidate.

### Unknowns

- The pulse of a new main target, in play.
- Whether an area member other than the caster pulses at 8 yalms. The first series had Area Display OFF: no ring was drawn.

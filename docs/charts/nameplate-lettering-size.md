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
- What sets the one-draw full-size flag (`+0x88` bit `0x400`), and so which names keep full size.
- The name pass also skips an actor whose `+0x8c` value is below 0. What writes it was not followed.
- The distance at which the server or the client stops keeping the actor at all.

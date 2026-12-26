# Level-up presentation: hold time and observer pan

Static research of the November baseline executable, checked against paired trials.
Kuluu implements the hold from this specification. It does not transcribe recomp output.

## Identities

- Executable: `FFXiMain.retail.dll`, sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Reference pin: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, generated November recomp.
- Paired trials: `docs/landed-check-impl-lvl-w22-20261205.json` (runs 1 to 4),
  `docs/zm81.6-paired-audio-observations-20261201.json`, and
  `docs/retrial-vxne4-vxne6-zm816-paired-observations-20261202.json`.
- Mixer law: `docs/se-mixer-reference-observations-20261201.md`.

## Hold time

Observed (w22, runs 2 to 4, two WAR 30 characters levelled by one server command):

- The cues, the gold banner, and the "attains level" chat line start together.
- They start 10.40, 10.48, and 10.41 s after the s2c 0x02D burst arrives.
- The "gains N experience points" line appears about 2 s after the burst.

Static rule (message manager, executable addresses for the research record only):

- The 0x029 and 0x02D handlers (`0x1009e8d0`, `0x1009eb10`) queue battle message 9 to a message manager.
  They do not present it at once. Messages 11, 45, 50, 719, 811, and 813 take the same path.
- The per-frame manager update (`0x100c33d0`, then `0x100c3480`) runs a timer per queued entry.
  The timer counts 60 Hz ticks.
- The 0x02D handler stores `ActIndexCas` and `ActIndexTar`. The queue entry keeps both
  (`0x100c3060`: target index at entry `+0x48`, caster index at `+0x4a`).
- On the first update, the manager reads the entry's message number.
  For 1, 9, 11, 50, 719, 811, and 813, it looks up the entry's target actor (`ActIndexTar`).
  If the target exists, the entry waits 600 ticks (10 s). If not, it waits 60 ticks (1 s).
  Other entries, such as message 45, wait 0 ticks.
- While the 600-tick wait runs, the manager looks up the target again each frame:
  - When the target disappears, the entry releases at once.
  - When the target's state word (actor `+0x170`) is 2 or 3, the remaining wait becomes 60 ticks from that frame.
    The word is a copy of the wire `server_status`; 3 is a K.O. or a defeat.
- On release, the manager starts the caster's level-up effect routine `main` (ROM/13/35.DAT).
  It then posts the chat line. The cues come from that routine, so the sound, banner, and line start together.

Kuluu contract:

- Hold the level-up chat line and the level-up event together from receipt.
- Hold the lines of messages 1, 11, 50, 719, 811, and 813 by the same rule. This rests on the
  static rule; only message 9 is observed (`kuluu-next-zm81.35.2`).
- Key the wait on the packet target (`UniqueNoTar`), and play the presentation on the leveller.
- Hold 10 s when the target is a present entity, and 1 s when it is not.
- Hold 1 s from the moment the target's `server_status` is 2 or 3, whether before or during the wait.
- Release at once when a held target despawns or the zone changes.
- Hold each entry by itself, and release entries in arrival order.

## Kill-triggered early release

Observed (paired two-character Combo kill, 2026-12-20, West Ronfaure 100, MNK 6 party,
Tunnel Worm; `artifacts/parity-o9ra1-combo-20261220`, bead `kuluu-next-zm81.35.1`):

- The reference prints the defeat line at 2.99 s after the trigger.
- The reference starts the banner and both "attains level" lines at 4.0 to 4.8 s.
  The wait is about 1 s, not 10 s.
- Kuluu starts the banner and both lines 10 s after the message, as `PRESENT_HOLD` does.
- In `!givexp` trials the reference still waits 10.4 s.

Cause (static research, 2026-12-21, kuluu-next-zm81.35.1):

- LSB sends the LevelUp 0x02D with `UniqueNoCas` = leveller and `UniqueNoTar` = killed mob
  (`charutils.cpp` `AddExperiencePoints`). `!givexp` sends both fields as the leveller.
- The wait lookup reads the packet target (`0x100c3480`). The defeated mob has `server_status` 3,
  so the wait drops to 60 ticks. The living `!givexp` leveller keeps the 600-tick wait.
- The effect still plays on the leveller.

Uncertainty:

- The meaning of `server_status` 2 is not established. The reference treats it as 3.
- The observed 10.4 s is about 0.4 s longer than 600 ticks. The cause is not reconciled.
  Candidates are the sequencer submit step and the tick clock.
- Kuluu implements message 9 only. The other queued messages are not observed.

## Body glow

Observed (paired Combo kill, `artifacts/parity-o9ra1-combo-20261220`, `inspect/ref_body_sheet.png`):

- A blue-white glow covers the levelling character's body from about 0.17 s to 1.7 s after the banner starts.

Static rule (pinned recomp 4cb22de, game 30261102_0; addresses for the research record only, bead `kuluu-next-o9ra.1`):

- The stage dispatch indexes jump table `0x1005DC1C` with opcode minus 2.
  Opcode 0x43 goes to `0x1005bb38`, 0x46 to `0x1005b22b`, and 0x54 to `0x1005bc28`.
- ROM/13/35.DAT `main` uses these stages, in 1/60 s ticks. A stage's delay word sets the wait before the next
  stage, so t is the sum of the earlier delays (DAT read 2026-12-26; the reference colour and V trace agrees):
  - t=1: 0x46, 0 ticks, colour bytes `80 80 80 00`.
  - t=10: 0x43, 90 ticks, f32 `0x3EFFFFFA` (0.5).
  - t=10: 0x54, 90 ticks, texture `hit3`, extra dword 0x48.
  - t=10: 0x46, 20 ticks, colour bytes `80 63 47 80`.
  - t=70: 0x46, 30 ticks, colour bytes `80 80 80 00`.
- 0x54 attaches an overlay texture to the actor for its ticks. At the end it removes the texture only if it is still its own.
- 0x46 moves the overlay colour (a D3DCOLOR, B G R A bytes) per channel to its value, truncating. 0 ticks sets it at once.
- 0x43 moves the overlay V offset to its f32, wrapped with `fmod 2.0`; 0x42 does the same for U.
  0 ticks sets the offset to the value at once. Nothing else resets the offset.
  Corrected 2026-12-24 from docs/overlay-scroll-restart-paired-implement-084c-w110-20261224.json:
  `main` also holds a 0x43 stage with 0 ticks and f32 0.0 before the 90-tick move, which the list
  above omits. It restarts the scroll on every level-up.
- A resting actor has no overlay texture, colour 0, and offset 0.
- While a texture is attached, each body mesh is drawn again: unlit, no depth write, additive (`SRCALPHA`, `ONE`).
  - Texture coordinates come from the world-space normal, not the view-space normal (see Draw states). The sampler wraps.
  - Stage 0 is `MODULATE2X(texture, diffuse)`. Stage 1 is `MODULATE2X(current, TFACTOR)`, where TFACTOR is the overlay colour.
  - So `src = sat(sat(2 T) 2 F)`, and the frame buffer gains `src.rgb * src.a`.

Draw states (static, pinned recomp 4cb22de, game 30261102_0, bead `kuluu-next-o9ra.1` r55; addresses for the research record only):

- The actor draw prepares the overlay at `0x100d6e94`. It reads the actor's overlay colour, U and V offsets and texture (actor `+0x74c`, `+0x73c`, `+0x740`, `+0x750`).
- The body mesh draw (`f_1002dc10`) draws each skinned mesh again after its normal draw (`0x1002e7f0` to `0x1002e923`). Setup is `f_10025c40`, restore is `f_10025f70`.
- Vertex input is the skinned declaration at `0x10351628`: stream 0 position, stream 1 normal, stream 2 one UV pair. It has no diffuse element, so diffuse is white, alpha 1.
- Render states: LIGHTING 0, ZWRITEENABLE 0, ALPHABLENDENABLE 1, SRCBLEND `SRCALPHA`, DESTBLEND `ONE`, ALPHAFUNC `ALWAYS`.
  ZENABLE, ZFUNC, ALPHATESTENABLE and BLENDOP are not set by the overlay and stay as the body draw left them.
  The game sets ZFUNC only to `LESSEQUAL` and BLENDOP mostly to `ADD`; the live values were not read.
- Stage 0: COLOROP `MODULATE2X`(TEXTURE, DIFFUSE), ALPHAOP `MODULATE2X`(TEXTURE, DIFFUSE), ADDRESSU and ADDRESSV `WRAP`.
- Stage 1: COLOROP `MODULATE2X`(CURRENT, TFACTOR), ALPHAOP `MODULATE2X`(CURRENT, TFACTOR). Stage 2: COLOROP and ALPHAOP `DISABLE`.
- TEXTUREFACTOR is the actor overlay colour as stored, a D3DCOLOR with no scaling.
- Stage 0 TEXCOORDINDEX is `CAMERASPACENORMAL`, TEXTURETRANSFORMFLAGS `COUNT2`. The texture matrix is `R * S(0.5) * T(0.5) * T(offU, offV)`.
  R is the rotation of the inverse view matrix (camera `+0x294`). So the stage samples the world-space normal: `uv = n_world.xy * 0.5 + 0.5 + offset`.
  In Kuluu's world axes (render y negated) that is `uv = n.xy * (0.5, -0.5) + 0.5 + offset` with `n` the world normal.
- WRAP0 is set to 7 while the overlay draws, unless one of two global flags is set. It affects only interpolation of texture coordinates across the wrap seam.
- The texture is the IMG chunk `hit3` (image `hit10   hit101`): DXT3, 128x128, one level in the file. DXT3 alpha is explicit 4-bit and not premultiplied.
  The image is a 4x4 atlas of puffs and rings. Mean alpha is 8/255, maximum 102/255. Mean colour is light blue (171, 171, 215).
- No per-frame animation comes from the 0x54 stage. Its update only counts down its ticks. Colour changes come from 0x46, texture scroll from 0x43.
- The 0x54 record dword 0x48 goes to actor `+0x730`. The actor constructor already sets `+0x730` to 0x48, so the level-up does not change it.

Uncertainty:

- Whether the reference texture gets mip levels at creation is not established. The file holds one level.
- ZENABLE, ALPHATESTENABLE and BLENDOP at the overlay draw are inherited and not read live.

Kuluu live check (2026-12-21, kuluu-next-o9ra.1, build/implement-846d-w43/givexp2, givexp3 and kill6):

- The glow plays for about 1.5 s with the banner, on the leveller, after a !givexp level-up and after a Combo kill.
- It is weaker than the reference: thin blue-white streaks on the folds, not the broad blue sheen of `inspect/ref_body_sheet.png`.
- The chunk with id `hit3` in ROM/0/0.DAT holds the image `hit10   hit101` (128x128). Its mean alpha is low.
- The images named `hit3    hit30`, `hit31` and `hit32` are in chunks `hit9`, `hit8` and `hi29`. Their mean alpha is about twice as high.
- Next check: establish in the reference which image the 0x54 lookup returns, by chunk id or by image name.

## Observer pan of the other character's cue

w22 run 3 (mirror geometry): the reference plays the other character's se012094 at -242 at pan +4444 (byte 92).
Kuluu plays it at -262 at pan -3809 (byte 39). The sign is mirrored, as the geometry requires.

- Both clients use volume index 118. Both levels come from the pan law at their pan byte: h(118, 92) = -242 and h(118, 39) = -262.
- The pan byte scales by the focal length Q, as `docs/se-mixer-reference-observations-20261201.md` gives.
- The reference pans in runs 1 and 3 fit Q of about 389 to 402. This is not the default focal of 350.
  The reference character's saved zoom (`cnf.dat` slot 0x49) was not read back.
- The Kuluu pans fit Q of about 331 to 336, near the 60 degree field of view of a saved graphics profile.
- So the formula agrees. The difference comes from unpaired camera zoom, not from the mixer.

Next check: a mirror-geometry pairing with the reference focal read back and the Kuluu field of view set to match.
At focal 395 the expected bytes are 92 and its mirror 35, at -242.

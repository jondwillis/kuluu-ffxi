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

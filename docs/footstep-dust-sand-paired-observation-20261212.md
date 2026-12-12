# Footstep dust on sand: paired observation (kuluu-next-wzep)

Observed 2026-12-12 for kuluu-next-vdua. Reference pin 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2, game install 30261102_0,
baseline profile, 1280x720. Kuluu commit bf8422ef1. Host MacBookPro. Zone South Gustaberg, start `!pos 580 2.5 -325 107`, run forward
(numpad8) about 3 s on foot, Config Footstep Effects option 0x3f (0 = ON, 1 = OFF).

## Reference behavior
- Sand, Footstep Effects ON: each foot contact spawns one soft, pale tan dust puff at the planted foot. It is translucent and
  roughly foot-sized (about one to one and a half foot lengths wide), sits at ground level behind the heel, fades out within a few
  frames at 35 fps (about 0.1 to 0.3 s), and does not drift far. One puff per step, alternating feet. Colour tracks the sand, lighter than the ground.
- Sand, Footstep Effects OFF: no puffs. Walking and shadow are otherwise identical.
- Grass, Footstep Effects ON: no puff.
- Capture rates: sand ON 35 fps, sand OFF 24 fps, grass ON 19 fps. Host load was high, so cadence varies.
- Static lead only: the generator tag `fmrk` is read by the actor movement-effect routine. Effect data was not decoded.

## Kuluu behavior
- Kuluu draws only the water ripple from the footstep directory (`kuluu-render/src/water_ripple.rs`). It has no dust puff.
- The Footstep Effects switch is not bound (documented in that file).
- Sand run (same start, same key): character moved x 580 to 595, no puff visible at the feet in 85 per-request frames.
- Kuluu OFF run not captured: the switch is unconsumed, so OFF equals ON by source.
- Burst capture (`capture_burst`) returned black frames and failed the gap verdict. The window readback in that mode is unreliable
  here. Frames came from per-request screenshots (about 12 fps). Key-drive keys sent on a second connection are ignored while a
  capture holds the listener (see memory keydrive-burst-same-connection), so the key went on the capture's own connection.

## Reason class
- Sand dust puff per step: needs-fix. Footstep Effects ON/OFF binding: needs-fix.
- Non-sand surfaces: only grass observed as negative. Stone, other terrain types: unsurveyed.

## Uncertain
- Exact lifetime, scale and colour values, and which surface classes produce puffs, need the effect data decoded.
- Evidence (not in Git): artifacts/footstep-effects-onoff-20261127 (ref-sand-on, ref-sand-off, ref-grass-on, kuluu-sand-on, contact sheets).

# Nearest-target cull window (kuluu-next-7m8.13.7)

Rule, from the kuluu-next-7m8.13.3 cull sweeps and the two Ctrl+Y gate poses.

- The reference picks among actors its renderer drew this frame. Its draw window is asymmetric:
  about +90 degrees from the eye on the screen-right side, and about -45 degrees on the screen-left side.
- The other tests are unchanged: front half-plane of the player, distance under 50 yalms, nearest wins.
- Kuluu used a symmetric camera frustum, so an actor 22 yalms to the right of the camera was culled.

Kuluu now accepts an actor on the screen-right side of the camera plane (view depth >= 0) even outside the frustum.
The left side keeps the frustum test.

Trial (Kuluu only, debug build at the fix, character Shadenative, West Ronfaure):
- Pose x -126, vertical -62, z 273, heading 0: Ctrl+Y selected Goblin Footprint (24 yalms, to the side).
  The reference selected the same actor (kuluu-next-6vlq).
- Pose x -148.8, vertical -60, z 259.8, heading 169 (turned by key): Ctrl+Y selected Colmaie, as the reference did at 194.

Not measured: a fresh paired heading sweep. The host was loaded; the stored sweeps set the window.
The right-side limit of +90 degrees is the reference's widescreen projection and may be a host artifact (reason class undecided).

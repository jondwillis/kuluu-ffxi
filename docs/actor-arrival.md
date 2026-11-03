# Actor arrival

`DatOverlayPlugin` owns the ordered actor loading systems. A look completes CPU preparation before staged texture uploads begin. Publication waits for every required image and mesh in the render world.

`PendingActorSpawn` retains the complete prepared look and its asset handles during that wait. The previous render root stays visible until replacement publication. A newer look request cancels every pending stage for that entity. Owner changes and despawns cancel pending work before publication.

All children use the ordinary depth-writing, alpha-tested material at publication. Baseline instances start with opacity and reveal equal to one. No arrival alpha blend or backface policy substitutes for asset readiness. Material preparation uses the same pipeline layout and shared skin buffers for every part.

`enhanced_actor_arrival` explicitly selects the optional reveal. Its `MorphIn` timer changes reveal coverage while retaining the ordinary material. Completion restores reveal coverage only. Cutscene `TRANSPAR` owns opacity independently. Authored particle generators retain their own timing and blending.

## Observed scope

The November 3 capture used reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e` and game DLL SHA-256 `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.

The launcher baseline profile, retail DATs, empty overrides and disabled rendering enhancements were verified at 1280×720. Bounded draw logging recorded state without changing game or DAT policy. The instrumentation was subsequently removed.

During cold Readability arrival, the matched model draw set changed from zero to all 54 calls in one frame. These calls retained disabled alpha blending, enabled depth tests and writes, and no culling. The rendered back-facing head did not expose its face through its hair. The native alpha-blended arrival reproduced that defect before this correction.

The Home Point capture exercised a non-humanoid model with authored additive generators. Its generated geometry remains separate from ordinary mesh arrival.

Equipment changes also switched all matched raw model calls together. The final image showed a short whole-actor transition despite opaque raw mesh states. That presentation requires separate investigation. This contract does not claim matched equipment-transition timing, final compositing, or all DAT rendering behavior.

Local capture provenance and images are under `artifacts/actor-arrival-20261103`. Screenshot times describe host requests rather than exact render-frame timestamps.

# Actor arrival

`DatOverlayPlugin` owns the ordered actor loading systems. A look completes CPU preparation before staged texture uploads begin. Publication waits for every required image and mesh in the render world.

`PendingActorSpawn` retains the complete prepared look and its asset handles during that wait. The previous render root stays visible until replacement publication. A newer look request cancels every pending stage for that entity. Owner changes and despawns cancel pending work before publication.

All children use the ordinary depth-writing, alpha-tested material at publication. Instances start with opacity and reveal equal to one. No arrival alpha blend or backface policy substitutes for asset readiness. Material preparation uses the same pipeline layout and shared skin buffers for every part.

Publication writes `ActorLookPublished` after the root and its parts spawn. `ActorArrivalPlugins` holds the two exclusive arrival owners. Each publication cancels the previous arrival effect on that wire entity and starts one owner. Without either plugin, a published look draws opaque.

`BaselineActorFadePlugin` owns arrival unless the enhanced owner is selected. It presents the observed composite ramp below as a per-actor depth prepass. Each part gets a depth-only child draw, then draws blended where its surface is nearest. A render-world pass sorts all draws of one actor at its root position, depth draws first. They sort after the blended zone tiles and before the ground shadows (`ACTOR_COMPOSITE_SORT_BIAS`), so the actor hides the shadow behind it. The translucent own body (GM hide or Invisible) sorts after every generator element instead (`HIDDEN_BODY_SORT_BIAS`), and its silhouette shadow sorts after it. The part's instance `composite_gain` carries the doubled composite vertex alpha. The publication frame uses vertex alpha 8, and each 1/30 s of elapsed time adds 8. After 15 steps the parts return to the opaque material and the depth draws despawn. Removal, replacement, and wire despawn perform the same cleanup.

An actor whose model lists outline copies (kind `0x5E`) does not blend. Its parts keep the opaque material until the alpha is 0, and the outline pass mixes the sharp body over the reduced one ([rule](outlined-actor-fade-rule-implement-084c-w67-20261224.json)).

A routine colour at alpha 0 also despawns the depth draws. When the colour rises again, the fade is inserted again with its clock kept, which rebuilds them.
A cutscene `TRANSPAR` at opacity 0 does the same. The reference stores that alpha in the same actor colour and skips the body draw at 0, so the actor writes no depth ([reading](event-hidden-actor-depth-implement-2d89-w39-20261228.json)).

This approximation differs from an intermediate target. The reference also writes the actor's depth to the scene depth surface (docs/actor-fade-draw-order-implement-1462-w47-20261222.json). Other transparent draws order against the actor as one unit. Coplanar surfaces of one actor can blend twice. The second first-frame composite is not implemented. The ramp follows elapsed time, not counted frames; the reference basis is unresolved at other frame rates.

`EnhancedActorArrivalPlugin` owns arrival while it is present and `enhanced_actor_arrival` is set. Its `MorphIn` timer changes reveal coverage while retaining the ordinary material. Completion restores reveal coverage only. Cutscene `TRANSPAR` owns opacity independently. Authored particle generators retain their own timing and blending.

## Observed scope

The November 3 capture used reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e` and game DLL SHA-256 `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.

The launcher baseline profile, retail DATs, empty overrides and disabled rendering enhancements were verified at 1280×720. Bounded draw logging recorded state without changing game or DAT policy. The instrumentation was subsequently removed.

During cold Readability arrival, the matched model draw set changed from zero to all 54 calls in one frame. These calls retained disabled alpha blending, enabled depth tests and writes, and no culling. The rendered back-facing head did not expose its face through its hair. The native alpha-blended arrival reproduced that defect before this correction.

During the first 15 observed actor frames, those opaque meshes target an actor intermediate surface. A full-screen quad fades the finished image into the scene. Composite vertex alpha advances from 8 to 120 in increments of 8, with doubled modulation and source-alpha blending. The next frame draws the actor directly into the scene. This resolves self-occlusion before applying appearance opacity.

The saved draw logs contain two scene-target composites on the first frame of each fully captured fade, then one per frame. This occurs in cold frames 531–545 and warm frames 527–541, 954–968, and 1119–1133. Both first-frame calls use vertex alpha 8. These are draw submissions, not proof that both contributions survive in the final image. The logger's `stack` field scans guest memory for plausible return addresses; it does not establish a validated call path.

In cold frame 531 and warm frame 527, no intermediate-target draw separates the two composites. Replacement frames 954 and 1119 contain two intervening draws to that target, using a texture outside the matched actor's six-texture set. Those frames therefore cannot establish an unchanged source image between composites. The logs omit clears and copies. Record target mutations, presentation boundaries, and actor identity before choosing an effective opacity curve or assigning both composites to one actor.

The Home Point capture exercised a non-humanoid model with authored additive generators. Its generated geometry remains separate from ordinary mesh arrival.

Equipment changes also switched all matched raw model calls together and repeated the same composited fade. The observed replacement was absent for 26 or 23 frames before the complete new draw set appeared.

The native baseline approximates the whole-actor compositor as described above. Matched startup and equipment-transition presentation remain open fidelity acceptance. This contract does not claim matched transition timing or all DAT rendering behavior.

Native replacement also retains the previous render root while the new look becomes ready. The recorded reference replacement instead contains an interval without matched actor draws. Retaining the previous look is therefore not established baseline fidelity. A compositor must define this handoff separately from atomic asset publication.

Mesh and image residency do not establish material pipeline readiness. The current residency mirror covers `GpuImage` and `RenderMesh`; it does not acknowledge prepared materials or compiled pipelines. Shared material layouts reduce variation but do not prove that every part enters the same rendered frame. Cold-pipeline verification remains necessary before claiming atomic final-image publication.

Local capture provenance and images are under `artifacts/actor-arrival-20261103`. Screenshot times describe host requests rather than exact render-frame timestamps.

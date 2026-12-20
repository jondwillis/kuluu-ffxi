# First-person eye pose

The standing first-person eye uses an authored skeleton height locator, rather than the rendered mesh's maximum height.
The pinned executable selects locator 12 and scales its rise above the actor's feet by `0.91`.
It also contains a predicate-gated two-yalm height cap; that predicate's complete actor-family meaning remains unresolved.

The nominal horizontal eye position sits half a yalm behind the actor, relative to its facing.
The free-view target lies five yalms forward and one-quarter yalm below the eye.
That target introduces a slight downward pitch.
These body-relative inputs differ from the chase camera's orbit geometry.

## Fresh executable measurements

Readability used its original Hume male appearance, medium size, gear, position, and GM level zero.
Two ordinary V-entry/return cycles sampled the public host view and projection matrices for 91 frames each.
The reference used commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, verified baseline settings, retail DATs, muted audio, and 1280×720 output.
The existing observer-capable app was reused without rebuilding or changing its sources.

| Settled entry | Eye rise above recorded feet | Horizontal offset | Downward view component |
| --- | --- | --- | --- |
| First | 1.64923 | 0.50750 | 0.050495 |
| Second | 1.64934 | 0.50930 | 0.050500 |

The final ten samples of each entry had identical poses.
The first capture still showed a downloading-data banner; the later entry had no banner and corroborated the pose.
Fully settled repeated-entry coverage remains part of native paired acceptance.
The observed offsets differ slightly from the nominal half-yalm input; no fitted `0.508` constant is justified.
The predefined comparison tolerances remain 0.03 yalms for position and 0.005 radians for orientation.

Hume male locator 12 is root-attached at an authored rise of 1.81 yalms.
Its scaled nominal eye rise is 1.6471 yalms, within 0.003 yalms of both observations.
Locator 20 instead sits at torso height and does not explain the measured eye pose.
The historical reconstructed camera source uses selector 20; the pinned executable uses 12.
That reconstruction must not supply the selector for implementation.

## Authored inputs from the retail skeletons

Every inspected playable-race skeleton attaches locator 12 to its root.
These are offline metadata measurements, rather than executable acceptance for every race or size.

| Skeleton | Authored locator rise |
| --- | --- |
| Hume male | 1.81 |
| Hume female | 1.68 |
| Elvaan male | 2.09 |
| Elvaan female | 1.97 |
| Tarutaru | 1.00 |
| Mithra | 1.68 |
| Galka | 2.30 |

The evidence archive is `artifacts/first-person-pose-20261103/`.
It includes source, binary, game, and adapter identities; effective settings; repeated matrix samples; skeleton metadata; and isolated binary-research findings.
Raw executable extracts remain ignored artifacts outside Git.

The initial pointer-adapter build lacked the matrix observer; its failed probes stopped before injecting input and supply no pose evidence.
Both reference processes exited normally, and before/after character, appearance, and inventory snapshots matched exactly.

Native endpoint construction now uses the authored locator; complete paired acceptance remains outstanding.
Other races and sizes, movement, lock-on, sitting, mounts, missing locators, and transition cleanup require their scoped acceptance checks.

## Native metadata boundary

`StandingCameraLocator` carries an optional authored rise separately from mesh bounds.
The live actor loader and static skeleton loaders replace this component when they install an appearance.
Skeletonless static replacements remove it.
The provider accepts finite, positive rises from root-attached locators and applies the loader's model scale once.
Unsupported attachments remain absent; they do not fall back to equipment mesh height.
Camera policy remains responsible for eye scaling, stance rules, backward displacement, and orientation.
This metadata boundary does not establish acceptance for the unresolved height-cap predicate or other actor stances.

## Initial native correction check

Two mature Cleanup entries produced an eye rise of 1.6471 yalms and a horizontal offset of 0.5000 yalms.
Both settled with pitch −0.0499584 radians, within the recorded reference tolerances.
Defense was 24 before interpreting the captures, and the rendered first-person view hid the player body.
These measurements use the same Hume male skeleton but different original character positions and headings.
They establish endpoint agreement, not a matched visual comparison or acceptance for lock, movement, and transition behavior.
The native client exited normally after both entry/return cycles.

Missing locator data retains a constant loading fallback of 2.116 yalms, pending observation of that case.
The unresolved conditional height cap remains unimplemented; this check does not establish Galka or mount behavior.

## Matched standing reference check

The next reference run temporarily used Cleanup's position and heading, with Readability's original appearance and equipment.
Both entries began after Defense reached 24 and five additional seconds elapsed.
The reference eye rises were 1.649239 and 1.649345 yalms; horizontal offsets were 0.507550 and 0.509114 yalms.
Native height errors stayed below 0.0023 yalms, horizontal errors below 0.0092 yalms, and pitch errors below 0.00057 radians.
Both entries satisfy the predefined endpoint tolerances.
The reference exited normally, and Readability's original position and heading were restored exactly.
Lighting and world time differed, so the screenshots support camera geometry comparison only.

The committed-only native build excludes the paused camera work, including previously verified projection and transition corrections.
Its transition jumps and narrower first-person projection cannot establish acceptance for the combined client.
The current-source composition was checked separately, preserving ownership of the paused changes.

The combined client retained the same eye position and pitch through both mature entries.
Its first-person vertical FOV was 1.20214748 radians, compared with the reference's 1.20214964 radians.
Entry completed in 0.8003 and 0.8012 seconds, with no large mode-boundary jump in the captured traces.
Return still used approximately 0.35 seconds; its separate unresolved timing remains outside standing-eye acceptance.
Seventy native camera-related tests, 48 render camera tests, and the dedicated first-person lock test passed with the combined source snapshot.
Matched live lock and movement cases, other shapes, and the conditional height cap remain unverified.
The combined source identities and captures are recorded under `artifacts/first-person-pose-20261103/combined/`.

## Playable-character size

Medium Galka's authored CIB scale is 96%; large Galka uses 100%.
Repeated reference entries approach eye rises of 2.00928 and 2.093 yalms, respectively.
These values equal the authored 2.30-yalm locator multiplied by the size scale and then 0.91.
The trajectory estimates use the previously measured 0.765625 residual per 30 Hz sample.
The final stopped poses retain a small transition residual; that residual is not an additional eye offset.
Large Galka disproves an unconditional two-yalm cap for the tested standing PC path.
Other actor-family predicates remain unresolved.

Native PC preparation previously discarded `GraphSize` and forced model scale to one.
The correction preserves size through actor requests and cache keys, then uses the race CIB scale table.
Prepared geometry, bounds, and locators share that scale; the chase anchor still uses the raw authored skeleton span.
Mounted riders retain their existing scale policy until a separate observation establishes it.

The local player's LOGIN packet carries size as a one-hot mask, distinct from ordinary CHAR_PC flags.
Native login previously dropped this field, and the server does not send the player its own CHAR_PC update.
The first scaled build therefore selected small Galka for both requested sizes, producing a 1.92556-yalm eye rise.
LOGIN now seeds the semantic size index while leaving unrelated flag meanings untouched.
Malformed or absent size masks remain unknown.

The Galka trials caused server validation to remove incompatible Hume armor.
Interpret these observations as unarmored after validation; original appearance, equipment, HP, position, and inventory were restored afterward.
The evidence includes both repeated trajectories and a retail-DAT probe separating authored CIB scale from animated root transforms.

After the LOGIN correction, two native entries per shape reached 2.00928 yalms for medium Galka and 2.09300 for large Galka.
The original medium Hume remained at 1.64710 yalms in both entries.
All six endpoints met the 0.03-yalm position and 0.005-radian pitch tolerances against their matched reference captures.
Rendered comparisons checked camera geometry; differing world times exclude lighting acceptance.
All native trials exited normally and restored complete character state.
Results and source identities are recorded in `artifacts/first-person-pose-20261103/pc-size-verification.json` and the linked capture directories.

The size correction does not resolve return timing, live lock and movement acceptance, or unobserved mount and actor-family height policies.

## Movement and target-lock checks

Matched Hume captures preserve the authored eye position during free movement and target-locked movement.
Native body-relative rise stays within 1.64709998–1.64710001 yalms; horizontal offset stays within 0.499996–0.500005 yalms.
Reference captures remain within the standing-eye tolerance, including the small residual from eye-position smoothing.
Different terrain contact heights prevent direct world-position equality from establishing terrain acceptance.

The reference selected Matildie through F8, then activated lock with `/lockon`.
Native selected the same entity through `/target Matildie` and activated lock with H.
Reference lock state and native rendered lock labels confirmed activation and release.
The earlier named-target reference attempt selected nothing and provides no lock evidence.

Reference aim intersects approximately 1.4 yalms above Matildie's feet.
Native currently uses a fixed 1.5-yalm target offset.
This single target does not establish a general target-height policy.

Native retains its locked pitch after release; the reference returns toward the normal first-person direction.
The native final pitch was -0.015815 radians, outside the 0.005-radian tolerance against the reference's released view.
A second reference capture includes every frame from before release.
Its curved pitch trajectory closely matches smoothing a world-space look point, rather than interpolating pitch directly.
A stationary reconstruction using a 0.765625 residual per 30 Hz sample differs by less than 0.000082 radians before settling.
The reconstruction uses Matildie's observed target height; it does not generalize that height to other targets.

Re-locking during release redirects the view smoothly toward the target.
A brief upward camera input during release changes the view, then relaxes toward the free-view direction after input ends.
An unconditional pitch reset would not preserve these observed behaviors.
Release, re-lock, and manual-input ownership need a shared first-person aim policy before acceptance can close.

Evidence is under `lock-target-reference`, `lock-movement-native`, `lock-release-reference`, and `lock-release-interruption-reference` in the same artifact directory.
These comparisons use the recorded pinned reference, baseline settings, and original medium Hume appearances.

## Manual first-person aim

Four keyboard captures and three controlled pointer captures extend the standing-view evidence.
The baseline reference used Type 1 mouse control and the recorded effective settings.
The pointer adapter delivered ordinary right-button press, displacement, and release events.
A separate desktop drag produced no camera movement and is excluded.

Positive semantic X looks left; positive Y looks up.
The observed glance targets are 1.8849 radians horizontally and 1.413675 radians vertically.
Glance approaches the input target by 0.25 per 30 Hz sample.
The free look point lies `hypot(5, 0.25)` yalms from the eye, using body heading and the downward neutral pitch.
The retained world look point approaches the desired point with a 0.765625 residual per sample.
It stops advancing when the remaining distance is at most 0.01 yalm.
Lock-on supplies a world aim point to the same smoothing stage.

Native input channels normalize keyboard, pad, and pointer intent before the selected first-person aim plugin consumes them.
The plugin owns settled viewing angles; existing camera systems retain placement and transition ownership.
Omitting the plugin preserves the legacy input path.
Mode changes, cutscene camera ownership, missing actors, actor replacement, and zone generations discard retained aim.

The four keyboard traces are reduced to numeric observations in `kuluu-render-world/src/testdata/first_person_aim_axes.json`.
Frames 4 through 18 contain active input; later frames measure release.
Tests allow 0.03 radians during motion and 0.005 radians after settling.
Controlled pointer traces match corresponding key traces with a two-frame input offset.
Artifact directories are `first-person-axis-reference` and `first-person-pointer-controlled-reference-v2` under the existing evidence root.

These model checks do not establish live native acceptance.
The existing target-height provider remains unchanged; its Matildie discrepancy remains a separate limitation.

### Integrated aim verification

Three native trials used the combined camera/settings composition at base `759160c`, with this aim change.
All used the muted launcher, Cleanup, the retail install, and a 1280×720 logical viewport.
Each process exited normally, and its original appearance, equipment, health, inventory, and position were restored.
The isolated committed composition passed its build, ownership tests, and strict Clippy checks separately.

| Scenario | Maximum aligned transient error | Settled error |
| --- | ---: | ---: |
| Left key, hold and release | 0.001671 rad | 0.000351 rad |
| Right key, hold and release | 0.001756 rad | 0.000351 rad |
| Up key, hold and release | 0.001625 rad | 0.000353 rad |
| Down key, hold and release | 0.001417 rad | 0.000348 rad |
| Pointer, active samples | 0.001768 rad | 0.000351 rad |
| Pointer, release-edge alignment | 0.021703 rad | 0.000351 rad |
| Stationary lock release, pitch | 0.007245 rad | 0.000085 rad |
| Lock release after forward movement, pitch | 0.004287 rad | 0.000073 rad |

Keyboard comparisons align the first observed response, then compare 40 successive changing samples against the reference.
Pointer injection lasted 16 native ticks versus 15 reference ticks.
Its unshifted release comparison fails at 0.201636 radians; aligning the actual release edges gives the reported passing value.
This timing caveat remains part of the evidence, rather than a change to the tolerance.
Lock comparisons cover the first 20 response samples and the settled pitch.
Their initial target points differ because the existing target-height provider remains unchanged.

Rendered captures confirm first-person placement, the lock label, unlocked recovery, and no quick-action popup after pointer release.
Re-lock during release redirects toward the target; manual upward input overrides the released view and then settles.
The moving trial preserves the 1.6471-yalm body-relative eye height and settles at -0.049875 radians after unlocking.
Terrain and target-anchor discrepancies remain outside this aim correction.

Artifacts are `aim-native`, `aim-native-timed`, and `aim-movement-native` under the evidence root.
Each contains source provenance, rendered captures, input steps, and camera traces.
`paired-axis-comparison.json` records the timing caveat; `paired-lock-release.json` records stationary and post-movement release comparisons.

## Target-anchor investigation

A separate stationary trial measured seven locked targets from the same Hume eye pose.
The reference used its recorded baseline settings, original DATs, and public target-selection adapter.
A second trial read the targets' model identities through public entity fields.
Both reference processes exited normally, and Readability's original position was restored.

| Target | Model family | Measured aim height above feet |
| --- | --- | ---: |
| Matildie | Elvaan female | 1.399251 |
| Anilla | Elvaan female | 1.399109 |
| Guilerme | Elvaan male | 1.483582 |
| Anieuvansand | Elvaan male | 1.484715 |
| Home Point #2 | Static model 51 | -0.000008 |
| Phantom gems Box | Elvaan male in this server setup | 1.510683 |
| Phairupegiont | Elvaan male | 1.489632 |

Heights come from intersecting the settled camera ray with the target's horizontal position.
The maximum lateral miss was 0.0021 yalm.
Each result remained constant throughout its final 30 observed frames.
The object name does not determine its model family or camera anchor.

Pinned-binary research confirms an explicit locator override and actor-family-dependent fallback selectors.
One branch uses chest locator 7; another uses locator 5 with a 0.8 multiplier for specific CIB movement-byte values.
The historical `legs4` field name alone does not establish a quadruped classification.
Additional mount/chair adjustments and caller-side multipliers require separate coverage.

Retail PC DATs attach chest locator 7 to animated bones, unlike the root-attached standing-eye locator.
For example, Elvaan male uses bone 28 and Elvaan female uses bone 55.
Both author the local offset `[0.05, -0.13, 0]` in DAT coordinates.
A static offset or global actor-height constant cannot reproduce that posed locator.
The existing actor renderer exposes posed standard points, providing a possible semantic integration boundary.

The initial provider investigation left sampling lifetime and nonhumanoid branches unresolved.
The posture experiment below resolves sampling lifetime; nonhumanoid coverage remains separate.
No target-anchor implementation follows from these measurements alone.
Evidence resides in `target-anchor-reference` and `target-anchor-identities-reference` under the existing artifact root.
Raw binary research remains outside Git.

An isolated native pose probe found Elvaan female chest heights of 1.397745–1.403472 during the default idle cycle.
That range contains the two observed female target anchors.
The default male idle produced 1.510468–1.514425, close to the local Phantom gems Box actor.
Other male targets need their actual pose and equipment inputs matched before drawing a conclusion.
The small idle variation can fall below the camera's 0.01-yalm stopping threshold.
Constant held-lock captures therefore do not prove that the target height is cached.
The following posture experiment distinguishes cached sampling from continuous updates hidden by that threshold.

### Lock-activation sampling

A paired trial used native Cleanup as the reference client's target.
Both characters kept their original positions and used separate accounts.
Cleanup entered and left healing through normal server commands while Readability held lock-on.
The reference target status changed from 0 to 33 and back to 0.

| Target posture and lock action | Observed relative aim height |
| --- | ---: |
| Standing, newly locked | 1.302209 |
| Healing, original lock held | 1.302209 |
| Healing, unlocked and re-locked | 0.682725 |
| Standing again, healing lock held | 0.682725 |
| Standing again, unlocked and re-locked | 1.304579 |

The 0.619-yalm posture change exceeds the stopping threshold and resolves the earlier ambiguity.
The reference samples posed target height at lock activation and retains that height through subsequent posture changes.
Re-locking samples the current pose again.
Target movement still supplies the current position; the retained quantity is the relative height.
A continuously sampled animated bone would diverge from this behavior.

Both clients exited normally after Cleanup left healing.
Their wrappers restored the original pose and full native character state.
Evidence is under `target-posture-reference` and `target-posture-native`.

### Nonhumanoid anchors

A controlled West Ronfaure trial targeted Wild Rabbit index 49, model 268.
The local server acknowledged a temporary movement hold and its restoration.
Both 91-frame captures recorded unchanged target coordinates and verified the selected target identity.
The settled aim height was 0.345571 yalm initially and 0.338432 after re-locking.
Maximum lateral ray misses were 0.001992 and 0.002417 yalm, respectively.

The retail rabbit DAT authors size factors `[85, 100, 115, 140]`.
An isolated idle-pose probe at unit scale produced chest-locator heights of 0.397030–0.413085 yalm.
Applying the authored 85% size produces 0.337475–0.351122 yalm, containing both executable measurements.
These observations support using the prepared actor's posed locator and authored scale, rather than a universal height.
They do not establish every animation phase or an unavailable-pose fallback.

A separate stationary Tunnel Worm capture verified index 55, model 424, and measured 0.531661 yalm.
Its lateral ray miss was 0.000244 yalm.
That height also falls within its independently probed chest-locator range after applying the authored 85% size.

An earlier rabbit initial-lock capture aimed near ground level despite its later visible pose.
An unavailable or unevaluated pose is a hypothesis requiring direct verification, not an accepted fallback specification.
Moving captures and a mismatched target-selection capture are explicitly excluded from stationary measurements.

Evidence is under `target-anchor-mobs-reference-v3` and `target-anchor-mobs-reference-v7`.
Each trial records the pinned executable identity, baseline settings, retail assets, and target identities.
The controlled trial temporarily used GM5 and exited normally.
Its wrapper restored GM0 and the exact original character position.

### NPC motion-family selection

The remaining male-NPC anchor error comes with different loaded idle data.
A reference probe compared motion headers and 106-byte prefixes against independently read retail DAT chunks.
It normalized only the opened flag and the frame-count decrement performed during resource loading.
These prefixes identify candidate resources; they are not full-payload hash comparisons.

| Reference target | Idle family | Matching DAT candidates | Loaded frame count | Timing |
| --- | --- | --- | ---: | ---: |
| Guilerme | NPC, Elvaan male | 32618 for `idl0`/`idl1`; 32682 for `idl2` | 14 | 0.3 |
| Matildie | NPC, Elvaan female | 32619 for `idl0`/`idl1`; 32683 for `idl2` | 14 | 0.3 |
| Phantom gems Box | Standard, Elvaan male | 13424; 13425 or 13426; 13428 | 16 | 0.25 |

All three use unit model scale, no explicit anchor override, and idle tracks at unit speed and weight.
Their model origins match their public entity positions.
The reference reports no active procedural look target for these captures.

The observed motion-family selector is one for Matildie, Anilla, Guilerme, Anieuvansand, and Phairupegiont.
It is zero for Phantom gems Box and Home Point #2.
The NPC-family actors retain the race-relative motion index: two for Elvaan male and three for Elvaan female.
The native loader currently loses this distinction and supplies standard race motions to every equipped actor.
Entity kind or character name cannot replace the missing selector.

For ordinary non-monster, non-pet records, the packet appearance field supplies this selector.
Its low two bits occupy bits 16–17 of the final 32-bit General appearance word.
A reference-local appearance override can replace that value; it is a separate, unobserved runtime capability.
The implementation must preserve the wire selector through session state and actor preparation keys.
Changing it must reload the motion family while preserving the authored model, equipment, and scale.
Standard-family actors must keep their current motions.

Evidence is under `target-anchor-motion-payload-reference` and `target-anchor-family-selection-reference`.
The latter records effective selection for all seven targets.
Both reference trials exited normally and restored the exact original character position and GM level.

### NPC-family implementation verification

The native decoder now preserves the observed NPC-family selector through session translation and snapshot schema 49.
Model signatures and preparation cache keys include the selector, so changing it reloads the authored motions.
The selected NPC motion packages override matching standard clips while preserving the model and unrelated action resources.
Mounted-family replacement remains unverified and retains its previous policy.
Actor lifecycle/plugin extraction remains separate under `7m8.11.1`.

A muted native trial reused the original NPC-reference position, appearance class, retail assets, and baseline settings.
It locked Matildie in chase view before entering first person, re-locked, and compared five other named NPCs.
All seven settled comparisons passed the unchanged height tolerance of 0.02 yalm.
Maximum height error was 0.007355 yalm; maximum horizontal ray miss was 0.002080 yalm.
The standard-family Phantom gems Box differed by 0.000386 yalm.
Rendered captures confirmed the selected targets and locked-camera presentation.

Decoder gating, snapshot round-trip, and appearance-reload tests passed.
The reload test covers unchanged family values and changes in both directions.
Strict Clippy passed for the affected decoder, snapshot, session, render, and native libraries.
The live executable included the pending lock-anchor provider and paused camera/settings composition; source hashes record that scope.
NPC locomotion transitions and additional target-anchor branches still require separate verification.
Evidence resides in `npc-motion-native-live`, including `anchor-comparison.json` and rendered captures.

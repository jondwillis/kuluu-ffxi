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

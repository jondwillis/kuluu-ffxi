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

Native endpoint construction and paired verification remain outstanding.
Other races and sizes, movement, lock-on, sitting, mounts, missing locators, and transition cleanup require their scoped acceptance checks.

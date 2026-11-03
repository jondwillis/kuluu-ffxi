# Network arrow animation

The baseline network arrows use four authored `menu    netmeter` elements in the sequence 0, 1, 2, 3.
The head alternates between two texture regions while the shaft advances through four texture strips.
Send and receive advance together in the observed healthy connection.

The pinned reference advances one phase per frame with its nominal 30 FPS baseline profile.
A 120-frame timed capture averaged 34.225 ms per frame under capture load.
The four-phase cycle measured approximately 137 ms.
The native clock selects 30 phases per second independently of the host render rate.

Each arrow layer retains four shared atlas image handles.
Its outline copies select the same phase as the foreground.
Geometry, health tint, percentage text, S/R layout and visibility keep their existing owners.
The original uniform opacity sine remains only on the text fallback, which appears without DAT art.

This correction establishes phase progression for the captured healthy connection.
Original vertex colors, health-band thresholds, disconnected behavior and activity dependence require separate comparisons.
The existing native health-color policy remains unverified against the reference.

Evidence uses reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail DATs, verified baseline settings and a 1280×720 viewport.
Temporal crops, draw records and executable identities are under `artifacts/network-shimmer-20261103`.

# Menu help toolbar

`MenuHelpBarPlugin` owns the toolbar tree, content updates, and horizontal scrolling.
Callers supply the session spawn schedule.
Session cleanup removes its `InGameEntity` root and linked children.

`MenuHelpContentSet` resolves content after dynamic menu rows refresh.
`MenuHelpScrollSet` projects measured offsets before UI layout and clipping.
The existing menu model, snapshot, and optional help providers remain authoritative.

The observed baseline uses reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its `FFXiMain.dll` SHA-256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
Captures use the launcher's baseline profile, retail DATs, empty overrides, disabled addons, and muted output.
The isolated executable includes pointer control and the existing host audio-mute patch.
Evidence identities, settings, and traces are recorded in `artifacts/help-toolbar-20261103/` and Bead `kuluu-next-sfv4`.

At 1280×720 and 960×540, the bar starts at logical x=16.
The title segment ends at x=130, and hint text starts at x=136.
Help is an outlined caption centered above the bar's final 112 logical pixels.
The capacity count appears inside the title segment as a small diagonal fraction.
Counts describe container usage, excluding gil; changing menus must not retain stale counts.

Overflowing hints pause for one second, then scroll left at 60 logical pixels per second.
The text repeats continuously with two spaces between copies.
Identical content retains its phase; changed, hidden, or fitting content resets it.
Widths and the gap use the active font's measured layout rather than reference glyph tables.
The native regular UI font remains an intentional difference.

Fresh first-use activation sometimes adds latency beyond the stable one-second pause.
Its presentation gate remains unresolved in `kuluu-next-sfv4.3`.
Public group selection and optional omission remain architectural acceptance in `kuluu-next-sfv4.1`.
The existing inline page-key affordance is preserved pending `kuluu-next-hspn`.

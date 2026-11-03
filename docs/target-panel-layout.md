# Target-panel name layout

The baseline observations use reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, game build `30260903_0`, and a 1280×720 viewport.
The launcher disables replacement textures, fonts, and rendering enhancements.

Observed one-line and two-line target panels measure 112×42 logical pixels.
Name lines have a 12-pixel pitch.
One-line names occupy the vertical center of the two-line name area.
Continuation lines start four pixels farther right, within one pixel of raster variation.
They are not centered within the first line.
“Phantom gems Box” establishes this distinction because its second line contains only “Box.”

The native target panel uses flex layout and a 24-pixel minimum name area.
Longer names and enhanced details can increase the panel height.
That growth is a native extension beyond the observed one-line and two-line cases.
The scoped DejaVu oblique face preserves the native font choice; its glyph shapes differ from the original font.

`spawn_outlined_entity_name` reserves a right gutter before text measurement.
`EntityTypographyPlugin` applies `ContinuationLineIndent` after Bevy shapes UI text.
The gutter keeps shifted continuation glyphs inside their text nodes without changing the measured wrapping width afterward.
Foreground and all eight outline copies use the same padding, line height, letter spacing, and indentation.
Unmarked UI labels retain their existing layout.

Verification covers short, wrapped, long, and unbroken names, 2× scaling, and a smaller viewport.
Glyph containment and outline alignment are required independently of visual similarity.
HP-bar visibility and lock-frame decoration remain separate presentation policies.

NPC-style updates can hide the target gauge through name-suppression or force-visible-name flags.
The PC online-status field does not inherit that NPC policy.
Standard model classes reuse the shared name-suppression policy for their target gauges.
Home Points therefore omit the gauge while ordinary NPCs retain it.
Suppression hides the complete track, fill, caps, and shading without changing the panel height or target name.
Zero HP retains an empty track when no suppression policy applies.

Local executable evidence and provenance are under `artifacts/target-panel-audit-20261103/`.

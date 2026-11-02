# HUD text fitting

Use `style::spawn_outlined_wrapped` for variable text inside a bounded flex container.
It uses the parent's content width. Keep the container height automatic for vertical growth.
Bevy wraps at word boundaries and falls back to character boundaries for unbroken identifiers.
Text fitting uses the active font's shaped layout rather than a fixed character budget.

The foreground and eight outline copies share the same width and line-breaking policy.
Container padding stays outside their shared bounds.
Use `style::spawn_outlined` when an intrinsic, single-line label is intentional.
The existing Solo name truncation remains a separate single-line policy.

The target panel uses wrapping for complete entity names.
Its fixed column width and HP-bar layout remain unchanged.
The column's bottom anchor lets the panel grow upward without covering the Solo panel.

## Locked indicator

The reference displays red inward-pointing arrows around `Locked`, without a padlock icon.
The arrows are `menu    numctrl` elements 1 and 2 from UI DAT file 39542.
Both use 10 × 12 texels from `menu    keytop`.
The native panel reuses these sprites and draws the label with an outline.
Without DAT art, the supported text label remains visible.

The native panel retains its existing badge row and bundled DejaVu font.
Reference bottom-rule overlap and pulse timing are outside this correction.

## Evidence scope

Reference commit: `feca21f0ad3393a44d6b87f328949f805cecd60e`, game build `30260903_0`.
Observations used the launcher baseline profile, retail assets, and a 1280 × 720 viewport.
The reference wraps `Veridical Conflux` onto two lines within its target panel.
Ignored captures and arrow metadata are under `artifacts/target-panel-20261102/`.

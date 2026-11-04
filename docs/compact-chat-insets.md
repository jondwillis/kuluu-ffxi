# Compact chat geometry

The reference compact chat log has ten rows at a 16-pixel pitch.
Its frame adds six pixels: two pixels of padding and one border pixel on each vertical side.
The resulting full height is 166 logical pixels.

Native row bodies and attributed spans use explicit 16-pixel line height.
This keeps rasterization and default font leading from changing the row budget at other UI scales.
Idle hiding, scrolling, and row capacity retain their existing owners and behavior.

The baseline reference body spans (15.5, 537.5) through (1149.5, 703.5) at 1280 × 720.
The native full log spans vertical coordinates 538 through 704 at 100% scale.
Native edges differ by half a logical pixel in this comparison.
The source is pinned reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, with retail assets and verified baseline settings.
Evidence is in `artifacts/items-detail-card-20261103`.

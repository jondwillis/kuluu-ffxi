# Items list layout

The baseline Items list measures 182 × 190 logical pixels at a 1280 × 720 viewport.
Its native origin is (16, 48), within half a pixel of the reference draw coordinates.
Ten rows use an 18-pixel pitch and 16-pixel icon plates.
The first plate begins at (19, 52), with a two-pixel gap before its label.

The frame uses a flex column for rows and an absolute dock for the scrollbar.
The dock leaves the label column its full width, including when scrolling becomes available.
Labels stay on one line and clip within their column.
The measured long names include all 20 characters of `Cipher: Nashmeira II`.
The existing scrollbar appearance and paging mathematics remain separate from this layout correction.

A noninteractive wrapper leaves 16-pixel viewport margins.
Its fixed baseline children can shrink to the wrapper width without expanding the reference layout.
Native UI scaling scales the same geometry; it does not choose a wider baseline frame.
The existing bag availability and Options focus rules remain unchanged.

Evidence is in `artifacts/items-window-layout-20261103`.
The pinned reference is `feca21f0ad3393a44d6b87f328949f805cecd60e`, using retail assets and verified baseline settings.
Its list body draw spans (15.5, 47.5) through (197.5, 237.5).
The first icon plate spans (18.5, 52.5) through (34.5, 68.5).
The observations cover short names, long names, stack counts, scrolling, and Options focus followed by cancellation.
No secondary bag was available outside the Mog House in this scenario.
Detail-card geometry, Options choice art, and authored scrollbar art have separate acceptance work.
Keyboard pane focus persists while the pointer remains stationary.
New mouse movement within a hovered row transfers focus to that pane.
Hover changes caused by layout updates do not replace keyboard focus.
The reference confirms this contract for both the item list and Options.
Native checks cover 100% and 150% UI scale, cancellation, safe clicks, and reopening.
Focus evidence is in `artifacts/items-pointer-focus-20261103`.

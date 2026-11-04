# Items detail-card layout

The observed card is 366 logical pixels wide and has a minimum height of 56 pixels.
Additional text lines increase its height in 16-pixel steps.
The observed heights are 56 pixels for short descriptions, 72 for armor and longer descriptions, and 88 for multiline weapon details.

The frame uses a flex row with a 32-pixel icon and a flexible text column.
The icon starts eight pixels inside the frame and twelve pixels below its top.
Text starts at horizontal offset 51 and vertical offset four.
The title stays on one line; body rows preserve DAT line breaks and wrap within the available column.
Both use explicit 16-pixel line height.

The native monospaced title fits beside the existing Rare, Alt, and Ex badges.
The badge provider supplies its right inset and measured width, including text fallbacks.
`ui_font::fit_mono_font_size` preserves the maximum size for short titles and reduces longer titles to fit.
Below its minimum size, the title holder clips excess text.
The helper describes the bundled monospaced UI face; another font provider needs an appropriate measurement policy.

The card remains in the shared bottom-left stack above chat.
A relative two-pixel offset closes the stack gap without changing its parent's intrinsic height.
This avoids the different minimum-content behavior of negative margins on short and tall cards.
The visible gap is three logical pixels, compared with two in the reference.

Reference evidence uses commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail assets, verified baseline settings, and a 1280 × 720 viewport.
Captures and draw coordinates are in `artifacts/items-detail-card-20261103`.
Native letterforms remain those of the current UI font provider.
Ring type tags, charge-line formatting and style, and the original icon plate retain separate acceptance work.

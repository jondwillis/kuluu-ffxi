# Job Points Gifts page: reference observations

Reference `xi-on-anything` baseline profile, game 30261102_0, server `xi-trial`,
Southern San d'Oria, 15 FPS pacing, outside the Mog House. WHM 99 had 27 spent
job points, BLM 99 none, SMN 99 2100 (kuluu-next-f6s0.23.1.6). Frames are
under `artifacts/implement-b978-w71/`.

## Page

- Left or Right on a job's category page opens the `Gifts` page of the same
  job. Left or Right there returns to the categories. Each page keeps its own
  cursor.
- Opening a job always starts on the category page.
- The header reads `Gifts`, then `Combo Total: <n>`, where `<n>` is the job
  points spent on that job (0, 27, 2100).
- Each row shows a gift name and, at the right, the job points it needs.
  Ten rows show. The list is in rising order of points.
- A gift is reached when the points spent are at or above its points. Reached
  rows are white. Unreached names are dim, and their numbers are darker. With
  27 spent, 5, 5, 10, 20 and 25 are reached and 30 is not. With 2100 spent,
  every row is reached, including the two at 2100.
- The cursor row has the highlight colour, reached or not. It stops at the
  last row and the list scrolls to keep it on screen.
- The `Capacity Points` and `Job Points` counters stay at the lower left.
- The description box shows the gift name and its effect, indented and
  wrapped.
- A job with no spent points shows the same list, all rows unreached.
- Enter outside the Mog House prints the same refusal as the category page.
- Cancel returns to the job list.

## Data

- Gift names and effects: file id 55674 (`ROM/324/59.DAT`). Job `j` starts at
  entry `(j - 1) * 512`; gift `k` uses entries `2k` (name) and `2k + 1`
  (effect).
- Points needed: file id `100407 + j` (`ROM/324/60.DAT` to `82.DAT`), 256
  little-endian `u16`. Value `k` belongs to gift `k`; 0 marks a slot that is
  not listed. The 23 files are identical on this game version.
- The master mark row reads with a black star.

## Not observed

- Enter inside the Mog House on the Gifts page.
- The top and bottom rows with the list shorter than ten rows (no such job).

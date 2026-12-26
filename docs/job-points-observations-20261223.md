# Job Points category pages: reference observations

Reference `xi-on-anything` baseline profile, game 30261102_0, server `xi-trial`,
Southern San d'Oria, WAR 99, 15 FPS pacing. Job points were set with
`!setjobpoints`. Observed 2026-12-23 (kuluu-next-f6s0.23.1.4). Frames are under
`artifacts/implement-b978-w67/`.

## Page

- Status > Job Points > a level 99 job opens a category window in place of the
  job list. The `Categories` title and the job list help line stay at the top.
- The window has a `Job Points` header with side arrows, then the job's 10
  categories. The Status menu stays at the top right.
- Each row shows the name and `n/20`. Inside the Mog House it also shows
  `NEXT <cost> P`. Outside, rows show only `n/20`.
- `NEXT <cost> P` is dim when the cost is above the job points held. The name
  and `n/20` are not dim.
- The rows run in category order 0, 2, 1, 3 to 9 of the job point table, so the
  second one-hour ability follows the first. This was observed for Warrior.
- The counters show Capacity Points `n/30000` and Job Points `n/500 P`.
- The description box shows the category name, its effect text and the
  increase per level, both indented.
- The cursor stops at the first and last rows.
- Cancel returns to the job list.

## Side arrows

- Left and right do not change the job. Each toggles between the `Job Points`
  page and a `Gifts` page of the same job.
- The `Gifts` page lists gift names with the job points each needs, a
  `Combo Total` header and a gift description. See
  docs/job-points-gifts-observations-20261223.md.

## Spending

- Outside the Mog House, Enter on a row prints `That command cannot be used
  outside of your Mog House.` (mode 123). No question opens.
- Inside, Enter on an affordable row asks `Use 1 job point to raise your
  "<name>" by one level?` in the Yes | No window, with the cursor on No. The top
  help line is hidden while it shows.
- Yes prints `Your <name> modification has risen to level 1.` (mode 132). The
  row reads `1/20 NEXT 2 P`, the Job Points counter falls by the cost, and the
  cursor stays on the row.

## Refusal without points

- Inside the Mog House with 0 job points, every `NEXT` value is dim. Enter does
  nothing: no question and no log line.
- With 1 job point, a category that costs 2 is dim and Enter on it does
  nothing.

## Not observed

- The question for a cost above 1 point.
- A category at level 20.
- Enter outside the Mog House with 0 job points.
- The request the reference sends for the category levels, and when.

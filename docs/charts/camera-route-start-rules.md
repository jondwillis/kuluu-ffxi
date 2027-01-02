# Camera route start rules chart

Read from game 30261102_0 with `scripts/reference_function.py`.

## Current-pose start and zero-duration locked routes

Scenario: `Camera route start: current-pose substitution and zero-duration locked route`.

### Question

A camera route has flag 0x08 (start at the current pose), or its stage has a duration of zero. What does the camera draw?

### Rule

- Flag 0x08 adds one point before the authored points: the camera's eye, look-at point, roll and focal length at the task start.
- On an attached route, that point is moved into the route's space by the inverse of the attach matrix.
- The added point counts. One authored point with flag 0x08 gives a straight route from the current pose to that point.
- Each frame subtracts the frame time from the remaining duration and stops at zero.
- A locked route (one effective point) with a duration of zero applies its point once. The task then ends.

### Where the installed data reaches it

- 888 camera chunks in 229 files set flag 0x08.
- 2461 stages name a locked route with duration zero.
- The Southern San d'Oria opening scene (`ROM/62/82.DAT`) has both: flag 0x08 on g006, g004, g008, h001, h005, h009, and 16 zero-duration locked stages.

### Where it was read

Task constructor `f_1003cc80` (flag bits 19 and 20 of the dword at resource offset 0x70).
Per-frame update `f_1003d220` (remaining time at task offset 0x78, total at 0x7C).

### Unknowns

- No trial paired either rule.
- 12 zero-duration stages name a straight or spline route. The reference divides zero by zero for their progress; its drawn pose was not read.

# Waited message pushed out of the chat log

Read from game 30261102_0 (`build/reference-november/generated`).

## When the waited message gets its own box

Scenario: `One-row NPC message that waits for a key, in a log that is already full and in a log that is still filling: own box`.

### Question

A message waits for a key, and newer lines fill the log. When does the message move to a box of its own?
In a paired trial a two-row message got the box and a one-row message did not.

### Rule

- The test runs only when a new row is added to the log. It does not run each frame.
- It counts back from the newest row by the number of rows that the last drawn frame showed.
- The box opens when two things hold: the row at that count waits for a key, and the last drawn frame showed at least Maximum lines rows.
- So the box opens while a row of the message is the oldest row that stays in the window.
- While the box stands, the log countdown stops, and no row leaves.
- A message that leaves the window without this test passing gets no box. Its rows are gone and the countdown runs.

Worked with Maximum lines 10. In the filling cases the message is the first row of the log:

- Two-row message, log still filling: with the 8th later line the log holds 10 rows, but the last frame showed 9. No box.
  With the 9th later line the last frame showed 10 rows, and the second row of the message is the 10th newest. The box opens.
- One-row message, log still filling: with the 9th later line the log holds 10 rows, but the last frame showed 9. No box.
  With the 10th later line the message is the 11th newest. It leaves the window and gets no box.
- One-row message, log already at 10 rows when it prints: with the 9th later line it is the 10th newest, and the last frame showed 10 rows. The box opens.

### Seen in a paired run

`artifacts/survey-29e5-w1/l4/`, reference, Maximum lines 10, Selbina event 10006.
The two-row message is in a box in the first frame set after the 11th line, and no row leaves for 48 s (`mr2.png`).
The one-row message printed as the first row of the log. It left without a box, and the rows then left one by one (`m.png`).
The zone 70 event 427 frames (`artifacts/implement-5f9d-w2/race/`) also show no box. The height of that log when the line printed is not recorded.

### Seen in a reference run

`artifacts/implement-ae58-w27/`, reference only, 2027-01-02, same event and Maximum lines.
The waited one-row line was 'I must apologize. I was unable to access the ranking board.'
- One-row message printed into a log that showed 10 rows (`t_wait3_ref.png`). Older rows then left while it waited in the window.
  It got the box at the 9th later line, as the 10th newest row (`s_p10_ref.png`, `s_p11_ref.png`).
- One-row message printed into a log of about 4 rows, with older rows above it: later lines also gave it the box (`e1_ref.png`, `one_before_ref.png`).
- Two-row message, log full: the box opened at the 8th later line, when its first row was the 10th newest (`two/p09_ref.png`, `two/p10_ref.png`).
  So the first row has the waiting mark.
- The box is the top of the log. It has its own frame lines and its own gradient, and the log below starts its gradient again.
  Box rows plus log rows equal Maximum lines. The box shows no prompt marker.
- No row left while the box showed (32 s, `s_hold32_ref.png`). Lines that arrived later still scrolled the log below it.
- The confirm key removes the box at once. The message is not printed again below.
  The log shows the newest 10 rows of history, so the row that the box hid comes back (`s_key0_ref.png`).
  The countdown then removes rows again (`s_key10_ref.png`).

### Where it was read

- Row append `0x10163B30`: shown rows `+0x30` and `+0x31`, Maximum lines `+0x4E`, waiting mark `+0x12` of a row. Box show `0x10137960`.
- Caller `0x1012A170`, after the row is in the list. Shown rows are written by the per-frame update `0x10163CB0` only.
- Countdown stop: [idle timer record](../autorun-clears-and-compact-log-idle-timer-static-read-implement-2d89-w122-20261228.json), rule 4.

### Unknowns

- Whether every row of a waiting message has the waiting mark. The first row has it; a filling-log two-row box also needs it on the second row.
- Whether the countdown can remove the waiting message's own row while it is in the window.
- What two lines added inside one frame do.
- How a Hold row behaves in the same place.

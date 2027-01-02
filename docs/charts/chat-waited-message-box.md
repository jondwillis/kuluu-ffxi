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

Worked with Maximum lines 10:

- Two-row message, log still filling: with the 8th later line the log holds 10 rows, but the last frame showed 9. No box.
  With the 9th later line the last frame showed 10 rows, and the second row of the message is the 10th newest. The box opens.
- One-row message, log still filling: with the 9th later line the log holds 10 rows, but the last frame showed 9. No box.
  With the 10th later line the message is the 11th newest. It leaves the window and gets no box.
- One-row message, log already at 10 rows when it prints: with the 9th later line it is the 10th newest, and the last frame showed 10 rows. The box opens.

### Seen in a paired run

`artifacts/survey-29e5-w1/l4/`, reference, Maximum lines 10, Selbina event 10006.
The two-row message is in a box in the first frame set after the 11th line, and no row leaves for 48 s (`mr2.png`).
The one-row message printed into a short log. It left without a box, and the rows then left one by one (`m.png`).
The zone 70 event 427 frames (`artifacts/implement-5f9d-w2/race/`) also show no box. The height of that log when the line printed is not recorded.

### Where it was read

- Row append `0x10163B30`: shown rows `+0x30` and `+0x31`, Maximum lines `+0x4E`, waiting mark `+0x12` of a row. Box show `0x10137960`.
- Caller `0x1012A170`, after the row is in the list. Shown rows are written by the per-frame update `0x10163CB0` only.
- Countdown stop: [idle timer record](../autorun-clears-and-compact-log-idle-timer-static-read-implement-2d89-w122-20261228.json), rule 4.

### Unknowns

- Whether every row of a waiting message has the waiting mark, or only some. The two-row trial needs it on the last row.
- The third worked case was not run. It is the prediction that tests this rule.
- What two lines added inside one frame do.
- Where the box goes when the key is pressed, and how a Hold row behaves in the same place.

# Unanswered requests charts

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).
No client was launched. Nothing here is confirmed by a frame.

## Delivery recipient lookup

Scenario: `delivery: Delivery recipient lookup with two quick entries and with a missing reply: request order, text shown and timeout`.

### Question

Who sends c2s 0x04D for a recipient name? Is a second name refused or queued while one waits?
What shows, and does the wait have a limit?

### Rule

- The delivery box menu is the one sender. When the name entry accepts a valid name, it sends one 0x04D with command 0x0C (Query) and the name.
- A valid name has 3 to 15 characters, all letters. The first is upper-cased and the rest lower-cased.
  An invalid name sends nothing: an error sound plays and the entry stays.
- While it waits, the menu reads no name entry. So a second name is neither sent nor queued.
- No waiting text is drawn.
- The reply is the s2c 0x04B for command 0x0C. Its `Result` byte decides:
  - 1: the name window closes and the send flow continues. `ResParam1` 1 is kept as a flag.
  - 2: ignored. The menu keeps waiting.
  - any other value: an error sound plays and the entry reopens with its label "Recipient" (72.DAT 46).
    The reopen sends a box 0x04D command 1 (Work) again.
    `Result` 0xFA also logs "Please try again in a little while." (72.DAT 45).
    `Result` 0xF9 also logs "(The delivery service is currently unavailable.)" (70.DAT 185).
    `Result` 0xFB, which LSB sends for an unknown name, logs no line.
- The wait is 300 frame delta units (sixtieths of a second), about 5 s.
  The limit fires only when the remainder is exactly 0.
- On the limit, the log shows "Communications seem to be congested." (70.DAT 133). The box then returns staged items with command 0x0A, one for each.
  It then sends command 0x0F (PostClose) and waits for that answer to close the menu.
- The menu does not send the Query again. The connection repeats the datagram until the server acknowledges it, as in the next section.
- A Query that finds no room in the outgoing queue takes the limit path at once.

### Inputs

- The name entry, the 0x04B `Result` and `ResParam1`, and the frame delta.

### Where it was read

- Packet builder `f_100f7d00` (the send site at `0x100f7d07`, one builder for every 0x04D command). Query `f_100f8050`, Work `f_100f7cb0`, Get `f_100f7fb0`.
- Menu update `f_1012fc80`, state word `+0x1b4`, jump table `0x1012fecc`, wait counter `+0x1c0`.
- States: open entry `f_10130970`, read entry `f_10130a20`, send `f_10130b90`, wait `f_10130be0`, limit test `f_10131550`, limit path `f_10131280`.
- Name check `f_10077c30`.
- Reply: dispatcher `f_100a38b0` (0xFA, 0xF9), Query case `f_100f88a0`, store `f_100f8380`, same-account flag `f_10130c80`.
- Log printers `f_1012b270` (table 9, 72.DAT) and `f_1012b2c0` (table 7, read as 70.DAT).

### Unknowns

- The menu sets byte `+0x5d` of the name window for the wait. Its effect on input was not read, nor whether Cancel closes the window then.
- Which key or button makes the name entry accept. A recorded route is Enter on the text, then the OK button below it.
- That table 7 is 70.DAT rests on a recorded medium-confidence finding (`docs/login-refusal-research-20261202.md`).
- The host truncates the frame delta to whole sixtieths. An odd delta could step over 0, and then this wait has no limit. The original delta was not read.

## Blue Magic set with no reply

Scenario: `jobs: Blue Magic Set Spells with no server reply to c2s 0x102: re-send cadence, give-up time and editor state`.

### Question

What repeats an unanswered c2s 0x102: the reliable datagram layer, or a sender of the Set Spells menu? What is the interval rule and the limit?

### Rule

- The menu queues one 0x102 for each confirmed change. It has no timer, retry or pending state of its own.
- The connection layer repeats it. Every datagram carries every queued sub-packet that the server has not acknowledged.
  A sub-packet leaves the queue when the server's acknowledged number reaches the datagram that first carried it.
- So the repeat does not depend on a reply to 0x102. A server that acknowledges the datagram but sends no reply gets the request once.
  The 27 sends in 30 s of the recorded trial therefore mean that no acknowledgement arrived.
- Interval rule, applied at each send after login. Base is 400 ms.
  - Sent number and acknowledged number differ by at most 1: the interval falls by 400 ms, never below 400 ms.
  - Otherwise: the interval rises by 50 ms, never above 3400 ms.
- A sub-packet has no give-up of its own. The connection ends after 90 s with no datagram from the server (FFXI-4001).
- Editor state: the confirm closes the spell picker with its sound. The set list does not change until the server sends the new set.
- A second 0x102 within 1000 ms of the last one is refused and not queued. The picker still closes.
- A change that equals the current content of the slot sends nothing.

### Inputs

- The confirmed slot and spell, the current set, the connection's sent and acknowledged numbers, and the time of the last 0x102.

### Where it was read

- Sender `f_100fd200`; slot checks `f_100fd0d0`; menu callers `f_10209490`, `f_101e1020`.
- Queue a sub-packet `f_100fc510` (per-opcode spacing, default 1000 ms set in `f_100f9a80`), slot search `f_100dda60`.
- Datagram send and interval `f_100fab40`; copy and drop of queued sub-packets `f_100fdd40`; receive `f_100fa710`.
- Silence limit in `f_100fa2d0`, fields `+0x41b0` and `+0x4188`. Open `f_100fa000`.

### Unknowns

- The "remove all" and set-equipment callers (`f_100fd250`, `f_100fd380`, `f_100fd520`) were not followed past their call of `f_100fd200`.
- A server that acknowledges but never answers was not followed to any later refresh of the set list.
- The timer is tested once per frame, so the sent intervals are expected in whole frames. This was not measured here.

## Map login before the session exists

Scenario: `session: Map login against a server with no pending session yet: 0x00A send count, interval and the screen shown`.

### Question

Does the reference send 0x00A again when the server has no pending session, how often, how long, and what shows?

### Rule

- The login is queued on every tick until the server answers. The first copy has the retry word 0, later copies 1.
- One datagram leaves each 2000 ms (five times the 400 ms base). The interval ladder above runs only after the answer.
- The 90 s silence limit of the connection does not apply before the answer.
- The character login step counts frames and gives up at 3600. At 30 FPS that is 120 s, 61 datagrams.
- It then shows FFXI-3001, "No response from the FINAL FANTASY XI server. Connection timed out. Press OK to shut down.", and the login ends.

### Inputs

- The frame rate and whether the server has answered.

### Where it was read

- Full record: `docs/map-login-wait-limit-static-read-implement-084c-w829-20261227.json`.
- Checked again here: interval `f_100fa000` (base times 5), state tests in `f_100fa2d0` and `f_100fab40`, `f_100fb980` call, count `f_100edff0` (3600), step `f_100ef220` (code 3001), text 70.DAT 169.

### Unknowns

- What the screen draws during the 120 s was not read.
- A zone change opens its connection from another step (`0x100f03f0`). No limit was found there.

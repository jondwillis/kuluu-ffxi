# /lsmes charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Date line hour in daylight time

Scenario: `/lsmes date line hour while the current date is in daylight time`.

### Question

Which UTC offset does the date line use while the current date is in daylight time?

### Rule

- The date line shows the message's update time as local time of the PC's time zone.
- Daylight time is decided for the message's own date and time, not for the current date.
  A message dated in standard time keeps the standard offset while today is in daylight time.
  A message dated in daylight time keeps the daylight offset while today is in standard time.
- The daylight transition days are the PC zone's current rules, applied to the year of the message.
- A `TZ` environment variable, when set and not empty, replaces the PC zone.

### Inputs

- The `updateTime` field of s2c 0x0CC (Unix seconds, packet offset 0x88).
- The PC's time zone settings, or `TZ`.

### Where it was read

- 0x0CC handler `f_100ea950`, registered by `f_100e8a70`; `opType` at offset 0x9C selects the path.
- Forwarder `f_100eac70` to the display callback `f_10080390`, set by `f_10080350` through `f_100e8c80`.
- `f_10080390` prints the header, the message, then the string from `f_101ca5a0(updateTime, 1)`.
- `f_101ca5a0` breaks the time down through `f_101ca2e0`, which calls the C runtime `localtime` (`f_103163d1`).
- Time zone setup `f_103215fd`: `TZ` first, else `GetTimeZoneInformation`.
- Daylight test `f_10321884` and `f_103218a5`: transition dates computed for the year of the converted time.

### Not charted

The gap stays open. The rule contradicts the observation that the reference applies today's offset to every date.
The reference host explains that observation, but only a user or a Windows run can settle which one Kuluu follows.

### Unknowns

- The reference host does not run this rule. Its `GetTimeZoneInformation` (`runtime/portable/k32_io.c`)
  returns one bias that already includes today's daylight time, and no transition dates.
  It therefore applies today's offset to every message date. A reference trial cannot test this rule
  for a message dated on the other side of a transition.
- No Windows run of the original client was observed.
- With `TZ` set, the runtime uses fixed US transition rules; the exact days were not read.

# Config Global Chat Language Filter and Auto-Disconnect: static research

Worker: survey-19ec-rs4, 2026-12-02 (doc dated for the 2026-12-03 batch). Mode: static research. No client was launched. No lease was taken. No fixture, scorecard or source file was changed.
Beads: kuluu-next-vxne.9.4 (Chat Language Filter) and kuluu-next-vxne.9.5 (Auto-Disconnect).

This note checks and extends the static findings of survey-unch94 and survey-485f-h11 on those Beads. It does not close a gap or a Bead. Only a paired trial moves a scorecard row.

## Provenance

- Reference: pin 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2. November recomp C at `build/reference-november/generated/all` (game 30261102_0, `build.json` build 2026-11-02). Read as evidence only. Nothing was copied into Kuluu.
- Game DLL: FFXiMain.dll SHA-256 d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb. Data tables (jump-table bytes, format strings, GUID) were read from `build/reference-november/generated/FFXiMain.unpacked.dll` (unpacked image 9ffe724c..., as recorded by survey-unch94).
- Host runtime (not original code): `build/reference-november/runtime/portable/gamecore_files.c` lines 796-852 and 896-902.
- Original gamecore (polcore) behaviour is cited from survey-unch94 and survey-485f-h11 Bead comments (retail Viewer 1.18.00n, unpacked SHA-256 a92c9aa7...). This pass did not re-run that emulation.
- Kuluu source read at HEAD 86eeb435: `kuluu/src/view_native/idle_disconnect.rs`, `kuluu/src/view_native/logout_flow.rs`, `kuluu-render/src/hud/config_page/pages/global.rs`, `ffxi-dat/src/xistring.rs`.

## Config storage (both rows)

- Global page handler f_1019d8d0 acts on event 5 (commit). Item ids come from jump table 0x1019d948.
- Item 1 sets option 0x18 to 0 (Chat Language Filter ON). Item 2 sets option 0x18 to 1 (OFF). The setter is f_10194e00.
- Items 3 to 8 call f_1019dae0 with (3 x id - 6) x 200 seconds: 600, 1200, ... 3600 s (10 to 60 min). Item 9 calls it with 0 (OFF).
- f_1019dae0 stores minutes in option 0x41 (-1 for OFF). It then sets the gamecore period in ms (slot 1141, thunk 0x103129d1) and the enable flag (slot 1140, thunk 0x103129c6) to 1, or 0 for OFF.
- Option 0x18 has callback 0x101bba30, registered in f_101aa330 at 0x101aae98. The callback forwards the value to setter f_101bb960 on global object 0x10663f70.
- Neither path builds a packet. Both settings are client-local.

## Chat Language Filter (kuluu-next-vxne.9.4)

### Rule

1. The setting is a dictionary word mask, not a language-group filter. It never hides a line and never filters by sender.
2. Setter f_101bb960 stores the value at object +4. For value 0 it loads `vulgar2.dic` (group name `Vulgar`) and opens it through gamecore slot 362. Mask options: flags 0, single-byte mask `?` (0x3f), double-byte mask Shift-JIS 81 9B (`○`). A failed load or open forces +4 to 1. Value 1 takes the cleanup path (f_101bb8a0).
3. Guard f_101bb7d0 / f_101bb920 calls slot 363 (thunk 0x10311b77) on a text buffer in place. It does so only when +4 is 0 and the handle at +8 is nonzero.
4. The mask runs in the chat-log writers f_100d9b20 (call 0x100d9da3) and f_100d9e50 (call 0x100da0b7) before the line is stored. A toggle therefore affects only lines written after it.
5. Both writers write only while the mode word at [[0x10457bd8]] is 0x60 or 0x70.
6. The writer's first argument is a log category (masked to 0..0x29; larger values use the default). Tables 0x100d9e24/0x100d9dd4 and 0x100da138/0x100da0e8 give the same mask class:
   - Body (text from the first `:` or space of the formatted line, so the sender name is kept): 0, 1, 3, 4, 5, 8, 26, 27, 33, 34, 35.
   - Whole line: 13, 14, 15, 16, 28.
   - No mask: 2, 6, 7, 9, 10, 11, 12, 17-25, 29-32, 36-41.
7. Bypass: when the writer's third argument (a 16-bit kind) is nonzero, the writer sends the line through f_100964a0 / f_100ad660 and returns without masking. Packet 0x017 supplies that kind when flags byte bit 0x08 is set. The text then starts with a hex header (`%x,%x,...`, parsed by f_100fda60), and the line comes from one of ten client handlers (table 0x1032e600).

### Packet 0x017 (handler f_100e37a0, registered for id 0x17 at 0x100e33c0)

- Mode byte offset 4, flags byte offset 5, sender name offset 8 (15 bytes), text offset 0x17. Flags bit 0x01 adds the `[GM]` prefix.
- Dispatch table 0x100e3de8/0x100e3da0 (modes 0..0x23; higher modes are not logged):

| Mode | Format | Writer category | Mask |
|---|---|---|---|
| 0 | `Name : text` | 0 | body |
| 1 | `Name : text` (f_100da170; f_100d9e50 variant with an EF 4D glyph pair) | 1 | body |
| 3 | `Name>> text` | 3 | body |
| 4 | `(Name) text` | 4 | body |
| 5, 27 | `prefix<Name> text` (prefix from f_100e3750) | 5, 27 | body |
| 30 | same format as 5 | 30 | none |
| 8 | `Name text` | 8 | body |
| 26 | `Name[Zone]: text` (f_100da200; zone from offset 6 via f_101cd1e0) | 26 | body |
| 24, 25 | `Name : text` | 0 | body |
| 33 | `{Name} text` | 33 | body |
| 34, 35 | f_100da2a0 / f_100da380 formats | 34, 35 | body |
| 13-16, 28 | `text` | 13-16, 28 | whole line |
| 17-20, 31 | `text` | same | none |
| 21, 22, 23, 29, 32 | `text` | same | none |
| 6, 7 | `----== SystemMessage ==----` + text | 6, 7 | none |
| 2 | dropped | - | - |
| 9, 10, 11 | not logged | - | - |
| 12 | f_100a40a0 (not the log writer) | - | - |

- Modes 1, 26, 34 and 35 first pass a pre-check f_100da5e0. It can drop the line, or replace the text with string 9/0x159.
- Quirk in mode 26: the body starts at the first space or colon. A zone name with a space (`Name[Port Jeuno]: ...`) starts the masked part inside the zone tag. The name is still kept.
- Channel names in the table come from the format strings only. This pass does not assign retail channel names to modes 13-35.

### Other masked text

- Server packets 0x078 (f_100f9020) and 0x079 (f_100f9130) log text with categories 13, 14, 15, 16, 28 (whole line) and 31 (none).
- f_101ded50 at 0x101defa8: a `Name (...):` comment field (probably the search comment).
- f_102023f0 at 0x102024cf and 0x10202522: a From/Title/Message viewer. Title and Message are masked.
- f_101cb820 at 0x101cb870: a text-fit helper that masks a copy when its flag argument is set. Callers 0x1014f0ce, 0x101df3c1, 0x101f6fd6 are not identified.
- No wrapper call sits in an outgoing chat path. Own text is masked only when it returns as a received line in a masked category.

### Reference port defect

- Host slot 362 (`s362_dic_open`) returns its argument, and slot 363 (`s363_dic_filter`) returns 0 (gamecore_files.c 851-852). The pinned reference therefore shows ON and OFF identically. This matches survey-8409-k and survey-c8a2-xf.
- Original masking on the identified polcore was emulated by survey-unch94: `fuck` becomes `????`, `fuck!` becomes `????!`, and `shit`, `ass` and `grass` are kept.

### Kuluu now

- `global.rs` stores `chat_language_filter` (default ON). No system reads it. Received chat is never masked.
- Reason class: `needs-fix`. Implementation Bead: kuluu-next-vxne.37. The dictionary source (installed `vulgar2.dic` at run time versus owned data) stays `undecided`.

## Auto-Disconnect (kuluu-next-vxne.9.5)

### Rule

1. Periods: 10, 20, 30, 40, 50 or 60 minutes, or OFF (see Config storage). Committing a value sets the period and enables the timer. OFF disables it.
2. Callbacks: f_1019d9b0 installs warn f_1019d9d0 and expire f_1019da10 (slot 1149) and enables the timer. It runs on entry to mode 0xc0 (f_10160530) and from f_10011a00 (0x10011e3e, 0x10011e71, 0x10011f15).
3. Activity: once per frame, the main loop f_10011a00 calls f_10008830(0) at 0x10011ad1. A true result calls slot 1148 (f_1019db80, thunk 0x10312a08). The result is true when any of these is nonzero:
   - input object +0x8dc: count of buffered keyboard DirectInput events this frame (device +0x88, created with GUID_SysKeyboard 6F1D2B61-D5A0-11CF-BFC7-444553540000 in f_10007e20; GetDeviceData at 0x10005b1d). Presses and releases both count. Buffered data has no auto-repeat.
   - input object +0xc94: count of buffered joystick events this frame (device +0x90, polled at vtable +0x64, with a force-feedback effect; GetDeviceData at 0x100069e3). Axis and button events both count.
   - mouse object [0x104e2f04] +0x60: button-down bits for this frame. Left down (f_10125dc0) sets bit value 1. Right down (f_10125e90) sets value 2. A third path near 0x10125f69 is probably middle (value 4, not confirmed). f_10125d30 clears them each frame.
   - Mouse motion, wheel and received packets do not count.
   - Correction: survey-485f-h11 had the keyboard and joystick counter offsets swapped. The rule does not change.
4. In original polcore, slot 1148 sets an activity flag. The next pump restarts the deadline and clears the warned state (survey-485f-h11). The host slot 1148 returns 1 and does nothing, so the pinned reference never resets (survey-485f-w4).
5. Warning: f_1019d9d0 formats string table 10 entry 0x2b with 60 and writes it to the log through f_1012b310: `Auto-disconnect in 60 seconds.`
6. Expiry: f_1019da10 runs these steps in order:
   - log message 0x49 `Executing auto-disconnect.` (f_1012b270);
   - ending dialog, string table 7 entry 0x96, through f_1023d770 on [0x1066a1b0], with OK handler f_1019dab0;
   - target and interaction clears through f_100a6070, f_100842d0 and f_100814f0;
   - f_100182b0, then [0x10579924]+0x74 |= 2, then f_1019dac0 (disable the timer and clear callbacks);
   - gamecore slot 1150 (go offline).
   No direct callee builds a game packet. This trace is not exhaustive (see open questions).
7. Pause and resume: f_10160530 runs on mode changes of [[0x10457bd8]] and calls f_101609b0 with a flag. f_101609b0 resumes (slot 1140 = 1, only when option 0x41 >= 0) for flags 0x1204. It pauses (slot 1140 = 0) for flags 0xc08. Both run when both match, and the pause runs last. Sources:
   - entry to 0x40: flag 0x200 (resume). Exit from 0x40: flag 0x400 (pause).
   - entry to 0x60 (normal play): flag 4 (resume) once [0x104e0f48] and [0x1047e5a0] are set.
   - entry to 0x70, 0xe0 or 0x80: flag 8 (pause). [0x104e0f48] changing to 0: flag 8 (pause).
   - entry to 0xb0: f_1019dac0 (stop and clear). Entry to 0xc0: f_1019d9b0 (start).
   - player-state predicate f_10087070 turning true: flag 0x800 (pause). Turning false: flag 0x1000 (resume).
   - KO countdown menus pause with flag 0x800: f_1012f4c0 and f_1012f530 (`menu    dead    `) and f_10142e60 (`menu    mp_dead `).
   - In the host, enable 0 or 1 restarts the full period (`idle_restart`). Original resume-restart is cited from survey-485f-h11.
8. Quirk (host code and survey-485f-h11 polcore reading): expiry is reached only after the warn tick. A deadline that passes without a warn tick does not expire.

### Kuluu now (`idle_disconnect.rs`)

| Item | Original | Kuluu | Reason class |
|---|---|---|---|
| Key press | counts | counts | matches the rule |
| Key release | counts | ignored | `needs-fix` (minor) |
| Mouse buttons | button down only (left, right, probably middle) | any button, press or release | `needs-fix` (kuluu-next-vxne.36) |
| Mouse motion, wheel | ignored | count | `needs-fix` (kuluu-next-vxne.36) |
| Pad | any buffered button or axis event | Button and Axis events | matches, if axis noise thresholds agree (live check) |
| Warning | once at period - 60 s, log only | once at remaining <= 60 s | matches |
| Expiry | only after a warning | at remaining <= 0, with or without a warning | original quirk; `reference-defect` if it differs |
| Pause | modes 0x70/0xe0/0x80, exit from 0x40, KO menus, player-state flag | restarts while stage is not InZone | `undecided` until a live check |
| Expiry packets | no direct 0x0E7 send seen; gamecore goes offline | ReqLogout ShutdownOn, then Disconnect (`send_final_requests`) | `undecided` until a packet capture |
| Ending dialog | string 7/0x96; OK handler f_1019dab0 | refusal_text 149 or observed fallback; exits on OK or after 10 s | text matched survey-8409-c; the index offset was not checked |

## Paired-trial recipes

### vxne.9.4

- Fixture: a leased pair on xi-trial (sender A, receiver B) in one zone, in a party and a linkshell. B has the baseline profile. B's run has the identified `vulgar2.dic` (SHA-256 d0f945de...) in its private Viewer namespace, as survey-unch94 prepared it.
- Reference leg: needs a reference host that runs the original mask for slots 362/363 (kuluu-next-udw2). The unpatched pin shows no masking.
- Inputs, B ON: A sends `test fuck test` and the control `test hello test` on say, shout, tell, party, linkshell, emote and yell. Then B selects OFF, and A repeats.
- Expected: with ON, B shows `test ???? test` and keeps the sender name. The control is unchanged. With OFF, both lines are plain. Lines received before a toggle keep their form. No packet is sent on toggle.
- Timing does not matter. Capture B's log frames and the 0x017 mode and flags of each line.
- Kuluu can be scored against this spec plus the survey-unch94 emulation if the patched reference is not available. Record that as a static-spec comparison, not a paired match.

### vxne.9.5

- Fixture: one leased trial character in a stable town spot. Auto-Disconnect 10 min. Use a real input device (CUA or hardware), not control-port or synthetic SDL injection (survey-485f-w4).
- Reference leg: needs a host where slot 1148 sets activity (kuluu-next-udw2). The unpatched pin only shows the no-input expiry (survey-8409-c).
- Inputs and expected times, from commit at t=0:
  1. No input: warning near 9:00, execute near 10:00, then the ending dialog.
  2. One key at 8:30: no warning at 9:00; warning near 17:30.
  3. Mouse motion and wheel only, from 8:00 to 10:00: warning near 9:00 and expiry near 10:00 as in case 1.
  4. One left click at 8:30: same result as case 2.
  5. One key release only (press before t=0, release at 8:30): same result as case 2.
  6. OFF over 12:00: no warning, no expiry.
  7. Pause: start a cutscene or event at 8:30 and finish it after 10:00. Expect no expiry during the event, and a full new period after it.
- Capture warning and execute timestamps, the ending dialog, and a packet capture around expiry (0x0E7 or none). Then restore Auto-Disconnect OFF.

## Open questions

1. Retail names of 0x017 modes 13-35 and of mode words 0x40, 0x70, 0x80, 0xe0. This pass names them only by format and behaviour.
2. Whether the expiry sends any game packet before going offline. A live packet capture is needed. The pinned host's slot 1150 does nothing.
3. Which player state f_10087070 tests (entity +0x128 bit 15, +0x12c bit 13, f_100956c0). Probably event or lock states. Needs a live check.
4. Whether original polcore restarts the full period on resume, or keeps the remaining time. The host restarts.
5. String table 7 entry 0x96 against Kuluu `refusal_text::AUTO_DISCONNECT_ENDING` 149. The text matched the observation. The index base was not checked.
6. Purpose of the f_101cb820 callers.

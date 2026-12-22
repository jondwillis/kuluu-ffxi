# Speaker and GM tell window triggers (static research, 2026-12-01)

Actor `survey-d4e1-w10`, session survey-d4e1. Static research only: no client was launched.
This note answers gap 8 of `docs/two-client-social-paired-observations-20261201-w8.json`.
It also covers the GM tell question for kuluu-next-f6s0.32.3.

## Evidence identity

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean tree.
- Game: `FFXiMain.dll` 30261102_0 (live trials record sha256 `d809ebe3...7d48fb`).
- Static input: `generated/all/funcs_0NN.c` (generated 2026-10-26) and `generated/FFXiMain.unpacked.dll`.
  The unpacked image sha256 starts with `5c6c462ba3d316c0`. Image base 0x10000000.
- Method: the per-instruction comments in the generated C were read as a disassembly listing.
  Behaviour is described below in plain words. No generated code is copied.
- Server lead (reachability only, not a correctness authority): vendored LSB `vendor/server`,
  `scripts/enum/msg.lua` and `src/map/packets/s2c/0x017_chat_std.{h,cpp}`.

## 1. Speaker windows `spoolmsg` and `splmsg2`

### Trigger

The speaker windows open when a chat line arrives on a channel set to **Hold** in
Config > Chat Filters. No other path opens them in this build, except the log mode 5 path that closes them.

1. Chat Filters stores Hold as a bit mask in config id 0x34. A change callback copies it to the chat manager.
2. When a line is added to the log, the client builds a 0x40-byte line attribute record.
   Byte +0x12 of that record is the "speaker state".
3. The state is 2 only if the line's log mode has its Hold bit set. Mode to bit:

   | Hold bit (mask) | Log modes |
   |---|---|
   | 0x001 | 1, 9 (Say; 9 seen for Say in the 20261201b trial) |
   | 0x002 | 2, 3, 0x0A, 0x0B (0x0A seen for Shout) |
   | 0x004 | 4, 0x0C (0x0C seen for Tell) |
   | 0x008 | 5, 0x0D |
   | 0x010 | 6, 0x0E |
   | 0x020 | 7, 0x0F |
   | 0x040 | 0xD2 |
   | 0x080 | 0xD3, 0xD4 |
   | 0x100 | 0xD5, 0xD6 |
   | 0x200 | 0xDB, 0xDC |
   | 0x400 | 0xDD, 0xDE |

4. For a state 2 line, the add-line routine passes the line to **both** speaker sinks at once.
   Each sink opens its window if it is not open, then word-wraps the line into its entry list.
   `spoolmsg` belongs to log window 1 and `splmsg2` to log window 2.
5. Modes 0x98 and 0xBE get state 1 unconditionally. State 1 feeds `rem4line` / `rem4li2`, not the speaker windows.

The w8 trial used the default filters (OFF/ON only). That explains why Say, Shout and Tell opened no speaker window.
The 20261201b trial set Say Hold and Tell Hold, but did not read the menu stack for `spoolmsg`.

### Panel behaviour (medium confidence)

- Panel height is lines x 16 + 4 units. The panel hides when it has 0 lines.
- An entry is removed when its timer reaches 0 or its index passes 8.
- The timer counts down by frame time from the log's line time.
  Config 0x11 sets log 1 line time and 0xC6 sets log 2 line time (-1 copies 0x11).
  The line time is seconds x 60, with a 3.0 s floor.
- The log update also routes held lines that scroll out of the visible log into the panel, at most 4 panel lines.
  The visible log shrinks by the panel line count.
- Log mode 5 (full-screen log) closes both speaker windows and opens `fulllog`.
- The `splmsg2` close entry closes `spoolmsg`, not `splmsg2`. Treat this as a possible reference defect until a trial checks it.

### Locators

| Item | Locator |
|---|---|
| Layout names | `spoolmsg` 0x1036f914, `splmsg2` 0x1036f928, `rem4line` 0x1036f8ec, `rem4li2` 0x1036f900, `fulllog` 0x1036f96c |
| Sink open-and-add (vtable slot 0x48) | f_10136e60 (spoolmsg), f_10136f00 (splmsg2); wrap f_10136fd0; entry ctor f_10137580 |
| Sink close (slot 0x4c) | f_10136eb0, f_10136f50 |
| Sink vtables | spoolmsg 0x10333a40, splmsg2 0x10333a90, base 0x10333ae0 |
| Sink creation and log attach | f_10165070; globals 0x105781d4 / 0x105781d8 attach at log +0x1c |
| Add line to log | f_10127c00 (state 2 check near 0x10127d97) |
| Line attribute builder | f_101273c0 |
| Hold mask copy (config 0x34) | f_101aaa30, registered near 0x101a9376; chat manager +0x6404c |
| Chat Filters menu | load/save f_10197f50 / f_10197f90; cycle f_10198080; row state f_10198240; row table 0x10379a28 |
| Panel per-frame update | f_10137270; timer f_101375e0 |
| Log update and mode 5 | f_10162560, f_101626e0, f_10161aa0; line time f_10162ea0 |

Chat Filters row state values: 0 OFF, 1 ON, 2 Hold, 3 a Tell-specific state tied to config 0x47.
Row 0 is Say with Hold bit index 0 (mask 0x001).

### Staging recipe (likelihood: high for `spoolmsg`, medium for `splmsg2`)

On the receiving reference client, in the launcher baseline profile:

1. Open Config > Chat Filters. Cycle Say to Hold (OFF, ON, Hold).
2. Have the partner client `/say` a short line.
3. Read the menu stack at once. Expect `spoolmsg` and probably `splmsg2` in the open list.
4. Capture a frame. Expect a panel of at most 4 wrapped lines tied to the log area.
5. Send a burst of more than 8 lines, then wait past the line time. Record when entries leave and when the panel hides.
6. Repeat with log window 2 enabled to see where `splmsg2` draws.
7. Repeat with Tell Hold (expect the Tell mode 0x0C path) and Shout Hold.
8. Restore Say, Tell and Shout to their saved states. Config 0x34 persists in the character config.

No packet injection is needed. Ordinary Say from the second client is enough.

### Open questions

- Does `splmsg2` draw anything while log window 2 is hidden? Both sinks receive every held line.
- Exact panel lifetime: per entry or per panel, and whether it restarts on each new line.
- Whether the `splmsg2` close slot closing `spoolmsg` has a visible effect.
- Which Chat Filters rows map to Hold bits 1 to 10. Only Say (row 0, bit 0) is certain.

## 2. GM tell window `gmtell`

### Trigger

The `gmtell` window opens for an s2c 0x017 chat packet with **kind 0x0C**.
It is a GM multiple-choice prompt, not a display of an ordinary GM tell.
A tell from a GM is kind 3 with flag bit 0 set; that only adds a `[GM]` prefix to the log line.
This explains the w8 result `>>Surveyref : gm tell two` with no window.

Flow:

1. The 0x017 handler gets kind 0x0C. It passes the sender name and the message text to the GM prompt store.
2. The store has 4 slots. If a busy flag is set, the client stores nothing.
   Instead it sends an automatic tell to the sender with system message 9/0x82.
   If all 4 slots are full, it sends an automatic tell with system message 9/0x83.
   Otherwise it copies the name and the text into the first free slot and marks it in use.
3. A per-frame poll in the main game update checks the slots.
   - With no prompt open, it opens the first in-use slot.
   - Opening tokenises the text. Separators are space and tab. A token that starts with `"` runs to the next `"`.
     Double-byte characters are skipped as pairs.
   - The first token is the prompt title. Up to 8 more tokens become choices 1 to 8.
   - If the title is empty or there are no choices, the client closes the prompt and frees the slot silently.
4. While the prompt is open, the poll reads the menu result.
   - No result yet: keep waiting.
   - A choice: send an automatic tell to the sender. The text is system message 9/0x86, filled with the player name, the title and the choice text.
   - Cancel (result 0xFF or negative): send system message 9/0x85, filled with the player name and the title.
   - If the busy flag is set while a slot is in use: send 9/0x84, filled with the player name and the title, then close.
   - The store-time replies 9/0x82 and 9/0x83 are sent as plain text.
   Each outcome closes the window and frees the slot. The next stored slot then opens.

### Wire contracts (interoperability facts)

Provenance: the reads of the pinned reference's 0x017 handler and reply builder above.
The vendored LSB `0x017_chat_std.h` agrees on the s2c layout (lead only).

s2c 0x017 chat (GM prompt use):

| Offset | Size | Field |
|---|---|---|
| 0x00 | u16 | id 0x017, size in words in the upper 7 bits (`id | words << 9`) |
| 0x02 | u16 | sync (the addon host fills it) |
| 0x04 | u8 | kind; 0x0C selects the GM prompt |
| 0x05 | u8 | flags; bit 0 GM marker, bit 3 extended block. Use 0 for the prompt. |
| 0x06 | u16 | zone or extra data; not used by the prompt path |
| 0x08 | 15 bytes | sender name; the automatic replies go to this name |
| 0x17 | variable | text, NUL terminated; LSB caps it at 150 bytes |

c2s 0x0B6 tell (the automatic reply):

| Offset | Size | Field |
|---|---|---|
| 0x04 | u8 | 3 for every GM prompt reply |
| 0x05 | u8 | 0 |
| 0x06 | 15 bytes | target name, NUL terminated (the prompt sender) |
| 0x15 | up to 150 bytes | message text, from system message table 9 entries 0x82 to 0x86 |

Other kinds in the same handler, for reference: 0 Say, 3 Tell, 4 Party, 5/0x1B/0x1E Linkshell,
6/7 system banner, 8 Emote, 9 to 0x0B dropped without output, 0x21 Unity, 0x22/0x23 Assist.

### Locators

| Item | Locator |
|---|---|
| s2c 0x017 handler | f_100e37a0; kind 0x0C case near 0x100e3cb7 |
| GM prompt store | f_100a40a0; slots 0x10485a78 + i x 0x140 (name), text at +0x3c, in-use byte at +0x13c |
| Per-frame poll | f_100a3d00, called from the main game update f_10096640 at 0x10096bb9 |
| Open slot, tokenise, add choices | f_100a3f10; tokenizer f_100a3fe0; title f_1014df50; choice f_1014df90; result f_1014e1c0 |
| Window open / close | f_100a4060 -> f_1015eac0 opens layout `gmtell` (0x103762c4); f_100a3ed0 and f_1015eb70 close it |
| Slot reset | f_100a3cd0, called at 0x100939d3 |
| Busy flag | byte 0x10487e48; set at 0x10095345 and 0x100967a1, cleared at 0x10093799 |
| Reply builder (c2s 0x0B6) | f_100e3570 |
| Player name for replies | f_100a3ea0 |

### Paired observation (2026-12-01, `survey-e1c4-xf`)

Reference `4cb22de`, game 30261102_0, baseline profile, two trial characters.

- A kind 0x0C prompt from any sender opens the window. No chat line shows the prompt.
- The window is a left panel on the top edge of the chat log, with a title line and a hand at the choice row.
- A pick sends `GMTELL(<own name>): Question(<title>): Result (<choice>)`. Cancel sends `Result (Canceled.)`.
- Prompts open one at a time in arrival order. Six rapid prompts gave four windows.
- Prompts 5 and 6 got `Currently four GMTELL's have been received. This GMTELL was invalidated.`
- The layout of more than three choices was not observed.

### Staging recipes

**A. `!menu` GM command (likelihood: high; preferred).**
LSB sends its scripted "custom menus" as s2c 0x017 kind 12 (`GM_PROMPT`) with sender name `_CUSTOM_MENU`.
The text is a quoted list, `"Title""Option 1""Option 2"`, which the reference tokenizer accepts.
The answer returns as a c2s 0x0B6 tell to `_CUSTOM_MENU`; the server routes it to the menu callbacks.
Server lead: `vendor/server` commit 73e01519, `CLuaBaseEntity::customMenu`, `0x0b6_chat_name.cpp`,
and `scripts/commands/menu.lua` in the read-only `/Users/jon/src/ffxi` copy (permission 1).
So the `gmtell` window is reachable on the trial server without injection:

1. On the reference client's GM character, type `!menu`.
2. Expect `gmtell` in the menu stack, title "Test Menu (Play Effect)" and three options.
3. Pick an option. Expect the server's NS_SAY line "Option N Selected" and an emote animation.
4. Repeat and cancel. Expect "Test Menu Cancelled".
5. Capture the outgoing 0x0B6 to record the reply text for system messages 9/0x86 and 9/0x85.

`!quest`, `!mission` and `!minigame` also open custom menus. Home point and some quest confirmations use them too.
Confirm that the trial image (digest in `scripts/trial-server/compose.yaml`) has `!menu`; the vendored copy is a lead.

**A2. `!exec` with a free-form prompt (likelihood: high).**
Use this to test unquoted tokens, a GM-style sender, and the queue. The trial server has `!exec` (permission 4).

```
!exec player:printToPlayer('Survey Yes No', 12, 'Partnername')
```

- With the partner's name as sender, the partner receives the automatic reply tell.
- Send 5 prompts quickly to see the 9/0x83 "slots full" reply.
- Keep each GM chat line within 136 bytes; the server rejects longer GM lines.

**B. Packet injection (likelihood: high).**
Use the addon host `xi.packets.inject(false, bytes)` on the reference client.
Build the body from the s2c table above: kind 0x0C, flags 0, sender name at 0x08, text at 0x17.
Pad to a multiple of 4 bytes and set the size field in words.
The survey-d4e1-w3 0x075 trial found that injected packets apply with the next server buffer.
Send a self `/tell` to force one.

**C. Help desk path (likelihood of a link: low).**
No evidence links `gmtell` to the help desk or the GM call menu in this build.
The `query` layout (0x103762b0) closes next to `gmtell`, but this research found no shared trigger.
Treat the help desk reply path as a separate question.

### Open questions

- What the busy flag means. It is set in two main-update paths and cleared in one; its game state is unidentified.
- The exact text of system messages 9/0x82 to 9/0x86. They come from a data table, so a live trial must read them.
  Kuluu source assumes the choice reply reads `GMTELL(name): Question(title): Result (option)` and the cancel reply `Canceled.`.
  The argument order above fits that form, but no reference capture confirms it.
- Whether the choice list wraps, scrolls or shows numbers, and the window placement.
- Whether a kind 0x0C packet with flag bit 0 set behaves differently. The prompt path does not seem to test the flag.

## Kuluu status (by source, not a paired trial)

- Speaker windows: no Kuluu code names `spoolmsg`, `splmsg2` or a Hold panel. Reason class `needs-fix`.
- GM prompt: `kuluu-session/src/session/mod.rs` (`decode_custom_menu`) turns kind 12 into an event dialog.
  It does this only when the sender is `_CUSTOM_MENU` and the text is a quoted list. Differences from the reference:
  - Kind 12 from any other sender becomes a plain chat line. The reference opens `gmtell` for every sender. `needs-fix`.
  - Unquoted space-separated tokens are not split. `needs-fix`.
  - No 8-choice limit, no 4-slot queue, and no 9/0x82 or 9/0x83 automatic replies. `needs-fix`.
  - The prompt draws as the event dialog, not as a separate `gmtell` window. `undecided` until a reference frame shows the layout.

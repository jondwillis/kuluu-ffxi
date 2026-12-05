# Assist channel (/assistj, /assiste): static research

Census gap 168: "Assist channel (/assistj, /assiste) delivery and Assist chat warnings".
Owner Bead: `kuluu-next-1yjl.35`.

## Sources

- Actor: `survey-e1c4-zl`. Date: 2026-12-02. Host: Mac mini (`JonathaMini8044.lan`).
- Method: static reading of the generated C, its per-instruction comments, the unpacked DLL data and game DATs. No client launch.
- Reference pin: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Local reference changes: none.
- Game: 30261102_0 (`build/game-installs/30261102_0`).
- `generated/FFXiMain.unpacked.dll` sha256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Image base 0x10000000.
- Function locators are `f_<address>` in `reference/xi-on-anything/generated/all/funcs_NNN.c`. Line numbers apply to this pin only.
- DAT tables (30261102_0):

| Table | Path | File id | sha256 prefix |
|---|---|---|---|
| System messages | `ROM/27/76.DAT` | 7031 | `0d9a5d99` |
| Errors | `ROM/165/70.DAT` | 55646 | `461a985b` |
| Notices | `ROM/165/72.DAT` | 55648 | — |
| Config labels | `ROM/165/74.DAT` | 55650 | `3721d3fd` |
| Help | `ROM/165/75.DAT` | 55651 | `29de04d7` |
| Menu labels | `ROM/165/76.DAT` | 55652 | — |

- Reused evidence:
  - `docs/speaker-message-window-research-20261202.md` (Hold bits 9 and 10).
  - `docs/config-page-observations.md` (Font Colors, Log Chat rows, Q key text).
  - `docs/chat-filters-paired-observations-20261202.json`.
  - `docs/two-client-social-paired-observations-20261201.json` and `-w8.json` (charlnk menu order).
  - The `survey-e1c4-yf` staged delivery trial, recorded in Bead comments on `kuluu-next-1yjl.35`. Its fixture helpers are untracked trial files.
  - Bead comments on `kuluu-next-1yjl.35` and `.46` (server rules, earlier receive-path survey by `survey-e1c4-wy`).
- Server: LSB trial image on `xi-trial`. It has AMAN, `ASSIST_CHANNEL_ENABLED` and c2s 0x0B7. The vendored `vendor/server` has no 0x0B5 Assist or AMAN source; server rules come from the Bead comments.
- Hints only, not authorities: bg-wiki "Assist_Channel" and "Mentor", ffxiclopedia "Assist_Channel", the PlayOnline notice cited by the Bead.
- Evidence status: static only. Every rule below needs a paired live trial before any row moves.

## Findings

### F1. Commands, aliases and modes

Command table entries are 0x18 bytes: name[20], u16 id, u16 group.

| Command | Address | Id | Group |
|---|---|---|---|
| `/assistj` | 0x10356588 | 9 | 0xE3 |
| `/aj` | 0x103565a0 | 9 | 0xE3 |
| `/assiste` | 0x103565b8 | 0xA | 0xE3 |
| `/ae` | 0x103565d0 | 0xA | 0xE3 |
| `/assistjsw` | 0x103576e0 | 0x92 | 0x121 |
| `/assistesw` | 0x103576f8 | 0x93 | 0x121 |

- The handlers are f_10078be0 (`/assistj`, funcs_008.c:40077) and f_10078d80 (`/assiste`, funcs_008.c:40941).
- The input prefix classifier f_101aee10 (funcs_030.c:6451) maps `/assistj ` and `/aj ` to input channel 0xE, and `/assiste ` and `/ae ` to 0xF. The constructor f_101ae860 (funcs_030.c:3327) sets the prefix lengths.
- Log modes: sender echo J = 219 (0xDB), received J = 220 (0xDC), echo E = 221 (0xDD), received E = 222 (0xDE).
- The Q key binding is set in f_101af710 (funcs_030.c:11571, 0x101af8ed–0x101af948). Binding 0xB4 has two drafts.
  - Language 0 (Japanese): first `/assistj `, second `/assiste `.
  - Other languages: first `/assiste `, second `/assistj `.
  - Flag bit 7 at +0x18 swaps the order for languages 2 and 3.
  - The English reference opened `/assiste `. This agrees.

### F2. Send packet

The handler calls the chat sender f_100e3400 (funcs_014.c:79787) with (kind, arg, text).

c2s 0x0B5 layout:

| Offset | Field | Assist value |
|---|---|---|
| 4 | kind | 0x22 (J) or 0x23 (E) |
| 5 | arg | 0 |
| 6 | text | at most 150 bytes, NUL-terminated |

- The handler parses the argument through f_10078350. It converts auto-translate text through f_10191100. Empty text returns with no packet.
- The sender pre-check table at 0x100e3554 covers kinds 4 to 0x1E only. Party (4) needs a party (error 0x24). Linkshell kinds 5, 0x1B, 0x1E need a linkshell (error 0x25).
- Kinds 0x22 and 0x23 have no client-side check. The client sends without eligibility, mentor, language or cooldown checks.

### F3. Sender echo

After a successful send call, the handler adds a local echo line. The echo does not wait for the server.

- Plain form: format at 0x10359060 `%s(J) : %s` (E: 0x1035907c, `(E)`). Name from player +0x3c454.
- Rank-icon form: format at 0x1035906c `%c%c%s(J) : %s` (E: 0x10359088). The first byte is 0xEF; the second is the icon byte.
- Rank-icon conditions, all required:
  - MentorFlg is set: f_100e4830(8), SAVE_CONF byte 3 bit 1 at player +0x2cfd8 (funcs_014.c:89682, jump table 0x100e48d0).
  - Bytes +0x40e9b and +0x40e9c are both nonzero.
- Icon byte = (+0x40e9b) × 10 + (+0x40e9c) + 0x24. A value outside 0x2F–0x4C becomes 0x2F.
- The s2c 0x01B handler f_100f0a80 (funcs_016.c:612) stores packet bytes 0x64, 0x65 and 0x66 at +0x40e9a, +0x40e9b and +0x40e9c. LSB names them `can_thumbs_up_mentor`, `mentor_rank` and `mastery_rank`.
- So the icon is mentor_rank × 10 + mastery_rank + 0x24.
- The echo goes through f_10129090 with mode 219 (or 221). Then f_101af150 runs.
- SAVE_CONF arrives in s2c 0x0B4. f_100e4f90 (funcs_014.c:93250) copies 12 bytes to +0x2cfd8. Index 7 = MentorUnlockedFlg, 8 = MentorFlg, 9 = NewAdventurerOffFlg.

### F4. Receive path (from `survey-e1c4-wy`, confirmed at this pin)

- s2c 0x017 handler: f_100e37a0 (funcs_014.c:82017).
- Kind 34 (0x22) shows in mode 220. Kind 35 (0x23) shows in mode 222 (f_100d9b20, funcs_014.c:65).
- Spam matcher f_100da5e0 (funcs_014.c:4492) and the blacklist f_100e0a50 (funcs_014.c:59034) apply. Byte 5 bit 0 skips the blacklist.
- Rank-icon format f_100da2a0 (funcs_014.c:3089). Plain format f_100da380 (funcs_014.c:3524). Both add the `(J)` or `(E)` tag.
- A line with a rank icon gets line attribute 0x20. The charlnk menu reads that attribute (F6).
- Received Assist text is not auto-translate converted by the client.

### F5. Display and filters

- Chat Filters rows Assist J and Assist E (`/assistjsw`, `/assistesw`) are server bits. They go out in c2s 0x0DB. Kuluu masks: J 0x80000, E 0x100000.
- The client does not filter lines it already received. The existing matched row covers injected modes 220 and 222.
- Notices on toggle (`ROM/165/72.DAT`): 339 / 340 "The /AssistJ chat filter is currently enabled." / "...disabled."; 341 / 342 the same for /AssistE.
- Chat Filters Hold: bit 9 (0x200) covers modes 0xDB and 0xDC. Bit 10 (0x400) covers 0xDD and 0xDE. Rows cycle OFF, ON, Hold.
- Font Colors: Chat list rows 204 "Sample(J): AssistJ text color" and 205 "Sample(E): AssistE text color" (`ROM/165/74.DAT`). Labels 42 and 43 name the rows.
- Log Chat list: Assist J and Assist E rows in Window 1 and Window 2.
- Config label 128: "Chat: /AssistE or /AssistJ" (Q key help).
- Observed earlier: received J is blue; echo E is cyan. Default RGB values are not yet recorded.

### F6. Moderation: charlnk line menu and Mute List

The full-screen log line menu is f_10139f50 (funcs_021.c:93440, jump table 0x1013a22c). Enable logic: f_10139dc0 (funcs_021.c:92615). Confirm wiring: 0x1013a14c–0x1013a1eb.

Observed order: Tell, Request, Cancel Request, Copy to Clipboard, Search, Target, Warn Player, Thumbs Up, Mute Player.

| Item id | Label | Help | Confirm | c2s 0x0B7 kind | Sender |
|---|---|---|---|---|---|
| 6 | Warn Player | 1043 | 1047 "Issue a warning?" | 0x25 | f_1013a350 (funcs_021.c:95349) |
| 8 | Thumbs Up | 1051 | 1048 "Give a thumbs up?" | 0x24 | f_1013a390 (funcs_021.c:95491) |
| 7 | Mute Player | 1044 | 1049 "Add to the Mute list?" | 0x26 | f_1013a370 (funcs_021.c:95420) |

Enable gates, only for lines of mode 0xDC or 0xDE:

- Lines of other modes: items 6, 7 and 8 are disabled.
- Player is not a mentor: Warn is disabled. Mute is disabled unless GM level ((+0x128 >> 11) & 7) ≥ 3 or mastery_rank (+0x40e9c) ≥ 6.
- Line lacks attribute 0x20: Thumbs Up and Warn are disabled.
- Line has attribute 0x20: the items stay enabled if the player is a mentor, or if `can_thumbs_up_mentor` (+0x40e9a) is 1, 2 or 3. Otherwise Thumbs Up and Warn are disabled.

c2s 0x0B7 builder f_100e3650 (funcs_014.c:81181):

| Offset | Field |
|---|---|
| 4 | kind (0x24–0x27) |
| 5 | arg |
| 6 | name, at most 15 bytes; first letter uppercased when [0x104e1ca4]+4 > 1 |
| 0x15 | text, at most 150 bytes; moderation callers pass `" "` (0x103502b8) |

Size is 0x16 + text length.

Mute List (menu label 189, `ROM/165/76.DAT`):

- Menu f_1020e310 (funcs_036.c:81753). Removal sends kind 0x27 through f_1020e370 (funcs_036.c:81931). Confirm 1050 "Remove from the Mute list?". Help 1045 and 1046.
- Gate f_1020e2a0 (funcs_036.c:81511): removal is disabled, with help 1052 "You do not have the ability to remove someone from the Mute list.", unless mentor, mastery_rank ≥ 6, or GM level ≥ 3.
- Empty list: error 199 "No characters are currently muted." (`ROM/165/70.DAT`).
- Notices 335–338 (`ROM/165/72.DAT`): "Target added to Mute list.", "Failed to add target to Mute list.", "Target removed from Mute list.", "Failed to remove target from Mute list."

#### Mute List source and removal (static, `kuluu-next-njac`, 2026-12-04)

Build read: `generated/FFXiMain.unpacked.dll` sha256 `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde`. This build differs from the one above, so its addresses differ. In this build the Mute List functions are f_1020cd00 (remove item), f_1020cd60 (confirm callback) and f_1020cc90 (gate). Mastery rank sits at +0x40dec.

No map-server packet fills the Mute List. The list is a search-server (TCP) player search, shown in the shared search result window.

- Opener f_1007ca40 sets the current zone as the area and then clears the area criterion. It sets the flags criterion to 0x20000000 (filter bit 0x40). It then sends a search through f_100d8c60.
- Request: search packet type byte at 0x0B is 0x00, the same as `/sea all`. The criteria list starts with the name criterion (5-bit id 0). Then comes criterion id 6, present, with a 16-bit value of 0. The list ends with the 5-bit trailing tag 0x16 and the 32-bit value 0x20000000. The request is padded to a byte.
- The server is asked for players whose 32-bit FLAGS2 field (player-entry tag 0x16) has bit 29 set. That bit is presumably the muted flag.
- Response: the ordinary player-search answer (type 0x80). The player-entry decoder f_101061d0 reads it, using the same tag set as `ffxi-proto/src/search.rs`.
- Title: label 189 "Mute List" (`ROM/165/76.DAT`) shows only when the window is in search mode 1, filter bit 0x40 is set, and the flags criterion equals 0x20000000 (f_1020bf90, f_1020c440).
- Row menu: f_1020ce40 disables items 0x0A, 0x0C and 0x0E in Mute List mode.
- Removal: item 5 opens confirm 1050 "Remove from the Mute list?" with the row name. A confirm sends c2s 0x0B7 kind 0x27, arg 0, name = row name, text `" "`. The client does not delete the row; a reopen asks the server again.
- Removal gate: item 5 is disabled, with help 1052, unless the player is a mentor (f_100e47c0(8)), has mastery rank ≥ 6, or has GM level ≥ 3.

A synthetic map-packet injection cannot fill this list. A fixture needs a search-server answer whose entries carry FLAGS2 bit 29, or a server whose search honours that flag.

LSB answer (`kuluu-next-mlai`, source `build/lsb-server/src/search/data_loader.cpp` at the pinned revision): the search server honours tag 0x16. The request parser stores the 32-bit value as the flag filter. A session with `char_flags.muted = 1` gets FLAGS2 bit 29. The filter keeps entries that share any other set bit. Only online characters (`accounts_sessions`) are listed. No search provider is needed. Recipe: `python3 scripts/assist_mute_sql.py stage --char-id N`, log in, open the list; `list` prints the matching read-only SELECT; `restore` clears it.

### F7. Server reply messages and warnings

The client has no local Assist warnings except menu enables. The server sends all warnings. Text is in the system table `ROM/27/76.DAT`. `<n>` is a name substitution. Log mode is the `0x1F` byte.

| Id | Mode | Text |
|---|---|---|
| 306 | 121 | You have given a thumbs up to `<n>`'s message. |
| 307 | 121 | You have given a warning to `<n>`'s message. |
| 308 | 123 | An error has occurred. |
| 309 | 123 | You have reached the maximum number of thumbs up that can be issued. |
| 310 | 123 | You have reached the maximum number of warnings that can be issued. |
| 311 | 121 | `<n>` has added `<n>` to the Mute list. |
| 312 | 121 | That individual is already on the Mute list. |
| 313 | 121 | `<n>` has removed `<n>` from the Mute list. |
| 314 | 121 | You have received a thumbs up for your message. |
| 315 | 121 | Someone has issued you a warning for your message. |
| 316 | 123 | Only mentors may chat in this channel. |
| 317 | 121 | You will no longer be able to chat in this channel in `<num>` [minute/hour][/s]. |
| 318 | 121 | You are no longer able to chat in the Assist channel. We recommend that you visit a linkshell concierge ... following areas: (three zone names). |

- Carrier (static, `kuluu-next-njac`, 2026-12-04): s2c 0x009 (handler f_100fbd40) and s2c 0x053 (handler f_100a2000) both pass one record to f_100a1ab0. That function looks MesNo up in message table 6, which is this file. The 0x009 fixture std-message-324 printed entry 324 on the reference.
  - 0x009: MesNo u16 at 0x0A and Attr u8 at 0x0C. If Attr bit 0x10 is set, the client drops the line for a blacklisted UniqueNo (u32 at 0x04). Data text from 0x0D holds key/value pairs: `CasUniqueNo`, `TarUniqueNo`, `Para0`–`Para3`, `Mode`, `string2`, `string3`. Each key is found by substring; leading spaces and tabs before the value are skipped. String values are copied up to 24 bytes and stop at a space, tab or NUL.
  - 0x053: u32 at 0x04 is Para0, u32 at 0x08 is Para1, and u16 at 0x0C is MesNo. It has no string fields.
  - Message code `0x1C NN` prints name slot NN. Slot 2 is `string2` and slot 3 is `string3`, so only 0x009 can fill them. 311 and 313 read slot 3 first (the actor) and slot 2 second (the muted player).
- 335–338 are not in this table, which has 326 entries; they are in `ROM/165/72.DAT`. A MesNo past the end of table 6 prints nothing, so neither 0x009 nor 0x053 can show them. The route that prints them is not found.
- Zone-in notice (LSB zone dialog `ASSIST_CHANNEL`): "You will be able to use the Assist Channel until #/#/# at #:# (JST)." Mode 121.
- An ineligible sender sees only the local echo. The server drops the text silently. This explains the echo-only result in the earlier unstaged trial.

## Kuluu today

| Area | State | Locator |
|---|---|---|
| `/assistj`, `/assiste` | Bare-command errors; no sender | `kuluu/src/view_native/slash_commands.rs:2541–2542` |
| `/aj`, `/ae` aliases | Absent | `slash_commands.rs` (no entries) |
| `/assistjsw`, `/assistesw` | Toggle Chat Filters J/E | `slash_commands.rs:339–348` |
| Filter notices 339–342 | Present | `kuluu/src/client_options.rs:177–178, 1088–1099` |
| Chat Filters server bits | J 0x80000, E 0x100000 in c2s 0x0DB | `kuluu/src/config_pages/server_fields.rs:32–33` |
| Compose kinds 34/35 | Absent | `kuluu/src/text_input/chat.rs:110–120` |
| Received kinds 34/35 | Fall to `Other`, grey, no tag | `kuluu-session/src/state.rs:380` |
| Proto chat kinds, c2s 0x0B7 | Absent | `ffxi-proto/src/map.rs` |
| Q key | Always `/assiste ` | `kuluu/src/view_native/key_drive.rs:1380`, `input.rs:616` |
| Font Colors J/E | Rows exist; no channel; default [140,170,255] unverified | `kuluu-render/src/hud/config_submenu/rows.rs:206–221` |
| Mentor flag | Self flag tracked from 0x037 | `kuluu-session/src/state.rs:2742` |
| 0x01B rank bytes, SAVE_CONF bits | Not used for chat | — |
| charlnk Warn / Thumbs Up / Mute, Mute List | Absent | — |
| Messages 306–318 | Generic system-message path only; not checked | — |

## Trial recipe

Use `xi-trial` with a leased pair. Follow the bead-cycle lease rules. Stop on "held by".

1. Sync: `python3 scripts/hub_push.py --sync`.
2. Lease alone first:
   - `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-1yjl.35`
   - For observer and filter cases, add one reference account: `--pool reference`.
   - Add `server:lock` only for a server restart or settings change.
3. Snapshot every leased charid. In `xi-trial-database-1` (`docker --context xi-trial exec -i`), run `mariadb-dump --no-create-info --skip-extended-insert --order-by-primary --skip-dump-date --compact` over every table with a `charid` column, with `--where="charid in (...)"`. Save it as `before.sql`. Save the `accounts_sessions` rows.
4. Stage (LSB):
   - `UPDATE chars SET mentor=1, languages=2 WHERE charid IN (...)`. Use languages=1 for a J sender case.
   - Complete Records of Eminence 1448: `!completerecord 1448 <name>`.
   - Move to an assist zone: `!zone 235` (Bastok Markets).
   - Re-zone once. LSB computes eligibility at zone-in. Expect the mode 121 `ASSIST_CHANNEL` notice.
   - For rank icons, set nonzero mentor and mastery ranks so 0x01B bytes 0x65 and 0x66 are nonzero.
5. Cases, reference first, then Kuluu, same accounts and settings (baseline profile, verified):
   - A. `/assistj hello` and `/assiste hello` from each side. Record the echo mode, tag, colour and rank icon. Record the observer line mode (220/222), tag and colour.
   - B. `/aj` and `/ae` aliases. Q key first and second draft.
   - C. Ineligible sender (no staging): echo only, no observer line, no warning.
   - D. Observer Chat Filters J/E OFF, ON, Hold. Check server-side drop and Hold routing to the speaker window.
   - E. Font Colors and Log Window 1/2 rows for J/E. Record default RGB.
   - F. charlnk menu on received lines: with and without rank icon; mentor and non-mentor; mastery 6. Record enabled items.
   - G. Thumbs Up, Warn, Mute, Mute List removal. Capture c2s 0x0B7 bytes and replies 306–315, 199, 1052, 335–338.
   - H. Warnings and blocks: set the muted flag or the `[ASSIST]` warning charvars, then re-zone. Record 316, 317 and 318.
   - I. Optional: client-local injection of s2c 0x017 kinds 34/35 with and without byte 5 bit 3.
   - Capture packet order for A and G.
6. Restore:
   - Build delete-and-reinsert SQL from `before.sql` for every charid table, and apply it.
   - Reset `chars` columns (mentor, languages, zone, position).
   - Delete charvars `[ASSIST]Eligible`, `[ASSIST][Warnings]Cooldown`, `[ASSIST][ThumbsUp]Cooldown` and `[ASSIST][Evaluations]*`.
   - Remove the RoE 1448 completion. Clear Mute List rows.
   - Restore `accounts_sessions` rows.
   - Dump `after.sql`. Diff it with `before.sql`. Only session bookkeeping may differ.
   - Release leases: `BEADS_ACTOR=<actor> python3 scripts/lease.py release`.
   - Record the fixture result on the owning Bead.

## Proposed rows

Family `chat`. These are proposals only; the scorecard is unchanged. Each row names one implementable mechanism.

| # | Proposed row | Mechanism | Status | Reason class |
|---|---|---|---|---|
| 1 | Kuluu sends `/assistj` and `/assiste` as c2s 0x0B5 kinds 0x22/0x23, arg 0, with no client gate | Send path | missing (existing row, 1yjl.46) | needs-fix |
| 2 | `/aj` and `/ae` act as `/assistj` and `/assiste`, including the typed-prefix channel | Command aliases and prefix classifier | missing | needs-fix |
| 3 | Sender echo `<name>(J) : text` / `(E)` in modes 219/221, shown before any server reply | Local echo | missing (existing row, 1yjl.46) | needs-fix |
| 4 | Echo carries the rank icon when MentorFlg is set and both 0x01B rank bytes are nonzero | Echo rank icon (SAVE_CONF bit, 0x01B bytes) | missing | needs-fix |
| 5 | Received kinds 34/35 show in modes 220/222 with `(J)`/`(E)` tag, rank icon and assist colour | Receive formatting | different (existing row, 1yjl.46) | needs-fix |
| 6 | Font Colors Assist J/E rows colour modes 219–222, with the reference default RGB | Colour routing | different | undecided (default RGB unknown) |
| 7 | Log Window 1/2 Assist J/E switches route modes 219–222 | Log window routing | missing | needs-fix |
| 8 | Chat Filters Hold bits 9/10 send held Assist lines to the speaker windows | Hold routing | missing | needs-fix |
| 9 | Q key opens `/assiste ` (English) and `/assistj ` second, by language | Q key drafts (row with 6vlq) | different | needs-fix |
| 10 | charlnk Warn, Thumbs Up and Mute items follow the mentor, rank-icon and mastery gates | Line menu gates | missing | needs-fix |
| 11 | Confirmed Warn, Thumbs Up and Mute send c2s 0x0B7 kinds 0x25/0x24/0x26 | Moderation packet | missing | needs-fix |
| 12 | Mute List menu, removal gate (help 1052), kind 0x27, empty-list error 199 | Mute List | missing | needs-fix |
| 13 | Server replies 306–318 render with their text and modes 121/123 | System message rendering | undecided until observed | undecided |
| 14 | Zone-in Assist availability notice renders in mode 121 | System message rendering | undecided until observed | undecided |

Rows 13 and 14 may already pass through the generic system-message path. A trial decides.

## Open questions

1. Default Font Colors RGB for Assist J and Assist E.
2. Does LSB honour the Chat Filters J/E bits for Assist delivery? What does an observer see with each state?
3. Does a second Q press switch to the other Assist draft?
4. What does s2c 0x017 byte 5 bit 3 do (leading `0xEF 0x4D` icon)?
5. Which s2c packet carries messages 306–318? Probably 0x053.
6. Live confirmation of the item 6/7/8 gates, including the `can_thumbs_up_mentor` values 1–3.
7. Does the echo show for an ineligible sender in every case, or does the reference suppress it on any server reply?
8. LSB server rules (eligibility window, cooldowns, warning thresholds) are known only from Bead comments, not vendored source.

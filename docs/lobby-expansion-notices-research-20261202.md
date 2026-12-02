# Lobby expansion entitlement static research (2026-12-02)

Census gap: "Expansion entitlement and update notices in the lobby".
Owner Bead: `kuluu-next-f6s0.32.3`. This note is static evidence only. It does not change any scorecard row.
Refusal codes and their boxes are in `docs/login-refusal-research-20261202.md`. This note does not repeat them.

## Provenance

| Item | Value |
| --- | --- |
| Worker | survey-e1c4-yq (static survey, no client launch) |
| Host | JonathaMini8044 (Mac mini) |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean tree |
| Game | `30261102_0`, install `build/game-installs/30261102_0` (ROM..ROM9 present, no ROM10 or ROM11) |
| Evidence binary | `generated/FFXiMain.unpacked.dll` and `generated/all/funcs_*.c` (read as evidence, not copied) |
| XISTRING table 7 | file id 47, ROM/97/35.DAT, sha256 `174c2c8c63990f2d72ba1b38495d85eea512f1b4b1305c3bf3a31d8d165217f6` |
| XISTRING table 8 | file id 48, ROM/97/36.DAT, sha256 `38472e95c194ecf0fdad81a2163865d467ac120132aa11c222a97298c0d98e1e` |
| Kuluu source | `main` at `10fe468d` |
| Server source | `vendor/server/src/login/login_helpers.h`, `vendor/server/settings/default/login.lua` (staging only, not authority) |
| Settings | Not applicable. No launch, so no effective settings were read. |

Reused evidence:

- `docs/lobby-provider.md`: view packet layouts and provider recipe.
- `docs/lobby-login-bytes.md`: observed 0x26 `+0x84` = `0x0FFF`.
- `docs/lobby-session-paired-observations-20261128.json`, case `expansion-entitlement` (survey-8409-m).

## Wire contract

View packet 0x05 ("login good", 0x28 bytes). The parser is `f_10116f30` (0x10116f5b..0x10116f84).

| Offset | Size | Field | Client store |
| --- | --- | --- | --- |
| `+0x1C` | u32 | Key | ctx `+0x138` |
| `+0x20` | u32 | Expansion bits, raw | ctx `+0x1A20` (getter `f_10116590`) |
| `+0x24` | u32 | Feature bits, raw | ctx `+0x1A24` (getter `f_101165b0`) |

Client packet 0x26 `+0x84` (u32) carries ctx `+0x1A1C`. The builder is at 0x1011681b. The value is the installed mask with bit0 forced (setter `f_10116570`, call at 0x100edda7).

The client keeps three masks. Global struct `[0x10457bd8]` (static 0x10457b34) holds two of them.

| Mask | Store | Source | Lifetime |
| --- | --- | --- | --- |
| I (installed) | struct `+0x10` | Startup probe of `/ROM%d/FTABLE%d.DAT` and VTABLE (strings 0x1037dd10, 0x1037dcfc), 0x101c4c14..0x101c4df6 | Fixed for the process |
| R (registered) | struct `+0x14` | Bits 1..31 of 0x05 `+0x20`, ORed in at 0x100ede47..0x100ede7f | Accumulates. Never cleared in the process |
| F (features) | `[0x103611bc]+0xB4` | 0x05 `+0x24` | Replaced on each 0x05 |

- Static init `f_10015760` sets I and R to 1 (bit0, base game).
- The raw 0x05 `+0x20` is also kept at `[0x103611bc]+0xAC`. The 0x26 value is also kept at `[0x103611bc]+0xB0`.
- `f_100ed870` sets R bits 1..31. No static caller was found.
- "Available" means R and I both have the bit. Helper `f_1022f0e0(bit)` tests R, then I.

Installed probe (I):

- ROM2..ROM5 set bits 1..4.
- ROM6..ROM8 set bits 5..7, only when bit1 is set.
- ROM9 sets bit 11. ROM10 and ROM11 would set bits 12 and 13.
- Bits 8, 9 and 10 are set when bits 1 and 4 are set.
- Bit0 is always set (0x10001322).
- The pinned install gives I = `0x0FFF`.

## Bit table

Names are LSB staging labels (`login_helpers.h` EXPANSION_DISPLAY and FEATURE_DISPLAY). They are not reference strings.

Expansion bits (0x05 `+0x20`, R; 0x26 `+0x84`, I):

| Bit | Mask | Label | Installed by | Title banner | 0xD7 notice checked |
| --- | --- | --- | --- | --- | --- |
| 0 | `0x0001` | Base game | Always | None | Yes, never fires (I bit0 is always set) |
| 1 | `0x0002` | Rise of the Zilart | ROM2 | k=0 | Yes |
| 2 | `0x0004` | Chains of Promathia | ROM3 | k=1 | Yes |
| 3 | `0x0008` | Treasures of Aht Urhgan | ROM4 | k=2 | Yes |
| 4 | `0x0010` | Wings of the Goddess | ROM5 | k=3 | Yes |
| 5 | `0x0020` | A Crystalline Prophecy | ROM6, needs bit1 | k=4, needs bit1 | No |
| 6 | `0x0040` | A Moogle Kupo d'Etat | ROM7, needs bit1 | k=5, needs bit1 | No |
| 7 | `0x0080` | A Shantotto Ascension | ROM8, needs bit1 | k=6, needs bit1 | No |
| 8 | `0x0100` | Vision of Abyssea | Bits 1 and 4 | k=7 | No |
| 9 | `0x0200` | Scars of Abyssea | Bits 1 and 4 | k=8 | No |
| 10 | `0x0400` | Heroes of Abyssea | Bits 1 and 4 | k=9 | No |
| 11 | `0x0800` | Seekers of Adoulin | ROM9 | k=10 | Yes |
| 12 | `0x1000` | Unused | ROM10 | None | Yes |
| 13 | `0x2000` | Unused | ROM11 | None | Yes |
| 14..15 | `0xC000` | Unused | None | None | No |

Feature bits (0x05 `+0x24`, F):

| Bit | Mask | Label | Client use |
| --- | --- | --- | --- |
| 0 | `0x01` | SECURE_TOKEN | Title: one extra icon, drawn only when set (test at 0x102419d2, resource vtable `+0x2c0`) |
| 1 | `0x02` | Unused | None found |
| 2..7 | `0x04`..`0x80` | MOG_WARDROBE_3..8 | Title: six icons, lit or dim (0x10241b01..0x10241bd6, resources `+0x38c + i*4`). In game: Mog Wardrobe 3..8 (containers 11..16) greyed with colour `0x80404040` when clear |

## Rules

### Title screen banners

The draw code is at 0x10241880..0x10241be6 (`funcs_040.c`). Table 0x10389680 has 11 records of 20 bytes, all type 1.

1. Banner k (k = 0..10) represents expansion bit k+1.
2. A banner is lit (colour `0xff808080`) when R and I both have its bit.
3. Otherwise the banner is still drawn, dim (colour `0x50404040`, parameter `0x44`). No banner is hidden.
4. Banners k=4..6 (bits 5..7) also need bit1 in R and in I. Without bit1 they are dim.
5. Feature bit0 adds one icon when set. It draws nothing when clear.
6. Feature bits 2..7 draw six icons. Each is lit when set and dim when clear.

### Select Character notice (0xD7)

Owner: Select Character operation, op 1, `f_1023fc20`. Sequence: lobby op `f_1023cb60`, then roster build `f_1023f1c0`.

1. When the roster count is not zero, a loop runs over bits 0..13. It skips bits 5..10 (0x1023fd6e..0x1023fdbb).
2. For the first bit that R has and I does not have, the client shows one modal OK box (`f_1023f6d0`).
3. The box text is table 8 entry 0xD7: "Expansion pack data has not been installed.\nYou cannot enter areas that require the expansion pack data."
4. The box shows once per Select Character, not once per bit. After OK, the roster opens as usual (0x1023fdd4).
5. A bit that I has and R does not have shows no box. Unregistered content gives no lobby notice.
6. With I = `0x0FFF`, only R bits 12 or 13 (`0x1000`, `0x2000`) can trigger the box. The lobby provider can stage this.

Empty roster (count 0): the client reads table 8 entries 0x7A..0x7F, then 0xD9. It passes only 0xD9 to the box: "Valid Content ID not found." See open question 1.

### Server codes 214 and 215

1. Table `0x10351988` maps 3214 to class 2, table 7 entry 24: "Expansion pack area not registered."
2. It maps 3215 to class 2, table 7 entry 25: "Expansion pack area not installed."
3. These are lobby 0x04 codes 214 and 215. They use the same box as other refusal codes (code line, sentence, OK).
4. No immediate 214 or 215 was found in the client. The client never raises them itself. Only a server sends them.

### Update and news notices

1. FFXiMain has no lobby news or notice feature. The only notice files found are GM notice files.
2. The update refusal is code 331 (FFXI-3331, table 7 entry 55). It is in the refusal note.
3. Table 8 entries 0x8F..0xC0 are update and file check texts, for example 0xBE..0xC0 "You cannot log in to FINAL FANTASY XI unless / you download the latest updates first. / Choose "Return" if you do not wish to update now."
4. Virtual method `f_1023d7b0` (vtable slot 0x103372a0) uses them. Its trigger is not traced. Text such as "The patch will not work unless FFXI is installed on the HDD and you boot from POL" points to a console-era updater.
5. Table 8 entries 0xE1..0xE4 ("Please be sure to install and register ... Rise of the Zilart / Chains of Promathia ...") have no direct reference.
6. Table 8 entries 0xD0..0xD6 are debug "UNINSTALLED mode" prompts. The debug menu builder (about 0x1023dff1..0x1023e0a1) uses them. They are probably unreachable.

### Other consumers (outside the lobby, medium confidence)

- Title music option `f_10246bb0` maps index to (I bit, value): 0:(0,1), 1:(2,2), 2:(3,3), 3:(4,4), 4:(11,5), 5:(0,6). It returns -1 when the I bit is clear. It uses I only.
- Mission log category cycler: 15 entries, table 0x10387a4c = `00 00 00 01 02 03 03 04 04 0b 00 00 05 06 07`. It skips unavailable categories. Index 11 also needs `[0x10481050] >= 0x154` (from s2c 0x056).
- `f_1022f050` disables items 2, 3, 4, 5 and 7 through `0x10119ff0(5,n)` for bits 1, 2, 3, 4 and 11.
- Quest log has 11 tabs (`f_10234670`, lists at 0x10387a60: `[0]` x5, `[1]`, `[3]`, `[4]`, `[8,9,10]`, `[11]`, `[11]`).
- Client packet 0x0E0 (size 0x98, built at 0x100e5985 and 0x100e5b8a) carries raw R at `+0x8C` and raw I at `+0x90`.
- A diagnostic string `S%08x/C%08x/` with `EN/` or `JP/` (0x10114e50) prints R and I.
- No character creation limit (race, job or zone) on these masks was found.

### Reference host and LSB staging

- The reference host (`host/lsb_login.c`, `ws2.c`) does not touch the masks. The 0x05 reply reaches the game unchanged.
- LSB `generateExpansionBitmask()` and `generateFeatureBitmask(needsOTP)` take no account record or account mask.
- The bits come from server-wide settings in `vendor/server/settings/default/login.lua`: RISE_OF_ZILART..SEEKERS_OF_ADOULIN and MOG_WARDROBE_3..8, all `true`, "display only".
- LSB does not use `accounts.expansions` (4094) or `accounts.features` (253) for 0x05.
- This explains survey-8409-m: changing `accounts.expansions` from 4094 to 4086 still showed 11 lit banners.
- LSB default 0x05 gives R = `0x0FFF` and F = `0xFC` from the settings. The `needsOTP` parameter probably adds bit0; its implementation is not vendored. To stage other masks, use the lobby provider.

## Open questions

1. Empty roster box: this trace shows entry 0xD9 "Valid Content ID not found." The refusal note names 0x7A and 0x7B. Entries 0x7C..0x7F are empty. A live empty-roster trial decides it.
2. Live confirmation of dim banners, the RoZ gate for banners k=4..6, and the feature icon states.
3. Live confirmation of the 0xD7 box, its layout, and that the roster opens after OK.
4. After-OK target for FFXI-3214 and FFXI-3215 at login and at select.
5. Identity of the feature bit0 icon (resource vtable `+0x2c0`).
6. Trigger of the update flow `f_1023d7b0` and of entries 0xE1..0xE4. They may be unreachable on PC.
7. Mission and quest log category labels are inferred from the bit lists, not observed.
8. R accumulates across re-logins in one process. Restart the reference between staged masks, or record the order.
9. Whether the title flythrough scene choice in the reference reads R and I. This note did not trace it.

## Kuluu comparison

Kuluu at `10fe468d`. Suggested statuses only. A paired trial sets the row.

| # | Behavior | Reference | Kuluu | Suggested status | Reason class |
| --- | --- | --- | --- | --- | --- |
| a | 0x05 decode | Key, `+0x20`, `+0x24` stored | `LobbyKey { key, excode_server, excode_server2 }` (`kuluu-session/src/lobby_client.rs`). Names are logged only | matched (internal) | none |
| b | 0x26 `+0x84` | I with bit0 forced, from the ROM probe | `excode_client_from_rom_indices` (`ffxi-dat/src/archive.rs`), same fold including bits 5..7 and 8..10 rules | matched (observed `0x0FFF`) | none |
| c | Title banners | 11 banners, lit or dim from R and I, RoZ gate for k=4..6, feature icons | No banners on the title. Existing row "Title screen: expansion banners and version text" (`kuluu-next-f6s0.32.1`) | different | needs-fix |
| d | Character list sentence | No counterpart | "Server expansions: ..." line (`kuluu/src/view_native/launcher_ui/char_list.rs` `expansions_line`), from the raw 0x05 mask | different | needs-fix (move out of the baseline profile into an optional plugin; then `intentional`/`port-addition`) |
| e | 0xD7 notice at Select Character | One OK box when R has a checked bit that I lacks | Not present | missing | needs-fix |
| f | Codes 214 and 215 | FFXI-3214/3215 with table 7 entries 24/25 | `refusal_sentence_entry` (`kuluu/src/view_native/launcher_ui/async_work.rs`) maps only 201. 214/215 get the code line and the caller's message | different | needs-fix |
| g | Mask lifetime | R ORs bits 1..31 and never clears; bit0 always set | Title scene uses `excode_client & excode_server` from the current 0x05 only (`launcher_backdrop/title.rs`) | different (visible only after a re-login with fewer bits) | undecided |
| h | Client 0x0E0 `+0x8C`/`+0x90` | Raw R and raw I | Constant `0x0FFF` in both (`kuluu-session/src/session/codec.rs` `build_subpacket_search_comment`) | matched under LSB defaults; different under staged masks | needs-fix |
| i | Mog Wardrobe 3..8 grey-out from F | Greyed when the feature bit is clear | No feature-bit consumer found; names are logged only | missing | needs-fix (in-game inventory family, not this gap) |
| j | Title music option | Gated by I | Not checked in this note | undecided | undecided |
| k | Update notices | No news feature. Update refusal is 3331 | App update banner (`launcher_ui/updater.rs`), server version banner and client era banner (`launcher_ui/login.rs`) | different | intentional / `port-addition`, if a composition check shows the baseline profile omits them; otherwise needs-fix |
| l | Mission and quest log gates | Categories and tabs skip unavailable bits | Existing row "Missions: expansion selector and journal arrow paging" (`kuluu-next-zdd.26`) | missing | needs-fix |

## Staged paired scenarios

Use the lobby provider (`docs/lobby-provider.md`). Lease `proxy-port:<first>` alone first and stop on `held by`. Then lease the account pair.
Kuluu takes `--server-ports A,D,V,S`. The reference takes `--server-ports A,D,V`. Restart each client between mask changes, because R accumulates.
Each fixture is a copy of `two-worlds.json` with `accounts."*".login` set as shown. Run each at the reference baseline profile and Kuluu Minimum, 30 FPS.

| ID | Provider input | Reference expectation | Kuluu check |
| --- | --- | --- | --- |
| S1 | `login.expansions` `0x0FFF`, `features` `0xFD` | 11 lit banners, feature icon bit0 shown, six lit wardrobe icons | Banner row (c), sentence (d) |
| S2 | `expansions` `0x0001` | 11 dim banners after login | Banner row (c) |
| S3 | `expansions` `0x0FF7` (ToAU cleared) | Banner k=2 dim; no 0xD7 box | (c), (e) absent |
| S4 | `expansions` `0x07FF` (no Seekers) | Banner k=10 dim | (c) |
| S5 | `expansions` `0x0FFD` (RoZ cleared, bits 5..7 kept) | Banners k=0 and k=4..6 dim, others lit | (c) RoZ gate |
| S6 | `expansions` `0x0FDF` (ACP cleared) | Banner k=4 dim only | (c) |
| S7 | `expansions` `0x1FFF` | One 0xD7 OK box at Select Character, then the roster | (e) |
| S8 | `expansions` `0x3FFF` | One 0xD7 box, not two | (e) |
| S9 | `features` `0x00`, `0x01`, `0xFC`, `0xFD` | Bit0 icon absent or present; wardrobe icons dim or lit | (c) feature icons |
| S10 | `lobby-error.json` with `--select-error 214`, then `215` | FFXI-3214 entry 24, FFXI-3215 entry 25, one OK; record the after-OK screen | (f) |
| S11 | `--login-error 214`, then `215` | Same boxes at login; record the after-OK screen | (f) |
| S12 | S2, then re-log to S1 without restart | Banners after the second login; checks R accumulation | (g) |
| S13 | S3, enter game, set search comment | Client 0x0E0 `+0x8C` = `0x0FF7`, `+0x90` = `0x0FFF` in the packet log | (h) |

Record the host, game hash, reference pin, settings, fixture and provider log path on `kuluu-next-f6s0.32.3`.

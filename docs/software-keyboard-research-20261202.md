# Software keyboard research (2026-12-02)

Census gap 203: "Config > Misc. 4: Software Keyboard Off, Full and Compact alter text entry".
Owner Bead: `kuluu-next-vxne.8.3`.

## Sources

- Actor: `survey-e1c4-zh`. Host: Mac mini. Date: 2026-12-02.
- Reference pin: `xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game build `30261102_0`.
- `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Kuluu source: `main` at `f2a543d3`.
- Method: static reading only. No client was launched. No trial account was used.
- Game data: `ROM/119/51.DAT` (English menu container), `ROM/0/1.DAT` (Japanese), `ROM/176/75.DAT`.
- Web: PlayOnline FFXI gamepad tips page (official). It lists RB (Xbox 360) or R1 (DualShock 2) as "Chat using software keyboard".
  It leaves the keyboard column blank for that action. Community pages were hints only.
- Recomp addresses are build-specific provenance. Do not move them into Kuluu code.

Provenance tags:

- `[G:0xADDR file:line]` is generated recomp code at the pin. The line is in `generated/all/`.
- `[DAT:file@offset]` is a chunk in the game data.
- `[K:path:line]` is Kuluu source at `f2a543d3`.
- `[D:doc]` and `[B:id]` are earlier repository evidence and Beads.

## Findings

### 1. Config slot, choices, default and write path

- The setting is client option `0xc9` (201). Values: Off `0`, Full `1`, Compact `2`. The default is Off.
- The Misc. 4 page handler is at `0x1019d3a0` [G:0x1019d3a0 funcs_028.c:72812]. It is slot 16 of vtable `0x10338008`.
- On the select event (5), items 1, 2 and 3 write `0xc9` = 0, 1, 2 through the option setter `0x10194e00`.
  Items 4 to 6 write option `0xce` (Term Filter).
- The getter is `0x10194e20` [G:0x10194e20 funcs_028.c:12267].
- The page refresh is `0x1019d2b0` [G:0x1019d2b0 funcs_028.c:72439].
  When the client language word is not Japanese, it sets item 3 (Compact) to item state 5 (disabled).
  The path is `0x1019d540` then `0x10119ff0`.
- A disabled item ignores the select event. Enter on the grey Compact leaves the value unchanged.
  This agrees with the stored observation in [D:docs/config-client-local-paired-observations-20261128.json] case 8.
- The refresh also disables Term Filter items for 3 s after a change (`0x1019d580`). That belongs to a different gap.

### 2. When the keyboard opens

Trigger:

- The free-world input routine `0x10158f90` [G:0x10158f90 funcs_025.c:575] runs only when no menu is active (`0x1015f2b0` false).
- It tests input action `0x24` through `0x10124f00` [G:0x10124f00 funcs_020.c:47040]. If the test passes, it calls the text editor request.
- Action `0x24` has no keyboard binding. The keyboard action table at `0x1036e6e8` holds zero for `0x24` and for `0x1e`.
- The action handler `0x101228b0` [G:0x101228b0 funcs_020.c:29512] reads pad state bit `0x1000`. That bit is pad function code 12.
- The pad mask table builder `0x10005320` [G:0x10005320 funcs_000.c:32498] parses `padsin000`.
  Its token map at `0x10350930` sends token 25 to function code 12.
- The PlayOnline tips page names this button RB / R1, "Chat using software keyboard". The same button takes a screenshot when windows are hidden.
- Action `0x24` also appears in `0x101d2240` (state at `0x10664330`). It is probably that hidden-window screenshot path. Not confirmed.
- Result: only a gamepad button opens the software keyboard. Keyboard chat entry (Space, Enter) never opens it.

Editor request (the only reader of option `0xc9`):

- The text editor object (FSTEXTINPUT) is at `[0x10663ef8]`, vtable `0x10338be0`. Slot 0 is the request `0x101b29c0` [G:0x101b29c0 funcs_030.c:31370].
- On a console platform word (`0x40`) it ignores the option. On PC it returns at once when `0xc9` is Off.
- It returns when the keyboard is already open (editor flag `+0xf100`).
- In editor state 3 it starts chat entry, then picks the keyboard:
  - Compact when editor flag `+0xf0f4` is 1 and flag `+0xf0ec` is 0. The Compact object is `[0x10663854]`, open routine `0x10191f50`.
  - Otherwise Full. The Full object is `[0x10663f64]`, open routine `0x101b0100`.
- It sets the open flag. For editor modes 1 and 2 it also opens menu `fep` through the menu manager (`0x1015f920`).
- In editor states 4 and 5 it opens menu `feppalle`, then the chosen keyboard.
- The option change dispatcher `0x101b6650` [G:0x101b6650 funcs_030.c:58427] sets `+0xf0f4` to 1 only when `0xc9` becomes 2.
- Editor slot 14 (`0x101b70e0`) reopens the keyboard with the same Full/Compact choice.

Full layout:

- `0x101b0100` [G:0x101b0100 funcs_030.c:15646] opens menu `keypad` on Japanese clients and `keypadus` on others.

Compact layout:

- `0x10191f50` [G:0x10191f50 funcs_027.c:108587] places itself near the first open window among `inline`, `macro` and `comment`.
  It falls back to the chat log, then to a fixed default.
- It opens `keypad2` with `keyselec`, or `keypad3`, depending on a mode field.
- The string "Impossible error for compact soft keyboard" is at `0x1037a9e4`. It is used in `0x101927c0`.

### 3. Close and commit

The Full keyboard event handler is slot 6 of vtable `0x10338a88` (`0x101b0760`). It sends editor commands as DirectInput scan codes.

| Menu event | Pad action | Editor command |
|---|---|---|
| 5 (select) | confirm | Insert the key under the cursor (`0x101b0e30`). |
| 6 (cancel) | cancel | Escape: cancel and close. |
| 0xa / 0xb | `0x86` / `0x85` | Cursor Left / Right in the text. |
| 0xc | `0x22` | Enter, Tab or Convert, chosen by editor flags. |
| 0x11 | `0x1e` (function code 12) | Enter (commit). Japanese conversion sends a convert command instead. |
| 0x12 | `0x14` | Tab (Auto-Translate / completion). |
| 0x15 | `0x1f` | Backspace. |

- Action `0x1e` uses the same pad bit as the opening action. So a second RB press probably commits the line. Not confirmed.
- The menu key dispatch is `0x101acdf0` [G:0x101acdf0 funcs_029.c:93137].

### 4. UI assets

Menu registration (descriptor 0x2c bytes, name to handler global):

| Menu | Handler global | Role |
|---|---|---|
| `inline` | `0x10663f50` | Inline entry window |
| `keypad`, `keypadus` | `0x10663f64` | Full keyboard (JP, other) |
| `keypad2` | `0x10663858` | Compact keypad |
| `keyselec` | `0x1066385c` | Compact selector |
| `keypad3` | `0x10663860` | Compact keypad, other mode |
| `fep` | `0x10663f54` | Conversion window |
| `feppalle` | `0x10663940` | Conversion palette |

Layouts (chunk kind `0x30`) in `ROM/119/51.DAT`:

| Layout | Offset | Size | Notes |
|---|---|---|---|
| `keyselec` | 0x270650 | 752 | |
| `inline` | 0x270a10 | 112 | |
| `fep` | 0x272c60 | 624 | |
| `keypad2` | 0x27a4b0 | 944 | 13 elements, sprites `key2top` |
| `keypad3` | 0x27a870 | 944 | 13 elements, sprites `key2top` |
| `feppalle` | 0x27cc70 | 368 | sprites `anc2s`, `fep` |
| `keypadus` | 0x29c2e0 | 5680 | 87 elements, sprites `key1topu`, `windowps`, `yubi` |

Sprite groups (chunk kind `0x31`):

- `key1topu` at `ROM/119/51.DAT@0x4071c0` (86544 bytes, 435 sprites). Sheets: `buttonto`, `keytop`, `abxy360`, `marubatu`, `lrbutton`.
- `fep` at `ROM/119/51.DAT@0x2a4d00`.
- `key2top` exists only in `ROM/0/1.DAT@0x368840` (Japanese). `ROM/119/51.DAT` and `ROM/176/75.DAT` do not have it.
- The English client therefore has no Compact key art. This agrees with the grey Compact item.

`keypadus` geometry (element records 0x40 bytes; x, y, width in layout units):

- Main grid: 5 rows at y = 5, 21, 37, 53, 69. Each row has 15 keys at x = 25 to 249, step 16, width 16.
- Function keys on the right: two keys at x=265 (y=5, 21, width 24), one at x=290 (y=5, width 23), and three wide keys at x=265 (y=37, 53, 69, width 48).
- Four elements sit off-layout at x=336 (hidden sprites).
- Neighbour links wrap at row ends.
- The key legends come from `key1topu` sprite ids. The ids are not decoded in this survey.

No string ids were found for the keyboard. The legends are sprites, not text.

## Kuluu today

- Misc. 4 has field `software_keyboard` with Off 0 (string 986), Full 1 (147), Compact 2 (148, greyed), default 0 [K:kuluu-render/src/hud/config_page/pages/misc4.rs:8-14].
- `greyed` only changes the colour [K:kuluu-render/src/hud/config_page/mod.rs:302-308].
  `PageKey::Confirm` applies the option with no greyed check [K:kuluu-render/src/hud/config_page/mod.rs:466]. Enter applies Compact. The reference rejects it.
- No system reads `software_keyboard`. Kuluu has no software keyboard UI.
- Pad slot 25 is documented as "take screenshot" and bound to RB [K:kuluu-render/src/keybinds/pad.rs:40,78].
  The reference gives this button the software keyboard outside menus. The screenshot applies only with hidden windows.
- `OpenChat` is a Kuluu extension on RT [K:kuluu-render/src/keybinds/pad.rs:23,80] [K:kuluu/src/view_native/gamepad_input.rs:393].
- Text entry owners: `kuluu-render/src/hud/chat_input.rs` and `kuluu/src/view_native/text_input/*`.
- A key-drive gamepad seam exists in `kuluu/src/view_native/key_drive.rs` and `key_drive/input_injection.rs`.

## Trial recipe

There is no keyboard route. The opening action has no keyboard binding. A paired trial needs a gamepad route and depends on `kuluu-next-p3ap`.

1. Reference: use the virtual gamepad build from [D:docs/virtual-gamepad-trial-route-20261202.md] with `--controller-trial-seed`.
   In the seed `padsin000`, token 25 is button 11 [D:docs/reference-controller-trial-registry.md].
2. Kuluu: use `FFXI_KEY_DRIVE` with `{"gamepad":{"connection":"connect"}}`, then RB button events.
3. Use the baseline profile. Record settings and the game hash.
4. Set Misc. 4 to Off. Close all menus. Press RB. Expect no keyboard.
5. Set Misc. 4 to Full. Close all menus. Press RB. Capture the `keypadus` frame and the chat line.
6. Move the cursor. Press confirm to insert a character. Test Backspace, Left, Right and Tab.
7. Press RB again. Record whether it commits. Then open again and press cancel. Record the close.
8. Type with the keyboard (Space chat) with Full set. Expect no software keyboard.
9. Focus Compact and press Enter. Read option `0xc9` through `kuluu-next-1tch` or the page.
10. Restore Misc. 4 to Off.

## Proposed rows

All rows are proposals for family `config`. They are not on the scorecard.

| Proposed row | Status | Reason class | Mechanism |
|---|---|---|---|
| Config > Misc. 4: Compact is disabled on non-Japanese clients and Enter on it leaves the value unchanged | different | needs-fix | Config page: greyed options reject Confirm. May duplicate the Bead row "Enter on the grey Software Keyboard Compact does not apply it". |
| Software Keyboard Off: the RB press outside menus opens no software keyboard | missing | needs-fix | Pad function 12 routing to a software keyboard request gated on the option. |
| Software Keyboard Full: RB outside menus opens the `keypadus` keyboard with the chat line | missing | needs-fix | SoftwareKeyboardPlugin layout and render (5 by 15 grid plus function keys). |
| Software Keyboard Full: confirm inserts the selected key; Backspace, Left, Right, Tab work | missing | needs-fix | Semantic key actions into the text entry contract. |
| Software Keyboard Full: cancel closes the keyboard; RB again commits the line | missing | needs-fix | Text entry commit and cancel contract. RB-commit needs trial confirmation. |
| Software Keyboard Full: keyboard chat entry shows no software keyboard | existing row | existing | The existing row "Compact cannot be applied with a keyboard; Full shows no keyboard during keyboard chat entry" covers it. |
| RB with hidden windows takes a screenshot, not the keyboard | different | undecided | Pad function 12 routing by window visibility. Kuluu binds RB to screenshot only. |
| Software Keyboard Compact: `keypad2`/`keypad3`/`keyselec` layout | missing | undecided | Japanese only. English data has no `key2top` art. A candidate for `intentional` (reference-absent on English). |

Independent mechanisms:

1. Config page greyed-option confirm rejection.
2. Pad function 12 routing (keyboard request versus hidden-window screenshot).
3. Software keyboard plugin: layout, cursor navigation and render.
4. Text entry contract: insert, edit, commit and cancel from semantic actions.

## Open questions

- Key legends: decode the `key1topu` sprite ids, or capture the reference frame.
- Option `0x05` also writes editor flag `+0xf0f4`. Its meaning is unknown.
- Editor mode values from vtable slot `+0x44`. Only modes 1 and 2 open `fep`.
- Where editor flag `+0xf0ec` is set. It may be a Japanese conversion flag.
- Whether a second RB press commits the line.
- Which other text entry points reach the request: search comment, linkshell, bazaar, naming.
  Only the free-world trigger and menu event `0xe` are known. `inline`, `macro` and `comment` appear only as Compact anchors.
- Whether option `0xc9` persists per character.
- Whether Kuluu pad slot 25 should keep the screenshot label. The reference uses it for both actions.

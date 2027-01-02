# Options that Kuluu stores without an effect

Read from game 30261102_0 (`build/reference-november/generated`, pin 4cb22de1).
Static reading of both clients, plus stored frames where a frame is named. No client ran for this chart.

Scope: every option of the Config pages and sub pages, chat filters, window settings, the title Config page,
and the options that only a slash command sets.

Method: find each Kuluu key and its readers, then the row that proves the effect.
Where no row proves it, read the reference's reader of that option.
The option numbers are in `docs/config-option-ids-static-research-20261204.md`.

## Options with a different effect

| Option | Values | Kuluu reader | Reference reader | Row | State | Bead |
|---|---|---|---|---|---|---|
| Log and Font Colors, Chat: NPC conversations | Window 1 and 2 ON/OFF; colour | `rows.rs` mode table | `f_1012b040` (window), `f_1012b190` (colour) | None | Implemented, not compiled, not compared | kuluu-next-dwfc.35 |
| Log and Font Colors, Chat: Messages | Same | None: no line of modes 17 and 18 is known | Same | None | No effect; left out | kuluu-next-dwfc.35 |
| Log and Font Colors, Chat: Party, for trust speech | Same | `rows.rs` mode table | Same | None for mode 210 | Implemented, not compiled, not compared | kuluu-next-dwfc.35 |
| `/layoutctrl` | `type1`, `type2` | `client_options.rs`, furnishing move | `f_1007ea40` (command), `f_101ce630` (arrows) | Bare command and type 1 arrows only | Implemented, not compiled, not compared | kuluu-next-dwfc.36 |
| PC Armor Display, `/localsettings hidearmor` | Normal, Static | `static_armor.rs` | `f_1009afe0` | Was matched; the stored frames contradict it | Implemented, not compiled, not compared | kuluu-next-dwfc.37 |
| `/emotetrust` | Linked, unlinked | Command reply only | `f_100a06e0` | Reply only | No effect; LSB never triggers it | kuluu-next-dwfc.38 |

## Chat rows that no line uses

Each log mode has one row in the reference. The row decides the window and the colour of the line.

| Row | Log modes |
|---|---|
| Party | 5, 13, 210 |
| Messages | 17, 18 |
| NPC conversations | 142 to 153, 190 |

- The windows matter only while Multi-window is on. A line whose mode has no row shows in Window 1.
- By default every Chat row is OFF for Window 1 and ON for Window 2. NPC talk is therefore a Window 2 line.
- A colour change of the row changes lines of those modes.
- Mode 150 has a row but shows in neither window; the npc family has its own row for that.
- Before kuluu-next-dwfc.35 Kuluu sent all these lines to Window 1 with a fixed colour. This included shop greetings (142),
  event talk (152), narration (190) and trust speech (210).
- Mode 208 went to the right window, but the colour of the Emotes row did not reach it. Modes 205 and 217 already had both.
- Modes 13, 14, 15, 151 and 214 occur in zone text (`docs/charts/chat-text-control-codes-dropped.md`, kuluu-next-dwfc.3.44).
- Modes 124 to 126 have no row: Window 1, in the colour of mode 123.
- The Emotes chat filter does not act on mode 15. The reference tests it where it prints an emote (0x100a0ad6).

To see it: set Multi-window to Vertical, talk to a shop NPC and an event NPC, then switch NPC conversations OFF
for Window 2 and talk again. Then give the row another font colour and talk again.

Unknown: what prints modes 17 and 18. No installed text has them, so Kuluu leaves them out.

## Layout control type 2

- The command takes the words `type1` and `type2`, stores the type, and prints notice 305 or 306.
- Any other form prints the current type with notice 307 or 308. The first type is the default.
- The arrows that move a carried furnishing read the type. Type 1 turns them round while the eye is north of the target.
  Type 2 never turns them, so they keep the directions of the room.
- Before kuluu-next-dwfc.36 Kuluu always printed notice 307 and always moved by type 1.

To see it: in your own Mog House send `/layoutctrl type2`, carry a furnishing in Layout, press V until the view
is from the north, and press an arrow.

## PC Armor Display Static

- The option acts when the client applies a look to another player. The player's own character and NPCs are left out.
- While it is Static, the head takes model 0. Body, hands, legs and feet take model 8.
- Face, race and the three weapon models still come from the server.
- A switch of the option does not redraw a player who is already there. The next look of that player does.

The older trial said that the option has no visible difference. Its frames show one:

- The peer wore no armour and equipped only a Hume Tunic.
- The Static viewer drew the tunic with gloves, trousers and boots
  (`artifacts/survey-8409-k/cases/armor-static-equip3b/r.png`).
- The picture stayed after the switch to Normal, because no new look came (`armor-normal-equip/r.png`).
- A later look under Normal showed the tunic with bare hands (`karmor-static-before/r.png`).
- The tunic's own model is 8, so the body alone looked right.

`artifacts/implement-2d89-w283/armor-static-peer-strip.png` shows the crops side by side.
Before kuluu-next-dwfc.37 Kuluu always drew the server's armour. The row is set back to different, `needs-fix`.

To see it: a peer in armour of other models changes one piece while the viewer is on Static.

## Alter ego emotes

- An emote packet can name up to five alter egos. While emotions are linked, the client starts the motion on each one too.
- Only an actor with the alter ego flag (`+0x12c` bit 22) takes part. A named player plays nothing (paired trial).
- An alter ego must be present, drawn and not defeated (status 2 or 3), and its call-in routine must have started.
- The file that each alter ego uses, and those with no emote: [emote files](trust-emote-race-files.md).
- `/aim` and `/bell` never spread. The handler tests motion numbers 0x7A and 0x7C, which its table at `0x1035c880`
  gives for emote ids 96 and 73.
- `/emotetrust` unlinks them, and then only the player moves.
- The older gap said that the reference has no reader; it has one.
- LSB sends zeros there. The difference shows on the retail service or with an injected packet.

## Options whose effect a row proves

The readers use every value of these options, and a matched row covers the effect.

- Gameplay: Auto-Target, both volumes, the three gamma values, inventory sort and its type.
- Misc.: Damage Display, Character Information, Shadows, Weather Effects, Character Models Displayed, Icon Type.
- Misc. 2: Clipping Plane, Footstep Effects, Animation Frame Rate, Keyboard Size, key assignment, macro palette size and position.
- Misc. 3: Weapon Effect, Style Lock, Area Display, Target Expressions, Party Icon Display, Timer Display,
  furniture camera collision.
- Misc. 4: Software Keyboard, Term Filter.
- Mouse/Cam. (7) and Global (2). The two drag offsets of Mouse Control Type 2 stay `intentional`.
- Chat Filters (55) and Effects (18).
- Windows: the four shared settings, and the five settings of each window.
- Log and Font Colors: the other 26 rows, for the log modes that Kuluu lists.
- Title Config: Title Music, Volume, Logout Destination, Gamepad, Display.
- Party alarm type, party languages, Unity chat, map zoom.
- Commands: `/ignorepet`, `/ignoretrust`, `/hidetrust`, `/names`, `/battlebgm`, `/bellsw`, `/mutebgm`, `/mutese`,
  `/blockhelp`, `/furcc`, `/targetcharaeffect`, `/partyinfo showtp`, `/timestamp`, `/groundtargetst`
  and `/localsettings` for the settings above and blur.

Background Aspect Ratio is not shown in Kuluu. That row is `intentional`.

## Count

235 options were checked:

- 40 on the pages Gameplay to Misc. 4, Mouse/Cam. and Global
- 55 chat filters and 18 effects
- 14 window settings
- 56 Log switches and 28 font colours
- 5 on the title Config page
- 4 in the party, Unity and map windows
- 15 that only a command sets

The Log sub page counts one option for each row and window, and Font Colors one for each row.

## Unknown

- `/jobmasterdisp`: only the reply has a row. The client tells the server; the display on other clients was not compared.
- Options 0x17, 0x19, 0x36, 0x44, 0x95 and 0x96 have readers, but no control that sets them was found.
- Option 0x45 is the state of the Search area list: region rows, or every zone ([rule](ui-menus-window-key-panes.md#search-area-list)). Kuluu keeps it.
- Options 0x46 and 0x48 belong to pad input and to a sound at a rising count. No player control was found for them.
- Whether the reference tells the server at once when Auto-Target changes on the Config page.

# Chat filter option words

The November executable binds the Chat Filters page to 55 ordered records.
Reference pin `4cb22de`, game `30261102_0`, DLL SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.

The `menu    cfilter` descriptor at `0x1037620c` selects the object constructed at `0x101994d0`.
Its input and presentation routines select a four-byte row from `0x1037aaf0`.
The first byte identifies the server option. Accessors `0x10194f70` and `0x10194fa0` split the two words at selector 30.
Selectors below 30 index word B. Selectors 30–50 index word C after subtracting 30.
Selector 51 bypasses those words in `0x10199810`. The final three rows use the separate System Lv setting.

| Row | Option | Server bit |
| --- | --- | --- |
| 1 | Say | B0 |
| 2 | Tell | Local Hold |
| 3 | Party | Local Hold |
| 4 | Linkshell | Local Hold |
| 5 | Linkshell 2 | Local Hold |
| 6 | Assist J | C19 |
| 7 | Assist E | C20 |
| 8 | Unity | Local Hold |
| 9 | Emotes | B3 |
| 10 | Shout | B1 |
| 11 | Yell | C16 |
| 12 | Special actions started on/by you | B4 |
| 13 | Special action effects on/by you | B5 |
| 14 | Attacks by you | B6 |
| 15 | Missed attacks by you | B7 |
| 16 | Attacks you evade | B8 |
| 17 | Damage you take | B9 |
| 18 | Special actions started on/by party | B23 |
| 19 | Special action effects on/by party | B13 |
| 20 | Attacks by party | B14 |
| 21 | Missed attacks by party | B15 |
| 22 | Attacks evaded by party | B16 |
| 23 | Damage taken by party | B17 |
| 24 | Special actions started on/by allies | B24 |
| 25 | Special action effects on/by allies | B18 |
| 26 | Attacks by allies | B19 |
| 27 | Missed attacks by allies | B20 |
| 28 | Attacks evaded by allies | B21 |
| 29 | Damage taken by allies | B22 |
| 30 | Special actions started on/by foes | C9 |
| 31 | Special action effects on/by foes | C8 |
| 32 | Attacks by foes | C4 |
| 33 | Missed attacks by foes | C5 |
| 34 | Attacks evaded by foes | C6 |
| 35 | Damage taken by foes | C7 |
| 36 | Special actions started on/by others | C3 |
| 37 | Special action effects on/by others | C2 |
| 38 | Attacks by others | B28 |
| 39 | Missed attacks by others | B29 |
| 40 | Attacks evaded by others | C0 |
| 41 | Damage taken by others | C1 |
| 42 | Special actions started on/by NPCs | B25 |
| 43 | Special action effects on/by NPCs | B10 |
| 44 | Attacks by NPCs | B11 |
| 45 | Missed attacks by NPCs | B12 |
| 46 | Others' synthesis and fishing results | B26 |
| 47 | Lot results | B27 |
| 48 | Campaign-Related Data | C10 |
| 49 | Tell messages deemed spam | C11 |
| 50 | Shout/Yell messages deemed spam | C12 |
| 51 | Job-specific emote | C15 |
| 52 | Messages from alter egos | C17 |
| 53 | System Lv. 1 ("Check" notices) | System Lv |
| 54 | System Lv. 2 (Bazaar notices) | System Lv |
| 55 | System Lv. 3 (Countdowns) | System Lv |

The single-row trials of Say, Yell, Assist, and eight battle options agree with the table.
The paired Emotes and Shout observation set B3 and B1 together.
See `docs/chat-filters-paired-observations-20261202.json`, cases R0_wire, R0_bit_census and not_observed.login_restore.

Incoming 0x0B4 replaces all three words from body offsets 0, 4 and 8 in `0x100e4f90`.
The outgoing kind-0 0x0DB carries A, B and C at packet offsets 8, 12 and 16.
An ON row sets its bit. OFF and Hold both clear it. Local Hold stays distinguishable on its separate local setting.

## Kuluu comparison

Kuluu commit `664d67ce`, executable SHA-256 `970a2aa58af11a73f3e620d76b637f50b77600a8d5076c204e7a777bab28c92e`, ran at Reference Minimum and 30 FPS on MacBookPro.lan.
Surveytwon opened Chat Filters in Southern San d’Oria on xi-trial. The initial server B/C words were 0 and 1638400.
Each of 55 edits closed the page before SQL readback. All 47 assigned bits changed independently. The eight other rows preserved both words.
The final words were 1073741819 and 172031. Changing Say from ON to Hold cleared only B0.

A second login used the same local settings with server B=48 and C=0.
Rows 12 and 13 displayed ON. Yell displayed OFF. Attacks by you changed from its saved ON to the server’s OFF.
Say preserved local Hold. The observed November reference restored rows 12 and 13 ON and Yell OFF under the same bit settings.

## Row choices

The second descriptor byte selects local Hold for eleven rows. Six also have a server bit and can show OFF, ON or Hold.
Tell, Party, both Linkshells and Unity have local Hold and no B/C bit.
Yell, the battle rows, synthesis, lot, campaign, both spam rows and job emote offer OFF or ON.
System Lv. 1–3 display OFF or ON from one threshold. November getter `0x100e4940` reads bits 11–12 of word A.

Kuluu captured three complete Enter passes on the restored character, starting with the same channel settings as the November frames.
Executable SHA-256 `16b2cfea0cc2461a43664802c4ae705e385ea0d1aa8acf01da114ed42803d075` used the four files of `e36c3ff0` on the `664d67ce` verification checkout.
All 165 visible text states followed their row's offered cycle.

The original Tell mark toggles every second confirmation. Its retained five-frame sequence reads Hold, OFF with note, Hold with note, OFF, Hold.
Kuluu draws the mark through all five states. November input `0x10199650` and presenter `0x10199810` handle the extra choice.
The original ends the second complete pass with all three System Lv marks ON. Kuluu shows all three OFF.
The reference raises lower levels when level 3 becomes active. Kuluu changes each level independently.

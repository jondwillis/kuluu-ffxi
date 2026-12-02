# Ballista and Brenner match research (gaps 220, 378)

Static research by `survey-e1c4-zz25` on 2026-12-02. No client was launched and no lease was taken.

## Scope

| Gap | Census name | Owner Bead |
|---|---|---|
| 220 | Ballista/Conflict match: Petra, Gate Breach, chevrons and results | kuluu-next-f6s0.27.2.2 |
| 378 | Brenner: switch repair by Petra and observe burner repair eligibility | kuluu-next-f6s0.27.12.1 |

## Identities

| Item | Value |
|---|---|
| Host | JonathaMini8044 |
| Game install | `build/game-installs/30261102_0` |
| Reference pin | `reference/xi-on-anything` 4cb22de1, clean tree, generated C `generated/all/funcs_*.c` |
| Kuluu head | df519358 (main) |
| DAT tools | `target/release/zz22probe` (survey-e1c4-zz22 scratch tool); an untracked d_msg reader (survey scratch, not in Git) (header u32@0x1C is the index size, body XOR 0xFF) |
| Paired evidence reused | `docs/ak76-lock-bundle-paired-observations-20261202.json` (zz14, repo f30951c2, same host, game and pin) |
| Related research | `docs/conflict-nameplate-colour-research-20261202.md` |

Recomp addresses below are evidence locators. Kuluu must not copy the generated C.

## 1. Pinned DAT data

### 1.1 Ballista zone text (zone 104 Jugner Forest)

Source: strings fid 6524 (`ROM/24/41.DAT`), events fid 5924 (`ROM/20/41.DAT`). Zones 109 Pashhow (6529) and 119 Meriphataud (6539) carry the same block at +101 fids. Only the Herald sector lines differ (I-8 in 104, I-7 in 109, 4 lines in 119).

| Ids | Content (verbatim or summary) |
|---|---|
| 7254-7261 | Match announcements and schedule |
| 7262 / 7263 / 7264 | Herald result: cancelled / draw / victorious |
| 7350-7367 | Opening ceremony. 7357 is the Petra handicap rule |
| 7369-7373 | Remaining-time announcements |
| 7374-7375 | Draw match point |
| 7376-7378 | No members on a side |
| 7379-7383 | "<nation/Wyverns/Griffons> is/are victorious!" |
| 7384-7387 | Final score lines |
| 7388 | "This match is a draw!" |
| 7389 | "You have obtained a Petra. You can no longer use Sprint. Scout can be used to locate the nearest Rook." |
| 7390 | Inverse of 7389 (Petra lost; Sprint usable again) |
| 7391 | Quarry hint |
| 7392 | "Take out an opponent and achieve Gate Breach status!" |
| 7393 | Throw hint |
| 7394-7395 | Rooks move |
| 7396-7397 | "Well done! ... receives N points. You have scored N Petras today! (Current high scorer = N)" |
| 7398, 7401 | Wyverns-vs-Griffons score lines |
| 7399-7400 | High scorer |
| 7402 | Handicap |
| 7403 | "Disengaging Gate Breach status." |
| 7404 | "Your Gate Breach will last approximately N minutes." |
| 7405 | Gate Breach auto-disengages in N seconds |
| 7406-7409 | Throw and carry refusals |
| 7410 | "You obtain N Petras. You now possess M." |
| 7411-7413 | Quarry found / nothing / cannot quarry |
| 7414-7415 | Rook gate opened / closed |
| 7416 | "You must defeat a member of the opposition to achieve Gate Breach status. You cannot score a Petra at this time." |
| 7417-7418 | Rook check; throw failed |
| 7419-7420 | Point totals; "Time has expired!" |
| 7421-7429 | Closing ceremony |
| 7430-7451 | Rewards |
| 7453-7458 | High scorer; "You scored N Petras (N Ballista points)" |
| 7459-7467 | Best-of-three set lines |
| 7468-7470 | Camp and Pursuivant |
| 7471-7479 | Advice key item |
| 7480-7488 | "The results of the last match were: X --> Win ..." |
| 7489 | "Trial Adventurers cannot participate in Conflict." |
| 7490-7493 | Invisible and Sneak rules |
| 7494 / 7495 | "<name> of the opposing forces has obtained N Petras! Now is the time to attack!" / ally variant |
| 7496-7508 | Temporary items |
| 7523-7596 | Marshal, Ballista Points and chevrons. 7563 wear period; 7564, 7586, 7587 counts; 7569-7585 awards; 7580 "checks you ... total number of chevrons" |
| 7600-7620 | Rulebook |

Ballista NPCs (zone 104, from `zz22probe npc 104` / `evt 104`):

| NPC | Id | Events |
|---|---|---|
| Herald | 17203826 | 22, 27 |
| Marshal | 17203827 | 26 |
| Pursuivants (S/B/W) | 17203828-17203830 | 23 (17203828; refs 7468-7478) |
| Rook (7) | 17203832-17203838 | 21 |
| Zone actor | - | 24, 28, 25, 14, 18, 31, 901 |

Zone 109: Herald 17224304, Marshal 17224305, Pursuivants 17224306-08, Rooks 17224310-16. Zone 119: Herald 17265249, Marshal 17265250, Pursuivants 17265251-53, Rooks 17265255-61.

### 1.2 Brenner zone text (zone 44 Abdhaljs Isle-Purgonorgo)

Source: strings fid 6464 (`ROM3/2/54.DAT`), events fid 5864.

| Ids | Content |
|---|---|
| 7339-7399 | Status and entry |
| 7400-7420 | LS Liga |
| 7424-7439 | MC halt; briefing and timers |
| 7440 | "The match has begun! Capture the opposing team's Flamme!" |
| 7443-7459 | Quarry and temporary items. 7445 "You obtain 1 Petra. You now possess N Petras." 7458/7459 find/throw Petra |
| 7460-7464 | Pursuivant Petra exchange for HP/MP. 7462 "Back into the breach, {PlayerName}!" |
| 7468 / 7469 | "The Flamme is not lit." / cannot capture |
| 7470 / 7471 | "A Wyvern/Griffon Flammen-Brenner has been destroyed! The Flamme can now be captured." / restored |
| 7472-7478 | Captured; return timer; returned; lights; protect points; one Flamme |
| 7479-7481 | Left / entered battle zone; defend point |
| 7482-7487 | Complete status; victory timer; lost Complete; called game |
| 7488 | "Match Over!\nFinal Score: N vs N\n{draw/Wyverns win/Griffons win}" |
| 7489-7492 | Set over; total score; cancelled |
| 7493-7499 | Previous results; personal, Liga, EXP and points |
| 7512-7525 | Settings announcements |
| **7522** | "Flammen-Brenner repair by Petra has been disallowed." |
| **7523** | "Flammen-Brenner repair by Petra has been allowed." |
| 7526-7527 | Current settings menu; page 2 "Repair by Petra {(fixed)}: {none/OK}" |
| 7584-7585 | Sleep removal option |
| **7586** | "This option selects whether or not Flammen-Brenner will consume Petras from nearby team members to restore HP after being damaged past a certain point." |
| **7587** | "Repair by Petra?\n{Selection}Return.\nInformation.\nNo.\nYes." |
| 7601 | Warm-air sleep wake |
| **7602** | "The Flammen-Brenner consumes {Num:0} Petras from {ChocoboName:0} and recovers {Num:1} HP!" |
| 7603 | Error |

Correction: the Bead and registry text "7522 allowed / 7523 disallowed" is reversed. The DAT has 7522 = disallowed and 7523 = allowed. The ak76 reference capture of 7522 ("...disallowed") agrees with the DAT.

Brenner NPCs: Flammen-Brenner 16957441-48 (no event block), Posten 16957449-56, Herald 16957466 (events 15, 6, 11, 12, 14, 13, 5, 0; refs include the 7339-7417, 7491-7493, 7500, 7506, 7526, 7527 menus), Pursuivants 16957467 (event 3, teleport 7338), 16957468 (event 16), 16957469 (event 17). Zone actor events 10, 2, 8, 1, 100, 101.

### 1.3 Shared resources

| Resource | Id | Text |
|---|---|---|
| Battle msg `ROM/27/72.DAT` (fid 7027) | 65 | "You are not carrying any Petras. You cannot use the {Item}." |
| | 124 | "<actor> achieves Gate Breach status!" |
| | 125 | Steals an item |
| | 133 | "<actor> uses <ability>. <actor> steals N Petras from <target>." |
| | 399 | "<actor> uses <item>. All of <target>'s Petras vanish!" |
| | 411 | Lacks Ballista Points |
| System msg `ROM/27/76.DAT` (fid 7031) | 209 / 210 | Holding / without a Petra |
| | 211 | "You lost your Petras." |
| | 212 | "Gate Breach status has been disengaged." |
| | 213, 228 | "Recovery in N seconds." |
| | 214 / 215 | "Returning to battle." / "Returning to camp." |
| | 216 | "That action cannot be performed while participating in Conflict." |
| | 217 / 218 | Preparing for battle / find item |
| | 219 | "※※Chevrons earned※※\nGold: Mythril: Silver: Bronze: Job:" |
| | 227 | "{name} checks your Ballista data." |
| | 229 | Holding a Flamme |
| Menu help `ROM/165/75.DAT` | 596 / 597 / 598 | Quarry / Scout / Sprint help |
| | 600 | "Return to camp?" |
| | 602-603, 240, 751 | Ballista search; return to camp on KO; Ballista Points currency |
| `ROM/165/72.DAT` | 223 | "There are no Rooks nearby." |
| `ROM/165/70.DAT` | 166-167 | Conflict-only errors |
| `ROM/165/77.DAT` | 165 | "Ballista Points" |
| Status names `ROM/180/102.DAT` | 161 | Sprint. No Gate Breach status name exists |

## 2. Reference recomp contracts (pin 4cb22de1)

### 2.1 s2c 0x0E6 GP_SERV_COMMAND_BALLISTA, handler 0x100a21c0

- u16@4: the low 6 bits must equal 1, else the packet is ignored. Bits 6-15 are Mode.
- Mode 1: u32@8 and u32@12 go to context +0x40ede and +0x40ee2. No reader of those offsets was found.
- Mode 2 writes local-player actor fields:

| Packet | Type | Actor field | Readers found |
|---|---|---|---|
| @8 PetraCount | i32 | +0x27c | Scoreboard "x %d" (0x103708c8); `<petra>` chat token; command gate 0x1012c5ea; list column 0x101ffc27 |
| @12..@20 Score[3] | i32 | +0x280..+0x288 | Scoreboard " %d -%d  " (0x10386fd0) |
| @24 Scoreboard[0] | i16, clamped to <= 2 | +0x28c | Scoreboard own team |
| @26 Scoreboard[1] | i16 | +0x28e | Scoreboard only |
| @28 MatchPoints[3] | u8 | +0x290..+0x292 | Scoreboard pips (icon draw 0x10120ff0) |
| @31 MatchSet | u8 | +0x293 | Scoreboard "Set n" (ROM/97/38 table 0xa entry 99) |
| @32 Flammes | u32 | +0x298 | Scoreboard Flamme row, allegiance 5/6 only (0x10220d58) |
| @36 FlammeFlg | i32 | +0x29c | Nameplate glyph selector 0x10097500 (see 2.4) |

- Mode 3 (Scout): prints only when [0x1048712a] != 0, the player exists and RookUniqueNo > 0. Otherwise it prints menu message 223, "There are no Rooks nearby." Distance = f32@0x20 × constant + 0.5 (factor 0.914). Format ROM/97/38 table 0xa entry 57. Compass is 16-point, table 0xf entry (bearing & 0xF) + 8.

### 2.2 Scoreboard HUD

- Gate 0x10220a20 reads allegiance +0x1ff. Values 8/9 need [ctx+0x3c400] == 0x11e and call 0x10220f60. Values 0x28-0x2B are excluded.
- Draw 0x10220a90: "Set n"; own pips; team glyph "%c" (0x103710bc); " %d -%d  "; other glyph; other pips; Flamme row for allegiance 5/6; "x %d" Petra row. Colour argument 0x80808080.
- The ak76 Brenner trial saw "0 - 0" and "x 0" at top left in the reference. Kuluu showed none.

### 2.3 Chat tokens `<petra>` and `<gatebreach>` (new)

- The token table at 0x10358860 is expanded by 0x10076ff0 (jump table 0x100778d0).
- Table entries: `<t>`, `<me>`, `<p0..5>`, `<a10..25>`, `<r>`, `<bt>`, `<pet>`, `<pethpp>`, `<petmpp>`, `<pettp>`, `<scan>`, `<ht>`, `<lastst>`, `<tp>`, `<hp>`, `<mp>`, `<hpp>`, `<mpp>`, `<job>`, `<mjob>`, `<sjob>`, `<pos>`, `<ft>`, `<fthpp>`, `<focust>`, `<recast=`, `<rc=`, `<gatebreach>`, `<petra>`.
- `<gatebreach>` (id 25, case 0x100775dc): needs the local player and predicate 0x101cd920(1,1). It is suppressed for allegiance 5/6. It expands to "ON" (0x10358fb8) when actor u32 +0x130 bit 8 is set, else "OFF" (0x10358fb4).
- `<petra>` (id 26, case 0x10077668): same predicate. It formats +0x27c with "%d" (0x10353ff0). It has no 5/6 check.
- Gate Breach flag source: the 0x00D handler at 0x1009a632-0x1009a64c copies packet byte 0x27 bit 0 into actor +0x130 bit 8. Packet byte 0x27 is bit 24 of the word Kuluu calls `PosHead.flags2` (packet 0x24). A second handler at 0x1009c27e-0x1009c29c applies the same mapping; its opcode is not confirmed.
- Predicate 0x101cd920(1,1) is not identified. It probably means "in a Conflict area".

### 2.4 Other readers (new)

- Command gate 0x1012c5ea (function near 0x1012c330): when 0x101cd920(1,1) holds, allegiance is not 5/6 and PetraCount > 0, it returns code 0x17. This matches DAT 7389 ("can no longer use Sprint"). Its menu effect is not confirmed.
- List widget 0x101ffc27 draws +0x27c through 0x101f60f0 with icon 0x2a4. The list is not identified (party or search list).
- FlammeFlg has a reader. This corrects "no reader found" in f6s0.27.12.1 and the registry. The glyph selector 0x10097500 (0x100975a3 / 0x100975b7) picks glyph 0xA3 for marker type 6 and 0xA4 for type 7. Both change to 0xA5 when +0x29c != 0. Type is BallistaInfo (+0x294) or allegiance - 1. Handler 0x1009d00f (0x067/0x068) also writes +0x29c.
- Allegiance 5/6 are Wyverns/Griffons. Brenner and Ballista temporary-entry matches both use them (zone 104 has Wyvern/Griffon variants of 7379-7383, 7398, 7401).

### 2.5 Server-only rules

- Repair-by-Petra eligibility, Petra consumption and Gate Breach timing are server rules. The client only prints 7522/7523/7586/7587/7602 and 7403-7405.
- Battle messages 124/133/399 and system messages 209-229 use the shared battle and system message paths.

## 3. Kuluu state at df519358

| Area | State | Citation |
|---|---|---|
| s2c 0x0E6 | No arm; falls to "unhandled sub-packet" trace | `kuluu-session/src/session/mod.rs:3103` |
| 0x0E6 opcode constant | Absent | `ffxi-proto/src/map.rs` (no 0x0E6 entry) |
| Self allegiance | Decoded from 0x037 Flags2.BallistaFlg | `ffxi-proto/src/decode/status.rs:31-32,81-84,123`; `kuluu-session/src/session/mod.rs:2209-2210`; `kuluu-session/src/state.rs:4269` |
| Other-actor allegiance | Decoded from 0x00D/0x00E Flags3 BallistaTeam | `ffxi-proto/src/decode/entity.rs:339-344,404,469-470` |
| Gate Breach bit (packet 0x27 bit 0) | Not decoded. `flags2` bit 24 has no name | `ffxi-proto/src/decode/entity.rs:83,379-411`, flags2 constants at `:450-461` |
| Ballista markers | Present for team codes | `kuluu-render/src/nameplate_marker.rs:48-57` |
| FlammeFlg glyph 0xA5 | Absent (no FlammeFlg state) | `kuluu-render/src/nameplate_marker.rs` |
| Chat tokens | Only `t`, `me`, `pos`, `focust`, `p0..p5`; no `<petra>` / `<gatebreach>` | `kuluu/src/view_native/text_input/text_tokens.rs:323-338` |
| Scoreboard HUD, Scout line | Absent | ak76 observations (Kuluu showed nothing) |
| Zone 44 / 104 text | Shared 0x02A zone-text path. 7440, 7468 matched; 7522 shown | ak76 observations |

## 4. Staging by synthetic packet injection

All values are trial values, not retail values. Fixtures already in `scripts/synthetic-provider/registry.json` are named. New fixtures are proposals for the registry owner; this survey edits no registry.

| Scenario | Packets | Expected reference |
|---|---|---|
| S1 Scoreboard (Ballista) | `!setallegiance 3`; then `ballista-0x0e6-mode2-scoreboard` | "Set 1", pips, " 40 -120  ", "x 3" |
| S2 Scoreboard (Brenner) | `!setallegiance 5` (or 6); `brenner-0x0e6-flammes-team0`, `-team1`, `-suppressed` | Flamme row; "x 2" |
| S3 Scout | `ballista-0x0e6-mode3-rook`, `-mode3-no-rook` | "The nearest Rook is 23[Ym], dir: ..."; "There are no Rooks nearby." (both seen in ak76) |
| S4 `<petra>` token (new) | Ballista zone 104, allegiance 3; `ballista-0x0e6-mode2-scoreboard` (PetraCount 3); type `/echo <petra>` | "3" if the predicate holds; the token stays literal or empty if not (open) |
| S5 `<gatebreach>` OFF/ON (new) | As S4; type `/echo <gatebreach>`. Then inject self 0x00D: UniqueNo u32@4 = self id, ActIndex u16@8 = self index, update mask u8@0x0A bit 0x04 (General) set, packet byte 0x27 = 0x01, other General bytes copied from the last self state | "OFF" then "ON". Suppressed under allegiance 5/6 |
| S6 FlammeFlg glyph (new) | Allegiance 5 or BallistaInfo 6/7 via 0x037 byte 0x39; `brenner-0x0e6-flammes-team0` (FlammeFlg 1) vs `brenner-0x0e6-mode2-flammes-none` | Marker 0xA5 instead of 0xA3/0xA4 |
| S7 Ballista zone text (new) | 0x02A size 64, zone 104, MesNum u16@26 = 0x8000 + id for 7389, 7390, 7392, 7396, 7403, 7404, 7405, 7410, 7416, 7379-7388, 7453-7467 (number params per line) | Lines as in 1.1 |
| S8 Brenner repair text | `zone-msg-brenner-44-7522`, `-7523`; new: 7586, 7587 (menu text), 7602, 7488-7490 | Lines as in 1.2 |
| S9 Battle lines (new) | s2c 0x029 messages 124, 133, 399, 65 with actor/target = self and a nearby entity | Lines as in 1.3 |
| S10 System lines (new) | s2c 0x053 system messages 209-215, 219, 227, 229 | Lines as in 1.3 |

Hold the ak76 bundle for S4, S5 and S6. They need the same allegiance staging as S1/S2.

## 5. Kuluu mechanisms

- **Owner.** One 0x0E6 owner: `BallistaPlugin` (f6s0.27.2.3) decodes 0x0E6 in `ffxi-proto` (`decode/ballista.rs`) and owns a session `ConflictMatchState`. It holds PetraCount, scores, own team, MatchPoints, MatchSet, Flammes and FlammeFlg. f6s0.27.12.1 reuses the same resource, not a second decoder.
- **Scoreboard.** `BallistaScoreboardPlugin` (f6s0.27.2.4) in `kuluu-render/src/hud`. Bevy UI flex row with shared spacing tokens and owned glyphs. Visibility follows the allegiance gate in 2.2. The Flamme row shows only for allegiance 5/6.
- **Scout.** Mode 3 emits a system-text line through the existing log path.
- **Chat tokens.** Extend `TokenValues` (`text_tokens.rs`) with `petra` and `gatebreach`. Feed them from `ConflictMatchState` and a new `gate_breach` flag. Gate them on the Conflict predicate and the 5/6 rule. The token feature stays in `TextTokenPlugin`; the Conflict plugin provides values through a resource.
- **Gate Breach flag.** Name `PosHead.flags2` bit 24 in `ffxi-proto/src/decode/entity.rs` and publish it on `EntityPatched` for self.
- **FlammeFlg glyph.** `nameplate_marker.rs` reads FlammeFlg from `ConflictMatchState` and selects the 0xA5 variant.
- **Command gate.** Sprint/Scout availability from PetraCount stays a follow-up until the menu effect of code 0x17 is observed.
- **Ordering.** Session decode → `ConflictMatchState` update → HUD, nameplate and token readers in the same frame. Clear the state on zone change and logout.
- **Profiles.** All of the above belong to the baseline profile. Composition checks: one 0x0E6 owner, HUD omissible without breaking tokens, nameplates unchanged when the plugin is absent.

## 6. Proposed rows ("family: scenario")

- conflict-hud: Ballista scoreboard under allegiance 3 (S1)
- conflict-hud: Brenner scoreboard with Flamme row, own team 0 and 1, suppressed (S2)
- conflict-hud: scoreboard hidden for allegiance 0 and 0x28-0x2B
- ballista: Scout bearing line and no-Rook line (S3)
- chat-tokens: `<petra>` with PetraCount 3 in a Ballista zone (S4)
- chat-tokens: `<gatebreach>` OFF and ON; suppressed for allegiance 5/6 (S5)
- nameplates: FlammeFlg Flamme-holder glyph 0xA5 (S6)
- zone-text: Ballista 7389/7390/7392/7403-7405/7410/7416 and results 7379-7388 (S7)
- zone-text: Brenner 7522/7523/7586/7587/7602/7488 (S8)
- battle-text: Gate Breach 124, Petra steal 133, Petra vanish 399, 65 (S9)
- system-text: Conflict system lines 209-229 (S10)
- commands: Sprint/Scout availability with and without a Petra

## 7. New gaps

1. Chat tokens `<petra>` and `<gatebreach>` (recomp 0x10358860 table; Kuluu `text_tokens.rs:323-338` lacks them).
2. Petra-held command gate (0x1012c5ea, code 0x17).
3. FlammeFlg nameplate glyph 0xA5 (0x10097500).
4. Petra count column in a list widget (0x101ffc27, icon 0x2a4).
5. Ballista Wyvern/Griffon temporary-entry match variant (zone 104 text 7379-7383, 7398, 7401).
6. Gate Breach flag decode (0x00D byte 0x27 bit 0 → actor +0x130 bit 8).

Gap 378's eligibility half is a server rule (2.5). The client half is the text in S8 only.

## 8. Open live-trial questions

1. What is predicate 0x101cd920(1,1)? Do the tokens expand outside Ballista zones?
2. Does the client apply a self 0x00D with byte 0x27 bit 0, given that LSB skips self char updates? Which opcode is the handler at 0x1009c27e?
3. What does code 0x17 from 0x1012c5ea do in the ability or command menu?
4. Which list draws the 0x101ffc27 Petra column?
5. Does the deployed `!setallegiance` accept 5/6, and does 0x037 carry it?
6. What colour and log mode do S7-S10 lines use?
7. Does any reader use the Mode 1 values (+0x40ede, +0x40ee2)?

## Web sources

- https://www.playonline.com/ff11us/guide/conflict/ballista02.html?pageID=conflict (fetched 2026-12-02). It confirms that a player opens a Rook ("Gate Breach") by defeating an opponent, that Petra holders can locate Rooks, and that players without a Petra can move faster. It gives no duration, display or score values.
- https://www.playonline.com/pcd/update/ff11us/20060221ALyQT2/detail.html (cited in gap 378; not re-fetched).

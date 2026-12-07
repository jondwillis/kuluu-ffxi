# Gap 731 run sheet: Target window header icon precedence (kuluu-next-bobe)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Prepared 2026-12-03 by survey-4ce9-w8. No client launched, no lease taken, no server change.
Route: [section 713](open-gap-routes-20261202-w36.md). Precedence table and wire contract: notes of `kuluu-next-bobe` (survey-4ce9-w6).
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, LSB `73e01519` (`build/lsb-server`, deployed commit named in [the 8nbt run sheet](lock-bundle-8nbt-runsheet-20261202.md)).
Gap 731 is a shared-server trial on `xi-trial`, except the optional synthetic cases in the last section.

## Server findings (Q2, Q3)

All paths are under `build/lsb-server`. Each flag is per character. None of them changes world state, so no `server:lock` is needed.

| Marker | How LSB sets it | 0x00D and 0x037 bits LSB writes | Syntax and permission |
| --- | --- | --- | --- |
| /anon | Client `/anonymous` sends 0x0DC `AnonymityFlg`. Server stores `playerConfig.AnonymityFlg`, answers with a system message. It clears no other bit. | 0x00D Flags1 b12. 0x037 pkt 0x28 b5. | Typed by the character in its own client. |
| /away | Client `/away` sends 0x0DC `AwayFlg`. Stored as `playerConfig.AwayFlg`. | 0x00D Flags1 b14. 0x037 pkt 0x28 b7. | Typed in its own client. `/online` clears it. |
| Mentor | `!setmentor 1` only unlocks (`chars.mentor`, `aman().setMentorUnlocked`). The visible flag is `playerConfig.MentorFlg`, set when the client sends `/mentor` (0x0DC) and the unlock is on. | 0x00D Flags3 b24. 0x037 pkt 0x38 b4. | `!setmentor <0\|1> [name]`, permission 1. Mode 2 in the file header is rejected (only 0 or 1 pass). Per character. |
| GM level (visible) | `!togglegm` flips `visibleGmLevel` between 0 and `min(7, gmlevel+3)` and saves it. `player:setVisibleGMLevel(n)` sets any n. A login with `char_flags.gmModeEnabled` set also gives `gmlevel+3`. | 0x00D Flags1 b24-26. 0x037 pkt 0x28 b29-31. | `!togglegm`, permission 1. `!exec player:setVisibleGMLevel(N)`, `!exec` is permission 4. Per character. |
| GM-hide | LSB has no producer. `!hide` sets `m_isGMHidden`, which drives Flags1 InvisFlag and Flags3 b21 (0x037 b2), despawns the subject for others, and never sets Flags2 b28 (`GmIconFlag`, hard-coded false). 0x037 pkt 0x2c b31 is also false. | none | `!hide [status]`, permission 1. The subject disappears from the viewers, so it cannot be targeted. |
| New adventurer | Lua binding `player:setNewPlayer(bool)`: `true` clears `NewAdventurerOffFlg`, `false` sets it, then saves settings. It exists (`lua_base_entity.cpp`, registered as `setNewPlayer`). | 0x00D Flags3 b23. 0x037 pkt 0x38 b3. | `!exec player:setNewPlayer(true)`, permission 4. The client's 0x0DC path can only turn it off. |

Q2 answer: `/anon` sets only its own bit. No other bit changes. GM-hide as the client reads it (Flags2 b28, 0x037 `0x2c` b31) is never produced by LSB.
Q3 answer: `setNewPlayer` exists and is the right call. Syntax: `!exec player:setNewPlayer(true)` (new adventurer on) or `(false)` (off). Its effect on `char_flags`/settings is saved at once.
Caveats:

- `charutils::SavePlayTime` turns the flag off once playtime reaches `NEW_ADVENTURER_PLAYTIME_LIMIT` (240 h). Provisioned clones start at playtime 0, so a trial is safe. Check the value before T2.
- Clones copy `chars.settings` and `char_flags` from character 10. Read `NewAdventurerOffFlg`, `AwayFlg`, `AnonymityFlg`, `MentorFlg` and `gmModeEnabled` at the start (T0). A copied `gmModeEnabled` shows a GM glyph at once.
- Clones copy `gmlevel` 5, so `!togglegm` gives visible level 7 (glyph 0x99). Use `setVisibleGMLevel(3)` for 0x95.
- `!setmentor 0` clears the unlock but not `MentorFlg`. Send `/mentor off` first.

## Reachability of the 11 states

| State | Reach |
| --- | --- |
| T1 to T6, T8, T9, T10, T11 | Shared server (`xi-trial`), per-character flags. |
| T7 new + GM-hide (Flags2 b28) | Synthetic only. LSB cannot produce the bit. `!hide` gives despawn, not the bit. |
| 0x33 bit1 marker (0x93), bazaar under `?`, seeking, auto-party, allegiance 8/9 (0xA9), besieged 0x20/0x21, marker 11 (0xA8) | Synthetic only (optional). Seeking (`/invite`) and bazaar are reachable on `xi-trial` for a spot check. |

## Fixture

Three accounts: subject S, reference viewer R, Kuluu viewer K. One active client per account.

- Take R and K from one pair: `python3 scripts/lease.py acquire --pool pair --note kuluu-next-bobe` (reference account for R, Kuluu account for K).
- Take S from a second free account: `python3 scripts/lease.py acquire --pool kuluu --note kuluu-next-bobe`. S runs the Kuluu client, which has `/away`, `/anonymous` and `/mentor` (`kuluu/src/view_native/slash_commands.rs`). All three accounts are `gmlevel` 5 clones, so any can send `!exec`.
- Stop on `held by`. Do not edit a fixture before the lease holds. At writing, the pairs `sv2` and `sv` are held, and the `tp*` pairs are free.
- Alternative for S: the reference client of a second leased pair. Use it when the K and S sessions would share one host with no slot.
- Empty pool: `python3 scripts/provision_trial_pair.py --pairs 1 --dry-run --place 234:75,-16,-137.1,0` previews one new pair (`tp11ref1203`, `tp11nat1203`, char ids 60 and 61). The default template stands in a Mog House, so `--place` is required. Drop `--dry-run` to create it, commit the registry change, and note it on the Bead.
- Settings: launch the reference with the baseline profile and check the effective settings first ([verify skill](../.claude/skills/verify/SKILL.md)). Launch Kuluu with `scripts/run-client.py --graphics-profile saved` matched to the reference.
- Placement: put all three in Bastok Mines (zone 234), S within 6 yalms of both viewers: `!gotoname <S>` from R and K. Face them with `/target <S>`. Town NPC for T11: a nearby Bastok Mines NPC (`!gotoname` or read `scripts/zones/Bastok_Mines/npcs`). Keep monsters out of range.
- Capture tools: `python3 scripts/slash_line.py reference --port P '<line>'` and `python3 scripts/slash_line.py kuluu --key-drive PORT '<line>'`. `scripts/reference_packet_tap.py --port P install --ids 0x00D,0x037` records the last 0x00D per state in R.
- DB reads (SELECT only), through the docker context named in `docs/trial-characters.json`: `select charid,gmlevel,mentor from chars where charid in (S,R,K)`; `select * from char_flags where charid in (S,R,K)`; `select settings from chars where charid in (S,R,K)`. Store the rows before T1 for restoration.

## Staging commands

Every GM line is at most 130 bytes. Send each once, 2 s or more apart. S sends its own `!` lines in its own chat. A viewer sends its own for T10.

| Name | Line | Sender |
| --- | --- | --- |
| new on | `!exec player:setNewPlayer(true)` | the character itself |
| new off | `!exec player:setNewPlayer(false)` | the character itself |
| mentor unlock | `!setmentor 1` then `/mentor on` | the character itself |
| mentor clear | `/mentor off` then `!setmentor 0` | the character itself |
| GM visible | `!togglegm` (level 7), or `!exec player:setVisibleGMLevel(3)` | the character itself |
| GM clear | `!exec player:setVisibleGMLevel(0)` | the character itself |
| anon on and off | `/anonymous on`, `/anonymous off` | the character itself |
| away on and off | `/away`, `/online` | the character itself |

## Ordered steps

Expected glyph is the same for R and K in the reference. K shows `?` only for new adventurer today, so each other row records the Kuluu difference (D1 and D2 in the Bead). After each step wait 2 s, then capture the Target window header (top right, above the name) in R and K.

Capture method: `scripts/capture_windows.py` frame of the Target window in each client, same crop, with the packet-tap record of the last 0x00D (R) and the Kuluu `chat_line`/state readback. Name each frame `bobe-<state>-<R|K>.png`. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.

| Step | Commands (S unless stated) | Expected header glyph |
| --- | --- | --- |
| T0 | Read the DB rows. Set S to a clean state: `!exec player:setNewPlayer(false)`, `/anonymous off`, `/online`, `/mentor off`, `!exec player:setVisibleGMLevel(0)`. | none |
| T1 | R and K `/target <S>`. Capture. | none |
| T2 | `!exec player:setNewPlayer(true)`. Capture. | `?` (0xA1) |
| T3 | `/anonymous on`. Capture. | `?` (anon has no glyph) |
| T4 | `/anonymous off`, `!setmentor 1`, `/mentor on`. Capture. | mentor (0xA2) |
| T5 | `/mentor off`, `/away`. Capture. | away (0x90) |
| T6 | `/online`, `!togglegm`. Record the level byte in the tap. Capture. | GM level 7 glyph (0x99). Repeat with `setVisibleGMLevel(3)` for 0x95. |
| T7 | Synthetic only: new + GM-hide (Flags2 b28). Not run here. | 0xA2 or `?` per the remaining flags. |
| T8 | `!togglegm` (back on), `/away`. Capture (away + GM). | away (0x90) |
| T9 | Add `/anonymous on`, `!setmentor 1`, `/mentor on`. All set except GM-hide. Capture. | away (0x90) |
| T10 | Clear S: `!exec player:setVisibleGMLevel(0)`, `/online`, `/anonymous off`, `/mentor off`. Then each viewer targets itself (`/target <me>`): R and K run `!exec player:setNewPlayer(true)`, capture; then `/away`, capture. Use the viewer's own header. | `?` then away (0x90). Exercises 0x037. |
| T11 | Each viewer clears its own state (see Restore), then targets a town NPC. Capture. | none (0x00E never writes the flags) |

For T6 and T8 record the visible level the server sent. A hidden-nameplate state still shows the header icon, so capture the header even if the nameplate disappears.
If the header differs from the table, record the last 0x00D before capture (open question Q1: a server refresh can replace the state).

## Restore (every flag, every character)

Run on S, R and K after the last capture, then compare to the T0 rows.

1. `/anonymous off` and `/online` (clears away).
2. `/mentor off`, then `!setmentor 0` (the unlock must be cleared in `chars.mentor`).
3. `!exec player:setVisibleGMLevel(0)`, unless the T0 row had `gmModeEnabled` set (then restore that value).
4. `!exec player:setNewPlayer(<T0 value>)`. The T0 value of a fresh clone is read from `settings`.
5. Relog is the fallback for away and anon. Verify the DB rows equal the T0 rows. If they differ, restore with `scripts/fixture_restore_sql.py` from the stored dump.
6. Release the leases: `python3 scripts/lease.py release --all`.

## Synthetic-only cases (bundle kuluu-next-ak76)

Route these to the lock bundle `kuluu-next-ak76` (next hold). Use `scripts/synthetic_provider.py render` on a 0x00D recipe with `--bit` edits, same base for both clients ([provider doc](synthetic-provider.md#run-time-values-render)):

- T7: Flags2 b28 (pkt 0x24) set with Flags3 b23 set. Also 0x037 pkt 0x2c b31 for the self case.
- 0x00D byte 0x33 bit1 (marker 12, 0x93) under `?`.
- Bazaar (Flags1 b31) under `?`, seeking (b11), auto-party (Flags2 b31), allegiance 8 and 9 (0xA9 override), besieged allegiance 0x20/0x21 (0xA6/0xA7), marker 11 (0xA8, source unknown).
- NPC header cases: 0x00E away sub-values 5/6/7 (0xAE/0xAF/0xB0), which no `xi-trial` NPC produces.

Limits: provider fixtures hard-code id 14 and index per `docs/synthetic-provider.md`. Label evidence `synthetic provider (not LSB-produced behaviour)`. Update `kuluu-next-ak76` with the case list when taking the hold.

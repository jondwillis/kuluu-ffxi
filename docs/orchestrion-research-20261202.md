# Orchestrion research (census gap 160)

Survey worker `survey-e1c4-zk`, 2026-12-02. Owner Bead: `kuluu-next-zm81.14`.
Census gap 160: "Mog House Orchestrion: select music and play it for visiting players".
This is static research. No client ran. No scorecard, census or server state changed.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`, game `30261102_0`.
  Generated C `generated/all/funcs_003.c` and `funcs_010.c`. The recomp is evidence only.
  This document describes behavior. It does not reproduce recomp code.
- Game DATs in `build/game-installs/30261102_0`:
  - Zone 230 event DAT `ROM/21/39.DAT`, sha256 `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81`.
  - Zone 230 dialog DAT `ROM/25/39.DAT`, sha256 `d76c2d2a57fabe3698338a4036b99e6521099ca099b3b3c99cbae53b6b3a9a93`.
    Strings are XOR 0x80. Read with a local script; entry indices are below.
- Deployed trial server scripts, read only through `docker --context xi-trial exec xi-trial-map-1`:
  `/server/scripts/globals/symphonic_curator.lua`, `/server/scripts/globals/moghouse.lua`,
  `/server/scripts/zones/Southern_San_dOria/npcs/Symphonic_Curator.lua`. These are server behavior, not client authority.
- Square Enix: <https://www.playonline.com/pcd2/topics/ff11us/detail/14409/detail.html> (retail intent).
  BG Wiki Orchestrion page: hint only.
- Reused, not repeated:
  - Paired trial `docs/moghouse-orchestrion-furcc-paired-observations-20261201.json` (survey-485f-w29).
    It matched the menus and the owner preview, cancel and commit.
  - `docs/event-music-research-20261202.md` (gap 157). It covers the 8-slot music model (F1),
    slot writers (F2), the audible slot selector (F3) and the fade task (F4).
    This document cites only the Orchestrion-specific parts.

## Findings

### O1. Interaction and event

- The Orchestrion is item 426 (server enum `item.lua:155`). The Spinet is item 3677 (`item.lua:2468`).
- Placing the Orchestrion through Layout makes the server publish the Symphonic Curator.
  This is actor 17719442 (0x010E6092), index 146, beside the room door (w29 `A_orchestrion.room`).
- The client event is local bytecode: `ROM/21/39.DAT` block 126 (file offset 0x39674, 2616 bytes),
  actor 0x010E6092, events `[65535, 30034]` (`scripts/event_dat_blocks.py`).
- The block constants at block offsets 0x14-0x78 reference dialog entries 6773-6781 of `ROM/25/39.DAT`.
- There is no Orchestrion-specific code in FFXiMain. The name occurs only in item text (survey-e1c4-wp triage).

### O2. Menu text and song list source

All menu text and all song names are client data in the zone 230 dialog DAT:

| Entry | Text (control codes summarized) |
|---|---|
| 6773 | "You may use one of the instruments in your Mog House to play a different tune." |
| 6774 | "Play music from which instrument?" |
| 6775 | Query "Select an instrument." Rows "None for now." and four item-name tokens (instrument slots 0-3) |
| 6776 | Query "Change to what song?" Rows "Don't change at all.", 16 "Track: ..." rows, "Previous page.", "Next page." |
| 6777 | Spinet-only list: "Change music?" Rows "Not now." and 14 fixed tracks (Selbina ... Mog House) |
| 6778 / 6779 | Nanaa Mihgo statue lists: "Not now.", "Mog House.", and "Distant Worlds." or "The Pioneers." |
| 6780 | "Select this song?" Rows "Yes, this sounds splendid!" and "No, I've changed my tune." |
| 6781 | "This song cannot yet be played." |

- Each 6776 track row is a choice token with 5 alternatives: index 0 is "???", indices 1-4 are pages 1-4.
  Example row 1: `???/Mog House/Awakening/Echoes of a Zephyr/Bustle of the Capital`.
- Page 4 rows 8-16 are placeholders "#56" to "#64". The menu has 64 row positions.
- The event bytecode picks the alternative from the event parameters. The server sends no song names.
- Unlocks: the server derives `songPacks` from sheet-music key items (2152-2154, 2341, 2342, 2564, 2790-2792,
  3136, 3191, 3226-3228, 3268, 3329-3332, 3344, 3350, 3360; `key_item.codegen.lua`).
  Bit 0 (Mog House, Vana'diel March) is always set (`symphonic_curator.lua:20-21`).

### O3. Packets

Wire layouts are interoperability contracts. Values come from the deployed server and Kuluu codec.

1. c2s 0x01A talk on index 146.
2. s2c 0x034 event 30034. Params: `0`, song mask `0xFFFF`, `songPacks`, instrument mask
   (bit set means hidden; bit 0 Orchestrion, 1 Spinet, 2 and 3 Nanaa statues) (`symphonic_curator.lua:52-80`).
   A visible-GM character gets `songPacks` 0xFFFFFFFF and mask 0 (`:71-75`).
3. Preview: c2s 0x05B Mode 1 (UpdatePending) with the option. The server sends s2c 0x05F slot 6 to the owner only (`:169-171`).
4. Finish: c2s 0x05B Mode 0. Option 0 restores the stored track to the owner (`:174-176`).
   Any other option stores the track, sends 0x05F slot 6 to the owner, and to each visitor (`:177-185`).
- Option encoding (hint from the server table `:88-167`, not observed on the wire):
  `option = page * 256 + row * 16 + instrument`, instrument 1 Spinet, 2 Orchestrion, 3 and 4 Nanaa statues.
  Example: Vana'diel March = page 0, row 1, Orchestrion = 18.
- s2c 0x05F layout: +4 u16 slot, +6 u16 track (handler below).

### O4. Client music path for owner and visitor

- s2c 0x05F handler `0x100999f0` (`funcs_010.c:128637`), registered for opcode 0x5F at `0x1009465b` (`funcs_010.c:87052-87062`).
  It ignores slot 8 or above. It stores the track in the slot table `0x10487194` and invalidates the current track `0x104840cc`.
- Zone change init `f_10093720` clears all slots (`0x100938e8`-`0x10093911`, `funcs_010.c:81860-81907`)
  and clears the Mog House flag `0x104840f4` (`0x1009378d`, `funcs_010.c:81565`).
- Zone-in `f_10094190`, Mog House branch: it sets the Mog House flag (`0x10094334`, `funcs_010.c:86013`),
  then writes track 126 into slot 6 (`0x1009434d`, `funcs_010.c:86042`).
  The later MusicNum copy (`0x10095240`) writes only slots 0-5.
- The branch does not test owner or guest. A visitor and the owner both start at slot 6 = 126.
- Selector `f_10093e50` (`funcs_010.c:83710`): with the Mog House flag set and no zone 724 flag, slot 6 wins (`0x10093e76`-`0x10093e8b`).
- Music-change request `0x10037350` (`funcs_003.c:96822`) returns at `0x1003735c` when the track equals the last request.
  A server resend of the committed track does not restart it.
- Result: the client holds no Orchestrion state. The owner and each visitor hear whatever slot 6 track the server last sent
  since the last Mog House zone-in. Every zone-in resets slot 6 to 126.

### O5. Persistence and reset (server behavior on xi-trial)

- The stored selection is the owner's local variable `Symphonic_Curator_Music` (`symphonic_curator.lua:11-13`, `:179`).
- A visitor zone-in reads the owner's variable and sends 0x05F slot 6 after 1 s (`moghouse.lua:303-311`).
- The owner's own zone-in calls `trySetMusic` (`moghouse.lua:354`). It offers songs only for a Spinet or Nanaa statue
  without an Orchestrion (`moghouse.lua:196-221`). So the owner hears 126 again after any re-entry.
- w29 saw this: after the Kuluu owner re-zoned, the reference visitor heard 126.
- Retail persistence is not documented on the Square Enix page. It is server behavior and needs no client change.
- `symphonic_curator.lua` reads instruments with the talker's own `findItem`. A visitor at the Curator would see their own instruments.
  Whether a visitor can open the Curator at all is unverified.

### O6. Retail statements (Square Enix)

- "Background music may be changed by using the controller located near the entrance."
- "Players invited to your Mog House will also be able to enjoy the music."
- "Selecting a spinet song requires that both an orchestrion and spinet be in your Mog House."
- "If music that the player has not installed is selected, the regular Mog House music will play."
  It is unclear if "installed" means sheet music or game data. Dialog 6781 covers a locked row.

## Kuluu today

- Event: the generic event VM runs block 126 and the dialog DAT. No Orchestrion code exists (no match for
  `Orchestrion`, `Symphonic` or `Curator` in `kuluu*`, `ffxi-event`). w29 matched the menus and default cursor.
- Session: `kuluu-session/src/session/mod.rs:2149-2155` decodes 0x05F and emits `MusicChanged`.
  It casts the u16 slot to u8 (`:2151`). Slot 262 becomes slot 6. The reference ignores slot 8 or above.
- Audio: `kuluu-render/src/audio.rs`:
  - `:542-544` clears all slots on `ZoneChanged`. This matches `f_10093720`.
  - `:233` `MOG_HOUSE_BGM = 126` and `:287` use 126 when slot 6 is empty. The reference writes 126 at Mog House zone-in.
    The two differ only if a 0x05F slot 6 arrives after `ZoneChanged` and before the Mog House load ends.
  - `:476` `in_mog_house` comes from `snap.myroom`. Owner and visitor are treated alike, as in the reference.
  - `:593` `bgm_swap_needed` compares track ids. A same-track resend does not restart, as in the reference.
  - Fades: `BGM_FADE_SECS` crossfade differs from the reference task. This is event-music row P1, not repeated here.
- Furniture: `kuluu-render/src/mog_house.rs:108-117` draws placements only in the player's own room.
  A Kuluu visitor sees no furniture (`kuluu-next-db1t`). Music for the visitor does not depend on it.
- Layout placement in Kuluu is open (`kuluu-next-f6s0.24.3`). w29 staged the Kuluu owner by copying SQL rows.

## Trial recipe

Covers the w29 gaps. Follow the lease gate: acquire leases alone and stop on "held by".

- Leases: `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-zm81.14`,
  plus `reference-port:<p>` and `kuluu-keydrive-port:<p>`. Pair jwref1102/jwnat1102 (chars 7, 8) was used before.
- Identities: reference pin `4cb22de`, game `30261102_0`, instrumented root `/Volumes/Kuluu/src/xi-ref-audio`
  (`silent-sound-diagnostics.patch`, `silent-sound-volume-log.patch`). Record the Kuluu commit and binary hash.
- Before state: `scripts/trial-staging/dump.sh` for both chars (full dump). Generate the restore with `gen_restore.py`.
- Staging (leased chars only):
  1. Both chars logged out. Set both to zone 230 (Southern San d'Oria).
  2. Owner: `!additem 426`. For the Spinet rows also `!additem 3677`.
  3. Owner: move the items to the Mog Safe in the reference Items window. Place them with reference Layout.
     For a Kuluu owner, copy the placed rows by SQL as in w29 `fixture.staging`.
  4. Eligibility rows: `!togglegm` until the visible GM level is 0. Then `!addkeyitem 2152` (San d'Orian tunes) only.
  5. Party: invite outside, owner opens Open Mog. Visitor enters with
     `!exec player:visitMogHouse(<owner charid>, GetNPCByID(17719323))`. Kuluu lacks the Visit row (`kuluu-next-mwmc.8`).
- Launch: reference `scripts/run-reference.py --reference-profile baseline --silent-audio`, `FFXI_SOUND_LOG=1`.
  Verify effective settings. Kuluu `scripts/run-client.py --sound --menu-profile baseline --graphics-profile saved`,
  private `audio.json` master 0.0, `RUST_LOG=info,audio=info,kuluu_session::event_dialog=debug`.
- Scenarios (run each direction: reference owner with Kuluu visitor, then Kuluu owner with reference visitor):
  - S1 live commit: visitor inside. Owner previews Vana'diel March, then cancels, then commits.
    Expect visitor: no change at preview or cancel; 108 about 1-2 s after Yes.
  - S2 entry after commit: owner commits and stays. Visitor enters. Expect 108 about 1 s after zone-in.
  - S3 owner re-entry: owner leaves and re-enters. Record the owner track and the next visitor entry track.
  - S4 locked rows (visible GM 0): record "???" rows and the response to a "???" row (expect 6781).
    Record which pages and rows show names with key item 2152.
  - S5 Spinet: Spinet placed with and without the Orchestrion. Record the instrument rows and list 6777.
  - S6 Close Mog with a visitor inside. Record the visitor's position and music.
  - S7 visitor at the Curator: record if index 146 is targetable and what the event shows.
- Captures:
  - Reference: `[sound]` open lines. Normalize with `scripts/audio-event-log.py`.
  - Kuluu: "0x05F MUSIC packet", "audio: 0x05F slot=6", and event_dialog choice lines (option values for O3).
  - No reference packet logger exists. Infer the reference option from the 0x05F track the Kuluu peer receives.
  - Frames of each menu on both clients.
- Restore: unplace furniture through Layout if the dump predates placement. Restore from the before dump
  (child tables, then `chars` by column UPDATE; w29 notes ERROR 1442 on REPLACE). Restore the visible GM level.
  Compare `after_restore.sql` with `before.sql`. Release the leases.

## Proposed rows

Proposals only. None is added to the scorecard. Families: `audio` and `mog-house`.

| # | Family | Proposed row | Status | Reason class | Mechanism |
|---|---|---|---|---|---|
| P1 | audio | Visitor present at the owner's commit hears the chosen track; preview and cancel do not change the visitor | unverified (reference visitor seen; Kuluu visitor not) | undecided | 0x05F slot 6 receipt and Mog House slot priority |
| P2 | audio | Visitor entering after a commit hears the owner's track about 1 s after zone-in | unverified (Kuluu visitor seen; reference visitor confounded) | undecided | Same as P1, zone-in order |
| P3 | audio | Mog House zone-in resets slot 6 to 126; a prior room's selection does not carry over | unverified | undecided | Zone-in slot 6 default and slot clear |
| P4 | audio | Locked songs show "???"; choosing one prints "This song cannot yet be played." | unverified | undecided | Event VM choice token and dialog 6781 |
| P5 | audio | Spinet and Nanaa statue rows in the instrument query and their song lists (6777-6779) | unverified | undecided | Event VM item-name tokens and branch on params |
| P6 | audio | 0x05F with slot 8 or above is ignored | different (static) | needs-fix | Session 0x05F decode keeps the u16 slot |
| P7 | audio | Same-track 0x05F resend after commit does not restart the song | unverified (static agree) | undecided | Music-change request dedupe |
| P8 | mog-house | Close Mog or owner exit with a visitor inside: visitor result and music | unverified | undecided | Server-driven; client zone change path |

- P1 and P2 share a mechanism but are separate triggers. Keep separate rows.
- P3 interacts with the event-music fade rows. P3 covers the slot value only.
- P6 needs packet injection on the lock server. LSB never sends such a slot.

## Open questions

1. Is the option encoding in O3 the value the reference sends? Capture Kuluu choice lines and compare 0x05F results.
2. Can a visitor open the Curator? Whose instruments and unlocks does it show? (server-dependent)
3. Does retail keep the selection after the owner leaves or logs out? LSB does not. This is a server content question.
4. What does "not installed" mean in the Square Enix fallback sentence: sheet music or local data?
   The client missing-file path was not traced.
5. Does a 0x05F slot 6 that arrives before the Mog House load completes survive in the reference? It is overwritten at `0x1009434d` if it lands earlier.
6. Which event parameter bits select page alternatives in 6776? The bytecode of block 126 was not decoded.

# Fellow and marker fixtures for one lock-server hold (survey-e1c4-zz72, 2026-12-02)

This document makes census gaps 597, 598, 599, 615 and 616 runnable in one hold of the labelled lock server.
The fixtures and gap routes are in `scripts/synthetic-provider/registry.json`.
`scripts/test_synthetic_provider.py` class `FellowMarkerFixtures` checks the layouts.
No client was launched and no lease was taken to write this document. No observation is recorded here.

## Provenance

- 0x00E offsets come from the Kuluu decoder, `ffxi-proto/src/decode/entity.rs`. Packet offset = decoder body offset + 4.
  - flags0 and the long-name marker are at 0x18, animation at 0x1F and status at 0x20.
  - animationsub is at 0x2A, look.size at 0x30, model u16 at 0x32, and extra at 0x34.
  - SendFlg bits: 0x01 position, 0x02 status, 0x04 general, 0x08 name, 0x10 look, 0x20 despawn, 0x40 long name.
- TALKNUM layouts (0x036, 0x043, 0x027) and the 0x02A zone message come from `ffxi-proto/src/decode/messages.rs`.
- Zone 102 dialog lines come from file 6522 (`ROM/24/39.DAT`).
- Archanne menus come from `ROM/21/52.DAT` (SHA-256 e73aa76b…) and `ROM/25/52.DAT` (SHA-256 df5de3db…). The full hashes are in the fixture `layout_source`.
- Recomp addresses below are citations into `reference/xi-on-anything/generated`. That code is evidence only. No recomp C is copied.
- These wire layouts are interoperability contracts and are encoded directly.

## Fixture ids per gap

| Gap | Owner Bead | Route | Fixtures |
|---|---|---|---|
| 597 | kuluu-next-f6s0.27.51.2 | packet-injection | fellow-0x00e-spawn-zone102, fellow-speech-0x036-6574, fellow-speech-0x036-6574-type2, fellow-speech-0x036-6587, fellow-speech-0x036-6424, fellow-speech-0x043-6574, fellow-speech-0x027-6573-choice1 |
| 598 | kuluu-next-f6s0.27.51.1 | event-overlay | archanne-memory-recall-10007 |
| 599 | kuluu-next-f6s0.27.2 | packet-injection | zone-msg-fellow-refusal-102-6403, zone-msg-fellow-refusal-102-6633, zone-msg-fellow-refusal-102-8004, zone-msg-fellow-refusal-102-12385 (spawn fixture optional) |
| 615 | kuluu-next-fk50.46.3 | packet-injection | marker-gate-0x00e-std-2423-s0, marker-gate-0x00e-std-2423-s3, sparkle-0x00e-2424-s0, sparkle-0x00e-2422-s0, sparkle-0x00e-2423-anim1, sparkle-0x00e-2423-sub1, sparkle-0x00e-despawn, marker-gate-0x00e-std-1336-s0 |
| 616 | kuluu-next-fk50.46.2 | packet-injection | marker-gate-0x00e-std-2423-s0, -s2, -s3, -s7, marker-gate-0x00e-kind6-2423-s0, marker-gate-0x00e-std-1336-s0, marker-gate-0x00e-std-52-s0 |

## Single-hold sequence on xi-survey

Run the sequence once for the reference client and once for Kuluu, on the same character and lock server.
Lease, start and release the lock server with `python3 scripts/synthetic_provider.py lock` as the bead-cycle skill describes.
`python3 scripts/synthetic_provider.py inject-command <ids…>` prints one `!inject synthetic/<id>.bin` line per fixture.
Each `!inject` reaches only the commanding character. Capture a frame and the chat log after each step.

### Part A: zone 243, Archanne (gap 598)

1. With the character offline: `python3 scripts/synthetic_provider.py place <char> archanne-memory-recall-10007`. This places the character in Ru'Lude Gardens at (-52.6, 12.0, -35.6), rotation 162.
2. Log in. Archanne (actor 17772665) is about 2 yalms away.
3. `!exec player:setLocalVar('synS',1)` and `!exec player:setLocalVar('synU',1)`.
4. Talk to Archanne twice. LSB DefaultActions alternates Talk between the image default (event 10007, all parameters 0) and the overlay. Record both.
   - On the overlay talk, pick Other Quests, then Fellow Points. The update preset 1 (p0 = 1) answers.
5. `!exec player:setLocalVar('synU',0)`. Repeat step 4 for `synS` 2, 3 and 4. Cancel at the row menu, or choose a row to see the fade-out path.
6. `!exec player:setLocalVar('synS',2)` and `!exec player:setLocalVar('synU',2)`. Talk, open Other Quests and choose a row.
7. Cleanup: `!exec player:setLocalVar('synS',0)` and `!exec player:setLocalVar('synU',0)`.

Talk presets (event 10007, p0..p5 = hide masks of menus 12939..12944, p6 = price, p7 = held gil):

| Preset | p0..p5 | p6, p7 | Expected reference |
|---|---|---|---|
| 1 | 0xFFFFFFFE ×2, 0xFFFFFFDE, 0xFFFFFFFE ×3 | 10, 100000 | 10920 with price 10. Menu 12938 shows only Nothing and Other Quests. 12941 shows only Nothing and "Fellow Points." |
| 2 | all 0 | 10, 100000 | All seven top rows. 12941 shows all 21 rows. |
| 3 | 0xFFFFFFFE ×2, 32, 0xFFFFFFFE ×3 | 10, 100000 | 12941 shows every row except "Fellow Points." |
| 4 | all 0 | 10, 0 | 10921 refusal only. |

Update presets: preset 1 (p0 nonzero) shows 6540 "You do not have enough gil.". Preset 2 (p0 = 0) fades out.

- Kuluu expectation: the same menu rows from the same event bytecode and masks, in Kuluu chrome.
- Confidence: medium. The talk path and menus are static facts. The mask polarity (set bit hides a row) and the update reply meaning come from a static reading. Step 4 confirms them.

### Part B: zone 102, fellow speech and refusals (gaps 597 and 599)

1. `!pos 345 24.1 -33.5 102` (La Theine Plateau, near the ??? at 345.677, 24.101, -31.757).
2. Inject `fellow-0x00e-spawn-zone102`. It creates a dynamic NPC "Synthfellow" (UniqueNo 17197040, ActIndex 0x7F0), a Hume female in equipped look kind 1, at (347, 24.1, -30). It uses the long-name path (SendFlg 0x40, byte 0x01 at 0x18, name at 0x44).
3. Inject the speech fixtures in this order. Record the chat text, colour and the chat filter class of each:
   1. `fellow-speech-0x036-6574`: 0x036 Type 0, line 6574 "You called? / I'm ready to go."
   2. `fellow-speech-0x036-6574-type2`: same line, Type 2.
   3. `fellow-speech-0x036-6587`: "Meow!"
   4. `fellow-speech-0x036-6424`: "I'm ready. / I suppose."
   5. `fellow-speech-0x043-6574`: 0x043 with sName "Synthfellow".
   6. `fellow-speech-0x027-6573-choice1`: 0x027 TALKNUMWORK2, template 6573 with Num1[0] = 1 and Flags bit 0 (speaker from UniqueNo).
4. Inject the refusal fixtures: `zone-msg-fellow-refusal-102-6403`, `-6633`, `-8004`, `-12385`. Each is a 0x02A with MesNum 0x8000 + index, so no speaker shows.
5. Cleanup: zone out. The server never knew the fellow entity.

Expected reference:

- Gap 597: "Synthfellow : You called?" and "I'm ready to go." in the NPC chat colour for Type 0. Type 2 uses chat mode 0x90 (mode table [0x8E, 0xA1, 0x90, 0x91, 0x92, 0xA1, 0x94, 0x95]). 0x043 names the speaker from sName even without an entity. 0x027 choice 1 gives the same text as 6574.
- Gap 599:
  - 6403: "A party member has an NPC called up. / You cannot take part in this event."
  - 6633: "You are unable to disband with your fellow at this time."
  - 8004: "One or more party/alliance members has a fellow active."
  - 12385: "You must dismiss your fellow first."
  - The last three carry the `<1f>` system-colour prefix.
- Kuluu expectation: the same lines through `emit_zone_message_chat` (`kuluu-session/src/session/mod.rs`). The chat mode and colour of each Type are the comparison.
- Confidence:
  - Gap 599 is high for text. The server chooses these lines and the client only formats them. The retail carrier opcode is unobserved.
  - Gap 597 is low to medium. The retail carrier (0x036, 0x043 or 0x027) and the Type of fellow speech are unobserved (research open question 6). The variants bracket them.
  - The retail fellow spawn layout is uncaptured. Gear ids and the dynamic index follow LSB conventions that the Kuluu decoder mirrors.

### Part C: zone 37, marker gate and sparkle routines (gaps 616 and 615)

1. `!pos 588 0.5 57.5 37` (Temenos). The injected entity is actor 16929269, ActIndex 501, at (590, 0.5, 62), about 5 yalms away.
2. Gap 616 matrix. After each injection, try `/targetnpc`, Tab, and a click on the entity. Record visibility and selection:
   1. `marker-gate-0x00e-std-2423-s0`: kind 0, model 2423, status 0.
   2. `marker-gate-0x00e-std-2423-s2`: status 2.
   3. `marker-gate-0x00e-std-2423-s7`: status 7.
   4. `marker-gate-0x00e-kind6-2423-s0`: look kind 6 (Type 7).
   5. `marker-gate-0x00e-std-52-s0`: model 52.
   6. `marker-gate-0x00e-std-1336-s0`: control model 1336.
3. Gap 615 sequence. Watch the sparkle colour and any replayed init, pop0, efon, efof or dead routine:
   1. `marker-gate-0x00e-std-2423-s0` (amber, init).
   2. `sparkle-0x00e-2424-s0` (blue).
   3. `sparkle-0x00e-2422-s0` (green).
   4. `marker-gate-0x00e-std-2423-s3` (hidden).
   5. `marker-gate-0x00e-std-2423-s0` (returns).
   6. `sparkle-0x00e-2423-anim1` (animation 0x1F = 1).
   7. `sparkle-0x00e-2423-sub1` (animationsub 0x2A = 1).
   8. `sparkle-0x00e-despawn` (SendFlg 0x20).
   9. `marker-gate-0x00e-std-2423-s0` (respawn).
   10. Walk away past 30 yalms and back. Wait one game hour. These are the distance and clock candidates.
   11. `marker-gate-0x00e-std-1336-s0` (pale control).
4. Cleanup: inject `marker-gate-0x00e-std-2423-s0` last, or zone out. The server state is unchanged.

Gap 616 mechanism (recomp gate 0x10098210, predicate 0x10098180, target set 0x1007e1d9):

- The gate keys on the entity Type byte (entity+0xEE). Look kind 0 sets Type 2 and kind 6 sets Type 7.
- Type 2 or 7 with a model in 50-59, 814-817, 960-969, 1847-1862, 2420-2429 or 2490-2499 fails the gate. Target set calls the gate first.
- The census phrase "status 2 or 7" most likely means this Type byte, not the status byte at 0x20. The s2 and s7 variants probe the other reading.
- Expected reference:
  - 2423 s0, s2, s7 and kind 6 are visible and not selectable.
  - Model 52 draws nothing and is not selectable.
  - 1336 is visible and selectable.
  - s3 is hidden.
- Kuluu expectation: Kuluu has no marker gate, so it selects 2423 and model 52. That is a `needs-fix` difference if the reference confirms the gate.
- Confidence: medium for the Type reading. Low for model 52, because stock invisible ??? NPCs use it and are reached through events.

Gap 615 mechanism (recomp f_100c9c10, toggle at 0x100ca273-0x100ca2da):

- A local flag is compared with bit 0x04 of actor+0x8ac. A 0 to 1 change runs efon. A 1 to 0 change runs efof.
- The same function copies render state between two actors and computes a game-clock term (call 0x1031326c, divide by 15) and a distance comparison.
- The flag source is not traced. pop0 is pushed at 0x10090a54 and dead at 0x10091abd.
- Expected reference:
  - A model change reloads the colour and runs init again (kind-0 arm marks the model dirty, 0x1009ca35).
  - s3 hides the entity. s0 brings it back and runs init.
  - animation 1 changes no colour.
  - The efon/efof trigger is unknown. The probes and step 10 test it.
- Kuluu expectation: Kuluu runs init when status leaves 3 and maps animationsub 1 to ini1 (`ffxi-actor/src/actor_state.rs` SPECIAL_ROUTINE_TABLE). It has no efon/efof mapping.
- Confidence: low for efon/efof. High for the model-change and status 3 rows from `docs/temenos-qqq-marker-research-20261202.md`.

## Readiness

| Gap | Readiness | Reason |
|---|---|---|
| 598 | ready | Overlay and presets exist. The trial confirms the mask polarity. |
| 599 | ready | Server-chosen lines. Only the carrier is unknown. |
| 597 | probe | Retail carrier and chat mode of fellow speech are unobserved. |
| 616 | probe | Type byte versus status byte reading. |
| 615 | probe | efon/efof flag source is not traced. |

## Existing fixture defect (not changed here)

`temenos-qqq-0x00e` and `mog-tablet-0x00e-spawn-17187553` write the model at packet offset 52 instead of 0x32 (50).
They also label offset 32 "Animation", but offset 32 (0x20) is the status byte.
Their owners should correct them. Their trials until then test a different model than intended.

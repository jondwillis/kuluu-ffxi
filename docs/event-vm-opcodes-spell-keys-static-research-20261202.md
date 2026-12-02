# Event VM opcodes 0x87/0x88/0x8C/0xB3 and spell-table negative keys: static research (2026-12-02)

Survey worker `survey-485f-h78`. Static research only. No client was launched.
No game asset, raw dump or recomp output is in this document.

Beads: `kuluu-next-f6s0.18.53` (part A), `kuluu-next-zdd.29.68` (part B).

## Identity

| Item | Value |
| --- | --- |
| Host | Mac mini, `/Users/jon/src/kuluu` main worktree |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean |
| Reference image | `generated/FFXiMain.unpacked.dll` SHA-256 `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde` |
| Game | `build/game-installs/30261102_0`, `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` (`retail-2026-11`) |
| Kuluu | `e8937912` plus unrelated dirty files of other sessions; no crate edits by this survey |
| Settings | Not applicable (static) |

Locators cite reference VAs in `generated/all/funcs_*.c` (`/* VA: ... */` comments).
Throwaway scripts stay under `artifacts/survey-485f/h78/` and are not in Git:
`scan.py`, `scan-30261102_0.json`, `spell_audit.py`, `spell_audit.jsonl`.

## Part A: event VM opcodes

### Dispatch

- Opcode dispatcher `f_100bc280` jumps through the table at `0x100bc960` (opcodes up to 0xDA).
- Handlers: 0x87 → `100b9140`, 0x88 → `100b9220`, 0x8C → `100b98e0`, 0xB3 → `100bbaf0`.
- Every handler sets the event yield byte (`[this+0x25a] = 1`) on return. Each opcode yields once per step.
- Exec pointer: u16 at `[this+0x256]`. "Advance n" below means pointer += n. "Wait" means yield without advance.
- Work operand read `100af4b0`, write `100af310`, resolver `100af4c0`:
  operand < 0x50 is local work; 0x1000–0x105F is the zone work block (Kuluu `WORK_ZONE_BASE`);
  0x1700–0x171F is the parameter extension block (Kuluu `PARAM_EXT_BASE`).
  "W(n)" below means "operand read from the word at byte n after the opcode".
- Outgoing packet allocation `100fc3c0(id,0,0)` has a per-id rate limit. On a null result the handler waits and retries next step.
  Send is `100fc4d0` → `100ddd20(pkt, size, 0)`.
- Incoming handlers are registered with `100fc3a0(id, handler)`.

### 0x87 and 0x88 (World Pass)

| Sub | Width | Behaviour |
| --- | --- | --- |
| 0 | 2 | Send 0x01B, size 0x1C, u16 at +4 = mode. Set pending byte `0x1048557a = 1`. Advance 2. |
| 1 | 2 | Wait while `0x1048557a != 0`; then advance 2. |
| 2 | 2 | As sub 0 with the second mode. |
| other | - | Wait forever (no advance). |

- Modes: 0x87 sub 0 → 0, 0x87 sub 2 → 2, 0x88 sub 0 → 1, 0x88 sub 2 → 3.
- The handlers read no operands and write no work.
- Reply: incoming 0x059 handler `1009fa00` clears `0x1048557a` and writes:
  zone work 0x1002 = signed byte at +0x20; 0x1003–0x1005 = 12 raw bytes at +0x04..+0x0F;
  0x1006 = signed byte at +0x21; 16 bytes at +0x10..+0x1F go to the event string buffer at `0x10488d08`, terminated at `0x10488d18`.
  That buffer is the same one that 0x033 and 0x05C replies fill.
- Cleanup: event reset `100aed00` clears `0x1048557a` when an event starts. No timeout exists; a missing reply holds sub 1 forever.
- Interop note, not an authority: the LSB provider `scripts/globals/world_pass.lua`
  (SHA-256 `5fdd8e1047b77eea29c9c07db662c7392ef8ffc31c6c3d5f842845888e690479`)
  names modes 0–3 BEGIN_PURCHASE, CONFIRM_PURCHASE, BEGIN_GOLD, CONFIRM_GOLD. The Gold purchase charges gil and writes `char_world_passes`.

### 0x8C (guild recipe and Adjutant requests)

Jump table `0x100b9b4c`. All sends are outgoing 0x058, size 0x14, u16 mode at +0x0A.

| Sub | Width | Mode | Fields written (offset = operand) | Pending |
| --- | --- | --- | --- | --- |
| 0 | 8 | 1 | +4=W(2), +6=W(4), +8=W(6) | set |
| 1 | 2 | - | Wait while `0x10480a90 != 0`; then advance | - |
| 2 | 12 | 2 | +4=W(2), +6=W(4), +8=0, +0x12=W(6), +0xC=W(8), +0xE=W(10) | set |
| 3 | 10 | 3 | +4=W(2), +6=W(4), +8=0, +0x12=W(6), +0x10=W(8) | set |
| 4 | 10 | 4 | Same fields as sub 3 | set |
| 5 | 14 | 5 | +0xC=W(2), +4=W(4), +6=W(6), +0x12=W(8), +0x10=W(10), +8=W(12) | not set |
| other | - | - | Wait forever | - |

- Pending byte `0x10480a90`. Sub 5 sends without a wait.
- Reply: incoming 0x031 handler `1009f7c0` selects on the u16 at +0x30 (table `0x1009f8d0`) and clears `0x10480a90` for every mode.
  - Modes 1 and 3: zone work 0x1040–0x1044 = u16 at +0x04..+0x0C; 0x1045–0x104C = u16 at +0x10..+0x1E;
    0x104D–0x1054 = u16 at +0x20..+0x2E (`1009f960`); 0x1055 = u16 at +0x0E.
  - Mode 2: 0x1002–0x1009 = u16 at +0x10..+0x1E; parameter extension 0x1700–0x1707 = u16 at +0x20..+0x2E; 0x1708 = u16 at +0x32.
  - Mode 4: header as mode 1. Then `1009f8e0` expands up to 8 (id, count) pairs into 0x1045–0x104C,
    repeating each id count times, with 1 in 0x104D–0x1054 and zero padding. 0x1055 = u16 at +0x0E.
- Cleanup: event reset `100aed00` does not clear `0x10480a90`. Only the 0x031 handler writes zero (`1009f825`, `1009f864`, `1009f8c3`).
  A lost reply can carry the pending state into a later event. This is a trial question, not a verified defect.

### 0xB3 (rankings)

Jump table `0x100bbd4c`. Descriptor at `0x10480aa8`: kind, status (`aa9`), page selector (`aaa`), argument (`aab`).
Row buffer `0x10487038`, 0xE10 bytes (100 rows of 36 bytes). Transfer object pointer `0x10487f08`.
Ranking window object `0x10664444`, menu resource name "menu    rank" (`0x10385618`).

| Sub | Width | Behaviour |
| --- | --- | --- |
| 0 | 4 | Request kind 1 with argument W(2). |
| 3 / 4 / 6 / 7 | 4 | Request kind 10 / 11 / 12 / 13 with argument W(2). |
| 1 | 14 | Wait while status is 0. Then W@2 = status (signed), W@4 = u16 `ac0`, W@6 = byte `ae4`, W@8 = byte chosen by argument 1..7 (`100a3410`), W@10 = byte `ae7`, W@12 = byte `ae6`. |
| 5 | 18 | Wait while kind or status is 0. Then the six sub 1 writes, plus W@14 = u32 `adc`, W@16 = u32 `ae0`. |
| 2 | 2 | If the window object exists, open the ranking list (`1020a2a0`). The title is chosen by argument 1..7. |
| 8 | 2 | If the window object exists, close or refresh it (`1020a330`). |
| 9 | 4 | W@2 = 1 when the window object exists and its field +8 is nonzero; else 0. |
| other | 2 | Advance only. |

- Request helper `100a3310(kind, arg)`: argument outside 1..7 becomes 0. Kind must be 1 or 10..13.
  It does nothing while a transfer is in flight (`0x10487f08 != 0`). It sets `0x1047d13c = 1` and starts a transfer (`100a2790`, `100a28e0`, `100a2b70`).
- Request subs do not wait. The scripts always follow them with sub 1 or sub 5, which do the wait.
- Reply: incoming 0x04D handler `100a2f70` (`100a2dd0`, `100a2d20`) sets status = byte at +5,
  copies the own-entry block (u32 at +0x18 and 36 bytes) into descriptor +0x18..+0x3F, and copies rows into the row buffer.

### Kuluu state

- `ffxi-event/src/vm.rs` returns `StepResult::Unimplemented` for all four opcodes (around line 2301). Any event below stalls at the first one.
- `ffxi-event/src/opcode_meta.rs` `sub_size` agrees with every handler width above. Its source cites a community table; the widths are now confirmed against the recomp.

### Reachability scan

Method: recursive descent from every event entry of all 299 event DATs in `30261102_0`
(file id 5820+zone, or 84735+zone from zone 256). It follows 0x01, 0x02, 0x1A, 0x3E, 0x44 and 0x82 targets.
It stops at 0x00, 0x1B, 0x21, 0x26 and unknown widths. 0x5B and 0x66 use width 15 (recomp helper `100b5210`).
NPC names come from file 6720+zone or 86235+zone.

Coverage limits: 220 path stops on unknown widths (mostly 0x9D sub 0x0C: 96, 0x9D sub 7: 17, and 0xFF-like data bytes).
Branch shapes of 0x5F, 0x9D and 0xD4 were not followed. Raw byte matches (0x87: 35956, 0x88: 25220, 0x8C: 23851, 0xB3: 22301) are not usable leads.

Event DAT identities (file id, path, SHA-256):

| Zone | File | Path | SHA-256 |
| --- | --- | --- | --- |
| 48 Al Zahbi | 5868 | ROM4/0/53.DAT | `c6026b17bff1c3a21f9d3b7dda3d5121e333188821da3355c580c65ec87b37e6` |
| 50 Aht Urhgan Whitegate | 5870 | ROM4/0/55.DAT | `108aa8cb72734c272897436a103ebd3bfeabbef85b2b935c658aed6acd1475ba` |
| 80 Southern San d'Oria [S] | 5900 | ROM/20/17.DAT | `6425d14bb57a5075657148485dac4a17f04d82c25204da77890160249f6b3ec2` |
| 87 Bastok Markets [S] | 5907 | ROM/20/24.DAT | `0c9b2876465365549f3056162344010edb8926c7de367ca3edf413f808a7c3d5` |
| 94 Windurst Waters [S] | 5914 | ROM/20/31.DAT | `53b24d81a5f1870008777d6c0012648c7e0981695abbff4864a65decb673468a` |
| 104 Jugner Forest | 5924 | ROM/20/41.DAT | `f4038adac1fddd86f05457106b8b64b225436e9afe3b624ccad32c2443283a0b` |
| 109 Pashhow Marshlands | 5929 | ROM/20/46.DAT | `1f28d7639c8d1bdcaffd09006abe88a48467e2acda03f1f76223d928ac4b9f23` |
| 119 Meriphataud Mountains | 5939 | ROM/20/56.DAT | `24313c35cb35f452e04f2a971302c056288c61acaab017b0e3010cd354a7ad71` |
| 230 Southern San d'Oria | 6050 | ROM/21/39.DAT | `9af8ffee2523e77e3bb857303fa6e39df2a573081d7a619a30c5599a120caa81` |
| 231 Northern San d'Oria | 6051 | ROM/21/40.DAT | `447ec72a2546987028f19aa9efb89a576ee65809c32854a620154ae4bdabfea5` |
| 232 Port San d'Oria | 6052 | ROM/21/41.DAT | `5d8ff00b95f98413692ef82987f61717141ba6d97b92eab0cf5c03e32f9a804c` |
| 234 Bastok Mines | 6054 | ROM/21/43.DAT | `abd18df934dc22485ee31f41357e02eeda5a2ccc7834a6f873a87eaef5e17cf0` |
| 235 Bastok Markets | 6055 | ROM/21/44.DAT | `d4522597d72509e6c9b28033de910be69e0b4de4932cd21efbd5c5acfab4fab9` |
| 236 Port Bastok | 6056 | ROM/21/45.DAT | `c0e6dbad530f4645e2a35d92930ada37721c052caef47d65c426515a037adea8` |
| 237 Metalworks | 6057 | ROM/21/46.DAT | `c68cacd2e72fa375cdc399645609e22db73eb718c16327d38dd76c3f28667629` |
| 238 Windurst Waters | 6058 | ROM/21/47.DAT | `29d756320228d7a322fca5d1f44a0becf41443c3956e9137f8b4afaf1f56d4eb` |
| 241 Windurst Woods | 6061 | ROM/21/50.DAT | `3b2a51c0cb803f5a02efb36c1a239b4ae7e8428b831e3911c29d13dbf8d7c46c` |
| 242 Heavens Tower | 6062 | ROM/21/51.DAT | `241b4e05e0730f73ee086b3953837bf43dec790d735bec90646b0bc458f7e7a2` |
| 243 Ru'Lude Gardens | 6063 | ROM/21/52.DAT | `e73aa76b1a886d772983f5302edd313e127167a8f152af5f759b1b535f2cc330` |
| 244 Upper Jeuno | 6064 | ROM/21/53.DAT | `9e3833c60c415610183e1ee6a8984d224591af33fed5c344cd4de5fde07880aa` |
| 248 Selbina | 6068 | ROM/21/57.DAT | `c12f9ee791574528e5587f283324993b9d00f56c63a1eddde3503116d0ded270` |
| 249 Mhaura | 6069 | ROM/21/58.DAT | `94aa9fdb7f58122c9672ee2817e388aff045d08094a2f0e274a01e274cc49bf4` |
| 256 Western Adoulin | 84991 | ROM9/5/53.DAT | `1abf7514eb9b35ba5c846a877c841602ff4a95adeb51170a98fd90d6000d7673` |

#### 0x87 and 0x88

Both opcodes, subs 0, 1, 2, in one event per dealer: Ambleon (232, actor 17727573) event 710;
Kachada (236, 17743934) event 96; Gamimi (242, 17768473) event 10000.
The sequence is 0x87 sub 0, sub 1, then 0x87 sub 2, sub 1; 0x88 follows the same shape on another branch.

#### 0x8C (59 events)

| Zone | NPC (actor) event: subs |
| --- | --- |
| 48 | Numaaf (16974306) 222, Nudahaal (16974311) 224, Zwaluh (16974312) 226, Gidappa (16974313) 228, Rajaaha (16974314) 230, Macici (16974315) 232, Yudi Yolhbi (16974316) 234: 0–3 |
| 50 | Sulbahn (16982119) 636, Hadayah (16982120) 638, Shahau (16982121) 640, Kemha Flasehp (16982122) 642: 0–3 |
| 80 / 87 / 94 | Adjutant (17105368) 304 / (17134090) 304 / (17162838) 305: 1, 4, 5 |
| 230 | Faulpie (17719379) 648: 1–3; Orechiniel (17719380) 650: 0–1; Kipopo (17719381) 651: 0–1; Tek Lengyon (17719382) 652: 1–3 |
| 231 | Cheupirudaux (17723427) 621: 1–3; Ulycille (17723428) 623: 0–1; Amarefice (17723429) 624: 0–1; Ramua (17723430) 625: 1–3; Mevreauche (17723435) 626: 1–3; Greubaque (17723436) 628: 0–1; Pinok-Morok (17723437) 629: 0–1; Beadurinc (17723438) 630: 1–3 |
| 234 | Abd-al-Raziq (17735710) 120: 1–3; Azima (17735711) 122 and 541: 0–1; Titus (17735712) 123: 0–1; Sieglinde (17735713) 124: 1–3 |
| 235 | Reinberta (17739790) 300: 1–3; Fatimah (17739791) 302: 0–1; Wulfnoth (17739792) 303: 0–1; Ulrike (17739793) 304: 1–3 |
| 237 | Ghemp (17747971) 101: 1–3; Wise Owl (17747972) 103: 0–1; Hugues (17747973) 104: 0–1; Romero (17747974) 105: 1–3 |
| 238 | Piketo-Puketo (17752134) 10013: 1–3; Kipo-Opo (17752135) 10015: 0–1; Jacodaut (17752136) 10016: 0–1; Hakeem (17752137) 10017: 1–3 |
| 241 | Ponono (17764393) 10011, Anillah (17764395) 10015, Peshi Yohnts (17764402) 10016, Kyaa Taali (17764405) 763 and 10020: 1–3; Terude-Harude (17764394) 10013, Nikkoko (17764396) 10014, Lih Pituu (17764403) 10018, Ronana (17764404) 10019: 0–1 |
| 256 | Actor 17826009 (name record "Mischief Marker", not verified in game) events 5045–5051: 1–3 |

No event uses 0x8C sub 4 or sub 5 except the three Adjutants.

#### 0xB3

| Zone | NPC (actor) | Event | Subs |
| --- | --- | --- | --- |
| 104 | Marshal (17203827) | 26 | 0, 1, 2, 3, 5, 7, 9 |
| 109 | Marshal (17224305) | 24 | 0, 1, 2, 3, 5, 7, 9 |
| 119 | Marshal (17265250) | 41 | 0, 1, 2, 3, 5, 7, 9 |
| 243 | Marshal (17772658) | 44 | 0, 1, 2, 3, 5, 9 |
| 244 | Marshal (17776806) | 92 | 0, 1, 2, 3, 5, 9 |
| 248 | Chenon (17793134) | 10006 | 0, 1, 2, 4, 5, 7, 9 |
| 248 | Chenon (17793134) | 10007 | 3, 5, 6, 7 |
| 249 | Coordinator Moogle (17797321) | 404 | 0, 1, 2, 3, 5, 7, 9 |
| 249 | Debug Book (17797275) | 381 | 0, 1, 2, 3, 5, 9 |

No event uses sub 8. Each request (0, 3, 4, 6, 7) is followed directly by sub 1 or sub 5.

### Paired-trial requirements

All trials record outgoing packet bytes, incoming reply bytes, order, wait steps, and the work values after the reply.

1. World Pass (0x87/0x88). Server: lock bundle `kuluu-next-2xn8` (Gold World Pass staging, `char_world_passes` rows).
   Scenario: Kachada (Port Bastok) event 96, or Ambleon 710 / Gamimi 10000. Capture 0x01B modes 0–3 and each 0x059 reply.
   Check the zone work 0x1002–0x1006 values and the 16-byte string. Check the purchase dialogue text that uses them. Restore gil and pass rows.
2. Guild recipe (0x8C subs 0–3). Server: `xi-trial`, normal guild NPCs. Ramua sub 1–3 is already the `kuluu-next-oapa` scenario.
   Add one sub 0 NPC, for example Orechiniel or Kipopo (Southern San d'Oria). Capture 0x058 modes 1–3 and 0x031 modes 1–3.
   Check zone work 0x1040–0x1055, 0x1002–0x1009 and 0x1700–0x1708.
3. Adjutant (0x8C subs 4, 5). Route unknown. No provider script exists for the [S] Adjutants. Mode 4 reply expansion and the no-wait mode 5 send stay unobserved.
   Next step: find the provider route before a trial. Lock bundle `kuluu-next-4y3c` (Campaign) is a possible fit, not verified.
4. Rankings (0xB3). Server: lock bundle `kuluu-next-vw15` (Chenon contest row). Scenario: Chenon (Selbina) events 10006 and 10007.
   Capture the request kinds 1, 10–13 with their arguments, the 0x04D replies, status wait, work outputs W@2..W@16, and ranking window open, title and close.
5. Marshal and Mhaura Debug Book / Coordinator Moogle (0xB3): no provider route found. Not reachable on the trial server now.

## Part B: spell-table negative keys

Method (script `artifacts/survey-485f/h78/spell_audit.py`, adapted from `artifacts/spell-profile-unch94/audit.py`):
resolve file id 81 through every VTABLE/FTABLE pair; find type 0x49 `mgc_` sections; split into 100-byte records.
Key = popcount(byte 0x02) − popcount(byte 0x0B) + popcount(byte 0x0C).
Decode every record with both the canonical absolute-key rotation and the current Kuluu rotation, and compare all 100 bytes.
Overlays and texture packs were not applied. Installed files were read in place.

| Profile | Install root | FFXiMain.dll SHA-256 | ID 81 path | DAT SHA-256 | Bytes | `mgc_` offset / size | Records | Negative keys | Decode differences |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| horizonxi-2023 | `~/Library/Application Support/kuluu/installs/hxi/...` | `f4f90fbd080c05448aab3f866b127d7c1675b3cc15c8beaa57bfc584064b7e7c` | ROM/118/114.DAT | `101cc1aa3563cc48e91a8919408456a5e7ca0f5ad6f7133a0f6f3d0ae167679b` | 403280 | 165664 / 102416 | 1024 × 100 | 0 | 0 |
| retail-2026-09 | `.../installs/retail/...` | `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4` | ROM/118/114.DAT | `cea25d834e122d1d4caa38a044cb4f68a4085129b7732edd6df19a02817d5d16` | 403344 | 165728 / 102416 | 1024 × 100 | 0 | 0 |
| retail-2026-09 | `.../installs/ashenbubs/...` | same as above | ROM/118/114.DAT | same as above | 403344 | 165728 / 102416 | 1024 × 100 | 0 | 0 |
| retail-2026-10 (already in zdd.29.34) | `build/game-installs/30261006_0` | `042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872` | ROM/118/114.DAT | `cea25d83...5d16` | 403344 | 165728 / 102416 | 1024 × 100 | 0 | 0 |
| retail-2026-11 (already in zdd.29.34) | `build/game-installs/30261102_0` | `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` | ROM/118/114.DAT | `cea25d83...5d16` | 403344 | 165728 / 102416 | 1024 × 100 | 0 | 0 |
| retail-2019-base | unavailable | expected `3da0a1e0dc897294880c0a4bf9ea0e9c580786b2d05698290e588c761a802835` | - | - | - | - | - | unknown | unknown |
| phoenix-bundle | unavailable | expected `6f8844eb7f0380f30a3db2fc3c435e1145f5c450bdd0999133cc75c516ec3c3b` | - | - | - | - | - | unknown | unknown |

In every qualified asset, each section is unique, every decoded spell ID is 0 or its position, and both rotations give identical bytes.

Unavailable sources:

- retail-2019-base needs the unpatched `FFXIFullSetup_US` tree (`ffxi-install` `unpack_cab`). No such tree or installer cache is on the host.
- phoenix-bundle needs the developer's Phoenix PlayOnline tree. No file with the expected hash is on the host.
- Searched: the Spotlight index for `FFXiMain*`; registered install roots `hxi`, `retail`, `ashenbubs`, `default`; `build/game-installs`;
  `/Volumes/Kuluu` (depth 6); `/Volumes/Sidecar` `ffxi*` trees and depth 4; `~/Library/Caches`.
  A full `find` over `/Users/jon` and `/Volumes` was stopped after 10 minutes, so unindexed deep paths are not fully excluded.
  Other DLLs found: copies of the hashes above, and one synthetic debug install (`e03a4153...`, not a recognized profile).

Unknown-profile behaviour (from `ffxi-dat/src/spell_info.rs`, read only):

- `SpellTable::open_from_root` resolves file id 81 through VTABLE/FTABLE (overlay-aware `DatRoot`).
  Only when the id is unresolved does it use `ROM/118/114.DAT`. On all five qualified roots the resolved path equals that fallback.
- `SpellTable::open` uses the same fallback when the directory is not a `DatRoot`.
- An unreadable file, a missing section, unaligned data or an ID/position mismatch makes an empty table. The table is not profile-gated.
- With no DAT record, the caller (`kuluu-session` `state.rs` `spell_cast_ms`) falls back to the LSB-derived `ffxi_vocab::cast_time` table.
  The recast throttle always uses the LSB-derived table.
- The Kuluu decoder uses a signed `% 5`. A negative key that is not a multiple of 5 gives no rotation, unlike the canonical absolute key.
  No qualified asset contains such a record, so no supported input reaches that path.

No parser change. No implementation Bead is needed because no supported negative case exists.

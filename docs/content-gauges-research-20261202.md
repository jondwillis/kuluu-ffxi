# Odyssey, Sortie and Domain Invasion gauges (research, 2026-12-02)

Actor `survey-e1c4-zv`. Census gap 231, owner Bead `kuluu-next-f6s0.27.64`.
Static research only. No client was launched. No lease was taken.
Companion contracts, not repeated here:

- `docs/objective-utility-0x075-observations-20261201.json` (kuluu-next-ucg3.20): 0x075 wire layout and 16 injected reference cases.
- `docs/battlefield-time-limit-box-20261202.md` (kuluu-next-ucg3.4): the `cnttime` countdown box.
- `docs/survey-485f-r1-content-mechanisms-20261201.json`, mechanism `content-gauges`.

## Sources

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes.
  `generated/FFXiMain.retail.dll` sha256 `d809ebe3...7d48fb`; `generated/FFXiMain.unpacked.dll` sha256 `9ffe724c...143869`.
  Image base 0x10000000. Generated C in `generated/all/funcs_*.c` was read as a disassembly listing.
  No generated code is copied here. Kuluu must not transcribe it. Addresses apply to this pin only.
- Game: `build/game-installs/30261102_0`. DAT paths were resolved through VTABLE/FTABLE.
  Menu tables are XOR 0xFF. Zone dialog tables are XOR 0x80.
- Server lead only: vendored LSB `vendor/server` (Kuluu tree `35f25869`). LSB is not a correctness authority.
- Community knowledge is marked "community hint". It only guides staging.
- Method for the opcode map: every call of the two s2c registrars `0x100fc4f0` and `0x100fc500` was listed with its pushed opcode and handler.
  The result has 196 registrations and 169 distinct opcodes (scratch output, not committed).

## Findings

### F1. One gauge-shaped s2c contract: 0x075

- 0x075 registers handler `0x10098e90` at `0x10094695` (`funcs_010.c:87126`; handler `funcs_010.c:123012`).
- The full opcode map has no other handler for content gauges. Two unnamed LSB opcodes were checked:
  - 0x10F, handler `0x100a2130` (`funcs_011.c:19781`): passes byte 4 to a one-shot pending callback. Not a gauge.
  - 0x11B, handler `0x100e6040` (`funcs_015.c:386`): passes byte 4 to a stored callback. It is the option-command reply (`docs/option-command-observations.json`). Not a gauge.
- 0x118 (handler `0x10099660`, `funcs_010.c:126733`) carries balances only. It feeds Status > Currencies 2, not a HUD gauge.
- The DLL holds 827 `menu    <name>` layout strings. None names Odyssey, Sortie, Domain Invasion, Sheol or segments.

### F2. How the client draws 0x075 state

- The receipt path stores the objective state block at `0x104819b0` (layout in the companion contract).
  Getters are at `0x10087690`-`0x10087890` (`funcs_009.c:39941`-`40882`).
- Countdown: layout `cnttime` (string `0x1037063c`). Owned by kuluu-next-ucg3.4 and ucg3.18.
- Rows and scoreboard: no layout. A HUD overlay object draws them with primitives.
  - Object: 0x3c bytes, global `0x1066803c`, created at `0x10220340` (`funcs_037.c:125011`).
  - Per-frame entry `0x102203a0` (`funcs_037.c:125147`). It skips the draw when a menu-manager check at `0x1015f2b0` returns 1. The meaning of that check is not resolved.
  - Main draw `0x102219c0` (`funcs_038.c:204`) calls the rows/scoreboard drawer `0x10221420` (`funcs_037.c:133162`).
  - That drawer reads the Mode getter `0x10087690`, the Flags getter `0x100876b0` and the union getter `0x10087760`.
  - Its strings: `"%2d -"` (`0x1038701c`), `"%2d"` (`0x10370a34`), `"Marchland"` (`0x10387010`), `"Stronghold"`, `"Balamor's Adumbration"`.
- Fence readers: geometry getters `0x10087770`-`0x100877f0` are called at `0x100c9c55`-`0x100c9c89`. Colour getter `0x10087830` is called at `0x100d43e0`. GateId getter `0x10087890` is called at `0x100cd304`.
- No reader branches on zone, content or title id. One renderer serves every content that sends 0x075.

### F3. The scoreboard is Vagary vocabulary, not Odyssey or Sortie

- Outer Ra'Kaznar [U1]-[U3] dialog shares entries that name the scoreboard labels:
  - zone 275 fid 85610 `ROM9/5/120.DAT`; zone 133 fid 6553 `ROM9/8/70.DAT`; zone 189 fid 6609 `ROM/24/126.DAT`.
  - #7404 "Primary objective: Vanquish Balamor's Adumbration."; #7444 "Primary objective: Destroy the Stronghold."
  - #7453 "...should the foes advance upon and destroy your marchland."; #7353 "Your objective is N% complete."; #7509 "You may stay in Vagary for N minutes."
- So Mode 0x1000 most likely serves Vagary. This is inference from shared names. It is not a capture.

### F4. Domain Invasion

- Escha - Ru'Aun (zone 289, fid 85624, `ROM/337/63.DAT`) holds the DI text. It has no gauge text.
  - #7606 elvorseal menu; #7607 elvorseal receive/fade; #7778-7781 Domain Point reward lines; #7782-7785 daily cap; #7786-7788 critical mass; #7789 "Domain Points Acquired: N. Domain Points Held: N."
  - #7821-7823 battle time limit and "Time remaining" lines (chat, not HUD).
- `ROM/180/102.DAT` (status names) holds "Elvorseal" and "Moogle Amplifier". The status ids were not resolved.
- Only gauge-like HUD in DI: the 0x075 fence. LSB upstream `!naga` sends a blue fence with GateId 13 (census triage; vendored tree has no sender).

### F5. Odyssey and Sortie

- Walk of Echoes [P1]/[P2] dialog (zone 298 `ROM/361/89.DAT`, zone 279 `ROM9/5/124.DAT`) has no Odyssey, segment or Gaol text.
  Its zone-only tail is #7228 knock-out exit, #7229 exit, #7230 "Your stay has been extended by N minutes", #7231 no fishing.
- Outer Ra'Kaznar [U1]-[U3] dialog has no Sortie or Gallimaufry text.
- Which zone ids host Sheol and Sortie in this build is not known. Community hint: Odyssey uses Walk of Echoes [P1]/[P2]; Sortie uses an Outer Ra'Kaznar variant. Neither is confirmed by text.
- A raw/XOR-0xFF scan of all DATs under 3 MB found the content names only in menu text (`ROM/165/75.DAT`, `ROM/165/77.DAT`), auto-translate (`ROM/168/25.DAT`), status names (`ROM/180/102.DAT`) and quest text. XOR-0x80 dialog was searched only for the zones above.
- Currencies: `ROM/165/77.DAT` labels 513, 514, 518, 519; `ROM/165/75.DAT` help 1041, 1042, 1086, 1087.
  0x118 packet offsets (with header): Domain Points 132, earned today 136, Moogle Segments 140, Gallimaufry 144 (LSB `0x118_currencies_2.h:126-129` agrees).

### F6. Conclusion

- Kuluu needs no Odyssey-, Sortie- or DI-specific gauge widget for this pin. The gauges are the shared 0x075 sections plus 0x118 balances.
- Content-specific data is only the server's choice of Mode, rows, titles and timers. A live capture of each content is still required to confirm that choice.

## Kuluu today

| Piece | State | Evidence |
|---|---|---|
| 0x075 decode | absent | No 0x075 constant in `ffxi-proto/src/map.rs`; `kuluu-session` drops it (rg, Kuluu `35f25869`) |
| `cnttime` countdown | absent | Scorecard rows "Server countdown box" (ucg3.18) and "Battlefield: time-limit box" (ucg3.4) are `missing` |
| Rows, scoreboard, help, fence, clear | absent | Six `status` rows owned by ucg3.20 are `different`/`needs-fix` |
| 0x118 balances | present | `kuluu-render/src/hud/currencies.rs:510-513` (payload offsets 128/132/136/140); row "Status > Currencies 2 page and row help" is `matched` |
| DI notices (0x02A) | owned elsewhere | kuluu-next-f6s0.27.16 fixtures `di-*` |

## Trial recipe

Staging facts:

- LSB (vendored) has no Odyssey, Sortie or Domain Invasion provider. Upstream has `!naga` for the DI fence only (census triage).
- The synthetic provider can inject every needed packet on the lock server. The fixtures already exist in `scripts/synthetic-provider/registry.json`.
  Label all results "synthetic provider (not LSB-produced behaviour)".
- The run belongs to lock bundle kuluu-next-jo28. Do not take a separate lock.

Ordered inputs (one leased pair, reference baseline profile, Kuluu Minimum 30 FPS):

1. `python3 scripts/synthetic_provider.py lock acquire --note kuluu-next-jo28`. Log both clients in at Southern San d'Oria (230) near 159,-2,158.7. Close all menus.
2. Capture a baseline frame on both clients.
3. Inject `objective-countdown-hms` on both (self `/tell` forces delivery). Capture after 3 s and after 10 s. Compare format only (h:mm:ss); digits depend on the clock.
4. Inject `objective-phase-help-rows`. Capture: Help strip "Phase 1 | ...", one row "Phase Gauge" at 60 %.
5. Inject `objective-scoreboard`. Capture: score line and the Marchland/Stronghold bars.
6. Inject `objective-clear-empty`, then `objective-help-close`. Capture after each.
7. `!zone 289`, `!pos 0 -43.775 -238 289`. Inject `di-fence-blue-naga`. Capture facing the fence centre. Inject `di-fence-clear`. Capture.
8. Logged out: lock SQL sets `char_points` `domain_points` 1234, `domain_points_daily` 56, `mog_segments` 6789, `gallimaufry` 4321. Log in. Open Status > Currencies 2. Capture the four rows.
9. `python3 scripts/synthetic_provider.py lock release`.

Captures per step: one frame per client, the reference chat log, and the Kuluu `client.log` receipt line for 0x075.
Record host, game hash, reference commit, settings manifest and fixture ids with the frames.

## Proposed rows

These are proposals. They are not scorecard edits. Family is `content` per census entry.
Status `missing` means Kuluu does not decode the packet yet.

| # | Scenario (proposal) | Status | Reason class | Mechanism | Owner |
|---|---|---|---|---|---|
| R1 | Content objective countdown: 0x075 Mode nonzero with Flags 0x01, h:mm:ss branch above one hour | missing | needs-fix | M1 | ucg3.18 / ucg3.4 |
| R2 | Content objective rows: 0x075 Mode 0xFFFF phase title, help strip and one named row | missing | needs-fix | M2 | ucg3.20 |
| R3 | Vagary scoreboard: 0x075 Mode 0x1000 Marchland/Stronghold bars, SOverride label swap | missing | needs-fix | M2 | ucg3.20 |
| R4 | Domain Invasion area fence: blue 0x075 fence GateId 13 around Naga Raja, then removal | missing | needs-fix | M3 | ucg3.20 |
| R5 | Domain Points, Moogle Segments and Gallimaufry non-zero balances on Status > Currencies 2 | different (unverified with non-zero values) | undecided | M4 | f6s0.27.64 |

Notes on the rows:

- R1-R4 are content aliases of existing `status`/`hud` rows. Prefer linking the census gap to those rows (disposition `proposed-alias`). Add the content rows only if the scorecard wants one row per content.
- R5 is `undecided` because the existing matched row may have used zero balances. The paired check in step 8 decides it.
- Odyssey- and Sortie-specific rows are not proposed. No pinned evidence shows a content-specific gauge. Add rows after a live capture of real content.

Mechanisms (each one is implementable alone):

- M1: 0x075 decoder plus the countdown section (`cnttime`). Inputs: Mode, Flags 0x01, Timestamp, Duration, DurationWarn; Kuluu `ServerVanaClock`.
- M2: 0x075 progress section: six named bars or the scoreboard, drawn as a HUD overlay without a layout. Depends on the M1 decoder only.
- M3: 0x075 fence section: world-space pillars from fence geometry and colour. Depends on the M1 decoder only.
- M4: 0x118 balance rows. Already implemented. It needs only the staged paired check.
- The help strip uses the shared top Help strip owner (ucg3.20). It is part of M2's Bead, not a new mechanism.

## Open questions

1. Does retail send 0x075 during Odyssey Sheol, Odyssey Gaol or Sortie? Which Mode, rows and titles? Only a live retail-like capture answers this. No provider exists.
2. Which zone ids host Sheol and Sortie in game 30261102_0? The dialog tables checked hold no matching text.
3. Does the Vagary scoreboard (Mode 0x1000) have any non-Vagary user? Static names say Vagary only.
4. The same HUD overlay draws `" %d -%d "`, `"Base"` and `"x %02d"` from state at `0x10664960`. A subsystem that re-registers s2c 0x0F6 at `0x101f90ca` writes that state. It may be Ballista or Brenner (kuluu-next-ak76). It is out of scope here and unconfirmed.
5. Status ids of "Elvorseal" and "Moogle Amplifier" in `ROM/180/102.DAT` were not resolved. kuluu-next-f6s0.27.16 and f6s0.27.10 own them.

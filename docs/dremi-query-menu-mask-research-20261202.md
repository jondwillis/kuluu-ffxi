# Dremi query menu hide mask (static research)

Survey actor `survey-e1c4-zz52`, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.17.4`.
Static research only: no client launch, no lease and no live trial.
It explains the `dremi-eligible-menu` and `dremi-key-item-purchase` rows in `docs/9mxi-lock-bundle-paired-observations-3-20261202.json`.

## Sources

| Id | Source | Identity |
| --- | --- | --- |
| S1 | Reference recomp `reference/xi-on-anything` | pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| S2 | Escha Ru'Aun (289) event DAT | `ROM/337/61.DAT`, SHA-256 `a6f12488b56348ba4c2ba53b54cd253c2492227943e44921e9b59e20c31d907c`, block 19, actor 17961711 (`0x011212ef`), 10458 code bytes, 439 immediates |
| S3 | Escha Ru'Aun (289) dialog DAT | `ROM/337/63.DAT`, SHA-256 `bc0214847ab7eb9f1e0250e76f20ba3b1ccad3fce0ee2570261c62d75462fc62` |
| S4 | Escha Zi'Tah (288) event DAT, Affi | `ROM/332/104.DAT`, SHA-256 `4c4cf29fac099c68926c16157b31390a82230e0a669b2892be02404328f22e3b`, block 8, actor 17957449 (`0x01120249`) |
| S5 | Reisenjima (291) event DAT, Shiftrix | `ROM/342/79.DAT`, SHA-256 `2df03a03b23a78afd459d98911f22da36ffc1f17f8c54f2ec29724fd52009535`, block 52 |
| S6 | Paired trial | `docs/9mxi-lock-bundle-paired-observations-3-20261202.json`, frames `artifacts/survey-e1c4-zz45/ref/d1a..d7g`, `kuluu/k1a..k7a` (gitignored) |
| S7 | Fixture | `scripts/synthetic-provider/fixtures/dremi-talk-9700-9704/Dremi.lua` |

Host Mac mini, repository HEAD `232ca3a4` at research start.
DAT root `build/game-installs/30261102_0`.
Method: a throwaway `ffxi-event` probe ran the real event bytecode in the Kuluu VM with a fixture emulator that mirrors S7.
The probe was deleted and is not in Git.
Reference storage questions were answered by reading recomp functions by address only. No recomp C is copied here.

Operand notation: `L<n>` is a per-actor local, `Z<n>` is Work_Zone `0x1000+n`, `X<n>` is the parameter extension `0x1700+n` (message params 8..39).
`X27` is work offset `0x171B`, message param 35.

## Rule

Main menu: `0x024b` tests `L13` bit 1.
If set, it calls the mask builder at `0x06bb`. Else it sets `L0 = 1022` (all rows except row 0 hidden).
Then `0x026e QUERY #7606 default L1 mask L0`.

Main menu rows (dialog 7606): 0 Nothing in particular; 1-2 Domain Invasion rows; 3 Check area blessings.; 4 Receive key items; 5 View grisly trinket notes; 6 Receive vorseals; 7 Return vorseals; 8 Check vorseal effects; 9 Receive temporary items; 10 Hear various explanations.

Mask builder `0x06bb`:

1. Send option 9. Build the Domain Invasion bits for rows 1-2 from `X25 = ((p0 bits 0-2) + 4) mod 5`.
2. `0x0737`: if `X27 == 0`, add nothing.
3. `0x0742`: if `X27 == 1`, set `L0` bits 1, 2 and 3.
4. `0x0762`: if `X27 == 2`, set `L0` bits 1 and 2.

So `X27` is a gate: 1 hides rows 1-3 (including Check area blessings.), 2 hides rows 1-2, 0 hides neither.

Writers of `X27` in Dremi's events:

| Event | Offset | Write |
| --- | --- | --- |
| 9700 | `0x00e7` | `BITTEST L13 bit 2`; if set, go to `0x00f4` with no write |
| 9700 | `0x00f1` | `SET_ONE X27` (only when `L13` bit 2 is clear) |
| 9701 | `0x0193` | `SET_ZERO X27` (always) |
| 9701 | `0x01a8`, `0x01b0`, `0x01dc`, `0x01e2` | `X27` = 2, 1, 0, 1 by flag bits 1-3 |
| 9701 | `0x023d`, `0x0247` | offer path writes |

Event 9700 therefore leaves `X27` unchanged when flag bit 2 is set.
The menu then reads whatever value an earlier event left.

Explanations menu: `0x1a6a` sets `L3` bit 10 when `X27 > 0`, then `0x1a7e QUERY #7609`.
A stale `X27 = 1` also hides explanation row 10 (the Domain Invasion "unusual monster" topic).

## Reference storage for `X27`

The recomp work-offset decoder `f_100af4c0` maps:

- `0x1000-0x105F` to `0x104899a8` (Work_Zone);
- `0x1100-0x113F` to `0x10489bb0`;
- `0x1700-0x171F` to `0x10489b30`, a process-global table.

Writers of `0x10489b30` found: the work-offset setter `0x100af3fe`, the string write `0x100af90b`, and the s2c `0x031` mode-2 handler `0x1009f836..0x1009f86b` (entries 0-8 only).
The format job copy at `0x100c2f33` only reads it.
No clear of `0x10489b30` was found.
`0x1009f3f0` clears only the 8 event params at `0x104899b0`. `0x1009f410` clears `0x10489bb0` (64 dwords).

Conclusion: in the reference, `X27` keeps its value across events, NPCs and zones for the process lifetime.
Only bytecode writes it (and s2c `0x031` mode 2 for entries 0-8).

## Trial reconstruction

The fixture sends `p2 = vsKi | ZONE<<16 | flags<<24`. Option 9 replies `bless = 0x7FF<<10`, so the Domain Invasion phase is 0.

1. The reference session ran scenarios 1 and 2 first, in one process (frames d1a-d2b, 09:25-09:28).
   Both started event 9700 with flags 0, so `0x00f1` set `X27 = 1`.
2. Scenario 3 started 9700 with flags 6 (bits 1 and 2), frame d3c.
   `L13` bit 2 was set, so 9700 skipped the write and `X27` stayed 1.
3. The mask builder set bits 1-3. The reference showed 8 rows: ids `[0,4,5,6,7,8,9,10]`.
4. Kuluu started 9700 with flags 6 (frame k3g). `X27` was 0, so row 3 stayed visible: 9 rows, ids `[0,3,4,...,10]`.

Probe results with the real Dremi bytecode in the Kuluu VM:

| Event | Flags | `X27` at menu | Visible ids |
| --- | --- | --- | --- |
| 9700 | 6 | 0 | `[0,3,4,5,6,7,8,9,10]` (Kuluu trial) |
| 9700 | 2 | 1 | `[0,4,5,6,7,8,9,10]` (equals the reference trial) |
| 9701 | 6 | set by 9701 | `[0,3,4,...,10]` |

## Kuluu divergence

`EventVm::start_at` (`ffxi-event/src/vm.rs:998-1017`) builds a new `[0; WORK_STORE_LEN]` store for every event.
That zeroes Work_Zone, the parameter extension (`PARAM_EXT_BASE = 0x1700`, `PARAM_EXT_STORE`, `vm.rs:590-606`) and the written flags.
`kuluu-session/src/event_dialog.rs:454` starts a fresh `DialogRunner::start_configured` for each event.
So Kuluu never carries `X27` from one event to the next.

The menu path itself matches the reference:

- `OP_QUERY` takes the hide mask from operand 5 (`vm.rs:2399-2410`).
- `op_if` (`vm.rs:3618-3636`) and `op_bitwork` (`vm.rs:3566-3581`) match the reference semantics.

Fix direction for the implementer: keep the `0x1700-0x171F` extension table in session-lifetime state outside a single `EventVm`.
Seed each new VM from it and write it back when the event ends.
Event start must still clear the 8 event params.
Work_Zone outside the params needs its own evidence first (see open questions).

Predicted reference behaviour that Kuluu does not show today:

- In a fresh reference process, scenario 3 shows Check area blessings. (`X27 = 0`).
- After any 9700 run with flag bit 2 clear, later 9700 runs hide rows 1-3 and explanation row 10.

## Reaper stays listed after purchase

This is a fixture defect, not a client defect.

- Key item menu: `0x0792 QUERY #7584 default L4 mask L3`.
- Mask subroutine `0x0df6..0x0eb0`: `L3 = 0xFFFFFFFF`, clear bit 0, then `0x0ea7 SETBITWORK(#1, #11, L3, L10)`.
  So `L10` bit k hides row k+1.
- Reaper purchase is option 4 sub 1 (`0x089f`). Reply `p2` bits 0-15 go into `L10` (`0x08ba`).
- Reaper is row 2 (sub 1), so the reply must set `L10` bit 1.
- `Dremi.lua` op 4 uses `local bit = 2 ^ (sub + 1)`, which sets bit 2.
  That hides row 3 (map of Escha - Zi'Tah, key item 2307) and leaves Reaper listed.
- Probe after purchase with the fixture rule: ids `[0,1,2,4,...,11]`. Reaper (id 2) stays, row 3 goes.
- The correct fixture rule is `2 ^ sub`. The Affi and Shiftrix fixtures likely share it; check them.

Kuluu `SETBITWORK` matches the reference semantics, so the reference and Kuluu agree on this mapping.

## Other menus with the same defect

- Affi (S4) and Shiftrix (S5) event 9700 have the same `X27` pattern.
  Affi uses the same offsets. Shiftrix offsets are 4 lower (`0x00ed`, `0x018f`, `0x072f`, ...).
- Each affects its main menu (Check area blessings. row) and its explanations menu (row 10).
- In general, any event that reads an `X` slot before it writes one depends on cross-event persistence.

## Side finding: menu rows split on control-code operands

`StringDat::menu` (`ffxi-dat/src/dmsg.rs:586-597`) splits on `CC_NEWLINE` (`0x07`) without skipping control-code operands.
When a control code such as `0x0A` (numeric param) has operand byte `0x07`, the row splits in two.
Later row indexes then shift against the hide mask.

- Vorseal menu 7587 row 7 splits into "Mag. Atk.+: {Num}" and "/{Num:23}.". The "Next page" row goes missing.
- The vorseal quantity menu shows "{Num}", "seal" and "[/s]" as separate rows.
- A scan found 1830 of 31318 menus, in nearly all zones, with operand byte `0x07` (codes `0x0a`, `0x0c`, `0x19`, `0x1a`, `0x1c`, `0x1e`).
  Examples: "Feed which fewell?" (entry 86), "Review which trial?" (6356), "Select one".

No Bead covers this. Recommend a separate bug Bead in the dialog text owner.

## Acceptance tests for the implementer

Inputs use the S7 fixture shape. Ids are original row indexes of dialog 7606.

| Test | Inputs | Expected |
| --- | --- | --- |
| a | One session: run 9700 with `p2 = 0x02010000` (flags 2), finish; then run 9700 with `p2 = 0x06010000` (flags 6) | Second main menu ids `[0,4,5,6,7,8,9,10]` |
| b | Fresh session: run 9700 with flags 6 | Ids `[0,3,4,5,6,7,8,9,10]` |
| c | Any history, then 9701 with flags 6 | Row 3 visible (9701 always writes `X27`) |
| d | After test a, open Hear various explanations (7609) | Row 10 hidden; with `X27 = 0` it is visible |
| e | Event start | The 8 event params read as the new event's values; no stale param leaks |
| f | Live paired re-trial | Fresh process scenario 3 on both clients (row 3 visible); then scenario 1 followed by 3 (row 3 hidden on both) |

## Open questions

1. Does the reference clear other Work_Zone slots (outside params `Z2..Z9`) at event start? Only the params are known to be cleared.
2. Is the stale `X27` a script defect? Candidate decision: match it (fidelity), or classify it `intentional` with intent `reference-defect`. This needs a human preference.
3. A dynamic clear that a static search missed is still possible. Test f confirms it live.
4. Fixture fix: `2 ^ sub` in Dremi, and likely Affi and Shiftrix, before the key item purchase row is re-trialled.
5. `docs/escha-vorseal-research-20261202.md` gives Affi as `0x01120a49`; the actor is `0x01120249` (17957449).

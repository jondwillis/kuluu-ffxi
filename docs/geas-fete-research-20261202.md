# Geas Fete static research (census gap 440)

Survey actor `survey-e1c4-zz11`, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.18`.
Static research only: no client launch and no live trial.

## Sources

| Id | Source | Identity |
| --- | --- | --- |
| S1 | Reference recomp `reference/xi-on-anything` | pin `4cb22de`, game `30261102_0`, DLL SHA-256 `d809ebe3…7d48fb` (Bead comment) |
| S2 | Escha Zi'Tah (288) event DAT, file 85023 | `ROM/332/104.DAT` |
| S3 | Escha Zi'Tah dialog DAT, file 85623 | `ROM/332/106.DAT` |
| S4 | Escha Zi'Tah actor list, file 86523 | `ROM/332/109.DAT` |
| S5 | Escha Ru'Aun (289) event / dialog / actors | `ROM/337/61.DAT`, `ROM/337/63.DAT`, `ROM/337/66.DAT` |
| S6 | Reisenjima (291) event / dialog / actors | `ROM/342/79.DAT`, `ROM/342/85.DAT`, `ROM/342/94.DAT` |
| S7 | Official forum threads named in the Bead (not re-fetched this session) | `forum.square-enix.com/ffxi/threads/46976`, `.../47481` |
| H1 | LSB upstream `76de4fbc` (staging hint only) | No Grimslight, Affi or Geas Fete handler (Bead notes) |

DAT root: `build/game-installs/30261102_0`. File ids follow 84735+z (event), 85335+z (dialog), 86235+z (actors).

| DAT | SHA-256 |
| --- | --- |
| `ROM/332/104.DAT` | `4c4cf29fac099c68926c16157b31390a82230e0a669b2892be02404328f22e3b` |
| `ROM/332/106.DAT` | `91a7877a092f60f753eefebbbcc8c3d556f892bb8e681318bae268e9c3281a60` |
| `ROM/332/109.DAT` | `08a26ed5f3ebaaac7392f4ae716ae92886fc3aec679733d61e51dcadd98d18a6` |
| `ROM/337/61.DAT` | `a6f12488b56348ba4c2ba53b54cd253c2492227943e44921e9b59e20c31d907c` |
| `ROM/337/63.DAT` | `bc0214847ab7eb9f1e0250e76f20ba3b1ccad3fce0ee2570261c62d75462fc62` |
| `ROM/337/66.DAT` | `cc5a9b9ee8f1ccceddc26e534e690f11f57691c731743a8e57ca8a522041fd25` |
| `ROM/342/79.DAT` | `2df03a03b23a78afd459d98911f22da36ffc1f17f8c54f2ec29724fd52009535` |
| `ROM/342/85.DAT` | `197b5b70c88151b58f3318a829058c9ad9f2d5629764e9106ab529a4b40174de` |
| `ROM/342/94.DAT` | `1f14bc3fa0e1bc6748c9da53099636fd09a0c58ed1b3e4d588be8ba7e487dc5f` |

Message ids below are Zi'Tah ids unless stated. Ru'Aun and Reisenjima use shifted ids (see Surface).

## Surface

### Actors (S4, S5, S6)

| Zone | Actor | Ids | Events |
| --- | --- | --- | --- |
| 288 | `???` ×12 (Geas Fete pop points) | 17957437-17957448 | 9200-9211, one per actor |
| 288 | Affi | 17957449 | 9700-9704 |
| 288 | Register of Deeds | 17957450 | 9708 |
| 288 | Grimslight ×9 | 17957420-17957428 | 900, on 17957420 only |
| 288 | Eschan Portal #1-8 | 17957451-17957458 | player block 9100/9101/9250-9252 |
| 288 | Geas Fete NMs, three copies each | 17957298-17957396 | none; mobs |
| 289 | `???` ×12 | 17961699-17961710 | 9200-9211 |
| 289 | Dremi / Register of Deeds | 17961711 / 17961712 | 9700-9704 / 9708 |
| 289 | Grimslight ×9 | 17961660-17961668 | none (block for 17961660 has ids 65535) |
| 291 | `???` ×12 | 17969965-17969976 | 9200-9211 |
| 291 | Shiftrix / Register of Deeds | 17969977 / 17969978 | 9700-9704 / 9708 |
| 291 | Ethereal Ingress #1-10 | 17969979-17969988 | — |

Zi'Tah NM names (S4 entries 434-532): Wepwawet, Lustful Lydia, Aglaophotis, Tangata Manu, Vidala, Gestalt, Angrboda, Cunnast, Revetaur, Ferrodon, Gulltop, Vyala, Blazewing, Bucca, Puca, Alpluachra, Pazuzu, Wrathare, Ionos, Sensual Sandy, Nosoi, Brittlis, Kamohoalii, Umdhlebi, Fleetstalker, Shockmaw, Urmahlullu.

**Correction to the census row.** Grimslight is a procurement point, not Geas Fete admission.
Event 900 references 7333 "You may be able to procure something from here if you have [KI]." and 7335-7339 (break, success, nothing, inventory full) (S2, S3).
Affi 7533 says reapers "procure all manner of stuff from the grimslights" (S3).
The admission point is the `???` actor with events 9200-9211.

### Dialog ids per zone (S3, S5, S6)

| Role | 288 | 289 | 291 |
| --- | --- | --- | --- |
| Proffer menu "Proffer which item?" | 7687 | 7806 | 7833 |
| "Commence battle? Yes/No" | 7688 | 7807 | 7834 |
| Difficulty unknown | 7686 | 7805 | 7832 |
| Not party leader … in cutscene (8 refusals) | 7689-7696 | 7808-7815 | 7835-7842 |
| All KO, leaving in {p0} minutes | 7697 | 7816 | 7843 |
| Leader is commencing | 7698 | 7817 | 7844 |
| Strayed / removed / returned | 7699-7701 | 7818-7820 | 7845-7847 |
| Time limit {p0} minutes | 7702 | 7821 | 7848 |
| Time remaining minutes / seconds (colour 146) | 7703/7704 | 7822/7823 | 7849/7850 |
| Time up / monster fades | 7705/7706 | 7824/7825 | 7851/7852 |
| Temporary item received | 7707 | 7826 | 7853 |
| Need [KI] and a grisly trinket | 7708 | 7827 | 7854 |
| [KI] {and the grisly trinket} disappear(s) | 7709 | 7828 | 7855 |
| Vorseal wanes | 7710 | 7829 | 7856 |
| "A monster appears!" | 7711 | 7830 | 7857 |
| Silt received / with total | 7712/7713 | 7831/7832 | 7858/7859 |
| Beads received / with total | 7714/7715 | 7833/7834 | 7860/7861 |
| Vorseal glows | 7716 | 7835 | 7862 |
| Foe not present | 7717 | 7836 | 7863 |
| A member lacks [KI] | 7718 | 7837 | 7864 |

The 289 and 291 ids overlap the Register of Deeds range of the other zones. Always resolve ids per zone.
Refusal and timer lines carry colour code `0x1F 123`. Time-remaining lines carry `0x1F 146`.
No event in any zone references 7686 or 7689-7718. The server sends them as zone messages (inference).

### Affi / Dremi / Shiftrix (S2, S3)

- 7536 main menu: Nothing for now, Obtain key items, View grisly trinket notes, Obtain a vorseal, Return a vorseal, Check vorseal blessings, Obtain temporary items, Hear various explanations.
- 7538 KI menu "Choose which item? (silt: {p0})": 16 KI rows with `{p17..p32}` silt prices, with page rows.
- 7482 "[KI] will run you {p1} silt." 7537/7539 "Pay silt? (current silt: {p0})" Yes (pay {p1}) / Maybe not.
- 7483 refusal when silt is short. 6398 "Obtained key item".
- 7540 trinket notes, 7546-7548 vorseal, 7558 temporary items, 7559-7564 explanations, 7560 alternate menu with elvorseal and teleport rows.

### Register of Deeds (S3)

- 7682 menu, 7683/7684 NM defeat list with a ★ choice per NM via `0x0C n`, 7685 victory tallies.
- Ru'Aun 7801-7804 and Reisenjima 7828-7831 are the same shape with their own NM lists.

## Contracts

### Packets (S1)

| Packet | Role | Handler address |
| --- | --- | --- |
| s2c `0x032`/`0x033`/`0x034` | Event start; p0 = proffer bitmask, p7 = stored into `L46` | `0x100a0200`, `0x100a03c0`, `0x100a02d0` |
| c2s `0x05B` | Each `SENDTAG`; option = `Z1` | — |
| s2c `0x05C` | 8 u32 into p0-p7 after each `SENDTAG` | `0x100a00f0` |
| s2c `0x02A` | Zone message with params (7697, 7702-7704, 7709, 7712-7715) | `0x100a12a0` |
| s2c `0x036` | Zone message without params (7698-7701, 7705, 7706, 7711) | `0x100a0ef0` |
| s2c `0x055` | Key-item table; KI loss after 7709 and gain after Affi 6398 | `0x10098710` |
| s2c `0x113` / `0x118` | Currencies 1 / 2. Silt and beads are Currencies 2 rows | `0x10099640` / `0x10099660` |
| s2c `0x075` | Not referenced by this content. No timer opcode in event 9200 | `0x10098e90` |

Handlers are registered through `0x100fc4f0` near `0x10094559`-`0x10094642`.
Which of `0x02A` or `0x036` carries each message is an inference from param use.

### Event 9200 (`???`) contract (S2 block 10; same shape in S5 block 21 and S6 block 54)

- Start: `L12 ← p0` (proffer bitmask), `L46 ← p7`.
- KI table, level table and table length are reference-table data. Lengths: 288 = 25, 289 = 32, 291 = 28.
  - 288 KIs 2895-2919. Levels: 119 ×12, 135 ×4, 125 ×6, 135 ×3.
  - Tables for KIs 2927-2957 plus 2986 (levels 119-150) and 2991-3018 (levels 129-150) are in every copy. Ru'Aun and Reisenjima select them (inference from the length immediate).
- Menu: `QUERY 7687` with default `L2` and hide mask `L0`. Row 0 = None; rows 1-16 = KI names from params; row 17 = Previous; row 18 = Next.
  - Empty rows are hidden. Previous shows only when page > 0. Next shows only when more KIs remain.
  - Rows use the name tag `<01><05>3<82><8n>`, a key-item name from param n.
- Selection 0 or cancel: end. 17/18: change page and redraw.
- Selection of a KI:
  1. `Z2 ← level[i]`, `Z1 ← 2 | (level << 16)`, `SENDTAG`. The reply is not read.
  2. `QUERY 7688` with default row 1 (No).
  3. On Yes: disarm cancel (`0x42`), `Z1 ← 1 | (KI << 16)`, `SENDTAG`.
  4. Reply `p0 == 0xFFFFFFFF`: arm cancel (`0x2E`) and return to the menu.
  5. Otherwise `Z1 ← p0` and `EXECEND`. The end value is the server's own token.
- The event has no `0xB4` timer subcase, so no "eventtim" countdown window opens.

### Affi KI purchase contract (S2 block 8)

- Menu build: `Z1 ← 3` (bits 0-7) and `SENDTAG`. Reply p0 → `L15`, a purchase counter (inference).
- Price for KI 2894 is 1000 silt. When `L15 > 2`, the event raises it with opcodes `0x10` and `0x15` and `+1000`.
- Fixed prices from the reference table: KI 2839 = 50, 2307/2308/2309 = 50, 2920 = 2000, 2921 = 10000, 2922 = 50000, 3031 = 10000, 3032 = 500, 2986 = 0.
- Purchase: local check `L9 < price` → 7483 and no packet. Else disarm cancel, set `Z1` bits 0-7 = 4 and bits 8-15 = row value, then `SENDTAG`.
  - The traced row (KI 2894) uses row value 0. Other rows are not traced.
- Reply p1 → new silt total `L9`; p2 bits 0-15 → `L10`. Then message 6398 with `Z2 = KI`.
- `L9` (current silt) comes from start p1 (`L9 ← Z3` at entry).

### Text tags (S3)

| Tag | Meaning | Kuluu decoder |
| --- | --- | --- |
| `<01><05>3<82><8n>` | Key-item name from param n | `INLINE_KIND_KEY_ITEM` in `ffxi-dat/src/dmsg.rs` |
| `<01><05>6<82><8n>` | Key-item name with article | `INLINE_KIND_KEY_ITEM_ARTICLED` |
| `<01><05>#` / `$` | Item name / with article | `INLINE_KIND_ITEM` / `_SINGULAR_ARTICLED` |
| `0x0C n […/…]` | Choice by param n (plural, ★ mark, "and the grisly trinket") | existing choice code |

## Flow (inferred retail order)

1. Player talks to a `???`. Server starts 9200-9211 with the proffer bitmask in p0, or sends 7708 if nothing qualifies (inference).
2. Player picks a KI. Client sends option 2 with the level; server may send 7686 as a zone message (inference).
3. Player confirms. Client sends option 1 with the KI id.
4. Server refuses with p0 = -1 and a refusal line (7689-7696, 7718), or accepts with an end token.
5. After the event: 7709 KI consumption, `0x055` KI table update, 7702 time limit, 7711 "A monster appears!", NM spawn by `0x00E`.
6. During battle: 7703/7704 warnings, 7699-7701 boundary lines, 7697 wipe countdown, 7705/7706 time-up.
7. On defeat: 7712-7715 silt and bead lines, `0x118` totals update, temporary items via 7707.

Steps 4-7 are not observable in the deployed server (H1). They need a synthetic provider.

## Kuluu today

| Part | State | Location |
| --- | --- | --- |
| Generic event VM, `QUERY` hide mask, `SENDTAG`, indexed tables | present | `ffxi-event/src/vm.rs` |
| Event dialog presentation and Esc/cancel arm | present | `kuluu-session/src/event_dialog.rs`, `kuluu-render/src/hud/dialog.rs` |
| KI-name and articled KI-name tags | present | `ffxi-dat/src/dmsg.rs`, `event_dialog.rs` `substitute_entity_names` |
| Zone messages `0x02A`/`0x036` | present | `ffxi-proto/src/map.rs`, `kuluu-session` |
| KI table `0x055` | present | `ffxi-proto/src/decode/key_items.rs` |
| Currencies 2 rows Escha Silt (i32 @72) and Escha Beads (u16 @70) | present | `kuluu-render/src/hud/currencies.rs:473-474` |
| `0x075` decoder | absent | no use in this content |
| Escha-specific code, event ids 9200/9700/9708 | absent | none needed beyond fixtures |

No Kuluu code names Escha, silt, Geas or Grimslight. Geas Fete needs no dedicated client UI (S1, S2: no special opcode or menu).

## Mechanisms

| Id | Mechanism | Owner | Contracts | Ordering | Cleanup | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| M1 | `???` proffer menu with paging and hidden rows | `BaselineEventDialogPlugin` + event VM (reuse) | start p0 bitmask; `QUERY` hide mask; rows 17/18; KI-name tag | event start → dialog render | menu closes on end or cancel | Kuluu shows the same visible rows and page rows as the reference for one bitmask |
| M2 | Two-stage `SENDTAG` admission (`2\|level<<16`, then `1\|KI<<16`; -1 loops) | event VM / event transport (reuse) | c2s `0x05B` options; s2c `0x05C` p0 | after Yes; before `EXECEND` | cancel re-armed on refusal | Kuluu sends the same option words and returns to the menu on p0 = -1 |
| M3 | Refusal, consumption and spawn zone lines with colour and plural | zone-message chat plugin (reuse) | `0x02A`/`0x036`; colour 123/146; `0x0C` choice; KI tags | after event end | none | Paired chat lines match text, colour and order for 7689, 7709, 7711 |
| M4 | Battle timer and boundary lines (no HUD) | zone-message chat plugin (reuse) | 7697-7705 params | timer-driven by server | none | Kuluu prints minutes/seconds forms with the same plural |
| M5 | Silt and bead rewards and totals | currencies plugin (reuse) + chat | `0x118` silt i32 @72, beads u16 @70; 7712-7715 | message then `0x118` (order to observe) | none | Currencies 2 shows the new totals; chat lines match |
| M6 | Affi/Dremi/Shiftrix KI purchase with silt | event VM (reuse) | option 3 menu build, option 4 purchase; p1 new silt; 6398; `0x055` | purchase → message → KI table | cancel re-armed | Kuluu shows the same price list and refusal 7483 for low silt |
| M7 | Register of Deeds checklist | event VM (reuse) | event 9708; `0x0C` ★ per bit | event-only | none | ★ rows match for a staged bitmask |
| M8 | NM spawn presentation | entity stream (reuse) | `0x00E` spawn of 17957298-17957396 | after 7711 | despawn on time-up | NM appears with its name after "A monster appears!" |
| M9 | Synthetic staging overlay for 9200 replies and post-event packets | `scripts/synthetic-provider` (harness, no client code) | fixture registry entries | — | restore fixtures | Both clients receive identical packet sequences |

No new client plugin is needed. All client parts reuse existing owners. Composition checks: none beyond existing event and chat plugin checks.

## Proposed scorecard rows

- `content: Geas Fete: ??? proffer menu rows and paging for a 25-bit bitmask`
- `content: Geas Fete: ??? proffer menu hides Previous on page 0 and Next on the last page`
- `content: Geas Fete: ??? Esc on proffer menu ends with no 0x05B option`
- `content: Geas Fete: commence confirm defaults to No`
- `content: Geas Fete: refusal p0=-1 returns to the proffer menu`
- `content: Geas Fete: not party leader refusal line colour and text`
- `content: Geas Fete: KI and grisly trinket disappear line with 0x0C choice`
- `content: Geas Fete: monster appears line then NM spawn`
- `content: Geas Fete: time limit and time remaining lines`
- `content: Geas Fete: silt and bead reward lines with totals and Currencies 2 update`
- `content: Geas Fete: Affi KI purchase menu prices and silt header`
- `content: Geas Fete: Affi insufficient silt refusal`
- `content: Geas Fete: Register of Deeds NM checklist stars`
- `content: Geas Fete: Ru'Aun and Reisenjima ??? menu id variants`

## Staging recipe (lock server `xi-survey`)

1. Lease `xi-survey`, one trial account and the server clock with `scripts/lease.py`. Stop on "held by".
2. Move the character to zone 288 near `???` 17957437. Reuse the stage pose style of fixture `grimslight-talk-900`.
3. Add a Lua overlay (or a synthetic-provider entry) for `???` 17957437:
   - `onTrigger`: `startEvent(9200, 0x1FFFFFF, 0, 0, 0, 0, 0, 0, 0)` for all 25 rows. Use a sparse mask such as `0x00000005` for hide checks.
   - `onEventUpdate` option low byte 2: reply any p0.
   - Option low byte 1, refusal variant: `updateEvent(-1)` and `messageSpecial(7689)`.
   - Option low byte 1, accept variant: `updateEvent(1)`.
   - `onEventFinish`: send 7709 with KI 2895 and choice 1, delete KI 2895, send 7702 with 30, send 7711, spawn mob 17957298.
4. Reward step: give silt and beads through the server currency path, then `messageSpecial(7713, n, total)` and `(7715, n, total)`.
5. Affi step: start 9700 with p1 = current silt. Reply option 3 with p0 = 0; option 4 with p1 = new silt.
6. Capture the reference first, then Kuluu, with the same scenario and the baseline profile.
7. Restore the character's zone, KIs and currencies. Remove the overlay. Release leases.

LSB has no handler (H1). The overlay is the only provider. Treat LSB message helpers as staging hints only.

## Open questions

1. What does the first `SENDTAG` (`2 | level<<16`) do on retail? Its reply is ignored by the client.
2. What end token does retail return in p0 on success, and does the client use it?
3. Which packet carries each of 7686-7718? Only a live retail capture can confirm `0x02A` versus `0x036`.
4. What is p7 (`L46`) at event start? The code stores it; its later use is not traced.
5. What do the level values 119/125/135 mean for the server (difficulty tier)?
6. Order of 7709, `0x055`, 7702 and 7711 after event end.
7. Order of the reward lines against the `0x118` update.
8. Why does only the first Grimslight per zone carry an event block? The other eight probably share it by actor template (unverified).
9. Exact formula for the KI 2894 price when the counter exceeds 2 (opcodes `0x10` and `0x15`).
10. Official pages S7 were not re-read this session.

## Newly discovered gaps

- Grimslight procurement (event 900, 7333-7339) is a separate feature from Geas Fete. The census row conflates them.
- Ru'Aun and Reisenjima `???` events 9200-9211 and their per-zone message ids.
- Register of Deeds event 9708 in all three zones.
- Affi/Dremi/Shiftrix vorseal, blessings, temporary items and explanations (7536 menu beyond KIs).
- Escha combination-lock and high/low chests (7620-7633, 7727-7746).
- Nazar trinket exchange lines (7634-7641).
- Domain Invasion lines (7648-7673), if not already a census row.
- Area blessings and elvorseal teleport menu (7560).

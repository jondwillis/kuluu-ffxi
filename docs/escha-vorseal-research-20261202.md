# Escha Vorseal static research (census gap 441)

Survey actor `survey-e1c4-zz17`, 2026-12-02. Owner Bead `kuluu-next-f6s0.27.17`.
Static research only: no client launch and no live trial. All flows below are source-derived and unobserved.

Scope: the Vorseal vendor menu of Dremi (Escha - Ru'Aun), and the same menu of Affi (Escha - Zi'Tah) and Shiftrix (Reisenjima).
It covers eligibility, KI and temporary-item purchase, vorseal purchase, return and effects, trinket notes, explanations, the Vorseal status and its zone lines.
Domain Invasion rows (elvorseal, teleport, the DI notice and DI explanations) are in [the Domain Invasion research](domain-invasion-research-20261202.md). This document does not repeat them.
The KI purchase overlaps [the Geas Fete research](geas-fete-research-20261202.md) M6. This document extends it to the full menu.

## Sources

| Id | Source | Identity |
| --- | --- | --- |
| S1 | Reference recomp `reference/xi-on-anything` | pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, DLL SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| S2 | Escha - Ru'Aun (289) event DAT, Dremi block 19 | `ROM/337/61.DAT` |
| S3 | Escha - Ru'Aun dialog DAT | `ROM/337/63.DAT` |
| S4 | Escha - Zi'Tah (288) event DAT (Affi block 8) and dialog DAT | `ROM/332/104.DAT`, `ROM/332/106.DAT` |
| S5 | Reisenjima (291) event DAT (Shiftrix block 52) and dialog DAT | `ROM/342/79.DAT`, `ROM/342/85.DAT` |
| S6 | Status-effect names, file 55732 | `ROM/180/102.DAT` |
| S7 | Status icon graphics and descriptions, file 87 | `ROM/119/57.DAT` |
| S8 | Census gap 441 and Bead `kuluu-next-f6s0.27.17` comments | `docs/feature-census-gaps.json`, Beads |
| S9 | Synthetic provider fixture `dremi-talk-9700-9704` | `scripts/synthetic-provider/registry.json`, `scripts/synthetic-provider/fixtures/dremi-talk-9700-9704/Dremi.lua` |
| S10 | Official note cited by the Bead (not re-fetched) | `https://forum.square-enix.com/ffxi/threads/47901` (August 2015) |
| H1 | LSB `vendor/server/data/status_effects.yaml:5188` (staging hint only) | vorseal 602 flags `death`, `no_cancel`, `hide_timer`; elvorseal 603 adds `confrontation`. Upstream LSB has no Dremi, Affi or Shiftrix script |

DAT root: `build/game-installs/30261102_0`.

| DAT | SHA-256 |
| --- | --- |
| `ROM/337/61.DAT` | `a6f12488b56348ba4c2ba53b54cd253c2492227943e44921e9b59e20c31d907c` |
| `ROM/337/63.DAT` | `bc0214847ab7eb9f1e0250e76f20ba3b1ccad3fce0ee2570261c62d75462fc62` |
| `ROM/332/104.DAT` | `4c4cf29fac099c68926c16157b31390a82230e0a669b2892be02404328f22e3b` |
| `ROM/332/106.DAT` | `91a7877a092f60f753eefebbbcc8c3d556f892bb8e681318bae268e9c3281a60` |
| `ROM/342/79.DAT` | `2df03a03b23a78afd459d98911f22da36ffc1f17f8c54f2ec29724fd52009535` |
| `ROM/342/85.DAT` | `197b5b70c88151b58f3318a829058c9ad9f2d5629764e9106ab529a4b40174de` |
| `ROM/180/102.DAT` | `d09721730c9a2b7d0f7afa426c4bb9db7a69172123a2da6d703218c24cdbf984` |
| `ROM/119/57.DAT` | `269e1b36888c9f2c9f3b7b1750e51586d7d0a163cfef533da5bde7e98e11203d` |

Message ids below are Ru'Aun (289) ids unless stated. The per-zone table maps them to Zi'Tah and Reisenjima.

## Identities

| NPC | Zone | Actor | Event block | Events | Code length |
| --- | --- | --- | --- | --- | --- |
| Affi | 288 Escha - Zi'Tah | 17957449 (`0x01120a49`) | `ROM/332/104.DAT` block 8 | 9700-9704 | 10250 bytes, 423 immediates |
| Dremi | 289 Escha - Ru'Aun | 17961711 (`0x011212ef`) | `ROM/337/61.DAT` block 19 | 9700-9704 | 10458 bytes, 439 immediates |
| Shiftrix | 291 Reisenjima | 17969977 (`0x01123339`) | `ROM/342/79.DAT` block 52 | 9700-9704 | 10227 bytes, 415 immediates |

| Event | Dremi entry | Affi entry | Use |
| --- | --- | --- | --- |
| 9700 | `0x001a` | `0x001a` | first meeting: intro, then main menu |
| 9701 | `0x00f8` | `0x00f8` | later visits: greeting, then main menu |
| 9702 | `0x1d35` | `0x1c65` | pick one of 12 trinket KIs |
| 9703 | `0x1db4` | `0x1ce4` | pick one of three KIs (set A) |
| 9704 | `0x1e05` | `0x1d35` | pick one of three KIs (set B) |

| Status | Name (S6) | Icon graphic name (S7) | Icon description (S7) |
| --- | --- | --- | --- |
| 602 | Vorseal (noun and adjective) | `sts_iconshinpu_3` | "You are under the effect of a vorseal." |
| 603 | Elvorseal (DI doc) | `sts_iconshinpu2_` | "You are under the effect of an elvorseal." |

The icon record is block 602 of file 87 (stride `0x1800`, graphic name at `+0x285`). The description is at `+0x2c`. Decode each byte by rotating it left by one bit.

## Event-by-event decoded flow

Notation:
- `p0..p7` are event params (work Z2..Z9). Param slots p8..p39 are X0..X31.
- An option word is the value in Z1 when the event sends a tag. The low byte is the option code. Bits 8-15 hold a sub-value. Bits 16-31 hold an amount.
- The VM sends option words as c2s `0x05B` and waits. An s2c `0x05C` reply replaces p0..p7.
- A hide mask bit n hides menu row n. Row 0 is the first (default) row.
- End value `0x40000000` is the cancel or no-op end.

### Start parameters (9700, 9701)

| Param | Local | Use |
| --- | --- | --- |
| p0 | L34 | DI phase code (DI doc) |
| p1 | L9 | current escha silt. Every price check uses this local value |
| p2 bits 0-15 | L10 | owned-KI bitmap for the KI menu rows 1-11. A set bit hides the row |
| p2 bits 16-23 | L33 | zone index: 0 Zi'Tah, 1 Ru'Aun, 2 Reisenjima. Selects the trinket tables and the DI site |
| p2 bits 24-31 | L13 | flags (below) |
| p3 | — | not read |
| p4-p7 | L29-L32 | 32 four-bit vorseal counts. Category k is the nibble at bit `4k mod 32` of word `p(4 + 4k/32)` |

| Flag (L13 bit) | p2 bit | Meaning |
| --- | --- | --- |
| 1 | 25 | eligible: the gratuity is paid and the full menu shows |
| 2 | 26 | DI gate value input (DI doc); 9701 also uses it to skip the DI notice |
| 3 | 27 | returning-visitor greeting path |
| 4 | 28 | primal nazar introduction already heard (Ru'Aun only) |

### Shared start exchanges

1. Option 14 (sub 0). Reply p0 and p1 go to L11 and L12. These are the temporary-item ownership bits. A set bit hides the item row.
2. 9700 only: the NPC turns to the player and says the intro (7623-7629). Cancel is disarmed. Option 1 marks the intro done.
3. Option 8. Reply p1..p6 go to L73-L78: 185 vorseal unlock bits. Reply p7 goes to L14: the trinket-note row bits.
4. Cancel is armed.
5. 9700: if flag 2 is clear, the gate value X27 becomes 1. Then the main menu opens.
6. 9701 picks a greeting (7630, "Why if it isn't `<player>`...") or the DI notice. The DI doc decodes the notice. Then the main menu opens.

Option 14 runs before the 9700 intro. A server that never answers option 14 leaves the client waiting before any line.

### Main menu (QUERY 7606)

Rows: 0 Nothing in particular; 1 Receive/Return elvorseal; 2 Teleport to the target monster; 3 Check area blessings; 4 Receive key items; 5 View grisly trinket notes; 6 Receive vorseals; 7 Return vorseals; 8 Check vorseal effects; 9 Receive temporary items; 10 Hear various explanations.

| Condition | Hide mask | Visible rows |
| --- | --- | --- |
| flag 1 clear (not eligible) | `0x3FE` (1022) | 0 and 10 |
| flag 1 set | built by sub `0x6bb` after option 9 | 0, 3-10 always; 1 and 2 by DI state; X27 = 1 also hides 3 |

The default row is the last chosen row. On first open it is row 0.
Row 0 or cancel ends the event with `0x40000000`.

### Eligibility: the gratuity (row 10 while flag 1 is clear)

1. 7631: "Now before we can talk, I hope you don't mind paying the 10 silt gratuity fee." The fee is p0 = 10.
2. QUERY 7583 "Pay silt? (current silt: p0)" with rows "Yes. (pay p1 silt)" and "Maybe not.". Default row 1.
3. "Maybe not.": 7635, then the event ends.
4. Yes with local silt below 10: 7638 ("Looks like you're a little short on silt."), then the event ends.
5. Yes with enough silt: cancel is disarmed. Option 2 is sent. Reply p1 is the new silt. Reply p2 bits 24-31 replace the flags.
6. 7632 ("You really believe what people tell you, don't you?"). Then the explanations menu opens.

The client does not set flag 1 itself. The server sets it in the option 2 reply or in later start params. "Eligibility" in census terms is this server-held flag.

### Row 3: area blessings

Same flow as the DI doc "Blessings flow": 7737, 7738, option 9, QUERY 7611 with mask `NOT(p0 bits 10-20) << 1`, then one of 7612-7622 as an unnamed message. 7621 (Mercy) names KIs 2839 and 2894 with plural tags.

### Row 4: key items (QUERY 7584)

Before the menu, option 3 sub 0 is sent. Reply p0 is the tribulens purchase count.

Tribulens price: 1000 when the count is 2 or less. Otherwise `1000 + (1000 << count) / 20`. Count 3 gives 1400, 4 gives 1800, 5 gives 2600, 6 gives 4200.
This answers Geas Fete open question 9.

QUERY 7584 "Choose which item? (silt: p0)". Row names are KI params p1-p11. Prices are p17-p27. The hide mask is all ones except row 0, with bits 1-11 copied from L10.

| Row | KI | Price | Option 4 sub | Extra lines |
| --- | --- | --- | --- | --- |
| 1 | 2894 tribulens | formula | 0 | — |
| 2 | 2839 reaper | 50 | 1 | 7695 before, 7694 after |
| 3 | 2307 map of Escha - Zi'Tah | 50 | 2 | — |
| 4 | 2308 map of Escha - Ru'Aun | 50 | 3 | — |
| 5 | 2309 map of Reisenjima | 50 | 4 | — |
| 6 | 2920 eschan urn | 2000 | 5 | 7697 before, 7696 after |
| 7 | 2921 eschan cellar | 10000 | 6 | 7697, 7696 |
| 8 | 2922 eschan nef | 50000 | 7 | 7697, 7696 |
| 9 | 2986 primal nazar | free (count-gated) | 8 | Ru'Aun only, below |
| 10 | 3031 radialens | 10000 | 9 | 7795, 7796 (names KI 2894) before, 7797 after |
| 11 | 3032 mollifier | 500 | 10 | 7793 before, 7794 after |

Purchase flow for rows 1-8, 10, 11:
1. 7637 "One `<KI>` can be yours for only p1 silt. How about it?".
2. QUERY 7585 "Pay silt?" (Yes / Maybe not), default row 1.
3. Local silt below the price: 7638, then back to the main menu.
4. Otherwise cancel is disarmed. Option 4 with the row's sub-value in bits 8-15 is sent.
5. Reply p1 is the new silt. Reply p2 bits 0-15 replace L10, so the bought row disappears.
6. Unnamed 6398 ("Obtained key item") with p0 = the KI. Then the menu reopens.

Primal nazar (row 9, Dremi only):
1. Flag 4 clear: 7753 and 7754.
2. Option 3 sub 8. Reply p0 is a count. Below 10: 7755 and back.
3. Otherwise 7756, then QUERY 7757 (Of course / Not right now), default row 1.
4. Yes: option 4 sub 8, then 7758, unnamed 6398 with KI 2986, 7759 and 7760.

Affi and Shiftrix fill row 9 the same way but have no handler. If the server leaves row 9 visible there, choosing it returns to the menu with no exchange.

### Row 5: grisly trinket notes (QUERY 7586)

- Row names come from per-zone KI tables selected by L33. Zi'Tah: 2895-2906 and 2911-2919. Ru'Aun: 2927-2947. Reisenjima: 2991-3011. Each has 21 entries.
- 16 rows per page. Row 17 is "Previous page", row 18 is "Next page". The visible rows come from L14 (option 8 reply p7).
- Entries 1-12 open a type 1 note. Entries 13-21 open a type 2 note.
- Type 1: 7589 "`<KI>` requires the following items.", then the item-aware QUERY 7590 ("View which item?"). Each row is "`<item>`: count".
- Selecting an item row prints 7588 with a counted item name (`<01><09>)` tag, kind 0x29).
- Type 2 uses the same messages with different per-zone tables.
- The item-aware QUERY is opcode `0xD4` case 2. Before it, `0xD4` case 3 attaches an item id to each row.

### Row 6: receive vorseals (QUERY 7592)

- Header "Which do you choose? (p0 silt)". Row 0 is "No vorseals for now.".
- 19 categories over two pages. Each row is "Label: current/max". Current is p(row). Max is p(16 + row).
- The page index is stored in X25, which is param 33. The `<0c>!` choice tag reads param 33, so page 2 rows read Regen+, Refresh+ and Acc.++.
- A row is hidden when its max is 0. Rows 17 and 18 page as in row 5.
- Max = sum of the set unlock bits that map to the category (table at `0x237a`, amount 1 each). With all 185 bits set, max is 11, except 3 for Occ. ignore damage, Killer+ and Dmg. Taken-.

| Index | Label (7592) | Silt per seal |
| --- | --- | --- |
| 0 | HP+, MP+ | 1200 |
| 1 | Acc.+, Eva.+ | 600 |
| 2 | DEF+ | 600 |
| 3 | Atk.+, Rng. Atk.+ | 600 |
| 4 | Mag. Acc.+, Mag. Eva.+ | 600 |
| 5 | Mag. Def.+ | 600 |
| 6 | Mag. Atk.+ | 600 |
| 7 | DEX+, AGI+ | 800 |
| 8 | STR+, VIT+ | 800 |
| 9 | INT+, MND+, CHR+ | 800 |
| 10 | Occ. ignore damage | 10000 |
| 11 | Killer+ | 10000 |
| 12 | Dmg. Taken- | 10000 |
| 13 | Spoils+ | 50000 |
| 14 | Rare Enemy+ | 1000 |
| 15 | Luck+ | 1000 |
| 16 | Regen+ (page 2 row 1) | 1500 |
| 17 | Refresh+ (page 2 row 2) | 1500 |
| 18 | Acc.++ (page 2 row 3) | 1500 |

Quantity step, QUERY 7593 "How many would you like? (p0 silt)":
- Row r means "target total r seals". Its label shows p(r) = r - current seals ("n seal/seals", plural tag `<7f><92>`), and p(16 + r) = price.
- Rows up to the current count and rows above the max are hidden.
- Price = `(cost[r] - cost[current]) * mult[category]`. The cost step is 100 per seal. The multiplier gives the per-seal values in the table above.
- Local silt below the price: 7638.
- Otherwise cancel is disarmed. Option 5 is sent: bits 8-15 = category index, bits 16-31 = target total.
- Reply p1 is the new silt. Reply p4-p7 replace the counts.
- 7639 ("Here's your new vorseal."), then unnamed 7595 "The vorseal begins to pulse a vibrant blue!".

7594 ("Purchase this vorseal?") exists in the dialog table but the Ru'Aun block never references it.

### Row 7: return vorseals (QUERY 7596)

1. QUERY 7596 "Return which vorseal?". Rows are "Label: current". A row is hidden at count 0. Paging as in row 6.
2. 7640 and 7641 (no refunds).
3. QUERY 7597 "Return the vorseal?" (Here you go / No. I still need it.), default row 1.
4. Yes: option 6 with the category in bits 8-15. Reply p1 is silt. Reply p4-p7 replace the counts.
5. Unnamed 7598 "You feel the vorseal's energy fade away.".

### Row 8: check vorseal effects

1. 7642.
2. Unnamed 7599, 7600, 7601, 7602, 7603. Each prints up to four categories as "Label: n seal/seals".
3. 7643.

Reference text quirks to keep (`reference-defect` candidates, not fixes):
- 7600 prints "Mag. Atk, Mag. Eva." for category 4 (Mag. Acc.+, Mag. Eva.+).
- 7602 skips its param 1, so the Spoils+ count never appears.

### Row 9: temporary items (QUERY 7604)

- Item-aware QUERY 7604 "Which would you like? (p0 silt)". Rows are "`<item>`: price silt".
- 47 items over three pages of 16. Item ids are in the table at `0x1fba`. Prices are at `0x201a`. Ownership-bit indexes are at `0x207a`.
- A row is hidden when its L11/L12 ownership bit is set.
- Each row also gets its item id through `0xD4` case 3.
- Flow: 7644 "A brand new `<item>` ... p1 silt", then QUERY 7585. Local silt short: 7638.
- Otherwise option 7 with the item index in bits 8-15. Reply p1 is silt.
- Option 14 is sent again to refresh L11/L12. Then 7645 "Nice doing business with you! Here's your `<item>`.".

The zone line 7826 ("You received the temporary item `<item>`!") is not printed by the event. If it appears, the server sends it.

### Row 10: explanations (QUERY 7609)

| Row | Topic | Lines |
| --- | --- | --- |
| 1 | What is this place? | 7646-7650 |
| 2 | eschan portals / ethereal ingresses (`<0c>` choice) | 7651-7661 (Ru'Aun passes 9148 in p1) |
| 3 | escha silt | 7662-7665 |
| 4 | escha beads | 7666-7669 |
| 5 | tribulenses | 7670-7676 (KI 2894, value 4) |
| 6 | grisly trinkets | 7677-7680 |
| 7 | vorseals | 7681-7689 |
| 8 | temporary items | 7690-7693 |
| 9 | What's with the book? | 7798-7800 |
| 10 | What is this unusual monster? | DI doc; hidden unless X27 > 0 |

The vorseal topic states the activation rules in game text:
- A vorseal gives its benefits while the player is in Escha (7683).
- The effects wear off after one Earth hour in Escha (7684).
- Leaving and re-entering Escha restores the effects (7685).
- Returning is possible; no free exchanges (7687, 7688).

### 9702: trinket KI pick (QUERY 7587)

1. The NPC turns to the player. L21 = p2.
2. Params p1-p32 are cleared. p1-p12 get KIs from a per-zone table (Ru'Aun 2927-2938).
3. The hide mask is all ones with bits 1-12 from p2 and bit 0 clear.
4. QUERY 7587 "Which do you choose?", default row 0 ("None."). Row 0 or cancel ends with `0x40000000`.
5. A row ends with option word `row << 8`. Then 7694 ("One reaper for you") in Ru'Aun, 7479 ("A bloomin' pleasure") in Zi'Tah.

### 9703, 9704: three-KI picks (QUERY 7587)

- The hide mask is p1.
- 9703 rows: KIs 2911, 2913, 2915. 9704 rows: KIs 2912, 2914, 2916.
- The end is the same as 9702.
- The trigger is not in the event block. It is probably a trade or a server-started event.

### Option codes

| Option | Sent by | Sub / amount | Reply fields read |
| --- | --- | --- | --- |
| 1 | 9700 intro done | — | none |
| 2 | gratuity | — | p1 silt, p2 bits 24-31 flags |
| 3 | count query | sub 0 tribulens, sub 8 nazar | p0 count |
| 4 | KI purchase | sub = row code | p1 silt, p2 bits 0-15 KI bitmap |
| 5 | vorseal purchase | sub = category, amount = target total | p1 silt, p4-p7 counts |
| 6 | vorseal return | sub = category | p1 silt, p4-p7 counts |
| 7 | temporary item | sub = item index | p1 silt |
| 8 | unlock refresh | — | p1-p6 unlock bits, p7 trinket bits |
| 9 | area state | — | p0: DI phase, blessings (bits 10-20), elvorseal (bit 31) |
| 10-13 | DI | — | DI doc |
| 14 | temporary-item bits | — | p0, p1 ownership bits |

## Messages per zone and carrier

| Purpose | Zi'Tah (288) | Ru'Aun (289) | Reisenjima (291) | Carrier |
| --- | --- | --- | --- | --- |
| Intro | 7470-7476 (7 lines) | 7623-7629 (7 lines) | 7723-7728 (6 lines) | event (`MSG`) |
| Greeting | 7477 | 7630 | 7729 | event |
| Main menu | 7560 | 7606 | 7652 | event `QUERY` |
| Gratuity ask / pay / accepted / short / declined | 7478 / 7537 / 7479 / 7483 / 7480 | 7631 / 7583 / 7632 / 7638 / 7635 | 7730 / 7629 / 7731 / 7735 / 7732 | event |
| Blessing intro / menu / descriptions | 7618-7619 / 7565 / 7566-7576 | 7737-7738 / 7611 / 7612-7622 | 7817-7818 / 7657 / 7658-7668 | event |
| KI menu / offer / pay | 7538 / 7482 / 7539 | 7584 / 7637 / 7585 | 7630 / 7734 / 7631 | event |
| Reaper, urn lines | 7533, 7532, 7535, 7534 | 7695, 7694, 7697, 7696 | 7781, 7780, 7783, 7782 | event |
| Radialens, mollifier lines | 7676-7678, 7674-7675 | 7795-7797, 7793-7794 | 7822-7824, 7820-7821 | event |
| Primal nazar lines | none | 7753-7760 | none | event |
| Trinket menu / note / item list / item line | 7540 / 7543 / 7544 / 7542 | 7586 / 7589 / 7590 / 7588 | 7632 / 7635 / 7636 / 7634 | event |
| Vorseal menu / quantity / received / pulse | 7546 / 7547 / 7484 / 7549 | 7592 / 7593 / 7639 / 7595 | 7638 / 7639 / 7736 / 7641 | event |
| Return menu / warnings / confirm / fade | 7550 / 7485-7486 / 7551 / 7552 | 7596 / 7640-7641 / 7597 / 7598 | 7642 / 7737-7738 / 7643 / 7644 | event |
| Effects intro / lists / outro | 7487 / 7553-7557 / 7488 | 7642 / 7599-7603 / 7643 | 7739 / 7645-7649 / 7740 | event |
| Temporary item menu / offer / thanks | 7558 / 7489 / 7490 | 7604 / 7644 / 7645 | 7650 / 7741 / 7742 | event |
| Explanations menu | 7563 | 7609 | 7655 | event |
| Explanation lines | 7491-7531, book 7679-7681 | 7646-7693, book 7798-7800 | 7743-7779 (no 7775), book 7825-7827 | event |
| Obtained key item | 6398 | 6398 | 6398 | event (`MSG_UNNAMED`, shared table) |
| Vorseal effect expires | 7710 | 7829 | 7856 | zone message (server) |
| Vorseal effect restored on entry | 7716 | 7835 | 7862 | zone message (server) |
| New area blessing | 7621 | 7740 | 7670 | zone message (server) |
| Temporary item received | 7707 | 7826 | 7853 | zone message (server), item in param 0 |
| Silt received / with total | geas doc | 7831 / 7832 | geas doc | zone message (server), counts in params |

Carrier notes:
- "event" lines come from the event VM. No packet carries their text. The start packet (s2c `0x032`/`0x034`) and the `0x05C` replies carry their params.
- No event block references the zone-message rows. The server must send them.
- 7829, 7835 and 7740 have no params. They fit s2c `0x036` (message without params) or `0x02A` with zero params. The carrier is not observed.
- 7826, 7831 and 7832 need params, so they need s2c `0x02A`.
- 7829 and 7835 end with the `<7f>1` prompt marker. Whether the reference shows them in the log only or in a message window is not observed.

## Status presentation

- Purchase does not apply a status in the event. The server applies status 602 Vorseal through the normal status path.
- The icon list arrives in s2c `0x037` (own character) and s2c `0x063` (MISCDATA status icons with expiry times).
- The icon is graphic 602 of file 87. The name is "Vorseal" (S6). The description is "You are under the effect of a vorseal." (S7).
- The game text says the effect lasts one Earth hour in Escha and returns on re-entry (7684, 7685).
- LSB flags 602 `hide_timer` (H1). If the retail server sends no expiry, the reference shows no countdown. If it sends a one-hour expiry, the timer display (Config > Misc. 3) shows a countdown. This is not observed.
- Expiry: the server removes 602 and sends 7829 (Ru'Aun). Re-entry: the server applies 602 and sends 7835.
- 602 has `no_cancel` in LSB (H1). Whether the reference blocks a right-click cancel on the icon is not observed.
- One icon represents all categories. The per-category counts are visible only through row 8 of the menu.

## Kuluu today

| Part | State | Location |
| --- | --- | --- |
| Event VM: `QUERY` with params, default and hide mask | present | `ffxi-event/src/vm.rs:2399-2411` (`OP_QUERY`) |
| Hide mask applied to menu rows | present | `ffxi-event/src/runner.rs:505-512` |
| Bit set, bit clear, modulo, bit-field insert/extract | present | `ffxi-event/src/vm.rs:2154-2172` |
| Indexed table load/store (`0x9D` cases used here) | present | `ffxi-event/src/vm.rs:2389-2398` |
| `SENDTAG` cases 0 and 1 with option word from Z1 | present | `ffxi-event/src/vm.rs:2183-2203` |
| s2c `0x05C` reply written into p0..p7 | present | `kuluu-session/src/session/mod.rs:6663-6673` |
| `MSG_UNNAMED` (`0x48`) and cancel arm/disarm | present | `ffxi-event/src/vm.rs:214`, `ffxi-event/src/vm.rs:229-230` |
| Param slots p8..p39 (X0..X31) passed to menus | present | `ffxi-event/src/vm.rs:1088-1097` |
| `<0c>` choice tag reading any param byte (here param 33) | present | `ffxi-dat/src/dmsg.rs:40`, `ffxi-dat/src/dmsg.rs:784` |
| KI-name and counted item-name tags | present | `ffxi-dat/src/dmsg.rs:102-117` |
| Item-aware query `0xD4` case 2 | present | `ffxi-event/src/vm.rs:2924-2945` |
| `0xD4` case 3 (row item id) | stepped over by width, no presentation | `ffxi-event/src/vm.rs:2957-2959` |
| Status icons and names | present | `ffxi-dat/src/map_image.rs:5-24`, `ffxi-dat/src/sysmes.rs:236` |
| Status ribbon and baseline timer label | present | `kuluu-render/src/hud/status_ribbon.rs:125-151`, `kuluu-render/src/hud/status_ribbon.rs:263-286` |
| MISCDATA `0x063` status icons | present | `ffxi-proto/src/map.rs:733`, `kuluu-session/src/session/mod.rs:2433`, `kuluu-session/src/session/mod.rs:9305` |
| Currencies 2 Escha Silt / Beads rows | present | `kuluu-render/src/hud/currencies.rs:473-474` |
| Status icon description text (file 87 `+0x2c`) | absent in Kuluu readers | `ffxi-dat/src/map_image.rs` reads graphics only |
| Dremi targeting and nameplate | defect | Bead `kuluu-next-n2df.17` |
| Escha-specific client code | absent | only zone names, sky and currency rows name Escha |

Gaps that matter for this content:
- The menus need no Escha-specific client code. They need the generic event VM, the dialog plugin and a provider.
- `0xD4` case 3 has no Kuluu presentation. The reference effect of the row item id (an item info panel or icon) is not observed.
- The Kuluu leg of every trial is blocked until Dremi is targetable (`kuluu-next-n2df.17`).

### The earlier synthetic zero-argument 9700 result

The census evidence reads: the reference reached an introduction and a two-choice menu; Kuluu emitted the same menu event, but the menu was dismissed before capture.
The decode explains each part:
1. The overlay starts 9700 with all params zero. So L13 = 0 and flag 1 is clear.
2. With flag 1 clear the hide mask is `0x3FE`. Only "Nothing in particular." and "Hear various explanations." show, default "Nothing". This is the observed two-choice menu.
3. The intro could only show because the server answered option 14 and then options 1 and 8. The overlay has an empty `onEventUpdate`. So the image's update path must release the client without real values. The exact packet is not observed.
4. Kuluu recorded the same two rows and default in `k1/events.jsonl`. Its menu was not wrong. Rapid Enter selected the default row "Nothing", which ends the event with `0x40000000`. The capture missed the frame.
5. The 2026-11-30 trial note "9700 introduction lines ... then ends" fits the same input: Enter on the default row ends the event.
6. The `???` speaker name came from the synthetic self-bound context. The later fixture binds Dremi, and Kuluu then fails to target it (`kuluu-next-n2df.17`).

So the zero-argument run exercised only the ineligible path. It says nothing about eligibility, purchase or the Vorseal status.

## Mechanisms

All rows reuse existing owners. No new client plugin is needed. The event and dialog owner is `BaselineEventDialogPlugin` (`kuluu-render/src/hud/event_query.rs`, composed in `kuluu/src/view_native/text_input/dialog.rs:62-70`).

| Id | Mechanism | Owner | Contracts | Ordering | Cleanup | Acceptance |
| --- | --- | --- | --- | --- | --- | --- |
| V1 | Main menu row gating by flags and option 9 | event VM + `BaselineEventDialogPlugin` (reuse) | start p2 flags; mask `0x3FE`; option 9 p0 | start exchanges → menu | menu closes on row 0 or cancel | Kuluu shows the same rows for flags 0 and for flag 1 with DI inactive |
| V2 | Gratuity eligibility exchange | event VM (reuse) | 7631 `<0a>` fee; QUERY 7583; option 2 reply p1, p2 flags | after row 10 while ineligible | cancel re-armed | Paid path shows 7632 then the explanations menu; short path shows 7638 and ends |
| V3 | Paged category menus with `<0c>!` page labels | event VM + dmsg choice tag (reuse) | X25 = param 33; rows 17/18; hide by max 0 | menu loop | page state lives in the event | Page 2 shows Regen+, Refresh+, Acc.++ and hides empty rows |
| V4 | Vorseal purchase with computed prices | event VM (reuse) | QUERY 7593 rows; option 5 `cat<<8 \| total<<16`; reply p1, p4-p7 | after quantity choice | cancel re-armed | Kuluu sends the same option word and shows 7639 then unnamed 7595 |
| V5 | Vorseal return | event VM (reuse) | QUERY 7596/7597; option 6 `cat<<8`; reply p1, p4-p7 | after confirm | cancel re-armed | Same option word; 7598 unnamed; returned row hides at count 0 |
| V6 | Effects listing with plural tags and text quirks | event VM + dmsg (reuse) | 7599-7603 `<7f><92>` plural; 7602 skips Spoils+ | — | none | Lines match text and plurals for a staged count set |
| V7 | KI purchase, tribulens price, primal nazar | event VM (reuse); extends Geas M6 | option 3 sub 0/8; option 4 sub; reply p1, p2 bits 0-15; 6398 | purchase → message → KI table `0x055` | cancel re-armed | Prices match for counts 0-5; bought row hides; nazar refuses below 10 |
| V8 | Temporary item purchase and row item ids | event VM (reuse); `0xD4` case 3 presentation (new, scope by evidence) | QUERY 7604; option 7; option 14 refresh; `0xD4` case 3 | purchase → refresh → 7645 | cancel re-armed | Rows, prices and pages match; owned rows hide after purchase |
| V9 | Trinket notes viewer | event VM (reuse) | QUERY 7586/7590; option 8 p7 row bits; 7588 counted item | — | none | Visible rows and item lists match for a staged bit set |
| V10 | Explanations tree | event VM (reuse) | QUERY 7609; X27 row 10 gate | — | none | Topic lines match; row 10 hidden at X27 = 0 |
| V11 | 9702-9704 KI picks | event VM (reuse) | p2/p1 hide masks; end option `row << 8` | — | none | Same visible rows and end option word |
| V12 | Vorseal status icon, name, description and timer | `StatusRibbonPlugin` (reuse); description text reader (new, shared with status census) | `0x037`/`0x063` status 602; file 87 graphic and description; expiry field | after server applies 602 | icon removed on expiry or zone | Icon appears after a staged 602; timer shown or hidden as the reference |
| V13 | Vorseal zone lines (expire, restore, blessing, temp item) | zone-message chat path (reuse) | `0x036`/`0x02A` ids per zone | server-driven | none | Chat text, colour and order match for 7829, 7835, 7740, 7826 |
| V14 | Staging provider for 9700-9704 replies | `scripts/synthetic-provider` (harness, no client code) | registry fixture `dremi-talk-9700-9704` | — | restore fixtures | Both clients receive identical start params and reply sequences |

Composition checks: V8 and V12 add presentation only where reference evidence exists. Check that omitting the new description reader leaves the ribbon unchanged. The other mechanisms need only the existing event and chat plugin checks.

## Proposed scorecard rows

- `content: Escha Vorseal: Dremi main menu shows only Nothing and Explanations while ineligible`
- `content: Escha Vorseal: gratuity fee prompt, short-silt refusal and paid path`
- `content: Escha Vorseal: eligible main menu rows with Domain Invasion inactive`
- `content: Escha Vorseal: key item menu prices, owned rows hidden and silt header`
- `content: Escha Vorseal: tribulens price rises with purchase count`
- `content: Escha Vorseal: primal nazar offer refuses below ten and grants at ten (Ru'Aun)`
- `content: Escha Vorseal: key item purchase sends option 4 and shows obtained key item`
- `content: Escha Vorseal: receive vorseals menu rows show current and max per category`
- `content: Escha Vorseal: receive vorseals page 2 shows Regen+, Refresh+ and Acc.++`
- `content: Escha Vorseal: quantity menu prices and seal plurals`
- `content: Escha Vorseal: purchase sends option 5 and shows the pulse line`
- `content: Escha Vorseal: insufficient silt refusal on vorseal purchase`
- `content: Escha Vorseal: return vorseal confirm defaults to No and shows the fade line`
- `content: Escha Vorseal: check vorseal effects lists counts with the reference text quirks`
- `content: Escha Vorseal: temporary item menu pages, prices and owned rows hidden`
- `content: Escha Vorseal: temporary item purchase thanks line and owned row refresh`
- `content: Escha Vorseal: grisly trinket notes rows and required item lists`
- `content: Escha Vorseal: explanations menu topics and vorseal explanation lines`
- `content: Escha Vorseal: 9702 trinket key item pick rows and end option`
- `content: Escha Vorseal: Vorseal status icon, name and description`
- `content: Escha Vorseal: Vorseal status timer display`
- `content: Escha Vorseal: vorseal wanes line on expiry`
- `content: Escha Vorseal: vorseal glows line on Escha re-entry`
- `content: Escha Vorseal: new area blessing zone line`
- `content: Escha Vorseal: Affi and Shiftrix menus use their zone message ids`

## Staging recipe (lock server `xi-survey`)

1. Lease `xi-survey`, one trial account and the server clock with `scripts/lease.py`. Stop on "held by".
2. Keep fixture `dremi-talk-9700-9704` and its stage pose (zone 289, -10, -34, -457, heading 64). The Kuluu leg needs `kuluu-next-n2df.17` first.
3. Replace the overlay body with a stateful provider. It keeps silt, flags, KI bits, counts and ownership bits in player local variables. A sketch:

```lua
-- Staging overlay sketch for Dremi 9700-9704. Not LSB behaviour. Values are fixture data.
local ZONE = 1                    -- 0 Zi'Tah, 1 Ru'Aun, 2 Reisenjima
local function st(p) return {
    silt  = p:getLocalVar('vsSilt'),  flags = p:getLocalVar('vsFlags'),
    ki    = p:getLocalVar('vsKi'),    c = { p:getLocalVar('vsC0'), p:getLocalVar('vsC1'),
                                            p:getLocalVar('vsC2'), p:getLocalVar('vsC3') } } end
local function p2(s) return (s.ki & 0xFFFF) | (ZONE << 16) | ((s.flags & 0xFF) << 24) end

entity.onTrigger = function(player, npc)
    local s = st(player)
    local id = player:getLocalVar('vsMet') == 0 and 9700 or 9701
    player:startEvent(id, 0, s.silt, p2(s), 0, s.c[1], s.c[2], s.c[3], s.c[4])
end

entity.onEventUpdate = function(player, csid, option, npc)
    local s, op, sub, amt = st(player), option & 0xFF, (option >> 8) & 0xFF, option >> 16
    if op == 14 then player:updateEvent(0, 0)                         -- no temporary items owned
    elseif op == 1 then player:setLocalVar('vsMet', 1); player:updateEvent(0)
    elseif op == 8 then player:updateEvent(0, -1, -1, -1, -1, -1, -1, 0x1FFFFF)  -- all unlocks, all notes
    elseif op == 9 then player:updateEvent(0x3FF << 10)               -- phase 0: DI rows hidden; all blessings
    elseif op == 2 then -- gratuity: charge 10, set flag 1 (and flag 2 to skip the DI notice)
    elseif op == 3 then player:updateEvent(sub == 8 and 10 or 0)      -- tribulens count / nazar count
    elseif op == 4 then -- KI: charge price, set bit (sub + 1) in s.ki, reply (0, silt, ki)
    elseif op == 5 then -- vorseal: set nibble sub to amt, charge, reply (0, silt, 0, 0, c0..c3)
    elseif op == 6 then -- return: clear nibble sub, reply (0, silt, 0, 0, c0..c3)
    elseif op == 7 then -- temporary item: charge, set ownership bit, reply (0, silt)
    end
end
```

4. Scenarios, each on a fresh state:
   - A, ineligible: flags 0, silt 9. Choose Explanations. Expect 7631, QUERY 7583, then 7638. Repeat with silt 100 and expect 7632 and QUERY 7609.
   - B, eligible menu: flags `0x06`, silt 200000. Open the main menu. Expect rows 0 and 3-10.
   - C, KI purchase: buy reaper (50). Expect 7695, 7637, QUERY 7585, option word `0x0104`, 7694 and 6398. Repeat tribulens with counts 0, 3 and 5.
   - D, vorseal purchase: HP+, MP+ from 0 to 2. Expect price 2400 and option word `0x00020005`. Then 7639 and 7595.
   - E, page 2: open row 6 and press Next. Expect Regen+, Refresh+, Acc.++ rows only.
   - F, return: return HP+, MP+. Expect 7640, 7641, QUERY 7597 default No, option word `0x0006`, then 7598.
   - G, effects: with counts staged, expect 7642, 7599-7603 and 7643. Check the 7600 and 7602 quirks.
   - H, temporary items: buy one item. Expect option 7 and a second option 14. The bought row hides on reopen.
   - I, status: apply status 602 with and without an expiry. Send 7835 (`messageSpecial`) on entry and 7829 on removal. Capture the ribbon, the timer and the chat lines.
5. Capture the reference first, then Kuluu, with the baseline profile and the same scenario.
6. Restore the character's zone, currencies, KIs and statuses. Clear the local variables. Restore the original overlay. Release leases.

LSB has no handler for these NPCs (H1). The overlay is the only provider. LSB message and status helpers are staging hints only.

## Newly discovered gaps

- `0xD4` case 3 attaches an item id to a menu row. Kuluu steps over it. The reference presentation (item info panel, icon or help line) is unknown. It affects every item-aware event menu, not only Escha.
- Status icon descriptions live in file 87 at `+0x2c`, each byte rotated by one bit. Kuluu reads only the graphics. Confirm whether the reference shows the description (help line or tooltip) and where.
- The image's `onEventUpdate` release path answers a tag with no `updateEvent`. Kuluu must handle that packet the same way as the reference. Observe which packet the image sends.
- Primal nazar purchase exists only in Ru'Aun. Affi and Shiftrix keep the row with no handler. A server that shows row 9 there gives a dead row.

## Open questions

1. Which packet carries 7829, 7835 and 7740 (`0x036` or `0x02A`), and does the reference show them in a window or only in the log?
2. Does the retail server send an expiry for status 602? Does the reference ribbon show a one-hour countdown with Timer Display on?
3. Can the player cancel Vorseal from the icon? LSB marks it `no_cancel`.
4. What does `0xD4` case 3 show in the reference temporary-item and trinket-note menus?
5. Is the main-menu default row the last chosen row in the reference, as the code reuses L4?
6. What starts 9703 and 9704? No trade handler is in the block.
7. Which packet does the image send for an update with no `updateEvent`? Does the reference treat it as the `0x05C` reply?
8. When does the server send 7826 relative to the option 7 reply and the inventory packet?
9. Does Esc inside the item-aware menus (`0xD4` case 2) end the event in the reference as Kuluu does (`ffxi-event/src/vm.rs:2930-2935`)?

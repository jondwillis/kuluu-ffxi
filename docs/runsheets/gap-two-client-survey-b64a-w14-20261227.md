# Open two-client gaps: social, chat, party, delivery, auction

Author: survey-b64a-w14, 2026-12-27. Desk preparation only. No client, server, lease or build was used.
Effects gaps are in [gap-effects-survey-b64a-w14-20261227.md](gap-effects-survey-b64a-w14-20261227.md).
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519` (`git show HEAD:<path>`; the checkout is sparse).
Every "Expect" line is a prediction from the named source. It is not an observation.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Lease a pair, claim the owner Bead, snapshot the `chars` rows and every table that a step stages.
- The reference character (R) and the Kuluu character (K) are the pair. Run each step with R as actor and K as watcher.
  Then swap, so each client is seen in the other role. A step marked "one role" needs no swap.
- Start a script with `pair_drive.py preflight`. Keep GM lines 2 s apart and under 129 bytes. `!pos` takes `x y z zone`.
- Packet taps: `reference_packet_tap.py --port <ref> install --direction c2s --ids <ids> --payload`. Kuluu `KULUU_TRACE_OUT_IDS=<ids>`.
- State paths are `pair_drive.py` paths: `menu_stack.top.label`, `menu_stack.open`, `cursor.row`, `chat`, `entities[name=X]...`.
- Record a `golden` only from the reference side: `pair_drive.py golden <name> --path <p> ...`.
- Restore: close menus, delete granted items (`!delitem`), restore offline rows from the snapshot, read back.

## Do not trial again (rows wait on a branch)

Rows on `implement-084c-stage39` cover these branches. Link them after the merge.

| Gap | Pending row | Left to trial |
| --- | --- | --- |
| Knockback shove of another actor (`kuluu-next-dwfc.7.10`) | combat "Knockback shove of another actor as seen by the player" | nothing |
| Commands menu with NPC, door, player (`kuluu-next-zdd.104`) | menus-level-2 "Enter on another player" and "NPC targeted" rows | door targeted; mounted |

## Third character

Only one case needs a third online character: the No.2 Link List seen by a Pearlsack holder against a Pearl holder (B2).
Launch it with `scripts/headless_partner.py`. All other steps need two characters or fewer.
B5 and D4 use an offline second name.

## Order

A: shared server, Southern San d'Oria (230), no linkshell or party. B: linkshell staged once. C: party staged once.
D: delivery and Mog House staged once. E: auction. F: local server holds.

## A. Shared server, no shared state (230)

### A1. Long and non-ASCII chat line (`kuluu-next-29v`), shared
- Start: `!pos 8.9 1.7 -33 230` for both (open floor by the auction counter).
- Inputs: from each client type the same `/say` line: 150 ASCII characters; then 40 kana; then `a`, `é`, `€`.
  Use `pair_drive.py text` then Enter. Unchecked: that both input paths accept non-ASCII from the driver.
- Compare: c2s `0x0B5` bytes, truncation point, `chat` on both sides. Golden `chat-long-line`, path `chat`.
- Expect: Kuluu sends kana as `?` (gap basis, commit 944e81ff9). Reference unknown.

### A2. Player name against an NPC name (`kuluu-next-fk50.87`), shared
- Start: Fulchia is at (158.522, -1.999, 164.928) (`npcs.yaml`). Watcher `!pos 158.5 -2 156 230`; partner `!pos 158.5 -2 162 230`.
- Inputs: camera behind the watcher, level, so the partner plate overlaps Fulchia's plate. No target, then target each.
- Compare: which name draws on top, in a capture. One frame per client per state.
- Expect (row "Two player nameplates that overlap on screen"): nearer on top for two players. NPC case unknown.

### A3. Remote name lettering in the pulse and depth ramp (`kuluu-next-r023`), shared
- Start: as A2 without Fulchia in frame. Enhanced HP bar off.
- Inputs: partner at 3, 10, 25 and 40 yalms; each untargeted and targeted (`/target <name>`). `--timing` on both launchers.
- Compare: cap height with `scripts/ink_metrics.py`, brightness over one pulse from a burst.
- Expect: unknown. `docs/nameplate-size-observations.json` covers only the own name and distant NPC names.

### A4. Remote clip rate under speed changes (`kuluu-next-fk50.21`), shared
- Start: West Ronfaure open ground, both `!pos 147 -49.7 116 100`.
- Inputs: the runner runs 5 s on a line past the watcher; then `!speed 75`, `!speed 25`; then toggle walk.
  Restore `!speed 0` (unchecked that 0 restores the base speed).
- Compare: watcher's stride frequency from a burst with `--timing`; the runner's `0x00D` speed bytes.
- Expect (row "Run animation stride rate follows movement speed changes", own actor): rate follows speed. Remote unknown.

### A5. Another player mounted after spawn (`kuluu-next-fk50.54`), shared
- Start: both in West Ronfaure as A4, both spawned and visible. `!addallmounts` on the rider.
- Inputs: rider `/mount Raptor`; watch 10 s; dismount (`!deleffect 252`); rider `!mount 2`; watch 10 s.
  Then the watcher does `!zone 230` and back, and records the respawned rider.
- Compare: rider, mount and name present, at once and after respawn. Watcher tap s2c `0x00D` payload (mask, byte 0x1F, dword 0x44).
- Golden `remote-mount-after-spawn`, path `entities[name=<rider>].model`.
- Expect: Kuluu draws at once. A 2026-12-26 trial note on `kuluu-next-f6s0.30.8` says a remote `/mount` model matched.
  A lead on `kuluu-next-fk50.54` says the reference draws nothing until respawn. Both need this run.

### A6. Re-entry draw delay (`kuluu-next-fk50.85`), shared
- Start: watcher in Southern San d'Oria near a zone line; departer beside it. Host unloaded (check load first).
- Inputs: departer `!zone 100`, then `!zone 230` to the same point. Second method: walk out and back. Three runs each.
- Compare: `0x00D` receipt time (watcher s2c tap) to the first frame that draws the departer.
- Expect (gap basis, 2026-11-30): reference shows the returner sooner than Kuluu under load. Unloaded case unknown.

### A7. Level-up cue on another character (`kuluu-next-zm81.6`), shared, `--sound`
- Start: both `!pos 147 -49.7 116 100`, partner 5 yalms to the watcher's left.
- Inputs: watcher camera at a first and a mirrored yaw; SE volume 100 then 50; partner `!givexp <enough to level> <name>`
  (run by a GM on the partner: `givexp <amount> (player)`).
- Compare: sound log gain (within 10 mB) and pan (within 1). Reference needs the sound log build;
  the Bead says the silent instrumented root `/Volumes/Kuluu/src/xi-ref-audio` is on the mini only (unchecked).
- Restore: restore the partner's level and exp rows from the snapshot.

### A8. Weapon Effect OFF on an observer (`kuluu-next-vxne.6.12`), shared with `lease.py acquire zone:100`
- Start: partner `!changejob NIN 99`, `!additem 20694` (Fermion Sword), equip it in the sub hand. Mob: `!mobhere <id>` unkillable,
  NO_MOVE (method of `docs/weapon-effect-paired-observations-implement-b978-w41-20261222.json`; mob id unchecked).
- Inputs: observer Config > Misc. 3 > Weapon Effect ON, watch the partner draw; set OFF; partner sheathes and draws again.
  Bring the partner into view by walking, never by a same-zone `!pos`.
- Compare: glow on the partner's blade, both observers. Golden `weapon-effect-observer`, path `config`.
- Expect (row "Weapon Effect OFF takes effect at the next draw", own weapon): no glow after the redraw. Remote unknown.

## B. Linkshell, staged once

Staging (offline rows, both characters, method of `docs/social-linkshell-moghouse-paired-observations-20261201.json`):
item 513 (Linkshell, ls id 5 `Surveyls`) on A, item 515 (Linkpearl) on B. Slot 16 is No.1, slot 17 is No.2.
Item 514 is the Pearlsack, 512 is the New Linkshell (`sql/item_basic.sql`). Unchecked: that ls id 5 still exists.

### B1. New Linkshell row dimming (`kuluu-next-qml0`), shared, one role plus swap
- Cases, each with item 512 in the inventory: (1) a shell in No.2 only; (2) Pearlsack 514 in No.1; (3) Linkpearl 515 in No.1.
- Inputs: Commands > Linkshell; put the cursor on the New Linkshell item; open its side menu. Do not confirm a creation.
- Compare: `menu_stack.top.label`, `cursor.row`, row dim state in a capture. Golden `newls-dim-<case>`.
- Expect (gap basis): matched only for a shell in No.1, where the row is dim. The other cases are unknown.

### B2. No.2 Link List member menu (`kuluu-next-mwmc.3.8`), shared
- Start: both wear the shell in No.2. A has 513, B has 515.
- Inputs: A: Linkshell > No.2 row > Link List > B > Enter; record rows; To Sack; reopen; To Pearl; reopen; Kick last.
  B: open the same on A and on self. Pearlsack-holder case against a pearl holder needs a third online member.
- Compare: menu rows, dim rows, c2s `0x071` and `0x077` bytes on both clients. Golden `ls2-member-menu`.
- Expect (row "Link List member menu rank matrix", No.1): owner sees Tell, To Sack or To Pearl, Kick. No.2 unknown;
  Kuluu offers only Tell (gap basis).
- Restore: Kick breaks the pearl. Restore items from the snapshot.

## C. Party, staged once

One invite: leader `/pcmd add <name>`, member `/join`. Disband with `/pcmd breakup` at the end.

### C1. Party frame job icon slot (`kuluu-next-ucg3.14`), shared
- Inputs: capture the party frame solo, then as leader, then as member (swap with `/pcmd leader <name>`).
  Then turn the job column off (unchecked: which Config option that is) and capture again.
- Compare: the slot content and position. `ink_metrics.py` for size.
- Expect: unknown in the reference. Kuluu draws placeholder text (`party_frame.rs`, gap basis).

### C2. Open Mog off visit (`kuluu-next-f6s0.24.20`), shared
- Start: in party. Host `!zone 230` and enters its Mog House, Open Mog off. Visitor `!pos 158.5 -2 162 230`, target Fulchia.
- Inputs: Enter; record the host list; Never mind.
  Second branch: set partyflag bit 0x200 on the host by SQL (method of `docs/mog-house-visit-check-implement-c399-w33-20261224.json`),
  pick the host.
- Compare: `chat`, `menu_stack.top.label`, host rows. Golden `mog-visit-closed`.
- Expect (`scripts/globals/moghouse.lua`): off gives no host row; the bit-only case prints the zone's MOG_HOUSE_NOT_OPEN text.

### C3. Monstrosity party name and model (`kuluu-next-f6s0.27.23.13`), shared
- Start: form the party first, both in jobs. Partner `!addallmonstrosity`, then `!monstrosity` (toggles MON in place).
- Inputs: watcher opens the party frame and Party > Member List; then frames the partner from front and side at 4 yalms.
- Compare: party name text, model, `entities[name=<partner>].model`. Golden `monstrosity-party`.
- Expect (record 2026-12-02): reference drew a small raptor-like model for Lapinion. Unchecked: that the party survives `!monstrosity`.
- Restore: `!monstrosity` again; check jobs.

### C4. Commands menu, door and mounted rows (`kuluu-next-zdd.104`), shared
- Start: San d'Oria door `_6e0` at (-294.124, -10.501, 103.0) (`npcs.yaml`): `!pos -292 -10.5 103 230` (unchecked stand point).
- Inputs: target the door, Enter and numpad minus. Then `!mount 2` and repeat with self, an NPC and the partner (`!pos` in an open zone).
- Compare: `menu_stack.levels`, row list, help. Golden `quick-menu-door`, `quick-menu-mounted`.
- Expect: unknown (`docs/quick-commands-observations.json` lists them as unobserved).
- Restore: `!deleffect 252`.

## D. Delivery and Mog House, staged once

Staging: offline, `chars.moghouse` = own id, zone 230 at 0,0,0 (method of the 2026-11-28 craft-commerce trial).
Open Mog Menu > Delivery Box. Tap c2s `0x04D` and s2c `0x04B`.

### D1. Packet order on open, failed Get and several parcels (`kuluu-next-bls`), shared
- Inputs: partner sends two items to the actor. Actor: Receive; take both; reopen.
  Failed Get: fill the inventory first (unchecked staging size), Get, then free a slot and Get again.
- Compare: packet order and inter-packet times, list contents. Golden `delivery-receive-order`, path `chat`.
- Expect (reference 2026-10-27, `feca21f`): Work and Check in one datagram, N Recv at 0.4 s. Kuluu order is read from code only.

### D2. Send gil clamp and second gil slot (`kuluu-next-f6s0.28.3`), shared
- Start: `!setgil 2000000`. Send to the partner's name.
- Inputs: slot 1 > gil > enter 1000001; record the value; then stage gil in slot 2; cancel everything; do not commit.
- Compare: entry value, staged rows, `chat`, gil after cancel. Golden `delivery-gil-clamp`.
- Expect: unknown clamp. Restore gil.

### D3. Alt, Rare and Ex badges on bazaar cards (`kuluu-next-f6s0.28.23`), shared
- Items: A Egg 1488 (flag 0x0010, Alt), Cesti 16385 (control). `!additem 1488 1`, `!additem 16385`.
- Inputs: seller sets a price on both (Set Prices, focus each); buyer: Check > View Wares, focus each. Swap roles.
- Compare: badge presence, order, position on both cards.
- Expect (row "Delivery detail card badge order"): Alt badge shown for flag 0x0010. Bazaar cards unknown.
  Unchecked: that A Egg can be priced. Ex items cannot be sold in a bazaar; a Rare, non-Ex sample item is not yet chosen.

### D4. Alt send to the same account (`kuluu-next-f6s0.28.23`), local server, `--why db`
- Why local: the recipient must be on the sender's account. Set it on the private database only:
  `synthetic_provider.py local N sql "UPDATE chars SET accid=<A accid> WHERE charid=<spare charid>"`. Unchecked: that no other table needs a change.
- Items: Wing Egg 117 (Ex, Rare) and A Egg 1488. Send box to the spare name; stage each; send; reopen and cancel one.
- Compare: row colour, acceptance, lines, both bags (SQL). Golden `delivery-alt-same-account`.
- Expect (`docs/item-badge-research-20261202.md`, static): an Alt item may go only to the same account. Reference unknown.

### D5. Recipient lookup sequencing (`kuluu-next-8k3`), local server, `--why other`, `fault_proxy.py`
- Why local: the reply is dropped through a private proxy.
- Inputs: (1) type a name, confirm, then at once a second name. (2) `fault_proxy.py ctl --blackhole s2c 8`, then confirm a name.
  Unchecked: how each client is pointed at the proxy ports.
- Compare: c2s order, texts, time to give up.
- Expect (commit e56ac4c): Kuluu keeps one request in flight, newest waiting wins, 5 s deadline. Reference unknown.

## E. Auction (shared server)

Counter 17719411 at (8.929, 1.699, -31.03): `!pos 8.9 1.7 -33 230`. `!setgil 100000` on both.

### E1. Open and Sales Status timing (`kuluu-next-maa`)
- Inputs: target Auction Counter > Enter; choose Sales Status. Three times. Tap c2s `0x04E`, s2c `0x04C`, and capture at `--timing`.
- Compare: request bytes, time from request to window.
- Expect (reference 2026-10-28): about 334 ms Open and 366 ms Sales Status; Kuluu opens at once.

### E2. Bid result lines with a paired item (`kuluu-next-56mk.17`)
- Start: seller `!additem 16385` and lists it at 100 gil.
- Inputs: buyer Bid > Weapons > Hand-to-Hand > Cesti; bid 50 (fails); bid 100 (succeeds). Seller relists; swap roles.
- Compare: both result lines in `chat`. Golden `ah-cesti-result`, path `chat`.
- Expect: the bid question keeps "pair of" in both (`kuluu-next-56mk.15`). Result lines unknown; Kuluu omits it.
- Restore: remove listings and items; restore gil.

### E3. Sort by Level and by Job (`kuluu-next-vl4f`)
- Inputs: Bid > Armor > Body > Sort > By Level; capture 40 rows; Back, Body again. Repeat with By Job.
- Compare: row order, ties, cursor row, order after re-entry. Golden `ah-sort-level`, `ah-sort-job`.
- Expect (row "By Resistance kept after Body re-entry"): order retained. Level and Job order unknown.

### E4. Second sort after a first (`kuluu-next-vl4f`)
- Inputs: Body > Sort > By Defense; then Sort > By Resistance; record rows; leave and re-enter.
- Expect (static reading on the Bead, 2026-12-26): reference appends keys; Kuluu replaces the key. Not observed.

### E5. Sort rows outside equipment (`kuluu-next-vl4f`)
- Inputs: Bid > Food > Sweets (or Materials) > Sort; record rows; toggle; compare order.
- Expect (same static reading): one on/off row in the reference, two rows in Kuluu. Not observed.

## F. Other local server holds

### F1. `/lsmes` months January to October (`kuluu-next-1yjl.83`), `--why db`
- Start: stage the shell of B on the private copy; set a message once from the game.
- Inputs: for each month:
  `local N sql "UPDATE linkshells SET messagetime=UNIX_TIMESTAMP('2026-01-15 12:00:00') WHERE linkshellid=5"`, then `/lsmes` in both.
- Compare: the date line. Golden `lsmes-month-<nn>`, path `chat`.
- Expect: Kuluu abbreviations are unverified (gap basis). Unchecked: that the map server reads the time again on each `/lsmes`.

### F2. Search comment reply held (`kuluu-next-zdd.7.4`), `--why other`
- Why local: the search server answer must be held for several seconds (`fault_proxy.py` TCP `delay_ms` on the search port; unchecked wiring).
- Inputs: partner sets a comment. `/sea`, Options on the partner; Escape before the answer. Repeat with a second `/sea` first.
- Compare: `chat`, whether and when the comment lines print.
- Expect: unknown in both clients.

### F3. Region search (`kuluu-next-zdd.110`), shared or local
- Inputs: Search > Area: pick a region with more than 14 zones; then Current Region while standing in a region that contains
  zone 156, 277 or 282 (unchecked: which regions those are).
- Compare: reference search-server request bytes and result rows. The map packet tap does not see the search server;
  use `fault_proxy.py` TCP or a capture (unchecked).
- Expect: Kuluu does not send these regions (gap basis).

### F4. Conquest map after a tally (`kuluu-next-zdd.23.12`), `--why db`
- Inputs: both `/rmap`, capture. Control: `!updateconquest 1` with no change. Then
  `local N sql "UPDATE conquest_system SET region_control=1 WHERE region_id=0"`, `!updateconquest 1`, reopen `/rmap`.
- Compare: lines, order, map tint and holder names.
- Expect (row "Conquest tally and regional control change lines"): the lines match. Map refresh unknown.
  Unchecked: that the server reloads the table on `!updateconquest`.

### F5. Auto-Translate Items sources (`kuluu-next-0x8c.9`), `--why other` (relogin in one process)
- Inputs: open the Items category; view an AH category; `!addtreasure <item>` into the pool; partner sends an item token in `/say`;
  reopen after each. Then `/logout`, log in again in the same process, reopen.
- Compare: names, order, duplicates. Golden `at-items-<source>`, path `menu_stack.levels`.
- Expect (`docs/auto-translate-items-research-20261202.md`): see that record; loot drop not observed.

### F6. Unity line colour on a fresh character (`kuluu-next-1yjl.73`)
- Needs a fresh account (`scripts/provision_trial_pair.py`) and both characters in one Unity
  (`char_profile.unity_leader`; unchecked). Unity chat filter OFF. Send `/unity` both ways; sample the line colour.
- Expect: pale yellow in both (2026-12-23). The Bead says to run it only with a paired `/unity` trial.

## Not ready

| Gap | State |
| --- | --- |
| Assist Mute notices 335 to 338 (`kuluu-next-1yjl.81`) | no reader is known; the owner Bead is the static trace. Run that research (reference-researcher) before any trial |

## Held by another session at writing

`kuluu-next-zdd.6` (Chg. Leader and Rmv. Member; Autogroup), `.dwfc.7.3` (remote rider plate), `.dwfc.5.11` (moving proxy),
`.f6s0.30.8` (mount models and idle). Check `bd show` again before use.

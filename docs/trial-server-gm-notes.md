# Trial server and GM notes

These notes cover the LSB trial server (`xi-trial`) and the lock server (`xi-survey`).
See [Kuluu hosts](hosts.md) for the services and [the synthetic provider](synthetic-provider.md) for the lock server.

## Contents

- [GM commands](#gm-commands)
- [Server time and weather](#server-time-and-weather)
- [Staging characters](#staging-characters)
- [Hazards](#hazards)
- [Delivery rows and the message viewer](#delivery-rows-and-the-message-viewer)
- [Scenarios](#scenarios)

## GM commands

- Move and re-zone survey characters with GM commands sent as chat. Do not shut clients down and restage.
  Commands live in `/server/scripts/commands` of `xi-trial-map-1`: `!pos x y z zone`, `!gotoname`, `!gotoid`, `!additem`, `!givegil`/`!setgil`,
  `!setcraftrank`, `!changejob`, `!addkeyitem`, `!homepoint`.
- `chars.gmlevel` is read at login, so set it before launch. Survey characters 9 and 10 have `gmlevel` 5 (was 0; set by `UPDATE` while offline,
  recorded in `artifacts/parity-survey-20261111/fixture-gmlevel-20261112.json`).
- The trial database `npc_list` has no rows for zone 231. Read NPC positions from the `-- !pos` notes in `/server/scripts/zones/<Zone>/npcs/*.lua`, or use `!gotoname`.
- `!delitem <itemid>` removes one whole stack. A second argument is read as a player name: `!delitem 4096 12` fails with `Player named 12 not found`.
  `!additem <id> <qty>` accepts a quantity.
- `!mount <id>` sets the Mounted effect only. LSB sets `m_mountId` in the `/mount` action alone, so other clients read mount index 0 and Kuluu draws the raptor. For a remote-view trial use `!addallmounts` and `/mount <name>`, and restore `chars.keyitems` afterwards.
- `!delkeyitem` removes ownership but leaves the key item's seen bit set in `chars.keyitems`.
  Save `hex(keyitems)` before `!addkeyitem`. Restore it with `update chars set keyitems=unhex(...)`. Seen for key item 1 on char 32.
- `!exec player:addTreasure(<item>)` on a solo character awards the item at once (`<name> obtains a ...`) and creates no treasure pool.
  Treasure pool, Cast Lot, and Pass trials need a party of at least two, or the full inventory below.
- With a full inventory, a solo character gets a treasure pool (checked 2026-12-24, kuluu-next-zqlo.30).
  Fill the last slot with `!additem`, then send `!addtreasure <item>`. The item stays in the pool.
  Open it from the self command menu (`f1`, Enter), row Treasure. Pass loses the item and empties the pool.

- Records of Eminence claim without injection (verified 2026-12-05): accept record 1 in the Objective List (Tutorial > Basics), then `!exec player:setEminenceProgress(1,1,1)`. The record reads 1/1 and the Current row opens `Receive rewards?`. `!delitem` and `delItem` refuse equipped items (`!exec player:unequipItem(slot)` first), and a deleted stack can leave its `char_inventory` row.

## Server time and weather

- `!addtime` needs `gmlevel` 5. It takes an offset in real seconds and resets any earlier offset.
  Offset seconds = `((target_vana_s - now_vana_s) mod 86400) / 25`. Restore with `!addtime 0`.
- Run `!addtime` only on the lock server: take the `server:lock` lease with the synthetic provider's `lock acquire`. Never run it on shared `xi-trial`.
  `lock release` also resets the database to baseline.
- `pair_drive.py`, `slash_line.py`, `burst_capture.py` and `cast_capture.py` now refuse these lines (and `!setweather`, `!weather`, `SetTimeOffset`, `setWeather`) when the client is on shared `xi-trial` or its server is unknown. Use `lock acquire --why time` or `--why weather`; `--allow-shared-world-state` overrides.
- `!setweather` and `!pos` work at `gmlevel` 1.

## Staging characters

- Mog House: edit offline. Set `chars.moghouse=<charid>` and `pos_zone=230` (S. San d'Oria) with pos `0,0,0`.
  The server answers the delivery box (`0x04D`) only there. Restore `pos_zone`, pos, and `moghouse=0` afterwards.
- The Mog House floor is bit `0x40` of `char_stats.mhflag`: set means 2F. Clear it while the character is logged out for a 1F check, and restore it.
- `chars.moghouse` holds the owner's character id. Stage it to the character's own id (Surveyref 9, Surveynat 10) for owner behaviour.
  Any other value puts the character in another person's Mog House.
- GM `!pos` warps and DB staging leave the sub-area boundary at 0. Indoor sub-area interiors (chocobo stables, guild shops, vendor rooms)
  then draw as barren grey shells in both the reference and Kuluu (`kuluu-next-fk50.32`).
  For indoor evidence, walk in across the sub-area line after arrival, or stage the `chars` row with the server's boundary for that room.
- Headgear: the Survey characters have "Display headgear" off. The server then sends head 0 in the look packets, so an equipped hat
  never draws in either client. Send `/displayhead on` in each client before a headgear trial, and `/displayhead off` after it
  (implement-08ef-w23, `kuluu-next-fk50.141`, 2026-12-19).

## Hazards

- Do not run `!exec player:masterJob()` on the shared server. It tripped the map inactivity watchdog and restarted `xi-trial-map-1` (2026-12-27).
  Set job points with `char_job_points` rows while the character is logged out.
- Do not stage flowerpot exdata and then Harvest on the shared server. A flowerpot staged with `!exec setExData({step=10,...})` after a crystal feed
  crashed `xi-trial-map-1` on harvest (SIGSEGV in `gardenutils::CalculateResults`, 2026-11-28).
  The map restarted in about a minute, but every map session on the server dropped. Use natural growth or an isolated server.
  Staging `step=4` and feeding a crystal did not crash.

## Scenarios

- Port Jeuno airship departures on `xi-trial` follow `unix_time mod 864`: Bastok 182.5, Kazham 384.5, San d'Oria 614.5, Windurst 830.5 s.
  Event `0x032` arrives about 0.3 s before the departing `0x00E`.
- Zone-in shows an Abyssea dialog that blocks the board event. Dismiss it (reference: Enter; Kuluu: `end_event`).

## Delivery rows and the message viewer

Surveyed 2026-12-03 (survey-5ef9-w34), read-only on `xi-trial`.

- `delivery_box` has no title or message column: `charid, charname, box, slot, itemid, itemsubid, quantity, extra, senderid, sender, received, sent`.
  The `xi_map` binary reads only these columns. The delivery slot text (see [delivery box 0x04B](delivery-box-0x04b.md)) shows the sender name and no title or body.
- `accounts_messages` (`accid, name, sender_accid, type, data, sent`) is empty. No `xi_map`, `xi_search`, `xi_connect` or `xi_world` string names it, and no Lua script does.
  No route fills the From/Title/Message viewer, so Title and Message cannot carry a dictionary term on LSB.
- The only reachable text is the sender name (`sender`, 15 characters). The static research masks Title and Message, not From, so a sender row tests nothing new.
  Use it only as a probe of the delivery slot text. Dictionary term from the earlier pair: `fuck` (masks to `????`).
- Probe (recipient is the paired worker's leased character, here char 9; use a free `slot` 0 to 7 of `box` 1 and keep the sender off any real character):

```sql
INSERT INTO delivery_box (charid, charname, box, slot, itemid, itemsubid, quantity, senderid, sender, received, sent)
VALUES (9, 'Surveyref', 1, 7, 4096, 0, 1, 0, 'fuck', 0, 0);
-- cleanup
DELETE FROM delivery_box WHERE charid = 9 AND box = 1 AND slot = 7 AND sender = 'fuck';
```

  Stage the Mog House first (see Staging characters). Check `SELECT slot FROM delivery_box WHERE charid = 9 AND box = 1` before choosing the slot.

## Player trade and party invite staging (kuluu-next-ra5h, verified 2026-12-05)

- A player trade opens a window only after both players offer. The partner targets the player and offers; the player targets the partner and offers back.
  The first offer prints `You offer to trade with <name>.` on the sender and `<name> wishes to trade with you.` on the receiver.
- Reference: `reference_trade.open_trade` (Commands, then Trade) on each client after control `target {index}`. The client sentinel in `state.target` never changes; read the target from a frame.
  The player index in the zone is 1024 for the first character in, 1025 for the second.
- Kuluu: `Tab` to take the partner as target, `menu`, `Down` 7 times, `Enter`, on each client. The agent `trade_request` command alone gave no window in the 2026-12-05 trial.
- Party invite: `scripts/slash_line.py <side> '/pcmd add <player>'` from the partner after the Commands menu is closed. The reference shows the invite as a line, with no window.
- Raise a K.O. player from the partner with `!raise <name>`. A K.O. reference refuses typed GM lines.
- A slot snapshot holds only the accounts that existed when the snapshot was taken, so lease a pair that exists there (`local N sql "SELECT id,login FROM accounts"`).

# Trial server and GM notes

These notes cover the LSB trial server (`xi-trial`) and the lock server (`xi-survey`).
See [Kuluu hosts](hosts.md) for the services and [the synthetic provider](synthetic-provider.md) for the lock server.

## Contents

- [GM commands](#gm-commands)
- [Server time and weather](#server-time-and-weather)
- [Staging characters](#staging-characters)
- [Hazards](#hazards)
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
- `!delkeyitem` removes ownership but leaves the key item's seen bit set in `chars.keyitems`.
  Save `hex(keyitems)` before `!addkeyitem`. Restore it with `update chars set keyitems=unhex(...)`. Seen for key item 1 on char 32.
- `!exec player:addTreasure(<item>)` on a solo character awards the item at once (`<name> obtains a ...`) and creates no treasure pool.
  Treasure pool, Cast Lot, and Pass trials need a party of at least two.

## Server time and weather

- `!addtime` needs `gmlevel` 5. It takes an offset in real seconds and resets any earlier offset.
  Offset seconds = `((target_vana_s - now_vana_s) mod 86400) / 25`. Restore with `!addtime 0`.
- Run `!addtime` only on the lock server: take the `server:lock` lease with the synthetic provider's `lock acquire`. Never run it on shared `xi-trial`.
  `lock release` also resets the database to baseline.
- `!setweather` and `!pos` work at `gmlevel` 1.

## Staging characters

- Mog House: edit offline. Set `chars.moghouse=<charid>` and `pos_zone=230` (S. San d'Oria) with pos `0,0,0`.
  The server answers the delivery box (`0x04D`) only there. Restore `pos_zone`, pos, and `moghouse=0` afterwards.
- `chars.moghouse` holds the owner's character id. Stage it to the character's own id (Surveyref 9, Surveynat 10) for owner behaviour.
  Any other value puts the character in another person's Mog House.
- GM `!pos` warps and DB staging leave the sub-area boundary at 0. Indoor sub-area interiors (chocobo stables, guild shops, vendor rooms)
  then draw as barren grey shells in both the reference and Kuluu (`kuluu-next-fk50.32`).
  For indoor evidence, walk in across the sub-area line after arrival, or stage the `chars` row with the server's boundary for that room.

## Hazards

- Do not stage flowerpot exdata and then Harvest on the shared server. A flowerpot staged with `!exec setExData({step=10,...})` after a crystal feed
  crashed `xi-trial-map-1` on harvest (SIGSEGV in `gardenutils::CalculateResults`, 2026-11-28).
  The map restarted in about a minute, but every map session on the server dropped. Use natural growth or an isolated server.
  Staging `step=4` and feeding a crystal did not crash.

## Scenarios

- Port Jeuno airship departures on `xi-trial` follow `unix_time mod 864`: Bastok 182.5, Kazham 384.5, San d'Oria 614.5, Windurst 830.5 s.
  Event `0x032` arrives about 0.3 s before the departing `0x00E`.
- Zone-in shows an Abyssea dialog that blocks the board event. Dismiss it (reference: Enter; Kuluu: `end_event`).

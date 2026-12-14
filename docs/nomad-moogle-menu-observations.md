# Nomad Moogle menu observations

Source: paired Mhaura trials recorded on kuluu-next-f6s0.24.17 (2026-11-29).
Reference pin 4cb22de, game 30261102_0, baseline profile, 1280x720.
Actors: Nomad Moogle 17797251/index131 and 17797252/index132 in Mhaura (249).

## Root menu (menu name mogext)

- The reference lists three rows: Storage, Delivery Box, Change Jobs.
- Six Down presses cycle Storage, Delivery Box, Change Jobs twice, so the list wraps.
- Kuluu showed the seven own-house rows. Gardening, Layout, Open Mog and Remodel are
  own-house rows only.

## Storage selector (menu name storage2)

- Rows: Mog Safe, Mog Safe 2, Mog Locker, Mog Satchel, Mog Sack, Mog Case,
  Mog Wardrobe, then Mog Wardrobe 2 through 8.
- There is no Storage row. Mog Safe is selected first and the help text matches the
  own-house selector.

## Deciding state

The same server packet (s2c 0x02E OPENMOGMENU) opens both menus. The client tells the
contexts apart by the Mog House cluster: no `myroom` (not inside a Mog House) means a
Nomad Moogle. Kuluu reads `ctx.mog.myroom` for the root menu and
`SceneSnapshot::self_in_mog_house()` for the selector.

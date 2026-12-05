# Odyssey Moogle Amplifier runsheet (survey-131d-n48, 2026-12-05)

Gap: "content: Odyssey: purchase and use a Moogle Amplifier and observe reinforcement points from one Gaol foray".
Bead: kuluu-next-f6s0.27.81. Status: route found by file research, NOT yet run.

## Why w46 showed no icon

- Status effect `moogle_amplifier` is id 629 (`vendor/server/data/status_effects.yaml`, flags `no_cancel`). The yaml has no icon field.
- The server sends status icons in 0x063 miscdata type 0x09 (`STATUS_ICONS`). It lists an effect only when `PEffect.GetIcon() != 0`.
- `addStatusEffectEx(effect, icon, power, tick, duration)` takes the icon as the second argument. w46 passed `0`, so the effect existed but sent no icon.
- The binding source (`src/map/lua`) is absent from the vendored tree. The argument order comes from LSB usage knowledge and is unverified here. Step 2 checks it.
- The effect id is below 768, the icon range limit noted in the yaml.
- Item 6608 `moogle_amplifier` is `-- TODO: Not implemented` in `sql/item_usable.sql`. No LSB script purchases or uses it. Purchase, use and Gaol points have no server provider.

## Staging (any zone; w46 used 261; each `!exec` line stays under 130 bytes)

1. `!exec player:addStatusEffectEx(629,629,1,0,600)` (47 bytes). Expect the reference status bar to show icon 629 for 600 s.
2. If no icon appears, try the plain form `!exec player:addStatusEffect(629,1,0,600)`. Then read `player:hasStatusEffect(629)` with `!exec player:printToPlayer(tostring(player:hasStatusEffect(629)))`.
3. If the effect applies but the icon is absent, inject a status icons packet. No fixture exists yet; add a 0x063 type 0x09 recipe to `scripts/synthetic-provider/registry.json` (size 200, type 9 at offset 4, u16 icons at offset 8, 0x7FFFFFFF timestamps at offset 72). Then `python3 scripts/synthetic_provider.py inject-command <fixture-id>`.
4. Remove with `!exec player:delStatusEffect(629)`.

## Paired steps

1. Stage the icon on Surveyref and Surveynat with step 1. Compare the icon, its position in the row and its timer text.
2. Record the reference icon art and tooltip name for 629. This covers the status-bar half only.
3. Purchase, use and "reinforcement points" need the Odyssey NPC menu and Gaol entry. These need a synthetic event or packet provider with reference-observed recipes. Collect them from the reference by opening the Odyssey NPC dialog in zone 247 or 272 on the local server. The gap stays open.

## Result

Gap `needs` key kept: only the icon half has a route, and it is unrun.

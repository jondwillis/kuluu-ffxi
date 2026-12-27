# Curator trade, Harvest costume looks, rename replies (survey-b64a-w70, 2026-12-27)

Beads: `kuluu-next-f6s0.28.33`, `f6s0.27.105`, `f6s0.32.12`, `f6s0.32.6`. No client has run sections 3 and 4.

## Common setup

- One local server serves sections 1 and 2. Put `BEADS_ACTOR=<actor>` before each command.
  `python3 scripts/synthetic_provider.py local any lock acquire --why overlay --zones 230,237 --from trial`
- Use the printed slot N and ports, the private `xs` accounts, and the baseline profile on both clients.
  `local N creds SOURCE OUT` makes a credential file. `local N place <char> <fixture>` needs the character offline.
- A lock hold mounts every overlay and stages every packet, so no `--settings` is needed.
- Label sections 1 and 2 `synthetic provider (not LSB-produced behaviour)`.
- Section 3 and 4 use `scripts/lobby_provider.py` on the shared trial relay. They write nothing to the database.

Run by survey-b64a-w77 2026-12-27: section 1, and section 2 for models 46 and 48.
See `docs/curator-costume-rename-paired-observations-survey-b64a-w77-20261227.json`.

## 1. Curator Moogle offers

Fixture `curator-moogle-talk-1061`. Metalworks (237), actor 17748199, index 231.
Stand with `local N place <char> curator-moogle-talk-1061` (91.84, -20.18, -12.8).

Recorded data: event 1061 (`ROM/21/46.DAT`) reads no start parameter and sends no update.
Its tables list 14 offers. Offer 1 is item 1449 + 897 for 5900. Offer 12 is 20665, 188, 4706, 4707, 4298 for 20655.
The overlay file holds all 14 offers.

Fixture choices, not retail facts: the server takes the items only when the trade equals one offer.
It prints the LSB `Obtained:` line and then dialog text 11537, `Pleasure doing business, kupo!`.
A trade that matches no offer starts event 1061 again. A full bag gets the LSB text 6446 and keeps the items.

Commands, typed in each client, 2 s apart:

1. `!exec player:changeContainerSize(0,10)` first (the copied bags are full), then `!additem 1449 3`, `!additem 897 3`, `!additem 930 1`.
   A trade uses up the items, so add the 930 again before step 1a.

Inputs, in order, in both clients. Target the actor, Commands > Trade, fill the slots, OK.

| Step | Trade | Expect | Compare |
| --- | --- | --- | --- |
| 1a | 897 x1 + 930 x1 (no offer; 1449+930 is offer 2, reward 5902) | event 1061 greeting and list; bag unchanged | lines, list, bag |
| 1b | 1449 x1 only | same | bag |
| 1c | 1449 x1 + 897 x1 | `Obtained:` shadescale talon, then 11537; both items gone | line order, speaker, bag |
| 1d | fill the bag, then 1449 x1 + 897 x1 | `You cannot obtain the ... Try trading again after sorting your inventory.` | line, bag unchanged |

For 1d, fill the bag after 1c: `!exec for i=1,player:getFreeSlotsCount() do player:addItem(4096) end`.
Check that no slot stays free before the trade.
With 40 items, drive the reference list by `menu_stack` rows; `reference_trade.py --slot` missed. Kuluu's route is Tab to the actor, then the same menu.

Goldens: `curator-trade-reward` (1c), `curator-trade-refusals` (1a, 1b, 1d).
Restore: `!exec player:delItem(5900,1)`, delete the added crystals, or release the hold.

## 2. Harvest Festival standard looks

Fixtures `harvest-costume-0x00e-{machielle-47,corua-50,phamelise-48,apairemant-46,pourette-49}`.
Southern San d'Oria (230). Each packet is s2c 0x00E, size 72, `SendFlg` 0x10, `look.size` 0, then the u16 model id.

| Stand (`!pos`) | Actors and positions | Inject lines |
| --- | --- | --- |
| `!pos 69.6 2 -2.2` | Apairemant (72.7, 2, -0.2), Phamelise (64.0, 2, -8.2) | `!inject synthetic/harvest-costume-0x00e-apairemant-46.bin`, `...-phamelise-48.bin` |
| `!pos 31 2 -10` | Pourette (33.3, 2, -12.9) | `...-pourette-49.bin` |
| `!pos -68 2 -5` | Machielle (-73.1, 2, -1.1), Corua (-64.2, 2, -8.7) | `...-machielle-47.bin`, `...-corua-50.bin` |

Steps at each stand, in both clients:

1. Wait for the NPCs, turn the camera to them, capture the normal look.
2. Type each inject line. Wait 5 s. Capture the same view.
3. Target each actor. Record name, nameplate, and Talk reply.

Seen: models 46 and 48 draw nothing in the reference. Stand at `!exec player:setPos(74.5,2,-2.5,128)` to see Apairemant and Phamelise past your character.
`synthetic_provider.py local N render <fixture> --set 50:u16=2361` makes a drawable control.

Compare: model drawn, size, facing, idle motion, name kept, target ring, any fade on the swap, weapons removed.
Read `entities[].look` in the state of both clients after the inject.
Golden: `harvest-costume-models`. Restore: zone out and back.

The server keeps its equipped look. A c2s 0x016 or a zone-in sends that look again.

### Open server question, same hold if time allows

`npc:setModelId(46)` on an equipped NPC writes `look.modelid`, which shares bytes with `face` and `race` (LSB `mmo.h`).
A static read says the wire then holds face 46, race 0 in an equipped look. survey-b64a-w57 recorded a normal equipped look.
To settle it, hold with `--settings harvest-festival-2005-settings`, capture the s2c 0x00E for 17719306, and record bytes 0x30-0x33.
Corua has a standard look in `npcs.yaml`, so the setting alone should already give it model 50.
A server that shows the costumes without injection must send `look.size` 0. No LSB Lua binding sets it on these NPCs.

## 3. Rename failure, code 305 (f6s0.32.12, case G)

The 2026-12-02 Kuluu run had no rename admission. Kuluu sent a select, not a 0x28, so it never reached the name entry.
The fixture now replies to 0x28 by the new name: `Takenname` 313, `Worlddown` 305, any other name OK.

```
BEADS_ACTOR=<actor> python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-f6s0.32.6
python3 scripts/lobby_provider.py run --fixture scripts/lobby-provider/rename-required.json \
  --listen 54310,54311,54312,54313 --log build/<actor>/lp.jsonl
```

Kuluu: `--server-ports 54310,54311,54312,54313`. Reference: `--server-ports 54310,54311,54312`.
Each client uses its own leased account with one real character. Stop if the lease says `held by`.

Sections 3 and 4 are one roster session. Run section 4 steps in order; step 4c is this case.

## 4. Rename submit (f6s0.32.6)

At the roster: Down to `Renameme`, Enter, Enter on OK of the notice. Type with `pair_drive.py text <NAME>`.
After each refusal, record the screen, then open the name entry again from where the client is.

| Step | Name | Expect | Compare |
| --- | --- | --- | --- |
| 4a | `Ab1`, then `A` | unknown; record whether a 0x28 reaches the log | box text, field state |
| 4b | `Takenname` | error 313 box | text, button, screen after OK |
| 4c | `Worlddown` | reference 2026-12-02: `Error code: FFXI-3305` box, OK, roster with the row highlighted | box, any FFXI-3115 second box, screen after OK |
| 4d | `Freshname` | OK; roster shows `Freshname` without the rename mark | roster name, color, order, cursor |
| 4e | select `Freshname`, log in | zone entry | prompts, zone-in |

The login in 4e uses the real character behind the row. The zone shows that character's real name, a provider limit.
Log lines: `"ev":"local","cmd":"0x28"` with `reply`, `code` and `name`. A `key_pad_timeout` or `key_drift` line voids 4e.
Goldens: `lobby-rename-refusals` (4a-4c), `lobby-rename-accepted` (4d, 4e).
Restore: stop both clients, stop the provider, release `proxy-port:54310`. A new provider run sets the flag again.

## Only a live run can show

- Section 1: that the overlay loads, `npcUtil.giveItem` and `showText` print as expected, and `addItem` fills every slot.
- Section 2: that each client applies a look-only update that changes an equipped actor to a standard model.
- Sections 3 and 4: the client boxes, the local name rules, and the login after a rename.

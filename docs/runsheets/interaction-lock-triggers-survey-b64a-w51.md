# Interaction pairs: other lock triggers and the cast and hold timer windows (kuluu-next-f6s0.72.34)

Desk research, survey-b64a-w51, 2026-12-27. No client was launched, so nothing here is observed.
Source: static read of the pinned recomp (`build/reference-november/generated`, FFXiMain.dll 30261102_0) and the LSB server source.
Addresses are evidence locators only.

## The lock predicate

`0x10087070`, polled by the window broadcaster (`0x10160530`, lock-begin bit `0x800`, lock-end bit `0x1000`).
The client is locked while any of these holds:

| Test | Source | Player-facing cause on the server |
| --- | --- | --- |
| global byte `0x10488ff8` | event start packets | playable events |
| own actor `+0x128` bit 15 | s2c 0x037 Flags1 bit 13 (`FreezeFlag`), handler `0x1009d0f0` | `player:setFreezeFlag`: opening a treasure chest or coffer (`scripts/globals/treasure.lua`), about 4 s |
| own actor `+0x12c` bit 13 | s2c 0x037 Flags1 bit 30 (`CharmFlag`) | charm (mob skills such as `charm.lua`) |
| status 6, 38-43, 50-53 (`0x100956f0`) | 0x037 server status | the old fishing states |
| status 56-62 (`0x10095750`) | 0x037 server status | current fishing |

The server sets no player to status 6, 38-43 or 50-53 in normal play.
`data/enums/animation.yaml` names them `fishing*`; player fishing in `src/map/utils/fishingutils.cpp` writes only the 56-62 values.
Only NPC scripts animate with the old values (`scripts/globals/npc_util.lua`), and `CCharEntity::isFishing` still accepts 50.
The one route found is the GM `!animation` command, which the client cannot tell from a server state.
Whether the retail service still sends them was not established.

## The two timer windows

- `casttime` (opened by `0x1012d5d0`): the progress bar for a cast or an item use.
  Callers: the actor action path `0x100b0a00` (spell casts), the item paths `0x1007ad70` (`/item`) and `0x101f1830` (Items menu), and `0x1022c9e0` (not identified).
  It fills over the given duration and hides itself when the time runs out.
- `holdtime` (opened by `0x1012de90`, only from the confirm-dialog class at `0x102128c0`): the bar of a hold-to-confirm dialog.
  The dialog opens it while the confirm key is held and closes it on release. The bar runs for 150 frame units (about 2.5 s; derived, not observed).
  Of all 73 dialog call sites read, only one passes hold mode: the second Yes/No that cancels a Records of Eminence objective with progress (`0x10233f80`, message 525).

Table rule: both windows stay at lock begin and close at lock end.

## Ordered inputs

Run each case on both clients. `!exec` runs as the sending character, so send it from each side. Keep 2 s between GM lines. Do not use `!godmode` for case B.
The delayed lines let the menu be open before the lock starts. Each line is under 129 bytes.

### A. Menu open, freeze flag starts (normal play: chest opening)

1. Town or field, standing. Send `!exec player:timer(8000,function(p) p:setFreezeFlag(true) end)`.
2. Open the main menu, then Items (a list with a submenu), before the 8 s pass.
3. After the lock starts, capture. Read the menu stack. Press the menu key once and capture again.
4. Send `!exec player:setFreezeFlag(false)`. Capture, then press the menu key and capture.

### B. Menu open, charm flag starts (normal play: mob charm)

1. Spawn and hold a weak mob near the pair (West Ronfaure hare, the recipe in the f6s0.72.34 notes). Its id is `ID`.
2. Send `!exec player:timer(8000,function(p) p:addStatusEffect(xi.effect.CHARM_I,0,0,10) GetMobByID(ID):charm(p) end)`.
3. Open the main menu before the 8 s pass. After the lock starts, capture and read the menu stack; press the menu key; capture.
4. The charm ends after 10 s. Capture, press the menu key and capture.
The `mob:charm` call on a player was read from source and not run.

### C. Menu open, old fishing status starts (injection only)

1. Send `!exec player:timer(8000,function(p) p:setAnimation(6) end)`, then open the main menu.
2. Capture and read the menu stack as in A. Send `!animation 0` to end.
3. Repeat with 38 and 50. One value from each range is enough: one test function covers 6, 38-43 and 50-53.

### D. Cast bar open when a lock ends

1. `!changejob WHM 75`, `!addspell 122` (Teleport-Holla, 20 s cast), full MP.
2. Send `!exec player:timer(6000,function(p) p:setFreezeFlag(true) end)`, then 2 s later the same with `10000` and `false`.
3. Cast `/ma "Teleport-Holla" <me>` at once.
4. Capture while locked (the bar is expected to stay) and 1 s after the unlock, with the cast still running.
5. The reference table says the bar closes at the unlock. Record whether the cast still completes.

Normal play: no path found. A chest needs a trade, which cannot start mid-cast, and a charm is expected to interrupt the cast (not checked).

### E. Hold bar open when a lock ends

1. Start a removable Records of Eminence objective and make one unit of progress. Open Quests, Records of Eminence, and go to its cancel dialog.
2. Answer Yes to the first dialog. The second dialog needs the confirm key held.
3. Send the delayed freeze (`timer(6000, ...true)` and `timer(7000, ...false)`) before you open the second dialog.
4. Hold Enter from just before the 6 s mark until after the 7 s mark. Capture during the lock and after it. Read whether the bar, the dialog and the objective survive.

The lock-begin rule closes the dialog (a general menu), so the bar may go with it. That is the question the case answers.
Normal play: only a server lock that lands inside a 2.5 s hold; none can be timed. A lock cannot be active first, because a locked client opens no menu.

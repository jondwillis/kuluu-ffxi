# Salvage and Trust battlefield routes (survey-5ef9-w14, 2026-12-03)

Beads: `kuluu-next-f6s0.27.79` (Salvage, owner `.27.73`) and `kuluu-next-f6s0.65` (Trust, owner `kuluu-next-f6s0.51`).
Source identity: Lua scripts and `data/zones/*/zone.yaml` read read-only from container `xi-trial-map-1` (`docker --context xi-trial exec`), `/server` at LSB git `73e015192696e3208d0e3af46215db8fc79fb49c` (2026-10-19).
Scripts are server behaviour evidence for staging only. They do not establish client behaviour. No client was launched and no server state changed.

## 1. Salvage: Zhayolm Remnants (instance 7300, zone 73)

### Why "nothing prints" after `!instance 7300`
- `!instance` has permission 1. It calls `player:createInstance(7300)`.
- The Remnants door `_20v` in Alzadaal Undersea Ruins is disabled on this image (its `xi.instance.onTrigger` call is commented out), so `!instance` is the only entry.
- Outside the entrance zone the player is placed at `0,0,0`. `zoneObject.onInstanceZoneIn` then moves the player to the entry position and calls `player:startEvent(101)`.
- `instanceObject.onEventFinish` for csid 101 sends two `messageSpecial` lines.
  The lines appear only when event 101 finishes. A trial that skipped or dismissed the event would see nothing.
- The instance tick (`onInstanceTimeUpdate`) sends countdown lines only near the end of the time limit (see 3).

### Entry route
- Staging: `!changejob RDM 75` (the entry script wants main level 65 or more).
  `!instance 7300` needs no key item and no `!zone`; the permit check is in `registryRequirements`, which `!instance` does not call.
- Time limit: `instance_list` row 7300 holds 100 minutes. Entry position 340,0,-592 (rot 192).

### Triggers, in order of cost
1. Entry lines (no extra staging): after `!instance 7300`, complete event 101.
   Zone text 7427 `You have 100 minutes (Earth time) to complete this mission.` then 7255 `You feel an incredible pressure bearing down on you...`.
  
2. Cell use (named post-entry trigger): `!additem 5365 1` (Incus Cell), then use the item.
   `xi.salvage.onCellItemUse` removes bits from the encumbrance effect and prints zone text 7232 (`CELL_OFFSET` + 0): `Main Weapon/Sub-Weapon restriction removed.`
   Other cells use offsets above 7232. Item ids run 5365 (Incus) to 5384 (Spissatus); 5367 is Cumulus (body).
   The use check needs the five Salvage effects (259 to 263: Encumbrance I, Obliviscence, Impairment, Omerta, Debilitation) on the player.
   `afterInstanceRegister` normally adds them. It is called by the server core, not by a Lua script I could read, so it is unproven for `!instance` entry.
   If the item says it cannot be used, stage the effect: `!addeffect 259 65535 6000`. Power 65535 has the bits the Incus Cell clears.
   Other effects: 260 (power 1), 261 (power 3), 262 (power 63), 263 (power 511).
3. Time-limit countdown: `setInstanceLastTimeUpdateMessage` sends zone text 7432 (`Time remaining: N minutes (Earth time).`) at 10 and 5 minutes left,
   and 7433 (`Time remaining: N seconds`) at 60, 30 and 10 seconds. This needs 90 real minutes to elapse. No GM command shortens the limit that was found. It is long but needs no lock.
   Expiry then runs `onInstanceFailure`: zone text 7428 `The mission has failed. Leaving area.` and cutscene 1, then a `setPos` to Alzadaal (-580,0,-433).
   Alternative failure trigger: `!exec player:getInstance():fail()` (permission 4 chars only; survey chars 9 and 10 have gmlevel 5) gives 7428 at once.
4. Floor transfer: the floor-1 trigger areas are at (420,-340), (420,-500), (260,-500) and (260,-340), radius 4.
   `onTriggerAreaEnter` starts event 200 to 203 only when instance var `stageComplete` equals the stage. Stage starts at 1, so stage it:
   `!exec player:getInstance():setLocalVar('stageComplete',1)`, then walk into area 1 (`!pos 420 0 -340 73`, `!pos` is within the instance zone).
   Before completion the same step prints zone text 7448 `The device doesn't respond...` once per entry (named trigger for the unstaged case).
   After the cutscene option, `xi.salvage.teleportGroup` and `spawnGroup` run. Floor 2 adds the Socket and Slot NPCs.
   Socket `onTrigger` prints 7454 `You hear a ragged sighing from beneath the floor...`; Slot prints 7455 `You hear a scuttering sound...`.
   The `!exec setProgress(15)` form in the older note is a Nyzul Isle form. It does nothing here. Use `stageComplete`.
   `!exec` inside the instance is unverified for `getInstance()` use; try it on one character.

### Named trigger for the Bead
Cell use: `!additem 5365 1` then use it, expecting zone text 7232.
Fallback with the same server stage (no cells or items): step into floor trigger area 1 before `stageComplete` is set, expecting 7448.

### Capture list
- Chat log lines (zone text ids 7427, 7255, 7232, 7448, 7428), status icons 259 to 263, temp item `Cage of Z. Remnants Fireflies` in the temporary items list, party/HUD counter if any.
- Both clients, same lines, same order. Record the raw message ids from the packet log. The script names zone text ids only, not opcodes.

### Cleanup
`!zone 230`. An instance also ends by the limit. Remove items: `!delitem 5365`. Effects expire in 6000 s or on zone-out. Keep the permit-free character as is.
Restore job with `!changejob` to the saved value from the before-dump.

### Classification
Entry, cell use, `7448` and Socket/Slot lines are shared-server work: they touch only the leased pair. The 100-minute expiry is also per-player (instances are per player) but occupies the pair for 100 minutes.
No lock needed. `!addtime` is never needed. Confirm the instance is per player before running two clients at once.

### Open questions
- Does `!instance 7300` run `afterInstanceRegister` (effects and fireflies)? Check the status bar after entry. Stage with `!addeffect` if not.
- Is event 101 sent to both clients on `!instance` entry? The earlier "nothing prints" report says it did not print.

## 2. Trust: Waughroon Shrine, Beyond Infinity (battlefield 21, zone 144)

### Findings
- Trust summon on the trial image works in trust zones: `zz81` (2026-12-02) shows Shantotto II called in West Ronfaure (cast line, arrival speech, `/refa all` farewell line).
  Cities refuse (`You cannot call forth alter egos here.`, `tr1`).
- Trust permission comes from `data/zones/<zone>/zone.yaml` `misc: [... trust ...]`. Waughroon Shrine, Horlais Peak, Balgas Dais, Boneyard Gully, Ghelsba Outpost, Full Moon Fountain, Talacca Cove and Chamber of Oracles have `trust`.
- `allowTrusts = true` on Beyond Infinity (Waughroon Shrine, Horlais Peak, Balgas Dais, QuBia Arena). Only two battlefields set `allowTrusts = false`: `Spire_of_Dem/you_are_what_you_eat` and `Spire_of_Vahzl/pulling_the_plug`.
- No Lua script dismisses trusts on battlefield entry. `globals/battlefield.lua` reads `allowTrusts` only in the trust cast check. The dismissal on entry is therefore not shown by the scripts (likely server core). It is open and needs live observation, not a script citation.
  Check this with one run: call a Trust, enter, and watch for the dismissal line and the despawn.
- Mission battlefields (Ghelsba Outpost, Boneyard Gully) need mission state. Beyond Infinity needs a quest and one key item, so it is the cheapest GM-staged route.

### Route: Beyond Infinity, Waughroon Shrine (outdoor-type dungeon zone 144)
- Entry NPC `BC_Entrance` ("Burning Circle") at -339.6, 104.3, -260.3 (zone 144). Script `battlefields/Waughroon_Shrine/beyond_infinity.lua`, `index = 21`, 10-minute limit, max 6 players, level cap = max level.
- Requirements: Jeuno quest `BEYOND_INFINITY` (log 3, quest 137) accepted, and key item `SOUL_GEM_CLASP` (2053) held by the initiator.
  Quest: `!exec player:addQuest(3,137)`. Key item: `!addkeyitem 2053`. Both unverified on this image until run once.
- Staging lines (each at most 130 bytes, 2 s apart):
  1. `!changejob WAR 75`
  2. `!addalltrusts` (or `!addspell` for one trust; the tr1 run used all trusts)
  3. `!addkeyitem 2053`
  4. `!exec player:addQuest(3,137)`
  5. `!zone 144` (or `!pos -345 104 -260 144`)
- Inputs: in the zone, `/ma "Shantotto" <me>` (cast line, model, party row). Walk to the Burning Circle at the position above, trigger it, pick Beyond Infinity, confirm.
- Expected: `SOUL_GEM_REACTS` zone text 7731 (`The Soul Gem Clasp reacts to the Soul Gem...`), then battlefield entry. Trust dismissal line and model despawn are the capture target.
- If the Burning Circle shows no Beyond Infinity entry, check the quest status first. Also check zone text for a failed requirement.
- Fallback route if the quest staging fails: Horlais Peak (`!zone 139`) Beyond Infinity (same KI and quest, `index` differs) or the Balgas Dais entry.

### Capture list
Both clients: cast line and Trust model, party list rows, Burning Circle menu, entry frames, the dismissal chat lines, party list after entry, model absence, plus the trust count after exit.
Log raw message ids for the dismissal lines.

### Cleanup
`!delkeyitem 2053` leaves the seen bit set in `chars.keyitems` (see the GM notes). Save `hex(keyitems)` first.
Quest rows: save `chars.quests` before and restore it. Leave the zone with `!zone 230`. Dismiss Trusts with `/refa all`. Restore job and spells (`char_spells` count) from the before-dump.

### Classification
Shared-server work on the leased pair. No server-wide effect. `!addalltrusts`, `!addkeyitem` and `!exec` touch only the leased characters.
The win fight is not needed. Leave through the Burning Circle exit or let the 10-minute limit pass.

### Open questions
- Whether dismissal on entry exists for this battlefield on the server (not in scripts).
- Whether `!exec player:addQuest(3,137)` is the right call (if it fails use the Nomad Moogle route in Ru'Lude Gardens, `!pos 10 1.4 121.9 243`).
- Party size: Trusts count against the 6-player limit via `xi.trust.checkBattlefieldTrustCount`.

# Interaction pairs (desk list)

Bead: kuluu-next-f6s0.72. Status: desk list, plus a reference-derived matrix (2026-12-12). No parity row moves in this file.

Method: pairs come from the census view that features are trialed one at a time.
Each pair joins a state A (menu, cast, event, trade) with an interrupt B (death, zone, range, input).
Priority: P-high means the pair touches common play and many rows. All child Beads are filed at P2; the Priority column is the desk order inside that. Existing Beads are mapped where they cover part of a pair.

## Top pairs (child Beads filed, survey-request)

| Bead | Pair | Priority | Related rows or Beads |
|---|---|---|---|
| kuluu-next-f6s0.72.1 | Menu or Magic list opened during Casting Time | high | 7m8.9.18.8 |
| kuluu-next-f6s0.72.2 | Movement or command input during Casting Time | high | 7m8.9.18.8 |
| kuluu-next-f6s0.72.3 | Target dies with command or target menu open | high | f6s0.19.5 |
| kuluu-next-f6s0.72.4 | Zone line crossed with a menu open | high | 56mk.6 (auction bid at zone), f6s0.37.2 (follow cancel on warp; loose overlap) |
| kuluu-next-f6s0.72.5 | Chat input and log during event cutscene | high | f6s0.18.22, f6s0.18.28 |
| kuluu-next-f6s0.72.6 | Inventory full on treasure pool lot or drop | medium | 0x8c.2, f6s0.24.1.2 |
| kuluu-next-f6s0.72.7 | K.O. with menus open, raise prompt | medium | f6s0.20.2 |
| kuluu-next-f6s0.72.8 | Shop or trade window with range loss or aggro | medium | 18or, 56mk.6 |

## Further candidates (not filed, limit of eight)

Pairs already covered by an existing Bead, so no new Bead:
- Synthesis interrupted by attack: zdd.23.5.9.
- Fishing Enter or Esc during bite wait: dwfc.2.4. Fishing result status mid-fight: f6s0.29.20.
- Trade cancelled returns to world: 18or.

Uncovered pairs for later filing:
- Auction bid in flight at zone change (56mk.6 is open but untrialed).
- Weather or time change during a cutscene.
- Party invite prompt arriving during an event or synthesis.
- Tell received while chat entry is open or during full-screen log.
- Mount or chocobo dismount on zone or on aggro.
- Fishing rod cast and then zone or menu open.
- Equipment change during Casting Time or while engaged.
- Config menu open during combat (effects scope, vxne.4.2).
- Camera first-person with menu open (lg9.5).
- Level up or Lost-job prompt during an open menu.
- Linkshell or party message during Records of Eminence menu.
- Bazaar sale while viewing own bazaar and while zoning.
- Death during an event or cutscene start.
- Disconnect or lag with a pending event update (f6s0.18.28).

## Next check

Run each child Bead as a paired trial (reference then Kuluu) on one fixture, and record the result on that Bead.

## Filed gaps (2026-12-04)

Seven pairs have an open census gap owned by the pair Bead. Branches that an existing gap scores stay with that gap.

| Bead | Census gap |
|---|---|
| kuluu-next-f6s0.72.1 | combat: Interaction pair: main menu or Magic list opened during Casting Time (gauge, cast outcome and menu stack) |
| kuluu-next-f6s0.72.2 | combat: Interaction pair: turning in place or using a command during Casting Time (interrupt line, gauge teardown and recast) |
| kuluu-next-f6s0.72.3 | targeting: Interaction pair: engaged target dies while the command menu or a spell target prompt is open (menu closure, cursor, lock and disengage) |
| kuluu-next-f6s0.72.4 | zone: Interaction pair: zone line or warp crossed with the main menu, item list and a submenu open (menu stack, focus and HUD after arrival) |
| kuluu-next-f6s0.72.5 | chat: Interaction pair: chat entry, sent line, log scroll and menu keys during a playable event (inputs consumed and cancel binding) |
| kuluu-next-f6s0.72.7 | combat: Interaction pair: K.O. with the main menu, equipment or item list open, or a window pending (menu closure and rows allowed while K.O.) |
| kuluu-next-f6s0.72.8 | vendor: Interaction pair: NPC shop window, or a player trade, open when the player walks out of range or is attacked (forced close, line and world return) |
| kuluu-next-f6s0.72.6 | Not filed. The scored gap "items: Full inventory: Treasure Pool result for a winning recipient with no free slot" and its rows cover the pair. |

The [discovery audit](../feature-census-discovery-audit.json) surface `interaction-pairs` links each of the 13 later candidates to its filed gap (below). Disconnect or lag is excluded as platform behaviour.

## Later pairs filed (2026-12-08)

The 13 later candidates each have an open census gap (fixture_group `interaction-pairs`, provider `lsb`). All are reachable on a local LSB server. No pair is trialled, and no scorecard row is added.
The zone-line branches of the mount and fishing pairs stay with the scored rows named in each gap.
The lost-job prompt has no known local trigger and stays an unpaired branch of the level-up gap.

| Owner | Census gap |
|---|---|
| kuluu-next-56mk.6 | auction: Interaction pair: auction bid result arriving after the screen closes by range or zone |
| kuluu-next-f6s0.72.16 | equipment: equipment changed during Casting Time or while engaged |
| kuluu-next-f6s0.72.16 | config: Config menu opened and a setting changed while engaged |
| kuluu-next-f6s0.72.16 | movement: first-person camera with the main menu open |
| kuluu-next-f6s0.72.16 | combat: level-up arriving while the main menu or Item list is open |
| kuluu-next-f6s0.72.17 | world-render: server-pushed weather change while a playable event runs |
| kuluu-next-f6s0.72.17 | party: party invite prompt arriving during a playable event or a synthesis |
| kuluu-next-f6s0.72.17 | combat: K.O. arriving at the start of a playable event |
| kuluu-next-f6s0.72.18 | chat: tell received while the chat line holds a draft or the full-screen log is open |
| kuluu-next-f6s0.72.18 | quests-roe: party or linkshell line arriving while the Records of Eminence menu is open |
| kuluu-next-f6s0.72.19 | bazaar: bazaar sale while the seller views their own bazaar and while the seller zones |
| kuluu-next-f6s0.72.20 | transport: mounted player attacked by a mob |
| kuluu-next-f6s0.72.20 | craft: main menu or Item list opened while the fishing rod is cast |

## Reference-derived matrix (2026-12-12)

Desk research by implement-c262-w20, with no client launched. Identity: FFXiMain.dll 30261102_0, recomp 4cb22de, read as evidence only.
Machine-readable record: [interaction-pairs.json](interaction-pairs.json). The discovery audit lists each pair as `pair.ref.*`.

Method: the reference keeps a window registration table of 373 entries, each with two flag words.
On each interrupt, one broadcast routine passes a bit to every window handler.
It then closes or opens each window by its flags. The JSON records each bit's trigger and rule, and each window's class.

Interrupts:

- Lock begin: event start, fishing (own status 56-62), K.O. window open, two s2c 0x037 flag bits, and statuses 6, 38-43 and 50-53.
- Lock end: the lock predicate turns false, for example at event end.
- Engage and disengage: own status enters or leaves 1. Engage is skipped while a lock holds.
- Target lost: the target is gone, has status 2 or 3, or is over 50.0 distance.
- Zone change or logout, arrival in a zone, and return to the lobby.

Window classes (count):

- General menus (259): close at lock begin, engage, zone change and lobby return.
- Persistent (32): chat line, map, linkshell and list windows. They close only at zone change and lobby return.
- HUD (7): close at zone change and reopen at arrival.
- Battle gauge and the two engaged command menus: close at lock begin and disengage, open at engage.
- Target window: opens at engage. It closes at lock begin unless an unidentified flag is set.
- Target-select prompts and NPC trade (4), and the spell target prompt: close at target lost. The spell target prompt also closes at disengage.
- Item information (3): also close at lock end.
- Global (9), and cast and hold timers (2): close at zone change. The timers also close at lock end.
- Lobby windows (51) and one dummy window: excluded.

Result: 19 pairs. 5 observed, 7 gap, 3 shared mechanism, 1 excluded and 3 unresolved.

### Filed gaps (owner kuluu-next-f6s0.72.33)

| Family | Census gap |
|---|---|
| ui | a playable event or fishing begins while the main menu, a list or the engaged command menu is open |
| combat | engagement begins from a typed /attack or a macro while the main menu, Item list or a shop window is open |
| targeting | target despawns or goes beyond 50 yalms while the spell or ability target prompt or the NPC trade window is open |
| map | Full Map open when K.O., engagement or a playable event begins |
| items | item information window open when a playable event or fishing lock ends |

### Limits

- Contradiction: the table keeps the map at lock begin, but artifacts/yxn4.35-c7a1 shows the map closes at `!cs 324`. map0 has no custom handler. The closing path is untraced. The map gap decides by observation.
- 45 window handler tables override the default broadcast handler. Their extra reactions are not traced (`pair.ref.window-handlers`, unresolved).
- Lock statuses 6, 38-43 and 50-53 and the two s2c 0x037 flag bits have no identified player-facing state (unresolved).
- The cast and hold timer windows are not identified (unresolved). handover as NPC trade is medium confidence. chatctrl is not identified.
- Kuluu by code: K.O. closes every window except chat (`close_windows_on_ko`). The table keeps persistent windows, such as the map, at K.O. The map gap checks this.

### Next check

Run kuluu-next-f6s0.72.33 as a paired trial on a local LSB server. Start with the map gap: open the map, then K.O. (`!hp 0`), then engage, on the reference and then Kuluu.

### Map gap paired trial (2026-12-12, implement-c262-w23)

Local LSB slot 1, Valkurm Dunes, reference then Kuluu. Frames: build/implement-c262-w23/f (not in Git).

- K.O. (`!hp 0`) with the Full Map open: the reference closes the map (menu stack is `dead` only). Kuluu also closes it. Matched.
  This settles the contradiction above: the map closes at K.O. in the reference, so the table reading for persistent windows is wrong for map0.
- Engage with the Full Map open: the reference closes the map and shows the engaged command menu (`playermo`). Kuluu keeps the map open. Different, needs-fix, kuluu-next-rvly.40.
  Kuluu cannot open the chat line while the map is open, so a typed `/attack` is unreachable there. The engage was driven by the agent `engage` command.
- Event start (`!cs 324`) with the map open: both close the map and hide the HUD and chat box. Matched.
- Not yet run: ui, combat, targeting and items gaps. The local DB has no Forest Hare rows in zone 103, so `synmob --zone 103 --model 268` stood in.

### ui and combat pairs (2026-12-12, implement-c262-w23, local LSB slot 0)

- Main menu open at event start (`!cs 324`): both close it. Matched (menus family). `!release` ends the event lock on both clients.
- Main menu open at engage: the reference replaces it with the engaged command menu (`playermo`). Kuluu keeps the Commands menu open. Different, needs-fix, kuluu-next-ptu4.30.
- Not run: lists and the engaged command menu at event start, fishing start, the targeting prompts at target loss, and item information at event end.
  The reference cannot leave the engaged menu with Escape, so targeting needs a `/attackoff` injection first. Kuluu cannot type a slash line while a menu is open.

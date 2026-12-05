# Interaction pairs (desk list)

Bead: kuluu-next-f6s0.72. Status: desk list only. No pair here is trialed, and no parity row moves.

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

The [discovery audit](../feature-census-discovery-audit.json) surface `interaction-pairs` lists the 13 later candidates as unresolved with owner kuluu-next-f6s0.72. Disconnect or lag is excluded as platform behaviour.

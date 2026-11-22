# Map ownership (NO MAP)

Bead: kuluu-next-rvly.2.

## Identity

- Reference: pin `4cb22de`, game `30261102_0`, baseline profile, 1280x720.
- Source: survey `g4` pair `nomap_65010.png` and `hasmap_65045.png` (artifacts/parity-survey-61fc/g4).
- Scenario: Garlaige Citadel (zone 200), without and with key item 402.

## Observed rule

1. The zone-map row under the player names a map key item (`ZoneMapRecord::key_item`; 402 for Garlaige).
2. Without that key item, opening the Map window prints `You do not possess a map of <zone>.` in the log.
3. The window shows a blank parchment with a faint NO MAP stamp. The player marker, the grid label and the command panel still show.
4. With the key item the map draws.

## Data

- The line is entry 7 of the client format table (`ROM/165/73.DAT`, file id 55649), `You do not possess a map of %s.`.
- It prints in chat mode 121 (docs/command-feedback-observations.json, `/map zzz` in Bastok Markets).
- Entry 7 was read on the November install. Other builds print nothing.

## Kuluu

- `MapOwnership` (kuluu-render `minimap::retail`) derives from `CurrentMapCell` and the session key items.
- `MapOwnershipNoticePlugin` (kuluu `view_native::map_ownership_notice`) words the log line through `CommandFeedback`.
- The stamp is Kuluu-owned UI (border box and live text), not a reference bitmap.

## Open

- A zone with no table row, and the Change Map preview of a zone the player lacks, are not gated.
- The reference stamp tilts and shows faint grid lines. Kuluu draws a flat stamp.

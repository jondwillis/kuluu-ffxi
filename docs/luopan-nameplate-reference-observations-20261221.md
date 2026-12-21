# Luopan overhead name: reference observations (2026-12-21)

Scope: whether the reference draws a world nameplate over a Geomancer's Luopan, and which fact decides it.
Bead: kuluu-next-ptu4.1. Scorecard row: pets "Geo-Fury: world nameplates on own and peer Luopans".

## Identities

- Reference pin 4cb22de (xi-on-anything), game 30261102_0, baseline profile, 1280x720.
- Static evidence: generated asm comments of the pinned recompilation (generated/all). No code is copied into Kuluu.
- Live evidence: survey-61fc w11, 2026-11-14 (artifacts/parity-survey-61fc/w11/notes.md, pairs/geo03.png and c-geo02n.png).
  Two GEO99/WHM49 characters in West Ronfaure, 8 yalms apart, each casting Geo-Fury on self.
- Server contract: LSB `CalculateLuopanStats` (build/lsb-server src/map/utils/petutils.cpp) sends the Luopan with
  entity flags 0x8B and namevis 0, so no server flag hides the name.

## Observation

1. Live, w11: the reference draws no nameplate over its own Luopan or over the peer's Luopan.
   It draws the names of both casters and of ordinary mobs in the same frames.
2. Static: the overhead name draw (VA 0x100d0510) returns before it draws when the actor's entity passes the
   predicate at VA 0x10098320. That predicate is true when the entity model id (entity+0xFC) is in 0xB22..=0xB31.
3. Models 2850..2865 (0xB22..0xB31) are the 16 Luopan models: elements fire..dark for the caster's side, then the
   same eight for the enemy side (DAT files 53145..53160).
4. The predicate tests no entity kind, owner or server flag. The rule is the same for the owner and for every observer.
5. The object-model table at VA 0x10098180 is a different predicate. The target test at VA 0x10098210 calls it, and
   that test does not call the Luopan predicate. So the Luopan keeps its targeting; only the overhead name is withheld.
6. The second caller of the Luopan predicate (VA 0x10203fe7) is on a UI path. The Luopan pet gauge is a separate row.

## Kuluu contract

- `kuluu_render_core::nameplate_locator::model_is_luopan` selects models 2850..=2865 for the three model look kinds.
- Both overhead-name paths (the world billboard and the screen-space label) withhold the name for those models.
- The target panel and the target gauge keep using the object-model table only.

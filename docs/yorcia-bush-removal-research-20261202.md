# Yorcia Weald bush removal: site research (gap 496)

Worker: survey-e1c4-zz40, 2026-12-02. Owner Bead: kuluu-next-fk50.45.
Static and web research only. No client was launched.

## Result

No exact former bush site is known. Two coarse leads exist (I-7 and K-9).
Neither lead has coordinates. A paired traversal cannot be targeted from them.

## Sources tried

| Source | What it supports | Class |
| --- | --- | --- |
| https://www.playonline.com/ff11eu/topics/backnumber/202508/development.html | 12 Aug 2025 update: "removal of obstacles (bushes) from Yorcia Weald". No sites. | official |
| https://forum.square-enix.com/ffxi/threads/63174 | "Someone has sprayed herbicide in Yorcia Weald, causing some obstacles (bushes) to die off." No sites. | official forum |
| https://www.bg-wiki.com/ffxi/Yorcia_Weald | Footnote: "All of these bushes were removed in August 2025." Ergon Locus table: Bryophitic Boulder (I-7) was behind a Timed Bush. Overgrown Grove (K-9) was behind a Timed Bush and a Colonization Reive. | community lead |
| https://www.bg-wiki.com/ffxi/Talk:No_Mercy_for_the_Wicked | A bush blocked a path except 21:00-03:00, at 61% colonization. Probably removed by the Aug 2025 update. No grid square. | community lead |
| https://www.mognetcentral.com/threads/final-fantasy-xi-august-2025-update-increases-beseiged-beastman-level-cap-nerfs-yorcia-weald-bushes.22087 | Fetch returned 404. Search snippet only. | not read |
| Japanese PlayOnline notes, YouTube, pre-update screenshots | Not reached. web.archive.org is blocked for this tool. Search found no JP page. | not tried or failed |

## Static data check

Install: `installs/retail` (game 30261102_0, post-update).
Command: `collision-triangles 263 <install>`, then `scripts/collision_obstacles.py 263 --max-radius 6 --triangles ...`.
Dumps stay in scratchpad/zz40/ (not committed). The cargo wrapper printed a "sources changed" provenance warning and exit 2. The dump was complete (612472 triangles).

- Collision extent: x -682..520, z -498..525.
- 19 convex vertical obstacle candidates, radius 2.65 to 3.35.
- 14 candidates share one shape: radius 2.65, height 4.65, y -2.92..1.74. They sit on a regular lattice (for example (1.78,-450.99), (50.99,-438.22), (361.78,-410.99)). They look like repeated scenery pieces, not bushes.
- 4 candidates are small and low (height 2.27 to 2.61, radius 2.8 to 3.35): (-468.44,-48.63), (-526.19,-77.5), (-525.68,-58.93), and (-88.04,-241.64). These are the only bush-sized solids.
- No MMB model names were mapped to "bush". Model naming was not checked.
- I could not convert the I-7 and K-9 grid squares to zone x/z. No zone 263 map transform exists in the repo. So no candidate is tied to a lead.

This does not confirm removal. It shows only that current geometry has few bush-sized solids.

## Paired traversal plan

Not possible for named sites. Interim plan, only if a human wants site-style trials:

1. Obtain the zone 263 map offset and scale from a map DAT, or read the player position at the I-7 and K-9 boulders on the reference client. Then convert both squares to x/z.
2. For each square, pick the nearest candidate above. Use the `walk_in` start from `scratchpad/zz40/obst.json` (for example start (-516.98, 0.0, -77.5), rotation 118).
3. Walk a straight 8-yalm path through the point. Use a fixed third-person camera at the same heading.
4. Capture on both clients: final position (collision stop or pass), and a frame of the view down the path.

## Recommendation

Score gap 496 by a generic traversal through current geometry, not a site-specific route.
Both clients read the same post-update DAT, so the removal needs no client logic.
Use the existing generic collision-parity trial (the h38 recipe: three 8-yalm paths at the listed small solids and at the I-7 and K-9 boulder areas). Mark the row `intentional`-free and class it as a matched data path if both clients agree. Keep the former-site wording as a note that no site is recoverable without a pre-August-2025 DAT.

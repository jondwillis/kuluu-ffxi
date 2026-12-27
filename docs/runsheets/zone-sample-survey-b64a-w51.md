# Stratified zone sample runsheet (kuluu-next-f6s0.73)

Desk research, survey-b64a-w51, 2026-12-27. Nothing here was run in a client.
The script is `docs/runsheet-scripts/zone-sample-survey-b64a-w51.jsonl` (30 zones).
It covers gap `zone: Stratified zone sample: arrival frame, sky and weather, and music in one zone per expansion and region type (20 to 30 zones)`.

Left out, because a scorecard row already pairs an arrival there: 3, 53, 100, 101, 220, 230, 231, 235, 249, 285, 289, 294.

## Zones, in script order

Points are on the ground by construction: a server zone-line arrival point, a server default arrival position, or a teleport destination.
The track is the day value in `data/zones/<zone>/zone.yaml`; no zone here has a different night value. `none` means the zone defines no track.
Weather ids are those in the server `zone_weather` table for the zone. The server picks one at random, so the expected value is equality between sides.

| Zone | Name (area table) | Expansion | Region | GM line | Point source | Track | Table weathers |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 236 | Port Bastok | base | city | `!pos 142.002 4.969 -2.008 236` | zoneline north_gustaberg z2y0 | 152 | 1, 2 |
| 193 | Ordelle's Caves | base | dungeon | `!pos -76.839 -1.696 659.969 193` | Zone.lua default | none | 1, 2, 6, 10 |
| 238 | Windurst Waters | base | city | `!pos -39.996 -7.64 244.035 238` | zoneline west_sarutabaruta z370 | 151 | 1, 2 |
| 174 | Kuftal Tunnel | zilart | dungeon | `!pos -20 -20 -241 174` | Zone.lua default | none | 1, 2, 4, 10, 11 |
| 115 | West Sarutabaruta | base | field | `!pos 320.018 -6.684 -45.166 115` | Zone.lua default | 113 | 1, 2 |
| 27 | Phomiuna Aqueducts | cop | dungeon | `!pos 260.02 -2.12 -290.461 27` | Zone.lua default | none | 1, 2, 6, 14 |
| 243 | Ru'Lude Gardens | base | city (Jeuno) | `!pos -0.025 -1.585 -107.26 243` | zoneline upper_jeuno z6s4 | 117 | 1, 2 |
| 61 | Mount Zhayolm | toau | field | `!pos -19.867 1.551 316.915 61` | zoneline alzadaal_undersea_ruins z20e | none | 1, 2, 8 |
| 125 | Western Altepa Desert | zilart | desert | `!pos -19.901 13.607 440.058 125` | Zone.lua default | 171 | 1, 4, 5, 8, 9 |
| 90 | Pashhow Marshlands [S] | wotg | marsh | `!pos 547.841 23.192 696.323 90` | Zone.lua default | none | 1, 2, 6, 14 |
| 123 | Yuhtunga Jungle | zilart | jungle | `!pos 116.825 6.613 100 123` | Zone.lua default | 134 | 1, 2, 4, 5, 6, 7 |
| 171 | Crawlers' Nest [S] | wotg | dungeon | `!pos 380.617 -34.61 4.581 171` | Zone.lua default | none | 1, 2, 6 |
| 130 | Ru'Aun Gardens | zilart | sky field | `!pos -1 -55 -637 130` | Zone.lua default | 210 | 1, 10, 16 |
| 268 | Sih Gates | soa | dungeon | `!pos -41 -30 -19 268` | Zone.lua default | none | 1 |
| 177 | Ve'Lugannon Palace | zilart | indoor palace | `!pos -100.01 -25.752 -399.468 177` | Zone.lua default | 207 | 1, 10, 16 |
| 16 | Promyvion - Holla | cop | promyvion | `!pos 92.033 0 80.38 16` | Zone.lua default | 222 | 1 |
| 24 | Lufaise Meadows | cop | field | `!pos 458 6 -4 24` | Zone.lua default | 230 | 1, 2, 10, 14, 18 |
| 26 | Tavnazian Safehold | cop | city | `!pos -4 -26 134 26` | Zone.lua default | 245 | 1, 2 |
| 50 | Aht Urhgan Whitegate | toau | city | `!pos -155.854 0.225 -0.004 50` | zoneline al_zahbi z1c4 | 178 | 1, 2 |
| 51 | Wajaom Woodlands | toau | field | `!pos 444.495 -22.12 -99.976 51` | zoneline aydeewa_subterrane z1w0 | 149 | 1, 2, 10 |
| 68 | Aydeewa Subterrane | toau | dungeon | `!pos 356.503 -0.364 -179.607 68` | Zone.lua default | 174 | 1, 2, 10 |
| 80 | Southern San d'Oria [S] | wotg | city | `!pos 103.978 -1 -47.951 80` | zoneline east_ronfaure_s z290 | 254 | 1, 2 |
| 81 | East Ronfaure [S] | wotg | field | `!pos 86.131 -65.817 273.861 81` | Zone.lua default | 251 | 1, 2 |
| 15 | Abyssea - Konschtat | abyssea | field | `!pos 153 -72 -840 15` | maw arrival (Zone.lua default) | 51 | 1 |
| 256 | Western Adoulin | soa | city | `!pos -76 22.495 117 256` | zoneline rala_waterways z762 | 59 | 1 |
| 45 | Abyssea - Tahrongi | abyssea | field | `!pos -24 44 -678 45` | maw arrival (Zone.lua default) | 51 | 1 |
| 261 | Ceizak Battlegrounds | soa | jungle field | `!pos 431 0 178 261` | Zone.lua default | 60 | 1 |
| 258 | Rala Waterways | soa | sewer | `!pos -267 -5 -380 258` | Zone.lua default | 61 | 1 |
| 260 | Yahse Hunting Grounds | soa | jungle field | `!pos 361 4 -211 260` | Zone.lua default | 60 | 1 |
| 288 | Escha - Zi'Tah | rov | field | `!pos -338 6 -225 288` | teleports.lua ESCHA_ZITAH | 80 | 1 |

## Run

1. Launch the reference with its sound log, and keep its stderr: `FFXI_SOUND_LOG=1 python3 scripts/run-reference.py --silent-audio --timing ... 2> build/<actor>/ref.log`.
2. Launch Kuluu with audible-muted audio so that track starts are logged: `python3 scripts/run-client.py --sound --master-volume 0.001 --timing ... > build/<actor>/kuluu.log 2>&1`.
3. Log in both characters of a GM trial pair. Zone 100 or 230 as the start zone keeps the first arrival a change of track.
4. `sed "s#\"OUT\"#\"$PWD/build/<actor>/zones\"#" docs/runsheet-scripts/zone-sample-survey-b64a-w51.jsonl > build/<actor>/zones.jsonl`
5. `python3 scripts/pair_drive.py --ref-port <port> --agent <socket> --key-drive <port> script build/<actor>/zones.jsonl`
6. Music: `grep -o 'music[0-9]*\.bgw' build/<actor>/ref.log` and `grep -oE 'audio: bgm [0-9]+ started' build/<actor>/kuluu.log`.

Expected track sequence on both sides, after the start zone's track:
`152, 151, 113, 117, 171, 134, 210, 207, 222, 230, 245, 178, 149, 174, 254, 251, 51, 59, 51, 60, 61, 60, 80`.
A zone with `none` adds no entry: the reference opens no music file, and Kuluu logs `audio::bgm` `transition: ... -> None`.
Each neighbour in the order has a different track, so a missing or extra entry names its zone.

## Scoring

- Each zone gets one paired visit row: area line, weather id, track, and the frame `z<id>`.
- `compare` differences do not stop the script. Read each step's `diffs`.
- The `env.weather` steps are optional because the reference weather read is unchecked live. If it fails, score weather from the frames and say so.
- `wait` failing on one side stops the script. Cut the finished zones from the copy and run it again.

## Caveats

- Server events can replace a city track (for example the Starlight Celebration in late December). Both sides receive the same id, so compare the sides first.
- Abyssea without Visitant status starts an ejection countdown. The visit is shorter than the countdown's first minutes; leave at once.
- The mission and quest scripts can start a first-entry cutscene; this was not checked. If one starts, both sides should show it. Finish it, then run the copy again from that zone.
- The chat `contains` check passes if the line is in the last 50 rows, so it also passes on a second visit. Visit each zone once.

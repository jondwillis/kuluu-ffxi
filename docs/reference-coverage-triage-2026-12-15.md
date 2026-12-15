# Reference coverage triage, 2026-12-15

Bead `kuluu-next-f6s0.69`. Build `cov-4cb22de-30261102_0` (pin `4cb22de`, game `30261102_0`).
Report: [reference-coverage-2026-12-15-corpus.json](reference-coverage-2026-12-15-corpus.json) (top 40 live and 40 uncalled subtrees).
The title-only baseline stays in [reference-coverage-2026-12-15.json](reference-coverage-2026-12-15.json).

## Corpus run

The corpus is `scripts/ref_coverage_corpus.py` (sha1 of its steps: run `--digest`). See [ref-coverage.md](ref-coverage.md#replay-corpus).
One leased reference character (Shadecheck, level 99, `gmlevel` 5) ran it once on local server slot 2.

| Input | Functions hit of 22532 |
| --- | --- |
| Login baseline (two title and login dumps) | 5107 |
| Corpus run alone | 5534 |
| Accumulated: both baselines, a partial corpus run, the full corpus run | 6255 |

Unexecuted: 16277 functions, 11163 in 1237 live subtrees and 5110 in 3292 uncalled subtrees.
The corpus adds only 427 functions over a login. Most of the client's code is behind states the corpus cannot reach alone:
other jobs, other races, shops, events, crafting, the Mog House, and the lobby character creator.

Corpus checks (reference chat and state): all 12 first-page and 10 second-page main-menu rows opened and closed;
`/sh /s /y /p /t /check /wave /bow /sit /heal` ran; a Forest Funguar was engaged, hit and killed; three zone changes
(West Ronfaure, Norg, Southern San d'Oria) ran; `/logout` returned `login_status` 0.
Two inputs failed and stay in the corpus as error paths: `/ma Cure <me>` answers "A command error occurred", and Zurim answers "busy".

## Method

Group strings come from the ASCII text at each data address that a group's generated C mentions as an immediate.
`menu    <name>` strings name the window that a function builds, so they map a group to a census layout alias.
Of 233 window names found in live subtrees, 227 appear in `docs/feature-census*.json`. The other six are `itemxinfo`, `key1top`, `key1topu`, `key2top`, `lobbywin`, `roommenu`.
Each belongs to a covered feature (item info, software keyboard, lobby, Mog House).

## Top live groups

Root is the nearest hit caller. Size is the count of unexecuted functions below it.

| # | Root | Size | Evidence | Verdict | Owner |
| --- | --- | --- | --- | --- | --- |
| 1 | `f_10252b30` | 703 | called by `_dancerInit`; `StChannel.cpp`, `CHN File`, `bouzCHG` | engine library (stream channels); not directly player-facing | none needed |
| 2 | `f_1021efc0` | 368 | `vids` (AVI stream type) | movie playback | census `audio.event.movie` in `docs/feature-census-audio.json` |
| 3 | `f_100bc280` | 349 | `Work_Local`, `Work_Zone` over and under-run errors | event VM work-area error branches | event VM Beads (`kuluu-next-f6s0.18` family) |
| 4 | `f_1011dbb0` | 311 | `font    high`, `read error`; caller `font    moji` | font loader paths | engine; Kuluu draws owned fonts |
| 5 | `f_10057fb0` | 244 | no strings; self-recursive callers | unknown, engine list or tree code | none; re-triage after a block-level run |
| 6 | `f_101f6180_body` | 232 | `~Lv%2d`, `[%d]`, `(+%s)` | search result and equipment line formatting | `kuluu-next-zdd.7.4` and the Search family |
| 7 | `f_10081cf0` | 202 | no strings; callers `f_100abcb0` | unknown; tables of tiny handlers | none; re-triage |
| 8 | `f_102e8c80` | 195 | `DisableD3DXPSGP` | bundled D3DX library | none (third-party) |
| 9 | `f_10094190` | 155 | `UserName:%s UniqueNo:%d`, `Num%003d:%s` | debug dump | exclusion |
| 10 | `f_10166640` | 155 | `chatctrl`, `subwindo`, `lnowin`; merit prompt `merityn` below | menu dispatcher for chat, merit and job-change windows | `kuluu-next-f6s0.23.1` (merit), chat Beads |
| 11 | `f_102e7f1b` | 147 | no strings; caller in `f_102e2482` | bundled library | none |
| 12 | `f_101091f0` | 143 | `DATASET`, `LINK`, `SELECTNODE`, `QUESTIONNODE`, `NODE` | tree data parser, likely Help Desk guide data | Help Desk Beads (`kuluu-next-zdd.23.7`); confirm by a trace |
| 13 | `f_1004e8d0` | 136 | no strings | unknown | none; re-triage |
| 14 | `f_101ba440` | 117 | `keyselec`, `keypad2`, `key2top`, `compact soft keyboard` | software keyboard Off, Full and Compact | `kuluu-next-vxne.8.3`, `kuluu-next-vxne.8.9` |
| 15 | `f_101d2790` | 116 | `flistmai`; child groups below | Communication > Friend List | `kuluu-next-1yjl.7`, `kuluu-next-zdd.102` |
| 16 | `f_10200610` | 114 | called from `comyn` | Friend List sub-views | same as 15 |
| 17 | `f_10218b70` | 112 | `DATASET`, `#FDtBIN1` | data loader | as 12 |
| 18 | `f_10252c20` | 103 | `sqMatrix4.c`, singular matrix errors | math library error branches | none |
| 19 | `f_10202db0` | 100 | `levelsyn`, `raid1`, `raid2` | Level Sync member window, alliance and raid views | `kuluu-next-f6s0.26.1`, `kuluu-next-f6s0.26.3` |
| 20 | `f_1014a3b0` | 99 | `meritinf`, `levmeri2`, `merit3`, `jbpcat` | Merit and Job Points categories | `kuluu-next-f6s0.23.1`, `.23.1.4` |
| 21 | `f_1006cb50` | 97 | caller `f_10010d20` reads `.\FFXiMain.dll` | start-up configuration | none |
| 22 | `f_1020e950` | 96 | `MSG:%u`, `ITEM:%u`, `PRICE:%u`, `searchna`, `searchjo` | debug dump beside the search by name and job window | exclusion; search window in the Search family |
| 23 | `f_100106c0` | 91 | `plnt1` to `plnt6` | Mog House gardening plant windows | `kuluu-next-f6s0.24.4` |
| 24 | `f_1020cb10` | 87 | `scoption`, `scresult`, `acoption`, `/partyrequestcmd` | Search results and invite options | `kuluu-next-zdd.7.4` |

Larger menu families that sit under hit roots, from the same scan:

- Auction house (`auc*`, `aucweapo`; 52 under `f_101db0e0`): `kuluu-next-56mk` family.
- Conquest, Besieged, Campaign and Colonization (`conquer1`, `beseige1`, `campaign`; 54 under `f_101e8580`): `kuluu-next-zdd.23.6` and `.23.8`.
- Character creator (`race1` to `race8`, `nation1` to `nation3`, `chmk*`; 63 and 19): `kuluu-next-7m8.27.1`, `kuluu-next-f6s0.32.1`.
- Monstrosity windows (`mp_*`): the census records them as layout aliases of the Monstrosity feature group.
- Macro editor (`mcr*`): the macro census rows and `kuluu-next-yxn4.57`.
- Automaton status and attachments (`statpup`, `pupsibor`): `kuluu-next-zdd.103`.
- Blue Magic (`blue*`, `bluinven`): `kuluu-next-t9ow`, `kuluu-next-xfr0.6`.
- Crafting (`tskill1`, `cmbhwin`): `kuluu-next-zdd.23.5`.

## Result

No Bead filed. Every player-facing group maps to a census layout alias or an open Bead.
Four groups carry no strings (5, 7, 13 and 17). They stay unclassified until a block-level run or a live trace names their callers.
The `fep` windows (`f_101b3fc0`, `f_10001520`) are Japanese input method windows. The census lists `fep` in `docs/feature-census.json`, and no Bead is added.

## Next

- Rerun the corpus after other jobs and a shop, an event, a synthesis and a Mog House visit join it. That adds the largest families above.
- Add the census-linked list (`--linked`) so groups report their census owner without hand triage.

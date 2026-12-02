# Ordinary Map magnification

The November client remembers ordinary Map magnification per character. The same Bastok Mines map can therefore first open at different scales.

The observations used the November DLL and map sheet identified in [the Bastok opening Map trial](bastok-opening-map-observations.md).
On MacBookPro.lan, Surveysevr opened map 234/0 at two positions and at the interior world origin.
The reference ran the baseline profile at 1280 × 720. All 36 effective FX controls matched.

## Magnification and focus

The fits below use the 512 × 512 map image decoded from ROM/18/64.DAT with the 0xB1 palette prefix.
Six image patches estimated sheet scale and origin independently of the player, command menu, and chat.
Mean patch correlation ranged from 0.974 to 0.991.

| Opening path | Screen pixels per sheet pixel | Zoom relative to window fit |
|---|---:|---:|
| Missing map, then acquired, both positions | 4.375 | 1.75 |
| Interior, before zoom input | 4.375 | 1.75 |
| Interior, held zoom out to limit | 2.500 | 1.00 |
| Interior, held zoom in to limit | 10.000 | 4.00 |
| Restart with key item already owned, both positions | 10.000 | 4.00 |

At world origin the sheet origin was (−686.37, −550.66).
The player's sheet coordinate (272, 208) projected to (503.7, 359.3), consistent with Kuluu's ordinary focus.
At zoom 1.75 the eastern edge stopped at the same horizontal origin (−958.3) at both player positions.
Moving from X/Z (117, −68) to (97, −58) shifted the sheet 35 pixels down.
At minimum zoom, the sheet began at X = 0.75 and filled the window width.

## Character setting

The November unpacked DLL initializes slot 0x8A at 0x101961F5–0x10196214.
The slot defaults to 2000 and accepts 1000 through 4000.
Map setup at 0x101F9AA9–0x101F9B51 applies the stored value in thousandths to the window's fit scale.
The close path at 0x101FBAA2–0x101FBAD6 converts that scale back to the character setting.
The original projection clamps the view to the available sheet at 0x101EF610–0x101EF70F.

After the maximum-zoom trial, Surveysevr's USER/16/cnf.dat contained 4000 at file offset 0x1F8.
Other local character files contained 1000 or 2000 at the same offset.
Kuluu stores the ordinary scale under map_zoom in the character's client-config.json entry.

## Paired Kuluu check

The joint Kuluu executable had SHA-256 `0759133fff607c64eb7e43ce89400fa36432b1b57da17c7f3476b359228b20f3`.
It included character zoom from `169c1422`, map decoding from `5c11c4ae`, and event setup from `4237aee6`.
The MacBook Pro used the enhanced menu profile and isolated Minimum graphics at 30 FPS with window scale 1.
Surveysevn began at saved zoom 1750 and acquired key item 386 in Bastok Mines. Six independent map-sheet patches measured the settled views.

| Ordinary Map path | Kuluu screen pixels per texel, X × Y | Kuluu minus reference sheet origin at 1280 × 720 |
|---|---:|---:|
| East edge at (117, −68) | 4.3746 × 4.3742 | (+0.13, −1.30) |
| East edge at (97, −58) | 4.3746 × 4.3743 | (+0.08, −1.32) |
| Interior at (0, 0) | 4.3749 × 4.3748 | (−3.90, +4.38) |
| Interior after holding Page Down to minimum | 2.4999 × 2.4999 | (+0.04, +2.93) |
| Same view after holding Page Up to maximum | 10.0020 × 10.0058 | (−0.02, +9.01) |

Three landmarks moved exactly (0, +35) pixels between the two eastern positions in both clients.
Before the changes, Kuluu moved the landmarks (+34, +40).
Repeating both positions after event 1 produced the same scale and displacement.
The maximum comparison follows minimum zoom, because reaching the sheet edge changes the held focus.
The largest origin difference in these frames was nine vertical pixels at maximum zoom.

After normal shutdown, the character's isolated configuration contained 4000. A fresh process reopened the map at that scale.
The reopened window was 2560 × 1600; earlier Kuluu captures were 2560 × 1440.
At 1280 pixels wide, preserving the original aspect ratio gave 9.9986 × 9.9960 pixels per texel on relaunch.
This fit used the whole unobscured region from (10, 45) to (1100, 520), with correlation 0.987.
The relaunched player stood at (117, −71.355); the fresh 4000 reference stood at (117, −68).
After accounting for viewport height and player position, the fitted origins differed by about six pixels horizontally and one pixel vertically.

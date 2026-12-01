# Launcher camera observations

The November baseline uses game 30261102_0 and reference commit 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2.
Its FFXiMain.dll SHA-256 is d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb.

## Title

The scene loader at 0x10246a90 loads file 23 for scene index zero and starts its main scheduler.
ROM/0/23.DAT has SHA-256 b7b58bf3b1c430669c3356d245ea8cc27337a6c8eb8f45cffa09735f790d38ad.
It contains 317 camera chunks and 24 schedulers.

The main scheduler calls loop. Loop lists four selection groups in order.
The dispatcher at 0x1005d7d9 checks two masks and chooses one child from each enabled group.
The base group offers eight movies. Expansion groups one through three offer three, four, and four movies.
The movies ex2e, ex2f, and ex3b have resources but no entries in loop.

Each movie specifies its zone through opcode 0x7b. Camera stages reference four-character names and start on scheduler ticks.
For example, mov1 selects zone 102. Its first three camera stages start at ticks 0, 700, and 1600.
Their track names are s101, s102, and s103. The first transition uses a 200-tick dissolve.

Weather and clock stages accompany the camera stages. Opcode 0x7d sets time in sixtieths of a Vana'diel second.
The title clock advances 25 such ticks per scheduler tick. The initial mov1 clock value of 2592000 represents noon.

## Character selection

Before entering the roster, the November launcher sets the time to 15:30 and preserves the subminute fields.
The roster setup at 0x102442e0 loads map 744 and selects sunny weather without a transition.
The map resolves to file 83935, ROM/1/5.DAT, with SHA-256 6726bdcaa3a94b335f982416a8000fce20a64d1c8dfb089fe7787b4cee16f997.
Sixteen actor positions share a circle of radius four. Collision determines the ground height.
Each actor faces the center. The camera looks outward toward the focused slot from a radius of 1.2.

The roster-two observation in [the paired lobby trial](lobby-session-paired-observations-20261128.json) records both models in one scene and a pan on focus change.

## Motion trial

A baseline title trial on the MacBook captured 40 camera poses over 22.28 seconds in zone 4.
The camera crossed three shots in ex2d. Their names were cpab, cpac, and cpad.
Samples 0, 9, 36, and 39 matched scheduler ticks 6022, 6322, 7230, and 7326.
All 40 poses agreed with the installed track within 0.0008 units of combined eye and target error.
The observed clock advanced 58.52 authored ticks per wall second during this trial.

A second live trial entered character selection from zone 106 with one occupied slot.
The roster reported map 744. Its initial shot showed the entire character.
After five seconds without input, the camera moved closer and framed the character from the waist up.
The pan lasted about 1.25 seconds.
Escape returned to the title in zone 141.

A Kuluu trial forced the selector to ex2d and left its camera, weather, and time stages intact.
The live camera crossed the same beach, sunset, and following shot.
Thirty-eight reference poses fell between Kuluu trace samples from the same shot.
Their interpolated eye and target coordinates agreed within 0.001 game units.
The other two poses fell between a cut and Kuluu's first trace for that shot.

The paired roster frames show the same mountain outline, actor placement, and change of framing.

## HorizonXI

The HorizonXI install has the same title DAT and roster map hashes as the November baseline.
All 19 selectable title map DATs also match byte for byte.
The configured horizonmusic, horizonoverrides, and xiview overlays replace none of these files.

With normal selection, November played mov5 in zone 106 and advanced to ex1a in zone 121.
HorizonXI opened mov4 in zone 109 with its configured overlays enabled.

## Filter over the backdrop

The lobbywin layout in ROM/119/50.DAT draws a full-screen quad over the scene before it draws the logo.
Title sprites 0 and 1 specify this quad for the 4:3 and 16:9 layouts.
The quad repeats the selected window theme's newtex texture, modulates its color per vertex, and blends using source alpha.
Its four packed RGBA corner values are 7f7f7f30, 40404020, 40404020, and 30303018 in reading order.
The November GPU trace shows that the settled roster uses another quad.
Its effective top and bottom alpha are 24 and 72. Its top and bottom RGB multipliers are 130/255 and 256/255.
The title uses effective corner alpha values of 72, 48, 48, and 36. Both draws use source-alpha blending.

The executable selects theme one on startup. Entering the roster does not reload the theme.
The default theme in ROM/0/14.DAT alternates two rows each of RGB (49,48,90) and (33,24,74).
At 1280 by 720, the title stripe cycle spans eight screen rows. The roster cycle spans four.

HorizonXI's lobbywin file differs overall, but the filter components in sprites 0, 1, and 143 match the November records byte for byte.
Its eight window skin DATs also match, and the configured overlays replace neither the layout nor those skins.
The separate titlwin art differs. One 4:3 title detail starts one unit farther right on HorizonXI.

A live reference trial selected window type two in game and confirmed that file 15 was loaded.
Normal logout restored file 14 on the title. Entering character selection kept file 14.

## Roster lighting, shadows, and falcons

In the two-character trial, Launchone cast a silhouette onto the grass. Launchtwo had a short contact shadow.
Moving focus to Launchtwo kept the silhouette on Launchone.
The November primary-actor lookup requires physical slot zero. An empty first slot leaves later characters with contact shadows.
The rendered reference used the ground terrain beneath the actors as the receiver.

At 15:30 the reference terrain and actor ambient colors were RGB (99,88,91).
The sun's model diffuse color was (1.08235,0.958824,0.823529). Moon diffuse was black.
Each skeletal-mesh section scales its ambient and diffuse inputs before drawing.
The three sections of the installed Hume face in ROM/27/87.DAT use multipliers of 1.3, 1.6, and 1.0.

Map 744 also contains three falcon generators under f_ch/effe/tobi.
They use the authored point lists lin1, line, and lin2 for flight.

The falcon mesh has two authored poses and 79 control vertices. The primary wing controls move by up to 0.925 model units.
The two blend curves repeat 30 times during a flight.

## Paired render check

The HorizonXI camera trial used ex2d with its normal art overlays and both occupied roster slots.
At the reference viewport size, the daylight sand showed an eight-row filter cycle with the same phase.
The light and dark band means in the sampled patch agreed within one RGB level per channel.
The retail and HorizonXI regression runs each passed 25 checks covering the launcher, DAT animation, shadows, and lighting.

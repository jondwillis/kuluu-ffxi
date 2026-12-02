# Selbina moon phase sheet

The November client selects a moon phase frame and sets its screen roll together.
The phase image turns clockwise by a quarter turn in the viewport.

## Original executable

The reference pin was `4cb22de1` with install `30261102_0`.
The retail FFXiMain.dll SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The unpacked image dispatches particle updater 0x45 through the table at 0x1004E03C.
At 0x1004DB92–0x1004DBE6, the linked element receives its phase frame index and a Z rotation of π/2.
The weather generator supplies zero initial rotation. Selbina environment file 348 is `ROM/1/43.DAT`.

## Paired frames

The Mac mini ran both clients on the Selbina dock on xi-survey image `3177d4f6`.
The reference used the baseline profile. Kuluu used baseline menus and saved graphics.
Kuluu SHA-256 was `07d194559a2e8111dcaac908acef1c3595580f5e16f259300b8796808328560b`.
The camera pitch was 17.92° and reference focal length was 350. Measurements use the 1280 × 720 source frames.

| Phase at 03:53 | Reference centre | Kuluu centre | Reference diameter | Kuluu diameter | Clockwise image correction |
| --- | --- | --- | --- | --- | --- |
| First quarter, 1518/2/29 | (505.3, 196.6) | (495.1, 189.4) | 55.9 px | 54.8 px | 91.1–91.3° |
| Full moon, 1518/3/20 | (502.3, 194.1) | (492.6, 190.6) | 60.3 px | 59.3 px | 90.0–90.1° |

The camera readbacks show yaw −77.19° in the reference and −75.60° in Kuluu for both dates.
At focal length 350, the 1.59° difference predicts roughly 9.7 pixels of horizontal displacement.
The diameters come from a circle fit to the positive radial luminance gradient. Table centres and diameters use the first frame per date.
The reference clock in frames one, two and three reads 03:53, 03:56 and 03:58 on both dates.
Registration allowed scale and translation and compared interior detail after subtracting a three-pixel Gaussian blur.
Across two frames per date, correlation after rotation was 0.94–0.97 at first quarter and 0.83–0.85 at full moon.
Reflections yielded lower correlations for both phases.
Sampling the installed DXT3 atlas identified frame 3 at first quarter and frame 6 at full moon in both clients.

Full-moon median radial contrast over a four-pixel edge was 27.1 luminance levels in the reference and 14.3 in Kuluu.
Interior luminance medians were 82.9 and 76.5. The exterior rings were 53.8 and 60.2.
These values use Rec. 709 luma on encoded sRGB samples. The clouds differed between clients.

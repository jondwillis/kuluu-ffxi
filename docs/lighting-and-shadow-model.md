# Lighting and shadow model

Bead: kuluu-next-ctw2.3. Base: branch `implement-2d89-s62` at `f8d468baf`. No client was launched for this document.

This specification joins the recorded lighting observations into one model. It names each light contributor, its owner in the code, and the options that can change it.
`docs/graphics-presets.md` keeps the full lever table and the Reference and Enhanced axes. This file decides the lighting and shadow rows.

## Summary

- The Faithful layer has no user switches, except the original Config > Misc. Shadows field. Every faithful contributor is always on.
- The Enhanced layer adds to that layer or replaces a named part of it. It never removes a contributor without a replacement.
- The code already has most of this model. See [What the code already meets](#what-the-code-already-meets). Do not rebuild it.
- Four gaps remain. They are child Beads .2 to .5 of kuluu-next-ctw2.3.

## Evidence words

- **observed**: read from the running reference, or matched in a paired trial.
- **static**: read from the pinned reference code or the game data, with no trial of its own.
- **code**: read from Kuluu source, not run for this document.
- **open**: not known. The section [Open observations](#open-observations) lists each one.

Unless an entry states otherwise, the reference is pin `4cb22de`, game `30261102_0`, launcher baseline profile.
The Kuluu build and frames of each trial are in the cited file or scorecard row.

## Faithful contributors

| Id | Contributor | Reference draws it | Kuluu owner |
| --- | --- | --- | --- |
| F1 | Zone ambient light | yes, observed | `sample_zone_weather` and the weather systems (`kuluu-render-gfx/src/weather.rs`) |
| F2 | Sun and moon directional light | yes, observed | `sun_moon.rs`, `ffxi_zone_material.rs`, `ffxi_actor_render/area_light.rs` |
| F3 | Authored point lamps on the zone | yes, observed | `ZonePointLightsPlugin` in `ZoneLightingPlugins` |
| F4 | Authored point lamp on an actor | yes, observed | `update_ffxi_actor_point_lights` (`ffxi_actor_render.rs`) |
| F5 | Light billboards, lamp glass and wash volumes | yes, observed | `ParticleSimPlugin` and `FfxiParticleMaterialPlugin` |
| F6 | Ground shadow of a character | yes, observed | `CharacterShadowPlugin` (`kuluu-render-world/src/character_shadow.rs`) |
| F7 | Flicker of lamp glass and glow | yes, observed | the same particle generators as F5 |

Actor light code without a crate name is in `kuluu-render-actors/src`. Particle code is in `kuluu-render-effects/src`.

### F1. Zone ambient light

- The reference gives the zone and the actors separate ambient colours. Both come from the weather record of the area.
- Zone ambient is at most 0.502 on each channel. Two live captures equal the prediction from the record.
- Weather selects the record and Vana time selects its keyframes. In a zone with the indoor flag, the light stays constant through the day.
- Some models carry a fixed ambient. Config `blureffect` turns that ambient off.
- The ambient of an actor does not ease when its area changes.
- Evidence: `docs/weather-record-ambient-drawlog-observations-20261216.json` (observed and static); `docs/actor-fixed-ambient-0x5e-implement-f3aa-w4-20261214.json` (static);
  the scorecard row "Indoor-bit zone lighting stays constant across Vana hours"; `docs/charts/world-render-actor-light-and-shadow.md` (static).
- The `GlobalAmbientLight` resource and its weather multipliers are a fallback. The FFXI zone and actor materials read the weather record when one exists.

### F2. Sun and moon directional light

- Outdoors, a zone draw gets two directional lights, the sun and the moon. Both stay on below the horizon, and neither is eased (static).
- In some render modes a zone draw gets only one directional light (static). Which zones use those modes is open.
- An actor draw gets one directional light, from the sun or the moon. It changes body at the horizon and blends toward the new value.
- The actor light also eases when the actor changes area, by 0.4 for each elapsed frame. A newly drawn actor takes the value at once (static).
- Weather and Vana time select the colours. Indoors, the record gives a fixed direction.
- Evidence: `docs/terrain-light-gating-implement-ad37-w79-20261217.json`; `docs/scene-light-record-20261203.json` (static);
  `docs/scene-light-swap-observations-implement-ad37-w72-20261217.json` (paired); `docs/actor-lighting-paired-implement-084c-w751-20261226.json` (paired).
- The daytime ground light of two zones still differs. kuluu-next-fk50.260 owns that question.

### F3. Authored point lamps on the zone

- Each zone object has its own fixed list of at most 4 lamps, stored in the zone file. The draw does no distance test and no sorting.
- A trial saw at most 4 lights on a draw and at most 2 lamps. The cap of 4 lamps is static only.
- A lamp whose id starts with `c` lights actors only. A lamp whose id ends in `lgb` lights the zone only.
- Falloff is `p / d²` inside the lamp range, where `p` is the authored falloff value.
- A Vana time track drives each lamp. The switch is a ramp, not a step, and its hours differ between zones and between lamp, glass and glow.
- Example: the zone 230 lamps ramp up from 18:55 to 20:20. The glass ramps up from 18:56 to 19:32.
- A weather lamp exists only while its weather is in the sky. Its strength follows the weather change when the generator asks for that.
- Some lamps also fade with camera distance, pulse over their life, move on a track, or start from a routine.
- Evidence: `docs/charts/world-render-actor-light-and-shadow.md`; `docs/charts/world-render-zone-light-tracks.md`;
  `docs/survey-485f-w22-fog-lights-lock-observations-20261201.json` (light counts, observed);
  `docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json` (distance fade);
  `docs/zone-light-life-track-paired-implement-2d89-20261228.json` (pulse and movement, paired);
  `docs/zone-light-start-rule-static-read-implement-2d89-w28-20261228.json` (start and end). The time tracks are in the comments of kuluu-next-45l.1.

### F4. Authored point lamp on an actor

- The reference lights an actor with one lamp at most. It draws that lamp as a directional light, with one strength for the whole model.
- The candidates are the 4 lamps or fewer that the ground under the actor lists. The strongest `p / d²` inside its range wins.
- When a ground query fails, the actor keeps its last lamp list.
- Weather, time and distance act through the lamp values of F3.
- Evidence: `docs/charts/world-render-actor-light-and-shadow.md` (static); `docs/stage46-checks-implement-d433-w319-20261228.json` (paired).
  In that trial, actor and zone colours beside one lamp at night agreed within 2 levels.
- An earlier trial saw only directional lights on actors beside lamps. That agrees with this rule.

### F5. Light billboards, lamp glass and wash volumes

- A lamp can have four separate parts: glow sprites, a glass mesh, a wash volume, and the point lamp of F3.
- The sprite, the glass and the wash volume are additive particle elements. They are not lit, and they light no other surface.
- In the West Ronfaure gate tunnel, the wash volume gives most of the warm light on the walls. The point lamps add to it.
- Each part has its own time track, so the glow can be on while the point lamp is still dark.
- Generators under a weather directory exist only in that weather. No record compares one lamp's glow in two weathers.
- No count limit was observed. A generator can have a distance fade or a visibility range.
- Evidence: `docs/sandoria-lamp-draw-observations-20261129.json` (observed draw log); `docs/negative-offset-lamps-paired-implement-084c-w524-20261225.json` (paired, 0.94 to 1.02);
  `docs/projected-glow-paired-recheck-implement-d433-w106-20261226.json` (projected floor glow, paired).
- Two rows still differ: the flare over the collar of the Selbina pier lamp (kuluu-next-fk50.240), and lamp halos in some town interiors (kuluu-next-fk50.257).

### F6. Ground shadow of a character

- The reference draws the shadow on the ground triangles. It has no shadow map, and no actor draw has a shadow term.
- Config > Misc. Shadows sets the kind. Normal is the default.

| Config Shadows | Own player | Other actors |
| --- | --- | --- |
| Off | none | none |
| Normal | silhouette | round blob; one flat quad from 20 yalms of view depth |
| High | silhouette | silhouette for each drawn actor and attached model |

- An actor has one kind or none. The shadow fades out as the ground falls away from the feet, and it is gone at 2 yalms.
- The shadow points away from the strongest light: a lamp in range, else the sun or moon. Its direction changes slowly.
- Time and weather act on the shadow through that direction. Its darkness does not depend on the light strength.
- High has no count limit. Character Models Displayed limits the drawn actors, and so the shadows.
- Evidence: `docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json`; `docs/shadows-high-paired-check-implement-084c-w521-20261225.json`;
  `docs/shadows-high-attached-check-implement-d433-w86-20261225.json`; `docs/actor-lighting-paired-implement-084c-w751-20261226.json`; `docs/charts/world-render-actor-shadow-direction.md`.
- A shadow on another actor: neither client darkened the receiving character in the paired row for kuluu-next-fk50.39.

### F7. Flicker

- The reference flickers the glass and the glow. New elements start at random intervals and overlap, so their sum varies.
- Each lamp flickers on its own. The point lamps of the recorded gate tunnel are steady at night.
- A few lamps have an authored pulse. That pulse belongs to F3.
- Time and weather change flicker only through the elements of F5.
- Evidence: `docs/sandoria-lamp-draw-observations-20261129.json` (mechanism and frames).
- Kuluu already flickers in the baseline. kuluu-next-45l.5 records a glass spread of 2.7 to 4.1 percent against 1.4 to 1.7.
  The samples were few, so that difference is open.

## Option model

### Faithful layer

- F1 to F7 are always on. No quality level and no row removes one of them.
- The original client has no Config field for lamps, ambient light, glow or flicker. Its only choice in this area is Config Shadows (F6).
- Cost settings may change a value only when no enhancement uses it, or when the original offers the same reduction.
- **Decision: ambient light gets no user control.** The original has none, and a brightness row would hide a lighting fault.
- Ambient light gets a debug readout. The key-drive query `draw_lights` already lists the lights of each draw. Add the ambient colour to its reply when a trial needs it.

### Enhanced layer

"Replaces" means that the named part does not draw while the enhancement acts. "Adds" means that both draw.

| Id | Enhancement | Prerequisite | Replaces or adds | Owner plugin |
| --- | --- | --- | --- | --- |
| E1 | Lamp Shadows | F3; actors cast into the lamp maps | Replaces the single actor lamp of F4 with up to 4 true point lamps. Adds shadow maps for the nearest lamps. | `EnhancedPointShadowsPlugin` |
| E2 | Lamp Light Flicker | F3 | Adds a variation to the lamp values of F3. F7 stays. | `EnhancedLampFlickerPlugin` |
| E3 | Soft Lamp Glow | F5 | Replaces the blend of the authored glow sprites. The sprites stay. | new lever, kuluu-next-ctw2.3.3 |
| E4 | Bloom | none | Adds to the final picture. It replaces no sprite. | `EnhancedBloomPlugin` |
| E5 | Character Sun Shadows | F2 with a sun or moon that draws a map | Replaces F6 for each actor that the map covers. | `EnhancedCharacterShadowCastPlugin` |
| E6 | Scenery Sun Shadows | F2 with a sun or moon that draws a map | Adds. The reference has no counterpart. | `EnhancedZoneShadowCastPlugin` |
| E7 | Realistic character shading | none | Replaces the faithful shading of actors. It reads the same F1 to F4 values. | `EnhancedCharacterShadingPlugin` |

### One writer for each output

- The weather sample writes ambient and directional values. `ActiveSceneLights` holds the evaluated lamps.
- Zone and actor materials read those values. An enhancement changes the values or how a material uses them, but it adds no second copy of a light.
- E1 scales the lamp light that already reached a surface by its shadow. It must not add the Bevy light on top.
- E3 changes the blend of a sprite that already draws. It must not spawn a second sprite.
- E2 changes the lamp values once, after `build_active_scene_lights`.

### Who draws the ground shadow of an actor

One light lays one ground shadow for one actor. The rule is:

1. Find the light that lays the faithful shadow of this actor (F6).
2. If that light draws a real shadow map, and the actor casts into it, the real shadow draws. The faithful shadow of this actor yields.
3. In every other case, the faithful shadow draws, as Config Shadows selects.

Config Shadows Off removes the faithful shadow only. It does not turn off E1 or E5, because the user selected those separately.

## Pair matrix

Each row gives the one resolution for a pair. "OK" means that the two are independent and both act.

| Pair | Class | Resolution |
| --- | --- | --- |
| Glow sprites (F5) and Bloom (E4) | OK | Both draw. Bloom never replaces or hides a sprite. |
| Glow sprites (F5) and Soft Lamp Glow (E3) | replacement | One sprite draws with one blend: Authored or Soft. No option removes the sprite. |
| Soft Lamp Glow (E3) and Bloom (E4) | OK | Both act. Soft limits the sprite before Bloom reads the picture. |
| Soft Lamp Glow (E3) and Lamp Shadows (E1) | OK | Independent. Today E1 also selects E3; kuluu-next-ctw2.3.3 separates them. |
| Lamp Shadows (E1) and Character Sun Shadows (E5) | conflict today | Independent. E1 makes actors cast into lamp maps when E5 is off. E5 controls only the sun and moon maps. |
| Lamp Shadows (E1) and Scenery Sun Shadows (E6) | conflict today | Independent for actors. Scenery casts into lamp maps only when E6 is on, because of its cost. |
| Ground shadow (F6) and Lamp Shadows (E1) | replacement | The rule in the section above, for each actor. |
| Ground shadow (F6) and Character Sun Shadows (E5) | replacement | The same rule. Indoors, and when no sun or moon map draws, the faithful shadow stays. |
| Ground shadow (F6) and Scenery Sun Shadows (E6) | OK | Both draw. |
| Character Sun Shadows (E5) and Scenery Sun Shadows (E6) | OK | Each selects its own casters in the same map. |
| Lamps off and any contributor | invalid | Lamps are always on. A stored `Off` loads as Lamps. |
| Lamps off and Lamp Shadows (E1), Flicker (E2) | invalid | It cannot occur, because lamps are always on. |
| Lamp Light Flicker (E2) and glass flicker (F7) | OK | Both act. E2 does not change glass or glow. |
| Lamp Light Flicker (E2) and Lamp Shadows (E1) | OK | Independent. Today E2 needs E1; kuluu-next-ctw2.3.4 removes that link. |
| Lamp Shadows (E1) on, Shadowed Lamps 0 | invalid | The count starts at 1. A stored 0 with E1 on loads as E1 off, with the default count. |
| Shadow map quality, cascades, distance without E5 or E6 | inert | The rows read N/A and refuse steps. The stored values stay. |
| Actor shadow receipt without E1, E5 or E6 | inert | Receipt is not a choice. It is on only while a real caster is on. |
| Realistic shading (E7) and E1, E5, E6 | OK | Both shading models read the same shadow result. |
| Any E lever and the Reference axis | invalid | `reference_clamped` selects the reference value. Selecting an E lever moves the axis to Enhanced. |
| Any E lever without its plugin | invalid | The lever acts at its reference value, and its row reads N/A. The stored value stays. |

### The three pairs that the user named

- **Billboards and glow.** The billboards are the faithful glow and always draw. Soft Lamp Glow changes their blend, and Bloom adds to the picture.
  No code path removes them today, and no option may add one.
- **Model Shadow Casting and Shadowed Lights.** Today one marker covers every light (code). So lamp maps contain an actor only while Model Shadow Casting is on.
  With both casting rows off, the lamp maps are empty. With Model Shadow Casting on, every faithful ground shadow disappears, also indoors.
  The resolution is E1 and E5 as independent rows, with the ground shadow rule above.
- **Dynamic Lights off.** Off removes F3 and F4, so it is not an enhancement. Interiors become near black (kuluu-next-gomb, kuluu-next-fk50.35).
  The glow, glass and wash still draw, because they do not read this setting (code). The choice leaves the menu.

## Row migration

The keys are fields of `graphics.json`, unless the table says otherwise. No key is renamed in the file, so an older build can still read it.

| Row today | Stored key | Decision | New meaning |
| --- | --- | --- | --- |
| Dynamic Lights | `dynamic_lights` | rename to Lamp Shadows | Off and On, stored as `Vanilla` and `Enhanced`. A stored `Off` loads as `Vanilla`. |
| Shadowed Lights | `shadowed_lights` | rename to Shadowed Lamps | 1 to 4. N/A while Lamp Shadows is off. |
| Flicker | `light_flicker` | rename to Lamp Light Flicker | Acts on the lamp list (E2). Old files keep their effect: it loads on only when `dynamic_lights` is `Enhanced`. |
| Lights per Model | `model_light_count` | remove the row | Read and kept, but not used. E1 uses the ground list of at most 4 lamps, else the 4 nearest. |
| none | `lamp_glow` (new) | add Lamp Glow | Authored or Soft. A file without the key loads Soft when `dynamic_lights` is `Enhanced`, else Authored. |
| Bloom | `bloom_intensity` | keep | No change. |
| Shading | `realistic_character_lighting` | keep | No change. |
| Model Shadow Receiving | `faithful_shadow_receive` | merge into E1, E5 and E6 | Read and kept, but not used. Receipt follows the casters. |
| Model Shadow Casting | `character_shadow_cast` | rename to Character Sun Shadows | Sun and moon maps only. |
| Zone Shadow Casting | `zone_shadow_cast` | rename to Scenery Sun Shadows | Scenery casts into the sun and moon maps, and into the lamp maps while E1 is on. |
| Shadow Quality | `shadow_map_size` | keep | Sun and moon maps only. N/A without E5 or E6. |
| Shadow Cascades | `shadow_cascade_count` | keep | As Shadow Quality. |
| Shadow Distance | `shadow_max_distance` | keep | As Shadow Quality. |
| Config > Misc. Shadows | Config field `shadows` | keep | The only control of F6. It is not part of the graphics presets. |

More rules:

- The flicker rule needs a version mark or a new-file test. After the first save, `light_flicker` is the choice of the user.
- `/lights on` and `/lights off` select `Enhanced` and `Vanilla`. Today `/lights off` selects `Off` and removes the lamps (code).
- The Enhanced Minimum cell stores `Off` today. It changes to `Vanilla`. kuluu-next-ctw2.2 must then measure the cost of lamps at Minimum.
- A diagnostic can still turn lamps off for one session. It must not write `graphics.json`, and no fidelity trial may use it.
- Volumetric fog, depth of field, anti-aliasing and texture filtering rows do not change here.

## What the code already meets

Do not rebuild these parts:

- `ZoneLightingPlugins` keeps the baseline lamps apart from the flicker and lamp shadow plugins. The lamps work when either is omitted (kuluu-next-45l.2, tests in `zone_point_lights.rs`).
- `GraphicsPlugins` applies the shared settings, and `GraphicsApplySystems` orders them. New lighting settings use its `Lighting` set. No further plugin split is needed (kuluu-next-7m8.15).
- `EnhancedGraphicsOwners` gives each lever one owner. A lever without its plugin acts at its reference value, and its row reads N/A.
- `reference_clamped` keeps lamps on and enhancements off at every quality level. Reference Minimum already draws every faithful contributor.
- Glow sprites, glass and wash volumes always draw. No setting removes them.
- F3 and F4 use the authored lists, the caps, the falloff, the time and weather tracks and the last ground list.
- F6 follows Config Shadows, and it is the only character shadow in the Reference axis.
- The zone shader scales the authored lamp light by its shadow, so E1 does not add the same lamp twice.

The remaining gaps are:

| Gap (code) | Bead |
| --- | --- |
| Lamp maps depend on the casting rows, and the ground shadow yields to a sun map that may not draw. | kuluu-next-ctw2.3.2 |
| Soft Lamp Glow has no row and follows Lamp Shadows. | kuluu-next-ctw2.3.3 |
| The row migration. Flicker also changes only the Bevy lights, and the FFXI materials do not read those. | kuluu-next-ctw2.3.4 |
| The closing check has no run on one build. | kuluu-next-ctw2.3.5 |

`docs/graphics-presets.md` still calls the actor lamp count and the actor shadow receipt unknown. F4 and F6 now answer both. kuluu-next-ctw2.3.4 corrects that text.

## Closing fidelity check

Run one Kuluu build and one reference launch, both baseline, 1280x720 and with `--timing`. Use Kuluu Reference Minimum.
Use the same character type, camera and weather on both sides. Record the Vana time of each frame.

### Lit interior

- Place: the character's own San d'Oria Mog House, first floor, pose 0,0,0. Record the zone id that each client reports.
- Time: Vana 21:50, then one frame near 12:00.
- The stored record is rug (102,66,40) in the reference and (98,67,41) in Kuluu (`docs/solo-town-config-input-paired-observations-20261202.json`). Its walls were not compared.

### Outdoor lamp at night

- Place: Northern San d'Oria, zone 231, `!pos 152.1 -0.2 -12.9 231`, camera look-rot 72 and pitch 0.15.
- Time: Vana 21:50, `!setweather 1` on a local server. Take 40 frames in 14 s, then one frame near 12:00 with the lamps off.
- The stored record is a glass 95th percentile of 141 to 156 in Kuluu and 150 in the reference, at Vana 18:20 to 18:25.
  The files are the "North San d'Oria lamp glass brightness" row and `docs/lock-bundle-8nbt-paired-observations-survey-131d-w334-20261208.json`.

The closing check of 2027-01-02 passed (`docs/lighting-closing-check-implement-ae58-w67-20270102.json`).

### What to compare

| Box | Contributor | Pass |
| --- | --- | --- |
| Interior wall away from a lamp; exterior ground away from a lamp | F1, F2 | mean of each channel within the 0.9 tolerance |
| Interior wall and rug beside a lamp; exterior wall beside a lamp | F3 and the F5 wash | mean of each channel within the 0.9 tolerance |
| Torso and hair of the character beside the lamp | F4 | mean of each channel within the 0.9 tolerance |
| Lamp glass, and the glow ring outside it | F5 | mean and 95th percentile luma within the 0.9 tolerance; no straight sprite edge |
| Ground shadow at Config Shadows Normal | F6 | same kind and direction; length and darkness within the 0.9 tolerance |
| Lamp glass over the 40 frames | F7 | both flicker; record the spread of each client |
| Noon frames, same boxes | time response | glow and lamp light absent in both clients outdoors |

- Read the lights of the character and of the wall with `draw_lights`. Expect at most one lamp row on the actor and at most four on the zone object.
- At `!pos 152.1 -0.2 -12.9` the actor takes no point lamp. To read F4 with a lamp row, also use `!pos 131 -0.2 -5 231` (point lamps pl15 and pl16).
- Outdoor night light changes with the Vana hour. Put both clients on one spot and capture them at the same time.
- Repeat the Kuluu half at Reference High. Each box stays within 2 levels of Reference Minimum, because quality must not change the Faithful layer.
- Score two rows. The interior row is "Mog House indoor lighting on the rug floor".
  The lamp row is "Point lights applied to one actor model and one zone chunk beside two lamps at night".

## Open observations

1. The spread of baseline lamp flicker over a long sample, in both clients (F7).
2. A zone object with three or four lamps, observed live. The cap of 4 is static (F3).
3. Which zones or objects use the mode with one directional light (F2).
4. How often the reference repeats the ground query of an idle actor (F4).
5. The usual value of the global colour factor that can scale every device light (F2 to F4).
6. The cause of the daytime ground light difference in Ru'Aun Gardens and the GM Home (F1, F2; kuluu-next-fk50.260).
7. The cause of the two rows that still differ (F5; kuluu-next-fk50.240 and kuluu-next-fk50.257).
8. The ease across an area change and the kept lamp list, observed live. Unit tests cover both rules (F2, F4).
9. Answered: the Mog House walls match at one matched hour (`docs/lighting-closing-check-implement-ae58-w67-20270102.json`).
10. The share of the gate tunnel wall light that comes from the point lamps, apart from the wash volume (F3, F5).
11. The glow, glass and point lamp of one lamp in two weathers at the same hour (F3, F5).

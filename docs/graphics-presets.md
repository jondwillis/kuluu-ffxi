# Graphics presets: quality level and fidelity

Bead: kuluu-next-fk50.36 (user direction 2026-11-24). Owner: `kuluu-render-gfx/src/graphics/settings.rs`.

Graphics presets have two axes:

- Quality level (`QualityPreset`): Minimum, Low, Medium, High, Ultra, Maximum, or Custom.
- Fidelity (`FidelityMode`): Reference or Enhanced. The menu shows them as "Vanilla" and "Enhanced".

`GraphicsSettings::for_level(quality, fidelity)` returns one cell of the table.

- An Enhanced cell is the preset table from before this change (`for_preset`). Its values did not change.
- A Reference cell is the Enhanced cell after `reference_clamped`, at the full Clipping Plane distance. `reference_clamped` sets each enhancement lever to its reference value.
- In Reference, quality changes only cost levers. Every level draws the authored zone lamps at the full draw distance.
- Enhanced also covers an explicit departure from the reference.
- No preset, row or command removes a reference light contributor (docs/lighting-and-shadow-model.md).

## Lever classification

Classes:

- **reference-visible**: the reference draws this effect. Reference mode keeps the reference value.
- **reference Config field**: the original client exposes the same choice in Config. Quality may set any reference value.
- **cost-only**: no visible change inside the 0.9 tolerance while the Reference levers are set. Quality may change it.
- **enhancement**: Kuluu draws something the reference does not. Reference mode sets the reference value.
- **not preset-owned**: host, interface, or debug preference. Neither axis changes it.

Evidence identities, unless a row states otherwise: reference pin `4cb22de`, game `30261102_0`, launcher baseline profile.

| Lever | Class | Reference value | Evidence and limits |
| --- | --- | --- | --- |
| `dynamic_lights` (row Lamp Shadows) | lamps are reference-visible and always on; lamp shadow maps are an enhancement | Off (`Vanilla`) at every level | Own San d'Oria Mog House, fixed crops: reference 63.8/63.7/48.0/68.6, Kuluu with lamps 54.4/54.1/47.4/70.2, without lamps 34.2/34.0/18.0/16.6 (`artifacts/gomb-c7a1/pair-mh-lamps.png`, `pair-mh-lightsoff.png`; kuluu-next-gomb). The reference has no Config switch for these lamps (`docs/config-page-observations.md`). A stored `Off` loads as `Vanilla`. |
| `shadowed_lights` (row Shadowed Lamps) | enhancement sub-lever | 1 to 4; inert without Lamp Shadows | A stored 0 loads as Lamp Shadows off with the default count. |
| `light_flicker` (row Lamp Light Flicker) | enhancement | Off | It acts on the evaluated lamp list, with or without Lamp Shadows. It belongs to `EnhancedLampFlickerPlugin`; the waveform has no reference counterpart (`zone_point_lights.rs`, `docs/optional-lamp-flicker-recovery-verification.json`). A file from before the lighting rows keeps it on only with Lamp Shadows. |
| `lamp_glow` (row Lamp Glow) | enhancement (Soft) | Authored | Soft replaces the additive blend of the authored glow sprites and keeps the sprites (`ffxi_particle_material.rs`). It is independent of Lamp Shadows and belongs to `EnhancedSoftGlowPlugin`. A file without the key loads Soft only with Lamp Shadows. |
| `model_light_count` | unused; the row is removed | kept in the file | The reference lights an actor with one lamp at most, chosen from the ground list of at most 4 (`docs/lighting-and-shadow-model.md`, F4). Lamp Shadows uses that list, else the 4 nearest lamps. |
| `draw_distance_scale` | reference Config field (Clipping Plane) from 0.5 to 1.0; enhancement above 1.0 | 1.0 in every cell; a user value from 0.5 to 1.0 keeps Reference | Clipping Plane positions 0 to 25 set both original draw factors to (value + 25) × 0.02, from 0.50 to 1.00. Far West Ronfaure trees disappear at the minimum (`docs/config-field-consumer-trials-20261120.json`). Kuluu also scales the zone fog range by this factor, and the original fog response is not observed. At 0.5 the Mog House walls fell from 54.6 to 36.9 mean luma (reference 63.8), so no Reference cell lowers it (`artifacts/fk50.36-c7a1/k2`, `k3`). The Config field binding belongs to kuluu-next-vxne.6. |
| `anti_aliasing` (MSAA, TAA, DLSS) | enhancement | Off | No original Config field (`artifacts/vxne2-spec/*.json`). The edge treatment of reference frames is not measured. |
| `neural_uplift` and NR strengths, `dlss_quality` | enhancement | NR off; tiers kept | Host DLSS features. They act only while DLSS is the anti-aliasing mode. |
| `texture_filtering` | enhancement above Bilinear; reference 3D sampling unknown | Bilinear | Reference HUD draws use nearest magnification and linear minification. Zone, model and cloud sampling are not observed (`docs/reference-citation-graphics-contracts.json`, line 432 entry). The anisotropic levels are Kuluu host choices. |
| `bloom_intensity` | enhancement | 0 | No original Config field. The baseline reference profile turns off host post effects (`.agents/skills/reference-client/SKILL.md`). |
| `volumetric_fog` | enhancement | Off | Same as bloom. |
| `fog_step_count` | cost (volumetric fog quality) | per level; inert | Used only with volumetric fog. The value is the number of ray steps for each 2x2 pixel quad. Its four pixels take a quarter of the steps each, and the quad averages them. A pixel at a depth edge averages only the pixels at about its own distance, so it can use fewer. |
| `depth_of_field`, `dof_aperture_f_stops` | enhancement | Off | Same as bloom. |
| `fov_deg` | reference-visible at the default; enhancement otherwise | 57.5 degrees (default) | Every level already used the default. The default derives from a legacy focal-length citation, which is not yet verified (`docs/reference-citation-graphics-contracts.json`, line 834 entry). |
| `character_shadow_cast` (row Character Sun Shadows) | enhancement | Off | Actors cast into the sun and moon shadow maps. An actor yields its ground shadow only while the light that lays it draws a map that includes the actor (`character_shadow.rs`). The original Config Shadows field offers High, Normal and Off character shadows. Their help texts are "detailed", "simple" and "remove" (`artifacts/vxne2-spec/misc.json`). |
| `zone_shadow_cast` (row Scenery Sun Shadows) | enhancement | Off | Scenery casts into the sun and moon maps, and into the lamp maps while Lamp Shadows is on. No original Config field. The legacy claim that the original draws no zone shadow map has no canonical evidence (`docs/reference-citation-graphics-contracts.json`, line 772 entry). |
| `shadow_map_size`, `shadow_cascade_count`, `shadow_max_distance` | cost | per level; N/A without a sun caster | Only the two casting levers above write into the sun shadow maps. Both are off in Reference. |
| `faithful_shadow_receive` | unused; the row is removed | kept in the file | Actors sample shadow maps exactly while a shadow caster is on. The reference draws no shadow term on an actor (`docs/lighting-and-shadow-model.md`, F6). |
| `realistic_character_lighting` | enhancement | FFXI shading | Kuluu shading model. |
| `character_render_path` | enhancement (Bevy path) | FFXI path | The Bevy path is a Kuluu alternative. |
| `enhanced_actor_arrival` | enhancement | Fade | Baseline fade observed in `docs/actor-arrival.md`. The dissolve belongs to `EnhancedActorArrivalPlugin`. |
| `render_scale` | cost | 1.0 at every level | Presets never change it. Values below 1.0 soften the image and values above 1.0 supersample. Both are explicit user choices. |
| `vsync`, `fps_cap`, `fullscreen`, `windowed_fullscreen` | not preset-owned (host) | kept | Host display and input preferences. |
| `camera_spring`, `camera_leash_yalms` | separate camera domain (`CameraPreferences`) | kept in the file, never applied | Every launch uses the one baseline camera. The Debug page Camera_leash row lasts for the session. |
| `chat_layout`, `debug_chat`, `ui_scale`, `mob_hp_under`, `minimap_radar` | separate HUD domain (`HudSettings`) | kept | Config and Debug page preferences. The mob HP gate needs its `enhanced-*` feature. |
| `zone_line_display` | not preset-owned | kept | Config page preference. Its row shows the Vanilla or Enhanced choice. |
| `vibration`, `ignore_knockback_self` | separate feedback domain (`InputFeedbackSettings`) | kept | Vibration has a Config row. The Debug-menu knockback gate needs its `enhanced-*` feature. |
| `dlss_menu_enabled` | not preset-owned (feature gate) | kept | Debug-menu gate for the DLSS rows. |

## Enhancement plugins

Each enhancement lever below has its own plugin. Omit the plugin to remove the enhancement at build time.

| Lever | Plugin | Group |
| --- | --- | --- |
| `anti_aliasing`, `dlss_quality` | `EnhancedAntiAliasingPlugin` | `EnhancedGraphicsPlugins` |
| `neural_uplift`, `nr_*` strengths | `EnhancedNeuralUpliftPlugin` | `EnhancedGraphicsPlugins` |
| `bloom_intensity` | `EnhancedBloomPlugin` | `EnhancedGraphicsPlugins` |
| `volumetric_fog`, `fog_step_count` | `EnhancedVolumetricFogPlugin` | `EnhancedGraphicsPlugins` |
| `depth_of_field`, `dof_aperture_f_stops` | `EnhancedDepthOfFieldPlugin` | `EnhancedGraphicsPlugins` |
| `character_shadow_cast` | `EnhancedCharacterShadowCastPlugin` | `EnhancedGraphicsPlugins` |
| `zone_shadow_cast` | `EnhancedZoneShadowCastPlugin` | `EnhancedGraphicsPlugins` |
| `realistic_character_lighting` | `EnhancedCharacterShadingPlugin` | `EnhancedGraphicsPlugins` |
| `texture_filtering` | `EnhancedTextureFilteringPlugin` | `EnhancedGraphicsPlugins` |
| `character_render_path` | `EnhancedCharacterRenderPathPlugin` | `EnhancedGraphicsPlugins` |
| `light_flicker` | `EnhancedLampFlickerPlugin` | `ZoneLightingPlugins` in `ViewerPlugins` |
| `dynamic_lights` shadows, `shadowed_lights` | `EnhancedPointShadowsPlugin` | `ZoneLightingPlugins` in `ViewerPlugins` |
| `lamp_glow` | `EnhancedSoftGlowPlugin` | `ZoneLightingPlugins` in `ViewerPlugins` |
| `enhanced_actor_arrival` | `EnhancedActorArrivalPlugin` | `ActorArrivalPlugins` in `ViewerPlugins` |

`ViewerPlugins` includes `EnhancedGraphicsPlugins` by default. `ViewerPlugins::reference()` omits it and the other four enhancement plugins.
The baseline arrival fade (`BaselineActorFadePlugin`) stays in both compositions.
Kuluu selects the composition with `KULUU_GRAPHICS_PLUGINS=enhanced|reference`. The default is `enhanced`.
Each plugin records its lever in `EnhancedGraphicsOwners`. Shared renderers read a lever through that resource or the `GraphicsLevers` system parameter.
An unowned lever acts at its reference value, and its menu row reads N/A and refuses steps. The stored `graphics.json` value is kept.
Reference settings never select these plugins. Composition tests show that the Reference cells keep the lamps without them.
Without `EnhancedPointShadowsPlugin`, a stored Lamp Shadows draws as off, and the Lamp Shadows row reads N/A.

## Menu behaviour

- The Graphics page "Quality" section has a Preset row and a Fidelity row. Both cycle in the in-game menu and the launcher.
- A Preset or Fidelity change on a named level selects that cell. It keeps user preferences, as before.
- Fidelity on Custom keeps the levers. Reference then applies the clamp.
- In Reference, a row change that leaves the clamp selects Enhanced. Examples: Lamp Shadows, flicker, MSAA, or draw distance above 1.0.
- A cost lever or a Config-field value inside its reference range keeps Reference.
- A row with an unmet prerequisite reads N/A and refuses steps. The stored value stays.
- `/lights` reconciles the axis in the same way.
- "Reset to Minimum" keeps the selected fidelity.

## Saved graphics.json migration

`kuluu/src/graphics_store.rs` reads files field by field.

- A file without `fidelity` predates this change. `GraphicsSettings::adopt_legacy_preset` assigns its axis.
  - Preset Minimum becomes the Reference Minimum cell. The authored lamps come back on and the draw distance returns to 1.0.
  - Every other preset, Custom included, keeps all its levers and becomes Enhanced.
- A file without `lighting_rows` predates the lamp rows. Its flicker stays on only with Lamp Shadows.
  A stored shadowed count of 0 loads as Lamp Shadows off with the default count.
- A file with `fidelity: "Reference"` whose levers leave the clamp loads as Enhanced. Only a hand edit can cause this.

## Verification profile

`scripts/run-client.py --graphics-profile minimal-ui` writes the Reference Minimum cell, with a 30 FPS cap.
The `saved` profile keeps the caller's file. The migration above applies to it.

Indoor frames taken with minimal-ui before this change drew no lamps.
They are darker than the reference. Do not use them for lighting comparisons.

//! The `draw_lights` read-only query: the lights in the uniforms of each drawn actor and zone
//! chunk.
//!
//! An actor's rows come from its uploaded skin uniform, and a chunk's from its material's point
//! uniform and its area's environment uniform. Field names follow the `lights` line of the
//! reference draw log (`scripts/reference-patches/fog-light-drawlog.patch`): `type` 1 is point
//! and 3 is directional, `dir` is the way the light travels, in guest axes. The shader still
//! drops a point light for a vertex past its range.

use std::collections::{BTreeMap, HashSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::dat_mzb::{AutoMzbOverlay, ZoneMeshLod};
use kuluu_render::ffxi_actor_render::FfxiRenderActor;
use kuluu_render::ffxi_zone_material::{
    FfxiZoneMaterial, ZoneGlobalLighting, ZoneLightBindings, ZonePointLighting,
};
use kuluu_render::graphics_settings::{EnhancedGraphicsOwners, GraphicsSettings};
use kuluu_render::skinned_ffxi_material::{
    FfxiInstanceSlot, FfxiLightingUniform, FfxiSkinRegistry, MAX_POINT_LIGHTS,
};
use kuluu_render::zone_point_lights::{strongest_point_light, ActiveSceneLights, ZonePointLight};

use super::{KeyMsg, StateQuery};

const POINT_TYPE: u8 = 1;
const DIRECTIONAL_TYPE: u8 = 3;

/// The optional actor id and placement name of one request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Filter {
    actor: Option<u32>,
    placement: Option<[u8; 16]>,
}

pub(super) fn parse_query(id: Option<String>, placement: Option<String>) -> Option<KeyMsg> {
    let actor = match id {
        Some(id) => Some(id.parse().ok()?),
        None => None,
    };
    let placement = match placement {
        Some(name) if !name.is_empty() && name.len() <= 16 => {
            let mut bytes = [0u8; 16];
            bytes[..name.len()].copy_from_slice(name.as_bytes());
            Some(bytes)
        }
        Some(_) => return None,
        None => None,
    };
    Some(KeyMsg::Query(StateQuery::DrawLights(Filter {
        actor,
        placement,
    })))
}

/// The world state one reading needs.
#[derive(SystemParam)]
pub struct Scene<'w, 's> {
    actors: Query<'w, 's, (&'static FfxiRenderActor, &'static GlobalTransform)>,
    actor_parts: Query<'w, 's, (&'static FfxiInstanceSlot, &'static ViewVisibility)>,
    chunks: Query<
        'w,
        's,
        (
            &'static MeshMaterial3d<FfxiZoneMaterial>,
            &'static ViewVisibility,
            &'static ChildOf,
        ),
    >,
    placements: Query<
        'w,
        's,
        (&'static GlobalTransform, Option<&'static ZoneMeshLod>),
        With<AutoMzbOverlay>,
    >,
    materials: Option<Res<'w, Assets<FfxiZoneMaterial>>>,
    registry: Option<Res<'w, FfxiSkinRegistry>>,
    graphics: Option<Res<'w, GraphicsSettings>>,
    owners: Option<Res<'w, EnhancedGraphicsOwners>>,
}

/// The light-count limits in force.
#[derive(Debug, Clone, Copy)]
struct Caps {
    model_light_count: u32,
    point_shadows: bool,
}

impl Caps {
    fn actor_point(self) -> usize {
        if self.point_shadows {
            (self.model_light_count as usize).min(MAX_POINT_LIGHTS)
        } else {
            1
        }
    }
}

struct ActorDraw<'a> {
    id: u32,
    position: Vec3,
    lighting: &'a FfxiLightingUniform,
    candidates: &'a [u32],
}

struct ChunkDraw<'a> {
    placement: Option<String>,
    position: Vec3,
    area: u32,
    meshes: u32,
    bindings: ZoneLightBindings,
    points: ZonePointLighting,
    environment: &'a FfxiLightingUniform,
}

pub(super) fn reading(controls: &super::HostControlRequests, filter: Filter) -> serde_json::Value {
    let scene = &controls.draw_lights;
    let (Some(registry), Some(materials), Some(zone), Some(active), Some(graphics)) = (
        scene.registry.as_deref(),
        scene.materials.as_deref(),
        controls.zone_lighting.as_deref(),
        controls.point_lights.as_deref(),
        scene.graphics.as_deref(),
    ) else {
        return unavailable();
    };
    let caps = Caps {
        model_light_count: ffxi_dat::mzb::LIGHT_REFERENCE_COUNT as u32,
        point_shadows: EnhancedGraphicsOwners::of(scene.owners.as_deref()).point_shadows(graphics),
    };
    let drawn: HashSet<u32> = scene
        .actor_parts
        .iter()
        .filter(|(_, visibility)| visibility.get())
        .map(|(slot, _)| slot.0)
        .collect();
    let actors = scene
        .actors
        .iter()
        .filter(|(actor, _)| actor.instance_slots().iter().any(|s| drawn.contains(s)))
        .map(|(actor, transform)| ActorDraw {
            id: actor.world_id,
            position: transform.translation(),
            lighting: &registry.skin(actor.skin_slot()).lighting,
            candidates: actor.point_light_candidates(),
        })
        .collect();
    response(
        active,
        caps,
        filter,
        actors,
        chunk_draws(scene, materials, zone),
    )
}

/// One row for each drawn placement and light binding; a placement's submeshes share it.
fn chunk_draws<'a>(
    scene: &Scene,
    materials: &Assets<FfxiZoneMaterial>,
    zone: &'a ZoneGlobalLighting,
) -> Vec<ChunkDraw<'a>> {
    let mut rows = BTreeMap::new();
    for (material, visibility, parent) in &scene.chunks {
        if !visibility.get() {
            continue;
        }
        let Ok((transform, lod)) = scene.placements.get(parent.parent()) else {
            continue;
        };
        let Some(material) = materials.get(&material.0) else {
            continue;
        };
        rows.entry((parent.parent(), material.area_id, material.light_bindings))
            .or_insert_with(|| ChunkDraw {
                placement: lod.map(|lod| placement_text(&lod.placement)),
                position: transform.translation(),
                area: material.area_id,
                meshes: 0,
                bindings: material.light_bindings,
                points: material.point_lighting,
                environment: zone.1.get(&material.area_id).unwrap_or(&zone.0),
            })
            .meshes += 1;
    }
    rows.into_values().collect()
}

fn placement_text(name: &[u8]) -> String {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

fn generator(light: &ZonePointLight) -> String {
    placement_text(&light.light_id.to_le_bytes())
}

/// Bevy axes to guest axes.
fn guest(v: Vec3) -> [f32; 3] {
    [v.x, -v.y, -v.z]
}

fn directional_row(
    slot: String,
    diffuse: Vec3,
    travel: Vec3,
    lamp: Option<&ZonePointLight>,
) -> serde_json::Value {
    serde_json::json!({
        "slot": slot,
        "type": DIRECTIONAL_TYPE,
        "diffuse": diffuse.to_array(),
        "dir": guest(travel),
        "position": null,
        "range": null,
        "attenuation": null,
        "generator": lamp.map(generator),
    })
}

fn point_row(
    slot: usize,
    position: Vec4,
    color: Vec4,
    attenuation: Vec4,
    lamp: Option<&ZonePointLight>,
) -> serde_json::Value {
    serde_json::json!({
        "slot": format!("point{slot}"),
        "type": POINT_TYPE,
        "diffuse": color.truncate().to_array(),
        "dir": null,
        "position": guest(position.truncate()),
        "range": color.w,
        "attenuation": attenuation.truncate().to_array(),
        "generator": lamp.map(generator),
    })
}

fn environment_rows(uniform: &FfxiLightingUniform) -> Vec<serde_json::Value> {
    [
        ("dir0", uniform.dir0_dir, uniform.dir0_color),
        ("dir1", uniform.dir1_dir, uniform.dir1_color),
    ]
    .into_iter()
    .filter_map(|(slot, direction, color)| {
        let diffuse = color.truncate() * color.w;
        (diffuse != Vec3::ZERO)
            .then(|| directional_row(slot.to_owned(), diffuse, direction.truncate(), None))
    })
    .collect()
}

fn actor_row(lights: &[ZonePointLight], actor: &ActorDraw) -> serde_json::Value {
    let lighting = actor.lighting;
    let candidates = || {
        actor
            .candidates
            .iter()
            .filter_map(|&i| lights.get(i as usize))
    };
    let mut enabled = environment_rows(lighting);
    let slots = lighting
        .point_pos
        .iter()
        .zip(&lighting.point_color)
        .zip(&lighting.point_atten);
    for (slot, ((&position, &color), &attenuation)) in slots.enumerate() {
        // A negative range marks a lamp the CPU turned into a directional light.
        if color.w < 0.0 {
            let lamp = strongest_point_light(actor.position, lights, actor.candidates)
                .map(|best| best.light);
            enabled.push(directional_row(
                format!("point{slot}"),
                color.truncate(),
                -position.truncate(),
                lamp,
            ));
        } else if color.w > 0.0 {
            let lamp = candidates().find(|light| light.world_pos == position.truncate());
            enabled.push(point_row(slot, position, color, attenuation, lamp));
        }
    }
    serde_json::json!({
        "id": actor.id,
        "position": guest(actor.position),
        "lights": enabled.len(),
        "enabled": enabled,
        "candidates": candidates().map(generator).collect::<Vec<_>>(),
    })
}

fn chunk_row(lights: &[ZonePointLight], chunk: &ChunkDraw) -> serde_json::Value {
    let bound = || chunk.bindings.iter().flatten();
    let mut enabled = environment_rows(chunk.environment);
    let points = &chunk.points;
    let slots = points
        .positions
        .iter()
        .zip(&points.colors)
        .zip(&points.attenuation);
    for (slot, ((&position, &color), &attenuation)) in slots.enumerate() {
        if color.w <= 0.0 {
            continue;
        }
        let lamp = bound()
            .filter_map(|id| lights.iter().find(|light| light.light_id == *id))
            .find(|light| light.world_pos == position.truncate());
        enabled.push(point_row(slot, position, color, attenuation, lamp));
    }
    serde_json::json!({
        "placement": chunk.placement,
        "position": guest(chunk.position),
        "area": chunk.area,
        "meshes": chunk.meshes,
        "lights": enabled.len(),
        "enabled": enabled,
        "bound": bound().map(|id| placement_text(&id.to_le_bytes())).collect::<Vec<_>>(),
    })
}

fn response(
    active: &ActiveSceneLights,
    caps: Caps,
    filter: Filter,
    actors: Vec<ActorDraw>,
    chunks: Vec<ChunkDraw>,
) -> serde_json::Value {
    let lights = active.lights.as_slice();
    let placement = filter.placement.map(|name| placement_text(&name));
    let skip_actors = filter.actor.is_none() && placement.is_some();
    let skip_chunks = placement.is_none() && filter.actor.is_some();
    let actors: Vec<_> = actors
        .iter()
        .filter(|actor| !skip_actors && filter.actor.is_none_or(|id| id == actor.id))
        .map(|actor| actor_row(lights, actor))
        .collect();
    let chunks: Vec<_> = chunks
        .iter()
        .filter(|chunk| {
            !skip_chunks
                && placement
                    .as_ref()
                    .is_none_or(|name| chunk.placement.as_ref() == Some(name))
        })
        .map(|chunk| chunk_row(lights, chunk))
        .collect();
    serde_json::json!({
        "query": "draw_lights",
        "status": "ok",
        "sources": {
            "actors": "uploaded_skin_uniform",
            "chunks": "material_point_uniform_and_area_uniform",
        },
        "caps": {
            "actor_point": caps.actor_point(),
            "chunk_point": ffxi_dat::mzb::LIGHT_REFERENCE_COUNT,
            "model_light_count": caps.model_light_count,
            "point_shadows": caps.point_shadows,
        },
        "actors": actors,
        "chunks": chunks,
    })
}

pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({
        "query": "draw_lights",
        "status": "unavailable",
        "actors": [],
        "chunks": [],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::zone_point_lights::{actor_directional_point_light, LightElement};

    const CAPS: Caps = Caps {
        model_light_count: 8,
        point_shadows: false,
    };

    fn lamp(id: &[u8; 4], x: f32) -> ZonePointLight {
        ZonePointLight {
            light_id: u32::from_le_bytes(*id),
            world_pos: Vec3::new(x, 2.0, 0.0),
            color: Vec3::ONE,
            range: 30.0,
            attenuation: 0.25,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: Default::default(),
            life: None,
            weather: None,
            element: LightElement::default(),
        }
    }

    /// The default uniform carries a lit `dir0`; this one holds no light.
    fn unlit() -> FfxiLightingUniform {
        FfxiLightingUniform {
            dir0_color: Vec4::ZERO,
            ..Default::default()
        }
    }

    fn chunk<'a>(
        placement: Option<&str>,
        lights: &[ZonePointLight],
        environment: &'a FfxiLightingUniform,
    ) -> ChunkDraw<'a> {
        let mut bindings = ZoneLightBindings::default();
        let mut points = ZonePointLighting::default();
        for (slot, light) in lights.iter().take(bindings.len()).enumerate() {
            bindings[slot] = Some(light.light_id);
            points.positions[slot] = light.world_pos.extend(0.0);
            points.colors[slot] = light.color.extend(light.range);
        }
        ChunkDraw {
            placement: placement.map(str::to_owned),
            position: Vec3::new(1.0, 2.0, 3.0),
            area: 0,
            meshes: 2,
            bindings,
            points,
            environment,
        }
    }

    fn five_lamps() -> ActiveSceneLights {
        ActiveSceneLights {
            lights: [b"la00", b"la01", b"la02", b"la03", b"la04"]
                .into_iter()
                .zip(1u8..)
                .map(|(id, x)| lamp(id, f32::from(x)))
                .collect(),
        }
    }

    #[test]
    fn query_parses_its_two_optional_filters() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"draw_lights"}"#),
            Some(KeyMsg::Query(StateQuery::DrawLights(filter))) if filter == Filter::default()
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"draw_lights","id":"7","placement":"wall"}"#),
            Some(KeyMsg::Query(StateQuery::DrawLights(Filter {
                actor: Some(7),
                placement: Some(_),
            })))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"draw_lights","id":"x"}"#).is_none());
        assert!(KeyMsg::from_json_line(r#"{"query":"draw_lights","clear":true}"#).is_none());
    }

    #[test]
    fn more_lamps_than_the_caps_show_only_what_the_uniforms_hold() {
        let active = five_lamps();
        let candidates = [0, 1, 2, 3];
        let mut lighting = FfxiLightingUniform {
            dir0_dir: Vec3::NEG_Y.extend(0.0),
            dir0_color: Vec4::ONE,
            ..Default::default()
        };
        (
            lighting.point_pos,
            lighting.point_color,
            lighting.point_atten,
        ) = actor_directional_point_light(Vec3::ZERO, &active.lights, &candidates);
        let environment = unlit();
        let out = response(
            &active,
            CAPS,
            Filter::default(),
            vec![ActorDraw {
                id: 7,
                position: Vec3::ZERO,
                lighting: &lighting,
                candidates: &candidates,
            }],
            vec![chunk(None, &active.lights, &environment)],
        );
        assert_eq!(out["status"], "ok");
        assert_eq!(out["caps"]["actor_point"], 1);
        assert_eq!(out["caps"]["chunk_point"], 4);
        let actor = &out["actors"][0];
        assert_eq!(actor["lights"], 2);
        assert_eq!(
            actor["enabled"][0]["dir"],
            serde_json::json!([0.0, 1.0, 0.0])
        );
        assert_eq!(actor["enabled"][1]["type"], 3);
        assert_eq!(actor["enabled"][1]["generator"], "la00");
        assert_eq!(actor["candidates"].as_array().map(Vec::len), Some(4));
        let chunk = &out["chunks"][0];
        assert_eq!(chunk["lights"], 4);
        assert_eq!(chunk["enabled"][3]["generator"], "la03");
        assert_eq!(chunk["enabled"][3]["type"], 1);
        assert_eq!(
            chunk["enabled"][3]["position"],
            serde_json::json!([4.0, -2.0, -0.0])
        );
    }

    #[test]
    fn a_draw_with_no_lights_reports_zero() {
        let lighting = unlit();
        let out = response(
            &ActiveSceneLights { lights: Vec::new() },
            CAPS,
            Filter::default(),
            vec![ActorDraw {
                id: 7,
                position: Vec3::ZERO,
                lighting: &lighting,
                candidates: &[],
            }],
            vec![chunk(None, &[], &lighting)],
        );
        assert_eq!(out["actors"][0]["lights"], 0);
        assert_eq!(out["chunks"][0]["lights"], 0);
    }

    #[test]
    fn each_filter_keeps_only_its_own_rows() {
        let lighting = FfxiLightingUniform::default();
        let run = |filter| {
            let actor = |id| ActorDraw {
                id,
                position: Vec3::ZERO,
                lighting: &lighting,
                candidates: &[],
            };
            response(
                &ActiveSceneLights { lights: Vec::new() },
                CAPS,
                filter,
                vec![actor(7), actor(8)],
                vec![
                    chunk(Some("wall"), &[], &lighting),
                    chunk(None, &[], &lighting),
                ],
            )
        };
        let by_actor = run(Filter {
            actor: Some(8),
            placement: None,
        });
        assert_eq!(by_actor["actors"].as_array().map(Vec::len), Some(1));
        assert_eq!(by_actor["actors"][0]["id"], 8);
        assert_eq!(by_actor["chunks"].as_array().map(Vec::len), Some(0));
        let mut name = [0u8; 16];
        name[..4].copy_from_slice(b"wall");
        let by_placement = run(Filter {
            actor: None,
            placement: Some(name),
        });
        assert_eq!(by_placement["actors"].as_array().map(Vec::len), Some(0));
        assert_eq!(by_placement["chunks"].as_array().map(Vec::len), Some(1));
        assert_eq!(by_placement["chunks"][0]["placement"], "wall");
    }

    #[test]
    fn point_shadows_raise_the_actor_cap_to_the_light_count() {
        let caps = Caps {
            model_light_count: 64,
            point_shadows: true,
        };
        assert_eq!(caps.actor_point(), MAX_POINT_LIGHTS);
    }
}

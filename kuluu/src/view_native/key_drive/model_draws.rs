//! The `model_draws` read-only query: which actors the main view submits meshes for this frame.
//!
//! It is Kuluu's side of `scripts/reference_model_draws.py`, which records the reference's actor
//! model calls for each frame. Here an actor is `submitted` when at least one of its actor meshes
//! is in the operator camera's visible mesh list, that is after visibility and frustum culling.
//! Visible-list membership does not prove that pixels reach the screen: occlusion is not tested.
//! `bounds` is the world min and max corner over an actor's mesh bounds, null without any.
//!
//! `draw_alpha` gives the least and greatest value over an actor's parts of each draw record field
//! that scales the drawn alpha, null when no part has a record. `reveal` and `composite_gain` belong
//! to the arrival fade, and a `composite_gain` of 0 means that no such fade runs. `blended_meshes`
//! counts the parts whose material blends; the others test alpha. `event_opacity` is the opacity an
//! event set, null without one.
//!
//! The reply also carries the Character Models Displayed and Clipping Plane positions and the
//! clipping factors in effect, so a paired worker can record the settings beside the actors.
//! Kuluu has no Character Models Displayed budget, so no actor is held back by that setting.
//!
//! `plates` lists each overhead nameplate billboard by entity id with its `Visibility` and
//! `ViewVisibility`. `despawn` lists each dead mob's despawn phase and seconds since its death
//! latch, and `routine_alpha`, the opacity a routine colour stage gives the body (null with no
//! such stage). A death batch check reads body removal and plate removal from these two lists.
//!
//! `shadow_light` is the unit vector toward the light that lays an actor's ground shadow (Bevy
//! axes), and `point_light` the one toward the lamp it follows, null when the area light wins.

use std::any::TypeId;
use std::collections::BTreeMap;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{InheritedVisibility, ViewVisibility, VisibleEntities};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::actor_draw_budget::BudgetCulled;
use kuluu_render::character_shadow::ShadowLight;
use kuluu_render::dat_mzb::ClippingPlane;
use kuluu_render::despawn_sequence::{ActorDespawnSequence, DespawnPhase};
use kuluu_render::ffxi_actor_render::{CutsceneOpacity, FfxiActorMeshChild, FfxiRenderActor};
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::nameplate_billboard::NameplateBillboard;
use kuluu_render::pose_update_gate::PoseUpdateGate;
use kuluu_render::routine_colour::RoutineActorColour;
use kuluu_render::skinned_ffxi_material::{
    FfxiInstance, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial,
};
use kuluu_render::{OperatorCamera, WorldEntity};

const CHARACTER_MODELS: ConfigKey = ConfigKey::new("character_models");
const CLIPPING_PLANE: ConfigKey = ConfigKey::new("clipping_plane");

/// The world state one reading needs.
#[derive(SystemParam)]
pub struct Scene<'w, 's> {
    views: Query<'w, 's, &'static VisibleEntities, With<OperatorCamera>>,
    meshes: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static InheritedVisibility>,
            Option<&'static ViewVisibility>,
            Option<&'static Aabb>,
            Option<&'static GlobalTransform>,
            Option<&'static FfxiInstanceSlot>,
            Option<&'static MeshMaterial3d<FfxiSkinnedMaterial>>,
        ),
        With<FfxiActorMeshChild>,
    >,
    registry: Option<Res<'w, FfxiSkinRegistry>>,
    materials: Option<Res<'w, Assets<FfxiSkinnedMaterial>>>,
    event_opacities: Query<'w, 's, &'static CutsceneOpacity>,
    budget_culled: Query<'w, 's, (), With<BudgetCulled>>,
    parents: Query<'w, 's, &'static ChildOf>,
    owners: Query<'w, 's, &'static WorldEntity>,
    transforms: Query<'w, 's, &'static Transform>,
    shadow_lights: Query<'w, 's, (&'static WorldEntity, &'static ShadowLight)>,
    values: Option<Res<'w, ConfigFieldValues>>,
    clipping: Option<Res<'w, ClippingPlane>>,
    schedules: Query<'w, 's, &'static FfxiRenderActor>,
    gate: Option<Res<'w, PoseUpdateGate>>,
    plates: Query<
        'w,
        's,
        (
            &'static NameplateBillboard,
            &'static Visibility,
            Option<&'static ViewVisibility>,
        ),
    >,
    sequences: Query<
        'w,
        's,
        (
            &'static WorldEntity,
            &'static ActorDespawnSequence,
            Option<&'static RoutineActorColour>,
        ),
    >,
}

/// The least and greatest value of each alpha field over the draw records of an actor's parts.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DrawAlpha {
    opacity: [f32; 2],
    tint_alpha: [f32; 2],
    reveal: [f32; 2],
    composite_gain: [f32; 2],
}

impl DrawAlpha {
    fn of(record: &FfxiInstance) -> Self {
        Self {
            opacity: [record.opacity; 2],
            tint_alpha: [record.tint.w; 2],
            reveal: [record.reveal; 2],
            composite_gain: [record.composite_gain; 2],
        }
    }

    fn join(self, other: Self) -> Self {
        let span = |a: [f32; 2], b: [f32; 2]| [a[0].min(b[0]), a[1].max(b[1])];
        Self {
            opacity: span(self.opacity, other.opacity),
            tint_alpha: span(self.tint_alpha, other.tint_alpha),
            reveal: span(self.reveal, other.reveal),
            composite_gain: span(self.composite_gain, other.composite_gain),
        }
    }

    fn json(self) -> serde_json::Value {
        serde_json::json!({
            "opacity": self.opacity,
            "tint_alpha": self.tint_alpha,
            "reveal": self.reveal,
            "composite_gain": self.composite_gain,
        })
    }
}

/// Mesh counts of one actor, keyed by its world entity id.
#[derive(Debug, Default, PartialEq)]
struct ActorRow {
    act_index: u16,
    kind: serde_json::Value,
    meshes: u32,
    visible_meshes: u32,
    /// Parts whose InheritedVisibility is true.
    inherited_meshes: u32,
    /// Parts whose ViewVisibility is true.
    view_meshes: u32,
    /// The Character Models Displayed budget left this body out.
    budget_culled: bool,
    /// The owner's Transform translation (Bevy world, y up) when it has one.
    pos: Option<Vec3>,
    /// World min and max corner over the parts' bounds.
    bounds: Option<(Vec3, Vec3)>,
    draw_alpha: Option<DrawAlpha>,
    /// Parts whose material blends instead of testing alpha.
    blended_meshes: u32,
    event_opacity: Option<f32>,
}

pub(super) fn reading(scene: &Scene) -> serde_json::Value {
    let Some(view) = scene.views.iter().next() else {
        return unavailable();
    };
    let visible: std::collections::HashSet<Entity> =
        view.get(TypeId::of::<Mesh3d>()).iter().copied().collect();
    let mut rows: BTreeMap<u32, ActorRow> = BTreeMap::new();
    let mut unowned = 0u32;
    for (mesh, inherited, view_vis, aabb, transform, slot, material) in &scene.meshes {
        let owner = scene
            .parents
            .iter_ancestors(mesh)
            .find_map(|ancestor| scene.owners.get(ancestor).ok().map(|o| (o, ancestor)));
        let Some((owner, owner_entity)) = owner else {
            unowned += 1;
            continue;
        };
        let row = rows.entry(owner.id).or_insert_with(|| ActorRow {
            act_index: owner.act_index,
            kind: serde_json::to_value(owner.kind).unwrap_or(serde_json::Value::Null),
            pos: scene
                .transforms
                .get(owner_entity)
                .ok()
                .map(|t| t.translation),
            event_opacity: scene.event_opacities.get(owner_entity).ok().map(|o| o.0),
            ..default()
        });
        row.meshes += 1;
        row.inherited_meshes += u32::from(inherited.is_some_and(|v| v.get()));
        row.view_meshes += u32::from(view_vis.is_some_and(|v| v.get()));
        row.budget_culled = scene.budget_culled.contains(owner_entity);
        row.visible_meshes += u32::from(visible.contains(&mesh));
        if let Some((slot, registry)) = slot.zip(scene.registry.as_deref()) {
            let part = DrawAlpha::of(registry.instance(slot.0));
            row.draw_alpha = Some(row.draw_alpha.map_or(part, |all| all.join(part)));
        }
        row.blended_meshes += u32::from(
            material
                .zip(scene.materials.as_deref())
                .and_then(|(material, materials)| materials.get(&material.0))
                .is_some_and(|material| material.fading),
        );
        if let Some((aabb, transform)) = aabb.zip(transform) {
            let affine = transform.affine();
            let (center, half) = (Vec3::from(aabb.center), Vec3::from(aabb.half_extents));
            for i in 0..8 {
                let sign = Vec3::new(
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { -1.0 } else { 1.0 },
                    if i & 4 == 0 { -1.0 } else { 1.0 },
                );
                let p = affine.transform_point3(center + sign * half);
                let (lo, hi) = row.bounds.get_or_insert((p, p));
                (*lo, *hi) = (lo.min(p), hi.max(p));
            }
        }
    }
    let mut reply = response(
        &rows,
        unowned,
        scene.values.as_deref(),
        scene.clipping.as_deref(),
    );
    // Cumulative pose publications per actor, for the Animation Frame Rate cadence.
    let totals: BTreeMap<u32, (u64, u64)> = scene
        .schedules
        .iter()
        .map(|actor| (actor.world_id, actor.pose_schedule.totals()))
        .collect();
    let shadow_lights: BTreeMap<u32, Vec3> = scene
        .shadow_lights
        .iter()
        .map(|(owner, light)| (owner.id, light.direction()))
        .collect();
    let point_lights: BTreeMap<u32, Vec3> = scene
        .schedules
        .iter()
        .filter_map(|actor| Some((actor.world_id, actor.shadow_point_light()?)))
        .collect();
    if let Some(actors) = reply["actors"].as_array_mut() {
        for row in actors {
            let id = row["id"].as_u64().and_then(|id| u32::try_from(id).ok());
            if let Some((published, held)) = id.and_then(|id| totals.get(&id)) {
                row["pose_published"] = (*published).into();
                row["pose_held"] = (*held).into();
            }
            let axes = |lights: &BTreeMap<u32, Vec3>| {
                id.and_then(|id| lights.get(&id)).map(Vec3::to_array)
            };
            row["shadow_light"] = serde_json::json!(axes(&shadow_lights));
            row["point_light"] = serde_json::json!(axes(&point_lights));
        }
    }
    reply["pose_gate"] = scene.gate.as_deref().map_or(
        serde_json::Value::Null,
        |gate| serde_json::json!({"throttle": gate.throttle(), "frame": gate.frame()}),
    );
    reply["plates"] = plates_json(scene);
    reply["despawn"] = despawn_json(scene);
    reply
}

fn plates_json(scene: &Scene) -> serde_json::Value {
    let mut plates: Vec<_> = scene
        .plates
        .iter()
        .map(|(plate, visibility, view)| {
            (
                plate.entity_id,
                serde_json::json!({
                    "id": plate.entity_id,
                    "shown": *visibility != Visibility::Hidden,
                    "in_view": view.map(|v| v.get()),
                }),
            )
        })
        .collect();
    plates.sort_by_key(|(id, _)| *id);
    plates.into_iter().map(|(_, plate)| plate).collect()
}

fn phase_name(phase: DespawnPhase) -> &'static str {
    match phase {
        DespawnPhase::Hold => "hold",
        DespawnPhase::Fade => "fade",
        DespawnPhase::Gone => "gone",
        DespawnPhase::Disappeared => "disappeared",
    }
}

fn despawn_json(scene: &Scene) -> serde_json::Value {
    let mut rows: Vec<_> = scene
        .sequences
        .iter()
        .map(|(owner, sequence, colour)| {
            (
                owner.id,
                serde_json::json!({
                    "id": owner.id,
                    "phase": phase_name(sequence.phase),
                    "elapsed": sequence.elapsed,
                    "draws_body": sequence.phase.draws_body(),
                    "draws_nameplate": sequence.phase.draws_nameplate(),
                    "routine_alpha": colour.map(RoutineActorColour::alpha),
                }),
            )
        })
        .collect();
    rows.sort_by_key(|(id, _)| *id);
    rows.into_iter().map(|(_, row)| row).collect()
}

fn response(
    rows: &BTreeMap<u32, ActorRow>,
    unowned_meshes: u32,
    values: Option<&ConfigFieldValues>,
    clipping: Option<&ClippingPlane>,
) -> serde_json::Value {
    let actors: Vec<_> = rows
        .iter()
        .map(|(id, row)| {
            serde_json::json!({
                "id": id,
                "act_index": row.act_index,
                "kind": row.kind,
                "meshes": row.meshes,
                "visible_meshes": row.visible_meshes,
                "inherited_meshes": row.inherited_meshes,
                "view_meshes": row.view_meshes,
                "budget_culled": row.budget_culled,
                "submitted": row.visible_meshes > 0,
                "pos": row.pos.map(|p| serde_json::json!({"x": p.x, "y": p.y, "z": p.z})),
                "bounds": row.bounds.map(|(lo, hi)| [lo.to_array(), hi.to_array()]),
                "draw_alpha": row.draw_alpha.map(DrawAlpha::json),
                "blended_meshes": row.blended_meshes,
                "event_opacity": row.event_opacity,
            })
        })
        .collect();
    let submitted = rows.values().filter(|row| row.visible_meshes > 0).count();
    serde_json::json!({
        "query": "model_draws",
        "status": "ok",
        "actors_with_meshes": rows.len(),
        "actors_submitted": submitted,
        "unowned_meshes": unowned_meshes,
        "character_models": values.map(|v| v.get(CHARACTER_MODELS)),
        "clipping_plane": values.map(|v| v.get(CLIPPING_PLANE)),
        "clipping_factors": clipping.map(|c| serde_json::json!({"world": c.world, "actors": c.actors})),
        "actors": actors,
    })
}

/// The reply when the world could not be read.
pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({"query": "model_draws", "status": "resources_unavailable"})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use bevy::ecs::system::SystemState;
    use kuluu_render::hud::config_page::ConfigKeyExt;
    use kuluu_render::skinned_ffxi_material::{BodyTextures, FfxiSkinnedMaterialCache};
    use kuluu_snapshot::EntityKind;

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"model_draws"}"#),
            Some(KeyMsg::Query(StateQuery::ModelDraws))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"model_draws","id":"x"}"#).is_none());
    }

    fn read(world: &mut World) -> serde_json::Value {
        let mut state: SystemState<Scene> = SystemState::new(world);
        let scene = state.get(world).unwrap();
        reading(&scene)
    }

    #[test]
    fn no_operator_camera_reports_unavailable() {
        let mut world = World::new();
        assert_eq!(read(&mut world)["status"], "resources_unavailable");
        assert_eq!(unavailable()["status"], "resources_unavailable");
    }

    #[test]
    fn actors_count_their_visible_meshes() {
        let mut world = World::new();
        let actor = |world: &mut World, id, act_index| {
            world
                .spawn(WorldEntity {
                    id,
                    act_index,
                    kind: EntityKind::Pc,
                })
                .id()
        };
        let near = actor(&mut world, 0x0100_0001, 5);
        let far = actor(&mut world, 0x0100_0002, 9);
        // A mesh two levels below its actor, as under a skeleton node.
        let node = world.spawn(ChildOf(near)).id();
        let near_body = world.spawn((FfxiActorMeshChild, ChildOf(node))).id();
        world.spawn((FfxiActorMeshChild, ChildOf(near)));
        world.spawn((FfxiActorMeshChild, ChildOf(far)));
        world.spawn(FfxiActorMeshChild);
        let mut list = VisibleEntities::default();
        list.push(near_body, TypeId::of::<Mesh3d>());
        world.spawn((OperatorCamera, list));
        let mut values = ConfigFieldValues::default();
        values.set(CHARACTER_MODELS, 25);
        world.insert_resource(values);
        world.insert_resource(ClippingPlane::from_position(0));

        let out = read(&mut world);
        assert_eq!(out["status"], "ok");
        assert_eq!(out["actors_with_meshes"], 2);
        assert_eq!(out["actors_submitted"], 1);
        assert_eq!(out["unowned_meshes"], 1);
        assert_eq!(out["character_models"], 25);
        assert_eq!(out["clipping_plane"], CLIPPING_PLANE.initial());
        assert_eq!(out["clipping_factors"]["actors"], 0.5);
        let actors = out["actors"].as_array().unwrap();
        assert_eq!(actors[0]["act_index"], 5);
        assert_eq!(actors[0]["kind"], "pc");
        assert_eq!(actors[0]["meshes"], 2);
        assert_eq!(actors[0]["visible_meshes"], 1);
        assert_eq!(actors[0]["submitted"], true);
        assert_eq!(actors[1]["submitted"], false);
    }

    /// An actor that is submitted can still draw nothing, so the reply names what its parts'
    /// draw records and materials do to the pixels.
    #[test]
    fn an_actor_reports_the_alpha_its_parts_draw_with() {
        let mut world = World::new();
        world.spawn((OperatorCamera, VisibleEntities::default()));
        let mut registry = FfxiSkinRegistry::default();
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let mut parts = Vec::new();
        for (opacity, tint_alpha, fading) in [(0.25, 1.0, true), (1.0, 0.5, false)] {
            let slot = registry.alloc_instance(FfxiInstance {
                opacity,
                tint: Vec4::new(1.0, 1.0, 1.0, tint_alpha),
                ..default()
            });
            let material = cache.get_for_phase(BodyTextures::default(), fading, &mut materials);
            parts.push((FfxiInstanceSlot(slot), MeshMaterial3d(material)));
        }
        world.insert_resource(registry);
        world.insert_resource(materials);
        let owner = |id| WorldEntity {
            id,
            act_index: 1,
            kind: EntityKind::Npc,
        };
        let drawn = world.spawn((owner(1), CutsceneOpacity(0.25))).id();
        for part in parts {
            world.spawn((FfxiActorMeshChild, part, ChildOf(drawn)));
        }
        let bare = world.spawn(owner(2)).id();
        world.spawn((FfxiActorMeshChild, ChildOf(bare)));

        let out = read(&mut world);
        assert_eq!(
            out["actors"][0]["draw_alpha"],
            serde_json::json!({
                "opacity": [0.25, 1.0],
                "tint_alpha": [0.5, 1.0],
                "reveal": [1.0, 1.0],
                "composite_gain": [0.0, 0.0],
            })
        );
        assert_eq!(out["actors"][0]["blended_meshes"], 1);
        assert_eq!(out["actors"][0]["event_opacity"], 0.25);
        assert_eq!(out["actors"][1]["draw_alpha"], serde_json::Value::Null);
        assert_eq!(out["actors"][1]["blended_meshes"], 0);
        assert_eq!(out["actors"][1]["event_opacity"], serde_json::Value::Null);
    }

    #[test]
    fn plates_and_despawn_phases_are_listed_by_entity_id() {
        let mut world = World::new();
        world.spawn((OperatorCamera, VisibleEntities::default()));
        let plate = |id, visibility| {
            (
                NameplateBillboard {
                    entity_id: id,
                    kind: EntityKind::Mob,
                    base_name: "Synmob".into(),
                    rastered: None,
                    last_alpha: 1.0,
                    next_key_check_frame: 0,
                },
                visibility,
            )
        };
        world.spawn(plate(0x0111_0002, Visibility::Hidden));
        world.spawn(plate(0x0111_0001, Visibility::Inherited));
        world.spawn((
            WorldEntity {
                id: 0x0111_0002,
                act_index: 2,
                kind: EntityKind::Mob,
            },
            ActorDespawnSequence {
                elapsed: 19.0,
                phase: DespawnPhase::Disappeared,
            },
        ));
        world.spawn((
            WorldEntity {
                id: 0x0111_0003,
                act_index: 3,
                kind: EntityKind::Mob,
            },
            ActorDespawnSequence {
                elapsed: 2.0,
                phase: DespawnPhase::Hold,
            },
            RoutineActorColour::starting([128.0; 4], [128, 128, 128, 0], 0, true),
        ));

        let out = read(&mut world);
        let plates = out["plates"].as_array().unwrap();
        assert_eq!(plates[0]["id"], 0x0111_0001);
        assert_eq!(plates[0]["shown"], true);
        assert_eq!(plates[1]["shown"], false);
        assert_eq!(plates[1]["in_view"], false);
        let despawn = out["despawn"].as_array().unwrap();
        assert_eq!(despawn.len(), 2);
        assert_eq!(despawn[0]["phase"], "disappeared");
        assert_eq!(despawn[0]["draws_body"], false);
        assert_eq!(despawn[0]["draws_nameplate"], false);
        assert!(despawn[0]["routine_alpha"].is_null());
        assert_eq!(despawn[1]["phase"], "hold");
        assert_eq!(despawn[1]["routine_alpha"], 0.0);
    }

    #[test]
    fn missing_settings_read_as_null() {
        let out = response(&BTreeMap::new(), 0, None, None);
        assert_eq!(out["status"], "ok");
        assert!(out["character_models"].is_null() && out["clipping_factors"].is_null());
    }
}

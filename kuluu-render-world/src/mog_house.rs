#![cfg(not(target_arch = "wasm32"))]

//! Mog House scene features.
//!
//! [`PlacedFurnitureViewPlugin`] draws the furnishings the player has placed,
//! from [`SceneSnapshot::furnishings`]. It reconciles the drawn set against
//! the snapshot every frame, so entry, Layout changes, leaving, and a zone or
//! session reset all take the same path. It does not depend on the Layout UI.
//!
//! The pose of a furnishing comes from
//! [`ffxi_dat::furnishing::FurnishingRecord::placed_pose`] and the model from
//! [`ffxi_dat::vehicle::static_model_file_id`], the reference's furniture model
//! map. A statue, campfire or other skeleton furnishing is drawn as a prop
//! actor that plays its idle motion; a mannequin is a prop actor built as a PC
//! look holding its pose; other models are drawn from their static meshes. The
//! model file's auto-run generators run on the drawn furnishing. In the rooms
//! the reference blocks in, a furnishing that is not raised carries a
//! [`FurnitureCollisionBox`], which the walker treats as solid. A guest sees
//! the host's furniture, which the server sends in the guest's safes.
//!
//! [`SceneSnapshot::furnishings`]: kuluu_snapshot::SceneSnapshot::furnishings

use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{futures_lite::future, AsyncComputeTaskPool, Task};
use ffxi_dat::furnishing::{
    is_skeleton_prop, room_blocks_movement, FurnishingCell, FurnishingTable,
    FURNISHING_DATA_FILE_ID,
};
use ffxi_dat::vehicle::static_model_file_id;
use kuluu_snapshot::{FurnishingPlacement, SceneSnapshot};

use kuluu_render_actors::actor_arrival::ActorArrivalSystems;
use kuluu_render_actors::ffxi_actor_render::{
    colour_prop_actors, publish_prop_arrivals, spawn_prop_actors, tick_prop_actors,
    ActorLookPublished, PropActorArrives, PropActorLoad,
};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_gfx::action_assets::{
    parse_action_bytes, ActionAssets, ActorAutoRunEffects, EffectFileLoad,
};
use kuluu_render_gfx::dat_mmb::LoadMmbRequest;

/// The Mog House scene features. The reference baseline draws placed
/// furniture, plays the job-change effect, draws the Layout editor's grid and
/// preview, looks at the mannequin being dressed and opens Gardening.
pub struct MogHousePlugins;

impl PluginGroup for MogHousePlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(PlacedFurnitureViewPlugin)
            .add(kuluu_render_effects::scheduler_runtime::JobChangeEffectPlugin)
            .add(crate::mog_layout::MogLayoutPlugin)
            .add(crate::mog_mannequin_view::MogMannequinViewPlugin)
            .add(GardeningPlugin)
    }
}

/// Owns entry into the Gardening menus. The session builds their levels and
/// packets, and only a confirmed Gardening row or `/garden` opens them.
pub struct GardeningPlugin;

impl Plugin for GardeningPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneState>();
        app.world_mut().resource_mut::<SceneState>().gardening_menu = true;
    }
}

/// Spawns and despawns placed furniture to match the latest snapshot.
pub struct PlacedFurnitureViewPlugin;

/// Runs the reconciliation, after the scene snapshot has been applied.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlacedFurnitureSet;

impl Plugin for PlacedFurnitureViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ActorLookPublished>()
            .init_resource::<FurnishingTableSource>()
            .add_systems(
                Update,
                (
                    sync_placed_furniture,
                    request_furniture_models,
                    spawn_prop_actors,
                    publish_prop_arrivals.before(ActorArrivalSystems),
                    tick_prop_actors,
                    colour_prop_actors,
                )
                    .chain()
                    .in_set(PlacedFurnitureSet)
                    .after(kuluu_render_actors::scene::sync_entities_system),
            );
    }
}

/// One drawn furnishing. The model's meshes or prop actor are its children.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(crate::mog_mannequin_view::TurntableHeading)]
pub struct PlacedFurniture(pub FurnishingPlacement);

/// The plant in a drawn flowerpot. Its MMB meshes are its children.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedPlant(pub FurnishingPlacement);

/// The solid box of a drawn furnishing, as its corners in model space. It
/// turns with the entity's transform.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FurnitureCollisionBox {
    pub min: Vec3,
    pub max: Vec3,
}

/// Height of a plant model's origin above its pot's (VA 0x101CF030).
const PLANT_RAISE: f32 = 0.3;

/// A furnishing model whose MMB chunks are being read. Once they are known,
/// the model is requested with the holding entity as its parent.
#[derive(Component)]
pub(crate) struct LoadingFurnitureModel {
    file_id: u32,
    task: Task<FurnitureModelRead>,
    /// The model file's effects, when it has auto-run generators.
    effects: Option<Arc<ActionAssets>>,
    /// The chunks once read, held while the floor under the model has no
    /// lighting yet.
    chunks: Option<Vec<usize>>,
    /// Frames the chunks have waited for the floor's lighting.
    unlit_frames: u16,
}

/// Frames a read model waits for the floor's lights before it is requested
/// without them, as on a floor with no lighting.
const UNLIT_WAIT_FRAMES: u16 = 150;

/// The lighting a read model is requested with, or `None` while it still
/// waits for the floor's lights.
fn request_lighting(
    ground: Option<kuluu_render_gfx::dat_mzb::GroundLighting>,
    waited_frames: u16,
) -> Option<kuluu_render_gfx::dat_mzb::GroundLighting> {
    if waited_frames >= UNLIT_WAIT_FRAMES {
        return Some(ground.unwrap_or_default());
    }
    ground
}

impl LoadingFurnitureModel {
    pub(crate) fn start(root: Arc<ffxi_dat::DatRoot>, file_id: u32) -> Self {
        Self {
            file_id,
            task: AsyncComputeTaskPool::get()
                .spawn(async move { read_furniture_model(&root, file_id) }),
            effects: None,
            chunks: None,
            unlit_frames: 0,
        }
    }
}

/// What the background read takes from a furnishing model file.
pub(crate) struct FurnitureModelRead {
    pub(crate) chunks: Vec<usize>,
    pub(crate) effects: Option<Arc<ActionAssets>>,
}

pub(crate) fn read_furniture_model(root: &ffxi_dat::DatRoot, file_id: u32) -> FurnitureModelRead {
    let effects = root
        .resolve(file_id)
        .ok()
        .and_then(|location| std::fs::read(location.path_under(root)).ok())
        .and_then(|bytes| auto_run_effects(&bytes));
    FurnitureModelRead {
        chunks: crate::static_look_model::mmb_chunks(root, file_id),
        effects,
    }
}

/// The effects of a model file whose generators or sounds run by themselves,
/// such as the glow of a mature plant.
///
/// A furnishing, plant or ship model is read on demand, outside the zone read
/// that doubles vertex colour, so its meshes keep the authored bytes
/// (docs/fence-pillar-model-effects-static-20261225.md, Mog House furnishings).
pub(crate) fn auto_run_effects(model: &[u8]) -> Option<Arc<ActionAssets>> {
    let (_, mut assets, _) = parse_action_bytes(model);
    assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    let runs = assets.particle_defs.values().any(|def| def.auto_run)
        || assets.sound_defs.values().any(|def| def.auto_run);
    runs.then(|| Arc::new(assets))
}

/// The furnishing table, read once from the install.
#[derive(Resource, Default)]
pub(crate) enum FurnishingTableSource {
    #[default]
    Unread,
    Reading(Task<Option<FurnishingTable>>),
    Ready(Option<Arc<FurnishingTable>>),
}

impl FurnishingTableSource {
    /// The table once it has been read. `Some(None)` means the install has
    /// no readable table, so nothing is drawn.
    pub(crate) fn poll(
        &mut self,
        root: Option<&Arc<ffxi_dat::DatRoot>>,
    ) -> Option<Option<Arc<FurnishingTable>>> {
        match self {
            Self::Unread => {
                let root = root?.clone();
                *self = Self::Reading(AsyncComputeTaskPool::get().spawn(async move {
                    let location = root.resolve(FURNISHING_DATA_FILE_ID).ok()?;
                    let bytes = std::fs::read(location.path_under(&root)).ok()?;
                    FurnishingTable::parse(&bytes)
                }));
                None
            }
            Self::Reading(task) => {
                let table = future::block_on(future::poll_once(task))?;
                if table.is_none() {
                    warn!("furnishing table unreadable; placed furniture is not drawn");
                }
                *self = Self::Ready(table.map(Arc::new));
                None
            }
            Self::Ready(table) => Some(table.clone()),
        }
    }
}

/// The placements the current room shows: in any Mog House, the furnishings
/// stored on the floor the player stands on.
pub(crate) fn shown_placements(
    snapshot: &SceneSnapshot,
) -> impl Iterator<Item = &FurnishingPlacement> {
    let floor = snapshot
        .myroom
        .map(|room| u8::from(room.sub_map == ffxi_proto::decode::ServerLoginMyroom::SUB_MAP_2F));
    // A visitor's safes hold the host's placed items: LSB sends them in
    // place of the visitor's own, and the reference draws them.
    let in_room = snapshot.self_in_mog_house();
    snapshot
        .furnishings
        .iter()
        .filter(move |placement| in_room && Some(placement.floor) == floor)
}

/// The transform and model file of `placement` as the room of `room_model`
/// draws it, with its solid box. `None` when it has no pose or no model.
pub(crate) fn placed_furnishing(
    table: &FurnishingTable,
    room_model: u16,
    placement: &FurnishingPlacement,
) -> Option<(Transform, u32, Option<FurnitureCollisionBox>)> {
    let record = table.record(placement.item)?;
    let file_id = static_model_file_id(u32::from(placement.item))?;
    let (position, yaw) = record.placed_pose(room_model, cell(placement))?;
    let transform = crate::transport::native_model_transform(Vec3::from_array(position), yaw);
    let solid = record
        .collision_box(position[1])
        .filter(|_| room_blocks_movement(room_model, placement.floor))
        .map(|(min, max)| FurnitureCollisionBox {
            min: Vec3::from_array(min),
            max: Vec3::from_array(max),
        });
    Some((transform, file_id, solid))
}

fn cell(placement: &FurnishingPlacement) -> FurnishingCell {
    FurnishingCell {
        floor: placement.floor,
        column: placement.column,
        level: placement.level,
        row: placement.row,
        rotation: placement.rotation,
    }
}

/// Whether `new` is the furnishing of `old`, looking the same, in another cell.
fn only_moved(old: &FurnishingPlacement, new: &FurnishingPlacement) -> bool {
    *new == FurnishingPlacement {
        column: new.column,
        level: new.level,
        row: new.row,
        rotation: new.rotation,
        ..*old
    }
}

/// The transform and model file of the plant in `placement`, or `None` when it
/// is no flowerpot or its stage draws no plant.
fn plant_transform(
    table: &FurnishingTable,
    placement: &FurnishingPlacement,
    pot: Transform,
) -> Option<(Transform, u32)> {
    if !table.record(placement.item)?.is_flowerpot() {
        return None;
    }
    let word = table.plant_model_word(placement.seed, placement.growth)?;
    let file_id = static_model_file_id(word)?;
    Some((plant_pose(pot), file_id))
}

/// Where the plant of a flowerpot at `pot` stands.
pub(crate) fn plant_pose(pot: Transform) -> Transform {
    pot.with_translation(pot.translation + Vec3::Y * PLANT_RAISE)
}

fn sync_placed_furniture(
    mut commands: Commands,
    scene: Res<SceneState>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    mut source: ResMut<FurnishingTableSource>,
    drawn: Query<(Entity, &PlacedFurniture, &Transform)>,
    plants: Query<(Entity, &PlacedPlant)>,
) {
    let Some(table) = source.poll(dat_root.get()) else {
        return;
    };
    let shown: Vec<FurnishingPlacement> = shown_placements(&scene.snapshot).copied().collect();
    let room_model = scene.snapshot.myroom.map_or(0, |room| room.model);
    // A furnishing that only changed cell keeps its drawn model: reading it
    // again would take it off the floor for that time.
    let mut moved = Vec::new();
    for (entity, furniture, _) in &drawn {
        if shown.contains(&furniture.0) {
            continue;
        }
        let new_cell = shown
            .iter()
            .find(|placement| only_moved(&furniture.0, placement))
            .zip(table.as_deref())
            .and_then(|(placement, table)| {
                Some((*placement, placed_furnishing(table, room_model, placement)?))
            });
        let Some((placement, (transform, _, solid))) = new_cell else {
            commands.entity(entity).despawn();
            continue;
        };
        let mut furniture = commands.entity(entity);
        furniture.insert((PlacedFurniture(placement), transform));
        match solid {
            Some(solid) => furniture.insert(solid),
            None => furniture.remove::<FurnitureCollisionBox>(),
        };
        moved.push(placement);
    }
    for (entity, plant) in &plants {
        if shown.contains(&plant.0) {
            continue;
        }
        let new_cell = moved
            .iter()
            .find(|placement| only_moved(&plant.0, placement))
            .zip(table.as_deref())
            .and_then(|(placement, table)| {
                let (pot, ..) = placed_furnishing(table, room_model, placement)?;
                Some((*placement, plant_pose(pot)))
            });
        match new_cell {
            Some((placement, pose)) => {
                commands
                    .entity(entity)
                    .insert((PlacedPlant(placement), pose));
            }
            None => commands.entity(entity).despawn(),
        }
    }
    let Some(table) = table else {
        return;
    };
    for placement in shown {
        if moved.contains(&placement)
            || drawn
                .iter()
                .any(|(_, furniture, _)| furniture.0 == placement)
        {
            continue;
        }
        let Some((transform, file_id, solid)) = placed_furnishing(&table, room_model, &placement)
        else {
            continue;
        };
        let mut furniture = commands.spawn((
            PlacedFurniture(placement),
            kuluu_render_core::components::InGameEntity,
            transform,
            Visibility::default(),
        ));
        if let Some(solid) = solid {
            furniture.insert(solid);
        }
        if let Some(root) = dat_root.get().cloned() {
            if let Some(look) = placement.mannequin {
                furniture.insert((
                    PropActorLoad::mannequin(root.clone(), look),
                    PropActorArrives,
                ));
            } else if is_skeleton_prop(placement.item) {
                furniture.insert(PropActorLoad::start(root, file_id));
            } else {
                furniture.insert(LoadingFurnitureModel::start(root, file_id));
            }
        }
        let Some((transform, file_id)) = plant_transform(&table, &placement, transform) else {
            continue;
        };
        let mut plant = commands.spawn((
            PlacedPlant(placement),
            kuluu_render_core::components::InGameEntity,
            transform,
            Visibility::default(),
        ));
        if let Some(root) = dat_root.get().cloned() {
            plant.insert(LoadingFurnitureModel::start(root, file_id));
        }
    }
}

/// Requests each read model with the lights and area of the floor under it,
/// so it is lit like the room's own models. The reference lit a placed bed
/// like the floor around it (Layout frames s10_placed and s12b on Bead
/// kuluu-next-f6s0.24.3.3).
fn request_furniture_models(
    mut commands: Commands,
    mut loading: Query<(Entity, &Transform, &mut LoadingFurnitureModel)>,
    collision: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    mut models: MessageWriter<LoadMmbRequest>,
) {
    for (entity, transform, mut pending) in &mut loading {
        if pending.chunks.is_none() {
            if let Some(read) = future::block_on(future::poll_once(&mut pending.task)) {
                pending.chunks = Some(read.chunks);
                pending.effects = read.effects;
            }
        }
        if pending.chunks.is_none() {
            continue;
        }
        let ground = collision
            .as_ref()
            .and_then(|collision| collision.lighting_at(transform.translation));
        let Some(ground) = request_lighting(ground, pending.unlit_frames) else {
            pending.unlit_frames += 1;
            continue;
        };
        for chunk_idx in pending.chunks.take().unwrap_or_default() {
            models.write(LoadMmbRequest {
                light_bindings: ground.lights,
                area_id: ground.area,
                file_id: pending.file_id,
                chunk_idx,
                world_pos: transform.translation,
                entity_id: None,
                parent: Some(entity),
                world_transform: None,
                mirrored_winding: false,
                lod: None,
                door: None,
                slot: 0,
                sub_area_link: 0,
                voyage_backdrop: false,
            });
        }
        if let Some(assets) = pending.effects.take() {
            commands
                .entity(entity)
                .insert(ActorAutoRunEffects { assets });
        }
        commands.entity(entity).remove::<LoadingFurnitureModel>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::MyRoom;

    #[test]
    fn the_gardening_menu_comes_only_from_its_plugin() {
        let without = MogHousePlugins.build().disable::<GardeningPlugin>();
        assert!(!without.enabled::<GardeningPlugin>());
        assert!(without.enabled::<PlacedFurnitureViewPlugin>());
        assert!(MogHousePlugins.build().enabled::<GardeningPlugin>());

        let mut app = App::new();
        app.init_resource::<SceneState>();
        assert!(!app.world().resource::<SceneState>().gardening_menu);
        app.add_plugins(GardeningPlugin);
        app.update();
        assert!(app.world().resource::<SceneState>().gardening_menu);
    }

    #[test]
    fn installed_furnishing_effect_meshes_keep_raw_vertex_colors() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const ITEM_IDS: std::ops::Range<u32> = 0..0x1000;
        let (kept, parsed) = ITEM_IDS
            .filter_map(static_model_file_id)
            .filter_map(|id| std::fs::read(root.resolve(id).ok()?.path_under(&root)).ok())
            .find_map(|bytes| {
                let kept = auto_run_effects(&bytes).filter(|assets| !assets.d3ms.is_empty())?;
                Some((kept, parse_action_bytes(&bytes).1))
            })
            .expect("a furnishing with an effect mesh");
        let raw = ffxi_dat::d3m::VERTEX_COLOR_DIVISOR / ffxi_dat::d3m::RAW_VERTEX_COLOR_DIVISOR;
        let mut lit = 0;
        for (name, mesh) in &parsed.d3ms {
            for (d, k) in mesh.vertices.iter().zip(&kept.d3ms[name].vertices) {
                for (d, k) in d.color.into_iter().zip(k.color) {
                    assert!((k - d * raw).abs() < 1e-6, "{d} -> {k}");
                    lit += usize::from(d > 0.0);
                }
            }
        }
        assert!(lit > 0);
    }

    #[test]
    fn a_model_waits_for_the_floor_lights_and_then_goes_without() {
        let lit = kuluu_render_gfx::dat_mzb::GroundLighting {
            area: 3,
            ..Default::default()
        };
        assert_eq!(request_lighting(Some(lit), 0), Some(lit));
        assert_eq!(request_lighting(None, 0), None);
        assert_eq!(
            request_lighting(None, UNLIT_WAIT_FRAMES),
            Some(Default::default())
        );
    }

    fn bed() -> FurnishingPlacement {
        FurnishingPlacement {
            container: 1,
            slot: 2,
            item: 2,
            floor: 0,
            column: 0,
            level: 0,
            row: 6,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        }
    }

    fn table() -> FurnishingTable {
        let mut body = vec![0u8; 0x400 * 8];
        body[2 * 8..3 * 8].copy_from_slice(&[0, 0, 2, 0, 4, 6, 0x46, 0]);
        body[217 * 8..218 * 8].copy_from_slice(&[0x08, 0, 217, 0, 1, 1, 0, 0]);
        body[0x27A * 8..0x27B * 8].copy_from_slice(&[1, 0, 0x7A, 0x0E, 1, 1, 0xF0, 0]);
        let mut dat = b"furn".to_vec();
        let units = (16 + body.len()) / 16;
        dat.extend_from_slice(&(0x59u32 | (units as u32) << 7).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend_from_slice(&body);
        // One seed kind with stages 0..=2; only stage 2 has a model.
        let plants: [u32; 6] = [1, 8, 3, 999, 999, 0xE7];
        let units = (16 + plants.len() * 4).div_ceil(16);
        dat.extend_from_slice(b"mode");
        dat.extend_from_slice(&(0x5Bu32 | (units as u32) << 7).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend(plants.iter().flat_map(|w| w.to_le_bytes()));
        dat.resize(dat.len().next_multiple_of(16), 0);
        FurnishingTable::parse(&dat).unwrap()
    }

    fn snapshot(placements: Vec<FurnishingPlacement>, sub_map: Option<u8>) -> SceneSnapshot {
        SceneSnapshot {
            furnishings: placements,
            myroom: sub_map.map(|sub_map| MyRoom {
                model: 0x0101,
                sub_map,
            }),
            ..Default::default()
        }
    }

    fn app(snap: SceneSnapshot) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins)
            .add_message::<LoadMmbRequest>()
            .insert_resource(kuluu_render_core::snapshot::SceneState {
                snapshot: snap,
                ..Default::default()
            })
            .insert_resource(kuluu_render_core::dat_root::SharedDatRoot::default())
            .insert_resource(FurnishingTableSource::Ready(Some(Arc::new(table()))))
            .add_systems(Update, sync_placed_furniture);
        app
    }

    fn drawn(app: &mut App) -> Vec<FurnishingPlacement> {
        let mut query = app.world_mut().query::<&PlacedFurniture>();
        query.iter(app.world()).map(|f| f.0).collect()
    }

    #[test]
    fn any_mog_house_shows_the_furniture_of_the_current_floor() {
        let upstairs = FurnishingPlacement { floor: 1, ..bed() };
        let shown = |snap: &SceneSnapshot| shown_placements(snap).copied().collect::<Vec<_>>();
        assert_eq!(shown(&snapshot(vec![bed(), upstairs], Some(0))), [bed()]);
        assert_eq!(shown(&snapshot(vec![bed(), upstairs], Some(2))), [upstairs]);
        assert!(shown(&snapshot(vec![bed()], None)).is_empty(), "outside");
        let mut guest = snapshot(vec![bed()], Some(0));
        guest.mh_guest = Some(true);
        assert_eq!(shown(&guest), [bed()], "another player's room");
    }

    #[test]
    fn the_bed_pose_uses_its_footprint_and_the_furniture_model_map() {
        let (transform, file_id, _) = placed_furnishing(&table(), 0x101, &bed()).unwrap();
        assert_eq!(file_id, 0x80A1);
        let expected = crate::transport::native_model_transform(Vec3::new(-4.8, 0.0, -1.8), 0.0);
        assert!(transform.translation.distance(expected.translation) < 1e-5);
        let clock = FurnishingPlacement {
            item: 0xE7A,
            column: 3,
            rotation: 3,
            ..bed()
        };
        let (transform, _, solid) = placed_furnishing(&table(), 0x101, &clock).unwrap();
        let wall = crate::transport::native_model_transform(
            Vec3::new(-6.5, -3.0, 0.0),
            3.0 * std::f32::consts::FRAC_PI_2,
        );
        assert!(transform.translation.distance(wall.translation) < 1e-5);
        assert_eq!(solid, None, "a wall item does not block");
    }

    #[test]
    fn a_drawn_floor_furnishing_is_solid_until_it_leaves() {
        let mut home = snapshot(vec![bed()], Some(0));
        home.myroom = home.myroom.map(|room| MyRoom {
            model: 0x0121,
            ..room
        });
        let mut app = app(home);
        app.update();
        let boxes = |app: &mut App| {
            let mut query = app.world_mut().query::<&FurnitureCollisionBox>();
            query.iter(app.world()).copied().collect::<Vec<_>>()
        };
        let drawn = boxes(&mut app);
        assert_eq!(drawn.len(), 1);
        assert!(
            drawn[0].min.distance(Vec3::new(-1.2, -1.0, -1.8)) < 1e-5,
            "{drawn:?}"
        );
        assert!(
            drawn[0].max.distance(Vec3::new(1.2, 0.35, 1.8)) < 1e-5,
            "{drawn:?}"
        );
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .myroom = None;
        app.update();
        assert!(boxes(&mut app).is_empty());
    }

    #[test]
    fn a_furnishing_that_changes_cell_keeps_its_entity() {
        let mannequin = |row, pose| FurnishingPlacement {
            row,
            mannequin: Some(kuluu_snapshot::Mannequin {
                race: 1,
                pose,
                look: [0; 9],
            }),
            ..bed()
        };
        let mut app = app(snapshot(vec![mannequin(6, 0)], Some(0)));
        app.update();
        let only = |app: &mut App| {
            let mut query = app
                .world_mut()
                .query::<(Entity, &PlacedFurniture, &Transform)>();
            let (entity, furniture, transform) = query.single(app.world()).unwrap();
            (entity, furniture.0, transform.translation)
        };
        let (entity, ..) = only(&mut app);
        let place = |app: &mut App, placement| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .furnishings = vec![placement];
            app.update();
        };

        place(&mut app, mannequin(9, 0));
        let (kept, placement, at) = only(&mut app);
        assert_eq!((kept, placement), (entity, mannequin(9, 0)));
        let (pose, ..) = placed_furnishing(&table(), 0x101, &mannequin(9, 0)).unwrap();
        assert_eq!(at, pose.translation);

        place(&mut app, mannequin(9, 1));
        assert_ne!(only(&mut app).0, entity, "another pose is another model");
    }

    #[test]
    fn a_grown_flowerpot_draws_its_plant_above_it() {
        let pot = |growth| FurnishingPlacement {
            item: 217,
            growth,
            seed: 1,
            mannequin: None,
            ..bed()
        };
        let plants = |app: &mut App| {
            let mut query = app.world_mut().query::<(&PlacedPlant, &Transform)>();
            query
                .iter(app.world())
                .map(|(plant, transform)| (plant.0, transform.translation))
                .collect::<Vec<_>>()
        };
        let mut app = app(snapshot(vec![pot(1)], Some(0)));
        app.update();
        assert!(plants(&mut app).is_empty(), "no model at this stage");

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .furnishings = vec![pot(2)];
        app.update();
        let (transform, ..) = placed_furnishing(&table(), 0x101, &pot(2)).unwrap();
        assert_eq!(
            plants(&mut app),
            [(pot(2), transform.translation + Vec3::Y * 0.3)]
        );

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .myroom = None;
        app.update();
        assert!(plants(&mut app).is_empty(), "leaving the room");
    }

    #[test]
    fn entering_spawns_and_leaving_despawns_the_furniture() {
        let mut app = app(snapshot(vec![bed()], Some(0)));
        app.update();
        assert_eq!(drawn(&mut app), [bed()]);
        app.update();
        assert_eq!(
            drawn(&mut app).len(),
            1,
            "a steady snapshot keeps one entity"
        );

        let moved = FurnishingPlacement { row: 7, ..bed() };
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .furnishings = vec![moved];
        app.update();
        assert_eq!(drawn(&mut app), [moved], "a changed cell is followed");

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .myroom = None;
        app.update();
        assert!(drawn(&mut app).is_empty(), "leaving the room");
    }
}

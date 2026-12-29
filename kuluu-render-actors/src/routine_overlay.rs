//! The body overlay stages of routines: a texture drawn again over an actor's body.
//!
//! Stages 0x54 and 0x40 attach a texture to the routine's actor for the stage's frames. Stage 0x46
//! moves the overlay colour, and stages 0x42 and 0x43 move the texture offset on U and V.
//! Stages 0x55, 0x41, 0x47, 0x44 and 0x45 do the same on the routine's target.
//! The stage rules are on `ffxi_dat::scheduler::StageKind::OverlayTexture`. The level-up
//! routine (`main` in ROM/13/35.DAT) uses the actor's set to draw its blue-white glow. Blizzard IV
//! (`tsp0` in ROM/11/25.DAT) uses the target's set to draw ice over the body it hits.
//!
//! The state sits on the wire entity, so it outlives a look publication that replaces the
//! render root. While a texture is attached, each body part gets an overlay draw: a child
//! entity that shares the part's mesh and instance record, with the additive overlay variant
//! of [`FfxiSkinnedMaterial`]. That variant also binds the part's body texture, because it
//! shades the body again to add the overlay in gamma space. A detach despawns the draws, and
//! they despawn with their part.
//! The state ends when the wire entity despawns, as on a zone change.
//!
//! The `0x88` lock of another routine task ([`RoutineColourLock`]) blocks the colour stages
//! `0x46` and `0x47`, but not the texture and offset stages
//! (docs/charts/effects-routine-colour-stage.md).

use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use ffxi_dat::scheduler::{OverlayAxis, OverlayStage, StageKind};
use kuluu_render_gfx::action_assets::{ActionAssets, GlobalEffectDir};
use kuluu_render_gfx::skinned_ffxi_material::{
    BodyTextures, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial, FfxiSkinnedMaterialCache,
};

use crate::ffxi_actor_render::{FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot};
use crate::routine_colour::RoutineColourLock;
use crate::routine_timeline::{stage_dat_assets, ActiveSchedulers, SchedulerStageEvent};
use kuluu_render_core::frame_clock::ROUTINE_FPS;

/// The overlay texture offset wraps at this value on each axis.
const OFFSET_WRAP: f32 = 2.0;

/// Orders the overlay systems: stage consumption, the task update, then the draws.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoutineOverlaySystems;

/// Marks an overlay draw, the child of a body part that draws the part's overlay.
#[derive(Component, Debug)]
pub struct BodyOverlayDraw;

/// A texture attached by an overlay texture stage.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachedOverlay {
    pub name: [u8; 4],
    pub texture: Handle<Image>,
}

/// One texture stage's hold on the overlay.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TextureTask {
    name: [u8; 4],
    frames: u16,
    elapsed_frames: f32,
}

/// A move of a value from `from` to `to` over `frames` routine frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ramp<T> {
    from: T,
    to: T,
    frames: u16,
    elapsed_frames: f32,
}

impl<T> Ramp<T> {
    fn progress(&self) -> f32 {
        if self.frames == 0 {
            1.0
        } else {
            (self.elapsed_frames / f32::from(self.frames)).clamp(0.0, 1.0)
        }
    }

    fn done(&self) -> bool {
        self.elapsed_frames >= f32::from(self.frames)
    }
}

/// Routine frames left on each running part of an overlay. Zero where nothing runs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OverlayFramesLeft {
    /// The attached texture's hold.
    pub texture: f32,
    pub colour: f32,
    /// The offset moves as (U, V).
    pub offset: [f32; 2],
}

/// The body overlay state of an actor, on its wire entity.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct RoutineBodyOverlay {
    attached: Option<AttachedOverlay>,
    texture_tasks: Vec<TextureTask>,
    /// The overlay colour as `[r, g, b, a]` bytes. All zero at rest.
    colour: [u8; 4],
    colour_ramp: Option<Ramp<[u8; 4]>>,
    /// The texture offset as (U, V). Zero at rest.
    offset: [f32; 2],
    offset_ramps: [Option<Ramp<f32>>; 2],
}

impl RoutineBodyOverlay {
    pub fn attached(&self) -> Option<&AttachedOverlay> {
        self.attached.as_ref()
    }

    pub fn colour(&self) -> [u8; 4] {
        self.colour
    }

    pub fn offset(&self) -> [f32; 2] {
        self.offset
    }

    pub fn frames_left(&self) -> OverlayFramesLeft {
        fn left<T>(ramp: &Option<Ramp<T>>) -> f32 {
            ramp.as_ref().map_or(0.0, |ramp| {
                (f32::from(ramp.frames) - ramp.elapsed_frames).max(0.0)
            })
        }
        let texture = self.attached.as_ref().map_or(0.0, |attached| {
            self.texture_tasks
                .iter()
                .filter(|task| task.name == attached.name)
                .map(|task| f32::from(task.frames) - task.elapsed_frames)
                .fold(0.0, f32::max)
        });
        OverlayFramesLeft {
            texture,
            colour: left(&self.colour_ramp),
            offset: std::array::from_fn(|i| left(&self.offset_ramps[i])),
        }
    }

    /// Attaches `texture` for `frames`, replacing any attached texture.
    pub fn attach(&mut self, name: [u8; 4], texture: Handle<Image>, frames: u16) {
        self.attached = Some(AttachedOverlay { name, texture });
        self.texture_tasks.push(TextureTask {
            name,
            frames,
            elapsed_frames: 0.0,
        });
    }

    /// Starts a colour move from the current colour. A new move replaces a running one.
    pub fn start_colour(&mut self, to: [u8; 4], frames: u16) {
        if frames == 0 {
            self.colour = to;
            self.colour_ramp = None;
            return;
        }
        self.colour_ramp = Some(Ramp {
            from: self.colour,
            to,
            frames,
            elapsed_frames: 0.0,
        });
    }

    /// Ends a running colour move. The colour stays where the move had taken it.
    pub fn stop_colour(&mut self) {
        self.colour_ramp = None;
    }

    /// Starts an offset move on `axis` from the current offset. A stage with 0 frames sets the
    /// offset to `to` at once and ends a move that runs on the axis. Routines use it to restart
    /// the scroll: Army's Paeon and the level-up glow each set 0.0 before their move
    /// (docs/overlay-scroll-restart-paired-implement-084c-w110-20261224.json).
    pub fn start_offset(&mut self, axis: OverlayAxis, to: f32, frames: u16) {
        let i = axis_index(axis);
        if frames == 0 {
            self.offset[i] = to % OFFSET_WRAP;
            self.offset_ramps[i] = None;
            return;
        }
        self.offset_ramps[i] = Some(Ramp {
            from: self.offset[i],
            to,
            frames,
            elapsed_frames: 0.0,
        });
    }

    /// Advances every task by `frames` routine frames. A texture task that ends detaches the
    /// overlay only if the attached texture is still the one it attached.
    pub fn advance(&mut self, frames: f32) {
        if let Some(ramp) = &mut self.colour_ramp {
            ramp.elapsed_frames += frames;
            let p = ramp.progress();
            self.colour = std::array::from_fn(|i| {
                let (from, to) = (f32::from(ramp.from[i]), f32::from(ramp.to[i]));
                (from + (to - from) * p) as u8
            });
            if ramp.done() {
                self.colour_ramp = None;
            }
        }
        for (i, slot) in self.offset_ramps.iter_mut().enumerate() {
            let Some(ramp) = slot else {
                continue;
            };
            ramp.elapsed_frames += frames;
            self.offset[i] = (ramp.from + (ramp.to - ramp.from) * ramp.progress()) % OFFSET_WRAP;
            if ramp.done() {
                *slot = None;
            }
        }
        let mut ended = Vec::new();
        self.texture_tasks.retain_mut(|task| {
            task.elapsed_frames += frames;
            let done = task.elapsed_frames >= f32::from(task.frames);
            if done {
                ended.push(task.name);
            }
            !done
        });
        for name in ended {
            if self.attached.as_ref().is_some_and(|a| a.name == name) {
                self.attached = None;
            }
        }
    }

    /// The overlay colour as the shader reads it.
    fn shader_colour(&self) -> Vec4 {
        Vec4::from_array(self.colour.map(|c| f32::from(c) / 255.0))
    }
}

fn axis_index(axis: OverlayAxis) -> usize {
    match axis {
        OverlayAxis::U => 0,
        OverlayAxis::V => 1,
    }
}

/// The asset tiers an overlay texture stage searches, and the image store it adds to.
#[derive(SystemParam)]
pub struct OverlayTextureSources<'w, 's> {
    scheds: Query<'w, 's, &'static ActiveSchedulers>,
    entity_assets: Query<'w, 's, &'static ActionAssets>,
    children: Query<'w, 's, &'static Children>,
    render_actors: Query<'w, 's, &'static FfxiRenderActor>,
    global: Option<Res<'w, GlobalEffectDir>>,
    images: ResMut<'w, Assets<Image>>,
}

impl OverlayTextureSources<'_, '_> {
    /// Finds the texture `ev` names in the routine's DAT, then the actor's model DATs, then
    /// the global effect DAT, the order sound stages search. The level-up texture `hit3` is in
    /// the global one. Each tier is searched by DatId and then by internal name. A target stage
    /// also searches from the routine's actor: the target's own DATs are not a tier.
    fn resolve(&mut self, ev: &SchedulerStageEvent) -> Option<Handle<Image>> {
        let model_assets = self
            .children
            .get(ev.actor)
            .ok()
            .and_then(|c| {
                c.iter()
                    .find_map(|child| self.render_actors.get(child).ok())
            })
            .map(FfxiRenderActor::action_assets);
        let tiers = [
            stage_dat_assets(
                ev,
                self.scheds.get(ev.actor).ok(),
                self.entity_assets.get(ev.actor).ok(),
            ),
            model_assets,
            self.global.as_deref().map(|g| &g.assets),
        ];
        let id = ev.stage.stage.id;
        let name = String::from_utf8_lossy(&id).into_owned();
        let decoded = tiers
            .into_iter()
            .flatten()
            .find_map(|a| a.images.get(&id).or_else(|| a.images_by_name.get(&name)))?;
        let image = kuluu_render_gfx::dat_d3m::decoded_texture_to_image(decoded);
        Some(self.images.add(image))
    }
}

/// The actor whose overlay `ev` changes. `None` for any other stage, and for a target stage of a
/// routine without a target.
fn overlay_owner(ev: &SchedulerStageEvent) -> Option<Entity> {
    match ev.stage.stage.kind {
        StageKind::OverlayTexture | StageKind::OverlayColour | StageKind::OverlayOffset => {
            Some(ev.actor)
        }
        StageKind::OverlayTextureOnTarget
        | StageKind::OverlayColourOnTarget
        | StageKind::OverlayOffsetOnTarget => ev.target,
        _ => None,
    }
}

/// Applies each overlay stage to the routine's actor or target, as the stage kind selects. A
/// colour stage that another routine task's lock blocks only ends the running colour move.
pub fn dispatch_routine_overlay_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut commands: Commands,
    mut overlays: Query<&mut RoutineBodyOverlay>,
    roots: Query<(), With<FfxiRenderRoot>>,
    locks: Query<&RoutineColourLock>,
    mut sources: OverlayTextureSources,
) {
    let mut started: Vec<(Entity, RoutineBodyOverlay)> = Vec::new();
    for ev in events.read() {
        let stage = &ev.stage.stage;
        let Some(owner) = overlay_owner(ev).filter(|owner| roots.contains(*owner)) else {
            continue;
        };
        let index = match started.iter().position(|(e, _)| *e == owner) {
            Some(index) => index,
            None => {
                let current = overlays.get(owner).cloned().unwrap_or_default();
                started.push((owner, current));
                started.len() - 1
            }
        };
        let overlay = &mut started[index].1;
        let locked = locks.get(owner).is_ok_and(|lock| lock.blocks(ev));
        match (stage.kind, stage.overlay) {
            (_, Some(OverlayStage::Colour(_))) if locked => overlay.stop_colour(),
            (_, Some(OverlayStage::Colour(to))) => {
                overlay.start_colour(to, stage.duration_u16());
            }
            (_, Some(OverlayStage::Offset { axis, value })) => {
                overlay.start_offset(axis, value, stage.duration_u16());
            }
            (StageKind::OverlayTexture | StageKind::OverlayTextureOnTarget, _) => {
                let Some(texture) = sources.resolve(ev) else {
                    debug!(
                        target: "routine_overlay",
                        "texture {:?} not found for {:?}",
                        String::from_utf8_lossy(&stage.id),
                        owner
                    );
                    continue;
                };
                debug!(
                    target: "routine_overlay",
                    "attached: actor {:?} texture {} for {} frames",
                    owner,
                    String::from_utf8_lossy(&stage.id),
                    stage.duration_u16()
                );
                overlay.attach(stage.id, texture, stage.duration_u16());
            }
            _ => {}
        }
    }
    for (actor, overlay) in started {
        match overlays.get_mut(actor) {
            Ok(mut current) => *current = overlay,
            Err(_) => {
                commands.entity(actor).try_insert(overlay);
            }
        }
    }
}

/// Advances every overlay by the frame time.
pub fn tick_routine_overlay(time: Res<Time>, mut overlays: Query<&mut RoutineBodyOverlay>) {
    let frames = time.delta_secs() * ROUTINE_FPS;
    for mut overlay in &mut overlays {
        if !overlay.texture_tasks.is_empty()
            || overlay.colour_ramp.is_some()
            || overlay.offset_ramps.iter().any(Option::is_some)
        {
            overlay.advance(frames);
        }
    }
}

/// A body part: its instance slot, mesh, material and view layers.
type PartData = (
    &'static FfxiInstanceSlot,
    &'static Mesh3d,
    Option<&'static MeshMaterial3d<FfxiSkinnedMaterial>>,
    Option<&'static RenderLayers>,
);

/// An overlay draw: its mesh, material and view layers.
type DrawData = (
    &'static Mesh3d,
    &'static MeshMaterial3d<FfxiSkinnedMaterial>,
    Option<&'static RenderLayers>,
);

/// The instance records and materials the overlay draws use.
#[derive(SystemParam)]
pub struct OverlayDrawResources<'w> {
    registry: ResMut<'w, FfxiSkinRegistry>,
    material_cache: ResMut<'w, FfxiSkinnedMaterialCache>,
    materials: ResMut<'w, Assets<FfxiSkinnedMaterial>>,
}

/// Keeps one overlay draw on each body part while a texture is attached, and none otherwise.
pub fn apply_routine_overlays(
    mut commands: Commands,
    overlays: Query<(&RoutineBodyOverlay, &FfxiRenderRoot)>,
    children: Query<&Children>,
    parts: Query<PartData, With<FfxiActorMeshChild>>,
    draws: Query<DrawData, With<BodyOverlayDraw>>,
    mut res: OverlayDrawResources,
) {
    for (overlay, root) in &overlays {
        let Ok(root_children) = children.get(root.0) else {
            continue;
        };
        for &part in root_children {
            let Ok((slot, mesh, part_material, layers)) = parts.get(part) else {
                continue;
            };
            let material = overlay.attached.as_ref().map(|a| {
                let body = part_material
                    .and_then(|m| res.materials.get(&m.0))
                    .map(BodyTextures::of)
                    .unwrap_or_default();
                res.material_cache
                    .get_overlay(body, a.texture.clone(), &mut res.materials)
            });
            let mut drawn = false;
            for &child in children.get(part).into_iter().flatten() {
                let Ok((draw_mesh, draw_material, draw_layers)) = draws.get(child) else {
                    continue;
                };
                let Some(material) = material.as_ref().filter(|_| !drawn) else {
                    commands.entity(child).try_despawn();
                    continue;
                };
                drawn = true;
                if draw_mesh.0 != mesh.0 || draw_material.0 != *material {
                    commands
                        .entity(child)
                        .try_insert((Mesh3d(mesh.0.clone()), MeshMaterial3d(material.clone())));
                }
                if draw_layers != layers {
                    match layers {
                        Some(layers) => commands.entity(child).try_insert(layers.clone()),
                        None => commands.entity(child).try_remove::<RenderLayers>(),
                    };
                }
            }
            let Some(material) = material.as_ref() else {
                res.registry
                    .set_instance_overlay(slot.0, Vec4::ZERO, Vec2::ZERO);
                continue;
            };
            res.registry.set_instance_overlay(
                slot.0,
                overlay.shader_colour(),
                Vec2::from_array(overlay.offset),
            );
            if drawn {
                continue;
            }
            // The draw shares the part's instance record through its tag. It carries no
            // FfxiInstanceSlot, so its despawn leaves the part's slot allocated.
            let mut draw = commands.spawn((
                Mesh3d(mesh.0.clone()),
                MeshMaterial3d(material.clone()),
                MeshTag::new(slot.0),
                Transform::IDENTITY,
                NotShadowCaster,
                NoFrustumCulling,
                BodyOverlayDraw,
                ChildOf(part),
            ));
            if let Some(layers) = layers {
                draw.insert(layers.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_gfx::skinned_ffxi_material::FfxiInstance;

    const LEVEL_UP_GLOW: [u8; 4] = [0x47, 0x63, 0x80, 0x80];

    #[test]
    fn a_colour_move_truncates_each_channel() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_colour([0x80, 0x80, 0x80, 0x00], 0);
        assert_eq!(overlay.colour(), [0x80, 0x80, 0x80, 0x00]);
        overlay.start_colour(LEVEL_UP_GLOW, 20);
        overlay.advance(7.0);
        // Red 128 + (71 - 128) * 0.35 = 108.05, green 117.85, alpha 128 * 0.35 = 44.8.
        assert_eq!(overlay.colour(), [108, 117, 0x80, 44]);
        overlay.advance(13.0);
        assert_eq!(overlay.colour(), LEVEL_UP_GLOW);
        assert_eq!(overlay.colour_ramp, None);
    }

    #[test]
    fn a_new_colour_move_starts_from_the_reached_colour() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_colour([200, 0, 0, 0], 10);
        overlay.advance(5.0);
        overlay.start_colour([0, 0, 0, 0], 10);
        overlay.advance(5.0);
        assert_eq!(overlay.colour()[0], 50);
    }

    #[test]
    fn an_offset_move_wraps_at_two_and_nothing_resets_it_at_its_end() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_offset(OverlayAxis::V, 0.5, 90);
        overlay.advance(45.0);
        assert_eq!(overlay.offset(), [0.0, 0.25]);
        overlay.advance(45.0);
        assert_eq!(overlay.offset(), [0.0, 0.5]);
        overlay.start_offset(OverlayAxis::U, 3.0, 10);
        overlay.advance(10.0);
        assert_eq!(overlay.offset(), [1.0, 0.5]);
        // Nothing resets the offset when the move ends.
        overlay.advance(100.0);
        assert_eq!(overlay.offset(), [1.0, 0.5]);
    }

    #[test]
    fn an_offset_stage_with_zero_frames_sets_the_offset_and_ends_the_move() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_offset(OverlayAxis::V, 1.0, 100);
        overlay.advance(100.0);
        assert_eq!(overlay.offset(), [0.0, 1.0]);
        // The second use of a routine: 0 frames to 0.0, then the same move starts at 0 again.
        overlay.start_offset(OverlayAxis::V, 0.0, 0);
        assert_eq!(overlay.offset(), [0.0, 0.0]);
        overlay.start_offset(OverlayAxis::V, 1.0, 100);
        overlay.advance(50.0);
        assert_eq!(overlay.offset(), [0.0, 0.5]);
        // A 0-frame stage ends a move that still runs on its axis, and leaves the other axis.
        overlay.start_offset(OverlayAxis::U, 1.0, 100);
        overlay.advance(10.0);
        overlay.start_offset(OverlayAxis::V, 2.5, 0);
        assert_eq!(overlay.offset_ramps[axis_index(OverlayAxis::V)], None);
        overlay.advance(90.0);
        assert_eq!(overlay.offset(), [1.0, 0.5]);
    }

    #[test]
    fn a_texture_stage_detaches_only_its_own_texture() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.attach(*b"hit3", Handle::default(), 90);
        overlay.advance(89.0);
        assert_eq!(overlay.attached().map(|a| a.name), Some(*b"hit3"));
        overlay.advance(1.0);
        assert_eq!(overlay.attached(), None);

        overlay.attach(*b"hit3", Handle::default(), 10);
        overlay.attach(*b"glow", Handle::default(), 30);
        overlay.advance(10.0);
        assert_eq!(overlay.attached().map(|a| a.name), Some(*b"glow"));
        overlay.advance(20.0);
        assert_eq!(overlay.attached(), None);
        assert!(overlay.texture_tasks.is_empty());
    }

    fn overlay_draws(app: &mut App, part: Entity) -> Vec<Entity> {
        let world = app.world_mut();
        let kids: Vec<Entity> = world
            .get::<Children>(part)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        kids.into_iter()
            .filter(|&kid| world.get::<BodyOverlayDraw>(kid).is_some())
            .collect()
    }

    #[test]
    fn an_attached_texture_draws_once_per_part_and_a_detach_removes_the_draw() {
        let mut app = App::new();
        app.init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .add_systems(Update, apply_routine_overlays);
        let world = app.world_mut();
        let slot = world
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance::default());
        let root = world.spawn(Transform::default()).id();
        let part = world
            .spawn((
                Mesh3d(Handle::default()),
                FfxiInstanceSlot(slot),
                FfxiActorMeshChild,
                ChildOf(root),
            ))
            .id();
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_colour(LEVEL_UP_GLOW, 0);
        overlay.attach(*b"hit3", Handle::default(), 90);
        let wire = world.spawn((FfxiRenderRoot(root), overlay)).id();

        app.update();
        app.update();
        assert_eq!(overlay_draws(&mut app, part).len(), 1);
        let instance = app
            .world()
            .resource::<FfxiSkinRegistry>()
            .instance(slot)
            .clone();
        assert_eq!(
            instance.overlay_colour.x,
            f32::from(LEVEL_UP_GLOW[0]) / 255.0
        );

        app.world_mut()
            .get_mut::<RoutineBodyOverlay>(wire)
            .unwrap()
            .advance(90.0);
        app.update();
        assert!(overlay_draws(&mut app, part).is_empty());
        let instance = app
            .world()
            .resource::<FfxiSkinRegistry>()
            .instance(slot)
            .clone();
        assert_eq!(instance.overlay_colour, Vec4::ZERO);
    }

    /// The bytes of a stage at delay 0, with a zero dword after its payload.
    fn stage_bytes(opcode: u8, duration: u16, payload: [u8; 4]) -> Vec<u8> {
        let mut bytes = vec![opcode, 4, 0, 0, 0, 0];
        bytes.extend_from_slice(&duration.to_le_bytes());
        bytes.extend_from_slice(&payload);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes
    }

    /// A caster and its target, each with a render root. Only the caster holds the texture `ice `.
    fn dispatch_rig() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, dispatch_routine_overlay_stages);
        let mut assets = ActionAssets::default();
        assets.images.insert(
            *b"ice ",
            ffxi_dat::texture::DecodedTexture::palettized(1, 1, vec![0x80; 4]),
        );
        let world = app.world_mut();
        let root = world.spawn_empty().id();
        let caster = world.spawn((FfxiRenderRoot(root), assets)).id();
        let root = world.spawn_empty().id();
        let target = world.spawn(FfxiRenderRoot(root)).id();
        (app, caster, target)
    }

    fn send_stages(app: &mut App, caster: Entity, target: Option<Entity>, stages: &[Vec<u8>]) {
        let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        body.extend(stages.iter().flatten());
        let scheduler = ffxi_dat::scheduler::Scheduler::parse(*b"tsp0", &body).unwrap();
        assert_eq!(scheduler.stages.len(), stages.len());
        for (stage_slot, stage) in scheduler.stages.iter().enumerate() {
            app.world_mut().write_message(SchedulerStageEvent {
                identity: crate::routine_timeline::RoutineStageIdentity {
                    routine_instance: 1,
                    stage_slot,
                },
                actor: caster,
                target,
                stage: *stage,
                scheduler: *b"tsp0",
            });
        }
        app.update();
    }

    #[test]
    fn target_stages_overlay_the_target_and_detach_at_the_stage_end() {
        let (mut app, caster, target) = dispatch_rig();
        send_stages(
            &mut app,
            caster,
            Some(target),
            &[
                stage_bytes(0x47, 0, [100, 128, 128, 16]),
                stage_bytes(0x45, 100, 1.0f32.to_le_bytes()),
                stage_bytes(0x44, 100, (-0.5f32).to_le_bytes()),
                stage_bytes(0x41, 134, *b"ice "),
            ],
        );
        assert!(app.world().get::<RoutineBodyOverlay>(caster).is_none());
        let mut overlay = app
            .world_mut()
            .get_mut::<RoutineBodyOverlay>(target)
            .expect("the target holds the overlay");
        assert_eq!(overlay.attached().map(|a| a.name), Some(*b"ice "));
        assert_eq!(overlay.colour(), [128, 128, 100, 16]);
        overlay.advance(100.0);
        assert_eq!(overlay.offset(), [-0.5, 1.0]);
        assert!(overlay.attached().is_some());
        overlay.advance(34.0);
        assert_eq!(overlay.attached(), None);
    }

    #[test]
    fn actor_stages_leave_the_target_alone() {
        let (mut app, caster, target) = dispatch_rig();
        send_stages(
            &mut app,
            caster,
            Some(target),
            &[
                stage_bytes(0x46, 0, [100, 128, 128, 16]),
                stage_bytes(0x40, 134, *b"ice "),
            ],
        );
        assert!(app.world().get::<RoutineBodyOverlay>(target).is_none());
        let overlay = app.world().get::<RoutineBodyOverlay>(caster).unwrap();
        assert_eq!(overlay.attached().map(|a| a.name), Some(*b"ice "));
        assert_eq!(overlay.colour(), [128, 128, 100, 16]);
    }

    /// A second level-up in one session: the routine's 0-frame 0x43 stage of value 0 reaches the
    /// overlay through the dispatch, so its move starts at 0 again and not at the last end.
    #[test]
    fn a_second_use_of_a_routine_restarts_its_scroll_from_zero() {
        let (mut app, caster, _) = dispatch_rig();
        let uses = [
            stage_bytes(0x43, 0, 0.0f32.to_le_bytes()),
            stage_bytes(0x43, 100, 0.5f32.to_le_bytes()),
        ];
        for _ in 0..2 {
            send_stages(&mut app, caster, None, &uses);
            let mut overlay = app
                .world_mut()
                .get_mut::<RoutineBodyOverlay>(caster)
                .unwrap();
            assert_eq!(overlay.offset(), [0.0, 0.0]);
            overlay.advance(50.0);
            assert_eq!(overlay.offset(), [0.0, 0.25]);
            overlay.advance(50.0);
            assert_eq!(overlay.offset(), [0.0, 0.5]);
        }
    }

    /// The rig's stages run as routine instance 1.
    #[test]
    fn a_foreign_lock_ends_the_colour_move_and_blocks_the_new_one() {
        let (mut app, caster, _) = dispatch_rig();
        send_stages(
            &mut app,
            caster,
            None,
            &[stage_bytes(0x46, 20, [200, 0, 0, 0])],
        );
        app.world_mut()
            .get_mut::<RoutineBodyOverlay>(caster)
            .unwrap()
            .advance(10.0);
        app.world_mut()
            .entity_mut(caster)
            .insert(RoutineColourLock {
                routine_instance: 2,
                routine_call: 0,
                remaining_frames: 60.0,
            });
        send_stages(
            &mut app,
            caster,
            None,
            &[
                stage_bytes(0x46, 0, [50, 50, 50, 50]),
                stage_bytes(0x43, 0, 0.5f32.to_le_bytes()),
            ],
        );
        let overlay = app.world().get::<RoutineBodyOverlay>(caster).unwrap();
        assert_eq!(overlay.colour(), [0, 0, 100, 0], "held half way");
        assert_eq!(overlay.colour_ramp, None);
        assert_eq!(overlay.offset(), [0.0, 0.5], "offsets are not locked");
    }

    #[test]
    fn a_lock_does_not_block_its_own_routines_overlay_colour() {
        let (mut app, caster, _) = dispatch_rig();
        app.world_mut()
            .entity_mut(caster)
            .insert(RoutineColourLock {
                routine_instance: 1,
                routine_call: 0,
                remaining_frames: 60.0,
            });
        send_stages(
            &mut app,
            caster,
            None,
            &[stage_bytes(0x46, 0, [100, 128, 128, 16])],
        );
        let overlay = app.world().get::<RoutineBodyOverlay>(caster).unwrap();
        assert_eq!(overlay.colour(), [128, 128, 100, 16]);
    }

    /// The layout of file 51111: `main` locks, and its sub-routine `cst0` colours the same
    /// actor. The reference runs `cst0` as its own task, so the lock blocks it.
    #[test]
    fn a_lock_blocks_the_colour_stages_of_its_sub_routine() {
        use crate::routine_timeline::{ActiveScheduler, RoutineLookup};
        use ffxi_dat::scheduler::{Scheduler, SCHEDULER_HEADER_LEN};

        let routine = |name: &[u8; 4], stages: &[Vec<u8>]| {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(stages.iter().flatten());
            Scheduler::parse(*name, &body).unwrap()
        };
        let routines = [
            routine(
                b"main",
                &[
                    stage_bytes(0x88, 100, [0; 4]),
                    stage_bytes(0x46, 0, [100, 128, 128, 16]),
                    stage_bytes(0x29, 0, [128, 128, 128, 64]),
                    stage_bytes(0x03, 0, *b"cst0"),
                ],
            ),
            routine(
                b"cst0",
                &[
                    stage_bytes(0x46, 0, [1, 2, 3, 4]),
                    stage_bytes(0x29, 0, [128, 128, 128, 0]),
                ],
            ),
        ];
        let lookup = RoutineLookup::new().with_dat(&routines);
        let active = ActiveScheduler::from_routine(&lookup, b"main").unwrap();

        assert_eq!(active.stages.len(), 5);

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<Assets<Image>>()
            .add_systems(
                Update,
                (
                    crate::routine_colour::dispatch_routine_colour_stages,
                    dispatch_routine_overlay_stages,
                )
                    .chain(),
            );
        let world = app.world_mut();
        let root = world.spawn_empty().id();
        let caster = world
            .spawn((
                FfxiRenderRoot(root),
                kuluu_render_core::components::WorldEntity {
                    id: 900,
                    act_index: 900,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        for (stage_slot, stage) in active.stages.into_iter().enumerate() {
            world.write_message(SchedulerStageEvent {
                identity: crate::routine_timeline::RoutineStageIdentity {
                    routine_instance: active.instance,
                    stage_slot,
                },
                actor: caster,
                target: None,
                stage,
                scheduler: *b"main",
            });
        }
        app.update();

        let overlay = app.world().get::<RoutineBodyOverlay>(caster).unwrap();
        assert_eq!(overlay.colour(), [128, 128, 100, 16], "the stage of `main`");
        let colour = app
            .world()
            .get::<crate::routine_colour::RoutineActorColour>(caster)
            .unwrap();
        assert_eq!(colour.to[3], 64, "the stage of `main`");
    }

    #[test]
    fn target_stages_without_a_target_change_no_actor() {
        let (mut app, caster, target) = dispatch_rig();
        send_stages(
            &mut app,
            caster,
            None,
            &[
                stage_bytes(0x47, 0, [100, 128, 128, 16]),
                stage_bytes(0x41, 134, *b"ice "),
            ],
        );
        assert!(app.world().get::<RoutineBodyOverlay>(caster).is_none());
        assert!(app.world().get::<RoutineBodyOverlay>(target).is_none());
    }
}

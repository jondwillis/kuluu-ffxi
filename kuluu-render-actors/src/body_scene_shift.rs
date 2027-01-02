//! The routine stages that bend the scene behind a fading body (`0x48` on the caster, `0x49` on
//! the target). The rule is in docs/charts/effects-stages-and-commands-ignored.md, "Bent picture".
//!
//! While a body fades, it adds a shifted picture of the scene to its own colour. The picture
//! grows stronger as the alpha of the routine colour falls. A solid body shows nothing of it.
//!
//! Owner and contract:
//! - The body stages of `kuluu-render-effects` start [`BodySceneShift`] on the tracked actor. A
//!   publication of another NPC model removes it, as it does the routine colour.
//! - This plugin runs after the actor fades. It gives each part of such a body the shift, the
//!   strength and the material that samples the scene copy, and asks [`BodySceneCopies`] for one
//!   copy per body. It draws nothing itself.
//! - An outlined body keeps its opaque material, so it shows no picture.
//!
//! The alphas of an event and of the own Invisible do not raise the strength here. The reference
//! keeps them in the routine colour, but no routine is known that pairs them with these stages.

use bevy::prelude::*;

use crate::actor_arrival::{
    body_draws_nothing, scene_copy_bias, ActorArrivalSystems, WholeActorFade,
};
use crate::actor_visibility::ActorVisibility;
use crate::event_full_alpha::EventFullAlpha;
use crate::ffxi_actor_render::{ActorLookPublished, FfxiActorMeshChild, FfxiRenderRoot};
use crate::routine_colour::RoutineActorColour;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_gfx::body_scene_copy::{BodySceneCopies, BodySceneCopyBody, BodySceneCopyPlugin};
use kuluu_render_gfx::skinned_ffxi_material::{
    BodyTextures, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial, FfxiSkinnedMaterialCache,
};

/// The value of an actor that ran no stage yet.
const INITIAL_SHIFT: f32 = 0.1;

/// The bend of the scene behind an actor, on its wire entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BodySceneShift {
    from: f32,
    to: f32,
    frames: f32,
    elapsed_frames: f32,
}

impl Default for BodySceneShift {
    fn default() -> Self {
        Self {
            from: INITIAL_SHIFT,
            to: INITIAL_SHIFT,
            frames: 0.0,
            elapsed_frames: 0.0,
        }
    }
}

impl BodySceneShift {
    /// Moves the value in a line from where it is now to `end` over `frames`.
    pub fn start(&mut self, end: f32, frames: u32) {
        *self = Self {
            from: self.value(),
            to: end,
            frames: frames as f32,
            elapsed_frames: 0.0,
        };
    }

    fn ended(&self) -> bool {
        self.elapsed_frames >= self.frames
    }

    fn value(&self) -> f32 {
        if self.ended() {
            self.to
        } else {
            self.from + (self.to - self.from) * self.elapsed_frames / self.frames
        }
    }

    /// The shift now, or `None` while the bend is off. A stage that ends on 0 turns it off;
    /// another value keeps it on for a later fade.
    pub fn shift(&self) -> Option<f32> {
        let value = self.value();
        (!self.ended() || value != 0.0).then_some(value)
    }

    fn advance(&mut self, frames: f32) {
        self.elapsed_frames = (self.elapsed_frames + frames).min(self.frames);
    }
}

/// How much of the shifted picture a body adds, from 0 to 1, when its routine colour has `alpha`,
/// where 1 is the neutral byte 0x80. The picture carries the opposite of the alpha in its texture
/// factor, and two texture stages apply that factor: MODULATE2X, then MODULATE4X. The scene copy
/// counts as opaque.
pub fn picture_strength(alpha: f32) -> f32 {
    let factor = (1.0 - alpha).clamp(0.0, 1.0) * (128.0 / 255.0);
    let stage0 = (2.0 * factor).min(1.0);
    (4.0 * factor * stage0).min(1.0)
}

/// The per-part record of a body: shift and strength, or zero when it adds no picture.
fn scene_shift_record(
    bend: &BodySceneShift,
    fade: Option<&WholeActorFade>,
    colour: Option<&RoutineActorColour>,
) -> Vec2 {
    let (Some(shift), Some(colour), Some(_)) = (bend.shift(), colour, fade) else {
        return Vec2::ZERO;
    };
    let strength = picture_strength(colour.alpha());
    if strength <= 0.0 || body_draws_nothing(fade, Some(colour), None) {
        return Vec2::ZERO;
    }
    Vec2::new(shift, strength)
}

pub struct BodySceneShiftPlugin;

impl Plugin for BodySceneShiftPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<BodySceneCopyPlugin>() {
            app.add_plugins(BodySceneCopyPlugin);
        }
        app.add_message::<ActorLookPublished>().add_systems(
            Update,
            (end_bend_of_new_models, present_body_scene_shift)
                .chain()
                .after(ActorArrivalSystems),
        );
    }
}

fn end_bend_of_new_models(
    mut commands: Commands,
    mut published: MessageReader<ActorLookPublished>,
) {
    for look in published.read().filter(|look| look.npc_model_changed) {
        commands
            .entity(look.wire_entity)
            .try_remove::<BodySceneShift>();
    }
}

fn present_body_scene_shift(
    time: Res<Time>,
    mut commands: Commands,
    mut bodies: Query<(
        &mut BodySceneShift,
        &FfxiRenderRoot,
        Option<&WholeActorFade>,
        Option<&RoutineActorColour>,
        Option<&ActorVisibility>,
        Has<EventFullAlpha>,
    )>,
    children: Query<&Children>,
    parts: Query<
        (&FfxiInstanceSlot, &MeshMaterial3d<FfxiSkinnedMaterial>),
        With<FfxiActorMeshChild>,
    >,
    cameras: Query<&Camera, With<OperatorCamera>>,
    mut copies: ResMut<BodySceneCopies>,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    copies.bodies.clear();
    let view_size = cameras.iter().find_map(Camera::physical_target_size);
    for (mut bend, root, fade, colour, visibility, full) in &mut bodies {
        if !bend.ended() {
            bend.advance(time.delta_secs() * ROUTINE_FPS);
        }
        let record = match view_size {
            Some(_) if !full => scene_shift_record(&bend, fade, colour),
            _ => Vec2::ZERO,
        };
        let Ok(root_children) = children.get(root.0) else {
            continue;
        };
        for (slot, _) in root_children.iter().filter_map(|part| parts.get(part).ok()) {
            registry.set_instance_scene_shift(slot.0, record);
        }
        let Some(view_size) = view_size.filter(|_| record != Vec2::ZERO) else {
            continue;
        };
        let fading: Vec<(Entity, Handle<FfxiSkinnedMaterial>)> = root_children
            .iter()
            .filter_map(|part| Some((part, parts.get(part).ok()?.1 .0.clone())))
            .filter(|(_, drawn)| materials.get(drawn).is_some_and(|drawn| drawn.fading))
            .collect();
        if fading.is_empty() {
            continue;
        }
        let scene = copies.target(view_size, &mut images);
        copies.bodies.push(BodySceneCopyBody {
            anchor: root.0,
            sort_bias: scene_copy_bias(visibility.is_some_and(|v| v.translucent())),
        });
        for (part, drawn) in fading {
            let Some(body) = materials
                .get(&drawn)
                .filter(|drawn| drawn.scene_copy.as_ref() != Some(&scene))
                .map(BodyTextures::of)
            else {
                continue;
            };
            let over_scene =
                material_cache.get_fading_over_scene(body, scene.clone(), &mut materials);
            commands.entity(part).try_insert(MeshMaterial3d(over_scene));
        }
    }
    copies.release_unused();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor_arrival::{BaselineActorFadePlugin, WholeActorFadePart};
    use bevy::camera::CameraProjection;
    use bevy::mesh::MeshTag;
    use kuluu_render_core::graphics_settings::GraphicsSettings;
    use kuluu_render_gfx::skinned_ffxi_material::FfxiInstance;
    use std::time::Duration;

    #[test]
    fn a_stage_moves_the_shift_in_a_line_and_only_an_end_of_zero_turns_it_off() {
        let mut bend = BodySceneShift::default();
        bend.start(0.3, 10);
        assert_eq!(bend.shift(), Some(INITIAL_SHIFT));
        bend.advance(5.0);
        assert!((bend.shift().unwrap() - 0.2).abs() < 1e-6);
        bend.advance(50.0);
        assert_eq!(bend.shift(), Some(0.3));

        bend.start(0.0, 10);
        bend.advance(9.0);
        assert!((bend.shift().unwrap() - 0.03).abs() < 1e-6);
        bend.advance(1.0);
        assert_eq!(bend.shift(), None);

        bend.start(0.5, 0);
        assert_eq!(bend.shift(), Some(0.5), "no frames change it at once");
    }

    #[test]
    fn the_picture_grows_as_the_body_alpha_falls_and_a_solid_body_adds_none() {
        assert_eq!(picture_strength(1.0), 0.0);
        let half = picture_strength(0.5);
        assert!((half - 0.504).abs() < 0.001, "{half}");
        assert_eq!(picture_strength(0.25), 1.0);
        assert_eq!(picture_strength(0.0), 1.0);
    }

    /// The shader shifts the sample point; this pins its axes and gain.
    #[test]
    fn the_shader_samples_two_shifts_right_and_two_shifts_down() {
        let src = include_str!("../../kuluu-render-gfx/src/skinned_ffxi.wesl");
        assert!(src.contains("SCENE_SHIFT_AXES: vec2<f32> = vec2<f32>(2.0, -2.0);"));
        let clip_from_view = PerspectiveProjection::default().get_clip_from_view();
        let uv = |view: Vec3| {
            let clip = clip_from_view * view.extend(1.0);
            Vec2::splat(0.5) + Vec2::new(0.5, -0.5) * clip.truncate().truncate() / clip.w
        };
        let point = Vec3::new(0.5, 1.0, -4.0);
        let moved = uv(point + Vec3::new(0.2, -0.2, 0.0)) - uv(point);
        assert!(moved.x > 0.0 && moved.y > 0.0, "{moved}");
        let far = uv(point * 2.0 + Vec3::new(0.2, -0.2, 0.0)) - uv(point * 2.0);
        assert!(far.x < moved.x, "a far body bends the picture less");
    }

    struct Scene {
        app: App,
        wire: Entity,
        part: Entity,
        slot: u32,
    }

    /// An actor with one part under a camera that has a target, and a routine colour of `alpha`.
    fn scene(alpha: u8) -> Scene {
        let mut app = App::new();
        app.init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<Time>()
            .init_resource::<GraphicsSettings>()
            .add_plugins((BaselineActorFadePlugin, BodySceneShiftPlugin));
        let mut camera = Camera::default();
        camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
            physical_size: UVec2::new(64, 32),
            scale_factor: 1.0,
        });
        app.world_mut().spawn((OperatorCamera, camera));
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let root = world.spawn(Transform::default()).id();
        let slot = world
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance::default());
        let part = world
            .spawn((
                Mesh3d(Handle::default()),
                MeshMaterial3d(opaque),
                MeshTag::new(slot),
                FfxiInstanceSlot(slot),
                FfxiActorMeshChild,
                ChildOf(root),
            ))
            .id();
        let colour = [128, 128, 128, alpha];
        let wire = world
            .spawn((
                FfxiRenderRoot(root),
                RoutineActorColour::starting(colour.map(f32::from), colour, 0, false),
            ))
            .id();
        let mut scene = Scene {
            app,
            wire,
            part,
            slot,
        };
        scene.frames(3);
        scene
    }

    impl Scene {
        fn frames(&mut self, count: u32) {
            for _ in 0..count {
                self.app
                    .world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_millis(16));
                self.app.update();
            }
        }

        fn bend(&mut self, end: f32) {
            let mut bend = BodySceneShift::default();
            bend.start(end, 0);
            self.app.world_mut().entity_mut(self.wire).insert(bend);
            self.frames(2);
        }

        fn record(&self) -> Vec2 {
            let registry = self.app.world().resource::<FfxiSkinRegistry>();
            registry.instance(self.slot).scene_shift
        }

        fn samples_the_scene(&self) -> bool {
            let world = self.app.world();
            let material = world
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(self.part)
                .unwrap();
            let materials = world.resource::<Assets<FfxiSkinnedMaterial>>();
            let material = materials.get(&material.0).unwrap();
            material.scene_copy.is_some()
        }

        fn copies(&self) -> usize {
            self.app.world().resource::<BodySceneCopies>().bodies.len()
        }
    }

    #[test]
    fn a_fading_body_with_a_bend_asks_for_one_copy_and_samples_it() {
        let mut scene = scene(64);
        let faded = scene.app.world().get::<WholeActorFadePart>(scene.part);
        assert!(faded.is_some(), "the colour alpha starts a composite");
        assert_eq!((scene.copies(), scene.samples_the_scene()), (0, false));

        scene.bend(0.1);
        assert_eq!(scene.copies(), 1);
        assert!(scene.samples_the_scene());
        assert_eq!(scene.record(), Vec2::new(0.1, picture_strength(0.5)));

        scene.bend(0.0);
        assert_eq!(scene.copies(), 0);
        assert_eq!(scene.record(), Vec2::ZERO);
    }

    #[test]
    fn a_solid_body_and_an_undrawn_body_ask_for_no_copy() {
        for alpha in [128, 0] {
            let mut scene = scene(alpha);
            scene.bend(0.1);
            assert_eq!(scene.copies(), 0, "alpha {alpha}");
            assert_eq!(scene.record(), Vec2::ZERO, "alpha {alpha}");
        }
    }
}

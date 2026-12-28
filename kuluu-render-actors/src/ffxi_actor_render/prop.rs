//! Skeleton models that no tracked entity owns, such as a placed statue.
//!
//! The owner inserts [`PropActorLoad`] on the entity that places the model,
//! whose transform maps the model's DAT space into the world. The model is
//! drawn below that entity, plays its idle motion, runs its auto-run effects
//! and despawns with it.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{futures_lite::future, AsyncComputeTaskPool, Task};

use ffxi_dat::furnishing::{mannequin_drawn_race, mannequin_pose_clip};
use kuluu_snapshot::EntityLook;

use super::*;
use crate::scene::{ShadowCaster, StandingCameraLocator};

/// A prop model that is being read, with the scale it is drawn at.
#[derive(Component)]
pub struct PropActorLoad {
    task: Task<Result<(LoadedActor, f32), String>>,
    kind: PropKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PropKind {
    Model,
    Mannequin,
}

/// The ground shadow of a prop's owner. The reference drew one under a
/// mannequin; its other skeleton furnishings were not observed, so those cast
/// none
/// (docs/mannequin-carry-and-shadow-frame-readings-implement-d433-w136-20261226.json).
fn prop_shadow(
    kind: PropKind,
    skeleton: &ffxi_dat::skel::Skeleton,
    scale: f32,
) -> Option<ShadowCaster> {
    (kind == PropKind::Mannequin)
        .then(|| ShadowCaster::from_skeleton(skeleton, scale).in_model_space())
}

impl PropActorLoad {
    pub fn start(root: Arc<DatRoot>, file_id: u32) -> Self {
        Self {
            task: AsyncComputeTaskPool::get()
                .spawn(async move { load_npc(&root, file_id).map(|loaded| (loaded, 1.0)) }),
            kind: PropKind::Model,
        }
    }

    /// A mannequin: the playable race's skeleton in the gear of its look,
    /// held in its pose.
    pub fn mannequin(root: Arc<DatRoot>, look: kuluu_snapshot::Mannequin) -> Self {
        Self {
            task: AsyncComputeTaskPool::get().spawn(async move {
                load_mannequin(&root, look).map(|loaded| {
                    let scale = mannequin_scale(&loaded);
                    (loaded, scale)
                })
            }),
            kind: PropKind::Mannequin,
        }
    }
}

/// The face the reference gives every mannequin, in place of the face word of
/// s2c 0x026 (`FFXiMain.dll` 30261102_0 VA 0x101CE980 passes it to VA 0x100AB590).
const MANNEQUIN_FACE: u8 = 30;

/// The size class the reference draws a mannequin at. `FFXiMain.dll`
/// 30261102_0 VA 0x101CE980 takes it from extdata byte 22, which no mannequin
/// field of LSB writes, so it is the small one.
const MANNEQUIN_SIZE: u8 = 0;

/// The race skeleton's authored scale for [`MANNEQUIN_SIZE`] (VA 0x10022120).
fn mannequin_scale(loaded: &LoadedActor) -> f32 {
    loaded
        .cib
        .map_or(1.0, |cib| cib.scale_factor(MANNEQUIN_SIZE))
}

fn load_mannequin(root: &DatRoot, look: kuluu_snapshot::Mannequin) -> Result<LoadedActor, String> {
    let race = mannequin_drawn_race(look.race);
    let (motion_file, clip) = mannequin_pose_clip(race, look.pose);
    let dll = main_dll_for_root(root.root()).ok_or("FFXiMain.dll unreadable")?;
    let [_, head, body, hands, legs, feet, main, sub, ranged] = look.look;
    let equipped = EntityLook::Equipped {
        face: MANNEQUIN_FACE,
        race,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
    };
    let Some(ActorSubject::Pc {
        equipment,
        body,
        main_weapon,
        sub_weapon,
        sub_model,
        ..
    }) = crate::look_resolver::equipped_subject(&dll, 0, equipped, false, 0, false, None)
    else {
        return Err(format!("mannequin race {race} is no playable race"));
    };
    let mut loaded = load_pc_with_sub_model(
        root,
        race,
        false,
        &equipment,
        body,
        main_weapon,
        sub_weapon,
        sub_model,
        None,
    )?;
    let bytes = read_dat(root, motion_file)
        .ok_or_else(|| format!("read mannequin motion dat {motion_file}"))?;
    hold_pose(&mut loaded, &ResourceDir::from_bytes(bytes), clip);
    Ok(loaded)
}

/// Holds the pose of the clips `mq{clip}{part}` over the idle clips of the same
/// body parts (`FFXiMain.dll` 30261102_0 VA 0x101CE980). A pose clip is one
/// frame, so it is written into every frame of the idle clip. The weapon handle
/// joints keep their idle frames, which stow the weapons.
fn hold_pose(loaded: &mut LoadedActor, motions: &ResourceDir, clip_number: u8) {
    let poses = motions.collect_animations();
    let stowed: Vec<usize> = loaded.weapon_handles.iter().map(|h| h.handle).collect();
    let mut clips: Vec<SkeletonAnimation> = loaded.animations.to_vec();
    for clip in &mut clips {
        let [b'i', b'd', b'l', part] = clip.id.0 else {
            continue;
        };
        let id = [b'm', b'q', b'0' + clip_number, part];
        let Some(posed) = poses.iter().find(|posed| posed.id.0 == id) else {
            continue;
        };
        for (&joint, frames) in &posed.key_frame_sets {
            let Some(&frame) = frames.first() else {
                continue;
            };
            if stowed.contains(&(joint as usize)) {
                continue;
            }
            clip.key_frame_sets
                .insert(joint, vec![frame; clip.num_frames]);
            clip.channel_markers.remove(&joint);
        }
    }
    loaded.animations = Arc::new(clips);
}

/// The drawn actor of a [`PropActorLoad`].
#[derive(Component)]
pub struct PropActor;

/// Set on a prop's owner whose actor arrives as a character's published look
/// does. The reference builds a placed mannequin as a whole actor again for
/// each gear change, and that actor fades in
/// (docs/mog-house-mannequin-arrival-fade-spec-implement-d433-w180-20261226.json).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PropActorArrives;

/// Publishes the look of each newly drawn [`PropActorArrives`] actor, so the
/// arrival owners start their effect before its first rendered frame.
pub fn publish_prop_arrivals(
    drawn: Query<
        (Entity, &super::FfxiRenderRoot),
        (With<PropActorArrives>, Added<super::FfxiRenderRoot>),
    >,
    mut published: MessageWriter<ActorLookPublished>,
) {
    for (owner, root) in &drawn {
        published.write(ActorLookPublished {
            wire_entity: owner,
            actor_root: root.0,
            seat_change_only: false,
            npc_model_changed: false,
        });
    }
}

/// The assets a drawn actor's meshes, skin and textures go into.
#[derive(SystemParam)]
pub struct PropActorAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<FfxiSkinnedMaterial>>,
    material_cache: ResMut<'w, FfxiSkinnedMaterialCache>,
    registry: ResMut<'w, FfxiSkinRegistry>,
    images: ResMut<'w, Assets<Image>>,
}

/// Draws each prop model once it has been read, and gives its owner the
/// skeleton's standing camera point and, for a mannequin, its shadow box.
pub fn spawn_prop_actors(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PropActorLoad)>,
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    mut assets: PropActorAssets,
) {
    for (owner, mut load) in &mut pending {
        let Some(result) = future::block_on(future::poll_once(&mut load.task)) else {
            continue;
        };
        let kind = load.kind;
        commands.entity(owner).remove::<PropActorLoad>();
        let (loaded, scale) = match result {
            Ok(prop) => prop,
            Err(error) => {
                warn!("prop model load failed: {error}");
                continue;
            }
        };
        let actor = spawn_loaded_actor(
            &mut commands,
            &mut assets.meshes,
            &mut assets.materials,
            &mut assets.material_cache,
            &mut assets.registry,
            &mut assets.images,
            &loaded,
            Vec3::ZERO,
            0.0,
            scale,
            settings.texture_quality(),
        );
        commands
            .entity(owner)
            .insert(StandingCameraLocator::from_skeleton(
                &loaded.skeleton,
                scale,
            ));
        if let Some(caster) = prop_shadow(kind, &loaded.skeleton, scale) {
            commands.entity(owner).insert(caster);
        }
        if kind == PropKind::Mannequin {
            commands.entity(owner).insert((
                super::FfxiRenderRoot(actor),
                crate::near_camera_fade::NearCameraFadedProp,
            ));
        }
        // The owner's transform already turns DAT space into world space.
        commands
            .entity(actor)
            .insert((PropActor, Transform::IDENTITY, ChildOf(owner)));
    }
}

/// The colour a prop actor draws in, set on the entity that owns it. It is
/// the reference's actor colour word, which its skeleton draw writes as the
/// material ambient over [`PropActorColour::NEUTRAL`], so the diffuse light is
/// left as it is (`FFXiMain.dll` 30261102_0 VA 0x101CFED0 calls actor vtable
/// +0x30, 0x100A4830; docs/actor-colour-tint-reference-observations-20261221.md).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PropActorColour(pub u8);

impl PropActorColour {
    pub const NEUTRAL: Self = Self(0x80);

    fn ambient_multiplier(self) -> Vec3 {
        Vec3::splat(f32::from(self.0) / f32::from(Self::NEUTRAL.0))
    }
}

/// Draws each prop actor's parts in its owner's colour.
pub fn colour_prop_actors(
    owners: Query<(Entity, &PropActorColour)>,
    children: Query<&Children>,
    parts: Query<&FfxiInstanceSlot>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    for (owner, &colour) in &owners {
        for child in children.iter_descendants(owner) {
            if let Ok(slot) = parts.get(child) {
                registry.set_instance_ambient_tint(slot.0, colour.ambient_multiplier());
            }
        }
    }
}

/// Advances each prop's idle motion.
pub fn tick_prop_actors(
    context: crate::actor_pose::ActorPoseContext,
    registry: ResMut<FfxiSkinRegistry>,
    actors: Query<&mut FfxiRenderActor, With<PropActor>>,
) {
    tick_untracked_actors(context, registry, actors);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELVAAN_MALE: u8 = 3;

    #[test]
    fn a_colour_scales_the_ambient_term_over_the_neutral_byte() {
        assert_eq!(PropActorColour::NEUTRAL.ambient_multiplier(), Vec3::ONE);
        assert_eq!(
            PropActorColour(0x20).ambient_multiplier(),
            Vec3::splat(0.25)
        );
        assert_eq!(
            PropActorColour(0xFF).ambient_multiplier(),
            Vec3::splat(255.0 / 128.0)
        );
    }

    /// A prop's transform maps DAT space, where up is -Y, into the world, so
    /// its shadow box must stand on its feet there.
    #[test]
    fn only_a_mannequin_casts_a_shadow_and_its_box_stands_on_its_feet() {
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            look_at_limits: Vec::new(),
            bounding_boxes: vec![ffxi_dat::skel::BoundingBox {
                x_min: -0.4,
                x_max: 0.4,
                y_min: -1.8,
                y_max: 0.0,
                z_min: -0.3,
                z_max: 0.3,
            }],
        };
        assert!(prop_shadow(PropKind::Model, &skeleton, 1.0).is_none());
        let caster = prop_shadow(PropKind::Mannequin, &skeleton, 1.0).expect("a shadow");
        let feet = Vec3::new(3.0, 0.3, -4.0);
        let owner = Transform::from_matrix(kuluu_render_gfx::dat_mzb::placement_bevy_transform(
            Vec3::ONE,
            Vec3::new(0.0, 1.2, 0.0),
            Vec3::new(feet.x, -feet.y, -feet.z),
        ));
        assert!(owner.translation.distance(feet) < 1e-5);
        let heights = caster
            .corners(0)
            .expect("the standing box")
            .map(|corner| owner.transform_point(corner).y - feet.y);
        assert!(
            heights.iter().all(|h| (-1e-5..=1.8 + 1e-5).contains(h))
                && heights.iter().any(|h| (h - 1.8).abs() < 1e-5),
            "{heights:?}"
        );
    }

    /// The recorded mannequin had a zero race byte, and its Equip view looked
    /// half way up the Hume male standing camera point. Skips without an
    /// install.
    #[test]
    fn a_mannequin_with_no_race_loads_as_a_hume_male() {
        let Ok(root) = DatRoot::from_env() else {
            return;
        };
        let look = kuluu_snapshot::Mannequin {
            race: 0,
            pose: 0,
            look: [0; 9],
        };
        let loaded = load_mannequin(&root, look).expect("installed mannequin");
        let rise = StandingCameraLocator::from_skeleton(&loaded.skeleton, 1.0).rise;
        assert!(
            rise.is_some_and(|rise| (rise - 1.81).abs() < 1e-3),
            "{rise:?}"
        );
    }

    /// The reference's look points put the three measured mannequins at these
    /// scales; the other races come from the same table. Skips without an
    /// install.
    #[test]
    fn a_mannequin_is_drawn_at_the_small_size_of_its_race() {
        let Ok(root) = DatRoot::from_env() else {
            return;
        };
        let scales = [0.95, 0.95, 0.95, 0.95, 0.82, 0.82, 0.89, 0.92];
        for (race, expected) in (1..).zip(scales) {
            let look = kuluu_snapshot::Mannequin {
                race,
                pose: 0,
                look: [0; 9],
            };
            let loaded = load_mannequin(&root, look).expect("installed mannequin");
            let scale = mannequin_scale(&loaded);
            assert!((scale - expected).abs() < 1e-6, "race {race}: {scale}");
        }
    }

    /// Skips without an install, as the other DAT tests of this crate do.
    #[test]
    fn a_mannequin_holds_its_pose_on_every_idle_frame() {
        let Ok(root) = DatRoot::from_env() else {
            return;
        };
        let pose = |pose| {
            let look = kuluu_snapshot::Mannequin {
                race: ELVAAN_MALE,
                pose,
                look: [0; 9],
            };
            let loaded = load_mannequin(&root, look).expect("installed mannequin");
            let upper = loaded
                .animations
                .iter()
                .find(|clip| clip.id.0 == *b"idl1")
                .expect("upper body idle clip")
                .clone();
            upper
        };
        let (standing, pointing) = (pose(0), pose(3));
        assert!(pointing.num_frames > 1);
        assert!(pointing
            .key_frame_sets
            .values()
            .all(|frames| frames.len() == pointing.num_frames));
        assert!(standing.key_frame_sets.iter().any(|(joint, frames)| {
            format!("{:?}", frames[0]) != format!("{:?}", pointing.key_frame_sets[joint][0])
        }));
    }
}

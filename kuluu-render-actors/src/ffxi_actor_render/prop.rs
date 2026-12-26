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
use crate::scene::StandingCameraLocator;

/// A prop model that is being read, with the scale it is drawn at.
#[derive(Component)]
pub struct PropActorLoad(Task<Result<(LoadedActor, f32), String>>);

impl PropActorLoad {
    pub fn start(root: Arc<DatRoot>, file_id: u32) -> Self {
        Self(
            AsyncComputeTaskPool::get()
                .spawn(async move { load_npc(&root, file_id).map(|loaded| (loaded, 1.0)) }),
        )
    }

    /// A mannequin: the playable race's skeleton in the gear of its look,
    /// held in its pose.
    pub fn mannequin(root: Arc<DatRoot>, look: kuluu_snapshot::Mannequin) -> Self {
        Self(AsyncComputeTaskPool::get().spawn(async move {
            load_mannequin(&root, look).map(|loaded| {
                let scale = mannequin_scale(&loaded);
                (loaded, scale)
            })
        }))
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
/// skeleton's standing camera point.
pub fn spawn_prop_actors(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PropActorLoad)>,
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    mut assets: PropActorAssets,
) {
    for (owner, mut load) in &mut pending {
        let Some(result) = future::block_on(future::poll_once(&mut load.0)) else {
            continue;
        };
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
        // The owner's transform already turns DAT space into world space.
        commands
            .entity(actor)
            .insert((PropActor, Transform::IDENTITY, ChildOf(owner)));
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

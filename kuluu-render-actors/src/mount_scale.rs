//! The drawn size of a ridden mount, how far its rider's name rises
//! (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json), and the rate of its clips
//! (docs/charts/movement-mount-clip-rate.md).

use bevy::prelude::Component;
use ffxi_dat::cib::Cib;
use kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE;

/// The rider pose digits that keep a chocobo's name rise.
const UPRIGHT_POSES: [u8; 2] = [0, 6];

/// The name rise of every other rider pose.
const OTHER_POSE_RISE: f32 = 0.5;

/// The mounts whose name rise depends on the rider's race, races 1 to 8, on the other poses
/// (docs/mounted-name-rise-static-read-implement-084c-w798-20261227.json).
const RACE_NAME_RISES: [(u8, [f32; 8]); 2] = [
    (29, [-0.5, -0.5, -0.5, -1.1, 0.7, 0.7, -0.5, -0.05]),
    (37, [-0.4, -0.4, -0.4, -0.4, 0.8, 0.8, -0.4, -0.4]),
];

/// The rider values that size its mount.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MountRider {
    pub race: u8,
    pub graph_size: u8,
}

impl MountRider {
    /// `None` for a rider with no playable race, whose mount keeps its own first size.
    pub fn of(wire: &kuluu_snapshot::Entity) -> Option<Self> {
        match wire.look {
            Some(kuluu_snapshot::EntityLook::Equipped { race, .. }) => Some(Self {
                race,
                graph_size: wire.char_flags.graph_size,
            }),
            _ => None,
        }
    }
}

/// The mount's authored size for the rider's race, times the rider's own size.
pub fn ridden_mount_scale(mount: Option<Cib>, rider: Option<Cib>, graph_size: u8) -> f32 {
    let index = rider.map_or(0, |rider| rider.mount_size_index());
    mount.map_or(1.0, |mount| mount.scale_factor(index))
        * rider.map_or(1.0, |rider| rider.scale_factor(graph_size))
}

/// The factor on its rider's clip rate at which an actor plays its own clips. Only a ridden
/// model with a seat chunk has one: a ridden chocobo takes its rider's rate.
pub fn ridden_clip_rate(world_id: u32, mount_model: bool, info: Option<Cib>) -> f32 {
    if !mount_model || crate::scene::mount_actor_rider(world_id).is_none() {
        return 1.0;
    }
    info.map_or(1.0, |info| info.mount_clip_rate())
}

/// How far a rider's name rises, at rider scale 1. `mount_id` is `None` on a chocobo.
pub fn name_rise(mount_id: Option<u8>, race: u8, pose: u8) -> f32 {
    let Some(mount_id) = mount_id else {
        return MOUNTED_ANCHOR_RISE;
    };
    if UPRIGHT_POSES.contains(&pose) {
        return MOUNTED_ANCHOR_RISE;
    }
    RACE_NAME_RISES
        .iter()
        .find(|(mount, _)| *mount == mount_id)
        .and_then(|(_, rises)| rises.get(usize::from(race.checked_sub(1)?)))
        .copied()
        .unwrap_or(OTHER_POSE_RISE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffxi_actor_render::{race_info, read_dat};

    const YELLOW_CHOCOBO_RACE: u8 = 32;
    const RAPTOR_FILE: u32 = 0x1_9131;

    /// Race, size, chocobo scale and raptor scale from the installed Info records.
    const SCALES: [(u8, u8, f32, f32); 10] = [
        (1, 1, 1.0, 0.85),
        (2, 1, 1.0, 0.85),
        (3, 1, 1.25, 1.0),
        (4, 1, 1.25, 1.0),
        (5, 1, 0.87, 0.7395),
        (6, 1, 0.87, 0.7395),
        (7, 1, 0.93, 0.7905),
        (8, 0, 1.15, 0.92),
        (8, 1, 1.2, 0.96),
        (8, 2, 1.25, 1.0),
    ];

    #[test]
    fn a_mount_takes_its_size_from_the_race_and_size_of_its_rider() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let chocobo = race_info(&root, YELLOW_CHOCOBO_RACE);
        let raptor = ffxi_dat::resource_dir::ResourceDir::from_bytes(
            read_dat(&root, RAPTOR_FILE).expect("raptor model"),
        )
        .merged_cib();
        for (race, size, on_chocobo, on_raptor) in SCALES {
            let rider = race_info(&root, race);
            assert!(rider.is_some(), "race {race}");
            for (mount, expected) in [(chocobo, on_chocobo), (raptor, on_raptor)] {
                let scale = ridden_mount_scale(mount, rider, size);
                assert!(
                    (scale - expected).abs() < 1e-4,
                    "race {race} size {size}: {scale} is not {expected}"
                );
            }
        }
    }

    #[test]
    fn the_name_rise_follows_the_rider_pose() {
        const OTHER_MOUNT: u8 = 1;
        for (mount, pose, rise) in [
            (None, 3, 1.3),
            (Some(OTHER_MOUNT), 0, 1.3),
            (Some(OTHER_MOUNT), 6, 1.3),
            (Some(OTHER_MOUNT), 1, 0.5),
            (Some(OTHER_MOUNT), 7, 0.5),
            (Some(29), 0, 1.3),
            (Some(37), 6, 1.3),
        ] {
            assert_eq!(name_rise(mount, 1, pose), rise, "{mount:?} pose {pose}");
        }
    }

    #[test]
    fn mounts_29_and_37_take_their_name_rise_from_the_riders_race() {
        for (race, on_29, on_37) in [
            (1, -0.5, -0.4),
            (2, -0.5, -0.4),
            (3, -0.5, -0.4),
            (4, -1.1, -0.4),
            (5, 0.7, 0.8),
            (6, 0.7, 0.8),
            (7, -0.5, -0.4),
            (8, -0.05, -0.4),
        ] {
            assert_eq!(name_rise(Some(29), race, 1), on_29, "race {race}");
            assert_eq!(name_rise(Some(37), race, 1), on_37, "race {race}");
        }
        assert_eq!(name_rise(Some(29), 0, 1), OTHER_POSE_RISE);
    }

    #[test]
    fn only_a_ridden_mount_model_takes_its_info_rate() {
        let info = Cib {
            mount_rate_percent: Some(50),
            ..Cib::parse(*b"info", &[0u8; ffxi_dat::cib::CIB_LEN]).unwrap()
        };
        const RIDER: u32 = 1;
        let mount = crate::scene::mount_actor_id(RIDER);
        assert_eq!(ridden_clip_rate(mount, true, Some(info)), 0.5);
        // A chocobo model has no seat chunk, and an unridden mount model keeps its own rate.
        assert_eq!(ridden_clip_rate(mount, false, Some(info)), 1.0);
        assert_eq!(ridden_clip_rate(RIDER, true, Some(info)), 1.0);
        assert_eq!(ridden_clip_rate(mount, true, None), 1.0);
    }

    #[test]
    fn a_mount_with_no_known_rider_keeps_its_first_size() {
        assert!((ridden_mount_scale(None, None, 1) - 1.0).abs() < 1e-6);
    }
}

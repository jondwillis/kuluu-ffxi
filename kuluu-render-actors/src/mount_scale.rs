//! The drawn size of a ridden mount
//! (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json).

use bevy::prelude::Component;
use ffxi_dat::cib::Cib;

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
    fn a_mount_with_no_known_rider_keeps_its_first_size() {
        assert!((ridden_mount_scale(None, None, 1) - 1.0).abs() < 1e-6);
    }
}

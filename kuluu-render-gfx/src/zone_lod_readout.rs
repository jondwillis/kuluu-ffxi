//! Harness readout of the zone placement mesh variant drawn this frame.
//!
//! [`report_zone_lod`] runs after `select_zone_mmb_lod` and only reads. It measures
//! the same eye-to-placement distance and applies the same draw test, so the
//! query answers what selection chose without feeding anything back into it.

use bevy::prelude::*;
use ffxi_dat::mzb::MmbLodLevel;

use crate::dat_mzb::{
    ActiveZoneVisibility, ZoneBlockSlot, ZoneChunkCull, ZoneChunkCullSettings, ZoneMeshLod,
    ZONE_SLOT_MAIN,
};

/// One multi-variant placement entity as selection saw it this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneLodEntry {
    pub placement: String,
    /// Bevy-frame placement translation.
    pub translation: Vec3,
    pub eye_distance: f32,
    pub level: MmbLodLevel,
    /// Whether this entity's own mesh variant is the one drawn.
    pub drawn: bool,
    pub level_mask: u8,
    pub near: f32,
    pub mid: f32,
    pub far: f32,
}

/// Latest readout; empty until the first zone view camera frame.
#[derive(Resource, Debug, Default)]
pub struct ZoneLodReadout {
    pub eye: Option<Vec3>,
    pub entries: Vec<ZoneLodEntry>,
}

fn placement_name(id: &[u8; 16]) -> String {
    let end = id.iter().position(|&b| b == 0).unwrap_or(id.len());
    String::from_utf8_lossy(&id[..end]).into_owned()
}

/// `listed` is false for a placement off the active visibility list, which is
/// never drawn.
pub fn zone_lod_entry(
    lod: &ZoneMeshLod,
    listed: bool,
    chunk: &GlobalTransform,
    camera: &GlobalTransform,
    cull: ZoneChunkCull,
) -> ZoneLodEntry {
    let translation = chunk.translation();
    let dist_sq = translation.distance_squared(camera.translation());
    ZoneLodEntry {
        placement: placement_name(&lod.placement),
        translation,
        eye_distance: dist_sq.sqrt(),
        level: lod.thresholds.select(dist_sq),
        drawn: listed && lod.is_drawn_from(chunk, camera, cull),
        level_mask: lod.level_mask,
        near: lod.thresholds.near_sq.sqrt(),
        mid: lod.thresholds.mid_sq.sqrt(),
        far: lod.thresholds.far_sq.sqrt(),
    }
}

pub fn report_zone_lod(
    camera_q: Query<&GlobalTransform, With<crate::weather::ZoneViewCamera>>,
    cull: ZoneChunkCullSettings,
    visibility: Res<ActiveZoneVisibility>,
    lod_q: Query<(
        &GlobalTransform,
        &ZoneMeshLod,
        Option<&ZoneBlockSlot>,
        Has<crate::zone_spawn_tags::ZoneDoorLeaf>,
    )>,
    mut readout: ResMut<ZoneLodReadout>,
) {
    readout.entries.clear();
    let Ok(camera_t) = camera_q.single() else {
        readout.eye = None;
        return;
    };
    readout.eye = Some(camera_t.translation());
    let cull = cull.cull();
    readout
        .entries
        .extend(lod_q.iter().map(|(t, lod, slot, door_leaf)| {
            let slot = slot.map_or(ZONE_SLOT_MAIN, |s| s.0);
            let listed = door_leaf || visibility.admits(slot, lod.placement_index);
            zone_lod_entry(lod, listed, t, camera_t, cull)
        }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::mzb::MmbLodThresholds;

    fn lod(mask: u8) -> ZoneMeshLod {
        let mut placement = [0u8; 16];
        placement[..10].copy_from_slice(b"_ron_w10_m");
        ZoneMeshLod {
            thresholds: MmbLodThresholds {
                near_sq: 30.0 * 30.0,
                mid_sq: 50.0 * 50.0,
                far_sq: 160.0 * 160.0,
            },
            level_mask: mask,
            uses_lod_rendering: true,
            placement,
            placement_index: 0,
            high_box: None,
        }
    }

    const CULL: ZoneChunkCull = ZoneChunkCull {
        draw_distance_sq: 1.0e6,
        draw_scale: 1.0,
    };

    #[test]
    fn level_changes_at_near_and_mid_distances() {
        let at = |d: f32| {
            let chunk = GlobalTransform::from_xyz(0.0, 0.0, d);
            zone_lod_entry(&lod(0b111), true, &chunk, &GlobalTransform::IDENTITY, CULL)
        };
        assert_eq!(at(62.0).level, MmbLodLevel::Low);
        assert_eq!(at(50.0).level, MmbLodLevel::Medium);
        assert_eq!(at(30.0).level, MmbLodLevel::High);
        assert_eq!(at(18.0).level, MmbLodLevel::High);
        let e = at(40.0);
        assert_eq!(e.placement, "_ron_w10_m");
        assert!((e.eye_distance - 40.0).abs() < 1e-4);
        assert_eq!((e.near, e.mid, e.far), (30.0, 50.0, 160.0));
    }

    #[test]
    fn drawn_follows_the_entity_level_mask() {
        let pos = &GlobalTransform::from_xyz(0.0, 0.0, 40.0);
        let eye = &GlobalTransform::IDENTITY;
        assert!(zone_lod_entry(&lod(MmbLodLevel::Medium.mask()), true, pos, eye, CULL).drawn);
        assert!(!zone_lod_entry(&lod(MmbLodLevel::High.mask()), true, pos, eye, CULL).drawn);
        assert!(!zone_lod_entry(&lod(MmbLodLevel::Medium.mask()), false, pos, eye, CULL).drawn);
    }
}

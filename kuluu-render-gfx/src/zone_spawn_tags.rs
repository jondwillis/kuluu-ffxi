#![cfg(not(target_arch = "wasm32"))]

//! Tags and state that zone spawning attaches to door leaves and voyage
//! backdrops, kept apart from the systems that pose them.

use std::collections::HashMap;

use bevy::prelude::*;

use ffxi_dat::mzb::{self, MmbPlacement};

use crate::dat_mzb::placement_bevy_transform;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DoorPose {
    pub rotation: Vec3,
    pub translation: Vec3,
}

/// One drawn placement of a `_`/`@` FourCC group, tagged with the slot a
/// Scheduler stage addresses it by.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ZoneDoorLeaf {
    /// The group's `BlockID`, little-endian — the same four bytes as the door
    /// entity's [`ffxi_proto::decode::DoorId`] and the zone-DAT directory name.
    pub four_cc: u32,

    /// `UnderscoreAtStruct::Subchunks` slot, which is what a 0x0C/0x0D stage's
    /// index operand selects.
    pub subchunk: u32,

    pub base_scale: Vec3,
    pub base_rot: Vec3,
    pub base_trans: Vec3,
    pub world_offset: Vec3,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct ZoneDoorMesh(pub ZoneDoorLeaf);

impl DoorPose {
    pub fn local_transform(self) -> Transform {
        Transform::from_translation(self.translation).with_rotation(Quat::from_euler(
            EulerRot::XYZEx,
            self.rotation.x,
            self.rotation.y,
            self.rotation.z,
        ))
    }
}

pub type DoorLeafKey = (u32, u32);

impl ZoneDoorLeaf {
    pub fn new(subchunk: u32, placement: &MmbPlacement) -> Self {
        Self {
            four_cc: placement.block_id,
            subchunk,
            base_scale: Vec3::from_array(placement.scale),
            base_rot: Vec3::from_array(placement.rot),
            base_trans: Vec3::from_array(placement.trans),
            world_offset: Vec3::ZERO,
        }
    }

    /// The offset `LoadMzbRequest` spawns this zone's geometry at, so a re-posed
    /// leaf lands where the un-posed one did.
    pub fn with_world_offset(self, world_offset: Vec3) -> Self {
        Self {
            world_offset,
            ..self
        }
    }

    pub fn key(&self) -> DoorLeafKey {
        (self.four_cc, self.subchunk)
    }

    /// The placement's authored translation, FFXI axes.
    pub fn authored_translation(&self) -> Vec3 {
        self.base_trans
    }

    /// The leaf's world matrix under `pose`. [`DoorPose::default`] reproduces the
    /// matrix the placement spawned with, bit for bit.
    pub fn posed_transform(&self, pose: DoorPose) -> Mat4 {
        // retail-2026-09 FFXiMain.dll RVA 0xACF90 composes the animated
        // local matrix with the cached initial leaf matrix through RVA 0x27D10.
        Mat4::from_translation(self.world_offset)
            * placement_bevy_transform(self.base_scale, self.base_rot, self.base_trans)
            * pose.local_transform().to_matrix()
    }
}

/// Placement index -> subchunk slot, for every member of a `_`/`@` group.
pub fn leaf_slots(placements: &[MmbPlacement]) -> HashMap<usize, u32> {
    let mut out = HashMap::new();
    for group in mzb::underscore_at_groups(placements) {
        for (slot, placement_idx) in group.subchunks.iter().enumerate() {
            out.insert(*placement_idx, slot as u32);
        }
    }
    out
}

#[derive(Component)]
pub struct VoyageBackdrop(pub Mat4);

#[derive(Resource, Default)]
pub struct VoyageState {
    pub file_id: Option<u32>,
    pub routes: Vec<([u8; 4], ffxi_dat::vehicle::VoyageRoute)>,
    /// The matrix that carries the scenery past the ship now, in Bevy axes. Identity without a
    /// route.
    pub frame: Mat4,
}

impl VoyageState {
    pub fn new(file_id: u32, routes: Vec<([u8; 4], ffxi_dat::vehicle::VoyageRoute)>) -> Self {
        Self {
            file_id: Some(file_id),
            routes,
            frame: Mat4::IDENTITY,
        }
    }
}

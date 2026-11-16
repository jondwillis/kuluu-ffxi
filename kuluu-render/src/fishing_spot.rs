//! Native client-side fishing eligibility, shared by menus and `/fish`.
//!
//! The policy follows historical secondary implementation work in research/xim
//! UiState.kt `getCurrentActions`, Scene.kt `canFish`, and AssetViewer.kt `canFish`.
//! Its general eligibility rules remain unverified against the pinned executable.
//! The server separately checks its `fishing_area` bounds
//! (vendor/server/src/map/utils/fishingutils.cpp `GetFishingArea`).

use bevy::prelude::*;

/// Snapshot equipment slot ids, LSB `SLOT_RANGED` / `SLOT_AMMO`
/// (vendor/server/src/map/entities/battle_entity.h SLOTTYPE SLOT_RANGED).
const SLOT_RANGE: usize = crate::equip_slot::EquipmentIndex::Range as usize;
const SLOT_AMMO: usize = crate::equip_slot::EquipmentIndex::Ammo as usize;

/// Why the player cannot cast, or that they can. The reason is what `/fish`
/// echoes back; the menu only asks whether it is [`FishingGate::Ready`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FishingGate {
    Ready,
    /// Already fishing, engaged, in a cutscene, or dead.
    #[default]
    Busy,
    NoRod,
    NoBait,
    /// Nothing castable ahead, regardless of equipped fishing gear.
    NoWater,
}

impl FishingGate {
    pub fn is_ready(self) -> bool {
        self == FishingGate::Ready
    }

    /// Location and busy refusals leave targeting unchanged. Other attempts
    /// relinquish the current selection, including equipment refusals.
    pub fn clears_target(self) -> bool {
        matches!(self, Self::Ready | Self::NoRod | Self::NoBait)
    }

    /// Native preflight text. Rod and bait refusals retain LSB wording
    /// (`FISHMESSAGEOFFSET_NOROD` / `_NOBAIT`); location refusal matches the
    /// observed reference message. This does not locate the reference checks.
    pub fn refusal(self) -> Option<&'static str> {
        Some(match self {
            FishingGate::Ready => return None,
            FishingGate::Busy => "You cannot use that command at this time.",
            FishingGate::NoRod => "You can't fish without a rod in your hands.",
            FishingGate::NoBait => "You can't fish without bait on the hook.",
            FishingGate::NoWater => "You cannot fish here.",
        })
    }
}

/// Recomputed each frame from the snapshot and the loaded zone collision, so
/// menu construction and `/fish` read one answer instead of each deriving it.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FishingSpot(pub FishingGate);

/// The equipment and busy-state half of the gate — everything that does not need
/// zone collision, so it stays testable without a loaded zone.
pub fn gate_from_snapshot(snapshot: &kuluu_snapshot::SceneSnapshot) -> FishingGate {
    let self_dead = snapshot
        .self_char_id
        .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
        .is_some_and(|e| e.is_dead());
    let engaged = matches!(
        snapshot.current_goal,
        Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
    );
    if self_dead || engaged || snapshot.self_fishing.is_some() || snapshot.dialog.is_some() {
        return FishingGate::Busy;
    }

    let is_gear = |slot: usize| {
        snapshot.equipped[slot].is_some_and(ffxi_vocab::weapon_skill::is_fishing_gear)
    };
    if !is_gear(SLOT_RANGE) {
        return FishingGate::NoRod;
    }
    if !is_gear(SLOT_AMMO) {
        return FishingGate::NoBait;
    }
    FishingGate::Ready
}

/// Fails open when the zone collision has not landed yet: a gate that refuses
/// while the geometry loads would make fishing unusable right after a zone-in,
/// and the server validates the spot regardless.
#[cfg(not(target_arch = "wasm32"))]
pub fn update_fishing_spot(
    state: Res<crate::snapshot::SceneState>,
    geom: Res<crate::dat_mzb::MzbCollisionGeometry>,
    mut spot: ResMut<FishingSpot>,
) {
    use crate::combat_stance::heading_forward;
    use crate::dat_mzb::facing_water;

    let snapshot = &state.snapshot;
    let mut gate = gate_from_snapshot(snapshot);
    if gate != FishingGate::Busy && geom.tri_count() > 0 {
        let pos = crate::ffxi_to_bevy(snapshot.self_pos.pos);
        if !facing_water(&geom, pos, heading_forward(snapshot.self_pos.heading)) {
            gate = FishingGate::NoWater;
        }
    }
    if spot.0 != gate {
        spot.0 = gate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::SceneSnapshot;

    /// vendor/server/sql/fishing_rod.sql fishing_rod 17011 "Ebisu Fishing Rod" and
    /// fishing_bait.sql fishing_bait 16992 "Slice of Bluetail". Both are SKILL_FISHING in
    /// item_weapon.sql, which is what the gate actually reads.
    const ROD: u16 = 17011;
    const BAIT: u16 = 16992;

    fn rigged() -> SceneSnapshot {
        let mut s = SceneSnapshot::default();
        s.equipped[SLOT_RANGE] = Some(ROD);
        s.equipped[SLOT_AMMO] = Some(BAIT);
        s
    }

    #[test]
    fn rod_and_bait_pass_the_equipment_gate() {
        assert!(ffxi_vocab::weapon_skill::is_fishing_gear(ROD));
        assert!(ffxi_vocab::weapon_skill::is_fishing_gear(BAIT));
        assert_eq!(gate_from_snapshot(&rigged()), FishingGate::Ready);
    }

    #[test]
    fn missing_rod_and_bait_are_reported_apart() {
        let mut s = rigged();
        s.equipped[SLOT_RANGE] = None;
        assert_eq!(gate_from_snapshot(&s), FishingGate::NoRod);

        let mut s = rigged();
        s.equipped[SLOT_AMMO] = None;
        assert_eq!(gate_from_snapshot(&s), FishingGate::NoBait);
    }

    #[test]
    fn a_sword_in_the_ranged_slot_is_not_a_rod() {
        let mut s = rigged();
        s.equipped[SLOT_RANGE] = Some(16537);
        assert_eq!(gate_from_snapshot(&s), FishingGate::NoRod);
    }

    #[test]
    fn an_active_cast_blocks_a_second_one() {
        let mut s = rigged();
        s.self_fishing = Some(kuluu_snapshot::SelfFishing {
            phase: 0,
            fish_max: 0,
            fish_hp: 0,
            arrow: None,
            size: None,
        });
        assert_eq!(gate_from_snapshot(&s), FishingGate::Busy);
    }

    #[test]
    fn every_refusal_but_ready_has_a_line() {
        assert_eq!(FishingGate::Ready.refusal(), None);
        for g in [
            FishingGate::Busy,
            FishingGate::NoRod,
            FishingGate::NoBait,
            FishingGate::NoWater,
        ] {
            assert!(g.refusal().is_some(), "{g:?} has no refusal line");
        }
    }

    #[test]
    fn eligibility_queries_collision_in_world_coordinates() {
        use crate::dat_mzb::{ground_tests::slab_block_at, MzbCollisionGeometry};

        let mut state = crate::snapshot::SceneState {
            snapshot: rigged(),
            ..Default::default()
        };
        state.snapshot.self_pos.pos = kuluu_snapshot::Vec3 {
            x: -17.217,
            y: -43.797,
            z: -2.0,
        };
        state.snapshot.self_pos.heading = 192;
        let water_center = Vec2::new(-17.217, 40.797);
        let mut water = slab_block_at(water_center, 0.0);
        water.tri_terrain = vec![9; water.indices.len() / 3];
        let mut app = App::new();
        app.insert_resource(state)
            .insert_resource(MzbCollisionGeometry::from_block(water))
            .init_resource::<FishingSpot>()
            .add_systems(Update, update_fishing_spot);

        app.update();
        assert_eq!(app.world().resource::<FishingSpot>().0, FishingGate::Ready);

        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::NoWater
        );

        for slot in [SLOT_RANGE, SLOT_AMMO] {
            {
                let mut state = app
                    .world_mut()
                    .resource_mut::<crate::snapshot::SceneState>();
                state.snapshot.equipped = rigged().equipped;
                state.snapshot.equipped[slot] = None;
            }
            app.update();
            assert_eq!(
                app.world().resource::<FishingSpot>().0,
                FishingGate::NoWater,
                "dry geometry takes precedence over missing equipment"
            );
        }
    }
}

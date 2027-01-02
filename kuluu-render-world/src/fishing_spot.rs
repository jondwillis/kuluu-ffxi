//! Native client-side fishing eligibility, shared by menus and `/fish`.
//!
//! The policy follows historical secondary implementation work in research/xim
//! UiState.kt `getCurrentActions`, Scene.kt `canFish`, and AssetViewer.kt `canFish`.
//! That source is not an authority. `docs/fishing-contract-audit.json` maps each rule to its
//! reference evidence; eligibility at places it does not record remains unverified.
//! The server separately checks its `fishing_area` bounds
//! (vendor/server/src/map/utils/fishingutils.cpp `GetFishingArea`).

use bevy::prelude::*;

/// Snapshot equipment slot ids, LSB `SLOT_RANGED` / `SLOT_AMMO`
/// (vendor/server/src/map/entities/battle_entity.h SLOTTYPE SLOT_RANGED).
const SLOT_RANGE: usize = kuluu_render_core::equip_slot::EquipmentIndex::Range as usize;
const SLOT_AMMO: usize = kuluu_render_core::equip_slot::EquipmentIndex::Ammo as usize;

/// Cloister of Tides, where the reference's `/fish` refuses even facing water
/// (docs/charts/craft-fish-without-rod-or-bait.md).
const CLOISTER_OF_TIDES_ZONE: u16 = 211;

/// Why the menu offers no cast, or that it does. `/fish` refuses on its own only
/// for [`FishingGate::Busy`] and [`FishingGate::NoWater`]; the menu asks whether
/// the gate is [`FishingGate::Ready`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FishingGate {
    Ready,
    /// Engaged, in a dialog, or dead.
    #[default]
    Busy,
    /// The reference fishing busy flag is set or the actor shows a fishing status.
    /// `/fish` returns silently with no message and no packet
    /// (`docs/fishing-cast-busy-observations.md`).
    AlreadyFishing,
    NoRod,
    NoBait,
    /// Nothing castable ahead, or a zone the reference refuses, regardless of
    /// equipped fishing gear.
    NoWater,
}

impl FishingGate {
    pub fn is_ready(self) -> bool {
        self == FishingGate::Ready
    }

    /// Location and busy refusals leave targeting unchanged. Other attempts
    /// relinquish the current selection, also without a rod or bait.
    pub fn clears_target(self) -> bool {
        matches!(self, Self::Ready | Self::NoRod | Self::NoBait)
    }

    /// Chat mode of the refusal line. The reference prints the location
    /// refusal in mode 123 (pink). Busy keeps the plain system line.
    pub fn refusal_mode(self) -> Option<u8> {
        (self == FishingGate::NoWater).then_some(123)
    }

    /// The line `/fish` prints instead of sending the cast. The reference checks
    /// neither rod nor bait: it sends the fish action and the server refuses
    /// (docs/fishing-gap-research-20261202.md item 2).
    pub fn refusal(self) -> Option<&'static str> {
        match self {
            FishingGate::Ready
            | FishingGate::AlreadyFishing
            | FishingGate::NoRod
            | FishingGate::NoBait => None,
            FishingGate::Busy => Some("You cannot use that command at this time."),
            FishingGate::NoWater => Some("You cannot fish here."),
        }
    }
}

/// Recomputed each frame from the snapshot and the loaded zone collision, so
/// menu construction and `/fish` read one answer instead of each deriving it.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FishingSpot(pub FishingGate);

/// The water in front of a fishing player is gone. The session gives up if mode 2 is out.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FishingWaterLost;

/// [`kuluu_snapshot::SelfFishing::phase`] while no fish has bitten.
#[cfg(not(target_arch = "wasm32"))]
const BITE_WAIT_PHASE: u8 = 0;

/// [`kuluu_snapshot::SelfFishing::phase`] while the fish is fought.
#[cfg(not(target_arch = "wasm32"))]
const FIGHT_PHASE: u8 = 1;

/// Interval of the water test of a cast: 64 frames of the 30 FPS baseline
/// (docs/fishing-packet-state-observations.md, Ground checks).
pub const WATER_RECHECK: std::time::Duration = std::time::Duration::from_nanos(2_133_333_333);

/// Whether the ground under the player fails the chocobo dig floor test. Recomputed with
/// [`FishingSpot`]; it stays `false` (fail open) until zone collision loads. The zone and
/// chocobo rules are the consumer's.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct DigSpot {
    pub refused: bool,
}

/// Zones the reference treats as [S] zones for `/dig`. Its client refuses there unless the
/// chocobo index is 2 to 4; the server sends 0.
pub fn is_dig_refusing_zone(zone_id: u16) -> bool {
    ffxi_dat::zone_dat::is_past_zone(zone_id)
}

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
    if self_dead || engaged || snapshot.dialog.is_some() {
        return FishingGate::Busy;
    }
    if snapshot.self_fishing.is_some()
        || ffxi_proto::decode::animation::fishing_phase(snapshot.self_server_status).is_some()
    {
        return FishingGate::AlreadyFishing;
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

/// Ordering label for the eligibility writer. Menus and `/fish` read
/// [`FishingSpot`] after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FishingEligibilitySet;

/// The single writer of [`FishingSpot`] and [`FishingWaterLost`]. The renderer root
/// provides the
/// resource, so consumers read the default `Busy` gate, never a stale
/// `Ready`, when a host omits this plugin.
pub struct FishingEligibilityPlugin;

impl Plugin for FishingEligibilityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FishingSpot>()
            .init_resource::<DigSpot>()
            .init_resource::<Time>()
            .add_message::<FishingWaterLost>()
            .add_systems(Update, update_fishing_spot.in_set(FishingEligibilitySet));
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, watch_water.in_set(FishingEligibilitySet));
    }
}

/// Repeats the water test of `/fish` through the bite wait and the fight, first at the start of
/// each. The session ignores a loss before mode 2. Collision that has not loaded does not count
/// as dry here: it must not give up a cast or a hooked fish.
#[cfg(not(target_arch = "wasm32"))]
fn watch_water(
    time: Res<Time>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    geom: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    mut next_check: Local<Option<(u8, std::time::Duration)>>,
    mut lost: MessageWriter<FishingWaterLost>,
) {
    let snapshot = &state.snapshot;
    let Some(phase) = snapshot
        .self_fishing
        .map(|fishing| fishing.phase)
        .filter(|phase| matches!(*phase, BITE_WAIT_PHASE | FIGHT_PHASE))
    else {
        *next_check = None;
        return;
    };
    if let Some(left) = next_check
        .filter(|(checked, _)| *checked == phase)
        .and_then(|(_, left)| left.checked_sub(time.delta()))
        .filter(|left| !left.is_zero())
    {
        *next_check = Some((phase, left));
        return;
    }
    *next_check = Some((phase, WATER_RECHECK));
    if geom
        .as_deref()
        .is_some_and(|geom| geom.tri_count() > 0 && !water_ahead(geom, snapshot))
    {
        lost.write(FishingWaterLost);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn water_ahead(
    geom: &kuluu_render_gfx::dat_mzb::MzbCollisionGeometry,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> bool {
    kuluu_render_gfx::dat_mzb::facing_water(
        geom,
        kuluu_render_actors::scene::ffxi_to_bevy(snapshot.self_pos.pos),
        kuluu_render_actors::combat_stance::heading_forward(snapshot.self_pos.heading),
    )
}

/// Refuses while the zone collision has not landed, as the reference's water test passes only
/// on a water hit (docs/fishing-packet-state-observations.md, Ground checks). The wasm viewer
/// loads no collision and leaves the spot to the server.
pub fn update_fishing_spot(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    #[cfg(not(target_arch = "wasm32"))] geom: Option<
        Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    >,
    mut spot: ResMut<FishingSpot>,
    mut dig: ResMut<DigSpot>,
) {
    let snapshot = &state.snapshot;
    let mut gate = gate_from_snapshot(snapshot);
    if !matches!(gate, FishingGate::Busy | FishingGate::AlreadyFishing)
        && snapshot.zone_id == Some(CLOISTER_OF_TIDES_ZONE)
    {
        gate = FishingGate::NoWater;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !matches!(gate, FishingGate::Busy | FishingGate::AlreadyFishing)
        && !geom
            .as_deref()
            .is_some_and(|geom| water_ahead(geom, snapshot))
    {
        gate = FishingGate::NoWater;
    }
    #[allow(unused_mut)]
    let mut dig_refused = false;
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(geom) = geom.as_deref().filter(|g| g.tri_count() > 0) {
        let pos = kuluu_render_actors::scene::ffxi_to_bevy(snapshot.self_pos.pos);
        dig_refused = !kuluu_render_gfx::dat_mzb::ground_allows_dig(geom, pos);
    }
    if dig.refused != dig_refused {
        dig.refused = dig_refused;
    }
    if spot.0 != gate {
        spot.0 = gate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::SceneSnapshot;

    #[test]
    fn dig_refuses_in_the_s_zones_only() {
        assert!(is_dig_refusing_zone(80));
        assert!(is_dig_refusing_zone(99));
        assert!(is_dig_refusing_zone(136));
        assert!(is_dig_refusing_zone(137));
        assert!(!is_dig_refusing_zone(100));
        assert!(!is_dig_refusing_zone(79));
        assert!(!is_dig_refusing_zone(135));
    }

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
    fn an_active_cast_blocks_a_second_one_silently() {
        let mut s = rigged();
        s.self_fishing = Some(kuluu_snapshot::SelfFishing {
            phase: 0,
            fish_max: 0,
            fish_hp: 0,
            arrow: None,
            size: None,
            fight_flags: None,
        });
        assert_eq!(gate_from_snapshot(&s), FishingGate::AlreadyFishing);
        assert_eq!(FishingGate::AlreadyFishing.refusal(), None);
        assert_eq!(FishingGate::AlreadyFishing.refusal_mode(), None);
        assert!(!FishingGate::AlreadyFishing.clears_target());
        assert!(!FishingGate::AlreadyFishing.is_ready());
    }

    #[test]
    fn a_fishing_status_blocks_a_second_one_silently() {
        for status in [38u8, 43, 50, 56, 57, 62] {
            let mut s = rigged();
            s.self_server_status = status;
            assert_eq!(
                gate_from_snapshot(&s),
                FishingGate::AlreadyFishing,
                "status {status}"
            );
        }
        let mut s = rigged();
        s.self_server_status = 0;
        assert_eq!(gate_from_snapshot(&s), FishingGate::Ready);
    }

    #[test]
    fn only_the_location_and_busy_refusals_are_local() {
        assert_eq!(FishingGate::NoWater.refusal_mode(), Some(123));
        assert_eq!(FishingGate::Busy.refusal_mode(), None);
        assert_eq!(FishingGate::AlreadyFishing.refusal_mode(), None);
        assert_eq!(FishingGate::Ready.refusal_mode(), None);
        for g in [FishingGate::Busy, FishingGate::NoWater] {
            assert!(g.refusal().is_some(), "{g:?} has no refusal line");
        }
        for g in [
            FishingGate::Ready,
            FishingGate::AlreadyFishing,
            FishingGate::NoRod,
            FishingGate::NoBait,
        ] {
            assert_eq!(g.refusal(), None, "{g:?}");
            assert_eq!(g.refusal_mode(), None, "{g:?}");
        }
    }

    /// Water ahead of the returned snapshot at heading 192, and dry ground at heading 64.
    fn waterside() -> (
        SceneSnapshot,
        kuluu_render_gfx::dat_mzb::MzbCollisionGeometry,
    ) {
        use kuluu_render_gfx::dat_mzb::{ground_tests::slab_block_at, MzbCollisionGeometry};

        let mut snapshot = rigged();
        snapshot.self_pos.pos = kuluu_snapshot::Vec3 {
            x: -17.217,
            y: -43.797,
            z: -2.0,
        };
        snapshot.self_pos.heading = 192;
        let mut water = slab_block_at(Vec2::new(-17.217, 40.797), 0.0);
        water.tri_terrain = vec![9; water.indices.len() / 3];
        (snapshot, MzbCollisionGeometry::from_block(water))
    }

    #[test]
    fn eligibility_queries_collision_in_world_coordinates() {
        let (snapshot, water) = waterside();
        let state = kuluu_render_core::snapshot::SceneState {
            snapshot,
            ..Default::default()
        };
        let mut app = App::new();
        app.insert_resource(state)
            .insert_resource(water)
            .init_resource::<FishingSpot>()
            .init_resource::<DigSpot>()
            .add_systems(Update, update_fishing_spot);

        app.update();
        assert_eq!(app.world().resource::<FishingSpot>().0, FishingGate::Ready);

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::NoWater
        );

        for (zone_id, want) in [
            (CLOISTER_OF_TIDES_ZONE, FishingGate::NoWater),
            (100, FishingGate::Ready),
        ] {
            let mut state = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            state.snapshot.zone_id = Some(zone_id);
            state.snapshot.self_pos.heading = 192;
            app.update();
            assert_eq!(app.world().resource::<FishingSpot>().0, want, "{zone_id}");
        }
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .self_pos
            .heading = 64;

        for slot in [SLOT_RANGE, SLOT_AMMO] {
            {
                let mut state = app
                    .world_mut()
                    .resource_mut::<kuluu_render_core::snapshot::SceneState>();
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

    fn eligibility_app() -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_plugins(FishingEligibilityPlugin);
        app
    }

    fn set_snapshot(app: &mut App, snapshot: SceneSnapshot) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot = snapshot;
    }

    /// docs/fishing-packet-state-observations.md, Ground checks.
    #[test]
    fn the_gate_refuses_until_collision_has_loaded() {
        let (snapshot, water) = waterside();
        let mut app = eligibility_app();
        set_snapshot(&mut app, snapshot);
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::NoWater
        );

        app.insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::default());
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::NoWater
        );

        app.insert_resource(water);
        app.update();
        assert_eq!(app.world().resource::<FishingSpot>().0, FishingGate::Ready);

        let mut casting = rigged();
        casting.self_server_status = 56;
        set_snapshot(&mut app, casting);
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::AlreadyFishing
        );
    }

    fn advance(app: &mut App, by: std::time::Duration) -> usize {
        app.world_mut().resource_mut::<Time>().advance_by(by);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<FishingWaterLost>>()
            .drain()
            .count()
    }

    /// docs/fishing-packet-state-observations.md, Ground checks.
    #[test]
    fn a_cast_reports_lost_water_in_the_bite_wait_and_the_fight() {
        use std::time::Duration;

        let (mut snapshot, water) = waterside();
        snapshot.self_fishing = Some(kuluu_snapshot::SelfFishing {
            phase: FIGHT_PHASE,
            fish_max: 100,
            fish_hp: 100,
            arrow: None,
            size: None,
            fight_flags: None,
        });
        let mut app = eligibility_app();
        let mut dry = snapshot.clone();
        dry.self_pos.heading = 64;

        set_snapshot(&mut app, dry.clone());
        assert_eq!(advance(&mut app, Duration::ZERO), 0, "no collision");

        app.insert_resource(water);
        set_snapshot(&mut app, snapshot.clone());
        assert_eq!(advance(&mut app, WATER_RECHECK), 0, "water ahead");

        set_snapshot(&mut app, dry.clone());
        assert_eq!(advance(&mut app, Duration::from_secs(1)), 0, "not yet due");
        assert_eq!(advance(&mut app, WATER_RECHECK), 1);

        if let Some(fishing) = dry.self_fishing.as_mut() {
            fishing.phase = BITE_WAIT_PHASE;
        }
        set_snapshot(&mut app, dry.clone());
        assert_eq!(advance(&mut app, Duration::ZERO), 1, "bite wait");
        assert_eq!(advance(&mut app, WATER_RECHECK), 1, "bite wait repeat");

        dry.self_fishing = None;
        set_snapshot(&mut app, dry);
        assert_eq!(advance(&mut app, WATER_RECHECK), 0, "not fishing");
    }

    #[test]
    fn the_refusing_zone_does_not_wait_for_collision() {
        let mut app = eligibility_app();
        let mut snapshot = rigged();
        snapshot.zone_id = Some(CLOISTER_OF_TIDES_ZONE);
        set_snapshot(&mut app, snapshot);
        app.update();
        assert_eq!(
            app.world().resource::<FishingSpot>().0,
            FishingGate::NoWater
        );
    }

    /// With a ready snapshot, only the host that adds the plugin offers fishing.
    /// The omitted host keeps the default gate and never reads a stale `Ready`.
    #[test]
    fn only_the_composed_writer_turns_a_ready_snapshot_into_ready() {
        let mut omitted = App::new();
        omitted.init_resource::<kuluu_render_core::snapshot::SceneState>();
        omitted.init_resource::<FishingSpot>();
        set_snapshot(&mut omitted, rigged());
        omitted.update();
        assert_eq!(
            omitted.world().resource::<FishingSpot>().0,
            FishingGate::Busy
        );

        let (snapshot, water) = waterside();
        let mut composed = eligibility_app();
        composed.insert_resource(water);
        set_snapshot(&mut composed, snapshot);
        composed.update();
        assert_eq!(
            composed.world().resource::<FishingSpot>().0,
            FishingGate::Ready
        );

        set_snapshot(&mut composed, SceneSnapshot::default());
        composed.update();
        assert!(!composed.world().resource::<FishingSpot>().0.is_ready());
    }

    /// A host without the plugin reads the default gate, which never offers
    /// fishing.
    #[test]
    fn an_omitted_writer_leaves_the_default_busy_gate() {
        let mut app = App::new();
        app.init_resource::<FishingSpot>();
        app.update();
        assert!(!app.world().resource::<FishingSpot>().0.is_ready());
    }
}

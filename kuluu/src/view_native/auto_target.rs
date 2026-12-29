//! Auto-target: select an attacking monster or the own character when the player
//! has no target, and re-engage after the main target dies.

use bevy::prelude::{
    in_state, App, IntoScheduleConfigs, Local, Plugin, Res, ResMut, Resource, Update,
};
use kuluu_render::{EventLog, InputMode, SceneState, Target};
use kuluu_session::state::{ActionKind, AgentCommand};
use kuluu_snapshot::{Entity, EntityKind, PartyMember, Vec3, ViewerEvent};

use super::engage::{claimed_by_other, claimed_by_party, in_engage_range};
use super::input::CommandTx;
use super::{cutscene_session, input, AppPhase};

/// The `/autotarget` switch. ON by default. The server has its own after-kill
/// retarget (vendor/server/src/map/ai/states/attack_state.cpp
/// CAttackState::UpdateTarget) that picks from the mobs attacking the player;
/// this path covers the same trigger client-side and applies the party-claim
/// priority.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoAttack {
    pub enabled: bool,
}

impl Default for AutoAttack {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Owns the re-engage after the main target dies. Without it the target stays
/// empty until the player or the server picks one.
pub struct AutoRetargetPlugin;

impl Plugin for AutoRetargetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AutoAttack>().add_systems(
            Update,
            auto_attack_retarget_system
                .after(cutscene_session::report_cutscene_motion_done_system)
                .after(input::dispatch_target_change_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Candidates: mobs or pets whose bt target is self, targetable, inside the
/// server's engage range, and not claimed by another party. A claim held by
/// self or the party beats an unclaimed candidate; ties break on the seed so
/// distinct deaths roll distinct attackers.
pub fn pick_auto_target<'a>(
    entities: &'a [Entity],
    self_char_id: Option<u32>,
    self_pos: Vec3,
    party: &[PartyMember],
    seed: u64,
) -> Option<&'a Entity> {
    let self_id = self_char_id?;
    let candidates: Vec<&'a Entity> = entities
        .iter()
        .filter(|e| e.bt_target_id == self_id)
        .filter(|e| matches!(e.kind, EntityKind::Mob | EntityKind::Pet))
        .filter(|e| e.is_targetable())
        .filter(|e| in_engage_range(e.pos, self_pos))
        .filter(|e| !claimed_by_other(e, Some(self_id), party))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let ours: Vec<&'a Entity> = candidates
        .iter()
        .copied()
        .filter(|e| claimed_by_party(e, Some(self_id), party))
        .collect();
    let pool: &[&'a Entity] = if ours.is_empty() { &candidates } else { &ours };
    Some(pool[seed as usize % pool.len()])
}

/// Re-engage on target death. Fires on the frame the main target leaves the
/// slot with no server retarget filling it: a 0x058 assist that already
/// committed a new main target
/// (vendor/server/src/map/packets/s2c/0x058_assist.cpp) leaves the slot
/// filled and is left alone, and a Switch Target confirm in flight owns the
/// slot until its 0x058 lands. The weapon must be out — the server's ATTACK
/// byte (0x037 CHAR_STATUS, vendor/server/src/map/packets/char_status.cpp) —
/// so a disengaged player never re-arms.
pub fn auto_attack_retarget_system(
    auto: Res<AutoAttack>,
    target: Res<Target>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut prev_target: Local<Option<u32>>,
    mut frames: Local<u64>,
) {
    *frames += 1;
    let current = target.id;
    let prev = *prev_target;
    *prev_target = current;

    if !auto.enabled {
        return;
    }
    if prev.is_none() || current.is_some() {
        return;
    }
    if matches!(&*mode, InputMode::SubTarget(st) if st.pending_switch.is_some()) {
        return;
    }
    if state.snapshot.self_server_status != ffxi_proto::decode::animation::ATTACK {
        return;
    }
    let Some(self_id) = state.snapshot.self_char_id else {
        return;
    };
    let Some(pick) = pick_auto_target(
        &state.snapshot.entities,
        Some(self_id),
        state.snapshot.self_pos.pos,
        &state.snapshot.party,
        *frames,
    ) else {
        return;
    };
    let _ = cmd_tx.0.try_send(AgentCommand::Action {
        target_id: pick.id,
        target_index: pick.act_index,
        kind: ActionKind::ChangeTarget,
    });
}

/// Select the monster whose action targets the local player while no target is
/// set. The reference observations
/// `docs/combat-rdm4-spell-ws-aggro-paired-e684-w30-20261215.json` (route
/// `aggro`) and
/// `docs/targeting-attacker-config-off-reference-observation-20261220.json`
/// show the switch with an empty target and keep it with an existing or self
/// target; Config Auto-target OFF and `/autotarget off` do not suppress it.
pub fn auto_target_attacker_system(
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut target: ResMut<Target>,
    mut cursor: Local<u64>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let start = (*cursor).max(first);
    *cursor = total;

    if target.id.is_some() {
        return;
    }
    let Some(self_id) = state.snapshot.self_char_id else {
        return;
    };
    for g in start..total {
        let ViewerEvent::ActionStarted {
            actor_id,
            target_id: Some(victim),
            ..
        } = &events.recent[(g - first) as usize]
        else {
            continue;
        };
        let actor_id = *actor_id;
        if *victim != self_id || actor_id == self_id {
            continue;
        }
        let Some(actor) = state.snapshot.entities.iter().find(|e| e.id == actor_id) else {
            continue;
        };
        if !matches!(actor.kind, EntityKind::Mob | EntityKind::Pet) || !actor.is_targetable() {
            continue;
        }
        target.id = Some(actor_id);
        return;
    }
}

/// The one owner of the self target of a use: an accepted self-directed item,
/// spell or ability makes the own character the main target when none is set.
/// The write waits for the server's start receipt, so a refused use sets none.
/// An item and a spell start before they finish; most job abilities only finish
/// (docs/effects-leftovers-paired-observations-survey-b64a-w41-20261227.json,
/// docs/shared-server-leftovers-paired-observations-survey-b64a-w47-20261227.json).
pub fn self_use_target_system(
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut target: ResMut<Target>,
    mut cursor: Local<u64>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let start = (*cursor).max(first);
    *cursor = total;

    if target.id.is_some() {
        return;
    }
    let Some(self_id) = state.snapshot.self_char_id else {
        return;
    };
    let used_on_self = (start..total).any(|g| {
        matches!(
            &events.recent[(g - first) as usize],
            ViewerEvent::ActionStarted {
                actor_id,
                target_id: Some(victim),
                action_kind,
                action_id,
                ..
            } if *actor_id == self_id && *victim == self_id && starts_use(*action_kind, *action_id)
        )
    });
    if used_on_self {
        target.id = Some(self_id);
    }
}

/// Whether a 0x028 category is where an item, spell or ability use begins. An
/// interrupt reuses the start category with its own FourCC.
fn starts_use(action_kind: u8, action_id: u32) -> bool {
    use ffxi_proto::melee::*;
    match action_kind {
        ffxi_vocab::magic::CATEGORY_MAGIC_START | CATEGORY_ITEM_START | CATEGORY_ABILITY_START => {
            !ffxi_vocab::magic::magic_start_routine(action_id)
                .is_some_and(|routine| routine.interrupt)
        }
        CATEGORY_ABILITY_FINISH | CATEGORY_DANCE_FINISH | CATEGORY_RUN_FINISH => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::CharFlags;

    const SELF: u32 = 0x0100_0001;
    const MOB_A: u32 = 0x0100_0010;
    const MOB_B: u32 = 0x0100_0011;
    const PET: u32 = 0x0100_0012;
    const STRANGER: u32 = 0x0100_0020;
    const PARTY_MATE: u32 = 0x0100_0021;

    fn here() -> Vec3 {
        Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    fn mob(id: u32, kind: EntityKind, x: f32, z: f32, bt_target: u32, claim_id: u32) -> Entity {
        Entity {
            id,
            act_index: 7,
            kind,
            name: Some(format!("Mob {id}")),
            pos: Vec3 { x, y: 0.0, z },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: bt_target,
            face_target: 0,
            position_update: None,
            claim_id,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: CharFlags::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn party_member(id: u32) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    /// .is_none() rather than assert_eq!(.., None): rkyv's cross-type
    /// PartialEq impls (via ffxi-nav-recast) break bare-None inference in
    /// assert_eq!.
    #[test]
    fn nothing_hits_self_means_no_candidate() {
        let ents = vec![mob(MOB_A, EntityKind::Mob, 5.0, 0.0, 0, 0)];
        assert!(pick_auto_target(&ents, Some(SELF), here(), &[], 0).is_none());
    }

    #[test]
    fn a_mob_hitting_self_is_a_candidate() {
        let ents = vec![mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, 0)];
        let pick = pick_auto_target(&ents, Some(SELF), here(), &[], 0).unwrap();
        assert_eq!(pick.id, MOB_A);
    }

    #[test]
    fn a_pet_hitting_self_is_a_candidate() {
        let ents = vec![mob(PET, EntityKind::Pet, 5.0, 0.0, SELF, 0)];
        let pick = pick_auto_target(&ents, Some(SELF), here(), &[], 0).unwrap();
        assert_eq!(pick.id, PET);
    }

    #[test]
    fn a_pc_hitting_self_is_not_a_candidate() {
        let ents = vec![mob(MOB_A, EntityKind::Pc, 5.0, 0.0, SELF, 0)];
        assert!(pick_auto_target(&ents, Some(SELF), here(), &[], 0).is_none());
    }

    #[test]
    fn out_of_engage_range_is_not_a_candidate() {
        let ents = vec![mob(MOB_A, EntityKind::Mob, 30.0, 0.0, SELF, 0)];
        assert!(pick_auto_target(&ents, Some(SELF), here(), &[], 0).is_none());
    }

    #[test]
    fn claimed_by_a_stranger_is_not_a_candidate() {
        let ents = vec![mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, STRANGER)];
        assert!(pick_auto_target(&ents, Some(SELF), here(), &[], 0).is_none());
    }

    #[test]
    fn a_party_claimed_mob_beats_an_unclaimed_one() {
        let ents = vec![
            mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, 0),
            mob(MOB_B, EntityKind::Mob, 6.0, 0.0, SELF, PARTY_MATE),
        ];
        let party = vec![party_member(PARTY_MATE)];
        for seed in 0..8 {
            let pick = pick_auto_target(&ents, Some(SELF), here(), &party, seed).unwrap();
            assert_eq!(pick.id, MOB_B, "seed {seed}");
        }
    }

    #[test]
    fn a_self_claimed_mob_beats_an_unclaimed_one() {
        let ents = vec![
            mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, 0),
            mob(MOB_B, EntityKind::Mob, 6.0, 0.0, SELF, SELF),
        ];
        for seed in 0..8 {
            let pick = pick_auto_target(&ents, Some(SELF), here(), &[], seed).unwrap();
            assert_eq!(pick.id, MOB_B, "seed {seed}");
        }
    }

    #[test]
    fn ties_break_on_the_seed() {
        let ents = vec![
            mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, 0),
            mob(MOB_B, EntityKind::Mob, 6.0, 0.0, SELF, 0),
        ];
        let a = pick_auto_target(&ents, Some(SELF), here(), &[], 0).unwrap();
        let b = pick_auto_target(&ents, Some(SELF), here(), &[], 1).unwrap();
        assert_ne!(a.id, b.id);
        for seed in 0..64 {
            let pick = pick_auto_target(&ents, Some(SELF), here(), &[], seed).unwrap();
            assert!(matches!(pick.id, MOB_A | MOB_B));
        }
    }

    #[test]
    fn a_dead_mob_is_not_a_candidate() {
        let mut ents = vec![mob(MOB_A, EntityKind::Mob, 5.0, 0.0, SELF, 0)];
        ents[0].hp_pct = Some(0);
        assert!(pick_auto_target(&ents, Some(SELF), here(), &[], 0).is_none());
    }

    fn retarget_app() -> (
        bevy::prelude::App,
        tokio::sync::mpsc::Receiver<AgentCommand>,
    ) {
        let mut app = bevy::prelude::App::new();
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        app.init_resource::<AutoAttack>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .insert_resource(CommandTx(tx))
            .add_systems(bevy::prelude::Update, auto_attack_retarget_system);
        (app, rx)
    }

    /// MOB_B hits self, MOB_A is the current target: the shape the system
    /// sees on the frame auto_clear drops the corpse.
    fn death_frame_scene(app: &mut bevy::prelude::App, server_status: u8) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.self_server_status = server_status;
        state.snapshot.self_char_id = Some(SELF);
        state.snapshot.entities = vec![
            mob(MOB_A, EntityKind::Mob, 5.0, 0.0, 0, 0),
            mob(MOB_B, EntityKind::Mob, 6.0, 0.0, SELF, 0),
        ];
    }

    /// The first frame carries no previous target, so nothing fires; then
    /// auto_clear drops the dead target and the retarget queues behind.
    #[test]
    fn the_death_frame_sends_the_change_target() {
        let (mut app, mut rx) = retarget_app();
        death_frame_scene(&mut app, ffxi_proto::decode::animation::ATTACK);
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);

        app.update();
        assert!(rx.try_recv().is_err());

        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                target_id: MOB_B,
                target_index: 7,
                kind: ActionKind::ChangeTarget,
            }
        );
    }

    /// The dispatch and the auto-retarget share the death frame: only the new pick is sent.
    #[test]
    fn a_target_death_sends_one_change_target() {
        let (mut app, mut rx) = retarget_app();
        app.init_resource::<kuluu_render::LockOn>()
            .init_resource::<crate::view_native::input::SubmittedSwitch>()
            .add_systems(
                bevy::prelude::Update,
                (
                    kuluu_render::scene::auto_clear_target_system,
                    crate::view_native::input::dispatch_target_change_system,
                )
                    .chain()
                    .before(auto_attack_retarget_system),
            );
        death_frame_scene(&mut app, ffxi_proto::decode::animation::ATTACK);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB_A,
            attack_issued: false,
        });
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);
        app.update();
        while rx.try_recv().is_ok() {}

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .hp_pct = Some(0);
        app.update();
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: MOB_B,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
        assert!(rx.try_recv().is_err());
    }

    /// The 0x058 assist committed a new main target instead of clearing the
    /// slot (vendor/server/src/map/packets/s2c/0x058_assist.cpp): the
    /// retarget stays suppressed.
    #[test]
    fn a_server_retarget_fill_suppresses_the_fire() {
        let (mut app, mut rx) = retarget_app();
        death_frame_scene(&mut app, ffxi_proto::decode::animation::ATTACK);
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);
        app.update();
        app.world_mut().resource_mut::<Target>().id = Some(MOB_B);
        app.update();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_disengaged_player_never_rearms() {
        let (mut app, mut rx) = retarget_app();
        death_frame_scene(&mut app, 0);
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);
        app.update();
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_switch_in_flight_owns_the_slot() {
        let (mut app, mut rx) = retarget_app();
        death_frame_scene(&mut app, ffxi_proto::decode::animation::ATTACK);
        let mut st = kuluu_render::input_mode::SubTargetState::open(
            kuluu_render::input_mode::SubTargetAction::PickSub,
            0,
            InputMode::World,
        );
        st.pending_switch = Some(MOB_B);
        app.world_mut().insert_resource(InputMode::SubTarget(st));
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);
        app.update();
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn off_disarms_the_fire() {
        let (mut app, mut rx) = retarget_app();
        death_frame_scene(&mut app, ffxi_proto::decode::animation::ATTACK);
        app.world_mut().resource_mut::<AutoAttack>().enabled = false;
        app.world_mut().resource_mut::<Target>().id = Some(MOB_A);
        app.update();
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(rx.try_recv().is_err());
    }

    fn attacker_app() -> bevy::prelude::App {
        let mut app = bevy::prelude::App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<AutoAttack>()
            .add_systems(bevy::prelude::Update, auto_target_attacker_system);
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.self_char_id = Some(SELF);
        state.snapshot.entities = vec![
            mob(MOB_A, EntityKind::Mob, 5.0, 0.0, 0, 0),
            mob(MOB_B, EntityKind::Mob, 6.0, 0.0, 0, 0),
        ];
        app
    }

    fn attack(app: &mut bevy::prelude::App, actor: u32, target: Option<u32>) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::ActionStarted {
                actor_id: actor,
                action_id: 0,
                action_kind: 1,
                target_id: target,
                result: None,
                animation: None,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
    }

    #[test]
    fn an_attack_on_self_sets_the_actor_target() {
        let mut app = attacker_app();
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_A));
    }

    #[test]
    fn an_existing_target_is_kept() {
        let mut app = attacker_app();
        app.world_mut().resource_mut::<Target>().id = Some(MOB_B);
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_B));
    }

    #[test]
    fn a_self_target_is_kept() {
        let mut app = attacker_app();
        app.world_mut().resource_mut::<Target>().id = Some(SELF);
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(SELF));
    }

    #[test]
    fn a_non_monster_actor_is_ignored() {
        let mut app = attacker_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .kind = EntityKind::Pc;
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert!(app.world().resource::<Target>().id.is_none());
    }

    #[test]
    fn config_auto_target_off_is_ignored() {
        let mut app = attacker_app();
        app.world_mut().resource_mut::<AutoAttack>().enabled = false;
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_A));
    }

    #[test]
    fn an_attack_on_another_actor_is_ignored() {
        let mut app = attacker_app();
        attack(&mut app, MOB_A, Some(MOB_B));
        app.update();
        assert!(app.world().resource::<Target>().id.is_none());
    }

    #[test]
    fn a_dead_monster_is_ignored() {
        let mut app = attacker_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .hp_pct = Some(0);
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert!(app.world().resource::<Target>().id.is_none());
    }

    #[test]
    fn an_old_event_does_not_fire_after_the_target_clears() {
        let mut app = attacker_app();
        attack(&mut app, MOB_A, Some(SELF));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_A));
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(app.world().resource::<Target>().id.is_none());
    }

    fn use_app() -> bevy::prelude::App {
        let mut app = attacker_app();
        app.add_systems(bevy::prelude::Update, self_use_target_system);
        app
    }

    fn use_action(app: &mut bevy::prelude::App, actor: u32, victim: u32, kind: u8, id: u32) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::ActionStarted {
                actor_id: actor,
                action_id: id,
                action_kind: kind,
                target_id: Some(victim),
                result: None,
                animation: None,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
        app.update();
    }

    #[test]
    fn an_accepted_self_use_sets_the_own_character() {
        use ffxi_proto::melee::*;
        for (kind, id) in [
            (ffxi_vocab::magic::CATEGORY_MAGIC_START, four_cc(b"cawh")),
            (CATEGORY_ITEM_START, four_cc(b"cait")),
            (CATEGORY_ABILITY_FINISH, 0),
        ] {
            let mut app = use_app();
            use_action(&mut app, SELF, SELF, kind, id);
            assert_eq!(
                app.world().resource::<Target>().id,
                Some(SELF),
                "category {kind}"
            );
        }
    }

    #[test]
    fn other_actions_and_an_earlier_target_leave_the_slot_alone() {
        use ffxi_proto::melee::*;
        let magic = ffxi_vocab::magic::CATEGORY_MAGIC_START;
        let mut app = use_app();
        use_action(&mut app, SELF, SELF, magic, four_cc(b"spwh"));
        use_action(&mut app, SELF, SELF, CATEGORY_MAGIC_FINISH, 0);
        use_action(&mut app, SELF, MOB_A, CATEGORY_ABILITY_FINISH, 0);
        use_action(&mut app, MOB_A, MOB_A, CATEGORY_ABILITY_FINISH, 0);
        assert!(app.world().resource::<Target>().id.is_none());

        app.world_mut().resource_mut::<Target>().id = Some(MOB_B);
        use_action(&mut app, SELF, SELF, CATEGORY_ABILITY_FINISH, 0);
        assert_eq!(app.world().resource::<Target>().id, Some(MOB_B));
    }

    fn four_cc(tag: &[u8; 4]) -> u32 {
        u32::from_le_bytes(*tag)
    }
}

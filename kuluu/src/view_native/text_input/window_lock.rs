//! The one owner that closes the player's general windows when the reference does.
//!
//! The reference closes every open menu, list and target prompt at a zone
//! request and at the start of a server lock (freeze, charm, fishing), and
//! closes a spell or ability target prompt when its target is lost. The prompt returns to the list that opened
//! it. Nothing reopens at the end of a lock but the engaged Commands list, which
//! `engaged_action_menu.rs` opens while the fight goes on. An event start keeps its own
//! close in `dialog.rs` because the event may open a map itself.

use super::commands_row_memory::CommandsRowMemory;
use super::provider_menu::NativeProviderMenuSet;
use super::*;
use kuluu_render::input_mode::{SubTargetAction, SubTargetState};

pub struct WindowLockPlugin;

impl Plugin for WindowLockPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                close_windows_at_lock_system,
                close_prompt_on_target_loss_system,
            )
                .chain()
                .before(NativeProviderMenuSet::Dispatch)
                .before(super::text_input_system)
                .run_if(in_state(crate::view_native::AppPhase::InGame)),
        );
    }
}

/// Windows the player opened: a menu stack or a target prompt over one.
fn general_window_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(_) | InputMode::SubTarget(_))
}

/// What the lock check saw on the previous frame.
#[derive(Default)]
struct LockWatch {
    zone: Option<(Option<u32>, u64)>,
    locked: bool,
}

/// A zone change or the start of a server lock closes every general window. A
/// lock stores the Commands root row as a player close does; a zone does not.
fn close_windows_at_lock_system(
    scene: Res<SceneState>,
    map_state: Res<kuluu_render::hud::map_screen::MapScreenState>,
    mut watch: Local<LockWatch>,
    mut mode: ResMut<InputMode>,
    memory: Option<ResMut<CommandsRowMemory>>,
) {
    let snapshot = &scene.snapshot;
    let zone = (snapshot.self_char_id, snapshot.zone_generation);
    let zoned = watch.zone.is_some_and(|previous| previous != zone);
    watch.zone = Some(zone);
    let locked = snapshot.self_server_locked()
        || ffxi_proto::decode::animation::fishing_phase(snapshot.self_server_status).is_some();
    let lock_started = locked && !watch.locked;
    watch.locked = locked;
    if (zoned || lock_started) && general_window_open(&mode) && !map_state.event_view {
        if let Some(mut memory) = memory.filter(|_| !zoned) {
            memory.store_forced_close(&mode);
        }
        *mode = InputMode::World;
    }
}

/// Whether a prompt for a spell, ability or weapon skill has lost its target.
fn prompt_target_lost(state: &SubTargetState, scene: &SceneState) -> bool {
    if !matches!(
        state.action,
        SubTargetAction::Spell(_)
            | SubTargetAction::Ability(_)
            | SubTargetAction::WeaponSkill(_)
            | SubTargetAction::MonsterSkill(_)
    ) {
        return false;
    }
    let Some(candidate) = state.candidate else {
        return false;
    };
    let flags = ffxi_vocab::valid_target::TargetFlags(state.flags);
    !gather_sub_target_entities(scene).iter().any(|entity| {
        entity.id == candidate && kuluu_render::sub_target::entity_valid(flags, entity)
    })
}

/// A prompt whose candidate is gone, dead or out of range closes to its list.
fn close_prompt_on_target_loss_system(scene: Res<SceneState>, mut mode: ResMut<InputMode>) {
    let InputMode::SubTarget(state) = &*mode else {
        return;
    };
    if state.provider_origin.is_some() && prompt_target_lost(state, &scene) {
        let back = (*state.return_to).clone();
        *mode = back;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::{MenuKind, MenuStack};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<kuluu_render::hud::map_screen::MapScreenState>()
            .add_systems(
                Update,
                (
                    close_windows_at_lock_system,
                    close_prompt_on_target_loss_system,
                )
                    .chain(),
            );
        app
    }

    fn open_menu(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(MenuStack::default());
        app.update();
    }

    fn is_menu(app: &App) -> bool {
        matches!(*app.world().resource::<InputMode>(), InputMode::Menu(_))
    }

    #[test]
    fn a_zone_change_closes_an_open_menu() {
        let mut app = app();
        app.update();
        open_menu(&mut app);
        assert!(is_menu(&app));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    fn party_submenu(app: &mut App) {
        let mut stack = MenuStack::root();
        stack.levels[0].cursor = 6;
        stack.push(MenuKind::Items);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
    }

    #[test]
    fn every_server_lock_closes_the_menu_and_stores_the_root_row() {
        let locks: [fn(&mut kuluu_snapshot::SceneSnapshot); 4] = [
            |s| s.self_frozen = true,
            |s| s.self_charmed = true,
            |s| s.self_server_status = 6,
            |s| s.self_server_status = 38,
        ];
        for lock in locks {
            let mut app = app();
            app.init_resource::<CommandsRowMemory>();
            app.update();
            party_submenu(&mut app);
            lock(&mut app.world_mut().resource_mut::<SceneState>().snapshot);
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert_eq!(app.world().resource::<CommandsRowMemory>().row, 6);
        }
    }

    #[test]
    fn a_zone_change_stores_no_root_row() {
        let mut app = app();
        app.init_resource::<CommandsRowMemory>();
        app.update();
        party_submenu(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert_eq!(app.world().resource::<CommandsRowMemory>().row, 0);
    }

    #[test]
    fn fishing_status_closes_an_open_menu_once() {
        let mut app = app();
        app.update();
        open_menu(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = ffxi_proto::decode::animation::FISHING_START;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        open_menu(&mut app);
        assert!(is_menu(&app), "a menu opened during the lock stays");
    }

    fn prompt(hp_pct: Option<u8>, status: u8, x: f32, despawn: bool) -> bool {
        use kuluu_snapshot::EntityKind;
        let mut scene = SceneState::default();
        let mut mob = super::super::text_tokens::tests::named_entity(9, "Funguar");
        mob.kind = EntityKind::Mob;
        mob.hp_pct = hp_pct;
        mob.status = status;
        mob.pos.x = x;
        if !despawn {
            scene.snapshot.entities.push(mob);
        }
        let mut state = SubTargetState::open(
            SubTargetAction::Spell(1),
            ffxi_vocab::valid_target::TargetFlags::ENEMY,
            InputMode::Menu(MenuStack::default()),
        );
        state.candidate = Some(9);
        prompt_target_lost(&state, &scene)
    }

    #[test]
    fn a_prompt_on_a_live_target_stays_open() {
        assert!(!prompt(Some(100), 0, 5.0, false));
    }

    #[test]
    fn a_prompt_closes_when_the_target_dies_leaves_or_despawns() {
        assert!(prompt(Some(0), 0, 5.0, false));
        assert!(prompt(Some(100), 0, 80.0, false));
        assert!(prompt(Some(100), 0, 5.0, true));
        assert!(
            prompt(Some(100), 3, 5.0, false),
            "killed mob keeps its hp percent"
        );
    }
}

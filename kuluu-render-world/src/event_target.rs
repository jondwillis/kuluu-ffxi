//! Target release around interactions: an event start or end, a shop or delivery window, and the
//! remembered talk NPC.

use bevy::prelude::*;

use kuluu_render_actors::scene::{auto_clear_target_system, sync_entities_system};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::{LastTalkTarget, Target};

/// Interaction target release: an event or a shop window drops the target,
/// and a talk's NPC is remembered for the next confirm. Runs after the
/// server retarget and the stale-target clear, before entities sync.
pub struct EventTargetPlugin;

impl Plugin for EventTargetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LastTalkTarget>().add_systems(
            Update,
            (clear_event_target_system, clear_modal_target_system)
                .chain()
                .after(auto_clear_target_system)
                .before(sync_entities_system),
        );
    }
}

/// Whether the reference holds no target in this input mode.
///
/// It draws no Target panel and no target cursor from the Buy/Sell menu on,
/// or in the Deliveries window, and reports no target after they close.
fn mode_holds_no_target(mode: Option<&kuluu_render_ui::input_mode::InputMode>) -> bool {
    matches!(
        mode,
        Some(
            kuluu_render_ui::input_mode::InputMode::Shop
                | kuluu_render_ui::input_mode::InputMode::DeliveryBox
        )
    )
}

/// Holds no target while a window of [`mode_holds_no_target`] has the input.
pub fn clear_modal_target_system(
    mode: Option<Res<kuluu_render_ui::input_mode::InputMode>>,
    mut target: ResMut<Target>,
    mut lock_on: ResMut<kuluu_render_core::lock_on::LockOn>,
) {
    if !mode_holds_no_target(mode.as_deref()) {
        return;
    }
    if target.id.is_some() {
        target.id = None;
    }
    if lock_on.target_id.is_some() {
        lock_on.target_id = None;
    }
}

/// First Treasure Casket event id. The server casket script numbers its events
/// from 1000 in steps of three per casket: the unlocked item chest, the
/// temporary-item chest and the locked chest. The last casket event is 1050.
pub const TREASURE_CASKET_EVENT_FIRST: u32 = 1000;
/// Last Treasure Casket event id.
pub const TREASURE_CASKET_EVENT_LAST: u32 = 1050;

/// Whether `event_id` is a locked Treasure Casket event, which keeps the
/// target. The event id carries the acting entity in its high bits and the
/// script event id in its low 16 bits. After a wrong combination the reference
/// keeps the target and Enter reopens the casket
/// (docs/casket-number-input-paired-observations-20261206.json). An unlocked
/// casket event drops the target: the blue temporary-item event ends with no
/// target after either choice
/// (docs/blue-casket-item-choice-paired-observations-implement-2660-w23-20261219.json).
fn is_locked_treasure_casket_event(event_id: u32) -> bool {
    let script_event_id = event_id & 0xFFFF;
    (TREASURE_CASKET_EVENT_FIRST..=TREASURE_CASKET_EVENT_LAST).contains(&script_event_id)
        && (script_event_id - TREASURE_CASKET_EVENT_FIRST) % 3 == 2
}

/// Drops the target when an event starts, and again when the event of the
/// targeted NPC ends.
///
/// The pinned reference draws no Target box, target cursor or floor ring while
/// an event runs, and holds no target after it. It dropped the Moogle target
/// within 0.6 s of the Enter that started the Mog House first-talk event
/// (docs/event-mog-house-first-talk-observations.json). It also draws no Target
/// box in Home Point menus and reports no target after that event ends
/// (docs/event-homepoint-live-observations.json).
///
/// The release at the end covers a target taken during the event: only the NPC
/// that spoke in the event is released then.
pub fn clear_event_target_system(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    state: Res<SceneState>,
    mut cursor: Local<u64>,
    mut speaker: Local<Option<u32>>,
    mut keep_target: Local<bool>,
    mut last_talk: ResMut<LastTalkTarget>,
    mut target: ResMut<Target>,
    mut lock_on: ResMut<kuluu_render_core::lock_on::LockOn>,
) {
    if let Some(dialog) = state.snapshot.dialog.as_ref() {
        *speaker = Some(dialog.npc_id);
    }
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match events.recent[(g - first_global) as usize] {
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id }
                if is_locked_treasure_casket_event(event_id) =>
            {
                *keep_target = true;
                last_talk.0 = None;
            }
            kuluu_snapshot::ViewerEvent::CutsceneStarted { .. } => {
                *keep_target = false;
                target.id = None;
                lock_on.target_id = None;
            }
            kuluu_snapshot::ViewerEvent::CutsceneEnded if *keep_target => {
                *keep_target = false;
                speaker.take();
            }
            kuluu_snapshot::ViewerEvent::CutsceneEnded
                if speaker.take().is_some_and(|npc| target.id == Some(npc)) =>
            {
                target.id = None;
            }
            _ => {}
        }
    }
    *cursor = total;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_event(app: &mut App, ev: kuluu_snapshot::ViewerEvent) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ev);
    }

    #[test]
    fn shop_and_delivery_windows_hold_no_target_and_other_modes_keep_theirs() {
        let mut app = App::new();
        app.insert_resource(Target { id: Some(7) })
            .insert_resource(kuluu_render_core::lock_on::LockOn { target_id: Some(7) })
            .insert_resource(kuluu_render_ui::input_mode::InputMode::World)
            .add_systems(Update, clear_modal_target_system);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(7));

        for mode in [
            kuluu_render_ui::input_mode::InputMode::Shop,
            kuluu_render_ui::input_mode::InputMode::DeliveryBox,
        ] {
            app.insert_resource(Target { id: Some(7) })
                .insert_resource(kuluu_render_core::lock_on::LockOn { target_id: Some(7) })
                .insert_resource(mode);
            app.update();
            assert_eq!(app.world().resource::<Target>().id, None);
            assert_eq!(
                app.world()
                    .resource::<kuluu_render_core::lock_on::LockOn>()
                    .target_id,
                None
            );
        }
    }

    fn event_target_app() -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render_core::lock_on::LockOn>()
            .init_resource::<kuluu_render_ui::input_mode::InputMode>()
            .add_plugins(EventTargetPlugin);
        assert!(app.world().contains_resource::<LastTalkTarget>());
        app
    }

    fn show_dialog_from(app: &mut App, npc_id: u32) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                npc_id,
                ..Default::default()
            });
    }

    /// The Moogle target goes when the Mog House first-talk event starts.
    #[test]
    fn an_event_start_drops_the_target_and_the_lock() {
        const MOOGLE: u32 = 17_719_437;
        let mut app = event_target_app();
        app.world_mut().resource_mut::<Target>().id = Some(MOOGLE);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(MOOGLE);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(MOOGLE));

        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 30023 },
        );
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None);
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            None
        );
    }

    /// The casket target stays through its event, so Enter reopens it.
    #[test]
    fn a_treasure_casket_event_keeps_the_target_and_the_lock() {
        const CASKET: u32 = 17_191_481;
        let mut app = event_target_app();
        app.world_mut().resource_mut::<Target>().id = Some(CASKET);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(CASKET);
        app.world_mut()
            .resource_mut::<LastTalkTarget>()
            .remember_for_talk(CASKET);

        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted {
                event_id: (CASKET << 16) | 1002,
            },
        );
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(CASKET));
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            Some(CASKET)
        );
        assert_eq!(
            *app.world().resource::<LastTalkTarget>(),
            LastTalkTarget(None)
        );

        show_dialog_from(&mut app, CASKET);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        push_event(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(CASKET));
    }

    /// An unlocked casket event drops the target, as the reference does after
    /// the blue temporary-item choice.
    #[test]
    fn an_unlocked_treasure_casket_event_drops_the_target() {
        const CASKET: u32 = 17_191_481;
        let mut app = event_target_app();
        app.world_mut().resource_mut::<Target>().id = Some(CASKET);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(CASKET);

        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted {
                event_id: (CASKET << 16) | 1001,
            },
        );
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None);
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            None
        );
    }

    #[test]
    fn the_event_npc_target_is_released_when_its_event_ends() {
        const NPC: u32 = 17_739_860;
        let mut app = event_target_app();
        // A target taken during the event, after its start dropped the old one.
        app.world_mut().resource_mut::<Target>().id = Some(NPC);
        show_dialog_from(&mut app, NPC);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(NPC));

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        push_event(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn a_target_on_another_actor_survives_the_event_end() {
        const NPC: u32 = 17_739_860;
        const OTHER: u32 = 17_739_893;
        let mut app = event_target_app();
        app.world_mut().resource_mut::<Target>().id = Some(OTHER);
        show_dialog_from(&mut app, NPC);
        app.update();
        push_event(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(OTHER));
    }
}

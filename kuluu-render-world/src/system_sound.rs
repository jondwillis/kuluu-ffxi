//! Menu and system sounds, and the [`AudioPlugins`] group that composes every sound feature.
//! The menu cues read [`kuluu_render_ui::input_mode::InputMode`], so they sit above the audio player.

mod party_call;
pub mod party_invite;
mod tell_chime;

pub use party_call::{CallTagPlugin, CallTagReceived, CallTagSet, ChatCallAudioPlugin};
pub use tell_chime::TellChimePlugin;

use bevy::prelude::*;

use bevy::ecs::message::{MessageCursor, Messages};
use kuluu_render_core::audio_state::{
    CursorRowState, MenuConfirmRecent, MenuCue, MenuCueClaimed, SfxEvent, SystemSfxTable,
};
use kuluu_render_effects::audio::{
    fire_combat_sfx_events, fire_system_sfx_events, footstep, weapon_draw, AudioPlugin, AudioSet,
    CombatSoundPlugin, MusicPlugin, SystemSfxCursor, ZoneAmbiencePlugin,
};

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum InputModeKind {
    #[default]
    World,
    Chat,
    Menu,
    /// A window that reports its own cues ([`MenuCue`]). It opens and closes without a sound.
    Overlay,
    /// The sub-target cursor, which has its own cues.
    SubTarget,
    Dialog,
    PassiveCursor,
}

impl InputModeKind {
    fn of(mode: &kuluu_render_ui::input_mode::InputMode) -> Self {
        match mode {
            kuluu_render_ui::input_mode::InputMode::World => Self::World,
            kuluu_render_ui::input_mode::InputMode::Chat(_) => Self::Chat,
            kuluu_render_ui::input_mode::InputMode::Menu(_) => Self::Menu,
            kuluu_render_ui::input_mode::InputMode::SubTarget(_) => Self::SubTarget,
            kuluu_render_ui::input_mode::InputMode::Dialog(_) => Self::Dialog,
            kuluu_render_ui::input_mode::InputMode::GmTell(_) => Self::Dialog,
            kuluu_render_ui::input_mode::InputMode::DeliveryBox => Self::Dialog,
            kuluu_render_ui::input_mode::InputMode::Trade
            | kuluu_render_ui::input_mode::InputMode::Check
            | kuluu_render_ui::input_mode::InputMode::Bazaar
            | kuluu_render_ui::input_mode::InputMode::Auction
            | kuluu_render_ui::input_mode::InputMode::Shop => Self::Overlay,
            kuluu_render_ui::input_mode::InputMode::PassiveCursor(_) => Self::PassiveCursor,
        }
    }
}

/// The menu cursor a move sound tracks: the list level that owns the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuCursorSpot {
    depth: usize,
    kind: kuluu_render_ui::input_mode::MenuKind,
    cursor: usize,
}

impl MenuCursorSpot {
    fn of(mode: &kuluu_render_ui::input_mode::InputMode) -> Option<Self> {
        let kuluu_render_ui::input_mode::InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.active_level()?;
        Some(Self {
            depth: stack.levels.len(),
            kind: level.kind,
            cursor: level.cursor,
        })
    }
}

/// The cues of a menu that opens and of a level that closes, which depend on what
/// opened the menu and on the key that closed the level.
#[derive(Debug, Clone, Copy, Default)]
struct EdgeCues {
    open: Option<u32>,
    leave: Option<u32>,
}

impl EdgeCues {
    fn of(
        table: &SystemSfxTable,
        mode: &kuluu_render_ui::input_mode::InputMode,
        confirmed: bool,
    ) -> Self {
        let commands_list = matches!(
            mode,
            kuluu_render_ui::input_mode::InputMode::Menu(stack) if stack.commands.is_some()
        );
        Self {
            open: if commands_list {
                table.ui_commands_open
            } else {
                table.ui_menu_open
            },
            leave: if confirmed {
                table.ui_menu_confirm
            } else {
                table.ui_menu_cancel
            },
        }
    }
}

/// The menu sound a mode change requests, from the one place that sees every menu built on
/// the shared stack. `prev_cursor` is the cursor spot the last frame ended on.
///
/// A step down or up the list requests the move sound only when the highlighted row
/// changed, so a press at the end of a list that does not wrap stays silent. Opening,
/// pushing a level and popping one each request one sound, and a frame that does one of
/// those requests no move sound on top of it.
fn menu_sound(
    table: &SystemSfxTable,
    edges: EdgeCues,
    prev: (InputModeKind, usize, Option<MenuCursorSpot>),
    new: (InputModeKind, usize, Option<MenuCursorSpot>),
) -> Option<u32> {
    let (prev_kind, prev_depth, prev_spot) = prev;
    let (new_kind, new_depth, new_spot) = new;
    if new_kind != prev_kind {
        return match (prev_kind, new_kind) {
            (InputModeKind::Overlay, _) | (_, InputModeKind::Overlay) => None,
            (_, InputModeKind::Menu) => edges.open,
            (InputModeKind::Menu, _) => edges.leave,
            _ => None,
        };
    }
    if new_kind != InputModeKind::Menu {
        return None;
    }
    if new_depth > prev_depth {
        return table.ui_menu_confirm;
    }
    if new_depth < prev_depth {
        return edges.leave;
    }
    match (prev_spot, new_spot) {
        (Some(before), Some(after))
            if before.kind == after.kind && before.cursor != after.cursor =>
        {
            table.ui_menu_move
        }
        _ => None,
    }
}

/// The sounds of a mode change into or out of the sub-target cursor, or `None`
/// for any other change.
///
/// A cursor opened from the world or a typed line requests the target set and
/// cycle cues. A cursor that leaves is silent: its confirm cue comes from the
/// confirm itself, and a cancel has none. A cursor opened from a menu has no cue
/// of its own: the menu row it was confirmed on sounds ([`row_cue`]).
fn sub_target_sounds(
    table: &SystemSfxTable,
    prev: InputModeKind,
    new: InputModeKind,
) -> Option<Vec<u32>> {
    if prev == new || (prev != InputModeKind::SubTarget && new != InputModeKind::SubTarget) {
        return None;
    }
    let typed_open = new == InputModeKind::SubTarget
        && matches!(
            prev,
            InputModeKind::World | InputModeKind::Chat | InputModeKind::PassiveCursor
        );
    Some(if typed_open {
        [table.target_set, table.target_cycle]
            .into_iter()
            .flatten()
            .collect()
    } else {
        Vec::new()
    })
}

/// The cue of a confirm that neither changed the menu level nor sounded by itself.
///
/// The reference plays it for each window from one place. Its main menu has that
/// cue off, so a dim row there is silent (docs/charts/audio-system-sound-triggers.md).
fn row_cue(
    table: &SystemSfxTable,
    row: CursorRowState,
    menu: Option<kuluu_render_ui::input_mode::MenuKind>,
) -> Option<u32> {
    match row {
        CursorRowState::Open => table.ui_menu_confirm,
        CursorRowState::Dim if menu == Some(kuluu_render_ui::input_mode::MenuKind::Root) => None,
        CursorRowState::Dim => table.ui_menu_error,
    }
}

/// Plays the menu cues. A confirm sounds once: a cue its window wrote or a level
/// change answers it, and [`row_cue`] answers it when neither came.
/// A window that reports [`MenuCue`]s sounds each of them, in order.
pub fn observe_ui_mode_transitions(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    (table, window_cues): (Res<SystemSfxTable>, Option<Res<Messages<MenuCue>>>),
    mut messages: ResMut<Messages<SfxEvent>>,
    (mut heard, mut reported): (
        Local<MessageCursor<SfxEvent>>,
        Local<MessageCursor<MenuCue>>,
    ),
    mut prev: Local<(InputModeKind, usize, Option<MenuCursorSpot>)>,
    claim: Option<ResMut<MenuCueClaimed>>,
    mut recent: Option<ResMut<MenuConfirmRecent>>,
) {
    let confirm = recent
        .as_deref_mut()
        .map(MenuConfirmRecent::step)
        .unwrap_or_default();
    let window_answered = heard
        .read(&messages)
        .any(|event| table.answers_a_confirm(event));
    let claimed = claim.is_some_and(|mut claim| std::mem::take(&mut claim.0));
    let new_kind = InputModeKind::of(&mode);
    let new_menu_depth = match &*mode {
        kuluu_render_ui::input_mode::InputMode::Menu(stack) => stack.levels.len(),
        _ => 0,
    };
    let new = (new_kind, new_menu_depth, MenuCursorSpot::of(&mode));
    let cues: Vec<MenuCue> =
        window_cues.map_or_else(Vec::new, |cues| reported.read(&cues).copied().collect());
    let mut sounds: Vec<u32> = if cues.is_empty() {
        sub_target_sounds(&table, prev.0, new_kind).unwrap_or_else(|| {
            let edges = EdgeCues::of(&table, &mode, confirm.confirmed);
            menu_sound(&table, edges, *prev, new)
                .filter(|_| !claimed && !(confirm.confirmed && window_answered))
                .into_iter()
                .collect()
        })
    } else {
        cues.iter().filter_map(|cue| cue.sound(&table)).collect()
    };
    let level_answered = sounds.iter().any(|id| table.ui_menu_move != Some(*id));
    if claimed || window_answered || level_answered {
        if let Some(recent) = recent.as_deref_mut() {
            recent.settle();
        }
    } else if let Some(row) = confirm.unanswered {
        let menu = prev.2.map(|spot| spot.kind);
        sounds.extend(row_cue(&table, row, menu));
    }
    for se_id in sounds {
        messages.write(SfxEvent::new(se_id));
    }
    if new_kind == InputModeKind::Chat && prev.0 != InputModeKind::Chat {
        if let Some(se_id) = table.ui_chat_open {
            messages.write(SfxEvent::new(se_id));
        }
    }
    // The next frame reads only what the windows wrote.
    heard.clear(&messages);
    *prev = new;
}

/// Menu and system sounds, including the UI mode transition cues.
pub struct SystemSoundPlugin;

impl Plugin for SystemSoundPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<MenuCueClaimed>()
            .init_resource::<MenuConfirmRecent>()
            .init_resource::<SystemSfxCursor>()
            .add_message::<MenuCue>()
            .add_systems(
                Update,
                (
                    fire_system_sfx_events,
                    // The combat cues sort before the mode cues. The edge is written here
                    // because the audio layer may not name this system.
                    observe_ui_mode_transitions.after(fire_combat_sfx_events),
                )
                    .chain()
                    .in_set(AudioSet::Produce),
            );
    }
}

/// Music and sound effects, with each optional sound feature as its own plugin.
pub struct AudioPlugins;

impl PluginGroup for AudioPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(AudioPlugin)
            .add(MusicPlugin)
            .add(SystemSoundPlugin)
            .add(party_invite::PartyInvitationSoundPlugin)
            .add(CombatSoundPlugin)
            .add(footstep::FootstepSoundPlugin)
            .add(ZoneAmbiencePlugin)
            .add(weapon_draw::WeaponDrawSoundPlugin)
            .add(ChatCallAudioPlugin)
            .add(TellChimePlugin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_effects::audio::{BgmSlots, SfxCache, ZoneAmbientBed, ZonePlaceCode};

    fn audio_systems(app: &mut App, name: &str) -> usize {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    fn audio_app(group: bevy::app::PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_plugins(group);
        app
    }

    /// Each producer can be omitted alone; the playback consumer stays one.
    #[test]
    fn music_and_sound_producers_can_be_omitted_alone() {
        let mut app = audio_app(AudioPlugins.build().disable::<MusicPlugin>());
        assert_eq!(audio_systems(&mut app, "apply_bgm_system"), 0);
        assert_eq!(audio_systems(&mut app, "play_sfx_system"), 1);
        assert_eq!(audio_systems(&mut app, "fire_combat_sfx_events"), 1);

        let mut app = audio_app(AudioPlugins.build().disable::<CombatSoundPlugin>());
        assert_eq!(audio_systems(&mut app, "fire_combat_sfx_events"), 0);
        assert_eq!(audio_systems(&mut app, "apply_bgm_system"), 1);
        assert_eq!(audio_systems(&mut app, "fire_system_sfx_events"), 1);

        let mut app = audio_app(AudioPlugins.build().disable::<SystemSoundPlugin>());
        assert_eq!(audio_systems(&mut app, "fire_system_sfx_events"), 0);
        assert_eq!(audio_systems(&mut app, "play_sfx_system"), 1);
    }

    fn update_system_names(app: &mut App) -> Vec<String> {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .map(|(_, system)| system.name().as_string())
                .filter(|name| {
                    !name.ends_with("apply_deferred") && !name.ends_with("ApplyDeferred")
                })
                .collect()
        })
    }

    /// Omitting the call sound removes the call tag reader and its cue, and nothing else. The
    /// plugin only reads the chat lines.
    #[test]
    fn omitting_the_chat_call_plugin_leaves_chat_and_other_audio() {
        let mut full = update_system_names(&mut audio_app(AudioPlugins.build()));
        let without = update_system_names(&mut audio_app(
            AudioPlugins.build().disable::<ChatCallAudioPlugin>(),
        ));
        for name in &without {
            let at = full
                .iter()
                .position(|other| other == name)
                .unwrap_or_else(|| panic!("{name} runs only without the plugin"));
            full.swap_remove(at);
        }
        full.sort();
        let removed: Vec<&str> = full
            .iter()
            .map(|name| name.rsplit("::").next().unwrap_or(name))
            .collect();
        assert_eq!(removed, ["fire_party_call_sfx", "read_call_tags"]);
    }

    fn menu_run(steps: &[&dyn Fn(&mut kuluu_render_ui::input_mode::InputMode)]) -> Vec<u32> {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(kuluu_render_ui::input_mode::InputMode::World)
            .add_systems(Update, observe_ui_mode_transitions);
        let mut heard = Vec::new();
        app.update();
        for step in steps {
            step(
                &mut app
                    .world_mut()
                    .resource_mut::<kuluu_render_ui::input_mode::InputMode>(),
            );
            app.update();
            let world = app.world_mut();
            let mut messages = world.resource_mut::<Messages<SfxEvent>>();
            heard.extend(messages.drain().map(|ev| ev.se_id));
        }
        heard
    }

    fn cursor_to(mode: &mut kuluu_render_ui::input_mode::InputMode, cursor: usize) {
        let kuluu_render_ui::input_mode::InputMode::Menu(stack) = mode else {
            panic!("menu expected")
        };
        stack.active_level_mut().unwrap().cursor = cursor;
    }

    /// A window with its own keys sounds what it reports, also in the frame that closes it.
    /// Opening it and closing it without a key are silent.
    #[test]
    fn a_reported_window_cue_replaces_the_mode_edge_and_the_row_cue() {
        use kuluu_render_ui::input_mode::InputMode;
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .add_message::<MenuCue>()
            .init_resource::<MenuConfirmRecent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(InputMode::World)
            .add_systems(Update, observe_ui_mode_transitions);
        app.update();
        let mut heard = |mode: InputMode, enter: bool, cues: &[MenuCue]| {
            let world = app.world_mut();
            *world.resource_mut::<InputMode>() = mode;
            if enter {
                world
                    .resource_mut::<MenuConfirmRecent>()
                    .press(Some(CursorRowState::Dim));
            }
            world
                .resource_mut::<Messages<MenuCue>>()
                .write_batch(cues.iter().copied());
            let mut ids = Vec::new();
            for _ in 0..3 {
                app.update();
                let mut messages = app.world_mut().resource_mut::<Messages<SfxEvent>>();
                ids.extend(messages.drain().map(|event| event.se_id));
            }
            ids
        };
        for mode in [
            || InputMode::Trade,
            || InputMode::Shop,
            || InputMode::Auction,
            || InputMode::Bazaar,
            || InputMode::Check,
        ] {
            assert_eq!(heard(mode(), false, &[]), Vec::<u32>::new());
            assert_eq!(heard(mode(), false, &[MenuCue::Move]), [1]);
            assert_eq!(heard(mode(), false, &[MenuCue::Switch]), [13]);
            assert_eq!(heard(mode(), true, &[MenuCue::Confirm]), [2]);
            assert_eq!(heard(mode(), true, &[MenuCue::Refuse]), [4]);
            assert_eq!(
                heard(mode(), true, &[MenuCue::Confirm, MenuCue::Refuse]),
                [2, 4]
            );
            assert_eq!(heard(InputMode::World, false, &[MenuCue::Cancel]), [3]);
            assert_eq!(heard(mode(), false, &[]), Vec::<u32>::new());
            assert_eq!(heard(InputMode::World, false, &[]), Vec::<u32>::new());
        }
    }

    #[test]
    fn menu_open_move_confirm_and_cancel_play_the_reference_ids_once() {
        let heard = menu_run(&[
            &|m| {
                *m = kuluu_render_ui::input_mode::InputMode::Menu(
                    kuluu_render_ui::input_mode::MenuStack::root(),
                )
            },
            &|m| cursor_to(m, 1),
            &|m| cursor_to(m, 2),
            &|m| {
                let kuluu_render_ui::input_mode::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.push(kuluu_render_ui::input_mode::MenuKind::Status);
            },
            &|m| {
                let kuluu_render_ui::input_mode::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.pop();
            },
            &|m| *m = kuluu_render_ui::input_mode::InputMode::World,
        ]);
        assert_eq!(heard, vec![14, 1, 1, 2, 3, 3]);
    }

    #[test]
    fn a_claimed_cue_silences_one_menu_change_only() {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<MenuCueClaimed>()
            .insert_resource(kuluu_render_ui::input_mode::InputMode::World)
            .add_systems(Update, observe_ui_mode_transitions);
        app.update();
        let heard = |app: &mut App, claimed: bool, open: bool| -> Vec<u32> {
            app.world_mut().resource_mut::<MenuCueClaimed>().0 = claimed;
            *app.world_mut()
                .resource_mut::<kuluu_render_ui::input_mode::InputMode>() = if open {
                kuluu_render_ui::input_mode::InputMode::Menu(
                    kuluu_render_ui::input_mode::MenuStack::root(),
                )
            } else {
                kuluu_render_ui::input_mode::InputMode::World
            };
            app.update();
            app.world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect()
        };
        assert!(heard(&mut app, true, true).is_empty());
        assert_eq!(heard(&mut app, false, false), vec![3]);
    }

    #[test]
    fn a_level_a_confirm_closes_plays_the_confirm_cue() {
        use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};
        let heard = |confirmed: bool, close: fn(&mut InputMode)| {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Status);
            let mut app = App::new();
            app.add_message::<SfxEvent>()
                .insert_resource(SystemSfxTable::reference_baseline())
                .init_resource::<MenuConfirmRecent>()
                .insert_resource(InputMode::Menu(stack))
                .add_systems(Update, observe_ui_mode_transitions);
            app.update();
            app.world_mut().resource_mut::<Messages<SfxEvent>>().clear();
            if confirmed {
                app.world_mut()
                    .resource_mut::<MenuConfirmRecent>()
                    .press(Some(CursorRowState::Open));
            }
            close(&mut app.world_mut().resource_mut::<InputMode>());
            app.update();
            let ids: Vec<u32> = app
                .world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect();
            ids
        };
        let to_world: fn(&mut InputMode) = |mode| *mode = InputMode::World;
        let to_parent: fn(&mut InputMode) = |mode| {
            let InputMode::Menu(stack) = mode else {
                panic!("menu expected")
            };
            stack.pop();
        };
        for close in [to_world, to_parent] {
            assert_eq!(heard(true, close), [2]);
            assert_eq!(heard(false, close), [3]);
        }
    }

    #[test]
    fn a_confirm_explains_a_close_for_two_frames_only() {
        let mut recent = MenuConfirmRecent::default();
        recent.press(None);
        assert_eq!(
            [(); 3].map(|()| recent.step().confirmed),
            [true, true, false]
        );
    }

    /// The sounds can run between the window's report and the key's press.
    #[test]
    fn a_window_report_silences_the_row_of_its_key() {
        let dim = Some(CursorRowState::Dim);
        for sounds_between in [false, true] {
            let mut recent = MenuConfirmRecent::default();
            recent.answer_from_window();
            if sounds_between {
                recent.step();
            }
            recent.press(dim);
            let rows = [(); 3].map(|()| recent.step().unanswered);
            assert_eq!(rows, [None; 3], "sounds between {sounds_between}");
            recent.press(dim);
            assert_eq!([(); 2].map(|()| recent.step().unanswered), [None, dim]);
        }
    }

    /// Confirms `row` in a menu of `kind`, runs `answer` in the same frame, and returns the
    /// sounds of that frame and the three after it.
    fn confirm_heard(
        kind: kuluu_render_ui::input_mode::MenuKind,
        row: Option<CursorRowState>,
        answer: fn(&mut World),
    ) -> Vec<u32> {
        use kuluu_render_ui::input_mode::{InputMode, MenuStack};
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<MenuConfirmRecent>()
            .insert_resource(InputMode::Menu(MenuStack::direct(kind)))
            .add_systems(Update, observe_ui_mode_transitions);
        app.update();
        app.world_mut().resource_mut::<Messages<SfxEvent>>().clear();
        app.world_mut()
            .resource_mut::<MenuConfirmRecent>()
            .press(row);
        answer(app.world_mut());
        let mut heard = Vec::new();
        for _ in 0..4 {
            app.update();
            heard.extend(
                app.world_mut()
                    .resource_mut::<Messages<SfxEvent>>()
                    .drain()
                    .map(|event| event.se_id),
            );
        }
        heard
    }

    #[test]
    fn a_confirm_that_keeps_the_level_sounds_by_its_row() {
        use kuluu_render_ui::input_mode::MenuKind;
        let nothing: fn(&mut World) = |_| {};
        let (open, dim) = (Some(CursorRowState::Open), Some(CursorRowState::Dim));
        assert_eq!(confirm_heard(MenuKind::Status, open, nothing), [2]);
        assert_eq!(confirm_heard(MenuKind::Status, dim, nothing), [4]);
        assert_eq!(confirm_heard(MenuKind::Root, open, nothing), [2]);
        assert!(confirm_heard(MenuKind::Root, dim, nothing).is_empty());
        assert!(confirm_heard(MenuKind::Status, None, nothing).is_empty());
    }

    #[test]
    fn a_confirm_that_already_sounded_adds_nothing() {
        use kuluu_render_ui::input_mode::{InputMode, MenuKind};
        let open = Some(CursorRowState::Open);
        let push: fn(&mut World) = |world| {
            if let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() {
                stack.push(MenuKind::Status);
            }
        };
        assert_eq!(confirm_heard(MenuKind::Root, open, push), [2]);
        let refuse: fn(&mut World) = |world| {
            world.write_message(SfxEvent::new(4));
        };
        assert_eq!(confirm_heard(MenuKind::Status, open, refuse), [4]);
        let preview_and_close: fn(&mut World) = |world| {
            world.write_message(SfxEvent::new(27));
            *world.resource_mut::<InputMode>() = InputMode::World;
        };
        assert_eq!(
            confirm_heard(MenuKind::Status, open, preview_and_close),
            [27]
        );
        // A clip in the world is not an answer.
        let clip: fn(&mut World) = |world| {
            world.write_message(SfxEvent {
                emitter: Some(Vec3::ZERO),
                ..SfxEvent::new(4)
            });
        };
        assert_eq!(confirm_heard(MenuKind::Status, open, clip), [4, 2]);
    }

    #[test]
    fn the_commands_list_opens_with_its_own_cue() {
        use kuluu_render_ui::{commands_context::CommandsContext, input_mode::MenuStack};
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(1),
            ..Default::default()
        };
        let context = CommandsContext::observe(&snapshot, None, false, false).unwrap();
        let heard = menu_run(&[&|m| {
            *m = kuluu_render_ui::input_mode::InputMode::Menu(MenuStack::commands(context));
        }]);
        assert_eq!(heard, [11]);
    }

    #[test]
    fn menu_stays_silent_when_the_cursor_does_not_move() {
        let heard = menu_run(&[
            &|m| {
                *m = kuluu_render_ui::input_mode::InputMode::Menu(
                    kuluu_render_ui::input_mode::MenuStack::root(),
                )
            },
            &|m| cursor_to(m, 0),
            &|m| cursor_to(m, 0),
        ]);
        assert_eq!(heard, vec![14]);
    }

    #[test]
    fn menu_pushing_a_level_is_one_sound_not_a_move_too() {
        let heard = menu_run(&[
            &|m| {
                *m = kuluu_render_ui::input_mode::InputMode::Menu(
                    kuluu_render_ui::input_mode::MenuStack::root(),
                )
            },
            &|m| {
                cursor_to(m, 3);
                let kuluu_render_ui::input_mode::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.push(kuluu_render_ui::input_mode::MenuKind::Status);
            },
        ]);
        assert_eq!(heard, vec![14, 2]);
    }

    fn sub_target() -> kuluu_render_ui::input_mode::InputMode {
        kuluu_render_ui::input_mode::InputMode::SubTarget(
            kuluu_render_ui::input_mode::SubTargetState::open(
                kuluu_render_ui::input_mode::SubTargetAction::PickSub,
                0,
                kuluu_render_ui::input_mode::InputMode::World,
            ),
        )
    }

    #[test]
    fn typed_sub_target_open_plays_the_set_and_cycle_cues_and_leaving_is_silent() {
        let heard = menu_run(&[&|m| *m = sub_target(), &|m| {
            *m = kuluu_render_ui::input_mode::InputMode::World
        }]);
        assert_eq!(heard, vec![9, 10]);
    }

    #[test]
    fn a_sub_target_cursor_opened_from_a_menu_plays_neither_cancel_nor_open_cues() {
        let heard = menu_run(&[
            &|m| {
                *m = kuluu_render_ui::input_mode::InputMode::Menu(
                    kuluu_render_ui::input_mode::MenuStack::root(),
                )
            },
            &|m| *m = sub_target(),
        ]);
        assert_eq!(heard, vec![14]);
    }

    #[test]
    fn omitting_the_menu_table_leaves_menus_silent() {
        let table = SystemSfxTable::default();
        let spot = None;
        assert_eq!(
            menu_sound(
                &table,
                EdgeCues::default(),
                (InputModeKind::World, 0, spot),
                (InputModeKind::Menu, 1, spot)
            ),
            None
        );
    }

    #[test]
    fn omitting_zone_ambience_keeps_music_and_sound_effects() {
        fn build(omit_ambience: bool) -> App {
            let mut app = App::new();
            app.add_plugins(bevy::MinimalPlugins);
            app.add_plugins(bevy::asset::AssetPlugin::default());
            let group = AudioPlugins.build();
            if omit_ambience {
                app.add_plugins(group.disable::<ZoneAmbiencePlugin>());
            } else {
                app.add_plugins(group);
            }
            app
        }
        let full = build(false);
        assert!(full.world().contains_resource::<ZoneAmbientBed>());
        assert!(full.world().contains_resource::<ZonePlaceCode>());

        let without = build(true);
        assert!(!without.world().contains_resource::<ZoneAmbientBed>());
        assert!(!without.world().contains_resource::<ZonePlaceCode>());
        assert!(without.world().contains_resource::<BgmSlots>());
        assert!(without.world().contains_resource::<SfxCache>());
        assert!(without.is_plugin_added::<AudioPlugin>());
        assert!(without.is_plugin_added::<footstep::FootstepSoundPlugin>());
        assert!(without.is_plugin_added::<weapon_draw::WeaponDrawSoundPlugin>());
    }
}

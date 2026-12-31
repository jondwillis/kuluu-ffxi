//! The sound of the window key: it plays when the key moved the focus to another pane.
//!
//! Each window handles the key itself. This module reads the focus they keep, so no window
//! plays the sound (docs/charts/audio-system-sound-triggers.md).

use bevy::ecs::system::SystemParam;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud::catalogue_menu::CatalogueModels;
use kuluu_render::hud::chat_panel::{ActiveChatTab, ChatKind};
use kuluu_render::hud::emote_list::{EmoteListState, EmoteSort};
use kuluu_render::hud::equip_set::EquipmentSets;
use kuluu_render::hud::item_detail::ItemMenuFocus;
use kuluu_render::hud::item_screen::ItemScreenContainer;
use kuluu_render::hud::macro_editor::MacroOptionsFocus;
use kuluu_render::hud::view_house::ViewHouseScreen;
use kuluu_render::input_mode::PassiveCursorFocus;
use kuluu_render::{Bindings, InputMode};

use super::{is_window_key, KeyEventStreams};

/// Plays the system table's window switch cue. Without the system sound plugin it is silent.
pub struct PaneSwitchSoundPlugin;

impl Plugin for PaneSwitchSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sound_pane_switches);
    }
}

/// What a log window or a pane of a window owns the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PaneFocus {
    log: Option<(PassiveCursorFocus, ChatKind)>,
    item_bag: Option<u8>,
    item_options: bool,
    storage_options: bool,
    macro_button_options: bool,
    macro_line_options: bool,
    emote_options: bool,
    catalogue_sort: bool,
    equip_set_pieces: bool,
    event_list_filter: bool,
}

impl PaneFocus {
    /// The way back from the filter box of an event list is the one switch without a sound.
    fn sounds_after(self, before: Self) -> bool {
        self != before && !(before.event_list_filter && !self.event_list_filter)
    }
}

/// The focus that each window keeps. A window whose plugin is not installed has none.
#[derive(SystemParam)]
struct FocusSources<'w> {
    mode: Res<'w, InputMode>,
    tab: Option<Res<'w, ActiveChatTab>>,
    item_bag: Option<Res<'w, ItemScreenContainer>>,
    item: Option<Res<'w, ItemMenuFocus>>,
    storage: Option<Res<'w, ViewHouseScreen>>,
    macros: Option<Res<'w, MacroOptionsFocus>>,
    emotes: Option<Res<'w, EmoteListState>>,
    catalogue: Option<Res<'w, CatalogueModels>>,
    equip_sets: Option<Res<'w, EquipmentSets>>,
}

impl FocusSources<'_> {
    fn read(&self) -> PaneFocus {
        let tab = self
            .tab
            .as_deref()
            .map_or_else(ChatKind::default, |tab| tab.0);
        PaneFocus {
            log: match &*self.mode {
                InputMode::PassiveCursor(state) => Some((state.focus, tab)),
                InputMode::Menu(stack) => stack.log_focus.as_ref().map(|log| (log.focus, tab)),
                _ => None,
            },
            item_bag: self.item_bag.as_deref().map(|bag| bag.0),
            item_options: self
                .item
                .as_deref()
                .is_some_and(ItemMenuFocus::sort_focused),
            storage_options: self
                .storage
                .as_deref()
                .and_then(|screen| screen.active.as_ref())
                .is_some_and(|view| view.options.is_some()),
            macro_button_options: self
                .macros
                .as_deref()
                .is_some_and(|focus| focus.button.is_some()),
            macro_line_options: self
                .macros
                .as_deref()
                .is_some_and(|focus| focus.line.is_some()),
            emote_options: self
                .emotes
                .as_deref()
                .is_some_and(|state| state.sort != EmoteSort::Browse),
            catalogue_sort: self.catalogue.as_deref().is_some_and(|model| {
                model
                    .magic
                    .values()
                    .chain(model.abilities.values())
                    .any(|page| page.sort.is_some())
            }),
            equip_set_pieces: self
                .equip_sets
                .as_deref()
                .is_some_and(|sets| sets.editor.piece_first.is_some()),
            event_list_filter: matches!(
                &*self.mode,
                InputMode::Dialog(cursor) if cursor.list.in_filter
            ),
        }
    }
}

/// The focus of the last frame, and the focus before a window key that no pane has answered.
#[derive(Default)]
struct Watch {
    last: PaneFocus,
    pressed_on: Option<(PaneFocus, u8)>,
}

/// The frame of the press, and two more for a window that answers it through a message.
const ANSWER_FRAMES: u8 = 3;

fn sound_pane_switches(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    sources: FocusSources,
    table: Option<Res<SystemSfxTable>>,
    sfx: Option<MessageWriter<SfxEvent>>,
    mut watch: Local<Watch>,
) {
    let held = events.held.as_deref();
    let pressed = events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| {
            event.state == ButtonState::Pressed && is_window_key(&bindings, event, held)
        })
        .count()
        > 0;
    if pressed {
        watch.pressed_on = Some((watch.last, ANSWER_FRAMES));
    }
    let focus = sources.read();
    watch.last = focus;
    let Some((before, frames)) = watch.pressed_on else {
        return;
    };
    if focus == before {
        watch.pressed_on = (frames > 1).then_some((before, frames - 1));
        return;
    }
    watch.pressed_on = None;
    if !focus.sounds_after(before) {
        return;
    }
    let se_id = table.as_deref().and_then(|table| table.ui_window_switch);
    if let (Some(mut sfx), Some(se_id)) = (sfx, se_id) {
        sfx.write(SfxEvent::new(se_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::gamepad_input::PadKeyEvent;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use kuluu_render::hud::item_detail::SortOptionId;
    use kuluu_render::input_mode::{MenuKind, MenuStack, PassiveCursorState};
    use kuluu_render::keybinds::{Action, KeyBind};

    fn app(mode: InputMode) -> App {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_message::<SfxEvent>()
            .insert_resource(Bindings::from_pairs([(
                Action::SelectActiveWindow,
                KeyBind::new(KeyCode::KeyF),
            )]))
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(mode)
            .init_resource::<ItemMenuFocus>()
            .init_resource::<MacroOptionsFocus>()
            .add_plugins(PaneSwitchSoundPlugin);
        app.update();
        app
    }

    #[test]
    fn the_event_list_filter_sounds_on_the_way_in_only() {
        let list = PaneFocus::default();
        let filter = PaneFocus {
            event_list_filter: true,
            ..list
        };
        assert!(filter.sounds_after(list));
        assert!(!list.sounds_after(filter));
        assert!(!list.sounds_after(list));
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::F35,
            logical_key: key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    fn heard(app: &mut App, frames: usize) -> Vec<u32> {
        let mut heard = Vec::new();
        for _ in 0..frames {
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

    fn window_key() -> Key {
        Key::Character("f".into())
    }

    fn items() -> InputMode {
        InputMode::Menu(MenuStack::direct(MenuKind::Items))
    }

    fn focus_options(app: &mut App) {
        app.world_mut()
            .resource_mut::<ItemMenuFocus>()
            .enter_sort(SortOptionId::Auto);
    }

    #[test]
    fn the_window_key_sounds_once_when_the_focus_moves() {
        let mut app = app(items());
        press(&mut app, window_key());
        focus_options(&mut app);
        assert_eq!(heard(&mut app, 4), [13]);
    }

    #[test]
    fn a_pane_that_answers_a_frame_later_still_sounds() {
        let mut app = app(items());
        press(&mut app, window_key());
        assert!(heard(&mut app, 1).is_empty());
        app.world_mut().resource_mut::<MacroOptionsFocus>().button = Some(0);
        assert_eq!(heard(&mut app, 3), [13]);
    }

    #[test]
    fn each_step_of_the_log_focus_sounds() {
        let mut app = app(InputMode::World);
        for next in [
            InputMode::PassiveCursor(PassiveCursorState::fresh_chat()),
            InputMode::PassiveCursor(PassiveCursorState::fresh_status()),
            InputMode::World,
        ] {
            press(&mut app, window_key());
            *app.world_mut().resource_mut::<InputMode>() = next;
            assert_eq!(heard(&mut app, 2), [13]);
        }
    }

    #[test]
    fn a_window_key_with_no_second_pane_and_another_key_are_silent() {
        let mut app = app(items());
        press(&mut app, window_key());
        assert!(heard(&mut app, 5).is_empty());
        // The key is no longer pending, so a later move is not its answer.
        focus_options(&mut app);
        assert!(heard(&mut app, 2).is_empty());
        press(&mut app, Key::Escape);
        app.world_mut().resource_mut::<ItemMenuFocus>().exit_sort();
        assert!(heard(&mut app, 2).is_empty());
    }
}

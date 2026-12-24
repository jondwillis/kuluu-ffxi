//! The host half of the software keyboard pad function 12 asks for: the
//! layout load, the open and close rules, and the pad presses that become
//! [`TextEntryAction`]s for the chat line or the macro line editor.
//! Observations: docs/virtual-gamepad-software-keyboard-vibration-observations-20261202.json,
//! docs/macro-picker-gamepad-survey-131d-w532-20261209.json.

use bevy::prelude::*;
use ffxi_dat::menu_layout::find_menu_layout;
use ffxi_dat::ui_element::UI_SHEET_FILE_ID;
use kuluu_render::hud::macro_editor::MacroEditDraft;
use kuluu_render::hud::phrase_picker::PhrasePickerView;
use kuluu_render::hud::software_keyboard::{
    KeyboardLayout, KeyboardOwner, SoftwareKeyboardLayout, SoftwareKeyboardPress,
    SoftwareKeyboardState, SoftwareKeyboardViewPlugin, SoftwareKeyboardViewSet, TextEntryAction,
    MENU_NAME,
};
use kuluu_render::{ChatBuffer, InputMode, MenuKind, SceneState};

use crate::view_native::gamepad_input::OpenSoftwareKeyboard;
use crate::view_native::DatRootRes;

/// Where the keyboard sends its actions. Line editors run after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SoftwareKeyboardInputSet;

/// Without this plugin pad function 12 opens nothing and keyboard text entry
/// is unchanged.
pub struct SoftwareKeyboardPlugin;

impl Plugin for SoftwareKeyboardPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        if !app.is_plugin_added::<SoftwareKeyboardViewPlugin>() {
            app.add_plugins(SoftwareKeyboardViewPlugin);
        }
        app.add_message::<OpenSoftwareKeyboard>()
            .configure_sets(
                Update,
                SoftwareKeyboardViewSet.after(SoftwareKeyboardInputSet),
            )
            .add_systems(
                Update,
                (
                    load_layout,
                    (open_keyboard, apply_presses)
                        .chain()
                        .in_set(SoftwareKeyboardInputSet)
                        .run_if(in_state(AppPhase::InGame)),
                ),
            )
            // After every line editor and list, so the next frame's pad
            // presses go to whatever is on top now.
            .add_systems(PostUpdate, settle.run_if(in_state(AppPhase::InGame)))
            .add_systems(OnExit(AppPhase::InGame), close);
    }
}

/// The line an open keyboard would edit now.
fn line_under_edit(mode: &InputMode, draft: Option<&MacroEditDraft>) -> Option<KeyboardOwner> {
    match mode {
        InputMode::Chat(_) => Some(KeyboardOwner::Chat),
        InputMode::Menu(stack) => {
            let editing = draft.is_some_and(|d| d.editing.is_some());
            let on_top = stack
                .current()
                .is_some_and(|level| matches!(level.kind, MenuKind::MacroEdit { .. }));
            (editing && on_top).then_some(KeyboardOwner::MacroLine)
        }
        _ => None,
    }
}

fn load_layout(root: Option<Res<DatRootRes>>, mut layout: ResMut<SoftwareKeyboardLayout>) {
    let Some(root) = root.filter(|root| root.is_changed()) else {
        return;
    };
    layout.0 = root.0.as_deref().and_then(|root| {
        let location = root.resolve(UI_SHEET_FILE_ID).ok()?;
        let bytes = std::fs::read(location.path_under(root)).ok()?;
        KeyboardLayout::from_elements(&find_menu_layout(&bytes, MENU_NAME)?)
    });
    if layout.0.is_none() && root.0.is_some() {
        tracing::warn!("no software keyboard layout in this install");
    }
}

/// From the field the keyboard opens with the chat line; in the macro editor it
/// takes the line under edit.
fn open_keyboard(
    mut requests: MessageReader<OpenSoftwareKeyboard>,
    mut mode: ResMut<InputMode>,
    draft: Option<Res<MacroEditDraft>>,
    layout: Res<SoftwareKeyboardLayout>,
    mut state: ResMut<SoftwareKeyboardState>,
) {
    if requests.read().count() == 0 || state.owner().is_some() || layout.0.is_none() {
        return;
    }
    if matches!(*mode, InputMode::World) {
        *mode = InputMode::Chat(ChatBuffer::from_world());
    }
    if let Some(owner) = line_under_edit(&mode, draft.as_deref()) {
        state.open(owner);
    }
}

fn apply_presses(
    mut presses: MessageReader<SoftwareKeyboardPress>,
    layout: Res<SoftwareKeyboardLayout>,
    mut state: ResMut<SoftwareKeyboardState>,
    mut actions: MessageWriter<TextEntryAction>,
) {
    for &press in presses.read() {
        let Some(layout) = layout.0.as_ref().filter(|_| state.owner().is_some()) else {
            continue;
        };
        if let Some(action) = state.press(press, layout) {
            actions.write(action);
        }
    }
}

/// Closes the keyboard when its line is gone or the zone changes, and yields
/// the pad to the auto-translate list above it.
fn settle(
    mode: Res<InputMode>,
    draft: Option<Res<MacroEditDraft>>,
    scene: Res<SceneState>,
    picker: Option<Res<PhrasePickerView>>,
    mut state: ResMut<SoftwareKeyboardState>,
    mut zone: Local<Option<u64>>,
) {
    let generation = scene.snapshot.zone_generation;
    let zoned = zone
        .replace(generation)
        .is_some_and(|was| was != generation);
    let Some(owner) = state.owner() else {
        return;
    };
    if zoned || line_under_edit(&mode, draft.as_deref()) != Some(owner) {
        state.close();
        return;
    }
    let captures = picker.is_none_or(|p| p.position.is_none());
    if state.captures_pad != captures {
        state.captures_pad = captures;
    }
}

fn close(mut state: ResMut<SoftwareKeyboardState>) {
    state.close();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::AppPhase;
    use ffxi_dat::menu_layout::{MenuElement, MenuLinks};
    use kuluu_render::{MenuKind, MenuStack};

    /// A grid of five rows with the function keys past the fifteenth column.
    fn layout() -> KeyboardLayout {
        let mut elements = Vec::new();
        for row in 0..5u16 {
            let columns = if row == 0 { 17 } else { 16 };
            for column in 0..columns {
                let id = elements.len() as u8 + 1;
                elements.push(MenuElement {
                    id,
                    x: column * 16,
                    y: row * 16,
                    width: 16,
                    height: 16,
                    links: Some(MenuLinks {
                        left: id,
                        right: id,
                        up: id,
                        down: id,
                    }),
                });
            }
        }
        KeyboardLayout::from_elements(&elements).unwrap()
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(AppPhase::InGame)
            .init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(SoftwareKeyboardPlugin);
        app.world_mut().resource_mut::<SoftwareKeyboardLayout>().0 = Some(layout());
        app.update();
        app
    }

    fn open(app: &mut App) {
        app.world_mut().write_message(OpenSoftwareKeyboard);
        app.update();
    }

    fn owner(app: &App) -> Option<KeyboardOwner> {
        app.world().resource::<SoftwareKeyboardState>().owner()
    }

    fn sent(app: &mut App) -> Vec<TextEntryAction> {
        app.world_mut()
            .resource_mut::<Messages<TextEntryAction>>()
            .drain()
            .collect()
    }

    #[test]
    fn a_request_from_the_field_opens_the_chat_line_with_the_keyboard() {
        let mut app = app();
        open(&mut app);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        assert_eq!(owner(&app), Some(KeyboardOwner::Chat));
        app.world_mut().write_message(SoftwareKeyboardPress::Select);
        app.update();
        assert_eq!(sent(&mut app), [TextEntryAction::Insert("1".into())]);
        app.world_mut().write_message(SoftwareKeyboardPress::Cancel);
        app.update();
        assert_eq!(sent(&mut app), [TextEntryAction::Cancel]);
        assert_eq!(owner(&app), None);
    }

    #[test]
    fn a_missing_layout_opens_nothing() {
        let mut app = app();
        app.world_mut().resource_mut::<SoftwareKeyboardLayout>().0 = None;
        open(&mut app);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(owner(&app), None);
    }

    #[test]
    fn the_macro_line_owns_the_keyboard_only_while_it_is_edited() {
        let mut app = app();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.init_resource::<MacroEditDraft>();
        open(&mut app);
        assert_eq!(owner(&app), None);
        app.world_mut().resource_mut::<MacroEditDraft>().editing = Some(ChatBuffer::empty());
        open(&mut app);
        assert_eq!(owner(&app), Some(KeyboardOwner::MacroLine));
        app.world_mut().resource_mut::<MacroEditDraft>().editing = None;
        app.update();
        assert_eq!(owner(&app), None);
    }

    #[test]
    fn a_closed_line_and_a_zone_change_close_the_keyboard() {
        let mut app = app();
        open(&mut app);
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(owner(&app), None);
        open(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert_eq!(owner(&app), None);
    }

    #[test]
    fn the_auto_translate_list_takes_the_pad() {
        let mut app = app();
        app.init_resource::<PhrasePickerView>();
        open(&mut app);
        app.world_mut().resource_mut::<PhrasePickerView>().position = Some((1, 3));
        app.update();
        let state = app.world().resource::<SoftwareKeyboardState>();
        assert!(!state.captures_pad);
        assert_eq!(state.owner(), Some(KeyboardOwner::Chat));
    }
}

//! The host half of the software keyboard pad function 12 asks for: the
//! layout load, the open and close rules, and the pad presses that become
//! [`TextEntryAction`]s for the chat line or the macro line editor, and key
//! presses for every other typed field ([`TextFields`]).
//! Observations: docs/virtual-gamepad-software-keyboard-vibration-observations-20261202.json,
//! docs/macro-picker-gamepad-survey-131d-w532-20261209.json.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, NativeKeyCode};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ffxi_dat::menu_layout::find_menu_layout;
use ffxi_dat::ui_element::UI_SHEET_FILE_ID;
use kuluu_render::hud::delivery::DeliveryScreenState;
use kuluu_render::hud::equip_set::EquipmentSets;
use kuluu_render::hud::linkshell::LinkshellNamingForm;
use kuluu_render::hud::macro_bar::MacroBarState;
use kuluu_render::hud::macro_editor::MacroEditDraft;
use kuluu_render::hud::map_screen::MapScreenState;
use kuluu_render::hud::phrase_picker::PhrasePickerView;
use kuluu_render::hud::software_keyboard::{
    KeyboardLayout, KeyboardOwner, SoftwareKeyboardLayout, SoftwareKeyboardPress,
    SoftwareKeyboardState, SoftwareKeyboardViewPlugin, SoftwareKeyboardViewSet, TextEntryAction,
    MENU_NAME,
};
use kuluu_render::{ChatBuffer, InputMode, MenuKind, SceneState};

use crate::view_native::gamepad_input::{emit_key, OpenSoftwareKeyboard, PadKeyEvent};
use crate::view_native::input::MenuTextFocus;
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
            .add_message::<PadKeyEvent>()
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

/// The typed fields, as the pad buttons and the software keyboard see them
/// (docs/charts/input-window-gamepad.md#text-fields). Each part is absent without its owner.
#[derive(SystemParam)]
pub(crate) struct TextFields<'w> {
    pub(crate) draft: Option<Res<'w, MacroEditDraft>>,
    pub(crate) delivery: Option<Res<'w, DeliveryScreenState>>,
    macro_sets: Option<Res<'w, MacroBarState>>,
    equipment_sets: Option<Res<'w, EquipmentSets>>,
    linkshell: Option<Res<'w, LinkshellNamingForm>>,
    map: Option<Res<'w, MapScreenState>>,
    focus: Option<Res<'w, MenuTextFocus>>,
    scene: Option<Res<'w, SceneState>>,
    picker: Option<Res<'w, PhrasePickerView>>,
}

impl TextFields<'_> {
    /// The field that takes typed text now.
    pub(crate) fn under_edit(&self, mode: &InputMode) -> Option<KeyboardOwner> {
        line_under_edit(mode, self.draft.as_deref())
            .or_else(|| self.other_field(mode).then_some(KeyboardOwner::Field))
    }

    /// Whether the auto-translate list is above the field.
    pub(crate) fn picker_open(&self) -> bool {
        self.picker.as_ref().is_some_and(|p| p.position.is_some())
    }

    fn other_field(&self, mode: &InputMode) -> bool {
        // A name left in a closed window types nothing.
        let in_menu = matches!(mode, InputMode::Menu(_));
        let named = in_menu
            && (self.macro_sets.as_ref().is_some_and(|m| m.naming.is_some())
                || self
                    .equipment_sets
                    .as_ref()
                    .is_some_and(|sets| sets.naming.is_some())
                || self.linkshell.as_ref().is_some_and(|form| form.editing));
        let searched = matches!(mode, InputMode::Menu(stack)
            if stack.search_criteria.as_ref().is_some_and(|window| window.name_editing));
        let recipient = matches!(mode, InputMode::DeliveryBox)
            && self
                .delivery
                .as_ref()
                .is_some_and(|screen| screen.recipient_buf.is_some());
        let asked = matches!(mode, InputMode::Dialog(_))
            && self.scene.as_ref().is_some_and(|scene| {
                let dialog = scene.snapshot.dialog.as_ref();
                dialog.is_some_and(|dialog| dialog.text_entry)
            });
        named
            || searched
            || recipient
            || asked
            || self
                .map
                .as_ref()
                .is_some_and(|map| map.marker_entry.is_some())
            || self.focus.as_ref().is_some_and(|focus| focus.0)
    }
}

/// The key presses that do in a typed field what `action` asks.
fn field_keys(action: &TextEntryAction) -> Vec<(KeyCode, Key)> {
    let one = |code, key| vec![(code, key)];
    match action {
        TextEntryAction::Insert(text) => text
            .chars()
            .map(|letter| match letter {
                ' ' => (KeyCode::Space, Key::Space),
                _ => (
                    KeyCode::Unidentified(NativeKeyCode::Unidentified),
                    Key::Character(letter.to_string().into()),
                ),
            })
            .collect(),
        TextEntryAction::Backspace => one(KeyCode::Backspace, Key::Backspace),
        TextEntryAction::CursorLeft => one(KeyCode::ArrowLeft, Key::ArrowLeft),
        TextEntryAction::CursorRight => one(KeyCode::ArrowRight, Key::ArrowRight),
        TextEntryAction::AutoTranslate => one(KeyCode::Tab, Key::Tab),
        TextEntryAction::Commit => one(KeyCode::Enter, Key::Enter),
        TextEntryAction::Cancel => one(KeyCode::Escape, Key::Escape),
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

/// From the world the keyboard opens with the chat line; in a typed field it
/// takes that field.
fn open_keyboard(
    mut requests: MessageReader<OpenSoftwareKeyboard>,
    mut mode: ResMut<InputMode>,
    fields: TextFields,
    layout: Res<SoftwareKeyboardLayout>,
    mut state: ResMut<SoftwareKeyboardState>,
) {
    if requests.read().count() == 0 || state.owner().is_some() || layout.0.is_none() {
        return;
    }
    if mode.at_base() && fields.under_edit(&mode).is_none() {
        *mode = InputMode::Chat(ChatBuffer::from_world());
    }
    if let Some(owner) = fields.under_edit(&mode) {
        state.open(owner);
    }
}

fn apply_presses(
    mut presses: MessageReader<SoftwareKeyboardPress>,
    layout: Res<SoftwareKeyboardLayout>,
    mut state: ResMut<SoftwareKeyboardState>,
    mut actions: MessageWriter<TextEntryAction>,
    mut keys: MessageWriter<PadKeyEvent>,
    windows: Query<Entity, With<PrimaryWindow>>,
) {
    for &press in presses.read() {
        let Some(layout) = layout.0.as_ref() else {
            continue;
        };
        // Commit and Cancel close the keyboard in the press, so the owner is read first.
        let Some(owner) = state.owner() else {
            continue;
        };
        let Some(action) = state.press(press, layout) else {
            continue;
        };
        if owner != KeyboardOwner::Field {
            actions.write(action);
            continue;
        }
        let window = windows.single().unwrap_or(Entity::PLACEHOLDER);
        for (code, key) in field_keys(&action) {
            emit_key(&mut keys, window, code, key);
        }
    }
}

/// Closes the keyboard when its line is gone or the zone changes, and yields
/// the pad to the auto-translate list above it.
fn settle(
    mode: Res<InputMode>,
    fields: TextFields,
    scene: Res<SceneState>,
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
    if zoned || fields.under_edit(&mode) != Some(owner) {
        state.close();
        return;
    }
    let captures = !fields.picker_open();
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
    fn a_typed_field_takes_the_keyboard_as_key_presses() {
        let mut app = app();
        app.insert_resource(InputMode::Menu(MenuStack::root()))
            .insert_resource(MenuTextFocus(true));
        open(&mut app);
        assert_eq!(owner(&app), Some(KeyboardOwner::Field));
        app.world_mut().write_message(SoftwareKeyboardPress::Select);
        app.update();
        assert_eq!(sent(&mut app), []);
        let keys: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .map(|event| event.0.logical_key)
            .collect();
        assert_eq!(keys, [Key::Character("1".into())]);
        app.world_mut().resource_mut::<MenuTextFocus>().0 = false;
        app.update();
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

//! Title Config input: keys and pad move the cursor and pick values while
//! the window is open.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::cues::{Cue, LobbyCues};
use super::super::input::{self, LobbyKey};
use super::super::{PadConfigOpen, PadConfigRequested};
use super::model::{ConfigCursor, ConfigEvent, ConfigRow, TitleSettings};
use super::TitleConfigOpen;
use crate::config_store::BACKGROUND_ASPECT_RATIO;
use crate::launcher_store::TitleConfig;
use crate::view_native::config_pages::background_aspect::stepped_level;
use crate::view_native::config_pages::ConfigStoreRes;
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{GraphicsReturn, LauncherState};

/// Reads every frame, open or not, so a press from before the window opened
/// never acts on it. It runs before the title menu reads keys, so the Enter
/// that opens the window does not also reach it.
pub(super) fn title_config_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    open: Option<Res<TitleConfigOpen>>,
    pad_config: Option<Res<PadConfigOpen>>,
    mut pad_config_requests: MessageWriter<PadConfigRequested>,
    mut cursor: ResMut<ConfigCursor>,
    mut settings: ResMut<TitleSettings>,
    mut config: Option<ResMut<ConfigStoreRes>>,
    mut display_return: ResMut<GraphicsReturn>,
    mut next: ResMut<NextState<LauncherState>>,
    mut commands: Commands,
    mut cues: LobbyCues,
) {
    let pressed = input::read(&mut keys, &mut pad);
    if open.is_none() || pad_config.is_some() {
        return;
    }
    for key in pressed {
        let mut values = settings.0.clone();
        let (event, cue) = apply_with_cue(&mut cursor, key, &mut values);
        if let Some(cue) = cue {
            cues.play(cue);
        }
        match event {
            ConfigEvent::None => {}
            ConfigEvent::Changed => {
                settings.0 = values;
                persist(&settings);
            }
            ConfigEvent::StepAspect(direction) => {
                let Some(config) = config.as_mut() else {
                    continue;
                };
                let chosen = config.shared(BACKGROUND_ASPECT_RATIO);
                if let Some(level) = stepped_level(chosen, direction) {
                    config.set_shared(BACKGROUND_ASPECT_RATIO, level);
                }
            }
            ConfigEvent::OpenGamepad => {
                pad_config_requests.write(PadConfigRequested);
                return;
            }
            ConfigEvent::OpenDisplay => {
                display_return.0 = Some(LauncherState::TitleMenu);
                next.set(LauncherState::Graphics);
                return;
            }
            ConfigEvent::Close => {
                commands.remove_resource::<TitleConfigOpen>();
                *cursor = ConfigCursor::default();
                return;
            }
        }
    }
}

/// Drops pad presses made on the screen the window is coming back from, which
/// stay readable for a frame after it.
pub(super) fn drop_pad_presses_on_return(
    open: Option<Res<TitleConfigOpen>>,
    nav: Option<ResMut<Messages<LauncherNav>>>,
) {
    if let (Some(_), Some(mut nav)) = (open, nav) {
        nav.clear();
    }
}

/// Applies one key and names the reference cue for it. A move cues only when
/// something moved, and Left and Right are silent inside a slider and on the
/// aspect row. The Gamepad and Display rows were not observed and stay silent
/// on Confirm.
fn apply_with_cue(
    cursor: &mut ConfigCursor,
    key: LobbyKey,
    values: &mut TitleConfig,
) -> (ConfigEvent, Option<Cue>) {
    let before = *cursor;
    let event = cursor.apply(key, values);
    let cue = match key {
        LobbyKey::Up | LobbyKey::Down => (cursor.row != before.row).then_some(Cue::Move),
        LobbyKey::Left | LobbyKey::Right if before.editing => None,
        LobbyKey::Left | LobbyKey::Right => match before.row() {
            ConfigRow::TitleMusic => (cursor.music != before.music).then_some(Cue::Move),
            ConfigRow::LogoutDestination => (event == ConfigEvent::Changed).then_some(Cue::Move),
            _ => None,
        },
        LobbyKey::Confirm => match before.row() {
            ConfigRow::Gamepad | ConfigRow::Display => None,
            _ => Some(Cue::Confirm),
        },
        LobbyKey::Cancel => Some(Cue::Cancel),
    };
    (event, cue)
}

/// Writes the values to the launcher store. A failed write keeps the value
/// for this run and logs.
fn persist(settings: &TitleSettings) {
    let mut store = crate::launcher_store::load();
    store.title_config = settings.0.clone();
    if let Err(error) = crate::launcher_store::save(&store) {
        warn!("title config: could not save the launcher store: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::cues;
    use super::super::super::input::pad_press;
    use super::*;
    use bevy::input::keyboard::{Key, NativeKey};
    use bevy::input::ButtonState;

    fn press(app: &mut App, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    /// No key here changes a value: the volume starts full, so Right in the
    /// slider cannot write the launcher store.
    #[test]
    fn title_config_cues_cursor_confirm_and_cancel() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<PadConfigRequested>()
            .insert_resource(TitleConfigOpen)
            .init_resource::<ConfigCursor>()
            .init_resource::<TitleSettings>()
            .init_resource::<GraphicsReturn>()
            .init_resource::<NextState<LauncherState>>()
            .add_systems(Update, title_config_keys_system);
        cues::capture(&mut app);
        let steps: [(KeyCode, &[u32]); 5] = [
            (KeyCode::ArrowDown, &[1]),
            (KeyCode::Enter, &[2]),
            (KeyCode::ArrowRight, &[]),
            (KeyCode::Escape, &[3]),
            (KeyCode::Escape, &[3]),
        ];
        for (key, expected) in steps {
            press(&mut app, key);
            app.update();
            assert_eq!(cues::played(&mut app), expected, "{key:?}");
        }
        assert!(!app.world().contains_resource::<TitleConfigOpen>());
    }

    #[test]
    fn the_display_button_opens_the_graphics_screen_and_keeps_the_window() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<PadConfigRequested>()
            .insert_resource(TitleConfigOpen)
            .insert_resource(ConfigCursor {
                row: 5,
                ..default()
            })
            .init_resource::<TitleSettings>()
            .init_resource::<GraphicsReturn>()
            .init_resource::<NextState<LauncherState>>()
            .add_systems(Update, title_config_keys_system);
        cues::capture(&mut app);
        press(&mut app, KeyCode::Enter);
        app.update();
        assert!(matches!(
            app.world().resource::<NextState<LauncherState>>(),
            NextState::Pending(LauncherState::Graphics)
        ));
        assert_eq!(
            app.world().resource::<GraphicsReturn>().0,
            Some(LauncherState::TitleMenu)
        );
        assert!(app.world().contains_resource::<TitleConfigOpen>());
        assert_eq!(app.world().resource::<ConfigCursor>().row, 5);
    }

    #[test]
    fn one_pad_press_enters_the_slider_and_one_cancel_only_leaves_it() {
        let mut app = App::new();
        app.add_message::<PadConfigRequested>()
            .insert_resource(TitleConfigOpen)
            .insert_resource(ConfigCursor {
                row: 1,
                ..default()
            })
            .init_resource::<TitleSettings>()
            .init_resource::<GraphicsReturn>()
            .init_resource::<NextState<LauncherState>>()
            .add_systems(Update, title_config_keys_system);
        pad_press::add_focus_nav(&mut app);
        cues::capture(&mut app);

        pad_press::press(&mut app, LauncherNav::Confirm);
        assert!(app.world().resource::<ConfigCursor>().editing);
        assert_eq!(cues::played(&mut app), [2]);

        pad_press::press(&mut app, LauncherNav::Cancel);
        assert!(!app.world().resource::<ConfigCursor>().editing);
        assert!(app.world().contains_resource::<TitleConfigOpen>());
        assert_eq!(cues::played(&mut app), [3]);
    }

    /// The aspect row is inert until Confirm enters its slider, and each press then moves the
    /// level Config > Misc. 2 reads.
    #[test]
    fn the_aspect_slider_writes_the_shared_level_once_entered() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<PadConfigRequested>()
            .insert_resource(TitleConfigOpen)
            .insert_resource(ConfigCursor {
                row: 3,
                ..default()
            })
            .insert_resource(ConfigStoreRes::new(None))
            .init_resource::<TitleSettings>()
            .init_resource::<GraphicsReturn>()
            .init_resource::<NextState<LauncherState>>()
            .add_systems(Update, title_config_keys_system);
        cues::capture(&mut app);
        let level = |app: &App| {
            app.world()
                .resource::<ConfigStoreRes>()
                .shared(BACKGROUND_ASPECT_RATIO)
        };
        press(&mut app, KeyCode::ArrowLeft);
        app.update();
        assert_eq!(level(&app), None);
        press(&mut app, KeyCode::Enter);
        app.update();
        press(&mut app, KeyCode::ArrowLeft);
        app.update();
        assert_eq!(level(&app), Some(2));
        for _ in 0..4 {
            press(&mut app, KeyCode::ArrowLeft);
        }
        app.update();
        assert_eq!(level(&app), Some(0));
    }

    #[test]
    fn a_slider_steps_without_a_cue() {
        let mut cursor = ConfigCursor::default();
        let mut values = TitleConfig::default();
        apply_with_cue(&mut cursor, LobbyKey::Down, &mut values);
        assert_eq!(
            apply_with_cue(&mut cursor, LobbyKey::Confirm, &mut values).1,
            Some(Cue::Confirm)
        );
        for key in [LobbyKey::Left, LobbyKey::Right] {
            assert_eq!(
                apply_with_cue(&mut cursor, key, &mut values),
                (ConfigEvent::Changed, None)
            );
        }
    }

    #[test]
    fn icons_and_buttons_cue_a_move_and_the_aspect_row_does_not() {
        let mut cursor = ConfigCursor::default();
        let mut values = TitleConfig::default();
        assert_eq!(
            apply_with_cue(&mut cursor, LobbyKey::Right, &mut values).1,
            Some(Cue::Move)
        );
        cursor.row = 2;
        assert_eq!(
            apply_with_cue(&mut cursor, LobbyKey::Right, &mut values).1,
            Some(Cue::Move)
        );
        cursor.row = 3;
        assert_eq!(
            apply_with_cue(&mut cursor, LobbyKey::Left, &mut values).1,
            None
        );
    }
}

//! Baseline character creation: the reference's ordered stages over the
//! character preview. The enhanced profile keeps the one-page form instead.

mod input;
mod model;
mod requests;
mod view;

use bevy::prelude::*;

use model::CreationStage;
use requests::{CreationRefusal, CreationWorlds, LobbyRequest};

use super::LobbyInputSet;
use crate::view_native::launcher_ui::async_work::NameChecked;
use crate::view_native::launcher_ui::char_create_preview::{self, PreviewStyle};
use crate::view_native::launcher_ui::{CharCreateForm, LauncherState};

/// Whether a creation is under way. It spans the confirm, progress and
/// notice screens, so returning from them keeps the stage and choices.
#[derive(Resource, Default, Debug)]
struct CreationFlow {
    active: bool,
}

impl CreationFlow {
    /// Leaves creation. The world and pass do not outlive it.
    fn end(&mut self, form: &mut CharCreateForm) {
        self.active = false;
        form.clear_world_and_pass();
    }
}

/// The line that says why Enter did not advance.
#[derive(Resource, Default, Debug)]
struct CreationMessage(String);

pub(crate) struct CharacterCreationPlugin;

impl Plugin for CharacterCreationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CreationStage>()
            .init_resource::<CreationFlow>()
            .init_resource::<CreationMessage>()
            .init_resource::<CreationWorlds>()
            .init_resource::<CreationRefusal>()
            .init_resource::<LobbyRequest>()
            .add_systems(
                OnEnter(LauncherState::CharCreate),
                (begin, view::spawn_root).chain(),
            )
            .add_systems(OnExit(LauncherState::CharCreate), view::despawn_root)
            .add_systems(
                Update,
                (
                    input::keys_system.in_set(LobbyInputSet::Screen),
                    requests::drive,
                    view::rebuild_stage,
                    view::redraw,
                    view::redraw_box,
                )
                    .chain()
                    .run_if(in_state(LauncherState::CharCreate)),
            );
        for left in [
            LauncherState::TitleMenu,
            LauncherState::CharList,
            LauncherState::AuthInFlight,
            LauncherState::Login,
        ] {
            app.add_systems(OnEnter(left), abandon);
        }
        char_create_preview::register(app, PreviewStyle::STAGED);
    }
}

/// The lobby request state of one creation.
#[derive(bevy::ecs::system::SystemParam)]
struct CreationRequests<'w> {
    worlds: ResMut<'w, CreationWorlds>,
    refusal: ResMut<'w, CreationRefusal>,
    request: ResMut<'w, LobbyRequest>,
}

impl CreationRequests<'_> {
    fn clear(&mut self) {
        self.worlds.0 = None;
        self.refusal.0 = None;
        *self.request = LobbyRequest::Idle;
    }
}

/// A fresh visit starts at the race stage with the default choices.
fn begin(
    mut flow: ResMut<CreationFlow>,
    mut stage: ResMut<CreationStage>,
    mut message: ResMut<CreationMessage>,
    mut requests: CreationRequests,
    form: Option<ResMut<CharCreateForm>>,
) {
    let Some(mut form) = form else {
        return;
    };
    if flow.active {
        return;
    }
    flow.active = true;
    *form = model::initial_form();
    *stage = CreationStage::default();
    message.0.clear();
    requests.clear();
}

fn abandon(
    mut commands: Commands,
    mut flow: ResMut<CreationFlow>,
    form: Option<ResMut<CharCreateForm>>,
) {
    if let Some(mut form) = form.filter(|_| flow.active) {
        flow.end(&mut form);
        commands.remove_resource::<NameChecked>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::ButtonState;
    use bevy::state::app::StatesPlugin;

    fn creation_app() -> App {
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::LauncherNav>()
            .init_resource::<CreationStage>()
            .init_resource::<CreationFlow>()
            .init_resource::<CreationMessage>()
            .init_resource::<CreationWorlds>()
            .init_resource::<CreationRefusal>()
            .init_resource::<LobbyRequest>()
            .insert_resource(CharCreateForm::default())
            .add_systems(
                OnEnter(LauncherState::CharCreate),
                (begin, view::spawn_root).chain(),
            )
            .add_systems(OnExit(LauncherState::CharCreate), view::despawn_root)
            .add_systems(Update, input::keys_system);
        goto(&mut app, LauncherState::CharCreate);
        app
    }

    fn goto(app: &mut App, state: LauncherState) {
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(state);
        app.update();
    }

    fn press(app: &mut App, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn stage(app: &App) -> CreationStage {
        *app.world().resource::<CreationStage>()
    }

    #[test]
    fn enter_on_the_pass_stage_asks_for_the_check_and_holds_the_keys() {
        let mut app = creation_app();
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Pass;
        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<LobbyRequest>().is_checking());
        press(&mut app, KeyCode::Escape);
        assert_eq!(stage(&app), CreationStage::Pass);
    }

    #[test]
    fn the_world_stage_waits_for_the_list_and_cycles_its_names() {
        let mut app = creation_app();
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::World;
        press(&mut app, KeyCode::Enter);
        assert_eq!(stage(&app), CreationStage::World);
        let world = |id, name: &str| kuluu_session::lobby_client::LobbyWorld {
            id,
            name: name.into(),
        };
        app.world_mut().resource_mut::<CreationWorlds>().0 =
            Some(vec![world(1, "Nameless"), world(2, "Kuluutwo")]);
        app.world_mut().resource_mut::<CharCreateForm>().world_name = "Nameless".into();
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(
            app.world().resource::<CharCreateForm>().world_name,
            "Kuluutwo"
        );
        press(&mut app, KeyCode::Enter);
        assert_eq!(stage(&app), CreationStage::Pass);
    }

    #[test]
    fn cancel_leaves_creation_and_clears_the_pass() {
        let mut app = creation_app();
        assert_eq!(app.world().resource::<CharCreateForm>().size, 0);
        press(&mut app, KeyCode::Enter);
        assert_eq!(stage(&app), CreationStage::Face);
        app.world_mut()
            .resource_mut::<CharCreateForm>()
            .gold_world_pass = "ZZZZ".into();
        press(&mut app, KeyCode::Escape);
        assert_eq!(stage(&app), CreationStage::Race);
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::TitleMenu
        );
        assert!(app
            .world()
            .resource::<CharCreateForm>()
            .gold_world_pass
            .is_empty());
    }

    #[test]
    fn a_return_from_the_confirm_keeps_the_stage_and_choices() {
        let mut app = creation_app();
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Nation;
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        app.update();
        goto(&mut app, LauncherState::CharCreate);
        assert_eq!(stage(&app), CreationStage::Nation);
        assert_eq!(app.world().resource::<CharCreateForm>().nation, 1);
    }
}

//! Baseline character creation: the reference's ordered stages over the
//! character preview. The enhanced profile keeps the one-page form instead.

mod crest;
mod input;
mod model;
mod names;
mod requests;
mod view;

pub(super) use names::random_name;
pub(super) use view::{
    filtered_entry, name_help, name_panel, size_name_field, spawn_field_display,
    spawn_random_name_callout,
};

use bevy::prelude::*;

use model::CreationStage;
use requests::{CreationRefusal, CreationWorlds, LobbyRequest};

use super::{help_bar, LobbyInputSet};
use crate::view_native::launcher_backdrop::creation_movie::CreationRace;
use crate::view_native::launcher_backdrop::nation::NationBackdrop;
use crate::view_native::launcher_ui::async_work::NameChecked;
use crate::view_native::launcher_ui::char_create_preview::{self, PreviewStyle};
use crate::view_native::launcher_ui::composition::{offer_workflow, LauncherWorkflow};
use crate::view_native::launcher_ui::lobby_dialog::PendingLobbyNotice;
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

pub(crate) struct CharacterCreationPlugin;

impl Plugin for CharacterCreationPlugin {
    fn build(&self, app: &mut App) {
        offer_workflow(app, LauncherWorkflow::CreateCharacter);
        app.init_resource::<CreationStage>()
            .init_resource::<CreationFlow>()
            .init_resource::<CreationWorlds>()
            .init_resource::<CreationRefusal>()
            .init_resource::<LobbyRequest>()
            .init_resource::<NationBackdrop>()
            .init_resource::<CreationRace>()
            .add_systems(
                OnEnter(LauncherState::CharCreate),
                (begin, view::spawn_root).chain(),
            )
            .add_systems(OnExit(LauncherState::CharCreate), view::despawn_root)
            .add_systems(
                OnEnter(LauncherState::CharCreateConfirm),
                view::spawn_confirm_chrome,
            )
            .add_systems(
                OnExit(LauncherState::CharCreateConfirm),
                view::despawn_confirm_chrome,
            )
            .add_systems(
                Update,
                (
                    input::keys_system.in_set(LobbyInputSet::Screen),
                    input::random_name_key,
                    requests::drive,
                    view::rebuild_stage,
                    view::redraw,
                    show_nation,
                    view::redraw_box,
                    help_bar::scroll,
                )
                    .chain()
                    .run_if(in_state(LauncherState::CharCreate)),
            );
        for left in [
            LauncherState::TitleMenu,
            LauncherState::CharList,
            LauncherState::AuthInFlight,
            LauncherState::Login,
            LauncherState::LoginError,
        ] {
            app.add_systems(OnEnter(left), abandon);
        }
        hold_nation_scene(app);
        char_create_preview::register(app, PreviewStyle::STAGED);
    }
}

/// Keeps the city and crest from the register confirm to the answer of the
/// registered notice.
fn hold_nation_scene(app: &mut App) {
    for held in [
        LauncherState::CharCreateInFlight,
        LauncherState::AuthInFlight,
        LauncherState::LobbyNotice,
    ] {
        app.add_systems(OnEnter(held.clone()), view::spawn_held_crest.after(abandon))
            .add_systems(OnExit(held), view::despawn_held_crest);
    }
    app.add_systems(OnExit(LauncherState::LobbyNotice), release_nation_scene);
}

fn release_nation_scene(mut backdrop: ResMut<NationBackdrop>) {
    backdrop.set_if_neq(NationBackdrop(None));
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
    requests.clear();
}

/// The nation stage shows the highlighted nation's city and crest, and every
/// other stage the race's movie. The city is left as it is off this screen, so
/// the register confirm keeps it.
fn show_nation(
    stage: Res<CreationStage>,
    form: Res<CharCreateForm>,
    mut backdrop: ResMut<NationBackdrop>,
    mut movie: ResMut<CreationRace>,
    mut crests: Query<(&crest::NationCrest, &mut Node)>,
) {
    let shown = (*stage == CreationStage::Nation).then_some(form.nation);
    backdrop.set_if_neq(NationBackdrop(shown));
    movie.set_if_neq(CreationRace(shown.is_none().then_some(form.race)));
    for (crest, mut node) in &mut crests {
        let display = if shown == Some(crest.0) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Ends the creation on a screen outside it. Escape on the first stage ends the flow
/// before this runs, so the backdrop and the movie reset for every arrival. The sign-in
/// that follows a registration keeps the city for the notice.
fn abandon(
    mut commands: Commands,
    mut flow: ResMut<CreationFlow>,
    mut backdrop: ResMut<NationBackdrop>,
    mut movie: ResMut<CreationRace>,
    form: Option<ResMut<CharCreateForm>>,
    state: Res<State<LauncherState>>,
    notice: Option<Res<PendingLobbyNotice>>,
) {
    let registered = *state.get() == LauncherState::AuthInFlight
        && notice.is_some_and(|notice| notice.enters_world());
    if !registered {
        backdrop.set_if_neq(NationBackdrop(None));
    }
    movie.set_if_neq(CreationRace(None));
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
            .init_resource::<CreationWorlds>()
            .init_resource::<CreationRefusal>()
            .init_resource::<LobbyRequest>()
            .init_resource::<NationBackdrop>()
            .init_resource::<CreationRace>()
            .insert_resource(CharCreateForm::default())
            .add_systems(
                OnEnter(LauncherState::CharCreate),
                (begin, view::spawn_root).chain(),
            )
            .add_systems(OnExit(LauncherState::CharCreate), view::despawn_root)
            .add_systems(
                Update,
                (
                    input::keys_system,
                    show_nation.run_if(in_state(LauncherState::CharCreate)),
                )
                    .chain(),
            )
            .add_systems(OnEnter(LauncherState::TitleMenu), abandon)
            .add_systems(
                OnEnter(LauncherState::CharCreateConfirm),
                view::spawn_confirm_chrome,
            )
            .add_systems(
                OnExit(LauncherState::CharCreateConfirm),
                view::despawn_confirm_chrome,
            );
        goto(&mut app, LauncherState::CharCreate);
        app
    }

    /// The baseline profile composes the staged creation over the race movie;
    /// the enhanced profile keeps the one-page form and its turning preview.
    #[test]
    fn the_profile_chooses_staged_creation_or_the_one_page_form() {
        use crate::view_native::launcher_ui::{add_lobby_screens, SignInLanding};
        use crate::view_native::AppPhase;
        let profile_app = |baseline| {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                StatesPlugin,
                bevy::asset::AssetPlugin::default(),
            ))
            .init_asset::<Mesh>()
            .insert_state(AppPhase::Launcher)
            .add_sub_state::<LauncherState>()
            .init_resource::<SignInLanding>()
            .add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::LauncherNav>();
            add_lobby_screens(&mut app, baseline);
            app
        };

        let baseline = profile_app(true);
        assert!(baseline.world().contains_resource::<CreationStage>());
        assert!(baseline.world().contains_resource::<CreationFlow>());
        assert_eq!(
            *baseline.world().resource::<PreviewStyle>(),
            PreviewStyle::STAGED
        );

        let enhanced = profile_app(false);
        assert!(!enhanced.world().contains_resource::<CreationStage>());
        assert_eq!(
            *enhanced.world().resource::<PreviewStyle>(),
            PreviewStyle::FORM
        );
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
    fn one_pad_press_on_the_name_field_does_one_thing() {
        use super::super::input::pad_press;
        use crate::view_native::gamepad_input::LauncherNav;
        use crate::view_native::launcher_ui::common::{CommitSendsEnter, LauncherFocusMode};
        use crate::view_native::widgets::TextField;
        use bevy::input_focus::tab_navigation::TabIndex;
        use bevy::input_focus::{FocusCause, InputFocus};

        let mut app = creation_app();
        pad_press::add_focus_nav(&mut app);
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Name;
        app.world_mut().resource_mut::<CharCreateForm>().name = "Probe".into();
        let field = app
            .world_mut()
            .spawn((TabIndex(0), TextField::default(), CommitSendsEnter))
            .id();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(field, FocusCause::Navigated);

        pad_press::press(&mut app, LauncherNav::Confirm);
        assert_eq!(
            *app.world().resource::<LauncherFocusMode>(),
            LauncherFocusMode::TextEntry(field)
        );
        assert_eq!(stage(&app), CreationStage::Name);

        pad_press::press(&mut app, LauncherNav::Confirm);
        assert_eq!(Some(stage(&app)), CreationStage::Name.next());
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

    fn city(app: &App) -> Option<u8> {
        app.world().resource::<NationBackdrop>().0
    }

    #[test]
    fn every_stage_before_the_nation_plays_the_chosen_race() {
        let mut app = creation_app();
        let playing = |app: &App| app.world().resource::<CreationRace>().0;
        for stage in [CreationStage::Race, CreationStage::Job, CreationStage::Pass] {
            for race in [1, 8] {
                *app.world_mut().resource_mut::<CreationStage>() = stage;
                app.world_mut().resource_mut::<CharCreateForm>().race = race;
                app.update();
                assert_eq!(playing(&app), Some(race));
            }
        }
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Nation;
        app.update();
        assert_eq!(playing(&app), None);
    }

    #[test]
    fn escape_from_the_race_stage_ends_its_movie() {
        let mut app = creation_app();
        app.update();
        assert!(app.world().resource::<CreationRace>().0.is_some());
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::TitleMenu
        );
        assert_eq!(app.world().resource::<CreationRace>().0, None);
    }

    #[test]
    fn only_the_nation_stage_asks_for_a_city_and_shows_its_crest() {
        let mut app = creation_app();
        let crests = [0, 1, 2].map(|nation| {
            app.world_mut()
                .spawn((crest::NationCrest(nation), Node::default()))
                .id()
        });
        let shown = |app: &App| {
            crests.map(|id| app.world().get::<Node>(id).unwrap().display != Display::None)
        };
        app.update();
        assert_eq!(city(&app), None);
        assert_eq!(shown(&app), [false; 3]);
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Nation;
        app.update();
        assert_eq!(city(&app), Some(0));
        assert_eq!(shown(&app), [true, false, false]);
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(city(&app), Some(1));
        assert_eq!(shown(&app), [false, true, false]);
        press(&mut app, KeyCode::Escape);
        assert_eq!(stage(&app), CreationStage::Race);
        assert_eq!(city(&app), None);
    }

    #[test]
    fn the_city_stays_under_the_confirm_and_ends_with_creation() {
        let mut app = creation_app();
        *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Nation;
        press(&mut app, KeyCode::Enter);
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::CharCreateConfirm
        );
        assert_eq!(city(&app), Some(0));
        let crests = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<(&crest::NationCrest, &Node)>()
                .iter(world)
                .filter(|(_, node)| node.display != Display::None)
                .map(|(crest, _)| crest.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(crests(&mut app), [0]);
        goto(&mut app, LauncherState::TitleMenu);
        assert!(crests(&mut app).is_empty());
        assert_eq!(city(&app), None);
    }

    #[test]
    fn the_city_and_crest_stay_until_the_registered_notice_is_answered() {
        for nation in 0..3 {
            let mut app = creation_app();
            app.add_systems(OnEnter(LauncherState::AuthInFlight), abandon);
            hold_nation_scene(&mut app);
            *app.world_mut().resource_mut::<CreationStage>() = CreationStage::Nation;
            app.world_mut().resource_mut::<CharCreateForm>().nation = nation;
            app.update();
            let crests = |app: &mut App| {
                let world = app.world_mut();
                world
                    .query::<(&crest::NationCrest, &Node)>()
                    .iter(world)
                    .filter(|(_, node)| node.display != Display::None)
                    .map(|(crest, _)| crest.0)
                    .collect::<Vec<_>>()
            };

            goto(&mut app, LauncherState::CharCreateInFlight);
            assert_eq!(city(&app), Some(nation));
            assert_eq!(crests(&mut app), [nation]);
            app.insert_resource(PendingLobbyNotice(Some(PendingLobbyNotice::registered(
                None,
                "Kuluunew".into(),
            ))));
            for held in [LauncherState::AuthInFlight, LauncherState::LobbyNotice] {
                goto(&mut app, held);
                assert_eq!(city(&app), Some(nation));
                assert_eq!(crests(&mut app), [nation]);
            }
            goto(&mut app, LauncherState::ConnectInFlight);
            assert_eq!(city(&app), None);
            assert!(crests(&mut app).is_empty());
        }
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

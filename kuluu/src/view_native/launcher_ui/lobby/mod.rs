//! The reference lobby screens after sign-in: the title menu, the character
//! roster and the login confirmation. The baseline profile selects
//! [`LobbyPlugins`]; the enhanced profile keeps the compact character list.
//!
//! The observed layout and text are recorded in
//! `docs/lobby-roster-observations-20261122.json` and
//! `docs/lobby-session-paired-observations-20261128.json`.

mod creation;
pub(super) mod cues;
pub(super) mod cursor_row;
mod expansion_notice;
mod feature_icons;
pub(super) mod help_bar;
mod input;
mod login_confirm;
mod pad_config;
pub(super) mod question_box;
mod rename;
mod roster;
pub(super) mod text;
mod title_art;
mod title_config;
mod title_menu;
pub(super) mod warning_mark;
mod world_entry;

use bevy::app::{PluginGroup, PluginGroupBuilder};
use bevy::ui::Node;

pub(crate) use creation::CharacterCreationPlugin;
pub(crate) use expansion_notice::ExpansionNoticePlugin;
pub(crate) use login_confirm::LoginConfirmPlugin;
pub(crate) use pad_config::PadConfigPlugin;
pub(crate) use rename::RosterRenamePlugin;
#[cfg(test)]
pub(crate) use roster::draw_for_test as draw_roster_for_test;
pub(crate) use roster::{CharacterRosterPlugin, RosterReads};
pub(crate) use title_config::{LogoutDestination, TitleConfigPlugin, TitleSettings};
pub(crate) use title_menu::{TitleCursor, TitleMenuPlugin};
pub(crate) use world_entry::WorldEntryPlugin;

/// The baseline lobby. Each screen is its own plugin, so a profile can
/// replace one screen and keep the others.
pub(crate) struct LobbyPlugins;

impl PluginGroup for LobbyPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(LobbyContractsPlugin)
            .add(TitleMenuPlugin)
            .add(TitleConfigPlugin)
            .add(PadConfigPlugin)
            .add(CharacterRosterPlugin)
            .add(LoginConfirmPlugin)
            .add(RosterRenamePlugin)
            .add(CharacterCreationPlugin)
            .add(ExpansionNoticePlugin)
            .add(WorldEntryPlugin)
    }
}

/// The messages, resources and input order the lobby screens share.
pub(crate) struct LobbyContractsPlugin;

impl bevy::prelude::Plugin for LobbyContractsPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        use bevy::prelude::IntoScheduleConfigs;
        app.add_message::<LoginRequested>()
            .add_message::<LoginAfterRename>()
            .add_message::<RenameRequested>()
            .add_message::<PadConfigRequested>()
            .init_resource::<LobbyPromptOpen>()
            .init_resource::<RosterMode>()
            .configure_sets(
                bevy::prelude::Update,
                (
                    LobbyInputSet::Config.before(LobbyInputSet::ConfigPage),
                    LobbyInputSet::ConfigPage.before(LobbyInputSet::Screen),
                    LobbyInputSet::Screen.before(LobbyInputSet::Prompt),
                ),
            );
    }
}

/// A lobby screen: a full-window column whose last child is the help bar.
/// The bottom padding keeps the help bar above the launcher footer.
pub(super) fn screen_root() -> Node {
    Node {
        position_type: bevy::prelude::PositionType::Absolute,
        width: bevy::prelude::Val::Percent(100.0),
        height: bevy::prelude::Val::Percent(100.0),
        flex_direction: bevy::prelude::FlexDirection::Column,
        padding: bevy::prelude::UiRect::bottom(super::footer::FOOTER_RESERVED),
        ..Default::default()
    }
}

/// Present when a plugin draws the screen of `LauncherState::ConnectInFlight`,
/// so the plain progress panel stays away.
#[derive(bevy::prelude::Resource)]
pub(crate) struct OwnsConnectScreen;

/// While present, a successful login does not leave the launcher itself; the
/// screen that inserted it does, once it has finished. The connect task sets
/// `connected`.
#[derive(bevy::prelude::Resource, Default, Debug)]
pub(crate) struct WorldEntryHold {
    pub connected: bool,
}

/// The roster asks to log in with this character. The login confirmation
/// reads it and asks Yes or No; it alone submits the login.
#[derive(bevy::prelude::Message, Clone, Debug)]
pub(crate) struct LoginRequested(pub kuluu_session::lobby_client::CharSlot);

/// The server accepted this character's new name. The login confirmation
/// submits the login with no question, as the reference goes straight on.
#[derive(bevy::prelude::Message, Clone, Debug)]
pub(crate) struct LoginAfterRename(pub kuluu_session::lobby_client::CharSlot);

/// Present while the login that followed a rename runs. A failure there
/// leaves character select.
#[derive(bevy::prelude::Resource, Debug)]
pub(crate) struct SubmittedAfterRename;

/// The roster asks for a new name for this rename-required character. The
/// rename prompt reads it; the character cannot log in until it is renamed.
#[derive(bevy::prelude::Message, Clone, Debug)]
pub(crate) struct RenameRequested(pub kuluu_session::lobby_client::CharSlot);

/// True while a prompt over the roster takes the lobby keys. The roster
/// reads keys before the prompt, in [`LobbyInputSet`] order, and ignores them
/// while this is set, so one Enter never acts on both.
#[derive(bevy::prelude::Resource, Default, Debug)]
pub(crate) struct LobbyPromptOpen(pub bool);

/// Key-reading stages of the lobby screens.
#[derive(bevy::prelude::SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LobbyInputSet {
    /// The title Config window, which reads keys before the title menu.
    Config,
    /// A window the title Config window opens over itself.
    ConfigPage,
    Screen,
    Prompt,
}

/// Title Config asks for the button-assignment window.
#[derive(bevy::prelude::Message, Clone, Copy, Debug)]
pub(crate) struct PadConfigRequested;

/// Present while the button-assignment window is open. Title Config ignores keys meanwhile.
#[derive(bevy::prelude::Resource, Debug)]
pub(crate) struct PadConfigOpen;

/// What the roster does with Enter on an occupied slot. The title menu
/// chooses it before it opens the roster.
#[derive(bevy::prelude::Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum RosterMode {
    /// Ask to log in with the character.
    #[default]
    Play,
    /// Ask to delete the character.
    Delete,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::launcher_ui::{LauncherState, SignInLanding};
    use bevy::prelude::*;
    use bevy::state::app::StatesPlugin;

    fn lobby_app(group: PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            StatesPlugin,
            bevy::asset::AssetPlugin::default(),
        ))
        .init_asset::<Mesh>()
        .insert_state(crate::view_native::AppPhase::Launcher)
        .add_sub_state::<LauncherState>()
        .init_resource::<SignInLanding>()
        .add_message::<bevy::input::keyboard::KeyboardInput>()
        .add_message::<crate::view_native::gamepad_input::LauncherNav>()
        .add_plugins(group);
        app.update();
        app
    }

    /// The group lands sign-in on the title menu. A `--character` launch
    /// still lands on the roster, whose direct-mode pick skips the prompt.
    #[test]
    fn the_lobby_group_lands_sign_in_on_the_title_menu() {
        let app = lobby_app(LobbyPlugins.build());
        let landing = app.world().resource::<SignInLanding>();
        assert_eq!(landing.target(false), LauncherState::TitleMenu);
        assert_eq!(landing.target(true), LauncherState::CharList);
    }

    /// The roster and the title menu still build without the login prompt.
    #[test]
    fn the_login_prompt_can_be_disabled() {
        let app = lobby_app(LobbyPlugins.build().disable::<LoginConfirmPlugin>());
        assert!(app.world().contains_resource::<LobbyPromptOpen>());
    }
}

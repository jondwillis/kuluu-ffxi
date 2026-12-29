mod account_create;
mod agreement;
mod async_work;
mod brand;
mod change_password;
mod char_create;
mod char_create_preview;
pub(crate) mod char_list;
mod char_preview;
mod client_era_check;
mod client_job;
mod common;
mod dat_setup;
mod flow;
mod footer;
mod graphics;
pub(crate) mod lobby;
mod lobby_dialog;
mod lobby_reopen;
mod login;
mod refusal;
mod server_edit;
mod server_select;
mod server_version_check;
mod settings;
mod settings_mgmt;
mod steam_keyboard;
mod updater;

use std::sync::{Arc, Mutex};

use crate::launcher_store::{AuthFlavorKind, ServerProfile};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_session::auth_client::AuthClient;
use kuluu_session::lobby_client::LobbyClient;
use tokio::runtime::Handle as RtHandle;

use crate::launcher::{Defaults, Selection};

use super::AppPhase;
use flow::LauncherFlow;

pub(crate) fn apply_server_profile(commands: &mut Commands, profile: &ServerProfile) {
    let flavor = profile.flavor.auth_flavor();
    let auth = Arc::new(
        AuthClient::with_flavor_and_version(
            profile.host.clone(),
            profile.auth_port,
            flavor,
            profile.xiloader_version.as_deref(),
        )
        .with_saved_certificate_pin(profile.cert_sha256.as_deref()),
    );
    let lobby = Arc::new(LobbyClient::new(
        profile.host.clone(),
        profile.data_port,
        profile.view_port,
    ));
    commands.insert_resource(LauncherClients { auth, lobby });
    // A lobby handle belongs to the server that opened it, so anything left
    // over from the previous profile would be reused against a server that
    // never issued it. Switching profiles drops it.
    commands.insert_resource(OpenedLobby::default());
    lobby_reopen::cancel(commands);
    commands.insert_resource(ServerInfo {
        server: profile.host.clone(),
        profile_name: Some(profile.name.clone()),
    });
    let profile = profile.clone();
    commands.queue(move |world: &mut World| {
        world.get_resource_or_init::<LauncherFlow>().begin();
        let map_host_override = world
            .get_resource::<super::SessionPorts>()
            .and_then(|ports| ports.map_host_override.clone());
        world.insert_resource(super::SessionPorts::for_profile(
            &profile,
            map_host_override,
        ));
    });
}

fn sync_window_title(
    server: Res<ServerInfo>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if !server.is_changed() {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    let new_title = super::window_title(format!("kuluu - {}", server.display_label()));
    if window.title != new_title {
        window.title = new_title;
    }
}

#[derive(SubStates, Default, Debug, Clone, Eq, PartialEq, Hash)]
#[source(super::AppPhase = super::AppPhase::Launcher)]
pub(crate) enum LauncherState {
    DatSetup,

    ServerSelect,

    ServerEdit,

    Settings,

    Graphics,

    Config,

    ChangePassword,

    ChangePasswordInFlight,
    #[default]
    Login,

    CreateAccount,

    CreateAccountInFlight,

    CreateAccountError,
    AuthInFlight,
    /// The user agreement, once per launch after the first sign-in.
    Agreement,
    /// The baseline lobby's title menu, between sign-in and the roster.
    TitleMenu,
    CharList,

    CharCreate,
    /// `Register "<name>"` / `and begin play?`, Yes or No.
    CharCreateConfirm,

    CharCreateInFlight,

    CharCreateError,

    CharDeleteConfirm,
    CharDeleteInFlight,
    ConnectInFlight,
    /// An OK notice after the roster is fetched again.
    LobbyNotice,
    /// The File Slot picker for a settings save or load.
    SettingsSlots,
    /// Yes or No before a settings save, load or reset.
    SettingsConfirm,
    /// The OK notice of a Settings Management result, over the character list.
    SettingsNotice,
    LoginError,

    Done,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum CharCreateField {
    #[default]
    Name,
    Race,
    Job,
    Nation,
    Face,
    Hair,
    Size,
    SkipIntroCs,
}

#[allow(dead_code)]
impl CharCreateField {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Name => Self::Race,
            Self::Race => Self::Job,
            Self::Job => Self::Nation,
            Self::Nation => Self::Face,
            Self::Face => Self::Hair,
            Self::Hair => Self::Size,
            Self::Size => Self::SkipIntroCs,
            Self::SkipIntroCs => Self::Name,
        }
    }
    pub(crate) fn prev(self) -> Self {
        match self {
            Self::Name => Self::SkipIntroCs,
            Self::Race => Self::Name,
            Self::Job => Self::Race,
            Self::Nation => Self::Job,
            Self::Face => Self::Nation,
            Self::Hair => Self::Face,
            Self::Size => Self::Hair,
            Self::SkipIntroCs => Self::Size,
        }
    }
}

#[derive(Resource)]
pub(crate) struct CharCreateForm {
    pub name: String,
    pub race: u8,
    pub job: u8,
    pub nation: u8,
    pub face: u8,
    pub size: u8,
    /// The chosen world's name; empty leaves the choice to the server.
    pub world_name: String,
    /// The Gold World Pass; empty sends none.
    pub gold_world_pass: String,
    /// Skip the opening new-character cutscene. A Kuluu port addition, off by
    /// default so the request matches the reference's.
    pub skip_intro_cs: bool,
    #[allow(dead_code)]
    pub focus: CharCreateField,
}

impl Default for CharCreateForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            race: 1,
            job: 1,
            nation: 0,
            face: 0,
            size: 1,
            world_name: String::new(),
            gold_world_pass: String::new(),
            skip_intro_cs: false,
            focus: CharCreateField::default(),
        }
    }
}

impl CharCreateForm {
    pub(crate) fn clear_world_and_pass(&mut self) {
        self.world_name.clear();
        self.gold_world_pass.clear();
    }

    pub fn validation_msg(&self) -> Option<String> {
        if self.name.is_empty() {
            return Some("Enter a name (3-15 letters, A-Z only).".into());
        }
        if self.name.len() < 3 {
            return Some("Name is too short (minimum 3 letters).".into());
        }
        if self.name.len() > 15 {
            return Some("Name is too long (maximum 15 letters).".into());
        }
        if !self.name.chars().all(|c| c.is_ascii_alphabetic()) {
            return Some("Letters only - server rejects digits and punctuation.".into());
        }
        None
    }

    // The `face` byte combines face index (`face / 2`, shown as Face 1-8) and hair
    // (`face % 2`, A/B). LSB caps creation at 15 = "Face 8B"
    // (vendor/server/src/login/login_helpers.cpp). `field_selection`/`set_field`
    // centralize that split so the button rows and `cycle_focused` stay consistent.
    pub(crate) fn field_selection(&self, field: CharCreateField) -> u8 {
        match field {
            CharCreateField::Name => 0,
            CharCreateField::Race => self.race,
            CharCreateField::Job => self.job,
            CharCreateField::Nation => self.nation,
            CharCreateField::Face => self.face / 2,
            CharCreateField::Hair => self.face % 2,
            CharCreateField::Size => self.size,
            CharCreateField::SkipIntroCs => u8::from(self.skip_intro_cs),
        }
    }

    pub(crate) fn set_field(&mut self, field: CharCreateField, value: u8) {
        match field {
            CharCreateField::Name => {}
            CharCreateField::Race => self.race = value,
            CharCreateField::Job => self.job = value,
            CharCreateField::Nation => self.nation = value,
            CharCreateField::Face => self.face = value * 2 + (self.face % 2),
            CharCreateField::Hair => self.face = (self.face / 2) * 2 + value,
            CharCreateField::Size => self.size = value,
            CharCreateField::SkipIntroCs => self.skip_intro_cs = value != 0,
        }
    }

    #[allow(dead_code)]
    pub fn cycle_focused(&mut self, delta: i32) {
        let table: &[(u8, &str)] = match self.focus {
            CharCreateField::Name => return,
            CharCreateField::Race => char_create::RACES,
            CharCreateField::Job => char_create::JOBS,
            CharCreateField::Nation => char_create::NATIONS,
            CharCreateField::Face => char_create::FACES,
            CharCreateField::Hair => char_create::HAIRS,
            CharCreateField::Size => char_create::SIZES,
            CharCreateField::SkipIntroCs => char_create::SKIP_OPTIONS,
        };
        let next = cycle_table(table, self.field_selection(self.focus), delta);
        self.set_field(self.focus, next);
    }
}

#[allow(dead_code)]
fn cycle_table(table: &[(u8, &str)], current: u8, delta: i32) -> u8 {
    let idx = table.iter().position(|(v, _)| *v == current).unwrap_or(0) as i32;
    let n = table.len() as i32;
    let next = (idx + delta).rem_euclid(n) as usize;
    table[next].0
}

#[derive(Resource, Default)]
pub(crate) struct CharCreateError(pub String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum LoginField {
    #[default]
    User,
    Password,
    PolId,
    PolPassword,
}

#[derive(Resource, Default)]
pub(crate) struct LoginForm {
    pub user: String,
    pub pass: String,
    pub focus: LoginField,

    pub remember_password: bool,

    /// A PlayOnline account carries two identities and the handshake uses
    /// both, so `user`/`pass` hold the Square Enix pair and these hold the
    /// PlayOnline pair. Both are empty for every other auth flavor.
    pub pol_id: String,
    pub pol_pass: String,
}

impl LoginForm {
    /// Whether the form has everything the flavor's login needs. A PlayOnline
    /// account's Square Enix id is optional, exactly as the Viewer treats it,
    /// but both passwords and the PlayOnline id are not.
    pub fn is_complete(&self, playonline: bool) -> bool {
        if self.pass.is_empty() {
            return false;
        }
        if !playonline {
            return !self.user.is_empty();
        }
        !self.pol_id.is_empty() && !self.pol_pass.is_empty()
    }

    /// The identifier a saved account is keyed on: whichever of the flavor's
    /// identities always exists.
    pub fn account_key(&self, playonline: bool) -> &str {
        if playonline {
            &self.pol_id
        } else {
            &self.user
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum ServerEditField {
    #[default]
    Name,
    Host,
    AuthPort,
    DataPort,
    ViewPort,
    Flavor,
    XiloaderVersion,
    VersionCheckUrl,
    ClientVer,
    VerLock,
    PreferredClient,
}

#[allow(dead_code)]
impl ServerEditField {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Name => Self::Host,
            Self::Host => Self::AuthPort,
            Self::AuthPort => Self::DataPort,
            Self::DataPort => Self::ViewPort,
            Self::ViewPort => Self::Flavor,
            Self::Flavor => Self::XiloaderVersion,
            Self::XiloaderVersion => Self::VersionCheckUrl,
            Self::VersionCheckUrl => Self::ClientVer,
            Self::ClientVer => Self::VerLock,
            Self::VerLock => Self::PreferredClient,
            Self::PreferredClient => Self::Name,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct ServerSelectForm {
    pub selected: Option<String>,
}

#[derive(Resource, Default)]
pub(crate) struct ServerSelectCursor(pub usize);

#[derive(Resource)]
pub(crate) struct ServerEditForm {
    pub name: String,
    pub host: String,
    pub auth_port: String,
    pub data_port: String,
    pub view_port: String,
    pub flavor: crate::launcher_store::AuthFlavorKind,

    pub xiloader_version: String,
    pub version_check_url: String,
    pub client_ver: String,
    pub ver_lock: Option<u8>,
    pub preferred_client: Option<String>,
    pub show_advanced: bool,
    #[allow(dead_code)]
    pub focus: ServerEditField,
    pub editing_index: Option<usize>,
    pub error: String,
}

impl Default for ServerEditForm {
    fn default() -> Self {
        Self::from_profile(&crate::launcher_store::ServerProfile::lsb_defaults("", ""))
    }
}

impl ServerEditForm {
    pub fn from_profile(p: &crate::launcher_store::ServerProfile) -> Self {
        let lsb = crate::launcher_store::ServerProfile::lsb_defaults(&p.name, &p.host);
        let show_advanced = p.auth_port != lsb.auth_port
            || p.data_port != lsb.data_port
            || p.view_port != lsb.view_port
            || p.flavor != lsb.flavor
            || p.xiloader_version.is_some()
            || p.version_check_url.is_some()
            || p.client_ver.is_some()
            || p.ver_lock.is_some()
            || p.preferred_client.is_some();
        Self {
            name: p.name.clone(),
            host: p.host.clone(),
            auth_port: p.auth_port.to_string(),
            data_port: p.data_port.to_string(),
            view_port: p.view_port.to_string(),
            flavor: p.flavor,
            xiloader_version: p.xiloader_version.clone().unwrap_or_default(),
            version_check_url: p.version_check_url.clone().unwrap_or_default(),
            client_ver: p.client_ver.clone().unwrap_or_default(),
            ver_lock: p.ver_lock,
            preferred_client: p.preferred_client.clone(),
            show_advanced,
            focus: ServerEditField::default(),
            editing_index: None,
            error: String::new(),
        }
    }

    pub fn select_flavor(&mut self, flavor: AuthFlavorKind) {
        if self.flavor == flavor {
            return;
        }
        self.flavor = flavor;
        self.xiloader_version = match flavor {
            AuthFlavorKind::Binary => crate::launcher_store::LEGACY_LSB_XILOADER_VERSION.into(),
            _ => String::new(),
        };
        self.error.clear();
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum ChangePasswordField {
    #[default]
    Old,
    New,
    Confirm,
}

#[allow(dead_code)]
impl ChangePasswordField {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Old => Self::New,
            Self::New => Self::Confirm,
            Self::Confirm => Self::Old,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct ChangePasswordForm {
    pub old: String,
    pub new_pw: String,
    pub confirm: String,
    #[allow(dead_code)]
    pub focus: ChangePasswordField,
    pub error: String,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum CreateAccountField {
    #[default]
    User,
    Password,
    PasswordConfirm,
}

#[allow(dead_code)]
impl CreateAccountField {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::User => Self::Password,
            Self::Password => Self::PasswordConfirm,
            Self::PasswordConfirm => Self::User,
        }
    }
    pub(crate) fn prev(self) -> Self {
        match self {
            Self::User => Self::PasswordConfirm,
            Self::Password => Self::User,
            Self::PasswordConfirm => Self::Password,
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct CreateAccountForm {
    pub user: String,
    pub pass: String,
    pub pass_confirm: String,
    #[allow(dead_code)]
    pub focus: CreateAccountField,
}

impl CreateAccountForm {
    pub fn validation_msg(&self) -> Option<String> {
        if self.user.is_empty() {
            return Some("Enter a username.".into());
        }
        if self.pass.is_empty() {
            return Some("Enter a password.".into());
        }
        if self.pass_confirm.is_empty() {
            return Some("Re-enter the password to confirm.".into());
        }
        if self.pass != self.pass_confirm {
            return Some("Passwords don't match.".into());
        }
        None
    }
}

#[derive(Resource, Default)]
pub(crate) struct CreateAccountErrorMsg(pub String);

#[derive(Resource, Default)]
pub(crate) struct LoginErrorMsg(pub String);

/// Replaces the error panel's heading, and its button reads "OK". A lobby
/// refusal sets it to the "Error code: FFXI-<n>" line.
#[derive(Resource, Default)]
pub(crate) struct LoginErrorHeading(pub Option<String>);

/// A second lobby box that waits behind the one on screen.
#[derive(Resource)]
pub(crate) struct FollowingRefusal {
    next: Option<refusal::RefusalNotice>,
    /// The box on screen was dismissed.
    due: bool,
}

impl FollowingRefusal {
    fn new(next: refusal::RefusalNotice) -> Self {
        Self {
            next: Some(next),
            due: false,
        }
    }

    /// Takes the dismissal of the box on screen, when another waits.
    fn dismiss(&mut self) -> bool {
        self.due = self.next.is_some();
        self.due
    }

    fn take_due(&mut self) -> Option<refusal::RefusalNotice> {
        if !std::mem::take(&mut self.due) {
            return None;
        }
        self.next.take()
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LoginErrorReturn {
    #[default]
    Login,
    CharList,
    /// A lobby refusal at the select step: the title menu, cursor on
    /// Select Character, where the reference lands.
    TitleMenu,
}

#[derive(Resource, Clone)]
pub(crate) struct RuntimeHandle(pub RtHandle);

#[derive(Resource, Clone)]
pub(crate) struct ServerInfo {
    pub server: String,

    pub profile_name: Option<String>,
}

impl ServerInfo {
    pub fn display_label(&self) -> String {
        self.profile_name
            .clone()
            .unwrap_or_else(|| self.server.clone())
    }
}

#[derive(Resource, Clone)]
pub(crate) struct LauncherClients {
    pub auth: Arc<AuthClient>,
    pub lobby: Arc<LobbyClient>,
}

#[derive(Default)]
pub(crate) struct OpenedLobbyInner {
    pub handle: Option<kuluu_session::lobby_client::LobbyHandle>,
    pub auth: Option<kuluu_session::auth_client::AuthSession>,
}

impl OpenedLobbyInner {
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.handle.is_none() && self.auth.is_none()
    }
}

#[derive(Resource, Default)]
pub(crate) struct OpenedLobby(pub Mutex<OpenedLobbyInner>);

#[derive(Resource, Clone, Default)]
pub(crate) struct Credentials {
    pub user: String,
    pub pass: String,
    /// The PlayOnline identity, for the flavor that authenticates two.
    pub pol_id: String,
    pub pol_pass: String,
}

#[derive(Resource, Default)]
pub(crate) struct CharListData(pub Vec<kuluu_session::lobby_client::CharSlot>);

#[derive(Resource, Default)]
pub(crate) struct SelectedChar(pub Option<kuluu_session::lobby_client::CharSlot>);

#[derive(Resource, Default)]
pub(crate) struct PendingConnect(pub Option<Selection>);

/// The plain "Selecting" panel: only where no screen plugin covers the login
/// wait, which a direct character launch skips.
fn plain_connect_panel(
    owned: Option<Res<lobby::OwnsConnectScreen>>,
    direct: Option<Res<DirectModeAutostart>>,
) -> bool {
    owned.is_none() || direct.is_some()
}

fn populate_self_appearance(
    sel: Res<SelectedChar>,
    mut appearance: ResMut<kuluu_render::scene::SelfAppearance>,
) {
    use kuluu_snapshot::EntityLook;
    let Some(slot) = sel.0.as_ref() else {
        appearance.look = None;
        return;
    };
    if slot.race == 0 {
        appearance.look = None;
        return;
    }
    appearance.look = Some(EntityLook::Equipped {
        face: slot.face,
        race: slot.race,
        head: slot.head,
        body: slot.body,
        hands: slot.hands,
        legs: slot.legs,
        feet: slot.feet,
        main: slot.main,
        sub: slot.sub,
        ranged: slot.ranged,
    });
    tracing::info!(
        char_id = slot.char_id,
        race = slot.race,
        face = slot.face,
        "self appearance: cached launcher slot for in-game look_resolver"
    );
}

#[derive(Resource, Default)]
pub(crate) struct DefaultCharName(pub Option<String>);

#[derive(Resource)]
pub(crate) struct DirectModeAutostart;

/// The enhanced profile's screens after sign-in: the compact character list
/// and the one-page creation form.
pub(crate) struct CompactLauncherPlugins;

impl PluginGroup for CompactLauncherPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(char_list::CompactCharListPlugin)
            .add(char_create::CompactCharCreatePlugin)
    }
}

/// The screen a completed sign-in opens. The compact launcher keeps the
/// character list; the baseline lobby sets the title menu.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignInLanding(pub LauncherState);

impl Default for SignInLanding {
    fn default() -> Self {
        Self(LauncherState::CharList)
    }
}

impl SignInLanding {
    /// A `--character` launch goes straight to the character list, where it
    /// enters the world without the title menu or a prompt.
    pub(crate) fn target(&self, direct: bool) -> LauncherState {
        if direct {
            LauncherState::CharList
        } else {
            self.0.clone()
        }
    }
}

/// The screen the next sign-in opens after a `/logout`, chosen by the title
/// Config Logout Destination. It replaces the sign-in landing until the next
/// fresh login.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub(crate) struct LogoutLanding(pub LauncherState);

/// The sign-in landing as a system parameter, so each screen that ends
/// sign-in reads one rule.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct SignInRoute<'w> {
    landing: Res<'w, SignInLanding>,
    after_logout: Option<Res<'w, LogoutLanding>>,
    direct: Option<Res<'w, DirectModeAutostart>>,
}

impl SignInRoute<'_> {
    pub(crate) fn landing(&self) -> LauncherState {
        match &self.after_logout {
            Some(logout) if self.direct.is_none() => logout.0.clone(),
            _ => self.landing.target(self.direct.is_some()),
        }
    }
}

#[derive(Resource)]
pub(crate) struct CliOverridesPresent;

#[derive(Resource)]
pub(crate) struct DatGateDone;

/// Where the install screen returns to; `None` means it is the startup gate
/// and continues to Login.
#[derive(Resource, Default)]
pub(crate) struct DatSetupReturn(pub Option<LauncherState>);

/// Where the graphics screen returns to when another screen opened it; `None`
/// returns to the server list.
#[derive(Resource, Default)]
pub(crate) struct GraphicsReturn(pub Option<LauncherState>);

#[derive(Component)]
pub(crate) struct LauncherCamera;

/// Registers the launcher's screens, resources, and systems.
///
/// One pad-driven focus model for every launcher screen: the producer in
/// `gamepad_input` writes `LauncherNav` earlier in the same `Update`, so the
/// ring moves on the frame the pad was read.
/// Adds the screens after sign-in: the reference lobby on the baseline
/// profile, the compact character list otherwise. Call it after
/// [`register`], whose default sign-in landing the baseline lobby replaces.
pub(crate) fn add_lobby_screens(app: &mut App, baseline: bool) {
    if baseline {
        app.add_plugins(lobby::LobbyPlugins);
    } else {
        app.add_plugins(CompactLauncherPlugins);
    }
}

pub(crate) fn register(
    app: &mut App,
    server: &str,
    auth: Arc<AuthClient>,
    lobby: Arc<LobbyClient>,
    defaults: Defaults,
    runtime: RtHandle,
) {
    let mut form = LoginForm::default();
    if let Some(u) = defaults.user {
        form.user = u;
    }
    if let Some(p) = defaults.password {
        form.pass = p;
    }

    app.add_sub_state::<LauncherState>()
        .add_plugins((
            agreement::AgreementPlugin,
            lobby_dialog::LobbyDialogPlugin,
            settings_mgmt::SettingsManagementPlugin,
        ))
        .insert_resource(form)
        .insert_resource(login::LoginUiDirty::default())
        .insert_resource(LoginErrorMsg::default())
        .insert_resource(LoginErrorHeading::default())
        .insert_resource(LoginErrorReturn::default())
        .insert_resource(RuntimeHandle(runtime.clone()))
        .insert_resource(ServerInfo {
            server: server.to_string(),
            profile_name: None,
        })
        .insert_resource(LauncherClients { auth, lobby })
        .init_resource::<LauncherFlow>()
        .insert_resource(OpenedLobby::default())
        .insert_resource(Credentials::default())
        .insert_resource(CharListData::default())
        .insert_resource(SelectedChar::default())
        .insert_resource(PendingConnect::default())
        .insert_resource(CharCreateForm::default())
        .insert_resource(CharCreateError::default())
        .insert_resource(CreateAccountForm::default())
        .insert_resource(CreateAccountErrorMsg::default())
        .insert_resource(ServerSelectForm::default())
        .insert_resource(ServerSelectCursor::default())
        .insert_resource(server_select::PendingServerDelete::default())
        .insert_resource(ServerEditForm::default())
        .insert_resource(settings::SettingsForm::default())
        .insert_resource(settings::SettingsUiDirty::default())
        .insert_resource(dat_setup::DatSetupForm::default())
        .insert_resource(dat_setup::DatSetupUiDirty::default())
        .insert_resource(DatSetupReturn::default())
        .insert_resource(GraphicsReturn::default())
        .insert_resource(ChangePasswordForm::default())
        .insert_resource(DefaultCharName(defaults.char_name));

    app.add_systems(OnEnter(AppPhase::Launcher), spawn_launcher_camera)
        .add_systems(OnExit(AppPhase::Launcher), despawn_launcher_camera);

    app.add_systems(
        Update,
        (
            sync_window_title,
            common::update_server_chips,
            common::scroll_region_wheel_system,
            common::update_panel_scrollbar_visibility,
        )
            .run_if(in_state(AppPhase::Launcher)),
    );

    app.add_observer(common::on_pointer_press);

    app.add_message::<super::gamepad_input::LauncherNav>()
        .add_message::<steam_keyboard::OskRequest>()
        .init_resource::<super::gamepad_input::LauncherNavRepeat>()
        .init_resource::<common::LauncherFocusMode>()
        .add_systems(
            Update,
            (
                common::reconcile_focus_system,
                common::focus_default_target_system,
                common::launcher_focus_nav_system,
                common::armed_delete_cue_system,
                steam_keyboard::osk_system,
                common::launcher_page_scroll_system,
                common::scroll_focus_into_view_system,
                common::log_focus_changes_system,
            )
                .chain()
                .after(super::gamepad_input::gamepad_launcher_nav_system)
                .run_if(in_state(AppPhase::Launcher)),
        )
        .add_systems(
            First,
            common::drop_keys_leaving_screen_system.run_if(in_state(AppPhase::Launcher)),
        )
        .add_systems(
            OnExit(AppPhase::Launcher),
            (
                common::drain_focus_mode,
                super::gamepad_input::drain_launcher_nav,
            ),
        );

    app.add_systems(
        OnEnter(AppPhase::Launcher),
        (restore_login_error_on_reentry, resume_sign_in).chain(),
    );

    app.add_systems(
        OnEnter(LauncherState::Login),
        (begin_sign_in_flow, decide_initial_screen)
            .chain()
            .before(login::spawn_login_ui),
    );
    app.add_systems(
        Update,
        async_work::poll_keyring_prefill.run_if(in_state(LauncherState::Login)),
    );
    app.add_systems(
        OnExit(LauncherState::Login),
        async_work::drop_keyring_prefill,
    );

    app.add_systems(
        OnEnter(LauncherState::ServerSelect),
        server_select::spawn_ui,
    )
    .add_systems(
        OnExit(LauncherState::ServerSelect),
        server_select::despawn_ui,
    )
    .add_systems(
        Update,
        server_select::keyboard_input_system.run_if(in_state(LauncherState::ServerSelect)),
    );

    app.insert_resource(server_edit::ServerEditUiDirty(false))
        .add_systems(OnEnter(LauncherState::ServerEdit), server_edit::spawn_ui)
        .add_systems(OnExit(LauncherState::ServerEdit), server_edit::despawn_ui)
        .add_systems(
            Update,
            (
                server_edit::keyboard_input_system,
                server_edit::rebuild_ui_system,
                server_edit::redraw_system,
            )
                .chain()
                .run_if(in_state(LauncherState::ServerEdit)),
        );

    app.add_systems(
        OnEnter(LauncherState::DatSetup),
        (dat_setup::enter_prefill, dat_setup::spawn_ui).chain(),
    )
    .add_systems(OnExit(LauncherState::DatSetup), dat_setup::despawn_ui)
    .add_systems(
        Update,
        (
            dat_setup::keyboard_input_system,
            client_job::poll_system,
            dat_setup::rebuild_ui_system,
        )
            .chain()
            .run_if(in_state(LauncherState::DatSetup)),
    );

    app.add_systems(
        OnEnter(LauncherState::Settings),
        (settings::load_settings_form, settings::spawn_ui).chain(),
    )
    .add_systems(OnExit(LauncherState::Settings), settings::despawn_ui)
    .add_systems(
        Update,
        (
            settings::keyboard_input_system,
            settings::rebuild_settings_ui_system,
        )
            .run_if(in_state(LauncherState::Settings)),
    );

    app.init_resource::<graphics::GraphicsAdvancedOpen>()
        .init_resource::<graphics::GraphicsDlssOpen>()
        .add_systems(OnEnter(LauncherState::Graphics), graphics::spawn_ui)
        .add_systems(OnExit(LauncherState::Graphics), graphics::despawn_ui)
        .add_systems(
            Update,
            (
                graphics::keyboard_input_system,
                graphics::redraw_graphics_system,
                graphics::redraw_advanced_visibility,
                graphics::redraw_dlss_visibility,
                graphics::update_scrollbar_visibility,
            )
                .run_if(in_state(LauncherState::Graphics)),
        );

    app.add_systems(OnEnter(LauncherState::Config), graphics::spawn_config_ui)
        .add_systems(OnExit(LauncherState::Config), graphics::despawn_ui)
        .add_systems(
            Update,
            (
                graphics::keyboard_input_system,
                graphics::redraw_graphics_system,
            )
                .run_if(in_state(LauncherState::Config)),
        );

    app.add_systems(
        OnEnter(LauncherState::ChangePassword),
        change_password::spawn_ui,
    )
    .add_systems(
        OnExit(LauncherState::ChangePassword),
        change_password::despawn_ui,
    )
    .add_systems(
        Update,
        (
            change_password::keyboard_input_system,
            change_password::redraw_system,
        )
            .run_if(in_state(LauncherState::ChangePassword)),
    );

    app.add_systems(
        OnEnter(LauncherState::ChangePasswordInFlight),
        (
            async_work::spawn_change_password_task,
            async_work::spawn_change_password_ui,
        ),
    )
    .add_systems(
        OnExit(LauncherState::ChangePasswordInFlight),
        async_work::despawn_change_password_ui,
    )
    .add_systems(
        Update,
        async_work::poll_change_password_system
            .run_if(in_state(LauncherState::ChangePasswordInFlight)),
    );

    app.add_systems(OnEnter(LauncherState::Login), login::spawn_login_ui)
        .add_systems(OnExit(LauncherState::Login), login::despawn_login_ui)
        .add_systems(
            Update,
            (
                direct_mode_login_autostart,
                login::keyboard_input_system,
                login::redraw_login_form_system,
                login::mark_dirty_on_version_change.before(login::rebuild_login_ui_system),
                login::rebuild_login_ui_system,
            )
                .run_if(in_state(LauncherState::Login)),
        );

    app.add_systems(
        Update,
        login::arrow_nav_system.run_if(in_state(LauncherState::Login)),
    );

    app.add_systems(
        OnEnter(LauncherState::AuthInFlight),
        (async_work::spawn_auth_task, async_work::spawn_auth_ui),
    )
    .add_systems(
        OnExit(LauncherState::AuthInFlight),
        async_work::despawn_auth_ui,
    )
    .add_systems(
        Update,
        (async_work::drive_auth_ui, async_work::poll_auth_system)
            .run_if(in_state(LauncherState::AuthInFlight)),
    );

    // The roster screen itself comes from the profile's group: the compact
    // list or the baseline lobby. The character models are shared.
    app.init_resource::<SignInLanding>()
        .add_systems(
            OnEnter(LauncherState::CharList),
            char_preview::spawn_preview,
        )
        .add_systems(
            OnExit(LauncherState::CharList),
            char_preview::despawn_preview_unless_prompting,
        )
        // A deletion's notice stands over the roster scene and its models.
        .add_systems(
            OnEnter(LauncherState::LobbyNotice),
            char_preview::spawn_preview.run_if(resource_exists::<char_list::DeleteReturn>),
        )
        .add_systems(
            OnEnter(LauncherState::CharList),
            char_list::end_delete_return,
        )
        .add_systems(
            OnEnter(LauncherState::LoginError),
            char_list::end_delete_return,
        )
        .add_systems(OnEnter(LauncherState::Login), char_list::end_delete_return)
        .add_systems(
            OnEnter(LauncherState::TitleMenu),
            char_list::end_delete_return,
        )
        .add_systems(
            OnExit(LauncherState::CharDeleteConfirm),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsSlots),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsConfirm),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            OnExit(LauncherState::SettingsNotice),
            char_preview::despawn_preview_after_prompt,
        )
        .add_systems(
            Update,
            direct_mode_charlist_autoselect.run_if(in_state(LauncherState::CharList)),
        );

    app.add_systems(
        Update,
        (
            char_preview::poll_pending_preview,
            char_preview::drive_preview_pose,
            kuluu_render::ffxi_actor_render::tick_ffxi_render_actors,
            char_preview::seat_actors,
        )
            .chain()
            .run_if(char_preview::roster_scene_shown),
    );

    app.add_systems(
        OnEnter(LauncherState::ConnectInFlight),
        (
            populate_self_appearance,
            async_work::spawn_connect_task,
            async_work::spawn_connect_ui.run_if(plain_connect_panel),
        ),
    )
    .add_systems(
        OnExit(LauncherState::ConnectInFlight),
        async_work::despawn_connect_ui,
    )
    .add_systems(
        Update,
        async_work::poll_connect_system.run_if(in_state(LauncherState::ConnectInFlight)),
    );
    app.add_systems(Update, (lobby_reopen::start, lobby_reopen::poll));

    app.add_systems(
        OnEnter(LauncherState::LoginError),
        (login::spawn_error_ui, clear_direct_mode_on_error),
    )
    .add_systems(
        OnExit(LauncherState::LoginError),
        (login::despawn_error_ui, reset_login_error_return),
    )
    .add_systems(
        Update,
        (
            login::error_keyboard_system,
            async_work::show_following_refusal,
        )
            .chain()
            .run_if(in_state(LauncherState::LoginError)),
    );

    brand::register(app);
    footer::register(app);

    updater::register(app);
    server_version_check::register(app);
    client_era_check::register(app);

    app.add_systems(
        OnEnter(LauncherState::CharCreateInFlight),
        (
            async_work::spawn_char_create_task,
            async_work::spawn_char_create_ui,
        ),
    )
    .add_systems(
        OnExit(LauncherState::CharCreateInFlight),
        async_work::despawn_char_create_ui,
    )
    .add_systems(
        Update,
        (
            async_work::drive_char_create_ui,
            async_work::poll_char_create_system,
        )
            .chain()
            .run_if(in_state(LauncherState::CharCreateInFlight)),
    );

    app.add_systems(
        OnEnter(LauncherState::CharDeleteConfirm),
        char_list::spawn_delete_confirm_ui,
    )
    .add_systems(
        OnExit(LauncherState::CharDeleteConfirm),
        char_list::despawn_delete_confirm_ui,
    )
    .add_systems(
        Update,
        (
            char_list::delete_stage_ui_system,
            char_list::delete_countdown_system,
            (
                char_list::delete_confirm_keyboard_system,
                lobby_dialog::light_focused_answer,
            )
                .chain(),
        )
            .run_if(in_state(LauncherState::CharDeleteConfirm)),
    );

    app.add_systems(
        OnEnter(LauncherState::CharDeleteInFlight),
        (
            async_work::spawn_char_delete_task,
            async_work::spawn_char_delete_ui,
        ),
    )
    .add_systems(
        OnExit(LauncherState::CharDeleteInFlight),
        async_work::despawn_char_delete_ui,
    )
    .add_systems(
        Update,
        async_work::poll_char_delete_system.run_if(in_state(LauncherState::CharDeleteInFlight)),
    );

    app.add_systems(
        OnEnter(LauncherState::CharCreateError),
        char_create::spawn_error_ui,
    )
    .add_systems(
        OnExit(LauncherState::CharCreateError),
        char_create::despawn_error_ui,
    )
    .add_systems(
        Update,
        char_create::error_keyboard_system.run_if(in_state(LauncherState::CharCreateError)),
    );

    app.add_systems(
        OnEnter(LauncherState::CreateAccount),
        account_create::spawn_ui,
    )
    .add_systems(
        OnExit(LauncherState::CreateAccount),
        account_create::despawn_ui,
    )
    .add_systems(
        Update,
        (
            account_create::keyboard_input_system,
            account_create::redraw_form_system,
        )
            .run_if(in_state(LauncherState::CreateAccount)),
    );

    app.add_systems(
        OnEnter(LauncherState::CreateAccountInFlight),
        (
            async_work::spawn_account_create_task,
            async_work::spawn_account_create_ui,
        ),
    )
    .add_systems(
        OnExit(LauncherState::CreateAccountInFlight),
        async_work::despawn_account_create_ui,
    )
    .add_systems(
        Update,
        async_work::poll_account_create_system
            .run_if(in_state(LauncherState::CreateAccountInFlight)),
    );

    app.add_systems(
        OnEnter(LauncherState::CreateAccountError),
        account_create::spawn_error_ui,
    )
    .add_systems(
        OnExit(LauncherState::CreateAccountError),
        account_create::despawn_error_ui,
    )
    .add_systems(
        Update,
        account_create::error_keyboard_system.run_if(in_state(LauncherState::CreateAccountError)),
    );

    app.add_systems(OnEnter(LauncherState::Done), advance_to_connecting);
}

fn spawn_launcher_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        super::launcher_backdrop::overlay_camera(0),
        LauncherCamera,
    ));
}

fn despawn_launcher_camera(mut commands: Commands, q: Query<Entity, With<LauncherCamera>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

fn advance_to_connecting(mut next_phase: ResMut<NextState<AppPhase>>) {
    next_phase.set(AppPhase::Connecting);
}

fn reset_login_error_return(
    mut ret: ResMut<LoginErrorReturn>,
    mut heading: ResMut<LoginErrorHeading>,
) {
    *ret = LoginErrorReturn::Login;
    heading.0 = None;
}

fn restore_login_error_on_reentry(
    err: Res<LoginErrorMsg>,
    mut ret: ResMut<LoginErrorReturn>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    if !err.0.is_empty() {
        *ret = LoginErrorReturn::Login;
        next.set(LauncherState::LoginError);
    }
}

/// After a clean `/logout` or a lost connection, bounce through `AuthInFlight`
/// so the user lands past the sign-in form. It takes the sign-in the lobby
/// client kept; the stored credentials are for when the server no longer
/// honours it. Any other way back to the launcher with an error drops it.
fn resume_sign_in(
    mut commands: Commands,
    resume: Option<Res<super::logout_flow::ResumeSignIn>>,
    err: Res<LoginErrorMsg>,
    creds: Res<Credentials>,
    mut form: ResMut<LoginForm>,
    mut next: ResMut<NextState<LauncherState>>,
    title_settings: Option<Res<lobby::TitleSettings>>,
    clients: Option<Res<LauncherClients>>,
) {
    let forget_login = || {
        if let Some(clients) = &clients {
            clients.lobby.forget_login();
        }
    };
    let Some(resume) = resume else {
        if !err.0.is_empty() {
            forget_login();
        }
        return;
    };
    commands.remove_resource::<super::logout_flow::ResumeSignIn>();
    let destination = title_settings
        .filter(|_| *resume == super::logout_flow::ResumeSignIn::AfterLogout)
        .map(|settings| settings.logout_destination());
    match destination {
        Some(lobby::LogoutDestination::SelectCharacter) => {
            commands.insert_resource(LogoutLanding(LauncherState::CharList));
            commands.insert_resource(lobby::RosterMode::Play);
        }
        _ => commands.remove_resource::<LogoutLanding>(),
    }
    if !err.0.is_empty() || creds.user.is_empty() || creds.pass.is_empty() {
        forget_login();
        return;
    }
    commands.insert_resource(lobby_reopen::ResumeKeptSignIn);
    form.user = creds.user.clone();
    form.pass = creds.pass.clone();
    next.set(LauncherState::AuthInFlight);
}

/// The sign-in form drops whatever the screens before it still wait for.
fn begin_sign_in_flow(mut flow: ResMut<LauncherFlow>) {
    flow.begin();
}

fn decide_initial_screen(
    mut commands: Commands,
    overrides: Option<Res<CliOverridesPresent>>,
    gate_done: Option<Res<DatGateDone>>,
    err: Res<LoginErrorMsg>,
    rt: Res<RuntimeHandle>,
    mut form: ResMut<LoginForm>,
    mut server_form: ResMut<ServerSelectForm>,
    mut server_info: ResMut<ServerInfo>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    if !err.0.is_empty() {
        return;
    }

    // No reachable DAT install -> gate to DatSetup before login, else names
    // render as "?" and no geometry loads. Direct-mode keeps its --require-dat
    // path and is left to autostart.
    if gate_done.is_none()
        && overrides.is_none()
        && ffxi_dat::DatRoot::from_env_or_default().is_err()
    {
        next.set(LauncherState::DatSetup);
        return;
    }

    if !form.user.is_empty() {
        return;
    }

    if server_form.selected.is_some() {
        return;
    }
    if overrides.is_some() {
        return;
    }
    let store = crate::launcher_store::load();
    if let Some(prefill) = store.login_prefill() {
        form.user = prefill.account.username.clone();
        form.remember_password = prefill.account.remember_password;
        if prefill.account.remember_password {
            async_work::spawn_keyring_prefill(
                &mut commands,
                &rt,
                prefill.account.server_name.clone(),
                prefill.account.username.clone(),
            );
        }

        if let Some(profile) = prefill.profile {
            apply_server_profile(&mut commands, profile);

            server_info.server = profile.host.clone();
            server_info.profile_name = Some(profile.name.clone());
        }
        server_form.selected = Some(prefill.account.server_name.clone());
        return;
    }

    next.set(LauncherState::ServerSelect);
}

fn direct_mode_login_autostart(
    autostart: Option<Res<DirectModeAutostart>>,
    form: Res<LoginForm>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    if autostart.is_none() {
        return;
    }
    if form.user.is_empty() || form.pass.is_empty() {
        return;
    }
    next.set(LauncherState::AuthInFlight);
}

fn clear_direct_mode_on_error(mut commands: Commands) {
    commands.remove_resource::<DirectModeAutostart>();
}

fn direct_mode_charlist_autoselect(
    mut commands: Commands,
    autostart: Option<Res<DirectModeAutostart>>,
    chars: Res<CharListData>,
    default_name: Res<DefaultCharName>,
    mut sel: ResMut<SelectedChar>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    if autostart.is_none() {
        return;
    }
    let Some(name) = default_name.0.as_deref() else {
        return;
    };
    if let Some(slot) = chars.0.iter().find(|c| c.name == name) {
        sel.0 = Some(slot.clone());
        next.set(LauncherState::ConnectInFlight);
        commands.remove_resource::<DirectModeAutostart>();
    }
}

#[cfg(test)]
mod tests {
    use super::super::logout_flow::ResumeSignIn;

    fn resume_app(resume: ResumeSignIn, to_roster: bool) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<LauncherState>();
        app.init_resource::<LoginErrorMsg>();
        app.init_resource::<LoginForm>();
        app.insert_resource(Credentials {
            user: "u".into(),
            pass: "p".into(),
            ..default()
        });
        let mut settings = lobby::TitleSettings::default();
        settings.0.logout_to_roster = to_roster;
        app.insert_resource(settings);
        app.insert_resource(LogoutLanding(LauncherState::CharList));
        app.insert_resource(resume);
        app.add_systems(Update, resume_sign_in);
        app.update();
        app
    }

    /// Logout Destination Select Character lands the next sign-in on the
    /// roster in play mode; Title Screen leaves the default landing.
    #[test]
    fn logout_destination_chooses_the_landing_after_logout() {
        let app = resume_app(ResumeSignIn::AfterLogout, true);
        assert_eq!(
            app.world().resource::<LogoutLanding>().0,
            LauncherState::CharList
        );
        assert!(app.world().get_resource::<lobby::RosterMode>().is_some());
        let app = resume_app(ResumeSignIn::AfterLogout, false);
        assert!(app.world().get_resource::<LogoutLanding>().is_none());
    }

    /// A lost connection signs in again and opens the default landing, whatever
    /// the Logout Destination says and whatever an earlier logout chose.
    #[test]
    fn a_lost_connection_signs_in_again_to_the_default_landing() {
        let mut app = resume_app(ResumeSignIn::AfterConnectionLost, true);
        assert!(app.world().get_resource::<LogoutLanding>().is_none());
        assert!(app.world().get_resource::<ResumeSignIn>().is_none());
        assert!(app
            .world()
            .get_resource::<lobby_reopen::ResumeKeptSignIn>()
            .is_some());
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::AuthInFlight
        );
    }

    /// A client started with the local trial's ports that then picks the
    /// HorizonXI profile must send its session and search traffic to the
    /// profile's ports. The trial search port 58002 drops connections on
    /// play.horizonxi.com, so AH history timed out (kuluu-next-zdd.49).
    #[test]
    fn selecting_a_profile_replaces_the_command_line_session_ports() {
        let mut app = App::new();
        app.insert_resource(super::super::SessionPorts {
            auth_port: 58431,
            data_port: 58430,
            view_port: 58001,
            search_port: 58002,
            map_host_override: Some("10.0.0.5".into()),
        });
        let hxi = crate::launcher_store::server_templates()
            .into_iter()
            .find(|t| t.label == "HorizonXI")
            .expect("HorizonXI template")
            .profile;
        app.add_systems(Update, move |mut commands: Commands| {
            apply_server_profile(&mut commands, &hxi);
        });
        app.update();

        let ports = app.world().resource::<super::super::SessionPorts>();
        assert_eq!(ports.auth_port, ffxi_proto::login::LOGIN_AUTH_PORT);
        assert_eq!(ports.data_port, ffxi_proto::login::LOGIN_DATA_PORT);
        assert_eq!(ports.view_port, ffxi_proto::login::LOGIN_VIEW_PORT);
        assert_eq!(ports.search_port, kuluu_session::search_client::SEARCH_PORT);
        assert_eq!(ports.map_host_override.as_deref(), Some("10.0.0.5"));
    }

    #[test]
    fn a_saved_search_port_overrides_the_lsb_default() {
        let profile = crate::launcher_store::ServerProfile {
            search_port: Some(58002),
            ..crate::launcher_store::ServerProfile::lsb_defaults("trial", "127.0.0.1")
        };
        let ports = super::super::SessionPorts::for_profile(&profile, None);
        assert_eq!(ports.search_port, 58002);
    }

    #[test]
    fn switching_server_profiles_drops_the_lobby_opened_by_the_last_one() {
        let mut app = App::new();
        app.insert_resource(OpenedLobby::default());
        app.world_mut()
            .resource::<OpenedLobby>()
            .0
            .lock()
            .unwrap()
            .auth = Some(kuluu_session::auth_client::AuthSession {
            account_id: 1,
            session_hash: [7u8; kuluu_session::auth_client::SESSION_HASH_LEN],
            auth_code: kuluu_session::auth_client::LobbyAuthCode::NONE,
            playonline: None,
        });
        assert!(!app
            .world()
            .resource::<OpenedLobby>()
            .0
            .lock()
            .unwrap()
            .is_empty());

        let profile = crate::launcher_store::ServerProfile::playonline_defaults(
            "PlayOnline",
            ffxi_pol::hosts::LOBBY_HOST,
        );
        app.add_systems(Update, move |mut commands: Commands| {
            apply_server_profile(&mut commands, &profile);
        });
        app.update();

        assert!(
            app.world()
                .resource::<OpenedLobby>()
                .0
                .lock()
                .unwrap()
                .is_empty(),
            "a handle from the previous server survived the switch"
        );
    }

    #[test]
    fn a_playonline_form_needs_both_identities_but_not_the_square_enix_id() {
        let mut form = LoginForm {
            user: String::new(),
            pass: "sqexsecret".to_string(),
            pol_id: "XAAA0000".to_string(),
            pol_pass: "polsecret".to_string(),
            ..default()
        };
        assert!(form.is_complete(true));
        // The account is keyed on the identity that always exists.
        assert_eq!(form.account_key(true), "XAAA0000");

        form.pol_pass.clear();
        assert!(!form.is_complete(true));
        form.pol_pass = "polsecret".to_string();
        form.pass.clear();
        assert!(!form.is_complete(true));
    }

    #[test]
    fn every_other_flavor_still_needs_its_username() {
        let form = LoginForm {
            user: "someone".to_string(),
            pass: "secret".to_string(),
            ..default()
        };
        assert!(form.is_complete(false));
        assert_eq!(form.account_key(false), "someone");
        assert!(!LoginForm {
            pass: "secret".to_string(),
            ..default()
        }
        .is_complete(false));
    }
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input_focus::InputFocus;
    use common::{focus_default_target_system, DefaultFocusTarget};

    /// Every launcher screen the pad can open must offer one landing spot for
    /// the focus ring, in every configuration that screen spawns in. The
    /// in-flight screens carry no interactive widget at all.
    fn screens_with_a_landing_spot() -> Vec<(LauncherState, &'static str, fn(&mut World))> {
        fn run<M, S: bevy::ecs::system::IntoSystem<(), (), M> + 'static>(
            world: &mut World,
            system: S,
        ) {
            world.run_system_once(system).expect("screen spawn failed");
        }
        vec![
            (LauncherState::DatSetup, "as spawned", |w| {
                run(w, dat_setup::spawn_ui)
            }),
            (LauncherState::ServerEdit, "as spawned", |w| {
                run(w, server_edit::spawn_ui)
            }),
            (LauncherState::Settings, "as spawned", |w| {
                run(w, settings::spawn_ui)
            }),
            (LauncherState::Graphics, "as spawned", |w| {
                run(w, graphics::spawn_ui)
            }),
            (LauncherState::Config, "as spawned", |w| {
                run(w, graphics::spawn_config_ui)
            }),
            (LauncherState::ChangePassword, "as spawned", |w| {
                run(w, change_password::spawn_ui)
            }),
            (LauncherState::CreateAccount, "as spawned", |w| {
                run(w, account_create::spawn_ui)
            }),
            (LauncherState::CreateAccountError, "as spawned", |w| {
                run(w, account_create::spawn_error_ui)
            }),
            (LauncherState::CharCreate, "as spawned", |w| {
                run(w, char_create::spawn_ui)
            }),
            (LauncherState::CharCreateError, "as spawned", |w| {
                run(w, char_create::spawn_error_ui)
            }),
            (LauncherState::Agreement, "as spawned", |w| {
                run(w, agreement::spawn_ui)
            }),
            (LauncherState::CharCreateConfirm, "as spawned", |w| {
                run(w, lobby_dialog::spawn_register_prompt)
            }),
            (LauncherState::LobbyNotice, "as spawned", |w| {
                run(w, lobby_dialog::spawn_notice)
            }),
            (LauncherState::SettingsSlots, "saving", |w| {
                w.insert_resource(settings_mgmt::SettingsTask::sample(
                    settings_mgmt::SettingsMode::Save,
                ));
                run(w, settings_mgmt::spawn_picker)
            }),
            (LauncherState::SettingsNotice, "reporting", |w| {
                w.insert_resource(settings_mgmt::SettingsTask::sample(
                    settings_mgmt::SettingsMode::Save,
                ));
                run(w, settings_mgmt::spawn_result_notice)
            }),
            (LauncherState::SettingsConfirm, "resetting", |w| {
                w.insert_resource(settings_mgmt::SettingsTask::sample(
                    settings_mgmt::SettingsMode::Reset,
                ));
                run(w, settings_mgmt::spawn_confirm)
            }),
            (LauncherState::CharDeleteConfirm, "asking", |w| {
                run(w, char_list::spawn_delete_confirm_ui);
                run(w, char_list::delete_stage_ui_system)
            }),
            (LauncherState::CharDeleteConfirm, "at the hold gate", |w| {
                w.insert_resource(char_list::DeleteStage::Gate);
                run(w, char_list::delete_stage_ui_system)
            }),
            (LauncherState::CharDeleteConfirm, "counting down", |w| {
                w.insert_resource(char_list::DeleteStage::Countdown { ends_at: 27.0 });
                run(w, char_list::delete_stage_ui_system)
            }),
            (LauncherState::LoginError, "as spawned", |w| {
                run(w, login::spawn_error_ui)
            }),
            (LauncherState::Login, "as spawned", |w| {
                run(w, login::spawn_login_ui)
            }),
            (LauncherState::ServerSelect, "as spawned", |w| {
                run(w, server_select::spawn_ui)
            }),
            (LauncherState::CharList, "as spawned", |w| {
                run(w, char_list::spawn_char_list_ui)
            }),
            (LauncherState::Login, "blocked by the server version", |w| {
                w.insert_resource(server_version_check::ServerVersionStatus {
                    violation: server_version_check::VersionViolation::BelowMinimum,
                    ..default()
                });
                run(w, login::spawn_login_ui)
            }),
        ]
    }

    fn screen_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::scene::ScenePlugin,
        ));
        app.insert_resource(ServerInfo {
            server: "127.0.0.1".into(),
            profile_name: None,
        })
        .insert_resource(dat_setup::DatSetupForm::default())
        .insert_resource(DatSetupReturn(Some(LauncherState::Settings)))
        .insert_resource(ServerEditForm::default())
        .insert_resource(settings::SettingsForm::default())
        .add_plugins(kuluu_render::client_settings::ClientSettingsPlugin)
        .insert_resource(graphics::GraphicsAdvancedOpen::default())
        .insert_resource(graphics::GraphicsDlssOpen::default())
        .insert_resource(ChangePasswordForm::default())
        .insert_resource(CreateAccountForm::default())
        .insert_resource(CreateAccountErrorMsg::default())
        .insert_resource(CharCreateForm::default())
        .insert_resource(CharCreateError::default())
        .insert_resource(OpenedLobby::default())
        .insert_resource(SelectedChar::default())
        .insert_resource(LoginErrorMsg::default())
        .insert_resource(LoginErrorHeading::default())
        .insert_resource(LoginErrorReturn::default())
        .insert_resource(brand::BrandMark::default())
        .insert_resource(LoginForm::default())
        .insert_resource(ServerSelectForm::default())
        .insert_resource(ServerSelectCursor::default())
        .insert_resource(server_version_check::ServerVersionStatus::default())
        .insert_resource(client_era_check::ClientEraStatus::default())
        .insert_resource(CharListData::default())
        .insert_resource(lobby_dialog::PendingLobbyNotice::default())
        .insert_resource(DefaultCharName::default())
        .insert_resource(Credentials::default())
        .insert_resource(LauncherClients {
            auth: Arc::new(AuthClient::new(
                "127.0.0.1",
                ffxi_proto::login::LOGIN_AUTH_PORT,
            )),
            lobby: Arc::new(LobbyClient::new(
                "127.0.0.1",
                ffxi_proto::login::LOGIN_DATA_PORT,
                ffxi_proto::login::LOGIN_VIEW_PORT,
            )),
        })
        .init_resource::<InputFocus>()
        .init_resource::<bevy::input_focus::InputFocusVisible>()
        .insert_resource(crate::platform::PlatformProfile::default());
        app
    }

    #[test]
    fn every_pad_reachable_screen_lands_the_focus_ring_on_one_target() {
        for (state, variant, spawn) in screens_with_a_landing_spot() {
            let mut app = screen_app();
            spawn(app.world_mut());
            app.world_mut().flush();

            let targets: Vec<Entity> = app
                .world_mut()
                .query_filtered::<Entity, With<DefaultFocusTarget>>()
                .iter(app.world())
                .collect();
            assert_eq!(
                targets.len(),
                1,
                "{state:?} ({variant}) must offer exactly one DefaultFocusTarget"
            );

            app.world_mut()
                .run_system_once(focus_default_target_system)
                .unwrap();
            assert_eq!(
                app.world().resource::<InputFocus>().get(),
                Some(targets[0]),
                "{state:?} ({variant}) did not land the focus ring on its default target"
            );
        }
    }
}

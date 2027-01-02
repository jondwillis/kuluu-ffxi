use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow};
use kuluu_render::dat_mmb::LoadMmbRequest;
use kuluu_render::dat_mzb::LoadMzbRequest;
use kuluu_render::hud::chat_panel::{ActiveChatTab, ChatScroll};
use kuluu_render::{
    Action, Bindings, ChatBuffer, ChatHistory, DialogCursor, InputMode, MenuKind, MenuStack,
    Preset, SceneState, Target,
};

use super::debug_heights::DebugHeightsRequest;
use crate::view_native::target_selection::ground_target;

use crate::view_native::target_selection::party_cursor;
#[cfg(test)]
use crate::view_native::target_selection::sub_target::{cursor_ended, sync_sub_target_open};
pub(super) use crate::view_native::target_selection::sub_target::{
    gather_filtered_sub_targets, gather_sub_target_entities, open_held_line_sub_target,
    open_sub_target, open_sub_target_narrowed, open_typed_spell_sub_target,
};
use crate::view_native::target_selection::sub_target::{target_key_over_cursor, CursorPickSources};

mod ability_groups;
mod catalogue_menu;
mod chat;
mod confirm_box;
use confirm_box::ConfirmShape;
mod gm_tell;
pub use chat::ChatInputPlugin;

mod check;
pub use check::{bazaar_mode_sync_system, CheckBazaarInputPlugin};

mod auction;
pub use auction::AuctionUiPlugin;

mod death;
pub use death::DeathUiPlugin;

mod delivery;
pub use delivery::DeliveryUiPlugin;

mod macros;
pub use macros::{MacroEditingPlugin, MacroExecutionPlugin, MacroPlugins};

mod equip_sets;
pub(crate) mod frozen;
pub use equip_sets::EquipmentSetPlugin;

mod status_selection;
pub use status_selection::StatusSelectionPlugin;

mod status_menu;
pub use status_menu::StatusMenuPlugin;

mod key_items_menu;
pub use key_items_menu::KeyItemsMenuPlugin;

mod party_menu_input;
mod party_requests;
mod player_comment;
pub use party_menu_input::PartyMenuInputPlugin;

mod blacklist_menu;
mod friend_list_menu;
mod search_comment;
mod search_criteria;
mod search_menu;
pub use search_comment::SearchCommentPlugin;
pub use search_criteria::SearchCriteriaPlugin;
pub use search_menu::SearchMenuPlugin;
pub mod alter_ego_points;
mod assist_moderation;
mod item_name_cache;
mod link_menu_session;
mod phrase_picker;
mod player_search;
mod search_link;
pub use assist_moderation::AssistModerationPlugin;
pub use item_name_cache::ItemNameCachePlugin;
pub use link_menu_session::LinkMenuSessionPlugin;
pub use party_requests::PartyRequestsPlugin;
pub use phrase_picker::PhrasePickerPlugin;
pub(crate) mod software_keyboard;
pub use player_search::{
    MuteRemovalRequest, PlayerSearchSubmit, PlayerSearchUiPlugin, RequestRows, SearchFilter,
    SearchList, SearchOrigin,
};
pub use software_keyboard::SoftwareKeyboardPlugin;

mod settings_menu;
pub use settings_menu::SettingsMenuPlugin;

mod automaton_menu;
mod blue_spells_menu;
mod equipment_menu;
pub(super) mod maze_monger;
pub use equipment_menu::EquipmentMenuPlugin;

mod equipment_compare;
pub(super) mod window_card_page;

mod held_modifiers;

mod inventory_menu;
pub use inventory_menu::InventoryMenuPlugin;

mod emote_list;
pub mod text_tokens;
pub use text_tokens::TextTokenPlugin;

#[cfg(test)]
mod chat_over_choice_menu_tests;
#[cfg(test)]
mod chat_over_equipment_tests;
mod dialog;
mod menu_key_repeat;
mod pane_switch_sound;
mod query_confirm;
mod window_lock;
pub use dialog::{add_event_dialog_presentation, dialog_mode_sync_system, DialogUiPlugin};
pub use gm_tell::GmTellUiPlugin;
pub use menu_key_repeat::MenuKeyRepeatPlugin;
pub use pane_switch_sound::PaneSwitchSoundPlugin;
pub use window_lock::WindowLockPlugin;

mod event_map;
mod map_input;
pub use map_input::{MapInputPlugin, MapInputSet, MapScreenKeys};

mod auto_enter;
pub use auto_enter::auto_enter_cs_system;

mod shop;
pub use shop::ShopUiPlugin;

mod map_screen;
mod widescan_input;

mod menu;
pub mod party_menu;

pub mod combat_vitals;
pub mod engaged_action_menu;
use engaged_action_menu::EngagedActionMenuOwner;

pub mod bazaar;
pub mod eminence;
pub mod help_desk;
pub mod help_desk_pages;
pub mod help_desk_support;
pub mod linkshell;
pub mod mission_journal;
pub mod monstrosity_edit;
pub mod monstrosity_filter;
pub mod monstrosity_menu;
mod monstrosity_order;
pub mod progression;
pub mod provider_menu;
pub mod quest_journal;
pub mod quests_menu;
pub mod synthesis;
pub mod trust_ascension;
pub mod unity;
pub mod vanabout_removal;
pub mod view_house;
use menu::confirm_menu_at_cursor;
use provider_menu::ProviderMenuBridge;

mod attack_key;
mod slash_apply;
pub(crate) use attack_key::AttackKeyPlugin;
pub(crate) use slash_apply::apply_core_outcomes;
use slash_apply::apply_slash_outcome;
pub(crate) use slash_apply::features::{apply_movement_outcomes, apply_status_menu_outcomes};
pub(crate) use slash_apply::tooling::apply_diagnostics_outcomes;
pub use slash_apply::CoreOutcome;
pub use slash_apply::FeatureOutcomes;

mod trade;
mod window_cues;
pub use trade::TradeUiPlugin;

pub(super) mod chat_availability;
mod commands_row_memory;
mod menu_row_memory;
mod target_action;
pub mod world_commands;
use target_action::handle_world_key;

/// The one key map for every amount the game asks for — auction price, shop and
/// bazaar quantity, delivery quantity and gil. The delivery item count takes
/// its own Left/Right. Up/Down step the active digit,
/// Left/Right move the column. Taking the whole amount is the All column at the
/// left end of that walk, not a separate key. Unverified lead (untracked note
/// auction-house.md, "Price Set"): does the reference draw All as a column?
pub(super) fn spinner_nav(
    spinner: &mut kuluu_render::hud::digit_spinner::DigitSpinner,
    key: &Key,
    bindings: &Bindings,
) {
    if bindings.matches_logical(Action::NavUp, key) {
        spinner.up();
    } else if bindings.matches_logical(Action::NavDown, key) {
        spinner.down();
    } else if bindings.matches_logical(Action::NavLeft, key) {
        spinner.left();
    } else if bindings.matches_logical(Action::NavRight, key) {
        spinner.right();
    }
}

#[derive(Resource, Default)]
pub struct CaptureMode {
    pub active: bool,

    pub restore_limiter: Option<bevy_framepace::Limiter>,
}

#[derive(SystemParam)]
struct MinimapWidgetControls<'w> {
    visible: ResMut<'w, kuluu_render::minimap::MinimapVisible>,
    zoom: ResMut<'w, kuluu_render::minimap::MinimapZoom>,
    view: ResMut<'w, kuluu_render::minimap::MinimapView>,
}

#[derive(SystemParam)]
pub struct SlashWriters<'w, 's> {
    pub(crate) item_submission: Option<Res<'w, super::slash_commands::ItemSubmissionBoundary>>,
    pub chat_log: Option<Res<'w, kuluu_render::hud::chat_log_settings::ChatLogSettings>>,
    pub chat_availability: Option<Res<'w, chat_availability::SelfChatAvailability>>,
    pub default_chat_mode: Option<ResMut<'w, kuluu_render::input_mode::DefaultChatMode>>,
    /// Absent without the recent Tell owner; the Tell mode then has no name.
    pub recent_tells: Option<ResMut<'w, crate::recent_tell_store::RecentTells>>,
    synthesis_screen: Option<Res<'w, kuluu_render::hud::synthesis::SynthesisScreen>>,
    zone_short_names: Option<Res<'w, kuluu_render::hud::party_frame::ZoneShortNames>>,
    pub provider_menu: ProviderMenuBridge<'w>,
    pub engaged_menu: Option<ResMut<'w, EngagedActionMenuOwner>>,
    pub command_surface: Res<'w, crate::view_native::command_surface::CommandSurface>,
    /// Names a monipulator's skills; without it `/monsterskill` knows none.
    command_text: Option<Res<'w, kuluu_render::command_text::OriginalCommandText>>,
    pub feedback: MessageWriter<'w, crate::view_native::command_feedback::CommandFeedbackEmitted>,
    pub option_commands: MessageWriter<'w, crate::view_native::client_options::OptionCommandIssued>,
    pub storage_commands:
        MessageWriter<'w, crate::view_native::slash_commands::StorageCommandIssued>,
    pub delivery_commands:
        MessageWriter<'w, crate::view_native::slash_commands::DeliveryBoxCommandIssued>,
    /// Absent without the target selection plugin; a tie of the nearest picks
    /// then falls to roster order.
    actor_order: Option<Res<'w, crate::view_native::target_selection::actor_order::ActorOrder>>,
    /// Absent without the party menu; `<pN>` then keeps the server's order.
    party_order: Option<Res<'w, kuluu_render::hud::party_menu::PartyRowOrder>>,
    /// Absent without a player search owner; the search commands then do nothing.
    pub player_searches: Option<ResMut<'w, Messages<PlayerSearchSubmit>>>,
    pub slash_registry: Res<'w, crate::view_native::slash_commands::SlashCommandRegistry>,
    pub item_icons: Option<ResMut<'w, kuluu_render::hud::item_dat_root::ItemIconCache>>,
    pub item_root: Option<Res<'w, kuluu_render::hud::item_dat_root::ItemDatRoot>>,
    /// Absent without the spell catalogue owner; the typed cast commands
    /// then make no job check.
    pub spell_catalog: Option<Res<'w, kuluu_render::spell_catalog::OriginalSpellCatalog>>,
    /// Absent without the equipment set editor; `/equipset` then refuses.
    pub equip_sets: Option<ResMut<'w, kuluu_render::hud::equip_set::EquipmentSets>>,
    /// Absent without the macro editor; `/macro book|set` then does nothing.
    pub macro_library: Option<ResMut<'w, kuluu_render::hud::macro_bar::MacroLibrary>>,
    pub load_mmb: MessageWriter<'w, LoadMmbRequest>,
    pub load_mzb: MessageWriter<'w, LoadMzbRequest>,
    pub set_sub_area: MessageWriter<'w, kuluu_render::sub_area_activation::SetSubArea>,
    pub debug_heights: MessageWriter<'w, DebugHeightsRequest>,

    pub logout_requested: MessageWriter<'w, kuluu_render::logout_flow::LogoutRequested>,
    pub exit_now: MessageWriter<'w, crate::view_native::logout_flow::ExitNowRequested>,

    pub framepace: ResMut<'w, bevy_framepace::FramepaceSettings>,

    pub primary_window: Query<'w, 's, &'static mut Window, With<PrimaryWindow>>,

    pub capture_mode: ResMut<'w, CaptureMode>,

    pub event_log: ResMut<'w, kuluu_render::EventLog>,

    pub sfx_event: MessageWriter<'w, kuluu_render::audio::SfxEvent>,
    /// Absent without the system sound plugin; confirms are then silent.
    pub sfx_table: Option<Res<'w, kuluu_render::audio::SystemSfxTable>>,
    pub menu_confirm: Option<ResMut<'w, kuluu_render::audio_state::MenuConfirmRecent>>,
    pub menu_cursor_row: Option<Res<'w, kuluu_render::audio_state::MenuCursorRow>>,

    pub screenshot: MessageWriter<'w, super::screenshot::ScreenshotRequest>,

    pub settings: kuluu_render::SettingsWriter<'w>,
    pub graphics_owners: Option<Res<'w, kuluu_render::EnhancedGraphicsOwners>>,

    pub hud_verbosity: ResMut<'w, kuluu_render::hud::HudVerbosity>,

    pub hud_panels: ResMut<'w, kuluu_render::hud::HudPanels>,

    pub net_status_visible: ResMut<'w, kuluu_render::hud::network_status::NetStatusVisible>,

    /// `ResMut` (not `Res`): the Debug menu "Force_18:00" row freezes/thaws
    /// the clock at confirm time.
    pub vana_clock: ResMut<'w, kuluu_render::vana_time::VanaClock>,

    pub vana_clock_visible: ResMut<'w, kuluu_render::hud::vana_clock::VanaClockVisible>,

    /// Host wall clock for the Earth time line; never server-shifted.
    pub host_clock: Res<'w, kuluu_render::vana_time::HostClock>,

    pub minimap_mode: ResMut<'w, kuluu_render::minimap::MinimapMode>,

    minimap_widget: Option<MinimapWidgetControls<'w>>,

    topdown_cull: Option<ResMut<'w, kuluu_render::minimap_bake::TopdownCullPolicy>>,

    pub audio_mute: ResMut<'w, kuluu_render::audio::AudioMuteState>,

    pub minimap_state: Res<'w, kuluu_render::minimap::MinimapState>,

    pub rest_stance: Res<'w, kuluu_render::combat_stance::RestStance>,
    /// Absent without the action shorthand plugin; no style lock request is
    /// then refused.
    pub style_lock_wait: Option<ResMut<'w, crate::view_native::style_lock::StyleLockWait>>,
    /// Absent without the action shorthand plugin; `/lockstyle on` is then
    /// always sent as mode 4.
    pub style_lock_state: Option<ResMut<'w, crate::view_native::style_lock::StyleLockState>>,
    pub real_time: Option<Res<'w, Time<Real>>>,

    /// Disengage releases the camera lock the same as the H toggle; the slash
    /// and menu paths both funnel through here, so the writer rides the bundle
    /// (text_input_system is at the 16-param cap on unix).
    pub lock_on: ResMut<'w, kuluu_render::LockOn>,

    pub item_screen_container: ResMut<'w, kuluu_render::hud::item_screen::ItemScreenContainer>,

    pub check_target: ResMut<'w, kuluu_render::hud::check_view::CheckTarget>,

    pub bazaar_state: ResMut<'w, kuluu_render::hud::bazaar_view::BazaarScreenState>,

    /// Both absent without TradeUiPlugin; root Trade then keeps its menu stub.
    pub trade_state: Option<Res<'w, kuluu_render::hud::trade::TradeState>>,
    pub trade_requests: Option<ResMut<'w, Messages<kuluu_render::hud::trade::TradeRequest>>>,

    pub fishing_spot: Res<'w, kuluu_render::fishing_spot::FishingSpot>,
    /// Absent without the macro execution plugin; no macro then waits on a pick.
    pub(crate) sub_target_picks: Option<ResMut<'w, macros::SubTargetPicks>>,
    pub dig_spot: Option<Res<'w, kuluu_render::fishing_spot::DigSpot>>,

    pub active_chat_tab: ResMut<'w, ActiveChatTab>,
    pub battle_scroll: ResMut<'w, kuluu_render::hud::chat_panel::BattleScroll>,
    pub debug_scroll: ResMut<'w, kuluu_render::hud::chat_panel::DebugScroll>,

    pub chat_history: ResMut<'w, ChatHistory>,

    /// Absent without ChatInputPlugin.
    pub chat_handoff: Option<ResMut<'w, chat::ChatKeyHandoff>>,

    pub map_screen_state: ResMut<'w, kuluu_render::hud::map_screen::MapScreenState>,

    pub map_markers: ResMut<'w, kuluu_render::hud::map_screen::MapMarkers>,

    pub map_view: Res<'w, kuluu_render::hud::map_screen::MapView>,

    pub change_map_catalog: Res<'w, kuluu_render::hud::map_screen::ChangeMapCatalog>,

    /// Present while a Wide Scan provider owns the Wide Scan keys.
    pub widescan_input: Option<Res<'w, kuluu_render::hud::widescan_tracking::WideScanInputOwner>>,

    /// Absent without MapInputPlugin; the open Map then takes only Cancel.
    map_keys: Option<Res<'w, MapScreenKeys>>,

    pub(crate) dat_root: Res<'w, super::DatRootRes>,

    /// Absent when no config dir resolved, which makes `//overlay` read-only.
    pub overlay_store: Option<Res<'w, crate::overlay_store::OverlayStoreRes>>,

    /// Absent without TextTokenPlugin; sent lines then keep their tokens.
    pub text_tokens: Option<ResMut<'w, text_tokens::TextTokens>>,
    pub emote_list: Option<ResMut<'w, kuluu_render::hud::emote_list::EmoteListState>>,
    pub unresolved_tokens: Option<ResMut<'w, Messages<text_tokens::UnresolvedTextToken>>>,
    /// Absent without FocusTargetPlugin; `/focustarget` then cannot enable.
    pub focus_target: Option<ResMut<'w, crate::view_native::focus_target::FocusTarget>>,
    /// The `<pos>` grid source. Absent until the `minimap::retail` backend runs.
    pub map_cell: Option<Res<'w, kuluu_render::minimap::retail::CurrentMapCell>>,
    /// The view `/targetnpc` tests actors against, as F8 does.
    pub operator_camera:
        Query<'w, 's, (&'static Camera, &'static Transform), With<kuluu_render::OperatorCamera>>,
    typed_requests: Option<ResMut<'w, crate::view_native::refused_requests::TypedRequests>>,
    /// What the last frame drew, for the confirm key on a door or an NPC.
    pub drawn_targets: kuluu_render::drawn_targets::DrawnTargets<'w, 's>,
}

/// Real keyboard events plus the pad-synthesized ones
/// (`gamepad_input::PadKeyEvent`); the pad channel is separate so Bevy's
/// `keyboard_input_system` never mistakes synthetic presses for held keys.
#[derive(SystemParam)]
pub struct KeyEventStreams<'w, 's> {
    pub keyboard: MessageReader<'w, 's, KeyboardInput>,
    pub pad: MessageReader<'w, 's, super::gamepad_input::PadKeyEvent>,
    /// Held keys, for the modifiers a bound press requires.
    pub held: Option<Res<'w, ButtonInput<KeyCode>>>,
    /// What the held keys and pad triggers make of Left and Right.
    modifiers: held_modifiers::HeldModifiers<'w>,
}

/// Whether either Shift key is down.
pub(super) fn shift_held(held: Option<&ButtonInput<KeyCode>>) -> bool {
    held.is_some_and(|keys| keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]))
}

/// Whether a held Ctrl or Alt turns `key` into a chord rather than typed text.
///
/// The reference leaves a chat draft unchanged under Ctrl+V, Ctrl+A, Ctrl+C and Alt+V, and a Ctrl
/// chord types nothing in the macro line editor
/// (docs/macro-chat-draft-survey-8d0c-w135-20261209.json). Right Alt is AltGr on international
/// layouts, so it types. Left Alt keeps non-ASCII text, which is a composed character (macOS
/// Option) rather than the chord's letter.
pub(super) fn chord_text_suppressed(held: Option<&ButtonInput<KeyCode>>, key: &Key) -> bool {
    held.is_some_and(|keys| {
        if keys.pressed(KeyCode::AltRight) {
            return false;
        }
        if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
            return true;
        }
        keys.pressed(KeyCode::AltLeft)
            && match key {
                Key::Character(text) => text.is_ascii(),
                _ => true,
            }
    })
}

/// The navmesh overlay's visibility latch and cached mesh as one parameter:
/// bevy_ecs's `impl_system_function` tops out at 16 parameters and the slash
/// dispatch path (`chat_input_system`) runs near that cap, so the two overlay
/// resources ride in together.
#[derive(SystemParam)]
pub struct NavmeshOverlay<'w> {
    pub visible: ResMut<'w, super::navmesh_overlay::NavmeshOverlayVisible>,
    pub state: Res<'w, super::navmesh::NavmeshState>,
}

/// The two optional session-gate resources ride in together: bevy_ecs's
/// `impl_system_function` tops out at 16 parameters and the slash dispatch
/// path (`chat_input_system`) runs near that cap.
#[derive(SystemParam)]
pub(crate) struct SessionGates<'w> {
    #[cfg(unix)]
    pub agent_paused: Option<Res<'w, super::AgentPaused>>,
    pub session_event_tx: Option<Res<'w, super::SessionEventTx>>,
}

#[derive(SystemParam)]
pub struct MenuConfirmWriters<'w> {
    pub(crate) item_submission: Option<Res<'w, super::slash_commands::ItemSubmissionBoundary>>,
    pub provider_menu: ProviderMenuBridge<'w>,
    pub engaged_menu: Option<ResMut<'w, EngagedActionMenuOwner>>,
    pub settings: kuluu_render::SettingsWriter<'w>,
    pub graphics_owners: Option<Res<'w, kuluu_render::EnhancedGraphicsOwners>>,
    pub hud_panels: ResMut<'w, kuluu_render::hud::HudPanels>,
    pub net_status: ResMut<'w, kuluu_render::hud::network_status::NetStatusVisible>,
    pub audio_mute: ResMut<'w, kuluu_render::audio::AudioMuteState>,
    /// `ResMut` (not `Res`): the Debug menu "Force_18:00" row freezes/thaws
    /// the clock at confirm time.
    pub vana_clock: ResMut<'w, kuluu_render::vana_time::VanaClock>,
    pub vana_clock_visible: ResMut<'w, kuluu_render::hud::vana_clock::VanaClockVisible>,
    pub host_clock: Res<'w, kuluu_render::vana_time::HostClock>,
}
use tokio::sync::mpsc::Sender;

use crate::keybinds_store::KeybindsStateRes;
use crate::view_native::input::CommandTx;
use crate::view_native::slash_commands::{
    parse_slash_with, system_chat_line, KeybindUpdate, SlashOutcome, SubAreaOp,
};
use crate::view_native::spell_permission;
#[cfg(unix)]
use kuluu_session::state::AgentEvent;
use kuluu_session::state::{ActionKind, AgentCommand, CheckKind, ReqLogoutKind};

/// The chat/input system: slash commands, menus, and the sub-target picker.
///
/// A Switch Target confirm holds the picker up until the server's 0x058
/// (`vendor/server/src/map/packets/s2c/0x058_assist.cpp`) commits the
/// candidate into the main target (apply_server_retarget_system runs after
/// this one, so the picker reads it the next frame); the frame tracks the candidate meanwhile, so the swap lands on
/// the server's word. The lapse covers the server answering with a rejection
/// line instead (its not-engaged fall-through). If the main target dies while
/// the picker is up (auto_clear dropped it, which runs before this system),
/// the switch is moot: close the picker; the weapon sheathes on its own since
/// the pose pass gates the weapon on an active target. A switch already in
/// flight keeps waiting for its 0x058 even if the old target dies first (the
/// commit lands the new one); only a picker with no pending switch closes on
/// the main target going away.
/// Keys a modal world owner that ran before [`text_input_system`] consumed
/// this frame (e.g. `DeathUiPlugin`'s KO prompt). The World, Menu,
/// PassiveCursor and SubTarget handlers skip them; `text_input_system` clears
/// the set every frame.
#[derive(Resource, Default)]
pub struct WorldKeyClaims(Vec<Key>);

/// Menu kinds whose confirm a feature plugin owns. The shared pointer
/// dispatch leaves a row click on one of them to that plugin, which also
/// claims the confirm key through [`WorldKeyClaims`].
#[derive(Resource, Default)]
pub struct MenuConfirmOwners(Vec<fn(MenuKind) -> bool>);

impl MenuConfirmOwners {
    pub fn register(&mut self, owns: fn(MenuKind) -> bool) {
        self.0.push(owns);
    }

    pub fn owns(&self, kind: MenuKind) -> bool {
        self.0.iter().any(|owns| owns(kind))
    }
}

impl WorldKeyClaims {
    pub fn claim(&mut self, key: &Key) {
        self.0.push(key.clone());
    }

    pub fn contains(&self, key: &Key) -> bool {
        self.0.contains(key)
    }
}

/// Whether the sub-target cursor leaves `key` alone. TradeUiPlugin's
/// trade_key_system owns the keys of Trade's target pick except the targeting
/// keys, and TextTokenPlugin owns a held line's pick. An earlier owner claims
/// the key that opened the cursor, as InventoryMenuPlugin does on Use; that key
/// confirms nothing.
fn sub_target_key_taken(
    action: kuluu_render::input_mode::SubTargetAction,
    claimed: &[Key],
    key: &Key,
) -> bool {
    use kuluu_render::input_mode::SubTargetAction;
    matches!(
        action,
        SubTargetAction::Trade { .. } | SubTargetAction::HeldLine
    ) || claimed.contains(key)
}

/// Moves Trade's target pick for a targeting key. Trade's own key system has no targeting sources.
fn step_trade_pick(
    state: &mut kuluu_render::input_mode::SubTargetState,
    key: KeyCode,
    bindings: &Bindings,
    scene: &SceneState,
    writers: &SlashWriters,
) {
    use kuluu_render::input_mode::SubTargetAction;
    if matches!(state.action, SubTargetAction::Trade { .. }) {
        target_key_over_cursor(state, key, bindings, scene, &writers.pick_sources());
    }
}

/// Whether the player fights. The server's status byte counts too: it can start a fight that no
/// local goal asked for.
fn in_a_fight(snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
    snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
        || matches!(
            snapshot.current_goal,
            Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
        )
}

pub(crate) fn text_input_system(
    mut events: KeyEventStreams,
    cmd_tx: Res<CommandTx>,
    mut bindings: ResMut<Bindings>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,

    mut slash_writers: SlashWriters,

    mut chat_scroll: ResMut<ChatScroll>,

    dynamic_menu: Res<kuluu_render::hud::menu::DynamicMenu>,

    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,

    mut world_key_claims: ResMut<WorldKeyClaims>,
    mut last_talk: Option<ResMut<kuluu_render::LastTalkTarget>>,
    key_assignments: Option<Res<KeybindsStateRes>>,
    mut assigner: kuluu_render::target_request::TargetAssigner,
) {
    // Taken first so claims never outlive their frame.
    let claimed = std::mem::take(&mut world_key_claims.0);
    if let Some(handoff) = slash_writers.chat_handoff.as_deref_mut() {
        handoff.begin_frame();
    }
    let entities = scene_state.snapshot.entities.clone();
    let self_pos = scene_state.snapshot.self_pos.pos;
    let current_target = assigner.draft(&target).id;
    let engaged = in_a_fight(&scene_state.snapshot);

    let target_changed = target.is_changed();

    close_settled_sub_target(
        &mut mode,
        current_target,
        &scene_state,
        slash_writers.engaged_menu.as_deref_mut(),
    );

    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    // ChatInputPlugin reads synchronous handoffs and qualified deferred remainders from its own event stream.
    let mut chat_from: Option<usize> = None;
    let mut seen = 0;
    let mut deferred_chat = false;
    for (index, ev) in events.keyboard.read().chain(pad_synth.iter()).enumerate() {
        seen = index + 1;
        if deferred_chat {
            continue;
        }
        if matches!(*mode, InputMode::Chat(_)) {
            chat_from.get_or_insert(index);
            continue;
        }
        if ev.state != ButtonState::Pressed
            || dialog::open_chat_over_event(&mut mode, &scene_state, ev, &bindings)
        {
            continue;
        }
        // Under the cutscene input lock every key belongs to DialogUiPlugin's
        // dialog_input_system, whatever window is up.
        if dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
            continue;
        }
        slash_writers.note_menu_confirm(ev, &bindings, &mode, &dynamic_menu, &scene_state.snapshot);
        match &mut *mode {
            InputMode::World => {
                // A modal world owner (DeathUiPlugin) already acted on this key.
                if claimed.contains(&ev.logical_key) || cutscene_mode.holds_player() {
                    continue;
                }
                if is_window_key(&bindings, ev, events.held.as_deref()) {
                    *mode = InputMode::PassiveCursor(first_log_window(&mut slash_writers));
                    continue;
                }
                let can_fish = slash_writers.fishing_spot.0.is_ready();
                let mut effects = target_action::WorldKeyEffects::default();
                let next = handle_world_key(
                    &ev.logical_key,
                    ev.key_code,
                    events.held.as_deref(),
                    &bindings,
                    current_target,
                    target_changed,
                    engaged,
                    can_fish,
                    &|entity| slash_writers.drawn_targets.draws(entity),
                    &cmd_tx.0,
                    &scene_state,
                    &mut effects,
                );
                if let Some(refusal) = effects.refusal {
                    publish_action_refusal(&mut slash_writers.feedback, refusal);
                }
                if effects.confirm_cue {
                    play_target_confirm(&mut slash_writers);
                }
                if let Some(npc) = effects.talked_to {
                    let mut memory = kuluu_render::LastTalkTarget::default();
                    let last = last_talk.as_deref_mut().unwrap_or(&mut memory);
                    last.release_for_talk(npc, &mut target, &mut slash_writers.lock_on);
                    // The talk also drops a pick that an earlier key of this frame asked for.
                    assigner.commit(&target, &Target::default());
                }
                if let Some(next) = next {
                    *mode = next;
                }
            }
            // Skipped above: ChatInputPlugin's chat_input_system owns these keys.
            InputMode::Chat(_) => {}
            InputMode::Menu(stack) => {
                if stack.log_focus.is_some() {
                    if let Some(next) = log_over_menu_key(
                        &ev.logical_key,
                        &bindings,
                        stack,
                        &mut chat_scroll,
                        &mut slash_writers,
                        &scene_state,
                    ) {
                        *mode = next;
                    }
                    continue;
                }
                // MacroEditingPlugin's edit window owns these keys.
                if claimed.contains(&ev.logical_key)
                    || stack
                        .current()
                        .is_some_and(|l| matches!(l.kind, MenuKind::MacroEdit { .. }))
                {
                    continue;
                }
                // Cancel does not close the engaged list, so the window key moves the
                // keys to the log over it, as it does in the world.
                if stack.holds_engaged_list()
                    && stack.admits_log_focus()
                    && is_window_key(&bindings, ev, events.held.as_deref())
                {
                    stack.log_focus = Some(Box::new(first_log_window(&mut slash_writers)));
                    continue;
                }
                // A list kept open through a fight gives the chat keys to the
                // editor and ignores cancel.
                if let Some(owner) = slash_writers.engaged_menu.as_deref_mut() {
                    if let Some(next) =
                        owner.chat_handoff(stack, &ev.logical_key, ev.key_code, &bindings)
                    {
                        *mode = next;
                        continue;
                    }
                    if owner.open_commands_over(stack, ev.key_code, &bindings) {
                        continue;
                    }
                    if bindings.matches_logical(Action::NavCancel, &ev.logical_key)
                        && owner.retains_cancel(stack, &scene_state)
                    {
                        continue;
                    }
                }
                if let Some(next) = chat_over_window(&bindings, &ev.logical_key, ev.key_code, stack)
                {
                    *mode = next;
                    continue;
                }
                let chat_opener = slash_writers.provider_menu.chat_opener_candidate(
                    &ev.logical_key,
                    &bindings,
                    stack,
                );
                if let Some(next) = slash_writers.provider_menu.key(
                    &ev.logical_key,
                    &bindings,
                    stack,
                    &dynamic_menu,
                ) {
                    if let Some(next) = next {
                        *mode = next;
                    }
                    if let (Some(selection), Some(handoff)) =
                        (chat_opener, slash_writers.chat_handoff.as_deref_mut())
                    {
                        handoff.defer(selection, index + 1);
                        deferred_chat = true;
                    }
                    continue;
                }
                if root_trade_request(
                    &ev.logical_key,
                    &bindings,
                    stack,
                    &dynamic_menu,
                    current_target,
                    &entities,
                    slash_writers.trade_requests.as_deref_mut(),
                ) {
                    continue;
                }
                let pressed = menu::MenuKeyPress {
                    key: &ev.logical_key,
                    key_code: ev.key_code,
                    dynamic: &dynamic_menu,
                    current_target,
                    self_pos,
                };
                if let Some(next) = menu::dispatch_menu_key(
                    pressed,
                    &mut bindings,
                    stack,
                    &mut scene_state,
                    &cmd_tx.0,
                    &mut slash_writers,
                ) {
                    *mode = next;
                }
            }
            // DialogUiPlugin's dialog_input_system owns these keys.
            InputMode::Dialog(_) => {}
            // GmTellUiPlugin's gm_tell_input_system owns these keys.
            InputMode::GmTell(_) => {}
            InputMode::PassiveCursor(state) => {
                // StatusSelectionPlugin owns the status icon keys.
                if claimed.contains(&ev.logical_key) {
                    continue;
                }
                if let Some(next) = focused_log_key(
                    &ev.logical_key,
                    &bindings,
                    state,
                    &mut chat_scroll,
                    &mut slash_writers,
                    &scene_state,
                ) {
                    *mode = next;
                }
            }
            // TradeUiPlugin's trade_key_system owns the open pane.
            InputMode::Trade => {}
            InputMode::SubTarget(state)
                if sub_target_key_taken(state.action, &claimed, &ev.logical_key) =>
            {
                step_trade_pick(state, ev.key_code, &bindings, &scene_state, &slash_writers);
            }
            InputMode::SubTarget(state) => {
                if !slash_writers
                    .provider_menu
                    .target_origin_valid(state.provider_origin.as_ref(), &scene_state.snapshot)
                {
                    *mode = InputMode::World;
                    continue;
                }
                if ground_target::consumes(state, &ev.logical_key, events.held.as_deref()) {
                    continue;
                }
                let sources = slash_writers.pick_sources();
                let keys = (&key_assignments, &*bindings, &events.held, sources);
                if cursor_step_key(state, &scene_state, keys, ev) {
                    continue;
                }
                let mut confirmed = false;
                let mut picked = assigner.draft(&target);
                if let Some(next) = chat_over_cursor(&bindings, ev.key_code, state).or_else(|| {
                    handle_sub_target_key(
                        &ev.logical_key,
                        &bindings,
                        state,
                        &mut scene_state,
                        &entities,
                        &cmd_tx.0,
                        slash_writers.item_submission.as_deref(),
                        &mut picked,
                        &mut confirmed,
                    )
                }) {
                    *mode = next;
                }
                assigner.commit(&target, &picked);
                if confirmed {
                    accept_sub_target_pick(&mut slash_writers);
                }
            }
            // DeliveryUiPlugin's delivery_input_system owns these keys.
            InputMode::DeliveryBox => {}
            // CheckBazaarInputPlugin's check_bazaar_input_system owns these keys.
            InputMode::Check | InputMode::Bazaar => {}
            // ShopUiPlugin's shop_input_system owns these keys.
            InputMode::Shop => {}
            // AuctionUiPlugin's auction_input_system owns the other keys.
            InputMode::Auction => {
                if let Some(next) = auction::chat_opener(&ev.logical_key, ev.key_code, &bindings) {
                    *mode = next;
                }
            }
        }
    }
    if matches!(*mode, InputMode::Chat(_)) {
        if let Some(handoff) = slash_writers.chat_handoff.as_mut() {
            handoff.consumed = Some(chat_from.unwrap_or(seen));
        }
    }
}

fn death_menu_response_command(
    offer: kuluu_snapshot::DeathMenuOffer,
    accept: bool,
) -> AgentCommand {
    let kind = match offer {
        kuluu_snapshot::DeathMenuOffer::Raise => ActionKind::RaiseMenu { accept },
        kuluu_snapshot::DeathMenuOffer::Tractor => ActionKind::TractorMenu { accept },
    };
    AgentCommand::Action {
        target_id: 0,
        target_index: 0,
        kind,
    }
}

#[cfg(test)]
mod death_menu_tests {
    use super::*;
    use kuluu_snapshot::DeathMenuOffer;

    #[test]
    fn raise_offer_dispatches_the_existing_raise_reply_action() {
        let cmd = death_menu_response_command(DeathMenuOffer::Raise, true);
        assert!(matches!(
            cmd,
            AgentCommand::Action {
                target_id: 0,
                target_index: 0,
                kind: ActionKind::RaiseMenu { accept: true },
            }
        ));
    }

    #[test]
    fn tractor_offer_dispatches_the_existing_tractor_reply_action() {
        let cmd = death_menu_response_command(DeathMenuOffer::Tractor, false);
        assert!(matches!(
            cmd,
            AgentCommand::Action {
                target_id: 0,
                target_index: 0,
                kind: ActionKind::TractorMenu { accept: false },
            }
        ));
    }
}

/// Per-menu cursor memory. A submenu replaces the dialog frame in place while
/// Dialog mode stays active (the Mog Menu's Delivery Box row, the delivery
/// grid), so without this the cursor keeps the parent row's index — which is
/// why "Delivery Box" (row 2) opened onto "Send" (row 2) instead of "Receive".
/// A menu opens on the row it was left on
/// (docs/charts/ui-menus-remembered-row.md).
#[derive(Resource, Default)]
pub struct DialogCursors {
    open: Option<u64>,
    seen: std::collections::HashMap<u64, u32>,
}

/// Rows remembered across closes before the map is dropped. The memory is a
/// convenience; a session's server-driven event frames are unbounded and this
/// map is a resource that outlives every one of them.
const CURSOR_MEMORY_FRAMES: usize = 64;

impl DialogCursors {
    /// Files `cursor` under the frame being left and returns the row the newly
    /// shown `frame` opens on — `None` while the frame is unchanged.
    ///
    /// An event script names its own opening row each time it opens a
    /// selection, so `authored` wins over the remembered row. Home Point event
    /// 8700 reopens its menu on the row just declined that way, and opens its
    /// confirmation on "No." every time.
    fn switch(
        &mut self,
        frame: Option<u64>,
        cursor: u32,
        first_row: u32,
        authored: Option<u32>,
    ) -> Option<u32> {
        if frame == self.open {
            return None;
        }
        if let Some(left) = self.open {
            self.seen.insert(left, cursor);
        }
        self.open = frame;
        let frame = frame?;
        Some(authored.unwrap_or_else(|| self.seen.get(&frame).copied().unwrap_or(first_row)))
    }

    /// `seen` outlives the close, so the Mog Menu reopens on the row it was left
    /// on.
    fn closed(&mut self, cursor: u32) {
        if let Some(left) = self.open.take() {
            if self.seen.len() >= CURSOR_MEMORY_FRAMES && !self.seen.contains_key(&left) {
                self.seen.clear();
            }
            self.seen.insert(left, cursor);
        }
    }
}

/// Which menu is on screen, for cursor bookkeeping. Deliberately blind to the
/// choice *labels*: the delivery grid rewrites its cell captions as slots fill
/// and stack counts change, and that must not read as a new menu.
fn frame_id(dialog: &kuluu_snapshot::DialogState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    dialog.event_id.hash(&mut hasher);
    dialog.npc_id.hash(&mut hasher);
    dialog.prompt.hash(&mut hasher);
    dialog.choices.len().hash(&mut hasher);
    dialog.text_entry.hash(&mut hasher);
    dialog.query_serial.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod frame_id_tests {
    use super::*;

    /// "Next page." of the Home Point region list opens the same question
    /// again. The cursor returns to the authored row only for a new frame.
    #[test]
    fn a_question_opened_again_is_a_new_frame() {
        let first = kuluu_snapshot::DialogState {
            prompt: Some("Teleport to which region?".into()),
            choices: vec!["None.".into(), "Next page.".into()],
            query_serial: 1,
            ..Default::default()
        };
        let again = kuluu_snapshot::DialogState {
            query_serial: 2,
            ..first.clone()
        };
        let mut cursors = DialogCursors::default();
        assert_eq!(
            cursors.switch(Some(frame_id(&first)), 0, 0, Some(0)),
            Some(0)
        );
        assert_eq!(cursors.switch(Some(frame_id(&first)), 1, 0, Some(0)), None);
        assert_eq!(
            cursors.switch(Some(frame_id(&again)), 1, 0, Some(0)),
            Some(0)
        );
    }
}

/// The choice index the cursor should default to for a grid dialog: the first
/// selectable grid cell (retail focuses the slot grid, not the surrounding
/// recipient / Cancel rows). `None` when the frame has no grid.
/// That retail focuses the grid is unverified.
fn default_grid_choice(dialog: &kuluu_snapshot::DialogState) -> Option<u32> {
    dialog.grid.as_ref()?.cells.iter().find_map(|c| c.choice)
}

/// Root Command menu "Trade" (17f) hands off to TradeUiPlugin when the current
/// target is tradeable or absent. `false` leaves the key to the menu, so a
/// non-tradeable target, or a build without the plugin, keeps the stub.
fn root_trade_request(
    key: &Key,
    bindings: &Bindings,
    stack: &MenuStack,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    current_target: Option<u32>,
    entities: &[kuluu_snapshot::Entity],
    trade_requests: TradeRequests<'_>,
) -> bool {
    use kuluu_snapshot::EntityKind;
    let Some(requests) = trade_requests else {
        return false;
    };
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return false;
    }
    let Some(level) = stack.current() else {
        return false;
    };
    if level.kind != MenuKind::Root
        || kuluu_render::hud::menu::entry_label(MenuKind::Root, level.cursor, dynamic) != "Trade"
    {
        return false;
    }
    let tradeable = current_target.is_none_or(|id| {
        entities
            .iter()
            .any(|e| e.id == id && matches!(e.kind, EntityKind::Npc | EntityKind::Pc))
    });
    if tradeable {
        requests.write(kuluu_render::hud::trade::TradeRequest::Root {
            return_root_cursor: level.cursor,
        });
    }
    tradeable
}

/// Trade requests from menu dispatch; `None` without TradeUiPlugin.
pub(crate) type TradeRequests<'a> =
    Option<&'a mut Messages<kuluu_render::hud::trade::TradeRequest>>;

enum ChatAction {
    Stay,
    Submit,
    Exit,
}

fn handle_chat_key(
    key: &Key,
    bindings: &Bindings,
    buffer: &mut ChatBuffer,
    history: &ChatHistory,
    chord_text_suppressed: bool,
) -> ChatAction {
    if bindings.matches_logical(Action::ChatSubmit, key) {
        return ChatAction::Submit;
    }
    if bindings.matches_logical(Action::ChatExit, key) {
        return if buffer.text.is_empty() {
            ChatAction::Exit
        } else {
            let under_link_menu = buffer.under_link_menu;
            let under_menu = buffer.under_menu.take();
            let prompt = buffer.prompt;
            let under_sub_target = buffer.under_sub_target.take();
            let dialog_return = buffer.dialog_return.take();
            *buffer = ChatBuffer::empty();
            buffer.under_link_menu = under_link_menu;
            buffer.under_menu = under_menu;
            buffer.prompt = prompt;
            buffer.under_sub_target = under_sub_target;
            buffer.dialog_return = dialog_return;
            ChatAction::Stay
        };
    }
    // Free while the bar is open: the movement/camera system early-returns on
    // InputMode::Chat, so ArrowUp/Down never reach CameraPitchUp/Down here.
    if bindings.matches_logical_outside_text(Action::NavUp, key) {
        buffer.recall_older(history);
        return ChatAction::Stay;
    }
    if bindings.matches_logical_outside_text(Action::NavDown, key) {
        buffer.recall_newer(history);
        return ChatAction::Stay;
    }
    if bindings.matches_logical(Action::ChatBackspace, key) {
        buffer.backspace();
        return ChatAction::Stay;
    }
    if chord_text_suppressed && matches!(key, Key::Space | Key::Character(_)) {
        return ChatAction::Stay;
    }
    match key {
        Key::ArrowLeft => {
            buffer.move_left();
            ChatAction::Stay
        }
        Key::ArrowRight => {
            buffer.move_right();
            ChatAction::Stay
        }
        Key::Home => {
            buffer.move_home();
            ChatAction::Stay
        }
        Key::End => {
            buffer.move_end();
            ChatAction::Stay
        }
        Key::Delete => {
            buffer.delete();
            ChatAction::Stay
        }
        Key::Space => {
            buffer.insert_text(" ");
            ChatAction::Stay
        }
        Key::Character(s) => {
            buffer.insert_text(s);
            ChatAction::Stay
        }
        _ => ChatAction::Stay,
    }
}

/// The own main job and level: JOB_INFO arrives on every zone-in, while the
/// party list can lack a solo character, so the party row is only a fallback.
fn self_main_job(snapshot: &kuluu_snapshot::SceneSnapshot) -> (u8, u8) {
    snapshot
        .job_levels
        .get(usize::from(snapshot.main_job))
        .filter(|&&level| snapshot.main_job != 0 && level != 0)
        .map(|&level| (snapshot.main_job, level))
        .or_else(|| {
            snapshot
                .self_char_id
                .and_then(|id| snapshot.party.iter().find(|m| m.id == id))
                .map(|m| (m.main_job, m.main_job_lv))
        })
        .unwrap_or((0, 0))
}

/// The non-player F8 would pick now, which `/targetnpc` selects.
fn nearest_non_player(scene_state: &SceneState, slash_writers: &SlashWriters) -> Option<u32> {
    nearest_of(
        crate::view_native::target_selection::nearest::Candidates::NonPlayers,
        scene_state,
        slash_writers,
    )
}

/// The other player the same rule picks now, which `/targetpc` selects.
fn nearest_player(scene_state: &SceneState, slash_writers: &SlashWriters) -> Option<u32> {
    nearest_of(
        crate::view_native::target_selection::nearest::Candidates::Players,
        scene_state,
        slash_writers,
    )
}

fn nearest_of(
    candidates: crate::view_native::target_selection::nearest::Candidates,
    scene_state: &SceneState,
    slash_writers: &SlashWriters,
) -> Option<u32> {
    let (camera, camera_transform) = slash_writers.operator_camera.single().ok()?;
    let no_order = Default::default();
    crate::view_native::target_selection::nearest::nearest_in_view(
        scene_state,
        slash_writers.actor_order.as_deref().unwrap_or(&no_order),
        candidates,
        camera,
        camera_transform,
    )
}

/// The cursor row of a provided page, which can draw without a shared list.
fn provided_row(
    stack: &MenuStack,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
) -> Option<kuluu_render::audio_state::CursorRowState> {
    let level = stack.current()?;
    let row = dynamic
        .provider_projection(level.kind)?
        .rows
        .get(level.cursor)?;
    Some(kuluu_render::audio_state::CursorRowState::of(row.enabled))
}

impl SlashWriters<'_, '_> {
    /// Whether the line that is sent now came from a menu row and not from the player's text.
    fn sends_menu_line(&self) -> bool {
        self.text_tokens
            .as_deref()
            .is_some_and(text_tokens::TextTokens::sends_menu_line)
    }

    /// The command error of a menu's line shows without the line.
    fn drop_menu_error_echo(&self, outcome: &mut SlashOutcome) {
        use crate::view_native::command_surface::CommandFeedback;
        let SlashOutcome::Feedback(feedback) = outcome else {
            return;
        };
        if !self.sends_menu_line() {
            return;
        }
        match feedback {
            CommandFeedback::CommandError { .. } => *feedback = CommandFeedback::KeyCommandError,
            CommandFeedback::ErrorLineAndCommandError { echo, .. }
            | CommandFeedback::SoundedCommandError { echo } => *echo = None,
            _ => {}
        }
    }

    /// Keeps a typed line whose request can be refused, for the command error that answers it.
    fn note_typed_request(&mut self, outcome: &SlashOutcome, line: &str) {
        let echo = (!self.sends_menu_line()).then_some(line);
        if let (Some(typed), Some(time)) = (
            self.typed_requests.as_deref_mut(),
            self.real_time.as_deref(),
        ) {
            let lock = self.style_lock_state.as_deref();
            let lock_before = lock.and_then(|state| state.on());
            typed.note(outcome, echo, lock_before, time.elapsed());
        }
    }

    /// Tells the menu cues that a confirm key reached a menu, on the cursor row of the drawn
    /// list or, when no list draws one, of the provided page, the grid or the item list. The
    /// log over a menu and the windows with a [`window_cues::WindowCues`] have their own keys.
    fn note_menu_confirm(
        &mut self,
        ev: &KeyboardInput,
        bindings: &Bindings,
        mode: &InputMode,
        dynamic: &kuluu_render::hud::menu::DynamicMenu,
        snapshot: &kuluu_snapshot::SceneSnapshot,
    ) {
        if !bindings.matches_logical(Action::NavConfirm, &ev.logical_key) {
            return;
        }
        let provided = match mode {
            InputMode::Menu(stack) if stack.log_focus.is_none() => {
                let equips = stack
                    .current()
                    .is_some_and(|level| level.kind.is_equipment_items());
                let items = match (self.item_icons.as_mut(), self.item_root.as_ref()) {
                    (Some(icons), Some(root)) if equips => icons.table(root),
                    _ => None,
                };
                let needs = |item_no: u16| {
                    let item = items.as_ref().and_then(|items| items.lookup(item_no))?;
                    Some(kuluu_render::hud::item_name_tone::EquipNeeds::from_dat(
                        &item,
                    ))
                };
                provided_row(stack, dynamic)
                    .or_else(|| window_cues::plain_row(stack, dynamic, snapshot, &needs))
            }
            _ => return,
        };
        let drawn = self.menu_cursor_row.as_deref().and_then(|drawn| drawn.0);
        if let Some(recent) = self.menu_confirm.as_deref_mut() {
            recent.press(drawn.or(provided));
        }
    }

    fn pick_sources(&self) -> CursorPickSources<'_> {
        CursorPickSources {
            order: self.party_order.as_deref(),
            actor_order: self.actor_order.as_deref(),
            camera: self.operator_camera.single().ok(),
        }
    }
}

/// The order Party > Rearrange gave the own party's list, empty without one.
fn party_row_order<'a>(slash_writers: &'a SlashWriters) -> &'a [u32] {
    slash_writers
        .party_order
        .as_deref()
        .map_or(&[][..], |order| &order.0[..])
}

/// Expands the line's text tokens through the token owner, when one is
/// present, and reports tokens that had no value.
fn resolve_line_tokens(
    outcome: &mut SlashOutcome,
    trimmed: &str,
    scene_state: &SceneState,
    target_id: Option<u32>,
    slash_writers: &mut SlashWriters,
) {
    if slash_writers.text_tokens.is_some() {
        let values = text_tokens::TokenValues::from_scene(
            &scene_state.snapshot,
            target_id,
            slash_writers
                .map_cell
                .as_ref()
                .and_then(|cell| cell.label()),
        )
        .with_party_order(&scene_state.snapshot, party_row_order(slash_writers))
        .with_focus(
            slash_writers
                .focus_target
                .as_deref()
                .and_then(|f| f.name().map(str::to_owned)),
        )
        .with_battle_and_last_pick(
            &scene_state.snapshot,
            slash_writers
                .text_tokens
                .as_deref()
                .and_then(|t| t.last_sub_target(scene_state.snapshot.zone_id)),
        );
        let missing = text_tokens::expand_outcome(outcome, &values);
        if let Some(messages) = slash_writers.unresolved_tokens.as_deref_mut() {
            for token in missing {
                messages.write(text_tokens::UnresolvedTextToken { token });
            }
        }
    }
    // Without the token owner nothing sends a held line again,
    // so the check fails as it did before the pick existed.
    if matches!(outcome, SlashOutcome::HoldForSubTarget { .. })
        && slash_writers.text_tokens.is_none()
    {
        *outcome = SlashOutcome::Feedback(
            crate::view_native::command_surface::CommandFeedback::CommandError {
                echo: trimmed.to_string(),
            },
        );
    }
}

/// With the check window open the reference answers a check line, whatever its
/// target, with the close-window line and opens no cursor
/// ('/check <st>' and '/check <t>').
fn refuse_check_with_window_open(outcome: &mut SlashOutcome, check_window_open: bool) {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    if check_window_open
        && matches!(
            outcome,
            SlashOutcome::HoldForSubTarget { .. }
                | SlashOutcome::Command(AgentCommand::CheckTarget { .. })
        )
    {
        *outcome = SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CLOSE_OPEN_WINDOW,
        ));
    }
}

/// With the Blacklist window open the reference answers a `/blist` line that
/// would open it with the close-window line
/// (docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json).
fn refuse_blacklist_with_window_open(outcome: &mut SlashOutcome, mode: &InputMode) {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    let window_open = matches!(mode.menu_presentation(), InputMode::Menu(stack)
    if stack.levels.iter().any(|level| matches!(
        level.kind,
        MenuKind::Blacklist | MenuKind::BlacklistOptions
    )));
    if window_open && matches!(outcome, SlashOutcome::OpenBlacklist) {
        *outcome = SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CLOSE_OPEN_WINDOW,
        ));
    }
}

/// Whether a menu level belongs to a window that the client marks as one that
/// commands wait for. The levels here have no mark, so a command runs over them;
/// the other levels each stand for a marked window
/// (docs/charts/chat-client-side-lines.md#refusals-by-the-open-screen).
fn commands_wait_for(kind: MenuKind) -> bool {
    use kuluu_render::menu_nav::MenuRoute;
    !matches!(
        kind,
        MenuKind::Root
            | MenuKind::Magic
            | MenuKind::Abilities
            | MenuKind::Communication
            | MenuKind::EmoteList
            | MenuKind::Provided {
                route: MenuRoute::WorldCommands
                    | MenuRoute::Magic
                    | MenuRoute::Abilities
                    | MenuRoute::ViewHouse,
                ..
            }
    )
}

/// The line that refuses a command which needs no window, typed or from a macro,
/// for the screen that `mode` has open under it. The chat log comes first.
fn refusal_by_screen(mode: &InputMode) -> Option<u16> {
    use crate::view_native::command_surface::error_message;
    use kuluu_render::input_mode::PassiveCursorFocus;
    let on_chat_log = |state: &kuluu_render::input_mode::PassiveCursorState| {
        state.focus == PassiveCursorFocus::Chat
    };
    let screen = mode.menu_presentation();
    let viewing_log = match screen {
        InputMode::PassiveCursor(state) => on_chat_log(state),
        InputMode::Chat(buffer) => buffer.under_link_menu.as_ref().is_some_and(on_chat_log),
        _ => false,
    };
    if viewing_log {
        return Some(error_message::WHILE_VIEWING_CHAT_LOG);
    }
    let window_open = match screen {
        InputMode::Trade
        | InputMode::Check
        | InputMode::Bazaar
        | InputMode::Auction
        | InputMode::Shop => true,
        InputMode::Menu(stack) => {
            stack.search_results.is_some()
                || stack
                    .levels
                    .iter()
                    .any(|level| commands_wait_for(level.kind))
        }
        _ => false,
    };
    window_open.then_some(error_message::CLOSE_OPEN_WINDOW)
}

/// Whether the Emote List or the Mount list is on screen under a line. `/layout` is refused then
/// (docs/charts/slash-commands-mog-house-words.md).
fn emote_or_mount_list_open(mode: &InputMode) -> bool {
    use kuluu_render::menu_nav::{AbilityCategory, MenuRoute};
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return false;
    };
    stack.levels.iter().any(|level| match level.kind {
        MenuKind::EmoteList => true,
        MenuKind::Provided {
            route: MenuRoute::Abilities,
            page,
        } => page == AbilityCategory::Mount.page(),
        _ => false,
    })
}

/// A command whose class needs no window answers with the line of the screen that
/// is open, typed or from a macro line, and changes nothing. `/equip` and
/// `/equipset` do so without the install's classes too
/// (docs/equip-gate-scope-race-check-and-moghouse-spell-paired-observations-implement-0e8f-w90-20261225.json,
/// docs/mog-2f-equipset-window-and-settings-save-reference-implement-084c-w461-20261225.json).
fn refuse_command_over_screen(
    outcome: &mut SlashOutcome,
    word: Option<&str>,
    class: Option<ffxi_dat::main_dll::CommandClass>,
    refusal: Option<u16>,
) {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    let needs_no_window = class.is_some_and(|class| class.needs_no_window())
        || matches!(word, Some("equip" | "equipset"));
    // A command that the player's state refused keeps that line.
    let already_refused = class.is_some()
        && matches!(
            outcome,
            SlashOutcome::Feedback(CommandFeedback::GameMessage {
                resource: MessageResource::Errors,
                index: error_message::WHILE_UNCONSCIOUS
                    | error_message::WHILE_MOUNTED
                    | error_message::WHILE_FISHING
                    | error_message::WHILE_CHARMED
                    | error_message::NOT_AT_THIS_TIME
                    | error_message::ON_SELECTED_SUB_TARGET
                    | error_message::WHILE_CHANGING_LAYOUT,
                ..
            })
        );
    let Some(refusal) = refusal.filter(|_| needs_no_window && !already_refused) else {
        return;
    };
    *outcome = SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        refusal,
    ));
}

/// Whether the job and level rule refuses a typed cast of the spell. A
/// missing record or receipt refuses nothing.
fn spell_refused_for_job(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    catalog: Option<&kuluu_render::spell_catalog::OriginalSpellCatalog>,
    id: u16,
) -> bool {
    let Some(jobs) = snapshot.received_clistatus_jobs else {
        return false;
    };
    catalog
        .and_then(|owner| owner.catalog().ok())
        .and_then(|table| table.metadata(ffxi_dat::spell_catalog::SpellId(id)).ok())
        .is_some_and(|spell| {
            spell_permission::job_permits(
                spell,
                jobs,
                snapshot.received_miscdata_job_operands.as_ref(),
            ) == Ok(false)
        })
}

/// The refusal that stops a spell before target selection, for both the Magic
/// list and a typed `/ma`
/// (docs/spell-admission-action-state-restriction-observations.md). The
/// reference restricts commands for the whole Mog House session.
fn spell_admission_refusal(
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<crate::view_native::command_surface::CommandFeedback> {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    snapshot.self_in_mog_house().then(|| {
        CommandFeedback::game_message(MessageResource::Errors, error_message::CANNOT_USE_HERE)
    })
}

fn refuse_spell_where_restricted(outcome: &mut SlashOutcome, scene_state: &SceneState) {
    let casts = matches!(
        outcome,
        SlashOutcome::OpenSubTarget {
            action: kuluu_render::input_mode::SubTargetAction::Spell(_),
            ..
        } | SlashOutcome::Command(AgentCommand::Action {
            kind: kuluu_session::state::ActionKind::CastMagic { .. },
            ..
        })
    );
    if let Some(refusal) = casts
        .then(|| spell_admission_refusal(&scene_state.snapshot))
        .flatten()
    {
        *outcome = SlashOutcome::Feedback(refusal);
    }
}

/// The command words the reference refused when typed while K.O. Reference
/// observation: docs/parity-scorecard/combat.json K.O. rows. Chat to the party, a
/// tell, either linkshell, Unity and `/shutdown` ran; other words are not
/// observed.
const REFUSED_WHILE_UNCONSCIOUS: [&str; 24] = [
    "anon",
    "attack",
    "check",
    "checkname",
    "checkparam",
    "clock",
    "decline",
    "echo",
    "emote",
    "heal",
    "help",
    "join",
    "logout",
    "magic",
    "map",
    "names",
    "random",
    "say",
    "search",
    "shout",
    "sit",
    "target",
    "yell",
    "y",
];

/// The chat kinds the reference refuses while K.O., plain or typed.
fn unconscious_refuses_chat(kind: u8) -> bool {
    use ffxi_proto::map::chat_kind as k;
    matches!(kind, k::SAY | k::SHOUT | k::YELL)
}

/// The long form of the retail command `line` types, if it is one.
fn retail_command_word(
    line: &str,
    surface: &crate::view_native::command_surface::CommandSurface,
) -> Option<String> {
    use crate::view_native::command_surface::{classify, Surface};
    let typed = classify(line)?;
    matches!(typed.surface, Surface::Retail).then(|| surface.canonical(&typed.word).to_owned())
}

/// Asks for the player's abilities when the typed line looks one up with a pet out.
fn ask_for_abilities(
    cmd_tx: &Sender<AgentCommand>,
    word: Option<&str>,
    line: &str,
    slash_writers: &SlashWriters,
    scene_state: &SceneState,
) {
    let surface = &slash_writers.command_surface;
    if catalogue_menu::typed_line_asks(word, line, surface, &scene_state.snapshot) {
        let _ = cmd_tx.try_send(AgentCommand::RequestAbilityList);
    }
}

fn refuse_command_outcomes(
    outcome: &mut SlashOutcome,
    word: Option<&str>,
    scene_state: &SceneState,
    check_window_open: bool,
) {
    refuse_check_with_window_open(outcome, check_window_open);
    refuse_while_unconscious(outcome, word, scene_state);
    refuse_spell_where_restricted(outcome, scene_state);
}

/// While defeated the reference refuses these commands and every emote with
/// the unconscious line and sends nothing (kuluu-next-kzl3).
fn refuse_while_unconscious(
    outcome: &mut SlashOutcome,
    word: Option<&str>,
    scene_state: &SceneState,
) {
    if !kuluu_render::hud::death_prompt::is_dead(scene_state) {
        return;
    }
    let refused_word = word.is_some_and(|word| REFUSED_WHILE_UNCONSCIOUS.contains(&word));
    let refused_outcome = match outcome {
        SlashOutcome::Command(AgentCommand::Chat { kind, .. }) => unconscious_refuses_chat(*kind),
        SlashOutcome::Command(
            AgentCommand::Heal { .. }
            | AgentCommand::Emote { .. }
            | AgentCommand::Action {
                kind: kuluu_session::state::ActionKind::CastMagic { .. },
                ..
            },
        ) => true,
        _ => false,
    };
    if refused_word || refused_outcome {
        *outcome = SlashOutcome::Feedback(unconscious_refusal());
    }
}

/// Sends plain chat text. While defeated the reference refuses say, shout and
/// yell text with the unconscious line and sends nothing.
fn send_plain_chat(
    kind: u8,
    text: &str,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
) {
    if unconscious_refuses_chat(kind) && kuluu_render::hud::death_prompt::is_dead(scene_state) {
        slash_writers.feedback.write(
            crate::view_native::command_feedback::CommandFeedbackEmitted(unconscious_refusal()),
        );
        return;
    }
    let area = own_area_short_name(scene_state, slash_writers);
    echo_sent_chat(
        scene_state,
        &mut slash_writers.feedback,
        area,
        kind,
        text.to_string(),
    );
    let send_result = cmd_tx.try_send(AgentCommand::Chat {
        kind,
        text: text.to_string(),
    });
    if let Err(e) = send_result {
        push_debug_chat_line(scene_state, format!("chat dropped (channel issue): {e}"));
    }
}

/// A plain line in the Tell chat mode. A zone load ends the mode's name but
/// not the mode; what the reference does with a line then is unobserved, so it
/// answers with the command error.
fn send_mode_tell(
    text: &str,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
) {
    use crate::view_native::command_feedback::CommandFeedbackEmitted;
    use crate::view_native::command_surface::CommandFeedback;
    let name = slash_writers
        .recent_tells
        .as_deref()
        .and_then(|tells| tells.mode_name());
    let outcome = match name {
        Some(to) => crate::view_native::slash_commands::tell_outcome(
            to,
            text,
            &scene_state.snapshot.blacklist,
        ),
        None => SlashOutcome::Feedback(CommandFeedback::CommandError {
            echo: "/tell".into(),
        }),
    };
    echo_sent_command(&outcome, scene_state, slash_writers);
    match outcome {
        SlashOutcome::Command(command) => {
            let told = match &command {
                AgentCommand::Tell { to, .. } => Some(to.clone()),
                _ => None,
            };
            if let Err(e) = cmd_tx.try_send(command) {
                push_debug_chat_line(scene_state, format!("chat dropped (channel issue): {e}"));
            } else if let (Some(to), Some(tells)) =
                (told, slash_writers.recent_tells.as_deref_mut())
            {
                tells.record(&to);
            }
        }
        SlashOutcome::Feedback(feedback) => {
            slash_writers
                .feedback
                .write(CommandFeedbackEmitted(feedback));
        }
        _ => {}
    }
}

fn unconscious_refusal() -> crate::view_native::command_surface::CommandFeedback {
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
    CommandFeedback::game_message(MessageResource::Errors, error_message::WHILE_UNCONSCIOUS)
}

/// `/map` stays in the world and prints the no-map line when no zone-map row
/// applies to the player's position.
fn refuse_map_without_area(
    outcome: &mut SlashOutcome,
    cell: Option<&kuluu_render::minimap::retail::CurrentMapCell>,
) {
    use crate::view_native::command_surface::{CommandFeedback, MessageResource};
    if matches!(outcome, SlashOutcome::OpenMap) && cell.is_some_and(|c| c.no_applicable_map()) {
        *outcome = SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Refusals,
            ffxi_dat::xistring::refusal_text::NO_MAP_FOR_AREA as u16,
        ));
    }
}

/// The Commands list a closed chat line returns to, or the world. The list
/// returns only while its own target is selected.
fn commands_return_mode(
    checkpoint: Option<kuluu_render::input_mode::CommandsChatReturn>,
    current_target: Option<u32>,
    scene_state: &SceneState,
    slash_writers: &SlashWriters,
) -> InputMode {
    checkpoint
        .filter(|checkpoint| {
            current_target == checkpoint.stack.commands.and_then(|context| context.target)
                && slash_writers
                    .provider_menu
                    .chat_return_valid(checkpoint, &scene_state.snapshot)
        })
        .map_or(InputMode::World, |checkpoint| {
            InputMode::Menu(checkpoint.stack)
        })
}

/// Whether `ev` is a key that moves the keys to the log window.
fn is_window_key(
    bindings: &Bindings,
    ev: &KeyboardInput,
    held: Option<&ButtonInput<KeyCode>>,
) -> bool {
    bindings.matches_logical(Action::SelectActiveWindow, &ev.logical_key)
        || bindings.matches_press(Action::ChordLogWindow, ev.key_code, held)
}

/// The full chat log, as the window key focuses it first. A tabbed layout keeps its tab.
fn first_log_window(
    slash_writers: &mut SlashWriters,
) -> kuluu_render::input_mode::PassiveCursorState {
    if slash_writers.settings.hud.chat_layout != kuluu_render::hud_settings::ChatLayout::Tabbed {
        slash_writers.active_chat_tab.0 = kuluu_render::hud::chat_panel::ChatKind::Social;
    }
    kuluu_render::input_mode::PassiveCursorState::fresh_chat()
}

fn apply_chat_action(
    action: ChatAction,
    mode: &mut InputMode,
    entities: &[kuluu_snapshot::Entity],
    self_pos: kuluu_snapshot::Vec3,
    current_target: Option<u32>,
    target: &mut Target,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    bindings: &mut Bindings,
    keybinds_state: &mut KeybindsStateRes,
    #[cfg(unix)] agent_paused: Option<&super::AgentPaused>,
    session_event_tx: Option<&super::SessionEventTx>,
    fishing_gate: kuluu_render::fishing_spot::FishingGate,
    slash_writers: &mut SlashWriters,
    outcomes: &mut FeatureOutcomes,
) {
    // A line opened from the Link menu leaves with the menu still under it,
    // whether the line was sent or given up, as the reference does.
    let (under, under_cursor, under_menu) = match mode {
        InputMode::Chat(buffer) => (
            buffer.under_link_menu,
            buffer.under_sub_target.clone(),
            buffer.under_menu.clone(),
        ),
        _ => (None, None, None),
    };
    apply_chat_action_in(
        action,
        mode,
        entities,
        self_pos,
        current_target,
        target,
        cmd_tx,
        scene_state,
        bindings,
        keybinds_state,
        #[cfg(unix)]
        agent_paused,
        session_event_tx,
        fishing_gate,
        slash_writers,
        outcomes,
    );
    if let (Some(under), InputMode::World) = (under, &*mode) {
        *mode = InputMode::PassiveCursor(under);
    }
    if let (Some(cursor), InputMode::World) = (under_cursor, &*mode) {
        *mode = InputMode::SubTarget(*cursor);
    }
    if let (Some(menu), InputMode::World) = (under_menu, &*mode) {
        *mode = *menu;
    }
}

/// The facts the information commands read.
fn info_facts<'a>(
    scene_state: &'a SceneState,
    slash_writers: &'a SlashWriters,
) -> crate::view_native::slash_commands::SlashFacts<'a> {
    let snapshot = &scene_state.snapshot;
    crate::view_native::slash_commands::SlashFacts {
        play_time_s: snapshot.play_time_total_s(kuluu_snapshot::recast_now_unix()),
        chat_mode_prefix: slash_writers
            .default_chat_mode
            .as_ref()
            .map(|mode| mode.0.command_prefix()),
        synthesis_history_empty: slash_writers
            .synthesis_screen
            .as_ref()
            .map(|screen| screen.history.is_empty()),
        recasts: snapshot.ability_recasts_received.then_some(
            crate::view_native::slash_commands::RecastFacts {
                timers: &snapshot.ability_recasts,
                now: kuluu_snapshot::recast_now_unix(),
            },
        ),
        blacklist: &snapshot.blacklist,
        ..Default::default()
    }
}

/// The information facts plus the player's own state that gates commands.
fn self_state_facts<'a>(
    mode: &InputMode,
    scene_state: &'a SceneState,
    slash_writers: &'a SlashWriters,
) -> crate::view_native::slash_commands::SlashFacts<'a> {
    let snapshot = &scene_state.snapshot;
    crate::view_native::slash_commands::SlashFacts {
        emote_or_mount_list_open: emote_or_mount_list_open(mode),
        sub_target_open: scene_state.sub_target_open,
        delivery_box: snapshot.delivery_box.as_ref().map(|open| open.box_no),
        trading: snapshot.player_trade.partner.is_some(),
        #[cfg(feature = "enhanced-targetname")]
        cursor_ignores: Some((scene_state.cursor_ignores, snapshot)),
        attack_stance: snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK,
        mounted: snapshot.self_mount.is_some(),
        healing: snapshot.self_server_status == ffxi_proto::decode::animation::HEALING,
        on_chair: ffxi_proto::decode::animation::chair_index(snapshot.self_server_status).is_some(),
        own_status: snapshot.self_server_status,
        charmed: snapshot.self_charmed,
        unconscious: kuluu_render::hud::death_prompt::is_dead(scene_state),
        costume: snapshot
            .status_icons
            .contains(&crate::view_native::slash_commands::COSTUME_EFFECT_ID),
        own_mog_house: snapshot.self_in_mog_house() && !snapshot.self_in_another_mog_house(),
        house_record_pending: snapshot.self_house_record_pending(),
        moogle_menu_held: snapshot.moogle_menu_held,
        mog_house_away: !snapshot.mog_house_in_home_nation(),
        mog_house_open: snapshot.mh_open == Some(true),
        second_floor: snapshot.mog_house_has_second_floor(),
        gardening_omitted: !scene_state.gardening_menu,
        mog_house_layout: snapshot
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.mog_house_menu_level())
            .is_some_and(kuluu_snapshot::MogHouseMenuLevel::is_layout_view),
        in_event: snapshot.dialog.is_some(),
        fishing: self_is_fishing(snapshot),
        in_mog_house: snapshot.self_in_mog_house(),
        dig: Some(crate::view_native::dig_gate::DigFacts::observe(
            snapshot,
            slash_writers.dig_spot.as_deref().is_some_and(|d| d.refused),
        )),
        ..info_facts(scene_state, slash_writers)
    }
}

fn apply_chat_action_in(
    action: ChatAction,
    mode: &mut InputMode,
    entities: &[kuluu_snapshot::Entity],
    self_pos: kuluu_snapshot::Vec3,
    current_target: Option<u32>,
    target: &mut Target,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    bindings: &mut Bindings,
    keybinds_state: &mut KeybindsStateRes,
    #[cfg(unix)] agent_paused: Option<&super::AgentPaused>,
    session_event_tx: Option<&super::SessionEventTx>,
    fishing_gate: kuluu_render::fishing_spot::FishingGate,
    slash_writers: &mut SlashWriters,
    outcomes: &mut FeatureOutcomes,
) {
    match action {
        ChatAction::Stay => {}
        ChatAction::Exit => {
            let (dialog_return, checkpoint) = match mode {
                InputMode::Chat(buffer) => {
                    (buffer.dialog_return.take(), buffer.commands_return.take())
                }
                _ => (None, None),
            };
            if dialog_return.is_some() || scene_state.snapshot.dialog.is_some() {
                *mode = chat_return(dialog_return, scene_state);
                return;
            }
            *mode = commands_return_mode(checkpoint, current_target, scene_state, slash_writers);
        }
        ChatAction::Submit => {
            if let Some(answer) = party_requests::prompt_answer(mode) {
                slash_writers.feedback.write_batch(answer);
                *mode = InputMode::World;
                return;
            }
            let plain_kind = if let InputMode::Chat(buffer) = mode {
                let channel = buffer
                    .channel
                    .or_else(|| slash_writers.default_chat_mode.as_ref().map(|mode| mode.0))
                    .unwrap_or_default();
                if channel != kuluu_render::input_mode::ChatComposeChannel::Tell
                    && !buffer.text.trim().is_empty()
                    && !buffer.text.trim().starts_with('/')
                {
                    match chat::compose_kind(
                        channel,
                        slash_writers.chat_availability.as_deref(),
                        &scene_state.snapshot,
                    ) {
                        Ok(kind) => Some(kind),
                        Err(reason) => {
                            tracing::warn!(
                                prefix = channel.command_prefix(),
                                ?reason,
                                "chat route unavailable; editor retained"
                            );
                            return;
                        }
                    }
                } else {
                    None
                }
            } else {
                return;
            };
            let buffer = match mode {
                InputMode::Chat(b) => std::mem::take(&mut b.text),
                _ => return,
            };
            let dialog_return = match mode {
                InputMode::Chat(b) => b.dialog_return.take(),
                _ => None,
            };
            let trimmed = buffer.trim();
            if trimmed.is_empty() {
                *mode = chat_return(dialog_return, scene_state);
                return;
            }
            slash_writers.chat_history.push(trimmed);
            if trimmed.starts_with('/') {
                let item_table = match (
                    slash_writers.item_icons.as_mut(),
                    slash_writers.item_root.as_ref(),
                ) {
                    (Some(icons), Some(root)) => icons.table(root),
                    _ => None,
                };
                let item_record =
                    |item_no: u16| item_table.as_ref().and_then(|t| t.lookup(item_no));
                let item_names = |item_no: u16| typed_item_names(item_record(item_no), item_no);
                let item_races = |item_no: u16| item_record(item_no).map(|item| item.races_mask);
                let (main_job, main_level) = self_main_job(&scene_state.snapshot);
                let monster_skills = scene_state.snapshot.is_monipulator().then(|| {
                    slash_writers
                        .command_text
                        .as_deref()
                        .map(|text| {
                            catalogue_menu::learned_monster_skills(&scene_state.snapshot, text)
                        })
                        .unwrap_or_default()
                });
                let job_refuses_spell = |id: u16| {
                    spell_refused_for_job(
                        &scene_state.snapshot,
                        slash_writers.spell_catalog.as_deref(),
                        id,
                    )
                };
                let spell_recast_next =
                    |id: u16| catalogue_menu::spell_next(&scene_state.snapshot, id);
                let ability_charges = |id: u16| {
                    ability_groups::charges(
                        &scene_state.snapshot,
                        id,
                        kuluu_snapshot::recast_now_unix(),
                    )
                };
                let mut outcome = parse_slash_with(
                    trimmed,
                    &slash_writers.slash_registry,
                    &slash_writers.command_surface,
                    entities,
                    self_pos,
                    current_target,
                    scene_state.snapshot.zone_id,
                    scene_state.snapshot.self_char_id,
                    &scene_state.snapshot.party,
                    fishing_gate,
                    match scene_state.snapshot.current_goal {
                        Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => {
                            Some(target_id)
                        }
                        _ => None,
                    },
                    scene_state.snapshot.self_pet_targid,
                    crate::view_native::slash_commands::SlashFacts {
                        party_order: party_row_order(slash_writers),
                        spells_known: scene_state
                            .snapshot
                            .spells_known_received
                            .then_some(&scene_state.snapshot.spells_known[..]),
                        job_refuses_spell: Some(&job_refuses_spell),
                        spell_recast_next: Some(&spell_recast_next),
                        ability_charges: Some(&ability_charges),
                        monster_skills: monster_skills.as_deref(),
                        gear: Some(crate::view_native::slash_commands::GearFacts {
                            inventory: scene_state.snapshot.inventory_main(),
                            equipped: &scene_state.snapshot.equipped_refs,
                            main_job,
                            main_level,
                            traits: scene_state.snapshot.job_traits_known.as_deref(),
                            item_names: &item_names,
                            item_races: &item_races,
                        }),
                        sub_target_pick: slash_writers
                            .text_tokens
                            .as_deref()
                            .and_then(text_tokens::TextTokens::pick),
                        last_sub_target: slash_writers
                            .text_tokens
                            .as_deref()
                            .and_then(|t| t.last_sub_target(scene_state.snapshot.zone_id)),
                        abilities: scene_state.snapshot.command_data_received.then_some(
                            crate::view_native::slash_commands::AbilityFacts {
                                job: &scene_state.snapshot.job_abilities_known,
                                pet: &scene_state.snapshot.pet_abilities_known,
                            },
                        ),
                        focus_target: slash_writers.focus_target.as_deref().and_then(|f| f.id()),
                        nearest_non_player: nearest_non_player(scene_state, slash_writers),
                        nearest_player: nearest_player(scene_state, slash_writers),
                        nearest_enemy: nearest_of(
                            crate::view_native::target_selection::nearest::Candidates::Enemies,
                            scene_state,
                            slash_writers,
                        ),
                        ..self_state_facts(mode, scene_state, slash_writers)
                    },
                );
                resolve_line_tokens(&mut outcome, trimmed, scene_state, target.id, slash_writers);
                let word = retail_command_word(trimmed, &slash_writers.command_surface);
                refuse_command_outcomes(
                    &mut outcome,
                    word.as_deref(),
                    scene_state,
                    slash_writers.check_target.open,
                );
                ask_for_abilities(cmd_tx, word.as_deref(), trimmed, slash_writers, scene_state);
                refuse_map_without_area(&mut outcome, slash_writers.map_cell.as_deref());
                refuse_command_over_screen(
                    &mut outcome,
                    word.as_deref(),
                    word.as_deref()
                        .and_then(|word| slash_writers.command_surface.class_for(word)),
                    refusal_by_screen(mode),
                );
                refuse_blacklist_with_window_open(&mut outcome, mode);
                slash_writers.drop_menu_error_echo(&mut outcome);
                tracing::debug!(buffer = %trimmed, outcome = ?outcome, "chat submit: slash");

                echo_sent_command(&outcome, scene_state, slash_writers);

                let mode_override = match &outcome {
                    SlashOutcome::OpenMap => {
                        Some(InputMode::Menu(MenuStack::direct(MenuKind::Map)))
                    }
                    SlashOutcome::OpenBlacklist => {
                        Some(InputMode::Menu(MenuStack::direct(MenuKind::Blacklist)))
                    }
                    SlashOutcome::OpenFriendList => {
                        Some(InputMode::Menu(MenuStack::direct(MenuKind::FriendList)))
                    }
                    SlashOutcome::OpenKeyItems => Some(InputMode::Menu(MenuStack::direct(
                        MenuKind::KeyItemCategories,
                    ))),
                    SlashOutcome::OpenOwnNationMissions
                    | SlashOutcome::OpenProviderDirect { .. } => {
                        mission_journal::open_provider(&outcome, scene_state, slash_writers)
                    }
                    SlashOutcome::OpenSubTarget { action, narrow } => open_slash_sub_target(
                        *action,
                        *narrow,
                        current_target,
                        scene_state,
                        slash_writers.engaged_menu.as_deref_mut(),
                        fishing_gate.is_ready(),
                    ),
                    SlashOutcome::HoldForSubTarget { narrow } => {
                        let pick = open_held_line_sub_target(
                            trimmed,
                            *narrow,
                            current_target,
                            scene_state,
                        );
                        if let (Some(_), Some(tokens)) =
                            (&pick, slash_writers.text_tokens.as_deref_mut())
                        {
                            tokens.hold(trimmed.to_string());
                        }
                        pick
                    }
                    // `/check <pc>` opens the same window the Check menu entry
                    // does; the other check kinds answer in chat only.
                    SlashOutcome::Command(AgentCommand::CheckTarget {
                        target_id,
                        kind: kuluu_session::state::CheckKind::Check,
                        ..
                    }) if entities.iter().any(|e| {
                        e.id == *target_id && e.kind == kuluu_snapshot::EntityKind::Pc
                    }) =>
                    {
                        slash_writers.check_target.open(
                            *target_id,
                            kuluu_render::hud::check_view::wares_focusable(
                                &scene_state.snapshot,
                                *target_id,
                            ),
                        );
                        Some(InputMode::Check)
                    }
                    _ => None,
                };
                slash_writers.note_typed_request(&outcome, trimmed);
                let receipt = apply_slash_outcome(
                    outcome,
                    target,
                    cmd_tx,
                    scene_state,
                    bindings,
                    keybinds_state,
                    #[cfg(unix)]
                    agent_paused,
                    session_event_tx,
                    slash_writers,
                    outcomes,
                );
                if receipt.chat_retained {
                    if let InputMode::Chat(buffer_state) = mode {
                        buffer_state.text = buffer;
                    }
                    return;
                }
                if let Some(next) = mode_override {
                    *mode = next;
                    return;
                }
            } else if let Some(kind) = plain_kind {
                tracing::debug!(text = %trimmed, "chat submit: selected channel");

                send_plain_chat(kind, trimmed, cmd_tx, scene_state, slash_writers);
            } else {
                send_mode_tell(trimmed, cmd_tx, scene_state, slash_writers);
            }
            *mode = chat_return(dialog_return, scene_state);
        }
    }
}

/// The names a typed `/equip` or `/item` word may match: the item record's
/// list and log names, else the built-in name.
fn typed_item_names(item: Option<ffxi_dat::item_dat::ItemStatic>, item_no: u16) -> Vec<String> {
    let names: Vec<String> = item
        .map(|item| [item.name, item.log_name])
        .into_iter()
        .flatten()
        .filter(|name| !name.is_empty())
        .collect();
    if !names.is_empty() {
        return names;
    }
    ffxi_vocab::item_names::lookup(item_no)
        .map(str::to_owned)
        .into_iter()
        .collect()
}

/// The mode a closed chat line returns to. A line opened over an event frame
/// restores its saved cursor; an event frame that arrived under the line
/// takes the keys again on its default cursor; otherwise the line returns to
/// the world.
/// The own echo of chat that a slash command sends.
fn echo_sent_command(
    outcome: &SlashOutcome,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
) {
    match outcome {
        SlashOutcome::Command(AgentCommand::Chat { kind, text }) => {
            let area = own_area_short_name(scene_state, slash_writers);
            echo_sent_chat(
                scene_state,
                &mut slash_writers.feedback,
                area,
                *kind,
                text.clone(),
            );
        }
        SlashOutcome::Command(AgentCommand::Tell { to, text }) => {
            push_local_tell_echo(scene_state, to.clone(), text.clone());
        }
        _ => {}
    }
}

fn chat_return(dialog_return: Option<Box<DialogCursor>>, scene_state: &SceneState) -> InputMode {
    match dialog_return {
        Some(cursor) => InputMode::after_chat(Some(cursor)),
        None if scene_state.snapshot.dialog.is_some() => InputMode::Dialog(DialogCursor::default()),
        None => InputMode::World,
    }
}

/// Prints a refused target action. The reference printed "Target out of range." in
/// [`NOTICE_MESSAGE_CHAT_MODE`] for a door, a town NPC and an Ambuscade Tome
/// (docs/paired-readings-implement-d433-w229-20261227.json), and "You cannot use that command
/// while mounted." in the command error mode.
///
/// [`NOTICE_MESSAGE_CHAT_MODE`]: crate::view_native::command_surface::NOTICE_MESSAGE_CHAT_MODE
fn publish_action_refusal(
    feedback: &mut MessageWriter<crate::view_native::command_feedback::CommandFeedbackEmitted>,
    refusal: target_action::ActionRefusal,
) {
    use crate::view_native::command_feedback::CommandFeedbackEmitted;
    use crate::view_native::command_surface::{
        error_message, CommandFeedback, MessageResource, NOTICE_MESSAGE_CHAT_MODE,
    };
    let line = match refusal {
        target_action::ActionRefusal::OutOfRange => CommandFeedback::ModeLine {
            log_mode: NOTICE_MESSAGE_CHAT_MODE,
            text: kuluu_snapshot::prompt_text::TARGET_OUT_OF_RANGE.into(),
        },
        target_action::ActionRefusal::Mounted => {
            CommandFeedback::game_message(MessageResource::Errors, error_message::WHILE_MOUNTED)
        }
    };
    feedback.write(CommandFeedbackEmitted(line));
}

pub(crate) fn push_system_chat_line(scene_state: &mut SceneState, text: String) {
    scene_state.push_local_toast(system_chat_line(text));
}

/// Logs a client-internal diagnostic and adds it to the opt-in Debug channel,
/// which the chat log shows only when `HudSettings::debug_chat` is on.
pub(super) fn push_debug_chat_line(scene_state: &mut SceneState, text: String) {
    tracing::debug!(%text, "client diagnostic line");
    scene_state.push_local_toast(kuluu_render::snapshot::debug_chat_line(text));
}

/// The short name of the area the player stands in, as a yell prints it.
fn own_area_short_name(scene_state: &SceneState, slash_writers: &SlashWriters) -> Option<String> {
    let zone = scene_state.snapshot.zone_id?;
    let names = slash_writers.zone_short_names.as_deref()?;
    names.get(zone).map(str::to_owned)
}

/// SAVE_CONF MentorFlg in the config word.
const MENTOR_FLAG_BIT: u32 = 1 << 25;

/// Whether the player's mentor flag is on.
fn mentor_flag_on(snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
    snapshot
        .config_word
        .is_some_and(|word| word & MENTOR_FLAG_BIT != 0)
}

/// The rank icon on the player's own Assist echo: only with the mentor flag on
/// and both 0x01B rank bytes set.
fn own_rank_icon(
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<ffxi_proto::assist_channel::RankIcon> {
    let mastery_rank = snapshot.mastery_rank.unwrap_or(0);
    (mentor_flag_on(snapshot) && snapshot.mentor_rank != 0 && mastery_rank != 0)
        .then(|| ffxi_proto::assist_channel::RankIcon::new(snapshot.mentor_rank, mastery_rank))
}

/// Adds the player's own sent line to the chat log. The reference follows a
/// party line sent outside a party with the no-members message
/// (docs/command-sweep-20261111-b.json).
fn echo_sent_chat(
    scene_state: &mut SceneState,
    feedback: &mut MessageWriter<crate::view_native::command_feedback::CommandFeedbackEmitted>,
    area: Option<String>,
    kind: u8,
    text: String,
) {
    use crate::view_native::command_surface::{system_message, CommandFeedback, MessageResource};
    use kuluu_snapshot::{ChatChannel, ChatLine};
    // A roster of one is the solo player.
    if kind == 4 && scene_state.snapshot.party.len() <= 1 {
        feedback.write(
            crate::view_native::command_feedback::CommandFeedbackEmitted(
                CommandFeedback::game_message(
                    MessageResource::System,
                    system_message::NO_PARTY_MEMBERS,
                ),
            ),
        );
    }
    let channel = match kind {
        0 => ChatChannel::Say,
        1 => ChatChannel::Shout,
        4 => ChatChannel::Party,
        5 => ChatChannel::Linkshell,
        27 => ChatChannel::Linkshell2,
        ffxi_proto::map::chat_kind::ASSIST_J => ChatChannel::AssistJ,
        ffxi_proto::map::chat_kind::ASSIST_E => ChatChannel::AssistE,
        0x1A => ChatChannel::Yell,
        k if k == ffxi_proto::map::chat_kind::UNITY => ChatChannel::Unity,
        k if k == ffxi_proto::map::chat_kind::EMOTION => ChatChannel::Emote,
        _ => ChatChannel::Other,
    };
    let mut sender = scene_state
        .snapshot
        .char_name
        .clone()
        .unwrap_or_else(|| "you".into());
    if matches!(channel, ChatChannel::AssistJ | ChatChannel::AssistE) {
        if let Some(icon) = own_rank_icon(&scene_state.snapshot) {
            sender.insert(0, icon.marker());
        }
    }
    if channel == ChatChannel::Yell {
        if let Some(area) = area {
            sender = format!("{sender}[{area}]");
        }
    }
    scene_state.push_local_toast(ChatLine {
        spans: Vec::new(),
        channel,
        sender,
        text: ffxi_proto::text::as_sent(&text),
        server_ts: 0,
        local_seq: 0,
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    });
}

fn push_local_tell_echo(scene_state: &mut SceneState, to: String, text: String) {
    use kuluu_snapshot::{ChatChannel, ChatLine};
    scene_state.push_local_toast(ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::Tell,
        // The reference prints a sent tell as ">>Recipient : text". A blank
        // sender draws the text bare, so the whole line goes in `text`.
        sender: String::new(),
        text: format!(">>{to} : {}", ffxi_proto::text::as_sent(&text)),
        server_ts: 0,
        local_seq: 0,
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    });
}

/// Closes the sub-target picker once its wait has ended: a Switch Target
/// answer landed or lapsed, the main target left, or the Items list it came
/// from belongs to an earlier zone or character.
fn close_settled_sub_target(
    mode: &mut InputMode,
    target: Option<u32>,
    scene: &SceneState,
    menu_owner: Option<&mut EngagedActionMenuOwner>,
) {
    let InputMode::SubTarget(st) = mode else {
        return;
    };
    let switches = st.action.switches_battle_target();
    let main_target_gone = switches && st.pending_switch.is_none() && target.is_none();
    let item_list_gone = st
        .item_origin
        .as_ref()
        .is_some_and(|origin| !origin.is_current(&scene.snapshot));
    let close = main_target_gone
        || item_list_gone
        || st.pending_switch.is_some_and(|sent| {
            target == Some(sent)
                || st
                    .pending_since
                    .is_some_and(|since| since.elapsed() >= SWITCH_ANSWER_TIMEOUT)
        });
    if close {
        *mode = match (&*st.return_to, target) {
            (InputMode::Menu(stack), Some(id))
                if switches
                    && scene.snapshot.self_server_status
                        == ffxi_proto::decode::animation::ATTACK =>
            {
                let can_fish = stack.commands.is_some_and(|context| context.can_fish);
                menu_owner
                    .and_then(|owner| owner.typed_switch_menu(scene, Some(id), can_fish))
                    .unwrap_or(InputMode::World)
            }
            _ => InputMode::World,
        };
    }
}

/// Menu actions that take the sub-target confirm step before firing:
/// every spell, ability, weapon skill, ranged attack and usable item, SELF-only
/// ones included (the cursor lands on the player and waits for Enter). Move,
/// equip, emote and the mount/dig toggles act without a target and dispatch
/// immediately. Unverified lead (untracked note
/// 2026-09-21-action-confirm-and-locks.md): does the reference confirm the same
/// set?
fn sub_target_action_for(
    action: kuluu_render::hud::menu::DynamicMenuAction,
) -> Option<kuluu_render::input_mode::SubTargetAction> {
    use kuluu_render::hud::menu::DynamicMenuAction as A;
    use kuluu_render::input_mode::SubTargetAction as S;
    match action {
        A::CastSpell { spell_id } => Some(S::Spell(spell_id)),
        A::JobAbility { ability_id } | A::PetAbility { ability_id } => Some(S::Ability(ability_id)),
        A::Weaponskill { skill_id } => Some(S::WeaponSkill(skill_id)),
        A::MonsterSkill { skill_id } => Some(S::MonsterSkill(skill_id)),
        A::RangedAttack => Some(S::Ranged),
        // Both act on the player, so neither opens the sub-target cursor.
        A::Dismount | A::ChocoboDig | A::Mount { .. } => None,
        A::UseItem {
            container,
            index,
            item_no,
        } => Some(S::Item {
            container,
            index,
            item_no,
        }),
        A::MoveItem { .. } => None,
        A::OpenItemAction { .. } => None,
        A::DropItem { .. } => None,
        A::EquipItem { .. } | A::SelectEquipmentItem { .. } => None,
        A::KeyItemCategory { .. } | A::KeyItem { .. } => None,
        A::Emote { .. } | A::TreasureSlot { .. } => None,
    }
}

/// Inverse of `sub_target_action_for`, used to fire the pending action once
/// the sub-target cursor is confirmed. Job vs pet ability collapses to
/// JobAbility; their dispatch is identical. PickSub does not fire an action:
/// handle_sub_target_key stores the candidate in the sub slot before this is
/// ever called.
fn dynamic_action_for(
    action: kuluu_render::input_mode::SubTargetAction,
) -> kuluu_render::hud::menu::DynamicMenuAction {
    use kuluu_render::hud::menu::DynamicMenuAction as A;
    use kuluu_render::input_mode::SubTargetAction as S;
    match action {
        S::Spell(spell_id) => A::CastSpell { spell_id },
        S::Ability(ability_id) => A::JobAbility { ability_id },
        S::WeaponSkill(skill_id) => A::Weaponskill { skill_id },
        S::MonsterSkill(skill_id) => A::MonsterSkill { skill_id },
        S::Ranged => A::RangedAttack,
        S::Item {
            container,
            index,
            item_no,
        } => A::UseItem {
            container,
            index,
            item_no,
        },
        S::PickSub | S::TypedAttack => unreachable!("PickSub is resolved before dispatch"),
        S::Trade { .. } => unreachable!("Trade is resolved by handle_trade_pick_key"),
        S::HeldLine => unreachable!("TextTokenPlugin confirms a held line"),
        S::Check => unreachable!("handle_sub_target_key sends the check"),
    }
}

/// Publishes the wire heading the camera looks along, for the sub-target
/// cursor's view-sweep order. Writes only on a change so readers of the scene
/// state see no spurious change.
pub(crate) fn publish_camera_heading_system(
    camera: Query<&Transform, With<kuluu_render::OperatorCamera>>,
    chase: Option<Res<kuluu_render::ChaseCamera>>,
    mut scene_state: ResMut<SceneState>,
) {
    let standoff = chase.map_or(0.0, |c| c.distance);
    if scene_state.camera_standoff != standoff {
        scene_state.camera_standoff = standoff;
    }
    let Ok(transform) = camera.single() else {
        return;
    };
    scene_state.bypass_change_detection().camera_eye = Some(transform.translation);
    let forward = transform.forward();
    let yaw = (-forward.x).atan2(-forward.z);
    let heading = kuluu_render::heading_for_yaw(yaw);
    if scene_state.camera_forward_heading != heading {
        scene_state.camera_forward_heading = heading;
    }
}

/// Next or previous id in the party list, wrapping. A cursor off the list
/// steps from the caster. With no party the cursor returns to the caster.
fn party_list_step(party: &[u32], self_id: u32, from: Option<u32>, reverse: bool) -> Option<u32> {
    if party.len() < 2 || !party.contains(&self_id) {
        return Some(self_id);
    }
    let at = from
        .and_then(|id| party.iter().position(|p| *p == id))
        .or_else(|| party.iter().position(|p| *p == self_id))?;
    let n = party.len();
    let next = if reverse {
        (at + n - 1) % n
    } else {
        (at + 1) % n
    };
    Some(party[next])
}

/// Party-list ids of the caster's own party, in list order, that are in reach.
fn typed_party_ids(
    scene: &SceneState,
    ents: &[kuluu_render::sub_target::SubTargetEntity],
) -> Vec<u32> {
    let snap = &scene.snapshot;
    let own = snap
        .party
        .iter()
        .find(|m| Some(m.id) == snap.self_char_id)
        .map_or(0, |m| m.party_no);
    snap.party
        .iter()
        .filter(|m| m.party_no == own && ents.iter().any(|e| e.id == m.id && !e.is_dead))
        .map(|m| m.id)
        .collect()
}

/// The offset a confirm sends: the ground point relative to the target, and zero
/// while no move key set a point.
fn ground_offset(
    state: &kuluu_render::input_mode::SubTargetState,
    target: u32,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> kuluu_snapshot::Vec3 {
    let at = (state.candidate == Some(target))
        .then(|| kuluu_render::input_mode::GroundPoint::of(state))
        .flatten();
    let origin = ground_target::actor_pos(snapshot, target);
    ground_target::offset(at, origin)
}

/// The key bindings, held keys and targeting sources a cursor step reads.
type CursorStepInputs<'a, 'w> = (
    &'a Option<Res<'w, KeybindsStateRes>>,
    &'a Bindings,
    &'a Option<Res<'w, ButtonInput<KeyCode>>>,
    CursorPickSources<'a>,
);

/// Steps the cursor for one key: a targeting key on any cursor it reaches, else a
/// typed spell cursor's own keys. Bound Target Cursor Up/Down keys
/// walk the party list, and bound Left/Right keys and Tab walk the actors
/// left to right on screen. Returns whether the key was
/// consumed.
fn cursor_step_key(
    state: &mut kuluu_render::input_mode::SubTargetState,
    scene: &SceneState,
    (key_assignments, bindings, held, sources): CursorStepInputs,
    ev: &KeyboardInput,
) -> bool {
    if target_key_over_cursor(state, ev.key_code, bindings, scene, &sources) {
        return true;
    }
    let key = &ev.logical_key;
    let bound = key_assignments.as_deref().and_then(|k| {
        let tables = k.persisted.assignments_for(scene.snapshot.self_char_id);
        tables.target_cursor_key(key)
    });
    if let Some(cursor) = state.party.as_mut() {
        use kuluu_render::keybinds::TargetCursorKey as K;
        match bound {
            Some(K::Up) => cursor.step(true),
            Some(K::Down) => cursor.step(false),
            Some(K::Left | K::Right) => {}
            None => return false,
        }
        return true;
    }
    if !state.typed_spell {
        return false;
    }
    let which = bound;
    let tab = bindings.matches_logical(Action::CycleTarget, key);
    if which.is_none() && !tab {
        return false;
    }
    let shift = held
        .as_ref()
        .is_some_and(|h| h.pressed(KeyCode::ShiftLeft) || h.pressed(KeyCode::ShiftRight));
    step_typed_spell_cursor(state, scene, which, shift);
    true
}

/// The chat key opens a slash line over the sub-target cursor. The cursor stays
/// up under the line, and closing the line returns to it.
fn chat_over_cursor(
    bindings: &Bindings,
    key_code: KeyCode,
    state: &kuluu_render::input_mode::SubTargetState,
) -> Option<InputMode> {
    if !bindings.matches_keycode(Action::OpenChatCommand, key_code) {
        return None;
    }
    // The key that opens the line is not delivered to the editor.
    let mut line = ChatBuffer::with_prefix("/");
    line.origin = kuluu_render::input_mode::ChatOrigin::World;
    line.under_sub_target = Some(Box::new(state.clone()));
    Some(InputMode::Chat(line))
}

/// A chat key opens a line over a window, which stays up under the line;
/// closing the line returns to it. Over the Items window and the Status screen
/// Space opens an empty line and `/` a line holding `/`
/// (docs/chat-key-tab-netarrow-reference-implement-084c-w489-20261225.json).
/// Over the Equipment window only `/` is taken: Space was not observed there.
fn chat_over_window(
    bindings: &Bindings,
    key: &Key,
    key_code: KeyCode,
    stack: &MenuStack,
) -> Option<InputMode> {
    let window = InputMode::Menu(stack.clone());
    let listed = matches!(
        stack.current().map(|level| level.kind),
        Some(MenuKind::Items | MenuKind::Status)
    );
    let mut line = if listed && bindings.matches_logical(Action::OpenChat, key) {
        ChatBuffer::from_world()
    } else if bindings.matches_keycode(Action::OpenChatCommand, key_code)
        && (listed || window.equipment_window_open())
    {
        let mut line = ChatBuffer::with_prefix("/");
        line.origin = kuluu_render::input_mode::ChatOrigin::World;
        line
    } else {
        return None;
    };
    line.under_menu = Some(Box::new(window));
    Some(InputMode::Chat(line))
}

/// One cursor step. `which` is `None` for Tab; `shift` reverses Tab.
fn step_typed_spell_cursor(
    state: &mut kuluu_render::input_mode::SubTargetState,
    scene: &SceneState,
    which: Option<kuluu_render::keybinds::TargetCursorKey>,
    shift: bool,
) {
    use kuluu_render::keybinds::TargetCursorKey as K;
    let flags = ffxi_vocab::valid_target::TargetFlags(state.flags);
    let ents = gather_filtered_sub_targets(scene, state.candidate_filter);
    state.pending_switch = None;
    state.pending_since = None;
    let next = match which {
        // A narrowed cursor such as `<stnpc>` leaves the caster out, and then
        // there is no party list to walk.
        Some(K::Up | K::Down) => ents.iter().find(|e| e.is_self).and_then(|caster| {
            let party = typed_party_ids(scene, &ents);
            party_list_step(&party, caster.id, state.candidate, which == Some(K::Up))
        }),
        Some(K::Left | K::Right) => kuluu_render::sub_target::step_screen_side(
            flags,
            state.candidate,
            &ents,
            which == Some(K::Left),
        ),
        None => kuluu_render::sub_target::cycle_screen_ring(flags, state.candidate, &ents, shift),
    };
    if next.is_some() {
        state.candidate = next;
    }
}

fn open_slash_sub_target(
    action: kuluu_render::input_mode::SubTargetAction,
    narrow: Option<ffxi_vocab::valid_target::TargetFlags>,
    current_target: Option<u32>,
    scene: &mut SceneState,
    owner: Option<&mut EngagedActionMenuOwner>,
    can_fish: bool,
) -> Option<InputMode> {
    if matches!(action, kuluu_render::input_mode::SubTargetAction::Spell(_)) {
        return open_typed_spell_sub_target(action, narrow, current_target, scene);
    }
    let mut pick =
        open_sub_target_narrowed(action, narrow, current_target, scene, InputMode::World)?;
    if let (kuluu_render::input_mode::SubTargetAction::TypedAttack, InputMode::SubTarget(state)) =
        (action, &mut pick)
    {
        if let Some(menu) =
            owner.and_then(|owner| owner.typed_switch_menu(scene, current_target, can_fish))
        {
            *state.return_to = menu;
        }
    }
    Some(pick)
}

/// How long a Switch Target confirm waits for the server's 0x058
/// (`vendor/server/src/map/packets/s2c/0x058_assist.cpp`) before the picker
/// closes on its own; the answer lands within one AI tick, so this only
/// covers the server refusing with a rejection line instead.
const SWITCH_ANSWER_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// The wire pair of a picked id: its entity, else its party row, since a member
/// in another zone has no entity here.
fn named_target(
    entities: &[kuluu_snapshot::Entity],
    snapshot: &kuluu_snapshot::SceneSnapshot,
    id: Option<u32>,
) -> Option<(u32, u16)> {
    let id = id?;
    let entity = entities.iter().find(|e| e.id == id);
    entity.map(|e| (e.id, e.act_index)).or_else(|| {
        let member = snapshot.party.iter().find(|m| m.id == id);
        member.map(|m| (m.id, m.target_index(snapshot.zone_id)))
    })
}

/// Cues a confirmed sub-target pick and records it for a macro that waits on it.
fn accept_sub_target_pick(writers: &mut SlashWriters) {
    play_target_confirm(writers);
    if let Some(picks) = writers.sub_target_picks.as_deref_mut() {
        picks.record();
    }
}

/// The cue of a confirm the target window accepted.
fn play_target_confirm(writers: &mut SlashWriters) {
    play_cue(writers, |table| table.target_confirm);
}

fn play_cue(
    writers: &mut SlashWriters,
    pick: fn(&kuluu_render::audio::SystemSfxTable) -> Option<u32>,
) {
    if let Some(se_id) = writers.sfx_table.as_deref().and_then(pick) {
        writers
            .sfx_event
            .write(kuluu_render::audio::SfxEvent::new(se_id));
    }
}

/// Retail sub-target cursor keys: Tab/arrows cycle valid candidates in
/// distance order, Enter fires the pending action at the candidate, Esc
/// returns to the originating menu with its cursor preserved. A Switch Target
/// confirm is gated by the local engage pre-checks, the only range/claim gate
/// on that path: a candidate the server would refuse at the next swing
/// (36/12 + disengage) does not leave the client — the server keeps swinging
/// the current target and the cursor stays up. Re-picking cancels the
/// in-flight switch: the sent 0x058
/// (vendor/server/src/map/packets/s2c/0x058_assist.cpp) may still land the
/// main target, but the picker stays up for the new choice.
/// The retail keys are unverified here.
fn handle_sub_target_key(
    key: &Key,
    bindings: &Bindings,
    state: &mut kuluu_render::input_mode::SubTargetState,
    scene_state: &mut SceneState,
    entities: &[kuluu_snapshot::Entity],
    cmd_tx: &Sender<AgentCommand>,
    item_boundary: Option<&super::slash_commands::ItemSubmissionBoundary>,
    target: &mut Target,
    confirmed: &mut bool,
) -> Option<InputMode> {
    use ffxi_vocab::valid_target::TargetFlags;
    use kuluu_render::input_mode::SubTargetAction;
    use kuluu_render::sub_target;

    let flags = TargetFlags(state.flags);
    let ents = gather_filtered_sub_targets(scene_state, state.candidate_filter);

    // Entities move and die while the cursor is up; re-park on the nearest
    // valid candidate if ours stopped qualifying.
    if let Some(id) = state.candidate {
        let still_valid = ents
            .iter()
            .any(|e| e.id == id && sub_target::entity_valid(flags, e));
        if !still_valid {
            state.candidate = sub_target::initial_candidate(flags, None, &ents);
        }
    }

    if let Some(cursor) = state.party.as_mut() {
        if party_cursor::row_key(key, bindings, cursor) {
            return None;
        }
    }

    // A typed spell cursor ignores the arrows (they turn the camera in the
    // reference under Compact 2); cursor_step_key took its other keys.
    let arrows = !state.typed_spell;
    let forward = bindings.matches_logical(Action::CycleTarget, key)
        || (arrows
            && (bindings.matches_logical(Action::NavDown, key)
                || bindings.matches_logical(Action::NavRight, key)));
    let reverse = arrows
        && (bindings.matches_logical(Action::NavUp, key)
            || bindings.matches_logical(Action::NavLeft, key));
    if forward || reverse {
        state.pending_switch = None;
        state.pending_since = None;
        // An empty pool keeps the cursor where it is.
        if let Some(next) = sub_target::cycle_candidate(flags, state.candidate, &ents, reverse) {
            state.candidate = Some(next);
        }
        return None;
    }

    if bindings.matches_logical(Action::NavConfirm, key)
        || bindings.matches_logical(Action::ConfirmAction, key)
    {
        // Any filled row confirms: the reference checks no range, zone or life.
        let row_pick = state.party.is_some();
        let picked = match &state.party {
            Some(cursor) => cursor.member(),
            None => state.candidate,
        };
        let Some(id) = picked else {
            push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
            return None;
        };
        if state.action.switches_battle_target() {
            // "Switch Target" asks the server to move the battle target: c2s
            // 0x01A ChangeTarget, whose engaged branch is a bare
            // setBattleTarget with no entry validation and no swing-delay
            // gate (vendor/server/src/map/ai/ai_container.cpp
            // CAIContainer::Internal_ChangeTarget). The server's 0x058 echo —
            // one AI tick later — lands it in the main target slot
            // (apply_server_retarget_system), so the picker holds until then.
            let Some(ent) = entities.iter().find(|e| e.id == id) else {
                push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
                return None;
            };
            if state.action == SubTargetAction::PickSub
                && crate::view_native::engage::claimed_by_other(
                    ent,
                    scene_state.snapshot.self_char_id,
                    &scene_state.snapshot.party,
                )
            {
                push_system_chat_line(scene_state, crate::view_native::engage::CLAIMED_LINE.into());
                return None;
            }
            if let Err(err) = cmd_tx.try_send(AgentCommand::Action {
                target_id: id,
                target_index: ent.act_index,
                kind: ActionKind::ChangeTarget,
            }) {
                push_system_chat_line(
                    scene_state,
                    format!("[menu] Switch Target dispatch dropped: {err}"),
                );
                return None;
            }
            state.pending_switch = Some(id);
            state.pending_since = Some(std::time::Instant::now());
            *confirmed = true;
            return None;
        }
        if state.action == SubTargetAction::Check {
            let Some(ent) = entities.iter().find(|e| e.id == id) else {
                push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
                return None;
            };
            if let Err(err) = cmd_tx.try_send(AgentCommand::CheckTarget {
                target_id: id,
                target_index: ent.act_index,
                kind: CheckKind::Check,
            }) {
                push_system_chat_line(scene_state, format!("[menu] Check dispatch dropped: {err}"));
                return None;
            }
            *confirmed = true;
            return Some((*state.return_to).clone());
        }
        let ground_offset = ground_offset(state, id, &scene_state.snapshot);
        let submitted = dispatch_dynamic_menu_action(
            dynamic_action_for(state.action),
            Some(id),
            ground_offset,
            entities,
            cmd_tx,
            scene_state,
            item_boundary,
        );
        *confirmed = row_pick || submitted == DynamicActionSubmission::Submitted;
        // An Items window use returns to its list. The server's refusal of
        // a sent use arrives while that list is up, as in the reference.
        if let Some(origin) = state.item_origin.take() {
            if origin.is_current(&scene_state.snapshot) {
                // Back on the Items list, the pick stays the target
                // (docs/items-window-observations.md). In a fight the enemy
                // stays the target.
                if scene_state.snapshot.self_server_status != ffxi_proto::decode::animation::ATTACK
                {
                    target.id = Some(id);
                }
                return Some(InputMode::Menu(origin.list));
            }
            return Some(InputMode::World);
        }
        // A confirmed ability becomes the main target when none was set.
        // A use on the own character waits for its start receipt, in
        // [`crate::view_native::auto_target::self_use_target_system`].
        if submitted == DynamicActionSubmission::Submitted
            && matches!(state.action, SubTargetAction::Ability(_))
            && target.id.is_none()
            && scene_state.snapshot.self_char_id != Some(id)
        {
            target.id = Some(id);
        }
        if submitted == DynamicActionSubmission::Submitted {
            if let Some(continuation) = state
                .provider_origin
                .as_ref()
                .and_then(|origin| origin.confirm_to.as_ref())
            {
                return Some(InputMode::Menu(continuation.clone()));
            }
        }
        return Some(InputMode::World);
    }

    if bindings.matches_logical(Action::NavCancel, key) {
        return Some((*state.return_to).clone());
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DynamicActionSubmission {
    Submitted,
    NotSubmitted,
}

/// The request of a weapon skill row or a monster skill row.
fn skill_request(
    action: kuluu_render::hud::menu::DynamicMenuAction,
    skill_id: u32,
) -> (&'static str, ActionKind) {
    match action {
        kuluu_render::hud::menu::DynamicMenuAction::MonsterSkill { .. } => {
            ("monsterskill", ActionKind::MonsterSkill { skill_id })
        }
        _ => ("weaponskill", ActionKind::Weaponskill { skill_id }),
    }
}

/// Fires a confirmed dynamic-menu action. OpenItemAction and DropItem are
/// pushed as submenus by confirm_menu_at_cursor and do not dispatch here.
fn dispatch_dynamic_menu_action(
    action: kuluu_render::hud::menu::DynamicMenuAction,
    target_id: Option<u32>,
    // The spell's ground point relative to its target; zero for any other action.
    ground_offset: kuluu_snapshot::Vec3,
    entities: &[kuluu_snapshot::Entity],
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    item_boundary: Option<&super::slash_commands::ItemSubmissionBoundary>,
) -> DynamicActionSubmission {
    use kuluu_render::hud::menu::DynamicMenuAction as A;
    // Refuse an ability still on recast client-side (retail, unverified, blocks it locally rather
    // than sending it and getting the server's "wait longer" reject).
    let now_unix = kuluu_snapshot::recast_now_unix();
    if let Some(remaining) = kuluu_render::hud::menu::action_recast_remaining(
        &scene_state.snapshot.ability_recasts,
        &action,
        now_unix,
    ) {
        push_system_chat_line(
            scene_state,
            format!(
                "Unable to use that ability. ({} remaining)",
                kuluu_render::hud::format_timer(remaining)
            ),
        );
        return DynamicActionSubmission::NotSubmitted;
    }
    let self_char_id = scene_state.snapshot.self_char_id;
    let named = named_target(entities, &scene_state.snapshot, target_id);
    let pick_target = |require: bool| -> Option<(u32, u16)> {
        if let Some(named) = named {
            return Some(named);
        }
        if require {
            return None;
        }

        let me_id = self_char_id?;
        let me = entities.iter().find(|e| e.id == me_id)?;
        Some((me.id, me.act_index))
    };
    let self_target = || -> Option<(u32, u16)> {
        let me_id = self_char_id?;
        let me = entities.iter().find(|e| e.id == me_id)?;
        Some((me.id, me.act_index))
    };

    let (kind_name, cmd) = match action {
        A::CastSpell { spell_id } => {
            let self_only =
                ffxi_vocab::valid_target::spell(spell_id).is_some_and(|f| f.is_self_only());
            let resolved = if self_only {
                self_target()
            } else {
                pick_target(false)
            };
            let Some((tid, tidx)) = resolved else {
                push_system_chat_line(
                    scene_state,
                    "[menu] cast: no target and self not resolved yet".into(),
                );
                return DynamicActionSubmission::NotSubmitted;
            };
            (
                "cast",
                AgentCommand::Action {
                    target_id: tid,
                    target_index: tidx,
                    // The position is an offset from the target; a confirm without a
                    // ground pointer sends zero
                    // (docs/groundtargetst-pointer-paired-observations-20261202.json, gts-9).
                    kind: ActionKind::CastMagic {
                        spell_id: spell_id as u32,
                        pos_x: ground_offset.x,
                        pos_y: ground_offset.y,
                        pos_z: ground_offset.z,
                    },
                },
            )
        }
        A::JobAbility { ability_id } | A::PetAbility { ability_id } => {
            let self_only =
                ffxi_vocab::valid_target::ability(ability_id).is_some_and(|f| f.is_self_only());
            let resolved = if self_only {
                self_target()
            } else {
                pick_target(false)
            };
            let Some((tid, tidx)) = resolved else {
                push_system_chat_line(scene_state, "[menu] ability: no target".into());
                return DynamicActionSubmission::NotSubmitted;
            };
            (
                "ability",
                AgentCommand::Action {
                    target_id: tid,
                    target_index: tidx,
                    kind: ActionKind::JobAbility {
                        ability_id: ability_id as u32,
                    },
                },
            )
        }
        A::Weaponskill { skill_id } | A::MonsterSkill { skill_id } => {
            let (label, kind) = skill_request(action, u32::from(skill_id));
            let Some((tid, tidx)) = pick_target(true) else {
                push_system_chat_line(
                    scene_state,
                    format!("[menu] {label}: requires a battle target"),
                );
                return DynamicActionSubmission::NotSubmitted;
            };
            (
                label,
                AgentCommand::Action {
                    target_id: tid,
                    target_index: tidx,
                    kind,
                },
            )
        }
        A::RangedAttack => {
            let Some((tid, tidx)) = pick_target(true) else {
                push_system_chat_line(
                    scene_state,
                    "[menu] ranged attack: requires a battle target".into(),
                );
                return DynamicActionSubmission::NotSubmitted;
            };
            (
                "ranged",
                AgentCommand::Action {
                    target_id: tid,
                    target_index: tidx,
                    kind: ActionKind::Shoot,
                },
            )
        }
        A::Dismount | A::ChocoboDig | A::Mount { .. } => {
            let Some((tid, tidx)) = self_target() else {
                push_system_chat_line(scene_state, "[menu] mount: self not resolved yet".into());
                return DynamicActionSubmission::NotSubmitted;
            };
            let (label, kind) = match action {
                A::Dismount => ("dismount", ActionKind::Dismount),
                A::Mount { mount_id } => (
                    "mount",
                    ActionKind::Mount {
                        mount_id: u32::from(mount_id),
                    },
                ),
                _ => ("chocobo dig", ActionKind::ChocoboDig),
            };
            (
                label,
                AgentCommand::Action {
                    target_id: tid,
                    target_index: tidx,
                    kind,
                },
            )
        }
        A::UseItem {
            container,
            index,
            item_no,
        } => {
            let (tid, tidx) = pick_target(false).unwrap_or((0, 0));
            (
                "useitem",
                AgentCommand::UseItem {
                    container,
                    slot: index,
                    item_no: item_no as u32,
                    target_id: tid,
                    target_index: tidx,
                },
            )
        }
        A::MoveItem {
            quantity,
            from_container,
            from_slot,
            to_container,
            item_no: _,
        } => (
            "moveitem",
            AgentCommand::MoveItem {
                quantity,
                from_container,
                to_container,
                from_slot,
                to_slot: None,
            },
        ),
        A::Emote { emote_id } => {
            use ffxi_proto::map::emote;
            // Untargeted unless something is selected (UniqueNo/ActIndex 0).
            let target = target_id.and_then(|id| entities.iter().find(|e| e.id == id));
            let param = match emote_id {
                id if id == emote::BELL => emote::BELL_DEFAULT_NOTE,
                id if id == emote::JOB => {
                    let main_job = scene_state
                        .snapshot
                        .self_char_id
                        .and_then(|id| scene_state.snapshot.party.iter().find(|m| m.id == id))
                        .map(|m| m.main_job)
                        .unwrap_or(0);
                    if main_job == 0 {
                        push_system_chat_line(scene_state, "[menu] jobemote: job unknown".into());
                        return DynamicActionSubmission::NotSubmitted;
                    }
                    emote::JOB_PARAM_BASE + (main_job as u16 - 1)
                }
                _ => 0,
            };
            (
                "emote",
                AgentCommand::Emote {
                    emote_id,
                    mode: emote::mode::ALL,
                    param,
                    target_id: target.map(|e| e.id),
                    target_index: target.map(|e| e.act_index),
                },
            )
        }
        A::OpenItemAction { .. } | A::DropItem { .. } | A::SelectEquipmentItem { .. } => {
            return DynamicActionSubmission::NotSubmitted;
        }
        // Handled in confirm_menu_at_cursor (they push the next menu level).
        A::KeyItemCategory { .. } | A::KeyItem { .. } | A::TreasureSlot { .. } => {
            return DynamicActionSubmission::NotSubmitted;
        }
        A::EquipItem {
            container,
            container_index,
            equip_slot,
            item_no,
        } => {
            let already_equipped = scene_state
                .snapshot
                .equipped
                .get(equip_slot as usize)
                .copied()
                .flatten()
                == Some(item_no)
                && scene_state
                    .snapshot
                    .equipped_refs
                    .get(equip_slot as usize)
                    .copied()
                    .flatten()
                    == Some(kuluu_snapshot::EquippedRef {
                        container,
                        container_index,
                    });
            if already_equipped {
                // Re-selecting the item already in this slot toggles it off.
                // LSB unequips when slotID (container_index) is 0, regardless of
                // container: vendor/server/src/map/utils/charutils.cpp EquipItem
                // ("slotID of zero = unequip"). LOC_INVENTORY (0) always passes
                // the equip_set container validation.
                (
                    "unequip",
                    AgentCommand::Equip {
                        container: 0,
                        container_index: 0,
                        equip_slot,
                    },
                )
            } else {
                (
                    "equip",
                    AgentCommand::Equip {
                        container,
                        container_index,
                        equip_slot,
                    },
                )
            }
        }
    };
    let equips = matches!(cmd, AgentCommand::Equip { .. });
    if let Err(e) = super::slash_commands::submit_action(
        item_boundary,
        cmd_tx,
        cmd,
        |_: &super::slash_commands::ItemUseRequest| {},
    ) {
        push_system_chat_line(scene_state, format!("[menu] {kind_name} dropped: {e}"));
        DynamicActionSubmission::NotSubmitted
    } else {
        if equips {
            ask_status_after_equip(cmd_tx);
        }
        DynamicActionSubmission::Submitted
    }
}

/// The status pane beside the Equipment list asks again after a change made in the window.
/// `/equip` and an equipment set ask for nothing (docs/charts/packet-request-bytes.md).
fn ask_status_after_equip(cmd_tx: &Sender<AgentCommand>) {
    let _ = cmd_tx.try_send(AgentCommand::RequestCharacterStatus {
        equipment_opened: false,
    });
}

/// Sends the choice to the session. Returns true for the Mog Menu's Storage
/// row: the session closes the menu from the same choice, and the viewer
/// opens the Moogle's Storage list. In the hold after a job choice the session
/// refuses the row.
fn confirm_dialog_choice(
    choice: u32,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    let mut open_storage = false;
    if let Some(d) = scene_state.snapshot.dialog.as_ref() {
        if !scene_state.gardening_menu && mog_menu_gardening_row(d, choice) {
            return false;
        }
        // The player answered the frame manually: the auto-enter clock holds
        // its fire while this timestamp is inside its guard window, so the
        // session's round-trip can't double-advance (auto_enter.rs).
        scene_state.last_manual_dialog_advance = Some(std::time::Instant::now());
        open_storage = mog_menu_storage_row(d, choice) && !scene_state.snapshot.moogle_menu_held;
        // EVENT_END validates against the event id, which the trigger carries in
        // EventPara (event_num is the zone) — see event_trigger in session/mod.rs.
        let _ = cmd_tx.try_send(AgentCommand::EndEventChoice {
            event_id: d.npc_id,
            act_index: d.act_index,
            event_num: d.event_para,
            choice,
        });
    }
    open_storage
}

fn mog_menu_gardening_row(d: &kuluu_snapshot::DialogState, choice: u32) -> bool {
    use kuluu_session::local_menu::GARDENING_ROW;
    d.is_mog_house_root_menu()
        && d.choices.get(choice as usize).map(String::as_str) == Some(GARDENING_ROW)
}

fn mog_menu_storage_row(d: &kuluu_snapshot::DialogState, choice: u32) -> bool {
    use kuluu_session::local_menu::STORAGE_ROW;
    d.is_mog_house_root_menu()
        && d.choices.get(choice as usize).map(String::as_str) == Some(STORAGE_ROW)
}

/// The mouse-activation streams `mouse_nav_dispatch_system` consumes, bundled
/// to stay inside Bevy's 16-parameter system limit.
#[derive(SystemParam)]
pub struct MouseNavEvents<'w, 's> {
    pub menu: MessageReader<'w, 's, kuluu_render::hud::menu::MenuRowActivated>,
    pub provider_hover:
        MessageReader<'w, 's, kuluu_render::hud::menu_navigation::MenuProviderHovered>,
    pub sort_req: MessageReader<'w, 's, kuluu_render::hud::item_detail::InventorySortRequested>,
}

#[allow(clippy::too_many_arguments)]
pub fn mouse_nav_dispatch_system(
    mut events: MouseNavEvents,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    mut scene_state: ResMut<SceneState>,
    mut menu_writers: MenuConfirmWriters,
    dynamic_menu: Res<kuluu_render::hud::menu::DynamicMenu>,
    confirm_owners: Option<Res<MenuConfirmOwners>>,
) {
    let current_target = target.id;
    let self_pos = scene_state.snapshot.self_pos.pos;

    for ev in events.provider_hover.read() {
        if let InputMode::Menu(stack) = &mut *mode {
            menu_writers.provider_menu.hover(stack, ev);
        }
    }
    for ev in events.menu.read() {
        if let InputMode::Menu(stack) = &mut *mode {
            if menu_writers.provider_menu.pointer(stack, ev.provider) {
                continue;
            }
            if let (Some(owners), Some(level)) = (confirm_owners.as_deref(), stack.current()) {
                if owners.owns(level.kind) {
                    continue;
                }
            }
            // A click drops the cursor on the clicked row of the current level,
            // then confirms — same as pressing Enter there.
            if let Some(level) = stack.current_mut() {
                level.cursor = ev.slot;
            }
            if menu_writers
                .provider_menu
                .confirm_root(stack, &dynamic_menu)
            {
                continue;
            }
            if let Some(next) = confirm_menu_at_cursor(
                stack,
                &mut scene_state,
                &cmd_tx.0,
                &mut menu_writers.settings.edit(),
                &mut menu_writers.hud_panels,
                &mut menu_writers.net_status,
                &mut menu_writers.audio_mute,
                &mut menu_writers.vana_clock,
                &mut menu_writers.vana_clock_visible,
                &menu_writers.host_clock,
                &dynamic_menu,
                current_target,
                self_pos,
                menu_writers.item_submission.as_deref(),
            ) {
                *mode = next;
            }
        }
    }

    for ev in events.sort_req.read() {
        if let Err(e) = cmd_tx.0.try_send(AgentCommand::StackInventory {
            container: ev.container,
        }) {
            push_debug_chat_line(&mut scene_state, format!("sort dropped (channel): {e}"));
        }
    }
}

/// Dialog/cutscene key handling. ESC reconciliation goes through the session
/// snapshot (clearing locally flickers multi-frame events): the session
/// decides whether this pops a client-local menu level or ends the
/// interaction, because only it knows the depth.
fn handle_dialog_key(
    key: &Key,
    bindings: &Bindings,
    cursor: &mut DialogCursor,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    moogle_storage: &mut view_house::MoogleStorageRequest,
) -> Option<InputMode> {
    // Free-text frame (delivery-box recipient prompt): edit a line buffer and
    // answer with TextInput; characters must not fall through to nav bindings.
    if scene_state
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|d| d.text_entry)
    {
        let entry = cursor.entry.get_or_insert_with(String::new);
        if bindings.matches_logical(Action::ChatSubmit, key) {
            let text = std::mem::take(entry);
            cursor.entry = None;
            let _ = cmd_tx.try_send(AgentCommand::TextInput { text });
            return None;
        }
        if bindings.matches_logical(Action::ChatExit, key) {
            let event_frame = scene_state
                .snapshot
                .dialog
                .as_ref()
                .is_some_and(|d| d.event_text_entry());
            if event_frame {
                // Event text input follows the event's cancel enable: Esc is a
                // no-op while 0x42 disarms it, otherwise it cancels the input
                // and the script continues with an empty reply.
                if scene_state
                    .snapshot
                    .dialog
                    .as_ref()
                    .is_some_and(|d| !d.cancel_armed)
                {
                    return None;
                }
                cursor.entry = None;
                let _ = cmd_tx.try_send(AgentCommand::EndEventBack);
                return None;
            }
            // Esc: retail closes the name-entry box back to the Send panel;
            // an empty answer clears any staged recipient and re-renders it.
            // The retail behaviour is unverified.
            cursor.entry = None;
            let _ = cmd_tx.try_send(AgentCommand::TextInput {
                text: String::new(),
            });
            return None;
        }
        let max_len = scene_state
            .snapshot
            .dialog
            .as_ref()
            .and_then(|d| d.text_max_len)
            .map(usize::from);
        let full = max_len.is_some_and(|limit| entry.chars().count() >= limit);
        if bindings.matches_logical(Action::ChatBackspace, key) {
            entry.pop();
            return None;
        }
        match key {
            Key::Space if !full => entry.push(' '),
            Key::Character(s) if !full => {
                for c in s.chars() {
                    if !c.is_control() && max_len.is_none_or(|limit| entry.chars().count() < limit)
                    {
                        entry.push(c);
                    }
                }
            }
            _ => {}
        }
        return None;
    }
    cursor.entry = None;

    if let Some(dialog) = scene_state
        .snapshot
        .dialog
        .as_ref()
        .filter(|d| d.concierge_list)
    {
        handle_list_window(
            key,
            bindings,
            cursor,
            &scene_state.snapshot.concierge_listing,
            dialog,
            cmd_tx,
        );
        return None;
    }

    // Plain speech (no choices) clamps to 0 and still confirms/advances on Enter.
    let max_index = scene_state
        .snapshot
        .dialog
        .as_ref()
        .map(|d| d.choices.len() as u32)
        .unwrap_or(0)
        .min(kuluu_render::hud::dialog::MAX_OPTION_ROWS)
        .saturating_sub(1);
    let grid = scene_state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|d| d.grid.clone());
    let nav_delta = if bindings.matches_logical(Action::NavUp, key) {
        Some((0i32, -1i32))
    } else if bindings.matches_logical(Action::NavDown, key) {
        Some((0, 1))
    } else if bindings.matches_logical(Action::NavLeft, key) {
        Some((-1, 0))
    } else if bindings.matches_logical(Action::NavRight, key) {
        Some((1, 0))
    } else {
        None
    };
    if let Some((dx, dy)) = nav_delta {
        cursor.cursor = match &grid {
            // The mannequin's slot grid wraps from Unequip All to its first
            // cell
            // (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
            Some(_)
                if dy == 1
                    && cursor.cursor >= max_index
                    && scene_state
                        .snapshot
                        .dialog
                        .as_ref()
                        .and_then(|d| d.mog_house_menu_level())
                        == Some(kuluu_snapshot::MogHouseMenuLevel::MannequinEquip) =>
            {
                0
            }
            // An item that waits for its slot: Left and Right step through the slots that take
            // it, and Up and Down do nothing
            // (docs/charts/mog-house-mannequin-equip.md, "The two orders").
            Some(grid)
                if scene_state
                    .snapshot
                    .dialog
                    .as_ref()
                    .and_then(|d| d.mog_house_menu_level())
                    == Some(kuluu_snapshot::MogHouseMenuLevel::MannequinPlace) =>
            {
                let slots = grid
                    .cells
                    .iter()
                    .filter_map(|cell| u8::try_from(cell.choice?).ok())
                    .collect::<Vec<_>>();
                let at = u8::try_from(cursor.cursor).unwrap_or(0);
                u32::from(kuluu_render::hud::equipment_screen::step_among(
                    &slots, at, dx,
                ))
            }
            // Delivery-box style panel: the cursor walks the 2x4 icon grid
            // itself (retail behavior), with any pre-grid rows (recipient)
            // above and post-grid rows (Cancel) below.
            // That retail walks the grid this way is unverified.
            Some(grid) => grid_nav_choice(grid, max_index, cursor.cursor, dx, dy),
            // The Mog House root and the Gardening pot menu wrap both ways
            // (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json
            // for the pot menu; on the root, Up from Storage reached Remodel
            // and Down from Remodel reached Storage).
            None if scene_state.snapshot.dialog.as_ref().is_some_and(|d| {
                d.is_mog_house_root_menu()
                    || d.mog_house_menu_level()
                        == Some(kuluu_snapshot::MogHouseMenuLevel::GardeningPot)
            }) =>
            {
                let rows = max_index + 1;
                match dy {
                    -1 => (cursor.cursor + rows - 1) % rows,
                    1 => (cursor.cursor + 1) % rows,
                    _ => cursor.cursor,
                }
            }
            // The exit and Remove All confirms are the side-by-side `comyn` box.
            None if scene_state
                .snapshot
                .dialog
                .as_ref()
                .is_some_and(|d| d.is_yes_no_row()) =>
            {
                ConfirmShape::SideBySide.after_key(cursor.cursor as usize, bindings, key) as u32
            }
            // Left and Right page an event selection by one window of rows
            // (docs/event-menu-paging-observations-20261223.json).
            None if dx != 0
                && scene_state
                    .snapshot
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.mog_house_menu_level().is_none()) =>
            {
                scene_state
                    .snapshot
                    .dialog
                    .as_ref()
                    .map_or(cursor.cursor, |dialog| {
                        kuluu_render::hud::menu::page_cursor(
                            cursor.cursor.min(max_index) as usize,
                            max_index as usize + 1,
                            kuluu_render::hud::event_query::visible_rows(dialog),
                            dx > 0,
                        ) as u32
                    })
            }
            None => match dy {
                -1 => cursor.cursor.saturating_sub(1),
                1 => (cursor.cursor + 1).min(max_index),
                _ => cursor.cursor,
            },
        };
        return None;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        if confirm_dialog_choice(cursor.cursor.min(max_index), scene_state, cmd_tx) {
            moogle_storage.0 = Some(view_house::MoogleStorageOpen {
                origin: cursor.mog_house_origin.clone(),
            });
        }
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        // Event opcode 0x42 clears the event's cancel enable and 0x2E sets it,
        // and only an enabled event queries the cancel input
        // (docs/event-cancel-binding-observations.json). While disarmed, ESC
        // sends nothing and the event keeps running.
        // Unverified: that the physical Escape key is that input. Check: press
        // Escape on the reference in an event that ran 0x42 and watch for an
        // EVENT_END.
        if scene_state
            .snapshot
            .dialog
            .as_ref()
            .is_some_and(|d| !d.cancel_armed)
        {
            return None;
        }
        let _ = cmd_tx.try_send(AgentCommand::EndEventBack);
        return None;
    }
    None
}

/// Keys of an event's list window: the rows the language filter shows, and the
/// filter box that the target-window key opens. A pick answers the event with
/// the entry's list slot. The rows of the box wrap, and its cursor stays where a
/// cancel left it (docs/charts/ui-menus-window-key-panes.md, "Filter box of an
/// event list").
fn handle_list_window(
    key: &Key,
    bindings: &Bindings,
    cursor: &mut DialogCursor,
    listing: &[kuluu_snapshot::ConciergeListingRow],
    dialog: &kuluu_snapshot::DialogState,
    cmd_tx: &Sender<AgentCommand>,
) {
    use kuluu_render::hud::linkshell_concierge::{visible_rows, FILTER_ROWS};
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        cursor.list.in_filter = !cursor.list.in_filter;
        return;
    }
    if cursor.list.in_filter {
        if bindings.matches_logical(Action::NavUp, key) {
            cursor.list.filter_cursor =
                (cursor.list.filter_cursor + FILTER_ROWS.len() - 1) % FILTER_ROWS.len();
        } else if bindings.matches_logical(Action::NavDown, key) {
            cursor.list.filter_cursor = (cursor.list.filter_cursor + 1) % FILTER_ROWS.len();
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            cursor.list.filter = cursor.list.filter_cursor;
            cursor.list.in_filter = false;
            cursor.cursor = 0;
        } else if bindings.matches_logical(Action::NavCancel, key) {
            cursor.list.in_filter = false;
        }
        return;
    }
    // Cursor 0 is the column header, which holds no entry; the window opens on it.
    let rows = visible_rows(listing, cursor.list.filter);
    let last = rows.len() as u32;
    if bindings.matches_logical(Action::NavUp, key) {
        cursor.cursor = cursor.cursor.min(last).saturating_sub(1);
    } else if bindings.matches_logical(Action::NavDown, key) {
        cursor.cursor = (cursor.cursor + 1).min(last);
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        let picked = (cursor.cursor.min(last) as usize).checked_sub(1);
        if let Some(row) = picked.and_then(|i| rows.get(i)) {
            let _ = cmd_tx.try_send(AgentCommand::EndEventChoice {
                event_id: dialog.npc_id,
                act_index: dialog.act_index,
                event_num: dialog.event_para,
                choice: u32::from(row.slot),
            });
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        // Sent even while the event cancel enable is off: it closes this window.
        let _ = cmd_tx.try_send(AgentCommand::EndEventBack);
    }
}

/// Spatial cursor movement over a [`kuluu_snapshot::DialogGrid`]: choices
/// referenced by grid cells are navigated as a 2D grid (nearest-column rule on
/// row changes), while choices before/after the grid's range (recipient row,
/// Cancel) behave as flat rows above/below it. Returns the new choice index
/// (unchanged when the move has nowhere to go; unverified lead for the
/// reference's behaviour).
fn grid_nav_choice(
    grid: &kuluu_snapshot::DialogGrid,
    max_index: u32,
    cur: u32,
    dx: i32,
    dy: i32,
) -> u32 {
    let cols = i32::from(grid.cols.max(1));
    // Selectable cells as (x, y, choice).
    let sel: Vec<(i32, i32, u32)> = grid
        .cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            c.choice
                .map(|ch| ((i as i32) % cols, (i as i32) / cols, ch))
        })
        .collect();
    let grid_min = sel.iter().map(|&(_, _, c)| c).min();
    let grid_max = sel.iter().map(|&(_, _, c)| c).max();

    // Nearest selectable cell to column `x` on row `y` (if the row has any).
    let cell_on_row = |y: i32, x: i32| -> Option<u32> {
        sel.iter()
            .filter(|&&(_, cy, _)| cy == y)
            .min_by_key(|&&(cx, _, _)| (cx - x).abs())
            .map(|&(_, _, c)| c)
    };
    // First selectable row scanning from `y` in `dir`, exclusive.
    let next_row = |y: i32, dir: i32| -> Option<i32> {
        let mut ny = y + dir;
        while (0..i32::from(grid.rows.max(1))).contains(&ny) {
            if sel.iter().any(|&(_, cy, _)| cy == ny) {
                return Some(ny);
            }
            ny += dir;
        }
        None
    };

    if let Some(&(x, y, _)) = sel.iter().find(|&&(_, _, c)| c == cur) {
        if dx != 0 {
            // Stay on the row; step to the nearest selectable cell that way.
            return sel
                .iter()
                .filter(|&&(cx, cy, _)| cy == y && (cx - x).signum() == dx)
                .min_by_key(|&&(cx, _, _)| (cx - x).abs())
                .map_or(cur, |&(_, _, c)| c);
        }
        return match next_row(y, dy) {
            Some(ny) => cell_on_row(ny, x).unwrap_or(cur),
            // Off the top: pre-grid rows (recipient). Off the bottom:
            // post-grid rows (Cancel).
            None if dy < 0 => grid_min.filter(|&m| m > 0).map_or(cur, |m| m - 1),
            None => grid_max
                .filter(|&m| m < max_index)
                .map_or(cur, |m| (m + 1).min(max_index)),
        };
    }

    // Cursor sits on a flat row outside the grid.
    let before_grid = grid_min.is_some_and(|m| cur < m);
    match (dy, before_grid) {
        // Down from the pre-grid rows: into the grid once we run out of them,
        // otherwise the next flat row.
        (1, true) => {
            if grid_min == Some(cur + 1) {
                next_row(-1, 1)
                    .and_then(|y| cell_on_row(y, 0))
                    .unwrap_or((cur + 1).min(max_index))
            } else {
                (cur + 1).min(max_index)
            }
        }
        // Up from the post-grid rows: back into the grid's bottom row.
        (-1, false) => {
            if grid_max == Some(cur.saturating_sub(1)) && cur > 0 {
                next_row(i32::from(grid.rows.max(1)), -1)
                    .and_then(|y| cell_on_row(y, 0))
                    .unwrap_or(cur - 1)
            } else {
                cur.saturating_sub(1)
            }
        }
        (-1, true) => cur.saturating_sub(1),
        (1, false) => (cur + 1).min(max_index),
        _ => cur,
    }
}

const CHAT_SCROLL_PAGE_ROWS: usize = 8;

/// Routes one key to the log window that holds the keys over a menu. Returns the mode that
/// takes the place of the menu, if any.
fn log_over_menu_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    chat_scroll: &mut ChatScroll,
    slash_writers: &mut SlashWriters,
    scene_state: &SceneState,
) -> Option<InputMode> {
    let over_engaged_list = stack.is_engaged_list();
    let state = stack.log_focus.as_mut()?;
    match focused_log_key(
        key,
        bindings,
        state,
        chat_scroll,
        slash_writers,
        scene_state,
    )? {
        // The status icons take their keys in this mode only. The fight opens its list again
        // when they give up the keys.
        next @ InputMode::PassiveCursor(_) if over_engaged_list => Some(next),
        // Leaving the log hands the keys back to the menu.
        InputMode::World | InputMode::PassiveCursor(_) => {
            stack.log_focus = None;
            None
        }
        next => Some(next),
    }
}

/// Drives the "active window" cursor (the Select-active-window / F key).
/// F steps focus across the on-screen windows; within the focused window the
/// Nav keys scroll/select and confirm/cancel act on it. Unverified lead: does
/// the reference's key do the same?
/// Routes one key to the focused log window over the shown chat tab.
fn focused_log_key(
    key: &Key,
    bindings: &Bindings,
    state: &mut kuluu_render::input_mode::PassiveCursorState,
    chat_scroll: &mut ChatScroll,
    slash_writers: &mut SlashWriters,
    scene_state: &SceneState,
) -> Option<InputMode> {
    use kuluu_render::hud::chat_panel::ChatKind;
    let scroll_rows = match slash_writers.active_chat_tab.0 {
        ChatKind::Social => &mut chat_scroll.rows,
        ChatKind::Battle => &mut slash_writers.battle_scroll.rows,
        ChatKind::Debug => &mut slash_writers.debug_scroll.rows,
    };
    handle_passive_cursor_key(
        key,
        bindings,
        state,
        scroll_rows,
        &mut slash_writers.active_chat_tab,
        slash_writers.settings.hud.chat_layout,
        &slash_writers
            .chat_log
            .as_deref()
            .copied()
            .unwrap_or_default(),
        slash_writers.settings.hud.debug_chat,
        scene_state,
    )
}

fn handle_passive_cursor_key(
    key: &Key,
    bindings: &Bindings,
    state: &mut kuluu_render::input_mode::PassiveCursorState,
    scroll_rows: &mut usize,
    active_chat_tab: &mut ActiveChatTab,
    layout: kuluu_render::hud_settings::ChatLayout,
    chat_log: &kuluu_render::hud::chat_log_settings::ChatLogSettings,
    debug_chat: bool,
    scene_state: &SceneState,
) -> Option<InputMode> {
    use kuluu_render::input_mode::{PassiveCursorFocus, PassiveCursorState};

    let icons = &scene_state.snapshot.status_icons;

    if state.focus == PassiveCursorFocus::Chat && state.chat_expanded {
        if let Some(cursor) = state.link_menu {
            return handle_link_menu_key(
                key,
                bindings,
                state,
                cursor,
                (active_chat_tab.0, layout, debug_chat),
                chat_log,
                scene_state,
            );
        }
    }

    // In the full log the numpad plus key advances the channel tab, and the
    // reference also puts the line cursor back at the newest line.
    if state.focus == PassiveCursorFocus::Chat
        && state.chat_expanded
        && matches!(key, Key::Character(c) if c.as_str() == "+")
    {
        state.full_log_tab =
            kuluu_render::hud::log_view::next_full_log_tab(state.full_log_tab, layout);
        state.full_log_tab_opened = scene_state.chat_arrivals();
        state.full_log_cursor = 0;
        *scroll_rows = 0;
        return None;
    }

    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        if state.focus == PassiveCursorFocus::Chat
            && kuluu_render::hud::chat_panel::advance_split_focus(
                &mut active_chat_tab.0,
                layout,
                debug_chat,
            )
        {
            state.chat_expanded = false;
            return None;
        }
        return Some(match state.focus {
            PassiveCursorFocus::Chat if !icons.is_empty() => {
                InputMode::PassiveCursor(PassiveCursorState::fresh_status())
            }
            _ => InputMode::World,
        });
    }

    match state.focus {
        PassiveCursorFocus::Chat => {
            let max_back = if state.chat_expanded {
                kuluu_render::hud::link_menu::full_log_lines(
                    scene_state,
                    chat_log,
                    active_chat_tab.0,
                    layout,
                    debug_chat,
                    state,
                )
                .len()
            } else {
                kuluu_render::snapshot::rendered_chat(scene_state)
                    .iter()
                    .filter(|line| {
                        chat_log.panel_accepts(active_chat_tab.0, line.channel, layout)
                            && kuluu_render::snapshot::chat_line_visible(line.channel, debug_chat)
                    })
                    .count()
            };
            // The full-screen log keeps its view fixed: Up and Down move a
            // line cursor, Left and Right jump it to the oldest and newest
            // line, and the page keys do nothing.
            if state.chat_expanded {
                let oldest = max_back.saturating_sub(1);
                if bindings.matches_logical(Action::NavUp, key) {
                    state.full_log_cursor = (state.full_log_cursor + 1).min(oldest);
                    *scroll_rows = kuluu_render::hud::chat_panel::follow_full_log_cursor(
                        state.full_log_cursor,
                        *scroll_rows,
                    );
                    return None;
                }
                if bindings.matches_logical(Action::NavDown, key) {
                    state.full_log_cursor = state.full_log_cursor.saturating_sub(1);
                    *scroll_rows = kuluu_render::hud::chat_panel::follow_full_log_cursor(
                        state.full_log_cursor,
                        *scroll_rows,
                    );
                    return None;
                }
                if bindings.matches_logical(Action::NavLeft, key) {
                    state.full_log_cursor = oldest;
                    *scroll_rows = kuluu_render::hud::chat_panel::follow_full_log_cursor(
                        state.full_log_cursor,
                        *scroll_rows,
                    );
                    return None;
                }
                if bindings.matches_logical(Action::NavRight, key) {
                    state.full_log_cursor = 0;
                    *scroll_rows = kuluu_render::hud::chat_panel::follow_full_log_cursor(
                        state.full_log_cursor,
                        *scroll_rows,
                    );
                    return None;
                }
                if bindings.matches_logical(Action::PageUp, key)
                    || bindings.matches_logical(Action::PageDown, key)
                {
                    return None;
                }
            }
            if bindings.matches_logical(Action::NavUp, key) {
                if *scroll_rows + 1 < max_back {
                    *scroll_rows += 1;
                }
                return None;
            }
            if bindings.matches_logical(Action::NavDown, key) {
                *scroll_rows = scroll_rows.saturating_sub(1);
                return None;
            }
            if bindings.matches_logical(Action::PageUp, key) {
                let next = scroll_rows.saturating_add(CHAT_SCROLL_PAGE_ROWS);
                *scroll_rows = next.min(max_back.saturating_sub(1));
                return None;
            }
            if bindings.matches_logical(Action::PageDown, key) {
                *scroll_rows = scroll_rows.saturating_sub(CHAT_SCROLL_PAGE_ROWS);
                return None;
            }
            // Left/Right cycle which chat tab the focused log shows.
            if layout != kuluu_render::hud_settings::ChatLayout::Unified
                && bindings.matches_logical(Action::NavLeft, key)
            {
                active_chat_tab.0 = active_chat_tab.0.step(false, debug_chat);
                return None;
            }
            if layout != kuluu_render::hud_settings::ChatLayout::Unified
                && bindings.matches_logical(Action::NavRight, key)
            {
                active_chat_tab.0 = active_chat_tab.0.step(true, debug_chat);
                return None;
            }
            // Confirm expands the log to full-screen; cancel contracts it,
            // then a second cancel releases focus (retail's log window, unverified).
            if bindings.matches_logical(Action::NavConfirm, key) {
                if !state.chat_expanded {
                    state.chat_expanded = true;
                    state.full_log_tab = 0;
                    state.full_log_cursor = 0;
                    *scroll_rows = 0;
                } else if kuluu_render::hud::link_menu::speaker_for(
                    state,
                    scene_state,
                    chat_log,
                    active_chat_tab.0,
                    layout,
                    debug_chat,
                )
                .is_some()
                {
                    state.link_speaker = kuluu_render::hud::link_menu::speaker_for(
                        state,
                        scene_state,
                        chat_log,
                        active_chat_tab.0,
                        layout,
                        debug_chat,
                    )
                    .and_then(|name| kuluu_render::input_mode::SpeakerName::new(&name));
                    state.link_line = kuluu_render::hud::link_menu::line_facts_for(
                        state,
                        scene_state,
                        chat_log,
                        active_chat_tab.0,
                        layout,
                        debug_chat,
                    );
                    state.link_menu = Some(state.link_row);
                }
                return None;
            }
            if bindings.matches_logical(Action::NavCancel, key) {
                if state.chat_expanded {
                    state.chat_expanded = false;
                    return None;
                }
                return Some(InputMode::World);
            }
            None
        }
        // StatusSelectionPlugin owns these keys; without it the icons stay
        // unselectable and only cancel leaves.
        PassiveCursorFocus::StatusIcons => bindings
            .matches_logical(Action::NavCancel, key)
            .then_some(InputMode::World),
    }
}

/// Keys of the Link character menu opened on a full-log line. Up and Down
/// move the row cursor, Escape returns to the log with its line cursor kept,
/// and confirm acts on the row. Tell leaves the menu for a `/tell` draft and
/// Request, Cancel Request, Search and Target are carried out by the menu
/// owner. Copy and the dimmed rows stay inert.
fn handle_link_menu_key(
    key: &Key,
    bindings: &Bindings,
    state: &mut kuluu_render::input_mode::PassiveCursorState,
    cursor: usize,
    (kind, layout, debug_chat): (
        kuluu_render::hud::chat_panel::ChatKind,
        kuluu_render::hud_settings::ChatLayout,
        bool,
    ),
    chat_log: &kuluu_render::hud::chat_log_settings::ChatLogSettings,
    scene_state: &SceneState,
) -> Option<InputMode> {
    use ffxi_proto::assist_channel::AssistModeration;
    use kuluu_render::hud::link_menu::{
        LINK_ROWS, ROW_CANCEL_REQUEST, ROW_REQUEST, ROW_SEARCH, ROW_TARGET, ROW_TELL,
    };
    use kuluu_render::hud::link_menu::{ROW_MUTE, ROW_THUMBS_UP, ROW_WARN};
    use kuluu_render::input_mode::LinkAction;

    if let Some(confirm) = state.link_confirm {
        if confirm_box::arrow(bindings, key).is_some() {
            state.link_confirm = Some(kuluu_render::input_mode::LinkConfirm {
                yes: ConfirmShape::SideBySide.yes_after_key(confirm.yes, bindings, key),
                ..confirm
            });
        } else if bindings.matches_logical(Action::NavCancel, key) {
            state.link_confirm = None;
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            state.link_confirm = None;
            if confirm.yes {
                state.link_action = Some(LinkAction::SendModeration(confirm.action));
            }
        }
        return None;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        state.link_row = (cursor + LINK_ROWS.len() - 1) % LINK_ROWS.len();
        state.link_menu = Some(state.link_row);
    } else if bindings.matches_logical(Action::NavDown, key) {
        state.link_row = (cursor + 1) % LINK_ROWS.len();
        state.link_menu = Some(state.link_row);
    } else if bindings.matches_logical(Action::NavCancel, key) {
        state.link_menu = None;
        state.link_speaker = None;
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        match cursor {
            ROW_TELL => {
                let speaker = kuluu_render::hud::link_menu::speaker_for(
                    state,
                    scene_state,
                    chat_log,
                    kind,
                    layout,
                    debug_chat,
                )?;
                // The full log and the menu stay on screen under the line.
                let mut line =
                    kuluu_render::input_mode::ChatBuffer::with_prefix(&format!("/tell {speaker} "));
                line.under_link_menu = Some(*state);
                return Some(InputMode::Chat(line));
            }
            ROW_REQUEST => state.link_action = Some(LinkAction::Request),
            ROW_CANCEL_REQUEST => state.link_action = Some(LinkAction::CancelRequest),
            ROW_SEARCH => state.link_action = Some(LinkAction::Search),
            ROW_TARGET => state.link_action = Some(LinkAction::Target),
            ROW_WARN => state.link_action = Some(LinkAction::Moderate(AssistModeration::Warn)),
            ROW_THUMBS_UP => {
                state.link_action = Some(LinkAction::Moderate(AssistModeration::ThumbsUp))
            }
            ROW_MUTE => state.link_action = Some(LinkAction::Moderate(AssistModeration::Mute)),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod chat_window_tests {
    use super::*;
    use kuluu_render::hud::chat_panel::ChatKind;
    use kuluu_render::hud::link_menu::LINK_ROWS;
    use kuluu_render::hud_settings::ChatLayout;
    use kuluu_render::input_mode::PassiveCursorState;

    #[test]
    fn the_full_log_view_follows_the_line_cursor() {
        use kuluu_render::hud::chat_panel::EXPANDED_ROWS;
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut scene = SceneState::default();
        scene.snapshot.chat = (0..55)
            .map(|i| kuluu_snapshot::ChatLine {
                channel: kuluu_snapshot::ChatChannel::Say,
                text: format!("line {i}"),
                ..Default::default()
            })
            .collect();
        let mut state = PassiveCursorState {
            chat_expanded: true,
            ..PassiveCursorState::fresh_chat()
        };
        let mut active = ActiveChatTab(ChatKind::Social);
        let mut rows = 0;
        let mut press = |key: Key, state: &mut PassiveCursorState, rows: &mut usize| {
            handle_passive_cursor_key(
                &key,
                &bindings,
                state,
                rows,
                &mut active,
                ChatLayout::Tabbed,
                &Default::default(),
                true,
                &scene,
            );
        };
        press(Key::ArrowUp, &mut state, &mut rows);
        assert_eq!((state.full_log_cursor, rows), (1, 0));
        press(Key::ArrowLeft, &mut state, &mut rows);
        assert_eq!(state.full_log_cursor, 54);
        assert_eq!(rows, 54 + 1 - EXPANDED_ROWS);
        press(Key::ArrowRight, &mut state, &mut rows);
        assert_eq!((state.full_log_cursor, rows), (0, 0));
    }

    #[test]
    fn unified_chat_keeps_focus_on_the_single_log() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut state = PassiveCursorState::fresh_chat();
        let mut active = ActiveChatTab(ChatKind::Social);
        let scene = SceneState::default();
        let mut rows = 0;
        for key in [Key::ArrowLeft, Key::ArrowRight] {
            handle_passive_cursor_key(
                &key,
                &bindings,
                &mut state,
                &mut rows,
                &mut active,
                ChatLayout::Unified,
                &Default::default(),
                true,
                &scene,
            );
            assert_eq!(active.0, ChatKind::Social);
        }
        assert!(matches!(
            handle_passive_cursor_key(
                &Key::Character("f".into()),
                &bindings,
                &mut state,
                &mut rows,
                &mut active,
                ChatLayout::Unified,
                &Default::default(),
                true,
                &scene,
            ),
            Some(InputMode::World)
        ));
    }

    #[test]
    fn compact_f_selects_second_split_log_before_releasing_focus() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut state = PassiveCursorState::fresh_chat();
        let mut active = ActiveChatTab(ChatKind::Social);
        let scene = SceneState::default();
        let mut rows = 0;
        let key = Key::Character("f".into());
        for layout in [ChatLayout::Vertical, ChatLayout::SideBySide] {
            active.0 = ChatKind::Social;
            assert!(handle_passive_cursor_key(
                &key,
                &bindings,
                &mut state,
                &mut rows,
                &mut active,
                layout,
                &Default::default(),
                false,
                &scene,
            )
            .is_none());
            assert_eq!(active.0, ChatKind::Battle);
            assert!(matches!(
                handle_passive_cursor_key(
                    &key,
                    &bindings,
                    &mut state,
                    &mut rows,
                    &mut active,
                    layout,
                    &Default::default(),
                    false,
                    &scene,
                ),
                Some(InputMode::World)
            ));
        }
    }

    #[test]
    fn backscroll_is_bounded_by_the_selected_log() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut state = PassiveCursorState::fresh_chat();
        let mut active = ActiveChatTab(ChatKind::Battle);
        let mut scene = SceneState::default();
        for channel in [
            kuluu_snapshot::ChatChannel::Say,
            kuluu_snapshot::ChatChannel::System,
            kuluu_snapshot::ChatChannel::Battle,
        ] {
            let mut line = kuluu_render::snapshot::system_chat_line("message".into());
            line.channel = channel;
            scene.snapshot.chat.push(line);
        }
        let mut rows = 0;
        for _ in 0..3 {
            handle_passive_cursor_key(
                &Key::ArrowUp,
                &bindings,
                &mut state,
                &mut rows,
                &mut active,
                ChatLayout::SideBySide,
                &Default::default(),
                false,
                &scene,
            );
        }
        assert_eq!(rows, 1);
        handle_passive_cursor_key(
            &Key::ArrowDown,
            &bindings,
            &mut state,
            &mut rows,
            &mut active,
            ChatLayout::SideBySide,
            &Default::default(),
            false,
            &scene,
        );
        assert_eq!(rows, 0);
    }

    fn press(state: &mut PassiveCursorState, key: Key) -> Option<InputMode> {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut active = ActiveChatTab(ChatKind::Social);
        let mut rows = 3;
        handle_passive_cursor_key(
            &key,
            &bindings,
            state,
            &mut rows,
            &mut active,
            ChatLayout::Unified,
            &Default::default(),
            false,
            &SceneState::default(),
        )
    }

    #[test]
    fn confirm_opens_the_full_log_once_and_cancel_steps_back() {
        let mut state = PassiveCursorState::fresh_chat();
        assert!(press(&mut state, Key::Enter).is_none());
        assert!(state.chat_expanded);
        state.full_log_tab = 4;
        assert!(press(&mut state, Key::Enter).is_none());
        assert_eq!(state.full_log_tab, 4);
        assert!(press(&mut state, Key::Escape).is_none());
        assert!(!state.chat_expanded);
        assert!(matches!(
            press(&mut state, Key::Escape),
            Some(InputMode::World)
        ));
    }

    #[test]
    fn enter_on_a_player_line_opens_the_link_menu_and_tell_drafts_a_tell() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut scene = SceneState::default();
        scene.snapshot.chat = vec![kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::Say,
            sender: "Surveynat".into(),
            text: "hello".into(),
            ..Default::default()
        }]
        .into();
        let mut state = PassiveCursorState {
            chat_expanded: true,
            ..PassiveCursorState::fresh_chat()
        };
        let mut active = ActiveChatTab(ChatKind::Social);
        let mut rows = 0;
        let mut send = |state: &mut PassiveCursorState, key: Key| {
            handle_passive_cursor_key(
                &key,
                &bindings,
                state,
                &mut rows,
                &mut active,
                ChatLayout::Unified,
                &Default::default(),
                false,
                &scene,
            )
        };
        assert!(send(&mut state, Key::Enter).is_none());
        assert_eq!(state.link_menu, Some(0));
        send(&mut state, Key::ArrowDown);
        send(&mut state, Key::ArrowUp);
        assert_eq!(state.link_menu, Some(0));
        send(&mut state, Key::ArrowDown);
        send(&mut state, Key::Escape);
        assert_eq!(state.link_menu, None);
        assert!(state.chat_expanded);
        send(&mut state, Key::Enter);
        // The reference reopens the menu on its last row.
        assert_eq!(state.link_menu, Some(1));
        for _ in 0..4 {
            send(&mut state, Key::ArrowDown);
        }
        send(&mut state, Key::Enter);
        assert_eq!(
            state.link_action,
            Some(kuluu_render::input_mode::LinkAction::Target)
        );
        assert_eq!(state.link_menu, Some(5));
        for _ in 0..5 {
            send(&mut state, Key::ArrowUp);
        }
        match send(&mut state, Key::Enter) {
            Some(InputMode::Chat(buffer)) => {
                assert_eq!(buffer.text, "/tell Surveynat ");
                // The menu and the log stay on screen under the line.
                let under = buffer
                    .under_link_menu
                    .expect("the menu stays under the line");
                assert_eq!(under.link_menu, Some(0));
                assert!(under.chat_expanded);
            }
            other => panic!("expected a tell draft, got {other:?}"),
        }
    }

    #[test]
    fn the_moderation_question_moves_with_left_and_right_only() {
        use kuluu_render::input_mode::{LinkAction, LinkConfirm};
        let bindings = Bindings::default();
        let mut state = PassiveCursorState {
            link_confirm: Some(LinkConfirm {
                action: ffxi_proto::assist_channel::AssistModeration::Warn,
                yes: false,
            }),
            ..PassiveCursorState::fresh_chat()
        };
        for (key, want) in [
            (Key::ArrowUp, false),
            (Key::ArrowDown, false),
            (Key::ArrowLeft, true),
            (Key::ArrowLeft, false),
            (Key::ArrowRight, true),
        ] {
            handle_link_menu_key(
                &key,
                &bindings,
                &mut state,
                0,
                (ChatKind::Social, ChatLayout::Unified, false),
                &Default::default(),
                &SceneState::default(),
            );
            let confirm = state.link_confirm.expect("question up");
            assert_eq!(confirm.yes, want, "{key:?}");
            assert_ne!(
                state.link_action,
                Some(LinkAction::SendModeration(confirm.action))
            );
        }
    }

    #[test]
    fn link_rows_choose_their_actions_and_inert_rows_choose_none() {
        use ffxi_proto::assist_channel::AssistModeration;
        use kuluu_render::input_mode::LinkAction;
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut scene = SceneState::default();
        scene.snapshot.chat = vec![kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::Say,
            sender: "Surveynat".into(),
            text: "hello".into(),
            ..Default::default()
        }]
        .into();
        let chat_log = Default::default();
        let cases = [
            (1, Some(LinkAction::Request)),
            (2, Some(LinkAction::CancelRequest)),
            (3, None),
            (4, Some(LinkAction::Search)),
            (5, Some(LinkAction::Target)),
            (6, Some(LinkAction::Moderate(AssistModeration::Warn))),
            (7, Some(LinkAction::Moderate(AssistModeration::ThumbsUp))),
            (8, Some(LinkAction::Moderate(AssistModeration::Mute))),
        ];
        for (row, want) in cases {
            let mut state = PassiveCursorState {
                chat_expanded: true,
                link_menu: Some(row),
                link_row: row,
                ..PassiveCursorState::fresh_chat()
            };
            let out = handle_link_menu_key(
                &Key::Enter,
                &bindings,
                &mut state,
                row,
                (ChatKind::Social, ChatLayout::Unified, false),
                &chat_log,
                &scene,
            );
            assert!(out.is_none(), "row {row}");
            assert_eq!(state.link_action, want, "row {row}");
            assert_eq!(state.link_menu, Some(row), "the menu stays on row {row}");
        }
    }

    #[test]
    fn the_link_menu_cursor_wraps_at_both_ends() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let last = LINK_ROWS.len() - 1;
        for (from, key, to) in [(0, Key::ArrowUp, last), (last, Key::ArrowDown, 0)] {
            let mut state = PassiveCursorState {
                chat_expanded: true,
                link_menu: Some(from),
                link_row: from,
                ..PassiveCursorState::fresh_chat()
            };
            handle_link_menu_key(
                &key,
                &bindings,
                &mut state,
                from,
                (ChatKind::Social, ChatLayout::Unified, false),
                &Default::default(),
                &SceneState::default(),
            );
            assert_eq!((state.link_menu, state.link_row), (Some(to), to), "{key:?}");
        }
    }

    #[test]
    fn enter_on_a_line_without_a_speaker_opens_no_menu() {
        let mut state = PassiveCursorState {
            chat_expanded: true,
            ..PassiveCursorState::fresh_chat()
        };
        assert!(press(&mut state, Key::Enter).is_none());
        assert_eq!(state.link_menu, None);
    }

    #[test]
    fn full_log_page_keys_do_nothing_and_arrows_keep_the_view_fixed() {
        let mut state = PassiveCursorState::fresh_chat();
        press(&mut state, Key::Enter);
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut active = ActiveChatTab(ChatKind::Social);
        let mut rows = 0;
        for key in [
            Key::PageUp,
            Key::PageDown,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
        ] {
            let out = handle_passive_cursor_key(
                &key,
                &bindings,
                &mut state,
                &mut rows,
                &mut active,
                ChatLayout::Unified,
                &Default::default(),
                false,
                &SceneState::default(),
            );
            assert!(out.is_none());
            assert_eq!(rows, 0, "the view does not scroll");
            assert!(state.chat_expanded);
        }
    }

    #[test]
    fn a_tab_key_marks_the_lines_that_had_arrived() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut scene = SceneState::default();
        for _ in 0..3 {
            let line = kuluu_render::snapshot::system_chat_line("message".into());
            scene.snapshot.chat.push(line);
        }
        let mut state = PassiveCursorState::fresh_chat();
        state.chat_expanded = true;
        handle_passive_cursor_key(
            &Key::Character("+".into()),
            &bindings,
            &mut state,
            &mut 0,
            &mut ActiveChatTab(ChatKind::Social),
            ChatLayout::Unified,
            &Default::default(),
            false,
            &scene,
        );
        assert_eq!(state.full_log_tab_opened, scene.chat_arrivals());
        assert_eq!(state.full_log_tab_opened.server, 3);
    }

    #[test]
    fn numpad_plus_steps_the_full_log_tab_only_in_the_full_log() {
        let mut state = PassiveCursorState::fresh_chat();
        press(&mut state, Key::Character("+".into()));
        assert_eq!(state.full_log_tab, 0);
        press(&mut state, Key::Enter);
        for expected in [1, 2, 3] {
            press(&mut state, Key::Character("+".into()));
            assert_eq!(state.full_log_tab, expected);
        }
        for _ in 0..7 {
            press(&mut state, Key::Character("+".into()));
        }
        assert_eq!(state.full_log_tab, 0);
    }
}

#[cfg(test)]
mod dialog_cursor_tests {
    use super::*;

    const NO_GRID: u32 = 0;
    const MOG_ROOT: u64 = 1;
    const DELIVERY_SUBMENU: u64 = 2;

    /// Picking "Delivery Box" (row 2 of the Mog Menu) must open the
    /// Receive/Send submenu on Receive, not carry row 2 into it and land on
    /// Send.
    #[test]
    fn a_submenu_opens_on_its_first_row() {
        let mut cursors = DialogCursors::default();
        assert_eq!(cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None), Some(0));
        assert_eq!(
            cursors.switch(Some(DELIVERY_SUBMENU), 1, NO_GRID, None),
            Some(0),
            "the parent's row does not follow us in"
        );
    }

    /// ...and backing out puts the parent's cursor back where it was.
    #[test]
    fn backing_out_restores_the_parent_row() {
        let mut cursors = DialogCursors::default();
        cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None);
        cursors.switch(Some(DELIVERY_SUBMENU), 1, NO_GRID, None);
        assert_eq!(
            cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None),
            Some(1),
            "Delivery Box is still the highlighted root row"
        );
    }

    /// A redraw of the same frame (delivery slots filling in) must not move the
    /// cursor the player put somewhere.
    #[test]
    fn an_unchanged_frame_leaves_the_cursor_alone() {
        let mut cursors = DialogCursors::default();
        cursors.switch(Some(DELIVERY_SUBMENU), 0, NO_GRID, None);
        assert_eq!(
            cursors.switch(Some(DELIVERY_SUBMENU), 2, NO_GRID, None),
            None
        );
    }

    /// A menu reopens on the row it was left on, including across a close.
    #[test]
    fn the_row_a_menu_was_left_on_survives_a_close() {
        let mut cursors = DialogCursors::default();
        cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None);
        cursors.switch(Some(DELIVERY_SUBMENU), 3, NO_GRID, None);
        cursors.closed(1);
        assert_eq!(
            cursors.switch(Some(DELIVERY_SUBMENU), 0, NO_GRID, None),
            Some(1),
            "the row the panel was closed on"
        );
        cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None);
        assert_eq!(
            cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None),
            None,
            "already showing"
        );
    }

    /// `/garden` opens the safe chooser from the world. Its refusal then shows the
    /// Mog Menu on the row used earlier.
    #[test]
    fn a_typed_row_leaves_the_menu_on_its_earlier_row() {
        const SAFE_CHOOSER: u64 = 3;
        let mut cursors = DialogCursors::default();
        cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None);
        cursors.closed(1);
        cursors.switch(Some(SAFE_CHOOSER), 0, NO_GRID, None);
        assert_eq!(cursors.switch(Some(MOG_ROOT), 0, NO_GRID, None), Some(1));
    }

    /// A grid frame opens on its first cell, not row 0.
    #[test]
    fn a_grid_frame_opens_on_its_first_cell() {
        const FIRST_CELL: u32 = 1;
        let mut cursors = DialogCursors::default();
        assert_eq!(
            cursors.switch(Some(DELIVERY_SUBMENU), 0, FIRST_CELL, None),
            Some(FIRST_CELL)
        );
    }

    /// An event script's opening row wins over the row the player last left
    /// the same selection on.
    #[test]
    fn an_authored_row_overrides_the_remembered_row() {
        const CONFIRM: u64 = 3;
        const NO_ROW: u32 = 1;
        let mut cursors = DialogCursors::default();
        assert_eq!(
            cursors.switch(Some(CONFIRM), 0, NO_GRID, Some(NO_ROW)),
            Some(NO_ROW)
        );
        cursors.closed(0);
        assert_eq!(
            cursors.switch(Some(CONFIRM), 0, NO_GRID, Some(NO_ROW)),
            Some(NO_ROW),
            "the row left on does not replace the script's row"
        );
    }
}

#[cfg(test)]
mod equipment_identity_tests {
    use super::*;

    #[test]
    fn item_menu_submission_preserves_receipt_and_target() {
        use kuluu_render::hud::menu::DynamicMenuAction;
        let mut scene = SceneState::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let boundary = super::super::slash_commands::ItemSubmissionBoundary::default();
        let action = DynamicMenuAction::UseItem {
            container: 8,
            index: 5,
            item_no: 4112,
        };
        let send = |scene: &mut SceneState| {
            dispatch_dynamic_menu_action(
                action,
                None,
                kuluu_snapshot::Vec3::default(),
                &[],
                &tx,
                scene,
                Some(&boundary),
            )
        };
        assert_eq!(send(&mut scene), DynamicActionSubmission::Submitted);
        assert_eq!(send(&mut scene), DynamicActionSubmission::NotSubmitted);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::UseItem {
                container: 8,
                slot: 5,
                item_no: 4112,
                target_id: 0,
                target_index: 0,
            })
        ));
        assert!(rx.try_recv().is_err());
        assert_eq!(
            dispatch_dynamic_menu_action(
                action,
                None,
                kuluu_snapshot::Vec3::default(),
                &[],
                &tx,
                &mut scene,
                None
            ),
            DynamicActionSubmission::NotSubmitted,
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn only_reselecting_the_equipped_instance_sends_unequip() {
        use kuluu_render::hud::menu::DynamicMenuAction;
        use kuluu_snapshot::EquippedRef;
        let mut scene = SceneState::default();
        scene.snapshot.equipped[0] = Some(16534);
        scene.snapshot.equipped_refs[0] = Some(EquippedRef {
            container: 0,
            container_index: 5,
        });
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        for (container, index, expected) in [(8, 1, (8, 1)), (0, 7, (0, 7)), (0, 5, (0, 0))] {
            dispatch_dynamic_menu_action(
                DynamicMenuAction::EquipItem {
                    container,
                    container_index: index,
                    equip_slot: 0,
                    item_no: 16534,
                },
                None,
                kuluu_snapshot::Vec3::default(),
                &[],
                &tx,
                &mut scene,
                None,
            );
            let command = rx.try_recv().unwrap();
            assert!(
                matches!(command, AgentCommand::Equip { container, container_index, equip_slot:0 }
                if (container,container_index)==expected),
                "{command:?}"
            );
            assert!(matches!(
                rx.try_recv().unwrap(),
                AgentCommand::RequestCharacterStatus {
                    equipment_opened: false
                }
            ));
            assert!(rx.try_recv().is_err());
        }
        scene.snapshot.equipped_refs = [None; 16];
        dispatch_dynamic_menu_action(
            DynamicMenuAction::EquipItem {
                container: 0,
                container_index: 5,
                equip_slot: 0,
                item_no: 16534,
            },
            None,
            kuluu_snapshot::Vec3::default(),
            &[],
            &tx,
            &mut scene,
            None,
        );
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Equip {
                container: 0,
                container_index: 5,
                equip_slot: 0
            }
        ));
    }
}

#[cfg(test)]
mod chat_history_tests {
    use super::*;

    #[test]
    fn chat_caret_keys_match_the_observed_reference_sequence() {
        let bindings = Bindings::default();
        let history = ChatHistory::default();
        let mut buffer = ChatBuffer::with_prefix("/abcd");
        for (keys, expected, cursor) in [
            (
                vec![Key::ArrowLeft, Key::ArrowLeft, Key::Character("x".into())],
                "/abxcd",
                4,
            ),
            (vec![Key::Backspace], "/abcd", 3),
            (vec![Key::Delete], "/abd", 3),
            (
                vec![
                    Key::Home,
                    Key::ArrowLeft,
                    Key::Backspace,
                    Key::Character("x".into()),
                ],
                "x/abd",
                1,
            ),
            (
                vec![Key::ArrowRight, Key::Character("y".into())],
                "x/yabd",
                3,
            ),
            (
                vec![
                    Key::End,
                    Key::ArrowRight,
                    Key::Delete,
                    Key::Character("z".into()),
                ],
                "x/yabdz",
                7,
            ),
        ] {
            for key in keys {
                assert!(matches!(
                    handle_chat_key(&key, &bindings, &mut buffer, &history, false),
                    ChatAction::Stay
                ));
            }
            assert_eq!(buffer.text, expected);
            assert_eq!(buffer.cursor(), cursor);
        }
        assert!(matches!(
            handle_chat_key(&Key::Enter, &bindings, &mut buffer, &history, false),
            ChatAction::Submit
        ));
        assert!(matches!(
            handle_chat_key(&Key::Escape, &bindings, &mut buffer, &history, false),
            ChatAction::Stay
        ));
        assert_eq!(buffer.cursor(), 0);
        assert!(buffer.text.is_empty());
        assert!(matches!(
            handle_chat_key(&Key::Escape, &bindings, &mut buffer, &history, false),
            ChatAction::Exit
        ));
    }

    /// A Ctrl chord leaves the chat draft unchanged, as the reference showed for Ctrl+V,
    /// Ctrl+A and Ctrl+C (docs/macro-chat-draft-survey-8d0c-w135-20261209.json).
    #[test]
    fn chord_text_leaves_the_chat_draft_unchanged() {
        let bindings = Bindings::default();
        let history = ChatHistory::default();
        let mut buffer = ChatBuffer::with_prefix("abc");
        for key in [
            Key::Character("v".into()),
            Key::Character("a".into()),
            Key::Character("c".into()),
            Key::Space,
        ] {
            assert!(matches!(
                handle_chat_key(&key, &bindings, &mut buffer, &history, true),
                ChatAction::Stay
            ));
        }
        assert_eq!(buffer.text, "abc");
        assert!(matches!(
            handle_chat_key(
                &Key::Character("v".into()),
                &bindings,
                &mut buffer,
                &history,
                false
            ),
            ChatAction::Stay
        ));
        assert_eq!(buffer.text, "abcv");
    }

    #[test]
    fn clearing_a_tell_draft_keeps_the_link_menu_under_the_line() {
        let bindings = Bindings::default();
        let history = ChatHistory::default();
        let mut buffer = ChatBuffer::with_prefix("/tell Surveynat ");
        buffer.under_link_menu = Some(kuluu_render::input_mode::PassiveCursorState::fresh_chat());
        assert!(matches!(
            handle_chat_key(&Key::Escape, &bindings, &mut buffer, &history, false),
            ChatAction::Stay
        ));
        assert!(buffer.text.is_empty());
        assert!(buffer.under_link_menu.is_some());
    }

    #[test]
    fn a_slash_line_opens_over_the_sub_target_cursor_and_keeps_it_up() {
        let bindings = Bindings::default();
        let history = ChatHistory::default();
        let state = kuluu_render::input_mode::SubTargetState::open(
            kuluu_render::input_mode::SubTargetAction::TypedAttack,
            0,
            InputMode::World,
        );
        let Some(InputMode::Chat(mut line)) = chat_over_cursor(&bindings, KeyCode::Slash, &state)
        else {
            panic!("the chat key opens a line over the cursor");
        };
        // The key that opens the line stays in it, so `/echo` is a command.
        assert_eq!((line.text.as_str(), line.cursor()), ("/", 1));
        assert!(chat_over_cursor(&bindings, KeyCode::Tab, &state).is_none());
        let mut scene = SceneState::default();
        sync_sub_target_open(&InputMode::Chat(line.clone()), &mut scene);
        assert!(scene.sub_target_open);
        // Clearing a typed line keeps the cursor under it.
        line.text = "/attack".into();
        assert!(matches!(
            handle_chat_key(&Key::Escape, &bindings, &mut line, &history, false),
            ChatAction::Stay
        ));
        assert!(line.under_sub_target.is_some());
        sync_sub_target_open(&InputMode::World, &mut scene);
        assert!(!scene.sub_target_open);
        sync_sub_target_open(&InputMode::SubTarget(state), &mut scene);
        assert!(scene.sub_target_open);
        assert!(cursor_ended((3, false), (4, false)));
        assert!(cursor_ended((3, true), (3, false)));
        assert!(!cursor_ended((3, false), (3, true)));
        assert!(!cursor_ended((3, true), (3, true)));
    }

    #[test]
    fn chat_arrows_page_the_submitted_line_history() {
        let bindings = Bindings::default();
        let mut history = ChatHistory::default();
        history.push("/heal");
        history.push("/tell Zilart hi");

        let mut buffer = ChatBuffer::empty();
        buffer.text.push_str("draft");

        for (key, expected) in [
            (Key::ArrowUp, "/tell Zilart hi"),
            (Key::ArrowUp, "/heal"),
            (Key::ArrowDown, "/tell Zilart hi"),
            (Key::ArrowDown, "draft"),
        ] {
            handle_chat_key(&key, &bindings, &mut buffer, &history, false);
            assert_eq!(buffer.text, expected, "after {key:?}");
        }
    }

    #[test]
    fn chat_typing_is_unaffected_by_the_history_bindings() {
        let bindings = Bindings::default();
        let history = ChatHistory::default();
        let mut buffer = ChatBuffer::empty();

        for key in [
            Key::Character("h".into()),
            Key::Character("i".into()),
            Key::Space,
            Key::ArrowUp,
            Key::Character("t".into()),
        ] {
            handle_chat_key(&key, &bindings, &mut buffer, &history, false);
        }

        assert_eq!(buffer.text, "hi t");
    }

    #[test]
    fn clearing_a_recalled_line_resets_the_history_cursor() {
        let bindings = Bindings::default();
        let mut history = ChatHistory::default();
        history.push("/heal");

        let mut buffer = ChatBuffer::empty();
        handle_chat_key(&Key::ArrowUp, &bindings, &mut buffer, &history, false);
        assert_eq!(buffer.history_pos, Some(0));

        handle_chat_key(&Key::Escape, &bindings, &mut buffer, &history, false);
        assert_eq!(buffer.text, "");
        assert_eq!(buffer.history_pos, None);

        handle_chat_key(&Key::ArrowUp, &bindings, &mut buffer, &history, false);
        assert_eq!(buffer.text, "/heal");
    }
}

#[cfg(test)]
mod dialog_esc_gate_tests {
    use super::*;
    use kuluu_snapshot::DialogState;

    /// Drains a tokio mpsc receiver without a runtime (try_recv only).
    pub(super) fn drain(
        cmd_rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>,
    ) -> Vec<AgentCommand> {
        let mut sent = Vec::new();
        while let Ok(msg) = cmd_rx.try_recv() {
            sent.push(msg);
        }
        sent
    }

    #[test]
    fn the_mog_house_root_cursor_wraps_and_other_selections_clamp() {
        let bindings = Bindings::default();
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut moogle_storage = view_house::MoogleStorageRequest::default();
        for (npc_id, key, from, want) in [
            (kuluu_snapshot::MOG_MENU_NPC_ID, Key::ArrowDown, 1, 0),
            (kuluu_snapshot::MOG_MENU_NPC_ID, Key::ArrowUp, 0, 1),
            (17, Key::ArrowDown, 1, 1),
            (17, Key::ArrowUp, 0, 0),
        ] {
            let mut scene_state = SceneState::default();
            scene_state.snapshot.dialog = Some(DialogState {
                npc_id,
                prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into()),
                choices: vec!["Storage".into(), "Delivery Box".into()],
                ..Default::default()
            });
            let mut cursor = DialogCursor {
                cursor: from,
                ..Default::default()
            };
            handle_dialog_key(
                &key,
                &bindings,
                &mut cursor,
                &mut scene_state,
                &cmd_tx,
                &mut moogle_storage,
            );
            assert_eq!(cursor.cursor, want, "npc {npc_id} from {from}");
        }
    }

    /// Up from Examine on the pot menu wraps to Exit, as the reference did.
    #[test]
    fn the_gardening_pot_menu_cursor_wraps() {
        let bindings = Bindings::default();
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut moogle_storage = view_house::MoogleStorageRequest::default();
        let mut scene_state = SceneState::default();
        scene_state.snapshot.dialog = Some(DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(
                kuluu_snapshot::MogHouseMenuLevel::GardeningPot
                    .prompt()
                    .into(),
            ),
            choices: vec!["Examine".into(), "Empty Pot".into(), "Exit".into()],
            ..Default::default()
        });
        let mut cursor = DialogCursor::default();
        for (key, want) in [
            (Key::ArrowUp, 2),
            (Key::ArrowUp, 1),
            (Key::ArrowDown, 2),
            (Key::ArrowDown, 0),
        ] {
            handle_dialog_key(
                &key,
                &bindings,
                &mut cursor,
                &mut scene_state,
                &cmd_tx,
                &mut moogle_storage,
            );
            assert_eq!(cursor.cursor, want);
        }
    }

    /// The exit confirm is one horizontal row, so Left and Right move its cursor.
    #[test]
    fn the_exit_confirm_cursor_moves_with_left_and_right() {
        let bindings = Bindings::default();
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut moogle_storage = view_house::MoogleStorageRequest::default();
        let mut scene_state = SceneState::default();
        scene_state.snapshot.dialog = Some(DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            prompt: Some(kuluu_snapshot::MH_EXIT_CONFIRM_PROMPT.into()),
            choices: vec!["Yes".into(), "No".into()],
            ..Default::default()
        });
        let mut cursor = DialogCursor {
            cursor: 1,
            ..Default::default()
        };
        for (key, want) in [
            (Key::ArrowLeft, 0),
            (Key::ArrowUp, 0),
            (Key::ArrowDown, 0),
            (Key::ArrowLeft, 1),
            (Key::ArrowRight, 0),
        ] {
            handle_dialog_key(
                &key,
                &bindings,
                &mut cursor,
                &mut scene_state,
                &cmd_tx,
                &mut moogle_storage,
            );
            assert_eq!(cursor.cursor, want);
        }
    }

    /// While the VM reports cancel_armed=false (event opcode 0x42,
    /// docs/event-cancel-binding-observations.json), ESC must not send any command.
    #[test]
    fn esc_is_a_noop_while_the_vm_has_disarmed_cancel() {
        let bindings = Bindings::default();
        let mut cursor = DialogCursor::default();
        let mut scene_state = SceneState::default();
        let dialog = DialogState {
            cancel_armed: false,
            ..Default::default()
        };
        scene_state.snapshot.dialog = Some(dialog);

        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut moogle_storage = view_house::MoogleStorageRequest::default();

        assert!(handle_dialog_key(
            &Key::Escape,
            &bindings,
            &mut cursor,
            &mut scene_state,
            &cmd_tx,
            &mut moogle_storage
        )
        .is_none());

        let sent = drain(&mut cmd_rx);
        assert!(
            sent.is_empty(),
            "ESC must not send any command while cancel is disarmed, got {sent:?}"
        );
    }

    /// A plain conversation (cancel_armed=true) still cancels with EndEvent.
    #[test]
    fn esc_sends_end_event_while_cancel_is_armed() {
        let bindings = Bindings::default();
        let mut cursor = DialogCursor::default();
        let mut scene_state = SceneState::default();
        let dialog = DialogState {
            cancel_armed: true,
            ..Default::default()
        };
        scene_state.snapshot.dialog = Some(dialog);

        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut moogle_storage = view_house::MoogleStorageRequest::default();

        assert!(handle_dialog_key(
            &Key::Escape,
            &bindings,
            &mut cursor,
            &mut scene_state,
            &cmd_tx,
            &mut moogle_storage
        )
        .is_none());

        let sent = drain(&mut cmd_rx);
        assert_eq!(sent, vec![AgentCommand::EndEventBack]);
    }
}

/// The CS input lock at the system level: while a VM-driven event frame is up, keys route
/// through the dialog handler even when InputMode says otherwise — Enter advances the event
/// with the map open in Menu(Map) mode (event 503's beat), and ESC respects cancel_armed
/// instead of closing whatever window is up.
#[cfg(test)]
mod cs_input_lock_tests {
    use super::*;
    use bevy::input::keyboard::KeyCode;
    use kuluu_snapshot::DialogState;

    /// The full resource set text_input_system's parameters fetch, so the gate
    /// can be driven on a bare app exactly like cutscene.rs's tests do.
    /// Message storage covers every reader/writer the system carries,
    /// including the slash writers for LogoutRequested and ExitNowRequested. CutsceneMode is
    /// initialized by the plugin in production; the gate reads it
    /// unconditionally, so the bare app carries a default.
    ///
    /// The app also applies target requests, as TargetSelectionPlugin does in production.
    pub(super) fn gate_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = gate_app_without_target_owner(cmd_tx);
        crate::view_native::target_selection::plugin::add_target_assign(&mut app);
        app
    }

    /// [`gate_app`] with no owner for target requests.
    pub(super) fn gate_app_without_target_owner(
        cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>,
    ) -> App {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .add_message::<AppExit>()
            .add_message::<LoadMmbRequest>()
            .add_message::<LoadMzbRequest>()
            .add_message::<kuluu_render::sub_area_activation::SetSubArea>()
            .add_message::<DebugHeightsRequest>()
            .add_message::<kuluu_render::audio::SfxEvent>()
            .add_message::<crate::view_native::screenshot::ScreenshotRequest>()
            .add_message::<kuluu_render::logout_flow::LogoutRequested>()
            .add_message::<crate::view_native::logout_flow::ExitNowRequested>();
        app.insert_resource(CommandTx(cmd_tx));
        app.insert_resource(Bindings::default());
        app.insert_resource(KeybindsStateRes {
            store: crate::keybinds_store::KeybindsStore::new(
                std::env::temp_dir().join("kuluu-cs-gate-tests-unused.json"),
            ),
            persisted: Default::default(),
        });
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        app.insert_resource(InputMode::Menu(stack));
        app.insert_resource(Target::default());
        app.insert_resource(kuluu_render::LockOn::default());
        app.insert_resource(crate::view_native::auto_target::AutoAttack::default());
        app.insert_resource(SceneState::default());
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::default());
        app.insert_resource(crate::view_native::navmesh_overlay::NavmeshOverlayVisible::default());
        app.insert_resource(crate::view_native::navmesh::NavmeshState::default());
        app.insert_resource(bevy_framepace::FramepaceSettings::default());
        app.insert_resource(CaptureMode::default());
        app.insert_resource(kuluu_render::EventLog::default());
        app.add_plugins(kuluu_render::client_settings::ClientSettingsPlugin);
        app.insert_resource(kuluu_render::hud::HudVerbosity::default());
        app.insert_resource(kuluu_render::hud::HudPanels::default());
        app.insert_resource(kuluu_render::hud::network_status::NetStatusVisible::default());
        app.insert_resource(kuluu_render::vana_time::VanaClock::default());
        app.insert_resource(kuluu_render::hud::vana_clock::VanaClockVisible::default());
        app.insert_resource(kuluu_render::minimap::MinimapMode::default());
        app.insert_resource(kuluu_render::minimap::MinimapVisible::default());
        app.insert_resource(kuluu_render::minimap_bake::TopdownCullPolicy::default());
        app.insert_resource(kuluu_render::audio::AudioMuteState::default());
        app.insert_resource(kuluu_render::minimap::MinimapZoom::default());
        app.insert_resource(kuluu_render::minimap::MinimapView::default());
        app.insert_resource(kuluu_render::minimap::MinimapState::default());
        app.insert_resource(kuluu_render::combat_stance::RestStance::default());
        app.insert_resource(kuluu_render::hud::status_panel::StatusPageOpen::default());
        app.insert_resource(kuluu_render::hud::item_detail::SortOptions::default());
        app.insert_resource(kuluu_render::hud::item_detail::ItemMenuFocus::default());
        app.insert_resource(kuluu_render::hud::item_screen::ItemScreenContainer::default());
        app.insert_resource(kuluu_render::hud::item_screen::ItemListViewport::default());
        app.insert_resource(kuluu_render::hud::check_view::CheckTarget::default());
        app.insert_resource(kuluu_render::hud::bazaar_view::BazaarScreenState::default());
        app.insert_resource(kuluu_render::hud::shop::ShopScreenState::default());
        app.insert_resource(kuluu_render::hud::delivery::DeliveryScreenState::default());
        app.insert_resource(kuluu_render::hud::delivery::DeliveryInventory::default());
        app.insert_resource(kuluu_render::hud::auction::AuctionScreenState::default());
        app.insert_resource(kuluu_render::hud::auction::AuctionSellInventory::default());
        app.insert_resource(crate::view_native::command_surface::CommandSurface::default());
        app.add_plugins(crate::view_native::command_feedback::CommandFeedbackPlugin);
        app.add_plugins((
            crate::view_native::client_options::OptionCommandsPlugin,
            crate::view_native::slash_commands::DiagnosticsOutcomePlugin,
            crate::view_native::slash_commands::MovementOutcomePlugin,
            crate::view_native::slash_commands::StatusMenuOutcomePlugin,
            crate::view_native::slash_commands::DeliveryBoxCommandsPlugin,
            kuluu_render::hud::vana_clock::HostClockPlugin,
        ));
        app.add_message::<crate::view_native::slash_commands::StorageCommandIssued>();
        app.insert_resource(crate::view_native::slash_commands::all_plugin_commands());
        app.insert_resource(kuluu_render::fishing_spot::FishingSpot::default());
        app.insert_resource(ActiveChatTab::default());
        app.insert_resource(ChatHistory::default());
        app.insert_resource(kuluu_render::hud::map_screen::MapScreenState::default());
        app.insert_resource(kuluu_render::hud::map_screen::MapMarkers::default());
        app.insert_resource(kuluu_render::hud::map_screen::MapView::default());
        app.insert_resource(kuluu_render::hud::map_screen::ChangeMapCatalog::default());
        super::map_input::install_key_route(&mut app);
        app.insert_resource(kuluu_render::hud::death_prompt::DeathPromptSelection::default());
        app.insert_resource(WorldKeyClaims::default());
        app.insert_resource(crate::view_native::DatRootRes(None));
        app.insert_resource(kuluu_render::dat_mzb::DrawDistance::default());
        app.insert_resource(ChatScroll::default());
        app.insert_resource(kuluu_render::hud::chat_panel::BattleScroll::default());
        app.insert_resource(kuluu_render::hud::chat_panel::DebugScroll::default());
        app.insert_resource(kuluu_render::hud::menu::DynamicMenu::default());
        app.add_systems(
            Update,
            text_input_system.in_set(provider_menu::NativeProviderMenuSet::Dispatch),
        );
        app
    }

    #[test]
    fn fishing_confirmation_is_exclusive_across_world_and_logical_input() {
        use crate::view_native::fishing::FishingInputPlugin;
        use crate::view_native::gamepad_input::PadPressed;
        use crate::view_native::input::{handle_input_system, AutoRun, WorldInputClaim};
        use crate::view_native::AppPhase;
        use bevy::state::app::StatesPlugin;
        use kuluu_render::{CameraMode, CameraTransition, ChaseCamera, CursorLockRequest};
        use kuluu_session::state::FishingInput;

        for enabled in [false, true] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(16);
            let mut app = gate_app(tx);
            app.add_plugins((MinimalPlugins, StatesPlugin))
                .init_state::<AppPhase>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<PadPressed>()
                .init_resource::<WorldInputClaim>()
                .init_resource::<AutoRun>()
                .init_resource::<CameraMode>()
                .init_resource::<CameraTransition>()
                .init_resource::<ChaseCamera>()
                .init_resource::<CursorLockRequest>()
                .init_resource::<kuluu_render::combat_stance::WalkMode>()
                .init_resource::<kuluu_render::hud_hide::HudHidden>()
                .add_message::<bevy::window::WindowCloseRequested>()
                .add_systems(Update, handle_input_system.before(text_input_system));
            if enabled {
                app.add_plugins(FishingInputPlugin);
            }
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            {
                // The confirm key opens Commands only for a player in a zone.
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
                scene.snapshot.self_char_id = Some(3);
            }
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_fishing = Some(kuluu_snapshot::SelfFishing {
                phase: 1,
                fish_max: 100,
                fish_hp: 100,
                arrow: None,
                size: None,
                fight_flags: None,
            });
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Enter);
            press(&mut app, Key::Enter);
            app.update();
            let commands: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            if enabled {
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::World
                ));
                assert_eq!(
                    commands
                        .iter()
                        .filter(|command| matches!(
                            command,
                            AgentCommand::FishingInput {
                                input: FishingInput::Confirm
                            }
                        ))
                        .count(),
                    1
                );
                app.world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .clear();
                press(&mut app, Key::Enter);
                app.update();
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::World
                ));
                assert!(rx.try_recv().is_err());
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_fishing = None;
                press(&mut app, Key::Enter);
                app.update();
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::Menu(stack) if stack.commands.is_some()
                ));
            } else {
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::Menu(stack) if stack.commands.is_some()
                ));
                assert!(!commands
                    .iter()
                    .any(|command| matches!(command, AgentCommand::FishingInput { .. })));
            }
        }
    }

    /// The gate app plus the lock's key owner, ordered as DialogUiPlugin
    /// orders it.
    fn locked_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = gate_app(cmd_tx);
        app.add_systems(Update, dialog::dialog_input_system.after(text_input_system));
        app
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }

    /// Event 503's map beat: the coupon line is up with the map open in Menu(Map) mode and the
    /// VM disarmed ESC-cancel. Enter must advance the event (EndEventChoice), not fall through
    /// to the menu handler — without the gate a human playthrough hangs here.
    #[test]
    fn enter_advances_the_event_with_the_map_open() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = locked_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            cancel_armed: false,
            ..Default::default()
        });
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked());

        press(&mut app, Key::Enter);
        app.update();

        let sent = dialog_esc_gate_tests::drain(&mut cmd_rx);
        assert_eq!(
            sent,
            vec![AgentCommand::EndEventChoice {
                event_id: 0,
                act_index: 0,
                event_num: 0,
                choice: 0
            }],
            "Enter must advance the event, got {sent:?}"
        );
    }

    /// Same state, ESC instead: with cancel disarmed (event 503's second opcode) no command may
    /// go out at all — the map cannot be closed by hand while the frame is up.
    #[test]
    fn esc_cannot_close_the_map_while_disarmed() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = locked_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            cancel_armed: false,
            ..Default::default()
        });
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked());

        press(&mut app, Key::Escape);
        app.update();

        let sent = dialog_esc_gate_tests::drain(&mut cmd_rx);
        assert!(
            sent.is_empty(),
            "ESC must be a no-op while disarmed, got {sent:?}"
        );
    }

    /// Between the frames of a running event the world keys do nothing. The keys
    /// return when the event ends.
    #[test]
    fn an_event_wait_holds_the_world_keys_until_the_event_ends() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.insert_resource(kuluu_render::cutscene::CutsceneMode::active_locked());

        press(&mut app, Key::Space);
        app.update();
        assert!(
            matches!(*app.world().resource::<InputMode>(), InputMode::World),
            "the chat key must not open chat inside an event wait"
        );

        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .end();
        press(&mut app, Key::Space);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
    }

    /// The gate must not overreach: with no cutscene session active (the gate
    /// app's default CutsceneMode) the same Menu(Map) + frame state routes to
    /// the menu handler as before — its map-beat branch cancels the event
    /// unconditionally (no cancel_armed check), which is exactly what the
    /// gated path refuses.
    #[test]
    fn without_a_cutscene_session_the_menu_handler_keeps_the_keys() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = gate_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            cancel_armed: false,
            ..Default::default()
        });
        press(&mut app, Key::Escape);
        app.update();

        let sent = dialog_esc_gate_tests::drain(&mut cmd_rx);
        assert_eq!(
            sent,
            vec![AgentCommand::EndEvent],
            "the map handler's own cancel must run when no CS session is active, got {sent:?}"
        );
    }
}

/// Auto-Enter CS at the system level: with the Debug row on, eligible
/// message frames advance themselves after their read time (the same
/// `EndEventChoice` Enter would send), and the frames the player must answer
/// stay manual.
#[cfg(test)]
mod auto_enter_tests {
    use super::*;
    use kuluu_snapshot::DialogState;

    /// A headless app carrying only auto_enter_cs_system's parameters;
    /// MinimalPlugins supplies the Time resource and its per-update advance.
    fn auto_enter_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(CommandTx(cmd_tx));
        app.insert_resource(kuluu_render::hud::HudPanels::default());
        app.insert_resource(SceneState::default());
        app.add_systems(Update, auto_enter_cs_system);
        app
    }

    fn eligible_frame() -> DialogState {
        DialogState {
            npc_id: 0x010E6001,
            act_index: 7,
            event_para: 230,
            prompt: Some("A line of narration.".into()),
            ..Default::default()
        }
    }

    #[test]
    fn off_sends_nothing() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = auto_enter_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(eligible_frame());
        for _ in 0..3 {
            app.update();
        }
        assert!(dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty());
    }

    #[test]
    fn choice_frames_are_never_advanced() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = auto_enter_app(cmd_tx);
        let mut d = eligible_frame();
        d.choices.push("Yes".into());
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(d);
        app.world_mut()
            .resource_mut::<kuluu_render::hud::HudPanels>()
            .auto_enter_cs = true;
        for _ in 0..3 {
            app.update();
        }
        assert!(dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty());
    }

    #[test]
    fn blacklisted_speakers_are_never_advanced() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = auto_enter_app(cmd_tx);
        let mut d = eligible_frame();
        d.npc_name = Some("Paintbrush of Souls".into());
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(d);
        app.world_mut()
            .resource_mut::<kuluu_render::hud::HudPanels>()
            .auto_enter_cs = true;
        for _ in 0..3 {
            app.update();
        }
        assert!(dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty());
    }

    /// The read-time floor is 1.5 s of wall clock, so this test runs real
    /// time; the deadline bounds a wedged clock.
    #[test]
    fn eligible_frame_advances_exactly_once_after_its_read_time() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = auto_enter_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(eligible_frame());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::HudPanels>()
            .auto_enter_cs = true;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
        let mut sent = Vec::new();
        while sent.is_empty() && std::time::Instant::now() < deadline {
            app.update();
            sent = dialog_esc_gate_tests::drain(&mut cmd_rx);
        }
        assert_eq!(
            sent,
            vec![AgentCommand::EndEventChoice {
                event_id: 0x010E6001,
                act_index: 7,
                event_num: 230,
                choice: 0
            }],
            "the eligible frame must advance exactly once, got {sent:?}"
        );
    }

    /// A manual Enter landing just before the clock's fire must hold it: the
    /// snapshot is still on the pre-advance frame, and sending would make the
    /// session dismiss the frame the manual advance just opened. Runs real
    /// time up to the 1.5 s read-time floor plus guard margin.
    #[test]
    fn a_recent_manual_advance_holds_the_fire() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = auto_enter_app(cmd_tx);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(eligible_frame());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::HudPanels>()
            .auto_enter_cs = true;
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(1300) {
            app.update();
        }
        app.world_mut()
            .resource_mut::<SceneState>()
            .last_manual_dialog_advance = Some(std::time::Instant::now());
        while start.elapsed() < std::time::Duration::from_millis(1900) {
            app.update();
        }
        assert!(
            dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty(),
            "the manual-advance guard must hold the fire"
        );
    }
}

#[cfg(test)]
mod menu_confirm_cue_tests;
#[cfg(test)]
mod party_cursor_tests;

/// "Switch Target" (PickSub) starts the sub-target cursor on the main target,
/// and confirming asks the server to move the battle target to the cursor's mob.
#[cfg(test)]
mod sub_target_pick_tests {
    use super::*;
    use kuluu_render::input_mode::SubTargetAction;
    use kuluu_snapshot::{Entity, EntityKind, PartyMember, Vec3};

    pub(super) fn ent(id: u32, kind: EntityKind, x: f32) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind,
            name: Some(format!("e{id}")),
            pos: Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    /// docs/event-work-monstrosity-landed-check-implement-084c-w437-20261225.json,
    /// `monster_skill.reference_menu`: a monster skill row takes a target and
    /// then sends ActionID 0x19 with the skill id.
    #[test]
    fn a_monster_skill_takes_a_target_and_sends_its_action() {
        use kuluu_render::hud::menu::DynamicMenuAction as A;
        let action = A::MonsterSkill { skill_id: 257 };
        let sub = sub_target_action_for(action).expect("a target step");
        assert_eq!(sub, SubTargetAction::MonsterSkill(257));
        assert!(kuluu_render::sub_target::action_flags(sub).can_target_enemy());
        assert_eq!(dynamic_action_for(sub), action);
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let sent = dispatch_dynamic_menu_action(
            action,
            Some(7),
            Vec3::default(),
            &[ent(7, EntityKind::Mob, 3.0)],
            &tx,
            &mut SceneState::default(),
            None,
        );
        assert_eq!(sent, DynamicActionSubmission::Submitted);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: 7,
                kind: ActionKind::MonsterSkill { skill_id: 257 },
                ..
            })
        ));
    }

    pub(super) fn party_member(id: u32) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: Some(format!("p{id}")),
            hp: 100,
            mp: 100,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    use crate::test_support::SELF_ID;
    const MOB_ID: u32 = 0x0200_0001;
    const MOB2_ID: u32 = 0x0200_0002;
    const PARTY_ID: u32 = 0x0100_0002;
    const ENEMY_PET_ID: u32 = 0x0300_0001;
    const OWNED_PET_ID: u32 = 0x0300_0002;
    const PARTY_PET_ID: u32 = 0x0300_0003;

    fn with_allegiance(mut e: Entity, allegiance: u8) -> Entity {
        e.char_flags.allegiance = allegiance;
        e
    }

    // xi::Allegiance values (vendor/server/data/enums/allegiance.yaml): the
    // nation band, so the scene exercises the PVP pet inequality.
    const SELF_NATION: u8 = 2;
    const ENEMY_NATION: u8 = 3;

    /// Self at the origin on the San d'Oria allegiance, the engaged mob 5
    /// yalms out, a second mob 8 yalms out, a party member 3 yalms out, an
    /// enemy pet 6 yalms out, and the owned/party pets 4 yalms out. Pets
    /// carry no claim: the server never sets one on a pet
    /// (vendor/server/src/map/utils/battleutils.cpp ClaimMob).
    fn battle_scene() -> SceneState {
        let mut s = SceneState::default();
        s.snapshot.self_char_id = Some(SELF_ID);
        s.snapshot.entities = vec![
            with_allegiance(ent(SELF_ID, EntityKind::Pc, 0.0), SELF_NATION),
            ent(MOB_ID, EntityKind::Mob, 5.0),
            ent(MOB2_ID, EntityKind::Mob, 8.0),
            ent(PARTY_ID, EntityKind::Pc, 3.0),
            with_allegiance(ent(ENEMY_PET_ID, EntityKind::Pet, 6.0), ENEMY_NATION),
            with_allegiance(ent(OWNED_PET_ID, EntityKind::Pet, 4.0), SELF_NATION),
            with_allegiance(ent(PARTY_PET_ID, EntityKind::Pet, 4.0), SELF_NATION),
        ];
        s.snapshot.party = vec![party_member(PARTY_ID)];
        s
    }

    const NPC_ID: u32 = 0x0100_0100;
    const MEMBER3_ID: u32 = 0x0100_0003;

    fn typed_open(
        scene: &mut SceneState,
        target: Option<u32>,
    ) -> kuluu_render::input_mode::SubTargetState {
        let cure = ffxi_vocab::spell_names::id_for("Cure").unwrap();
        let Some(InputMode::SubTarget(st)) = open_slash_sub_target(
            SubTargetAction::Spell(cure),
            None,
            target,
            scene,
            None,
            false,
        ) else {
            panic!("Cure <st> must open the cursor");
        };
        assert!(st.typed_spell);
        st
    }

    /// A party of three (caster, PARTY_ID, MEMBER3_ID) with an NPC and mobs near.
    fn party_scene() -> SceneState {
        let mut scene = battle_scene();
        scene
            .snapshot
            .entities
            .push(ent(NPC_ID, EntityKind::Npc, 2.0));
        scene
            .snapshot
            .entities
            .push(ent(MEMBER3_ID, EntityKind::Pc, 4.0));
        scene.snapshot.party = vec![
            party_member(SELF_ID),
            party_member(PARTY_ID),
            party_member(MEMBER3_ID),
        ];
        scene
    }

    #[test]
    fn a_typed_cursor_opens_on_the_caster_with_no_target() {
        let mut scene = party_scene();
        assert_eq!(typed_open(&mut scene, None).candidate, Some(SELF_ID));
    }

    /// The reach follows the camera eye, not the player: a mob near the player
    /// drops out when the eye is too far, and a farther one stays when it is near.
    #[test]
    fn a_cursor_reaches_fifty_yalms_from_the_camera_eye() {
        let mut scene = party_scene();
        let at = |scene: &SceneState, id: u32| {
            let mob = scene.snapshot.entities.iter().find(|e| e.id == id);
            kuluu_render::ffxi_to_bevy(mob.unwrap().pos)
        };
        for (distance, reached) in [(49.7, true), (50.7, false)] {
            scene.camera_eye = Some(at(&scene, MOB_ID) + bevy::math::Vec3::Y * distance);
            let shown = gather_filtered_sub_targets(&scene, None)
                .iter()
                .find(|e| e.id == MOB_ID)
                .unwrap()
                .in_range;
            assert_eq!(shown, reached, "{distance} yalms");
        }
        scene.camera_eye = None;
        let without_eye = gather_filtered_sub_targets(&scene, None);
        let mob = without_eye.iter().find(|e| e.id == MOB_ID).unwrap();
        assert!(mob.in_range, "the player stands in for a missing eye");
    }

    #[test]
    fn only_the_stnpc_cursor_leaves_an_undrawn_actor_out() {
        let mut scene = party_scene();
        scene.undrawn_actors.insert(NPC_ID);
        let stnpc = super::super::slash_commands::sub_target_token("<stnpc>")
            .unwrap()
            .unwrap();
        let drawn = |scene: &SceneState, filter| {
            gather_filtered_sub_targets(scene, filter)
                .iter()
                .find(|e| e.id == NPC_ID)
                .unwrap()
                .drawn
        };
        assert!(!drawn(&scene, Some(stnpc.0)));
        assert!(drawn(&scene, None));
        assert!(drawn(
            &scene,
            Some(ffxi_vocab::valid_target::TargetFlags::NPC)
        ));
    }

    #[test]
    fn a_typed_cursor_keeps_a_friendly_main_target_and_leaves_a_hostile_one() {
        let mut scene = party_scene();
        for id in [PARTY_ID, NPC_ID] {
            assert_eq!(typed_open(&mut scene, Some(id)).candidate, Some(id));
        }
        assert_eq!(
            typed_open(&mut scene, Some(MOB_ID)).candidate,
            Some(SELF_ID)
        );
    }

    #[test]
    fn up_and_down_walk_only_the_party_list_with_wrap() {
        use kuluu_render::keybinds::TargetCursorKey::{Down, Up};
        let mut scene = party_scene();
        let mut st = typed_open(&mut scene, None);
        let walk = |st: &mut kuluu_render::input_mode::SubTargetState, k| {
            step_typed_spell_cursor(st, &scene, Some(k), false);
            st.candidate
        };
        assert_eq!(walk(&mut st, Down), Some(PARTY_ID));
        assert_eq!(walk(&mut st, Down), Some(MEMBER3_ID));
        assert_eq!(walk(&mut st, Down), Some(SELF_ID));
        assert_eq!(walk(&mut st, Up), Some(MEMBER3_ID));
        assert_eq!(walk(&mut st, Up), Some(PARTY_ID));
    }

    #[test]
    fn up_and_down_without_a_party_return_to_the_caster() {
        use kuluu_render::keybinds::TargetCursorKey::{Down, Up};
        let mut scene = battle_scene();
        scene.snapshot.party.clear();
        let mut st = typed_open(&mut scene, None);
        step_typed_spell_cursor(&mut st, &scene, Some(Down), false);
        assert_eq!(st.candidate, Some(SELF_ID));
        st.candidate = Some(MOB_ID);
        step_typed_spell_cursor(&mut st, &scene, Some(Up), false);
        assert_eq!(st.candidate, Some(SELF_ID));
    }

    #[test]
    fn up_and_down_keep_a_cursor_whose_narrowing_leaves_the_caster_out() {
        use kuluu_render::keybinds::TargetCursorKey::{Down, Up};
        let narrow = super::super::slash_commands::sub_target_token("<stnpc>").unwrap();
        assert!(narrow.is_some());
        let mut scene = party_scene();
        let dia = ffxi_vocab::spell_names::id_for("Dia").unwrap();
        let Some(InputMode::SubTarget(mut st)) = open_slash_sub_target(
            SubTargetAction::Spell(dia),
            narrow,
            Some(MOB2_ID),
            &mut scene,
            None,
            false,
        ) else {
            panic!("Dia <stnpc> must open the cursor");
        };
        for key in [Down, Up] {
            step_typed_spell_cursor(&mut st, &scene, Some(key), false);
            assert_eq!(st.candidate, Some(MOB2_ID), "{key:?}");
        }
    }

    #[test]
    fn left_and_right_reach_npcs_and_mobs_and_never_an_empty_slot() {
        use kuluu_render::keybinds::TargetCursorKey::Right;
        let mut scene = party_scene();
        let mut st = typed_open(&mut scene, None);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..20 {
            step_typed_spell_cursor(&mut st, &scene, Some(Right), false);
            let id = st.candidate.expect("never an empty slot");
            assert!(scene.snapshot.entities.iter().any(|e| e.id == id));
            seen.insert(id);
        }
        assert!(seen.contains(&NPC_ID));
        assert!(seen.contains(&MOB_ID));
        assert!(seen.contains(&PARTY_ID));
    }

    #[test]
    fn tab_cycles_the_ring_without_the_caster() {
        let mut scene = party_scene();
        let mut st = typed_open(&mut scene, None);
        for shift in [false, true] {
            for _ in 0..20 {
                step_typed_spell_cursor(&mut st, &scene, None, shift);
                assert_ne!(st.candidate, Some(SELF_ID));
                assert!(st.candidate.is_some());
            }
        }
    }

    #[test]
    fn party_list_step_wraps_and_falls_back_to_the_caster() {
        let party = [1, 2, 3];
        assert_eq!(party_list_step(&party, 1, Some(3), false), Some(1));
        assert_eq!(party_list_step(&party, 1, Some(1), true), Some(3));
        assert_eq!(party_list_step(&party, 1, Some(99), false), Some(2));
        assert_eq!(party_list_step(&[1], 1, Some(9), false), Some(1));
        assert_eq!(party_list_step(&[], 1, None, true), Some(1));
    }

    #[test]
    fn narrowed_raise_keeps_dead_targets_and_party_membership() {
        use ffxi_vocab::valid_target::TargetFlags;
        let mut scene = battle_scene();
        scene.snapshot.party.push(party_member(SELF_ID));
        let mut alliance = party_member(PARTY_PET_ID);
        alliance.party_no = 1;
        scene.snapshot.party.push(alliance);
        for id in [PARTY_ID, PARTY_PET_ID] {
            let entity = scene
                .snapshot
                .entities
                .iter_mut()
                .find(|e| e.id == id)
                .unwrap();
            entity.kind = EntityKind::Pc;
            entity.hp_pct = Some(0);
        }
        let raise = ffxi_vocab::spell_names::id_for("Raise").unwrap();
        for (mask, expected) in [
            (TargetFlags::PLAYER, PARTY_PET_ID),
            (TargetFlags::PLAYER_PARTY, PARTY_ID),
            (TargetFlags::PLAYER_ALLIANCE, PARTY_PET_ID),
        ] {
            let mode = open_sub_target_narrowed(
                SubTargetAction::Spell(raise),
                Some(TargetFlags(mask)),
                Some(PARTY_PET_ID),
                &mut scene,
                InputMode::World,
            );
            let Some(InputMode::SubTarget(st)) = mode else {
                panic!("Raise must retain its corpse candidates");
            };
            assert_eq!(st.candidate, Some(expected));
            assert!(TargetFlags(st.flags).contains(TargetFlags::PLAYER_DEAD));
        }
    }

    #[test]
    fn pick_sub_starts_on_the_main_target() {
        let mut scene = battle_scene();
        let mode = open_sub_target(
            SubTargetAction::PickSub,
            Some(MOB_ID),
            &mut scene,
            InputMode::World,
        )
        .expect("the picker must open with candidates in range");
        let InputMode::SubTarget(st) = &mode else {
            panic!("expected the sub-target picker, got {mode:?}");
        };
        assert_eq!(st.candidate, Some(MOB_ID));
    }

    #[test]
    fn pick_sub_confirm_sends_a_change_target_and_holds_the_picker() {
        let mut scene = battle_scene();
        let mode = open_sub_target(
            SubTargetAction::PickSub,
            Some(MOB_ID),
            &mut scene,
            InputMode::World,
        )
        .unwrap();
        let InputMode::SubTarget(mut st) = mode else {
            panic!("expected the sub-target picker");
        };
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let entities = scene.snapshot.entities.clone();
        let next = handle_sub_target_key(
            &Key::Enter,
            &Bindings::default(),
            &mut st,
            &mut scene,
            &entities,
            &cmd_tx,
            None,
            &mut Target::default(),
            &mut false,
        );
        assert!(
            next.is_none(),
            "confirm must hold the picker up for the server's 0x058: {next:?}"
        );
        let sent = cmd_rx
            .try_recv()
            .expect("confirm must send the ChangeTarget");
        assert!(
            matches!(
                sent,
                AgentCommand::Action {
                    target_id,
                    kind: ActionKind::ChangeTarget,
                    ..
                } if target_id == st.candidate.unwrap()
            ),
            "confirm must ask the server to move the battle target to the chosen candidate: {sent:?}"
        );
        assert_eq!(
            st.pending_switch, st.candidate,
            "the sent candidate must arm the answer wait"
        );
        assert!(st.pending_since.is_some());
    }

    /// The candidate sits inside the sub-target range, beyond the server's
    /// engage range: the switch is sent and the server answers.
    #[test]
    fn pick_sub_confirm_sends_a_mob_beyond_thirty_yalms() {
        let far_id: u32 = 0x0200_0003;
        let mut scene = battle_scene();
        scene
            .snapshot
            .entities
            .push(ent(far_id, EntityKind::Mob, 40.0));
        let mode = open_sub_target(
            SubTargetAction::PickSub,
            Some(MOB_ID),
            &mut scene,
            InputMode::World,
        )
        .unwrap();
        let InputMode::SubTarget(mut st) = mode else {
            panic!("expected the sub-target picker");
        };
        st.candidate = Some(far_id);
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let entities = scene.snapshot.entities.clone();
        handle_sub_target_key(
            &Key::Enter,
            &Bindings::default(),
            &mut st,
            &mut scene,
            &entities,
            &cmd_tx,
            None,
            &mut Target::default(),
            &mut false,
        );
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id,
                kind: ActionKind::ChangeTarget,
                ..
            }) if target_id == far_id
        ));
    }

    /// Enemy pets are valid Switch Target candidates, friendly pets are not,
    /// and the picker starts on a targeted enemy pet, not on a friendly one.
    #[test]
    fn switch_target_includes_enemy_pets_not_friendly_pets() {
        let scene = battle_scene();
        let flags = kuluu_render::sub_target::action_flags(SubTargetAction::PickSub);
        let ents = gather_sub_target_entities(&scene);
        let by_id = |id: u32| ents.iter().find(|e| e.id == id).expect("scene entity");
        assert!(kuluu_render::sub_target::entity_valid(
            flags,
            by_id(ENEMY_PET_ID)
        ));
        assert!(!kuluu_render::sub_target::entity_valid(
            flags,
            by_id(OWNED_PET_ID)
        ));
        assert!(!kuluu_render::sub_target::entity_valid(
            flags,
            by_id(PARTY_PET_ID)
        ));
        let start = |target: u32| {
            let mode = open_sub_target(
                SubTargetAction::PickSub,
                Some(target),
                &mut battle_scene(),
                InputMode::World,
            );
            match mode {
                Some(InputMode::SubTarget(st)) => st.candidate,
                _ => None,
            }
        };
        assert_eq!(start(ENEMY_PET_ID), Some(ENEMY_PET_ID));
        assert_ne!(start(OWNED_PET_ID), Some(OWNED_PET_ID));
    }

    #[test]
    fn a_spell_prompt_leaves_a_hostile_main_target_only_for_a_spell_the_caster_takes() {
        let cure = ffxi_vocab::spell_names::id_for("Cure").unwrap();
        let dia = ffxi_vocab::spell_names::id_for("Dia").unwrap();
        for (spell, expected) in [(cure, SELF_ID), (dia, MOB_ID)] {
            let mut scene = battle_scene();
            let mode = open_sub_target(
                SubTargetAction::Spell(spell),
                Some(MOB_ID),
                &mut scene,
                InputMode::World,
            );
            let Some(InputMode::SubTarget(st)) = mode else {
                panic!("expected the sub-target picker");
            };
            assert_eq!(st.candidate, Some(expected), "spell {spell}");
        }
    }

    #[test]
    fn a_targeting_key_moves_a_cursor_only_to_an_actor_its_action_takes() {
        let cure = ffxi_vocab::spell_names::id_for("Cure").unwrap();
        let dia = ffxi_vocab::spell_names::id_for("Dia").unwrap();
        let mut camera = Camera::default();
        camera.computed.clip_from_view = bevy::math::proj::perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
        let eye = bevy::prelude::Transform::from_xyz(-5.0, 1.0, 0.0).looking_at(
            bevy::prelude::Vec3::new(10.0, 1.0, 0.0),
            bevy::prelude::Vec3::Y,
        );
        let press = |action: SubTargetAction, key: KeyCode, flags: Option<u16>| {
            let mut scene = battle_scene();
            if matches!(action, SubTargetAction::Trade { .. }) {
                let npc = ent(NPC_ID, EntityKind::Npc, 2.0);
                scene.snapshot.entities.push(npc);
            }
            let mode = open_sub_target(action, Some(MOB_ID), &mut scene, InputMode::World);
            let Some(InputMode::SubTarget(mut st)) = mode else {
                panic!("expected the sub-target picker");
            };
            st.candidate = Some(MOB2_ID);
            st.flags = flags.unwrap_or(st.flags);
            let sources = CursorPickSources {
                order: None,
                actor_order: None,
                camera: Some((&camera, &eye)),
            };
            let taken =
                target_key_over_cursor(&mut st, key, &Bindings::default(), &scene, &sources);
            (taken, st.candidate)
        };
        let moved = |spell, key| press(SubTargetAction::Spell(spell), key, None);
        assert_eq!(moved(cure, KeyCode::F1), (true, Some(SELF_ID)));
        assert_eq!(moved(cure, KeyCode::F2), (true, Some(PARTY_ID)));
        assert_eq!(moved(cure, KeyCode::F3), (true, Some(MOB2_ID)), "empty row");
        assert_eq!(moved(cure, KeyCode::F7), (true, Some(SELF_ID)));
        assert_eq!(moved(cure, KeyCode::F8), (true, Some(MOB_ID)));
        assert_eq!(moved(cure, KeyCode::F9), (true, Some(PARTY_ID)));
        assert_eq!(moved(cure, KeyCode::F10), (true, Some(MOB_ID)));
        assert_eq!(moved(dia, KeyCode::F1), (true, Some(MOB2_ID)));
        assert_eq!(moved(dia, KeyCode::F2), (true, Some(MOB2_ID)));
        assert_eq!(moved(dia, KeyCode::F7), (true, Some(MOB2_ID)));
        assert_eq!(moved(dia, KeyCode::F8), (true, Some(MOB_ID)));
        assert_eq!(moved(cure, KeyCode::Tab), (false, Some(MOB2_ID)));
        let party_only = Some(ffxi_vocab::valid_target::TargetFlags::PLAYER_PARTY);
        assert_eq!(
            press(SubTargetAction::Spell(cure), KeyCode::F1, party_only),
            (true, Some(MOB2_ID)),
            "the player needs the self flag"
        );
        let trade = |key| {
            let return_root_cursor = 0;
            press(SubTargetAction::Trade { return_root_cursor }, key, None).1
        };
        assert_eq!(trade(KeyCode::F1), Some(MOB2_ID));
        assert_eq!(trade(KeyCode::F2), Some(PARTY_ID));
        assert_eq!(trade(KeyCode::F8), Some(NPC_ID));
        assert_eq!(trade(KeyCode::F9), Some(PARTY_ID));
        assert_eq!(trade(KeyCode::F10), Some(NPC_ID));
    }

    /// The retail "confirm on the current target" rule stays for actions:
    /// Cure on a valid party target parks on it, not on self.
    /// That retail rule is unverified.
    #[test]
    fn spell_prompt_still_parks_on_the_current_target() {
        let mut scene = battle_scene();
        let mode = open_sub_target(
            SubTargetAction::Spell(1),
            Some(PARTY_ID),
            &mut scene,
            InputMode::World,
        )
        .unwrap();
        let InputMode::SubTarget(st) = &mode else {
            panic!("expected the sub-target picker");
        };
        assert_eq!(st.candidate, Some(PARTY_ID));
    }

    /// The confirmed ability becomes the main target when none was set. An
    /// earlier target stays, and Escape leaves the target alone. A use on the
    /// own character sets nothing here; its start receipt does.
    #[test]
    fn confirmed_ability_sets_the_target_only_when_none_was_set() {
        const PROVOKE: u16 = 35;
        let waltz = ffxi_vocab::ability_names::id_for("Curing Waltz").unwrap();
        let confirm = |ability: u16, picked: u32, prior: Option<u32>, key: Key| {
            let mut scene = battle_scene();
            let mode = open_sub_target(
                SubTargetAction::Ability(ability),
                None,
                &mut scene,
                InputMode::World,
            )
            .unwrap();
            let InputMode::SubTarget(mut st) = mode else {
                panic!("expected the sub-target picker");
            };
            st.candidate = Some(picked);
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let entities = scene.snapshot.entities.clone();
            let mut target = Target { id: prior };
            let mut confirmed = false;
            let next = handle_sub_target_key(
                &key,
                &Bindings::default(),
                &mut st,
                &mut scene,
                &entities,
                &cmd_tx,
                None,
                &mut target,
                &mut confirmed,
            );
            (next, target.id, confirmed)
        };
        let (next, id, confirmed) = confirm(PROVOKE, MOB_ID, None, Key::Enter);
        assert!(confirmed);
        assert!(matches!(next, Some(InputMode::World)), "{next:?}");
        assert_eq!(id, Some(MOB_ID));
        let (next, id, _) = confirm(PROVOKE, MOB_ID, Some(MOB2_ID), Key::Enter);
        assert!(matches!(next, Some(InputMode::World)), "{next:?}");
        assert_eq!(id, Some(MOB2_ID), "an earlier target stays");
        let (_, id, confirmed) = confirm(waltz, SELF_ID, None, Key::Enter);
        assert!(confirmed);
        assert_eq!(id, None, "a send sets no self target");
        let (next, id, confirmed) = confirm(PROVOKE, MOB_ID, None, Key::Escape);
        assert!(!confirmed, "a cancel plays no confirm cue");
        assert!(matches!(next, Some(InputMode::World)), "{next:?}");
        assert_eq!(id, None, "cancel leaves the target unset");
    }

    /// Own-pet marking comes from the pet-sync targid (distinct wire targids
    /// per entity). A PET-flagged ability (Sic, 72) accepts the own pet; the
    /// ENEMY-only Switch Target does not.
    #[test]
    fn own_pet_is_marked_from_the_pet_sync_targid() {
        let mut scene = battle_scene();
        for (i, e) in scene.snapshot.entities.iter_mut().enumerate() {
            e.act_index = i as u16 + 1;
        }
        let owned_idx = scene
            .snapshot
            .entities
            .iter()
            .position(|e| e.id == OWNED_PET_ID)
            .expect("owned pet in scene");
        scene.snapshot.self_pet_targid = Some(scene.snapshot.entities[owned_idx].act_index);
        let ents = gather_sub_target_entities(&scene);
        let by_id = |id: u32| ents.iter().find(|e| e.id == id).expect("scene entity");
        assert!(by_id(OWNED_PET_ID).is_own_pet);
        assert!(!by_id(PARTY_PET_ID).is_own_pet);
        assert!(!by_id(ENEMY_PET_ID).is_own_pet);
        let flags = kuluu_render::sub_target::action_flags(SubTargetAction::Ability(72));
        assert!(kuluu_render::sub_target::entity_valid(
            flags,
            by_id(OWNED_PET_ID)
        ));
        let pick = kuluu_render::sub_target::action_flags(SubTargetAction::PickSub);
        assert!(!kuluu_render::sub_target::entity_valid(
            pick,
            by_id(OWNED_PET_ID)
        ));
    }

    /// The server marks a model-only prop untargetable and gives it no name.
    #[test]
    fn untargetable_entities_are_not_sub_target_candidates() {
        const PROP_ID: u32 = 0x0100_0200;
        let mut scene = party_scene();
        let mut prop = ent(PROP_ID, EntityKind::Npc, 2.0);
        prop.name = None;
        prop.char_flags.untargetable = true;
        scene.snapshot.entities.push(prop);
        let ids: Vec<u32> = gather_sub_target_entities(&scene)
            .iter()
            .map(|e| e.id)
            .collect();
        assert!(ids.contains(&NPC_ID) && ids.contains(&SELF_ID));
        assert!(!ids.contains(&PROP_ID));
    }

    #[test]
    fn pick_sub_cycling_cancels_the_answer_wait() {
        let mut scene = battle_scene();
        let mode = open_sub_target(
            SubTargetAction::PickSub,
            Some(MOB_ID),
            &mut scene,
            InputMode::World,
        )
        .unwrap();
        let InputMode::SubTarget(mut st) = mode else {
            panic!("expected the sub-target picker");
        };
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let entities = scene.snapshot.entities.clone();
        handle_sub_target_key(
            &Key::Enter,
            &Bindings::default(),
            &mut st,
            &mut scene,
            &entities,
            &cmd_tx,
            None,
            &mut Target::default(),
            &mut false,
        );
        assert!(
            st.pending_switch.is_some(),
            "confirm must arm the answer wait"
        );
        handle_sub_target_key(
            &Key::Tab,
            &Bindings::default(),
            &mut st,
            &mut scene,
            &entities,
            &cmd_tx,
            None,
            &mut Target::default(),
            &mut false,
        );
        assert_eq!(
            st.pending_switch, None,
            "cycling to another candidate must cancel the in-flight switch wait"
        );
        assert!(st.pending_since.is_none());
    }

    /// The picker holds while the 0x058
    /// (vendor/server/src/map/packets/s2c/0x058_assist.cpp) is in flight and
    /// closes the moment the main target lands on the sent candidate — the
    /// swap the frame shows is the server's commit, not our send.
    #[test]
    fn map_command_refuses_when_no_map_row_applies() {
        use crate::view_native::command_surface::{CommandFeedback, MessageResource};
        use kuluu_render::minimap::retail::CurrentMapCell;
        let unavailable = CurrentMapCell {
            zone: Some(200),
            ..Default::default()
        };
        let mapped = CurrentMapCell {
            available: true,
            ..unavailable.clone()
        };
        let refused = |cell: Option<&CurrentMapCell>| {
            let mut outcome = SlashOutcome::OpenMap;
            refuse_map_without_area(&mut outcome, cell);
            matches!(
                outcome,
                SlashOutcome::Feedback(CommandFeedback::GameMessage {
                    index: 97,
                    resource: MessageResource::Refusals,
                    ..
                })
            )
        };
        assert!(refused(Some(&unavailable)));
        assert!(!refused(Some(&mapped)));
        assert!(!refused(Some(&CurrentMapCell::default())), "no zone yet");
        assert!(!refused(None), "no map backend");
    }

    #[test]
    fn pick_sub_picker_closes_when_the_server_commits_the_candidate() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        let mut st = kuluu_render::input_mode::SubTargetState::open(
            SubTargetAction::PickSub,
            0,
            InputMode::World,
        );
        st.candidate = Some(MOB2_ID);
        st.pending_switch = Some(MOB2_ID);
        st.pending_since = Some(std::time::Instant::now());
        app.world_mut().insert_resource(InputMode::SubTarget(st));
        app.update();
        assert!(
            matches!(
                *app.world().resource::<InputMode>(),
                InputMode::SubTarget(_)
            ),
            "the picker must hold while the server's 0x058 is in flight"
        );
        app.world_mut().resource_mut::<Target>().id = Some(MOB2_ID);
        app.update();
        assert!(
            matches!(*app.world().resource::<InputMode>(), InputMode::World),
            "the committed 0x058 must close the picker"
        );
    }

    /// No 0x058 (vendor/server/src/map/packets/s2c/0x058_assist.cpp), no
    /// rejection the client can see: the wait lapses and the picker closes on
    /// its own, leaving the main target where it was. The pending window is
    /// armed past the answer timeout: the 0x058 did not come.
    #[test]
    fn pick_sub_picker_lapses_when_no_answer_lands() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        let mut st = kuluu_render::input_mode::SubTargetState::open(
            SubTargetAction::PickSub,
            0,
            InputMode::World,
        );
        st.candidate = Some(MOB2_ID);
        st.pending_switch = Some(MOB2_ID);
        st.pending_since = Some(std::time::Instant::now() - std::time::Duration::from_millis(600));
        app.world_mut().insert_resource(InputMode::SubTarget(st));
        app.update();
        assert!(
            matches!(*app.world().resource::<InputMode>(), InputMode::World),
            "a lapsed answer wait must close the picker on its own"
        );
        assert_eq!(
            app.world().resource::<Target>().id,
            None,
            "the main target must stay where it was"
        );
    }

    /// The main target dying while the switch-target picker is up makes the
    /// switch moot: the picker closes (the weapon sheathes on its own via the
    /// pose pass's active-target gate).
    #[test]
    fn pick_sub_picker_closes_when_the_main_target_dies() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        let st = kuluu_render::input_mode::SubTargetState::open(
            SubTargetAction::PickSub,
            0,
            InputMode::World,
        );
        app.world_mut().resource_mut::<Target>().id = Some(MOB_ID);
        app.world_mut().insert_resource(InputMode::SubTarget(st));
        app.update();
        assert!(
            matches!(
                *app.world().resource::<InputMode>(),
                InputMode::SubTarget(_)
            ),
            "the picker must stay up while the main target is alive"
        );
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert!(
            matches!(*app.world().resource::<InputMode>(), InputMode::World),
            "a dead main target must close the switch-target picker"
        );
    }
}
#[cfg(test)]
mod dialog_boundary_tests {
    use super::*;
    use kuluu_session::state::{AgentEvent, DialogState, SessionState};

    /// An NPC frame open when the player zones or disconnects must release
    /// input: the reducer drops it and mode sync returns to World
    /// (kuluu-next-8ig).
    #[test]
    fn dialog_mode_returns_to_world_after_zone_change_and_disconnect() {
        let boundaries = [
            AgentEvent::ZoneChanged {
                from: Some(230),
                to: 231,
                myroom: None,
                mog_zone_flag: false,
            },
            AgentEvent::Disconnected {
                reason: "test".into(),
            },
        ];
        for boundary in boundaries {
            let mut state = SessionState::default();
            state.apply_event(&AgentEvent::EventDialog {
                dialog: DialogState {
                    event_id: 503,
                    prompt: Some("Choose".into()),
                    ..Default::default()
                },
            });
            let mut app = App::new();
            app.insert_resource(InputMode::World)
                .insert_resource(SceneState {
                    snapshot: kuluu_session::wire_translate::state_to_snapshot(&state),
                    ..Default::default()
                })
                .init_resource::<DialogCursors>()
                .add_systems(Update, dialog_mode_sync_system);
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::Dialog(_)
            ));

            state.apply_event(&boundary);
            app.world_mut().resource_mut::<SceneState>().snapshot =
                kuluu_session::wire_translate::state_to_snapshot(&state);
            for _ in 0..3 {
                app.update();
                assert!(
                    matches!(*app.world().resource::<InputMode>(), InputMode::World),
                    "{boundary:?}: stale NPC frame kept input"
                );
            }
        }
    }
}

#[cfg(test)]
mod fishing_command_target_tests {
    use super::*;
    use bevy::input::keyboard::KeyCode;
    use kuluu_render::fishing_spot::{FishingGate, FishingSpot};

    #[test]
    fn fish_attempt_applies_target_effect_once_without_duplicate_commands() {
        const TARGET: u32 = 17727611;
        const NEXT_TARGET: u32 = 17727612;
        for gate in [
            FishingGate::Ready,
            FishingGate::NoRod,
            FishingGate::NoBait,
            FishingGate::NoWater,
            FishingGate::Busy,
            FishingGate::AlreadyFishing,
        ] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut app = cs_input_lock_tests::gate_app(tx);
            app.add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<crate::view_native::AppPhase>()
                .add_plugins(ChatInputPlugin);
            app.world_mut()
                .resource_mut::<NextState<crate::view_native::AppPhase>>()
                .set(crate::view_native::AppPhase::InGame);
            app.update();
            app.world_mut().resource_mut::<FishingSpot>().0 = gate;
            app.world_mut().resource_mut::<Target>().id = Some(TARGET);
            app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/fish")));
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::Enter,
                    logical_key: Key::Enter,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: Entity::PLACEHOLDER,
                });
            app.update();
            let expected = match gate {
                FishingGate::Ready | FishingGate::NoRod | FishingGate::NoBait => None,
                FishingGate::NoWater | FishingGate::Busy | FishingGate::AlreadyFishing => {
                    Some(TARGET)
                }
            };
            assert_eq!(app.world().resource::<Target>().id, expected, "{gate:?}");
            let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            assert_eq!(
                sent,
                if matches!(
                    gate,
                    FishingGate::Ready | FishingGate::NoRod | FishingGate::NoBait
                ) {
                    vec![AgentCommand::Fish]
                } else {
                    vec![]
                },
                "{gate:?}"
            );
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));

            app.world_mut().resource_mut::<Target>().id = Some(NEXT_TARGET);
            app.update();
            assert_eq!(app.world().resource::<Target>().id, Some(NEXT_TARGET));
            assert!(rx.try_recv().is_err());
        }
    }
}

#[cfg(test)]
mod item_submission_tests;

#[cfg(test)]
mod target_request_tests;

/// The slash facts' fishing state: an open fishing session or a fishing status byte.
pub(crate) fn self_is_fishing(snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
    snapshot.self_fishing.is_some()
        || ffxi_proto::decode::animation::fishing_phase(snapshot.self_server_status).is_some()
}

#[cfg(test)]
mod unconscious_tests {
    use super::*;

    fn defeated() -> SceneState {
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 1,
            act_index: 1,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        scene
    }

    fn refused(word: &str, outcome: SlashOutcome) -> bool {
        let mut outcome = outcome;
        refuse_while_unconscious(&mut outcome, Some(word), &defeated());
        matches!(outcome, SlashOutcome::Feedback(_))
    }

    #[test]
    fn a_defeated_character_is_refused_the_observed_commands() {
        let chat = |kind| {
            SlashOutcome::Command(AgentCommand::Chat {
                kind,
                text: "hi".into(),
            })
        };
        use ffxi_proto::map::chat_kind as k;
        for word in ["echo", "clock", "check", "join", "random", "map", "logout"] {
            assert!(refused(word, SlashOutcome::ClockQuery), "{word}");
        }
        assert!(refused("shout", chat(k::SHOUT)));
        assert!(refused("yell", chat(k::YELL)));
        for (word, kind) in [
            ("party", k::PARTY),
            ("linkshell", k::LINKSHELL),
            ("unity", k::UNITY),
        ] {
            assert!(!refused(word, chat(kind)), "{word}");
        }
    }
}

#[cfg(test)]
mod open_window_class_tests {
    use super::*;
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};

    fn answer(outcome: SlashOutcome, flags: u16, open: bool) -> Option<u16> {
        let mut outcome = outcome;
        refuse_command_over_screen(
            &mut outcome,
            Some("map"),
            ffxi_dat::main_dll::CommandClass::from_flags(flags),
            open.then_some(error_message::CLOSE_OPEN_WINDOW),
        );
        match outcome {
            SlashOutcome::Feedback(CommandFeedback::GameMessage { index, .. }) => Some(index),
            _ => None,
        }
    }

    #[test]
    fn a_command_that_needs_no_window_is_refused_over_one() {
        const MAP: u16 = 0x0051;
        const NAMES: u16 = 0x0061;
        let close = Some(error_message::CLOSE_OPEN_WINDOW);
        assert_eq!(answer(SlashOutcome::OpenMap, MAP, true), close);
        assert_eq!(answer(SlashOutcome::OpenMap, MAP, false), None);
        assert_eq!(answer(SlashOutcome::OpenMap, NAMES, true), None);
        let charmed = SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::WHILE_CHARMED,
        ));
        assert_eq!(
            answer(charmed, MAP, true),
            Some(error_message::WHILE_CHARMED)
        );
    }

    #[test]
    fn the_open_screen_gives_the_line_and_the_command_lists_give_none() {
        use kuluu_render::input_mode::{ChatBuffer, PassiveCursorFocus, PassiveCursorState};
        use kuluu_render::menu_nav::{MenuPageId, MenuRoute};
        let menu = |kind| InputMode::Menu(MenuStack::direct(kind));
        let page = |route| {
            menu(MenuKind::Provided {
                route,
                page: MenuPageId::ROOT,
            })
        };
        let focus = |focus| {
            InputMode::PassiveCursor(PassiveCursorState {
                focus,
                ..Default::default()
            })
        };
        let mut over_party = ChatBuffer::empty();
        over_party.under_menu = Some(Box::new(menu(MenuKind::ConfigCategories)));
        let mut from_log = ChatBuffer::empty();
        from_log.under_link_menu = Some(PassiveCursorState::default());
        let log = Some(error_message::WHILE_VIEWING_CHAT_LOG);
        let window = Some(error_message::CLOSE_OPEN_WINDOW);
        for (mode, line) in [
            (InputMode::World, None),
            (InputMode::Menu(MenuStack::root()), None),
            (menu(MenuKind::EmoteList), None),
            (page(MenuRoute::Magic), None),
            (page(MenuRoute::WorldCommands), None),
            (InputMode::DeliveryBox, None),
            (InputMode::Chat(ChatBuffer::empty()), None),
            (focus(PassiveCursorFocus::StatusIcons), None),
            (focus(PassiveCursorFocus::Chat), log),
            (InputMode::Chat(from_log), log),
            (menu(MenuKind::Items), window),
            (menu(MenuKind::Search), window),
            (page(MenuRoute::Quests), window),
            (InputMode::Chat(over_party), window),
            (InputMode::Trade, window),
            (InputMode::Shop, window),
        ] {
            assert_eq!(refusal_by_screen(&mode), line, "{mode:?}");
        }
    }

    #[test]
    fn the_emote_and_mount_lists_are_known_under_a_macro_line() {
        use kuluu_render::input_mode::ChatBuffer;
        use kuluu_render::menu_nav::{AbilityCategory, MenuRoute};
        let abilities = |category: AbilityCategory| {
            InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page: category.page(),
            }))
        };
        let emotes = InputMode::Menu(MenuStack::direct(MenuKind::EmoteList));
        let mut line = ChatBuffer::with_prefix("/layout");
        line.under_menu = Some(Box::new(emotes.clone()));
        for (mode, open) in [
            (emotes, true),
            (InputMode::Chat(line), true),
            (abilities(AbilityCategory::Mount), true),
            (abilities(AbilityCategory::Job), false),
            (InputMode::Chat(ChatBuffer::empty()), false),
            (InputMode::World, false),
        ] {
            assert_eq!(emote_or_mount_list_open(&mode), open, "{mode:?}");
        }
    }
}

#[cfg(test)]
mod blacklist_refusal_tests {
    use super::*;
    use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};

    #[test]
    fn a_second_blacklist_line_with_the_window_open_is_refused() {
        let refusal = CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CLOSE_OPEN_WINDOW,
        );
        for kind in [MenuKind::Blacklist, MenuKind::BlacklistOptions] {
            let mut outcome = SlashOutcome::OpenBlacklist;
            refuse_blacklist_with_window_open(
                &mut outcome,
                &InputMode::Menu(MenuStack::direct(kind)),
            );
            assert!(
                matches!(&outcome, SlashOutcome::Feedback(line) if *line == refusal),
                "{kind:?}"
            );
        }
        let mut outcome = SlashOutcome::OpenBlacklist;
        refuse_blacklist_with_window_open(&mut outcome, &InputMode::default());
        assert!(matches!(outcome, SlashOutcome::OpenBlacklist));
    }
}

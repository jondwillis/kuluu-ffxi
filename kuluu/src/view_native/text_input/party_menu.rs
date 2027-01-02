//! Acts on the Party row the player chose.
//!
//! The menu input records the row's intent on the menu stack. This owner
//! sends the party command, prints the setting line and moves the menu. It
//! also opens the party-list member picker of Chg. Leader, Rmv. Member,
//! Rearrange and Focus, acts on the picked member and closes the picker when
//! the party or the zone changes. Rearrange and Focus change client state and
//! send nothing.

use bevy::prelude::*;
use kuluu_render::audio::SfxEvent;
use kuluu_render::hud::config_page::{ConfigFieldEdited, ConfigKey};
use kuluu_render::hud::party_menu::{
    level_sync_designee, AutoGroupQuestion, LevelSyncQuestion, LevelSyncState, PartyIntent,
    PartyLanguagesEdit, PartyMemberPick, PartyMemberPickRows, PartyMenuMemory, PartyPickAction,
    PartyRole, PartyRowOrder, AUTO_PARTY_FLAG,
};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::input_mode::{InputMode, MenuKind, MenuStack};
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange};

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::focus_target::{self, FocusChange, FocusTarget};
use crate::view_native::input::CommandTx;
use crate::view_native::text_input::{PlayerSearchSubmit, SearchList, SearchOrigin};
use crate::view_native::AppPhase;

/// The notice "Current setting: Your treasure is being pooled.".
const NOTICE_TREASURE_POOLED: u16 = 0;
/// The notice "All treasure obtained will be automatically pooled.".
const NOTICE_TREASURE_ALWAYS_POOLED: u16 = 194;

/// The lines Party > Distribution prints
/// (docs/charts/chat-client-side-lines.md#party-treasure-setting).
fn treasure_setting_lines(snapshot: &kuluu_snapshot::SceneSnapshot) -> Vec<CommandFeedback> {
    let on_a_team = snapshot
        .entities
        .iter()
        .find(|entity| Some(entity.id) == snapshot.self_char_id)
        .is_some_and(|own| own.char_flags.team_word != 0);
    let setting = match &snapshot.party_quartermaster {
        Some(name) => CommandFeedback::GameMessage {
            resource: MessageResource::Formats,
            index: ffxi_dat::xistring::format_text::TREASURE_QUARTERMASTER as u16,
            target_name: Some(name.clone()),
            number: None,
        },
        None => CommandFeedback::game_message(MessageResource::Notices, NOTICE_TREASURE_POOLED),
    };
    on_a_team
        .then(|| {
            CommandFeedback::game_message(MessageResource::Notices, NOTICE_TREASURE_ALWAYS_POOLED)
        })
        .into_iter()
        .chain([setting])
        .collect()
}

/// Sends party commands for the Party submenu rows.
pub struct PartyMenuActionsPlugin;

impl Plugin for PartyMenuActionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .init_resource::<YesNoPrompt>()
            .add_systems(
                OnExit(AppPhase::InGame),
                |order: Option<ResMut<PartyRowOrder>>| {
                    if let Some(mut order) = order {
                        order.0.clear();
                    }
                },
            )
            .add_systems(
                Update,
                (
                    apply_party_request,
                    send_party_languages,
                    apply_party_pick,
                    apply_level_sync,
                    apply_autogroup_question,
                    publish_level_sync_question,
                )
                    .chain()
                    .after(super::text_input_system)
                    .after(super::mouse_nav_dispatch_system)
                    .before(CommandFeedbackSet),
            );
    }
}

/// The resources are optional so a composition without the menu or the
/// session keeps running; the request then waits on the stack.
fn apply_party_request(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
    target: Option<Res<kuluu_render::Target>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut config_edits: MessageWriter<ConfigFieldEdited>,
    mut sfx: MessageWriter<SfxEvent>,
    mut searches: MessageWriter<PlayerSearchSubmit>,
    memory: Option<Res<PartyMenuMemory>>,
    order: Option<Res<PartyRowOrder>>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if stack.party_request.is_none() {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some(intent) = stack.party_request.take() else {
        return;
    };
    let send = |command: AgentCommand| {
        cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
    };
    match intent {
        PartyIntent::Unobserved => {}
        PartyIntent::ViewRequest => {
            searches.write(PlayerSearchSubmit {
                scope: kuluu_snapshot::PlayerSearchScope::World,
                origin: SearchOrigin::PartyMenu,
                filter: Default::default(),
                zone: None,
                name: None,
                list: SearchList::Requests(Default::default()),
            });
        }
        PartyIntent::AlarmType => {
            stack.push(MenuKind::PartyAlarmType);
            reopen_list(stack, memory.as_deref());
        }
        // The list opens on the mask the server holds; without one there is
        // nothing to edit.
        PartyIntent::Languages => {
            if let Some(mask) = scene.snapshot.party_languages {
                stack.party_languages = Some(PartyLanguagesEdit { entry: mask, mask });
                stack.push(MenuKind::PartyLanguages);
                reopen_list(stack, memory.as_deref());
            }
        }
        // Enter toggles the row. The only enabled language stays on
        // (docs/party-submenu-observations-implement-084c-w13-20261223.json `languages.behaviour`).
        PartyIntent::LanguageSelect(bit) => {
            if let Some(edit) = stack.party_languages.as_mut() {
                if edit.mask != bit {
                    edit.mask ^= bit;
                }
            }
        }
        // The reference searched the player's region at once, with no
        // condition window (docs/party-submenu-observations-implement-084c-w13-20261223.json
        // `find_member`).
        PartyIntent::FindMember => {
            searches.write(PlayerSearchSubmit {
                scope: kuluu_snapshot::PlayerSearchScope::Region,
                origin: SearchOrigin::PartyMenu,
                filter: Default::default(),
                zone: None,
                name: None,
                list: SearchList::Seekers,
            });
        }
        // The reference played the chosen sound on selection
        // (docs/social-sounds-paired-observations-20261201.json).
        PartyIntent::AlarmTypeSelect(choice) => {
            config_edits.write(ConfigFieldEdited {
                key: ConfigKey::PARTY_INVITATION_SOUND,
                value: u16::from(choice),
            });
            if let Some(se_id) =
                kuluu_render::audio_state::party_invitation_sound(u16::from(choice))
            {
                sfx.write(SfxEvent::new(se_id));
            }
        }
        // The menu returns to Commands only when the command left the client.
        PartyIntent::Leave => {
            if send(AgentCommand::PartyLeave) {
                stack.pop();
            }
        }
        PartyIntent::Disband => {
            if send(AgentCommand::PartyBreakup) {
                stack.pop();
            }
        }
        PartyIntent::Distribution => {
            for line in treasure_setting_lines(&scene.snapshot) {
                feedback.write(CommandFeedbackEmitted(line));
            }
            if PartyRole::of(&scene.snapshot).is_leader() {
                stack.push(MenuKind::PartyDistribution);
            }
        }
        // The rows and what each sends:
        // docs/charts/packet-requests-not-sent.md#treasure-distribution.
        PartyIntent::DistributionLottery => {
            if send(AgentCommand::PartyLottery) {
                stack.pop();
            }
        }
        PartyIntent::DistributionQuartermaster => {
            stack.pop();
            open_pick(
                stack,
                PartyPickAction::Quartermaster,
                &scene,
                order.as_deref(),
                target.as_ref().and_then(|target| target.id),
            );
        }
        // The reference answered a target already in the party with 'You
        // cannot invite that person at this time.'; the server decides, so
        // the request is sent for any named target (kuluu-next-f6s0.26.3).
        PartyIntent::Alliance => {
            if target.as_ref().is_some_and(|t| t.id.is_some()) {
                stack.push(MenuKind::PartyAlliance);
            }
        }
        // Only the alliance leader sends the breakup; anyone else sends nothing
        // and prints nothing. Both return to the Party rows
        // (docs/charts/party-menu-actions.md#alliance-dissolve).
        PartyIntent::AllianceDissolve => {
            if !own_alliance_leader(&scene.snapshot) || send(AgentCommand::AllianceBreakup) {
                stack.pop();
            }
        }
        PartyIntent::AnswerInvitation { accept } => {
            if send(AgentCommand::PartyRespond { accept }) {
                stack.pop();
            }
        }
        PartyIntent::AllianceLeave => {
            send(AgentCommand::AllianceLeave);
        }
        PartyIntent::AllianceForm => {
            let name = target
                .as_ref()
                .and_then(|target| target.id)
                .and_then(|id| scene.snapshot.entities.iter().find(|e| e.id == id))
                .and_then(|e| e.name.clone())
                .filter(|name| !name.is_empty());
            if let Some(name) = name {
                if send(AgentCommand::AllianceInvite { name }) {
                    stack.pop();
                }
            }
        }
        // The window opens once the request left the client, and before the
        // search answer arrives (docs/party-member-list-wire.json `map.order`).
        PartyIntent::MemberList => {
            if send(AgentCommand::PartyMemberList) {
                stack.party_member_list = Some(0);
            }
        }
        // While a member is the designee the row removes the sync: the
        // question opens with no window. Otherwise the member window lists the
        // party from the same request as Member List.
        PartyIntent::LevelSync => {
            let zone_generation = scene.snapshot.zone_generation;
            let question = match level_sync_designee(&scene.snapshot) {
                Some(designee) => {
                    // The request names the designee, so the row waits for the name.
                    let name = member_name(&scene.snapshot, designee.id);
                    let Some(name) = name.filter(|name| !name.is_empty()) else {
                        return;
                    };
                    Some(LevelSyncQuestion::new(name, true))
                }
                None => None,
            };
            if question.is_some() || send(AgentCommand::PartyMemberList) {
                stack.level_sync = Some(Box::new(LevelSyncState {
                    cursor: 0,
                    question,
                    submit: false,
                    zone_generation,
                }));
            }
        }
        PartyIntent::ChangeLeader => {
            open_pick(
                stack,
                PartyPickAction::ChangeLeader,
                &scene,
                order.as_deref(),
                target.as_ref().and_then(|target| target.id),
            );
        }
        PartyIntent::RemoveMember => {
            open_pick(
                stack,
                PartyPickAction::RemoveMember,
                &scene,
                order.as_deref(),
                target.as_ref().and_then(|target| target.id),
            );
        }
        PartyIntent::Rearrange => {
            open_pick(
                stack,
                PartyPickAction::Rearrange,
                &scene,
                order.as_deref(),
                None,
            );
        }
        PartyIntent::Focus => {
            open_pick(
                stack,
                PartyPickAction::Focus,
                &scene,
                order.as_deref(),
                None,
            );
        }
        // The reference sent one config-flag packet for the raised or lowered
        // bit and kept the Party rows open; the server's 0x0B4 reply sets the
        // row label and the own nameplate marker.
        PartyIntent::SeekParty => {
            let _ = send(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::Seek,
                change: FlagChange::Toggle,
            });
        }
        // Turning it on over stored join requests asks first
        // (docs/charts/party-menu-actions.md#autogroup-when-solo).
        PartyIntent::AutoGroup => {
            let turning_on = scene.snapshot.config_word.unwrap_or(0) & AUTO_PARTY_FLAG == 0;
            if turning_on && !scene.snapshot.party_requests.is_empty() {
                stack.autogroup_question =
                    Some(AutoGroupQuestion::new(scene.snapshot.zone_generation));
            } else {
                let _ = send(autogroup_toggle());
            }
        }
        // The reference sent the same config-flag packet with bit 0x20000000
        // (docs/party-request-packets-20261220.json).
        PartyIntent::Request => {
            let _ = send(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::Request,
                change: FlagChange::Toggle,
            });
        }
    }
}

fn own_alliance_leader(snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
    snapshot
        .party
        .iter()
        .any(|member| Some(member.id) == snapshot.self_char_id && member.is_alliance_leader)
}

fn open_pick(
    stack: &mut MenuStack,
    action: PartyPickAction,
    scene: &kuluu_render::SceneState,
    order: Option<&PartyRowOrder>,
    target: Option<u32>,
) {
    let fallback = PartyRowOrder::default();
    let mut pick = PartyMemberPick::open(action, &scene.snapshot, order.unwrap_or(&fallback));
    pick.start_on(target);
    stack.party_pick = Some(pick);
}

/// Puts a freshly pushed list on the row it was left on.
fn reopen_list(stack: &mut MenuStack, memory: Option<&PartyMenuMemory>) {
    if let (Some(level), Some(memory)) = (stack.current_mut(), memory) {
        level.cursor = memory.list_row(level.kind);
    }
}

/// Sends the party language mask once the list is left with a changed mask.
/// The reference sent nothing on Enter, and nothing for an unchanged mask
/// (docs/party-submenu-observations-implement-084c-w13-20261223.json `languages.behaviour`).
/// Closing every menu at once leaves the list too.
fn send_party_languages(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut held: Local<Option<PartyLanguagesEdit>>,
) {
    let Some(mut mode) = mode else {
        return;
    };
    let open = match &*mode {
        InputMode::Menu(stack) => stack
            .levels
            .iter()
            .any(|level| level.kind == MenuKind::PartyLanguages)
            .then_some(stack.party_languages)
            .flatten(),
        _ => None,
    };
    if let Some(edit) = open {
        *held = Some(edit);
        return;
    }
    let Some(edit) = held.take() else {
        return;
    };
    if let InputMode::Menu(stack) = &mut *mode {
        stack.party_languages = None;
    }
    if edit.mask == edit.entry {
        return;
    }
    let words = scene
        .and_then(|scene| scene.snapshot.chat_filter_words)
        .unwrap_or_default();
    let command = AgentCommand::SetPartyLanguages {
        mask: edit.mask,
        words,
    };
    if !cmd_tx
        .as_ref()
        .is_some_and(|tx| tx.0.try_send(command).is_ok())
    {
        tracing::warn!(
            mask = edit.mask,
            "party languages: the session took no command"
        );
    }
}

/// Sends the confirmed Level Sync command and closes the window; the reference
/// kept the Party rows open. A zone change closes it too.
fn apply_level_sync(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let Some(state) = stack.level_sync.as_ref() else {
        return;
    };
    let stale = state.zone_generation != scene.snapshot.zone_generation;
    if !stale && !state.submit {
        return;
    }
    let command = (!stale)
        .then_some(state.question.as_ref())
        .flatten()
        .map(|question| AgentCommand::PartyLevelSync {
            name: question.name.clone(),
            on: !question.remove,
        });
    let sent = command.is_some_and(|command| {
        cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
    });
    if let InputMode::Menu(stack) = &mut *mode {
        if stale || sent {
            stack.level_sync = None;
        } else if let Some(state) = stack.level_sync.as_mut() {
            state.submit = false;
        }
    }
}

fn autogroup_toggle() -> AgentCommand {
    AgentCommand::SetConfigFlag {
        flag: ConfigFlag::AutoParty,
        change: FlagChange::Toggle,
    }
}

/// Acts on the answered request-history question: Yes clears the history, and
/// either answer then sends the toggle. A zone change or a disconnect drops it.
fn apply_autogroup_question(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let Some(question) = stack.autogroup_question else {
        return;
    };
    let stale = question.zone_generation != scene.snapshot.zone_generation
        || scene.snapshot.self_char_id.is_none();
    if !stale && !question.answered {
        return;
    }
    let send = |command: AgentCommand| {
        cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
    };
    let done = stale
        || ((question.choice != AutoGroupQuestion::YES
            || send(AgentCommand::PartyRequestDelete { id: None }))
            && send(autogroup_toggle()));
    if let InputMode::Menu(stack) = &mut *mode {
        stack.autogroup_question = (!done).then_some(AutoGroupQuestion {
            answered: false,
            ..question
        });
    }
}

/// Shows the Level Sync question in the shared Yes/No window and takes back
/// only its own question.
fn publish_level_sync_question(
    mode: Option<Res<InputMode>>,
    mut prompt: ResMut<YesNoPrompt>,
    mut published: Local<bool>,
) {
    let question = mode.as_deref().and_then(|mode| match mode {
        InputMode::Menu(stack) => stack.level_sync.as_ref()?.question.as_ref(),
        _ => None,
    });
    match question {
        Some(question) => {
            let want = Some((question.text(), question.choice));
            if prompt.0 != want {
                prompt.0 = want;
            }
            *published = true;
        }
        None if *published => {
            prompt.0 = None;
            *published = false;
        }
        None => {}
    }
}

/// Acts on a confirmed pick and closes a picker whose party or zone changed.
/// The leader and kick commands are those '/pcmd leader <name>' and
/// '/pcmd kick <name>' send (docs/party-menu-observations.json
/// `member_picker`).
fn apply_party_pick(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut order: Option<ResMut<PartyRowOrder>>,
    mut focus: Option<ResMut<FocusTarget>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let Some(pick) = stack.party_pick.as_ref() else {
        return;
    };
    let snapshot = &scene.snapshot;
    let applies = match order.as_deref() {
        Some(order) => pick.still_applies(snapshot, order),
        None => pick.still_applies(snapshot, &PartyRowOrder::default()),
    };
    if applies && !pick.confirmed {
        return;
    }
    if applies && pick.action.closes_menus() {
        let InputMode::Menu(stack) = &mut *mode else {
            return;
        };
        let Some(pick) = stack.party_pick.as_mut() else {
            return;
        };
        if pick.action == PartyPickAction::Rearrange {
            if pick.pick_swap(snapshot.self_char_id) {
                if let Some(order) = order.as_mut() {
                    order.0 = pick.rows.clone();
                }
            }
            return;
        }
        // Enter on the own row does nothing.
        let Some(id) = pick
            .member()
            .filter(|&id| Some(id) != snapshot.self_char_id)
        else {
            pick.confirmed = false;
            return;
        };
        if let (Some(focus), Some(name)) = (focus.as_mut(), member_name(snapshot, id)) {
            let (change, line) = if focus.id() == Some(id) {
                (FocusChange::Clear, focus_target::disabled_feedback())
            } else {
                let line = focus_target::enabled_feedback(&name);
                (FocusChange::Set { id, name }, line)
            };
            focus.apply(change);
            feedback.write(CommandFeedbackEmitted(line));
        }
        stack.party_pick = None;
        return;
    }
    let own_row = pick.member() == snapshot.self_char_id;
    let command = applies
        .then(|| pick.member())
        .flatten()
        .and_then(|id| member_name(snapshot, id))
        .and_then(|name| match pick.action {
            // The reference sent the leader command with the own name too.
            PartyPickAction::ChangeLeader => Some(AgentCommand::PartyLeader { name }),
            // On the own row it sent nothing and closed the picker.
            PartyPickAction::RemoveMember if own_row => None,
            PartyPickAction::RemoveMember => Some(AgentCommand::PartyKick { name }),
            PartyPickAction::Quartermaster => Some(AgentCommand::PartyQuartermaster { name }),
            PartyPickAction::Rearrange | PartyPickAction::Focus => None,
        });
    let action = pick.action;
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some(command) = command else {
        stack.party_pick = None;
        return;
    };
    let sent = cmd_tx
        .as_ref()
        .is_some_and(|tx| tx.0.try_send(command).is_ok());
    if !sent {
        // The pick waits for Enter again.
        if let Some(pick) = stack.party_pick.as_mut() {
            pick.confirmed = false;
        }
        return;
    }
    stack.party_pick = None;
    // Chg. Leader returns to Commands with Party selected. Rmv. Member keeps
    // the Party rows with its row lit.
    if action == PartyPickAction::ChangeLeader {
        stack.pop();
    }
}

/// The name the party table gives a member. The own row falls back to the
/// own character's name.
fn member_name(snapshot: &kuluu_snapshot::SceneSnapshot, id: u32) -> Option<String> {
    snapshot
        .party
        .iter()
        .find(|member| member.id == id)
        .and_then(|member| member.name.clone())
        .or_else(|| {
            (snapshot.self_char_id == Some(id))
                .then(|| snapshot.char_name.clone())
                .flatten()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::command_feedback::CommandFeedbackPlugin;
    use bevy::picking::events::PointerPress;
    use kuluu_render::hud::party_frame::{PartyFramePlugin, PartyRowTarget};
    use kuluu_render::hud::party_menu::PartyMenuPlugin;
    use kuluu_render::input_mode::MenuStack;
    use kuluu_render::nameplate_color::NameColorTable;
    use kuluu_snapshot::PartyMember;

    fn member(id: u32, leader: bool) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    struct Trial {
        app: App,
        rx: tokio::sync::mpsc::Receiver<AgentCommand>,
    }

    /// A party of two with the own character as leader or member, the Party
    /// rows open and `intent` chosen.
    fn trial(leader: bool, intent: PartyIntent) -> Trial {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .insert_resource(CommandTx(tx))
            .add_systems(
                Update,
                (apply_party_request, apply_party_pick, apply_level_sync).chain(),
            );
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, leader), member(2, !leader)];
        scene.snapshot.party[0].name = Some("One".into());
        scene.snapshot.party[1].name = Some("Two".into());
        let role = PartyRole::of(&scene.snapshot);
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(role));
        stack.party_request = Some(intent);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        Trial { app, rx }
    }

    fn top(app: &App) -> MenuKind {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().kind,
            other => panic!("menu closed: {other:?}"),
        }
    }

    fn notices(app: &mut App) -> Vec<CommandFeedback> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|CommandFeedbackEmitted(feedback)| feedback)
            .collect()
    }

    /// The roster windows, their Party menu upkeep and the chat presenter run
    /// on their own resources, with no [`PartyMenuActionsPlugin`] to supply
    /// any. A chosen Party row then stays on the stack and sends nothing.
    #[test]
    fn without_the_actions_owner_the_roster_and_chat_run_and_party_rows_are_inert() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_plugins((
            PartyFramePlugin::new(Startup),
            PartyMenuPlugin,
            CommandFeedbackPlugin,
        ))
        .add_message::<PointerPress>()
        .init_resource::<NameColorTable>()
        .init_resource::<Time>()
        .insert_resource(CommandTx(tx));
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, true), member(2, false)];
        let role = PartyRole::of(&scene.snapshot);
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(role));
        stack.party_request = Some(PartyIntent::Leave);
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut()
            .write_message(CommandFeedbackEmitted(CommandFeedback::Echo(
                "roster check".into(),
            )));
        app.update();

        let mut rows = app.world_mut().query::<&PartyRowTarget>();
        let mut drawn: Vec<u32> = rows.iter(app.world()).map(|row| row.0).collect();
        drawn.sort_unstable();
        assert_eq!(drawn, [1, 2]);
        let chat = &app
            .world()
            .resource::<kuluu_render::SceneState>()
            .local_toasts;
        assert!(chat.iter().any(|line| line.text == "roster check"));
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(stack) if stack.party_request == Some(PartyIntent::Leave)
        ));
        assert_eq!(top(&app), MenuKind::Party(role));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_second_alliance_leader_leaves_from_the_dissolve_row() {
        let mut trial = trial(true, PartyIntent::AllianceLeave);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::AllianceLeave)
        ));
        assert!(matches!(top(&trial.app), MenuKind::Party(role) if role.is_leader()));
    }

    #[test]
    fn a_member_leaves_and_a_leader_disbands_at_once() {
        let mut member = trial(false, PartyIntent::Leave);
        assert!(matches!(member.rx.try_recv(), Ok(AgentCommand::PartyLeave)));
        assert_eq!(top(&member.app), MenuKind::Root);

        let mut leader = trial(true, PartyIntent::Disband);
        assert!(matches!(
            leader.rx.try_recv(),
            Ok(AgentCommand::PartyBreakup)
        ));
        assert_eq!(top(&leader.app), MenuKind::Root);
    }

    #[test]
    fn each_invitation_row_answers_once_and_closes_the_question() {
        for accept in [true, false] {
            let mut trial = trial(false, PartyIntent::Unobserved);
            let world = trial.app.world_mut();
            let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() else {
                panic!("menu closed");
            };
            stack.pop();
            stack.push(MenuKind::PartyInvitation);
            stack.party_request = Some(PartyIntent::AnswerInvitation { accept });
            trial.app.update();
            assert!(matches!(
                trial.rx.try_recv(),
                Ok(AgentCommand::PartyRespond { accept: sent }) if sent == accept
            ));
            assert!(trial.rx.try_recv().is_err());
            assert_eq!(top(&trial.app), MenuKind::Root);
        }
    }

    fn set_target_and_request(trial: &mut Trial, intent: PartyIntent, submenu: bool) {
        let world = trial.app.world_mut();
        world
            .resource_mut::<kuluu_render::SceneState>()
            .snapshot
            .entities
            .push(crate::view_native::text_input::text_tokens::tests::named_entity(9, "Other"));
        world.insert_resource(kuluu_render::Target { id: Some(9) });
        let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() else {
            panic!("menu closed");
        };
        if submenu {
            stack.push(MenuKind::PartyAlliance);
        }
        stack.party_request = Some(intent);
    }

    #[test]
    fn the_alliance_row_opens_the_alliance_rows_with_a_target() {
        let mut trial = trial(true, PartyIntent::Unobserved);
        set_target_and_request(&mut trial, PartyIntent::Alliance, false);
        trial.app.update();
        assert_eq!(top(&trial.app), MenuKind::PartyAlliance);
        assert!(trial.rx.try_recv().is_err());
    }

    #[test]
    fn form_invites_the_targeted_character_and_returns_to_the_party_rows() {
        let mut trial = trial(true, PartyIntent::Unobserved);
        set_target_and_request(&mut trial, PartyIntent::AllianceForm, true);
        trial.app.update();
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::AllianceInvite { name }) if name == "Other"
        ));
        assert_ne!(top(&trial.app), MenuKind::PartyAlliance);
    }

    #[test]
    fn dissolve_sends_the_alliance_breakup_and_returns_to_the_party_rows() {
        let mut trial = trial(true, PartyIntent::Unobserved);
        trial
            .app
            .world_mut()
            .resource_mut::<kuluu_render::SceneState>()
            .snapshot
            .party[0]
            .is_alliance_leader = true;
        set_target_and_request(&mut trial, PartyIntent::AllianceDissolve, true);
        trial.app.update();
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::AllianceBreakup)
        ));
        assert_ne!(top(&trial.app), MenuKind::PartyAlliance);
    }

    #[test]
    fn a_party_leader_outside_an_alliance_dissolves_nothing_and_leaves_the_rows() {
        let mut trial = trial(true, PartyIntent::Unobserved);
        set_target_and_request(&mut trial, PartyIntent::AllianceDissolve, true);
        trial.app.update();
        assert!(trial.rx.try_recv().is_err());
        assert_ne!(top(&trial.app), MenuKind::PartyAlliance);
    }

    /// Autogroup chosen solo with the config word `word` and `requests` stored
    /// join requests.
    fn autogroup(word: u32, requests: usize) -> Trial {
        let mut trial = trial(false, PartyIntent::Unobserved);
        let world = trial.app.world_mut();
        {
            let mut scene = world.resource_mut::<kuluu_render::SceneState>();
            scene.snapshot.config_word = Some(word);
            scene.snapshot.party_requests = (0..requests)
                .map(|i| kuluu_snapshot::PartyRequestRow {
                    id: i as u32 + 7,
                    index: 0x401,
                    name: "Shadecheck".into(),
                })
                .collect();
        }
        let InputMode::Menu(menu) = &mut *world.resource_mut::<InputMode>() else {
            panic!("menu closed");
        };
        menu.party_request = Some(PartyIntent::AutoGroup);
        trial.app.add_systems(PostUpdate, apply_autogroup_question);
        trial.app.update();
        trial
    }

    fn answer(trial: &mut Trial, choice: usize) {
        {
            let mut menu = stack(&mut trial.app);
            let question = menu.autogroup_question.as_mut().expect("question up");
            assert_eq!(question.choice, AutoGroupQuestion::NO);
            question.choice = choice;
            question.answered = true;
        }
        trial.app.update();
    }

    fn is_toggle(command: &AgentCommand) -> bool {
        matches!(
            command,
            AgentCommand::SetConfigFlag {
                flag: ConfigFlag::AutoParty,
                change: FlagChange::Toggle,
            }
        )
    }

    #[test]
    fn autogroup_with_stored_requests_asks_and_yes_clears_then_sends() {
        let mut trial = autogroup(0, 1);
        assert!(trial.rx.try_recv().is_err(), "the question sends nothing");
        answer(&mut trial, AutoGroupQuestion::YES);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyRequestDelete { id: None })
        ));
        assert!(is_toggle(&trial.rx.try_recv().expect("toggle")));
        assert!(stack(&mut trial.app).autogroup_question.is_none());
    }

    #[test]
    fn autogroup_no_sends_the_toggle_only() {
        let mut trial = autogroup(0, 1);
        answer(&mut trial, AutoGroupQuestion::NO);
        assert!(is_toggle(&trial.rx.try_recv().expect("toggle")));
        assert!(trial.rx.try_recv().is_err());
    }

    #[test]
    fn autogroup_asks_nothing_without_requests_or_when_turning_off() {
        for mut trial in [autogroup(0, 0), autogroup(AUTO_PARTY_FLAG, 1)] {
            assert!(is_toggle(&trial.rx.try_recv().expect("toggle")));
            assert!(stack(&mut trial.app).autogroup_question.is_none());
        }
    }

    #[test]
    fn a_zone_change_drops_the_autogroup_question() {
        let mut trial = autogroup(0, 1);
        trial
            .app
            .world_mut()
            .resource_mut::<kuluu_render::SceneState>()
            .snapshot
            .zone_generation += 1;
        trial.app.update();
        assert!(stack(&mut trial.app).autogroup_question.is_none());
        assert!(trial.rx.try_recv().is_err());
    }

    #[test]
    fn the_alliance_row_without_a_target_opens_nothing() {
        let mut trial = trial(true, PartyIntent::Alliance);
        assert!(trial.rx.try_recv().is_err());
        assert_ne!(top(&trial.app), MenuKind::PartyAlliance);
    }

    #[test]
    fn level_sync_opens_the_window_and_yes_sends_the_named_member() {
        let mut trial = trial(true, PartyIntent::LevelSync);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyMemberList)
        ));
        {
            let mut stack = stack(&mut trial.app);
            let state = stack.level_sync.as_mut().expect("window open");
            state.question = Some(LevelSyncQuestion::new("Two".into(), false));
        }
        trial.app.init_resource::<YesNoPrompt>();
        stack(&mut trial.app).level_sync.as_mut().unwrap().submit = true;
        trial.app.update();
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyLevelSync { name, on: true }) if name == "Two"
        ));
        assert!(stack(&mut trial.app).level_sync.is_none());
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
    }

    #[test]
    fn a_synced_party_asks_nothing_until_the_designee_has_a_name() {
        let mut trial = trial(true, PartyIntent::Leave);
        while trial.rx.try_recv().is_ok() {}
        let choose = |app: &mut App, name: Option<&str>| {
            let mut scene = app.world_mut().resource_mut::<kuluu_render::SceneState>();
            scene.snapshot.party[1].is_level_sync = true;
            scene.snapshot.party[1].name = name.map(str::to_owned);
            let mut menu = MenuStack::root();
            menu.push(MenuKind::Party(PartyRole::Leader));
            menu.party_request = Some(PartyIntent::LevelSync);
            app.insert_resource(InputMode::Menu(menu));
            app.update();
            stack(app).level_sync.as_ref().map(|state| {
                let question = state.question.as_ref().expect("a removal asks at once");
                question.name.clone()
            })
        };
        assert_eq!(choose(&mut trial.app, None), None);
        assert_eq!(choose(&mut trial.app, Some("")), None);
        assert_eq!(choose(&mut trial.app, Some("Two")), Some("Two".into()));
        assert!(trial.rx.try_recv().is_err(), "nothing is sent before Yes");
    }

    #[test]
    fn a_synced_party_asks_to_remove_the_sync_with_the_designee() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .init_resource::<YesNoPrompt>()
            .insert_resource(CommandTx(tx))
            .add_systems(
                Update,
                (apply_party_request, publish_level_sync_question).chain(),
            );
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, true), member(2, false)];
        scene.snapshot.party[1].name = Some("Two".into());
        scene.snapshot.party[1].is_level_sync = true;
        app.insert_resource(scene);
        let mut menu = MenuStack::root();
        menu.push(MenuKind::Party(PartyRole::Leader));
        menu.party_request = Some(PartyIntent::LevelSync);
        app.insert_resource(InputMode::Menu(menu));
        app.update();
        assert!(rx.try_recv().is_err(), "a removal lists nobody");
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some(("Remove your level synchronization with Two?".into(), 1))
        );
    }

    #[test]
    fn member_list_sends_the_command_and_opens_the_window() {
        let mut member = trial(false, PartyIntent::MemberList);
        assert!(matches!(
            member.rx.try_recv(),
            Ok(AgentCommand::PartyMemberList)
        ));
        let InputMode::Menu(stack) = member.app.world().resource::<InputMode>() else {
            panic!("menu closed");
        };
        assert!(stack.party_member_list.is_some());
        assert_eq!(top(&member.app), MenuKind::Party(PartyRole::Member));
    }

    #[test]
    fn member_list_stays_closed_when_the_command_cannot_leave() {
        let mut member = trial(false, PartyIntent::Leave);
        // The channel holds 4; fill it so the next send fails.
        let tx = member.app.world().resource::<CommandTx>().0.clone();
        while tx.try_send(AgentCommand::PartyBreakup).is_ok() {}
        if let InputMode::Menu(stack) = &mut *member.app.world_mut().resource_mut::<InputMode>() {
            stack.party_request = Some(PartyIntent::MemberList);
        }
        member.app.update();
        let InputMode::Menu(stack) = member.app.world().resource::<InputMode>() else {
            panic!("menu closed");
        };
        assert!(stack.party_member_list.is_none());
    }

    #[test]
    fn the_treasure_setting_names_the_quartermaster() {
        let mut snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(1),
            party_quartermaster: Some("Two".into()),
            ..Default::default()
        };
        let named = CommandFeedback::GameMessage {
            resource: MessageResource::Formats,
            index: 2,
            target_name: Some("Two".into()),
            number: None,
        };
        assert_eq!(
            treasure_setting_lines(&snapshot),
            std::slice::from_ref(&named)
        );
        let mut own: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
            "id": 1, "act_index": 0, "kind": "pc", "name": "One",
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0,
            "speed": 0, "speed_base": 0, "hp_pct": 100, "bt_target_id": 0,
        }))
        .unwrap();
        own.char_flags.team_word = 1;
        snapshot.entities.push(own);
        assert_eq!(
            treasure_setting_lines(&snapshot),
            [
                CommandFeedback::game_message(MessageResource::Notices, 194),
                named
            ]
        );
    }

    #[test]
    fn distribution_prints_the_setting_and_only_the_leader_gets_the_method_list() {
        let pooled =
            CommandFeedback::game_message(MessageResource::Notices, NOTICE_TREASURE_POOLED);

        let mut member = trial(false, PartyIntent::Distribution);
        assert_eq!(notices(&mut member.app), std::slice::from_ref(&pooled));
        assert_eq!(top(&member.app), MenuKind::Party(PartyRole::Member));
        assert!(member.rx.try_recv().is_err());

        let mut leader = trial(true, PartyIntent::Distribution);
        assert_eq!(notices(&mut leader.app), [pooled]);
        assert_eq!(top(&leader.app), MenuKind::PartyDistribution);

        if let InputMode::Menu(stack) = &mut *leader.app.world_mut().resource_mut::<InputMode>() {
            stack.party_request = Some(PartyIntent::DistributionLottery);
        }
        leader.app.update();
        assert_eq!(top(&leader.app), MenuKind::Party(PartyRole::Leader));
        assert!(notices(&mut leader.app).is_empty());
        assert!(matches!(
            leader.rx.try_recv(),
            Ok(AgentCommand::PartyLottery)
        ));
    }
    fn stack(app: &mut App) -> Mut<'_, MenuStack> {
        Mut::map_unchanged(
            app.world_mut().resource_mut::<InputMode>(),
            |mode| match mode {
                InputMode::Menu(stack) => stack,
                other => panic!("menu closed: {other:?}"),
            },
        )
    }

    /// Opens the picker of `intent` as leader, moves it `down` rows and
    /// presses Enter.
    fn pick(intent: PartyIntent, down: usize) -> Trial {
        let mut trial = trial(true, intent);
        let pick = stack(&mut trial.app)
            .party_pick
            .clone()
            .expect("picker open");
        assert_eq!(pick.rows, [1, 2]);
        assert_eq!(pick.member(), Some(1), "it opens on the own row");
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
        assert!(trial.rx.try_recv().is_err(), "opening sends nothing");
        {
            let mut stack = stack(&mut trial.app);
            let pick = stack.party_pick.as_mut().unwrap();
            for _ in 0..down {
                pick.step(true);
            }
            pick.confirmed = true;
        }
        trial.app.update();
        trial
    }

    /// The member picker's row after `intent` with `target` targeted.
    fn opening_row(intent: PartyIntent, target: Option<u32>) -> usize {
        let mut trial = trial(true, PartyIntent::Unobserved);
        let world = trial.app.world_mut();
        world.insert_resource(kuluu_render::Target { id: target });
        let InputMode::Menu(menu) = &mut *world.resource_mut::<InputMode>() else {
            panic!("menu closed");
        };
        menu.party_request = Some(intent);
        trial.app.update();
        stack(&mut trial.app)
            .party_pick
            .as_ref()
            .expect("picker open")
            .row
    }

    #[test]
    fn the_leader_and_remove_picks_open_on_the_targeted_member() {
        for intent in [PartyIntent::ChangeLeader, PartyIntent::RemoveMember] {
            assert_eq!(opening_row(intent, Some(2)), 1);
            assert_eq!(opening_row(intent, Some(99)), 0);
            assert_eq!(opening_row(intent, None), 0);
        }
        assert_eq!(opening_row(PartyIntent::Focus, Some(2)), 0);
    }

    #[test]
    fn change_leader_sends_the_picked_name_and_returns_to_commands() {
        let mut trial = pick(PartyIntent::ChangeLeader, 1);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyLeader { name }) if name == "Two"
        ));
        assert_eq!(top(&trial.app), MenuKind::Root);
        assert!(stack(&mut trial.app).party_pick.is_none());
    }

    #[test]
    fn change_leader_on_the_own_row_sends_the_own_name() {
        let mut trial = pick(PartyIntent::ChangeLeader, 0);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyLeader { name }) if name == "One"
        ));
        assert_eq!(top(&trial.app), MenuKind::Root);
    }

    #[test]
    fn remove_member_kicks_the_picked_member_and_keeps_the_party_rows() {
        let mut trial = pick(PartyIntent::RemoveMember, 1);
        assert!(matches!(
            trial.rx.try_recv(),
            Ok(AgentCommand::PartyKick { name }) if name == "Two"
        ));
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
        assert!(stack(&mut trial.app).party_pick.is_none());
    }

    #[test]
    fn remove_member_on_the_own_row_only_closes_the_picker() {
        let mut trial = pick(PartyIntent::RemoveMember, 0);
        assert!(trial.rx.try_recv().is_err());
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
        assert!(stack(&mut trial.app).party_pick.is_none());
    }

    /// Each party member can collect, the leader included.
    #[test]
    fn quartermaster_sends_the_picked_name_and_keeps_the_party_rows() {
        for (down, wanted) in [(0, "One"), (1, "Two")] {
            let mut trial = trial(true, PartyIntent::Distribution);
            assert_eq!(top(&trial.app), MenuKind::PartyDistribution);
            stack(&mut trial.app).party_request = Some(PartyIntent::DistributionQuartermaster);
            trial.app.update();
            assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
            assert!(trial.rx.try_recv().is_err(), "opening sends nothing");
            {
                let mut stack = stack(&mut trial.app);
                let pick = stack.party_pick.as_mut().expect("picker open");
                for _ in 0..down {
                    pick.step(true);
                }
                pick.confirmed = true;
            }
            trial.app.update();
            assert!(matches!(
                trial.rx.try_recv(),
                Ok(AgentCommand::PartyQuartermaster { name }) if name == wanted
            ));
            assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
            assert!(stack(&mut trial.app).party_pick.is_none());
        }
    }

    #[test]
    fn a_zone_change_closes_the_picker_without_a_command() {
        let mut trial = trial(true, PartyIntent::RemoveMember);
        assert!(stack(&mut trial.app).party_pick.is_some());
        trial
            .app
            .world_mut()
            .resource_mut::<kuluu_render::SceneState>()
            .snapshot
            .zone_generation += 1;
        stack(&mut trial.app).party_pick.as_mut().unwrap().confirmed = true;
        trial.app.update();
        assert!(trial.rx.try_recv().is_err());
        assert!(stack(&mut trial.app).party_pick.is_none());
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
    }

    #[test]
    fn solo_seek_and_autogroup_send_one_flag_command_and_keep_the_menu() {
        for (intent, flag) in [
            (PartyIntent::SeekParty, ConfigFlag::Seek),
            (PartyIntent::AutoGroup, ConfigFlag::AutoParty),
            (PartyIntent::Request, ConfigFlag::Request),
        ] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let mut app = App::new();
            app.add_message::<CommandFeedbackEmitted>()
                .add_message::<ConfigFieldEdited>()
                .add_message::<SfxEvent>()
                .add_message::<PlayerSearchSubmit>()
                .insert_resource(CommandTx(tx))
                .add_systems(
                    Update,
                    (apply_party_request, apply_party_pick, apply_level_sync).chain(),
                );
            let mut scene = kuluu_render::SceneState::default();
            scene.snapshot.self_char_id = Some(1);
            app.insert_resource(scene);
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Party(PartyRole::Solo));
            stack.party_request = Some(intent);
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            match rx.try_recv() {
                Ok(AgentCommand::SetConfigFlag { flag: got, change }) => {
                    assert_eq!(got, flag);
                    assert_eq!(change, FlagChange::Toggle);
                }
                other => panic!("unexpected command: {other:?}"),
            }
            assert!(rx.try_recv().is_err(), "one flag command per activation");
            assert_eq!(top(&app), MenuKind::Party(PartyRole::Solo));
        }
    }

    fn list_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .init_resource::<PartyMenuMemory>()
            .insert_resource(CommandTx(tx))
            .add_systems(Update, (apply_party_request, send_party_languages).chain());
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.party_languages = Some(0x02);
        scene.snapshot.chat_filter_words = Some([0, 0x0019_0000]);
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Solo));
        app.insert_resource(InputMode::Menu(stack));
        (app, rx)
    }

    fn request(app: &mut App, intent: PartyIntent) {
        stack(app).party_request = Some(intent);
        app.update();
    }

    /// Alarm Type stays open on a picked row, stores it and previews its
    /// sound, and reopens on the row it was left on.
    #[test]
    fn alarm_type_stores_the_picked_row_and_stays_open() {
        let (mut app, _rx) = list_app();
        request(&mut app, PartyIntent::AlarmType);
        assert_eq!(top(&app), MenuKind::PartyAlarmType);
        request(&mut app, PartyIntent::AlarmTypeSelect(5));
        assert_eq!(top(&app), MenuKind::PartyAlarmType);
        let edits: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<ConfigFieldEdited>>()
            .drain()
            .map(|edit| (edit.key, edit.value))
            .collect();
        assert_eq!(edits, [(ConfigKey::PARTY_INVITATION_SOUND, 5)]);
        let played: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .map(|event| event.se_id)
            .collect();
        assert_eq!(played, [38]);
    }

    fn languages_sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<u8> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|command| match command {
                AgentCommand::SetPartyLanguages { mask, words } => {
                    assert_eq!(words, [0, 0x0019_0000]);
                    mask
                }
                other => panic!("unexpected command: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn languages_toggle_and_send_the_changed_mask_on_leave() {
        let (mut app, mut rx) = list_app();
        request(&mut app, PartyIntent::Languages);
        assert_eq!(top(&app), MenuKind::PartyLanguages);
        // The only enabled language stays on.
        request(&mut app, PartyIntent::LanguageSelect(0x02));
        assert_eq!(stack(&mut app).party_languages.unwrap().mask, 0x02);
        request(&mut app, PartyIntent::LanguageSelect(0x08));
        request(&mut app, PartyIntent::LanguageSelect(0x04));
        assert_eq!(stack(&mut app).party_languages.unwrap().mask, 0x0E);
        assert!(languages_sent(&mut rx).is_empty(), "nothing on Enter");
        assert!(stack(&mut app).pop());
        app.update();
        assert_eq!(languages_sent(&mut rx), [0x0E]);
    }

    #[test]
    fn leaving_the_language_list_unchanged_sends_nothing() {
        let (mut app, mut rx) = list_app();
        request(&mut app, PartyIntent::Languages);
        request(&mut app, PartyIntent::LanguageSelect(0x08));
        request(&mut app, PartyIntent::LanguageSelect(0x08));
        assert!(stack(&mut app).pop());
        app.update();
        assert!(languages_sent(&mut rx).is_empty());
    }

    #[test]
    fn closing_every_menu_leaves_the_language_list() {
        let (mut app, mut rx) = list_app();
        request(&mut app, PartyIntent::Languages);
        request(&mut app, PartyIntent::LanguageSelect(0x10));
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(languages_sent(&mut rx), [0x12]);
    }

    #[test]
    fn find_member_submits_a_region_seeker_search() {
        let (mut app, _rx) = list_app();
        request(&mut app, PartyIntent::FindMember);
        let submits: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<PlayerSearchSubmit>>()
            .drain()
            .map(|submit| (submit.scope, submit.origin, submit.list))
            .collect();
        assert_eq!(
            submits,
            [(
                kuluu_snapshot::PlayerSearchScope::Region,
                SearchOrigin::PartyMenu,
                SearchList::Seekers
            )]
        );
        assert_eq!(top(&app), MenuKind::Party(PartyRole::Solo));
    }

    /// A party of three led by the own character, with the pick of `intent`
    /// open.
    fn pick_of_three(intent: PartyIntent) -> Trial {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .insert_resource(CommandTx(tx))
            .init_resource::<PartyRowOrder>()
            .init_resource::<FocusTarget>()
            .add_systems(Update, (apply_party_request, apply_party_pick).chain());
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, true), member(2, false), member(3, false)];
        for (member, name) in scene.snapshot.party.iter_mut().zip(["One", "Two", "Three"]) {
            member.name = Some(name.into());
        }
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        stack.party_request = Some(intent);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        Trial { app, rx }
    }

    /// Presses Enter on row `row` of the open pick.
    fn confirm_row(trial: &mut Trial, row: usize) {
        {
            let mut stack = stack(&mut trial.app);
            let pick = stack.party_pick.as_mut().expect("picker open");
            pick.row = row;
            pick.confirmed = true;
        }
        trial.app.update();
    }

    #[test]
    fn rearrange_swaps_two_rows_and_stays_in_the_pick() {
        let mut trial = pick_of_three(PartyIntent::Rearrange);
        let open = |trial: &mut Trial| stack(&mut trial.app).party_pick.clone().unwrap();
        assert_eq!(open(&mut trial).rows, [1, 2, 3]);

        confirm_row(&mut trial, 0);
        assert_eq!(open(&mut trial).mark, None, "the own row takes no mark");
        confirm_row(&mut trial, 1);
        assert_eq!(open(&mut trial).mark, Some(1));
        confirm_row(&mut trial, 0);
        assert_eq!(open(&mut trial).mark, Some(1), "nor is it a second pick");
        assert_eq!(open(&mut trial).rows, [1, 2, 3]);

        confirm_row(&mut trial, 2);
        let pick = open(&mut trial);
        assert_eq!(pick.rows, [1, 3, 2]);
        assert_eq!((pick.mark, pick.row, pick.confirmed), (None, 2, false));
        assert_eq!(trial.app.world().resource::<PartyRowOrder>().0, [1, 3, 2]);
        trial.app.update();
        assert_eq!(open(&mut trial).rows, [1, 3, 2], "the pick stays open");
        assert!(trial.rx.try_recv().is_err(), "nothing is sent");
        assert!(notices(&mut trial.app).is_empty(), "no chat line");
    }

    #[test]
    fn focus_pick_toggles_switches_and_prints_mode_121() {
        let mut trial = pick_of_three(PartyIntent::Focus);
        let line = |text: &str| CommandFeedback::ModeLine {
            log_mode: 121,
            text: text.into(),
        };
        let focus = |trial: &Trial| trial.app.world().resource::<FocusTarget>().id();
        let reopen = |trial: &mut Trial| {
            stack(&mut trial.app).party_request = Some(PartyIntent::Focus);
            trial.app.update();
        };

        confirm_row(&mut trial, 0);
        assert!(stack(&mut trial.app).party_pick.is_some(), "own row");
        assert_eq!(focus(&trial), None);
        assert!(notices(&mut trial.app).is_empty());

        confirm_row(&mut trial, 1);
        assert!(stack(&mut trial.app).party_pick.is_none());
        assert_eq!(top(&trial.app), MenuKind::Party(PartyRole::Leader));
        assert_eq!(focus(&trial), Some(2));
        assert_eq!(
            notices(&mut trial.app),
            [line("Focus targeting is enabled. (Two)")]
        );

        reopen(&mut trial);
        confirm_row(&mut trial, 2);
        assert_eq!(focus(&trial), Some(3));
        assert_eq!(
            notices(&mut trial.app),
            [line("Focus targeting is enabled. (Three)")]
        );

        reopen(&mut trial);
        confirm_row(&mut trial, 2);
        assert_eq!(focus(&trial), None);
        assert_eq!(
            notices(&mut trial.app),
            [line("Focus targeting is disabled.")]
        );
        assert!(trial.rx.try_recv().is_err(), "nothing is sent");
    }
}

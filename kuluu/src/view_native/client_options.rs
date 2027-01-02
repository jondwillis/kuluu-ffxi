//! Client option commands such as `/autotarget`, `/names` and `/timestamp`.
//!
//! The plugin registers the commands, keeps [`ClientOptions`] and answers
//! each command with the line the reference prints. An option that another
//! plugin consumes stays in that plugin's resource, and this one binds to it:
//! a missing consumer leaves the command able to set and report its option.
//! A changed switch that the server holds is sent to the session. The option
//! store plugin keeps the options the reference kept across a relaunch.
//! Observed forms and lines: docs/option-command-observations.json.

use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::area_effect_indicator::AreaEffectDisplay;
use kuluu_render::audio::{AudioMuteState, BattleMusicSelfOnly};
use kuluu_render::hud::config_page::{
    ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageId, ConfigPageIdExt,
};
use kuluu_render::hud::party_frame::PartyFrameSettings;
use kuluu_render::hud::selected_party_icons::PartyIconDisplay;
use kuluu_render::hud::status_ribbon::StatusTimerDisplay;
use kuluu_render::mog_layout_view::LayoutControl;
use kuluu_render::nameplate_billboard::OverheadNames;
use kuluu_render::scheduler_runtime::{AlterEgoEmoteLink, BellSounds};
use kuluu_render::snapshot::ChatTimestamp;
use kuluu_render::target_strobe::TargetExpressions;
use kuluu_render::SceneState;
use serde::{Deserialize, Serialize};

use kuluu_session::job_mastery_record::JobMasteryRecord;
use kuluu_session::state::{AgentCommand, ConfigFlag, FlagChange};

use super::auto_target::AutoAttack;
use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{system_message, CommandFeedback, MessageResource};
use super::input::CommandTx;
use super::local_settings::{self, LocalSetting};

/// An option with two states. `true` is the state the command's `on` selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Switch {
    AutoTarget,
    AreaEffect,
    /// `on` stops the cursor from selecting other players' pets.
    IgnorePets,
    /// `on` stops the cursor from selecting other players' alter egos.
    IgnoreAlterEgos,
    /// `on` stops other players' alter egos from being drawn.
    HideAlterEgos,
    /// Alter ego emotes linked to the player's.
    AlterEgoEmotes,
    PartyStatusIcons,
    StatusTimers,
    TargetEffects,
    FurnishingCameraCollision,
    YellFilter,
    AssistJFilter,
    AssistEFilter,
    BlockHelp,
    /// `on` plays battle music only for the player's own battles.
    BattleMusicSelfOnly,
    BellSounds,
    MuteBgm,
    MuteSfx,
    Names,
    JobMasteryDisplay,
    /// `/partyinfo showtp`: a TP numeral on the lower line of a party row.
    PartyTp,
}

impl Switch {
    const ALL: [Switch; 21] = [
        Switch::AutoTarget,
        Switch::AreaEffect,
        Switch::IgnorePets,
        Switch::IgnoreAlterEgos,
        Switch::HideAlterEgos,
        Switch::AlterEgoEmotes,
        Switch::PartyStatusIcons,
        Switch::StatusTimers,
        Switch::TargetEffects,
        Switch::FurnishingCameraCollision,
        Switch::YellFilter,
        Switch::AssistJFilter,
        Switch::AssistEFilter,
        Switch::BlockHelp,
        Switch::BattleMusicSelfOnly,
        Switch::BellSounds,
        Switch::MuteBgm,
        Switch::MuteSfx,
        Switch::Names,
        Switch::JobMasteryDisplay,
        Switch::PartyTp,
    ];

    /// The state the reference reported before any command changed it.
    fn initial(self) -> bool {
        matches!(
            self,
            Switch::AutoTarget
                | Switch::AreaEffect
                | Switch::AlterEgoEmotes
                | Switch::PartyStatusIcons
                | Switch::StatusTimers
                | Switch::TargetEffects
                | Switch::FurnishingCameraCollision
                | Switch::Names
                | Switch::JobMasteryDisplay
        )
    }

    /// The switch's name in the options file. `None` for a switch the
    /// reference did not keep across a relaunch.
    fn saved_key(self) -> Option<&'static str> {
        Some(match self {
            Switch::AutoTarget => "auto_target",
            Switch::AreaEffect => "area_effect",
            Switch::IgnorePets => "ignore_pets",
            Switch::IgnoreAlterEgos => "ignore_alter_egos",
            Switch::HideAlterEgos => "hide_alter_egos",
            Switch::AlterEgoEmotes => "alter_ego_emotes",
            Switch::PartyStatusIcons => "party_status_icons",
            Switch::StatusTimers => "status_timers",
            Switch::TargetEffects => "target_effects",
            Switch::FurnishingCameraCollision => "furnishing_camera_collision",
            Switch::YellFilter => "yell_filter",
            Switch::AssistJFilter => "assist_j_filter",
            Switch::AssistEFilter => "assist_e_filter",
            Switch::BattleMusicSelfOnly => "battle_music_self_only",
            Switch::BellSounds => "bell_sounds",
            Switch::JobMasteryDisplay => "job_mastery_display",
            // The reference showed the showtp numeral again on the next launch.
            Switch::PartyTp => "party_tp",
            Switch::BlockHelp | Switch::MuteBgm | Switch::MuteSfx | Switch::Names => return None,
        })
    }

    /// The Chat Filters row that holds the switch. The server keeps the
    /// row's bit in the chat filter words.
    pub fn chat_filter_key(self) -> Option<ConfigKey> {
        Some(ConfigKey::new(match self {
            Switch::YellFilter => "chat_filter_yell",
            Switch::AssistJFilter => "chat_filter_assist_j",
            Switch::AssistEFilter => "chat_filter_assist_e",
            _ => return None,
        }))
    }

    /// The command that tells the server a new state. The reference sent a
    /// packet for these switches when a command changed them; a form that
    /// changed nothing was not captured.
    fn server_command(self, value: bool) -> Option<AgentCommand> {
        match self {
            Switch::AutoTarget => Some(AgentCommand::SetConfigFlag {
                flag: ConfigFlag::NoAutoTarget,
                change: if value {
                    FlagChange::Lower
                } else {
                    FlagChange::Raise
                },
            }),
            Switch::JobMasteryDisplay => Some(AgentCommand::SetJobMasteryDisplay { shown: value }),
            _ => None,
        }
    }

    fn grammar(self) -> Grammar {
        use Act::{Refuse, Report, Set, Toggle};
        let notices = |off: u16, on: u16| {
            Some([
                (MessageResource::Notices, off),
                (MessageResource::Notices, on),
            ])
        };
        let (bare, word, state, set) = match self {
            Switch::AutoTarget => (
                Report,
                Refuse,
                Some([
                    (MessageResource::System, system_message::AUTO_TARGET_OFF),
                    (MessageResource::System, system_message::AUTO_TARGET_ON),
                ]),
                None,
            ),
            Switch::AreaEffect => (Toggle, Toggle, notices(298, 297), None),
            Switch::IgnorePets => (Report, Report, notices(233, 232), notices(235, 234)),
            Switch::IgnoreAlterEgos => (Report, Report, notices(268, 267), notices(270, 269)),
            Switch::HideAlterEgos => (Report, Report, notices(272, 271), notices(274, 273)),
            Switch::AlterEgoEmotes => (Report, Report, notices(332, 331), None),
            Switch::PartyStatusIcons => (Toggle, Toggle, notices(313, 312), None),
            Switch::StatusTimers => (Toggle, Toggle, notices(317, 316), None),
            Switch::TargetEffects => (Toggle, Toggle, notices(311, 310), None),
            Switch::FurnishingCameraCollision => {
                (Report, Report, notices(304, 303), notices(302, 301))
            }
            Switch::YellFilter => (Toggle, Toggle, notices(250, 249), None),
            Switch::AssistJFilter => (Toggle, Toggle, notices(340, 339), None),
            Switch::AssistEFilter => (Toggle, Toggle, notices(342, 341), None),
            Switch::BlockHelp => (Toggle, Toggle, notices(248, 247), None),
            Switch::BattleMusicSelfOnly => (Toggle, Toggle, notices(243, 242), None),
            Switch::BellSounds => (Toggle, Toggle, notices(245, 244), None),
            Switch::MuteBgm => (Toggle, Report, notices(328, 327), None),
            Switch::MuteSfx => (Toggle, Report, notices(330, 329), None),
            Switch::Names | Switch::PartyTp => (Toggle, Toggle, None, None),
            Switch::JobMasteryDisplay => (Set(true), Set(true), notices(324, 323), None),
        };
        Grammar {
            bare,
            word,
            state,
            set,
            only_on_change: self == Switch::JobMasteryDisplay,
        }
    }
}

/// What one form of a switch command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Report,
    Toggle,
    Set(bool),
    /// The two-line command error.
    Refuse,
}

/// A table entry by resource and index.
type Entry = (MessageResource, u16);

/// How the reference answers the forms of one switch command. `on` and `off`
/// always set.
struct Grammar {
    /// The command alone.
    bare: Act,
    /// A first word that is neither `on` nor `off`.
    word: Act,
    /// The line for each state, off then on. A command without lines is
    /// silent in every form.
    state: Option<[Entry; 2]>,
    /// The line `off` and `on` print, where it differs from the state line.
    set: Option<[Entry; 2]>,
    /// A form that leaves the state as it was prints nothing.
    only_on_change: bool,
}

/// What a typed option command addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionCommand {
    Switch(Switch),
    Timestamp,
    /// `/groundtargetst`: the step of a ground-target cursor.
    SubtargetStep,
    LayoutControl,
    /// `/partyinfo`, whose first word names the setting.
    PartyInfo,
    /// `/localsettings`, whose first word names the Config value.
    LocalSettings,
}

/// One typed option command: its first argument word and the whole line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionRequest {
    pub command: OptionCommand,
    pub word: Option<String>,
    /// The line as typed, which a command error echoes.
    pub line: String,
}

/// A request the dispatcher accepted this frame.
#[derive(Message, Debug, Clone)]
pub struct OptionCommandIssued(pub OptionRequest);

/// The reference clamps a typed increment to this range.
const SUBTARGET_STEP_RANGE: std::ops::RangeInclusive<u32> = 1..=100;
/// "Subtarget movement increment has been set to %d."
const SUBTARGET_STEP_SET: u16 = 318;
/// "Current subtarget movement increment: %d."
const SUBTARGET_STEP_REPORT: u16 = 319;
/// The lines of `/layoutctrl type1` and `type2`.
const LAYOUT_CONTROL_SET: [u16; 2] = [305, 306];
/// "Layout control style is currently set to type 1." and "... type 2."
const LAYOUT_CONTROL_REPORT: [u16; 2] = [307, 308];
/// The type number of [`LayoutControl::Room`].
const LAYOUT_CONTROL_ROOM_TYPE: u8 = 2;
/// "Character armor display has been disabled." and "... enabled."
const ARMOR_DISPLAY_DISABLED: u16 = 255;
const ARMOR_DISPLAY_ENABLED: u16 = 256;
/// "Blurring has been enabled." and "Blurring has been disabled."
const BLURRING_ENABLED: u16 = 325;
const BLURRING_DISABLED: u16 = 326;
const TIMESTAMP_OFF: u16 = 290;
const TIMESTAMP_MINUTES: u16 = 291;
const TIMESTAMP_SECONDS: u16 = 292;

/// Option state the commands own. A switch that a present consumer resource
/// holds is read from and written to that resource instead.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct ClientOptions {
    switches: [bool; Switch::ALL.len()],
    timestamp: ChatTimestamp,
    subtarget_step: u32,
    layout_control: LayoutControl,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            switches: Switch::ALL.map(Switch::initial),
            timestamp: ChatTimestamp::Off,
            subtarget_step: 10,
            layout_control: LayoutControl::default(),
        }
    }
}

impl ClientOptions {
    pub fn get(&self, switch: Switch) -> bool {
        self.switches[switch as usize]
    }

    pub fn subtarget_step(&self) -> u32 {
        self.subtarget_step
    }

    pub fn layout_control(&self) -> LayoutControl {
        self.layout_control
    }

    #[cfg(test)]
    pub(crate) fn set_for_test(&mut self, switch: Switch, on: bool) {
        self.switches[switch as usize] = on;
    }
}

/// The record the session's zone-in burst reads the job master display flag
/// from. A store seeds it with the saved flags before login; the session writes
/// each later command.
#[derive(Resource, Debug, Default, Clone)]
pub struct JobMasteryRecordHandle(pub JobMasteryRecord);

/// The options the reference kept across a relaunch, as the options file
/// holds them. A switch without a key has its first state.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(default)]
pub struct SavedOptions {
    pub switches: BTreeMap<String, bool>,
    pub timestamp: ChatTimestamp,
    pub subtarget_step: Option<u32>,
    /// The type `/layoutctrl` names, 1 or 2.
    pub layout_control: Option<u8>,
}

impl SavedOptions {
    /// The saved job master display flag, `None` if none was saved.
    pub fn job_mastery_display(&self) -> Option<bool> {
        let key = Switch::JobMasteryDisplay.saved_key()?;
        self.switches.get(key).copied()
    }
}

/// The state of the kept options at one moment, cheap to compare each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptOptions {
    /// By switch; a switch that is not kept reads `false`.
    switches: [bool; Switch::ALL.len()],
    timestamp: ChatTimestamp,
    subtarget_step: u32,
    layout_control: LayoutControl,
}

impl KeptOptions {
    pub fn to_saved(self) -> SavedOptions {
        SavedOptions {
            switches: Switch::ALL
                .into_iter()
                .filter_map(|switch| {
                    let key = switch.saved_key()?;
                    Some((key.to_owned(), self.switches[switch as usize]))
                })
                .collect(),
            timestamp: self.timestamp,
            subtarget_step: Some(self.subtarget_step),
            layout_control: Some(match self.layout_control {
                LayoutControl::Screen => 1,
                LayoutControl::Room => LAYOUT_CONTROL_ROOM_TYPE,
            }),
        }
    }
}

/// The resources of the plugins that consume an option.
#[derive(SystemParam)]
pub struct OptionConsumers<'w> {
    audio: Option<ResMut<'w, AudioMuteState>>,
    status_timers: Option<ResMut<'w, StatusTimerDisplay>>,
    party_icons: Option<ResMut<'w, PartyIconDisplay>>,
    auto_attack: Option<ResMut<'w, AutoAttack>>,
    names: Option<ResMut<'w, OverheadNames>>,
    party_frame: Option<ResMut<'w, PartyFrameSettings>>,
    scene: Option<ResMut<'w, SceneState>>,
    area_effect: Option<ResMut<'w, AreaEffectDisplay>>,
    target_expressions: Option<ResMut<'w, TargetExpressions>>,
    bell: Option<ResMut<'w, BellSounds>>,
    alter_ego_emotes: Option<ResMut<'w, AlterEgoEmoteLink>>,
    battle_music: Option<ResMut<'w, BattleMusicSelfOnly>>,
}

impl OptionConsumers<'_> {
    fn slot(&mut self, switch: Switch) -> Option<&mut bool> {
        // `bypass_change_detection` keeps a read from marking the consumer
        // changed; `write` marks it when the value moves.
        match switch {
            Switch::MuteBgm => self
                .audio
                .as_mut()
                .map(|audio| &mut audio.bypass_change_detection().bgm),
            Switch::MuteSfx => self
                .audio
                .as_mut()
                .map(|audio| &mut audio.bypass_change_detection().sfx),
            Switch::StatusTimers => self
                .status_timers
                .as_mut()
                .map(|timers| &mut timers.bypass_change_detection().0),
            Switch::PartyStatusIcons => self
                .party_icons
                .as_mut()
                .map(|display| &mut display.bypass_change_detection().0),
            Switch::AutoTarget => self
                .auto_attack
                .as_mut()
                .map(|auto| &mut auto.bypass_change_detection().enabled),
            Switch::Names => self
                .names
                .as_mut()
                .map(|names| &mut names.bypass_change_detection().shown),
            Switch::PartyTp => self
                .party_frame
                .as_mut()
                .map(|frame| &mut frame.bypass_change_detection().show_tp),
            Switch::AreaEffect => self
                .area_effect
                .as_mut()
                .map(|display| &mut display.bypass_change_detection().0),
            Switch::TargetEffects => self
                .target_expressions
                .as_mut()
                .map(|applied| &mut applied.bypass_change_detection().0),
            Switch::AlterEgoEmotes => self
                .alter_ego_emotes
                .as_mut()
                .map(|link| &mut link.bypass_change_detection().0),
            Switch::BellSounds => self
                .bell
                .as_mut()
                .map(|bell| &mut bell.bypass_change_detection().0),
            Switch::BattleMusicSelfOnly => self
                .battle_music
                .as_mut()
                .map(|music| &mut music.bypass_change_detection().0),
            Switch::IgnorePets => self
                .scene
                .as_mut()
                .map(|scene| &mut scene.bypass_change_detection().cursor_ignores.other_pets),
            Switch::IgnoreAlterEgos => self.scene.as_mut().map(|scene| {
                &mut scene
                    .bypass_change_detection()
                    .cursor_ignores
                    .other_alter_egos
            }),
            Switch::HideAlterEgos => self.scene.as_mut().map(|scene| {
                &mut scene
                    .bypass_change_detection()
                    .cursor_ignores
                    .hidden_alter_egos
            }),
            _ => None,
        }
    }

    fn mark_changed(&mut self, switch: Switch) {
        match switch {
            Switch::MuteBgm | Switch::MuteSfx => {
                if let Some(audio) = self.audio.as_mut() {
                    audio.set_changed();
                }
            }
            Switch::StatusTimers => {
                if let Some(timers) = self.status_timers.as_mut() {
                    timers.set_changed();
                }
            }
            Switch::PartyStatusIcons => {
                if let Some(display) = self.party_icons.as_mut() {
                    display.set_changed();
                }
            }
            Switch::AutoTarget => {
                if let Some(auto) = self.auto_attack.as_mut() {
                    auto.set_changed();
                }
            }
            Switch::Names => {
                if let Some(names) = self.names.as_mut() {
                    names.set_changed();
                }
            }
            Switch::PartyTp => {
                if let Some(frame) = self.party_frame.as_mut() {
                    frame.set_changed();
                }
            }
            Switch::AreaEffect => {
                if let Some(display) = self.area_effect.as_mut() {
                    display.set_changed();
                }
            }
            Switch::TargetEffects => {
                if let Some(on) = self.target_expressions.as_mut() {
                    on.set_changed();
                }
            }
            Switch::BattleMusicSelfOnly => {
                if let Some(music) = self.battle_music.as_mut() {
                    music.set_changed();
                }
            }
            Switch::IgnorePets | Switch::IgnoreAlterEgos | Switch::HideAlterEgos => {
                if let Some(scene) = self.scene.as_mut() {
                    scene.set_changed();
                }
            }
            _ => {}
        }
    }

    /// Shows overhead names again. The reference treats `/names` as state of
    /// one login: a relog or another character starts with names shown.
    pub fn reset_login_state(&mut self, options: &mut ClientOptions) {
        self.write(options, Switch::Names, Switch::Names.initial());
    }

    /// A switch's state, from its consumer where one is installed.
    pub fn switch(&mut self, options: &ClientOptions, switch: Switch) -> bool {
        self.read(options, switch)
    }

    fn read(&mut self, options: &ClientOptions, switch: Switch) -> bool {
        self.slot(switch)
            .map_or_else(|| options.get(switch), |slot| *slot)
    }

    fn write(&mut self, options: &mut ClientOptions, switch: Switch, value: bool) {
        options.switches[switch as usize] = value;
        let moved = self
            .slot(switch)
            .is_some_and(|slot| std::mem::replace(slot, value) != value);
        if moved {
            self.mark_changed(switch);
        }
    }

    /// The character the session identified, which owns the saved options.
    pub fn char_id(&self) -> Option<u32> {
        self.scene.as_ref()?.snapshot.self_char_id
    }

    /// The kept options as the commands would report them now.
    pub fn kept(&mut self, options: &ClientOptions) -> KeptOptions {
        KeptOptions {
            switches: Switch::ALL
                .map(|switch| switch.saved_key().is_some() && self.read(options, switch)),
            timestamp: self.timestamp(options),
            subtarget_step: options.subtarget_step,
            layout_control: options.layout_control,
        }
    }

    /// Puts every kept option in its saved state, or its first state where
    /// `saved` has none. Options the reference did not keep stay as they are.
    pub fn restore(&mut self, options: &mut ClientOptions, saved: &SavedOptions) {
        for switch in Switch::ALL {
            let Some(key) = switch.saved_key() else {
                continue;
            };
            let value = saved.switches.get(key).copied().unwrap_or(switch.initial());
            self.write(options, switch, value);
        }
        self.set_timestamp(options, saved.timestamp);
        options.subtarget_step = saved
            .subtarget_step
            .map_or(ClientOptions::default().subtarget_step, |step| {
                step.clamp(*SUBTARGET_STEP_RANGE.start(), *SUBTARGET_STEP_RANGE.end())
            });
        options.layout_control = match saved.layout_control {
            Some(LAYOUT_CONTROL_ROOM_TYPE) => LayoutControl::Room,
            _ => LayoutControl::default(),
        };
    }

    fn timestamp(&self, options: &ClientOptions) -> ChatTimestamp {
        self.scene
            .as_ref()
            .map_or(options.timestamp, |scene| scene.chat_timestamp)
    }

    fn set_timestamp(&mut self, options: &mut ClientOptions, mode: ChatTimestamp) {
        options.timestamp = mode;
        if let Some(scene) = self.scene.as_mut() {
            if scene.chat_timestamp != mode {
                scene.chat_timestamp = mode;
            }
        }
    }
}

/// The state a switch form leaves and the line it prints.
fn answer_switch(
    switch: Switch,
    current: bool,
    request: &OptionRequest,
) -> (bool, CommandFeedback) {
    let grammar = switch.grammar();
    let act = match request.word.as_deref() {
        None => grammar.bare,
        Some("on") => Act::Set(true),
        Some("off") => Act::Set(false),
        Some(_) => grammar.word,
    };
    let (next, lines) = match act {
        Act::Refuse => {
            return (
                current,
                CommandFeedback::CommandError {
                    echo: request.line.clone(),
                },
            )
        }
        Act::Report => (current, grammar.state),
        Act::Toggle => (!current, grammar.state),
        Act::Set(value) => (value, grammar.set.or(grammar.state)),
    };
    let feedback = match lines {
        Some(lines) if !(grammar.only_on_change && next == current) => {
            let (resource, index) = lines[usize::from(next)];
            CommandFeedback::game_message(resource, index)
        }
        _ => CommandFeedback::Silent,
    };
    (next, feedback)
}

/// Every form but `off` steps the mode; `on` from seconds turns stamps off.
fn answer_timestamp(
    current: ChatTimestamp,
    word: Option<&str>,
) -> (ChatTimestamp, CommandFeedback) {
    let next = match word {
        Some("off") => ChatTimestamp::Off,
        _ => current.next(),
    };
    let index = match next {
        ChatTimestamp::Off => TIMESTAMP_OFF,
        ChatTimestamp::Minutes => TIMESTAMP_MINUTES,
        ChatTimestamp::Seconds => TIMESTAMP_SECONDS,
    };
    (
        next,
        CommandFeedback::game_message(MessageResource::Notices, index),
    )
}

/// The showtp state `/partyinfo showtp [on|off]` leaves: `on` and `off` set it
/// and the setting alone toggles it. The reference printed no line. `None` for
/// any other form, whose answer is unobserved.
fn party_info_showtp(current: bool, line: &str) -> Option<bool> {
    let mut words = line.split_whitespace().skip(1);
    if words.next() != Some("showtp") {
        return None;
    }
    match words.next() {
        None => Some(!current),
        Some("on") => Some(true),
        Some("off") => Some(false),
        Some(_) => None,
    }
}

/// The integer at the start of `word`: an optional sign and decimal digits, in
/// 32-bit wrapping arithmetic. Text after the digits is ignored, and a word
/// without digits is 0 (docs/groundtargetst-pointer-paired-observations-20261202.json
/// gts-2).
fn leading_integer(word: &str) -> i32 {
    let (negative, digits) = match word.as_bytes() {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        all => (false, all),
    };
    let value = digits
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0i32, |value, b| {
            value.wrapping_mul(10).wrapping_add(i32::from(b - b'0'))
        });
    if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// A word that is not a number sets the smallest increment, as `0` does.
fn answer_subtarget_step(current: u32, word: Option<&str>) -> (u32, CommandFeedback) {
    let Some(word) = word else {
        return (
            current,
            CommandFeedback::numbered_message(
                MessageResource::Notices,
                SUBTARGET_STEP_REPORT,
                current,
            ),
        );
    };
    let next = u32::try_from(leading_integer(word))
        .unwrap_or(0)
        .clamp(*SUBTARGET_STEP_RANGE.start(), *SUBTARGET_STEP_RANGE.end());
    (
        next,
        CommandFeedback::numbered_message(MessageResource::Notices, SUBTARGET_STEP_SET, next),
    )
}

/// `type1` and `type2` set the style, in this spelling only. Every other form
/// reports it.
fn answer_layout_control(
    current: LayoutControl,
    word: Option<&str>,
) -> (LayoutControl, CommandFeedback) {
    let (next, lines) = match word {
        Some("type1") => (LayoutControl::Screen, LAYOUT_CONTROL_SET),
        Some("type2") => (LayoutControl::Room, LAYOUT_CONTROL_SET),
        _ => (current, LAYOUT_CONTROL_REPORT),
    };
    let index = lines[usize::from(next == LayoutControl::Room)];
    (
        next,
        CommandFeedback::game_message(MessageResource::Notices, index),
    )
}

/// A filter switch changed its Chat Filters row. The reference sent the
/// chat filter words at once with only the row's bit changed
/// (kuluu-next-1yjl.20.1). The chat filter sender owns the words.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatFilterSwitched {
    pub key: ConfigKey,
    pub enabled: bool,
}

/// Whether the received words set the row's filter bit.
fn chat_filter_enabled(key: ConfigKey, words: [u32; 2]) -> Option<bool> {
    let row = ConfigPageId::ChatFilters
        .list()?
        .rows
        .iter()
        .find(|row| row.key == key)?;
    Some(
        words
            .iter()
            .zip(row.filter_mask)
            .any(|(word, mask)| word & mask != 0),
    )
}

/// Takes the filter switches from the words the server sent for the
/// character. A new character or zone sends them again.
fn follow_chat_filter_words(
    scene: Option<Res<SceneState>>,
    mut options: ResMut<ClientOptions>,
    mut received: Local<Option<[u32; 2]>>,
) {
    let words = scene.and_then(|scene| scene.snapshot.chat_filter_words);
    if *received == words {
        return;
    }
    *received = words;
    let Some(words) = words else {
        return;
    };
    for switch in Switch::ALL {
        if let Some(enabled) = switch
            .chat_filter_key()
            .and_then(|key| chat_filter_enabled(key, words))
        {
            options.switches[switch as usize] = enabled;
        }
    }
}

fn answer_option_commands(
    mut issued: MessageReader<OptionCommandIssued>,
    mut options: ResMut<ClientOptions>,
    mut consumers: OptionConsumers,
    cmd_tx: Option<Res<CommandTx>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut filters: MessageWriter<ChatFilterSwitched>,
    mut config: LocalSettingsStore,
) {
    for OptionCommandIssued(request) in issued.read() {
        let line = match request.command {
            OptionCommand::Switch(switch) => {
                let current = consumers.read(&options, switch);
                let (next, line) = answer_switch(switch, current, request);
                if next != current {
                    consumers.write(&mut options, switch, next);
                    if let (Some(command), Some(tx)) = (switch.server_command(next), &cmd_tx) {
                        let _ = tx.0.try_send(command);
                    }
                    if let Some(key) = switch.chat_filter_key() {
                        filters.write(ChatFilterSwitched { key, enabled: next });
                    }
                }
                line
            }
            OptionCommand::Timestamp => {
                let current = consumers.timestamp(&options);
                let (next, line) = answer_timestamp(current, request.word.as_deref());
                consumers.set_timestamp(&mut options, next);
                line
            }
            OptionCommand::SubtargetStep => {
                let (next, line) =
                    answer_subtarget_step(options.subtarget_step, request.word.as_deref());
                options.subtarget_step = next;
                line
            }
            OptionCommand::LayoutControl => {
                let (next, line) =
                    answer_layout_control(options.layout_control, request.word.as_deref());
                options.layout_control = next;
                line
            }
            OptionCommand::PartyInfo => {
                if let Some(next) =
                    party_info_showtp(consumers.read(&options, Switch::PartyTp), &request.line)
                {
                    consumers.write(&mut options, Switch::PartyTp, next);
                }
                CommandFeedback::Silent
            }
            OptionCommand::LocalSettings => config.answer(&request.line),
        };
        feedback.write(CommandFeedbackEmitted(line));
    }
}

/// The Config values `/localsettings` writes: the same store and edit message as the page.
#[derive(SystemParam)]
struct LocalSettingsStore<'w> {
    values: Option<ResMut<'w, ConfigFieldValues>>,
    edits: MessageWriter<'w, ConfigFieldEdited>,
}

impl LocalSettingsStore<'_> {
    fn answer(&mut self, line: &str) -> CommandFeedback {
        let args = line
            .split_once(char::is_whitespace)
            .map_or("", |(_, args)| args);
        let notice = |index| CommandFeedback::game_message(MessageResource::Notices, index);
        match local_settings::parse(args) {
            LocalSetting::Field(key, value) => {
                self.write(key, value);
                CommandFeedback::Silent
            }
            LocalSetting::HideArmor(wanted) => {
                let hidden =
                    wanted.unwrap_or_else(|| self.read(local_settings::PC_ARMOR_DISPLAY, 0) == 0);
                self.write(local_settings::PC_ARMOR_DISPLAY, u16::from(hidden));
                notice(if hidden {
                    ARMOR_DISPLAY_DISABLED
                } else {
                    ARMOR_DISPLAY_ENABLED
                })
            }
            LocalSetting::Blur(wanted) => {
                let blurred = wanted.unwrap_or_else(|| {
                    self.read(
                        local_settings::BLUR_EFFECT,
                        local_settings::BLUR_EFFECT_INITIAL,
                    ) == 0
                });
                self.write(local_settings::BLUR_EFFECT, u16::from(blurred));
                notice(if blurred {
                    BLURRING_ENABLED
                } else {
                    BLURRING_DISABLED
                })
            }
            LocalSetting::Error => CommandFeedback::CommandError {
                echo: line.to_owned(),
            },
        }
    }

    fn read(&self, key: ConfigKey, initial: u16) -> u16 {
        self.values
            .as_ref()
            .map_or(initial, |values| values.get_or(key, initial))
    }

    fn write(&mut self, key: ConfigKey, value: u16) {
        if let Some(values) = self.values.as_mut() {
            values.set(key, value);
            self.edits.write(ConfigFieldEdited { key, value });
        }
    }
}

/// Sets a switch without the command's chat line, for a settings page that
/// edits the option. A changed switch that the server holds is sent as the
/// command sends it; whether the reference Config page sends the same packet
/// is unobserved.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionSwitchSet {
    pub switch: Switch,
    pub value: bool,
}

fn set_option_switches(
    mut sets: MessageReader<OptionSwitchSet>,
    mut options: ResMut<ClientOptions>,
    mut consumers: OptionConsumers,
    cmd_tx: Option<Res<CommandTx>>,
) {
    for set in sets.read() {
        if consumers.read(&options, set.switch) == set.value {
            continue;
        }
        consumers.write(&mut options, set.switch, set.value);
        if let (Some(command), Some(tx)) = (set.switch.server_command(set.value), &cmd_tx) {
            let _ = tx.0.try_send(command);
        }
    }
}

/// Answers option commands in the frame they were typed.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OptionCommandSet;

/// Owns the option commands and [`ClientOptions`]. Without it the words are
/// unclaimed and each consumer keeps its own default.
pub struct OptionCommandsPlugin;

impl Plugin for OptionCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OptionCommandIssued>()
            .add_message::<ConfigFieldEdited>()
            .add_message::<OptionSwitchSet>()
            .add_message::<ChatFilterSwitched>()
            .add_message::<CommandFeedbackEmitted>()
            .init_resource::<ClientOptions>()
            .init_resource::<JobMasteryRecordHandle>()
            .init_resource::<super::slash_commands::SlashCommandRegistry>()
            .add_systems(
                Update,
                (
                    follow_chat_filter_words,
                    answer_option_commands,
                    set_option_switches,
                )
                    .chain()
                    .in_set(OptionCommandSet)
                    .before(CommandFeedbackSet),
            );
        app.world_mut()
            .resource_mut::<super::slash_commands::SlashCommandRegistry>()
            .register("Options", super::slash_commands::OPTION_COMMANDS)
            .unwrap_or_else(|e| panic!("OptionCommandsPlugin: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn request(command: OptionCommand, line: &str) -> OptionRequest {
        OptionRequest {
            command,
            word: line.split_whitespace().nth(1).map(str::to_owned),
            line: line.to_owned(),
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(OptionCommandsPlugin);
        app
    }

    /// Sends one line and returns the feedback it produced.
    fn send(app: &mut App, command: OptionCommand, line: &str) -> CommandFeedback {
        app.world_mut()
            .write_message(OptionCommandIssued(request(command, line)));
        app.update();
        let mut emitted: Vec<CommandFeedback> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|CommandFeedbackEmitted(feedback)| feedback)
            .collect();
        assert_eq!(emitted.len(), 1, "{line}");
        emitted.remove(0)
    }

    fn notice(index: u16) -> CommandFeedback {
        CommandFeedback::game_message(MessageResource::Notices, index)
    }

    fn switch_lines(app: &mut App, switch: Switch, lines: &[&str]) -> Vec<CommandFeedback> {
        lines
            .iter()
            .map(|line| send(app, OptionCommand::Switch(switch), line))
            .collect()
    }

    #[test]
    fn localsettings_writes_the_config_value_and_reports_the_edit() {
        let mut app = app();
        app.init_resource::<ConfigFieldValues>();
        let mut say = |line: &str| send(&mut app, OptionCommand::LocalSettings, line);
        assert_eq!(say("/localsettings distance 4"), CommandFeedback::Silent);
        assert_eq!(
            say("/localsettings hidearmor"),
            notice(ARMOR_DISPLAY_DISABLED)
        );
        assert_eq!(
            say("/localsettings hidearmor"),
            notice(ARMOR_DISPLAY_ENABLED)
        );
        assert_eq!(
            say("/localsettings blureffect off"),
            notice(BLURRING_DISABLED)
        );
        assert_eq!(
            say("/localsettings"),
            CommandFeedback::CommandError {
                echo: "/localsettings".into()
            }
        );
        let values = app.world().resource::<ConfigFieldValues>();
        assert_eq!(values.get_or(ConfigKey::new("clipping_plane"), 25), 10);
        assert!(!app
            .world()
            .resource::<Messages<ConfigFieldEdited>>()
            .is_empty());
    }

    /// The row order of the first reference trial: bare twice, on, bare,
    /// off, bare, an unknown word, and `ON`.
    const TRIAL_FORMS: [&str; 8] = ["", "", " on", "", " off", "", " zzz", " ON"];

    fn trial(app: &mut App, switch: Switch, word: &str) -> Vec<CommandFeedback> {
        let lines: Vec<String> = TRIAL_FORMS
            .iter()
            .map(|form| format!("/{word}{form}"))
            .collect();
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        switch_lines(app, switch, &lines)
    }

    #[test]
    fn a_toggle_command_toggles_bare_and_for_an_unknown_word() {
        let mut app = app();
        let got = trial(&mut app, Switch::AreaEffect, "areaeffect");
        let (off, on) = (notice(298), notice(297));
        let want = [&off, &on, &on, &off, &off, &on, &off, &on];
        assert_eq!(got.iter().collect::<Vec<_>>(), want);
    }

    #[test]
    fn a_report_command_changes_only_for_on_and_off() {
        let mut app = app();
        let got = trial(&mut app, Switch::IgnorePets, "ignorepet");
        let (able, unable) = (notice(233), notice(232));
        let (disabled, enabled) = (notice(234), notice(235));
        let want = [
            &able, &able, &disabled, &unable, &enabled, &able, &able, &able,
        ];
        assert_eq!(got.iter().collect::<Vec<_>>(), want);
    }

    #[test]
    fn autotarget_refuses_an_unknown_word_with_the_command_error() {
        let mut app = app();
        let got = trial(&mut app, Switch::AutoTarget, "autotarget");
        let on =
            CommandFeedback::game_message(MessageResource::System, system_message::AUTO_TARGET_ON);
        let off =
            CommandFeedback::game_message(MessageResource::System, system_message::AUTO_TARGET_OFF);
        let error = |line: &str| CommandFeedback::CommandError { echo: line.into() };
        let want = [
            on.clone(),
            on.clone(),
            on.clone(),
            on,
            off.clone(),
            off,
            error("/autotarget zzz"),
            error("/autotarget ON"),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_changed_server_held_switch_tells_the_server_and_a_report_does_not() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut app = app();
        app.insert_resource(CommandTx(tx));
        switch_lines(
            &mut app,
            Switch::AutoTarget,
            &["/autotarget", "/autotarget off", "/autotarget"],
        );
        switch_lines(
            &mut app,
            Switch::JobMasteryDisplay,
            &["/jobmasterdisp off", "/jobmasterdisp on"],
        );
        switch_lines(&mut app, Switch::IgnorePets, &["/ignorepet on"]);
        let mut sent = Vec::new();
        while let Ok(command) = rx.try_recv() {
            sent.push(command);
        }
        assert!(
            matches!(
                sent[..],
                [
                    AgentCommand::SetConfigFlag {
                        flag: ConfigFlag::NoAutoTarget,
                        change: FlagChange::Raise,
                    },
                    AgentCommand::SetJobMasteryDisplay { shown: false },
                    AgentCommand::SetJobMasteryDisplay { shown: true },
                ]
            ),
            "{sent:?}"
        );
    }

    #[test]
    fn a_mute_command_toggles_bare_and_reports_for_an_unknown_word() {
        let mut app = app();
        let got = trial(&mut app, Switch::MuteBgm, "mutebgm");
        let (audible, muted) = (notice(328), notice(327));
        let want = [
            &muted, &audible, &muted, &audible, &audible, &muted, &muted, &muted,
        ];
        assert_eq!(got.iter().collect::<Vec<_>>(), want);
    }

    #[test]
    fn names_is_silent_in_every_form() {
        let mut app = app();
        app.init_resource::<OverheadNames>();
        let shown = |app: &App| app.world().resource::<OverheadNames>().shown;
        for (line, want) in [
            ("/names", false),
            ("/names", true),
            ("/names off", false),
            ("/names", true),
            ("/names on", true),
            ("/names zzz", false),
            ("/names on", true),
        ] {
            let got = send(&mut app, OptionCommand::Switch(Switch::Names), line);
            assert_eq!(got, CommandFeedback::Silent, "{line}");
            assert_eq!(shown(&app), want, "{line}");
        }
    }

    #[test]
    fn party_info_showtp_sets_the_party_frame_tp_numeral_silently() {
        let mut app = app();
        app.insert_resource(PartyFrameSettings::default());
        let shown = |app: &App| app.world().resource::<PartyFrameSettings>().show_tp;
        assert!(!shown(&app));
        for (line, want) in [
            ("/partyinfo showtp on", true),
            ("/partyinfo showtp on", true),
            ("/partyinfo showtp off", false),
            ("/partyinfo showtp", true),
            ("/partyinfo showtp", false),
            ("/partyinfo showtp zzz", false),
            ("/partyinfo", false),
            ("/partyinfo other on", false),
        ] {
            let got = send(&mut app, OptionCommand::PartyInfo, line);
            assert_eq!(got, CommandFeedback::Silent, "{line}");
            assert_eq!(shown(&app), want, "{line}");
        }
    }

    #[test]
    fn job_mastery_display_prints_only_when_its_state_changes() {
        let mut app = app();
        let got = trial(&mut app, Switch::JobMasteryDisplay, "jobmasterdisp");
        let silent = CommandFeedback::Silent;
        let (disabled, enabled) = (notice(324), notice(323));
        let want = [
            &silent, &silent, &silent, &silent, &disabled, &enabled, &silent, &silent,
        ];
        assert_eq!(got.iter().collect::<Vec<_>>(), want);
    }

    #[test]
    fn timestamp_steps_for_every_form_but_off() {
        let mut app = app();
        app.init_resource::<SceneState>();
        let (off, minutes, seconds) = (
            notice(TIMESTAMP_OFF),
            notice(TIMESTAMP_MINUTES),
            notice(TIMESTAMP_SECONDS),
        );
        for (line, want, mode) in [
            ("/timestamp", &minutes, ChatTimestamp::Minutes),
            ("/timestamp", &seconds, ChatTimestamp::Seconds),
            ("/timestamp on", &off, ChatTimestamp::Off),
            ("/timestamp zzz", &minutes, ChatTimestamp::Minutes),
            ("/timestamp on", &seconds, ChatTimestamp::Seconds),
            ("/timestamp off", &off, ChatTimestamp::Off),
            ("/timestamp off", &off, ChatTimestamp::Off),
        ] {
            assert_eq!(
                &send(&mut app, OptionCommand::Timestamp, line),
                want,
                "{line}"
            );
            assert_eq!(app.world().resource::<SceneState>().chat_timestamp, mode);
        }
    }

    #[test]
    fn the_subtarget_increment_clamps_and_a_word_sets_the_smallest() {
        let mut app = app();
        let numbered = |index, number| {
            CommandFeedback::numbered_message(MessageResource::Notices, index, number)
        };
        for (line, want) in [
            ("/groundtargetst", numbered(SUBTARGET_STEP_REPORT, 10)),
            ("/groundtargetst 5", numbered(SUBTARGET_STEP_SET, 5)),
            ("/groundtargetst", numbered(SUBTARGET_STEP_REPORT, 5)),
            ("/groundtargetst zzz", numbered(SUBTARGET_STEP_SET, 1)),
            ("/groundtargetst 0", numbered(SUBTARGET_STEP_SET, 1)),
            ("/groundtargetst 999", numbered(SUBTARGET_STEP_SET, 100)),
            ("/groundtargetst 5abc", numbered(SUBTARGET_STEP_SET, 5)),
            ("/groundtargetst +7", numbered(SUBTARGET_STEP_SET, 7)),
            ("/groundtargetst -5", numbered(SUBTARGET_STEP_SET, 1)),
            ("/groundtargetst  12", numbered(SUBTARGET_STEP_SET, 12)),
            ("/groundtargetst 3.9", numbered(SUBTARGET_STEP_SET, 3)),
            (
                "/groundtargetst 4294967306",
                numbered(SUBTARGET_STEP_SET, 10),
            ),
            ("/groundtargetst 999", numbered(SUBTARGET_STEP_SET, 100)),
            ("/groundtargetst", numbered(SUBTARGET_STEP_REPORT, 100)),
        ] {
            assert_eq!(
                send(&mut app, OptionCommand::SubtargetStep, line),
                want,
                "{line}"
            );
        }
    }

    #[test]
    fn layout_control_sets_by_its_two_words_and_reports_otherwise() {
        let mut app = app();
        for (line, want, style) in [
            ("/layoutctrl", 307, LayoutControl::Screen),
            ("/layoutctrl type2", 306, LayoutControl::Room),
            ("/layoutctrl", 308, LayoutControl::Room),
            ("/layoutctrl 1", 308, LayoutControl::Room),
            ("/layoutctrl TYPE1", 308, LayoutControl::Room),
            ("/layoutctrl type1", 305, LayoutControl::Screen),
            ("/layoutctrl zzz", 307, LayoutControl::Screen),
        ] {
            let got = send(&mut app, OptionCommand::LayoutControl, line);
            assert_eq!(got, notice(want), "{line}");
            let options = app.world().resource::<ClientOptions>();
            assert_eq!(options.layout_control(), style, "{line}");
        }
    }

    #[test]
    fn the_layout_control_style_is_kept_and_an_unknown_type_is_the_first() {
        let restored = |saved: SavedOptions| {
            let mut app = app();
            app.world_mut()
                .run_system_once(
                    move |mut options: ResMut<ClientOptions>, mut consumers: OptionConsumers| {
                        consumers.restore(&mut options, &saved);
                        (
                            options.layout_control(),
                            consumers.kept(&options).to_saved(),
                        )
                    },
                )
                .expect("the options restore")
        };
        for (saved, style, kept) in [
            (None, LayoutControl::Screen, 1),
            (Some(1), LayoutControl::Screen, 1),
            (Some(2), LayoutControl::Room, 2),
            (Some(7), LayoutControl::Screen, 1),
        ] {
            let (got, record) = restored(SavedOptions {
                layout_control: saved,
                ..Default::default()
            });
            assert_eq!(got, style, "{saved:?}");
            assert_eq!(record.layout_control, Some(kept), "{saved:?}");
        }
    }

    /// The field of the consumer resource that holds `switch`, installing the
    /// resource at its default when the world has none. `None` for a switch
    /// only [`ClientOptions`] holds. No wildcard arm: a new switch does not
    /// compile until it has a case here.
    fn consumer_field(world: &mut World, switch: Switch) -> Option<&mut bool> {
        fn held<R: Resource<Mutability = bevy::ecs::component::Mutable> + Default>(
            world: &mut World,
        ) -> &mut R {
            world.get_resource_or_init::<R>().into_inner()
        }
        Some(match switch {
            Switch::MuteBgm => &mut held::<AudioMuteState>(world).bgm,
            Switch::MuteSfx => &mut held::<AudioMuteState>(world).sfx,
            Switch::StatusTimers => &mut held::<StatusTimerDisplay>(world).0,
            Switch::PartyStatusIcons => &mut held::<PartyIconDisplay>(world).0,
            Switch::AutoTarget => &mut held::<AutoAttack>(world).enabled,
            Switch::Names => &mut held::<OverheadNames>(world).shown,
            Switch::PartyTp => &mut held::<PartyFrameSettings>(world).show_tp,
            Switch::AreaEffect => &mut held::<AreaEffectDisplay>(world).0,
            Switch::TargetEffects => &mut held::<TargetExpressions>(world).0,
            Switch::AlterEgoEmotes => &mut held::<AlterEgoEmoteLink>(world).0,
            Switch::BellSounds => &mut held::<BellSounds>(world).0,
            Switch::BattleMusicSelfOnly => &mut held::<BattleMusicSelfOnly>(world).0,
            Switch::IgnorePets => &mut held::<SceneState>(world).cursor_ignores.other_pets,
            Switch::IgnoreAlterEgos => {
                &mut held::<SceneState>(world).cursor_ignores.other_alter_egos
            }
            Switch::HideAlterEgos => {
                &mut held::<SceneState>(world).cursor_ignores.hidden_alter_egos
            }
            Switch::FurnishingCameraCollision
            | Switch::YellFilter
            | Switch::AssistJFilter
            | Switch::AssistEFilter
            | Switch::BlockHelp
            | Switch::JobMasteryDisplay => return None,
        })
    }

    /// The state the commands report for `switch`.
    fn reported(app: &mut App, switch: Switch) -> bool {
        app.world_mut()
            .run_system_once(
                move |options: Res<ClientOptions>, mut consumers: OptionConsumers| {
                    consumers.switch(&options, switch)
                },
            )
            .expect("the option state is readable")
    }

    fn set_by_command(app: &mut App, switch: Switch, on: bool) {
        let line = if on { "/switch on" } else { "/switch off" };
        send(app, OptionCommand::Switch(switch), line);
    }

    #[test]
    fn a_consumer_resource_holds_its_switch_and_its_absence_keeps_the_command_working() {
        for switch in Switch::ALL {
            let mut app = app();
            // No consumer: the command still sets the option.
            let other = !switch.initial();
            set_by_command(&mut app, switch, other);
            assert_eq!(
                app.world().resource::<ClientOptions>().get(switch),
                other,
                "{switch:?}"
            );

            let Some(field) = consumer_field(app.world_mut(), switch) else {
                for each in Switch::ALL {
                    consumer_field(app.world_mut(), each);
                }
                let bound = app
                    .world_mut()
                    .run_system_once(move |mut consumers: OptionConsumers| {
                        consumers.slot(switch).is_some()
                    })
                    .expect("the consumers are readable");
                assert!(!bound, "{switch:?} has a consumer and no case");
                continue;
            };
            // A consumer that arrives with its own value is the state.
            *field = switch.initial();
            assert_eq!(reported(&mut app, switch), switch.initial(), "{switch:?}");
            set_by_command(&mut app, switch, other);
            assert_eq!(
                consumer_field(app.world_mut(), switch).copied(),
                Some(other),
                "{switch:?}"
            );
            assert_eq!(reported(&mut app, switch), other, "{switch:?}");
        }
    }

    /// The first chat line of each entry a switch prints, read from a
    /// qualified install when the test environment selects one. The indices
    /// are build facts, so the wording is checked against the table itself.
    #[test]
    fn the_install_words_every_switch_line_as_observed() {
        use crate::view_native::command_feedback::{chat_lines, FeedbackTables};
        let Some(root) = ffxi_dat::archive::open_test_install()
            .filter(|root| ffxi_dat::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()))
        else {
            eprintln!("skipping: the test install is not a qualified build");
            return;
        };
        let mut tables = FeedbackTables::default();
        let mut text = |feedback: CommandFeedback| -> Vec<String> {
            chat_lines(feedback, &mut tables, Some(&root))
                .into_iter()
                .map(|line| line.text)
                .collect()
        };
        // Per switch: the state lines off then on, then the set lines.
        let observed: [(Switch, [&str; 2], Option<[&str; 2]>); 19] = [
            (
                Switch::AutoTarget,
                ["Auto-target: OFF. ", "Auto-target: ON. "],
                None,
            ),
            (
                Switch::AreaEffect,
                ["Area of effect display off", "Area of effect display on"],
                None,
            ),
            (
                Switch::IgnorePets,
                [
                    "Currently able to target others' pets.",
                    "Currently unable to target others' pets.",
                ],
                Some([
                    "Ability to target others' pets has been enabled.",
                    "Ability to target others' pets has been disabled.",
                ]),
            ),
            (
                Switch::IgnoreAlterEgos,
                [
                    "Targeting of other players' alter egos is currently enabled.",
                    "Targeting of other players' alter egos is currently disabled.",
                ],
                Some([
                    "Targeting of other players' alter egos has been enabled.",
                    "Targeting of other players' alter egos has been disabled.",
                ]),
            ),
            (
                Switch::HideAlterEgos,
                [
                    "Display of other players' alter egos is currently enabled.",
                    "Display of other players' alter egos is currently disabled.",
                ],
                Some([
                    "Display of other players' alter egos has been enabled.",
                    "Display of other players' alter egos has been disabled.",
                ]),
            ),
            (
                Switch::AlterEgoEmotes,
                [
                    "Alter ego emotions: not linked.",
                    "Alter ego emotions: linked.",
                ],
                None,
            ),
            (
                Switch::PartyStatusIcons,
                [
                    "Party member status icons are disabled.",
                    "Party member status icons are enabled.",
                ],
                None,
            ),
            (
                Switch::StatusTimers,
                [
                    "Status icon timers are disabled.",
                    "Status icon timers are enabled.",
                ],
                None,
            ),
            (
                Switch::TargetEffects,
                [
                    "Visual effects are disabled.",
                    "Visual effects are enabled.",
                ],
                None,
            ),
            (
                Switch::FurnishingCameraCollision,
                [
                    "Furnishing camera collision is currently off.",
                    "Furnishing camera collision is currently on.",
                ],
                Some([
                    "Furnishing camera collision has been turned off.",
                    "Furnishing camera collision has been turned on.",
                ]),
            ),
            (
                Switch::YellFilter,
                [
                    "The /yell chat filter is currently disabled.",
                    "The /yell chat filter is currently enabled.",
                ],
                None,
            ),
            (
                Switch::AssistJFilter,
                [
                    "The /AssistJ chat filter is currently disabled.",
                    "The /AssistJ chat filter is currently enabled.",
                ],
                None,
            ),
            (
                Switch::AssistEFilter,
                [
                    "The /AssistE chat filter is currently disabled.",
                    "The /AssistE chat filter is currently enabled.",
                ],
                None,
            ),
            (
                Switch::BlockHelp,
                [
                    "The \"Call for Help\" command is no longer being blocked.",
                    "The \"Call for Help\" command is currently being blocked.",
                ],
                None,
            ),
            (
                Switch::BattleMusicSelfOnly,
                [
                    "Battle music will now play whenever any party member enters battle mode.",
                    "Battle music will now play only when you yourself enter battle mode.",
                ],
                None,
            ),
            (
                Switch::BellSounds,
                [
                    "Bell sounds have been disabled.",
                    "Bell sounds have been enabled.",
                ],
                None,
            ),
            (
                Switch::MuteBgm,
                ["Background music: audible.", "Background music: muted."],
                None,
            ),
            (
                Switch::MuteSfx,
                ["Sound effects: audible.", "Sound effects: muted."],
                None,
            ),
            (
                Switch::JobMasteryDisplay,
                ["Job mastery display (", "Job mastery display ("],
                None,
            ),
        ];
        for (switch, state, set) in observed {
            let grammar = switch.grammar();
            let entries = grammar.state.expect("a worded switch");
            for (value, want) in state.iter().enumerate() {
                let (resource, index) = entries[value];
                let got = text(CommandFeedback::game_message(resource, index));
                assert!(
                    got[0].starts_with(want),
                    "{switch:?} state {value}: {got:?}"
                );
            }
            assert_eq!(set.is_some(), grammar.set.is_some(), "{switch:?}");
            if let (Some(set), Some(entries)) = (set, grammar.set) {
                for (value, want) in set.iter().enumerate() {
                    let (resource, index) = entries[value];
                    let got = text(CommandFeedback::game_message(resource, index));
                    assert_eq!(got[0], *want, "{switch:?} set {value}");
                }
            }
        }
        assert_eq!(
            text(notice(324)),
            ["Job mastery display (\u{2605}) is disabled."]
        );
        assert_eq!(
            text(notice(323)),
            ["Job mastery display (\u{2605}) is enabled."]
        );
        // A line break in an entry starts a second chat line.
        assert_eq!(
            text(notice(232)),
            [
                "Currently unable to target others' pets.",
                " (\"/ignorepet off\" to cancel)"
            ]
        );
        assert_eq!(text(notice(TIMESTAMP_OFF)), ["Timestamp off"]);
        assert_eq!(text(notice(TIMESTAMP_MINUTES)), ["Timestamp on (minutes)"]);
        assert_eq!(text(notice(TIMESTAMP_SECONDS)), ["Timestamp on (seconds)"]);
        assert_eq!(
            text(notice(LAYOUT_CONTROL_REPORT[0])),
            ["Layout control style is currently set to type 1."]
        );
        let numbered = |index, number| {
            CommandFeedback::numbered_message(MessageResource::Notices, index, number)
        };
        assert_eq!(
            text(numbered(SUBTARGET_STEP_SET, 5)),
            ["Subtarget movement increment has been set to 5."]
        );
        assert_eq!(
            text(numbered(SUBTARGET_STEP_REPORT, 100)),
            ["Current subtarget movement increment: 100."]
        );
    }

    #[test]
    fn ignorepet_writes_the_cursor_filter() {
        let mut app = app();
        app.init_resource::<SceneState>();
        send(
            &mut app,
            OptionCommand::Switch(Switch::IgnorePets),
            "/ignorepet on",
        );
        assert!(
            app.world()
                .resource::<SceneState>()
                .cursor_ignores
                .other_pets
        );
    }

    #[test]
    fn ignoretrust_writes_the_cursor_filter() {
        let mut app = app();
        app.init_resource::<SceneState>();
        send(
            &mut app,
            OptionCommand::Switch(Switch::IgnoreAlterEgos),
            "/ignoretrust on",
        );
        assert!(
            app.world()
                .resource::<SceneState>()
                .cursor_ignores
                .other_alter_egos
        );
    }

    #[test]
    fn hidetrust_writes_the_hidden_alter_egos() {
        let mut app = app();
        app.init_resource::<SceneState>();
        send(
            &mut app,
            OptionCommand::Switch(Switch::HideAlterEgos),
            "/hidetrust on",
        );
        assert!(
            app.world()
                .resource::<SceneState>()
                .cursor_ignores
                .hidden_alter_egos
        );
    }

    #[test]
    fn battlebgm_writes_the_music_consumer() {
        let mut app = app();
        app.init_resource::<BattleMusicSelfOnly>();
        send(
            &mut app,
            OptionCommand::Switch(Switch::BattleMusicSelfOnly),
            "/battlebgm on",
        );
        assert!(app.world().resource::<BattleMusicSelfOnly>().0);
    }

    #[test]
    fn a_report_leaves_its_consumer_unchanged_for_change_detection() {
        let mut app = app();
        app.insert_resource(AudioMuteState::default());
        app.update();
        app.update();
        let before = app.world().resource_ref::<AudioMuteState>().last_changed();
        send(
            &mut app,
            OptionCommand::Switch(Switch::MuteBgm),
            "/mutebgm zzz",
        );
        let after = app.world().resource_ref::<AudioMuteState>().last_changed();
        assert_eq!(before, after);
    }
}

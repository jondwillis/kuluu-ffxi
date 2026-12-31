//! Presents [`CommandFeedback`] in the chat log.
//!
//! Command handlers say what the player is told as a semantic value; this
//! plugin alone turns that value into chat lines. It owns the install message
//! tables the lines come from, and the chat mode each line takes. Observed
//! wording and modes: docs/command-sweep-20261111.json and
//! docs/command-feedback-observations.json.

use bevy::ecs::message::{MessageCursor, Messages};
use bevy::prelude::*;
use ffxi_dat::menu_text::{ERROR_MESSAGE_FILE_ID, NOTICE_MESSAGE_FILE_ID};
use ffxi_dat::sysmes::{MesBasicDat, SpanKind, SysMesDat, SysMesLine, SysMesParams};
use ffxi_dat::{DatRoot, MenuTextTable};
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::{EventLog, SceneState};
use kuluu_snapshot::{ChatChannel, ChatLine, ChatSpan, ChatSpanKind, ViewerEvent};

use super::command_surface::{
    CommandFeedback, MessageResource, COMMAND_ERROR_CHAT_MODE, COMMAND_ERROR_ECHO_PREFIX,
    COMMAND_ERROR_TEXT, ERROR_MESSAGE_CHAT_MODE, NOTICE_MESSAGE_CHAT_MODE,
};
use super::DatRootRes;

/// Feedback a command produced this frame, in the order it was produced.
#[derive(Message, Debug, Clone)]
pub struct CommandFeedbackEmitted(pub CommandFeedback);

/// The presenter. Order command dispatch before it and chat layout after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandFeedbackSet;

/// The install tables, each opened on first use. A miss is remembered, so an
/// install without a table costs one attempt. The two fixed-mode tables open
/// only on a build whose entry indices were observed; another build keeps
/// their lines unprinted rather than risk a wrong entry.
#[derive(Resource, Default)]
pub struct FeedbackTables {
    system: Option<Option<SysMesDat>>,
    basic: Option<Option<MesBasicDat>>,
    errors: Option<MenuTextTable>,
    notices: Option<MenuTextTable>,
    formats: Option<Option<ffxi_dat::xistring::XiStringTable>>,
    refusals: Option<Option<ffxi_dat::xistring::XiStringTable>>,
    results: Option<Option<ffxi_dat::xistring::XiStringTable>>,
}

/// What fills the slots of one table entry.
#[derive(Clone, Copy, Default)]
struct MessageArgs<'a> {
    target_name: Option<&'a str>,
    number: Option<u32>,
}

impl FeedbackTables {
    fn compose(
        &mut self,
        root: &DatRoot,
        resource: MessageResource,
        index: u16,
        args: MessageArgs,
    ) -> Option<SysMesLine> {
        let params = SysMesParams {
            target_name: args.target_name,
            ..Default::default()
        };
        match resource {
            MessageResource::System => self
                .system
                .get_or_insert_with(|| SysMesDat::open(root))
                .as_ref()?
                .message(usize::from(index), &params),
            MessageResource::Basic => self
                .basic
                .get_or_insert_with(|| MesBasicDat::open(root))
                .as_ref()?
                .message(usize::from(index), &params),
            MessageResource::Errors => fixed_mode_line(
                self.errors
                    .get_or_insert_with(|| {
                        MenuTextTable::open_from_root(root, ERROR_MESSAGE_FILE_ID)
                    })
                    .get(index)?,
                ERROR_MESSAGE_CHAT_MODE,
                args,
            ),
            MessageResource::Notices => fixed_mode_line(
                self.notices
                    .get_or_insert_with(|| {
                        MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID)
                    })
                    .get(index)?,
                NOTICE_MESSAGE_CHAT_MODE,
                args,
            ),
            MessageResource::Formats => {
                use ffxi_dat::xistring::{XiStringTable, FORMAT_TEXT_CLIENTS, FORMAT_TEXT_FILE_ID};
                // The entry indices were measured on these builds only.
                if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
                    return None;
                }
                let table = self
                    .formats
                    .get_or_insert_with(|| XiStringTable::open(root, FORMAT_TEXT_FILE_ID))
                    .as_ref()?;
                let raw = table.raw(usize::from(index))?;
                // An entry with a count test picks its branch by the number.
                let counted = args
                    .number
                    .and_then(|number| ffxi_dat::xistring::count_text(raw, number));
                let text = match (counted, args.target_name) {
                    (Some(text), _) => text,
                    (None, Some(name)) => ffxi_dat::xistring::fill_text_fields(
                        &table.text(usize::from(index))?,
                        &[name],
                    ),
                    (None, None) => table.text(usize::from(index))?,
                };
                fixed_mode_line(&text, NOTICE_MESSAGE_CHAT_MODE, args)
            }
            MessageResource::Refusals => {
                use ffxi_dat::xistring::{
                    XiStringTable, FORMAT_TEXT_CLIENTS, REFUSAL_TEXT_FILE_ID,
                };
                // The entry indices were measured on these builds only.
                if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
                    return None;
                }
                let text = self
                    .refusals
                    .get_or_insert_with(|| XiStringTable::open(root, REFUSAL_TEXT_FILE_ID))
                    .as_ref()?
                    .text(usize::from(index))?;
                fixed_mode_line(&text, ERROR_MESSAGE_CHAT_MODE, args)
            }
            MessageResource::Results => {
                use ffxi_dat::xistring::{
                    XiStringTable, FORMAT_TEXT_CLIENTS, SYNTHESIS_RESULT_FILE_ID,
                };
                // The entry indices were measured on these builds only.
                if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
                    return None;
                }
                let text = self
                    .results
                    .get_or_insert_with(|| XiStringTable::open(root, SYNTHESIS_RESULT_FILE_ID))
                    .as_ref()?
                    .text(usize::from(index))?;
                fixed_mode_line(&text, NOTICE_MESSAGE_CHAT_MODE, args)
            }
        }
    }
}

/// The speaker the client puts before a Moogle's system-message entry.
const MOOGLE_PREFIX: &str = "Moogle : ";

/// The lines of a Moogle's system-message entry, in the entry's chat mode.
fn moogle_lines(tables: &mut FeedbackTables, root: &DatRoot, index: u16) -> Vec<ChatLine> {
    let Some(line) = tables.compose(root, MessageResource::System, index, MessageArgs::default())
    else {
        return Vec::new();
    };
    let mut lines = table_lines(line);
    if let Some(first) = lines.first_mut() {
        first.text.insert_str(0, MOOGLE_PREFIX);
        first.spans.insert(
            0,
            ChatSpan {
                text: MOOGLE_PREFIX.to_string(),
                kind: ChatSpanKind::Text,
            },
        );
    }
    lines
}

/// The routine that a Moogle's entry starts on the house Moogle, for the scheduler
/// that also plays the server's actor routines.
fn moogle_routine(
    feedback: &CommandFeedback,
    tables: &mut FeedbackTables,
    root: Option<&DatRoot>,
    scene: &SceneState,
) -> Option<ViewerEvent> {
    let CommandFeedback::MoogleLine { index } = *feedback else {
        return None;
    };
    let line = tables.compose(
        root?,
        MessageResource::System,
        index,
        MessageArgs::default(),
    )?;
    let moogle = scene.snapshot.house_moogle_id()?;
    Some(ViewerEvent::ActorRoutineStarted {
        actor_id: moogle,
        target_id: moogle,
        key: line.moogle_motion?,
        zone_id: scene.snapshot.zone_id.unwrap_or_default(),
        zone_dat: false,
    })
}

/// The number slot of a fixed-mode table entry.
const NUMBER_SLOT: &str = "%d";

/// One entry of a table whose entries carry no chat mode. A line break in the
/// entry starts a new chat line.
fn fixed_mode_line(text: &str, log_mode: u8, args: MessageArgs) -> Option<SysMesLine> {
    if text.is_empty() {
        return None;
    }
    // A final line break ends the entry; it starts no empty line. The
    // reference printed "Spelling of name is incorrect.\n" as one line.
    let text = text.strip_suffix('\n').unwrap_or(text);
    let text = match args.number {
        Some(number) => text.replacen(NUMBER_SLOT, &number.to_string(), 1),
        None => text.to_owned(),
    };
    Some(SysMesLine {
        log_mode: Some(log_mode),
        lines: text
            .split('\n')
            .map(|line| {
                vec![ffxi_dat::sysmes::Span {
                    text: line.to_owned(),
                    kind: SpanKind::Text,
                }]
            })
            .collect(),
        moogle_motion: None,
    })
}

fn command_error_lines(echo: &str) -> Vec<ChatLine> {
    vec![
        mode_line(
            Some(COMMAND_ERROR_CHAT_MODE),
            format!("{COMMAND_ERROR_ECHO_PREFIX}{echo}"),
        ),
        mode_line(Some(COMMAND_ERROR_CHAT_MODE), COMMAND_ERROR_TEXT.into()),
    ]
}

fn mode_line(log_mode: Option<u8>, text: String) -> ChatLine {
    ChatLine {
        channel: ChatChannel::GameMessage { log_mode },
        text,
        ..Default::default()
    }
}

fn table_lines(line: SysMesLine) -> Vec<ChatLine> {
    let channel = ChatChannel::GameMessage {
        log_mode: line.log_mode,
    };
    line.lines
        .into_iter()
        .map(|spans| ChatLine {
            channel,
            text: spans.iter().map(|s| s.text.as_str()).collect(),
            spans: spans
                .into_iter()
                .map(|s| ChatSpan {
                    text: s.text,
                    kind: match s.kind {
                        SpanKind::Text => ChatSpanKind::Text,
                        SpanKind::Item => ChatSpanKind::Item,
                        SpanKind::KeyItem => ChatSpanKind::KeyItem,
                        SpanKind::Objective => ChatSpanKind::Objective,
                    },
                })
                .collect(),
            ..Default::default()
        })
        .collect()
}

/// The chat lines one feedback value prints. A game message whose table or
/// entry the install does not supply prints nothing.
pub fn chat_lines(
    feedback: CommandFeedback,
    tables: &mut FeedbackTables,
    root: Option<&DatRoot>,
) -> Vec<ChatLine> {
    match feedback {
        CommandFeedback::Silent => Vec::new(),
        CommandFeedback::Unimplemented { feature } => {
            kuluu_session::unimplemented::note(&feature);
            Vec::new()
        }
        CommandFeedback::CommandError { echo } => command_error_lines(&echo),
        CommandFeedback::KeyCommandError | CommandFeedback::SoundedCommandError { echo: None } => {
            vec![mode_line(
                Some(COMMAND_ERROR_CHAT_MODE),
                COMMAND_ERROR_TEXT.into(),
            )]
        }
        CommandFeedback::SoundedCommandError { echo: Some(echo) } => command_error_lines(&echo),
        CommandFeedback::ErrorLineAndCommandError { index, echo } => {
            let error = echo.map_or(CommandFeedback::KeyCommandError, |echo| {
                CommandFeedback::CommandError { echo }
            });
            [
                CommandFeedback::game_message(MessageResource::Errors, index),
                error,
            ]
            .into_iter()
            .flat_map(|part| chat_lines(part, tables, root))
            .collect()
        }
        CommandFeedback::CommandErrorWithCause { cause, echo } => {
            let line = root.and_then(|root| {
                tables.compose(
                    root,
                    MessageResource::Notices,
                    cause,
                    MessageArgs::default(),
                )
            });
            if line.is_none() {
                tracing::warn!(
                    index = cause,
                    "command feedback: no install text for the cause"
                );
            }
            let mut lines = line
                .map(|line| {
                    table_lines(SysMesLine {
                        log_mode: Some(COMMAND_ERROR_CHAT_MODE),
                        ..line
                    })
                })
                .unwrap_or_default();
            lines.extend(command_error_lines(&echo));
            lines
        }
        CommandFeedback::GameMessage {
            resource,
            index,
            target_name,
            number,
        } => {
            let args = MessageArgs {
                target_name: target_name.as_deref(),
                number,
            };
            let line = root.and_then(|root| tables.compose(root, resource, index, args));
            if line.is_none() {
                tracing::warn!(?resource, index, "command feedback: no install text");
            }
            line.map(table_lines).unwrap_or_default()
        }
        CommandFeedback::GameMessages { resource, indices } => indices
            .into_iter()
            .flat_map(|index| {
                chat_lines(CommandFeedback::game_message(resource, index), tables, root)
            })
            .collect(),
        CommandFeedback::GameMessageInMode {
            log_mode,
            resource,
            index,
            target_name,
        } => {
            let args = MessageArgs {
                target_name: target_name.as_deref(),
                number: None,
            };
            let line = root.and_then(|root| tables.compose(root, resource, index, args));
            if line.is_none() {
                tracing::warn!(?resource, index, "command feedback: no install text");
            }
            line.map(|line| {
                table_lines(SysMesLine {
                    log_mode: Some(log_mode),
                    ..line
                })
            })
            .unwrap_or_default()
        }
        CommandFeedback::MoogleLine { index } => root
            .map(|root| moogle_lines(tables, root, index))
            .unwrap_or_default(),
        CommandFeedback::ModeLine { log_mode, text } => vec![mode_line(Some(log_mode), text)],
        CommandFeedback::ModeLines { log_mode, lines } => lines
            .into_iter()
            .map(|text| mode_line(Some(log_mode), text))
            .collect(),
        CommandFeedback::Echo(text) => vec![ChatLine {
            channel: ChatChannel::Echo,
            text,
            ..Default::default()
        }],
        CommandFeedback::ExtensionText(text) => text
            .split('\n')
            .map(|line| kuluu_render::snapshot::system_chat_line(line.to_owned()))
            .collect(),
    }
}

/// "That command cannot be used outside of your Mog House." A point window prints it for a row
/// that spends points.
const OUTSIDE_MOG_HOUSE: u16 = 178;

/// Whether the reference plays the error sound with this line.
///
/// The reference prints a line without a sound. Only the window that refuses a row plays the
/// error sound, so a refusal of a typed command is silent. All the windows that print
/// [`OUTSIDE_MOG_HOUSE`] play it, and so do `/layout` and `/remodel` while the house is open
/// (docs/charts/audio-system-sound-triggers.md).
fn sounds_as_an_error(feedback: &CommandFeedback) -> bool {
    matches!(
        feedback,
        CommandFeedback::GameMessage {
            resource: MessageResource::Errors,
            index: OUTSIDE_MOG_HOUSE,
            ..
        } | CommandFeedback::SoundedCommandError { .. }
    )
}

/// Plays the error sound with a line that has one, unless the window that refused already did.
fn sound_refused_rows(
    mut emitted: MessageReader<CommandFeedbackEmitted>,
    table: Option<Res<SystemSfxTable>>,
    sfx: Option<ResMut<Messages<SfxEvent>>>,
    mut heard: Local<MessageCursor<SfxEvent>>,
) {
    let refused = emitted
        .read()
        .filter(|CommandFeedbackEmitted(feedback)| sounds_as_an_error(feedback))
        .count()
        > 0;
    let (Some(mut sfx), Some(error)) = (sfx, table.and_then(|table| table.ui_menu_error)) else {
        return;
    };
    let sounded = heard
        .read(&sfx)
        .filter(|event| event.se_id == error)
        .count()
        > 0;
    if refused && !sounded {
        sfx.write(SfxEvent::new(error));
        heard.clear(&sfx);
    }
}

fn present_command_feedback(
    mut emitted: MessageReader<CommandFeedbackEmitted>,
    mut tables: ResMut<FeedbackTables>,
    dat_root: Option<Res<DatRootRes>>,
    mut scene_state: ResMut<SceneState>,
    mut events: Option<ResMut<EventLog>>,
) {
    // A reloaded install replaces the tables.
    if dat_root.as_ref().is_some_and(|root| root.is_changed()) {
        *tables = FeedbackTables::default();
    }
    let root = dat_root.as_ref().and_then(|root| root.0.as_deref());
    for CommandFeedbackEmitted(feedback) in emitted.read() {
        for line in chat_lines(feedback.clone(), &mut tables, root) {
            scene_state.push_local_toast(line);
        }
        let motion = moogle_routine(feedback, &mut tables, root, &scene_state);
        if let (Some(motion), Some(events)) = (motion, events.as_mut()) {
            events.push(motion);
        }
    }
}

/// Owns command feedback presentation. Without it, commands still act and
/// their feedback is dropped.
pub struct CommandFeedbackPlugin;

impl Plugin for CommandFeedbackPlugin {
    fn build(&self, app: &mut App) {
        // The no-map line prints through this presenter, so it joins it.
        app.add_plugins((
            super::map_ownership_notice::MapOwnershipNoticePlugin,
            super::lift_map_refusal::LiftMapRefusalPlugin,
            super::conquest_area_notice::ConquestAreaNoticePlugin,
        ))
        .add_message::<CommandFeedbackEmitted>()
        .init_resource::<FeedbackTables>()
        .add_systems(
            Update,
            (
                present_command_feedback.run_if(resource_exists::<SceneState>),
                sound_refused_rows,
            )
                .in_set(CommandFeedbackSet),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::command_surface::{
        basic_message, error_message, notice_message, system_message,
    };

    fn texts(lines: &[ChatLine]) -> Vec<(Option<u8>, &str)> {
        lines
            .iter()
            .map(|line| {
                let mode = match line.channel {
                    ChatChannel::GameMessage { log_mode } => log_mode,
                    _ => None,
                };
                (mode, line.text.as_str())
            })
            .collect()
    }

    /// A command or menu row Kuluu lacks reads as nothing to the player and
    /// is named in the log exactly once.
    #[test]
    fn an_unimplemented_feature_prints_nothing_and_is_named_once() {
        let feature = "command-feedback-test-feature";
        let first = || CommandFeedback::Unimplemented {
            feature: feature.into(),
        };
        assert!(chat_lines(first(), &mut FeedbackTables::default(), None).is_empty());
        assert!(
            !kuluu_session::unimplemented::note(feature),
            "the first feedback already logged the feature"
        );
        assert!(chat_lines(first(), &mut FeedbackTables::default(), None).is_empty());
    }

    #[test]
    fn the_installed_storage_entry_reads_as_the_moogles_line() {
        let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
            return;
        };
        let root = DatRoot::open(dir).expect("install");
        let lines = chat_lines(
            CommandFeedback::MoogleLine {
                index: system_message::MOOGLE_LOOK_AFTER_ITEMS,
            },
            &mut FeedbackTables::default(),
            Some(&root),
        );
        assert_eq!(
            texts(&lines),
            [(Some(141), "Moogle : I'll look after your items, kupo!")]
        );
    }

    /// The motion needs a Moogle to play it.
    #[test]
    fn the_installed_storage_entry_moves_the_house_moogle() {
        const MOOGLE: u32 = 0x010E_608D;
        let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
            return;
        };
        let root = DatRoot::open(dir).expect("install");
        let mut tables = FeedbackTables::default();
        let mut scene = SceneState::default();
        let feedback = CommandFeedback::MoogleLine {
            index: system_message::MOOGLE_LOOK_AFTER_ITEMS,
        };
        let mut routine =
            |scene: &SceneState| moogle_routine(&feedback, &mut tables, Some(&root), scene);
        assert!(routine(&scene).is_none());
        scene.snapshot.entities.push(
            serde_json::from_value(serde_json::json!({
                "id": MOOGLE, "act_index": 141, "kind": "npc", "name": "Moogle",
                "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
                "bt_target_id": 0
            }))
            .expect("a minimal NPC entity"),
        );
        assert!(matches!(
            routine(&scene),
            Some(ViewerEvent::ActorRoutineStarted {
                actor_id: MOOGLE,
                target_id: MOOGLE,
                key: [b'e', b'x', b'p', b'0'],
                ..
            })
        ));
    }

    #[test]
    fn a_command_error_echoes_the_typed_line_then_states_the_error() {
        let lines = chat_lines(
            CommandFeedback::CommandError {
                echo: "/item  Zzzqq  <me>".into(),
            },
            &mut FeedbackTables::default(),
            None,
        );
        assert_eq!(
            texts(&lines),
            [
                (Some(157), ">> /item  Zzzqq  <me>"),
                (Some(157), "...A command error occurred."),
            ]
        );
    }

    #[test]
    fn silence_prints_nothing_and_extension_text_is_a_system_line_per_row() {
        let mut tables = FeedbackTables::default();
        assert!(chat_lines(CommandFeedback::Silent, &mut tables, None).is_empty());
        let lines = chat_lines(
            CommandFeedback::ExtensionText("one\ntwo".into()),
            &mut tables,
            None,
        );
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.channel == ChatChannel::System));
        assert_eq!(lines[1].text, "two");
    }

    #[test]
    fn a_command_error_with_a_cause_prints_the_cause_in_the_error_mode_first() {
        let error = |root: Option<&DatRoot>| {
            chat_lines(
                CommandFeedback::CommandErrorWithCause {
                    cause: notice_message::NAME_SPELLING,
                    echo: "/pcmd kick".into(),
                },
                &mut FeedbackTables::default(),
                root,
            )
        };
        // Without an install only the command error remains.
        assert_eq!(
            texts(&error(None)),
            [
                (Some(157), ">> /pcmd kick"),
                (Some(157), "...A command error occurred."),
            ]
        );
        let Some(root) = ffxi_dat::archive::open_test_install()
            .filter(|root| ffxi_dat::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()))
        else {
            eprintln!("skipping the install half: the test install is not a qualified build");
            return;
        };
        // The entry ends with a line break, which starts no empty line.
        assert_eq!(
            texts(&error(Some(&root))),
            [
                (Some(157), "Spelling of name is incorrect."),
                (Some(157), ">> /pcmd kick"),
                (Some(157), "...A command error occurred."),
            ]
        );
    }

    #[test]
    fn game_messages_print_each_entry_in_order() {
        let Some(root) = ffxi_dat::archive::open_test_install()
            .filter(|root| ffxi_dat::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()))
        else {
            eprintln!("skipping: the test install is not a qualified build");
            return;
        };
        let lines = chat_lines(
            CommandFeedback::GameMessages {
                resource: MessageResource::Errors,
                indices: vec![
                    error_message::SUB_WEAPON_NEEDS_DUAL_WIELD,
                    error_message::EQUIPMENT_UNCHANGED,
                ],
            },
            &mut FeedbackTables::default(),
            Some(&root),
        );
        // The reference printed both lines in mode 123 (m04).
        assert_eq!(
            texts(&lines),
            [
                (
                    Some(123),
                    "You need the Dual Wield ability to equip that as a sub-weapon."
                ),
                (Some(123), "You were unable to change your equipped items."),
            ]
        );
    }

    #[test]
    fn a_game_message_without_an_install_prints_nothing() {
        let lines = chat_lines(
            CommandFeedback::game_message(MessageResource::Errors, error_message::WHILE_SITTING),
            &mut FeedbackTables::default(),
            None,
        );
        assert!(lines.is_empty());
    }

    #[test]
    fn the_presenter_writes_emitted_feedback_to_the_chat_log_in_order() {
        let mut app = App::new();
        app.insert_resource(SceneState::default())
            .add_plugins(CommandFeedbackPlugin);
        app.world_mut()
            .write_message(CommandFeedbackEmitted(CommandFeedback::CommandError {
                echo: "/tell".into(),
            }));
        app.world_mut()
            .write_message(CommandFeedbackEmitted(CommandFeedback::Silent));
        app.update();
        let scene = app.world().resource::<SceneState>();
        let got: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(got, [">> /tell", "...A command error occurred."]);
    }

    #[test]
    fn the_sounded_command_error_prints_the_lines_of_the_silent_one() {
        let print = |feedback| {
            chat_lines(feedback, &mut FeedbackTables::default(), None)
                .into_iter()
                .map(|line| line.text)
                .collect::<Vec<_>>()
        };
        let echo = || "/layout".to_string();
        let typed = print(CommandFeedback::CommandError { echo: echo() });
        assert_eq!(typed, [">> /layout", "...A command error occurred."]);
        assert_eq!(
            print(CommandFeedback::SoundedCommandError { echo: Some(echo()) }),
            typed
        );
        assert_eq!(
            print(CommandFeedback::SoundedCommandError { echo: None }),
            typed[1..]
        );
        let after_line = |echo| CommandFeedback::ErrorLineAndCommandError {
            index: error_message::ANOTHER_MOG_HOUSE,
            echo,
        };
        assert!(print(after_line(Some(echo()))).ends_with(&typed));
        assert!(print(after_line(None)).ends_with(&typed[1..]));
    }

    #[test]
    fn a_refused_row_plays_the_error_sound_once_and_a_refused_command_none() {
        let error_line = |index| CommandFeedback::game_message(MessageResource::Errors, index);
        let mut app = App::new();
        app.insert_resource(SystemSfxTable::reference_baseline())
            .add_message::<SfxEvent>()
            .add_plugins(CommandFeedbackPlugin);
        let mut play = |feedback: CommandFeedback, own_sound: Option<u32>| -> Vec<u32> {
            app.world_mut()
                .write_message(CommandFeedbackEmitted(feedback));
            if let Some(se_id) = own_sound {
                app.world_mut().write_message(SfxEvent::new(se_id));
            }
            app.update();
            app.world_mut()
                .resource_mut::<Messages<SfxEvent>>()
                .drain()
                .map(|event| event.se_id)
                .collect()
        };
        assert_eq!(play(error_line(OUTSIDE_MOG_HOUSE), None), [4]);
        assert_eq!(play(error_line(OUTSIDE_MOG_HOUSE), Some(4)), [4]);
        assert_eq!(play(error_line(OUTSIDE_MOG_HOUSE), Some(1)), [1, 4]);
        for echo in [Some("/layout".to_string()), None] {
            assert_eq!(
                play(CommandFeedback::SoundedCommandError { echo }, None),
                [4]
            );
        }
        for typed in [
            error_line(error_message::CLOSE_OPEN_WINDOW),
            error_line(error_message::ANOTHER_MOG_HOUSE),
            CommandFeedback::CommandError {
                echo: "/tell".into(),
            },
            CommandFeedback::ErrorLineAndCommandError {
                index: error_message::ANOTHER_MOG_HOUSE,
                echo: Some("/layout".into()),
            },
            CommandFeedback::Silent,
        ] {
            assert!(play(typed.clone(), None).is_empty(), "{typed:?}");
        }
    }

    #[test]
    fn the_install_words_the_no_map_line_as_observed() {
        let Some(root) = ffxi_dat::archive::open_test_install().filter(|root| {
            ffxi_dat::xistring::FORMAT_TEXT_CLIENTS.contains(&root.profile().name())
        }) else {
            eprintln!("skipping: the test install is not a measured build");
            return;
        };
        let lines = chat_lines(
            CommandFeedback::GameMessage {
                resource: MessageResource::Formats,
                index: ffxi_dat::xistring::format_text::NO_MAP_LINE as u16,
                target_name: Some("Garlaige Citadel".into()),
                number: None,
            },
            &mut FeedbackTables::default(),
            Some(&root),
        );
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].text,
            "You do not possess a map of Garlaige Citadel."
        );
        assert_eq!(
            lines[0].channel,
            ChatChannel::GameMessage {
                log_mode: Some(121)
            }
        );
    }

    /// The player search line, in mode 121 like the reference's, with the
    /// one-person branch for a single result.
    #[test]
    fn the_install_words_the_search_result_lines_as_observed() {
        use ffxi_dat::xistring::format_text;
        let Some(root) = ffxi_dat::archive::open_test_install().filter(|root| {
            ffxi_dat::xistring::FORMAT_TEXT_CLIENTS.contains(&root.profile().name())
        }) else {
            eprintln!("skipping: the test install is not a measured build");
            return;
        };
        let mut tables = FeedbackTables::default();
        let mut line = |index: usize, count| {
            chat_lines(
                CommandFeedback::numbered_message(MessageResource::Formats, index as u16, count),
                &mut tables,
                Some(&root),
            )
        };
        let one = line(format_text::SEARCH_RESULT_AREA, 1);
        assert_eq!(
            texts(&one),
            [(
                Some(121),
                "Search result: Only one person found in this area."
            )]
        );
        let two = line(format_text::SEARCH_RESULT_AREA, 2);
        assert_eq!(
            texts(&two)[0].1,
            "Search result: 2 people found in this area."
        );
        let world = line(format_text::SEARCH_RESULT_WORLD, 4);
        assert_eq!(
            texts(&world)[0].1,
            "Search result: 4 people found in all known areas."
        );
    }

    /// Reads a qualified install when the test environment selects one. The
    /// indices are build facts, so the wording is checked against the table.
    #[test]
    fn the_install_tables_word_each_indexed_message_as_observed() {
        let Some(root) = ffxi_dat::archive::open_test_install()
            .filter(|root| ffxi_dat::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()))
        else {
            eprintln!("skipping: the test install is not a qualified build");
            return;
        };
        let mut tables = FeedbackTables::default();
        let mut line = |resource, index, target_name: Option<&str>| {
            let lines = chat_lines(
                CommandFeedback::GameMessage {
                    resource,
                    index,
                    target_name: target_name.map(str::to_owned),
                    number: None,
                },
                &mut tables,
                Some(&root),
            );
            lines
                .iter()
                .map(|l| {
                    let mode = match l.channel {
                        ChatChannel::GameMessage { log_mode } => log_mode,
                        _ => None,
                    };
                    (mode, l.text.clone())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            line(
                MessageResource::Errors,
                error_message::WHILE_CHANGING_LAYOUT,
                None
            ),
            [(
                Some(123),
                "You cannot use that command while changing the layout of your room.".to_owned()
            )]
        );
        assert_eq!(
            line(MessageResource::Errors, error_message::WHILE_HEALING, None),
            [(
                Some(123),
                "You cannot use that command while healing.".to_owned()
            )]
        );
        assert_eq!(
            line(
                MessageResource::Errors,
                error_message::ONLY_DURING_BATTLE,
                None
            ),
            [(
                Some(123),
                "You can only use that command during battle.".to_owned()
            )]
        );
        assert_eq!(
            line(MessageResource::Errors, error_message::WHILE_SITTING, None),
            [(
                Some(123),
                "You cannot perform that action while sitting.".to_owned()
            )]
        );
        let too_far = line(
            MessageResource::Basic,
            basic_message::TOO_FAR_AWAY,
            Some("Bao Bat"),
        );
        assert_eq!(too_far.len(), 1);
        assert!(
            too_far[0].1.ends_with("Bao Bat is too far away."),
            "{too_far:?}"
        );
        let claimed = line(MessageResource::Basic, basic_message::ALREADY_CLAIMED, None);
        let claimed: Vec<&str> = claimed.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(
            claimed,
            ["Cannot attack.", "Your target is already claimed."]
        );
    }
}

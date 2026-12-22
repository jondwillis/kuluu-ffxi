use bevy::prelude::{App, IntoScheduleConfigs, Local, MessageWriter, Plugin, Res, Update};
use kuluu_render::hud::item_preparation::LocalItemPreparationInput;
use kuluu_render::hud::preparation_gauge::{PreparationGaugeSet, PreparationScope};
use kuluu_render::{hud::trade::within_trade_range, input_mode::SubTargetAction};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{status_type, EntityKind};

use super::{
    command_error, resolve_command_target, split_command_args, Command, CommandSet,
    SlashCommandRegistry, SlashCtx, SlashOutcome, TargetArg,
};

pub(super) const COMMANDS: &[Command] = &[Command {
    names: &["item"],
    set: CommandSet::Retail,
    usage: "<name> <target>",
    summary: "use an owned item",
    handler: parse_item,
}];

/// The ranged position in the snapshot's equipment slots.
const RANGED_EQUIP_SLOT: usize = 2;

pub(super) const NUMERIC_ITEM_COMMAND: Command = Command {
    names: &["useitem"],
    set: CommandSet::Dev,
    usage: "<container> <slot> [item id] [target]",
    summary: "use an inventory slot directly",
    handler: |ctx| parse_numeric_item(ctx, &split_command_args(ctx.rest)),
};

pub struct ItemActionDispatchPlugin;

impl Plugin for ItemActionDispatchPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>()
            .init_resource::<ItemSubmissionBoundary>()
            .add_message::<LocalItemPreparationInput>()
            .add_systems(
                Update,
                publish_item_preparation.before(PreparationGaugeSet::Publish),
            );
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Item actions", COMMANDS)
            .expect("the item command must have one owner");
    }
}

fn parse_item(ctx: &SlashCtx) -> SlashOutcome {
    if let Some(refusal) = super::refuse_under_costume(ctx) {
        return refusal;
    }
    let parts = split_command_args(ctx.rest);
    if parts.first().is_some_and(|word| word.parse::<u8>().is_ok()) {
        return parse_numeric_item(ctx, &parts);
    }
    let ([name, target @ ..], Some(gear)) = (parts.as_slice(), ctx.facts.gear) else {
        return command_error(ctx);
    };
    let Ok(TargetArg::Resolved((target_id, target_index), used)) =
        resolve_command_target(target, ctx)
    else {
        return command_error(ctx);
    };
    if used != target.len() || target_index == 0 {
        return command_error(ctx);
    }
    let Some(item) = gear.inventory.iter().find(|item| {
        item.index != 0
            && item.item_no != 0
            && item.quantity != 0
            && (gear.item_names)(item.item_no)
                .iter()
                .any(|held| held.eq_ignore_ascii_case(name))
    }) else {
        return command_error(ctx);
    };
    // The reference used the Soultrapper in the ranged slot on a monster
    // (docs/solo-combat-paired-observations-20261128.json cases n01, n02).
    let ranged = gear.equipped.get(RANGED_EQUIP_SLOT).copied().flatten();
    let equipped_ranged = ranged
        .is_some_and(|slot| slot.container == item.container && slot.container_index == item.index);
    if Some(target_id) != ctx.self_char_id && !equipped_ranged {
        // The standard general-item DAT range uses the reference's offer branch.
        // Other descriptor families can carry an ordinary-use action.
        if item.container != 0 || !(1..0x1000).contains(&item.item_no) {
            return command_error(ctx);
        }
        let Some(npc) = ctx.entities.iter().find(|entity| {
            entity.id == target_id
                && entity.act_index == target_index
                && entity.kind == EntityKind::Npc
                && !entity.char_flags.monster
                && entity.status != status_type::DISAPPEAR
        }) else {
            return command_error(ctx);
        };
        if !within_trade_range(ctx.self_pos, npc.pos) {
            return command_error(ctx);
        }
        return SlashOutcome::Command(AgentCommand::NpcTrade {
            target_id,
            target_index,
            offer: vec![(item.index, 1)],
        });
    }
    SlashOutcome::Command(AgentCommand::UseItem {
        container: item.container,
        slot: item.index,
        item_no: u32::from(item.item_no),
        target_id,
        target_index,
    })
}

fn parse_numeric_item(ctx: &SlashCtx, parts: &[String]) -> SlashOutcome {
    let (Some(Ok(container)), Some(Ok(slot))) = (
        parts.first().map(|word| word.parse::<u8>()),
        parts.get(1).map(|word| word.parse::<u8>()),
    ) else {
        return command_error(ctx);
    };
    let Ok(item_no) = parts.get(2).map_or(Ok(0), |word| word.parse::<u32>()) else {
        return command_error(ctx);
    };
    match resolve_command_target(&parts[3.min(parts.len())..], ctx) {
        Ok(TargetArg::Resolved((target_id, target_index), _)) => {
            SlashOutcome::Command(AgentCommand::UseItem {
                container,
                slot,
                item_no,
                target_id,
                target_index,
            })
        }
        Ok(TargetArg::Picker { narrow, .. }) => SlashOutcome::OpenSubTarget {
            action: SubTargetAction::Item {
                container,
                index: slot,
                item_no: u16::try_from(item_no).unwrap_or(u16::MAX),
            },
            narrow,
        },
        Err(_) => command_error(ctx),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ItemUseRequest {
    pub container: u8,
    pub slot: u8,
    pub item_no: u32,
    pub target_id: u32,
    pub target_index: u16,
}

impl From<ItemUseRequest> for AgentCommand {
    fn from(request: ItemUseRequest) -> Self {
        Self::UseItem {
            container: request.container,
            slot: request.slot,
            item_no: request.item_no,
            target_id: request.target_id,
            target_index: request.target_index,
        }
    }
}

/// Synchronous item submission, owned by the item action plugin.
///
/// Each request the channel accepts is also kept until
/// [`publish_item_preparation`] turns it into a local item preparation, so
/// the Casting Time pane starts on submission as the reference's did, before
/// any server receipt.
#[derive(bevy::prelude::Resource, Default)]
pub(crate) struct ItemSubmissionBoundary {
    sent: std::sync::Mutex<Vec<ItemUseRequest>>,
}

impl ItemSubmissionBoundary {
    /// Publishes the attempt before transport, including rejected channel sends.
    /// The hook does not establish item eligibility or server acceptance.
    pub fn submit(
        &self,
        sender: &tokio::sync::mpsc::Sender<AgentCommand>,
        request: ItemUseRequest,
        before_submit: impl FnOnce(&ItemUseRequest),
    ) -> Result<(), tokio::sync::mpsc::error::TrySendError<AgentCommand>> {
        before_submit(&request);
        sender.try_send(request.into())?;
        if let Ok(mut sent) = self.sent.lock() {
            sent.push(request);
        }
        Ok(())
    }

    /// The requests sent since the last call, oldest first.
    fn take_sent(&self) -> Vec<ItemUseRequest> {
        self.sent
            .lock()
            .map(|mut sent| std::mem::take(&mut *sent))
            .unwrap_or_default()
    }
}

/// Publishes each sent item request as a local item preparation in the
/// current preparation scope. Without a scope the requests are dropped:
/// no gauge can show outside a zone.
fn publish_item_preparation(
    boundary: Option<Res<ItemSubmissionBoundary>>,
    scope: Option<Res<PreparationScope>>,
    mut ordinal: Local<u64>,
    mut out: MessageWriter<LocalItemPreparationInput>,
) {
    let Some(boundary) = boundary else {
        return;
    };
    let sent = boundary.take_sent();
    let Some(scope) = scope.and_then(|scope| scope.0) else {
        return;
    };
    for request in sent {
        *ordinal += 1;
        out.write(LocalItemPreparationInput {
            scope,
            ordinal: *ordinal,
            item_no: u16::try_from(request.item_no).unwrap_or(u16::MAX),
            target_id: request.target_id,
        });
    }
}

#[cfg(test)]
mod submission_boundary_tests {
    use super::*;
    use bevy::prelude::App;
    use tokio::sync::mpsc::{channel, error::TrySendError};

    fn request() -> ItemUseRequest {
        ItemUseRequest {
            container: 8,
            slot: 5,
            item_no: 4112,
            target_id: 0x1234,
            target_index: 42,
        }
    }

    fn assert_item(command: AgentCommand) {
        assert!(matches!(
            command,
            AgentCommand::UseItem {
                container: 8,
                slot: 5,
                item_no: 4112,
                target_id: 0x1234,
                target_index: 42
            }
        ));
    }

    #[test]
    fn submission_preserves_item_and_target_and_returns_immediately() {
        let (tx, mut rx) = channel(2);
        let boundary = ItemSubmissionBoundary::default();
        assert!(boundary.submit(&tx, request(), |_| {}).is_ok());
        assert_item(rx.try_recv().unwrap());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn full_and_closed_channels_return_the_unsent_request() {
        let (tx, rx) = channel(1);
        let boundary = ItemSubmissionBoundary::default();
        boundary.submit(&tx, request(), |_| {}).unwrap();
        match boundary.submit(&tx, request(), |_| {}) {
            Err(TrySendError::Full(command)) => assert_item(command),
            result => panic!("expected full channel: {result:?}"),
        }
        drop(rx);
        match boundary.submit(&tx, request(), |_| {}) {
            Err(TrySendError::Closed(command)) => assert_item(command),
            result => panic!("expected closed channel: {result:?}"),
        }
    }

    #[test]
    fn semantic_hook_precedes_transport_and_observes_failed_attempts() {
        let (tx, mut rx) = channel(1);
        let boundary = ItemSubmissionBoundary::default();
        let mut calls = Vec::new();
        boundary
            .submit(&tx, request(), |item| {
                assert_eq!(tx.capacity(), 1);
                calls.push(*item);
            })
            .unwrap();
        assert_item(rx.try_recv().unwrap());
        assert_eq!(calls, [request()]);
        tx.try_send(AgentCommand::Cancel).unwrap();
        assert!(matches!(
            boundary.submit(&tx, request(), |item| calls.push(*item)),
            Err(TrySendError::Full(_))
        ));
        drop(rx);
        assert!(matches!(
            boundary.submit(&tx, request(), |item| calls.push(*item)),
            Err(TrySendError::Closed(_))
        ));
        assert_eq!(calls, [request(); 3]);
    }

    #[test]
    fn only_sent_requests_become_local_preparations_in_scope() {
        use bevy::prelude::Messages;
        let mut app = App::new();
        app.add_plugins(ItemActionDispatchPlugin);
        let (tx, _rx) = channel(1);
        let boundary = app.world().resource::<ItemSubmissionBoundary>();
        boundary.submit(&tx, request(), |_| {}).unwrap();
        assert!(boundary.submit(&tx, request(), |_| {}).is_err(), "full");
        app.update();
        assert!(
            app.world()
                .resource::<Messages<LocalItemPreparationInput>>()
                .is_empty(),
            "no scope publishes nothing"
        );
        app.insert_resource(PreparationScope(Some(4)));
        let (tx, _rx) = channel(1);
        app.world()
            .resource::<ItemSubmissionBoundary>()
            .submit(&tx, request(), |_| {})
            .unwrap();
        app.update();
        let published: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<LocalItemPreparationInput>>()
            .drain()
            .collect();
        assert_eq!(published.len(), 1);
        assert_eq!(
            (
                published[0].scope,
                published[0].item_no,
                published[0].target_id
            ),
            (4, 4112, 0x1234)
        );
    }

    #[test]
    fn plugin_owns_boundary_and_omission_keeps_it_absent() {
        let mut app = App::new();
        assert!(!app.world().contains_resource::<ItemSubmissionBoundary>());
        app.add_plugins(ItemActionDispatchPlugin);
        assert!(app.world().contains_resource::<ItemSubmissionBoundary>());
    }
}

impl TryFrom<AgentCommand> for ItemUseRequest {
    type Error = AgentCommand;

    fn try_from(command: AgentCommand) -> Result<Self, Self::Error> {
        match command {
            AgentCommand::UseItem {
                container,
                slot,
                item_no,
                target_id,
                target_index,
            } => Ok(Self {
                container,
                slot,
                item_no,
                target_id,
                target_index,
            }),
            other => Err(other),
        }
    }
}

#[derive(Debug)]
pub(crate) enum SubmissionError {
    ItemOwnerUnavailable,
    Channel(tokio::sync::mpsc::error::TrySendError<AgentCommand>),
}

impl std::fmt::Display for SubmissionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ItemOwnerUnavailable => formatter.write_str("item action owner unavailable"),
            Self::Channel(error) => std::fmt::Display::fmt(error, formatter),
        }
    }
}

pub(crate) fn submit_action(
    boundary: Option<&ItemSubmissionBoundary>,
    sender: &tokio::sync::mpsc::Sender<AgentCommand>,
    command: AgentCommand,
    before_item_submit: impl FnOnce(&ItemUseRequest),
) -> Result<(), SubmissionError> {
    match (boundary, ItemUseRequest::try_from(command)) {
        (Some(boundary), Ok(item)) => boundary
            .submit(sender, item, before_item_submit)
            .map_err(SubmissionError::Channel),
        (None, Ok(_)) => Err(SubmissionError::ItemOwnerUnavailable),
        (_, Err(other)) => sender.try_send(other).map_err(SubmissionError::Channel),
    }
}

#[cfg(test)]
mod submission_route_tests {
    use super::*;
    use tokio::sync::mpsc::channel;

    #[test]
    fn omission_rejects_item_and_preserves_other_commands() {
        let (tx, mut rx) = channel(2);
        let item = AgentCommand::UseItem {
            container: 0,
            slot: 5,
            item_no: 4112,
            target_id: 7,
            target_index: 1024,
        };
        assert!(matches!(
            submit_action(None, &tx, item, |_| panic!(
                "omitted item owner must not publish"
            )),
            Err(SubmissionError::ItemOwnerUnavailable)
        ));
        assert!(rx.try_recv().is_err());
        submit_action(None, &tx, AgentCommand::Cancel, |_| {
            panic!("unrelated commands must not publish")
        })
        .unwrap();
        assert!(matches!(rx.try_recv().unwrap(), AgentCommand::Cancel));
        assert!(rx.try_recv().is_err());
    }
}

use bevy::prelude::{App, Plugin};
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
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Item actions", COMMANDS)
            .expect("the item command must have one owner");
    }
}

fn parse_item(ctx: &SlashCtx) -> SlashOutcome {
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
                .any(|held| held == name)
    }) else {
        return command_error(ctx);
    };
    if Some(target_id) != ctx.self_char_id {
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

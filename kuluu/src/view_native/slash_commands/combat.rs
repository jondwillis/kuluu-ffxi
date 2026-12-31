//! The `Combat & Targeting` slash commands, registered by [`CombatCommandsPlugin`].

use bevy::prelude::{App, Plugin};

use super::*;

pub(crate) const COMBAT_COMMANDS: &[Command] = &[
    Command {
        names: &["attack"],
        set: CommandSet::Retail,
        usage: "[on|off|name]",
        summary: "engage, switch targets, or disengage",
        handler: |c| refuse_with_sub_target(c).unwrap_or_else(|| parse_attack(c)),
    },
    // The install's command table has no such word, so it is Kuluu's.
    Command {
        names: &["attackoff"],
        set: CommandSet::Retail,
        usage: "",
        summary: "one-shot attack-off packet on current target",
        handler: |c| match c.current_target {
            Some(id) => match c.entities.iter().find(|e| e.id == id) {
                Some(ent) => SlashOutcome::Command(AgentCommand::Action {
                    target_id: ent.id,
                    target_index: ent.act_index,
                    kind: ActionKind::AttackOff,
                }),
                None => SILENT,
            },
            None => SILENT,
        },
    },
    Command {
        names: &["dig"],
        set: CommandSet::Retail,
        usage: "",
        summary: "chocobo dig at current position (must be mounted on a chocobo)",
        handler: |c| {
            use crate::view_native::dig_gate::{dig_gate, DigGate};
            match c.facts.dig.map(|dig| dig_gate(c.facts.in_mog_house, dig)) {
                Some(DigGate::Silent) => return SILENT,
                Some(DigGate::Refused) => {
                    return SlashOutcome::Feedback(CommandFeedback::ModeLine {
                        log_mode: 123,
                        text: "You cannot dig here.".into(),
                    });
                }
                Some(DigGate::Send) | None => {}
            }
            let self_id = c.self_char_id.unwrap_or(0);
            let self_index = c
                .entities
                .iter()
                .find(|e| e.id == self_id)
                .map(|e| e.act_index)
                .unwrap_or(0);
            SlashOutcome::Command(AgentCommand::Action {
                target_id: self_id,
                target_index: self_index,
                kind: ActionKind::ChocoboDig,
            })
        },
    },
    Command {
        names: &["assist"],
        set: CommandSet::Retail,
        usage: "[name]",
        summary: "assist target (inherit their target)",
        handler: |c| match resolve_action_target(c.rest, c.entities, c.self_pos, c.current_target) {
            Some((id, idx)) => SlashOutcome::Command(AgentCommand::Action {
                target_id: id,
                target_index: idx,
                kind: ActionKind::Assist,
            }),
            None => SILENT,
        },
    },
    Command {
        names: &["target"],
        set: CommandSet::Retail,
        usage: "[name]",
        summary: "set or clear current target",
        handler: |c| {
            if c.rest.is_empty() {
                SlashOutcome::SetTarget(None)
            } else if c.rest.eq_ignore_ascii_case("<stnpc>")
                && (c.facts.attack_stance || c.battle_target.is_some())
            {
                // Engaged, the reference starts the sub-target cursor; Tab cycles the
                // other mobs and Escape returns to the battle target (kuluu-next-uttd).
                SlashOutcome::OpenSubTarget {
                    action: kuluu_render::input_mode::SubTargetAction::TypedAttack,
                    narrow: Some(STNPC_FLAGS),
                }
            } else if let Some(narrow) = sub_target_token(c.rest) {
                // The pick becomes the main target
                // (docs/scorecard-unverified-rows-implement-084c-w540-20261225.json).
                match c.facts.sub_target_pick {
                    Some(id) => SlashOutcome::SetTarget(Some(id)),
                    None => SlashOutcome::HoldForSubTarget { narrow },
                }
            } else if c.rest.starts_with(TARGET_TOKEN_OPEN) && c.rest.ends_with(TARGET_TOKEN_CLOSE)
            {
                match resolve_target_token(c.rest, c) {
                    Ok((id, _)) => SlashOutcome::SetTarget(Some(id)),
                    Err(_) => SILENT,
                }
            } else {
                match resolve_player_name(c.rest, c.entities, c.self_pos) {
                    Some(ent) => SlashOutcome::SetTarget(Some(ent.id)),
                    None => SILENT,
                }
            }
        },
    },
    Command {
        names: &["lockon"],
        set: CommandSet::Retail,
        usage: "",
        summary: "lock the camera on the selected target; again to release",
        handler: |c| refuse_with_sub_target(c).unwrap_or(SlashOutcome::ToggleLockOn),
    },
    Command {
        names: &["focustarget"],
        set: CommandSet::Retail,
        usage: "[name]",
        summary: "focus a party member as a second target; again to clear",
        handler: focus_target_command,
    },
    Command {
        names: &["targetpc"],
        set: CommandSet::Retail,
        usage: "",
        summary: "select the nearest player ahead",
        handler: target_nearest_player,
    },
    Command {
        names: &["targetopp"],
        set: CommandSet::Retail,
        usage: "",
        summary: "select the next opposing player",
        handler: target_opponent,
    },
    Command {
        names: &["targetnpc"],
        set: CommandSet::Retail,
        usage: "",
        summary: "target the nearest NPC or mob in view ahead",
        handler: target_nearest_npc,
    },
    #[cfg(feature = "enhanced-targetname")]
    Command {
        names: &["targetname"],
        set: CommandSet::Core,
        usage: "<name>",
        summary: "target the nearest NPC/mob/pet with this exact name",
        handler: |c| target_by_name(c),
    },
    Command {
        names: &["targetbnpc"],
        set: CommandSet::Retail,
        usage: "",
        summary: "target the nearest monster in view ahead",
        handler: |c| match c.facts.nearest_enemy {
            Some(id) => SlashOutcome::SetTarget(Some(id)),
            None => SILENT,
        },
    },
    Command {
        names: &["debug", "dbg", "nearby", "entities"],
        set: CommandSet::Dev,
        usage: "[name|id|heights]",
        summary: "dump current target + nearby entities (or one entity in detail)",
        handler: |c| parse_debug(c.rest, c.entities, c.self_pos, c.current_target),
    },
    Command {
        names: &["check", "checkname", "checkparam"],
        set: CommandSet::Retail,
        usage: "[name]",
        summary: "check target -- strength / name / parameters",
        handler: |c| match check_target(c) {
            Some(CheckArg::Hold(narrow)) => SlashOutcome::HoldForSubTarget { narrow },
            Some(CheckArg::Entity(id, idx)) => SlashOutcome::Command(AgentCommand::CheckTarget {
                target_id: id,
                target_index: idx,
                kind: match c.cmd {
                    "checkname" => CheckKind::CheckName,
                    "checkparam" => CheckKind::CheckParam,
                    _ => CheckKind::Check,
                },
            }),
            None => command_error(c),
        },
    },
    Command {
        names: &["magic"],
        set: CommandSet::Retail,
        usage: "<spell> [target]",
        summary: "cast a spell",
        handler: parse_cast,
    },
    Command {
        names: &["weaponskill"],
        set: CommandSet::Retail,
        usage: "<name> [target]",
        summary: "weapon skill",
        handler: parse_weaponskill,
    },
    Command {
        names: &["jobability"],
        set: CommandSet::Retail,
        usage: "<name> [target]",
        summary: "job ability",
        handler: parse_job_ability,
    },
    Command {
        names: &["shoot"],
        set: CommandSet::Retail,
        usage: "[target]",
        summary: "ranged attack",
        handler: parse_ranged_attack,
    },
    item::NUMERIC_ITEM_COMMAND,
    Command {
        names: &["equip"],
        set: CommandSet::Retail,
        usage: "<slot> <item>",
        summary: "equip an item by name",
        handler: parse_equip,
    },
    Command {
        names: &["cancel"],
        set: CommandSet::Agent,
        usage: "",
        summary: "cancel current reactor goal / action",
        handler: |_| SlashOutcome::Command(AgentCommand::Cancel),
    },
    Command {
        names: &["raw"],
        set: CommandSet::Agent,
        usage: "<attack|attackoff> [name]",
        summary: "low-level Action packet (bypasses reactor)",

        handler: |c| parse_raw(c.rest, c.entities, c.self_pos, c.current_target),
    },
];

/// Registers [`COMBAT_COMMANDS`] with the shared dispatcher, once.
pub struct CombatCommandsPlugin;

impl Plugin for CombatCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Combat & Targeting", COMBAT_COMMANDS)
            .unwrap_or_else(|e| panic!("CombatCommandsPlugin: {e}"));
    }
}

/// The reference picks the F8 choice and does not cycle: a second `/targetnpc` kept
/// the same mob (kuluu-next-f6s0.22.17).
pub(super) fn target_nearest_npc(c: &SlashCtx) -> SlashOutcome {
    match c.facts.nearest_non_player {
        Some(id) => SlashOutcome::SetTarget(Some(id)),
        None => SILENT,
    }
}

#[cfg(feature = "enhanced-targetname")]
pub(super) fn target_by_name(c: &SlashCtx) -> SlashOutcome {
    let name = c.rest.trim();
    if name.is_empty() {
        return extension_text(format!(
            "{EXTENSION_PREFIX}{cmd}: usage: {EXTENSION_PREFIX}{cmd} <name>",
            cmd = c.cmd
        ));
    }
    let needle = name.to_ascii_lowercase();
    // Stable areas name several actors alike (two "Chocobo"s at the stables);
    // the nearest is the one the player is standing in front of.
    let nearest = c
        .entities
        .iter()
        .filter(|e| {
            !c.facts
                .cursor_ignores
                .is_some_and(|(ignores, scene)| ignores.passes_over(e, scene))
        })
        .filter(|e| {
            NPC_TARGET_KINDS.contains(&e.kind)
                && e.name
                    .as_deref()
                    .is_some_and(|n| n.to_ascii_lowercase() == needle)
        })
        .min_by(|a, b| sq_dist(a.pos, c.self_pos).total_cmp(&sq_dist(b.pos, c.self_pos)));
    match nearest {
        Some(e) => SlashOutcome::SetTarget(Some(e.id)),
        None => extension_text(format!("{EXTENSION_PREFIX}{}: no {name} in sight", c.cmd)),
    }
}

pub(super) fn parse_raw(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    let mut parts = rest.trim().splitn(2, char::is_whitespace);
    let sub = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    match sub.as_str() {
        "attack" => match resolve_action_target(arg, entities, self_pos, current_target) {
            Some((id, idx)) => SlashOutcome::Command(AgentCommand::Action {
                target_id: id,
                target_index: idx,
                kind: ActionKind::Attack,
            }),
            None => extension_text("/raw attack: no target".into()),
        },
        "attackoff" => match current_target {
            Some(id) => match entities.iter().find(|e| e.id == id) {
                Some(ent) => SlashOutcome::Command(AgentCommand::Action {
                    target_id: ent.id,
                    target_index: ent.act_index,
                    kind: ActionKind::AttackOff,
                }),
                None => extension_text("/raw attackoff: target not in zone".into()),
            },
            None => extension_text("/raw attackoff: no target".into()),
        },
        "" => extension_text("/raw: usage `/raw attack|attackoff [target]`".into()),
        other => extension_text(format!("/raw: unknown subcommand `{other}`")),
    }
}

/// `/target <name>` names a player only: the reference selected a player by
/// name, and an NPC or mob name selected nothing and printed nothing
/// (docs/solo-items-commands-paired-observations-20261128.json).
fn resolve_player_name<'a>(
    name: &str,
    entities: &'a [WireEntity],
    self_pos: WireVec3,
) -> Option<&'a WireEntity> {
    let needle = name.to_ascii_lowercase();
    entities
        .iter()
        .filter(|e| e.kind == kuluu_snapshot::EntityKind::Pc)
        .filter(|e| {
            e.name
                .as_deref()
                .is_some_and(|n| n.to_ascii_lowercase().starts_with(&needle))
        })
        .min_by(|a, b| sq_dist(a.pos, self_pos).total_cmp(&sq_dist(b.pos, self_pos)))
}

/// `/targetpc` selects the nearest other player ahead of the player and
/// ignores any argument. With two players in view, a nearer one behind the
/// player was skipped and the selection stayed (docs/targetpc-targetopp-observation-implement-68fb-w7-20261218.md).
fn target_nearest_player(c: &SlashCtx) -> SlashOutcome {
    match c.facts.nearest_player {
        Some(id) => SlashOutcome::SetTarget(Some(id)),
        None => SILENT,
    }
}

/// `/targetopp`. With two players in view and no opposition between them, the
/// reference printed nothing and kept the selection. What makes a player an
/// opponent is unobserved.
fn target_opponent(_: &SlashCtx) -> SlashOutcome {
    SILENT
}

/// `/focustarget`. The reference focuses a party member and refuses the
/// player and anyone outside the party (kuluu-next-f6s0.57). With focus on,
/// the command clears it, named or with a current target; a bare command with
/// nothing to focus is a command error whatever the focus state, solo included
/// (docs/focustarget-search-paired-observations-20261201.json,
/// docs/command-sweep-targetpc-resting-engaged-paired-observations-implement-0e8f-w80-20261225.json).
pub(super) fn focus_target_command(c: &SlashCtx) -> SlashOutcome {
    use crate::view_native::focus_target::{
        disabled_feedback, enabled_feedback, refused_feedback, FocusChange,
    };
    let arg = c.rest.trim();
    if c.facts.focus_target.is_some() {
        if arg.is_empty() && c.current_target.is_none() {
            return command_error(c);
        }
        return SlashOutcome::FocusTarget {
            change: Some(FocusChange::Clear),
            feedback: disabled_feedback(),
        };
    }
    let picked = if arg.is_empty() {
        c.current_target
    } else if arg.starts_with('<') {
        resolve_target_token(arg, c).ok().map(|(id, _)| id)
    } else {
        let needle = arg.to_ascii_lowercase();
        c.party
            .iter()
            .find(|m| {
                m.name
                    .as_deref()
                    .is_some_and(|n| n.to_ascii_lowercase().starts_with(&needle))
            })
            .map(|m| m.id)
            .or_else(|| resolve_name(arg, c.entities, c.self_pos).map(|e| e.id))
    };
    let Some(id) = picked else {
        return command_error(c);
    };
    let member = c
        .party
        .iter()
        .find(|m| m.id == id && Some(m.id) != c.self_char_id);
    let Some(member) = member else {
        return SlashOutcome::FocusTarget {
            change: None,
            feedback: refused_feedback(),
        };
    };
    let name = member
        .name
        .clone()
        .or_else(|| {
            c.entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| e.name.clone())
        })
        .unwrap_or_default();
    SlashOutcome::FocusTarget {
        feedback: enabled_feedback(&name),
        change: Some(FocusChange::Set { id, name }),
    }
}

/// Engaged by the reactor's goal, or by the battle target the server last
/// reported for the player.
pub(super) fn in_battle(c: &SlashCtx) -> bool {
    self_in_battle(
        c.battle_target,
        c.self_char_id,
        c.entities,
        c.facts.attack_stance,
    )
}

/// The battle-only commands' gate: an engaged goal, the player's own
/// entity carrying a battle target, or the server's engaged status for the
/// player (`server_engaged`), which a server-side engage sets without a
/// battle target. The Abilities menu shares it so both
/// entry points refuse alike.
pub(crate) fn self_in_battle(
    battle_target: Option<u32>,
    self_char_id: Option<u32>,
    entities: &[WireEntity],
    server_engaged: bool,
) -> bool {
    server_engaged
        || battle_target.is_some()
        || self_char_id
            .and_then(|id| entities.iter().find(|e| e.id == id))
            .is_some_and(|e| e.bt_target_id != 0)
}

/// A weapon skill typed by number or by name. An install that names its weapon
/// skills accepts only those names ("Blade: Ten"); the built-in names serve a
/// run with no readable install.
fn weapon_skill_id(ctx: &SlashCtx, word: &str) -> Option<u32> {
    match ctx.surface.weapon_skills() {
        Some(vocabulary) => word
            .parse::<u32>()
            .ok()
            .or_else(|| vocabulary.id_for(word).map(u32::from)),
        None => action_id(word, ffxi_vocab::weapon_skill_names::id_for),
    }
}

/// Outside battle the reference answers every form, named skill or not,
/// with one refusal. The forms it refuses during battle are unobserved; they
/// take the command error the other action commands print.
pub(super) fn parse_weaponskill(ctx: &SlashCtx) -> SlashOutcome {
    if !in_battle(ctx) {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::ONLY_DURING_BATTLE,
        ));
    }
    let args = split_command_args(ctx.rest);
    let Some(skill_id) = args.first().and_then(|name| weapon_skill_id(ctx, name)) else {
        return command_error(ctx);
    };
    let ((target_id, target_index), _) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::WeaponSkill(
                    u16::try_from(skill_id).unwrap_or(u16::MAX),
                ),
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::Weaponskill { skill_id },
    })
}

/// With a sub-target cursor up, `/attack` and `/lockon` print this refusal in
/// chat mode 123 and change nothing (reference, docs/combat-attack-spell-aura-paired-observations-20261201.json,
/// cases attack-second-mob-substarget and lockon).
pub(super) fn refuse_with_sub_target(c: &SlashCtx) -> Option<SlashOutcome> {
    c.facts.sub_target_open.then(|| {
        SlashOutcome::Feedback(CommandFeedback::ModeLine {
            log_mode: 123,
            text: "You cannot perform that action on the selected sub-target.".into(),
        })
    })
}

pub(super) fn parse_attack(c: &SlashCtx) -> SlashOutcome {
    let engaged = c.facts.attack_stance || c.battle_target.is_some();
    if c.rest == "off" || (engaged && c.rest.is_empty()) {
        return SlashOutcome::Command(AgentCommand::Cancel);
    }
    if engaged && c.rest.eq_ignore_ascii_case("<stnpc>") {
        return SlashOutcome::OpenSubTarget {
            action: kuluu_render::input_mode::SubTargetAction::TypedAttack,
            narrow: Some(STNPC_FLAGS),
        };
    }
    // `<st>` holds the line for the cursor as `/check <st>` does, so it opens on the
    // main target or else the caster, and the confirm runs this line again with the pick.
    // Engaged, the pick switches the battle target; that case and the suffixed forms
    // are unobserved.
    let picked = match sub_target_token(c.rest) {
        Some(narrow) => match c.facts.sub_target_pick {
            Some(id) => Some(id),
            None => return SlashOutcome::HoldForSubTarget { narrow },
        },
        None => None,
    };
    let target = match (picked, c.rest) {
        (Some(id), _) => c
            .entities
            .iter()
            .find(|e| e.id == id)
            .map(|e| (e.id, e.act_index)),
        (None, "on") => resolve_action_target("", c.entities, c.self_pos, c.current_target),
        (None, token) if token.starts_with('<') => resolve_target_token(token, c).ok(),
        (None, name) => resolve_action_target(name, c.entities, c.self_pos, c.current_target),
    };
    let Some((id, index)) = target else {
        return SILENT;
    };
    let Some(ent) = c.entities.iter().find(|e| e.id == id) else {
        return SILENT;
    };
    // An argument gets this check before the client asks the server. The bare word
    // and `on` do not.
    let names_target = !c.rest.is_empty() && c.rest != "on";
    if names_target && crate::view_native::engage::cannot_attack_feedback(ent).is_some() {
        return SlashOutcome::Feedback(CommandFeedback::game_message(
            MessageResource::Errors,
            error_message::CANNOT_ATTACK,
        ));
    }
    if crate::view_native::engage::claimed_by_other(ent, c.self_char_id, c.party) {
        return SlashOutcome::Feedback(crate::view_native::engage::claimed_feedback());
    }
    let current_target_token = c.rest.eq_ignore_ascii_case("<t>");
    if engaged && (current_target_token || picked.is_some()) {
        return SlashOutcome::Command(AgentCommand::Action {
            target_id: id,
            target_index: index,
            kind: ActionKind::ChangeTarget,
        });
    }
    if current_target_token || c.rest == "on" {
        return SlashOutcome::AttackOnCurrentTarget { target_id: id };
    }
    SlashOutcome::Command(AgentCommand::Engage { target_id: id })
}

/// `/ra [target]` -- ranged attack (the Shoot action). Takes no id, only a
/// target (defaults to the current target).
pub(super) fn parse_ranged_attack(ctx: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    // The reference refuses a bare `/shoot` with nothing, a monster, an NPC or a
    // player selected.
    if args.is_empty() {
        return command_error(ctx);
    }
    let ((target_id, target_index), _) = match resolve_command_target(&args, ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Ranged,
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::Shoot,
    })
}

/// The refusal of a `/ma` or `/ja` line. With a sub-target word the reference opens the
/// cursor first and prints nothing; the confirm runs the line again, which then prints the
/// command error, and a cancel prints nothing. This held for a spell not learned, one the
/// job cannot use, a name that does not exist and an ability the job lacks.
pub(super) fn refuse_action_line(c: &SlashCtx, args: &[String]) -> SlashOutcome {
    match args.get(1).and_then(|word| sub_target_token(word)) {
        Some(narrow) if c.facts.sub_target_pick.is_none() => {
            SlashOutcome::HoldForSubTarget { narrow }
        }
        _ => command_error(c),
    }
}

/// A job ability typed by number or by name. An install that names its
/// abilities accepts only those names ("Corsair's Roll"), as the reference
/// does; the built-in names serve a run with no readable install.
fn job_ability_id(ctx: &SlashCtx, word: &str) -> Option<u32> {
    match ctx.surface.pet_commands() {
        Some(vocabulary) => word
            .parse::<u32>()
            .ok()
            .or_else(|| vocabulary.job_ability_id(word).map(u32::from)),
        None => action_id(word, ffxi_vocab::ability_names::id_for),
    }
}

pub(super) fn parse_job_ability(ctx: &SlashCtx) -> SlashOutcome {
    let args = split_command_args(ctx.rest);
    let Some(ability_id) = args.first().and_then(|name| job_ability_id(ctx, name)) else {
        return refuse_action_line(ctx, &args);
    };
    // The reference refuses an ability the player does not have and sends nothing
    // (docs/parity-scorecard/chat.json, "Failed typed command echoes the line").
    if ctx
        .facts
        .abilities
        .is_some_and(|a| !u16::try_from(ability_id).is_ok_and(|id| a.job.contains(&id)))
    {
        return refuse_action_line(ctx, &args);
    }
    let ((target_id, target_index), _) = match resolve_command_target(&args[1..], ctx) {
        Ok(TargetArg::Resolved(pair, _)) => (pair, 0),
        // A self-only ability typed with no target fires at the player without
        // the cursor. Server contract: vendor/server/sql/abilities.sql validTarget
        // names no other target. That retail skips the cursor here is unverified.
        Ok(TargetArg::Picker {
            narrow: None,
            used: 0,
        }) if u16::try_from(ability_id)
            .ok()
            .and_then(ffxi_vocab::valid_target::ability)
            .is_some_and(|f| f.is_self_only()) =>
        {
            match resolve_target_token(SELF_TARGET_TOKEN, ctx) {
                Ok(pair) => (pair, 0),
                Err(_) => return command_error(ctx),
            }
        }
        Ok(TargetArg::Picker { narrow, .. }) => {
            return SlashOutcome::OpenSubTarget {
                action: kuluu_render::input_mode::SubTargetAction::Ability(
                    u16::try_from(ability_id).unwrap_or(u16::MAX),
                ),
                narrow,
            };
        }
        Err(_) => return command_error(ctx),
    };
    SlashOutcome::Command(AgentCommand::Action {
        target_id,
        target_index,
        kind: ActionKind::JobAbility { ability_id },
    })
}

/// `/equip <slot> "<item>"`, as the reference answered it
/// (docs/equip-command-observations.json). An unknown slot word, or any
/// count of words other than two, is a command error. An item that is not
/// held, that is in the slot already, or that belongs to another slot prints
/// nothing. An item that no slot takes, or that the job or race cannot wear,
/// prints the refusal. A weapon in Sub without the Dual Wield trait prints the
/// sub-weapon refusal. Nothing but an accepted change sends a packet.
///
/// A slot word alone removes what is worn there and prints "Equipment
/// removed.". A slot that holds nothing was not observed; Kuluu prints nothing and sends nothing.
pub(super) fn parse_equip(ctx: &SlashCtx) -> SlashOutcome {
    if let Some(refusal) = super::refuse_under_costume(ctx) {
        return refusal;
    }
    let parts = split_command_args(ctx.rest);
    let (slot_word, name) = match parts.as_slice() {
        [slot_word] => (slot_word, None),
        [slot_word, name] => (slot_word, Some(name)),
        _ => return equip_command_error(ctx),
    };
    let Some(&(_, equip_slot)) = EQUIP_SLOT_WORDS
        .iter()
        .find(|(word, _)| word.eq_ignore_ascii_case(slot_word))
    else {
        return equip_command_error(ctx);
    };
    let Some(gear) = ctx.facts.gear else {
        return SILENT;
    };
    let Some(name) = name else {
        let worn = gear
            .equipped
            .get(usize::from(equip_slot))
            .copied()
            .flatten();
        if worn.is_none() {
            return SILENT;
        }
        // The server reads container index 0 as "take off", as the
        // Equipment menu sends it.
        return SlashOutcome::CommandWithFeedback {
            command: AgentCommand::Equip {
                container: 0,
                container_index: 0,
                equip_slot,
            },
            feedback: CommandFeedback::game_message(
                MessageResource::Notices,
                NOTICE_EQUIPMENT_REMOVED,
            ),
        };
    };
    let worn_anywhere = |item: &kuluu_snapshot::InventoryItem| {
        gear.equipped
            .iter()
            .flatten()
            .any(|worn| worn.container == item.container && worn.container_index == item.index)
    };
    let mut named = gear.inventory.iter().filter(|item| {
        item.item_no != 0
            && (gear.item_names)(item.item_no)
                .iter()
                .any(|held| held.eq_ignore_ascii_case(name))
    });
    // With two of one weapon held and one worn in Main, the reference put
    // the other in Sub (docs/solo-combat-paired-observations-20261128.json,
    // m01-m04). Which copy it takes when every copy is worn was not observed.
    let Some(item) = named
        .clone()
        .find(|item| !worn_anywhere(item))
        .or_else(|| named.next())
    else {
        return SILENT;
    };
    let refused = SlashOutcome::Feedback(CommandFeedback::game_message(
        MessageResource::Errors,
        ERROR_EQUIPMENT_UNCHANGED,
    ));
    let Some(info) = ffxi_vocab::equip_info::lookup(item.item_no) else {
        return refused;
    };
    if !ffxi_vocab::equip_info::fits_slot(&info, equip_slot) {
        return SILENT;
    }
    let held = kuluu_snapshot::EquippedRef {
        container: item.container,
        container_index: item.index,
    };
    if gear
        .equipped
        .get(usize::from(equip_slot))
        .copied()
        .flatten()
        == Some(held)
    {
        return SILENT;
    }
    // Without the job yet, the server decides.
    let job_known = gear.main_job != 0 && gear.main_level != 0;
    if job_known
        && (!ffxi_vocab::equip_info::fits_job(&info, gear.main_job) || info.level > gear.main_level)
    {
        return refused;
    }
    if race_refuses(ctx, (gear.item_races)(item.item_no)) {
        return refused;
    }
    // Without the Dual Wield trait the reference refused a Bronze Knife in
    // Sub with two error lines from its own table (m04 of the observations
    // above). Kuluu treats any item the Main slot also takes as a weapon;
    // shields and grips, which only Sub takes, were not observed here.
    // Whether the reference also sent the change was not recorded.
    let weapon_in_sub = equip_slot == 1 && ffxi_vocab::equip_info::fits_slot(&info, 0);
    if weapon_in_sub
        && gear
            .traits
            .is_some_and(|traits| !traits.contains(&TRAIT_DUAL_WIELD))
    {
        return SlashOutcome::Feedback(CommandFeedback::GameMessages {
            resource: MessageResource::Errors,
            indices: vec![
                error_message::SUB_WEAPON_NEEDS_DUAL_WIELD,
                ERROR_EQUIPMENT_UNCHANGED,
            ],
        });
    }
    if weapon_in_sub {
        if let Some(entry) = main_weapon_refuses_sub(gear.equipped, gear.inventory) {
            return SlashOutcome::Feedback(CommandFeedback::GameMessages {
                resource: MessageResource::Errors,
                indices: vec![entry, ERROR_EQUIPMENT_UNCHANGED],
            });
        }
    }
    SlashOutcome::CommandWithFeedback {
        command: AgentCommand::Equip {
            container: item.container,
            container_index: item.index,
            equip_slot,
        },
        feedback: CommandFeedback::game_message(MessageResource::Notices, NOTICE_EQUIPMENT_CHANGED),
    }
}

/// The line that refuses a second weapon for the worn main weapon, after the Dual
/// Wield test: no main weapon, or one that takes both hands. Without the worn
/// record the server decides (docs/charts/chat-client-side-lines.md).
pub(crate) fn main_weapon_refuses_sub(
    equipped: &[Option<kuluu_snapshot::EquippedRef>],
    inventory: &[kuluu_snapshot::InventoryItem],
) -> Option<u16> {
    let Some(worn) = *equipped.first()? else {
        return Some(error_message::SUB_WEAPON_NEEDS_MAIN);
    };
    let main = inventory
        .iter()
        .find(|item| item.container == worn.container && item.index == worn.container_index)?;
    ffxi_vocab::weapon_skill::takes_both_hands(main.item_no)
        .then_some(error_message::SUB_WEAPON_NEEDS_ONE_HANDED_MAIN)
}

/// The line that refuses `info` in the Sub slot: a second weapon without Dual
/// Wield, or with a main weapon that admits none. Unknown traits refuse nothing
/// for the first test.
pub(crate) fn sub_weapon_refusal(
    info: &ffxi_vocab::equip_info::EquipInfo,
    traits: Option<&[u16]>,
    equipped: &[Option<kuluu_snapshot::EquippedRef>],
    inventory: &[kuluu_snapshot::InventoryItem],
) -> Option<u16> {
    if !ffxi_vocab::equip_info::fits_slot(info, 0) {
        return None;
    }
    if traits.is_some_and(|traits| !traits.contains(&TRAIT_DUAL_WIELD)) {
        return Some(error_message::SUB_WEAPON_NEEDS_DUAL_WIELD);
    }
    main_weapon_refuses_sub(equipped, inventory)
}

/// Whether the item's race mask leaves out the player's race. The refusal is
/// the reference's answer to a Mithra equipping a Hume-only item
/// (docs/command-sweep-magic-trust-equipment-paired-observations-implement-0e8f-w78-20261225.json).
/// Without the record or the player's look, the server judges the item.
fn race_refuses(ctx: &SlashCtx, races_mask: Option<u16>) -> bool {
    let race = ctx
        .self_char_id
        .and_then(|id| ctx.entities.iter().find(|e| e.id == id))
        .and_then(|e| match e.look {
            Some(kuluu_snapshot::EntityLook::Equipped { race, .. }) if race != 0 => Some(race),
            _ => None,
        });
    race.zip(races_mask).is_some_and(|(race, mask)| {
        mask != 0
            && 1u16
                .checked_shl(u32::from(race))
                .is_some_and(|bit| mask & bit == 0)
    })
}

/// Unlike the other commands, the reference echoes a failed `/equip` line
/// with the character name in place of `<me>`
/// (docs/equip-command-observations.json). Without a known name the line
/// stays as typed.
pub(super) fn equip_command_error(ctx: &SlashCtx) -> SlashOutcome {
    let self_name = ctx
        .self_char_id
        .and_then(|id| ctx.entities.iter().find(|e| e.id == id))
        .and_then(|e| e.name.as_deref());
    let values = crate::view_native::text_input::text_tokens::TokenValues {
        self_name: self_name.map(str::to_owned),
        ..Default::default()
    };
    let echo = crate::view_native::text_input::text_tokens::expand(ctx.line, &values).0;
    SlashOutcome::Feedback(CommandFeedback::CommandError { echo })
}

pub(super) fn parse_debug(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    let trimmed = rest.trim();
    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "heights" | "h" => SlashOutcome::DebugHeights,
        "" => extension_text(render_debug_nearby(entities, self_pos, current_target)),

        _ => extension_text(render_debug_entity(trimmed, entities, self_pos)),
    }
}

pub(super) fn look_tag(look: Option<&kuluu_snapshot::EntityLook>) -> &'static str {
    use kuluu_snapshot::EntityLook;
    match look {
        None => "--",
        Some(EntityLook::Standard { .. }) => "std",
        Some(EntityLook::Appearance { .. }) => "appearance",
        Some(EntityLook::InitializedAppearance { .. }) => "initialized",
        Some(EntityLook::Equipped { .. }) => "eq",
        Some(EntityLook::Door { .. }) => "door",
        Some(EntityLook::Transport { .. }) => "tx",
    }
}

pub(super) fn render_debug_nearby(
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> String {
    let mut out = String::new();

    match current_target.and_then(|id| entities.iter().find(|e| e.id == id)) {
        Some(t) => {
            let name = t.name.as_deref().unwrap_or("?");
            let d = sq_dist(t.pos, self_pos).sqrt();
            let hp = t
                .hp_pct
                .map(|p| format!("{p}%"))
                .unwrap_or_else(|| "?".into());
            out.push_str(&format!(
                "target: id={} idx={} {} {} dist={:.1}y hp={} look={}",
                t.id,
                t.act_index,
                t.kind.tag(),
                name,
                d,
                hp,
                look_tag(t.look.as_ref()),
            ));
        }
        None => out.push_str("target: none"),
    }
    out.push('\n');

    out.push_str("nearby (top 10 by dist):");
    let nearby = nearby_entities(entities, self_pos, 10);
    if nearby.is_empty() {
        out.push_str(" (none)");
        return out;
    }
    for (e, sq) in nearby {
        let d = sq.sqrt();
        let name = e.name.as_deref().unwrap_or("?");
        let hp = e
            .hp_pct
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "?".into());
        let self_tag = if e.pos == self_pos { " (self)" } else { "" };
        out.push('\n');
        out.push_str(&format!(
            "  id={} idx={} {} dist={:.1}y hp={} look={} {}{}",
            e.id,
            e.act_index,
            e.kind.tag(),
            d,
            hp,
            look_tag(e.look.as_ref()),
            name,
            self_tag,
        ));
    }
    out
}

/// Renders one wire entity for /debug. `n/a` means no General-block update
/// has carried the name-visibility byte yet (it rides UPDATE_HP).
pub(super) fn render_debug_entity(
    arg: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
) -> String {
    let ent: Option<&WireEntity> = if let Ok(id) = arg.parse::<u32>() {
        entities.iter().find(|e| e.id == id).or_else(|| {
            u16::try_from(id)
                .ok()
                .and_then(|idx| entities.iter().find(|e| e.act_index == idx))
        })
    } else {
        resolve_name(arg, entities, self_pos)
    };
    let Some(e) = ent else {
        return format!("/debug: no entity `{arg}`");
    };
    let d = sq_dist(e.pos, self_pos).sqrt();
    let name = e.name.as_deref().unwrap_or("?");
    let hp = e
        .hp_pct
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "?".into());
    let mut s = String::new();
    s.push_str(&format!("/debug [{name}] id={} idx={}", e.id, e.act_index));
    s.push('\n');
    s.push_str(&format!(
        "  kind={} hp={} dist={:.2}y heading={} speed={}/{}",
        e.kind.tag(),
        hp,
        d,
        e.heading,
        e.speed,
        e.speed_base,
    ));
    s.push('\n');
    s.push_str(&format!(
        "  pos=({:.2}, {:.2}, {:.2})",
        e.pos.x, e.pos.y, e.pos.z
    ));
    s.push('\n');
    s.push_str(&format!(
        "  bt_target={} claim={}",
        e.bt_target_id, e.claim_id
    ));
    s.push('\n');
    s.push_str(&format!("  look_tag={}", look_tag(e.look.as_ref())));
    use kuluu_snapshot::EntityLook;
    match &e.look {
        None => s.push_str(" (none decoded -- no look-bearing tick yet)"),
        Some(EntityLook::Standard { modelid })
        | Some(EntityLook::Appearance { modelid })
        | Some(EntityLook::InitializedAppearance { modelid }) => {
            s.push_str(&format!(" modelid={modelid} (0x{modelid:04X})"));
        }
        Some(EntityLook::Equipped {
            face,
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
        }) => {
            s.push('\n');
            s.push_str(&format!(
                "  race={race} face={face} head=0x{head:04X} body=0x{body:04X} hands=0x{hands:04X}"
            ));
            s.push('\n');
            s.push_str(&format!(
                "  legs=0x{legs:04X} feet=0x{feet:04X} main=0x{main:04X} sub=0x{sub:04X} ranged=0x{ranged:04X}"
            ));
        }
        Some(EntityLook::Door { size, .. }) => s.push_str(&format!(" door size={size}")),
        Some(EntityLook::Transport { size, .. }) => s.push_str(&format!(" transport size={size}")),
    }
    let namevis = e
        .name_vis
        .map_or_else(|| "n/a".to_string(), |v| v.to_string());
    s.push('\n');
    s.push_str(&format!(
        "  anim={} animsub={} status={} namevis={namevis}{}",
        e.animation,
        e.animationsub,
        e.status,
        if e.animationsub != 0 { "  EFFECT" } else { "" }
    ));
    s
}

pub(super) fn nearby_entities(
    entities: &[WireEntity],
    from: WireVec3,
    limit: usize,
) -> Vec<(&WireEntity, f32)> {
    let mut scored: Vec<(&WireEntity, f32)> =
        entities.iter().map(|e| (e, sq_dist(e.pos, from))).collect();
    scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(limit);
    scored
}

/// A check's target: `<t>`, `<me>` and the other target tokens resolve to an
/// entity, as an action's target argument does; anything else is a name.
/// `<st>` and its narrowed forms resolve to the held line's pick, or ask for
/// one: the reference keeps `/check <st>` for its sub-target cursor.
pub(super) fn check_target(c: &SlashCtx) -> Option<CheckArg> {
    let arg = c.rest.trim();
    if arg.starts_with(TARGET_TOKEN_OPEN) && arg.ends_with(TARGET_TOKEN_CLOSE) {
        if let Some(narrow) = sub_target_token(arg) {
            let Some(id) = c.facts.sub_target_pick else {
                return Some(CheckArg::Hold(narrow));
            };
            let ent = c.entities.iter().find(|e| e.id == id)?;
            return Some(CheckArg::Entity(ent.id, ent.act_index));
        }
        return resolve_target_token(arg, c)
            .ok()
            .map(|(id, idx)| CheckArg::Entity(id, idx));
    }
    // With a player targeted, the reference's `/check` of a name that matches
    // nobody checked that player. Its `/checkparam` of such a name printed the
    // player's own parameters with no target
    // (docs/weapon-pell-commands-paired-observations-survey-b64a-w61-20261227.json).
    // Other targets and `/checkname` are unobserved.
    let picked =
        resolve_action_target(arg, c.entities, c.self_pos, c.current_target).or_else(|| {
            if c.cmd == "checkparam" && !arg.is_empty() {
                return resolve_target_token("<me>", c).ok();
            }
            let target = c.current_target?;
            let player = c
                .entities
                .iter()
                .find(|e| e.id == target && e.kind == kuluu_snapshot::EntityKind::Pc)?;
            (c.cmd == "check").then_some((player.id, player.act_index))
        });
    picked.map(|(id, idx)| CheckArg::Entity(id, idx))
}

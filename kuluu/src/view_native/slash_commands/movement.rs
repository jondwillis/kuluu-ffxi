//! The `Movement & Navigation` slash commands, registered by [`MovementCommandsPlugin`].

use bevy::prelude::{on_message, App, IntoScheduleConfigs, Message, Plugin, Update};

use super::*;

pub(crate) const MOVEMENT_COMMANDS: &[Command] = &[
        Command {
            names: &["automove"],
            set: CommandSet::Retail,
            usage: "",
            summary: "keep running in the current direction",
            handler: |c| {
                if c.rest.trim().is_empty() {
                    SlashOutcome::AutoMove
                } else {
                    unsupported(c)
                }
            },
        },
        Command {
            names: &["follow"],
            set: CommandSet::Retail,
            usage: "[name|<t>]",
            summary: "follow target or current selection",
            handler: |c| match resolve_follow_target(c) {
                Some(id) => SlashOutcome::Command(AgentCommand::Follow {
                    target_id: id,

                    distance: 0.0,
                }),
                None => command_error(c),
            },
        },
        Command {
            names: &["pathto"],
            set: CommandSet::Dev,
            usage: "<x> <y> [z] | <name> | target",
            summary: "pathfind (navmesh, stays on mesh): coords (z optional), fuzzy zone-line/entity, or current target",
            handler: |c| {
                parse_pathto(
                    c.rest,
                    c.entities,
                    c.self_pos,
                    c.current_target,
                    c.zone_id,
                    false,
                )
            },
        },
        Command {
            names: &["pathtoforce", "pathtof"],
            set: CommandSet::Dev,
            usage: "<x> <y> [z] | <name> | target",
            summary: "pathfind ignoring collision (straight-lines through walls when no route -- stuck-recovery)",
            handler: |c| {
                parse_pathto(
                    c.rest,
                    c.entities,
                    c.self_pos,
                    c.current_target,
                    c.zone_id,
                    true,
                )
            },
        },
        Command {
            names: &["warp"],
            set: CommandSet::Dev,
            usage: "<x> <y> [z] | <name> | target",
            summary: "debug teleport (Move): coords (z optional), fuzzy zone-line/entity, or target",
            handler: |c| {
                parse_warp(c.rest, c.entities, c.self_pos, c.current_target, c.zone_id)
            },
        },
        Command {
            names: &["zones"],
            set: CommandSet::Dev,
            usage: "",
            summary: "list zone-line destinations from current zone",
            handler: |c| parse_zones(c.zone_id),
        },
        Command {
            names: &["navmesh"],
            set: CommandSet::Dev,
            usage: "[on|off]",
            summary: "toggle the navmesh debug overlay",
            handler: |c| parse_navmesh(c.rest),
        },
        Command {
            names: &["navinfo"],
            set: CommandSet::Dev,
            usage: "",
            summary: "report navmesh snap status at current position",
            handler: |_| SlashOutcome::NavInfo,
        },
        Command {
            names: &["whereami", "pos"],
            set: CommandSet::Dev,
            usage: "",
            summary: "print self position and zone id",
            handler: |c| {
                extension_text(format!(
                    "self_pos: x={:.2} y={:.2} z={:.2}  zone={}",
                    c.self_pos.x,
                    c.self_pos.y,
                    c.self_pos.z,
                    c.zone_id.map_or("?".to_string(), |z| z.to_string()),
                ))
            },
        },
];

/// Registers [`MOVEMENT_COMMANDS`] with the shared dispatcher, once.
/// A movement outcome the chat editor parsed, applied in [`SlashSystems::Apply`].
#[derive(Message, Debug)]
pub struct MovementOutcome(pub SlashOutcome);

/// Applies [`MovementOutcome`] messages in [`SlashSystems::Apply`].
pub struct MovementOutcomePlugin;

impl Plugin for MovementOutcomePlugin {
    /// The command plugin and test apps both add it.
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, app: &mut App) {
        app.add_message::<MovementOutcome>()
            .add_message::<crate::view_native::input::AutoMoveRequested>()
            .add_systems(
                Update,
                crate::view_native::text_input::apply_movement_outcomes
                    .in_set(SlashSystems::Apply)
                    .run_if(on_message::<MovementOutcome>),
            );
    }
}

pub struct MovementCommandsPlugin;

impl Plugin for MovementCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Movement & Navigation", MOVEMENT_COMMANDS)
            .unwrap_or_else(|e| panic!("MovementCommandsPlugin: {e}"));
        app.add_plugins(MovementOutcomePlugin);
    }
}

pub(super) fn parse_pathto(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    force: bool,
) -> SlashOutcome {
    let cmd_label = if force { "/pathtoforce" } else { "/pathto" };
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return extension_text(format!(
            "{cmd_label}: usage `{cmd_label} <x> <y> [z]` | `{cmd_label} <name>` | `{cmd_label} target`"
        ));
    }
    match parse_goto_target(
        trimmed,
        entities,
        self_pos,
        current_target,
        zone_id,
        cmd_label,
    ) {
        Ok(pos) => SlashOutcome::Command(AgentCommand::PathTo {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            force,
        }),
        Err(msg) => extension_text(msg),
    }
}

pub(super) fn parse_warp(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return extension_text(
            "/warp: usage `/warp <x> <y> [z]` | `/warp <name>` | `/warp target`".into(),
        );
    }
    match parse_goto_target(
        trimmed,
        entities,
        self_pos,
        current_target,
        zone_id,
        "/warp",
    ) {
        Ok(pos) => SlashOutcome::Command(AgentCommand::Move {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            heading: self_heading(entities, self_pos),
        }),
        Err(msg) => extension_text(msg),
    }
}

pub(super) fn parse_goto_target(
    trimmed: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
    zone_id: Option<u16>,
    cmd_label: &str,
) -> Result<WireVec3, String> {
    if trimmed.eq_ignore_ascii_case("target") {
        let id = current_target.ok_or_else(|| format!("{cmd_label}: no target"))?;
        let ent = entities
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| format!("{cmd_label}: target despawned"))?;
        return Ok(ent.pos);
    }
    let parts: Vec<&str> = trimmed.split_ascii_whitespace().collect();

    if (parts.len() == 2 || parts.len() == 3) && parts.iter().all(|p| p.parse::<f32>().is_ok()) {
        let v: Vec<f32> = parts.iter().map(|p| p.parse::<f32>().unwrap()).collect();
        if v.iter().any(|c| !c.is_finite()) {
            return Err(format!("{cmd_label}: coordinates must be finite numbers"));
        }
        let z = if v.len() == 3 { v[2] } else { self_pos.z };
        return Ok(WireVec3 {
            x: v[0],
            y: v[1],
            z,
        });
    }

    resolve_position_needle(trimmed, entities, self_pos, zone_id)
        .map(|(pos, _label)| pos)
        .ok_or_else(|| format!("{cmd_label}: no match for `{trimmed}` (try `/zones` or `/debug`)"))
}

pub(super) fn self_heading(entities: &[WireEntity], self_pos: WireVec3) -> u8 {
    entities
        .iter()
        .find(|e| e.pos == self_pos)
        .map(|e| e.heading)
        .unwrap_or(0)
}

pub(super) fn resolve_position_needle(
    needle: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    zone_id: Option<u16>,
) -> Option<(WireVec3, String)> {
    if let Some(z) = zone_id {
        let lines = ffxi_zone::zone_lines_for(z);
        if !lines.is_empty() {
            let by_id = needle.parse::<u16>().ok().filter(|n| *n <= MAX_ZONE_ID);
            let needle_lower = needle.to_ascii_lowercase();
            let hit = lines.iter().find(|line| {
                if Some(line.to_zone) == by_id {
                    return true;
                }
                ffxi_zone::zone_name(line.to_zone)
                    .map(|n| n.to_ascii_lowercase().starts_with(&needle_lower))
                    .unwrap_or(false)
            });
            if let Some(line) = hit {
                let pos = WireVec3 {
                    x: line.from_pos[0],
                    y: line.from_pos[1],
                    z: line.from_pos[2],
                };
                let label = ffxi_zone::zone_name(line.to_zone)
                    .map(|n| format!("zone-line -> {n} ({})", line.to_zone))
                    .unwrap_or_else(|| format!("zone-line -> zone {}", line.to_zone));
                return Some((pos, label));
            }
        }
    }
    let ent = resolve_name(needle, entities, self_pos)?;
    let kind = ent.kind.tag();
    let name = ent.name.as_deref().unwrap_or("?");
    Some((ent.pos, format!("{kind} {name}")))
}

pub(super) fn parse_zones(zone_id: Option<u16>) -> SlashOutcome {
    let Some(z) = zone_id else {
        return extension_text("/zones: not in a zone yet".into());
    };
    let lines = ffxi_zone::zone_lines_for(z);
    if lines.is_empty() {
        return extension_text(format!(
            "/zones: no zone-lines from zone {z} (instance / GM zone?)"
        ));
    }
    let mut msg = format!(
        "/zones from {} ({z}):",
        ffxi_zone::zone_name(z).unwrap_or("?")
    );
    for line in lines {
        let to_name = ffxi_zone::zone_name(line.to_zone).unwrap_or("?");
        msg.push_str(&format!(
            "\n  -> {} ({}) at ({:.0}, {:.0}, {:.0})",
            to_name, line.to_zone, line.from_pos[0], line.from_pos[1], line.from_pos[2],
        ));
    }
    extension_text(msg)
}

pub(super) fn parse_navmesh(rest: &str) -> SlashOutcome {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" => SlashOutcome::ToggleNavmesh(None),
        "on" => SlashOutcome::ToggleNavmesh(Some(true)),
        "off" => SlashOutcome::ToggleNavmesh(Some(false)),
        other => extension_text(format!(
            "/navmesh: usage `/navmesh [on|off]` (got `{other}`)"
        )),
    }
}

/// `/follow` takes a target token such as `<t>`, a name, or nothing for the
/// current selection.
fn resolve_follow_target(c: &super::SlashCtx) -> Option<u32> {
    let word = c.rest.trim();
    if word.starts_with('<') && word.ends_with('>') {
        super::resolve_target_token(word, c).ok().map(|(id, _)| id)
    } else {
        resolve_target_or_current(word, c.entities, c.self_pos, c.current_target)
    }
}

pub(super) fn resolve_target_or_current(
    name: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> Option<u32> {
    if name.is_empty() {
        current_target
    } else {
        resolve_name(name, entities, self_pos).map(|e| e.id)
    }
}

//! Developer-tooling slash commands, registered by the diagnostics plugins.

use bevy::prelude::{on_message, App, IntoScheduleConfigs, Message, Plugin, Update};

use super::*;

pub(crate) const DIAGNOSTICS_COMMANDS: &[Command] = &[
            Command {
                names: &["overlay"],
                set: CommandSet::Dev,
                usage: "[list|add <dir>|remove <n>|clear|reset]",
                summary: "inspect and override the DAT overlay search path",
                handler: |c| parse_overlay(c.rest),
            },
            Command {
                names: &["actordiag"],
                set: CommandSet::Dev,
                usage: "[target]",
                summary: "diagnose missing PC body parts (head/face) against the install",
                handler: |c| parse_actordiag(c.rest),
            },
            Command {
                names: &["load_mmb", "loadmmb"],
                set: CommandSet::Dev,
                usage: "<file_id> <chunk_idx>",
                summary: "spawn MMB model at self_pos (debug overlay)",
                handler: |c| parse_load_mmb(c.rest, c.self_pos),
            },
            Command {
                names: &["load_mmb_on", "loadmmbon"],
                set: CommandSet::Dev,
                usage: "<entity_id> <file_id> <chunk_idx>",
                summary: "attach MMB model under a tracked entity (debug)",
                handler: |c| parse_load_mmb_on(c.rest),
            },
            Command {
                names: &["load_mzb", "loadmzb"],
                set: CommandSet::Dev,
                usage: "<file_id> [chunk_idx]",
                summary: "load MZB mesh-library at self_pos (debug overlay)",
                handler: |c| parse_load_mzb(c.rest, c.self_pos),
            },
            Command {
                names: &["subarea", "subareas"],
                set: CommandSet::Dev,
                usage: "[<sub_area_id>|here]",
                summary: "list this zone's building interiors, or load one as an overlay (debug)",
                handler: |c| parse_sub_area(c.rest, c.self_pos),
            },
            Command {
                names: &["fps"],
                set: CommandSet::Dev,
                usage: "<max>",
                summary: "set target frame rate",
                handler: |c| parse_fps(c.rest),
            },
            Command {
                names: &["capture"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "screen-capture-friendly mode (disables framepace; avoids QuickTime lockup)",
                handler: |c| parse_capture(c.rest),
            },
            Command {
                names: &["screenshot", "ss"],
                set: CommandSet::Dev,
                usage: "[path.png]",
                summary: "capture primary window to PNG (default: screenshot-N.png in CWD)",
                handler: |c| parse_screenshot(c.rest),
            },
            Command {
                names: &["drawdistance", "dd"],
                set: CommandSet::Dev,
                usage: "[setworld|setmob] [N]",
                summary: "set draw distance",
                handler: |c| parse_drawdistance(c.rest),
            },
            Command {
                names: &["copy"],
                set: CommandSet::Dev,
                usage: "[n]",
                summary: "copy the last n system-toast lines to the clipboard (default 1)",

                handler: |c| {
                    if c.rest.is_empty() {
                        SlashOutcome::CopyToasts { n: 1 }
                    } else {
                        match c.rest.parse::<usize>() {
                            Ok(n) if n > 0 => SlashOutcome::CopyToasts { n },
                            _ => extension_text(format!(
                                "/copy: expected a positive integer, got `{}`",
                                c.rest
                            )),
                        }
                    }
                },
            },
            Command {
                names: &["bgm"],
                set: CommandSet::Dev,
                usage: "<track_id>",
                summary: "audition a BGM track id (synthetic 0x05F slot 0)",
                handler: |c| match c.rest.parse::<u16>() {
                    Ok(id) => SlashOutcome::PlayBgm { track_id: id },
                    Err(_) => extension_text("/bgm <track_id>".into()),
                },
            },
            Command {
                names: &["sfx"],
                set: CommandSet::Dev,
                usage: "<se_id>",
                summary: "fire a one-shot SE by numeric id",
                handler: |c| match c.rest.parse::<u32>() {
                    Ok(id) => SlashOutcome::PlaySfx { se_id: id },
                    Err(_) => extension_text("/sfx <se_id>".into()),
                },
            },
            Command {
                names: &["look"],
                set: CommandSet::Dev,
                usage: "[name|act_index]",
                summary: "print decoded LookData (race/gear) for an entity",
                handler: |c| parse_look(c.rest, c.entities, c.self_pos, c.current_target),
            },
            Command {
                names: &["zonegeom"],
                set: CommandSet::Dev,
                usage: "[off|collision|all|toggle]",
                summary: "MZB overlay visibility (collision-only vs decorative)",
                handler: |c| parse_zonegeom(c.rest),
            },
            Command {
                names: &["zoneline", "zonelines"],
                set: CommandSet::Dev,
                usage: "[off|pillar|gate|toggle]",
                summary: "zone-line trigger markers -- off (retail-faithful, default), pillar (debug column), or gate (real oriented footprint)",
                handler: |c| parse_zoneline(c.rest),
            },
            Command {
                names: &["weather"],
                set: CommandSet::Dev,
                usage: "<id|name>",
                summary: "client-side weather override (e.g. `rain`, `none`, `12`); lasts until the next server WEATHER packet",

                handler: |c| parse_weather(c.rest),
            },
            Command {
                names: &["debugchat"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "show or hide the debug chat window",
                handler: |c| parse_debugchat(c.rest),
            },
            Command {
                names: &["devhud"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "development diagnostics panel and stage bars; individual panels are in the Debug menu",
                handler: |c| parse_devhud(c.rest),
            },
            Command {
                names: &["netstat", "network"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "network health indicator (S/R baud, connection %, send/recv arrows)",
                handler: |c| parse_netstat(c.rest),
            },
            Command {
                names: &["noclip"],
                set: CommandSet::Dev,
                usage: "[on|off|toggle]",
                summary: "debug: bypass client-side wall collision (grounding stays on); same state as the Debug menu NoClip row",
                handler: |c| parse_noclip(c.rest),
            },
            Command {
                names: &["renderscale", "rscale"],
                set: CommandSet::Dev,
                usage: "[25-200 | 0.25-2.0]",
                summary: "3D render scale: <100% renders the world at lower res and upscales (perf); >100% supersamples. HUD stays native. Bare `\u{002F}\u{002F}renderscale` reports it.",
                handler: |c| parse_renderscale(c.rest),
            },
            Command {
                names: &["lights", "lanterns"],
                set: CommandSet::Dev,
                usage: "[on|off | shadowed N | flicker on|off]",
                summary: "Enhanced dynamic lights: shadow maps from the N nearest DAT lamps; bare `\u{002F}\u{002F}lights` lists state",
                handler: |c| parse_lights(c.rest),
            },
];

/// A developer-tooling outcome the chat editor parsed. The diagnostics plugin
/// applies it in [`SlashSystems::Apply`]; without that plugin the commands are
/// not registered and none is written.
#[derive(Message, Debug)]
pub struct DiagnosticsOutcome(pub SlashOutcome);

/// Applies [`DiagnosticsOutcome`] messages in [`SlashSystems::Apply`].
pub struct DiagnosticsOutcomePlugin;

impl Plugin for DiagnosticsOutcomePlugin {
    /// The command plugin and test apps both add it.
    fn is_unique(&self) -> bool {
        false
    }

    fn build(&self, app: &mut App) {
        app.add_message::<DiagnosticsOutcome>().add_systems(
            Update,
            crate::view_native::text_input::apply_diagnostics_outcomes
                .in_set(SlashSystems::Apply)
                .run_if(on_message::<DiagnosticsOutcome>),
        );
    }
}

/// Registers [`DIAGNOSTICS_COMMANDS`] with the shared dispatcher, once.
pub struct DiagnosticsCommandsPlugin;

impl Plugin for DiagnosticsCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Debug & Tooling", DIAGNOSTICS_COMMANDS)
            .unwrap_or_else(|e| panic!("DiagnosticsCommandsPlugin: {e}"));
        app.add_plugins(DiagnosticsOutcomePlugin);
    }
}

pub(super) fn parse_overlay(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    let (verb, arg) = match trimmed.split_once(char::is_whitespace) {
        Some((v, a)) => (v, a.trim()),
        None => (trimmed, ""),
    };
    let op = match verb.to_ascii_lowercase().as_str() {
        "" | "list" | "status" => OverlayOp::List,
        // A path is taken verbatim: overlay directories routinely contain
        // spaces, so splitting further would break more than it parsed.
        "add" if !arg.is_empty() => OverlayOp::Add(std::path::PathBuf::from(arg)),
        "add" => return extension_text("/overlay add: usage `add <dir>`".into()),
        "remove" | "rm" => match arg.parse::<usize>() {
            Ok(n) if n >= 1 => OverlayOp::Remove(n),
            _ => {
                return extension_text(format!(
                    "/overlay remove: want a 1-based index, got `{arg}`"
                ))
            }
        },
        "clear" | "off" => OverlayOp::Clear,
        "reset" | "auto" => OverlayOp::Reset,
        other => {
            return extension_text(format!(
                "/overlay: unknown `{other}` -- try list|add <dir>|remove <n>|clear|reset"
            ))
        }
    };
    SlashOutcome::Overlay(op)
}

pub(super) fn parse_actordiag(rest: &str) -> SlashOutcome {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" | "self" => SlashOutcome::ActorDiag { use_target: false },
        "t" | "target" => SlashOutcome::ActorDiag { use_target: true },
        other => extension_text(format!(
            "/actordiag: unknown `{other}` -- usage: /actordiag [target]"
        )),
    }
}

pub(super) fn parse_load_mmb(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let file_str = parts.next().unwrap_or("");
    let chunk_str = parts.next().unwrap_or("");
    if file_str.is_empty() || chunk_str.is_empty() {
        return extension_text("/load_mmb: usage `/load_mmb <file_id> <chunk_idx>`".into());
    }
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx: usize = match chunk_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb: bad chunk_idx `{chunk_str}`"));
        }
    };
    SlashOutcome::LoadMmb {
        file_id,
        chunk_idx,
        world_pos: self_pos,
        entity_id: None,
    }
}

pub(super) fn parse_load_mmb_on(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let entity_str = parts.next().unwrap_or("");
    let file_str = parts.next().unwrap_or("");
    let chunk_str = parts.next().unwrap_or("");
    if entity_str.is_empty() || file_str.is_empty() || chunk_str.is_empty() {
        return extension_text(
            "/load_mmb_on: usage `/load_mmb_on <entity_id> <file_id> <chunk_idx>`".into(),
        );
    }
    let entity_id: u32 = match entity_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad entity_id `{entity_str}`"));
        }
    };
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx: usize = match chunk_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mmb_on: bad chunk_idx `{chunk_str}`"));
        }
    };
    SlashOutcome::LoadMmb {
        file_id,
        chunk_idx,

        world_pos: WireVec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        entity_id: Some(entity_id),
    }
}

pub(super) fn parse_load_mzb(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let file_str = parts.next().unwrap_or("");
    if file_str.is_empty() {
        return extension_text("/load_mzb: usage `/load_mzb <file_id> [chunk_idx]`".into());
    }
    let file_id: u32 = match file_str.parse() {
        Ok(n) => n,
        Err(_) => {
            return extension_text(format!("/load_mzb: bad file_id `{file_str}`"));
        }
    };
    let chunk_idx = match parts.next() {
        None => None,
        Some(s) => match s.parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => {
                return extension_text(format!("/load_mzb: bad chunk_idx `{s}`"));
            }
        },
    };
    SlashOutcome::LoadMzb {
        file_id,
        chunk_idx,
        world_pos: self_pos,
    }
}

pub(super) fn parse_sub_area(rest: &str, self_pos: WireVec3) -> SlashOutcome {
    let arg = rest.trim();
    let op = match arg {
        "" => SubAreaOp::List,
        "here" => SubAreaOp::Here,
        _ => match parse_u32_auto_radix(arg) {
            Some(id) => SubAreaOp::Load(id),
            None => {
                return extension_text(format!(
                    "/subarea: bad sub-area id `{arg}` -- usage `/subarea [<sub_area_id>|here]`"
                ))
            }
        },
    };
    SlashOutcome::SubArea { op, self_pos }
}

pub(super) fn parse_fps(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let Some(arg) = parts.next() else {
        return extension_text("/fps: usage `/fps <max>` (0 or `off` disables the cap)".into());
    };
    if arg.eq_ignore_ascii_case("off") {
        return SlashOutcome::SetTargetFps(None);
    }
    match arg.parse::<u32>() {
        Ok(0) => SlashOutcome::SetTargetFps(None),
        Ok(n) => SlashOutcome::SetTargetFps(Some(n)),
        Err(_) => extension_text(format!(
            "/fps: `{arg}` is not a number (use `/fps <max>` or `/fps off`)"
        )),
    }
}

pub(super) fn parse_capture(rest: &str) -> SlashOutcome {
    let arg = rest.split_whitespace().next();
    match arg.map(str::to_ascii_lowercase).as_deref() {
        None | Some("toggle") => SlashOutcome::SetCaptureMode(None),
        Some("on") | Some("1") | Some("true") => SlashOutcome::SetCaptureMode(Some(true)),
        Some("off") | Some("0") | Some("false") => SlashOutcome::SetCaptureMode(Some(false)),
        Some(other) => extension_text(format!(
            "/capture: unknown arg `{other}` (use `on`, `off`, or `toggle`)"
        )),
    }
}

pub(super) fn parse_screenshot(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        SlashOutcome::Screenshot { path: None }
    } else {
        SlashOutcome::Screenshot {
            path: Some(trimmed.to_string()),
        }
    }
}

pub(super) fn parse_drawdistance(rest: &str) -> SlashOutcome {
    let mut parts = rest.split_whitespace();
    let sub = parts.next().unwrap_or("").to_ascii_lowercase();
    if sub.is_empty() {
        return SlashOutcome::SetDrawDistance(DrawDistanceOp::Show);
    }
    let value_str = parts.next().unwrap_or("");
    let value: f32 = match value_str.parse() {
        Ok(v) if v > 0.0 => v,
        _ => {
            return extension_text(format!(
                "/drawdistance: bad value `{value_str}` (expected positive number)"
            ));
        }
    };
    match sub.as_str() {
        "setworld" | "world" => SlashOutcome::SetDrawDistance(DrawDistanceOp::SetWorld(value)),
        "setmob" | "mob" => SlashOutcome::SetDrawDistance(DrawDistanceOp::SetMob(value)),
        other => extension_text(format!(
            "/drawdistance: unknown sub `{other}` (use setworld | setmob)"
        )),
    }
}

pub(super) fn parse_look(
    rest: &str,
    entities: &[WireEntity],
    self_pos: WireVec3,
    current_target: Option<u32>,
) -> SlashOutcome {
    use kuluu_snapshot::EntityLook;

    let ent: Option<&WireEntity> = if rest.is_empty() {
        current_target.and_then(|id| entities.iter().find(|e| e.id == id))
    } else if let Ok(idx) = rest.parse::<u16>() {
        entities.iter().find(|e| e.act_index == idx)
    } else {
        resolve_name(rest, entities, self_pos)
    };

    let Some(ent) = ent else {
        return extension_text(if rest.is_empty() {
            "/look: no target".into()
        } else {
            format!("/look: no entity '{rest}'")
        });
    };

    let name = ent.name.as_deref().unwrap_or("?");
    let body = match &ent.look {
        None => {
            "look: none decoded yet (entity hasn't sent a CHAR_NPC look-bearing tick)".to_string()
        }
        Some(EntityLook::Standard { modelid }) => {
            format!("look: STANDARD modelid={modelid} (0x{modelid:04X})")
        }
        Some(EntityLook::Appearance { modelid }) => format!("look: APPEARANCE modelid={modelid}"),
        Some(EntityLook::InitializedAppearance { modelid }) => {
            format!("look: INITIALIZED APPEARANCE modelid={modelid}")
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
        }) => format!(
            "look: EQUIPPED race={race} face={face} head=0x{head:04X} body=0x{body:04X} \
             hands=0x{hands:04X} legs=0x{legs:04X} feet=0x{feet:04X} \
             main=0x{main:04X} sub=0x{sub:04X} ranged=0x{ranged:04X}"
        ),
        Some(EntityLook::Door { size, .. }) => format!("look: DOOR (size={size})"),
        Some(EntityLook::Transport { size, .. }) => format!("look: TRANSPORT (size={size})"),
    };
    extension_text(format!("/look [{name}] {body}"))
}

pub(super) fn parse_zonegeom(rest: &str) -> SlashOutcome {
    use kuluu_render::dat_mzb::{CameraCollisionSource, ZoneGeomMode};
    let arg = rest.trim().to_ascii_lowercase();
    let mut tokens = arg.split_whitespace();
    let first = tokens.next().unwrap_or("");

    if matches!(first, "source" | "src" | "camsrc" | "camsource") {
        let src = match tokens.next().unwrap_or("") {
            "" | "toggle" => None,
            "mzb" => Some(CameraCollisionSource::Mzb),
            "mmb" => Some(CameraCollisionSource::Mmb),
            "both" => Some(CameraCollisionSource::Both),
            other => {
                return extension_text(format!(
                    "/zonegeom source: bad arg `{other}` (use mzb|mmb|both|toggle)"
                ));
            }
        };
        return SlashOutcome::SetCameraCollisionSource(src);
    }

    let setting = match first {
        "" | "toggle" => None,
        "off" | "false" | "0" => Some(ZoneGeomMode::Off),
        "collision" | "coll" => Some(ZoneGeomMode::Collision),
        "all" | "on" | "true" | "1" => Some(ZoneGeomMode::All),
        "camera" | "cam" => Some(ZoneGeomMode::Camera),
        other => {
            return extension_text(format!(
                "/zonegeom: bad arg `{other}` (use off|collision|all|camera|source|toggle)"
            ));
        }
    };
    SlashOutcome::SetZoneGeom(setting)
}

pub(super) fn parse_zoneline(rest: &str) -> SlashOutcome {
    use kuluu_render::ZoneLineDisplay;
    let op = match rest.trim().to_ascii_lowercase().as_str() {
        "" => ZoneLineOp::Status,
        "toggle" => ZoneLineOp::Toggle,
        "off" | "hide" | "none" => ZoneLineOp::Set(ZoneLineDisplay::Off),
        "pillar" | "column" | "on" => ZoneLineOp::Set(ZoneLineDisplay::Pillar),
        "gate" | "box" | "footprint" => ZoneLineOp::Set(ZoneLineDisplay::Gate),
        other => {
            return extension_text(format!(
                "/zoneline: unknown mode `{other}` (use off | pillar | gate | toggle)"
            ));
        }
    };
    SlashOutcome::SetZoneLines(op)
}

pub(super) fn parse_weather(rest: &str) -> SlashOutcome {
    use kuluu_snapshot::Weather;
    let arg = rest.trim();
    if arg.is_empty() {
        return extension_text(
            "/weather: usage `/weather <id|name>` -- 0..=19, or names like \
             none, sunshine, clouds, fog, rain, snow, thunderstorms, sand_storm, \
             auroras, gloom, darkness (see vendor/server/data/enums/weather.yaml)"
                .into(),
        );
    }
    if let Ok(n) = arg.parse::<u16>() {
        if n > 19 {
            return extension_text(format!("/weather: id {n} out of range (0..=19)"));
        }
        return SlashOutcome::SetWeatherClient(Weather::from_lsb(n));
    }
    let key: String = arg
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    let w = match key.as_str() {
        "none" | "clear" | "off" => Weather::None,
        "sunshine" | "sun" | "sunny" => Weather::Sunshine,
        "clouds" | "cloudy" | "cloud" => Weather::Clouds,
        "fog" | "foggy" => Weather::Fog,
        "hotspell" => Weather::HotSpell,
        "heatwave" => Weather::HeatWave,
        "rain" | "rainy" => Weather::Rain,
        "squall" => Weather::Squall,
        "duststorm" | "dust" => Weather::DustStorm,
        "sandstorm" | "sand" => Weather::SandStorm,
        "wind" | "windy" => Weather::Wind,
        "gales" | "gale" => Weather::Gales,
        "snow" | "snowy" => Weather::Snow,
        "blizzards" | "blizzard" => Weather::Blizzards,
        "thunder" => Weather::Thunder,
        "thunderstorms" | "thunderstorm" | "storm" => Weather::Thunderstorms,
        "auroras" | "aurora" => Weather::Auroras,
        "stellarglare" | "stellar" => Weather::StellarGlare,
        "gloom" => Weather::Gloom,
        "darkness" | "dark" => Weather::Darkness,
        // The four-char `weat/<tag>` DAT names, which is what the zone tree and
        // every log line actually call these. Resolved from the id table rather
        // than a second hand-written list, so the two cannot drift.
        _ => match key.as_bytes().try_into().ok().and_then(|tag: [u8; 4]| {
            (0u16..=19).find(|&n| ffxi_dat::weather::weather_type_id(n) == tag)
        }) {
            Some(n) => Weather::from_lsb(n),
            None => {
                return extension_text(format!(
                    "/weather: unknown weather `{arg}` (try a number 0..=19, a name like \
                     `rain`, or a DAT tag like `clod`)"
                ));
            }
        },
    };
    SlashOutcome::SetWeatherClient(w)
}

pub(super) fn parse_debugchat(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/debugchat: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetDebugChat(setting)
}

pub(super) fn parse_devhud(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/devhud: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetDevHud(setting)
}

pub(super) fn parse_netstat(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/netstat: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetNetStatus(setting)
}

pub(super) fn parse_noclip(rest: &str) -> SlashOutcome {
    let arg = rest.trim().to_ascii_lowercase();
    let setting = match arg.as_str() {
        "" | "toggle" => None,
        "on" | "true" | "1" => Some(true),
        "off" | "false" | "0" => Some(false),
        other => {
            return extension_text(format!("/noclip: bad arg `{other}` (use on|off|toggle)"));
        }
    };
    SlashOutcome::SetNoClip(setting)
}

pub(super) fn parse_renderscale(rest: &str) -> SlashOutcome {
    let a = rest.trim();
    if a.is_empty() {
        return SlashOutcome::SetRenderScale(None);
    }
    let raw = a.trim_end_matches('%').trim();
    match raw.parse::<f32>() {
        Ok(mut v) if v.is_finite() => {
            let entered_as_percent = v > 4.0;
            if entered_as_percent {
                v /= 100.0;
            }
            if (0.25..=2.0).contains(&v) {
                SlashOutcome::SetRenderScale(Some(v))
            } else {
                extension_text(format!(
                    "/renderscale: {:.0}% out of range (25-200%)",
                    v * 100.0
                ))
            }
        }
        _ => extension_text(format!(
            "/renderscale: bad value `{a}` (e.g. 75, 75%, 0.75, 1.0, 200)"
        )),
    }
}

pub(super) fn parse_lights(rest: &str) -> SlashOutcome {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return SlashOutcome::SetLights(LightsOp::Status);
    }
    let mut parts = trimmed.split_ascii_whitespace();
    let verb = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("");

    let toggle = |a: &str| -> Result<Option<bool>, ()> {
        match a.to_ascii_lowercase().as_str() {
            "" | "toggle" => Ok(None),
            "on" | "true" | "1" => Ok(Some(true)),
            "off" | "false" | "0" => Ok(Some(false)),
            _ => Err(()),
        }
    };

    match verb.as_str() {
        "on" | "off" | "toggle" => match toggle(&verb) {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Enable(v)),
            Err(()) => unreachable!(),
        },
        "shadowed" | "shadows" => match arg.parse::<u32>() {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Shadowed(v)),
            Err(_) => extension_text(format!("/lights shadowed: bad value `{arg}`")),
        },
        "flicker" => match toggle(arg) {
            Ok(v) => SlashOutcome::SetLights(LightsOp::Flicker(v)),
            Err(()) => extension_text(format!("/lights flicker: bad value `{arg}`")),
        },
        other => extension_text(format!(
            "/lights: unknown `{other}` (use on|off|shadowed N|flicker on|off)"
        )),
    }
}

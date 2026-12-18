//! Developer-tooling and overlay outcomes of the slash commands.

use super::*;

/// Whether the diagnostics plugin applies this outcome.
pub(super) fn is_tooling_outcome(outcome: &SlashOutcome) -> bool {
    matches!(
        outcome,
        SlashOutcome::ToggleNavmesh(_)
            | SlashOutcome::LoadMmb { .. }
            | SlashOutcome::DebugHeights
            | SlashOutcome::Screenshot { .. }
            | SlashOutcome::PlayBgm { .. }
            | SlashOutcome::PlaySfx { .. }
            | SlashOutcome::EndCutscene { .. }
            | SlashOutcome::SetTargetFps(_)
            | SlashOutcome::SetCaptureMode(_)
            | SlashOutcome::SetZoneGeom(_)
            | SlashOutcome::SetCameraCollisionSource(_)
            | SlashOutcome::SetDebugChat(_)
            | SlashOutcome::SetDevHud(_)
            | SlashOutcome::SetNetStatus(_)
            | SlashOutcome::SetNoClip(_)
            | SlashOutcome::SetVanaClock(_)
            | SlashOutcome::ClockQuery
            | SlashOutcome::SetRenderScale(_)
            | SlashOutcome::SetZoneLines(_)
            | SlashOutcome::SetLights(_)
            | SlashOutcome::SetMinimap(_)
            | SlashOutcome::ActorDiag { .. }
            | SlashOutcome::Overlay(_)
            | SlashOutcome::SetDrawDistance(_)
            | SlashOutcome::LoadMzb { .. }
            | SlashOutcome::SubArea { .. }
            | SlashOutcome::CopyToasts { .. }
    )
}

/// Applies the diagnostics outcomes written this frame, after the chat editor
/// has parsed its line.
pub(crate) fn apply_diagnostics_outcomes(
    mut messages: ResMut<Messages<crate::view_native::slash_commands::DiagnosticsOutcome>>,
    cmd_tx: Res<CommandTx>,
    target: Res<Target>,
    mut scene_state: ResMut<SceneState>,
    mut navmesh: NavmeshOverlay,
    mut slash_writers: SlashWriters,
    mut draw_distance: ResMut<kuluu_render::dat_mzb::DrawDistance>,
) {
    for crate::view_native::slash_commands::DiagnosticsOutcome(outcome) in messages.drain() {
        apply_tooling_outcome(
            outcome,
            &target,
            &cmd_tx.0,
            &mut scene_state,
            &mut navmesh.visible,
            &mut slash_writers,
            &mut draw_distance,
        );
    }
}

fn apply_tooling_outcome(
    outcome: SlashOutcome,
    target: &Target,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    navmesh_visible: &mut crate::view_native::navmesh_overlay::NavmeshOverlayVisible,
    slash_writers: &mut SlashWriters,
    draw_distance: &mut kuluu_render::dat_mzb::DrawDistance,
) -> Option<SlashOutcome> {
    match outcome {
        SlashOutcome::ToggleNavmesh(setting) => {
            let next = setting.unwrap_or(!navmesh_visible.0);
            navmesh_visible.0 = next;
            let label = if next { "ON" } else { "OFF" };
            push_system_chat_line(scene_state, format!("navmesh overlay: {label}"));
        }
        SlashOutcome::LoadMmb {
            file_id,
            chunk_idx,
            world_pos,
            entity_id,
        } => {
            let bevy_pos = kuluu_render::ffxi_to_bevy(world_pos);
            slash_writers.load_mmb.write(LoadMmbRequest {
                light_bindings: Default::default(),
                area_id: 0,
                file_id,
                chunk_idx,
                world_pos: bevy_pos,
                entity_id,
                parent: None,
                world_transform: None,
                lod: None,
                door: None,
                slot: kuluu_render::dat_mzb::ZONE_SLOT_MAIN,
                sub_area_link: 0,
                voyage_backdrop: false,
            });
            let label = match entity_id {
                Some(id) => format!("/load_mmb_on {id} {file_id} {chunk_idx}: spawning…"),
                None => format!("/load_mmb {file_id} {chunk_idx}: spawning…"),
            };
            push_system_chat_line(scene_state, label);
        }
        SlashOutcome::DebugHeights => {
            slash_writers.debug_heights.write(DebugHeightsRequest);
        }
        SlashOutcome::Screenshot { path } => {
            let resolved = path
                .map(std::path::PathBuf::from)
                .unwrap_or_else(crate::view_native::screenshot::next_default_path);
            slash_writers
                .screenshot
                .write(crate::view_native::screenshot::ScreenshotRequest::user_requested(resolved));
        }
        SlashOutcome::PlayBgm { track_id } => {
            slash_writers
                .event_log
                .recent
                .push_back(kuluu_snapshot::ViewerEvent::MusicChanged { slot: 0, track_id });
            push_system_chat_line(scene_state, format!("/bgm {track_id}: queued"));
        }
        SlashOutcome::PlaySfx { se_id } => {
            slash_writers
                .sfx_event
                .write(kuluu_render::audio::SfxEvent::new(se_id));
            push_system_chat_line(scene_state, format!("/sfx {se_id}: fired"));
        }
        SlashOutcome::EndCutscene { event_num } => {
            let resolved_csid = event_num
                .or_else(|| scene_state.snapshot.dialog.as_ref().map(|d| d.event_para))
                .or_else(|| {
                    scene_state
                        .snapshot
                        .zone_id
                        .and_then(crate::view_native::slash_commands::start_zone_cutscene)
                });
            let Some(csid) = resolved_csid else {
                push_system_chat_line(
                    scene_state,
                    "/endcutscene: no active event and current zone isn't a \
                     starting nation; pass an explicit CSID \
                     (`/endcutscene <csid>`) or use `/release`"
                        .into(),
                );
                return None;
            };

            let self_char_id = scene_state.snapshot.self_char_id;
            let self_act_index = self_char_id.and_then(|id| {
                scene_state
                    .snapshot
                    .entities
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| e.act_index)
            });
            match (self_char_id, self_act_index) {
                (Some(event_id), Some(act_index)) => {
                    push_system_chat_line(
                        scene_state,
                        format!(
                            "/endcutscene: sending EVENT_END (csid={csid}, \
                             unique_no=0x{event_id:08X}, act_index={act_index})"
                        ),
                    );
                    if let Err(e) = cmd_tx.try_send(AgentCommand::EndEventChoice {
                        event_id,
                        act_index,
                        event_num: csid,
                        choice: 0,
                    }) {
                        push_system_chat_line(
                            scene_state,
                            format!("/endcutscene: dropped (channel issue): {e}"),
                        );
                    }
                }
                _ => {
                    push_system_chat_line(
                        scene_state,
                        "/endcutscene: self entity not in snapshot yet — wait for \
                         zone-in to complete and retry"
                            .into(),
                    );
                }
            }
        }
        SlashOutcome::SetTargetFps(target) => {
            use bevy_framepace::Limiter;
            match target {
                Some(n) => {
                    slash_writers.framepace.limiter = Limiter::from_framerate(n as f64);
                    push_system_chat_line(scene_state, format!("/fps: capped at {n}"));
                }
                None => {
                    slash_writers.framepace.limiter = Limiter::Off;
                    push_system_chat_line(scene_state, "/fps: cap disabled".into());
                }
            }
        }
        SlashOutcome::SetCaptureMode(arg) => {
            use bevy_framepace::Limiter;
            let want_on = arg.unwrap_or(!slash_writers.capture_mode.active);
            if want_on == slash_writers.capture_mode.active {
                let label = if want_on { "on" } else { "off" };
                push_system_chat_line(
                    scene_state,
                    format!("/capture: already {label} (no change)"),
                );
            } else if want_on {
                slash_writers.capture_mode.restore_limiter =
                    Some(slash_writers.framepace.limiter.clone());
                slash_writers.framepace.limiter = Limiter::Off;
                if let Ok(mut window) = slash_writers.primary_window.single_mut() {
                    window.present_mode = PresentMode::Fifo;
                }
                slash_writers.capture_mode.active = true;
                push_system_chat_line(
                    scene_state,
                    "/capture: on (framepace off, present_mode=Fifo) — \
                     prefer OBS/Cmd+Shift+5 over QuickTime if recording still stalls"
                        .into(),
                );
            } else {
                let restored = slash_writers
                    .capture_mode
                    .restore_limiter
                    .take()
                    .unwrap_or(Limiter::Auto);
                slash_writers.framepace.limiter = restored;
                if let Ok(mut window) = slash_writers.primary_window.single_mut() {
                    window.present_mode = PresentMode::AutoVsync;
                }
                slash_writers.capture_mode.active = false;
                push_system_chat_line(scene_state, "/capture: off (settings restored)".into());
            }
        }
        SlashOutcome::SetZoneGeom(setting) => {
            let next = setting.unwrap_or_else(|| draw_distance.zone_geom_mode.cycle());
            draw_distance.zone_geom_mode = next;
            push_system_chat_line(scene_state, format!("/zonegeom: {}", next.label()));
        }
        SlashOutcome::SetCameraCollisionSource(setting) => {
            let next = setting.unwrap_or_else(|| draw_distance.camera_collision_source.cycle());
            draw_distance.camera_collision_source = next;
            push_system_chat_line(scene_state, format!("/zonegeom source: {}", next.label()));
        }
        other => {
            return apply_devpanel_outcome(other, target, scene_state, slash_writers, draw_distance)
        }
    }
    None
}

fn apply_devpanel_outcome(
    outcome: SlashOutcome,
    target: &Target,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
    draw_distance: &mut kuluu_render::dat_mzb::DrawDistance,
) -> Option<SlashOutcome> {
    match outcome {
        SlashOutcome::SetDebugChat(setting) => {
            let next = setting.unwrap_or(!slash_writers.graphics.debug_chat);
            slash_writers.graphics.debug_chat = next;
            push_system_chat_line(
                scene_state,
                format!("/debugchat: {}", if next { "on" } else { "off" }),
            );
        }
        SlashOutcome::SetDevHud(setting) => {
            let next = setting.unwrap_or(!slash_writers.hud_verbosity.dev_hud);
            slash_writers.hud_verbosity.dev_hud = next;
            slash_writers.hud_panels.perf = next;
            push_system_chat_line(
                scene_state,
                format!("/devhud: {}", if next { "on" } else { "off" }),
            );
        }
        SlashOutcome::SetNetStatus(setting) => {
            let next = setting.unwrap_or(!slash_writers.net_status_visible.0);
            slash_writers.net_status_visible.0 = next;
            push_system_chat_line(
                scene_state,
                format!("/netstat: {}", if next { "on" } else { "off" }),
            );
        }
        SlashOutcome::SetNoClip(setting) => {
            let next = setting.unwrap_or(!slash_writers.hud_panels.noclip);
            slash_writers.hud_panels.noclip = next;
            push_system_chat_line(
                scene_state,
                format!(
                    "/noclip: {} (wall collision {})",
                    if next { "on" } else { "off" },
                    if next { "bypassed" } else { "active" }
                ),
            );
        }
        SlashOutcome::SetVanaClock(setting) => {
            let next = setting.unwrap_or(!slash_writers.vana_clock_visible.0);
            slash_writers.vana_clock_visible.0 = next;
            push_system_chat_line(
                scene_state,
                format!("/clockwidget: {}", if next { "shown" } else { "hidden" }),
            );
        }
        SlashOutcome::ClockQuery => {
            let earth = slash_writers.vana_clock.earth_unix_secs_now();
            let local = chrono::Local::now();
            for line in clock_query_lines(earth, &local) {
                slash_writers.feedback.write(
                    crate::view_native::command_feedback::CommandFeedbackEmitted(
                        CommandFeedback::ModeLine {
                            log_mode: CLOCK_LOG_MODE,
                            text: line,
                        },
                    ),
                );
            }
        }
        SlashOutcome::SetRenderScale(setting) => {
            let g = &mut *slash_writers.graphics;
            if let Some(v) = setting {
                g.render_scale = v.clamp(0.25, 2.0);
                g.preset = kuluu_render::QualityPreset::Custom;
            }
            push_system_chat_line(
                scene_state,
                format!(
                    "/renderscale: {:.0}%{}",
                    g.render_scale() * 100.0,
                    if g.wants_render_scale() {
                        ""
                    } else {
                        " (native)"
                    }
                ),
            );
        }
        SlashOutcome::SetZoneLines(op) => {
            use crate::view_native::slash_commands::ZoneLineOp;
            use kuluu_render::ZoneLineDisplay;

            let g = &mut *slash_writers.graphics;
            let next = match op {
                ZoneLineOp::Status => g.zone_line_display,
                ZoneLineOp::Set(mode) => mode,
                ZoneLineOp::Toggle => match g.zone_line_display {
                    ZoneLineDisplay::Off => ZoneLineDisplay::Pillar,
                    ZoneLineDisplay::Pillar => ZoneLineDisplay::Gate,
                    ZoneLineDisplay::Gate => ZoneLineDisplay::Off,
                },
            };
            g.zone_line_display = next;
            push_system_chat_line(scene_state, format!("/zoneline: {}", next.label()));
        }
        SlashOutcome::SetLights(op) => {
            use crate::view_native::slash_commands::LightsOp;
            use kuluu_render::graphics_settings::{DynamicLights, SHADOWED_LIGHTS_SLOTS};

            let g = &mut *slash_writers.graphics;
            let chat = match op {
                LightsOp::Status => format!(
                    "/lights: {} · shadowed {} · flicker {}",
                    g.dynamic_lights.label(),
                    g.shadowed_lights,
                    if g.light_flicker { "on" } else { "off" },
                ),
                LightsOp::Enable(v) => {
                    let on = v.unwrap_or(!g.dynamic_lights.point_shadows_enabled());
                    g.dynamic_lights = if on {
                        DynamicLights::Enhanced
                    } else {
                        DynamicLights::Off
                    };
                    g.reconcile_fidelity();
                    format!("/lights: {}", g.dynamic_lights.label())
                }
                LightsOp::Shadowed(v) => {
                    let v = v.min(*SHADOWED_LIGHTS_SLOTS.last().unwrap_or(&0));
                    g.shadowed_lights = v;
                    format!("/lights shadowed: {v}")
                }
                LightsOp::Flicker(v) => {
                    let f = v.unwrap_or(!g.light_flicker);
                    g.light_flicker = f;
                    format!("/lights flicker: {}", if f { "on" } else { "off" })
                }
            };
            push_system_chat_line(scene_state, chat);
        }
        other => {
            return apply_overlay_outcome(other, target, scene_state, slash_writers, draw_distance)
        }
    }
    None
}

fn apply_overlay_outcome(
    outcome: SlashOutcome,
    target: &Target,
    scene_state: &mut SceneState,
    slash_writers: &mut SlashWriters,
    draw_distance: &mut kuluu_render::dat_mzb::DrawDistance,
) -> Option<SlashOutcome> {
    match outcome {
        SlashOutcome::SetMinimap(op) => {
            use crate::view_native::slash_commands::MinimapOp;
            use kuluu_render::minimap::MinimapMode;
            let zone = scene_state.snapshot.zone_id;
            let half = kuluu_render::minimap::zone_half_span(
                slash_writers
                    .minimap_state
                    .active_aabb(*slash_writers.minimap_mode),
            );
            let chat = match (op, slash_writers.minimap_widget.as_mut()) {
                (MinimapOp::Status, widget) => {
                    let resolved = slash_writers
                        .minimap_state
                        .resolved_mode(*slash_writers.minimap_mode);
                    let top_down = if slash_writers.minimap_state.aabb.is_some() {
                        "baked"
                    } else {
                        "not baked"
                    };
                    let visible =
                        widget.map_or_else(|| "unavailable".into(), |w| w.visible.0.to_string());
                    let cull = slash_writers.topdown_cull.as_ref().map_or_else(
                        || "unavailable".into(),
                        |p| format!("{:.1}", p.top_cull_yalms),
                    );
                    format!("/minimap: mode={:?}→{:?} visible={visible} cull={cull} zone={} | retail: {} | top-down: {top_down}",
                        *slash_writers.minimap_mode, resolved,
                        zone.map(|z| z.to_string()).unwrap_or_else(|| "—".into()),
                        minimap_retail_desc(&slash_writers.minimap_state, zone))
                }
                (MinimapOp::ModeTopDown, _) if slash_writers.topdown_cull.is_some() => {
                    *slash_writers.minimap_mode = MinimapMode::TopDown;
                    "/minimap: mode=top-down".into()
                }
                (MinimapOp::ModeRetail, _) => {
                    *slash_writers.minimap_mode = MinimapMode::Retail;
                    format!(
                        "/minimap: mode=retail | {}",
                        minimap_retail_desc(&slash_writers.minimap_state, zone)
                    )
                }
                (MinimapOp::ModeAuto, _) => {
                    *slash_writers.minimap_mode = MinimapMode::Auto;
                    "/minimap: mode=auto".into()
                }
                (MinimapOp::SetCull(v), _) => match slash_writers.topdown_cull.as_mut() {
                    Some(policy) => {
                        policy.top_cull_yalms = v;
                        format!("/minimap: cull={v:.1} yalms (re-baking next frame)")
                    }
                    None => "/minimap: top-down backend unavailable".into(),
                },
                (MinimapOp::ModeTopDown, _) => "/minimap: top-down backend unavailable".into(),
                (_, None) => "/minimap: minimap widget unavailable".into(),
                (MinimapOp::Show | MinimapOp::Hide | MinimapOp::Toggle, Some(w)) => {
                    w.visible.0 = match op {
                        MinimapOp::Toggle => !w.visible.0,
                        _ => op == MinimapOp::Show,
                    };
                    format!("/minimap: {}", if w.visible.0 { "shown" } else { "hidden" })
                }
                (MinimapOp::ZoomIn | MinimapOp::ZoomOut, Some(w)) => {
                    let factor = kuluu_render::minimap::ZOOM_STEP_FACTOR;
                    w.zoom.zoom_by(
                        if op == MinimapOp::ZoomIn {
                            1.0 / factor
                        } else {
                            factor
                        },
                        half,
                    );
                    w.view.idle_frames = 0;
                    format_zoom_status(&w.zoom)
                }
                (MinimapOp::ZoomFit, Some(w)) => {
                    w.zoom.radius_yalms = None;
                    w.view.idle_frames = 0;
                    "/minimap zoom: fit-to-zone".into()
                }
                (MinimapOp::ZoomSet(r), Some(w)) => {
                    let clamped = r.max(kuluu_render::minimap::ZOOM_MIN_RADIUS);
                    w.zoom.radius_yalms = Some(clamped);
                    w.view.idle_frames = 0;
                    format!("/minimap zoom: radius={clamped:.0} yalms")
                }
                (MinimapOp::ZoomReset, Some(w)) => {
                    *w.zoom = kuluu_render::minimap::MinimapZoom::default();
                    w.view.pan_offset_xz = bevy::math::Vec2::ZERO;
                    w.view.idle_frames = 0;
                    "/minimap zoom: reset to defaults".into()
                }
            };
            push_system_chat_line(scene_state, chat);
        }
        SlashOutcome::ActorDiag { use_target } => {
            let id = if use_target {
                target.id
            } else {
                scene_state.snapshot.self_char_id
            };
            let lines = match id {
                None if use_target => vec!["/actordiag: no target selected".to_string()],
                None => vec!["/actordiag: self id unknown (not in game yet?)".to_string()],
                Some(id) => match scene_state.snapshot.entities.iter().find(|e| e.id == id) {
                    None => vec![format!("/actordiag: entity {id} not in the snapshot")],
                    Some(e) => match &e.look {
                        None => vec![format!("/actordiag: entity {id} carries no look data")],
                        Some(look) => match slash_writers.dat_root.0.as_deref() {
                            Some(root) => kuluu_render::actor_diag::report(
                                root,
                                id,
                                e.name.as_deref().unwrap_or("?"),
                                look,
                            ),
                            None => vec!["/actordiag: no DAT install loaded".to_string()],
                        },
                    },
                },
            };
            for line in lines {
                push_system_chat_line(scene_state, line);
            }
        }
        SlashOutcome::Overlay(op) => {
            use crate::view_native::slash_commands::OverlayOp;
            let chat = match slash_writers.dat_root.0.as_ref() {
                None => "/overlay: no DAT install loaded".to_string(),
                Some(root) => {
                    let active = root.overlays();
                    let store = slash_writers.overlay_store.as_ref().map(|r| &r.store);
                    // `None` from the store means no override file, so the
                    // active list is whatever discovery found.
                    let overridden = store.and_then(|s| s.load().ok().flatten()).is_some();
                    let mut next: Option<Vec<std::path::PathBuf>> = None;
                    let mut reset = false;
                    let mut msg = match &op {
                        OverlayOp::List => {
                            let source = if overridden { "override" } else { "discovered" };
                            if active.is_empty() {
                                format!("/overlay: none active ({source})")
                            } else {
                                let list = active
                                    .iter()
                                    .enumerate()
                                    .map(|(i, p)| format!("  {}. {}", i + 1, p.display()))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                format!("/overlay: {} active ({source})\n{list}", active.len())
                            }
                        }
                        OverlayOp::Add(dir) => {
                            if !dir.is_dir() {
                                format!("/overlay add: not a directory: {}", dir.display())
                            } else {
                                let mut v = active.clone();
                                v.push(dir.clone());
                                let n = v.len();
                                next = Some(v);
                                format!("/overlay: added {} ({n} active)", dir.display())
                            }
                        }
                        OverlayOp::Remove(n) => match active.get(n - 1) {
                            None => {
                                format!("/overlay remove: no entry {n} (have {})", active.len())
                            }
                            Some(gone) => {
                                let gone = gone.display().to_string();
                                let mut v = active.clone();
                                v.remove(n - 1);
                                next = Some(v);
                                format!("/overlay: removed {gone}")
                            }
                        },
                        OverlayOp::Clear => {
                            next = Some(Vec::new());
                            "/overlay: cleared — the install's own DATs only".to_string()
                        }
                        OverlayOp::Reset => {
                            reset = true;
                            let found = ffxi_dat::archive::discover_overlays(root.root());
                            let n = found.len();
                            root.set_overlays(found);
                            format!("/overlay: back to discovery ({n} found)")
                        }
                    };

                    if let Some(v) = next {
                        root.set_overlays(v.clone());
                        match store {
                            Some(s) => {
                                if let Err(e) = s.save(&v) {
                                    msg.push_str(&format!("\n  (not saved: {e})"));
                                }
                            }
                            None => msg.push_str("\n  (not saved: no config dir)"),
                        }
                    }
                    if reset {
                        match store {
                            Some(s) => {
                                if let Err(e) = s.clear() {
                                    msg.push_str(&format!("\n  (override not removed: {e})"));
                                }
                            }
                            None => msg.push_str("\n  (no override file to remove)"),
                        }
                    }
                    if !matches!(op, OverlayOp::List) {
                        // Only later reads go through the new path; anything
                        // already decoded into an asset keeps the old bytes.
                        msg.push_str(
                            "\n  (already-loaded DAT assets keep the old bytes until reload)",
                        );
                    }
                    msg
                }
            };
            push_system_chat_line(scene_state, chat);
        }
        SlashOutcome::SetDrawDistance(op) => {
            use crate::view_native::slash_commands::DrawDistanceOp;
            match op {
                DrawDistanceOp::Show => {
                    push_system_chat_line(
                        scene_state,
                        format!(
                            "/drawdistance world={:.0} mob={:.0} (yalms)",
                            draw_distance.world, draw_distance.mob
                        ),
                    );
                }
                DrawDistanceOp::SetWorld(v) => {
                    draw_distance.world = v;
                    push_system_chat_line(
                        scene_state,
                        format!("/drawdistance: setworld {v:.0} yalms"),
                    );
                }
                DrawDistanceOp::SetMob(v) => {
                    draw_distance.mob = v;
                    push_system_chat_line(
                        scene_state,
                        format!("/drawdistance: setmob {v:.0} yalms"),
                    );
                }
            }
        }
        SlashOutcome::LoadMzb {
            file_id,
            chunk_idx,
            world_pos,
        } => {
            let bevy_pos = kuluu_render::ffxi_to_bevy(world_pos);
            slash_writers.load_mzb.write(LoadMzbRequest {
                file_id,
                chunk_idx,
                world_pos: bevy_pos,

                auto_loaded: false,
                slot: kuluu_render::dat_mzb::ZONE_SLOT_MAIN,
                active_sub_area: None,
            });
            let idx_desc = match chunk_idx {
                Some(i) => format!("chunk {i}"),
                None => "first MZB chunk".to_string(),
            };
            push_system_chat_line(
                scene_state,
                format!("/load_mzb {file_id} ({idx_desc}): spawning…"),
            );
        }
        SlashOutcome::SubArea { op, self_pos } => {
            apply_sub_area(
                op,
                self_pos,
                scene_state,
                slash_writers.dat_root.0.as_deref(),
                &mut slash_writers.set_sub_area,
            );
        }
        SlashOutcome::CopyToasts { n } => {
            apply_copy_toasts(n, scene_state);
        }
        other => return Some(other),
    }
    None
}

fn minimap_retail_desc(state: &kuluu_render::minimap::MinimapState, zone: Option<u16>) -> String {
    use kuluu_render::minimap::RetailStatus;
    let Some(z) = zone else {
        return "no active zone".into();
    };
    if state.retail_zone == Some(z) {
        match &state.retail_status {
            RetailStatus::Loaded => return "loaded".into(),
            RetailStatus::Failed(why) => return format!("unavailable — {why}"),
            RetailStatus::Idle => {}
        }
    }
    // The file id is not named here: the loader picks it out of the FFXiMain
    // zone-map record, and quoting the POLUtils table's id instead would report
    // a different map than the one being loaded (kuluu-bqm5).
    format!(
        "pending (zone {z}; img={} rzone={:?} failed={})",
        state.retail_image.is_some(),
        state.retail_zone,
        state.retail_failed_zones.contains(&z),
    )
}

/// Chat mode of the reference `/clock` lines.
const CLOCK_LOG_MODE: u8 = 140;

/// The two records the reference `/clock` prints: the Vana'diel line with its
/// indented moon line, then the Earth line in host local time.
fn clock_query_lines<Tz: chrono::TimeZone>(
    earth_unix_secs: u64,
    local: &chrono::DateTime<Tz>,
) -> [String; 2]
where
    Tz::Offset: std::fmt::Display,
{
    use kuluu_render::vana_time::{format_vana_time, VanaDate};
    let date = VanaDate::from_earth_unix(earth_unix_secs);
    let (phase, percent) = kuluu_render::sun_moon::moon_phase_label(earth_unix_secs);
    [
        format!(
            "Vana'diel: {}/{}/{}, {}, {}\n              {} ({}%)",
            date.year,
            date.month,
            date.day,
            date.weekday.name(),
            format_vana_time(earth_unix_secs),
            phase,
            percent
        ),
        format!("Earth: {}", local.format("%Y, %b. %-d %-H:%M:%S")),
    ]
}

#[cfg(test)]
mod clock_query_tests {
    use super::*;
    use chrono::TimeZone;

    /// The recorded reference answer is Vana'diel 1517/4/10 Windsday 6:20,
    /// waxing gibbous 83% (docs/slash-command-november-retrial-observations.json).
    #[test]
    fn clock_query_prints_the_reference_lines() {
        use kuluu_render::vana_time::{
            EARTH_EPOCH_UNIX, EARTH_SECS_PER_VANA_DAY, VANA_BASE_YEAR, VANA_DAYS_PER_YEAR,
        };
        let days = (1517 - VANA_BASE_YEAR) * VANA_DAYS_PER_YEAR + 3 * 30 + 9;
        let at = EARTH_EPOCH_UNIX + days * EARTH_SECS_PER_VANA_DAY + (6 * 3600 + 20 * 60) / 25;
        let local = chrono::Utc
            .with_ymd_and_hms(2026, 11, 20, 15, 53, 37)
            .unwrap();
        let lines = clock_query_lines(at, &local);
        assert_eq!(
            lines[0],
            "Vana'diel: 1517/4/10, Windsday, 6:20\n              Waxing Gibbous (83%)"
        );
        assert_eq!(lines[1], "Earth: 2026, Nov. 20 15:53:37");
        let single = chrono::Utc.with_ymd_and_hms(2026, 11, 2, 4, 5, 6).unwrap();
        assert_eq!(
            clock_query_lines(at, &single)[1],
            "Earth: 2026, Nov. 2 4:05:06"
        );
    }
}

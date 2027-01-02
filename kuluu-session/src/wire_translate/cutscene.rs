use kuluu_snapshot as wire;

pub(crate) fn cutscene_actor_to_wire(a: crate::state::CutsceneActor) -> wire::CutsceneActor {
    match a {
        crate::state::CutsceneActor::LocalPlayer => wire::CutsceneActor::LocalPlayer,
        crate::state::CutsceneActor::Entity { server_id } => {
            wire::CutsceneActor::Entity { server_id }
        }
    }
}

pub(super) fn cutscene_cue_to_wire(cue: crate::state::CutsceneCue) -> wire::CutsceneCue {
    use crate::state::CutsceneCue as Cue;
    match cue {
        Cue::ActorMotion {
            actor,
            partner,
            key,
        } => wire::CutsceneCue::ActorMotion {
            actor: cutscene_actor_to_wire(actor),
            partner: cutscene_actor_to_wire(partner),
            key,
        },
        Cue::Scheduler {
            dat_id,
            actor,
            partner,
            tag,
            duration,
        } => wire::CutsceneCue::Scheduler {
            dat_id,
            actor: cutscene_actor_to_wire(actor),
            partner: cutscene_actor_to_wire(partner),
            tag,
            duration,
        },
        Cue::ActorHide { target, hide } => wire::CutsceneCue::ActorHide {
            target: cutscene_actor_to_wire(target),
            hide,
        },
        Cue::Transpar {
            target,
            end_alpha,
            duration_frames,
        } => wire::CutsceneCue::Transpar {
            target: cutscene_actor_to_wire(target),
            end_alpha,
            duration_frames,
        },
        Cue::CameraLock { lock } => wire::CutsceneCue::CameraLock { lock },
        Cue::CameraSeat { at_end } => wire::CutsceneCue::CameraSeat { at_end },
        Cue::CameraKept => wire::CutsceneCue::CameraKept,
        Cue::SelfPlaced { x, z } => wire::CutsceneCue::SelfPlaced { x, z },
        Cue::LocalMode { mode } => wire::CutsceneCue::LocalMode { mode },
        Cue::ServerMode { mode } => wire::CutsceneCue::ServerMode { mode },
        Cue::EventParticipant { server_id } => wire::CutsceneCue::EventParticipant { server_id },
        Cue::PlayerControl { locked } => wire::CutsceneCue::PlayerControl { locked },
        Cue::PresentationKeep => wire::CutsceneCue::PresentationKeep,
        Cue::ScreenColourHold => wire::CutsceneCue::ScreenColourHold,
        Cue::DoorStatusKept { actor, status } => wire::CutsceneCue::DoorStatusKept {
            actor: cutscene_actor_to_wire(actor),
            status,
        },
        Cue::ActorAnimationSpeed { actor, speed } => wire::CutsceneCue::ActorAnimationSpeed {
            actor: cutscene_actor_to_wire(actor),
            speed,
        },
        Cue::SoundEffectLimit { raised } => wire::CutsceneCue::SoundEffectLimit { raised },
        Cue::HudHide { hide } => wire::CutsceneCue::HudHide { hide },
        Cue::KeyItemView { id } => wire::CutsceneCue::KeyItemView { id },
        Cue::TargetGauge { gauge } => wire::CutsceneCue::TargetGauge { gauge },
        Cue::ActorModelsReleased => wire::CutsceneCue::ActorModelsReleased,
        Cue::CameraOffset {
            x_milli,
            y_milli,
            z_milli,
        } => wire::CutsceneCue::CameraOffset {
            x_milli,
            y_milli,
            z_milli,
        },
        Cue::SceneMapLoad { map } => wire::CutsceneCue::SceneMapLoad { map },
        Cue::SceneMapRestore => wire::CutsceneCue::SceneMapRestore,
        Cue::ActorAttachmentsReleased => wire::CutsceneCue::ActorAttachmentsReleased,
        Cue::SceneReset => wire::CutsceneCue::SceneReset,
        Cue::SceneSubArea { sub_area } => wire::CutsceneCue::SceneSubArea { sub_area },
        Cue::WeatherFactorHold { hold } => wire::CutsceneCue::WeatherFactorHold { hold },
        Cue::WindOverride { base, width } => wire::CutsceneCue::WindOverride { base, width },
        Cue::WeatherOverride {
            weather,
            fade_seconds,
        } => wire::CutsceneCue::WeatherOverride {
            weather,
            fade_seconds,
        },
        Cue::WeatherRestore => wire::CutsceneCue::WeatherRestore,
        Cue::ActorEventField { actor, change } => wire::CutsceneCue::ActorEventField {
            actor: cutscene_actor_to_wire(actor),
            change,
        },
        Cue::ActorFlag { target, flag, set } => wire::CutsceneCue::ActorFlag {
            target: cutscene_actor_to_wire(target),
            flag,
            set,
        },
        Cue::ClockHold {
            stop,
            hour,
            minute,
            day_from_epoch,
        } => wire::CutsceneCue::ClockHold {
            stop,
            hour,
            minute,
            day_from_epoch,
        },
        Cue::Mount {
            target,
            status_event,
            mount_id,
        } => wire::CutsceneCue::Mount {
            target: cutscene_actor_to_wire(target),
            status_event,
            mount_id,
        },
        Cue::ExtScheduler {
            motion,
            actor,
            partner,
            key,
        } => wire::CutsceneCue::ExtScheduler {
            motion,
            actor: cutscene_actor_to_wire(actor),
            partner: cutscene_actor_to_wire(partner),
            key,
        },
        Cue::ZoneScheduler {
            key,
            actor,
            partner,
            zone_id,
        } => wire::CutsceneCue::ZoneScheduler {
            key,
            actor: cutscene_actor_to_wire(actor),
            partner: cutscene_actor_to_wire(partner),
            zone_id,
        },
        Cue::ActorMove {
            actor,
            x,
            y,
            z,
            heading,
            speed,
            spatial,
        } => wire::CutsceneCue::ActorMove {
            actor: cutscene_actor_to_wire(actor),
            x,
            y,
            z,
            heading,
            speed,
            spatial,
        },
        Cue::ActorPlace {
            actor,
            x,
            y,
            z,
            heading,
        } => wire::CutsceneCue::ActorPlace {
            actor: cutscene_actor_to_wire(actor),
            x,
            y,
            z,
            heading,
        },
        Cue::ActorTransform {
            actor,
            x,
            y,
            z,
            heading,
        } => wire::CutsceneCue::ActorTransform {
            actor: cutscene_actor_to_wire(actor),
            x,
            y,
            z,
            heading,
        },
        Cue::ActorFace { actor, heading } => wire::CutsceneCue::ActorFace {
            actor: cutscene_actor_to_wire(actor),
            heading,
        },
        Cue::ActorTurn { actor, heading } => wire::CutsceneCue::ActorTurn {
            actor: cutscene_actor_to_wire(actor),
            heading,
        },
        Cue::ActorLookAt {
            actor,
            target,
            turn_step,
            ..
        } => wire::CutsceneCue::ActorLookAt {
            actor: cutscene_actor_to_wire(actor),
            target: cutscene_actor_to_wire(target),
            turn_step,
        },
        Cue::ActorStopAction { actor, key } => wire::CutsceneCue::ActorStopAction {
            actor: cutscene_actor_to_wire(actor),
            key,
        },
        Cue::ActorIdleMotion { actor, key } => wire::CutsceneCue::ActorIdleMotion {
            actor: cutscene_actor_to_wire(actor),
            key,
        },
        Cue::EntityName { actor, name } => wire::CutsceneCue::EntityName {
            actor: cutscene_actor_to_wire(actor),
            name,
        },
    }
}

/// The local player's mount. A live cutscene mount write names its chocobo's
/// parts ahead of the server's words. Those words outlast a dismount, so a
/// cutscene chocobo reads them only while the server has the player on one.
pub(super) fn self_mount_to_wire(s: &crate::state::SessionState) -> Option<wire::Mount> {
    let personal = || {
        super::personal_chocobo_mount(ffxi_proto::decode::ChocoboWords {
            index: s.self_ridden_chocobo_index,
            properties: s.self_chocobo_properties,
        })
    };
    let parts = if s.cs_mount_armed {
        s.cs_chocobo_parts
            .or_else(|| personal().filter(|_| s.self_chocobo_index != 0))
    } else {
        personal()
    };
    super::with_personal_parts(
        super::mount_to_wire(s.presented_server_status(), s.self_mount_id),
        parts,
    )
}

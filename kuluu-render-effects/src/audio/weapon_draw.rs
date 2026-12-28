//! Weapon draw and sheathe sounds.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile, silent
//! sound log): engaging with a Bronze Sword requests se006065, and the battle end requests
//! se006066 before the zone music returns. Unarmed, the pair is se006083 and se006084.
//!
//! The sound is a stage of the draw and sheathe routines, not a call on the status change.
//! The draw routine `in n` and the sheathe routine `out n` start the sub-routines `sinr`
//! and `sotr` 36 routine frames in. Both ship in the main-hand weapon's DAT, or in the
//! fists DAT when the hand is empty. Each holds one sound-on-caster stage. So the id is
//! game data per weapon model: the sword models name 6065/6066 and the fists 6083/6084,
//! the two observed pairs. Other weapon models name ids from 6067 to 6080; those are read
//! from the DATs and not observed in a trial.
//!
//! The engage machine in [`kuluu_render_actors::ffxi_actor_render`] owns the routine clock. It releases
//! each sound stage when the clock reaches it. This plugin resolves the stage against the
//! actor's own assets, then the global effect directory, and requests the sound at the
//! actor. Every rendered actor plays its own draw and sheathe, as any routine stage does.

use bevy::prelude::*;
use ffxi_dat::scheduler::{StageKind, TimedStage, PLAYER_ONLY_SOUND_OPCODE};

use super::SfxEvent;
use crate::scheduler_runtime::{ActionAssets, GlobalEffectDir};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::components::IsSelf;

/// The sound a reached draw or sheathe stage requests, or `None` when no tier resolves it
/// or a player-only stage runs on another actor. `tiers` is searched in order.
pub fn engage_stage_sound(
    stage: &TimedStage,
    tiers: &[&ActionAssets],
    is_self: bool,
    at: Vec3,
) -> Option<SfxEvent> {
    let kind = stage.stage.kind;
    if !matches!(
        kind,
        StageKind::SoundOnCaster | StageKind::SoundOnTarget | StageKind::SoundNonPositional
    ) {
        return None;
    }
    if stage.stage.raw_type == PLAYER_ONLY_SOUND_OPCODE && !is_self {
        return None;
    }
    let res = tiers.iter().find_map(|a| {
        ffxi_dat::action::resolve_stage_to_se(
            &stage.stage.id,
            kind,
            &a.generators,
            &a.sound_defs,
            &a.seps,
            stage.stage.sound_range,
        )
    })?;
    if kind == StageKind::SoundNonPositional {
        return Some(SfxEvent::new(res.se_id));
    }
    let weight = if res.attached {
        super::ATTACHED_VERTICAL_WEIGHT
    } else {
        super::UNATTACHED_VERTICAL_WEIGHT
    };
    // The draw routine has no target, so an on-target stage sounds at the actor too.
    Some(SfxEvent::at_ranged(
        res.se_id, at, res.near, res.far, weight,
    ))
}

/// Requests the draw and sheathe sound stages each actor's engage machine reached this frame.
pub fn emit_engage_sounds(
    mut q_actors: Query<(&mut FfxiRenderActor, &GlobalTransform, Option<&ChildOf>)>,
    q_self: Query<(), With<IsSelf>>,
    global: Option<Res<GlobalEffectDir>>,
    mut writer: MessageWriter<SfxEvent>,
) {
    for (mut actor, xf, parent) in &mut q_actors {
        // Read through the `Mut` first so an idle actor is not marked changed.
        if !actor.has_due_engage_sounds() {
            continue;
        }
        let stages = actor.take_due_engage_sounds();
        let is_self = parent.is_some_and(|p| q_self.contains(p.parent()));
        let mut tiers = vec![actor.action_assets()];
        tiers.extend(global.as_deref().map(|g| &g.assets));
        for stage in &stages {
            if let Some(ev) = engage_stage_sound(stage, &tiers, is_self, xf.translation()) {
                writer.write(ev);
            }
        }
    }
}

/// Baseline draw and sheathe sounds for every rendered actor. Added by `system_sound::AudioPlugins`.
pub struct WeaponDrawSoundPlugin;

impl Plugin for WeaponDrawSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            emit_engage_sounds
                .after(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors)
                .before(super::play_sfx_system),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::SchedulerStage;
    use std::collections::HashMap;

    const SINR_SE: u32 = 6065;

    fn stage(kind: StageKind, raw_type: u8, id: [u8; 4]) -> TimedStage {
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                target_height: None,
                routine_call: 0,
                animation_mode: None,
                hand: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind,
                raw_type,
                delay_frames: 0,
                duration_frames: 0,
                id,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    fn sep_assets(stage_id: [u8; 4], se_id: u32) -> ActionAssets {
        let mut body = [0u8; 12];
        body[8..12].copy_from_slice(&se_id.to_le_bytes());
        ActionAssets {
            seps: HashMap::from([(
                stage_id,
                ffxi_dat::sep::Sep::parse(stage_id, &body).unwrap(),
            )]),
            ..Default::default()
        }
    }

    #[test]
    fn a_caster_sound_stage_requests_its_sep_at_the_actor() {
        let weapon = sep_assets(*b"sinr", SINR_SE);
        let at = Vec3::new(1.0, 2.0, 3.0);
        let ev = engage_stage_sound(
            &stage(StageKind::SoundOnCaster, 0x0A, *b"sinr"),
            &[&weapon],
            false,
            at,
        )
        .expect("the weapon DAT resolves sinr");
        assert_eq!(ev.se_id, SINR_SE);
        assert_eq!(ev.emitter, Some(at));
    }

    #[test]
    fn the_first_tier_that_holds_the_sep_wins() {
        let weapon = sep_assets(*b"sinr", SINR_SE);
        let global = sep_assets(*b"sinr", 1);
        let empty = ActionAssets::default();
        let got = |tiers: &[&ActionAssets]| {
            engage_stage_sound(
                &stage(StageKind::SoundOnCaster, 0x0A, *b"sinr"),
                tiers,
                true,
                Vec3::ZERO,
            )
            .map(|e| e.se_id)
        };
        assert_eq!(got(&[&weapon, &global]), Some(SINR_SE));
        assert_eq!(got(&[&empty, &global]), Some(1));
        assert_eq!(got(&[&empty]), None);
    }

    #[test]
    fn a_player_only_stage_sounds_at_the_local_actor() {
        let assets = sep_assets(*b"snd0", 77);
        let s = stage(StageKind::SoundOnTarget, PLAYER_ONLY_SOUND_OPCODE, *b"snd0");
        assert!(engage_stage_sound(&s, &[&assets], false, Vec3::ONE).is_none());
        let ev = engage_stage_sound(&s, &[&assets], true, Vec3::ONE).expect("self plays it");
        assert_eq!((ev.se_id, ev.emitter), (77, Some(Vec3::ONE)));
    }

    #[test]
    fn a_non_sound_stage_requests_nothing() {
        let assets = sep_assets(*b"sinr", SINR_SE);
        assert!(engage_stage_sound(
            &stage(StageKind::Motion, 0x05, *b"sinr"),
            &[&assets],
            true,
            Vec3::ZERO
        )
        .is_none());
    }
}

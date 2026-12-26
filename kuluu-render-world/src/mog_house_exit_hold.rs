//! The Mog House exit hold: what the client does from the confirm of an exit or
//! floor change at the Mog House door to the zone change.
//!
//! Observed in the pinned reference
//! (docs/mog-house-door-swing-kuluu-check-implement-084c-w39-20261224.json,
//! `reference_fade_curve`): the HUD stays drawn, the door menu, Target box and
//! target cursor included, for about 1.22 s. It then closes, and the scene
//! fades to black over about 1.03 s. Not observed: whether the player can move
//! in this span, what a refusal does and what a lost answer does. For those
//! this plugin does what [`crate::zone_line_hold`] does.
//!
//! The session keeps the menu open for the same span, sends the request only
//! when the screen is black and reports the zone change no earlier than that
//! (`kuluu_session`). This plugin owns the player hold, the HUD reason, the
//! fade and the release of the target.

use bevy::prelude::*;
use kuluu_snapshot::{ViewerEvent, MOG_HOUSE_EXIT_FADE_SECS, MOG_HOUSE_EXIT_HUD_CLOSE_SECS};

use crate::cutscene::{CutsceneSet, FadeProgram, FadeStep, ScreenFade, SCREEN_TINT_IDENTITY};
use crate::zone_doors::MogHouseExitChosen;
use crate::zone_line_hold::{fade_to, ZONE_LINE_FADE_IN_SECS, ZONE_LINE_HOLD_TIMEOUT_SECS};
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::hud_hide::HudHidden;

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    elapsed: f32,
    zone_generation: u64,
    hud_closed: bool,
}

/// The exit fade in flight, if any. While it is set the local player does not
/// move and the door menu takes no input.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct MogHouseExitHold {
    run: Option<Run>,
}

impl MogHouseExitHold {
    pub fn holds_player(&self) -> bool {
        self.run.is_some()
    }

    /// Starts the hold at the confirm, while the snapshot's zone generation was
    /// `zone_generation`.
    pub fn begin(&mut self, zone_generation: u64) {
        self.run = Some(Run {
            elapsed: 0.0,
            zone_generation,
            hud_closed: false,
        });
    }
}

/// Owns [`MogHouseExitHold`], the HUD's Mog House exit reason and the exit
/// fade.
pub struct MogHouseExitHoldPlugin;

impl Plugin for MogHouseExitHoldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MogHouseExitHold>()
            .init_resource::<HudHidden>()
            .init_resource::<ScreenFade>()
            .init_resource::<Target>()
            .init_resource::<LockOn>()
            .add_message::<MogHouseExitChosen>()
            .add_systems(
                Update,
                mog_house_exit_hold_system.before(CutsceneSet::Control),
            );
    }
}

/// The fade program starts at the confirm and waits out the HUD span itself, so
/// its timing does not depend on the frame that closes the HUD.
fn exit_fade() -> FadeProgram {
    FadeProgram {
        steps: vec![FadeStep {
            start_secs: MOG_HOUSE_EXIT_HUD_CLOSE_SECS,
            duration_secs: MOG_HOUSE_EXIT_FADE_SECS,
            dest: BLACK,
        }],
    }
}

fn release(hold: &mut MogHouseExitHold, hidden: &mut HudHidden) {
    hold.run = None;
    hidden.mog_house_exit = false;
}

/// The session boundary's release, for the app to run when it leaves the game.
pub fn release_mog_house_exit_hold(
    hold: Option<ResMut<MogHouseExitHold>>,
    hidden: Option<ResMut<HudHidden>>,
    fade: Option<ResMut<ScreenFade>>,
) {
    let (Some(mut hold), Some(mut hidden)) = (hold, hidden) else {
        return;
    };
    if !hold.holds_player() {
        return;
    }
    release(&mut hold, &mut hidden);
    if let Some(mut fade) = fade {
        fade.clear();
    }
}

pub fn mog_house_exit_hold_system(
    time: Res<Time>,
    mut chosen: MessageReader<MogHouseExitChosen>,
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut hold: ResMut<MogHouseExitHold>,
    mut hidden: ResMut<HudHidden>,
    mut fade: ResMut<ScreenFade>,
    mut target: ResMut<Target>,
    mut lock_on: ResMut<LockOn>,
    mut last_seen: Local<u64>,
) {
    let confirmed = chosen.read().count() > 0;
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let skip = events.recent.len() - new_count;
    let ended = events.recent.iter().skip(skip).any(|event| {
        matches!(
            event,
            ViewerEvent::ZoneLineRefused | ViewerEvent::Disconnected { .. }
        )
    });

    let Some(mut run) = hold.run else {
        if confirmed {
            hold.begin(state.snapshot.zone_generation);
            fade.start(&exit_fade());
        }
        return;
    };
    // The zone change takes the screen over: its own loading presentation
    // clears the fade. The generation changes before that presentation hides the
    // HUD, so the HUD reason stays until it does.
    if state.snapshot.zone_generation != run.zone_generation && hidden.zone_load {
        release(&mut hold, &mut hidden);
        return;
    }
    run.elapsed += time.delta_secs();
    if ended || run.elapsed >= ZONE_LINE_HOLD_TIMEOUT_SECS {
        if !ended {
            warn!("mog house exit got no answer; releasing the hold");
        }
        release(&mut hold, &mut hidden);
        fade.start(&fade_to(SCREEN_TINT_IDENTITY, ZONE_LINE_FADE_IN_SECS));
        return;
    }
    if !run.hud_closed && run.elapsed >= MOG_HOUSE_EXIT_HUD_CLOSE_SECS {
        run.hud_closed = true;
        hidden.mog_house_exit = true;
        target.id = None;
        lock_on.target_id = None;
    }
    hold.run = Some(run);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const DOOR: u32 = kuluu_snapshot::MH_DOOR_NPC_ID;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .add_plugins(MogHouseExitHoldPlugin);
        app.world_mut().resource_mut::<Target>().id = Some(DOOR);
        app.update();
        app
    }

    fn confirm(app: &mut App) {
        app.world_mut().write_message(MogHouseExitChosen);
        app.update();
    }

    /// Runs the hold and the fade `secs` further.
    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.world_mut().resource_mut::<ScreenFade>().tick(secs);
        app.update();
    }

    fn held(app: &App) -> bool {
        app.world().resource::<MogHouseExitHold>().holds_player()
    }

    fn hud_closed(app: &App) -> bool {
        app.world().resource::<HudHidden>().mog_house_exit
    }

    fn opacity(app: &App) -> f32 {
        app.world().resource::<ScreenFade>().opacity()
    }

    #[test]
    fn the_screen_follows_the_reference_curve() {
        let mut app = app();
        confirm(&mut app);
        assert!(held(&app));
        let mut now = 0.0;
        for (at, expected) in [
            (0.0, 0.0),
            (1.20, 0.0),
            (1.475, 0.25),
            (1.735, 0.50),
            (1.99, 0.75),
            (2.25, 1.0),
            (3.5, 1.0),
        ] {
            step(&mut app, at - now);
            now = at;
            assert!(
                (opacity(&app) - expected).abs() <= 0.05,
                "t={at}: {} != {expected}",
                opacity(&app)
            );
        }
        assert!(held(&app), "a late answer keeps the screen black");
    }

    #[test]
    fn the_hud_and_the_target_stay_until_the_close() {
        let mut app = app();
        confirm(&mut app);
        step(&mut app, 1.20);
        assert!(!hud_closed(&app));
        assert_eq!(app.world().resource::<Target>().id, Some(DOOR));
        step(&mut app, 0.05);
        assert!(hud_closed(&app));
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn a_zone_change_ends_the_hold() {
        let mut app = app();
        confirm(&mut app);
        step(&mut app, 2.5);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(hud_closed(&app), "no loading presentation owns the HUD yet");
        app.world_mut().resource_mut::<HudHidden>().zone_load = true;
        app.update();
        assert!(!held(&app));
        assert!(!hud_closed(&app));
    }

    #[test]
    fn a_refusal_a_disconnect_and_no_answer_give_the_screen_back() {
        for event in [
            Some(ViewerEvent::ZoneLineRefused),
            Some(ViewerEvent::Disconnected {
                reason: "test".into(),
            }),
            None,
        ] {
            let mut app = app();
            confirm(&mut app);
            step(&mut app, 2.5);
            match event {
                Some(event) => {
                    app.world_mut().resource_mut::<EventLog>().push(event);
                    app.update();
                }
                None => step(&mut app, ZONE_LINE_HOLD_TIMEOUT_SECS),
            }
            assert!(!held(&app));
            assert!(!hud_closed(&app));
            app.world_mut()
                .resource_mut::<ScreenFade>()
                .tick(ZONE_LINE_FADE_IN_SECS);
            assert!(app.world().resource::<ScreenFade>().is_clear());
        }
    }

    #[test]
    fn leaving_the_game_releases_the_hold() {
        let mut app = app();
        confirm(&mut app);
        step(&mut app, 2.5);
        app.world_mut()
            .run_system_cached(release_mog_house_exit_hold)
            .expect("release runs");
        assert!(!held(&app));
        assert!(!hud_closed(&app));
        assert!(app.world().resource::<ScreenFade>().is_clear());
    }
}

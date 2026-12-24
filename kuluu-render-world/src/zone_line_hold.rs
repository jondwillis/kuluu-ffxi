//! The zone-line hold: what the client does between crossing a zone line's
//! trigger and the server's answer to its 0x05E request.
//!
//! Observed in the pinned reference (forced refusals at the Southern San
//! d'Oria east gate, game 30261102_0): on entry, movement stops even with a
//! key held, the HUD hides at once and the screen fades to black. The request
//! leaves 1.2-1.5 s later, near full black. A refusal brings the HUD back at
//! once and the scene is mostly faded in about 0.4 s after the reply. An
//! accepted request stays black into the zone change, which owns the screen
//! from there.
//!
//! The session holds the request itself (`kuluu_session::reactor`); this
//! plugin owns the player hold, the HUD reason and the fade.

use bevy::prelude::*;
use kuluu_snapshot::ViewerEvent;

use crate::cutscene::{FadeProgram, FadeStep, ScreenFade, SCREEN_TINT_IDENTITY};
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_ui::hud_hide::HudHidden;

/// The fade to black on entry. The reference screen reaches black as the
/// request leaves, about 1.2 s after the trigger.
pub const ZONE_LINE_FADE_OUT_SECS: f32 = 1.2;

/// The fade back in after a refusal.
pub const ZONE_LINE_FADE_IN_SECS: f32 = 0.5;

/// Longest hold with no answer. The server answers a request in well under a
/// second and an accepted one changes zone within a few; past this the
/// answer was lost, and the player gets the world back rather than a black
/// screen nothing owns.
pub const ZONE_LINE_HOLD_TIMEOUT_SECS: f32 = 12.0;

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The zone line whose request is in flight, if any. While it is set the
/// local player does not move.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct ZoneLineHold {
    line_id: Option<u32>,
    held_secs: f32,
    zone_generation: u64,
}

impl ZoneLineHold {
    pub fn holds_player(&self) -> bool {
        self.line_id.is_some()
    }

    pub fn line_id(&self) -> Option<u32> {
        self.line_id
    }

    /// Starts holding for `line_id`, entered while the snapshot's zone
    /// generation was `zone_generation`.
    pub fn begin(&mut self, line_id: u32, zone_generation: u64) {
        self.line_id = Some(line_id);
        self.held_secs = 0.0;
        self.zone_generation = zone_generation;
    }
}

/// Owns [`ZoneLineHold`], the HUD's zoning reason and the zone-line fades.
pub struct ZoneLineHoldPlugin;

impl Plugin for ZoneLineHoldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneLineHold>()
            .init_resource::<HudHidden>()
            .init_resource::<ScreenFade>()
            .add_systems(Update, zone_line_hold_system);
    }
}

pub(crate) fn fade_to(dest: [f32; 4], secs: f32) -> FadeProgram {
    FadeProgram {
        steps: vec![FadeStep {
            start_secs: 0.0,
            duration_secs: secs,
            dest,
        }],
    }
}

fn release(hold: &mut ZoneLineHold, hidden: &mut HudHidden) {
    hold.line_id = None;
    hold.held_secs = 0.0;
    hidden.zoning = false;
}

pub fn zone_line_hold_system(
    time: Res<Time>,
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut hold: ResMut<ZoneLineHold>,
    mut hidden: ResMut<HudHidden>,
    mut fade: ResMut<ScreenFade>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let skip = events.recent.len() - new_count;
    for event in events.recent.iter().skip(skip) {
        match event {
            ViewerEvent::ZoneLineEntered { line_id } => {
                info!(line_id, "zone-line hold: entered; HUD hidden, fading out");
                hold.begin(*line_id, state.snapshot.zone_generation);
                hidden.zoning = true;
                fade.start(&fade_to(BLACK, ZONE_LINE_FADE_OUT_SECS));
            }
            ViewerEvent::ZoneLineRefused if hold.holds_player() => {
                info!(line_id = ?hold.line_id, "zone-line hold: refused; fading in");
                release(&mut hold, &mut hidden);
                fade.start(&fade_to(SCREEN_TINT_IDENTITY, ZONE_LINE_FADE_IN_SECS));
            }
            _ => {}
        }
    }
    if !hold.holds_player() {
        return;
    }
    // The zone change takes the screen over: its own loading presentation
    // clears the fade.
    if state.snapshot.zone_generation != hold.zone_generation {
        release(&mut hold, &mut hidden);
        return;
    }
    hold.held_secs += time.delta_secs();
    if hold.held_secs >= ZONE_LINE_HOLD_TIMEOUT_SECS {
        warn!(line_id = ?hold.line_id, "zone-line request got no answer; releasing the hold");
        release(&mut hold, &mut hidden);
        fade.start(&fade_to(SCREEN_TINT_IDENTITY, ZONE_LINE_FADE_IN_SECS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .add_plugins(ZoneLineHoldPlugin);
        app.update();
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn held(app: &App) -> bool {
        app.world().resource::<ZoneLineHold>().holds_player()
    }

    #[test]
    fn entry_holds_hides_and_fades_and_a_refusal_gives_it_back() {
        let mut app = app();
        push(&mut app, ViewerEvent::ZoneLineEntered { line_id: 7 });
        app.update();
        assert!(held(&app));
        assert!(app.world().resource::<HudHidden>().zoning);
        app.world_mut()
            .resource_mut::<ScreenFade>()
            .tick(ZONE_LINE_FADE_OUT_SECS);
        assert!(app.world().resource::<ScreenFade>().opacity() > 0.99);

        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        assert!(!held(&app));
        assert!(!app.world().resource::<HudHidden>().zoning);
        app.world_mut()
            .resource_mut::<ScreenFade>()
            .tick(ZONE_LINE_FADE_IN_SECS);
        assert!(app.world().resource::<ScreenFade>().is_clear());
    }

    #[test]
    fn a_zone_change_ends_the_hold_and_leaves_the_screen_to_it() {
        let mut app = app();
        push(&mut app, ViewerEvent::ZoneLineEntered { line_id: 7 });
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert!(!held(&app));
        assert!(!app.world().resource::<HudHidden>().zoning);
    }

    #[test]
    fn a_refusal_without_a_hold_changes_nothing() {
        let mut app = app();
        push(&mut app, ViewerEvent::ZoneLineRefused);
        app.update();
        assert!(!held(&app));
        assert!(app.world().resource::<ScreenFade>().is_clear());
    }
}

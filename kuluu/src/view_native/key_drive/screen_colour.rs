//! The `screen_colour` read-only query: the full-screen colours an event drives, read from state.
//!
//! `fade` is the multiplied screen colour (stage 0x0F) and whether a program drives it. `add`
//! is the added colour (stage 0x72): `base` is the latched or ramping stage colour, `flash` this
//! frame's sec3 0x60 element sum, and `color` their clamped sum that the overlay adds.
//! `overlay_display` is the overlay node's display, so a colour that is set but not drawn shows.
//! `cues` lists the last scheduler cues, applied 0x72 stages and clears, oldest first; `t` is
//! host seconds on the same clock as the top-level `t`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::cutscene::{
    CutsceneMode, ScreenAdd, ScreenColourCue, ScreenColourCueKind, ScreenColourCueLog, ScreenFade,
};
use kuluu_render::screen_add_view::ScreenAddOverlay;

#[derive(SystemParam)]
pub struct Reads<'w, 's> {
    real: Option<Res<'w, Time<Real>>>,
    fade: Option<Res<'w, ScreenFade>>,
    add: Option<Res<'w, ScreenAdd>>,
    log: Option<Res<'w, ScreenColourCueLog>>,
    mode: Option<Res<'w, CutsceneMode>>,
    overlay: Query<'w, 's, &'static Node, With<ScreenAddOverlay>>,
}

pub(super) fn reading(reads: &Reads) -> serde_json::Value {
    let (Some(fade), Some(add)) = (reads.fade.as_deref(), reads.add.as_deref()) else {
        return unavailable();
    };
    let overlay_display = reads.overlay.iter().next().map(|node| match node.display {
        Display::None => "none",
        _ => "flex",
    });
    response(
        reads.real.as_deref().map(|real| real.elapsed_secs_f64()),
        fade,
        add,
        overlay_display,
        reads.log.as_deref(),
        reads.mode.as_deref().is_some_and(|mode| mode.active),
    )
}

fn response(
    t: Option<f64>,
    fade: &ScreenFade,
    add: &ScreenAdd,
    overlay_display: Option<&str>,
    log: Option<&ScreenColourCueLog>,
    cutscene_active: bool,
) -> serde_json::Value {
    let cues: Vec<_> = log
        .map(|log| log.entries().map(cue_row).collect())
        .unwrap_or_default();
    serde_json::json!({
        "query": "screen_colour",
        "status": "ok",
        "t": t,
        "fade": {"tint": fade.tint(), "running": fade.is_running()},
        "add": {
            "base": add.base(),
            "flash": add.flash(),
            "color": add.color(),
            "running": add.is_running(),
            "overlay_display": overlay_display,
        },
        "cues": cues,
        "cutscene_active": cutscene_active,
    })
}

fn cue_row(cue: &ScreenColourCue) -> serde_json::Value {
    let tag = String::from_utf8_lossy(&cue.tag).into_owned();
    let mut row = serde_json::json!({"t": cue.t, "tag": tag, "applied": cue.applied});
    match cue.kind {
        ScreenColourCueKind::Scheduler { dat_id, duration } => {
            row["kind"] = "scheduler".into();
            row["dat_id"] = dat_id.into();
            row["duration"] = duration.into();
        }
        ScreenColourCueKind::ZoneScheduler { zone_id } => {
            row["kind"] = "zone_scheduler".into();
            row["zone_id"] = zone_id.into();
        }
        ScreenColourCueKind::AddStage {
            dest,
            duration_secs,
        } => {
            row["kind"] = "add_stage".into();
            row["dest"] = serde_json::json!(dest);
            row["duration_secs"] = duration_secs.into();
        }
        ScreenColourCueKind::FadeStage {
            dest,
            duration_secs,
        } => {
            row["kind"] = "fade_stage".into();
            row["dest"] = serde_json::json!(dest);
            row["duration_secs"] = duration_secs.into();
        }
        ScreenColourCueKind::Cleared { reason } => {
            row["kind"] = "cleared".into();
            row["reason"] = reason.into();
        }
    }
    row
}

pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({
        "query": "screen_colour",
        "status": "unavailable",
        "t": null,
        "fade": null,
        "add": null,
        "cues": [],
        "cutscene_active": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn the_query_parses_without_arguments() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"screen_colour"}"#),
            Some(KeyMsg::Query(StateQuery::ScreenColour))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"screen_colour","id":1}"#).is_none());
    }

    #[test]
    fn a_clear_screen_reads_identity_and_no_added_colour() {
        let reply = response(
            Some(2.5),
            &ScreenFade::default(),
            &ScreenAdd::default(),
            Some("none"),
            None,
            false,
        );
        assert_eq!(reply["status"], "ok");
        assert_eq!(reply["t"], 2.5);
        assert_eq!(
            reply["fade"]["tint"],
            serde_json::json!([1.0, 1.0, 1.0, 1.0])
        );
        assert_eq!(reply["add"]["color"], serde_json::json!([0.0, 0.0, 0.0]));
        assert_eq!(reply["add"]["overlay_display"], "none");
        assert_eq!(reply["cues"], serde_json::json!([]));
        assert_eq!(unavailable()["status"], "unavailable");
    }
}

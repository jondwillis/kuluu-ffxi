//! The `effect_draws` read-only query: live effect elements as one flat list, for paired readback.
//!
//! Screen-copy elements come from the haze pass log, with a screen rect in viewport pixels, the
//! texels the rect fills in the 256x256 copy, the drawn shift, and where the fan drew among the
//! transparent phase items (`phase_slot`: items drawn before it, of all items). Particle
//! elements come from the simulator census and carry no rect, because no projection is kept for
//! them. Kuluu draws no mesh-class distortion copies, so that class never appears.

use kuluu_render::distortion_pass::{DistortionDrawLog, DistortionDrawRecord};
use kuluu_render::distortion_ring::{RingDrawLog, RingElementKind};
use kuluu_render::particle_sim::ParticleSimulator;

fn text(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

fn screen_copy_elements(record: &DistortionDrawRecord) -> Vec<serde_json::Value> {
    record
        .fields
        .iter()
        .map(|field| {
            let rect = field.drawn.then(|| {
                let half = field.footprint_px * 0.5;
                let lo = field.center_px - half;
                serde_json::json!({
                    "x": lo.x, "y": lo.y,
                    "w": field.footprint_px.x, "h": field.footprint_px.y,
                })
            });
            serde_json::json!({
                "effect_id": field.generator.map(text),
                "class": "screen-copy",
                "rect_px": rect,
                "center_px": field.drawn.then(|| field.center_px.to_array()),
                "copy_texels": field.drawn.then(|| field.capture_texels.to_array()),
                "displacement_px": field.drawn.then(|| field.displacement_px.to_array()),
                "phase_slot": field.phase_slot.map(|slot| {
                    serde_json::json!({ "before": slot.before, "items": slot.items })
                }),
                "age_secs": field.age_secs,
                "drawn": field.drawn,
            })
        })
        .collect()
}

fn particle_elements(sim: &ParticleSimulator) -> Vec<serde_json::Value> {
    sim.generator_census(None)
        .into_iter()
        .flat_map(|row| {
            let id = text(row.id);
            row.elements.into_iter().map(move |e| {
                serde_json::json!({
                    "effect_id": id,
                    "class": "particle",
                    "rect_px": null,
                    "age_frames": e.age_frames,
                    "distance_alpha": e.distance_alpha,
                    "drawn": e.drawn,
                })
            })
        })
        .collect()
}

/// `status` is `resources_unavailable` when neither source exists. The screen-copy list holds the
/// last frame that drew any haze, so `screen_copy_draw_seq` shows whether it advanced.
///
/// `view_seq` counts the drawn frames of the operator view, and `screen_copy_view_seq` is the one
/// the list belongs to. An occluded window draws no frame except for a capture. The list is then
/// one captured frame: `view_seq` stands still between two reads. The particle elements still
/// follow the simulator, haze elements included.
pub(super) fn response(
    haze: Option<&DistortionDrawLog>,
    sim: Option<&ParticleSimulator>,
) -> serde_json::Value {
    let record = haze.and_then(DistortionDrawLog::snapshot);
    let mut elements = record.as_ref().map_or_else(Vec::new, screen_copy_elements);
    if let Some(sim) = sim {
        elements.extend(particle_elements(sim));
    }
    serde_json::json!({
        "query": "effect_draws",
        "status": if haze.is_some() || sim.is_some() { "ok" } else { "resources_unavailable" },
        "screen_copy_draw_seq": record.as_ref().map(|r| r.draw_seq),
        "screen_copy_view_seq": record.as_ref().map(|r| r.fields_view_seq),
        "view_seq": record.as_ref().map(|r| r.view_seq),
        "elements": elements,
    })
}

/// Adds the ring and distortion-mesh elements of the last frame that queued any, with class
/// `screen-copy-ring` or `screen-copy-mesh`, and `ring_draw_seq`, which shows whether that frame advanced.
fn with_rings(mut value: serde_json::Value, rings: Option<&RingDrawLog>) -> serde_json::Value {
    let Some(frame) = rings.and_then(RingDrawLog::snapshot) else {
        return value;
    };
    value["ring_draw_seq"] = frame.draw_seq.into();
    if let Some(elements) = value["elements"].as_array_mut() {
        elements.extend(frame.elements.iter().map(|ring| {
            serde_json::json!({
                "class": match ring.kind {
                    RingElementKind::Ring => "screen-copy-ring",
                    RingElementKind::Mesh => "screen-copy-mesh",
                },
                "vertices": ring.vertices,
                "view_z": ring.distance - ring.sort_bias,
                "sort_distance": ring.distance,
                "box_px": ring.box_px,
                "phase_slot": ring.phase_slot.map(|slot| {
                    serde_json::json!({ "before": slot.before, "items": slot.items })
                }),
                "drawn": ring.phase_slot.is_some(),
            })
        }));
    }
    value
}

/// Which render-state reading a `ReadDistortionDraws` message asks for.
#[derive(Debug, Clone, Copy)]
pub enum Read {
    Haze,
    Effects,
    SunScreen,
    MoonScreen,
    ModelDraws,
    ActorJoints(u32),
    TransportPoses,
    FogRange,
    PointLights,
    DrawLights(super::draw_lights::Filter),
    ScreenColour,
}

/// The reading for the live haze log, particle simulator, zone view or actor meshes.
pub(super) fn reading(read: Read, controls: &super::HostControlRequests) -> serde_json::Value {
    match read {
        Read::Haze => super::distortion_draws::response(controls.distortion.as_deref()),
        Read::Effects => with_rings(
            response(
                controls.distortion.as_deref(),
                controls.particles.as_deref(),
            ),
            controls.rings.as_deref(),
        ),
        Read::SunScreen => super::sun_screen::reading(controls),
        Read::MoonScreen => super::moon_screen::reading(controls),
        Read::ModelDraws => super::model_draws::reading(&controls.models),
        Read::ActorJoints(id) => super::actor_joints::reading(&controls.joints, id),
        Read::FogRange => super::fog_range::reading(controls),
        Read::PointLights => super::point_lights::response(controls.point_lights.as_deref()),
        Read::DrawLights(filter) => super::draw_lights::reading(controls, filter),
        Read::ScreenColour => super::screen_colour::reading(&controls.screen_colour),
        Read::TransportPoses => super::transport_pose::reading(
            &controls.transports,
            controls.frame.as_deref().map(|frame| frame.0),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"effect_draws"}"#),
            Some(KeyMsg::Query(StateQuery::EffectDraws))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"effect_draws","id":"wata"}"#).is_none());
    }

    #[test]
    fn response_reports_unavailable_and_idle_states() {
        let none = response(None, None);
        assert_eq!(none["status"], "resources_unavailable");
        assert!(none["elements"].as_array().unwrap().is_empty());
        let log = DistortionDrawLog::default();
        let idle = response(Some(&log), None);
        assert_eq!(idle["status"], "ok");
        assert_eq!(idle["view_seq"], 0);
        assert!(none["view_seq"].is_null());
        assert!(idle["elements"].as_array().unwrap().is_empty());
    }

    #[test]
    fn ring_log_adds_its_sequence_and_elements() {
        let none = with_rings(response(None, None), None);
        assert!(none.get("ring_draw_seq").is_none());
        let log = RingDrawLog::default();
        let idle = with_rings(response(None, None), Some(&log));
        assert_eq!(idle["ring_draw_seq"], 0);
        assert!(idle["elements"].as_array().unwrap().is_empty());
    }
}

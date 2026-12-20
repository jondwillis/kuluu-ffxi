//! The `particle_census` read-only query: live particle generators grouped by chunk id.

use kuluu_render::particle_sim::{GeneratorCensus, ParticleSimulator};

use super::{KeyMsg, StateQuery};

/// Decode the optional four-character generator id or directory filter and the `elements` flag.
pub(super) fn parse_query(id: Option<String>, elements: bool) -> Option<KeyMsg> {
    let filter = match id {
        None => None,
        Some(name) if name.len() == 4 => {
            let mut id = [0u8; 4];
            id.copy_from_slice(name.as_bytes());
            Some(id)
        }
        Some(_) => return None,
    };
    Some(KeyMsg::Query(StateQuery::ParticleCensus {
        filter,
        elements,
    }))
}

fn text(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

fn row_json(row: &GeneratorCensus, elements: bool) -> serde_json::Value {
    let mut json = serde_json::json!({
        "id": text(row.id),
        "directory": (row.directory != [0; 4]).then(|| text(row.directory)),
        "kind": row.kind.as_str(),
        "instances": row.instances,
        "emitting": row.emitting,
        "live_particles": row.live_particles,
        "first_particle_world": row.first_particle_world.map(|v| v.to_array()),
        "first_particle_local": row.first_particle_local.map(|v| v.to_array()),
        "origin": row.first_origin.to_array(),
        "frame_yaw": row.first_frame_yaw,
    });
    if elements {
        json["elements"] = row
            .elements
            .iter()
            .map(|e| {
                serde_json::json!({
                    "instance": e.instance,
                    "index": e.index,
                    "age_frames": e.age_frames,
                    "remaining_frames": e.remaining_frames,
                    "world": e.world.to_array(),
                    "local": e.local.to_array(),
                    "distance_alpha": e.distance_alpha,
                    "drawn": e.drawn,
                    "fade_near": e.fade_near_far.map(|(near, _)| near),
                    "fade_far": e.fade_near_far.map(|(_, far)| far),
                    "fade_radius": e.fade_radius,
                    "uv": e.uv.to_array(),
                    "scale": e.scale.to_array(),
                    "parent_scale": e.parent_scale.to_array(),
                    "factor": e.factor.to_array(),
                    "world_axes": e.world_axes.map(|a| a.to_array()),
                    "view_axes": e.view_axes.map(|v| v.map(|a| a.to_array())),
                })
            })
            .collect();
    }
    json
}

/// `first_particle_*` is the newest element. With `elements`, each row also lists every live element
/// newest first. Positions are in the FFXI frame. Ages are simulator frames, not wall time.
///
/// Each element also carries `world_axes` and `view_axes`: three vectors `[x, y, z]`, the columns
/// of its final world matrix with scale and billboard rotation included. `world_axes` are in the
/// FFXI frame (Bevy `x`, `-y`, `-z`, a rotation, so no handedness flip). `view_axes` are the same
/// in the camera view basis (x right, y up, z behind), `null` before the first draw frame. Both
/// match the reference census `--elements` axes and the draw-log `wm` columns.
pub(super) fn response(
    sim: Option<&ParticleSimulator>,
    frame: Option<u32>,
    filter: Option<[u8; 4]>,
    elements: bool,
) -> serde_json::Value {
    let generators: Vec<_> = sim
        .into_iter()
        .flat_map(|sim| sim.generator_census(filter))
        .map(|row| row_json(&row, elements))
        .collect();
    serde_json::json!({
        "query": "particle_census",
        "status": if sim.is_some() { "ok" } else { "resources_unavailable" },
        "frame": frame,
        "generators": generators,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_parses_an_optional_four_character_id() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"particle_census"}"#),
            Some(KeyMsg::Query(StateQuery::ParticleCensus {
                filter: None,
                elements: false
            }))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"particle_census","id":"wata","elements":true}"#),
            Some(KeyMsg::Query(StateQuery::ParticleCensus {
                filter: Some(f),
                elements: true
            })) if &f == b"wata"
        ));
        for line in [
            r#"{"query":"particle_census","id":"wat"}"#,
            r#"{"query":"world_input","elements":true}"#,
            r#"{"query":"world_input","id":"wata"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
    }

    #[test]
    fn response_without_a_simulator_is_unavailable() {
        let reply = response(None, Some(7), None, true);
        assert_eq!(reply["status"], "resources_unavailable");
        assert!(reply["generators"].as_array().unwrap().is_empty());
    }
}

use super::*;
use crate::near_camera_fade::{near_camera_fade_factor, NearCameraFadeRange};

/// The fade range of the NPC model in `file_id`, drawn at the scale of its size class.
fn range(root: &DatRoot, file_id: u32, graph_size: u8) -> (LoadedActor, NearCameraFadeRange) {
    let loaded = load_npc(root, file_id).expect("NPC model loads");
    let subject = ActorSubject::Npc {
        file_id,
        graph_size,
        scale_percent: None,
    };
    let scale = actor_model_scale(&subject, loaded.cib);
    let range = loaded.near_camera_fade_range(scale);
    (loaded, range)
}

/// The fade factor at horizontal eye distance `h`, with the eye 0.7 over the feet as in the
/// recorded runs.
fn factor(range: NearCameraFadeRange, h: f32) -> f32 {
    near_camera_fade_factor(Vec3::new(h, 0.7, 0.0), Vec3::ZERO, 1.25, range)
}

// Reference readings of docs/fenrir-fade-survey-131d-w132-20261206.json, with the radii of
// docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json.
#[test]
fn installed_fenrir_and_titan_fade_on_the_recorded_ramps() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let fenrir: &[(f32, f32)] = &[
        (1.0, 0.0),
        (2.0, 0.1344),
        (2.1, 0.3844),
        (2.2, 0.6344),
        (2.3, 0.8844),
        (2.5, 1.0),
    ];
    let titan: &[(f32, f32)] = &[(0.5, 0.0), (0.76, 0.02), (0.9, 0.37), (1.1, 0.87)];
    for (file_id, radius, readings) in [(2092, 2.34624, fenrir), (2094, 1.152, titan)] {
        let (loaded, range) = range(&root, file_id, 0);
        assert!(loaded.blur_chunk, "file {file_id} carries a 0x5E chunk");
        assert!((range.far - radius).abs() < 1e-3, "{file_id}: {range:?}");
        assert!((range.near - (radius - 0.4)).abs() < 1e-3, "{range:?}");
        for &(h, recorded) in readings {
            let got = factor(range, h);
            assert!(
                (got - recorded).abs() < 0.01,
                "file {file_id} at {h}: {got}, recorded {recorded}"
            );
        }
    }
}

/// Behemoth (1704) has the size but no 0x5E chunk; Carbuncle (2091) has the chunk but a radius
/// of 0.432.
#[test]
fn installed_behemoth_and_carbuncle_keep_the_default_range() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    for (file_id, marked) in [(1704, false), (2091, true)] {
        let (loaded, range) = range(&root, file_id, 0);
        assert_eq!(loaded.blur_chunk, marked, "file {file_id}");
        assert_eq!(range, NearCameraFadeRange::default(), "file {file_id}");
        assert!((factor(range, 0.35) - 0.5).abs() < 1e-4);
        assert_eq!(factor(range, 1.0), 1.0);
    }
}

/// The radius follows the size class of the entity. No reference reading separates that from a
/// fixed class 1 yet: the models read so far have equal scales for classes 0 to 2.
#[test]
fn installed_siren_fades_by_the_entity_size_class() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    for (graph_size, at_half_a_yalm) in [(0, 0.618), (1, 0.33)] {
        let (_, range) = range(&root, 1330, graph_size);
        let got = factor(range, 0.5);
        assert!(
            (got - at_half_a_yalm).abs() < 1e-3,
            "size class {graph_size}: {got}"
        );
    }
}

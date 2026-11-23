use ffxi_actor::skeleton_instance::{PoseComposition, PosePolicy, PoseScratch, RootTransform};
use ffxi_actor::{Mat4, Vec3};
use ffxi_dat::datid::DatId;
use ffxi_dat::skel::{Joint, Skeleton};
use ffxi_dat::skel_anim::KeyFrameTransform;
use serde_json::Value;

fn floats<const N: usize>(value: &Value) -> [f32; N] {
    let array = value.as_array().unwrap();
    assert_eq!(array.len(), N);
    std::array::from_fn(|i| array[i].as_f64().unwrap() as f32)
}

fn records(value: &Value) -> Vec<KeyFrameTransform> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|record| {
            let v = floats::<10>(record);
            KeyFrameTransform {
                rotation: v[..4].try_into().unwrap(),
                translation: v[4..7].try_into().unwrap(),
                scale: v[7..10].try_into().unwrap(),
            }
        })
        .collect()
}

fn rig(parents: &Value, identity_binds: bool, root_bind: [f32; 3]) -> Skeleton {
    let translations = [root_bind, [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    Skeleton {
        id: DatId::from_str("test"),
        joints: (0..3)
            .map(|i| Joint {
                parent: if i == 0 {
                    None
                } else {
                    Some(parents[i].as_u64().unwrap() as usize)
                },
                rotation: if i == 1 && !identity_binds {
                    [0.0, 0.0, 0.5, 0.5]
                } else {
                    [0.0, 0.0, 0.0, 1.0]
                },
                translation: translations[i],
            })
            .collect(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    }
}

fn pose(skeleton: &Skeleton, records: &[KeyFrameTransform], root_index: usize) -> Vec<Mat4> {
    let (facing_dir, scale, translation) = match root_index {
        0 => (0.0, Vec3::ONE, Vec3::ZERO),
        1 => (
            std::f32::consts::FRAC_PI_2,
            Vec3::ONE,
            Vec3::new(3.0, 7.0, -2.0),
        ),
        2 => (0.4, Vec3::new(2.0, 3.0, 4.0), Vec3::new(-1.0, 5.0, 2.0)),
        _ => panic!("unsupported original fixture root"),
    };
    let mut out = Vec::new();
    PoseComposition {
        root: RootTransform {
            facing_dir,
            skew: 0.0,
            slope_oriented: false,
            scale,
        },
        parent_overrides: &[],
        mount: None,
        policy: PosePolicy::ACTOR_BASELINE,
    }
    .pose_into(&mut out, &mut PoseScratch::default(), skeleton, |i| {
        Some(records[i])
    })
    .unwrap();
    out.into_iter()
        .map(|matrix| Mat4::from_translation(translation) * matrix)
        .collect()
}

fn compare(actual: &[Mat4], expected: &Value, label: &str, max_error: &mut f32) {
    assert_eq!(actual.len(), expected.as_array().unwrap().len());
    for (bone, matrix) in actual.iter().enumerate() {
        let expected = floats::<16>(&expected[bone]);
        for (component, (got, want)) in matrix.to_cols_array().into_iter().zip(expected).enumerate()
        {
            let error = (got - want).abs();
            *max_error = max_error.max(error);
            assert!(
                error <= 5e-5,
                "{label} bone {bone} component {component}: {got} != {want}, error {error}"
            );
        }
    }
}

fn observation(variable: &str, expected_sha256: &str) -> Value {
    let bytes =
        std::fs::read(std::env::var_os(variable).expect("explicit original-observation report"))
            .unwrap();
    assert_eq!(ffxi_dat::resource_sha256(&bytes), expected_sha256);
    serde_json::from_slice(&bytes).unwrap()
}

/// Original-execution vectors with a scaled parent and a scaled child, recorded in the tracked observation document.
#[test]
fn stacked_ancestor_scale_matches_original_vectors() {
    let doc: Value = serde_json::from_str(include_str!(
        "../../docs/skeletal-actor-stacked-scale-observations.json"
    ))
    .unwrap();
    let rotations = &doc["coverage"]["rotations"];
    let vectors = doc["vectors"].as_array().unwrap();
    assert!(vectors.len() >= 6);
    let mut max_error = 0.0;
    let mut differs_from_affine = 0;
    for (index, case) in vectors.iter().enumerate() {
        let mut records = vec![KeyFrameTransform::default(); 3];
        records[1].rotation = floats(&rotations[case["parent_rotation"].as_str().unwrap()]);
        records[1].scale = floats(&case["parent_scale"]);
        records[2].rotation = floats(&rotations[case["child_rotation"].as_str().unwrap()]);
        records[2].scale = floats(&case["child_scale"]);
        let skeleton = rig(&case["parents"], true, [0.0; 3]);
        compare(
            &pose(&skeleton, &records, 0),
            &case["matrices"],
            &format!("stacked {index}"),
            &mut max_error,
        );
        if case["direct_affine_error"].as_f64().unwrap() > 5e-5 {
            differs_from_affine += 1;
        }
    }
    // The selection must include rotated stacked cases that the direct-affine policy cannot reproduce.
    assert!(differs_from_affine >= 4);
}

#[test]
#[ignore = "Requires explicitly supplied immutable original-observation reports"]
fn original_actor_dispatch_matrices_match() {
    let dispatch = observation(
        "KULUU_ACTOR_MATRIX_REPORT",
        "944a649559bd911299e1b83b9898eb8522696fb672279247c9fb9b64ca4b3171",
    );
    let raw = observation(
        "KULUU_ACTOR_RAW_REPORT",
        "af19ac3d4f42de583a45bc52c686df8fb9f3e05dc27467321eaac8c7b4dc4d88",
    );
    let cases = dispatch["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1170);
    assert_eq!(raw["cases"].as_array().unwrap().len(), 390);
    let mut max_error = 0.0;
    for (index, case) in cases.iter().enumerate() {
        let source = raw["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|source| {
                ["role", "marker", "admission", "parents"]
                    .iter()
                    .all(|key| source[key] == case[key])
                    && source["lower_fallback"] == case["fallback"]
            })
            .expect("matching original sampling context");
        let skeleton = rig(&case["parents"], false, [0.0; 3]);
        let actual = pose(
            &skeleton,
            &records(&source["raw_records"]),
            case["root_matrix"].as_u64().unwrap() as usize,
        );
        compare(
            &actual,
            &case["matrices"],
            &format!("caller {index}"),
            &mut max_error,
        );
    }
    let root_cases = dispatch["root_bind_controls"].as_array().unwrap();
    assert_eq!(root_cases.len(), 18);
    for (index, case) in root_cases.iter().enumerate() {
        let source = raw["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| {
                s["role"] == 4
                    && s["marker"] == "rotation0"
                    && s["lower_fallback"] == true
                    && s["admission"] == serde_json::json!([128, 128, 128])
                    && s["parents"] == serde_json::json!([0, 0, 1])
            })
            .unwrap();
        let mut records = records(&source["raw_records"]);
        records[0].translation[1] = case["sample_y"].as_f64().unwrap() as f32;
        let skeleton = rig(&source["parents"], false, floats(&case["root_bind"]));
        let actual = pose(
            &skeleton,
            &records,
            case["root_matrix"].as_u64().unwrap() as usize,
        );
        compare(
            &actual,
            &case["matrices"],
            &format!("root bind {index}"),
            &mut max_error,
        );
    }
    let scale_cases = dispatch["scale_controls"].as_array().unwrap();
    assert_eq!(scale_cases.len(), 24);
    for (index, case) in scale_cases.iter().enumerate() {
        let mut records = vec![KeyFrameTransform::default(); 3];
        records[1].scale = floats(&case["parent_scale"]);
        records[2].rotation = floats(&case["child_rotation"]);
        let actual = pose(&rig(&case["parents"], true, [0.0; 3]), &records, 0);
        compare(
            &actual,
            &case["matrices"],
            &format!("scale {index}"),
            &mut max_error,
        );
    }
    eprintln!("PASS 1212 original actor matrix contexts; maximum component error {max_error}");
}

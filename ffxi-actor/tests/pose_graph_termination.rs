use ffxi_actor::skeleton_instance::{pose_world_into, PoseScratch, RootTransform};
use ffxi_dat::{
    datid::DatId,
    skel::{Joint, Skeleton},
};
use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn invalid_pose_graph_terminates_in_subprocess() {
    const CHILD: &str = "KULUU_INVALID_POSE_GRAPH_CHILD";
    if let Ok(case) = std::env::var(CHILD) {
        let mut skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: vec![Joint {
                parent: Some(if case == "range" { 8 } else { 0 }),
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
            }],
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        if case == "cycle" {
            skeleton.joints[0].parent = Some(1);
            skeleton.joints.push(Joint {
                parent: Some(0),
                ..skeleton.joints[0].clone()
            });
        }
        let overrides = if case == "override" {
            vec![(0, 8)]
        } else {
            Vec::new()
        };
        let outcome = pose_world_into(
            &mut Vec::new(),
            &mut PoseScratch::default(),
            &skeleton,
            |_| None,
            RootTransform::identity(),
            &overrides,
        );
        assert!(outcome.is_err());
        return;
    }
    for case in ["self", "range", "override", "cycle"] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "invalid_pose_graph_terminates_in_subprocess"])
            .env(CHILD, case)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(
                    status.success(),
                    "invalid graph subprocess failed: {status}"
                );
                break;
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("invalid graph exceeded two-second deadline");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

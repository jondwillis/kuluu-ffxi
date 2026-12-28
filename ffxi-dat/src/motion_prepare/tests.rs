use std::collections::BTreeSet;

use super::*;
use crate::skel_anim;

const ELEMENTAL_FILE: u32 = 1312;
const THROW_FILE: u32 = 49_442;
const PLAIN_FILE: u32 = 1307;
const FRAMES: u16 = 3;

#[derive(Clone, Copy)]
enum Stored {
    Const(f32),
    Keys([f32; FRAMES as usize]),
}
use Stored::{Const, Keys};

struct Joint {
    rotation: [Stored; 4],
    translation: [Stored; 3],
    scale: [Stored; 3],
}

fn still() -> Joint {
    Joint {
        rotation: [Const(0.0), Const(0.0), Const(0.0), Const(1.0)],
        translation: [Const(0.0); 3],
        scale: [Const(1.0); 3],
    }
}

fn payload(joints: &[Joint]) -> Vec<u8> {
    let mut head = vec![0u8; POOL_START];
    head[JOINTS_AT..JOINTS_AT + 2].copy_from_slice(&(joints.len() as u16).to_le_bytes());
    head[FRAMES_AT..FRAMES_AT + 2].copy_from_slice(&FRAMES.to_le_bytes());
    head[6..10].copy_from_slice(&1.0f32.to_le_bytes());
    let records_len = joints.len() * RECORD_LEN;
    let mut records = Vec::new();
    let mut pool = Vec::new();
    for (joint, record) in joints.iter().enumerate() {
        records.extend((joint as u32).to_le_bytes());
        for channels in [
            &record.rotation[..],
            &record.translation[..],
            &record.scale[..],
        ] {
            for channel in channels {
                let index = match channel {
                    Const(_) => 0,
                    Keys(keys) => {
                        let index = (records_len + pool.len()) / 4;
                        pool.extend(keys.iter().flat_map(|k| k.to_le_bytes()));
                        index as u32
                    }
                };
                records.extend(index.to_le_bytes());
            }
            for channel in channels {
                let constant = match channel {
                    Const(v) => *v,
                    Keys(_) => 0.0,
                };
                records.extend(constant.to_le_bytes());
            }
        }
    }
    head.extend(records);
    head.extend(pool);
    head
}

fn prepared(file_id: u32, name: &str, data: &[u8]) -> SkeletonAnimation {
    let mut clip = skel_anim::parse(DatId::from_str(name), data);
    prepare(file_id, data, &mut clip);
    clip
}

fn marked(clip: &SkeletonAnimation) -> BTreeSet<u32> {
    (0..clip.num_joints as u32)
        .filter(|&j| clip.joint_markers(j).translation[0])
        .collect()
}

#[test]
fn only_an_unrotated_joint_with_no_keyed_move_is_marked() {
    let data = payload(&[
        still(),
        Joint {
            rotation: [Const(0.5), Const(0.0), Const(0.0), Const(1.0)],
            ..still()
        },
        Joint {
            translation: [Const(2.0), Const(0.0), Const(0.0)],
            ..still()
        },
        Joint {
            translation: [Keys([0.0, 1.0, 0.0]), Const(0.0), Const(0.0)],
            ..still()
        },
        Joint {
            rotation: [Keys([0.0, 0.0, 9.0]), Const(0.0), Const(0.0), Const(1.0)],
            translation: [Keys([0.0, 0.0, 9.0]), Const(0.0), Const(0.0)],
            ..still()
        },
    ]);
    for name in ["idl1", "cam1", "stp1"] {
        let clip = prepared(ELEMENTAL_FILE, name, &data);
        assert_eq!(marked(&clip), BTreeSet::from([0, 2, 4]), "{name}");
    }
    assert!(marked(&prepared(ELEMENTAL_FILE, "idl0", &data)).is_empty());
    assert!(marked(&prepared(PLAIN_FILE, "idl1", &data)).is_empty());
}

#[test]
fn a_throw_file_redraws_its_authored_scale_but_the_last_key() {
    let data = payload(&[
        still(),
        Joint {
            scale: [Const(10.5), Keys([10.5, 10.5, 10.5]), Const(2.0)],
            ..still()
        },
    ]);
    let mut clip = prepared(THROW_FILE, "idl0", &data);
    let scales = |clip: &SkeletonAnimation| {
        clip.key_frame_sets[&1]
            .iter()
            .map(|k| k.scale)
            .collect::<Vec<_>>()
    };
    let want = vec![[-5.5, -5.5, 2.0], [-5.5, -5.5, 2.0], [-5.5, 10.5, 2.0]];
    assert_eq!(scales(&clip), want);
    prepare(THROW_FILE, &data, &mut clip);
    assert_eq!(scales(&clip), want);
    assert_eq!(scales(&prepared(PLAIN_FILE, "idl0", &data))[0][0], 10.5);
}

/// The clips of an installed file, decoded as authored and after preparation.
fn installed(
    root: &crate::archive::DatRoot,
    file_id: u32,
) -> Option<(Vec<SkeletonAnimation>, Vec<SkeletonAnimation>)> {
    let loc = root.resolve(file_id).ok()?;
    let bytes = std::fs::read(loc.path_under(root)).ok()?;
    let authored = crate::resource_dir::ResourceDir::from_bytes(bytes.clone()).collect_animations();
    let mut prepared = authored.clone();
    prepare_clips(file_id, &bytes, &mut prepared);
    Some((authored, prepared))
}

fn differs(authored: &SkeletonAnimation, prepared: &SkeletonAnimation) -> bool {
    let scales = |clip: &SkeletonAnimation, joint: &u32| {
        clip.key_frame_sets[joint]
            .iter()
            .map(|k| k.scale)
            .collect::<Vec<_>>()
    };
    authored.channel_markers != prepared.channel_markers
        || authored
            .key_frame_sets
            .keys()
            .any(|joint| scales(authored, joint) != scales(prepared, joint))
}

// Retail-byte guard (skips without an install).
#[test]
fn real_dat_every_listed_file_is_rewritten() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    let listed = MARKED_MODEL_FILES
        .into_iter()
        .flatten()
        .chain(RESCALED_FILES);
    for file_id in listed {
        let (authored, prepared) = installed(&root, file_id).expect("listed motion file");
        assert!(
            authored.iter().zip(&prepared).any(|(a, p)| differs(a, p)),
            "file {file_id}"
        );
    }
    let (authored, prepared) = installed(&root, PLAIN_FILE).expect("control model file");
    assert!(!authored.iter().zip(&prepared).any(|(a, p)| differs(a, p)));
}

// Retail-byte guard (skips without an install): the joints of model 12 that
// the marker changes, those no authored rotation marker already declines.
#[test]
fn real_dat_model_twelve_marks_the_charted_joints() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    let (authored, prepared) = installed(&root, ELEMENTAL_FILE).expect("model 12");
    let changed = |name: &str| {
        let at = authored
            .iter()
            .position(|clip| clip.id == DatId::from_str(name))
            .unwrap_or_else(|| panic!("{name}"));
        marked(&prepared[at])
            .into_iter()
            .filter(|&joint| {
                let before = authored[at].joint_markers(joint);
                !before.translation[0] && !before.rotation.contains(&true)
            })
            .collect::<Vec<_>>()
    };
    for name in ["dbm1", "dfm1"] {
        assert_eq!(changed(name), [2, 5, 7], "{name}");
    }
    for name in ["idl1", "btl1", "stp1"] {
        assert_eq!(changed(name), [8], "{name}");
    }
    assert_eq!(changed("idl0"), [] as [u32; 0]);
}

// Retail-byte guard (skips without an install): joint 1 of the rock-throw
// clips is the only one rescaled.
#[test]
fn real_dat_the_throw_rescales_joint_one() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    let (authored, prepared) = installed(&root, THROW_FILE).expect("Megalith Throw");
    for name in ["idl0", "iwa0"] {
        let at = authored
            .iter()
            .position(|clip| clip.id == DatId::from_str(name))
            .unwrap_or_else(|| panic!("{name}"));
        assert!(prepared[at].key_frame_sets[&1]
            .iter()
            .all(|k| k.scale == [DRAWN_SCALE; 3]));
        for (joint, set) in &authored[at].key_frame_sets {
            if *joint != 1 {
                let after = &prepared[at].key_frame_sets[joint];
                assert!(set.iter().zip(after).all(|(a, p)| a.scale == p.scale));
            }
        }
    }
}

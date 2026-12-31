use super::*;

const OFFSET: f32 = -0.4;

fn drawn_offset(share: Option<f32>, large_target: bool) -> f32 {
    let skeleton = synthetic_skeleton();
    let mut scene = two_posed_actors(&skeleton);
    if !large_target {
        scene.target = scene.app.world_mut().spawn(Transform::default()).id();
    }
    let mut d = synthetic_attached_def();
    d.sort_offset = OFFSET;
    d.projection_bias = share.map(|share| [OFFSET, share]);
    fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
    scene.app.world().resource::<ParticleSimulator>().generators[0]
        .def
        .sort_offset
}

#[test]
fn the_height_of_the_target_scales_the_offset_by_the_share() {
    // The synthetic actor is 1.5 times as high as the unit height.
    let size = SYNTHETIC_BOX_HEIGHT / FIT_HEIGHT_DIVISOR;
    for (share, factor) in [
        (1.0, size),
        (0.0, size),
        (0.5, 1.0 + (size - 1.0) * 0.5),
        (-0.4, 1.0 - (size - 1.0) * 0.4),
    ] {
        let drawn = drawn_offset(Some(share), true);
        assert!((drawn - OFFSET * factor).abs() < 1.0e-5, "{share}: {drawn}");
    }
}

#[test]
fn the_offset_stays_without_the_command_or_a_skeleton() {
    assert_eq!(drawn_offset(None, true), OFFSET);
    assert_eq!(drawn_offset(Some(1.0), false), OFFSET);
}

const TARGET_SIZE: f32 = 3.0;

/// The order offsets of the children of a routine generator and of their links on a target of
/// [`TARGET_SIZE`], in the order that `resolve_child_factories` finds them.
fn child_offsets(parent: ParticleGeneratorDef, copies_target: bool) -> Vec<f32> {
    let mut child = synthetic_attached_def();
    child.projection_bias = Some([OFFSET, 1.0]);
    child.parent_position_copy = copies_target;
    let mut linking = child;
    linking.immediate_generators[0] = Some(*b"plai");
    let mut assets = synthetic_assets(child, *b"plai");
    assets.particle_defs.insert(*b"link", linking);
    let factories = resolve_child_factories(
        &parent,
        &assets,
        None,
        NO_LOCAL_DIR,
        Some(TARGET_SIZE),
        &mut Assets::default(),
        &mut Assets::default(),
    );
    fn offsets(factories: &[ChildFactory], out: &mut Vec<f32>) {
        for factory in factories {
            if let ChildPayload::Draw(draw) = &factory.payload {
                out.push(draw.def.sort_offset);
                offsets(&draw.links, out);
            }
        }
    }
    let mut out = Vec::new();
    offsets(&factories, &mut out);
    out
}

#[test]
fn a_child_takes_the_target_of_its_parent() {
    let mut parent = synthetic_attached_def();
    parent.child_generator_2 = Some(*b"plai");
    for copies_target in [false, true] {
        assert_eq!(
            child_offsets(parent, copies_target),
            [OFFSET * TARGET_SIZE],
            "{copies_target}"
        );
    }
}

#[test]
fn a_link_and_an_expiry_child_need_the_copy_command() {
    let mut linked = synthetic_attached_def();
    linked.child_generator_2 = Some(*b"link");
    assert_eq!(child_offsets(linked, false), [OFFSET * TARGET_SIZE, OFFSET]);
    assert_eq!(child_offsets(linked, true), [OFFSET * TARGET_SIZE; 2]);

    let mut expiry = synthetic_attached_def();
    expiry.emit_child_ids[0] = Some(*b"plai");
    assert_eq!(child_offsets(expiry, false), [OFFSET]);
    assert_eq!(child_offsets(expiry, true), [OFFSET * TARGET_SIZE]);
}

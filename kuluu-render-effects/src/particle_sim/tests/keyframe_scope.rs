use super::*;
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::kind::ChunkKind;
use std::collections::HashMap;

const PRIMARY_GLOBAL_EFFECT_FILE: &str = "ROM/0/0.DAT";

// The first keyframe chunk of each (directory, name) in file order, read straight from the tree.
// FFXiMain.dll links a generator's track names by scanning its own directory in that order.
fn first_tracks_by_dir(
    node: &ChunkNode<'_>,
    dir: [u8; 4],
    out: &mut HashMap<([u8; 4], [u8; 4]), KeyFrameTrack>,
) {
    let dir = if node.chunk.kind == ChunkKind::Rmp as u8 {
        node.chunk.name
    } else {
        if node.chunk.kind == ChunkKind::KeyFrame as u8 {
            out.entry((dir, node.chunk.name))
                .or_insert_with(|| KeyFrameTrack::parse(node.chunk.data));
        }
        dir
    };
    for child in &node.children {
        first_tracks_by_dir(child, dir, out);
    }
}

// Every (track name, resolved track) pair a generator binds, in GeneratorTracks field order.
fn bound_tracks<'a>(
    def: &ParticleGeneratorDef,
    tracks: &'a GeneratorTracks,
) -> Vec<(Option<[u8; 4]>, &'a Option<KeyFrameTrack>)> {
    let mut out = Vec::new();
    for axis in 0..3 {
        out.push((def.rotation_tracks[axis], &tracks.rotation[axis]));
    }
    out.push((def.scale_x_track, &tracks.scale_x));
    out.push((def.scale_y_track, &tracks.scale_y));
    out.push((def.scale_z_track, &tracks.scale_z));
    out.push((def.position_x_track, &tracks.position_x));
    out.push((def.position_y_track, &tracks.position_y));
    out.push((def.position_z_track, &tracks.position_z));
    out.push((def.velocity_dampener_track, &tracks.dampening_factor));
    out.push((def.alpha_track, &tracks.alpha));
    for (id, track) in def.tod_color_tracks.iter().zip(&tracks.tod_color) {
        out.push((*id, track));
    }
    for (id, track) in def.tod_scale_tracks.iter().zip(&tracks.tod_scale) {
        out.push((*id, track));
    }
    let rates = def.rate_tracks;
    let curves = &tracks.rate;
    let scroll = rates.uv.iter().zip(&curves.uv);
    for (track, curve) in scroll.chain(rates.rotation.iter().zip(&curves.rotation)) {
        out.push((track.map(|t| t.name), curve));
    }
    for (track, curve) in def.velocity_tracks.iter().zip(&tracks.velocity) {
        out.push((track.map(|t| t.name), curve));
    }
    out.push((def.emission_rate_track, &tracks.emission_rate));
    out.push((def.clock_emission_rate_track, &tracks.clock_emission_rate));
    let (names, curves) = (&def.specular_tracks, &tracks.specular);
    let angles = names.rotation.iter().zip(&curves.rotation);
    for (track, curve) in angles.chain(names.color.iter().zip(&curves.color)) {
        out.push((track.map(|t| t.name), curve));
    }
    let (names, curves) = (&def.generator_tracks, &tracks.generator);
    for (name, curve) in [
        (names.speed, &curves.speed),
        (names.ring_radius_variance, &curves.ring_radius_variance),
        (names.ring_radius, &curves.ring_radius),
        (names.ring_rotation_z, &curves.ring_rotation_z),
        (names.ring_rotation_y, &curves.ring_rotation_y),
    ] {
        out.push((name.map(|t| t.name), curve));
    }
    for (names, curves) in [
        (&names.base_position, &curves.base_position),
        (&names.frame_turn, &curves.frame_turn),
        (&names.velocity, &curves.velocity),
    ] {
        for (name, curve) in names.iter().zip(curves) {
            out.push((name.map(|t| t.name), curve));
        }
    }
    out
}

// ROM/0/0.DAT repeats keyframe names across effect directories with different curves (k000 in
// hit1 and igir, w0ca in hit3, sb05 and geom), and hit8 holds two different k083 tracks. Each
// generator must bind its own directory's first copy, never the copy the file-wide map kept.
#[test]
fn installed_global_generators_bind_their_own_directory_tracks() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let bytes = std::fs::read(root.root().join(PRIMARY_GLOBAL_EFFECT_FILE))
        .expect("the install holds the primary global effect file");
    let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let mut authored = HashMap::new();
    first_tracks_by_dir(&walk_tree(&bytes), NO_LOCAL_DIR, &mut authored);

    let mut checked = 0;
    let mut flat_differs = Vec::new();
    for (&(dir, generator), def) in &assets.particle_defs_by_dir {
        let tracks = GeneratorTracks::resolve(def, dir, &assets, None);
        for (id, resolved) in bound_tracks(def, &tracks) {
            let (Some(id), Some(resolved)) = (id, resolved) else {
                continue;
            };
            let Some(own) = authored.get(&(dir, id)) else {
                continue;
            };
            assert_eq!(
                resolved.points,
                own.points,
                "{}/{} binds {} from another directory",
                String::from_utf8_lossy(&dir),
                String::from_utf8_lossy(&generator),
                String::from_utf8_lossy(&id),
            );
            checked += 1;
            if assets.keyframes.get(&id) != Some(own) {
                flat_differs.push((dir, generator, id));
            }
        }
    }
    assert!(checked > 0, "no ROM/0/0 generator bound a track");
    // hit3 loses g0ca to hov1 later in the file; hit8's g082 must take the first of two k083s.
    for case in [
        (*b"hit3", *b"gr00", *b"g0ca"),
        (*b"hit8", *b"g082", *b"k083"),
    ] {
        assert!(
            flat_differs.contains(&case),
            "guard: {}/{} no longer differs from the file-wide {}; this case proves nothing",
            String::from_utf8_lossy(&case.0),
            String::from_utf8_lossy(&case.1),
            String::from_utf8_lossy(&case.2),
        );
    }
}

// Two directories author the same track name with different curves. A generator in either one
// samples its own copy; a generator in neither falls back to the file-wide tier.
#[test]
fn generator_tracks_resolve_in_the_def_directory_first() {
    const NAME: [u8; 4] = *b"k000";
    let early = KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![(0.0, 0.25), (1.0, 0.25)],
    };
    let late = KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![(0.0, 0.75), (1.0, 0.75)],
    };
    let mut assets = ActionAssets::default();
    assets
        .keyframes_by_dir
        .insert((*b"igir", NAME), early.clone());
    assets
        .keyframes_by_dir
        .insert((*b"hit1", NAME), late.clone());
    assets.keyframes.insert(NAME, late.clone());
    let mut d = def(60.0, 1.0, 1);
    d.alpha_track = Some(NAME);

    let igir = GeneratorTracks::resolve(&d, *b"igir", &assets, None);
    assert_eq!(igir.alpha, Some(early));
    let hit1 = GeneratorTracks::resolve(&d, *b"hit1", &assets, None);
    assert_eq!(hit1.alpha, Some(late.clone()));
    let unscoped = GeneratorTracks::resolve(&d, *b"none", &assets, None);
    assert_eq!(unscoped.alpha, Some(late));
}

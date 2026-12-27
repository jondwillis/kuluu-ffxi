//! Quad orientation of the batched rain sheets of Jugner Forest
//! (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Orientation by
//! setup word").

use super::*;

/// The Jugner Forest model, ROM/0/114.DAT.
const JUGNER_FILE: u32 = 204;
const RAIN_DIR: [u8; 4] = *b"rain";

/// A quad's corner, its local +X and its local +Y.
const CORNERS: [Vec3; 3] = [Vec3::ZERO, Vec3::X, Vec3::Y];

fn rain_sheet(name: [u8; 4]) -> Option<LiveGenerator> {
    let root = ffxi_dat::archive::open_test_install()?;
    let path = root.resolve(JUGNER_FILE).ok()?.path_under(&root);
    let bytes = std::fs::read(path).ok()?;
    let assets = crate::scheduler_runtime::parse_action_bytes(&bytes).1;
    let def = *assets
        .particle_defs_by_dir
        .get(&(RAIN_DIR, name))
        .expect("Jugner Forest defines the rain sheet");
    let mut g = live(def, f32::MAX);
    g.orientation = particle_orientation(&g.def);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.weather_container = true;
    g.template.positions = CORNERS.to_vec();
    emit(&mut g, 60.0);
    Some(g)
}

// The reference draws the curtain quads of `~1ra` upright along the world X axis, and the splash
// quads of `~1h0` flat on the ground, at every camera yaw and pitch.
#[test]
fn real_dat_batched_rain_quads_stay_fixed_in_the_world() {
    for (name, x_axis, y_axis) in [
        (*b"~1ra", Vec3::X, Vec3::NEG_Y),
        (*b"~1h0", Vec3::X, Vec3::NEG_Z),
    ] {
        let Some(g) = rain_sheet(name) else {
            return;
        };
        assert!(g.def.batched);
        let cloud = &g.particles[0].cloud;
        assert!(!cloud.is_empty());
        for cam in [
            Quat::IDENTITY,
            Quat::from_rotation_y(0.9),
            Quat::from_rotation_y(-2.0) * Quat::from_rotation_x(-0.8),
        ] {
            let (pos, _) = rebuilt(&g, element_view(&g, cam, Vec3::ZERO));
            assert_eq!(pos.len(), cloud.len() * CORNERS.len());
            let quad = &pos[..CORNERS.len()];
            let x = (quad[1] - quad[0]).normalize();
            let y = (quad[2] - quad[0]).normalize();
            assert!(x.distance(x_axis) < 1e-3, "{cam:?}: {x}");
            assert!(y.distance(y_axis) < 1e-3, "{cam:?}: {y}");
        }
    }
}

// The quads keep their orientation, but the offsets of the sub-particles still turn with the
// camera.
#[test]
fn real_dat_batched_rain_offsets_turn_with_the_camera() {
    let Some(g) = rain_sheet(*b"~1ra") else {
        return;
    };
    let p = &g.particles[0];
    let element = particle_draw(&g, p, &CelestialClock::default()).world;
    let cam = Quat::from_rotation_y(0.9);
    let (pos, _) = rebuilt(&g, element_view(&g, cam, Vec3::ZERO));
    let centres = sub_particle_centres(&g, p, cam, element);
    for (quad, centre) in pos.as_chunks::<{ CORNERS.len() }>().0.iter().zip(centres) {
        assert!(quad[0].distance(centre) < 1e-3, "{} {centre}", quad[0]);
    }
}

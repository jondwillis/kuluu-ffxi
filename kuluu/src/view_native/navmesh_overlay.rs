use super::{
    navmesh::{swap_navmesh_on_zone_change, NavmeshState},
    AppPhase,
};
use bevy::prelude::*;

pub struct NavmeshOverlayPlugin;
impl Plugin for NavmeshOverlayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NavmeshOverlayVisible>().add_systems(
            Update,
            draw_navmesh_overlay
                .after(swap_navmesh_on_zone_change)
                .run_if(overlay_visible)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}
#[derive(Resource, Default)]
pub struct NavmeshOverlayVisible(pub bool);
fn overlay_visible(visible: Res<NavmeshOverlayVisible>) -> bool {
    visible.0
}
fn draw_navmesh_overlay(mut gizmos: Gizmos, state: Res<NavmeshState>) {
    let color = Color::srgba(0.25, 1.0, 0.40, 0.75);

    let lift_bevy_y = 0.05;
    for (a, b) in &state.edges {
        let pa = detour_to_bevy(*a) + Vec3::Y * lift_bevy_y;
        let pb = detour_to_bevy(*b) + Vec3::Y * lift_bevy_y;
        gizmos.line(pa, pb, color);
    }
}

#[inline]
fn detour_to_bevy(d: [f32; 3]) -> Vec3 {
    Vec3::new(d[0], d[1], d[2])
}

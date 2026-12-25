use super::AppPhase;
use bevy::prelude::*;
use kuluu_render::SceneState;
use std::sync::{Arc, Mutex};

pub struct NavmeshPlugin;
impl Plugin for NavmeshPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NavmeshState>()
            .init_resource::<super::navmesh_overlay::NavmeshOverlayVisible>()
            .add_systems(
                Update,
                swap_navmesh_on_zone_change.run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), clear_navmesh);
    }
}
fn clear_navmesh(mut state: ResMut<NavmeshState>) {
    *state = NavmeshState::default();
}
#[derive(Resource, Default)]
pub struct NavmeshState {
    pub nav: Option<Arc<Mutex<ffxi_nav_recast::RecastNavMesh>>>,

    pub edges: Vec<([f32; 3], [f32; 3])>,

    pub zone_id: Option<u16>,

    pub in_myroom: bool,
}

pub(super) fn swap_navmesh_on_zone_change(scene: Res<SceneState>, mut state: ResMut<NavmeshState>) {
    let zone_id = scene.snapshot.zone_id;
    let in_myroom = scene.snapshot.myroom.is_some();
    if state.zone_id == zone_id && state.in_myroom == in_myroom {
        return;
    }
    state.zone_id = zone_id;
    state.in_myroom = in_myroom;
    state.edges.clear();
    state.nav = None;

    let Some(zone) = zone_id else {
        return;
    };

    // LSB navmeshes cover the surrounding city, not the Mog House interior model
    // (the zone id stays the city's inside the MH) — re-grounding against the
    // city mesh teleports the player onto the interior model's exterior shell.
    if in_myroom {
        tracing::debug!(zone_id = zone, "in Mog House — city navmesh off");
        return;
    }

    match ffxi_nav_recast::RecastNavMesh::for_zone(zone) {
        Ok(nav) => {
            state.edges = nav.polygon_edges_detour();
            state.nav = Some(Arc::new(Mutex::new(nav)));
            tracing::info!(
                zone_id = zone,
                edge_count = state.edges.len(),
                "navmesh: loaded for overlay + wall-slide"
            );
        }
        Err(ffxi_nav_recast::LoadError::NotAvailable(_)) => {
            tracing::debug!(zone_id = zone, "no navmesh upstream — wall-slide off");
        }
        Err(e) => {
            tracing::warn!(zone_id = zone, error = %e, "navmesh load failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap_app() -> App {
        let mut app = App::new();
        app.insert_resource(SceneState::default())
            .init_resource::<NavmeshState>()
            .add_systems(Update, swap_navmesh_on_zone_change);
        app
    }

    #[test]
    fn swap_requests_no_mesh_before_the_zone_is_known() {
        let mut app = swap_app();
        app.update();
        let state = app.world().resource::<NavmeshState>();
        assert_eq!(state.zone_id, None);
        assert!(state.nav.is_none());
        assert!(state.edges.is_empty());
    }

    #[test]
    fn swap_drops_the_mesh_when_the_zone_becomes_unknown() {
        let mut app = swap_app();
        let mut state = app.world_mut().resource_mut::<NavmeshState>();
        state.zone_id = Some(231);
        state.edges.push(([0.0; 3], [1.0; 3]));
        app.update();
        let state = app.world().resource::<NavmeshState>();
        assert_eq!(state.zone_id, None);
        assert!(state.edges.is_empty());
    }
}

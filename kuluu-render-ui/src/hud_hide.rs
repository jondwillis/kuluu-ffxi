use std::collections::HashMap;

use bevy::prelude::*;

use crate::ui_layout::{HudLayoutNode, HudPlace};

/// The compass and clock wrapper above the chat log.
#[derive(Component)]
#[require(CompassHides)]
pub struct CompassClockCluster;

/// Reasons to hide the compass and clock that leave their place in the layout empty. Each owner
/// writes its own field. The Items window's compass yield combines them with the windows that
/// take the place, and it alone shows and hides the cluster.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompassHides {
    /// An event runs.
    pub event: bool,
    /// The log fills the screen.
    pub full_log: bool,
}

impl CompassHides {
    pub fn any(self) -> bool {
        self.event || self.full_log
    }
}

/// The status-effect icon strip at the top left.
#[derive(Component)]
pub struct StatusIconCluster;

/// Independent HUD suppressors, OR-ed by [`apply_hud_hidden`]: the player's
/// own screenshot toggle must survive a cutscene or a zone-line hold taking
/// and giving back the HUD.
#[derive(Resource, Default)]
pub struct HudHidden {
    pub manual: bool,
    pub cutscene: bool,
    /// A zone-line request is in flight (`kuluu_render_world::zone_line_hold`).
    pub zoning: bool,
    /// A Mog House exit fade runs (`kuluu_render_world::mog_house_exit_hold`).
    pub mog_house_exit: bool,
    /// The client's zone loading overlay holds the HUD.
    pub zone_load: bool,
}

impl HudHidden {
    pub fn any(&self) -> bool {
        self.manual || self.cutscene || self.zoning || self.mog_house_exit || self.zone_load
    }
}

#[derive(Component)]
pub struct HudHideExempt;

#[derive(Resource, Default)]
pub struct HudHideStash(HashMap<Entity, Visibility>);

impl HudHideStash {
    /// The visibility `entity` gets back, while [`apply_hud_hidden`] hides it. Another
    /// suppressor that saves visibility reads this, so it does not save `Hidden`.
    pub fn original(&self, entity: Entity) -> Option<Visibility> {
        self.0.get(&entity).copied()
    }
}

/// A HUD surface is a root node or a node placed in a layout region. The
/// layout nodes stay visible, so an exempt surface below them stays visible.
pub type HudSurfaceFilter = (
    With<Node>,
    Or<(Without<ChildOf>, With<HudPlace>)>,
    Without<HudLayoutNode>,
    Without<HudHideExempt>,
);

pub fn apply_hud_hidden(
    hidden: Res<HudHidden>,
    mut stash: ResMut<HudHideStash>,
    mut roots: Query<(Entity, &mut Visibility), HudSurfaceFilter>,
) {
    if hidden.any() {
        for (entity, mut vis) in roots.iter_mut() {
            if *vis != Visibility::Hidden {
                stash.0.entry(entity).or_insert(*vis);
                *vis = Visibility::Hidden;
            }
        }
    } else if !stash.0.is_empty() {
        for (entity, mut vis) in roots.iter_mut() {
            if let Some(prev) = stash.0.get(&entity) {
                *vis = *prev;
            }
        }
        stash.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<HudHidden>();
        app.init_resource::<HudHideStash>();
        app.add_systems(Update, apply_hud_hidden);
        app
    }

    fn vis(app: &App, e: Entity) -> Visibility {
        *app.world().get::<Visibility>(e).unwrap()
    }

    #[test]
    fn hides_hud_roots_and_restores_prior_visibility() {
        let mut app = test_app();
        let shown = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();
        let closed = app
            .world_mut()
            .spawn((Node::default(), Visibility::Hidden))
            .id();

        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.update();
        assert_eq!(vis(&app, shown), Visibility::Hidden);
        assert_eq!(vis(&app, closed), Visibility::Hidden);

        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert_eq!(vis(&app, shown), Visibility::Inherited);
        assert_eq!(vis(&app, closed), Visibility::Hidden);
    }

    #[test]
    fn exempt_and_child_nodes_stay_visible() {
        let mut app = test_app();
        let exempt = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited, HudHideExempt))
            .id();
        let root = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();
        let child = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited, ChildOf(root)))
            .id();

        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.update();
        assert_eq!(vis(&app, exempt), Visibility::Inherited);
        assert_eq!(vis(&app, root), Visibility::Hidden);
        assert_eq!(vis(&app, child), Visibility::Inherited);
    }

    #[test]
    fn a_placed_surface_hides_and_an_exempt_one_beside_it_stays() {
        use crate::ui_layout::{HudLayoutPlugin, HudRegion};

        let mut app = test_app();
        app.add_plugins(HudLayoutPlugin::new(Startup));
        let place = HudPlace::at(HudRegion::LeftStack);
        let panel = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited, place))
            .id();
        let exempt = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited, place, HudHideExempt))
            .id();
        app.update();
        assert!(app.world().get::<ChildOf>(panel).is_some());

        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.update();
        assert_eq!(vis(&app, panel), Visibility::Hidden);
        assert_eq!(vis(&app, exempt), Visibility::Inherited);
        let world = app.world_mut();
        let layout_hidden = world
            .query_filtered::<&Visibility, With<HudLayoutNode>>()
            .iter(world)
            .any(|visibility| *visibility == Visibility::Hidden);
        assert!(
            !layout_hidden,
            "a hidden region would hide the exempt surface"
        );

        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert_eq!(vis(&app, panel), Visibility::Inherited);
    }

    #[test]
    fn root_spawned_while_hidden_is_hidden_then_restored() {
        let mut app = test_app();
        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.update();

        let late = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();
        app.update();
        assert_eq!(vis(&app, late), Visibility::Hidden);

        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert_eq!(vis(&app, late), Visibility::Inherited);
    }

    #[test]
    fn a_cutscene_release_does_not_undo_the_players_own_toggle() {
        let mut app = test_app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();

        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.world_mut().resource_mut::<HudHidden>().cutscene = true;
        app.update();
        assert_eq!(vis(&app, root), Visibility::Hidden);

        app.world_mut().resource_mut::<HudHidden>().cutscene = false;
        app.update();
        assert_eq!(vis(&app, root), Visibility::Hidden);

        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert_eq!(vis(&app, root), Visibility::Inherited);
    }

    #[test]
    fn reasserts_hidden_over_external_writes_while_hidden() {
        let mut app = test_app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Visibility::Inherited))
            .id();
        app.world_mut().resource_mut::<HudHidden>().manual = true;
        app.update();

        *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Visible;
        app.update();
        assert_eq!(vis(&app, root), Visibility::Hidden);

        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert_eq!(vis(&app, root), Visibility::Inherited);
    }
}

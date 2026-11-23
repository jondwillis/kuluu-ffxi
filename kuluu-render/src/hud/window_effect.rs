//! The Window Effect: menu windows open as a frame growing from their centre.
//!
//! [`WindowEffectPlugin`] watches every menu window body (a panel whose
//! [`PanelChrome`] is a menu kind) and scales it up from its centre when it
//! becomes visible while [`WindowPattern::effect`] is on. Only the window's
//! `UiTransform` scale changes, so layout is untouched. The reference also
//! plays a closing animation; Kuluu windows hide at once, so none is drawn.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::hud::chrome::PanelChrome;
use crate::hud::window_pattern::WindowPattern;

/// Time for a window to reach full size.
pub const OPEN_SECONDS: f32 = 0.2;
/// Scale of the first drawn frame, so the frame is a thin sliver and not
/// absent.
const START_SCALE: f32 = 0.05;

/// A window that is growing. Removed when it reaches full size.
#[derive(Component)]
pub struct WindowOpening {
    elapsed: f32,
}

pub struct WindowEffectPlugin;

impl Plugin for WindowEffectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowPattern>().add_systems(
            PostUpdate,
            (start_openings, animate_openings)
                .chain()
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

fn is_shown(node: &Node, visibility: &Visibility) -> bool {
    node.display != Display::None && *visibility != Visibility::Hidden
}

fn start_openings(
    mut commands: Commands,
    pattern: Option<Res<WindowPattern>>,
    windows: Query<(Entity, &PanelChrome, &Node, &Visibility)>,
    mut shown: Local<HashSet<Entity>>,
) {
    let effect = pattern.map(|p| p.effect).unwrap_or(true);
    let mut now = HashSet::new();
    for (entity, chrome, node, visibility) in &windows {
        if !chrome.is_menu_window() || !is_shown(node, visibility) {
            continue;
        }
        now.insert(entity);
        if effect && !shown.contains(&entity) {
            commands
                .entity(entity)
                .insert(WindowOpening { elapsed: 0.0 });
        }
    }
    *shown = now;
}

fn animate_openings(
    mut commands: Commands,
    time: Res<Time<Real>>,
    pattern: Option<Res<WindowPattern>>,
    mut windows: Query<(Entity, &mut WindowOpening, &mut UiTransform)>,
) {
    let effect = pattern.map(|p| p.effect).unwrap_or(true);
    for (entity, mut opening, mut transform) in &mut windows {
        opening.elapsed += time.delta_secs();
        let t = (opening.elapsed / OPEN_SECONDS).clamp(0.0, 1.0);
        if t >= 1.0 || !effect {
            transform.scale = Vec2::ONE;
            commands.entity(entity).remove::<WindowOpening>();
        } else {
            let eased = 1.0 - (1.0 - t) * (1.0 - t);
            transform.scale = Vec2::splat(START_SCALE + (1.0 - START_SCALE) * eased);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::hud::chrome::menu_frame;

    fn app(effect: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(WindowPattern {
                effect,
                ..default()
            })
            .add_systems(Update, (start_openings, animate_openings).chain());
        app
    }

    fn tick(app: &mut App, seconds: f32) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.update();
    }

    fn scale(app: &App, window: Entity) -> Vec2 {
        app.world().get::<UiTransform>(window).unwrap().scale
    }

    #[test]
    fn a_shown_menu_window_grows_from_a_sliver_to_full_size() {
        let mut app = app(true);
        let window = app.world_mut().spawn(menu_frame()).id();
        tick(&mut app, 0.02);
        let early = scale(&app, window);
        assert!(early.x < 0.5 && early.x > 0.0, "{early:?}");
        tick(&mut app, 0.05);
        assert!(scale(&app, window).x > early.x);
        tick(&mut app, OPEN_SECONDS);
        assert_eq!(scale(&app, window), Vec2::ONE);
        assert!(app.world().get::<WindowOpening>(window).is_none());
    }

    #[test]
    fn effect_off_shows_the_complete_window() {
        let mut app = app(false);
        let window = app.world_mut().spawn(menu_frame()).id();
        tick(&mut app, 0.02);
        assert_eq!(scale(&app, window), Vec2::ONE);
    }

    #[test]
    fn a_hidden_window_grows_again_when_it_reopens() {
        let mut app = app(true);
        let window = app.world_mut().spawn(menu_frame()).id();
        tick(&mut app, OPEN_SECONDS * 2.0);
        app.world_mut().get_mut::<Node>(window).unwrap().display = Display::None;
        tick(&mut app, 0.02);
        app.world_mut().get_mut::<Node>(window).unwrap().display = Display::Flex;
        tick(&mut app, 0.02);
        assert!(scale(&app, window).x < 0.5);
    }

    #[test]
    fn hud_panels_do_not_animate() {
        let mut app = app(true);
        let panel = app
            .world_mut()
            .spawn((PanelChrome::PLAIN, Node::default()))
            .id();
        tick(&mut app, 0.02);
        assert_eq!(scale(&app, panel), Vec2::ONE);
    }
}

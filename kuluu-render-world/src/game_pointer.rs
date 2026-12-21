//! The reference game pointer: a sprite drawn into the frame, not an OS cursor icon.
//!
//! Over the world it is a small brown arrow. Over an actor or an interactive UI element a white
//! ring surrounds it. Keyboard or pad input hides it until the pointer moves, and a camera drag
//! hides it while the pointer is locked. The art is built from Bevy UI nodes, so it scales with
//! the UI scale. Omitting [`GamePointerSpritePlugin`] leaves [`crate::cursor::CursorPlugin`]
//! writing OS cursor icons.

use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::cursor::{resolve_cursor_style_system, CursorStyle};
use crate::mouse::MousePointer;
use kuluu_render_ui::ui_style::Length;

/// What the game pointer sprite shows this frame.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PointerPresentation {
    #[default]
    Arrow,
    Ring,
    Hidden,
}

/// True while keyboard or pad input has hidden the pointer. Pointer motion clears it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PointerHiddenByInput(pub bool);

/// Present while the sprite owns pointer presentation. The OS icon writer stays idle then.
#[derive(Resource, Debug, Default)]
pub struct GamePointerSpriteActive;

#[derive(Component)]
struct PointerSprite;

#[derive(Component)]
struct PointerRing;

const ARROW_WIDTH: f32 = 9.0;
const ARROW_HEIGHT: f32 = 14.0;
const RING_DIAMETER: f32 = 22.0;
const RING_BORDER: f32 = 2.0;
const ARROW_FILL: Color = Color::hsl(30.0, 0.65, 0.32);

/// Pure resolution of the sprite from the pointer state.
pub fn resolve_presentation(
    hidden_by_input: bool,
    pointer_in_window: bool,
    style: CursorStyle,
) -> PointerPresentation {
    if hidden_by_input || !pointer_in_window || style == CursorStyle::Rotate {
        PointerPresentation::Hidden
    } else if style == CursorStyle::Hand {
        PointerPresentation::Ring
    } else {
        PointerPresentation::Arrow
    }
}

pub struct GamePointerSpritePlugin;

impl Plugin for GamePointerSpritePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerPresentation>()
            .init_resource::<PointerHiddenByInput>()
            .init_resource::<GamePointerSpriteActive>()
            .add_systems(Startup, spawn_pointer_sprite)
            .add_systems(
                Update,
                (
                    track_pointer_input_system,
                    resolve_presentation_system,
                    place_pointer_sprite_system,
                )
                    .chain()
                    .after(resolve_cursor_style_system),
            );
    }
}

fn spawn_pointer_sprite(mut commands: Commands) {
    commands
        .spawn((
            PointerSprite,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            GlobalZIndex(i32::MAX - 1),
            Visibility::Hidden,
            // The sprite sits under the pointer. A pickable node would take the hover from the
            // actor that shows the ring. The ring then hides and the hover returns, in a loop.
            Pickable::IGNORE,
        ))
        .with_children(|sprite| {
            sprite.spawn((
                PointerRing,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(-RING_DIAMETER / 2.0 + ARROW_WIDTH / 3.0).val(),
                    top: Length::points(-RING_DIAMETER / 2.0 + ARROW_HEIGHT / 3.0).val(),
                    width: Length::points(RING_DIAMETER).val(),
                    height: Length::points(RING_DIAMETER).val(),
                    border: UiRect::all(Length::points(RING_BORDER).val()),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(Color::WHITE),
                Visibility::Hidden,
                Pickable::IGNORE,
            ));
            // A zero-size node whose left border mitres into a right triangle, tip at the origin.
            sprite.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect {
                        left: Length::points(ARROW_WIDTH).val(),
                        bottom: Length::points(ARROW_HEIGHT).val(),
                        ..default()
                    },
                    ..default()
                },
                BorderColor {
                    left: ARROW_FILL,
                    ..BorderColor::all(Color::NONE)
                },
                Pickable::IGNORE,
            ));
        });
}

fn track_pointer_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    pointer: Res<MousePointer>,
    mut last_pos: Local<Option<Vec2>>,
    mut hidden: ResMut<PointerHiddenByInput>,
) {
    let moved = pointer.cursor_pos != *last_pos && pointer.cursor_pos.is_some();
    *last_pos = pointer.cursor_pos;
    let pressed = keys.get_just_pressed().next().is_some()
        || gamepads
            .iter()
            .any(|pad| pad.get_just_pressed().next().is_some());
    // Pointer motion wins over a key in the same frame, since the pointer is where the user is.
    let want = if moved { false } else { pressed || hidden.0 };
    if hidden.0 != want {
        hidden.0 = want;
    }
}

fn resolve_presentation_system(
    hidden: Res<PointerHiddenByInput>,
    style: Res<CursorStyle>,
    pointer: Res<MousePointer>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut presentation: ResMut<PointerPresentation>,
) {
    let focused = window.single().map(|w| w.focused).unwrap_or(true);
    let want = resolve_presentation(hidden.0, pointer.cursor_pos.is_some() && focused, *style);
    presentation.set_if_neq(want);
}

fn place_pointer_sprite_system(
    presentation: Res<PointerPresentation>,
    pointer: Res<MousePointer>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut sprite: Query<(&mut Node, &mut Visibility), (With<PointerSprite>, Without<PointerRing>)>,
    mut ring: Query<&mut Visibility, With<PointerRing>>,
) {
    let Ok((mut node, mut shown)) = sprite.single_mut() else {
        return;
    };
    let (Some(pos), true) = (
        pointer.cursor_pos,
        *presentation != PointerPresentation::Hidden,
    ) else {
        shown.set_if_neq(Visibility::Hidden);
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    // Percent of the root node tracks the pointer at any UI scale and root size.
    let at = pos / Vec2::new(window.width().max(1.0), window.height().max(1.0)) * 100.0;
    node.left = Val::Percent(at.x);
    node.top = Val::Percent(at.y);
    shown.set_if_neq(Visibility::Inherited);
    if let Ok(mut ring) = ring.single_mut() {
        ring.set_if_neq(if *presentation == PointerPresentation::Ring {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::CursorPlugin;
    use crate::picking::HoveredEntity;
    use bevy::window::{CursorIcon, SystemCursorIcon};

    #[test]
    fn world_gives_arrow_actor_or_ui_gives_ring() {
        use PointerPresentation::*;
        assert_eq!(resolve_presentation(false, true, CursorStyle::Arrow), Arrow);
        assert_eq!(resolve_presentation(false, true, CursorStyle::Hand), Ring);
    }

    #[test]
    fn keyboard_drag_and_absence_hide_the_pointer() {
        use PointerPresentation::Hidden;
        assert_eq!(resolve_presentation(true, true, CursorStyle::Hand), Hidden);
        assert_eq!(
            resolve_presentation(false, true, CursorStyle::Rotate),
            Hidden
        );
        assert_eq!(
            resolve_presentation(false, false, CursorStyle::Arrow),
            Hidden
        );
    }

    fn input_app() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<MousePointer>()
            .init_resource::<PointerHiddenByInput>()
            .add_systems(Update, track_pointer_input_system);
        app
    }

    #[test]
    fn a_key_hides_and_pointer_motion_shows() {
        let mut app = input_app();
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(5.0, 5.0));
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        app.update();
        assert!(app.world().resource::<PointerHiddenByInput>().0);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(KeyCode::ArrowDown);
        app.update();
        assert!(
            app.world().resource::<PointerHiddenByInput>().0,
            "stays hidden"
        );
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(9.0, 5.0));
        app.update();
        assert!(!app.world().resource::<PointerHiddenByInput>().0);
    }

    #[test]
    fn no_sprite_node_takes_the_hover() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_pointer_sprite);
        app.update();
        let world = app.world_mut();
        // The app spawns only the sprite, so every UI node belongs to it.
        let nodes: Vec<Entity> = world
            .query_filtered::<Entity, With<Node>>()
            .iter(world)
            .collect();
        assert_eq!(nodes.len(), 3, "root, ring and arrow");
        for node in nodes {
            let pickable = world.get::<Pickable>(node);
            assert!(
                pickable.is_some_and(|p| !p.should_block_lower && !p.is_hoverable),
                "{node} is pickable"
            );
        }
    }

    fn icon_after_hover(with_sprite: bool) -> Option<CursorIcon> {
        let mut app = App::new();
        app.init_resource::<MousePointer>()
            .init_resource::<crate::mouse::CursorLockRequest>()
            .insert_resource(HoveredEntity { id: Some(1) })
            .init_resource::<ButtonInput<KeyCode>>()
            .add_plugins(CursorPlugin);
        if with_sprite {
            app.add_plugins(GamePointerSpritePlugin);
        }
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.update();
        app.world().entity(window).get::<CursorIcon>().cloned()
    }

    #[test]
    fn omitting_the_plugin_restores_os_icons() {
        assert_eq!(
            icon_after_hover(false),
            Some(CursorIcon::System(SystemCursorIcon::Pointer))
        );
        assert_eq!(icon_after_hover(true), None);
    }
}

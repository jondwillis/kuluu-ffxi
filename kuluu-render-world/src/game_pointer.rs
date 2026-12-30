//! The reference game pointer: a sprite drawn into the frame, not an OS cursor icon.
//!
//! Over the world it is a small brown up-left arrow with a square trailing it and a light that
//! moves over both. Over an actor or an interactive UI element a pulsing white ring surrounds it.
//! A held list scroll grip makes it an up/down double arrow. A held camera or walking drag draws
//! a blue arrow that points along the drag. Keyboard or pad input hides it until the pointer
//! moves, and Hide Windows (Scroll Lock) hides it even while the pointer moves. After a menu focus
//! change without pointer motion it glides to the focused row. The art is Bevy UI nodes and
//! generated images, so it scales with the UI scale. Omitting [`GamePointerSpritePlugin`] leaves
//! [`crate::cursor::CursorPlugin`] writing OS cursor icons.

mod arrow;
mod ring;

use arrow::ArrowFrames;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::cursor::{resolve_cursor_style_system, CursorStyle};
use crate::mouse::{DragTrack, MouseButtonRoles, MousePointer};
use kuluu_render_ui::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiQuad};
use kuluu_render_ui::hud_hide::{HudHidden, HudHideExempt};
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::pointer_marks::{
    over_scroll_grip, FocusedRowCell, FocusedRowPointer, ScrollGrip,
};
use kuluu_render_ui::ui_style::Length;

/// What the game pointer sprite shows this frame.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PointerPresentation {
    #[default]
    Arrow,
    Ring,
    /// An up/down double arrow while a list scroll grip is held.
    ScrollGrip,
    /// The blue arrow of a held camera or walking drag, turned by [`PointerDragAngle`].
    Drag,
    Hidden,
}

/// Clockwise radians from straight up to the held drag's direction.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct PointerDragAngle(pub f32);

/// Where the sprite draws while it differs from the pointer: a glide to the focused menu row. The
/// next pointer motion clears it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct PointerGlide {
    pub draw: Option<Vec2>,
    target: Vec2,
    /// Ease timer in the reference's 30 Hz ticks. It starts at 18 and the distance halves per tick.
    ticks_left: f32,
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

#[derive(Component)]
struct PointerArrow;

#[derive(Component)]
struct PointerGrip;

#[derive(Component)]
struct PointerDragArrow;

const ARROW_FILL: Color = Color::hsl(30.0, 0.65, 0.32);
const DRAG_FILL: Color = Color::hsl(230.0, 0.75, 0.55);
/// The reference draws the drag arrow at twice the pointer arrow's scale.
const DRAG_WIDTH: f32 = 18.0;
const DRAG_HEIGHT: f32 = 28.0;
const GRIP_HALF_WIDTH: f32 = 5.0;
const GRIP_HEAD: f32 = 6.0;
const GRIP_GAP: f32 = 2.0;
/// The reference eases at 30 Hz: the timer starts at 18 and the distance halves each tick.
const GLIDE_TICKS: f32 = 18.0;
const GLIDE_TICK_HZ: f32 = 30.0;
/// Hover moves menu focus a frame after the pointer. A focus change this soon after pointer
/// motion follows the pointer and starts no glide.
const GLIDE_QUIET_SECS: f32 = 0.25;
/// The glide ends this far along each row's width from the cell's left edge.
const ROW_ANCHOR_FRACTION: f32 = 0.25;

/// The facts that decide what the sprite shows.
#[derive(Debug, Clone, Copy, Default)]
pub struct PointerFacts {
    pub hidden_by_input: bool,
    pub in_window: bool,
    pub style: CursorStyle,
    pub dragging: bool,
    pub holds_scroll_grip: bool,
}

/// Pure resolution of the sprite from the pointer state.
pub fn resolve_presentation(facts: PointerFacts) -> PointerPresentation {
    if facts.hidden_by_input || !facts.in_window {
        PointerPresentation::Hidden
    } else if facts.dragging || facts.style == CursorStyle::Rotate {
        PointerPresentation::Drag
    } else if facts.holds_scroll_grip {
        PointerPresentation::ScrollGrip
    } else if facts.style == CursorStyle::Hand {
        PointerPresentation::Ring
    } else {
        PointerPresentation::Arrow
    }
}

/// Clockwise radians from straight up to `drag`, with y down. None for a drag too short to aim.
pub fn drag_angle(drag: Vec2) -> Option<f32> {
    (drag.length_squared() >= 1.0).then(|| drag.x.atan2(-drag.y))
}

/// One glide step of `dt` seconds toward `target` from `from`. The distance halves each 30 Hz tick.
pub fn glide_step(from: Vec2, target: Vec2, ticks_left: f32, dt: f32) -> (Vec2, f32) {
    let ticks = dt * GLIDE_TICK_HZ;
    let left = ticks_left - ticks;
    if left <= 0.0 {
        (target, 0.0)
    } else {
        (from.lerp(target, 1.0 - 0.5_f32.powf(ticks)), left)
    }
}

pub struct GamePointerSpritePlugin;

impl Plugin for GamePointerSpritePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerPresentation>()
            .init_resource::<PointerHiddenByInput>()
            .init_resource::<PointerDragAngle>()
            .init_resource::<PointerGlide>()
            .init_resource::<PointerRest>()
            .init_resource::<GamePointerSpriteActive>()
            .add_systems(Startup, spawn_pointer_sprite)
            .add_systems(
                Update,
                (
                    track_pointer_input_system,
                    glide_to_focused_row_system,
                    resolve_presentation_system,
                    place_pointer_sprite_system,
                    animate_pointer_sprite_system,
                )
                    .chain()
                    .after(resolve_cursor_style_system),
            );
    }
}

fn pointer_node() -> impl Bundle {
    (Pickable::IGNORE, Visibility::Hidden)
}

fn spawn_pointer_sprite(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let frames = ArrowFrames::new(&mut images);
    let first = frames.0[0].clone();
    commands.insert_resource(frames);
    commands.insert_resource(RingArt(images.add(ring::image())));
    commands
        .spawn((
            PointerSprite,
            // Hide Windows hides the sprite through its own rule, which motion cannot undo.
            HudHideExempt,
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
                PointerArrow,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(arrow::ART_ORIGIN).val(),
                    top: Length::points(arrow::ART_ORIGIN).val(),
                    width: Length::points(arrow::ART_SPAN).val(),
                    height: Length::points(arrow::ART_SPAN).val(),
                    ..default()
                },
                ImageNode::new(first),
                pointer_node(),
            ));
            // Over the arrow. It gets its image or byte-space quad from the animation system.
            sprite.spawn((
                PointerRing,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(-ring::HALF_EXTENT).val(),
                    top: Length::points(-ring::HALF_EXTENT).val(),
                    width: Length::points(2.0 * ring::HALF_EXTENT).val(),
                    height: Length::points(2.0 * ring::HALF_EXTENT).val(),
                    ..default()
                },
                UiTransform::default(),
                pointer_node(),
            ));
            // Up and down heads about the pointer. Each is a zero-size node whose bottom or top
            // border mitres into an isosceles triangle.
            sprite
                .spawn((
                    PointerGrip,
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    pointer_node(),
                ))
                .with_children(|grip| {
                    for up in [true, false] {
                        let side = Length::points(GRIP_HALF_WIDTH).val();
                        let head = Length::points(GRIP_HEAD).val();
                        let (border, top, color) = if up {
                            (
                                UiRect {
                                    left: side,
                                    right: side,
                                    bottom: head,
                                    ..default()
                                },
                                -(GRIP_HEAD + GRIP_GAP),
                                BorderColor {
                                    bottom: ARROW_FILL,
                                    ..BorderColor::all(Color::NONE)
                                },
                            )
                        } else {
                            (
                                UiRect {
                                    left: side,
                                    right: side,
                                    top: head,
                                    ..default()
                                },
                                GRIP_GAP,
                                BorderColor {
                                    top: ARROW_FILL,
                                    ..BorderColor::all(Color::NONE)
                                },
                            )
                        };
                        grip.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Length::points(-GRIP_HALF_WIDTH).val(),
                                top: Length::points(top).val(),
                                border,
                                ..default()
                            },
                            color,
                            Pickable::IGNORE,
                        ));
                    }
                });
            // An isosceles triangle pointing up, turned about its centre, which sits on the pointer.
            sprite.spawn((
                PointerDragArrow,
                Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(-DRAG_WIDTH / 2.0).val(),
                    top: Length::points(-DRAG_HEIGHT / 2.0).val(),
                    border: UiRect {
                        left: Length::points(DRAG_WIDTH / 2.0).val(),
                        right: Length::points(DRAG_WIDTH / 2.0).val(),
                        bottom: Length::points(DRAG_HEIGHT).val(),
                        ..default()
                    },
                    ..default()
                },
                BorderColor {
                    bottom: DRAG_FILL,
                    ..BorderColor::all(Color::NONE)
                },
                UiTransform::default(),
                pointer_node(),
            ));
        });
}

fn track_pointer_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    pointer: Res<MousePointer>,
    hud_hidden: Option<Res<HudHidden>>,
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
    let mut want = if moved { false } else { pressed || hidden.0 };
    // Hide Windows forces the sprite hidden every frame. Motion does not bring it back, and after
    // the second toggle it stays hidden until the next motion.
    if hud_hidden.is_some_and(|hud| hud.manual) {
        want = true;
    }
    if hidden.0 != want {
        hidden.0 = want;
    }
}

/// The last pointer position, kept for the sprite while the window loses focus. The mouse
/// collector resets `MousePointer` on focus loss to cancel drags; the reference sprite stays
/// where it was, so the sprite path keeps its own copy until the next pointer position arrives.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct PointerRest {
    last: Option<Vec2>,
    kept: bool,
}

impl PointerRest {
    /// Folds in this frame's pointer and focus; returns where the sprite sits, if anywhere.
    fn settle(&mut self, cursor: Option<Vec2>, focused: bool) -> Option<Vec2> {
        if cursor.is_some() {
            self.last = cursor;
            self.kept = false;
            return cursor;
        }
        if !focused && self.last.is_some() {
            self.kept = true;
        }
        self.kept.then_some(self.last).flatten()
    }
}

/// What the glide system remembers between frames.
#[derive(Default)]
struct GlideMemory {
    cursor: Option<Vec2>,
    target: Option<Vec2>,
    quiet_secs: f32,
}

/// Starts and steps the glide to the focused menu row. A focus change that no pointer motion
/// caused (a click that closes a menu, a click that opens one) sends the sprite to the new row.
fn glide_to_focused_row_system(
    time: Option<Res<Time>>,
    pointer: Res<MousePointer>,
    pointers: Query<(&InheritedVisibility, &ChildOf), With<FocusedRowPointer>>,
    rows: Query<(&InheritedVisibility, &ComputedNode, &UiGlobalTransform), With<FocusedRowCell>>,
    parents: Query<&ChildOf>,
    cells: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut glide: ResMut<PointerGlide>,
    mut memory: Local<GlideMemory>,
) {
    let dt = time.map_or(0.0, |time| time.delta_secs());
    if pointer.cursor_pos != memory.cursor {
        memory.cursor = pointer.cursor_pos;
        memory.quiet_secs = 0.0;
        if *glide != PointerGlide::default() {
            *glide = PointerGlide::default();
        }
    } else {
        memory.quiet_secs += dt;
    }
    let anchor_in = |node: &ComputedNode, at: &UiGlobalTransform| {
        let scale = node.inverse_scale_factor();
        let size = node.size() * scale;
        let center = at.translation * scale;
        Vec2::new(
            center.x - size.x / 2.0 + size.x * ROW_ANCHOR_FRACTION,
            center.y,
        )
    };
    // A menu row pointer hangs from an anchor inside the row's cell; a list marks the row itself.
    let target = pointers
        .iter()
        .filter(|(visible, _)| visible.get())
        .find_map(|(_, anchor)| {
            let cell = parents.get(anchor.parent()).ok()?.parent();
            let (node, at) = cells.get(cell).ok()?;
            Some(anchor_in(node, at))
        })
        .or_else(|| {
            rows.iter()
                .find(|(visible, node, _)| visible.get() && node.size().cmpgt(Vec2::ZERO).all())
                .map(|(_, node, at)| anchor_in(node, at))
        });
    if let (Some(target), Some(start)) = (target, pointer.cursor_pos) {
        let changed = memory
            .target
            .is_none_or(|last| last.distance_squared(target) > 1.0);
        if changed && memory.quiet_secs >= GLIDE_QUIET_SECS {
            glide.draw = Some(glide.draw.unwrap_or(start));
            glide.target = target;
            glide.ticks_left = GLIDE_TICKS;
        }
    }
    memory.target = target;
    if let (Some(from), true) = (glide.draw, glide.ticks_left > 0.0) {
        let (at, left) = glide_step(from, glide.target, glide.ticks_left, dt);
        glide.draw = Some(at);
        glide.ticks_left = left;
    }
}

fn pointer_over_scroll_grip(
    pointer: Vec2,
    grips: &Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<ScrollGrip>>,
) -> bool {
    grips
        .iter()
        .any(|(node, at, visible)| over_scroll_grip(pointer, node, at, visible))
}

/// The drag that shows the drag arrow: a camera or walk drag, which only the world, and a right
/// drag under the engaged Commands list, take. A drag pressed on a menu row or a scroll grip keeps
/// the pointer's own shape.
fn camera_or_walk_drag(
    pointer: &MousePointer,
    mode: Option<&InputMode>,
    roles: MouseButtonRoles,
) -> Option<DragTrack> {
    if let Some(mode) = mode.filter(|mode| !matches!(mode, InputMode::World)) {
        // The engaged list keeps the camera drag; walk drags stay the world's.
        (mode.at_base() && pointer.right && pointer.right_dragged).then_some(pointer.right_track)
    } else if pointer.right && pointer.right_dragged {
        Some(pointer.right_track)
    } else if pointer.left && pointer.left_dragged {
        Some(pointer.left_track)
    } else {
        (roles == MouseButtonRoles::MiddleWalks && pointer.middle && pointer.middle_dragged)
            .then_some(pointer.middle_track)
    }
}

/// The left button's hold on a scroll grip, latched at the press so that the grip stays held while
/// the list scrolls its thumb away from the press point.
#[derive(Default)]
struct GripHold {
    was_down: bool,
    held: bool,
}

fn resolve_presentation_system(
    hidden: Res<PointerHiddenByInput>,
    style: Res<CursorStyle>,
    pointer: Res<MousePointer>,
    mode: Option<Res<InputMode>>,
    roles: Option<Res<MouseButtonRoles>>,
    mut grip: Local<GripHold>,
    window: Query<&Window, With<PrimaryWindow>>,
    grips: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<ScrollGrip>>,
    mut presentation: ResMut<PointerPresentation>,
    mut angle: ResMut<PointerDragAngle>,
    mut rest: ResMut<PointerRest>,
) {
    let focused = window.single().map(|w| w.focused).unwrap_or(true);
    let held = camera_or_walk_drag(
        &pointer,
        mode.as_deref(),
        roles.as_deref().copied().unwrap_or_default(),
    );
    if !pointer.left {
        grip.held = false;
    } else if !grip.was_down {
        grip.held = pointer
            .left_track
            .press_pos
            .is_some_and(|at| pointer_over_scroll_grip(at, &grips));
    }
    grip.was_down = pointer.left;
    if let (Some(track), Some(at)) = (held, pointer.cursor_pos) {
        let drag = track
            .press_pos
            .map_or(track.travel_since_press, |from| at - from);
        if let Some(radians) = drag_angle(drag) {
            angle.set_if_neq(PointerDragAngle(radians));
        }
    }
    let want = resolve_presentation(PointerFacts {
        hidden_by_input: hidden.0,
        in_window: rest.settle(pointer.cursor_pos, focused).is_some(),
        style: *style,
        dragging: held.is_some(),
        holds_scroll_grip: grip.held,
    });
    presentation.set_if_neq(want);
}

/// The visible parts of the sprite, each toggled by what the pointer shows.
#[derive(bevy::ecs::system::SystemParam)]
struct SpriteParts<'w, 's> {
    ring: Query<'w, 's, &'static mut Visibility, (With<PointerRing>, Without<PointerSprite>)>,
    arrow: Query<
        'w,
        's,
        &'static mut Visibility,
        (
            With<PointerArrow>,
            Without<PointerRing>,
            Without<PointerSprite>,
        ),
    >,
    grip: Query<
        'w,
        's,
        &'static mut Visibility,
        (
            With<PointerGrip>,
            Without<PointerRing>,
            Without<PointerArrow>,
            Without<PointerSprite>,
        ),
    >,
    drag: Query<
        'w,
        's,
        (&'static mut Visibility, &'static mut UiTransform),
        (
            With<PointerDragArrow>,
            Without<PointerRing>,
            Without<PointerArrow>,
            Without<PointerGrip>,
            Without<PointerSprite>,
        ),
    >,
}

fn place_pointer_sprite_system(
    presentation: Res<PointerPresentation>,
    angle: Res<PointerDragAngle>,
    glide: Res<PointerGlide>,
    pointer: Res<MousePointer>,
    rest: Res<PointerRest>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut sprite: Query<(&mut Node, &mut Visibility), With<PointerSprite>>,
    mut parts: SpriteParts,
) {
    let Ok((mut node, mut shown)) = sprite.single_mut() else {
        return;
    };
    let (Some(pos), true) = (
        glide
            .draw
            .or(pointer.cursor_pos)
            .or(rest.kept.then_some(rest.last).flatten()),
        *presentation != PointerPresentation::Hidden,
    ) else {
        shown.set_if_neq(Visibility::Hidden);
        return;
    };
    let Ok(window) = window.single() else {
        return;
    };
    let size = Vec2::new(window.width().max(1.0), window.height().max(1.0));
    // A locked camera drag moves the virtual pointer past the window edge. The sprite stays in.
    let at = pos.clamp(Vec2::ZERO, size) / size * 100.0;
    // Percent of the root node tracks the pointer at any UI scale and root size.
    node.left = Val::Percent(at.x);
    node.top = Val::Percent(at.y);
    shown.set_if_neq(Visibility::Inherited);
    let show = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    use PointerPresentation::*;
    for mut v in &mut parts.ring {
        v.set_if_neq(show(*presentation == Ring));
    }
    for mut v in &mut parts.arrow {
        v.set_if_neq(show(matches!(*presentation, Arrow | Ring)));
    }
    for mut v in &mut parts.grip {
        v.set_if_neq(show(*presentation == ScrollGrip));
    }
    for (mut v, mut transform) in &mut parts.drag {
        v.set_if_neq(show(*presentation == Drag));
        transform.rotation = Rot2::radians(angle.0);
    }
}

#[derive(Resource)]
struct RingArt(Handle<Image>);

/// Advances the arrow's light and the ring's pulse, and writes only what a new step changes. The
/// ring draws additively on the byte-space path, and blends over the frame where that is absent.
fn animate_pointer_sprite_system(
    mut commands: Commands,
    time: Option<Res<Time>>,
    byte_space: Option<Res<ByteSpaceUiAvailable>>,
    frames: Res<ArrowFrames>,
    art: Res<RingArt>,
    mut arrows: Query<&mut ImageNode, (With<PointerArrow>, Without<PointerRing>)>,
    mut rings: Query<
        (
            Entity,
            &mut UiTransform,
            Option<&mut ByteSpaceUiQuad>,
            Option<&mut ImageNode>,
        ),
        With<PointerRing>,
    >,
) {
    let step = arrow::frame_at(time.map_or(0.0, |time| time.elapsed_secs()));
    let frame = &frames.0[step];
    for mut image in &mut arrows {
        if image.image != *frame {
            image.image = frame.clone();
        }
    }
    let scale = Vec2::splat(ring::scale(step));
    let colour = Color::WHITE.with_alpha(ring::opacity(step));
    for (entity, mut transform, quad, image) in &mut rings {
        if transform.scale != scale {
            transform.scale = scale;
        }
        match (byte_space.is_some(), quad, image) {
            (true, Some(mut quad), _) => {
                let colours = ring::loaded_colors(step);
                if quad.prepared.loaded_colors != colours {
                    quad.prepared.loaded_colors = colours;
                }
            }
            (true, None, _) => {
                commands
                    .entity(entity)
                    .remove::<ImageNode>()
                    .insert(ring::quad(art.0.clone(), step));
            }
            (false, _, Some(mut image)) => {
                if image.color != colour {
                    image.color = colour;
                }
            }
            (false, _, None) => {
                commands.entity(entity).insert(ImageNode {
                    color: colour,
                    ..ImageNode::new(art.0.clone())
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::CursorPlugin;
    use crate::picking::HoveredEntity;
    use bevy::window::{CursorIcon, SystemCursorIcon};

    #[test]
    fn only_a_world_camera_or_walk_drag_draws_the_drag_arrow() {
        use MouseButtonRoles::{LeftWalks, MiddleWalks};
        let held = MousePointer {
            left: true,
            left_dragged: true,
            ..Default::default()
        };
        let middle = MousePointer {
            middle: true,
            middle_dragged: true,
            ..Default::default()
        };
        let world = InputMode::World;
        let menu = InputMode::Menu(kuluu_render_ui::input_mode::MenuStack::root());
        assert!(camera_or_walk_drag(&held, Some(&world), MiddleWalks).is_some());
        assert!(camera_or_walk_drag(&held, Some(&menu), MiddleWalks).is_none());
        assert!(camera_or_walk_drag(&middle, Some(&world), MiddleWalks).is_some());
        assert!(camera_or_walk_drag(&middle, Some(&world), LeftWalks).is_none());

        let right = MousePointer {
            right: true,
            right_dragged: true,
            ..Default::default()
        };
        let engaged = {
            use kuluu_render_ui::commands_context::CommandsContext;
            use kuluu_render_ui::input_mode::{EngagedActionMenuToken, MenuStack};
            let snapshot = kuluu_snapshot::SceneSnapshot {
                stage: kuluu_snapshot::Stage::InZone,
                self_char_id: Some(18),
                ..Default::default()
            };
            let mut context = CommandsContext::observe(&snapshot, None, true, false).unwrap();
            context.engaged_menu = Some(EngagedActionMenuToken(1));
            InputMode::Menu(MenuStack::commands(context))
        };
        assert!(camera_or_walk_drag(&right, Some(&engaged), MiddleWalks).is_some());
        assert!(camera_or_walk_drag(&held, Some(&engaged), MiddleWalks).is_none());
        assert!(camera_or_walk_drag(&right, Some(&menu), MiddleWalks).is_none());
    }

    fn facts(f: impl FnOnce(&mut PointerFacts)) -> PointerFacts {
        let mut facts = PointerFacts {
            in_window: true,
            ..default()
        };
        f(&mut facts);
        facts
    }

    #[test]
    fn world_gives_arrow_actor_or_ui_gives_ring() {
        use PointerPresentation::*;
        assert_eq!(resolve_presentation(facts(|_| {})), Arrow);
        assert_eq!(
            resolve_presentation(facts(|f| f.style = CursorStyle::Hand)),
            Ring
        );
    }

    #[test]
    fn keyboard_and_absence_hide_the_pointer() {
        use PointerPresentation::Hidden;
        assert_eq!(
            resolve_presentation(facts(|f| {
                f.hidden_by_input = true;
                f.style = CursorStyle::Hand;
            })),
            Hidden
        );
        assert_eq!(resolve_presentation(facts(|f| f.in_window = false)), Hidden);
    }

    #[test]
    fn a_held_drag_shows_the_drag_arrow_and_a_scroll_grip_the_double_arrow() {
        use PointerPresentation::*;
        assert_eq!(
            resolve_presentation(facts(|f| f.style = CursorStyle::Rotate)),
            Drag
        );
        assert_eq!(resolve_presentation(facts(|f| f.dragging = true)), Drag);
        assert_eq!(
            resolve_presentation(facts(|f| {
                f.holds_scroll_grip = true;
                f.style = CursorStyle::Hand;
            })),
            ScrollGrip
        );
    }

    #[test]
    fn the_drag_angle_runs_clockwise_from_up() {
        use std::f32::consts::{FRAC_PI_2, PI};
        let near = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(near(drag_angle(Vec2::new(0.0, -10.0)).unwrap(), 0.0));
        assert!(near(drag_angle(Vec2::new(10.0, 0.0)).unwrap(), FRAC_PI_2));
        assert!(near(drag_angle(Vec2::new(0.0, 10.0)).unwrap(), PI));
        assert!(
            drag_angle(Vec2::new(0.3, 0.2)).is_none(),
            "too short to aim"
        );
    }

    #[test]
    fn the_glide_halves_the_distance_per_tick_and_lands_after_eighteen() {
        let tick = 1.0 / GLIDE_TICK_HZ;
        let (at, left) = glide_step(Vec2::ZERO, Vec2::new(100.0, 0.0), GLIDE_TICKS, tick);
        assert!((at.x - 50.0).abs() < 1e-3);
        assert!((left - 17.0).abs() < 1e-3);
        let (at, left) = glide_step(Vec2::ZERO, Vec2::new(100.0, 0.0), 0.5, tick);
        assert_eq!((at, left), (Vec2::new(100.0, 0.0), 0.0));
    }

    #[test]
    fn the_sprite_keeps_its_place_through_focus_loss_until_the_next_position() {
        let mut rest = PointerRest::default();
        let at = Vec2::new(30.0, 40.0);
        assert_eq!(rest.settle(Some(at), true), Some(at));
        // The collector resets the pointer on focus loss; the sprite stays.
        assert_eq!(rest.settle(None, false), Some(at));
        assert_eq!(rest.settle(None, true), Some(at));
        let next = Vec2::new(5.0, 6.0);
        assert_eq!(rest.settle(Some(next), true), Some(next));
        // A pointer that leaves the window while focused is not kept.
        assert_eq!(rest.settle(None, true), None);
    }

    #[test]
    fn hide_windows_hides_through_motion_and_holds_until_the_next_motion() {
        let mut app = input_app();
        app.init_resource::<HudHidden>();
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(5.0, 5.0));
        app.update();
        app.world_mut().resource_mut::<HudHidden>().manual = true;
        for x in [9.0, 12.0] {
            app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(x, 5.0));
            app.update();
            assert!(app.world().resource::<PointerHiddenByInput>().0, "moving");
        }
        app.world_mut().resource_mut::<HudHidden>().manual = false;
        app.update();
        assert!(app.world().resource::<PointerHiddenByInput>().0, "held");
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(20.0, 5.0));
        app.update();
        assert!(!app.world().resource::<PointerHiddenByInput>().0);
    }

    #[test]
    fn a_focus_change_without_motion_glides_to_the_row_and_motion_ends_it() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<MousePointer>()
            .init_resource::<PointerGlide>()
            .add_systems(Update, glide_to_focused_row_system);
        let cell = app
            .world_mut()
            .spawn((
                ComputedNode {
                    size: Vec2::new(200.0, 20.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
                UiGlobalTransform::from_xy(300.0, 80.0),
            ))
            .id();
        let anchor = app.world_mut().spawn(ChildOf(cell)).id();
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(10.0, 10.0));
        app.update();
        // The pointer rests, and then the menu focus moves to a row.
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.update();
        app.world_mut().spawn((
            FocusedRowPointer,
            InheritedVisibility::VISIBLE,
            ChildOf(anchor),
        ));
        app.update();
        let glide = *app.world().resource::<PointerGlide>();
        assert!(glide.draw.is_some(), "glide started");
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            app.update();
        }
        let end = app.world().resource::<PointerGlide>().draw.unwrap();
        assert!((end - Vec2::new(250.0, 80.0)).length() < 1.0, "{end}");
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(Vec2::new(11.0, 10.0));
        app.update();
        assert_eq!(app.world().resource::<PointerGlide>().draw, None);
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
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_pointer_sprite);
        app.update();
        let world = app.world_mut();
        // The app spawns only the sprite, so every UI node belongs to it.
        let nodes: Vec<Entity> = world
            .query_filtered::<Entity, With<Node>>()
            .iter(world)
            .collect();
        assert_eq!(
            nodes.len(),
            7,
            "root, ring, arrow, grip with two heads, drag arrow"
        );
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
            .init_resource::<Assets<Image>>()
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

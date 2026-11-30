use crate::{
    ui_transform::UiGlobalTransform, CalculatedClip, ComputedNode, ComputedStackIndex,
    ComputedUiTargetCamera, UiStack,
};
use bevy_camera::{visibility::InheritedVisibility, Camera, NormalizedRenderTarget, RenderTarget};
use bevy_ecs::{
    change_detection::DetectChangesMut,
    entity::{ContainsEntity, Entity, EntityHashMap},
    prelude::{Component, With},
    query::QueryData,
    reflect::ReflectComponent,
    system::{Local, Query, Res},
};
use bevy_input::{mouse::MouseButton, touch::Touches, ButtonInput};
use bevy_math::Vec2;
use bevy_reflect::{std_traits::ReflectDefault, Reflect};
use bevy_window::{PrimaryWindow, Window};

use smallvec::SmallVec;

#[cfg(feature = "serialize")]
use bevy_reflect::{ReflectDeserialize, ReflectSerialize};

/// Describes what type of input interaction has occurred for a UI node.
///
/// This is commonly queried with a `Changed<Interaction>` filter.
///
/// Updated in [`ui_focus_system`].
///
/// If a UI node has both [`Interaction`] and [`InheritedVisibility`] components,
/// [`Interaction`] will always be [`Interaction::None`]
/// when [`InheritedVisibility::get()`] is false.
/// This ensures that hidden UI nodes are not interactable,
/// and do not end up stuck in an active state if hidden at the wrong time.
///
/// Note that you can also control the visibility of a node using the [`Display`](crate::ui_node::Display) property,
/// which fully collapses it during layout calculations.
///
/// # See also
///
/// - [`Button`](crate::widget::Button) which requires this component
/// - [`RelativeCursorPosition`] to obtain the position of the cursor relative to current node
#[derive(Component, Copy, Clone, Eq, PartialEq, Debug, Reflect)]
#[reflect(Component, Default, PartialEq, Debug, Clone)]
#[cfg_attr(
    feature = "serialize",
    derive(serde::Serialize, serde::Deserialize),
    reflect(Serialize, Deserialize)
)]
// TODO this should be removed in 0.20.
pub enum DeprecatedInteraction {
    /// The node has been pressed.
    ///
    /// Note: This does not capture click/press-release action.
    Pressed,
    /// The node has been hovered over
    Hovered,
    /// Nothing has happened
    None,
}

#[deprecated(
    since = "0.20.0",
    note = "Use picking::hover::Hovered and ui::Pressed."
)]
pub type Interaction = DeprecatedInteraction;

#[expect(
    deprecated,
    reason = "Should be removed after 0.20 is released when Interaction is removed."
)]
impl Interaction {
    const DEFAULT: Self = Self::None;
}

#[expect(
    deprecated,
    reason = "Should be removed after 0.20 is released when Interaction is removed."
)]
impl Default for Interaction {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A component storing the position of the mouse relative to the node, (0., 0.) being the center and (0.5, 0.5) being the bottom-right
/// If the mouse is not over the node, the value will go beyond the range of (-0.5, -0.5) to (0.5, 0.5)
///
/// It can be used alongside [`Interaction`] to get the position of the press.
///
/// The component is updated when it is in the same entity with [`ComputedNode`].
#[derive(Component, Copy, Clone, Default, PartialEq, Debug, Reflect)]
#[reflect(Component, Default, PartialEq, Debug, Clone)]
#[cfg_attr(
    feature = "serialize",
    derive(serde::Serialize, serde::Deserialize),
    reflect(Serialize, Deserialize)
)]
pub struct RelativeCursorPosition {
    /// True if the cursor position is over an unclipped area of the Node.
    pub cursor_over: bool,
    /// Cursor position relative to the size and position of the Node.
    /// A None value indicates that the cursor position is unknown.
    pub normalized: Option<Vec2>,
}

impl RelativeCursorPosition {
    /// A helper function to check if the mouse is over the node
    pub fn cursor_over(&self) -> bool {
        self.cursor_over
    }
}

/// Describes whether the node should block interactions with lower nodes
#[derive(Component, Copy, Clone, Eq, PartialEq, Debug, Reflect)]
#[reflect(Component, Default, PartialEq, Debug, Clone)]
#[cfg_attr(
    feature = "serialize",
    derive(serde::Serialize, serde::Deserialize),
    reflect(Serialize, Deserialize)
)]
pub enum FocusPolicy {
    /// Blocks interaction
    Block,
    /// Lets interaction pass through
    Pass,
}

impl FocusPolicy {
    const DEFAULT: Self = Self::Pass;
}

impl Default for FocusPolicy {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Contains entities whose Interaction should be set to None
#[derive(Default)]
pub struct State {
    entities_to_reset: SmallVec<[Entity; 1]>,
    /// Kuluu patch: nodes left hovered or pressed. `ui_stack_system` drops
    /// `Display::None` subtrees from the stack, so this system resets such nodes
    /// itself once they leave it.
    engaged: Vec<Entity>,
}

/// Main query for [`ui_focus_system`]
#[derive(QueryData)]
#[query_data(mutable)]
pub struct NodeQuery {
    entity: Entity,
    node: &'static ComputedNode,
    transform: &'static UiGlobalTransform,
    // TODO this should be removed in 0.20.
    interaction: Option<&'static mut DeprecatedInteraction>,
    relative_cursor_position: Option<&'static mut RelativeCursorPosition>,
    focus_policy: Option<&'static FocusPolicy>,
    inherited_visibility: Option<&'static InheritedVisibility>,
    target_camera: &'static ComputedUiTargetCamera,
    calculated_clip: Option<&'static CalculatedClip>,
}

/// The system that sets Interaction for all UI elements based on the mouse cursor activity
///
/// Entities with a hidden [`InheritedVisibility`] are always treated as released.
#[expect(
    deprecated,
    reason = "Should be removed after 0.20 is released when Interaction is removed."
)]
pub fn ui_focus_system(
    mut hovered_nodes: Local<Vec<Entity>>,
    mut state: Local<State>,
    camera_query: Query<(Entity, &Camera, &RenderTarget)>,
    primary_window: Query<Entity, With<PrimaryWindow>>,
    windows: Query<&Window>,
    mouse_button_input: Res<ButtonInput<MouseButton>>,
    touches_input: Res<Touches>,
    ui_stack: Res<UiStack>,
    mut node_query: Query<NodeQuery>,
    stack_indices: Query<&ComputedStackIndex>,
) {
    let primary_window = primary_window.iter().next();

    // reset entities that were both clicked and released in the last frame
    for entity in state.entities_to_reset.drain(..) {
        if let Ok(NodeQueryItem {
            interaction: Some(mut interaction),
            ..
        }) = node_query.get_mut(entity)
        {
            *interaction = Interaction::None;
        }
    }

    let mouse_released =
        mouse_button_input.just_released(MouseButton::Left) || touches_input.any_just_released();
    if mouse_released {
        for node in &mut node_query {
            if let Some(mut interaction) = node.interaction
                && *interaction == Interaction::Pressed
            {
                *interaction = Interaction::None;
            }
        }
    }

    let mouse_clicked =
        mouse_button_input.just_pressed(MouseButton::Left) || touches_input.any_just_pressed();

    let camera_cursor_positions: EntityHashMap<Vec2> = camera_query
        .iter()
        .filter_map(|(entity, camera, render_target)| {
            // Interactions are only supported for cameras rendering to a window.
            let Some(NormalizedRenderTarget::Window(window_ref)) =
                render_target.normalize(primary_window)
            else {
                return None;
            };
            let window = windows.get(window_ref.entity()).ok()?;

            let viewport_position = camera
                .physical_viewport_rect()
                .map(|rect| rect.min.as_vec2())
                .unwrap_or_default();
            window
                .physical_cursor_position()
                .or_else(|| {
                    touches_input
                        .first_pressed_position()
                        .map(|pos| pos * window.scale_factor())
                })
                .map(|cursor_position| (entity, cursor_position - viewport_position))
        })
        .collect();

    // prepare an iterator that contains all the nodes that have the cursor in their rect,
    // from the top node to the bottom one. this will also reset the interaction to `None`
    // for all nodes encountered that are no longer hovered.

    hovered_nodes.clear();
    // reverse the iterator to traverse the tree from closest slice to furthest
    for uinodes in ui_stack
        .partition
        .iter()
        .rev()
        .map(|range| &ui_stack.uinodes[range.clone()])
    {
        // Retrieve the first node and resolve its camera target.
        // Only need to do this once per slice, as all the nodes in the slice share the same camera.
        let Ok(root_node) = node_query.get_mut(uinodes[0]) else {
            continue;
        };

        let Some(camera_entity) = root_node.target_camera.get() else {
            continue;
        };

        let cursor_position = camera_cursor_positions.get(&camera_entity);

        for entity in uinodes.iter().rev().cloned() {
            let Ok(node) = node_query.get_mut(entity) else {
                continue;
            };

            let Some(inherited_visibility) = node.inherited_visibility else {
                continue;
            };

            // Nodes that are not rendered should not be interactable
            if !inherited_visibility.get() {
                // Reset their interaction to None to avoid strange stuck state
                if let Some(mut interaction) = node.interaction {
                    // We cannot simply set the interaction to None, as that will trigger change detection repeatedly
                    interaction.set_if_neq(Interaction::None);
                }
                continue;
            }

            let contains_cursor = cursor_position.is_some_and(|point| {
                node.node.contains_point(*node.transform, *point)
                    && node
                        .calculated_clip
                        .is_none_or(|clip| clip.contains_point(*point))
            });

            // The mouse position relative to the node
            // (-0.5, -0.5) is the top-left corner, (0.5, 0.5) is the bottom-right corner
            // Coordinates are relative to the entire node, not just the visible region.
            let normalized_cursor_position = cursor_position.and_then(|cursor_position| {
                // ensure node size is non-zero in all dimensions, otherwise relative position will be
                // +/-inf. if the node is hidden, the visible rect min/max will also be -inf leading to
                // false positives for mouse_over (#12395)
                node.node.normalize_point(*node.transform, *cursor_position)
            });

            // If the current cursor position is within the bounds of the node's visible area, consider it for
            // clicking
            let relative_cursor_position_component = RelativeCursorPosition {
                cursor_over: contains_cursor,
                normalized: normalized_cursor_position,
            };

            // Save the relative cursor position to the correct component
            if let Some(mut node_relative_cursor_position_component) = node.relative_cursor_position
            {
                // Avoid triggering change detection when not necessary.
                node_relative_cursor_position_component
                    .set_if_neq(relative_cursor_position_component);
            }

            if contains_cursor {
                hovered_nodes.push(entity);
            } else {
                if let Some(mut interaction) = node.interaction
                    && (*interaction == Interaction::Hovered
                        || (normalized_cursor_position.is_none()))
                {
                    interaction.set_if_neq(Interaction::None);
                }
                continue;
            }
        }
    }

    let mut engaged = core::mem::take(&mut state.engaged);
    engaged.extend(hovered_nodes.iter().copied());
    engaged.sort_unstable();
    engaged.dedup();
    let in_stack = |entity: Entity| {
        stack_indices
            .get(entity)
            .is_ok_and(|index| ui_stack.uinodes.get(index.0 as usize) == Some(&entity))
    };
    engaged.retain(|&entity| {
        if in_stack(entity) {
            return true;
        }
        if let Ok(node) = node_query.get_mut(entity) {
            if let Some(mut interaction) = node.interaction {
                interaction.set_if_neq(Interaction::None);
            }
            if let Some(mut position) = node.relative_cursor_position {
                position.set_if_neq(RelativeCursorPosition::default());
            }
        }
        false
    });

    // set Pressed or Hovered on top nodes. as soon as a node with a `Block` focus policy is detected,
    // the iteration will stop on it because it "captures" the interaction.
    let mut hovered_nodes = hovered_nodes.iter();
    let mut iter = node_query.iter_many_mut(hovered_nodes.by_ref()).matched();
    while let Some(node) = iter.fetch_next() {
        if let Some(mut interaction) = node.interaction {
            if mouse_clicked {
                // only consider nodes with Interaction "pressed"
                if *interaction != Interaction::Pressed {
                    *interaction = Interaction::Pressed;
                    // if the mouse was simultaneously released, reset this Interaction in the next
                    // frame
                    if mouse_released {
                        state.entities_to_reset.push(node.entity);
                    }
                }
            } else if *interaction == Interaction::None {
                *interaction = Interaction::Hovered;
            }
        }

        match node.focus_policy.unwrap_or(&FocusPolicy::Block) {
            FocusPolicy::Block => {
                break;
            }
            FocusPolicy::Pass => { /* allow the next node to be hovered/pressed */ }
        }
    }
    // reset `Interaction` for the remaining lower nodes to `None`. those are the nodes that remain in
    // `moused_over_nodes` after the previous loop is exited.
    let mut iter = node_query.iter_many_mut(hovered_nodes).matched();
    while let Some(node) = iter.fetch_next() {
        if let Some(mut interaction) = node.interaction {
            // don't reset pressed nodes because they're handled separately
            if *interaction != Interaction::Pressed {
                interaction.set_if_neq(Interaction::None);
            }
        }
    }
    engaged.retain(|&entity| {
        node_query.get(entity).is_ok_and(|node| {
            node.interaction
                .is_some_and(|interaction| *interaction != Interaction::None)
                || node
                    .relative_cursor_position
                    .is_some_and(|position| position.cursor_over)
        })
    });
    state.engaged = engaged;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Node;
    use bevy_ecs::{schedule::Schedule, world::World};
    use bevy_math::{Affine2, DVec2};
    use bevy_window::WindowRef;

    // Kuluu patch: `ui_stack_system` leaves `Display::None` subtrees out of the stack.
    #[test]
    fn a_hovered_node_that_leaves_the_stack_is_released() {
        let mut world = World::new();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.init_resource::<Touches>();
        world.init_resource::<UiStack>();
        let mut window = Window::default();
        window.set_physical_cursor_position(Some(DVec2::new(10., 10.)));
        world.spawn((window, PrimaryWindow));
        let camera = world
            .spawn((Camera::default(), RenderTarget::Window(WindowRef::Primary)))
            .id();
        let node = world
            .spawn((
                Node::default(),
                ComputedNode {
                    size: Vec2::splat(100.),
                    ..Default::default()
                },
                UiGlobalTransform::from(Affine2::from_translation(Vec2::splat(50.))),
                InheritedVisibility::VISIBLE,
                ComputedUiTargetCamera {
                    camera: Some(camera),
                },
                DeprecatedInteraction::None,
                RelativeCursorPosition::default(),
            ))
            .id();
        *world.resource_mut::<UiStack>() = UiStack {
            partition: vec![0..1],
            uinodes: vec![node],
        };

        let mut schedule = Schedule::default();
        schedule.add_systems(ui_focus_system);
        schedule.run(&mut world);
        assert_eq!(
            world.get::<DeprecatedInteraction>(node),
            Some(&DeprecatedInteraction::Hovered)
        );
        assert!(
            world
                .get::<RelativeCursorPosition>(node)
                .unwrap()
                .cursor_over
        );

        *world.resource_mut::<UiStack>() = UiStack::default();
        schedule.run(&mut world);
        assert_eq!(
            world.get::<DeprecatedInteraction>(node),
            Some(&DeprecatedInteraction::None)
        );
        assert!(
            !world
                .get::<RelativeCursorPosition>(node)
                .unwrap()
                .cursor_over
        );
    }
}

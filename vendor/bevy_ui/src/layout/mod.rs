#[cfg(feature = "ghost_nodes")]
use crate::experimental::GhostNode;
use crate::{
    experimental::{UiChildren, UiRootNodes},
    ui_transform::{UiGlobalTransform, UiTransform},
    ComputedNode, ComputedUiRenderTargetInfo, ContentSize, Display, FixedNode, IgnoreScroll,
    LayoutConfig, Node, Outline, OverflowAxis, ScrollPosition,
};
use bevy_ecs::{
    change_detection::{DetectChanges, DetectChangesMut},
    entity::{Entity, EntityHashSet},
    hierarchy::{ChildOf, Children},
    lifecycle::RemovedComponents,
    query::{Added, Changed, Has, With},
    system::{Query, Res, ResMut},
    world::Ref,
};

use bevy_math::{Affine2, Vec2};
use bevy_sprite::BorderRect;
use ui_surface::UiSurface;

use bevy_text::{ComputedTextBlock, EmSize, FontCx, RemSize, TextFont, DEFAULT_REM_SIZE_PX};

use bevy_log::warn;

pub(crate) mod clipping;
mod convert;
pub mod debug;
pub mod ui_surface;

pub struct LayoutContext {
    pub scale_factor: f32,
    pub physical_size: Vec2,
    pub em_size: f32,
    pub rem_size: f32,
}

impl LayoutContext {
    pub const DEFAULT: Self = Self {
        scale_factor: 1.0,
        physical_size: Vec2::ZERO,
        em_size: DEFAULT_REM_SIZE_PX,
        rem_size: DEFAULT_REM_SIZE_PX,
    };
    /// Create a new [`LayoutContext`] from the window's physical size and scale factor
    #[inline]
    const fn new(
        scale_factor: f32,
        physical_size: Vec2,
        em_size: EmSize,
        rem_size: RemSize,
    ) -> Self {
        Self {
            scale_factor,
            physical_size,
            em_size: em_size.0,
            rem_size: rem_size.0,
        }
    }
}

#[cfg(test)]
impl LayoutContext {
    pub const TEST_CONTEXT: Self = Self {
        physical_size: Vec2::new(1000.0, 1000.0),
        ..Self::DEFAULT
    };
}

impl Default for LayoutContext {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// For any entity with a [`TextFont`], set [`EmSize`] to the font size resolved
/// into pixels when the `TextFont`, render target or `RemSize` changes. Nodes
/// without `TextFont` keep their `EmSize` intact. If `TextFont` is removed the
/// `EmSize` remains unchanged.
pub fn sync_font_size_to_em_size(
    mut em_size_query: Query<
        (&mut EmSize, Ref<TextFont>, Ref<ComputedUiRenderTargetInfo>),
        With<Node>,
    >,
    rem_size: Res<RemSize>,
) {
    // `Val::Rem` resolves from rem size so need to recalc when this changes
    let rem_size_changed = rem_size.is_changed();

    for (mut em_size, text_font, computed_ui_render_target_info) in em_size_query.iter_mut() {
        if text_font.is_changed() || computed_ui_render_target_info.is_changed() || rem_size_changed
        {
            em_size.set_if_neq(EmSize::from_font_size(
                text_font.font_size,
                computed_ui_render_target_info.logical_size(),
                *rem_size,
            ));
        }
    }
}

/// Updates the UI's layout tree, computes the new layout geometry and then updates the sizes and transforms of all the UI nodes.
/// Kuluu patch: finds the parts of `Display::None` subtrees that layout and clipping can
/// skip. Such a subtree lays out to zero size and is fully clipped. A node in it gets the
/// values it already has unless its subtree changed, or a node above it changed its own
/// input, e.g. by becoming hidden.
///
/// Limits: while skipped, a node keeps its last `UiGlobalTransform` when an ancestor above
/// the hidden node moves, and an `OverrideClip` added inside takes effect when the subtree
/// next changes. Bevy main (#25653) lays out incrementally, so retire this patch on the
/// Bevy 0.21 upgrade.
pub(crate) struct HiddenSubtrees<'a, 'w, 's> {
    pub(crate) display_query: &'a Query<'w, 's, &'static Node>,
    /// `UiSurface::changed_nodes` and `UiSurface::changed_subtrees`. `None` skips nothing.
    pub(crate) changed: Option<(&'a EntityHashSet, &'a EntityHashSet)>,
}

/// Kuluu patch: where a tree walk is relative to `Display::None` nodes.
#[derive(Clone, Copy, Default)]
pub(crate) struct HiddenWalk {
    inside_hidden: bool,
    walk_all: bool,
}

impl HiddenSubtrees<'_, '_, '_> {
    pub(crate) fn is_hidden(&self, entity: Entity) -> bool {
        self.display_query
            .get(entity)
            .is_ok_and(|node| node.display == Display::None)
    }

    /// The walk state for the children of `entity`, from its own state.
    pub(crate) fn below(&self, walk: HiddenWalk, entity: Entity, display: Display) -> HiddenWalk {
        HiddenWalk {
            inside_hidden: walk.inside_hidden || display == Display::None,
            walk_all: walk.walk_all
                || self
                    .changed
                    .is_none_or(|(nodes, _)| nodes.contains(&entity)),
        }
    }

    /// True when the walk can leave out `entity` and its descendants.
    pub(crate) fn skip(&self, walk: HiddenWalk, entity: Entity) -> bool {
        walk.inside_hidden
            && !walk.walk_all
            && self
                .changed
                .is_some_and(|(_, subtrees)| !subtrees.contains(&entity))
    }

    /// True when the walk can leave out the UI root `entity` and its descendants.
    pub(crate) fn skip_root(&self, entity: Entity) -> bool {
        let walk = HiddenWalk {
            inside_hidden: self.is_hidden(entity),
            walk_all: false,
        };
        self.skip(walk, entity)
    }
}

pub fn ui_layout_system(
    mut ui_surface: ResMut<UiSurface>,
    ui_root_node_query: UiRootNodes,
    fixed_nodes_query: Query<Entity, (With<FixedNode>, With<ChildOf>)>,
    ui_children: UiChildren,
    mut node_query: Query<(
        Entity,
        Ref<Node>,
        Ref<EmSize>,
        &mut ContentSize,
        Ref<ComputedUiRenderTargetInfo>,
    )>,
    added_node_query: Query<(), Added<Node>>,
    added_fixed_node_query: Query<Entity, Added<FixedNode>>,
    mut node_update_query: Query<(
        &mut ComputedNode,
        &UiTransform,
        &mut UiGlobalTransform,
        &Node,
        &EmSize,
        Option<&LayoutConfig>,
        Option<&Outline>,
        Option<&ScrollPosition>,
        Option<&IgnoreScroll>,
        Has<FixedNode>,
    )>,
    mut buffer_query: Query<&mut ComputedTextBlock>,
    mut font_system: ResMut<FontCx>,
    (mut removed_children, mut removed_nodes, mut removed_fixed_nodes): (
        RemovedComponents<Children>,
        RemovedComponents<Node>,
        RemovedComponents<FixedNode>,
    ),
    rem_size: Res<RemSize>,
    (display_query, changed_children_query, changed_parent_query): (
        Query<&'static Node>,
        Query<Entity, (Changed<Children>, With<Node>)>,
        Query<Entity, (Changed<ChildOf>, With<Node>)>,
    ),
    #[cfg(feature = "ghost_nodes")]
    (mut removed_ghost_nodes, added_ghost_node_query, ghost_node_query): (
        RemovedComponents<GhostNode>,
        Query<Entity, Added<GhostNode>>,
        Query<(), With<GhostNode>>,
    ),
) {
    // `Val::Rem` resolves from rem size so need to recalc when this changes
    let rem_size_changed = rem_size.is_changed();

    // Kuluu patch: collect the nodes that change layout input this frame. Their UI
    // ancestors join them in `changed_subtrees` below.
    let mut changed_nodes: Vec<Entity> = Vec::new();
    let removed_children: Vec<Entity> = removed_children.read().collect();

    // Sync Node and ContentSize to Taffy for all nodes
    node_query.iter_mut().for_each(
        |(entity, node, em_size, mut content_size, computed_target)| {
            if computed_target.is_changed()
                || node.is_changed()
                || content_size.is_changed()
                || rem_size_changed
                || em_size.is_changed()
            {
                changed_nodes.push(entity);
                let layout_context = LayoutContext::new(
                    computed_target.scale_factor,
                    computed_target.physical_size.as_vec2(),
                    *em_size,
                    *rem_size,
                );
                if content_size.is_changed() && content_size.measure.is_none() {
                    ui_surface.try_remove_node_context(entity);
                }
                let measure = content_size.bypass_change_detection().measure.take();
                ui_surface.upsert_node(&layout_context, entity, &node, measure);
            }
        },
    );

    // update and remove children
    #[cfg(not(feature = "ghost_nodes"))]
    {
        for &entity in &removed_children {
            ui_surface.try_remove_children(entity);
        }
    }

    #[cfg(feature = "ghost_nodes")]
    {
        // Collect the closest non-ghost ancestors of entities that had `GhostNode` added or removed since last layout update.
        ui_surface.dirty_ghost_children_scratch.clear();
        for entity in added_ghost_node_query
            .iter()
            .chain(removed_ghost_nodes.read())
        {
            if let Some(parent) = ui_children.get_parent(entity) {
                ui_surface.dirty_ghost_children_scratch.insert(parent);
            }
        }

        for &entity in &removed_children {
            ui_surface.try_remove_children(entity);
            if ghost_node_query.contains(entity)
                && let Some(parent) = ui_children.get_parent(entity)
            {
                ui_surface.dirty_ghost_children_scratch.insert(parent);
            }
        }
    }

    // clean up removed nodes after syncing children to avoid potential panic (invalid SlotMap key used)
    ui_surface.remove_entities(
        removed_nodes
            .read()
            .filter(|entity| !node_query.contains(*entity)),
    );

    let fixed_node_changes = added_fixed_node_query
        .iter()
        .chain(removed_fixed_nodes.read())
        .collect::<EntityHashSet>();

    // Kuluu patch: a clean `Display::None` subtree lays out to zero size every frame, so
    // its descendants keep the values they took when it was last walked. Mark every
    // changed node and its UI ancestors; layout and clipping skip unmarked hidden subtrees.
    let mut changed_subtrees = core::mem::take(&mut ui_surface.changed_subtrees);
    changed_subtrees.clear();
    let mut changed_nodes_set = core::mem::take(&mut ui_surface.changed_nodes);
    changed_nodes_set.clear();
    #[cfg(feature = "ghost_nodes")]
    let ghost_dirty: Vec<Entity> = ui_surface
        .dirty_ghost_children_scratch
        .iter()
        .copied()
        .collect();
    #[cfg(not(feature = "ghost_nodes"))]
    let ghost_dirty: Vec<Entity> = Vec::new();
    for entity in changed_nodes
        .into_iter()
        .chain(removed_children.iter().copied())
        .chain(changed_children_query.iter())
        .chain(changed_parent_query.iter())
        .chain(fixed_node_changes.iter().copied())
        .chain(ghost_dirty)
    {
        changed_nodes_set.insert(entity);
        let mut next = Some(entity);
        while let Some(entity) = next {
            if !changed_subtrees.insert(entity) {
                break;
            }
            next = ui_children.get_parent(entity);
        }
    }
    let hidden_subtrees = HiddenSubtrees {
        display_query: &display_query,
        changed: Some((&changed_nodes_set, &changed_subtrees)),
    };

    for ui_root_entity in ui_root_node_query.iter().chain(fixed_nodes_query.iter()) {
        fn update_children_recursively(
            ui_surface: &mut UiSurface,
            ui_children: &UiChildren,
            added_node_query: &Query<(), Added<Node>>,
            fixed_nodes_query: &Query<Entity, (With<FixedNode>, With<ChildOf>)>,
            fixed_node_changes: &EntityHashSet,
            hidden_subtrees: &HiddenSubtrees,
            walk: HiddenWalk,
            entity: Entity,
        ) {
            let children_changed = ui_children.is_changed(entity)
                || ui_children.iter_ui_children(entity).any(|child| {
                    added_node_query.contains(child) || fixed_node_changes.contains(&child)
                });
            #[cfg(feature = "ghost_nodes")]
            let children_changed =
                children_changed || ui_surface.dirty_ghost_children_scratch.contains(&entity);

            if ui_surface.entity_to_taffy.contains_key(&entity)
                && (added_node_query.contains(entity) || children_changed)
            {
                ui_surface.update_children(
                    entity,
                    ui_children
                        .iter_ui_children(entity)
                        .filter(|entity| !fixed_nodes_query.contains(*entity)),
                );
            }

            let display = if hidden_subtrees.is_hidden(entity) {
                Display::None
            } else {
                Display::Flex
            };
            let walk = hidden_subtrees.below(walk, entity, display);
            for child in ui_children.iter_ui_children(entity) {
                if fixed_nodes_query.contains(child) || hidden_subtrees.skip(walk, child) {
                    continue;
                }
                update_children_recursively(
                    ui_surface,
                    ui_children,
                    added_node_query,
                    fixed_nodes_query,
                    fixed_node_changes,
                    hidden_subtrees,
                    walk,
                    child,
                );
            }
        }

        // Kuluu patch: a clean hidden root keeps its Taffy layout and computed geometry.
        if hidden_subtrees.skip_root(ui_root_entity) {
            continue;
        }

        update_children_recursively(
            &mut ui_surface,
            &ui_children,
            &added_node_query,
            &fixed_nodes_query,
            &fixed_node_changes,
            &hidden_subtrees,
            HiddenWalk::default(),
            ui_root_entity,
        );

        let Ok((_, _, _, _, computed_target)) = node_query.get(ui_root_entity) else {
            warn!("UI root {ui_root_entity} not found");
            continue;
        };

        // Kuluu patch: Taffy rounds the whole tree on every compute, so leave out roots with
        // no changed layout input. The geometry walk still runs, because transforms, scroll
        // positions and outlines are not layout inputs.
        if changed_subtrees.contains(&ui_root_entity)
            || !ui_surface.layout_is_current(ui_root_entity, computed_target.physical_size)
        {
            ui_surface.compute_layout(
                ui_root_entity,
                computed_target.physical_size,
                &mut buffer_query,
                &mut font_system,
            );
        }

        update_uinode_geometry_recursive(
            ui_root_entity,
            ui_root_entity,
            &mut ui_surface,
            true,
            computed_target.physical_size().as_vec2(),
            Affine2::IDENTITY,
            &mut node_update_query,
            &ui_children,
            computed_target.scale_factor.recip(),
            Vec2::ZERO,
            Vec2::ZERO,
            *rem_size,
            &hidden_subtrees,
            HiddenWalk::default(),
        );
    }
    ui_surface.changed_nodes = changed_nodes_set;
    ui_surface.changed_subtrees = changed_subtrees;

    // Returns the combined bounding box of the node and any of its overflowing children.
    fn update_uinode_geometry_recursive(
        root: Entity,
        entity: Entity,
        ui_surface: &mut UiSurface,
        inherited_use_rounding: bool,
        target_size: Vec2,
        mut inherited_transform: Affine2,
        node_update_query: &mut Query<(
            &mut ComputedNode,
            &UiTransform,
            &mut UiGlobalTransform,
            &Node,
            &EmSize,
            Option<&LayoutConfig>,
            Option<&Outline>,
            Option<&ScrollPosition>,
            Option<&IgnoreScroll>,
            Has<FixedNode>,
        )>,
        ui_children: &UiChildren,
        inverse_target_scale_factor: f32,
        parent_size: Vec2,
        parent_scroll_position: Vec2,
        rem_size: RemSize,
        hidden_subtrees: &HiddenSubtrees,
        walk: HiddenWalk,
    ) {
        if let Ok((
            mut node,
            transform,
            mut global_transform,
            style,
            em_size,
            maybe_layout_config,
            maybe_outline,
            maybe_scroll_position,
            maybe_scroll_sticky,
            is_fixed_node,
        )) = node_update_query.get_mut(entity)
        {
            if is_fixed_node && root != entity {
                return;
            }

            let use_rounding = maybe_layout_config
                .map(|layout_config| layout_config.use_rounding)
                .unwrap_or(inherited_use_rounding);

            let Ok((layout, unrounded_size)) = ui_surface.get_layout(entity, use_rounding) else {
                return;
            };

            let layout_size = Vec2::new(layout.size.width, layout.size.height);

            // Taffy layout position of the top-left corner of the node, relative to its parent.
            let layout_location = Vec2::new(layout.location.x, layout.location.y);

            // If IgnoreScroll is set, parent scroll position is ignored along the specified axes.
            let effective_parent_scroll = maybe_scroll_sticky
                .map(|scroll_sticky| parent_scroll_position * Vec2::from(!scroll_sticky.0))
                .unwrap_or(parent_scroll_position);

            // The position of the center of the node relative to its top-left corner.
            let local_center =
                layout_location - effective_parent_scroll + 0.5 * (layout_size - parent_size);

            // only trigger change detection when the new values are different
            if node.size != layout_size
                || node.unrounded_size != unrounded_size
                || node.inverse_scale_factor != inverse_target_scale_factor
            {
                node.size = layout_size;
                node.unrounded_size = unrounded_size;
                node.inverse_scale_factor = inverse_target_scale_factor;
            }

            let content_size = Vec2::new(
                layout.scrollable_overflow_rect.right,
                layout.scrollable_overflow_rect.bottom,
            );
            if node.content_size != content_size {
                node.content_size = content_size;
            }

            let taffy_rect_to_border_rect = |rect: taffy::Rect<f32>| BorderRect {
                min_inset: Vec2::new(rect.left, rect.top),
                max_inset: Vec2::new(rect.right, rect.bottom),
            };

            let new_border = taffy_rect_to_border_rect(layout.border);
            if node.border != new_border {
                node.border = new_border;
            }
            let new_padding = taffy_rect_to_border_rect(layout.padding);
            if node.padding != new_padding {
                node.padding = new_padding;
            }

            if node.em_size != *em_size {
                node.em_size = *em_size;
            }
            if node.rem_size != rem_size {
                node.rem_size = rem_size;
            }

            // Compute the node's new global transform
            let mut local_transform = transform.compute_affine(
                inverse_target_scale_factor.recip(),
                layout_size,
                target_size,
                *em_size,
                rem_size,
            );
            local_transform.translation += local_center;
            inherited_transform *= local_transform;

            if inherited_transform != **global_transform {
                *global_transform = inherited_transform.into();
            }

            // We don't trigger change detection for changes to border radius
            // unless the border radius actually changed
            let new_border_radius = style.border_radius.resolve(
                inverse_target_scale_factor.recip(),
                node.size,
                target_size,
                *em_size,
                rem_size,
            );
            if node.border_radius != new_border_radius {
                node.border_radius = new_border_radius;
            }

            if let Some(outline) = maybe_outline {
                // don't trigger change detection unless the outline actually changed
                let new_outline_width = if style.display != Display::None {
                    outline
                        .width
                        .resolve(
                            inverse_target_scale_factor.recip(),
                            node.size().x,
                            target_size,
                            *em_size,
                            rem_size,
                        )
                        .unwrap_or(0.)
                        .max(0.)
                } else {
                    0.
                };

                if node.outline_width != new_outline_width {
                    node.outline_width = new_outline_width;
                }

                let new_outline_offset = outline
                    .offset
                    .resolve(
                        inverse_target_scale_factor.recip(),
                        node.size().x,
                        target_size,
                        *em_size,
                        rem_size,
                    )
                    .unwrap_or(0.)
                    // Clamp outline offsets to at least the length of the node's shorter side
                    // Negative offset outlines can be useful to create thing like in-set focus indicators
                    .max(-0.5 * node.size.min_element());
                if node.outline_offset != new_outline_offset {
                    node.outline_offset = new_outline_offset;
                }
            } else if node.outline_width != 0. || node.outline_offset != 0. {
                node.outline_width = 0.;
                node.outline_offset = 0.;
            }

            let new_scrollbar_size =
                Vec2::new(layout.scrollbar_size.width, layout.scrollbar_size.height);
            if node.scrollbar_size != new_scrollbar_size {
                node.scrollbar_size = new_scrollbar_size;
            }

            let scroll_position: Vec2 = maybe_scroll_position
                .map(|scroll_pos| {
                    Vec2::new(
                        if style.overflow.x == OverflowAxis::Scroll {
                            scroll_pos.x * inverse_target_scale_factor.recip()
                        } else {
                            0.0
                        },
                        if style.overflow.y == OverflowAxis::Scroll {
                            scroll_pos.y * inverse_target_scale_factor.recip()
                        } else {
                            0.0
                        },
                    )
                })
                .unwrap_or_default();

            let clamped_scroll_position = scroll_position.clamp(
                Vec2::ZERO,
                Vec2::new(layout.scroll_width(), layout.scroll_height()),
            );

            let physical_scroll_position = clamped_scroll_position.floor();

            if node.scroll_position != physical_scroll_position {
                node.scroll_position = physical_scroll_position;
            }

            let walk = hidden_subtrees.below(walk, entity, style.display);
            for child_uinode in ui_children.iter_ui_children(entity) {
                if hidden_subtrees.skip(walk, child_uinode) {
                    continue;
                }
                update_uinode_geometry_recursive(
                    root,
                    child_uinode,
                    ui_surface,
                    use_rounding,
                    target_size,
                    inherited_transform,
                    node_update_query,
                    ui_children,
                    inverse_target_scale_factor,
                    layout_size,
                    physical_scroll_position,
                    rem_size,
                    hidden_subtrees,
                    walk,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::sync_font_size_to_em_size;
    use crate::{
        layout::{clipping::update_clipping_system, ui_surface::UiSurface},
        prelude::*,
        ui_layout_system,
        update::propagate_ui_target_cameras,
        ContentSize, LayoutContext,
    };
    use bevy_app::{App, HierarchyPropagatePlugin, PostUpdate, PropagateSet, TaskPoolPlugin};
    use bevy_camera::{Camera, Camera2d, ComputedCameraValues, RenderTargetInfo, Viewport};
    use bevy_ecs::{prelude::*, system::RunSystemOnce};
    use bevy_math::{BVec2, Rect, UVec2, Vec2};
    use bevy_platform::collections::HashMap;
    use bevy_text::TextFont;
    use bevy_transform::systems::mark_dirty_trees;
    use bevy_transform::systems::{propagate_parent_transforms, sync_simple_transforms};
    use bevy_utils::prelude::default;

    // these window dimensions are easy to convert to and from percentage values
    const TARGET_WIDTH: u32 = 1000;
    const TARGET_HEIGHT: u32 = 100;

    fn setup_ui_test_app() -> App {
        let mut app = App::new();
        app.add_plugins(TaskPoolPlugin::default());

        app.add_plugins(HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(
            PostUpdate,
        ));
        app.add_plugins(HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(
            PostUpdate,
        ));
        app.init_resource::<UiScale>();
        app.init_resource::<UiSurface>();
        app.init_resource::<bevy_text::TextPipeline>();
        app.init_resource::<bevy_text::FontCx>();
        app.init_resource::<RemSize>();
        app.init_resource::<bevy_text::ScaleCx>();
        app.init_resource::<bevy_transform::StaticTransformOptimizations>();

        app.add_systems(
            PostUpdate,
            (
                ApplyDeferred,
                propagate_ui_target_cameras,
                sync_font_size_to_em_size,
                ui_layout_system,
                mark_dirty_trees,
                sync_simple_transforms,
                propagate_parent_transforms,
                update_clipping_system,
            )
                .chain(),
        );

        app.configure_sets(
            PostUpdate,
            PropagateSet::<ComputedUiTargetCamera>::default()
                .after(propagate_ui_target_cameras)
                .before(ui_layout_system),
        );

        app.configure_sets(
            PostUpdate,
            PropagateSet::<ComputedUiRenderTargetInfo>::default()
                .after(propagate_ui_target_cameras)
                .before(ui_layout_system),
        );

        let world = app.world_mut();
        // spawn a camera with a dummy render target
        world.spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(TARGET_WIDTH, TARGET_HEIGHT),
                        scale_factor: 1.,
                    }),
                    ..Default::default()
                },
                viewport: Some(Viewport {
                    physical_size: UVec2::new(TARGET_WIDTH, TARGET_HEIGHT),
                    ..default()
                }),
                ..Default::default()
            },
        ));

        app
    }

    #[test]
    fn ui_nodes_with_percent_100_dimensions_should_fill_their_parent() {
        let mut app = setup_ui_test_app();

        let world = app.world_mut();

        // spawn a root entity with width and height set to fill 100% of its parent
        let ui_root = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .id();

        let ui_child = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .id();

        world.entity_mut(ui_root).add_child(ui_child);

        app.update();

        let mut ui_surface = app.world_mut().resource_mut::<UiSurface>();

        for ui_entity in [ui_root, ui_child] {
            let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
            assert_eq!(layout.size.width, TARGET_WIDTH as f32);
            assert_eq!(layout.size.height, TARGET_HEIGHT as f32);
        }
    }

    #[test]
    fn ui_surface_tracks_ui_entities() {
        let mut app = setup_ui_test_app();

        let world = app.world_mut();
        // no UI entities in world, none in UiSurface
        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.is_empty());

        let ui_entity = world.spawn(Node::default()).id();

        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.contains_key(&ui_entity));
        assert_eq!(ui_surface.entity_to_taffy.len(), 1);

        world.despawn(ui_entity);

        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        assert!(!ui_surface.entity_to_taffy.contains_key(&ui_entity));
        assert!(ui_surface.entity_to_taffy.is_empty());
    }

    #[test]
    #[should_panic]
    fn despawning_a_ui_entity_should_remove_its_corresponding_ui_node() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let ui_entity = world.spawn(Node::default()).id();

        // `ui_layout_system` will insert a ui node into the internal layout tree corresponding to `ui_entity`
        app.update();
        let world = app.world_mut();

        // retrieve the ui node corresponding to `ui_entity` from ui surface
        let ui_surface = world.resource::<UiSurface>();
        let ui_node = ui_surface.entity_to_taffy[&ui_entity];

        world.despawn(ui_entity);

        // `ui_layout_system` will receive a `RemovedComponents<Node>` event for `ui_entity`
        // and remove `ui_entity` from `ui_node` from the internal layout tree
        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();

        // `ui_node` is removed, attempting to retrieve a style for `ui_node` panics
        let _ = ui_surface.taffy.style(ui_node.id);
    }

    #[test]
    fn changes_to_children_of_a_ui_entity_change_its_corresponding_ui_nodes_children() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let ui_parent_entity = world.spawn(Node::default()).id();

        // `ui_layout_system` will insert a ui node into the internal layout tree corresponding to `ui_entity`
        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        let ui_parent_node = ui_surface.entity_to_taffy[&ui_parent_entity];

        // `ui_parent_node` shouldn't have any children yet
        assert_eq!(ui_surface.child_count(ui_parent_entity).unwrap(), 0);

        let mut ui_child_entities = (0..10)
            .map(|_| {
                let child = world.spawn(Node::default()).id();
                world.entity_mut(ui_parent_entity).add_child(child);
                child
            })
            .collect::<Vec<_>>();

        app.update();
        let world = app.world_mut();

        // `ui_parent_node` should have children now
        let ui_surface = world.resource::<UiSurface>();
        assert_eq!(
            ui_surface.entity_to_taffy.len(),
            1 + ui_child_entities.len()
        );
        assert_eq!(
            ui_surface.child_count(ui_parent_entity).unwrap(),
            ui_child_entities.len()
        );

        let child_node_map = <HashMap<_, _>>::from_iter(
            ui_child_entities
                .iter()
                .map(|child_entity| (*child_entity, ui_surface.entity_to_taffy[child_entity])),
        );

        // the children should have a corresponding ui node and that ui node's parent should be `ui_parent_node`
        for node in child_node_map.values() {
            assert_eq!(ui_surface.taffy.parent(node.id), Some(ui_parent_node.id));
        }

        // delete every second child
        let mut deleted_children = vec![];
        for i in (0..ui_child_entities.len()).rev().step_by(2) {
            let child = ui_child_entities.remove(i);
            world.despawn(child);
            deleted_children.push(child);
        }

        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        assert_eq!(
            ui_surface.entity_to_taffy.len(),
            1 + ui_child_entities.len()
        );
        assert_eq!(
            ui_surface.child_count(ui_parent_entity).unwrap(),
            ui_child_entities.len()
        );

        // the remaining children should still have nodes in the layout tree
        for child_entity in &ui_child_entities {
            let child_node = child_node_map[child_entity];
            assert_eq!(ui_surface.entity_to_taffy[child_entity], child_node);
            assert_eq!(ui_surface.parent(*child_entity), Some(ui_parent_node.id));
            assert!(ui_surface
                .taffy
                .children(ui_parent_node.id)
                .unwrap()
                .contains(&child_node.id));
        }

        // the nodes of the deleted children should have been removed from the layout tree
        for deleted_child_entity in &deleted_children {
            assert!(!ui_surface
                .entity_to_taffy
                .contains_key(deleted_child_entity));
            let deleted_child_node = child_node_map[deleted_child_entity];
            assert!(!ui_surface
                .taffy
                .children(ui_parent_node.id)
                .unwrap()
                .contains(&deleted_child_node.id));
        }

        // despawn the parent entity and its descendants
        world.entity_mut(ui_parent_entity).despawn();

        app.update();
        let world = app.world_mut();

        // all nodes should have been deleted
        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.is_empty());
    }

    /// bugfix test, see [#16288](https://github.com/bevyengine/bevy/pull/16288)
    #[test]
    fn node_removal_and_reinsert_should_work() {
        let mut app = setup_ui_test_app();

        app.update();
        let world = app.world_mut();

        // no UI entities in world, none in UiSurface
        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.is_empty());

        let ui_entity = world.spawn(Node::default()).id();

        // `ui_layout_system` should map `ui_entity` to a ui node in `UiSurface::entity_to_taffy`
        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.contains_key(&ui_entity));
        assert_eq!(ui_surface.entity_to_taffy.len(), 1);

        // remove and re-insert Node to trigger removal code in `ui_layout_system`
        world.entity_mut(ui_entity).remove::<Node>();
        world.entity_mut(ui_entity).insert(Node::default());

        // `ui_layout_system` should still have `ui_entity`
        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.entity_to_taffy.contains_key(&ui_entity));
        assert_eq!(ui_surface.entity_to_taffy.len(), 1);
    }

    #[test]
    fn node_addition_should_sync_children() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        // spawn an invalid UI root node
        let root_node = world.spawn(()).with_child(Node::default()).id();

        app.update();
        let world = app.world_mut();

        // fix the invalid root node by inserting a Node
        world.entity_mut(root_node).insert(Node::default());

        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource_mut::<UiSurface>();

        // There should be one child of the root node after fixing it
        assert_eq!(ui_surface.child_count(root_node).unwrap(), 1);
    }

    #[test]
    fn node_addition_should_sync_parent_and_children() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let d = world.spawn(Node::default()).id();
        let c = world.spawn(()).add_child(d).id();
        let b = world.spawn(Node::default()).id();
        let a = world.spawn(Node::default()).add_children(&[b, c]).id();

        app.update();
        let world = app.world_mut();

        // fix the invalid middle node by inserting a Node
        world.entity_mut(c).insert(Node::default());

        app.update();
        let world = app.world_mut();

        let ui_surface = world.resource::<UiSurface>();
        for (entity, n) in [(a, 2), (b, 0), (c, 1), (d, 0)] {
            assert_eq!(ui_surface.child_count(entity).unwrap(), n);
        }
    }

    /// regression test for >=0.13.1 root node layouts
    /// ensure root nodes act like they are absolutely positioned
    /// without explicitly declaring it.
    #[test]
    fn ui_root_node_should_act_like_position_absolute() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let mut size = 150.;

        world.spawn(Node {
            // test should pass without explicitly requiring position_type to be set to Absolute
            // position_type: PositionType::Absolute,
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        });

        size -= 50.;

        world.spawn(Node {
            // position_type: PositionType::Absolute,
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        });

        size -= 50.;

        world.spawn(Node {
            // position_type: PositionType::Absolute,
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        });

        app.update();
        let world = app.world_mut();

        let overlap_check = world
            .query_filtered::<(Entity, &ComputedNode, &UiGlobalTransform), Without<ChildOf>>()
            .iter(world)
            .fold(
                Option::<(Rect, bool)>::None,
                |option_rect, (entity, node, transform)| {
                    let current_rect = Rect::from_center_size(transform.translation, node.size());
                    assert!(
                        current_rect.height().abs() + current_rect.width().abs() > 0.,
                        "root ui node {entity} doesn't have a logical size"
                    );
                    assert_ne!(
                        *transform,
                        UiGlobalTransform::default(),
                        "root ui node {entity} transform is not populated"
                    );
                    let Some((rect, is_overlapping)) = option_rect else {
                        return Some((current_rect, false));
                    };
                    if rect.contains(current_rect.center()) {
                        Some((current_rect, true))
                    } else {
                        Some((current_rect, is_overlapping))
                    }
                },
            );

        let Some((_rect, is_overlapping)) = overlap_check else {
            unreachable!("test not setup properly");
        };
        assert!(is_overlapping, "root ui nodes are expected to behave like they have absolute position and be independent from each other");
    }

    #[test]
    fn ui_node_should_properly_update_when_changing_target_camera() {
        #[derive(Component)]
        struct MovingUiNode;

        fn update_camera_viewports(mut cameras: Query<&mut Camera>) {
            let camera_count = cameras.iter().len();
            for (camera_index, mut camera) in cameras.iter_mut().enumerate() {
                let target_size = camera.physical_target_size().unwrap();
                let viewport_width = target_size.x / camera_count as u32;
                let physical_position = UVec2::new(viewport_width * camera_index as u32, 0);
                let physical_size = UVec2::new(target_size.x / camera_count as u32, target_size.y);
                camera.viewport = Some(Viewport {
                    physical_position,
                    physical_size,
                    ..default()
                });
            }
        }

        fn move_ui_node(
            In(pos): In<Vec2>,
            mut commands: Commands,
            cameras: Query<(Entity, &Camera)>,
            moving_ui_query: Query<Entity, With<MovingUiNode>>,
        ) {
            let (target_camera_entity, _) = cameras
                .iter()
                .find(|(_, camera)| {
                    let Some(logical_viewport_rect) = camera.logical_viewport_rect() else {
                        panic!("missing logical viewport")
                    };
                    // make sure cursor is in viewport and that viewport has at least 1px of size
                    logical_viewport_rect.contains(pos)
                        && logical_viewport_rect.max.cmpge(Vec2::splat(0.)).any()
                })
                .expect("cursor position outside of camera viewport");
            for moving_ui_entity in moving_ui_query.iter() {
                commands
                    .entity(moving_ui_entity)
                    .insert(UiTargetCamera(target_camera_entity))
                    .insert(Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(pos.y),
                        left: Val::Px(pos.x),
                        ..default()
                    });
            }
        }

        fn do_move_and_test(app: &mut App, new_pos: Vec2, expected_camera_entity: &Entity) {
            let world = app.world_mut();
            world.run_system_once_with(move_ui_node, new_pos).unwrap();
            app.update();
            let world = app.world_mut();
            let (ui_node_entity, UiTargetCamera(target_camera_entity)) = world
                .query_filtered::<(Entity, &UiTargetCamera), With<MovingUiNode>>()
                .single(world)
                .expect("missing MovingUiNode");
            assert_eq!(expected_camera_entity, target_camera_entity);
            let mut ui_surface = world.resource_mut::<UiSurface>();

            let layout = ui_surface
                .get_layout(ui_node_entity, true)
                .expect("failed to get layout")
                .0;

            // negative test for #12255
            assert_eq!(Vec2::new(layout.location.x, layout.location.y), new_pos);
        }

        fn get_taffy_node_count(world: &World) -> usize {
            world.resource::<UiSurface>().taffy.total_node_count()
        }

        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        world.spawn((
            Camera2d,
            Camera {
                order: 1,
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(TARGET_WIDTH, TARGET_HEIGHT),
                        scale_factor: 1.,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: UVec2::new(TARGET_WIDTH, TARGET_HEIGHT),
                    ..default()
                }),
                ..default()
            },
        ));

        world.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.),
                left: Val::Px(0.),
                ..default()
            },
            MovingUiNode,
        ));

        app.update();
        let world = app.world_mut();

        let pos_inc = Vec2::splat(1.);
        let total_cameras = world.query::<&Camera>().iter(world).len();
        // add total cameras - 1 (the assumed default) to get an idea for how many nodes we should expect
        let expected_max_taffy_node_count = get_taffy_node_count(world) + total_cameras - 1;

        world.run_system_once(update_camera_viewports).unwrap();

        app.update();
        let world = app.world_mut();

        let viewport_rects = world
            .query::<(Entity, &Camera)>()
            .iter(world)
            .map(|(e, c)| (e, c.logical_viewport_rect().expect("missing viewport")))
            .collect::<Vec<_>>();

        for (camera_entity, viewport) in viewport_rects.iter() {
            let target_pos = viewport.min + pos_inc;
            do_move_and_test(&mut app, target_pos, camera_entity);
        }

        // reverse direction
        let mut viewport_rects = viewport_rects.clone();
        viewport_rects.reverse();
        for (camera_entity, viewport) in viewport_rects.iter() {
            let target_pos = viewport.max - pos_inc;
            do_move_and_test(&mut app, target_pos, camera_entity);
        }

        let world = app.world();
        let current_taffy_node_count = get_taffy_node_count(world);
        if current_taffy_node_count > expected_max_taffy_node_count {
            panic!("extra taffy nodes detected: current: {current_taffy_node_count} max expected: {expected_max_taffy_node_count}");
        }
    }

    #[test]
    fn ui_node_should_be_set_to_its_content_size() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let content_size = Vec2::new(50., 25.);

        let ui_entity = world
            .spawn((
                Node {
                    align_self: AlignSelf::Start,
                    ..default()
                },
                ContentSize::fixed_size(content_size),
            ))
            .id();

        app.update();
        let world = app.world_mut();

        let mut ui_surface = world.resource_mut::<UiSurface>();
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;

        // the node should takes its size from the fixed size measure func
        assert_eq!(layout.size.width, content_size.x);
        assert_eq!(layout.size.height, content_size.y);
    }

    #[test]
    fn measured_node_includes_border_and_padding() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let ui_node = world
            .spawn((
                Node {
                    align_self: AlignSelf::Start,
                    border: UiRect {
                        left: px(2.0),
                        right: px(6.0),
                        top: px(4.0),
                        bottom: px(8.0),
                    },
                    padding: UiRect {
                        left: px(3.0),
                        right: px(5.0),
                        top: px(7.0),
                        bottom: px(11.0),
                    },
                    ..default()
                },
                ContentSize::fixed_size(Vec2::new(50.0, 25.0)),
            ))
            .id();

        app.update();
        let world = app.world_mut();
        let mut ui_surface = world.resource_mut::<UiSurface>();
        let layout = ui_surface.get_layout(ui_node, true).unwrap().0;

        assert_eq!(layout.border.left, 2.0);
        assert_eq!(layout.border.right, 6.0);
        assert_eq!(layout.border.top, 4.0);
        assert_eq!(layout.border.bottom, 8.0);
        assert_eq!(layout.padding.left, 3.0);
        assert_eq!(layout.padding.right, 5.0);
        assert_eq!(layout.padding.top, 7.0);
        assert_eq!(layout.padding.bottom, 11.0);
        assert_eq!(layout.size.width, 66.0);
        assert_eq!(layout.size.height, 55.0);
        assert_eq!(
            app.world()
                .get::<ComputedNode>(ui_node)
                .unwrap()
                .padding_box()
                .size(),
            Vec2::new(58.0, 43.0)
        );
        assert_eq!(layout.content_box_width(), 50.0);
        assert_eq!(layout.content_box_height(), 25.0);
    }

    #[test]
    fn measure_funcs_should_be_removed_on_content_size_clear() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let content_size = Vec2::new(50., 25.);
        let ui_entity = world
            .spawn((
                Node {
                    align_self: AlignSelf::Start,
                    ..Default::default()
                },
                ContentSize::fixed_size(content_size),
            ))
            .id();

        app.update();
        let world = app.world_mut();

        let mut ui_surface = world.resource_mut::<UiSurface>();
        let ui_node = ui_surface.entity_to_taffy[&ui_entity];

        // a node with a content size should have taffy context
        assert!(ui_surface.taffy.get_node_context(ui_node.id).is_some());
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
        assert_eq!(layout.size.width, content_size.x);
        assert_eq!(layout.size.height, content_size.y);

        world
            .entity_mut(ui_entity)
            .get_mut::<ContentSize>()
            .unwrap()
            .clear();

        app.update();
        let world = app.world_mut();

        let mut ui_surface = world.resource_mut::<UiSurface>();
        // a node with a cleared content size should not have taffy context
        assert!(ui_surface.taffy.get_node_context(ui_node.id).is_none());

        // Without a content size, the node has no width or height constraints so the length of both dimensions is 0.
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
        assert_eq!(layout.size.width, 0.);
        assert_eq!(layout.size.height, 0.);
    }

    #[test]
    fn measure_funcs_should_persist_until_cleared() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let content_size = Vec2::new(50., 25.);
        let ui_entity = world
            .spawn((Node::default(), ContentSize::fixed_size(content_size)))
            .id();

        app.update();
        let world = app.world_mut();
        let mut ui_surface = world.resource_mut::<UiSurface>();
        let ui_node = ui_surface.entity_to_taffy[&ui_entity];
        assert!(ui_surface.taffy.get_node_context(ui_node.id).is_some());
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
        assert_eq!(layout.size.width, content_size.x);
        assert_eq!(layout.size.height, content_size.y);

        world.entity_mut(ui_entity).insert(Node::default());

        app.update();
        let world = app.world_mut();
        let mut ui_surface = world.resource_mut::<UiSurface>();
        assert!(ui_surface.taffy.get_node_context(ui_node.id).is_some());
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
        assert_eq!(layout.size.width, content_size.x);
        assert_eq!(layout.size.height, content_size.y);

        world
            .entity_mut(ui_entity)
            .get_mut::<ContentSize>()
            .unwrap()
            .clear();

        app.update();
        let world = app.world_mut();
        let mut ui_surface = world.resource_mut::<UiSurface>();
        assert!(ui_surface.taffy.get_node_context(ui_node.id).is_none());
        let layout = ui_surface.get_layout(ui_entity, true).unwrap().0;
        assert_eq!(layout.size.width, 0.);
        assert_eq!(layout.size.height, 0.);
    }

    #[test]
    fn ui_rounding_test() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let parent = world
            .spawn(Node {
                display: Display::Grid,
                grid_template_columns: RepeatedGridTrack::min_content(2),
                margin: UiRect::all(Val::Px(4.0)),
                ..default()
            })
            .with_children(|commands| {
                for _ in 0..2 {
                    commands.spawn(Node {
                        display: Display::Grid,
                        width: Val::Px(160.),
                        height: Val::Px(160.),
                        ..default()
                    });
                }
            })
            .id();

        let children = world
            .entity(parent)
            .get::<Children>()
            .unwrap()
            .iter()
            .collect::<Vec<Entity>>();

        for r in [2, 3, 5, 7, 11, 13, 17, 19, 21, 23, 29, 31].map(|n| (n as f32).recip()) {
            // This fails with very small / unrealistic scale values
            let mut s = 1. - r;
            while s <= 5. {
                app.world_mut().resource_mut::<UiScale>().0 = s;
                app.update();
                let world = app.world_mut();
                let width_sum: f32 = children
                    .iter()
                    .map(|child| world.get::<ComputedNode>(*child).unwrap().size.x)
                    .sum();
                let parent_width = world.get::<ComputedNode>(parent).unwrap().size.x;
                assert!((width_sum - parent_width).abs() < 0.001);
                assert!((width_sum - 320. * s).abs() <= 1.);
                s += r;
            }
        }
    }

    #[test]
    fn no_camera_ui() {
        let mut app = App::new();

        app.add_systems(
            PostUpdate,
            (propagate_ui_target_cameras, ApplyDeferred, ui_layout_system).chain(),
        );

        app.add_plugins(HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(
            PostUpdate,
        ));

        app.configure_sets(
            PostUpdate,
            PropagateSet::<ComputedUiTargetCamera>::default()
                .after(propagate_ui_target_cameras)
                .before(ui_layout_system),
        );

        let world = app.world_mut();
        world.init_resource::<UiScale>();
        world.init_resource::<UiSurface>();

        world.init_resource::<bevy_text::TextPipeline>();
        world.init_resource::<bevy_text::FontCx>();
        world.init_resource::<RemSize>();
        world.init_resource::<bevy_text::ScaleCx>();

        let ui_root = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .id();

        let ui_child = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .id();

        world.entity_mut(ui_root).add_child(ui_child);

        app.update();
    }

    #[test]
    fn test_ui_surface_compute_camera_layout() {
        use bevy_ecs::prelude::ResMut;

        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let root_node_entity = Entity::from_raw_u32(1).unwrap();

        struct TestSystemParam {
            root_node_entity: Entity,
        }

        fn test_system(
            params: In<TestSystemParam>,
            mut ui_surface: ResMut<UiSurface>,
            mut computed_text_block_query: Query<&mut bevy_text::ComputedTextBlock>,
            mut font_system: ResMut<bevy_text::FontCx>,
        ) {
            ui_surface.upsert_node(
                &LayoutContext::TEST_CONTEXT,
                params.root_node_entity,
                &Node::default(),
                None,
            );

            ui_surface.compute_layout(
                params.root_node_entity,
                UVec2::new(800, 600),
                &mut computed_text_block_query,
                &mut font_system,
            );
        }

        let _ = world.run_system_once_with(test_system, TestSystemParam { root_node_entity });

        let ui_surface = world.resource::<UiSurface>();

        let taffy_node = ui_surface.entity_to_taffy.get(&root_node_entity).unwrap();
        assert!(ui_surface.taffy.layout(taffy_node.id).is_ok());
    }

    #[test]
    fn no_viewport_node_leak_on_root_despawned() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let ui_root_entity = world.spawn(Node::default()).id();

        // The UI schedule synchronizes Bevy UI's internal `TaffyTree` with the
        // main world's tree of `Node` entities.
        app.update();
        let world = app.world_mut();

        // Two taffy nodes are added to the internal `TaffyTree` for each root UI entity.
        // An implicit taffy node representing the viewport and a taffy node corresponding to the
        // root UI entity which is parented to the viewport taffy node.
        assert_eq!(
            world.resource_mut::<UiSurface>().taffy.total_node_count(),
            2
        );

        world.despawn(ui_root_entity);

        // The UI schedule removes both the taffy node corresponding to `ui_root_entity` and its
        // parent viewport node.
        app.update();
        let world = app.world_mut();

        // Both taffy nodes should now be removed from the internal `TaffyTree`
        assert_eq!(
            world.resource_mut::<UiSurface>().taffy.total_node_count(),
            0
        );
    }

    #[test]
    fn no_viewport_node_leak_on_parented_root() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let ui_root_entity_1 = world.spawn(Node::default()).id();
        let ui_root_entity_2 = world.spawn(Node::default()).id();

        app.update();
        let world = app.world_mut();

        // There are two UI root entities. Each root taffy node is given its own viewport node parent,
        // so a total of four taffy nodes are added to the `TaffyTree` by the UI schedule.
        assert_eq!(
            world.resource_mut::<UiSurface>().taffy.total_node_count(),
            4
        );

        // Should be two viewport nodes tracked in the root to viewport node map.
        assert_eq!(
            world
                .resource_mut::<UiSurface>()
                .root_entity_to_viewport_node
                .len(),
            2
        );

        // Parent `ui_root_entity_2` onto `ui_root_entity_1` so now only `ui_root_entity_1` is a
        // UI root entity.
        world
            .entity_mut(ui_root_entity_1)
            .add_child(ui_root_entity_2);

        // Now there is only one root node so the second viewport node is removed by
        // the UI schedule.
        app.update();
        let world = app.world_mut();

        // There is only one viewport node now, so the `TaffyTree` contains 3 nodes in total.
        assert_eq!(
            world.resource_mut::<UiSurface>().taffy.total_node_count(),
            3
        );

        // The entry for `ui_root_entity_2` should have been removed from `root_entity_to_viewport_node`
        assert_eq!(
            world
                .resource_mut::<UiSurface>()
                .root_entity_to_viewport_node
                .len(),
            1
        );
        assert!(world
            .resource_mut::<UiSurface>()
            .root_entity_to_viewport_node
            .contains_key(&ui_root_entity_1));
    }

    #[test]
    fn fixed_root_is_a_root_node() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let fixed_entity = world.spawn((Node::default(), FixedNode)).id();

        app.update();

        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();
        let fixed_node = ui_surface.entity_to_taffy.get(&fixed_entity).unwrap();
        let viewport_node = ui_surface
            .root_entity_to_viewport_node
            .get(&fixed_entity)
            .copied();

        assert_eq!(fixed_node.viewport_id, viewport_node);
        assert_eq!(ui_surface.taffy.parent(fixed_node.id), viewport_node);
    }

    #[test]
    fn fixed_child_is_a_root_node() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let parent_entity = world.spawn(Node::default()).id();
        let fixed_entity = world
            .spawn((Node::default(), FixedNode, ChildOf(parent_entity)))
            .id();

        app.update();

        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        let parent_node = ui_surface.entity_to_taffy.get(&parent_entity).unwrap();
        let fixed_node = ui_surface.entity_to_taffy.get(&fixed_entity).unwrap();
        let parent_viewport_node = ui_surface
            .root_entity_to_viewport_node
            .get(&parent_entity)
            .copied();
        let fixed_viewport_node = ui_surface
            .root_entity_to_viewport_node
            .get(&fixed_entity)
            .copied();

        assert_eq!(parent_node.viewport_id, parent_viewport_node);
        assert_eq!(ui_surface.parent(parent_entity), parent_viewport_node);
        assert_eq!(fixed_node.viewport_id, fixed_viewport_node);
        assert_eq!(ui_surface.parent(fixed_entity), fixed_viewport_node);
        assert_eq!(ui_surface.child_count(parent_entity).unwrap(), 0);
    }

    #[test]
    fn fixed_node_reparenting() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let fixed = world.spawn((Node::default(), FixedNode)).id();
        let root_1 = world.spawn(Node::default()).id();
        let root_2 = world.spawn(Node::default()).id();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert_eq!(ui_surface.total_count(), 6);
        assert_eq!(ui_surface.root_count(), 3);
        assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_1).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_2).unwrap(), 0);
        assert_eq!(
            ui_surface.parent(fixed),
            ui_surface.get(fixed).unwrap().viewport_id
        );

        world.entity_mut(root_1).add_child(fixed);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_1).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_2).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 6);
        assert_eq!(ui_surface.root_count(), 3);

        world.entity_mut(root_2).add_child(fixed);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_1).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_2).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 6);
        assert_eq!(ui_surface.root_count(), 3);

        world.entity_mut(fixed).remove::<FixedNode>();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_1).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_2).unwrap(), 1);
        assert_eq!(ui_surface.total_count(), 5);
        assert_eq!(ui_surface.root_count(), 2);

        world.entity_mut(root_2).remove::<Children>();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_1).unwrap(), 0);
        assert_eq!(ui_surface.child_count(root_2).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 6);
        assert_eq!(ui_surface.root_count(), 3);
    }

    #[test]
    fn swap_fixed_nodes() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let a = world.spawn(Node::default()).id();
        let b = world.spawn((Node::default(), ChildOf(a))).id();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(!ui_surface.is_root(b));
        assert_eq!(ui_surface.parent(b).unwrap(), ui_surface.get(a).unwrap().id);
        assert_eq!(ui_surface.child_count(a).unwrap(), 1);
        assert_eq!(ui_surface.child_count(b).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 3);

        world.entity_mut(a).insert(FixedNode);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(!ui_surface.is_root(b));
        assert_eq!(ui_surface.parent(b).unwrap(), ui_surface.get(a).unwrap().id);

        world.entity_mut(b).insert(FixedNode);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(ui_surface.is_root(b));
        assert_eq!(ui_surface.child_count(a).unwrap(), 0);

        world.entity_mut(b).remove::<ChildOf>().add_child(a);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(ui_surface.is_root(b));
        assert_eq!(ui_surface.child_count(a).unwrap(), 0);
        assert_eq!(ui_surface.child_count(b).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 4);

        world.entity_mut(b).remove::<FixedNode>();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(ui_surface.is_root(b));
        assert_eq!(ui_surface.child_count(a).unwrap(), 0);
        assert_eq!(ui_surface.child_count(b).unwrap(), 0);
        assert_eq!(ui_surface.total_count(), 4);

        world.entity_mut(a).remove::<FixedNode>();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(!ui_surface.is_root(a));
        assert!(ui_surface.is_root(b));
        assert_eq!(ui_surface.child_count(a).unwrap(), 0);
        assert_eq!(ui_surface.child_count(b).unwrap(), 1);
        assert_eq!(ui_surface.total_count(), 3);
    }

    #[test]
    fn fixed_node_children() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();

        let a = world.spawn(Node::default()).id();
        let b = world.spawn(Node::default()).id();
        let c = world.spawn(Node::default()).id();
        let p = world.spawn(Node::default()).add_children(&[a, b, c]).id();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(p));
        assert_eq!(ui_surface.root_count(), 1);
        assert_eq!(ui_surface.total_count(), 5);

        world.entity_mut(a).insert(FixedNode);

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(p));
        assert!(ui_surface.is_root(a));
        assert!(!ui_surface.is_root(b));
        assert!(!ui_surface.is_root(c));
        assert_eq!(ui_surface.root_count(), 2);
        assert_eq!(ui_surface.total_count(), 6);
        assert!(ui_surface.child_count(p).is_ok_and(|count| count == 2));
        assert_eq!(ui_surface.parent(b), ui_surface.get(p).map(|n| n.id));
        assert_eq!(ui_surface.parent(c), ui_surface.get(p).map(|n| n.id));
        assert_eq!(ui_surface.root_count(), 2);

        world.entity_mut(c).insert(FixedNode);
        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();
        assert!(ui_surface.is_root(p));
        assert!(ui_surface.is_root(a));
        assert!(!ui_surface.is_root(b));
        assert!(ui_surface.is_root(c));
        assert_eq!(ui_surface.root_count(), 3);
        assert_eq!(ui_surface.total_count(), 7);
        assert!(ui_surface.child_count(p).is_ok_and(|count| count == 1));
        assert_eq!(ui_surface.parent(b), ui_surface.get(p).map(|n| n.id));

        world.entity_mut(p).detach_all_children();
        world.entity_mut(p).despawn();

        app.update();
        let world = app.world_mut();
        let ui_surface = world.resource::<UiSurface>();

        assert!(ui_surface.is_root(a));
        assert!(ui_surface.is_root(b));
        assert!(ui_surface.is_root(c));
        assert_eq!(ui_surface.root_count(), 3);
        assert_eq!(ui_surface.total_count(), 6);
    }

    #[test]
    fn removing_node_from_ui_child_should_relayout_parent() {
        let mut app = setup_ui_test_app();

        let world = app.world_mut();
        let ui_root = world.spawn(Node::default()).id();
        let ui_child = world
            .spawn((
                Node {
                    width: px(50.),
                    height: px(30.),
                    ..default()
                },
                ChildOf(ui_root),
            ))
            .id();

        app.update();

        let world = app.world_mut();
        world.entity_mut(ui_child).remove::<Node>();

        app.update();

        let world = app.world_mut();
        assert!(world
            .entity(ui_root)
            .get::<ComputedNode>()
            .unwrap()
            .size()
            .abs_diff_eq(Vec2::ZERO, 1e-5));
    }

    #[test]
    fn block_layouts_margins_collapse() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let a = world
            .spawn(Node {
                height: px(50),
                margin: px(100).bottom(),
                ..default()
            })
            .id();
        let b = world
            .spawn(Node {
                height: px(50),
                margin: px(50).top(),
                ..default()
            })
            .id();
        world
            .spawn(Node {
                display: Display::Block,
                ..default()
            })
            .add_children(&[a, b]);

        app.update();

        let world = app.world();
        let computed_a = world.get::<ComputedNode>(a).unwrap();
        let transform_a = world.get::<UiGlobalTransform>(a).unwrap();
        let computed_b = world.get::<ComputedNode>(b).unwrap();
        let transform_b = world.get::<UiGlobalTransform>(b).unwrap();
        let a_bottom = 0.5 * computed_a.size.y + transform_a.affine().translation.y;
        let b_top = -0.5 * computed_b.size.y + transform_b.affine().translation.y;
        assert!((b_top - a_bottom - 100.).abs() <= 1e-5);
    }

    #[test]
    fn block_layouts_nested_margins_collapse() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let a = world
            .spawn(Node {
                height: px(50),
                ..default()
            })
            .id();
        let nested_child = world
            .spawn(Node {
                display: Display::Block,
                margin: UiRect::vertical(px(40)),
                ..default()
            })
            .id();
        let nested = world
            .spawn(Node {
                display: Display::Block,
                ..default()
            })
            .add_child(nested_child)
            .id();
        let b = world
            .spawn(Node {
                height: px(50),
                ..default()
            })
            .id();
        world
            .spawn(Node {
                display: Display::Block,
                ..default()
            })
            .add_children(&[a, nested, b]);

        app.update();

        let world = app.world();
        let computed_a = world.get::<ComputedNode>(a).unwrap();
        let transform_a = world.get::<UiGlobalTransform>(a).unwrap();
        let computed_b = world.get::<ComputedNode>(b).unwrap();
        let transform_b = world.get::<UiGlobalTransform>(b).unwrap();
        let a_bottom = 0.5 * computed_a.size.y + transform_a.affine().translation.y;
        let b_top = -0.5 * computed_b.size.y + transform_b.affine().translation.y;
        assert!((b_top - a_bottom - 40.).abs() <= 1e-5);
    }

    #[test]
    fn move_child_by_parent_scroll_position() {
        let mut app = setup_ui_test_app();

        let parent = app
            .world_mut()
            .spawn((Node {
                width: px(100),
                height: px(100),
                overflow: Overflow::scroll(),
                ..default()
            },))
            .id();

        let child = app
            .world_mut()
            .spawn((
                Node {
                    min_width: px(200.),
                    min_height: px(200.),
                    ..default()
                },
                ChildOf(parent),
            ))
            .id();

        app.update();

        app.world_mut().get_mut::<ScrollPosition>(parent).unwrap().0 = Vec2::new(50., 100.);

        app.update();

        assert_eq!(
            Vec2::new(50., 0.),
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
        );
    }

    #[test]
    fn move_node_with_uitransform() {
        let mut app = setup_ui_test_app();

        let parent = app
            .world_mut()
            .spawn((Node {
                width: px(100),
                height: px(100),
                ..default()
            },))
            .id();

        let child = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100),
                    height: px(100),
                    ..default()
                },
                ChildOf(parent),
            ))
            .id();

        let grand_child = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100),
                    height: px(100.),
                    ..default()
                },
                ChildOf(child),
            ))
            .id();

        app.update();

        app.world_mut()
            .get_mut::<UiTransform>(parent)
            .unwrap()
            .translation = Val2::px(60., 40.);

        app.update();

        assert_eq!(
            Vec2::new(110., 90.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );

        app.world_mut()
            .get_mut::<UiTransform>(grand_child)
            .unwrap()
            .translation = Val2::px(20., 30.);

        app.update();

        assert_eq!(
            Vec2::new(130., 120.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );
    }

    #[test]
    fn fixed_node_doesnt_propagate_parents_uitransform() {
        let mut app = setup_ui_test_app();

        let parent = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100),
                    height: px(100),
                    ..default()
                },
                UiTransform::from_translation(px(50.).into()),
            ))
            .id();

        let child = app
            .world_mut()
            .spawn((
                Node {
                    min_width: px(100),
                    min_height: px(100),
                    ..default()
                },
                ChildOf(parent),
            ))
            .id();

        let grand_child = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100),
                    height: px(100.),
                    ..default()
                },
                ChildOf(child),
            ))
            .id();

        app.update();

        assert_eq!(
            Vec2::new(100., 100.),
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
        );

        assert_eq!(
            Vec2::new(100., 100.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );

        app.world_mut().entity_mut(child).insert(FixedNode);

        app.update();

        assert_eq!(
            Vec2::new(50., 50.),
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
        );

        assert_eq!(
            Vec2::new(50., 50.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );

        app.world_mut()
            .get_mut::<UiTransform>(parent)
            .unwrap()
            .translation = Val2::px(10., 10.);

        app.update();

        assert_eq!(
            Vec2::new(50., 50.),
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
        );

        assert_eq!(
            Vec2::new(50., 50.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );

        app.world_mut().entity_mut(child).remove::<FixedNode>();

        app.update();

        assert_eq!(
            Vec2::new(60., 60.),
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
        );

        assert_eq!(
            Vec2::new(60., 60.),
            app.world()
                .get::<UiGlobalTransform>(grand_child)
                .unwrap()
                .translation
        );
    }

    #[test]
    fn block_layouts_respect_align_content() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let child = world
            .spawn(Node {
                height: px(20),
                ..default()
            })
            .id();
        world
            .spawn(Node {
                display: Display::Block,
                align_content: AlignContent::End,
                height: px(100),
                ..default()
            })
            .add_child(child);

        app.update();

        assert_eq!(
            app.world()
                .get::<UiGlobalTransform>(child)
                .map(|transform| transform.translation.y),
            Some(90.)
        );
    }

    #[test]
    fn test_border_radius_updates() {
        let mut app = setup_ui_test_app();

        let entity = app
            .world_mut()
            .spawn((Node {
                height: px(100),
                width: px(50),
                ..default()
            },))
            .id();

        app.update();

        let computed = app.world().get::<ComputedNode>(entity).unwrap();
        assert_eq!(computed.border_radius, ResolvedBorderRadius::ZERO);

        app.world_mut()
            .get_mut::<Node>(entity)
            .unwrap()
            .border_radius = BorderRadius::all(px(10));

        app.update();

        let computed = app.world().get::<ComputedNode>(entity).unwrap();
        assert_eq!(
            computed.border_radius,
            ResolvedBorderRadius {
                top_left: Vec2::splat(10.),
                top_right: Vec2::splat(10.),
                bottom_left: Vec2::splat(10.),
                bottom_right: Vec2::splat(10.)
            }
        );

        app.world_mut()
            .get_mut::<Node>(entity)
            .unwrap()
            .border_radius
            .top_left = CornerRadius::circular(vh(30));

        app.update();

        assert_eq!(
            app.world()
                .get::<ComputedNode>(entity)
                .unwrap()
                .border_radius,
            ResolvedBorderRadius {
                top_left: Vec2::splat(TARGET_HEIGHT as f32 * 30. / 100.).min(Vec2::splat(25.)),
                top_right: Vec2::splat(10.),
                bottom_left: Vec2::splat(10.),
                bottom_right: Vec2::splat(10.)
            }
        );

        let border_radius = &mut app
            .world_mut()
            .get_mut::<Node>(entity)
            .unwrap()
            .border_radius;
        border_radius.top_right = CornerRadius::circular(percent(100));
        border_radius.bottom_left = CornerRadius::new(percent(100), percent(100));

        app.update();

        assert_eq!(
            app.world()
                .get::<ComputedNode>(entity)
                .unwrap()
                .border_radius,
            ResolvedBorderRadius {
                top_left: Vec2::splat(TARGET_HEIGHT as f32 * 30. / 100.).min(Vec2::splat(25.)),
                top_right: Vec2::splat(25.),
                bottom_left: Vec2::new(25., 50.),
                bottom_right: Vec2::splat(10.)
            }
        );

        app.world_mut().get_mut::<Node>(entity).unwrap().width = px(200.);

        app.update();

        assert_eq!(
            app.world()
                .get::<ComputedNode>(entity)
                .unwrap()
                .border_radius,
            ResolvedBorderRadius {
                top_left: Vec2::splat(TARGET_HEIGHT as f32 * 30. / 100.).min(Vec2::splat(50.)),
                top_right: Vec2::splat(50.),
                bottom_left: Vec2::new(100., 50.),
                bottom_right: Vec2::splat(10.)
            }
        );

        let world = app.world_mut();
        let mut camera_query = world.query::<&mut Camera>();
        camera_query
            .single_mut(world)
            .unwrap()
            .viewport
            .as_mut()
            .unwrap()
            .physical_size
            .y = TARGET_HEIGHT / 2;

        app.update();

        assert_eq!(
            app.world()
                .get::<ComputedNode>(entity)
                .unwrap()
                .border_radius
                .top_left,
            Vec2::splat(15.)
        );
    }

    #[test]
    fn clipping_updates_on_layout_changes() {
        let mut app = setup_ui_test_app();

        let child = app.world_mut().spawn(Node::default()).id();
        let parent = app
            .world_mut()
            .spawn((Node {
                width: Val::Px(60.),
                height: Val::Px(20.),
                overflow: Overflow::clip(),
                ..default()
            },))
            .add_child(child)
            .id();

        app.update();

        let initial_clip = app.world().get::<CalculatedClip>(child).unwrap().clone();

        app.world_mut().get_mut::<Node>(parent).unwrap().width = Val::Px(80.);
        app.update();

        assert_ne!(
            &initial_clip,
            app.world().get::<CalculatedClip>(child).unwrap()
        );
    }

    #[test]
    fn fixed_node_opens_new_clipping_context() {
        let mut app = App::new();
        app.add_systems(bevy_app::Update, update_clipping_system);

        let grandchild = app.world_mut().spawn(Node::default()).id();
        let child = app
            .world_mut()
            .spawn(Node::default())
            .add_child(grandchild)
            .id();
        app.world_mut()
            .spawn(Node {
                overflow: Overflow::clip(),
                ..default()
            })
            .add_child(child);

        app.update();
        assert_eq!(
            app.world()
                .get::<CalculatedClip>(grandchild)
                .unwrap()
                .rects()
                .unwrap()
                .len(),
            1
        );

        app.world_mut().entity_mut(child).insert(FixedNode);
        app.update();
        assert!(app.world().get::<CalculatedClip>(grandchild).is_none());

        app.world_mut().entity_mut(child).remove::<FixedNode>();
        app.update();
        assert_eq!(
            app.world()
                .get::<CalculatedClip>(grandchild)
                .unwrap()
                .rects()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn override_clip_opens_new_clipping_context() {
        let mut app = App::new();
        app.add_systems(bevy_app::Update, update_clipping_system);

        let grandchild = app.world_mut().spawn(Node::default()).id();
        let child = app
            .world_mut()
            .spawn((Node::default(), OverrideClip))
            .add_child(grandchild)
            .id();
        app.world_mut()
            .spawn(Node {
                overflow: Overflow::clip(),
                ..default()
            })
            .add_child(child);

        app.update();
        assert!(app.world().get::<CalculatedClip>(grandchild).is_none());
    }

    #[test]
    fn scrolling_with_borders_should_clamp_to_padding_box() {
        let mut app = setup_ui_test_app();

        let parent = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100.),
                    height: px(100.),
                    border: px(10.).all(),
                    overflow: Overflow::scroll_x(),
                    ..default()
                },
                ScrollPosition(Vec2::new(1000., 0.)),
                children![Node {
                    min_width: px(200.),
                    height: px(100.),
                    ..default()
                },],
            ))
            .id();

        app.update();

        // The 10px borders leave a visible space of 80px, so the 200px child can scroll by max 200px - 80px = 120px.
        assert_eq!(
            app.world()
                .get::<ComputedNode>(parent)
                .unwrap()
                .scroll_position,
            Vec2::new(120., 0.)
        );
    }

    #[test]
    fn outlines_relayout_on_outline_remove_and_insert() {
        let mut app = setup_ui_test_app();

        let entity = app
            .world_mut()
            .spawn((
                Node::default(),
                Outline {
                    width: px(10.),
                    offset: px(5.),
                    ..default()
                },
            ))
            .id();

        app.update();

        let computed_node = app.world().get::<ComputedNode>(entity).unwrap();
        assert_eq!(computed_node.outline_width(), 10.);
        assert_eq!(computed_node.outline_offset(), 5.);

        app.world_mut().entity_mut(entity).remove::<Outline>();
        app.update();

        let computed_node = app.world().get::<ComputedNode>(entity).unwrap();
        assert_eq!(computed_node.outline_width(), 0.);
        assert_eq!(computed_node.outline_offset(), 0.);

        app.world_mut().entity_mut(entity).insert(Outline {
            width: px(20.),
            offset: px(10.),
            ..default()
        });
        app.update();

        let computed_node = app.world().get::<ComputedNode>(entity).unwrap();
        assert_eq!(computed_node.outline_width(), 20.);
        assert_eq!(computed_node.outline_offset(), 10.);
    }

    #[test]
    fn ignore_scroll_relayouts_on_remove_and_insert() {
        let mut app = setup_ui_test_app();

        let parent = app
            .world_mut()
            .spawn((
                Node {
                    width: px(100.),
                    height: px(100.),
                    overflow: Overflow::scroll_x(),
                    ..default()
                },
                ScrollPosition(Vec2::new(20., 0.)),
            ))
            .id();
        let child = app
            .world_mut()
            .spawn((
                Node {
                    width: px(200.),
                    height: px(100.),
                    flex_shrink: 0.,
                    ..default()
                },
                IgnoreScroll(BVec2::new(true, false)),
                ChildOf(parent),
            ))
            .id();

        app.update();

        let initial_x = app
            .world()
            .get::<UiGlobalTransform>(child)
            .unwrap()
            .translation
            .x;

        app.world_mut().entity_mut(child).remove::<IgnoreScroll>();
        app.update();

        assert_eq!(
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
                .x,
            initial_x - 20.
        );

        app.world_mut()
            .entity_mut(child)
            .insert(IgnoreScroll(BVec2::new(true, false)));
        app.update();

        assert_eq!(
            app.world()
                .get::<UiGlobalTransform>(child)
                .unwrap()
                .translation
                .x,
            initial_x
        );
    }

    #[test]
    fn layout_config_relayouts_on_remove_and_insert() {
        let mut app = setup_ui_test_app();

        let entity = app
            .world_mut()
            .spawn((
                Node {
                    width: px(10.5),
                    height: px(10.5),
                    ..default()
                },
                LayoutConfig {
                    use_rounding: false,
                },
            ))
            .id();

        app.update();

        assert_eq!(
            app.world().get::<ComputedNode>(entity).unwrap().size(),
            Vec2::splat(10.5)
        );

        app.world_mut().entity_mut(entity).remove::<LayoutConfig>();
        app.update();

        assert_eq!(
            app.world().get::<ComputedNode>(entity).unwrap().size(),
            Vec2::splat(11.)
        );

        app.world_mut().entity_mut(entity).insert(LayoutConfig {
            use_rounding: false,
        });
        app.update();

        assert_eq!(
            app.world().get::<ComputedNode>(entity).unwrap().size(),
            Vec2::splat(10.5)
        );
    }

    #[test]
    fn rem_sized_node_is_rem_sized() {
        let mut app = setup_ui_test_app();

        let world = app.world_mut();
        let ui_root = world
            .spawn(Node {
                width: Val::Rem(3.),
                height: Val::Rem(2.),
                ..default()
            })
            .id();
        world.insert_resource(UiScale(5.));

        app.update();

        let world = app.world_mut();
        let c = world.entity(ui_root).get::<ComputedNode>().unwrap();
        assert!(c.size().abs_diff_eq(
            world.resource::<RemSize>().0 * world.resource::<UiScale>().0 * Vec2::new(3., 2.),
            1e-5
        ));

        world.insert_resource(RemSize(100.));

        app.update();

        let world = app.world_mut();
        let c = world.entity(ui_root).get::<ComputedNode>().unwrap();
        assert!(c.size().abs_diff_eq(
            world.resource::<RemSize>().0 * world.resource::<UiScale>().0 * Vec2::new(3., 2.),
            1e-5
        ));
    }

    #[test]
    fn em_and_rem_sized_nodes_are_updated_on_changes_to_em_and_rem_sizes() {
        let mut app = setup_ui_test_app();

        let world = app.world_mut();
        let ui_root = world
            .spawn((
                Node {
                    width: Val::Rem(20.),
                    height: Val::Em(30.),
                    ..default()
                },
                TextFont::default().with_font_size(5.),
            ))
            .id();
        let child = world
            .spawn((
                Node {
                    width: Val::Em(5.),
                    height: Val::Rem(4.),
                    ..default()
                },
                TextFont::default().with_font_size(15.),
                ChildOf(ui_root),
            ))
            .id();

        app.update();

        let world = app.world_mut();
        world.resource_mut::<RemSize>().0 = 10.;

        app.update();

        let world = app.world_mut();
        assert!(world
            .entity(ui_root)
            .get::<ComputedNode>()
            .unwrap()
            .size()
            .abs_diff_eq(Vec2::new(200., 150.), 1e-5));
        assert!(world
            .entity(child)
            .get::<ComputedNode>()
            .unwrap()
            .size()
            .abs_diff_eq(Vec2::new(75., 40.), 1e-5));
    }

    #[cfg(feature = "ghost_nodes")]
    mod ghost_node_tests {
        use super::*;
        use crate::experimental::GhostNode;

        fn compare_taffy_children(
            ui_surface: &UiSurface,
            parent: Entity,
            children: &[Entity],
        ) -> bool {
            let parent_to_taffy_children = ui_surface
                .taffy
                .children(ui_surface.entity_to_taffy[&parent].id)
                .unwrap();
            let children_to_taffy_children = children
                .iter()
                .map(|entity| ui_surface.entity_to_taffy[entity].id)
                .collect::<Vec<_>>();

            parent_to_taffy_children == children_to_taffy_children
        }

        fn compare_taffy_parent(
            ui_surface: &UiSurface,
            child: Entity,
            parent: Option<Entity>,
        ) -> bool {
            let child_to_taffy_parent = ui_surface
                .taffy
                .parent(ui_surface.entity_to_taffy[&child].id);
            let parent_to_taffy_parent =
                parent.map(|entity| ui_surface.entity_to_taffy[&entity].id);

            child_to_taffy_parent == parent_to_taffy_parent
        }

        #[test]
        fn unparenting_ghost_child_should_unparent_taffy_child() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let child = world.spawn(Node::default()).id();
            let ghost = world.spawn(GhostNode).add_child(child).id();
            let root = world.spawn(Node::default()).add_child(ghost).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(compare_taffy_children(ui_surface, root, &[child]));
            assert!(compare_taffy_parent(ui_surface, child, Some(root)));
            assert!(!ui_surface.root_entity_to_viewport_node.contains_key(&child));

            world.entity_mut(ghost).detach_all_children();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();

            // Unparenting child from ghost should unparent the corresponding child taffy node from the
            // root taffy node.
            assert!(compare_taffy_children(ui_surface, root, &[]));

            let viewport_node = ui_surface
                .root_entity_to_viewport_node
                .get(&child)
                .copied()
                .expect(
                    "detached child should become a UI root and have an associated viewport node",
                );
            let taffy_child = ui_surface.entity_to_taffy[&child].id;
            assert_eq!(ui_surface.taffy.parent(taffy_child), Some(viewport_node));
        }

        #[test]
        fn adding_intermediate_ghost_node_attaches_taffy_nodes() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let child = world.spawn(Node::default()).id();
            let mid = world.spawn_empty().add_child(child).id();
            let root = world.spawn(Node::default()).add_child(mid).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(compare_taffy_children(ui_surface, root, &[]));
            assert!(compare_taffy_parent(ui_surface, child, None));

            world.entity_mut(mid).insert(GhostNode);

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(compare_taffy_children(ui_surface, root, &[child]));
            assert!(compare_taffy_parent(ui_surface, child, Some(root)));
        }

        #[test]
        fn removing_intermeditate_ghost_node_detaches_taffy_nodes() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let child = world.spawn(Node::default()).id();
            let mid = world.spawn(GhostNode).add_child(child).id();
            let root = world.spawn(Node::default()).add_child(mid).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(compare_taffy_children(ui_surface, root, &[child]));
            assert!(compare_taffy_parent(ui_surface, child, Some(root)));

            world.entity_mut(mid).remove::<GhostNode>();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(compare_taffy_children(ui_surface, root, &[]));
            assert!(compare_taffy_parent(ui_surface, child, None));
            assert!(!ui_surface.root_entity_to_viewport_node.contains_key(&child));
        }

        #[test]
        fn ghosts_and_fixed_nodes_attach_and_detach() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let fixed = world.spawn((Node::default(), FixedNode)).id();
            let ghost1 = world.spawn(GhostNode).add_child(fixed).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(ui_surface.is_root(fixed));
            assert_eq!(ui_surface.total_count(), 2);

            world.spawn(GhostNode).add_child(ghost1);

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(ui_surface.is_root(fixed));
            assert_eq!(ui_surface.total_count(), 2);

            let fixed2 = world.spawn((Node::default(), FixedNode)).id();
            let ghost3 = world.spawn(GhostNode).add_child(fixed2).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(ui_surface.is_root(fixed));
            assert!(ui_surface.is_root(fixed2));
            assert_eq!(ui_surface.total_count(), 4);

            world.entity_mut(ghost1).detach_all_children();
            world.entity_mut(ghost3).detach_all_children();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            assert!(ui_surface.is_root(fixed));
            assert!(ui_surface.is_root(fixed2));
            assert_eq!(ui_surface.total_count(), 4);
        }

        #[test]
        fn fixed_ghost_child_is_a_root_node() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let fixed = world.spawn((Node::default(), FixedNode)).id();
            let child = world.spawn(Node::default()).id();
            let ghost = world.spawn(GhostNode).add_children(&[fixed, child]).id();
            let root = world.spawn(Node::default()).add_child(ghost).id();

            app.update();
            let world = app.world_mut();

            let ui_surface = world.resource::<UiSurface>();
            let fixed_node = ui_surface.entity_to_taffy.get(&fixed).unwrap();
            let child_node = ui_surface.entity_to_taffy.get(&child).unwrap();
            let root_node = ui_surface.entity_to_taffy.get(&root).unwrap();
            let fixed_viewport_node = ui_surface.root_entity_to_viewport_node.get(&fixed).copied();
            let root_viewport_node = ui_surface.root_entity_to_viewport_node.get(&root).copied();

            assert_eq!(ui_surface.root_count(), 2);
            assert_eq!(ui_surface.total_count(), 5);
            assert_eq!(fixed_node.viewport_id, fixed_viewport_node);
            assert_eq!(root_node.viewport_id, root_viewport_node);
            assert_eq!(ui_surface.parent(fixed), fixed_viewport_node);
            assert_eq!(ui_surface.parent(child), Some(root_node.id));
            assert_eq!(ui_surface.child_count(fixed).unwrap(), 0);
            assert_eq!(ui_surface.child_count(root).unwrap(), 1);
            assert_eq!(
                ui_surface
                    .taffy
                    .children(ui_surface.entity_to_taffy[&root].id)
                    .unwrap(),
                &[child_node.id]
            );
        }

        #[test]
        fn unghost_ghost_node_with_fixed_and_normal_children() {
            let mut app = setup_ui_test_app();
            let world = app.world_mut();

            let fixed = world.spawn((Node::default(), FixedNode)).id();
            let child = world.spawn(Node::default()).id();
            let ghost = world.spawn(GhostNode).add_children(&[fixed, child]).id();

            app.update();
            let world = app.world_mut();
            let ui_surface = world.resource::<UiSurface>();

            assert!(ui_surface.is_root(fixed));
            assert!(ui_surface.is_root(child));

            world
                .entity_mut(ghost)
                .remove::<GhostNode>()
                .insert(Node::default());

            app.update();
            let world = app.world_mut();
            let ui_surface = world.resource::<UiSurface>();

            assert!(ui_surface.is_root(fixed));
            assert!(!ui_surface.is_root(child));
        }

        #[test]
        fn removing_and_replacing_intermediate_ghost_should_relayout_parent() {
            let mut app = setup_ui_test_app();

            let world = app.world_mut();
            let child = world
                .spawn(Node {
                    width: px(50.),
                    height: px(30.),
                    ..default()
                })
                .id();
            let ghost = world.spawn(GhostNode).add_child(child).id();
            let root = world.spawn(Node::default()).add_child(ghost).id();
            app.update();

            app.world_mut().entity_mut(ghost).remove::<GhostNode>();

            app.update();

            assert!(app
                .world()
                .entity(root)
                .get::<ComputedNode>()
                .unwrap()
                .size()
                .abs_diff_eq(Vec2::ZERO, 1e-5));
            app.world_mut().entity_mut(ghost).insert(GhostNode);

            app.update();

            assert!(app
                .world()
                .entity(root)
                .get::<ComputedNode>()
                .unwrap()
                .size()
                .abs_diff_eq(Vec2::new(50., 30.), 1e-5));
        }
    }

    // Kuluu patch: clean `Display::None` subtrees are skipped by layout and clipping.

    fn spawn_hidden_window(world: &mut World) -> (Entity, Entity, Entity) {
        let leaf = world
            .spawn(Node {
                width: Val::Px(40.),
                height: Val::Px(20.),
                ..default()
            })
            .id();
        let window = world
            .spawn(Node {
                display: Display::None,
                width: Val::Px(200.),
                height: Val::Px(100.),
                ..default()
            })
            .add_child(leaf)
            .id();
        let root = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .add_child(window)
            .id();
        (root, window, leaf)
    }

    #[test]
    fn a_clean_hidden_subtree_marks_nothing_changed() {
        let mut app = setup_ui_test_app();
        spawn_hidden_window(app.world_mut());
        app.update();
        app.update();
        assert!(app
            .world()
            .resource::<UiSurface>()
            .changed_subtrees
            .is_empty());
    }

    #[test]
    fn a_node_added_to_a_clean_hidden_subtree_takes_the_target_scale_and_full_clip() {
        let mut app = setup_ui_test_app();
        app.world_mut().resource_mut::<UiScale>().0 = 2.;
        let (_, window, _) = spawn_hidden_window(app.world_mut());
        app.update();
        app.update();

        let added = app.world_mut().spawn(Node::default()).id();
        app.world_mut().entity_mut(window).add_child(added);
        app.update();

        let world = app.world();
        let computed = world.get::<ComputedNode>(added).unwrap();
        // `measure_text_system` re-measures text whose scale disagrees with its target.
        assert_eq!(computed.inverse_scale_factor(), 0.5);
        assert_eq!(computed.size(), Vec2::ZERO);
        assert!(world
            .get::<CalculatedClip>(added)
            .is_some_and(CalculatedClip::is_fully_clipped));
    }

    #[test]
    fn a_hidden_subtree_follows_a_target_scale_change() {
        let mut app = setup_ui_test_app();
        let (_, _, leaf) = spawn_hidden_window(app.world_mut());
        app.update();
        app.update();
        assert_eq!(
            app.world()
                .get::<ComputedNode>(leaf)
                .unwrap()
                .inverse_scale_factor(),
            1.
        );

        app.world_mut().resource_mut::<UiScale>().0 = 2.;
        app.update();
        assert_eq!(
            app.world()
                .get::<ComputedNode>(leaf)
                .unwrap()
                .inverse_scale_factor(),
            0.5
        );
    }

    #[test]
    fn a_shown_window_lays_out_again_and_a_rehidden_one_collapses() {
        let mut app = setup_ui_test_app();
        let (_, window, leaf) = spawn_hidden_window(app.world_mut());
        app.update();
        app.update();
        assert_eq!(
            app.world().get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::ZERO
        );

        app.world_mut().get_mut::<Node>(window).unwrap().display = Display::Flex;
        app.update();
        let world = app.world();
        assert_eq!(
            world.get::<ComputedNode>(window).unwrap().size(),
            Vec2::new(200., 100.)
        );
        assert_eq!(
            world.get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::new(40., 20.)
        );
        assert!(world.get::<CalculatedClip>(leaf).is_none());

        app.world_mut().get_mut::<Node>(window).unwrap().display = Display::None;
        app.update();
        let world = app.world();
        assert_eq!(world.get::<ComputedNode>(leaf).unwrap().size(), Vec2::ZERO);
        assert!(world
            .get::<CalculatedClip>(leaf)
            .is_some_and(CalculatedClip::is_fully_clipped));
    }

    #[test]
    fn a_change_inside_a_hidden_subtree_is_laid_out_when_shown() {
        let mut app = setup_ui_test_app();
        let (_, window, leaf) = spawn_hidden_window(app.world_mut());
        app.update();
        app.update();

        app.world_mut().get_mut::<Node>(leaf).unwrap().width = Val::Px(60.);
        app.update();
        app.world_mut().get_mut::<Node>(window).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(
            app.world().get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::new(60., 20.)
        );
    }

    #[test]
    fn a_hidden_root_is_shown_and_hidden_again() {
        let mut app = setup_ui_test_app();
        let world = app.world_mut();
        let leaf = world
            .spawn(Node {
                width: Val::Px(40.),
                height: Val::Px(20.),
                ..default()
            })
            .id();
        let root = world
            .spawn(Node {
                display: Display::None,
                ..default()
            })
            .add_child(leaf)
            .id();
        app.update();
        app.update();
        assert_eq!(
            app.world().get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::ZERO
        );

        app.world_mut().get_mut::<Node>(root).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(
            app.world().get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::new(40., 20.)
        );

        app.world_mut().get_mut::<Node>(root).unwrap().display = Display::None;
        app.update();
        assert_eq!(
            app.world().get::<ComputedNode>(leaf).unwrap().size(),
            Vec2::ZERO
        );
    }

    // Kuluu patch: a root with no changed layout input is not computed again.

    /// A root that fills its target, a panel sized by its content, and a 40x20 leaf.
    fn spawn_panel(world: &mut World) -> (Entity, Entity, Entity) {
        let leaf = world
            .spawn(Node {
                width: Val::Px(40.),
                height: Val::Px(20.),
                ..default()
            })
            .id();
        let panel = world
            .spawn(Node {
                align_self: AlignSelf::Start,
                ..default()
            })
            .add_child(leaf)
            .id();
        let root = world
            .spawn(Node {
                width: Val::Percent(100.),
                height: Val::Percent(100.),
                ..default()
            })
            .add_child(panel)
            .id();
        (root, panel, leaf)
    }

    /// The number of root layouts computed in one update after `change`.
    fn computes_after(app: &mut App, change: impl FnOnce(&mut World)) -> usize {
        let before = app.world().resource::<UiSurface>().layout_computes;
        change(app.world_mut());
        app.update();
        app.world().resource::<UiSurface>().layout_computes - before
    }

    fn size_of(app: &App, entity: Entity) -> Vec2 {
        app.world().get::<ComputedNode>(entity).unwrap().size()
    }

    fn settled_panel_app() -> (App, Entity, Entity, Entity) {
        let mut app = setup_ui_test_app();
        let (root, panel, leaf) = spawn_panel(app.world_mut());
        app.update();
        app.update();
        assert_eq!(size_of(&app, panel), Vec2::new(40., 20.));
        assert_eq!(computes_after(&mut app, |_| {}), 0);
        (app, root, panel, leaf)
    }

    #[test]
    fn an_unchanged_root_is_not_computed_beside_a_changed_one() {
        let (mut app, _, panel, _) = settled_panel_app();
        let (_, other_panel, other_leaf) = spawn_panel(app.world_mut());
        app.update();
        app.update();

        let computes = computes_after(&mut app, |world| {
            world.get_mut::<Node>(other_leaf).unwrap().width = Val::Px(60.);
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, other_panel), Vec2::new(60., 20.));
        assert_eq!(size_of(&app, panel), Vec2::new(40., 20.));
    }

    #[test]
    fn a_transform_change_moves_a_root_that_is_not_computed() {
        let (mut app, _, _, leaf) = settled_panel_app();
        let before = app
            .world()
            .get::<UiGlobalTransform>(leaf)
            .unwrap()
            .translation;
        let computes = computes_after(&mut app, |world| {
            world.get_mut::<UiTransform>(leaf).unwrap().translation = Val2::px(5., 0.);
        });
        assert_eq!(computes, 0);
        let after = app
            .world()
            .get::<UiGlobalTransform>(leaf)
            .unwrap()
            .translation;
        assert_eq!(after - before, Vec2::new(5., 0.));
    }

    #[test]
    fn a_content_size_change_computes_its_root() {
        let (mut app, _, panel, leaf) = settled_panel_app();
        app.world_mut().entity_mut(leaf).insert(Node::default());
        app.update();
        app.update();
        assert_eq!(size_of(&app, panel), Vec2::ZERO);

        for size in [Vec2::new(30., 10.), Vec2::new(70., 30.)] {
            let computes = computes_after(&mut app, |world| {
                *world.get_mut::<ContentSize>(leaf).unwrap() = ContentSize::fixed_size(size);
            });
            assert_eq!(computes, 1);
            assert_eq!(size_of(&app, panel), size);
            assert_eq!(computes_after(&mut app, |_| {}), 0);
        }

        let computes = computes_after(&mut app, |world| {
            world.get_mut::<ContentSize>(leaf).unwrap().clear();
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::ZERO);
    }

    #[test]
    fn added_and_removed_nodes_compute_their_root() {
        let (mut app, _, panel, leaf) = settled_panel_app();
        let added = app
            .world_mut()
            .spawn(Node {
                width: Val::Px(10.),
                height: Val::Px(10.),
                ..default()
            })
            .id();
        let computes = computes_after(&mut app, |world| {
            world.entity_mut(panel).add_child(added);
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::new(50., 20.));

        let computes = computes_after(&mut app, |world| {
            world.despawn(added);
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::new(40., 20.));

        let computes = computes_after(&mut app, |world| {
            world.despawn(leaf);
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::ZERO);
    }

    #[test]
    fn a_node_component_removed_without_a_hierarchy_change_computes_its_root() {
        let (mut app, _, panel, leaf) = settled_panel_app();
        let computes = computes_after(&mut app, |world| {
            world.entity_mut(leaf).remove::<Node>();
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::ZERO);

        let computes = computes_after(&mut app, |world| {
            world.entity_mut(leaf).insert(Node {
                width: Val::Px(15.),
                height: Val::Px(15.),
                ..default()
            });
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::new(15., 15.));
    }

    #[test]
    fn a_reparented_node_computes_both_roots_and_a_promoted_one_computes_itself() {
        let (mut app, _, panel, leaf) = settled_panel_app();
        let (_, other_panel, _) = spawn_panel(app.world_mut());
        app.update();
        app.update();

        let computes = computes_after(&mut app, |world| {
            world.entity_mut(other_panel).add_child(leaf);
        });
        assert_eq!(computes, 2);
        assert_eq!(size_of(&app, panel), Vec2::ZERO);
        assert_eq!(size_of(&app, other_panel), Vec2::new(80., 20.));

        // The leaf becomes a root, leaves the roots again, and returns.
        for _ in 0..2 {
            let computes = computes_after(&mut app, |world| {
                world.entity_mut(leaf).remove::<ChildOf>();
            });
            assert_eq!(computes, 2);
            assert_eq!(size_of(&app, leaf), Vec2::new(40., 20.));
            assert_eq!(size_of(&app, other_panel), Vec2::new(40., 20.));
            assert_eq!(computes_after(&mut app, |_| {}), 0);

            let computes = computes_after(&mut app, |world| {
                world.entity_mut(other_panel).add_child(leaf);
            });
            assert_eq!(computes, 1);
            assert_eq!(size_of(&app, other_panel), Vec2::new(80., 20.));
        }
    }

    #[test]
    fn scale_rem_size_and_viewport_changes_compute_the_root() {
        let (mut app, root, panel, leaf) = settled_panel_app();
        let computes = computes_after(&mut app, |world| {
            world.resource_mut::<UiScale>().0 = 2.;
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::new(80., 40.));

        app.world_mut().resource_mut::<UiScale>().0 = 1.;
        app.world_mut().get_mut::<Node>(leaf).unwrap().width = Val::Rem(1.);
        app.update();
        app.update();
        let computes = computes_after(&mut app, |world| {
            world.resource_mut::<RemSize>().0 = 32.;
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, panel), Vec2::new(32., 20.));

        let computes = computes_after(&mut app, |world| {
            let mut cameras = world.query::<&mut Camera>();
            let mut camera = cameras.single_mut(world).unwrap();
            camera.viewport.as_mut().unwrap().physical_size = UVec2::new(500, 50);
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, root), Vec2::new(500., 50.));
    }

    #[test]
    fn a_new_target_camera_computes_the_root() {
        let (mut app, root, _, _) = settled_panel_app();
        let camera = app
            .world_mut()
            .spawn((
                Camera2d,
                Camera {
                    order: -1,
                    computed: ComputedCameraValues {
                        target_info: Some(RenderTargetInfo {
                            physical_size: UVec2::new(300, 60),
                            scale_factor: 1.,
                        }),
                        ..default()
                    },
                    viewport: Some(Viewport {
                        physical_size: UVec2::new(300, 60),
                        ..default()
                    }),
                    ..default()
                },
            ))
            .id();
        app.update();
        let computes = computes_after(&mut app, |world| {
            world.entity_mut(root).insert(UiTargetCamera(camera));
        });
        assert_eq!(computes, 1);
        assert_eq!(size_of(&app, root), Vec2::new(300., 60.));
    }

    #[test]
    fn a_skipped_compute_keeps_what_a_full_compute_gives() {
        let (mut app, root, panel, leaf) = settled_panel_app();
        app.world_mut().get_mut::<Node>(leaf).unwrap().width = Val::Px(33.3);
        app.update();
        let layouts = |app: &App| {
            [root, panel, leaf].map(|entity| {
                (
                    *app.world().get::<ComputedNode>(entity).unwrap(),
                    *app.world().get::<UiGlobalTransform>(entity).unwrap(),
                )
            })
        };
        assert_eq!(computes_after(&mut app, |_| {}), 0);
        let skipped = layouts(&app);
        let computes = computes_after(&mut app, |world| {
            for entity in [root, panel, leaf] {
                world.get_mut::<Node>(entity).unwrap().set_changed();
            }
        });
        assert_eq!(computes, 1);
        assert_eq!(layouts(&app), skipped);
    }
}

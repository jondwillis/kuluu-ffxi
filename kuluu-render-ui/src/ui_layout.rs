//! The HUD root grid and its regions.
//!
//! One full-window grid holds every region. A HUD surface names its region
//! with [`HudPlace`]; this plugin makes the surface a child of that region.
//! A surface does not position itself against the window, and it does not
//! measure another surface to avoid it.
//!
//! ```text
//! +--------------------------------------+-----------+
//! | TopBar (help bar ............. then network)     |
//! +--------------------------------------+-----------+
//! | LeftStack, StatusIcons (from top)    | RightMenus |
//! |                                      | (from top) |
//! |              Centre                  | RightMiddle|
//! |                                      | RightColumn|
//! | LowerLeft (from bottom)              | (from bot) |
//! +--------------------------------------+-----------+
//! ```
//!
//! `Window` covers the whole window, margins included. `StatusSlot` is the
//! column at the start of `StatusIcons` that the status icons follow.
//! `AboveChat` is a line
//! inside `LowerLeft`, on the top edge of the chat log. `OnChat` is the
//! corner of `LowerLeft` that covers the log. `OnWindows` starts where
//! `LeftStack` starts and covers its first window.

use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;

use crate::ui_style::{pt, space, ROOT_SIZE};

/// A region of the HUD grid.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HudRegion {
    /// The whole window without margins, for full-window surfaces such as the
    /// map.
    Window,
    /// Top row. The help bar fills it and the network panel ends it.
    TopBar,
    /// Left cell, from the top, under the windows: [`Self::StatusSlot`], then
    /// the status icons in the same row.
    StatusIcons,
    /// The column that starts [`Self::StatusIcons`]: the engaged HP, MP and
    /// TP panel, the objective box or the match scoreboard, from the top. It
    /// keeps its width while empty, so the status icons start at one place
    /// (docs/battlefield-time-limit-box-20261202.md).
    StatusSlot,
    /// Left cell, from the top: windows side by side in a row.
    LeftStack,
    /// The corner of [`Self::LeftStack`], outside its row. A surface here
    /// covers the first window and does not move it.
    OnWindows,
    /// Left cell, from the bottom: the chat log, then the compass and clock.
    LowerLeft,
    /// The top edge of the chat log. A window here stands on the log and
    /// covers the compass and clock, which keep their place above the log.
    AboveChat,
    /// The lower left corner over the chat log, outside its flow. A surface
    /// here draws on top of the log's lines.
    OnChat,
    /// Right column, from the top: command menus. A wide menu grows to the
    /// left.
    RightMenus,
    /// Right column, from the bottom: the target and party panels.
    RightColumn,
    /// Right column, centred on its height: the alliance windows.
    RightMiddle,
    /// Middle of the window: dialogs and prompts.
    Centre,
}

impl HudRegion {
    pub const ALL: [Self; 13] = [
        Self::Window,
        Self::TopBar,
        Self::StatusIcons,
        Self::StatusSlot,
        Self::LeftStack,
        Self::OnWindows,
        Self::LowerLeft,
        Self::AboveChat,
        Self::OnChat,
        Self::RightMenus,
        Self::RightColumn,
        Self::RightMiddle,
        Self::Centre,
    ];

    /// Order of the engaged vitals panel in [`Self::StatusSlot`], at its top.
    pub const VITALS_ORDER: i8 = -2;
    /// Order of the objective column (the s2c 0x075 time-limit box and
    /// progress rows) in [`Self::StatusSlot`]: below the engaged vitals.
    pub const OBJECTIVE_ORDER: i8 = -1;
    /// Order of the Ballista and Brenner scoreboard in [`Self::StatusSlot`].
    /// A match zone has no 0x075 objective, so the two never share the slot.
    pub const CONFLICT_ORDER: i8 = -1;
    /// Order of the chat log in [`Self::LowerLeft`].
    pub const CHAT_ORDER: i8 = 0;
    /// Order of the surfaces above [`Self::AboveChat`] in [`Self::LowerLeft`].
    pub const OVER_CHAT_ORDER: i8 = 2;

    /// The region that holds this region, when it is not the grid.
    const fn parent(self) -> Option<Self> {
        match self {
            Self::AboveChat | Self::OnChat => Some(Self::LowerLeft),
            Self::StatusSlot => Some(Self::StatusIcons),
            _ => None,
        }
    }

    /// The order of a nested region among the surfaces of its parent.
    const fn order_in_parent(self) -> i8 {
        match self {
            Self::StatusSlot => -1,
            _ => 1,
        }
    }

    fn node(self) -> Node {
        let cell = |row: i16, column: i16| Node {
            grid_row: GridPlacement::start(row),
            grid_column: GridPlacement::start(column),
            ..default()
        };
        match self {
            Self::Window => Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                right: Val::ZERO,
                top: Val::ZERO,
                bottom: Val::ZERO,
                ..default()
            },
            Self::TopBar => Node {
                grid_row: GridPlacement::start(1),
                grid_column: GridPlacement::start_span(1, 2),
                justify_content: JustifyContent::FlexEnd,
                column_gap: space::GUTTER.val(),
                ..default()
            },
            // No gap: the icons start at the slot's edge, as in the reference.
            Self::StatusIcons => Node {
                align_self: AlignSelf::Start,
                align_items: AlignItems::FlexStart,
                ..cell(2, 1)
            },
            Self::StatusSlot => Node {
                min_width: space::STATUS_SLOT_WIDTH.val(),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: space::GUTTER.val(),
                ..default()
            },
            Self::LeftStack | Self::OnWindows => Node {
                align_self: AlignSelf::Start,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.val(),
                ..cell(2, 1)
            },
            Self::LowerLeft => Node {
                align_self: AlignSelf::End,
                flex_direction: FlexDirection::ColumnReverse,
                align_items: AlignItems::FlexStart,
                ..cell(2, 1)
            },
            // A line without height: its surfaces end on it and rise above it.
            Self::AboveChat => Node {
                height: Val::ZERO,
                align_self: AlignSelf::Stretch,
                align_items: AlignItems::FlexEnd,
                column_gap: space::GUTTER.val(),
                ..default()
            },
            Self::OnChat => Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                bottom: Val::ZERO,
                align_items: AlignItems::FlexEnd,
                column_gap: space::GUTTER.val(),
                ..default()
            },
            Self::RightMenus => Node {
                align_self: AlignSelf::Start,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: space::GUTTER.val(),
                ..cell(2, 2)
            },
            Self::RightColumn => Node {
                align_self: AlignSelf::End,
                flex_direction: FlexDirection::Column,
                row_gap: space::PANEL_COLUMN_GAP.val(),
                ..cell(2, 2)
            },
            Self::RightMiddle => Node {
                align_self: AlignSelf::Center,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: space::GUTTER.val(),
                ..cell(2, 2)
            },
            Self::Centre => Node {
                grid_row: GridPlacement::start_span(1, 2),
                grid_column: GridPlacement::start_span(1, 2),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        }
    }
}

/// The region of a HUD surface and its place among the surfaces there.
///
/// Surfaces of one region follow ascending `order` along the region's main
/// axis; equal orders keep their spawn order. Without [`HudLayoutPlugin`] the
/// surface stays a root node.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudPlace {
    pub region: HudRegion,
    pub order: i8,
}

impl HudPlace {
    pub const fn at(region: HudRegion) -> Self {
        Self { region, order: 0 }
    }

    pub const fn order(mut self, order: i8) -> Self {
        self.order = order;
        self
    }
}

/// The root grid and its regions. These nodes are structure only: they draw
/// nothing, take no pointer input and stay visible when the HUD hides, so
/// that each surface keeps its own visibility.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct HudLayoutNode;

/// Spawns the grid in `schedule` and places surfaces each frame.
pub struct HudLayoutPlugin<L: ScheduleLabel + Clone> {
    schedule: L,
}

impl<L: ScheduleLabel + Clone> HudLayoutPlugin<L> {
    /// `schedule` spawns the grid; the host despawns `InGameEntity` roots.
    pub fn new(schedule: L) -> Self {
        Self { schedule }
    }
}

impl<L: ScheduleLabel + Clone> Plugin for HudLayoutPlugin<L> {
    fn build(&self, app: &mut App) {
        app.add_systems(self.schedule.clone(), spawn_hud_layout)
            .add_systems(
                Update,
                (
                    place_surfaces,
                    order_surfaces,
                    keep_above_chat_on_screen,
                    crate::row_budget::fit_row_budgets,
                    crate::row_budget::cut_budget_slots,
                )
                    .chain()
                    .in_set(HudLayoutSet),
            );
    }
}

/// Placement of surfaces into regions.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HudLayoutSet;

fn spawn_hud_layout(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            HudLayoutNode,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                top: Val::ZERO,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::Grid,
                grid_template_columns: vec![
                    GridTrack::flex(1.0),
                    GridTrack::rem(space::PANEL_WIDTH.rem()),
                ],
                grid_template_rows: vec![
                    GridTrack::rem(space::TOP_ROW.rem()),
                    GridTrack::flex(1.0),
                ],
                column_gap: space::GUTTER.val(),
                row_gap: space::GUTTER.val(),
                padding: UiRect {
                    left: space::MARGIN.val(),
                    right: space::PANEL_COLUMN_RIGHT.val(),
                    top: space::MARGIN.val(),
                    bottom: space::BOTTOM.val(),
                },
                ..default()
            },
        ))
        .with_children(|root| {
            for region in HudRegion::ALL.into_iter().filter(|r| r.parent().is_none()) {
                root.spawn((region, HudLayoutNode, Pickable::IGNORE, region.node()))
                    .with_children(|outer| {
                        for inner in HudRegion::ALL
                            .into_iter()
                            .filter(|r| r.parent() == Some(region))
                        {
                            outer.spawn((
                                inner,
                                HudLayoutNode,
                                Pickable::IGNORE,
                                inner.node(),
                                HudPlace::at(region).order(inner.order_in_parent()),
                            ));
                        }
                    });
            }
        });
}

/// Makes each root surface a child of its region, and moves a surface whose
/// place names another region. A surface under a parent that is not a region
/// stays there.
///
/// A root node orders itself among all roots with its own z index. The
/// surface keeps that order as a stacking root of its own, so placement
/// changes no draw order.
fn place_surfaces(
    mut commands: Commands,
    surfaces: Query<
        (Entity, &HudPlace, Has<GlobalZIndex>, Option<&ChildOf>),
        Or<(Without<ChildOf>, Changed<HudPlace>)>,
    >,
    regions: Query<(Entity, &HudRegion), With<HudLayoutNode>>,
) {
    for (surface, place, stacking_root, parent) in &surfaces {
        let Some((region, _)) = regions.iter().find(|(_, region)| **region == place.region) else {
            continue;
        };
        if parent
            .is_some_and(|parent| parent.parent() == region || !regions.contains(parent.parent()))
        {
            continue;
        }
        let mut surface = commands.entity(surface);
        surface.insert(ChildOf(region));
        if !stacking_root {
            surface.insert(GlobalZIndex(0));
        }
    }
}

fn order_surfaces(
    mut regions: Query<&mut Children, (With<HudRegion>, Changed<Children>)>,
    places: Query<&HudPlace>,
) {
    let order = |surface: &Entity| places.get(*surface).map_or(0, |place| place.order);
    for mut children in &mut regions {
        // A write marks the list changed, so an ordered list stays untouched.
        if !children.is_sorted_by_key(order) {
            children.sort_by_key(order);
        }
    }
}

/// Holds the surfaces on the log's top edge below the top margin. Where the log
/// leaves them no room, they keep that place and draw over its top rows, as the
/// reference choice box does
/// (docs/menu-weather-reference-check-implement-d433-w86-20261225.json).
///
/// It reads the last layout, so a new height settles one frame later.
fn keep_above_chat_on_screen(
    mut lines: Query<(&HudRegion, &mut Node, Option<&Children>), With<HudLayoutNode>>,
    surfaces: Query<
        (
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&Visibility>,
        ),
        Without<HudRegion>,
    >,
) {
    for (region, mut line, children) in &mut lines {
        if *region != HudRegion::AboveChat {
            continue;
        }
        let children = children.map_or(&[][..], |children| &children[..]);
        let highest = children
            .iter()
            .filter_map(|&child| surfaces.get(child).ok())
            .filter(|(node, computed, _, visibility)| {
                node.display != Display::None
                    && *visibility != Some(&Visibility::Hidden)
                    && !computed.is_empty()
            })
            .map(|(_, computed, transform, _)| {
                (transform.translation.y - computed.size().y / 2.0) * computed.inverse_scale_factor
            })
            .reduce(f32::min);
        let shift = match line.top {
            Val::Rem(rem) => rem * ROOT_SIZE,
            _ => 0.0,
        };
        let want = highest.map_or(0.0, |top| (shift + space::MARGIN.pt() - top).max(0.0));
        if (want - shift).abs() >= 0.5 {
            line.top = pt(want);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(HudLayoutPlugin::new(Startup));
        app
    }

    fn region(app: &mut App, wanted: HudRegion) -> Entity {
        let world = app.world_mut();
        world
            .query::<(Entity, &HudRegion)>()
            .iter(world)
            .find(|(_, region)| **region == wanted)
            .map(|(entity, _)| entity)
            .expect("region exists")
    }

    #[test]
    fn a_surface_becomes_a_child_of_its_region() {
        let mut app = app();
        let surface = app
            .world_mut()
            .spawn((Node::default(), HudPlace::at(HudRegion::LowerLeft)))
            .id();
        app.update();

        let lower_left = region(&mut app, HudRegion::LowerLeft);
        assert_eq!(
            app.world().get::<ChildOf>(surface).map(ChildOf::parent),
            Some(lower_left)
        );
        assert_eq!(
            app.world().get::<GlobalZIndex>(surface),
            Some(&GlobalZIndex(0)),
            "the surface keeps a root's z order"
        );
    }

    #[test]
    fn a_surface_keeps_its_own_global_z_index() {
        let mut app = app();
        let surface = app
            .world_mut()
            .spawn((
                Node::default(),
                GlobalZIndex(20),
                HudPlace::at(HudRegion::TopBar),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<GlobalZIndex>(surface),
            Some(&GlobalZIndex(20))
        );
    }

    #[test]
    fn surfaces_of_a_region_follow_their_order() {
        let mut app = app();
        let place = HudPlace::at(HudRegion::RightColumn);
        let last = app
            .world_mut()
            .spawn((Node::default(), place.order(2)))
            .id();
        let first = app.world_mut().spawn((Node::default(), place)).id();
        let middle_a = app
            .world_mut()
            .spawn((Node::default(), place.order(1)))
            .id();
        let middle_b = app
            .world_mut()
            .spawn((Node::default(), place.order(1)))
            .id();
        app.update();
        app.update();

        let column = region(&mut app, HudRegion::RightColumn);
        let children: Vec<Entity> = app
            .world()
            .get::<Children>(column)
            .expect("surfaces placed")
            .iter()
            .collect();
        assert_eq!(children, vec![first, middle_a, middle_b, last]);
    }

    #[test]
    fn an_ordered_region_is_not_written_again() {
        let mut app = app();
        app.world_mut()
            .spawn((Node::default(), HudPlace::at(HudRegion::RightColumn)));
        app.update();
        app.update();
        let column = region(&mut app, HudRegion::RightColumn);
        let before = app
            .world()
            .entity(column)
            .get_ref::<Children>()
            .expect("children")
            .last_changed();
        app.update();
        let after = app
            .world()
            .entity(column)
            .get_ref::<Children>()
            .expect("children")
            .last_changed();
        assert_eq!(before, after);
    }

    #[test]
    fn a_surface_moves_when_its_place_names_another_region() {
        let mut app = app();
        let surface = app
            .world_mut()
            .spawn((Node::default(), HudPlace::at(HudRegion::RightMenus)))
            .id();
        app.update();
        app.world_mut()
            .get_mut::<HudPlace>(surface)
            .expect("place")
            .region = HudRegion::LeftStack;
        app.update();
        let left_stack = region(&mut app, HudRegion::LeftStack);
        assert_eq!(
            app.world().get::<ChildOf>(surface).map(ChildOf::parent),
            Some(left_stack)
        );
    }

    #[test]
    fn a_surface_under_another_parent_stays_there() {
        let mut app = app();
        let parent = app.world_mut().spawn(Node::default()).id();
        let surface = app
            .world_mut()
            .spawn((
                Node::default(),
                HudPlace::at(HudRegion::Centre),
                ChildOf(parent),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<ChildOf>(surface).map(ChildOf::parent),
            Some(parent)
        );
    }

    #[test]
    fn a_surface_without_the_grid_stays_a_root() {
        let mut app = App::new();
        app.add_systems(Update, (place_surfaces, order_surfaces).chain());
        let surface = app
            .world_mut()
            .spawn((Node::default(), HudPlace::at(HudRegion::Centre)))
            .id();
        app.update();
        assert!(app.world().get::<ChildOf>(surface).is_none());
    }

    /// An app that runs the Bevy UI layout on a 1280 by 720 target without a
    /// window.
    fn laid_out_app(ui_scale: f32) -> App {
        use bevy::app::{HierarchyPropagatePlugin, PropagateSet, TaskPoolPlugin};
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        use bevy::ui::ui_surface::UiSurface;
        use bevy::ui::update::propagate_ui_target_cameras;
        use bevy::ui::{
            sync_font_size_to_em_size, ui_layout_system, ComputedUiRenderTargetInfo,
            ComputedUiTargetCamera,
        };

        let mut app = app();
        app.add_plugins(TaskPoolPlugin::default())
            .add_plugins(HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(
                PostUpdate,
            ))
            .add_plugins(HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(
                PostUpdate,
            ))
            .insert_resource(UiScale(ui_scale))
            .insert_resource(bevy::text::RemSize(crate::ui_style::ROOT_SIZE))
            .init_resource::<UiSurface>()
            .init_resource::<bevy::text::TextPipeline>()
            .init_resource::<bevy::text::FontCx>()
            .init_resource::<bevy::text::ScaleCx>()
            .add_systems(
                PostUpdate,
                (
                    ApplyDeferred,
                    propagate_ui_target_cameras,
                    sync_font_size_to_em_size,
                    ui_layout_system,
                )
                    .chain(),
            )
            .configure_sets(
                PostUpdate,
                (
                    PropagateSet::<ComputedUiTargetCamera>::default(),
                    PropagateSet::<ComputedUiRenderTargetInfo>::default(),
                )
                    .after(propagate_ui_target_cameras)
                    .before(ui_layout_system),
            );
        let size = UVec2::new(1280, 720);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: size,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: size,
                    ..default()
                }),
                ..default()
            },
        ));
        app
    }

    fn panel(app: &mut App, place: HudPlace, width: f32, height: f32) -> Entity {
        app.world_mut()
            .spawn((
                place,
                Node {
                    width: pt(width),
                    height: pt(height),
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .id()
    }

    /// The laid-out rectangle in target pixels.
    fn rect(app: &App, entity: Entity) -> Rect {
        let computed = app.world().get::<ComputedNode>(entity).expect("laid out");
        let transform = app
            .world()
            .get::<UiGlobalTransform>(entity)
            .expect("laid out");
        Rect::from_center_size(transform.translation, computed.size())
    }

    fn settle(app: &mut App) {
        for _ in 0..3 {
            app.update();
        }
    }

    #[test]
    fn the_regions_keep_the_grid_margins() {
        let mut app = laid_out_app(1.0);
        settle(&mut app);
        let top_bar = region(&mut app, HudRegion::TopBar);
        let right = region(&mut app, HudRegion::RightColumn);
        let lower_left = region(&mut app, HudRegion::LowerLeft);
        let window = region(&mut app, HudRegion::Window);

        let margin = space::MARGIN.pt();
        let top_bar = rect(&app, top_bar);
        assert_eq!(top_bar.min, Vec2::splat(margin));
        assert_eq!(
            top_bar.max,
            Vec2::new(1280.0 - margin, margin + space::TOP_ROW.pt())
        );
        let right = rect(&app, right);
        assert_eq!(
            right.max,
            Vec2::new(1280.0 - margin, 720.0 - space::BOTTOM.pt())
        );
        assert_eq!(right.width(), space::PANEL_WIDTH.pt());
        let lower_left = rect(&app, lower_left);
        assert_eq!(lower_left.min.x, margin);
        assert_eq!(lower_left.max.y, 720.0 - space::BOTTOM.pt());
        assert_eq!(
            lower_left.max.x,
            right.min.x - space::GUTTER.pt(),
            "the left cell stops one gutter short of the right column"
        );
        assert_eq!(rect(&app, window), Rect::new(0.0, 0.0, 1280.0, 720.0));
    }

    #[test]
    fn two_left_stack_windows_sit_side_by_side() {
        let mut app = laid_out_app(1.0);
        let place = HudPlace::at(HudRegion::LeftStack);
        let first = panel(&mut app, place, 200.0, 120.0);
        let second = panel(&mut app, place.order(1), 150.0, 80.0);
        settle(&mut app);

        let (first, second) = (rect(&app, first), rect(&app, second));
        let top = space::BELOW_TOP_ROW.pt();
        assert_eq!(first.min, Vec2::new(space::MARGIN.pt(), top));
        assert_eq!(second.min, Vec2::new(first.max.x + space::GUTTER.pt(), top));
        assert!(first.intersect(second).is_empty());
    }

    #[test]
    fn a_surface_on_the_windows_covers_the_first_one_and_does_not_move_it() {
        let mut app = laid_out_app(1.0);
        let window = panel(&mut app, HudPlace::at(HudRegion::LeftStack), 200.0, 120.0);
        settle(&mut app);
        let before = rect(&app, window);
        let bar = panel(&mut app, HudPlace::at(HudRegion::OnWindows), 128.0, 24.0);
        settle(&mut app);

        assert_eq!(rect(&app, window), before);
        assert_eq!(rect(&app, bar).min, before.min);
    }

    #[test]
    fn right_column_panels_stack_up_from_the_bottom() {
        let mut app = laid_out_app(1.0);
        let place = HudPlace::at(HudRegion::RightColumn);
        let party = panel(&mut app, place.order(1), 0.0, 40.0);
        let target = panel(&mut app, place, 0.0, 30.0);
        let menu = panel(&mut app, HudPlace::at(HudRegion::RightMenus), 300.0, 200.0);
        for entity in [party, target] {
            app.world_mut().get_mut::<Node>(entity).expect("node").width = Val::Auto;
        }
        settle(&mut app);

        let target_panel = target;
        let (party, target, menu) = (rect(&app, party), rect(&app, target), rect(&app, menu));
        let right = 1280.0 - space::PANEL_COLUMN_RIGHT.pt();
        assert_eq!(party.max, Vec2::new(right, 720.0 - space::BOTTOM.pt()));
        assert_eq!(
            party.width(),
            space::PANEL_WIDTH.pt(),
            "panels take the column width"
        );
        assert_eq!(target.max.y, party.min.y - space::PANEL_COLUMN_GAP.pt());
        assert_eq!(menu.max.x, right, "a wide menu grows to the left");
        assert_eq!(menu.min.y, space::BELOW_TOP_ROW.pt());

        // A hidden panel leaves no gap.
        let hidden = panel(&mut app, place.order(1), 0.0, 50.0);
        app.world_mut()
            .get_mut::<Node>(hidden)
            .expect("node")
            .display = Display::None;
        settle(&mut app);
        assert_eq!(
            rect(&app, target_panel).max.y,
            party.min.y - space::PANEL_COLUMN_GAP.pt()
        );
    }

    #[test]
    fn the_top_bar_gives_the_help_bar_the_room_before_the_network_panel() {
        let mut app = laid_out_app(1.0);
        let place = HudPlace::at(HudRegion::TopBar);
        let network = panel(&mut app, place.order(1), space::PANEL_WIDTH.pt(), 0.0);
        let help = app
            .world_mut()
            .spawn((
                place,
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
            ))
            .id();
        app.world_mut()
            .get_mut::<Node>(network)
            .expect("node")
            .height = Val::Auto;
        settle(&mut app);

        let (help_rect, network_rect) = (rect(&app, help), rect(&app, network));
        assert_eq!(help_rect.min, Vec2::splat(space::MARGIN.pt()));
        assert_eq!(help_rect.height(), space::TOP_ROW.pt());
        assert_eq!(network_rect.min.x, help_rect.max.x + space::GUTTER.pt());
        assert_eq!(network_rect.max.x, 1280.0 - space::PANEL_COLUMN_RIGHT.pt());

        // Without the help bar the network panel keeps its place.
        app.world_mut().get_mut::<Node>(help).expect("node").display = Display::None;
        settle(&mut app);
        assert_eq!(rect(&app, network), network_rect);
    }

    #[test]
    fn a_window_above_the_chat_stands_on_the_log_and_covers_the_tools() {
        let mut app = laid_out_app(1.0);
        let lower_left = HudPlace::at(HudRegion::LowerLeft);
        let chat = panel(
            &mut app,
            lower_left.order(HudRegion::CHAT_ORDER),
            600.0,
            100.0,
        );
        let tools = panel(
            &mut app,
            lower_left.order(HudRegion::OVER_CHAT_ORDER),
            80.0,
            60.0,
        );
        let window = panel(&mut app, HudPlace::at(HudRegion::AboveChat), 300.0, 90.0);
        settle(&mut app);

        let (chat, tools, window) = (rect(&app, chat), rect(&app, tools), rect(&app, window));
        assert_eq!(chat.max.y, 720.0 - space::BOTTOM.pt());
        assert_eq!(tools.max.y, chat.min.y, "the tools keep their place");
        assert_eq!(window.max.y, chat.min.y);
        assert_eq!(window.min.x, space::MARGIN.pt());
        assert!(!window.intersect(tools).is_empty());
    }

    #[test]
    fn a_window_over_a_tall_log_stays_below_the_top_margin() {
        let mut app = laid_out_app(1.0);
        let chat = panel(
            &mut app,
            HudPlace::at(HudRegion::LowerLeft).order(HudRegion::CHAT_ORDER),
            600.0,
            660.0,
        );
        let tools = panel(
            &mut app,
            HudPlace::at(HudRegion::LowerLeft).order(HudRegion::OVER_CHAT_ORDER),
            80.0,
            60.0,
        );
        let window = panel(&mut app, HudPlace::at(HudRegion::AboveChat), 300.0, 90.0);
        settle(&mut app);

        let (log, raised) = (rect(&app, chat), rect(&app, window));
        assert_eq!(
            log.max.y,
            720.0 - space::BOTTOM.pt(),
            "the log keeps its place"
        );
        assert_eq!(
            rect(&app, tools).max.y,
            log.min.y,
            "the tools ride its top edge"
        );
        assert_eq!(raised.min.y, space::MARGIN.pt());
        assert!(!raised.intersect(log).is_empty(), "it covers the top rows");

        app.world_mut().get_mut::<Node>(chat).expect("node").height = pt(100.0);
        settle(&mut app);
        assert_eq!(rect(&app, window).max.y, rect(&app, chat).min.y);
    }

    #[test]
    fn a_surface_on_the_chat_ends_on_the_logs_bottom_edge() {
        let mut app = laid_out_app(1.0);
        let chat = panel(
            &mut app,
            HudPlace::at(HudRegion::LowerLeft).order(HudRegion::CHAT_ORDER),
            600.0,
            100.0,
        );
        let card = panel(&mut app, HudPlace::at(HudRegion::OnChat), 300.0, 60.0);
        settle(&mut app);

        let (chat, card) = (rect(&app, chat), rect(&app, card));
        assert_eq!(chat.max.y, 720.0 - space::BOTTOM.pt());
        assert_eq!(card.max.y, chat.max.y);
        assert_eq!(card.min.x, chat.min.x);
    }

    #[test]
    fn the_status_row_starts_at_one_place_with_or_without_the_slot_surfaces() {
        const ICON: f32 = 24.0;
        for scale in [1.0, 1.5] {
            let mut app = laid_out_app(scale);
            let row = app
                .world_mut()
                .spawn((
                    HudPlace::at(HudRegion::StatusIcons),
                    Node {
                        width: pt(2.0 * ICON),
                        flex_wrap: FlexWrap::Wrap,
                        ..default()
                    },
                ))
                .id();
            let icons: Vec<Entity> = (0..3)
                .map(|_| {
                    app.world_mut()
                        .spawn((
                            ChildOf(row),
                            Node {
                                width: pt(ICON),
                                height: pt(ICON),
                                ..default()
                            },
                        ))
                        .id()
                })
                .collect();
            settle(&mut app);
            let start = (space::MARGIN.pt() + space::STATUS_SLOT_WIDTH.pt()) * scale;
            let empty = rect(&app, row);
            assert_eq!(empty.min.x, start);

            let slot = HudPlace::at(HudRegion::StatusSlot);
            let gauge = panel(
                &mut app,
                slot.order(HudRegion::VITALS_ORDER),
                space::STATUS_SLOT_WIDTH.pt(),
                40.0,
            );
            let objective = panel(
                &mut app,
                slot.order(HudRegion::OBJECTIVE_ORDER),
                space::STATUS_SLOT_WIDTH.pt(),
                24.0,
            );
            settle(&mut app);
            assert_eq!(rect(&app, row), empty);
            assert_eq!(rect(&app, gauge).min.x, space::MARGIN.pt() * scale);
            assert!(rect(&app, objective).min.y >= rect(&app, gauge).max.y);
            assert_eq!(rect(&app, icons[2]).min.x, start, "the second row");
            assert!(rect(&app, icons[2]).min.y >= rect(&app, icons[0]).max.y);
        }
    }

    #[test]
    fn ui_scale_scales_the_grid() {
        let mut app = laid_out_app(1.5);
        let panel = panel(&mut app, HudPlace::at(HudRegion::LeftStack), 100.0, 40.0);
        settle(&mut app);
        let rect = rect(&app, panel);
        // Layout rounds to whole target pixels.
        let wanted = Vec2::new(space::MARGIN.pt(), space::BELOW_TOP_ROW.pt()) * 1.5;
        assert!((rect.min - wanted).abs().max_element() <= 0.5, "{rect:?}");
        assert_eq!(rect.size(), Vec2::new(150.0, 60.0));
    }

    #[test]
    fn every_region_is_a_child_of_one_grid() {
        let mut app = app();
        app.update();
        let world = app.world_mut();
        let parents: std::collections::HashSet<Entity> = world
            .query::<(&HudRegion, &ChildOf)>()
            .iter(world)
            .filter(|(region, _)| region.parent().is_none())
            .map(|(_, parent)| parent.parent())
            .collect();
        assert_eq!(parents.len(), 1);
        assert_eq!(
            world.query::<&HudRegion>().iter(world).count(),
            HudRegion::ALL.len()
        );
        let root = *parents.iter().next().expect("one grid");
        assert_eq!(
            world.get::<Node>(root).map(|node| node.display),
            Some(Display::Grid)
        );
    }
}

//! The Window Effect: windows open and close as an empty frame that grows
//! from, and shrinks to, their centre.
//!
//! [`WindowEffectPlugin`] is the one owner of transition state. It watches
//! every menu window body (a panel whose
//! [`PanelChrome`](crate::hud::chrome::PanelChrome) is a menu kind) and every
//! panel marked [`WindowEffectSurface`], such as the Target frame.
//!
//! Opening: while [`WindowPattern::effect`] is on, the window itself is held
//! at a vanishing scale, so none of its content shows. An [`EffectGhost`]
//! draws the chrome in its place. The ghost grows with a larger fading echo
//! for [`GROW_FRAMES`] frames, then an oversized panel expands for the
//! remaining frames. After [`EFFECT_FRAMES`] frames the ghost goes and the
//! window appears at its final size with its content.
//!
//! Closing: the owner hides the window at once. The plugin plays the open in
//! reverse on a ghost at the window's last rectangle. A window that closes
//! while opening never reverses from its progress; the close always plays in
//! full. Effect off draws neither phase.
//!
//! A window is its [`WindowIdentity`], not its entity: an owner that rebuilds
//! a window on a cursor move or a data update gives the old and new entity the
//! same identity, and no transition plays. [`WindowCovered`] holds a window
//! open while another takes its place, and [`WindowCut`] closes one with no
//! effect.
//!
//! Frames, not seconds: the reference counts game frames (12, about 400 ms at
//! its 29 fps). Kuluu steps at a fixed [`FRAME_SECONDS`] on the real clock, so
//! the duration is the reference's whatever the render rate.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use kuluu_render_ui::menu_nav::MenuRoute;

use crate::hud::chrome::PanelChrome;
use crate::hud::style::{Length, WINDOW_Z};
use crate::hud::window_pattern::{ChromeShape, WindowPattern};
use kuluu_render_core::components::InGameEntity;

/// One step of the effect: 1/30 s, near the reference's 34.2 ms frame.
pub const FRAME_SECONDS: f32 = 1.0 / 30.0;
/// Frames from the first drawn frame to the window with content.
pub const EFFECT_FRAMES: u32 = 12;
/// Frames of the growing panel before the oversized panel.
pub const GROW_FRAMES: u32 = 9;
/// Scale held on a window while its ghost stands in for it. Exactly zero
/// would make the pointer inverse singular.
const HIDDEN_SCALE: f32 = 1.0e-4;
/// Ghost scale of the first grow frame.
const START_SCALE: f32 = 0.12;
/// Ghost scale at the last grow frame.
const GROW_END_SCALE: f32 = 0.92;
/// Oversized panel scales, one per frame after the grow frames.
const OVERSIZE: [f32; 3] = [1.10, 1.17, 1.25];
/// How many frames ahead of the panel the echo is.
const ECHO_LEAD: u32 = 3;
const ECHO_ALPHA: f32 = 0.4;
/// The chrome's 1 px border, and the echo's reach over it.
const EDGE: Val = Length::points(1.0).val();
const OUTSET: Val = Length::points(-1.0).val();

/// A measured logical length as a layout value.
fn px(value: f32) -> Val {
    Length::points(value).val()
}

/// Names a window across a rebuild of its entity. Each owner that despawns and
/// respawns a window while it stays open sets this. No two live windows may
/// share one.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowIdentity {
    window: &'static str,
    route: Option<MenuRoute>,
    instance: u64,
}

impl WindowIdentity {
    /// A window of which only one is ever shown.
    pub const fn new(window: &'static str) -> Self {
        Self::numbered(window, 0)
    }

    /// One of several windows of a kind; a different number is a different
    /// window, which closes and opens.
    pub const fn numbered(window: &'static str, instance: u64) -> Self {
        Self {
            window,
            route: None,
            instance,
        }
    }

    /// The window of one menu page.
    pub const fn page(window: &'static str, route: MenuRoute, page: u64) -> Self {
        Self {
            window,
            route: Some(route),
            instance: page,
        }
    }
}

/// Holds a window open while another takes its place. The owner removes the
/// window's entity and spawns this alone; the window that later returns with
/// the identity shows with no transition.
#[derive(Component)]
pub struct WindowCovered(pub WindowIdentity);

/// Closes the window of this identity with no effect. The owner spawns it in the
/// update that removes the window; it lasts that update.
#[derive(Component)]
pub struct WindowCut(pub WindowIdentity);

/// Opts a panel that has no menu chrome, such as the Target frame, into the
/// effect.
#[derive(Component)]
pub struct WindowEffectSurface;

/// The chrome-only stand-in drawn while a window opens or closes.
#[derive(Component)]
pub struct EffectGhost {
    /// The window an open ghost stands in for; a close ghost has none.
    owner: Option<Entity>,
    elapsed: f32,
    /// The window rectangle in logical pixels, last seen.
    rect: Rect,
}

/// The fading larger copy that leads the ghost panel.
#[derive(Component)]
struct EffectEcho;

/// What the plugin knows of one window that is shown.
struct Tracked {
    rect: Rect,
    plain: bool,
    /// The open ghost, while the window is held back.
    opening: Option<Entity>,
    identity: Option<WindowIdentity>,
    /// Its entity is gone and a [`WindowCovered`] stands for it.
    covered: bool,
}

/// Marks a window that the open transition still holds back, so none of its content shows. It goes
/// in the update that shows the content.
#[derive(Component)]
pub struct WindowHeldBack;

/// The systems that own [`WindowHeldBack`], in `PostUpdate` before the UI layout.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WindowEffectSet;

#[derive(Resource, Default)]
struct Transitions {
    windows: HashMap<Entity, Tracked>,
}

impl Transitions {
    /// Removes the state of a window of this identity whose entity is gone.
    fn take_replaced(
        &mut self,
        identity: WindowIdentity,
        present: &HashSet<Entity>,
    ) -> Option<Tracked> {
        let old = self.windows.iter().find_map(|(entity, tracked)| {
            (tracked.identity == Some(identity) && !present.contains(entity)).then_some(*entity)
        })?;
        let mut tracked = self.windows.remove(&old)?;
        tracked.covered = false;
        Some(tracked)
    }
}

pub struct WindowEffectPlugin;

impl Plugin for WindowEffectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowPattern>()
            .init_resource::<Transitions>()
            .add_systems(
                PostUpdate,
                (track_windows, advance_ghosts)
                    .chain()
                    .in_set(WindowEffectSet)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

/// The ghost panel scale at `frame` of the open (0 is the first frame).
pub fn panel_scale(frame: u32) -> f32 {
    if frame < GROW_FRAMES {
        let t = frame as f32 / (GROW_FRAMES - 1) as f32;
        START_SCALE + (GROW_END_SCALE - START_SCALE) * (1.0 - (1.0 - t) * (1.0 - t))
    } else {
        OVERSIZE[(frame - GROW_FRAMES).min(OVERSIZE.len() as u32 - 1) as usize]
    }
}

/// Echo opacity at `frame`: it fades through the grow and is gone for the
/// oversized frames.
fn echo_alpha(frame: u32) -> f32 {
    if frame >= GROW_FRAMES {
        return 0.0;
    }
    ECHO_ALPHA * (1.0 - frame as f32 / GROW_FRAMES as f32)
}

fn is_shown(node: &Node, visibility: &Visibility) -> bool {
    node.display != Display::None && *visibility != Visibility::Hidden
}

/// Whether an ancestor hides the node: a menu root toggles `Display` on a
/// wrapper while the chrome-bearing pane inside keeps its own.
fn hidden_by_ancestor(entity: Entity, nodes: &Query<(&Node, Option<&ChildOf>)>) -> bool {
    let mut current = entity;
    while let Ok((_, parent)) = nodes.get(current) {
        let Some(parent) = parent else {
            return false;
        };
        current = parent.parent();
        if nodes
            .get(current)
            .is_ok_and(|(node, _)| node.display == Display::None)
        {
            return true;
        }
    }
    false
}

fn logical_rect(node: Option<&ComputedNode>, at: Option<&UiGlobalTransform>) -> Rect {
    let (Some(node), Some(at)) = (node, at) else {
        return Rect::default();
    };
    let inverse = node.inverse_scale_factor();
    Rect::from_center_size(at.translation * inverse, node.size() * inverse)
}

fn spawn_ghost(
    commands: &mut Commands,
    pattern: &WindowPattern,
    plain: bool,
    rect: Rect,
    owner: Option<Entity>,
) -> Entity {
    let chrome = if plain {
        PanelChrome::PLAIN
    } else {
        PanelChrome::MENU
    };
    let echo_fill = pattern
        .kind
        .fill_stops(ChromeShape::Plain)
        .last()
        .map(|&(color, _)| color)
        .unwrap_or(Color::WHITE);
    commands
        .spawn((
            InGameEntity,
            EffectGhost {
                owner,
                elapsed: 0.0,
                rect,
            },
            chrome,
            Pickable::IGNORE,
            GlobalZIndex(WINDOW_Z + 10),
            Node {
                position_type: PositionType::Absolute,
                border: UiRect::all(EDGE),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
        ))
        .with_children(|ghost| {
            ghost.spawn((
                EffectEcho,
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: OUTSET,
                    right: OUTSET,
                    top: OUTSET,
                    bottom: OUTSET,
                    border: UiRect::all(EDGE),
                    ..default()
                },
                BackgroundColor(echo_fill.with_alpha(0.0)),
                BorderColor::all(Color::NONE),
            ));
        })
        .id()
}

type Surfaces<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static PanelChrome,
        &'static Node,
        &'static Visibility,
        Option<&'static ComputedNode>,
        Option<&'static UiGlobalTransform>,
        Option<&'static WindowEffectSurface>,
        Option<&'static WindowIdentity>,
        &'static mut UiTransform,
    ),
    Without<EffectGhost>,
>;

/// Follows which windows are shown. A window that appears is held back and
/// given an open ghost; one that is hidden or removed gets a close ghost. A
/// rebuilt window takes over the state of the entity it replaces.
fn track_windows(
    mut commands: Commands,
    pattern: Option<Res<WindowPattern>>,
    mut transitions: ResMut<Transitions>,
    mut surfaces: Surfaces,
    nodes: Query<(&Node, Option<&ChildOf>)>,
    covers: Query<&WindowCovered>,
    cuts: Query<(Entity, &WindowCut)>,
    mut ghosts: Query<&mut EffectGhost>,
) {
    let pattern = pattern.map(|p| *p).unwrap_or_default();
    let present: HashSet<Entity> = surfaces
        .iter()
        .filter(|(_, chrome, .., surface, _, _)| chrome.is_menu_window() || surface.is_some())
        .map(|(entity, ..)| entity)
        .collect();
    for (entity, chrome, node, visibility, computed, at, _, identity, mut transform) in
        &mut surfaces
    {
        if !present.contains(&entity) {
            continue;
        }
        let plain = !chrome.is_menu_window();
        let rect = logical_rect(computed, at);
        if is_shown(node, visibility) && !hidden_by_ancestor(entity, &nodes) {
            if let Some(tracked) = transitions.windows.get_mut(&entity) {
                if rect.size().x > 0.0 {
                    tracked.rect = rect;
                }
                continue;
            }
            if let Some(tracked) =
                identity.and_then(|identity| transitions.take_replaced(*identity, &present))
            {
                if let Some(open) = tracked.opening {
                    if let Ok(mut ghost) = ghosts.get_mut(open) {
                        ghost.owner = Some(entity);
                    }
                    transform.scale = Vec2::splat(HIDDEN_SCALE);
                    commands.entity(entity).try_insert(WindowHeldBack);
                }
                transitions.windows.insert(entity, tracked);
                continue;
            }
            let opening = pattern.effect.then(|| {
                transform.scale = Vec2::splat(HIDDEN_SCALE);
                commands.entity(entity).try_insert(WindowHeldBack);
                spawn_ghost(&mut commands, &pattern, plain, rect, Some(entity))
            });
            transitions.windows.insert(
                entity,
                Tracked {
                    rect,
                    plain,
                    opening,
                    identity: identity.copied(),
                    covered: false,
                },
            );
        } else if let Some(tracked) = transitions.windows.remove(&entity) {
            transform.scale = Vec2::ONE;
            commands.entity(entity).try_remove::<WindowHeldBack>();
            start_close(&mut commands, &pattern, tracked);
        }
    }
    let gone: Vec<Entity> = transitions
        .windows
        .keys()
        .filter(|e| !present.contains(*e))
        .copied()
        .collect();
    for entity in gone {
        let Some(mut tracked) = transitions.windows.remove(&entity) else {
            continue;
        };
        if cuts.iter().any(|(_, cut)| tracked.identity == Some(cut.0)) {
            if let Some(open) = tracked.opening {
                commands.entity(open).despawn();
            }
        } else if covers.iter().any(|cover| tracked.identity == Some(cover.0)) {
            if let Some(open) = tracked.opening.take() {
                commands.entity(open).despawn();
            }
            tracked.covered = true;
            transitions.windows.insert(entity, tracked);
        } else if !tracked.covered {
            start_close(&mut commands, &pattern, tracked);
        }
    }
    for (entity, _) in &cuts {
        commands.entity(entity).despawn();
    }
}

/// Drops any open ghost and plays the close in full.
fn start_close(commands: &mut Commands, pattern: &WindowPattern, tracked: Tracked) {
    if let Some(open) = tracked.opening {
        commands.entity(open).despawn();
    }
    if pattern.effect && tracked.rect.size().x > 0.0 {
        spawn_ghost(commands, pattern, tracked.plain, tracked.rect, None);
    }
}

type Ghosts<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut EffectGhost,
        &'static mut Node,
        &'static mut UiTransform,
        &'static Children,
    ),
    Without<EffectEcho>,
>;

type Echoes<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut UiTransform,
        &'static mut BackgroundColor,
        &'static mut BorderColor,
    ),
    (With<EffectEcho>, Without<EffectGhost>),
>;

/// Steps every ghost and poses it. An open ghost that completes hands the
/// window back at full scale with its content.
fn advance_ghosts(
    mut commands: Commands,
    time: Res<Time<Real>>,
    pattern: Option<Res<WindowPattern>>,
    mut transitions: ResMut<Transitions>,
    mut ghosts: Ghosts,
    mut echoes: Echoes,
    mut owners: Query<&mut UiTransform, (Without<EffectGhost>, Without<EffectEcho>)>,
) {
    let effect = pattern.map(|p| p.effect).unwrap_or(true);
    for (entity, mut ghost, mut node, mut transform, children) in &mut ghosts {
        let step = (ghost.elapsed / FRAME_SECONDS + 1.0e-3) as u32;
        ghost.elapsed += time.delta_secs();
        if let Some(owner) = ghost.owner {
            if let Some(tracked) = transitions.windows.get_mut(&owner) {
                if tracked.rect.size().x > 0.0 {
                    ghost.rect = tracked.rect;
                }
                if step >= EFFECT_FRAMES || !effect {
                    tracked.opening = None;
                    commands.entity(entity).despawn();
                    if let Ok(mut window) = owners.get_mut(owner) {
                        window.scale = Vec2::ONE;
                    }
                    commands.entity(owner).try_remove::<WindowHeldBack>();
                    continue;
                }
            } else {
                commands.entity(entity).despawn();
                continue;
            }
        } else if step >= EFFECT_FRAMES {
            commands.entity(entity).despawn();
            continue;
        }
        // The close is the open run backwards.
        let frame = if ghost.owner.is_some() {
            step
        } else {
            EFFECT_FRAMES - 1 - step
        };
        let scale = panel_scale(frame);
        let rect = ghost.rect;
        let empty = rect.size().x <= 0.0;
        node.display = if empty { Display::None } else { Display::Flex };
        let top_left = rect.min;
        node.left = px(top_left.x);
        node.top = px(top_left.y);
        node.width = px(rect.size().x);
        node.height = px(rect.size().y);
        transform.scale = Vec2::splat(scale);
        let alpha = echo_alpha(frame);
        let echo_scale = panel_scale((frame + ECHO_LEAD).min(EFFECT_FRAMES - 1)) / scale;
        for child in children.iter() {
            if let Ok((mut echo_transform, mut echo_fill, mut echo_border)) = echoes.get_mut(child)
            {
                echo_transform.scale = Vec2::splat(echo_scale.max(1.0));
                echo_fill.0 = echo_fill.0.with_alpha(alpha * 0.5);
                *echo_border = BorderColor::all(Color::WHITE.with_alpha(alpha));
            }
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
            .init_resource::<Transitions>()
            .insert_resource(WindowPattern {
                effect,
                ..default()
            })
            .add_systems(Update, (track_windows, advance_ghosts).chain());
        app
    }

    /// A menu window with a measured rectangle, so closing has a place to draw.
    fn window(app: &mut App) -> Entity {
        app.world_mut()
            .spawn((
                menu_frame(),
                ComputedNode {
                    size: Vec2::new(200.0, 100.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                    300.0, 200.0,
                ))),
            ))
            .id()
    }

    /// One game frame of the effect.
    fn tick(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f32(FRAME_SECONDS));
        app.update();
    }

    fn scale(app: &App, window: Entity) -> f32 {
        app.world().get::<UiTransform>(window).unwrap().scale.x
    }

    /// Each ghost as (is an open ghost, scale).
    fn ghosts(app: &mut App) -> Vec<(bool, f32)> {
        let mut query = app.world_mut().query::<(&EffectGhost, &UiTransform)>();
        query
            .iter(app.world())
            .map(|(g, t)| (g.owner.is_some(), t.scale.x))
            .collect()
    }

    fn set_display(app: &mut App, window: Entity, display: Display) {
        app.world_mut().get_mut::<Node>(window).unwrap().display = display;
    }

    #[test]
    fn a_hidden_ancestor_closes_the_window_and_showing_it_reopens() {
        let mut app = app(true);
        let window = window(&mut app);
        let root = app
            .world_mut()
            .spawn(Node {
                display: Display::None,
                ..default()
            })
            .id();
        app.world_mut().entity_mut(root).add_child(window);
        tick(&mut app);
        assert!(ghosts(&mut app).is_empty());
        set_display(&mut app, root, Display::Flex);
        tick(&mut app);
        assert!(scale(&app, window) < 0.01);
        assert_eq!(ghosts(&mut app).len(), 1);
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        assert_eq!(scale(&app, window), 1.0);
        set_display(&mut app, root, Display::None);
        tick(&mut app);
        let close = ghosts(&mut app);
        assert_eq!(close.len(), 1);
        assert!(!close[0].0);
    }

    #[test]
    fn content_stays_hidden_until_the_final_frame() {
        let mut app = app(true);
        let window = window(&mut app);
        for frame in 0..EFFECT_FRAMES {
            tick(&mut app);
            assert!(scale(&app, window) < 0.01, "content shown at frame {frame}");
            assert!(app.world().get::<WindowHeldBack>(window).is_some());
            let open = ghosts(&mut app);
            assert_eq!(open.len(), 1, "frame {frame}");
            assert_eq!(open[0].1, panel_scale(frame), "frame {frame}");
        }
        tick(&mut app);
        assert_eq!(scale(&app, window), 1.0);
        assert!(app.world().get::<WindowHeldBack>(window).is_none());
        assert!(ghosts(&mut app).is_empty());
    }

    #[test]
    fn a_window_closed_during_its_open_is_no_longer_held_back() {
        let mut app = app(true);
        let window = window(&mut app);
        tick(&mut app);
        assert!(app.world().get::<WindowHeldBack>(window).is_some());
        set_display(&mut app, window, Display::None);
        tick(&mut app);
        assert!(app.world().get::<WindowHeldBack>(window).is_none());
    }

    #[test]
    fn the_open_grows_then_oversizes() {
        let grow: Vec<f32> = (0..GROW_FRAMES).map(panel_scale).collect();
        assert!(grow.windows(2).all(|w| w[1] > w[0]));
        assert!(grow[0] < 0.2 && grow[GROW_FRAMES as usize - 1] < 1.0);
        let over: Vec<f32> = (GROW_FRAMES..EFFECT_FRAMES).map(panel_scale).collect();
        assert!(over.windows(2).all(|w| w[1] > w[0]));
        assert!(over[0] > 1.05 && over[2] <= 1.3);
    }

    #[test]
    fn the_open_lasts_about_400_ms_at_any_render_rate() {
        for fps in [30.0f32, 60.0, 144.0] {
            let mut app = app(true);
            let window = window(&mut app);
            let mut seconds = 0.0;
            loop {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_secs_f32(1.0 / fps));
                app.update();
                if scale(&app, window) == 1.0 || seconds > 1.0 {
                    break;
                }
                seconds += 1.0 / fps;
            }
            assert!((seconds - 0.4).abs() < 0.07, "{fps} fps: {seconds}");
        }
    }

    #[test]
    fn closing_plays_the_open_in_reverse_after_the_window_hides() {
        let mut app = app(true);
        let window = window(&mut app);
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        set_display(&mut app, window, Display::None);
        let mut seen = Vec::new();
        for _ in 0..EFFECT_FRAMES {
            tick(&mut app);
            let close = ghosts(&mut app);
            assert_eq!(close.len(), 1);
            assert!(!close[0].0);
            seen.push(close[0].1);
        }
        let expected: Vec<f32> = (0..EFFECT_FRAMES).rev().map(panel_scale).collect();
        assert_eq!(seen, expected);
        tick(&mut app);
        assert!(ghosts(&mut app).is_empty());
    }

    #[test]
    fn an_interrupted_open_cancels_and_plays_a_full_close() {
        let mut app = app(true);
        let window = window(&mut app);
        for _ in 0..5 {
            tick(&mut app);
        }
        set_display(&mut app, window, Display::None);
        let mut seen = Vec::new();
        for _ in 0..EFFECT_FRAMES {
            tick(&mut app);
            let close = ghosts(&mut app);
            assert_eq!(close.len(), 1, "one transition owner per window");
            assert!(!close[0].0, "the open ghost is gone");
            seen.push(close[0].1);
        }
        assert_eq!(seen[0], panel_scale(EFFECT_FRAMES - 1));
        assert_eq!(
            scale(&app, window),
            1.0,
            "no stale hold on the hidden window"
        );
        tick(&mut app);
        assert!(ghosts(&mut app).is_empty());
    }

    #[test]
    fn reopening_during_a_close_restarts_the_open() {
        let mut app = app(true);
        let window = window(&mut app);
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        set_display(&mut app, window, Display::None);
        for _ in 0..3 {
            tick(&mut app);
        }
        set_display(&mut app, window, Display::Flex);
        tick(&mut app);
        assert!(scale(&app, window) < 0.01);
    }

    #[test]
    fn removing_a_window_releases_its_state() {
        let mut app = app(true);
        let window = window(&mut app);
        for _ in 0..3 {
            tick(&mut app);
        }
        app.world_mut().despawn(window);
        tick(&mut app);
        assert!(app.world().resource::<Transitions>().windows.is_empty());
        // The close still plays, then nothing is left.
        assert_eq!(ghosts(&mut app).len(), 1);
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        assert!(ghosts(&mut app).is_empty());
    }

    const LIST: WindowIdentity = WindowIdentity::new("list");

    /// A window as a list presenter rebuilds it: a new entity of one identity.
    fn rebuild(app: &mut App, old: Entity) -> Entity {
        app.world_mut().despawn(old);
        let fresh = window(app);
        app.world_mut().entity_mut(fresh).insert(LIST);
        fresh
    }

    fn open_list(app: &mut App) -> Entity {
        let list = window(app);
        app.world_mut().entity_mut(list).insert(LIST);
        for _ in 0..=EFFECT_FRAMES {
            tick(app);
        }
        list
    }

    #[test]
    fn a_rebuilt_window_plays_no_effect() {
        let mut app = app(true);
        let mut list = open_list(&mut app);
        // A cursor move, then a data update.
        for _ in 0..2 {
            list = rebuild(&mut app, list);
            tick(&mut app);
            assert_eq!(scale(&app, list), 1.0);
            assert!(ghosts(&mut app).is_empty());
            assert!(app.world().get::<WindowHeldBack>(list).is_none());
        }
        app.world_mut().despawn(list);
        tick(&mut app);
        let close = ghosts(&mut app);
        assert_eq!(close.len(), 1);
        assert!(!close[0].0);
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        let again = window(&mut app);
        app.world_mut().entity_mut(again).insert(LIST);
        tick(&mut app);
        assert!(scale(&app, again) < 0.01, "a real reopen plays the effect");
    }

    #[test]
    fn a_window_rebuilt_during_its_open_keeps_the_same_transition() {
        let mut app = app(true);
        let list = window(&mut app);
        app.world_mut().entity_mut(list).insert(LIST);
        for _ in 0..4 {
            tick(&mut app);
        }
        let fresh = rebuild(&mut app, list);
        tick(&mut app);
        let open = ghosts(&mut app);
        assert_eq!(open, vec![(true, panel_scale(4))]);
        assert!(scale(&app, fresh) < 0.01);
        for _ in 4..EFFECT_FRAMES {
            tick(&mut app);
        }
        assert_eq!(scale(&app, fresh), 1.0);
        assert!(app.world().get::<WindowHeldBack>(fresh).is_none());
    }

    #[test]
    fn a_covered_window_returns_with_no_effect() {
        let mut app = app(true);
        let list = open_list(&mut app);
        app.world_mut().despawn(list);
        let cover = app.world_mut().spawn(WindowCovered(LIST)).id();
        for _ in 0..3 {
            tick(&mut app);
            assert!(ghosts(&mut app).is_empty());
        }
        app.world_mut().despawn(cover);
        let fresh = window(&mut app);
        app.world_mut().entity_mut(fresh).insert(LIST);
        tick(&mut app);
        assert_eq!(scale(&app, fresh), 1.0);
        assert!(ghosts(&mut app).is_empty());
    }

    #[test]
    fn a_window_that_closes_while_covered_plays_no_close() {
        let mut app = app(true);
        let list = open_list(&mut app);
        app.world_mut().despawn(list);
        let cover = app.world_mut().spawn(WindowCovered(LIST)).id();
        tick(&mut app);
        app.world_mut().despawn(cover);
        tick(&mut app);
        assert!(ghosts(&mut app).is_empty());
        assert!(app.world().resource::<Transitions>().windows.is_empty());
    }

    #[test]
    fn effect_off_shows_and_hides_in_one_frame() {
        let mut app = app(false);
        let window = window(&mut app);
        tick(&mut app);
        assert_eq!(scale(&app, window), 1.0);
        assert!(ghosts(&mut app).is_empty());
        set_display(&mut app, window, Display::None);
        tick(&mut app);
        assert!(ghosts(&mut app).is_empty());
    }

    #[test]
    fn turning_the_effect_off_mid_open_shows_the_window_at_once() {
        let mut app = app(true);
        let window = window(&mut app);
        for _ in 0..3 {
            tick(&mut app);
        }
        app.world_mut().resource_mut::<WindowPattern>().effect = false;
        tick(&mut app);
        assert_eq!(scale(&app, window), 1.0);
    }

    #[test]
    fn marked_panels_animate_and_other_hud_panels_do_not() {
        let mut app = app(true);
        let target = app
            .world_mut()
            .spawn((PanelChrome::PLAIN, Node::default(), WindowEffectSurface))
            .id();
        let hud = app
            .world_mut()
            .spawn((PanelChrome::PLAIN, Node::default()))
            .id();
        tick(&mut app);
        assert!(scale(&app, target) < 0.01);
        assert_eq!(scale(&app, hud), 1.0);
    }
}

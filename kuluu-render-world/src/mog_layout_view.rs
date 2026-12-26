//! The view of the Mog House room that the Layout row opens
//! (docs/mog-house-services-observations.json), in its top-down and tilted
//! forms (docs/mog-house-layout-view-paired-implement-d433-w9-20261225.json).
//!
//! While a Layout level of the Mog House menu is the snapshot's frame, this
//! module owns the operator camera's transform and hides the player's body.
//! The view eases from the pose it takes over, to the selection and between
//! views. The chase camera takes the transform back on the first frame without
//! such a level, which covers Back, Escape, a zone change and a disconnect.
//! Leaving the view in its own zone visit seats that camera behind the player
//! again (docs/mog-house-layout-leftovers-paired-implement-d433-w124-20261226.json).

use bevy::prelude::*;
use kuluu_snapshot::MogHouseMenuLevel;

use kuluu_render_core::components::IsSelf;
pub use kuluu_render_core::mog_view_state::{LayoutViewMode, MogLayoutView};
pub use kuluu_render_core::schedule_sets::MogLayoutCameraSet;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::{CameraMode, OperatorCamera};

/// The key the reference reads as the view key in the Layout, besides the
/// first-person toggle.
pub const LAYOUT_VIEW_KEY: KeyCode = KeyCode::KeyV;

// The pose values are those of `FFXiMain.dll` 30261102_0 VA 0x101D5650, in
// Bevy axes. The paired record confirmed the ground floor's.

/// Where the top-down eye heads, from the look target.
const TOP_DOWN_OFFSET: Vec3 = Vec3::new(0.0, 4.7, 0.1);
/// How far the top-down eye stays from its target, on the ground and second
/// floors (table 0x1037FC90).
const TOP_DOWN_DISTANCE: [f32; 2] = [7.0, 9.0];
/// How far over the floor, or over a furnishing, the view looks.
const LOOK_RISE: f32 = 0.3;
/// The height of the tilted views' eye above the room's floor on both floors.
const TILTED_EYE_HEIGHT: f32 = 4.5;
/// The share of the selection's offset east that the tilted eye keeps.
const TILTED_EYE_EAST_SHARE: f32 = 0.7;
/// How far south or north of the selection the tilted eye stands.
const TILTED_EYE_BACK: f32 = 4.0;
/// How far from the room centre the tilted eye may stand on its own side.
const TILTED_EYE_LIMIT: f32 = 5.2;

/// The vertical field of view of the Layout view, wider than the chase
/// camera's: a focal length of 250 in every view
/// (docs/mog-house-layout-view-paired-implement-d433-w9-20261225.json).
pub const LAYOUT_FOV_DEG: f32 = 75.0;

/// The floor centre of the observed room, the first floor of the San d'Oria
/// Mog House. Other rooms were not observed.
const ROOM_CENTRE: Vec3 = Vec3::ZERO;

/// The least distance along the taken-over camera's sight at which its look
/// target is placed.
const LEAST_OPENING_REACH: f32 = 1.0;

/// Shows the room while a Layout level is open.
pub struct MogLayoutViewPlugin;

impl Plugin for MogLayoutViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MogLayoutView>().add_systems(
            Update,
            (
                track_layout_view,
                place_layout_camera.in_set(MogLayoutCameraSet),
                seat_chase_camera_on_leaving,
                widen_layout_fov.after(crate::camera::apply_view_fov_system),
                hide_self_in_layout_view
                    .after(crate::camera::self_visibility_for_camera_mode_system),
            )
                .chain(),
        );
    }
}

fn track_layout_view(
    state: Res<SceneState>,
    mut zone: Local<Option<u64>>,
    mut view: ResMut<MogLayoutView>,
) {
    let generation = state.snapshot.zone_generation;
    if zone
        .replace(generation)
        .is_some_and(|old| old != generation)
    {
        view.mode = LayoutViewMode::default();
    }
    let active = state
        .snapshot
        .dialog
        .as_ref()
        .and_then(|dialog| dialog.mog_house_menu_level())
        .is_some_and(|level| level.is_layout_view());
    if view.active != active {
        view.active = active;
    }
}

/// Gives a press of the view key to the Layout. Returns whether `level` takes
/// the key, so the chase camera must not also read it. The object cursor and
/// the placement grid step the view while something is selected; the Layout's
/// menus leave it. The reference ignored the key under the furnishing menu; the
/// other menus were not observed, and the placement grid is a static reading.
pub fn take_view_key(
    level: Option<MogHouseMenuLevel>,
    has_selection: bool,
    view: &mut MogLayoutView,
) -> bool {
    let Some(level) = level.filter(|level| level.is_layout_view()) else {
        return false;
    };
    let steps = matches!(
        level,
        MogHouseMenuLevel::LayoutPlace | MogHouseMenuLevel::LayoutPlacing
    );
    if steps && has_selection {
        view.mode = view.mode.next();
    }
    true
}

/// A camera pose as the reference eases it: the eye and the point it looks at.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct LayoutPose {
    eye: Vec3,
    target: Vec3,
}

impl LayoutPose {
    fn transform(self) -> Transform {
        Transform::from_translation(self.eye).looking_at(self.target, Vec3::Y)
    }
}

/// What the view eases toward.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct LayoutGoal {
    pose: LayoutPose,
    /// The distance the eye is held at from the eased target, which only the
    /// top-down view does.
    distance: Option<f32>,
}

impl LayoutGoal {
    fn new(mode: LayoutViewMode, centre: Vec3, upper_floor: bool) -> Self {
        let at = ROOM_CENTRE + centre;
        // Bevy south is +Z.
        let side = match mode {
            LayoutViewMode::TopDown => {
                let target = Vec3::new(at.x, ROOM_CENTRE.y + LOOK_RISE, at.z);
                return Self {
                    pose: LayoutPose {
                        eye: target + TOP_DOWN_OFFSET,
                        target,
                    },
                    distance: Some(TOP_DOWN_DISTANCE[usize::from(upper_floor)]),
                };
            }
            LayoutViewMode::FromSouth => 1.0,
            LayoutViewMode::FromNorth => -1.0,
        };
        let back = (side * centre.z + TILTED_EYE_BACK).min(TILTED_EYE_LIMIT);
        Self {
            pose: LayoutPose {
                eye: ROOM_CENTRE
                    + Vec3::new(
                        TILTED_EYE_EAST_SHARE * centre.x,
                        TILTED_EYE_HEIGHT,
                        side * back,
                    ),
                target: at + Vec3::Y * LOOK_RISE,
            },
            distance: None,
        }
    }

    /// `from` moved toward this goal over `seconds`.
    fn step(self, from: LayoutPose, seconds: f32) -> LayoutPose {
        let target = eased(from.target, self.pose.target, seconds);
        let mut eye = eased(from.eye, self.pose.eye, seconds);
        if let Some(distance) = self.distance {
            let away = (eye - target)
                .try_normalize()
                .unwrap_or_else(|| TOP_DOWN_OFFSET.normalize());
            eye = target + away * distance;
        }
        LayoutPose { eye, target }
    }
}

/// The settled pose of `mode` for a selection at `centre`, an offset from the
/// room's floor centre.
pub fn layout_camera_pose(mode: LayoutViewMode, centre: Vec3, upper_floor: bool) -> Transform {
    let goal = LayoutGoal::new(mode, centre, upper_floor);
    goal.step(goal.pose, 0.0).transform()
}

/// The share of the remaining way the reference view moves toward its goal
/// each frame, at its [`REFERENCE_FPS`].
const EASE_PER_REFERENCE_FRAME: f32 = 0.3;
const REFERENCE_FPS: f32 = 30.0;
const REFERENCE_FRAME_SECONDS: f32 = 1.0 / REFERENCE_FPS;
/// Absorbs the rounding of summed frame times.
const FRAME_SLACK_SECONDS: f32 = 1e-5;

/// `from` moved toward `to` by the reference's ease over `seconds`, the same
/// path at any frame rate.
fn eased(from: Vec3, to: Vec3, seconds: f32) -> Vec3 {
    let left = (1.0 - EASE_PER_REFERENCE_FRAME).powf(seconds * REFERENCE_FPS);
    to + (from - to) * left
}

/// The running ease of an open view. Holding the top-down distance is not
/// linear, so the pose advances in whole reference frames and the time left
/// over is taken from the last of them.
#[derive(Debug, Clone, Copy)]
struct LayoutEase {
    goal: LayoutGoal,
    /// The pose at the last whole reference frame.
    frame: LayoutPose,
    shown: LayoutPose,
    /// Time since `frame`.
    over: f32,
}

impl LayoutEase {
    fn from_pose(pose: LayoutPose, goal: LayoutGoal) -> Self {
        Self {
            goal,
            frame: pose,
            shown: pose,
            over: 0.0,
        }
    }

    fn advance(&mut self, goal: LayoutGoal, seconds: f32) -> LayoutPose {
        if goal != self.goal {
            self.goal = goal;
            self.frame = self.shown;
            self.over = 0.0;
        }
        self.over += seconds;
        while self.over >= REFERENCE_FRAME_SECONDS - FRAME_SLACK_SECONDS {
            self.frame = goal.step(self.frame, REFERENCE_FRAME_SECONDS);
            self.over = (self.over - REFERENCE_FRAME_SECONDS).max(0.0);
        }
        self.shown = goal.step(self.frame, self.over);
        self.shown
    }
}

/// The pose of the camera the view takes over. A transform holds no look
/// target, so it is put on the line of sight where that line passes the player.
fn taken_over_pose(camera: &Transform, player: Option<Vec3>) -> LayoutPose {
    let eye = camera.translation;
    let sight: Vec3 = *camera.forward();
    let across = sight.xz();
    let reach = player
        .filter(|_| across.length_squared() > f32::EPSILON)
        .map(|player| (player - eye).xz().dot(across) / across.length_squared())
        .unwrap_or(0.0)
        .max(LEAST_OPENING_REACH);
    LayoutPose {
        eye,
        target: eye + sight * reach,
    }
}

fn place_layout_camera(
    mut view: ResMut<MogLayoutView>,
    time: Res<Time>,
    mut ease: Local<Option<LayoutEase>>,
    player: Query<&Transform, (With<IsSelf>, Without<OperatorCamera>)>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    if !view.active {
        *ease = None;
        if view.eye_north {
            view.eye_north = false;
        }
        return;
    }
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let goal = LayoutGoal::new(view.mode, view.centre, view.upper_floor);
    let running = ease.get_or_insert_with(|| {
        let player = player.iter().next().map(|body| body.translation);
        LayoutEase::from_pose(taken_over_pose(camera, player), goal)
    });
    let shown = running.advance(goal, time.delta_secs());
    // Bevy south is +Z.
    let eye_north = shown.eye.z <= shown.target.z;
    if view.eye_north != eye_north {
        view.eye_north = eye_north;
    }
    let pose = shown.transform();
    for mut transform in &mut cameras {
        transform.translation = pose.translation;
        transform.rotation = pose.rotation;
    }
}

/// Puts the chase camera behind the player when the Layout view closes,
/// whatever its orbit was before. A zone change seats it on its own.
fn seat_chase_camera_on_leaving(
    view: Res<MogLayoutView>,
    state: Res<SceneState>,
    mode: Option<Res<CameraMode>>,
    chase: Option<ResMut<crate::camera::ChaseCamera>>,
    mut opened_in: Local<Option<u64>>,
) {
    let generation = state.snapshot.zone_generation;
    if view.active {
        *opened_in = Some(generation);
        return;
    }
    if opened_in.take() != Some(generation) {
        return;
    }
    if mode.is_some_and(|mode| *mode == CameraMode::FirstPerson) {
        return;
    }
    if let Some(mut chase) = chase {
        crate::cutscene::seat_resting_behind(
            &mut chase,
            kuluu_render_core::coords::yaw_for_heading(state.snapshot.drawn_self_pos().heading),
        );
    }
}

/// Sets the Layout field of view. The camera owner writes its own field of
/// view every frame, so it restores the view when Layout closes.
fn widen_layout_fov(
    view: Res<MogLayoutView>,
    mut cameras: Query<&mut Projection, With<OperatorCamera>>,
) {
    if !view.active {
        return;
    }
    let fov = LAYOUT_FOV_DEG.to_radians();
    for mut projection in &mut cameras {
        if let Projection::Perspective(perspective) = &mut *projection {
            if perspective.fov != fov {
                perspective.fov = fov;
            }
        }
    }
}

fn hide_self_in_layout_view(
    view: Res<MogLayoutView>,
    mut bodies: Query<&mut Visibility, With<IsSelf>>,
) {
    if !view.active {
        return;
    }
    for mut visibility in &mut bodies {
        if *visibility != Visibility::Hidden {
            *visibility = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
    use std::time::Duration;

    /// The two selections of the paired record, in Bevy axes.
    const BED: Vec3 = Vec3::new(3.6, 0.0, 3.0);
    const BOX: Vec3 = Vec3::new(-3.0, 0.0, -3.0);
    /// The record's eye positions are given to three or four places.
    const TOLERANCE: f32 = 2e-3;

    fn settled(mode: LayoutViewMode, centre: Vec3, upper_floor: bool) -> LayoutPose {
        let goal = LayoutGoal::new(mode, centre, upper_floor);
        goal.step(goal.pose, 0.0)
    }

    #[track_caller]
    fn assert_near(got: Vec3, want: Vec3) {
        assert!(got.distance(want) < TOLERANCE, "{got} is not {want}");
    }

    #[track_caller]
    fn assert_pose(got: LayoutPose, eye: Vec3, target: Vec3) {
        assert_near(got.eye, eye);
        assert_near(got.target, target);
    }

    #[test]
    fn the_top_down_view_settles_at_the_recorded_pose() {
        assert_pose(
            settled(LayoutViewMode::TopDown, BED, false),
            Vec3::new(3.6, 7.2984, 3.149),
            Vec3::new(3.6, 0.3, 3.0),
        );
        assert_pose(
            settled(LayoutViewMode::TopDown, BOX, false),
            Vec3::new(-3.0, 7.2984, -2.851),
            Vec3::new(-3.0, 0.3, -3.0),
        );
        assert_pose(
            settled(LayoutViewMode::TopDown, BED, true),
            Vec3::new(3.6, 9.298, 3.191),
            Vec3::new(3.6, 0.3, 3.0),
        );
    }

    #[test]
    fn the_view_from_the_south_settles_at_the_recorded_pose() {
        for upper_floor in [false, true] {
            assert_pose(
                settled(LayoutViewMode::FromSouth, BED, upper_floor),
                Vec3::new(2.52, 4.5, 5.2),
                Vec3::new(3.6, 0.3, 3.0),
            );
            assert_pose(
                settled(LayoutViewMode::FromSouth, BOX, upper_floor),
                Vec3::new(-2.1, 4.5, 1.0),
                Vec3::new(-3.0, 0.3, -3.0),
            );
        }
    }

    #[test]
    fn the_view_from_the_north_settles_at_the_recorded_pose() {
        for upper_floor in [false, true] {
            assert_pose(
                settled(LayoutViewMode::FromNorth, BED, upper_floor),
                Vec3::new(2.52, 4.5, -1.0),
                Vec3::new(3.6, 0.3, 3.0),
            );
            assert_pose(
                settled(LayoutViewMode::FromNorth, BOX, upper_floor),
                Vec3::new(-2.1, 4.5, -5.2),
                Vec3::new(-3.0, 0.3, -3.0),
            );
        }
    }

    #[test]
    fn only_the_tilted_views_look_at_the_selection_height() {
        let raised = BED + Vec3::Y * 1.5;
        for mode in [LayoutViewMode::FromSouth, LayoutViewMode::FromNorth] {
            let pose = settled(mode, raised, false);
            assert_near(pose.target, raised + Vec3::Y * LOOK_RISE);
            assert!((pose.eye.y - TILTED_EYE_HEIGHT).abs() < TOLERANCE);
        }
        assert_eq!(
            settled(LayoutViewMode::TopDown, raised, false),
            settled(LayoutViewMode::TopDown, BED, false)
        );
    }

    #[test]
    fn each_reference_frame_leaves_seven_tenths_of_the_way() {
        let start = settled(LayoutViewMode::TopDown, BOX, false);
        let goal = LayoutGoal::new(LayoutViewMode::FromSouth, BOX, false);
        let mut ease = LayoutEase::from_pose(start, goal);
        let way = start.eye.distance(goal.pose.eye);
        for left in [0.7, 0.49, 0.343, 0.2401] {
            let pose = ease.advance(goal, REFERENCE_FRAME_SECONDS);
            assert!((pose.eye.distance(goal.pose.eye) / way - left).abs() < 1e-4);
        }
    }

    /// The first frames the paired record logged after the view key and on
    /// opening, from the chase camera.
    #[test]
    fn the_first_frames_match_the_reference_rows() {
        let chase = |height: f32, look: f32| LayoutPose {
            eye: Vec3::new(-0.0007, height, 4.0),
            target: Vec3::new(0.0, look, 0.0),
        };
        let first = |from: LayoutPose, mode, centre| {
            let goal = LayoutGoal::new(mode, centre, false);
            LayoutEase::from_pose(from, goal).advance(goal, REFERENCE_FRAME_SECONDS)
        };
        assert_pose(
            first(chase(2.65, 1.15), LayoutViewMode::TopDown, BED),
            Vec3::new(1.079, 5.487, 6.183),
            Vec3::new(1.08, 0.895, 0.9),
        );
        assert_pose(
            first(chase(2.6398, 1.14), LayoutViewMode::FromSouth, BED),
            Vec3::new(0.7555, 3.1979, 4.36),
            Vec3::new(1.08, 0.888, 0.9),
        );
        assert_pose(
            first(
                settled(LayoutViewMode::FromNorth, BOX, false),
                LayoutViewMode::TopDown,
                BOX,
            ),
            Vec3::new(-2.0511, 6.8519, -5.2743),
            Vec3::new(-3.0, 0.3, -3.0),
        );
    }

    #[test]
    fn the_top_down_eye_keeps_its_distance_on_every_frame() {
        for (upper_floor, distance) in [(false, 7.0), (true, 9.0)] {
            let start = settled(LayoutViewMode::FromNorth, BED, upper_floor);
            let goal = LayoutGoal::new(LayoutViewMode::TopDown, BED, upper_floor);
            let mut ease = LayoutEase::from_pose(start, goal);
            for _ in 0..8 {
                let pose = ease.advance(goal, REFERENCE_FRAME_SECONDS / 3.0);
                assert!((pose.eye.distance(pose.target) - distance).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_view_eases_by_time_not_by_frame_count() {
        for mode in [LayoutViewMode::TopDown, LayoutViewMode::FromSouth] {
            let start = settled(LayoutViewMode::FromNorth, BOX, false);
            let goal = LayoutGoal::new(mode, BED, false);
            let after = |steps: u32| {
                let mut ease = LayoutEase::from_pose(start, goal);
                let each = 2.0 * REFERENCE_FRAME_SECONDS / steps as f32;
                (0..steps).fold(start, |_, _| ease.advance(goal, each))
            };
            let two = after(2);
            for steps in [1, 4, 8] {
                assert_pose(after(steps), two.eye, two.target);
            }
        }
    }

    #[test]
    fn the_taken_over_camera_looks_past_the_player() {
        let pivot = Vec3::new(1.0, 1.15, -2.0);
        let camera = Transform::from_translation(pivot + Vec3::new(0.0, 1.5, 4.0))
            .looking_at(pivot, Vec3::Y);
        let pose = taken_over_pose(&camera, Some(Vec3::new(1.0, 0.0, -2.0)));
        assert_pose(pose, camera.translation, pivot);
        let alone = taken_over_pose(&camera, None);
        assert_near(
            alone.target,
            camera.translation + *camera.forward() * LEAST_OPENING_REACH,
        );
    }

    #[test]
    fn the_view_key_steps_the_views_while_something_is_selected() {
        let mut view = MogLayoutView::default();
        for level in [
            MogHouseMenuLevel::LayoutPlace,
            MogHouseMenuLevel::LayoutPlacing,
        ] {
            view.mode = LayoutViewMode::TopDown;
            assert!(take_view_key(Some(level), true, &mut view));
            assert_eq!(view.mode, LayoutViewMode::FromSouth);
            assert!(take_view_key(Some(level), false, &mut view));
            assert_eq!(view.mode, LayoutViewMode::FromSouth);
        }
    }

    #[test]
    fn the_layout_menus_take_the_view_key_and_keep_the_view() {
        let mut view = MogLayoutView::default();
        for level in [
            MogHouseMenuLevel::LayoutItem,
            MogHouseMenuLevel::Layout,
            MogHouseMenuLevel::LayoutSafe,
            MogHouseMenuLevel::LayoutList,
            MogHouseMenuLevel::LayoutRemoveAll,
        ] {
            assert!(take_view_key(Some(level), true, &mut view));
            assert_eq!(view.mode, LayoutViewMode::TopDown);
        }
        for level in [None, Some(MogHouseMenuLevel::Root)] {
            assert!(!take_view_key(level, true, &mut view));
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(MogLayoutViewPlugin);
        app
    }

    /// Shows `level` for a frame of `seconds`.
    fn show_for(app: &mut App, level: Option<MogHouseMenuLevel>, seconds: f32) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            level.map(|level| DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                ..Default::default()
            });
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(seconds));
        app.update();
    }

    /// Shows `level` for long enough that the view settles.
    fn show(app: &mut App, level: Option<MogHouseMenuLevel>) {
        show_for(app, level, 2.0);
    }

    #[test]
    fn the_layout_levels_own_the_camera_and_hide_the_player() {
        let mut app = app();
        let start = Transform::from_xyz(3.0, 2.0, 1.0);
        let camera = app
            .world_mut()
            .spawn((OperatorCamera, start, Projection::default()))
            .id();
        let fov = |app: &App| match app.world().get::<Projection>(camera).unwrap() {
            Projection::Perspective(perspective) => perspective.fov,
            _ => unreachable!(),
        };
        let chase_fov = fov(&app);
        let body = app.world_mut().spawn((IsSelf, Visibility::Inherited)).id();

        for level in [MogHouseMenuLevel::Root, MogHouseMenuLevel::GardeningSafe] {
            show(&mut app, Some(level));
            assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
            assert_eq!(fov(&app), chase_fov);
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Inherited
            );
        }
        for level in [
            MogHouseMenuLevel::Layout,
            MogHouseMenuLevel::LayoutSafe,
            MogHouseMenuLevel::LayoutPlace,
        ] {
            show(&mut app, Some(level));
            let pose = app.world().get::<Transform>(camera).unwrap();
            assert_near(
                pose.translation,
                layout_camera_pose(LayoutViewMode::TopDown, Vec3::ZERO, false).translation,
            );
            assert!(pose.forward().dot(Vec3::NEG_Y) > 0.999);
            assert!(pose.forward().z < 0.0, "the eye looks slightly north");
            assert!((fov(&app) - LAYOUT_FOV_DEG.to_radians()).abs() < 1e-6);
            assert_eq!(
                *app.world().get::<Visibility>(body).unwrap(),
                Visibility::Hidden
            );
        }

        // Without a Layout level the module writes nothing more.
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = start;
        show(&mut app, None);
        assert!(!app.world().resource::<MogLayoutView>().active);
        assert_eq!(*app.world().get::<Transform>(camera).unwrap(), start);
    }

    #[test]
    fn the_view_opens_by_easing_from_the_camera_it_takes_over() {
        let mut app = app();
        let pivot = Vec3::new(0.0, 1.15, 0.0);
        let chase = Transform::from_xyz(0.0, 2.65, 4.0).looking_at(pivot, Vec3::Y);
        let camera = app
            .world_mut()
            .spawn((OperatorCamera, chase, Projection::default()))
            .id();
        app.world_mut()
            .spawn((IsSelf, Transform::default(), Visibility::Inherited));
        show_for(
            &mut app,
            Some(MogHouseMenuLevel::LayoutPlace),
            REFERENCE_FRAME_SECONDS,
        );
        let goal = LayoutGoal::new(LayoutViewMode::TopDown, Vec3::ZERO, false);
        let from = LayoutPose {
            eye: chase.translation,
            target: pivot,
        };
        let want = goal.step(from, REFERENCE_FRAME_SECONDS);
        let shown = *app.world().get::<Transform>(camera).unwrap();
        assert_near(shown.translation, want.eye);
        assert_near(*shown.forward(), *want.transform().forward());
        assert!(shown.translation.distance(goal.pose.eye) > 1.0);
    }

    #[test]
    fn the_shown_eye_reverses_the_arrows_only_from_the_north() {
        let mut app = app();
        app.world_mut()
            .spawn((OperatorCamera, Transform::default(), Projection::default()));
        for (mode, north) in [
            (LayoutViewMode::TopDown, false),
            (LayoutViewMode::FromSouth, false),
            (LayoutViewMode::FromNorth, true),
        ] {
            app.world_mut().resource_mut::<MogLayoutView>().mode = mode;
            show(&mut app, Some(MogHouseMenuLevel::LayoutPlacing));
            let view = *app.world().resource::<MogLayoutView>();
            assert_eq!(view.eye_north, north, "{mode:?}");
        }
        show(&mut app, None);
        assert!(!app.world().resource::<MogLayoutView>().eye_north);
    }

    /// The recorded exit: with the character facing north, the eye at guest
    /// (0, -2.64, -4.0) behind it, whatever the orbit before the Layout.
    #[test]
    fn leaving_the_view_seats_the_chase_camera_behind_the_player() {
        let mut app = app();
        app.init_resource::<crate::camera::ChaseCamera>();
        app.world_mut()
            .spawn((OperatorCamera, Transform::default(), Projection::default()));
        let turned = |app: &mut App| {
            let mut chase = app.world_mut().resource_mut::<crate::camera::ChaseCamera>();
            (chase.yaw, chase.pitch, chase.distance) = (2.0, -0.1, 7.0);
        };
        turned(&mut app);
        show(&mut app, Some(MogHouseMenuLevel::Root));
        assert_eq!(
            app.world().resource::<crate::camera::ChaseCamera>().yaw,
            2.0
        );

        show(&mut app, Some(MogHouseMenuLevel::LayoutPlace));
        show(&mut app, Some(MogHouseMenuLevel::Root));
        let chase = app.world().resource::<crate::camera::ChaseCamera>();
        let heading = app
            .world()
            .resource::<SceneState>()
            .snapshot
            .drawn_self_pos()
            .heading;
        assert_eq!(
            chase.yaw,
            kuluu_render_core::coords::yaw_for_heading(heading)
        );
        // The chase distance is the horizontal standoff.
        let flat = chase.distance;
        let up = chase.distance * chase.pitch.tan();
        assert!(
            (flat - 4.0).abs() < 1e-4 && (up - 1.5).abs() < 1e-4,
            "{flat} {up}"
        );

        // A zone change closes the view without a new seat.
        show(&mut app, Some(MogHouseMenuLevel::LayoutPlace));
        turned(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        show(&mut app, None);
        assert_eq!(
            app.world().resource::<crate::camera::ChaseCamera>().yaw,
            2.0
        );
    }

    #[test]
    fn the_view_outlives_the_layout_until_the_zone_changes() {
        let mut app = app();
        app.world_mut()
            .spawn((OperatorCamera, Transform::default(), Projection::default()));
        show(&mut app, Some(MogHouseMenuLevel::LayoutPlace));
        app.world_mut().resource_mut::<MogLayoutView>().mode = LayoutViewMode::FromSouth;
        show(&mut app, None);
        show(&mut app, Some(MogHouseMenuLevel::LayoutPlace));
        let view = *app.world().resource::<MogLayoutView>();
        assert_eq!(view.mode, LayoutViewMode::FromSouth);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        show(&mut app, None);
        let view = *app.world().resource::<MogLayoutView>();
        assert_eq!(view.mode, LayoutViewMode::TopDown);
    }
}

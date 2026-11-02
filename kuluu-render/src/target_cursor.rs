//! The main-target cursor: retail's `anc     anc_l   ` arrow, a screen-space
//! UI sprite standing on the target's name line.
//!
//! The reference draws it in its UI pass as a pretransformed quad after the
//! target panel: 20x32 px at 1280x720 whatever the distance, its tip on the
//! name, stepping through six frames at 15 per second. It jumps between
//! targets without a transition (artifacts/kuluu-5gx-20261101).

use bevy::prelude::*;

use crate::camera::{nameplate_anchor, OperatorCamera};
use crate::components::{MountedRider, WorldEntity};
use crate::hud::list_view::{POINTER_FRAMES, POINTER_FRAME_SECS};
use crate::scene::{NameplateLocator, Target};
use crate::ui_element_atlas::{UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot};

const CURSOR_GROUP: &str = "anc     anc_l   ";

/// The cursor root, placed at the arrow's tip.
#[derive(Component)]
pub struct TargetCursor;

#[derive(Component)]
struct TargetCursorFrame(usize);

/// Draws the reference target cursor over the current [`Target`].
pub struct TargetCursorPlugin;

impl Plugin for TargetCursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (load_target_cursor, place_target_cursor)
                .chain()
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

fn load_target_cursor(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    cursors: Query<(), With<TargetCursor>>,
) {
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    if dat_root.0.is_none() || !cursors.is_empty() {
        return;
    }
    let frames: Option<Vec<_>> = (0..POINTER_FRAMES)
        .map(|i| atlas.ensure_element(CURSOR_GROUP, i, &dat_root, &mut images))
        .collect();
    let Some(frames) = frames else {
        return;
    };
    commands
        .spawn((
            TargetCursor,
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            // Over the HUD panels, as the reference draws it after the target
            // panel, but under open windows.
            GlobalZIndex(1),
            Visibility::Hidden,
        ))
        .with_children(|cursor| {
            for (i, quads) in frames.into_iter().enumerate() {
                cursor
                    .spawn((
                        TargetCursorFrame(i),
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                        Visibility::Hidden,
                    ))
                    .with_children(|f| {
                        crate::ui_element_atlas::spawn_element_quads(
                            f,
                            quads,
                            additive.as_deref_mut(),
                        )
                    });
            }
        });
}

/// Where the arrow's tip goes, in window pixels: on top of the target's name
/// line. `None` when the anchor is behind the camera.
fn cursor_tip(
    camera: &Camera,
    cam_t: &Transform,
    anchor: Vec3,
    viewport_to_window: f32,
) -> Option<Vec2> {
    let screen = camera
        .world_to_viewport(&GlobalTransform::from(*cam_t), anchor)
        .ok()?
        * viewport_to_window;
    let view_depth = (anchor - cam_t.translation).dot(Vec3::from(cam_t.forward()));
    let viewport_height = camera.logical_viewport_size()?.y * viewport_to_window;
    let line = crate::nameplate_billboard::line_height_on_screen(view_depth, viewport_height)
        .unwrap_or(0.0);
    Some(screen - Vec2::Y * (line / 2.0))
}

#[allow(clippy::type_complexity)]
fn place_target_cursor(
    target: Res<Target>,
    time: Res<Time>,
    settings: Option<Res<crate::graphics::settings::GraphicsSettings>>,
    ui_scale: Option<Res<UiScale>>,
    cameras: Query<(&Camera, &Transform), With<OperatorCamera>>,
    actors: Query<(
        &Transform,
        &WorldEntity,
        Option<&NameplateLocator>,
        Has<MountedRider>,
    )>,
    mut cursors: Query<(&mut Node, &mut Visibility), With<TargetCursor>>,
    mut frames: Query<(&TargetCursorFrame, &mut Visibility), Without<TargetCursor>>,
) {
    let Ok((mut node, mut shown)) = cursors.single_mut() else {
        return;
    };
    let viewport_to_window = settings.map_or(1.0, |s| 1.0 / s.render_scale());
    let tip = target.id.and_then(|id| {
        let (camera, cam_t) = cameras.single().ok()?;
        let anchor = actors
            .iter()
            .find(|(_, w, _, _)| w.id == id)
            .and_then(|(t, _, locator, mounted)| nameplate_anchor(t, locator, mounted))?;
        cursor_tip(camera, cam_t, anchor, viewport_to_window)
    });
    let Some(tip) = tip else {
        shown.set_if_neq(Visibility::Hidden);
        return;
    };
    let tip = tip / ui_scale.map_or(1.0, |s| s.0);
    node.left = Val::Px(tip.x);
    node.top = Val::Px(tip.y);
    shown.set_if_neq(Visibility::Inherited);
    let step = (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES;
    for (frame, mut vis) in &mut frames {
        vis.set_if_neq(if frame.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera_at(eye: Vec3, look: Vec3) -> (Camera, Transform) {
        let mut camera = Camera::default();
        let projection = PerspectiveProjection::default();
        let size = UVec2::new(1280, 720);
        camera.computed.target_info = Some(bevy::camera::RenderTargetInfo {
            physical_size: size,
            scale_factor: 1.0,
        });
        let mut projection = Projection::Perspective(projection);
        projection.update(size.x as f32, size.y as f32);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        (
            camera,
            Transform::from_translation(eye).looking_at(look, Vec3::Y),
        )
    }

    #[test]
    fn the_tip_rests_on_the_name_line_at_any_distance() {
        for depth in [4.0, 30.0] {
            let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, depth), Vec3::ZERO);
            let tip = cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0).expect("anchor ahead");
            let line = crate::nameplate_billboard::line_height_on_screen(depth, 720.0).unwrap();
            assert!((tip.x - 640.0).abs() < 0.01, "centred over the anchor");
            assert!(
                (tip.y - (360.0 - line / 2.0)).abs() < 0.01,
                "at {depth} yalms the tip sits half a name line above the anchor"
            );
        }
    }

    #[test]
    fn the_cursor_follows_the_target_and_hides_without_one() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(TargetCursorPlugin)
            .init_resource::<Assets<Image>>()
            .init_resource::<Target>();
        let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO);
        app.world_mut().spawn((camera, cam_t, OperatorCamera));
        app.world_mut().spawn((
            Transform::default(),
            WorldEntity {
                id: 7,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Npc,
            },
            NameplateLocator {
                offset: Some(Vec3::ZERO),
                root_attached: false,
                model_scale: 1.0,
            },
        ));
        // The atlas needs retail DATs; stand in for the loaded sprite.
        let cursor = app
            .world_mut()
            .spawn((TargetCursor, Node::default(), Visibility::Hidden))
            .with_children(|c| {
                for i in 0..POINTER_FRAMES {
                    c.spawn((TargetCursorFrame(i), Visibility::Hidden));
                }
            })
            .id();

        app.update();
        assert_eq!(
            app.world().get::<Visibility>(cursor),
            Some(&Visibility::Hidden)
        );

        app.world_mut().resource_mut::<Target>().id = Some(7);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(cursor),
            Some(&Visibility::Inherited)
        );
        let node = app.world().get::<Node>(cursor).unwrap();
        assert_eq!(node.left, Val::Px(640.0), "centred over the target");
        let mut frames = app.world_mut().query::<(&TargetCursorFrame, &Visibility)>();
        let shown: Vec<_> = frames
            .iter(app.world())
            .filter(|(_, v)| **v == Visibility::Inherited)
            .collect();
        assert_eq!(shown.len(), 1, "one animation frame at a time");

        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(cursor),
            Some(&Visibility::Hidden)
        );
    }

    #[test]
    fn an_anchor_behind_the_camera_has_no_tip() {
        let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, 4.0), Vec3::new(0.0, 0.0, 8.0));
        assert!(cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0).is_none());
    }
}

//! The main-target cursor: retail's `anc     anc_l   ` arrow, a screen-space
//! UI sprite standing on the target's name line.
//!
//! The reference draws it in its UI pass as a pretransformed quad after the
//! target panel: 20x32 px at 1280x720 whatever the distance, its tip on the
//! name, stepping through six frames at 15 per second. It jumps between
//! targets without a transition and keeps its colour when engaged. While an
//! action asks for a sub-target, the same cursor moves to the candidate and is
//! tinted blue in range or red out of range, without blinking
//! (artifacts/kuluu-5gx-20261101).

use bevy::prelude::*;

use crate::camera::{nameplate_anchor, OperatorCamera};
use crate::components::{MountedRider, WorldEntity};
use crate::hud::list_view::{POINTER_FRAMES, POINTER_FRAME_SECS};
use crate::scene::{NameplateLocator, Target};
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

const CURSOR_GROUP: &str = "anc     anc_l   ";

/// Sub-target tints. The reference sets the quad's vertex colour to ff4040d0
/// (in range) or ffd04040 (out of range) and modulates the texel by twice that
/// in gamma space: x0.5 and x1.625 (saturating). These are those gains in
/// linear space, as `ImageNode` multiplies there.
const SUB_TARGET_IN_RANGE: LinearRgba = LinearRgba::rgb(0.2176, 0.2176, 2.910);
const SUB_TARGET_OUT_OF_RANGE: LinearRgba = LinearRgba::rgb(2.910, 0.2176, 0.2176);

// Fallback max target distance per action family (yalms), from research/xim GameV0.kt
// (spells/ranged 24, abilities 8, items 10) pending an LSB per-action range scrape.
const RANGE_SPELL_RANGED: f32 = 24.0;
const RANGE_ABILITY_WS: f32 = 8.0;
const RANGE_ITEM: f32 = 10.0;

fn action_max_range(action: crate::input_mode::SubTargetAction) -> f32 {
    use crate::input_mode::SubTargetAction as S;
    match action {
        S::Spell(_) | S::Ranged => RANGE_SPELL_RANGED,
        S::Ability(_) | S::WeaponSkill(_) => RANGE_ABILITY_WS,
        S::Item { .. } => RANGE_ITEM,
        // "Switch Target" is bound to no action range: the candidate radius
        // (entity_valid's cap) is the only range the picker has.
        S::PickSub | S::HeldLine => crate::sub_target::SUB_TARGET_RANGE,
        // The reference arrow was blue on Elesca (3.8) and red on a door (40.6).
        S::Trade { .. } => crate::hud::commands_context::NPC_INTERACT_YALMS,
    }
}

/// The colour gain for the cursor over `candidate` while choosing a
/// sub-target: two states only. `/attack <st>` showed blue to 21.2 yalms
/// and red from 27.5, with no third colour between.
fn sub_target_tint(distance: f32, max_range: f32) -> LinearRgba {
    if distance < max_range {
        SUB_TARGET_IN_RANGE
    } else {
        SUB_TARGET_OUT_OF_RANGE
    }
}

/// The cursor root, placed at the arrow's tip.
#[derive(Component)]
pub struct TargetCursor;

#[derive(Component)]
struct TargetCursorFrame(usize);

/// One sprite quad of a frame, with the element's own colour.
#[derive(Component)]
struct TargetCursorQuad(LinearRgba);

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
                        // anc_l is alpha-blended (SRCALPHA/INVSRCALPHA in the
                        // reference), so every quad is a plain ImageNode.
                        for quad in quads {
                            f.spawn((
                                TargetCursorQuad(quad.color.into()),
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Px(quad.rect.min.x),
                                    top: Val::Px(quad.rect.min.y),
                                    width: Val::Px(quad.rect.width()),
                                    height: Val::Px(quad.rect.height()),
                                    ..default()
                                },
                                quad.transform(),
                                ImageNode {
                                    color: quad.color,
                                    ..ImageNode::new(quad.image)
                                },
                            ));
                        }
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
    lettering: crate::nameplate_billboard::NameplateLettering,
) -> Option<Vec2> {
    let screen = camera
        .world_to_viewport(&GlobalTransform::from(*cam_t), anchor)
        .ok()?
        * viewport_to_window;
    let view_depth = (anchor - cam_t.translation).dot(Vec3::from(cam_t.forward()));
    let viewport_height = camera.logical_viewport_size()?.y * viewport_to_window;
    let rise =
        crate::nameplate_billboard::line_top_above_anchor(lettering, view_depth, viewport_height)
            .unwrap_or(0.0);
    Some(screen - Vec2::Y * rise)
}

/// Who the cursor marks and its colour gain: the sub-target candidate while
/// an action asks for one, otherwise the current target, untinted.
fn cursor_subject(
    mode: Option<&crate::InputMode>,
    target: &Target,
    distance_to: impl Fn(u32) -> Option<f32>,
) -> Option<(u32, LinearRgba)> {
    match mode {
        Some(crate::InputMode::SubTarget(st)) => {
            let candidate = st.candidate?;
            let tint = distance_to(candidate).map_or(SUB_TARGET_IN_RANGE, |d| {
                sub_target_tint(d, action_max_range(st.action))
            });
            Some((candidate, tint))
        }
        _ => target.id.map(|id| (id, LinearRgba::WHITE)),
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn place_target_cursor(
    target: Res<Target>,
    mode: Option<Res<crate::InputMode>>,
    table: Option<Res<crate::entity_table::EntityTable>>,
    time: Res<Time>,
    settings: Option<Res<crate::graphics::settings::GraphicsSettings>>,
    ui_scale: Option<Res<UiScale>>,
    lettering: Option<Res<crate::nameplate_billboard::NameplateLettering>>,
    cameras: Query<(&Camera, &Transform), With<OperatorCamera>>,
    actors: Query<(
        &Transform,
        &WorldEntity,
        Option<&NameplateLocator>,
        Option<&crate::components::ActorVisualPosition>,
        Has<MountedRider>,
    )>,
    mut cursors: Query<(&mut Node, &mut Visibility), With<TargetCursor>>,
    mut frames: Query<(&TargetCursorFrame, &mut Visibility), Without<TargetCursor>>,
    mut quads: Query<(&TargetCursorQuad, &mut ImageNode)>,
) {
    let Ok((mut node, mut shown)) = cursors.single_mut() else {
        return;
    };
    let position = |id: u32| {
        actors
            .iter()
            .find(|(_, w, ..)| w.id == id)
            .map(|(t, ..)| t.translation)
    };
    let self_pos = table
        .as_deref()
        .and_then(|t| t.self_id())
        .and_then(position);
    let subject = cursor_subject(mode.as_deref(), &target, |id| {
        Some(self_pos?.distance(position(id)?))
    });
    let viewport_to_window = settings.map_or(1.0, |s| 1.0 / s.render_scale());
    let tip = subject.and_then(|(id, _)| {
        let (camera, cam_t) = cameras.single().ok()?;
        let anchor = actors.iter().find(|(_, w, ..)| w.id == id).and_then(
            |(t, _, locator, visual, mounted)| {
                let placement = visual.map_or(*t, |position| position.transform(t));
                nameplate_anchor(&placement, locator, mounted)
            },
        )?;
        cursor_tip(
            camera,
            cam_t,
            anchor,
            viewport_to_window,
            lettering.as_deref().copied().unwrap_or_default(),
        )
    });
    let (Some(tip), Some((_, tint))) = (tip, subject) else {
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
    for (quad, mut image) in &mut quads {
        let base = quad.0;
        let want = Color::LinearRgba(LinearRgba::new(
            base.red * tint.red,
            base.green * tint.green,
            base.blue * tint.blue,
            base.alpha,
        ));
        if image.color != want {
            image.color = want;
        }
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
            let tip =
                cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0, default()).expect("anchor ahead");
            let rise =
                crate::nameplate_billboard::line_top_above_anchor(default(), depth, 720.0).unwrap();
            assert!(rise > 0.0);
            assert!((tip.x - 640.0).abs() < 0.01, "centred over the anchor");
            assert!(
                (tip.y - (360.0 - rise)).abs() < 0.01,
                "at {depth} yalms the tip sits half a name line above the anchor"
            );
            let hung = cursor_tip(
                &camera,
                &cam_t,
                Vec3::ZERO,
                1.0,
                crate::nameplate_billboard::NameplateLettering::ShapeGroup,
            )
            .expect("anchor ahead");
            assert!(
                (hung.y - 360.0).abs() < 0.01,
                "a hung letter cell has its top on the anchor"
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
        let actor = app
            .world_mut()
            .spawn((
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
            ))
            .id();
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

        app.world_mut()
            .entity_mut(actor)
            .insert(crate::components::ActorVisualPosition(Vec3::X));
        app.update();
        let Val::Px(shifted) = app.world().get::<Node>(cursor).unwrap().left else {
            panic!("pixel position expected")
        };
        assert!(shifted > 640.0);
        assert_eq!(
            app.world().get::<Transform>(actor).unwrap().translation,
            Vec3::ZERO
        );
        app.world_mut()
            .entity_mut(actor)
            .remove::<crate::components::ActorVisualPosition>();
        app.update();
        assert_eq!(
            app.world().get::<Node>(cursor).unwrap().left,
            Val::Px(640.0)
        );
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(cursor),
            Some(&Visibility::Hidden)
        );
    }

    #[test]
    fn the_sub_target_takes_the_cursor_with_a_range_tint() {
        use crate::input_mode::{SubTargetAction, SubTargetState};
        let target = Target { id: Some(7) };
        assert_eq!(
            cursor_subject(None, &target, |_| None),
            Some((7, LinearRgba::WHITE)),
            "the main target is untinted"
        );
        let mut st = SubTargetState::open(SubTargetAction::Ranged, 0, crate::InputMode::World);
        st.candidate = Some(9);
        let mode = crate::InputMode::SubTarget(st.clone());
        let near = cursor_subject(Some(&mode), &target, |_| Some(3.0));
        assert_eq!(near, Some((9, SUB_TARGET_IN_RANGE)));
        let far = cursor_subject(Some(&mode), &target, |_| Some(RANGE_SPELL_RANGED));
        assert_eq!(far, Some((9, SUB_TARGET_OUT_OF_RANGE)));
        st.candidate = None;
        let none = crate::InputMode::SubTarget(st);
        assert_eq!(
            cursor_subject(Some(&none), &target, |_| Some(3.0)),
            None,
            "no candidate hides the cursor rather than falling back to the target"
        );
    }

    #[test]
    fn an_anchor_behind_the_camera_has_no_tip() {
        let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, 4.0), Vec3::new(0.0, 0.0, 8.0));
        assert!(cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0, default()).is_none());
    }
}

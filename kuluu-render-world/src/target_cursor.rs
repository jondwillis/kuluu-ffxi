//! The main-target cursor: retail's `anc     anc_l   ` arrow, a screen-space
//! UI sprite standing on the target's name line.
//!
//! The reference draws it in its UI pass as a pretransformed quad after the
//! target panel: about 2.8% by 4.4% of the viewport height whatever the distance, its tip on the
//! name, stepping through six frames at 15 per second. It jumps between
//! targets without a transition and keeps its colour when engaged. While an
//! action asks for a sub-target, a second arrow stands a little higher on the
//! candidate, tinted blue in range, yellow at the command's range and red beyond
//! it, without blinking. The main-target cursor stays on the current target
//! (docs/solo-combat-paired-observations-survey-b64a-w35-20261227.json).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::camera::OperatorCamera;
use kuluu_render_actors::scene::{NameplateLocator, Target};
use kuluu_render_core::components::{MountedRider, WorldEntity};
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::nameplate_locator::{marker_anchor, AnchorLift, MarkerPoint};
use kuluu_render_core::target_state::TargetMarksHidden;
use kuluu_render_ui::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiBlend, ByteSpaceUiQuad};
use kuluu_render_ui::input_mode::{CommandReach, CommandSpan};
use kuluu_render_ui::list_cursor::{POINTER_FRAMES, POINTER_FRAME_SECS};
use kuluu_render_ui::ui_element_atlas::{
    load_corner_rgba, PreparedUiQuad, UiElementAtlas, UiElementDatRoot,
};
use kuluu_render_ui::ui_font::HudCursorArt;
use kuluu_render_ui::ui_style::{theme, Length};

/// The tint that leaves a quad's vertex bytes as they are.
const NEUTRAL_TINT: u32 = 0x8080_8080;

const CURSOR_GROUP: &str = "anc     anc_l   ";

/// The Layout view's arrow is the same sprite group, drawn as it stands and
/// stepped every three routine frames (`FFXiMain.dll` 30261102_0 VA
/// 0x101D5590).
const LAYOUT_FRAME_SECS: f32 = 3.0 / ROUTINE_FPS;

/// The mean body colour of each of the sprite's six frames, as (left half,
/// right half): RGB and the DXT3 alpha of `anc     anc_l   ` in UI DAT 39542's
/// sheet. The owned arrow takes them over the Layout view's furnishing
/// (docs/mog-house-layout-live-check-implement-d433-w148-20261226.json).
const LAYOUT_FRAMES: [[[u8; 4]; 2]; POINTER_FRAMES] = [
    [[209, 160, 116, 81], [207, 153, 106, 78]],
    [[213, 175, 140, 84], [209, 163, 121, 82]],
    [[218, 183, 152, 88], [211, 175, 142, 85]],
    [[218, 187, 159, 89], [220, 186, 157, 89]],
    [[192, 138, 90, 74], [196, 138, 88, 75]],
    [[199, 139, 90, 75], [216, 183, 156, 88]],
];
/// The same frames' dark rim.
const LAYOUT_EDGE: [u8; 4] = [70, 44, 27, 39];

/// The vertex bytes of a Layout arrow layer for the byte-space pass, which
/// modulates the white mask by twice them over the stored bytes: the layer's
/// colour, and its sheet alpha as the reference's shape loader scales an
/// element's neutral vertex alpha. Over the armor box that alpha gives the
/// reference frames' mean arrow colours, which show the box through the mark
/// (docs/mog-house-layout-recheck-implement-d433-w155-20261226.json).
fn layout_vertex([r, g, b, alpha]: [u8; 4]) -> [u8; 4] {
    let neutral = load_corner_rgba([0x80; 4])[3];
    let alpha = (u16::from(alpha) * u16::from(neutral) / 255).min(255) as u8;
    [r.div_ceil(2), g.div_ceil(2), b.div_ceil(2), alpha]
}

/// Where the byte-space pass is absent, Bevy UI blends the arrow in linear
/// light, where this exponent gives about the same bright mark over the dark
/// floor. It is computed, not fitted on a frame pair.
const LAYOUT_ALPHA_EXPONENT: f32 = 1.7;

fn layout_colour([r, g, b, alpha]: [u8; 4]) -> Color {
    let stored = (f32::from(alpha) * 2.0 / 255.0).min(1.0);
    Color::srgba_u8(r, g, b, 0).with_alpha(stored.powf(LAYOUT_ALPHA_EXPONENT))
}

/// Sub-target tints. The reference sets the quad's vertex colour to ff4040d0
/// (in range) or ffd04040 (out of range) and modulates the texel by twice that
/// in gamma space: x0.5 and x1.625 (saturating). These are those gains in
/// linear space, as `ImageNode` multiplies there.
const SUB_TARGET_IN_RANGE: LinearRgba = LinearRgba::rgb(0.2176, 0.2176, 2.910);
const SUB_TARGET_OUT_OF_RANGE: LinearRgba = LinearRgba::rgb(2.910, 0.2176, 0.2176);
/// The same gains for the reference's ffd0d040, the band at the range.
const SUB_TARGET_AT_LIMIT: LinearRgba = LinearRgba::rgb(2.910, 2.910, 0.2176);

/// How far the reference lifts the sub-target arrow over the projected point,
/// in points at the 720-line design size (a static reading that no chart
/// records yet). The main arrow under it keeps the point, so it shows below.
const SUB_CURSOR_RISE: f32 = 10.0;

// Max target distance for the actions with no command range. Unverified:
// all three, against the reference. Check: over one actor, step the distance until
// the sub-target arrow turns red, for a ranged attack, an ability and an item.
const RANGE_RANGED: f32 = 24.0;
const RANGE_ABILITY_WS: f32 = 8.0;
const RANGE_ITEM: f32 = 10.0;

fn action_max_range(action: kuluu_render_ui::input_mode::SubTargetAction) -> f32 {
    use kuluu_render_ui::input_mode::SubTargetAction as S;
    match action {
        S::Spell(_) | S::Ranged => RANGE_RANGED,
        S::Ability(_) | S::WeaponSkill(_) | S::MonsterSkill(_) => RANGE_ABILITY_WS,
        S::Item { .. } => RANGE_ITEM,
        // "Switch Target" is bound to no action range: the candidate radius
        // (entity_valid's cap) is the only range the picker has.
        S::PickSub | S::TypedAttack | S::Check | S::HeldLine => crate::sub_target::SUB_TARGET_RANGE,
        // The reference arrow was blue on Elesca (3.8) and red on a door (40.6).
        S::Trade { .. } => kuluu_render_ui::commands_context::NPC_INTERACT_YALMS,
    }
}

/// The span between two actors' render-space positions.
pub(crate) fn placement_span(from: Vec3, to: Vec3, radii: f32) -> CommandSpan {
    CommandSpan {
        flat: Vec2::new(from.x, from.z).distance(Vec2::new(to.x, to.z)),
        full: from.distance(to),
        radii,
    }
}

/// How the world cursor's candidate stands against the pending command. A
/// command with a known range has the band at that range; the others have two
/// states.
pub(crate) fn sub_target_reach(
    span: CommandSpan,
    st: &kuluu_render_ui::input_mode::SubTargetState,
) -> CommandReach {
    match st.command_range() {
        Some(range) => CommandReach::of(span, range),
        None if span.full < action_max_range(st.action) => CommandReach::Within,
        None => CommandReach::Beyond,
    }
}

/// The colour gain for the cursor over its candidate while choosing a
/// sub-target.
fn sub_target_tint(
    span: CommandSpan,
    st: &kuluu_render_ui::input_mode::SubTargetState,
) -> LinearRgba {
    match sub_target_reach(span, st) {
        CommandReach::Within => SUB_TARGET_IN_RANGE,
        CommandReach::AtLimit => SUB_TARGET_AT_LIMIT,
        CommandReach::Beyond => SUB_TARGET_OUT_OF_RANGE,
    }
}

/// Which mark a cursor draws: the sub-target candidate (or the current target
/// when nothing is being picked), or the current target beside a held line's
/// sub-target arrow.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum CursorRole {
    Subject,
    Beside,
}

/// The cursor root, placed at the arrow's tip.
#[derive(Component)]
pub struct TargetCursor(CursorRole);

/// Which art provider built a cursor root, so a selection change replaces it.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
struct TargetCursorProvider(HudCursorArt);

/// One layer of the owned arrow. The halves take the sub-target tint; the outline stays dark.
#[derive(Component)]
struct TargetCursorOwnedPart {
    layer: OwnedLayer,
    role: CursorRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OwnedLayer {
    Outline,
    Left,
    Right,
}

#[derive(Component)]
struct TargetCursorFrame(usize, CursorRole);

/// One layer of the Layout view's arrow, drawn over stored bytes in the frame
/// that carries its colours.
#[derive(Component)]
struct TargetCursorLayoutPart(CursorRole);

/// How far an owned arrow's frame rises over its resting tip on a target.
#[derive(Component)]
struct OwnedBob(f32);

fn owned_frame_top(bob: f32) -> Val {
    Length::points(-bob - OWNED_GAP).val()
}

/// The owned arrow's left, right and outline colours at `step` over the Layout
/// view's furnishing, else under the target's `tint`.
fn owned_layer_colours(layout: bool, step: usize, tint: LinearRgba) -> [Color; 3] {
    if layout {
        let [left, right] = LAYOUT_FRAMES[step].map(layout_colour);
        return [left, right, layout_colour(LAYOUT_EDGE)];
    }
    let (left, right) = owned_colors(tint);
    [left, right, theme::TARGET_ARROW_EDGE]
}

/// One sprite quad of a frame, with the element's own colour.
#[derive(Component)]
struct TargetCursorQuad(LinearRgba, CursorRole);

/// The world point the arrow's tip rests on, for an actor that has no plate to
/// rest on.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TargetCursorAnchor(pub Vec3);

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

/// The owned arrow's box, in points at the 720-line design size: the reference draws about 2.8%
/// by 4.4% of the viewport height, a small diamond over a notched arrowhead with a gap above the
/// name (kuluu-next-f6s0.19.21).
const OWNED_HEIGHT: f32 = 32.0;
const OWNED_WIDTH: f32 = 18.0;
const OWNED_GAP: f32 = 2.5;
const OWNED_OUTLINE: f32 = 1.0;
/// Texture pixels per point, so the art stays sharp at large UI scales.
const OWNED_TEXELS: f32 = 8.0;
/// Rise of the arrow above its resting tip on each of the six frames.
const OWNED_BOB: [f32; POINTER_FRAMES] = [0.0, 2.0, 4.0, 5.0, 4.0, 2.0];

/// The two convex halves' outlines in points from the tip, y up, left of the centre line; the
/// right half mirrors them.
const DIAMOND_HALF: [Vec2; 3] = [
    Vec2::new(0.0, 32.0),
    Vec2::new(-4.5, 27.5),
    Vec2::new(0.0, 19.0),
];
const HEAD_HALF: [Vec2; 3] = [
    Vec2::new(0.0, 0.0),
    Vec2::new(-9.0, 21.5),
    Vec2::new(0.0, 17.0),
];

fn owned_colors(tint: LinearRgba) -> (Color, Color) {
    let base = if tint == SUB_TARGET_IN_RANGE {
        theme::SUB_TARGET_ARROW
    } else if tint == SUB_TARGET_OUT_OF_RANGE {
        theme::DANGER
    } else if tint == SUB_TARGET_AT_LIMIT {
        theme::SUB_TARGET_LIMIT
    } else {
        return (theme::TARGET_ARROW_SHADE, theme::TARGET_ARROW_LIGHT);
    };
    (base, base.mix(&Color::WHITE, 0.55))
}

/// Whether `p` lies inside the triangle grown by `grow` points.
fn in_triangle(p: Vec2, tri: [Vec2; 3], grow: f32) -> bool {
    let winding = (tri[1] - tri[0]).perp_dot(tri[2] - tri[0]).signum();
    (0..3).all(|i| {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        let edge = (b - a).normalize();
        winding * edge.perp_dot(p - a) >= -grow
    })
}

/// Whether `p` lies inside either half of the diamond or the arrowhead.
fn within_halves(p: Vec2) -> bool {
    let mirrored = Vec2::new(-p.x, p.y);
    [DIAMOND_HALF, HEAD_HALF]
        .into_iter()
        .any(|tri| in_triangle(p, tri, 0.0) || in_triangle(mirrored, tri, 0.0))
}

/// A white coverage mask of one layer over the arrow's box grown by the
/// outline. A `ring` outline leaves the halves' inside empty, for a translucent
/// arrow whose layers would otherwise stack.
fn owned_mask(layer: OwnedLayer, ring: bool, images: &mut Assets<Image>) -> Handle<Image> {
    let pad = OWNED_OUTLINE;
    let size = Vec2::new(OWNED_WIDTH + 2.0 * pad, OWNED_HEIGHT + 2.0 * pad);
    let (width, height) = (
        (size.x * OWNED_TEXELS) as u32,
        (size.y * OWNED_TEXELS) as u32,
    );
    let inside = |p: Vec2| {
        let mirrored = Vec2::new(-p.x, p.y);
        [DIAMOND_HALF, HEAD_HALF]
            .into_iter()
            .any(|tri| match layer {
                OwnedLayer::Outline => {
                    (in_triangle(p, tri, pad) || in_triangle(mirrored, tri, pad))
                        && !(ring && within_halves(p))
                }
                OwnedLayer::Left => in_triangle(p, tri, 0.0),
                OwnedLayer::Right => in_triangle(mirrored, tri, 0.0),
            })
    };
    const SAMPLES: u32 = 4;
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let mut covered = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let at = Vec2::new(
                        x as f32 + (sx as f32 + 0.5) / SAMPLES as f32,
                        y as f32 + (sy as f32 + 0.5) / SAMPLES as f32,
                    ) / OWNED_TEXELS;
                    let p = Vec2::new(at.x - size.x / 2.0, size.y - pad - at.y);
                    covered += u32::from(inside(p));
                }
            }
            let alpha = (covered * 255 / (SAMPLES * SAMPLES)) as u8;
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    images.add(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        // White texels read the same as sRGB, and the byte-space pass takes
        // them as stored.
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    ))
}

fn spawn_owned_arrow(
    cursor: &mut ChildSpawnerCommands,
    role: CursorRole,
    masks: &[(OwnedLayer, Handle<Image>)],
    ring: &Handle<Image>,
) {
    for (step, bob) in OWNED_BOB.into_iter().enumerate() {
        cursor
            .spawn((
                TargetCursorFrame(step, role),
                Node {
                    position_type: PositionType::Absolute,
                    top: owned_frame_top(bob),
                    ..default()
                },
                OwnedBob(bob),
                Visibility::Hidden,
            ))
            .with_children(|frame| {
                let node = Node {
                    position_type: PositionType::Absolute,
                    left: Length::points(-OWNED_WIDTH / 2.0 - OWNED_OUTLINE).val(),
                    top: Length::points(-OWNED_HEIGHT - OWNED_OUTLINE).val(),
                    width: Length::points(OWNED_WIDTH + 2.0 * OWNED_OUTLINE).val(),
                    height: Length::points(OWNED_HEIGHT + 2.0 * OWNED_OUTLINE).val(),
                    ..default()
                };
                for (layer, mask) in masks {
                    let color = match layer {
                        OwnedLayer::Outline => theme::TARGET_ARROW_EDGE,
                        OwnedLayer::Left => theme::TARGET_ARROW_SHADE,
                        OwnedLayer::Right => theme::TARGET_ARROW_LIGHT,
                    };
                    frame.spawn((
                        TargetCursorOwnedPart {
                            layer: *layer,
                            role,
                        },
                        node.clone(),
                        ImageNode {
                            color,
                            ..ImageNode::new(mask.clone())
                        },
                    ));
                }
                let [left, right] = LAYOUT_FRAMES[step];
                for (layer, mask) in masks {
                    let (colour, mask) = match layer {
                        OwnedLayer::Outline => (LAYOUT_EDGE, ring),
                        OwnedLayer::Left => (left, mask),
                        OwnedLayer::Right => (right, mask),
                    };
                    frame.spawn((
                        TargetCursorLayoutPart(role),
                        node.clone(),
                        ByteSpaceUiQuad {
                            prepared: PreparedUiQuad {
                                image: mask.clone(),
                                rect: Rect::default(),
                                rotation: Rot2::IDENTITY,
                                uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
                                loaded_colors: [layout_vertex(colour); 4],
                                material: None,
                            },
                            tint_argb: NEUTRAL_TINT,
                            blend: ByteSpaceUiBlend::SourceAlphaOver,
                        },
                        Visibility::Hidden,
                    ));
                }
            });
    }
}

fn load_target_cursor(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    cursors: Query<(Entity, &TargetCursorProvider), With<TargetCursor>>,
) {
    // A world without a provider keeps the installed sprite, as before.
    let art = art.as_deref().copied().unwrap_or(HudCursorArt::ClientDat);
    if let Some((_, provider)) = cursors.iter().next() {
        if provider.0 == art {
            return;
        }
        for (entity, _) in &cursors {
            commands.entity(entity).despawn();
        }
        return;
    }
    if art == HudCursorArt::Owned {
        let Some(mut images) = images else {
            return;
        };
        let masks = [OwnedLayer::Outline, OwnedLayer::Left, OwnedLayer::Right]
            .map(|layer| (layer, owned_mask(layer, false, &mut images)));
        let ring = owned_mask(OwnedLayer::Outline, true, &mut images);
        for role in [CursorRole::Beside, CursorRole::Subject] {
            commands
                .spawn((
                    TargetCursor(role),
                    TargetCursorProvider(art),
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    GlobalZIndex(1),
                    Visibility::Hidden,
                ))
                .with_children(|cursor| spawn_owned_arrow(cursor, role, &masks, &ring));
        }
        return;
    }
    let (Some(mut atlas), Some(dat_root), Some(mut images)) = (atlas, dat_root, images) else {
        return;
    };
    if dat_root.0.is_none() {
        return;
    }
    let frames: Option<Vec<_>> = (0..POINTER_FRAMES)
        .map(|i| atlas.ensure_element(CURSOR_GROUP, i, &dat_root, &mut images))
        .collect();
    let Some(frames) = frames else {
        return;
    };
    // The beside cursor spawns first so the subject cursor draws over it.
    for role in [CursorRole::Beside, CursorRole::Subject] {
        commands
            .spawn((
                TargetCursor(role),
                TargetCursorProvider(art),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                // Over the HUD panels, as the reference draws it after the
                // target panel, but under open windows.
                GlobalZIndex(1),
                Visibility::Hidden,
            ))
            .with_children(|cursor| {
                for (i, quads) in frames.iter().enumerate() {
                    cursor
                        .spawn((
                            TargetCursorFrame(i, role),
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
                                    TargetCursorQuad(quad.color.into(), role),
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
                                        ..ImageNode::new(quad.image.clone())
                                    },
                                ));
                            }
                        });
                }
            });
    }
}

/// Where the arrow's tip goes, in window pixels: on top of the target's name
/// line. `None` when the anchor is behind the camera.
fn cursor_tip(
    camera: &Camera,
    cam_t: &Transform,
    anchor: Vec3,
    viewport_to_window: f32,
    lettering: crate::nameplate_billboard::NameplateLettering,
    full_size: bool,
) -> Option<Vec2> {
    let screen = camera
        .world_to_viewport(&GlobalTransform::from(*cam_t), anchor)
        .ok()?
        * viewport_to_window;
    let view_depth = (anchor - cam_t.translation).dot(Vec3::from(cam_t.forward()));
    let viewport_height = camera.logical_viewport_size()?.y * viewport_to_window;
    let rise = crate::nameplate_billboard::line_top_above_anchor(
        lettering,
        view_depth,
        viewport_height,
        full_size,
    )
    .unwrap_or(0.0);
    Some(screen - Vec2::Y * rise)
}

/// Who the cursor marks and its colour gain: the sub-target candidate while
/// an action asks for one, otherwise the current target, untinted. The NPC
/// trade window draws none, though the target stays for OK to submit to
/// (docs/gathering-break-depletion-observations-20261222.json).
pub fn cursor_subject(
    mode: Option<&kuluu_render_ui::input_mode::InputMode>,
    target: &Target,
    span_to: impl Fn(u32) -> Option<CommandSpan>,
) -> Option<(u32, LinearRgba)> {
    match mode {
        Some(kuluu_render_ui::input_mode::InputMode::SubTarget(st)) => {
            let candidate = st.candidate?;
            let tint =
                span_to(candidate).map_or(SUB_TARGET_IN_RANGE, |span| sub_target_tint(span, st));
            Some((candidate, tint))
        }
        Some(kuluu_render_ui::input_mode::InputMode::Trade) => None,
        _ => target.id.map(|id| (id, LinearRgba::WHITE)),
    }
}

/// The current target the beside cursor keeps marking while the sub-target
/// arrow walks the world: the reference draws the main-target arrow for as long
/// as a command waits for its pick (a static reading that no chart records yet).
/// A party-row cursor (`<stpt>`, `<stal>`) has no world candidate, so this mark
/// is its only one.
fn beside_subject(
    mode: Option<&kuluu_render_ui::input_mode::InputMode>,
    target: &Target,
) -> Option<(u32, LinearRgba)> {
    match mode {
        Some(kuluu_render_ui::input_mode::InputMode::SubTarget(st))
            if st.candidate.is_some() || st.party.is_some() =>
        {
            target.id.map(|id| (id, LinearRgba::WHITE))
        }
        _ => None,
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn place_target_cursor(
    target: Res<Target>,
    (mode, hidden, cutscene): (
        Option<Res<kuluu_render_ui::input_mode::InputMode>>,
        Option<Res<TargetMarksHidden>>,
        Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
    ),
    (table, scene): (
        Option<Res<kuluu_render_core::entity_table::EntityTable>>,
        Option<Res<kuluu_render_core::snapshot::SceneState>>,
    ),
    time: Res<Time>,
    settings: Option<Res<kuluu_render_gfx::graphics::settings::GraphicsSettings>>,
    ui_scale: Option<Res<UiScale>>,
    (lettering, marks): (
        Option<Res<crate::nameplate_billboard::NameplateLettering>>,
        Option<Res<crate::actor_marks::MarkedActors>>,
    ),
    layout: Option<Res<kuluu_render_core::mog_view_state::MogLayoutView>>,
    cameras: Query<(&Camera, &Transform), With<OperatorCamera>>,
    actors: Query<(
        &Transform,
        &WorldEntity,
        Option<&NameplateLocator>,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
        Has<MountedRider>,
        Option<&TargetCursorAnchor>,
        Option<&MarkerPoint>,
        Option<&AnchorLift>,
    )>,
    mut cursors: Query<(&TargetCursor, &mut Node, &mut Visibility)>,
    mut frames: Query<
        (
            &TargetCursorFrame,
            &mut Visibility,
            Option<(&mut Node, &OwnedBob)>,
        ),
        Without<TargetCursor>,
    >,
    mut quads: Query<(&TargetCursorQuad, &mut ImageNode), Without<TargetCursorOwnedPart>>,
    mut owned: Query<(&TargetCursorOwnedPart, &mut ImageNode), Without<TargetCursorQuad>>,
    byte_space: Option<Res<ByteSpaceUiAvailable>>,
    mut layout_parts: Query<
        (&TargetCursorLayoutPart, &mut Visibility),
        (Without<TargetCursor>, Without<TargetCursorFrame>),
    >,
) {
    let position = |id: u32| {
        actors
            .iter()
            .find(|(_, w, ..)| w.id == id)
            .map(|(t, ..)| t.translation)
    };
    let self_id = table.as_deref().and_then(|t| t.self_id());
    let self_pos = self_id.and_then(position);
    // In the Mog House Layout view the cursor marks a furnishing, not the target.
    let view = layout.as_deref().filter(|view| view.active);
    let layout = view.is_some();
    let marker = view.and_then(|view| view.cursor_mark);
    let subject = if layout {
        marker.map(|_| (0, LinearRgba::WHITE))
    } else if hidden.is_some_and(|hidden| hidden.0)
        // The reference draws no target arrow while an event runs, as with the Target window.
        || cutscene.is_some_and(|cutscene| cutscene.active)
    {
        None
    } else {
        cursor_subject(mode.as_deref(), &target, |id| {
            let (from, to) = (self_pos?, position(id)?);
            let radii = scene.as_deref().zip(self_id).map_or(0.0, |(scene, own)| {
                CommandSpan::radii_of(&scene.snapshot, own, id)
            });
            Some(placement_span(from, to, radii))
        })
    };
    let beside = beside_subject(mode.as_deref(), &target).filter(|_| !layout);
    let viewport_to_window = settings.map_or(1.0, |s| 1.0 / s.render_scale());
    let lettering = lettering.as_deref().copied().unwrap_or_default();
    // A ground-target spell's arrow leaves the actor for the point once a move
    // key set one (docs/area-cursor-paired-observations-20261222.json).
    let ground = match mode.as_deref() {
        Some(kuluu_render_ui::input_mode::InputMode::SubTarget(st)) => {
            kuluu_render_ui::input_mode::GroundPoint::of(st)
                .map(|p| kuluu_render_core::coords::ffxi_to_bevy(p.at))
        }
        _ => None,
    }
    .filter(|_| !layout)
    .or(marker);
    let tip_of = |role: CursorRole, subject: Option<(u32, LinearRgba)>| {
        let (id, _) = subject?;
        let (camera, cam_t) = cameras.single().ok()?;
        let on_point = |point: Vec3| {
            camera
                .world_to_viewport(&GlobalTransform::from(*cam_t), point)
                .ok()
                .map(|screen| screen * viewport_to_window)
        };
        if let Some(point) = ground.filter(|_| role == CursorRole::Subject) {
            return on_point(point);
        }
        let (t, _, locator, visual, mounted, point, marker, lift) =
            actors.iter().find(|(_, w, ..)| w.id == id)?;
        if let Some(point) = point {
            return on_point(point.0);
        }
        let placement = visual.map_or(*t, |position| position.transform(t));
        let anchor = marker_anchor(&placement, locator, mounted, marker, lift)?;
        let full_size = marks.as_deref().is_some_and(|marks| marks.contains(id));
        cursor_tip(
            camera,
            cam_t,
            anchor,
            viewport_to_window,
            lettering,
            full_size,
        )
    };
    let frame_secs = if layout {
        LAYOUT_FRAME_SECS
    } else {
        POINTER_FRAME_SECS
    };
    let step = (time.elapsed_secs() / frame_secs) as usize % POINTER_FRAMES;
    for (cursor, mut node, mut shown) in &mut cursors {
        let role = cursor.0;
        let subject = match role {
            CursorRole::Subject => subject,
            CursorRole::Beside => beside,
        };
        let (Some(tip), Some((_, tint))) = (tip_of(role, subject), subject) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        let tip = tip / ui_scale.as_ref().map_or(1.0, |s| s.0);
        let lifted = role == CursorRole::Subject
            && matches!(
                mode.as_deref(),
                Some(kuluu_render_ui::input_mode::InputMode::SubTarget(_))
            );
        node.left = Val::Px(tip.x);
        node.top = Val::Px(tip.y - if lifted { SUB_CURSOR_RISE } else { 0.0 });
        shown.set_if_neq(Visibility::Inherited);
        for (frame, mut vis, owned_frame) in &mut frames {
            if frame.1 == role {
                // The owned art bobs on a target only.
                if let Some((mut frame_node, bob)) = owned_frame {
                    let top = owned_frame_top(if layout { 0.0 } else { bob.0 });
                    if frame_node.top != top {
                        frame_node.top = top;
                    }
                }
                vis.set_if_neq(if frame.0 == step {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
        let stored = layout && byte_space.is_some();
        for (part, mut vis) in &mut layout_parts {
            if part.0 == role {
                vis.set_if_neq(if stored {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
        let [left, right, edge] = if stored {
            [Color::NONE; 3]
        } else {
            owned_layer_colours(layout, step, tint)
        };
        for (part, mut image) in &mut owned {
            let want = match part.layer {
                OwnedLayer::Left => left,
                OwnedLayer::Right => right,
                OwnedLayer::Outline => edge,
            };
            if part.role == role && image.color != want {
                image.color = want;
            }
        }
        for (quad, mut image) in &mut quads {
            if quad.1 != role {
                continue;
            }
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
    fn the_layout_arrow_is_translucent_and_cycles_the_sprites_colours() {
        let steps: Vec<_> = (0..POINTER_FRAMES)
            .map(|step| owned_layer_colours(true, step, LinearRgba::WHITE))
            .collect();
        for colours in &steps {
            assert!(
                colours.iter().all(|colour| colour.alpha() < 0.65),
                "{colours:?}"
            );
        }
        assert_eq!(steps[0][0].to_srgba().to_u8_array()[..3], [209, 160, 116]);
        assert_eq!(steps[3][1].to_srgba().to_u8_array()[..3], [220, 186, 157]);
        assert_ne!(steps[0], steps[3]);
        let [.., edge] = owned_layer_colours(false, 0, LinearRgba::WHITE);
        assert_eq!(edge, theme::TARGET_ARROW_EDGE);
    }

    /// The reference's arrow showed the armor box through it at about half
    /// weight; stored bytes give that without a blend correction.
    #[test]
    fn the_stored_byte_arrow_keeps_the_sprite_colour_at_about_half_weight() {
        for colour in LAYOUT_FRAMES.into_iter().flatten() {
            let vertex = layout_vertex(colour);
            let drawn = vertex.map(|channel| u16::from(channel) * 2);
            for (got, want) in drawn[..3].iter().zip(&colour[..3]) {
                assert!(got.abs_diff(u16::from(*want)) <= 1, "{colour:?}");
            }
            let weight = f32::from(drawn[3]) / 255.0;
            assert!((0.4..0.55).contains(&weight), "{colour:?} {weight}");
        }
    }

    /// A ring outline does not stack under the translucent halves.
    #[test]
    fn the_ring_outline_is_empty_inside_the_arrow() {
        let mut images = Assets::<Image>::default();
        let solid = owned_mask(OwnedLayer::Outline, false, &mut images);
        let ring = owned_mask(OwnedLayer::Outline, true, &mut images);
        let inside = Vec2::new(-4.0, 18.0);
        assert!(within_halves(inside));
        let alpha = |handle: &Handle<Image>| {
            let image = images.get(handle).expect("mask");
            let x = ((inside.x + OWNED_WIDTH / 2.0 + OWNED_OUTLINE) * OWNED_TEXELS) as u32;
            let y = ((OWNED_HEIGHT + OWNED_OUTLINE - inside.y) * OWNED_TEXELS) as u32;
            image.data.as_ref().expect("pixels")[((y * image.width() + x) * 4 + 3) as usize]
        };
        assert_eq!((alpha(&solid), alpha(&ring)), (255, 0));
    }

    #[test]
    fn the_tip_rests_on_the_name_line_at_any_distance() {
        for depth in [4.0, 30.0] {
            let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, depth), Vec3::ZERO);
            let tip = cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0, default(), false)
                .expect("anchor ahead");
            let rise =
                crate::nameplate_billboard::line_top_above_anchor(default(), depth, 720.0, false)
                    .unwrap();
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
                false,
            )
            .expect("anchor ahead");
            assert!(
                (hung.y - 360.0).abs() < 0.01,
                "a hung letter cell has its top on the anchor"
            );
        }
    }

    #[test]
    fn the_trade_window_hides_the_cursor_and_keeps_the_target() {
        use kuluu_render_ui::input_mode::InputMode;
        let target = Target { id: Some(7) };
        assert_eq!(
            cursor_subject(Some(&InputMode::Trade), &target, |_| None),
            None
        );
        assert_eq!(
            cursor_subject(Some(&InputMode::World), &target, |_| None),
            Some((7, LinearRgba::WHITE))
        );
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
                    anchor_joint: None,
                    plate_reference: None,
                    model_scale: 1.0,
                    seat_shift: Vec3::ZERO,
                    name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
                },
            ))
            .id();
        // The atlas needs retail DATs; stand in for the loaded sprite.
        let cursor = app
            .world_mut()
            .spawn((
                TargetCursor(CursorRole::Subject),
                Node::default(),
                Visibility::Hidden,
            ))
            .with_children(|c| {
                for i in 0..POINTER_FRAMES {
                    c.spawn((
                        TargetCursorFrame(i, CursorRole::Subject),
                        Visibility::Hidden,
                    ));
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
            .insert(kuluu_render_core::components::ActorVisualPosition(Vec3::X));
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
            .remove::<kuluu_render_core::components::ActorVisualPosition>();
        app.update();
        assert_eq!(
            app.world().get::<Node>(cursor).unwrap().left,
            Val::Px(640.0)
        );

        app.world_mut()
            .entity_mut(actor)
            .remove::<NameplateLocator>()
            .insert(TargetCursorAnchor(Vec3::ZERO));
        app.update();
        let node = app.world().get::<Node>(cursor).unwrap();
        assert_eq!(
            (node.left, node.top),
            (px(640.0), px(360.0)),
            "the tip rests on the point itself, with no name line above it"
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
        use kuluu_render_ui::input_mode::{SubTargetAction, SubTargetState};
        let target = Target { id: Some(7) };
        assert_eq!(
            cursor_subject(None, &target, |_| None),
            Some((7, LinearRgba::WHITE)),
            "the main target is untinted"
        );
        let mut st = SubTargetState::open(
            SubTargetAction::Ranged,
            0,
            kuluu_render_ui::input_mode::InputMode::World,
        );
        st.candidate = Some(9);
        let mode = kuluu_render_ui::input_mode::InputMode::SubTarget(st.clone());
        let at = |distance| move |_: u32| Some(CommandSpan::level(distance, 0.0));
        let near = cursor_subject(Some(&mode), &target, at(3.0));
        assert_eq!(near, Some((9, SUB_TARGET_IN_RANGE)));
        let far = cursor_subject(Some(&mode), &target, at(RANGE_RANGED));
        assert_eq!(far, Some((9, SUB_TARGET_OUT_OF_RANGE)));
        st.candidate = None;
        let none = kuluu_render_ui::input_mode::InputMode::SubTarget(st);
        assert_eq!(
            cursor_subject(Some(&none), &target, at(3.0)),
            None,
            "no candidate hides the cursor rather than falling back to the target"
        );
    }

    #[test]
    fn every_world_sub_target_keeps_the_main_cursor_under_its_arrow() {
        use kuluu_render_ui::input_mode::{SubTargetAction, SubTargetState};
        let target = Target { id: Some(7) };
        for action in [
            SubTargetAction::HeldLine,
            SubTargetAction::PickSub,
            SubTargetAction::Ranged,
        ] {
            let mut st =
                SubTargetState::open(action, 0, kuluu_render_ui::input_mode::InputMode::World);
            st.candidate = Some(7);
            let mode = kuluu_render_ui::input_mode::InputMode::SubTarget(st);
            assert_eq!(
                beside_subject(Some(&mode), &target),
                Some((7, LinearRgba::WHITE)),
                "also with the sub cursor on the main target itself"
            );
            assert_eq!(beside_subject(Some(&mode), &Target { id: None }), None);
        }
        assert_eq!(beside_subject(None, &target), None);
    }

    #[test]
    fn a_party_row_cursor_keeps_only_the_main_cursor() {
        use kuluu_render_ui::input_mode::{
            InputMode, PartyRowCursor, SubTargetAction, SubTargetState, PARTY_ROWS,
        };
        let target = Target { id: Some(7) };
        let mut st = SubTargetState::open(SubTargetAction::Spell(1), 0, InputMode::World);
        st.party = Some(PartyRowCursor::new(PARTY_ROWS, target.id));
        let mode = InputMode::SubTarget(st);
        assert_eq!(
            beside_subject(Some(&mode), &target),
            Some((7, LinearRgba::WHITE))
        );
        assert_eq!(beside_subject(Some(&mode), &Target { id: None }), None);
        assert_eq!(cursor_subject(Some(&mode), &target, |_| None), None);
    }

    #[test]
    fn the_arrow_colour_follows_the_range_of_the_pending_command() {
        use kuluu_render_ui::input_mode::{
            CommandRange, SubTargetAction, SubTargetState, ATTACK_COMMAND_RANGE,
        };
        let pick = |action, range: Option<CommandRange>| {
            let mut st =
                SubTargetState::open(action, 0, kuluu_render_ui::input_mode::InputMode::World);
            st.pick_range = range;
            st
        };
        let at = |distance| CommandSpan::level(distance, 0.8);
        let attack = pick(SubTargetAction::HeldLine, Some(ATTACK_COMMAND_RANGE));
        assert_eq!(sub_target_tint(at(24.9), &attack), SUB_TARGET_IN_RANGE);
        assert_eq!(sub_target_tint(at(25.1), &attack), SUB_TARGET_OUT_OF_RANGE);
        let held = pick(SubTargetAction::HeldLine, None);
        assert_eq!(sub_target_tint(at(29.0), &held), SUB_TARGET_IN_RANGE);
        let spell = pick(SubTargetAction::Spell(1), CommandRange::of_record_code(12));
        assert_eq!(sub_target_tint(at(20.2), &spell), SUB_TARGET_IN_RANGE);
        assert_eq!(sub_target_tint(at(20.7), &spell), SUB_TARGET_AT_LIMIT);
        assert_eq!(sub_target_tint(at(21.6), &spell), SUB_TARGET_OUT_OF_RANGE);
    }

    #[test]
    fn an_anchor_behind_the_camera_has_no_tip() {
        let (camera, cam_t) = camera_at(Vec3::new(0.0, 0.0, 4.0), Vec3::new(0.0, 0.0, 8.0));
        assert!(cursor_tip(&camera, &cam_t, Vec3::ZERO, 1.0, default(), false).is_none());
    }

    fn owned_world() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(TargetCursorPlugin)
            .insert_resource(HudCursorArt::Owned)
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
                    anchor_joint: None,
                    plate_reference: None,
                    model_scale: 1.0,
                    seat_shift: Vec3::ZERO,
                    name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
                },
            ))
            .id();
        (app, actor)
    }

    #[test]
    fn the_sub_target_arrow_stands_above_the_main_arrow_on_the_same_actor() {
        use kuluu_render_ui::input_mode::{InputMode, SubTargetAction, SubTargetState};
        let (mut app, actor) = owned_world();
        app.world_mut()
            .entity_mut(actor)
            .remove::<NameplateLocator>()
            .insert(TargetCursorAnchor(Vec3::ZERO));
        app.world_mut().resource_mut::<Target>().id = Some(7);
        let mut st = SubTargetState::open(SubTargetAction::HeldLine, 0, InputMode::World);
        st.candidate = Some(7);
        app.insert_resource(InputMode::SubTarget(st));
        app.update();
        app.update();
        let mut roots = app.world_mut().query::<(&TargetCursor, &Node)>();
        for (cursor, node) in roots.iter(app.world()) {
            let rise = match cursor.0 {
                CursorRole::Subject => SUB_CURSOR_RISE,
                CursorRole::Beside => 0.0,
            };
            assert_eq!(node.top, px(360.0 - rise), "{:?}", cursor.0);
        }
    }

    #[test]
    fn the_owned_arrow_follows_the_target_without_loading_the_atlas() {
        let (mut app, _) = owned_world();
        app.update();
        let mut roots = app.world_mut().query::<(&TargetCursor, &Visibility)>();
        assert_eq!(roots.iter(app.world()).count(), 2, "built with no atlas");
        assert!(roots
            .iter(app.world())
            .all(|(_, shown)| *shown == Visibility::Hidden));

        app.world_mut().resource_mut::<Target>().id = Some(7);
        app.update();
        let shown: Vec<_> = roots
            .iter(app.world())
            .filter(|(cursor, shown)| {
                cursor.0 == CursorRole::Subject && **shown != Visibility::Hidden
            })
            .collect();
        assert_eq!(shown.len(), 1, "the subject arrow marks the target");
        let mut frames = app.world_mut().query::<(&TargetCursorFrame, &Visibility)>();
        let lit = frames
            .iter(app.world())
            .filter(|(f, v)| f.1 == CursorRole::Subject && **v == Visibility::Inherited)
            .count();
        assert_eq!(lit, 1, "one bob frame at a time");
        let mut quads = app.world_mut().query::<&TargetCursorQuad>();
        assert_eq!(quads.iter(app.world()).count(), 0, "no sprite quads");
    }

    #[test]
    fn a_running_event_hides_the_arrow_and_keeps_the_target() {
        use kuluu_render_core::cutscene_mode::CutsceneMode;
        let (mut app, _) = owned_world();
        app.init_resource::<CutsceneMode>();
        app.world_mut().resource_mut::<Target>().id = Some(7);
        for (active, shown) in [(false, 1), (true, 0), (false, 1)] {
            app.world_mut().resource_mut::<CutsceneMode>().active = active;
            app.update();
            let drawn = app
                .world_mut()
                .query_filtered::<&Visibility, With<TargetCursor>>()
                .iter(app.world())
                .filter(|vis| **vis != Visibility::Hidden)
                .count();
            assert_eq!(drawn, shown, "event running: {active}");
        }
        assert_eq!(app.world().resource::<Target>().id, Some(7));
    }

    #[test]
    fn the_owned_arrow_takes_the_sub_target_colour() {
        assert_eq!(
            owned_colors(LinearRgba::WHITE),
            (theme::TARGET_ARROW_SHADE, theme::TARGET_ARROW_LIGHT)
        );
        assert_eq!(owned_colors(SUB_TARGET_IN_RANGE).0, theme::SUB_TARGET_ARROW);
        assert_eq!(owned_colors(SUB_TARGET_OUT_OF_RANGE).0, theme::DANGER);
        assert_eq!(owned_colors(SUB_TARGET_AT_LIMIT).0, theme::SUB_TARGET_LIMIT);
        let (mut app, _) = owned_world();
        app.world_mut().resource_mut::<Target>().id = Some(7);
        app.update();
        let mut parts = app
            .world_mut()
            .query::<(&TargetCursorOwnedPart, &ImageNode)>();
        let left = parts
            .iter(app.world())
            .find(|(p, _)| p.layer == OwnedLayer::Left && p.role == CursorRole::Subject)
            .expect("a left half")
            .1
            .color;
        assert_eq!(left, theme::TARGET_ARROW_SHADE);
    }

    /// The notch between the halves' wings and the gap between diamond and head are empty.
    #[test]
    fn the_owned_arrow_is_a_diamond_over_a_notched_head() {
        let filled = |p: Vec2| {
            [DIAMOND_HALF, HEAD_HALF]
                .into_iter()
                .any(|tri| in_triangle(p, tri, 0.0))
        };
        assert!(filled(Vec2::new(-0.5, 1.5)), "tip");
        assert!(filled(Vec2::new(-1.0, 27.0)), "diamond");
        assert!(filled(Vec2::new(-7.0, 19.0)), "wing");
        assert!(!filled(Vec2::new(-0.2, 18.0)), "notch and gap");
    }

    #[test]
    fn a_provider_swap_replaces_the_cursor() {
        let (mut app, _) = owned_world();
        app.update();
        let mut roots = app.world_mut().query::<&TargetCursorProvider>();
        assert!(roots.iter(app.world()).all(|p| p.0 == HudCursorArt::Owned));
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        assert_eq!(
            roots.iter(app.world()).count(),
            0,
            "the owned arrow is torn down; the sprite needs DATs"
        );
        let mut parts = app.world_mut().query::<&TargetCursorOwnedPart>();
        assert_eq!(parts.iter(app.world()).count(), 0, "children go with it");
    }
}

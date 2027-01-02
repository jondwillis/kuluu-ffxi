mod face;
pub(crate) mod presence;

use crate::hud::style::pt;
use std::collections::HashMap;

use bevy::color::palettes::css;
use bevy::prelude::*;

use self::presence::{drawn_level, turned, CompassPresence};
use crate::hud::style::{self, theme};
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_ui::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiBlend, ByteSpaceUiQuad};
use kuluu_render_ui::ui_element_atlas::{
    PreparedUiQuad, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};
use kuluu_snapshot::{EntityKind, PartyMember};

#[derive(Component)]
pub struct CompassPanel;

#[derive(Component)]
pub struct CompassLabel {
    direction: Vec2,
    sprite_index: usize,
}

#[derive(Component)]
pub(super) struct CompassRose;

#[derive(Component)]
pub(super) struct CompassArtLoaded;

/// The rose has its owned face.
#[derive(Component)]
pub(super) struct CompassFacePainted;

#[derive(Component)]
pub(super) struct CompassDot {
    entity_id: u32,
}

#[derive(Component)]
pub struct CompassTrackPointer;

// untracked note 2026-09-09-compass-radar.md, visible output.
const COMPASS_PANEL_WIDTH_PX: f32 = 128.0;
/// The panel holds the rose and its labels. The rose centre sits low in it so
/// the clock row under the panel stays close to the rose, as in the reference.
const PANEL_HEIGHT_PX: f32 = 48.0;
const CENTER_X_PX: f32 = 71.0;
const CENTER_Y_PX: f32 = 32.0;
const RADAR_RADIUS_PX: f32 = 39.0;
/// Short-axis over long-axis ratio of the rose and of the dot offsets.
const RADAR_FLATTENING: f32 = 0.44;
const CARDINAL_RADIUS_PX: f32 = 45.5;
const CARDINAL_SIZE_PX: f32 = 13.0;
const DOT_DIAMETER_PX: f32 = 4.0;
/// Dot offset on the long axis per yalm; the reference dot reaches 44 px at the cutoff.
const RADAR_PX_PER_YALM: f32 = 2.0;
/// Dot range of every kind: 36 yalm with NIN as main or support job, else 0.8 of it
/// (reference setup 0x10220570, constants 0x103355b4 and 0x1032aa34).
const RADAR_RANGE_YALMS: f32 = 28.8;
const NIN_RADAR_RANGE_YALMS: f32 = 36.0;
/// Dots keep their full fade byte to this share of the range (0x1032aa08).
const RADAR_FADE_START_SHARE: f32 = 0.5;
/// The fade byte of a near dot, and the loaded alpha of the dot sprite's vertices.
const DOT_FADE_FULL: f32 = 128.0;
const DOT_SPRITE_ALPHA: u32 = 145;
/// Height difference where a dot starts to dim, and where it is gone.
const RADAR_HEIGHT_FADE_START_YALMS: f32 = 2.0;
const RADAR_HEIGHT_LIMIT_YALMS: f32 = 4.0;
const NORTH_FALLBACK_COLOR: Color = Color::srgb(0.95, 0.30, 0.30);
/// The other three letters and their outlines are translucent, as the reference's are.
const CARDINAL_FILL_ALPHA: f32 = 0.75;
const CARDINAL_STROKE_ALPHA: f32 = 0.3;
const ROSE_HUB_COLOR: Color = Color::Srgba(Srgba {
    alpha: 0.35,
    ..css::GHOST_WHITE
});
/// The hub's place in the disc, as fractions of its square.
const ROSE_HUB_RECT: Rect = Rect {
    min: Vec2::splat(0.47),
    max: Vec2::splat(0.53),
};
// untracked note 2026-09-09-compass-radar.md, installed DAT entries.
const COMPASS_GROUP: &str = "menu    compass ";
const ROSE_SPRITE_INDEX: usize = 0;
const CARDINALS: [(&str, Vec2, usize); 4] = [
    ("N", Vec2::NEG_Y, 4),
    ("S", Vec2::Y, 3),
    ("E", Vec2::X, 1),
    ("W", Vec2::NEG_X, 2),
];

#[cfg(not(target_arch = "wasm32"))]
const TRACK_POINTER_SIZE: Vec2 = Vec2::new(12.0, 10.0);
const TRACK_POINTER_GAP_PX: f32 = 4.0;

fn centered_node(offset: Vec2, size: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(CENTER_X_PX + offset.x - size.x * 0.5),
        top: pt(CENTER_Y_PX + offset.y - size.y * 0.5),
        width: pt(size.x),
        height: pt(size.y),
        ..default()
    }
}

/// The tracking arrow is a small downward-pointing triangle, sitting just
/// outside the flattened rim. It stays upright and only moves around the rim
/// (docs/wide-scan-tracking-observations-20261120.json). The shape is a
/// Kuluu-owned mask that [`assign_track_pointer_art`] fills in, tinted by the
/// node colour.
#[cfg(not(target_arch = "wasm32"))]
fn spawn_track_pointer_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        CompassTrackPointer,
        Node {
            display: Display::None,
            ..centered_node(Vec2::ZERO, TRACK_POINTER_SIZE)
        },
        ImageNode {
            color: theme::TRACK_ARROW,
            image_mode: NodeImageMode::Stretch,
            ..default()
        },
        bevy::picking::Pickable::IGNORE,
    ));
}

/// Coverage of a triangle with its apex at the bottom centre and its base on
/// the top edge, as an RGBA mask `side` pixels square.
#[cfg(not(target_arch = "wasm32"))]
fn down_triangle_mask(side: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let mut hit = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let u = (x * SAMPLES + sx) as f32 / (side * SAMPLES) as f32;
                    let v = (y * SAMPLES + sy) as f32 / (side * SAMPLES) as f32;
                    // The half-width shrinks from 0.5 at the top to 0 at the apex.
                    if (u - 0.5).abs() <= 0.5 * (1.0 - v) {
                        hit += 1;
                    }
                }
            }
            let alpha = (hit * 255 / (SAMPLES * SAMPLES)) as u8;
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    data
}

/// Give a new tracking arrow its triangle mask.
#[cfg(not(target_arch = "wasm32"))]
pub fn assign_track_pointer_art(
    mut images: ResMut<Assets<Image>>,
    mut arrows: Query<&mut ImageNode, Added<CompassTrackPointer>>,
) {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    const SIDE: u32 = 64;
    for mut node in &mut arrows {
        node.image = images.add(Image::new(
            Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            down_triangle_mask(SIDE),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));
    }
}

/// Draws the Kuluu-owned hub inside the disc node.
fn spawn_owned_rose(rose: &mut ChildSpawnerCommands) {
    let size = ROSE_HUB_RECT.size();
    rose.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(ROSE_HUB_RECT.min.x * 100.0),
            top: Val::Percent(ROSE_HUB_RECT.min.y * 100.0),
            width: Val::Percent(size.x * 100.0),
            height: Val::Percent(size.y * 100.0),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(ROSE_HUB_COLOR),
        bevy::picking::Pickable::IGNORE,
    ));
}

/// Gives a new rose its face and softens its letters. With the byte-space pass the face blends
/// in display bytes; without it, the ordinary UI draws the linear-light match.
pub(super) fn paint_compass_face(
    mut commands: Commands,
    byte_space: Option<Res<ByteSpaceUiAvailable>>,
    images: Option<ResMut<Assets<Image>>>,
    mut faces: Local<Option<(bool, Handle<Image>)>>,
    roses: Query<Entity, (With<CompassRose>, Without<CompassFacePainted>)>,
    labels: Query<(&CompassLabel, &Children)>,
    wrappers: Query<&Children>,
    mut strokes: Query<&mut TextColor, With<style::OutlineStroke>>,
) {
    use bevy::render::render_resource::TextureFormat;
    let Some(mut images) = images else { return };
    let in_bytes = byte_space.is_some_and(|pass| pass.core_2d || pass.core_3d);
    for rose in &roses {
        let image = match faces.as_ref() {
            Some((cached, image)) if *cached == in_bytes => image.clone(),
            _ => {
                let image = images.add(if in_bytes {
                    face::face_image(&face::BYTE_FACE, TextureFormat::Rgba8Unorm)
                } else {
                    face::face_image(&face::LINEAR_FACE, TextureFormat::Rgba8UnormSrgb)
                });
                *faces = Some((in_bytes, image.clone()));
                image
            }
        };
        let mut rose = commands.entity(rose);
        rose.insert(CompassFacePainted);
        if in_bytes {
            rose.insert(ByteSpaceUiQuad {
                prepared: PreparedUiQuad {
                    image,
                    rect: Rect::from_center_size(Vec2::ZERO, Vec2::splat(RADAR_RADIUS_PX * 2.0)),
                    rotation: Rot2::IDENTITY,
                    uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
                    loaded_colors: [[FACE_CORNER_BYTE; 4]; 4],
                    material: None,
                },
                tint_argb: DOT_NEUTRAL_TINT,
                blend: ByteSpaceUiBlend::SourceAlphaOver,
            });
        } else {
            rose.insert(ImageNode {
                image_mode: NodeImageMode::Stretch,
                ..ImageNode::new(image)
            });
        }
        for (label, children) in &labels {
            if label.direction == Vec2::NEG_Y {
                continue;
            }
            for wrapper in children {
                for layer in wrappers.get(*wrapper).into_iter().flatten() {
                    if let Ok(mut color) = strokes.get_mut(*layer) {
                        color.0 = color.0.with_alpha(CARDINAL_STROKE_ALPHA);
                    }
                }
            }
        }
    }
}

pub fn spawn_compass_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        CompassPanel,
        Node {
            flex_shrink: 0.0,
            width: pt(COMPASS_PANEL_WIDTH_PX),
            height: pt(PANEL_HEIGHT_PX),
            ..default()
        },
        bevy::picking::Pickable::IGNORE,
    ))
    .with_children(|p| {
        p.spawn((
            centered_node(Vec2::ZERO, Vec2::splat(RADAR_RADIUS_PX * 2.0)),
            UiTransform::from_scale(Vec2::new(1.0, RADAR_FLATTENING)),
        ))
        .with_children(|disc| {
            disc.spawn((
                CompassRose,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                UiTransform::default(),
            ))
            .with_children(spawn_owned_rose);
        });
        for (label, direction, sprite_index) in CARDINALS {
            p.spawn((
                CompassLabel {
                    direction,
                    sprite_index,
                },
                centered_node(Vec2::ZERO, Vec2::splat(CARDINAL_SIZE_PX)),
            ))
            .with_children(|letter| {
                style::spawn_outlined(
                    letter,
                    Node::default(),
                    super::typography::CatalogueItalic,
                    label,
                    CARDINAL_SIZE_PX,
                    if label == "N" {
                        NORTH_FALLBACK_COLOR
                    } else {
                        theme::TEXT.with_alpha(CARDINAL_FILL_ALPHA)
                    },
                );
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        spawn_track_pointer_as_child(p);
        super::weather_icon::spawn_weather_icon_as_child(p);
    });
}

fn spawn_art(commands: &mut Commands, entity: Entity, quads: Vec<UiElementQuad>) {
    let min = quads
        .iter()
        .map(|q| q.rect.min)
        .fold(Vec2::splat(f32::INFINITY), Vec2::min);
    let max = quads
        .iter()
        .map(|q| q.rect.max)
        .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max);
    let span = max - min;
    commands
        .entity(entity)
        .insert(CompassArtLoaded)
        .with_children(|art| {
            for quad in quads {
                let offset = (quad.rect.min - min) / span;
                let size = quad.rect.size() / span;
                art.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(offset.x * 100.0),
                        top: Val::Percent(offset.y * 100.0),
                        width: Val::Percent(size.x * 100.0),
                        height: Val::Percent(size.y * 100.0),
                        ..default()
                    },
                    ImageNode {
                        color: quad.color,
                        ..ImageNode::new(quad.image)
                    },
                    bevy::picking::Pickable::IGNORE,
                ));
            }
        });
}

/// Comparison-only: swaps the owned rose and cardinals for the installed art.
pub(super) fn update_compass_art(
    mut commands: Commands,
    mut atlas: ResMut<UiElementAtlas>,
    dat_root: Res<UiElementDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut rose: Query<(Entity, &mut Node), (With<CompassRose>, Without<CompassArtLoaded>)>,
    labels: Query<(Entity, &CompassLabel, &Children), Without<CompassArtLoaded>>,
) {
    if dat_root.0.is_none() {
        return;
    }
    for (entity, mut node) in &mut rose {
        if let Some(quads) =
            atlas.ensure_element(COMPASS_GROUP, ROSE_SPRITE_INDEX, &dat_root, &mut images)
        {
            node.border = UiRect::ZERO;
            commands
                .entity(entity)
                .remove::<(ByteSpaceUiQuad, ImageNode)>()
                .despawn_children();
            spawn_art(&mut commands, entity, quads);
        }
    }
    for (entity, label, children) in &labels {
        if let Some(quads) =
            atlas.ensure_element(COMPASS_GROUP, label.sprite_index, &dat_root, &mut images)
        {
            for child in children {
                commands.entity(*child).despawn();
            }
            spawn_art(&mut commands, entity, quads);
        }
    }
}

fn camera_facing(camera: &GlobalTransform) -> Option<Vec2> {
    let forward = camera.forward();
    Vec2::new(forward.x, forward.z).try_normalize()
}

/// The alpha a dot adds with, or `None` beyond the range. The reference draw (0x102219c0)
/// fades a byte linearly from half the range to nothing at its edge, scales it by the
/// height factor, and its sprite stage turns it into (145 * byte >> 7) * 2 of 255, so a
/// near dot stays at full strength.
fn dot_strength(distance: f32, range: f32, height_opacity: f32) -> Option<f32> {
    if distance.is_nan() || distance > range {
        return None;
    }
    let start = range * RADAR_FADE_START_SHARE;
    let past = ((distance - start) / (range - start)).clamp(0.0, 1.0);
    let fade = (DOT_FADE_FULL * (1.0 - past)) as u32;
    let fade = (fade as f32 * height_opacity) as u32;
    Some((((DOT_SPRITE_ALPHA * fade) >> 7) * 2).min(255) as f32 / 255.0)
}

fn radar_offset(facing: Vec2, delta: Vec2) -> Vec2 {
    let right = Vec2::new(-facing.y, facing.x);
    Vec2::new(delta.dot(right), -delta.dot(facing) * RADAR_FLATTENING)
}

pub(super) fn update_compass(
    camera: Query<&GlobalTransform, With<OperatorCamera>>,
    mut labels: Query<(&CompassLabel, &mut Node)>,
    mut rose: Query<&mut UiTransform, With<CompassRose>>,
    presence: Query<&CompassPresence>,
) {
    let Some(facing) = camera.single().ok().and_then(camera_facing) else {
        return;
    };
    let level = drawn_level(&presence);
    let facing = turned(facing, level);
    for (label, mut node) in &mut labels {
        let offset = radar_offset(facing, label.direction * CARDINAL_RADIUS_PX) * level;
        let position = centered_node(offset, Vec2::splat(CARDINAL_SIZE_PX));
        if node.left != position.left || node.top != position.top {
            node.left = position.left;
            node.top = position.top;
        }
    }
    for mut transform in &mut rose {
        let rotation = Rot2::radians(track_pointer_theta(facing, Vec2::NEG_Y));
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
        if transform.scale != Vec2::splat(level) {
            transform.scale = Vec2::splat(level);
        }
    }
}

/// Texel at the core of the dot sprite (`menu    compass ` element 5, texture
/// `menu    marker`): one red disc that every kind of dot tints.
const DOT_SPRITE_TEXEL: [u32; 3] = [255, 56, 49];

/// What a dot of packed RGB `tint` adds to the screen at full strength: the sprite texel
/// times the tint, doubled by the reference's texture stage.
const fn dot_color(tint: u32) -> Color {
    const fn channel(texel: u32, tint: u32) -> u8 {
        let value = texel * (tint & 0xff) * 2 / 255;
        if value > 255 {
            255
        } else {
            value as u8
        }
    }
    Color::srgb_u8(
        channel(DOT_SPRITE_TEXEL[0], tint >> 16),
        channel(DOT_SPRITE_TEXEL[1], tint >> 8),
        channel(DOT_SPRITE_TEXEL[2], tint),
    )
}

// Vertex tints of the reference draw (0x102219c0). The dead monster tint is not yet seen
// live.
const PC_DOT_COLOR: Color = dot_color(0x0040f0);
const PARTY_DOT_COLOR: Color = dot_color(0x3060e0);
const PET_DOT_COLOR: Color = dot_color(0x30d000);
const NPC_DOT_COLOR: Color = dot_color(0x00b040);
const MOB_DOT_COLOR: Color = dot_color(0x808080);
const DEAD_MOB_DOT_COLOR: Color = dot_color(0x206060);
/// The background that a dot is composed over when the UI must draw it source-over.
const DOT_UNLIT_BACKGROUND: f32 = 110.0 / 255.0;

/// The byte-space quad tint that leaves the loaded corner colour as it is.
const DOT_NEUTRAL_TINT: u32 = 0x8080_8080;
/// The corner byte that leaves a face texel as it is after the byte-space stage doubles it.
const FACE_CORNER_BYTE: u8 = 128;
/// The corner byte that the byte-space stage doubles to a full channel.
const DOT_HALF_CHANNEL: f32 = 127.5;
const DOT_MASK_SIDE: u32 = 16;

/// Coverage of a disc that fills a square `side` texels wide, as a white RGBA mask.
fn disc_mask(side: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let mut hit = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let u = (x * SAMPLES + sx) as f32 + 0.5;
                    let v = (y * SAMPLES + sy) as f32 + 0.5;
                    let radius = (side * SAMPLES) as f32 * 0.5;
                    if Vec2::new(u - radius, v - radius).length() <= radius {
                        hit += 1;
                    }
                }
            }
            let alpha = (hit * 255 / (SAMPLES * SAMPLES)) as u8;
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    data
}

fn dot_mask_image() -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    Image::new(
        Extent3d {
            width: DOT_MASK_SIDE,
            height: DOT_MASK_SIDE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        disc_mask(DOT_MASK_SIDE),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

/// How a dot of `color` is drawn. With a `mask` it adds to the displayed bytes by its
/// alpha, as the reference sprite blends (source alpha, one). Without the byte-space pass
/// the UI draws source-over, with the colour the dot would reach over a middle grey.
fn dot_paint(color: Color, mask: Option<&Handle<Image>>) -> (Color, Option<ByteSpaceUiQuad>) {
    let Some(mask) = mask else {
        let added = color.to_srgba();
        let [red, green, blue] = [added.red, added.green, added.blue]
            .map(|channel| (channel + DOT_UNLIT_BACKGROUND).min(1.0));
        return (Color::srgba(red, green, blue, added.alpha), None);
    };
    let stored = color.to_srgba();
    let corner = [stored.red, stored.green, stored.blue, stored.alpha]
        .map(|channel| (channel.clamp(0.0, 1.0) * DOT_HALF_CHANNEL).round() as u8);
    let quad = ByteSpaceUiQuad {
        prepared: PreparedUiQuad {
            image: mask.clone(),
            rect: Rect::from_center_size(Vec2::ZERO, Vec2::splat(DOT_DIAMETER_PX)),
            rotation: Rot2::IDENTITY,
            uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
            loaded_colors: [corner; 4],
            material: None,
        },
        tint_argb: DOT_NEUTRAL_TINT,
        blend: ByteSpaceUiBlend::SourceAlphaAdditive,
    };
    (Color::NONE, Some(quad))
}

/// Jobs whose Compass draws monster dots: THF, BST, RNG, NIN, SMN and BLU.
fn job_has_enemy_radar(job: u8) -> bool {
    matches!(
        ffxi_vocab::job_names::abbrev(u16::from(job)),
        Some("THF" | "BST" | "RNG" | "NIN" | "SMN" | "BLU")
    )
}

fn job_is_ninja(job: u8) -> bool {
    ffxi_vocab::job_names::abbrev(u16::from(job)) == Some("NIN")
}

const MOB_SCALE: f32 = 0.8;
const NIN_MOB_SCALE: f32 = 1.0;

/// What the Compass decided about monster dots when it last appeared
/// (docs/alliance-map-marker-research-20261202.md, "Compass monster dots").
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MobGate {
    enabled: bool,
    range: f32,
    /// Recorded for the Compass scale; its effect on dot placement is not observed yet.
    #[allow(dead_code)]
    scale: f32,
}

impl MobGate {
    /// The main job counts when it is in the set. The support job counts only with a
    /// non-zero support level. NIN as main or support, whatever the support level,
    /// widens the range.
    fn for_jobs(jobs: kuluu_render_core::snapshot::SelfJobs) -> Self {
        let enabled = job_has_enemy_radar(jobs.main)
            || (jobs.sub_level != 0 && job_has_enemy_radar(jobs.sub));
        let ninja = job_is_ninja(jobs.main) || job_is_ninja(jobs.sub);
        let (range, scale) = if ninja {
            (NIN_RADAR_RANGE_YALMS, NIN_MOB_SCALE)
        } else {
            (RADAR_RANGE_YALMS, MOB_SCALE)
        };
        Self {
            enabled,
            range,
            scale,
        }
    }
}

/// The monster gate, kept from the moment the Compass appeared. The reference
/// evaluates the jobs once per appearance, so a job change while the Compass
/// shows leaves the gate stale until a zone-in or a Map close.
#[derive(Resource, Default)]
pub struct CompassMobLatch {
    gate: Option<MobGate>,
    zone_generation: u64,
}

impl CompassMobLatch {
    /// Update the latch for this frame. `shown` is whether the Compass is on screen.
    fn step(
        &mut self,
        shown: bool,
        zone_generation: u64,
        jobs: Option<kuluu_render_core::snapshot::SelfJobs>,
    ) {
        if !shown || self.zone_generation != zone_generation {
            self.gate = None;
        }
        self.zone_generation = zone_generation;
        if shown && self.gate.is_none() {
            self.gate = jobs.map(MobGate::for_jobs);
        }
    }
}

/// A marker-class body, such as a home point or an auction counter, can be targeted but has
/// no Compass dot. The reference draw (0x102219c0) asks its actor test (0x10098210), which
/// rejects a standard look with such a model id and reads no position-word bit. A player
/// drawn as one whole model is not a standard look there.
fn omitted_from_radar(
    kind: EntityKind,
    record: &kuluu_render_core::entity_table::EntityRecord,
) -> bool {
    kind != EntityKind::Pc && record.entity.marker_class_model()
}

/// Dot opacity for a height difference from the player, or `None` for no dot.
/// The reference compass draw (0x102219c0) applies this to every kind of dot:
/// full to 2 yalms above or below, then linear to nothing at 4.
fn radar_height_opacity(height: f32) -> Option<f32> {
    let height = height.abs();
    if height.is_nan() || height >= RADAR_HEIGHT_LIMIT_YALMS {
        return None;
    }
    let span = RADAR_HEIGHT_LIMIT_YALMS - RADAR_HEIGHT_FADE_START_YALMS;
    let past = ((height - RADAR_HEIGHT_FADE_START_YALMS) / span).max(0.0);
    Some(1.0 - past)
}

/// A dead monster stays on the Compass, dimmed, though it is no longer targetable.
fn dead_monster(kind: EntityKind, record: &kuluu_render_core::entity_table::EntityRecord) -> bool {
    kind == EntityKind::Mob && record.is_dead()
}

fn radar_color(
    kind: EntityKind,
    id: u32,
    party: &[PartyMember],
    mobs: Option<MobGate>,
    dead: bool,
) -> Option<Color> {
    match kind {
        EntityKind::Pc if party.iter().any(|m| m.id == id) => Some(PARTY_DOT_COLOR),
        EntityKind::Pc => Some(PC_DOT_COLOR),
        EntityKind::Npc => Some(NPC_DOT_COLOR),
        EntityKind::Pet => Some(PET_DOT_COLOR),
        EntityKind::Mob if mobs.is_some_and(|gate| gate.enabled) => Some(if dead {
            DEAD_MOB_DOT_COLOR
        } else {
            MOB_DOT_COLOR
        }),
        EntityKind::Mob | EntityKind::Other => None,
    }
}

pub(super) fn update_compass_dots(
    mut commands: Commands,
    panel: Query<Entity, With<CompassPanel>>,
    camera: Query<&GlobalTransform, With<OperatorCamera>>,
    self_position: Query<&Transform, With<IsSelf>>,
    entities: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    table: Res<EntityTable>,
    scene: Res<SceneState>,
    input_mode: Option<Res<kuluu_render_ui::input_mode::InputMode>>,
    mut latch: ResMut<CompassMobLatch>,
    byte_space: Option<Res<ByteSpaceUiAvailable>>,
    images: Option<ResMut<Assets<Image>>>,
    mut mask: Local<Option<Handle<Image>>>,
    mut dots: Query<(
        Entity,
        &CompassDot,
        &mut Node,
        &mut BackgroundColor,
        Option<&mut ByteSpaceUiQuad>,
    )>,
    presence: Query<&CompassPresence>,
) {
    let Ok(parent) = panel.single() else { return };
    let level = drawn_level(&presence);
    let basis = camera
        .single()
        .ok()
        .and_then(camera_facing)
        .zip(self_position.single().ok().map(|shown| {
            // A running event draws the player apart from its own position.
            match scene.snapshot.self_drawn_pos {
                Some(_) => Transform::from_translation(kuluu_render_core::coords::ffxi_to_bevy(
                    scene.snapshot.self_pos.pos,
                )),
                None => *shown,
            }
        }));
    let mut pending = HashMap::new();
    // A job fallback without the support job would latch a wrong gate before CLISTATUS arrives.
    let jobs = kuluu_render_core::snapshot::self_jobs_with_support(&scene.snapshot);
    // The Map hides the Compass; closing it shows the Compass again. The
    // Emote List window hides it too.
    let emote_list_hides = input_mode
        .as_deref()
        .is_some_and(|mode| crate::hud::emote_list::shown_stack(mode).is_some());
    #[cfg(not(target_arch = "wasm32"))]
    let map_hides = emote_list_hides
        || input_mode
            .as_deref()
            .is_some_and(crate::hud::map_screen::map_open);
    // Wasm omits the map presenter, so it cannot hide the Compass.
    #[cfg(target_arch = "wasm32")]
    let map_hides = emote_list_hides;
    latch.step(
        basis.is_some() && jobs.is_some() && !map_hides,
        scene.snapshot.zone_generation,
        jobs,
    );
    if let Some((facing, self_transform)) = basis {
        for (transform, entity) in &entities {
            let Some(record) = table.get(entity.id) else {
                continue;
            };
            if record.hidden_apart_from_actor_limit()
                || record.invis_flag()
                || record.name_hidden()
                || !(record.entity.is_targetable() || dead_monster(entity.kind, record))
                || omitted_from_radar(entity.kind, record)
            {
                continue;
            }
            let separation = transform.translation - self_transform.translation;
            let delta = separation.xz();
            if !delta.is_finite() {
                continue;
            }
            let Some(height_opacity) = radar_height_opacity(separation.y) else {
                continue;
            };
            let range = latch.gate.map_or(RADAR_RANGE_YALMS, |gate| gate.range);
            let Some(strength) = dot_strength(delta.length(), range, height_opacity) else {
                continue;
            };
            let offset = radar_offset(turned(facing, level), delta) * RADAR_PX_PER_YALM * level;
            let Some(color) = radar_color(
                entity.kind,
                entity.id,
                &scene.snapshot.party,
                latch.gate,
                record.is_dead(),
            ) else {
                continue;
            };
            pending.insert(entity.id, (offset, color.with_alpha(strength * level)));
        }
    }
    let mask = images
        .filter(|_| byte_space.is_some_and(|pass| pass.core_2d || pass.core_3d))
        .map(|mut images| {
            mask.get_or_insert_with(|| images.add(dot_mask_image()))
                .clone()
        });
    for (entity, dot, mut node, mut color, shown) in &mut dots {
        if let Some((offset, fill)) = pending.remove(&dot.entity_id) {
            let position = centered_node(offset, Vec2::splat(DOT_DIAMETER_PX));
            if node.left != position.left || node.top != position.top {
                node.left = position.left;
                node.top = position.top;
            }
            let (fill, quad) = dot_paint(fill, mask.as_ref());
            if color.0 != fill {
                color.0 = fill;
            }
            match (quad, shown) {
                (Some(quad), Some(mut shown)) => {
                    if shown.prepared.loaded_colors != quad.prepared.loaded_colors {
                        *shown = quad;
                    }
                }
                (Some(quad), None) => {
                    commands.entity(entity).insert(quad);
                }
                (None, _) => {}
            }
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (entity_id, (offset, color)) in pending {
        let (fill, quad) = dot_paint(color, mask.as_ref());
        let mut dot = commands.spawn((
            CompassDot { entity_id },
            Node {
                border_radius: BorderRadius::MAX,
                ..centered_node(offset, Vec2::splat(DOT_DIAMETER_PX))
            },
            BackgroundColor(fill),
            bevy::picking::Pickable::IGNORE,
            ChildOf(parent),
        ));
        if let Some(quad) = quad {
            dot.insert(quad);
        }
    }
}

pub fn track_pointer_theta(facing_xz: Vec2, to_target_xz: Vec2) -> f32 {
    let cross = facing_xz.x * to_target_xz.y - facing_xz.y * to_target_xz.x;
    let dot = facing_xz.dot(to_target_xz);
    cross.atan2(dot)
}

/// Where the tracking arrow sits relative to the compass center: on the
/// flattened rim, in the camera-relative direction of the target.
pub fn track_pointer_offset(facing_xz: Vec2, to_target_xz: Vec2) -> Option<Vec2> {
    let direction = to_target_xz.try_normalize()?;
    facing_xz.try_normalize()?;
    Some(radar_offset(
        facing_xz.normalize(),
        direction * (RADAR_RADIUS_PX + TRACK_POINTER_GAP_PX),
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn update_compass_track_pointer(
    scene_state: Res<SceneState>,
    tracking: Option<Res<crate::hud::widescan_tracking::WideScanTracking>>,
    cam_q: Query<&GlobalTransform, With<OperatorCamera>>,
    q_self: Query<&Transform, With<IsSelf>>,
    q_entities: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    mut ptr_q: Query<&mut Node, With<CompassTrackPointer>>,
    presence: Query<&CompassPresence>,
) {
    let level = drawn_level(&presence);
    let tracked = tracking
        .as_deref()
        .and_then(|t| t.effective(scene_state.snapshot.widescan.tracked));
    let offset = crate::hud::map_screen::tracked_world(tracked, |act_index| {
        q_entities
            .iter()
            .find(|(_, we)| we.act_index == act_index)
            .map(|(t, _)| t.translation)
    })
    .zip(q_self.single().ok())
    .zip(cam_q.single().ok())
    .and_then(|((target, self_t), cam)| {
        let to_target = target - self_t.translation;
        let f3 = cam.forward();
        let facing = turned(Vec2::new(f3.x, f3.z), level);
        track_pointer_offset(facing, Vec2::new(to_target.x, to_target.z)).map(|at| at * level)
    });

    for mut node in ptr_q.iter_mut() {
        match offset {
            Some(offset) => {
                let at = centered_node(offset, TRACK_POINTER_SIZE);
                if node.left != at.left || node.top != at.top {
                    node.left = at.left;
                    node.top = at.top;
                }
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

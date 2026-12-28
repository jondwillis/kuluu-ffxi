use crate::hud::style::pt;
use std::collections::HashMap;

use bevy::color::palettes::css;
use bevy::prelude::*;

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
/// Measured cutoff between 22 and 22.5 yalm; a dot at the cutoff is still drawn.
const RADAR_RANGE_YALMS: f32 = 22.0;
/// Dots keep full opacity up to this distance, then dim linearly.
const RADAR_FADE_START_YALMS: f32 = 16.0;
/// Opacity of a dot at the cutoff, measured as about half at 21.5 yalm.
const RADAR_EDGE_OPACITY: f32 = 0.5;
/// Height difference where a dot starts to dim, and where it is gone.
const RADAR_HEIGHT_FADE_START_YALMS: f32 = 2.0;
const RADAR_HEIGHT_LIMIT_YALMS: f32 = 4.0;
const ROSE_FALLBACK_COLOR: Color = Color::srgba(0.65, 0.70, 0.80, 0.25);
const NORTH_FALLBACK_COLOR: Color = Color::srgb(0.95, 0.30, 0.30);
const ROSE_SPIKE_COLOR: Color = Color::Srgba(Srgba {
    alpha: 0.22,
    ..css::LIGHT_STEEL_BLUE
});
const ROSE_NORTH_SPIKE_COLOR: Color = Color::Srgba(Srgba {
    alpha: 0.30,
    ..css::TOMATO
});
const ROSE_HUB_COLOR: Color = Color::Srgba(Srgba {
    alpha: 0.35,
    ..css::GHOST_WHITE
});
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

/// One lens-shaped spike of the owned rose, placed in the rose's own square
/// as fractions of the disc. `turn` is in degrees.
struct RoseSpike {
    rect: (f32, f32, f32, f32),
    turn: f32,
    color: Color,
}

/// Four cardinal spikes (north tinted), two diagonal spikes and a hub.
const ROSE_SPIKES: [RoseSpike; 6] = [
    RoseSpike {
        rect: (0.4825, 0.04, 0.035, 0.46),
        turn: 0.0,
        color: ROSE_NORTH_SPIKE_COLOR,
    },
    RoseSpike {
        rect: (0.4825, 0.50, 0.035, 0.46),
        turn: 0.0,
        color: ROSE_SPIKE_COLOR,
    },
    RoseSpike {
        rect: (0.04, 0.4825, 0.92, 0.035),
        turn: 0.0,
        color: ROSE_SPIKE_COLOR,
    },
    RoseSpike {
        rect: (0.20, 0.485, 0.60, 0.03),
        turn: 45.0,
        color: ROSE_SPIKE_COLOR,
    },
    RoseSpike {
        rect: (0.20, 0.485, 0.60, 0.03),
        turn: -45.0,
        color: ROSE_SPIKE_COLOR,
    },
    RoseSpike {
        rect: (0.47, 0.47, 0.06, 0.06),
        turn: 0.0,
        color: ROSE_HUB_COLOR,
    },
];

/// Draws the Kuluu-owned rose spikes and hub inside the disc node.
fn spawn_owned_rose(rose: &mut ChildSpawnerCommands) {
    for spike in ROSE_SPIKES {
        let (left, top, width, height) = spike.rect;
        rose.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(left * 100.0),
                top: Val::Percent(top * 100.0),
                width: Val::Percent(width * 100.0),
                height: Val::Percent(height * 100.0),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(spike.color),
            UiTransform::from_rotation(Rot2::degrees(spike.turn)),
            bevy::picking::Pickable::IGNORE,
        ));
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
                    border: UiRect::all(pt(1.0)),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BorderColor::all(ROSE_FALLBACK_COLOR),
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
                        theme::TEXT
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
            commands.entity(entity).despawn_children();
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

/// Dot opacity at a horizontal distance, or `None` beyond the cutoff.
#[cfg(test)]
fn radar_opacity(distance: f32) -> Option<f32> {
    radar_opacity_within(distance, RADAR_RANGE_YALMS)
}

/// As [`radar_opacity`] for a dot with its own range. The player and NPC dots keep their
/// measured 16 yalm start and half-opacity edge. Monster dots at the NIN range stay full to
/// 22 yalm and fade to nothing at 36. The THF range is not measured: its dots fade from half
/// the range to half opacity.
fn radar_opacity_within(distance: f32, range: f32) -> Option<f32> {
    if distance.is_nan() || distance > range {
        return None;
    }
    let (fade_start, edge_opacity) = if range == RADAR_RANGE_YALMS {
        (RADAR_FADE_START_YALMS, RADAR_EDGE_OPACITY)
    } else if range == NIN_MOB_RANGE_YALMS {
        (NIN_MOB_FADE_START_YALMS, NIN_MOB_EDGE_OPACITY)
    } else {
        (range * 0.5, RADAR_EDGE_OPACITY)
    };
    let past = ((distance - fade_start) / (range - fade_start)).clamp(0.0, 1.0);
    Some(1.0 - (1.0 - edge_opacity) * past)
}

fn radar_offset(facing: Vec2, delta: Vec2) -> Vec2 {
    let right = Vec2::new(-facing.y, facing.x);
    Vec2::new(delta.dot(right), -delta.dot(facing) * RADAR_FLATTENING)
}

pub(super) fn update_compass(
    camera: Query<&GlobalTransform, With<OperatorCamera>>,
    mut labels: Query<(&CompassLabel, &mut Node)>,
    mut rose: Query<&mut UiTransform, With<CompassRose>>,
) {
    let Some(facing) = camera.single().ok().and_then(camera_facing) else {
        return;
    };
    for (label, mut node) in &mut labels {
        let offset = radar_offset(facing, label.direction * CARDINAL_RADIUS_PX);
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
    }
}

// The PC and NPC dots are translucent pale tints. On the reference compass over a neutral
// grey of 110, the PC dot peaks at (121, 151, 227) and the NPC dot at (120, 204, 148).
// Alpha 0.85 is the round value near the lowest alpha (0.81) that keeps the blue source
// in gamut; the sources below reproduce both peaks on that background. A live mob dot reads
// (233, 127, 123) on the reference, targeted or not. The reference party dot reads
// (92, 16, 0) above the PC dot of the same frame, with blue saturated
// (docs/compass-charges-party-paired-observations-survey-b64a-w88-20261227.json). Its
// source puts that difference on the PC peak. The pet tint keeps an unverified legacy value.
const DOT_ALPHA: f32 = 0.85;
const PC_DOT_COLOR: Color = Color::srgba(0.48, 0.62, 0.97, DOT_ALPHA);
const NPC_DOT_COLOR: Color = Color::srgba(0.48, 0.86, 0.61, DOT_ALPHA);
const PARTY_DOT_COLOR: Color = Color::srgba(0.92, 0.69, 0.96, DOT_ALPHA);
const PET_DOT_COLOR: Color = Color::srgb(1.0, 1.0, 0.2);
const MOB_DOT_COLOR: Color = Color::srgb_u8(233, 127, 123);

/// The byte-space quad tint that leaves the loaded corner colour as it is.
const DOT_NEUTRAL_TINT: u32 = 0x8080_8080;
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

/// How a dot of `color` is drawn. With a `mask` it blends on the displayed bytes, as the
/// reference blends its dots and as the dot colours and fades were measured. Without the
/// byte-space pass the UI draws it, and a faded dot reads stronger.
fn dot_paint(color: Color, mask: Option<&Handle<Image>>) -> (Color, Option<ByteSpaceUiQuad>) {
    let Some(mask) = mask else {
        return (color, None);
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
        blend: ByteSpaceUiBlend::SourceAlphaOver,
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

/// Range of monster dots for a job without NIN.
const MOB_RANGE_YALMS: f32 = 28.8;
const MOB_SCALE: f32 = 0.8;
/// Range and scale when the main or support job is NIN.
const NIN_MOB_RANGE_YALMS: f32 = 36.0;
const NIN_MOB_SCALE: f32 = 1.0;
/// Fit to the reference dot at 23, 26, 30, 33, 34 and 35.5 yalm as NIN.
const NIN_MOB_FADE_START_YALMS: f32 = 22.0;
const NIN_MOB_EDGE_OPACITY: f32 = 0.0;
/// Dead monster dots take this tint, from the reference binary; not yet seen live.
const DEAD_MOB_DOT_COLOR: Color = Color::srgba_u8(0x20, 0x60, 0x60, 217);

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
            (NIN_MOB_RANGE_YALMS, NIN_MOB_SCALE)
        } else {
            (MOB_RANGE_YALMS, MOB_SCALE)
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

/// An NPC whose position word keeps the server height (bit 0x8000), such as a
/// door or an auction counter, can be targeted but has no Compass dot
/// (docs/paired-questions-implement-d433-w259-20261227.json).
fn omitted_from_radar(
    kind: EntityKind,
    record: &kuluu_render_core::entity_table::EntityRecord,
) -> bool {
    kind == EntityKind::Npc
        && record
            .entity
            .position_update
            .is_some_and(|update| update.keeps_server_height)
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
) {
    let Ok(parent) = panel.single() else { return };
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
            let range = match (entity.kind, latch.gate) {
                (EntityKind::Mob, Some(gate)) => gate.range,
                _ => RADAR_RANGE_YALMS,
            };
            let Some(opacity) = radar_opacity_within(delta.length(), range) else {
                continue;
            };
            let offset = radar_offset(facing, delta) * RADAR_PX_PER_YALM;
            let Some(color) = radar_color(
                entity.kind,
                entity.id,
                &scene.snapshot.party,
                latch.gate,
                record.is_dead(),
            ) else {
                continue;
            };
            pending.insert(
                entity.id,
                (
                    offset,
                    color.with_alpha(color.alpha() * opacity * height_opacity),
                ),
            );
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
) {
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
        track_pointer_offset(Vec2::new(f3.x, f3.z), Vec2::new(to_target.x, to_target.z))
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

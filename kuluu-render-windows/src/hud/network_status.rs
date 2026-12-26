use crate::hud::style::pt;
use bevy::prelude::*;

use crate::hud::art::HudCursorArt;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;

const ARROW_PHASE_COUNT: usize = 4;
const NETMETER_GROUP: &str = "menu    netmeter";
/// Three colour families of [`ARROW_PHASE_COUNT`] phases, then one static shaft.
const NETMETER_ELEMENT_COUNT: usize = 13;
const NETMETER_STATIC_ELEMENT: usize = 12;
/// Where each arrow's row starts in the netmeter element's coordinates.
const SEND_ROW_Y: f32 = 8.0;
const RECV_ROW_Y: f32 = 17.0;
/// The reference's frame rate; an arrow phase step lasts whole frames.
const REFERENCE_FRAME_HZ: f64 = 30.0;
/// Health lost per extra frame in one arrow phase step
/// (docs/network-arrow-step-rate-implement-084c-w528-20261225.json).
const HEALTH_PER_STEP_FRAME: u8 = 10;

/// The network indicator: send and receive arrows, rates, and link health.
/// It reads `SceneState` counters and the shared [`NetStatusVisible`]
/// preference. Without this plugin no indicator spawns.
pub struct NetworkStatusPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl NetworkStatusPlugin {
    /// `schedule` spawns the indicator; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for NetworkStatusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetStatusVisible>()
            .add_systems(self.spawn_schedule, spawn_network_status)
            .add_systems(
                Update,
                (
                    update_network_status,
                    (
                        reset_arrow_provider,
                        load_owned_arrow_art,
                        load_network_arrow_art,
                        update_network_arrow_art,
                        update_owned_arrow_art,
                        update_owned_arrow_motion,
                    )
                        .chain(),
                    apply_net_status_visibility,
                ),
            );
    }
}

/// Whether the player wants the network indicator shown.
#[derive(Resource, Debug, Clone, Copy)]
pub struct NetStatusVisible(pub bool);

impl Default for NetStatusVisible {
    fn default() -> Self {
        Self(true)
    }
}

#[derive(Component)]
pub struct NetworkStatusPanel;

#[derive(Component)]
pub struct NetSendArrow;

#[derive(Component)]
pub struct NetRecvArrow;

#[derive(Component)]
pub struct NetPercentLabel;

#[derive(Component)]
pub struct NetworkTitle;

#[derive(Component)]
pub(super) struct NetRatePrefix;

#[derive(Component)]
pub struct NetSendLabel;

#[derive(Component)]
pub struct NetRecvLabel;

#[derive(Component)]
pub(super) struct ArrowArtSlot {
    send: bool,
}

#[derive(Component)]
pub(super) struct ArrowArtReady;

#[derive(Component)]
struct ArrowProvider(HudCursorArt);

#[derive(Component)]
struct ArrowProviderChild;

fn reset_arrow_provider(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    slots: Query<(Entity, &Children, &ArrowProvider), With<ArrowArtReady>>,
    provider_children: Query<(), With<ArrowProviderChild>>,
) {
    let selected = art.as_deref().copied().unwrap_or_default();
    for (entity, children, provider) in &slots {
        if provider.0 == selected {
            continue;
        }
        for child in children.iter() {
            if provider_children.contains(child) {
                commands.entity(child).despawn();
            } else {
                commands.entity(child).insert(Visibility::Inherited);
            }
        }
        commands
            .entity(entity)
            .remove::<(ArrowArtReady, ArrowProvider)>();
    }
}

#[derive(Component)]
pub(super) struct ArrowArtLayer {
    send: bool,
    stroke: bool,
    /// This layer's sprite in every netmeter element.
    elements: Vec<ArrowSprite>,
}

#[derive(Clone)]
struct ArrowSprite {
    image: Handle<Image>,
    rect: Rect,
}

fn arrow_row_y(send: bool) -> f32 {
    if send {
        SEND_ROW_Y
    } else {
        RECV_ROW_Y
    }
}

fn arrow_layer_node(send: bool, rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(rect.min.x),
        top: pt(rect.min.y - arrow_row_y(send)),
        width: pt(rect.width()),
        height: pt(rect.height()),
        ..default()
    }
}

fn spawn_arrow(parent: &mut ChildSpawnerCommands, send: bool) {
    parent
        .spawn((
            ArrowArtSlot { send },
            Node {
                width: pt(21.0),
                height: pt(8.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|slot| {
            if send {
                style::spawn_outlined(
                    slot,
                    Node::default(),
                    NetSendArrow,
                    "→",
                    9.0,
                    health_color(100),
                );
            } else {
                style::spawn_outlined(
                    slot,
                    Node::default(),
                    NetRecvArrow,
                    "←",
                    9.0,
                    health_color(100),
                );
            }
        });
}

#[derive(Component)]
struct OwnedArrowShaft {
    send: bool,
}

#[derive(Component)]
struct OwnedArrowHead {
    send: bool,
}

#[derive(Component)]
struct OwnedArrowHeadFill {
    send: bool,
}

/// A dark break in the shaft that travels toward the head.
#[derive(Component)]
struct OwnedArrowNotch {
    send: bool,
    index: usize,
}

/// A dark break that splits the shaft into dashes at zero health.
#[derive(Component)]
struct OwnedArrowGap {
    send: bool,
}

/// Each gap's left edge along the dashed shaft, as a percentage of its width.
const GAP_LEFTS: [f32; 2] = [23.0, 65.0];
const GAP_WIDTH: f32 = 8.0;

/// The owned arrow's length from tail to tip, as a percentage of the arrow slot.
const OWNED_ARROW_LENGTH: f32 = 88.0;
/// A notch's width, as a fraction of the arrow length.
const NOTCH_WIDTH: f32 = 0.1;
/// Where each notch starts in each phase, as a fraction of the arrow length
/// from the tail. The reference moves it a notch width per phase, 0.4 of the
/// arrow apart, so only one phase shows two
/// (docs/chat-key-tab-netarrow-reference-implement-084c-w489-20261225.json).
const NOTCH_STARTS: [&[f32]; ARROW_PHASE_COUNT] = [&[0.3], &[0.0, 0.4], &[0.1], &[0.2]];
const NOTCHES_PER_ARROW: usize = 2;
/// The notch and the two head tones against the shaft colour. The reference
/// was read at 100 percent; the other bands take the same ratios.
const NOTCH_SHADE: f32 = 0.69;
const HEAD_BRIGHT: f32 = 1.13;
const HEAD_DIM: f32 = 0.875;

/// Gradient stop percentages for a shaft or notch: the centres of the first and
/// last of the reference's four rows.
const ROW_STOPS: [f32; 2] = [12.5, 87.5];
/// Stop percentages for the head fill. It is a square turned 45 degrees whose
/// clip shows the middle 71 percent of its vertical diagonal.
const HEAD_STOPS: [f32; 2] = [15.0, 85.0];
/// The head fill's gradient angle in its own frame: straight down on screen
/// after the fill's 45 degree clockwise turn.
const HEAD_GRADIENT_ANGLE: f32 = LinearGradient::TO_BOTTOM - std::f32::consts::FRAC_PI_4;

/// Whether the poor band draws this phase crimson: the phases with the notch at
/// 2-3 px (phase 2) and at 0-1 and 8-9 px (phase 1) from the tail.
fn is_crimson(band: HealthBand, phase: usize) -> bool {
    band == HealthBand::Poor && matches!(phase, 1 | 2)
}

/// A crimson part's gradient, or nothing so that the flat band colour shows.
fn crimson_gradient(
    crimson: bool,
    colors: [Color; 2],
    stops: [f32; 2],
    angle: f32,
) -> BackgroundGradient {
    if !crimson {
        return BackgroundGradient::default();
    }
    LinearGradient {
        color_space: InterpolationColorSpace::Srgba,
        angle,
        stops: colors
            .into_iter()
            .zip(stops)
            .map(|(color, at)| ColorStop::percent(color, at))
            .collect(),
    }
    .into()
}

fn scaled(color: Color, factor: f32) -> Color {
    let c = color.to_srgba();
    Color::from(Srgba {
        red: (c.red * factor).min(1.0),
        green: (c.green * factor).min(1.0),
        blue: (c.blue * factor).min(1.0),
        alpha: c.alpha,
    })
}

fn head_color(base: Color, band: HealthBand, phase: usize) -> Color {
    match band {
        HealthBand::Down => base,
        _ if phase.is_multiple_of(2) => scaled(base, HEAD_BRIGHT),
        _ => scaled(base, HEAD_DIM),
    }
}

/// Places a notch of the shaft that spans `shaft_width` percent of the slot.
/// The send arrow's tail is at its left, the receive arrow's at its right.
fn owned_notch_node(send: bool, start: f32, shaft_width: f32) -> Node {
    let of_shaft =
        |fraction: f32| Val::Percent(fraction * OWNED_ARROW_LENGTH * 100.0 / shaft_width);
    let (left, right) = if send {
        (of_shaft(start), Val::Auto)
    } else {
        (Val::Auto, of_shaft(start))
    };
    Node {
        position_type: PositionType::Absolute,
        left,
        right,
        width: of_shaft(NOTCH_WIDTH),
        height: Val::Percent(100.0),
        ..default()
    }
}

/// The owned shaft's left edge and width, as percentages of the arrow slot.
/// At zero health it covers the whole arrow, which has no head.
fn owned_shaft_span(send: bool, band: HealthBand) -> (f32, f32) {
    match (band, send) {
        (HealthBand::Down, true) => (4.0, 88.0),
        (HealthBand::Down, false) => (7.0, 89.0),
        (_, true) => (4.0, 72.0),
        (_, false) => (24.0, 72.0),
    }
}

fn owned_shaft_border(band: HealthBand) -> UiRect {
    if band == HealthBand::Down {
        UiRect::ZERO
    } else {
        UiRect::all(Val::Rem(0.5 / style::ROOT_SIZE))
    }
}

fn load_owned_arrow_art(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    slots: Query<(Entity, &ArrowArtSlot, &Children), Without<ArrowArtReady>>,
) {
    if art.as_deref().copied().unwrap_or_default() != HudCursorArt::Owned {
        return;
    }
    for (entity, slot, children) in &slots {
        for child in children.iter() {
            commands.entity(child).insert(Visibility::Hidden);
        }
        let (left, width) = owned_shaft_span(slot.send, HealthBand::Good);
        commands
            .entity(entity)
            .insert((ArrowArtReady, ArrowProvider(HudCursorArt::Owned)))
            .with_children(|arrow| {
                arrow
                    .spawn((
                        ArrowProviderChild,
                        OwnedArrowShaft { send: slot.send },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(left),
                            top: Val::Percent(25.0),
                            width: Val::Percent(width),
                            height: Val::Percent(50.0),
                            border: owned_shaft_border(HealthBand::Good),
                            ..default()
                        },
                        BorderColor::all(Color::BLACK),
                        BackgroundColor(health_color(100)),
                        BackgroundGradient::default(),
                    ))
                    .with_children(|shaft| {
                        for index in 0..NOTCHES_PER_ARROW {
                            let start = NOTCH_STARTS[0].get(index);
                            shaft.spawn((
                                owned_notch_node(
                                    slot.send,
                                    start.copied().unwrap_or_default(),
                                    width,
                                ),
                                BackgroundColor(scaled(health_color(100), NOTCH_SHADE)),
                                BackgroundGradient::default(),
                                if start.is_some() {
                                    Visibility::Inherited
                                } else {
                                    Visibility::Hidden
                                },
                                OwnedArrowNotch {
                                    send: slot.send,
                                    index,
                                },
                            ));
                        }
                        for left in GAP_LEFTS {
                            shaft.spawn((
                                Node {
                                    position_type: PositionType::Absolute,
                                    left: Val::Percent(left),
                                    width: Val::Percent(GAP_WIDTH),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(theme::NETWORK_DOWN_GAP),
                                Visibility::Hidden,
                                OwnedArrowGap { send: slot.send },
                            ));
                        }
                    });
                arrow
                    .spawn((
                        ArrowProviderChild,
                        OwnedArrowHead { send: slot.send },
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(if slot.send { 73.0 } else { 7.0 }),
                            top: Val::Percent(0.0),
                            width: Val::Percent(19.0),
                            height: Val::Percent(100.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ))
                    .with_children(|head| {
                        head.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Percent(if slot.send { -100.0 } else { 0.0 }),
                                width: Val::Percent(200.0),
                                height: Val::Percent(100.0),
                                border: UiRect::all(Val::Rem(0.5 / style::ROOT_SIZE)),
                                ..default()
                            },
                            UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4)),
                            BorderColor::all(Color::BLACK),
                            BackgroundColor(head_color(health_color(100), HealthBand::Good, 0)),
                            BackgroundGradient::default(),
                            OwnedArrowHeadFill { send: slot.send },
                        ));
                    });
            });
    }
}

fn band_health(state: &SceneState, send: bool) -> u8 {
    shown_health(if send {
        state.snapshot.net_stats.send_health
    } else {
        state.snapshot.net_stats.recv_health
    })
}

type ShaftParts<'a> = (&'a OwnedArrowShaft, &'a mut Node, &'a mut BackgroundColor);
type HeadOnly = (Without<OwnedArrowGap>, Without<OwnedArrowNotch>);
type GapOnly = (Without<OwnedArrowHead>, Without<OwnedArrowNotch>);

/// The parts that follow the health band: shaft, head and dashes.
fn update_owned_arrow_art(
    state: Res<SceneState>,
    mut shafts: Query<ShaftParts>,
    mut heads: Query<(&OwnedArrowHead, &mut Visibility), HeadOnly>,
    mut gaps: Query<(&OwnedArrowGap, &mut Visibility), GapOnly>,
) {
    for (shaft, mut node, mut fill) in &mut shafts {
        let health = band_health(&state, shaft.send);
        let band = HealthBand::of(health);
        let (left, width) = owned_shaft_span(shaft.send, band);
        let (left, width, border) = (
            Val::Percent(left),
            Val::Percent(width),
            owned_shaft_border(band),
        );
        if (node.left, node.width, node.border) != (left, width, border) {
            node.left = left;
            node.width = width;
            node.border = border;
        }
        fill.set_if_neq(BackgroundColor(health_color(health)));
    }
    for (head, mut visibility) in &mut heads {
        let down = HealthBand::of(band_health(&state, head.send)) == HealthBand::Down;
        visibility.set_if_neq(if down {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    for (gap, mut visibility) in &mut gaps {
        let down = HealthBand::of(band_health(&state, gap.send)) == HealthBand::Down;
        visibility.set_if_neq(if down {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

type NotchParts<'a> = (
    &'a OwnedArrowNotch,
    &'a mut Node,
    &'a mut BackgroundColor,
    &'a mut BackgroundGradient,
    &'a mut Visibility,
);
type HeadFillParts<'a> = (
    &'a OwnedArrowHeadFill,
    &'a mut BackgroundColor,
    &'a mut BackgroundGradient,
);
type ShaftGradientParts<'a> = (&'a OwnedArrowShaft, &'a mut BackgroundGradient);
type NotchOnly = (Without<OwnedArrowHeadFill>, Without<OwnedArrowShaft>);
type HeadFillOnly = (Without<OwnedArrowNotch>, Without<OwnedArrowShaft>);
type ShaftOnly = (Without<OwnedArrowNotch>, Without<OwnedArrowHeadFill>);

/// The parts that follow the animation phase: notches, head tone and the
/// poor band's crimson.
fn update_owned_arrow_motion(
    time: Res<Time>,
    state: Res<SceneState>,
    mut notches: Query<NotchParts, NotchOnly>,
    mut head_fills: Query<HeadFillParts, HeadFillOnly>,
    mut shafts: Query<ShaftGradientParts, ShaftOnly>,
) {
    let seconds = time.elapsed_secs_f64();
    for (notch, mut node, mut fill, mut gradient, mut visibility) in &mut notches {
        let health = band_health(&state, notch.send);
        let band = HealthBand::of(health);
        let phase = arrow_phase(seconds, health);
        let start = NOTCH_STARTS[phase]
            .get(notch.index)
            .filter(|_| band != HealthBand::Down);
        visibility.set_if_neq(if start.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        fill.set_if_neq(BackgroundColor(scaled(health_color(health), NOTCH_SHADE)));
        gradient.set_if_neq(crimson_gradient(
            is_crimson(band, phase),
            theme::NETWORK_CRIMSON_NOTCH,
            ROW_STOPS,
            LinearGradient::TO_BOTTOM,
        ));
        if let Some(&start) = start {
            let (_, width) = owned_shaft_span(notch.send, band);
            let want = owned_notch_node(notch.send, start, width);
            if (node.left, node.right, node.width) != (want.left, want.right, want.width) {
                *node = want;
            }
        }
    }
    for (head, mut fill, mut gradient) in &mut head_fills {
        let health = band_health(&state, head.send);
        let band = HealthBand::of(health);
        let phase = arrow_phase(seconds, health);
        fill.set_if_neq(BackgroundColor(head_color(
            health_color(health),
            band,
            phase,
        )));
        let tones = if phase.is_multiple_of(2) {
            theme::NETWORK_CRIMSON_HEAD_BRIGHT
        } else {
            theme::NETWORK_CRIMSON_HEAD_DIM
        };
        gradient.set_if_neq(crimson_gradient(
            is_crimson(band, phase),
            tones,
            HEAD_STOPS,
            HEAD_GRADIENT_ANGLE,
        ));
    }
    for (shaft, mut gradient) in &mut shafts {
        let health = band_health(&state, shaft.send);
        gradient.set_if_neq(crimson_gradient(
            is_crimson(HealthBand::of(health), arrow_phase(seconds, health)),
            theme::NETWORK_CRIMSON_SHAFT,
            ROW_STOPS,
            LinearGradient::TO_BOTTOM,
        ));
    }
}

fn load_network_arrow_art(
    mut commands: Commands,
    art: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    slots: Query<(Entity, &ArrowArtSlot, &Children), Without<ArrowArtReady>>,
) {
    if slots.is_empty() || art.as_deref().copied().unwrap_or_default() != HudCursorArt::ClientDat {
        return;
    }
    let (Some(mut atlas), Some(root)) = (atlas, root) else {
        return;
    };
    // The corner colours of each element carry its family's tint.
    let Some(elements) = (0..NETMETER_ELEMENT_COUNT)
        .map(|element| {
            atlas.ensure_element_texture_gradient(
                NETMETER_GROUP,
                element,
                NETMETER_GROUP,
                &root,
                &mut images,
            )
        })
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    if elements.iter().any(|quads| quads.len() != 4) {
        return;
    }
    let quads = &elements[0];
    for (entity, slot, children) in &slots {
        for child in children.iter() {
            commands.entity(child).insert(Visibility::Hidden);
        }
        commands
            .entity(entity)
            .insert((ArrowArtReady, ArrowProvider(HudCursorArt::ClientDat)))
            .with_children(|holder| {
                for (dx, dy) in style::OUTLINE_OFFSETS
                    .into_iter()
                    .chain(std::iter::once((0.0, 0.0)))
                {
                    let stroke = dx != 0.0 || dy != 0.0;
                    holder
                        .spawn((
                            ArrowProviderChild,
                            Node {
                                position_type: PositionType::Absolute,
                                left: pt(dx),
                                top: pt(dy),
                                width: pt(21.0),
                                height: pt(8.0),
                                ..default()
                            },
                        ))
                        .with_children(|arrow| {
                            let indices = if slot.send { [0, 2] } else { [1, 3] };
                            for index in indices {
                                let quad = &quads[index];
                                arrow.spawn((
                                    arrow_layer_node(slot.send, quad.rect),
                                    quad.transform(),
                                    ArrowArtLayer {
                                        send: slot.send,
                                        stroke,
                                        elements: elements
                                            .iter()
                                            .map(|quads| ArrowSprite {
                                                image: quads[index].image.clone(),
                                                rect: quads[index].rect,
                                            })
                                            .collect(),
                                    },
                                    ImageNode {
                                        color: arrow_layer_color(stroke),
                                        ..ImageNode::new(quad.image.clone())
                                    },
                                ));
                            }
                        });
                }
            });
    }
}

fn arrow_layer_color(stroke: bool) -> Color {
    if stroke {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

fn update_network_arrow_art(
    time: Res<Time>,
    state: Res<SceneState>,
    mut layers: Query<(&ArrowArtLayer, &mut ImageNode, &mut Node)>,
) {
    let seconds = time.elapsed_secs_f64();
    for (layer, mut image, mut node) in &mut layers {
        let health = shown_health(if layer.send {
            state.snapshot.net_stats.send_health
        } else {
            state.snapshot.net_stats.recv_health
        });
        let element = arrow_element(health, arrow_phase(seconds, health));
        let Some(sprite) = layer.elements.get(element) else {
            continue;
        };
        if image.image != sprite.image {
            image.image = sprite.image.clone();
        }
        let color = arrow_layer_color(layer.stroke);
        if image.color != color {
            image.color = color;
        }
        let want = arrow_layer_node(layer.send, sprite.rect);
        if (node.left, node.top, node.width, node.height)
            != (want.left, want.top, want.width, want.height)
        {
            *node = want;
        }
    }
}

/// How many reference frames one arrow phase lasts: 1 at full health, and one
/// more for each started [`HEALTH_PER_STEP_FRAME`] percent lost.
fn arrow_step_frames(health: u8) -> u64 {
    u64::from(100u8.saturating_sub(health).div_ceil(HEALTH_PER_STEP_FRAME)) + 1
}

/// The animation phase of an arrow at `health`, `seconds` into the run.
fn arrow_phase(seconds: f64, health: u8) -> usize {
    let step = (seconds * REFERENCE_FRAME_HZ) as u64 / arrow_step_frames(health);
    (step % ARROW_PHASE_COUNT as u64) as usize
}

fn spawn_network_status(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            NetworkStatusPanel,
            // The reference frames Network beside Help, at the end of the row.
            HudPlace::at(HudRegion::TopBar).order(1),
            Node {
                width: style::space::PANEL_WIDTH.val(),
                flex_shrink: 0.0,
                padding: UiRect::axes(pt(2.0), pt(0.0)),
                // The title above the top rule stays outside the clip.
                overflow: Overflow::clip_x(),
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: pt(1.0),
                ..default()
            },
            crate::hud::chrome::panel_frame(crate::hud::chrome::PanelChrome::FOLLOWS_HELP_BAR),
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|p| {
            // Panel chrome shows the title only while the panel is framed.
            crate::hud::chrome::spawn_title_row(p, |row| {
                style::spawn_title(row, NetworkTitle, "Network")
            });
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: pt(1.0),
                ..default()
            })
            .with_children(|col| {
                spawn_arrow(col, true);
                spawn_arrow(col, false);
            });

            p.spawn(Node {
                width: pt(PERCENT_BOX_W),
                justify_content: JustifyContent::FlexEnd,
                ..default()
            })
            .with_children(|b| {
                style::spawn_outlined(
                    b,
                    Node::default(),
                    NetPercentLabel,
                    "100%",
                    13.0,
                    PERCENT_TEXT_COLOR,
                );
            });

            // The rates sit under the title on the top rule.
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                margin: UiRect::top(RATE_TITLE_CLEARANCE.val()),
                ..default()
            })
            .with_children(|col| {
                spawn_baud_row(col, "S", NetSendLabel);
                spawn_baud_row(col, "R", NetRecvLabel);
            });
        });
}

const PERCENT_BOX_W: f32 = 32.0;
const BAUD_BOX_W: f32 = 38.0;
const RATE_TITLE_CLEARANCE: style::Length = style::Length::points(4.0);
/// The two rate rows sit at the reference's close pitch.
const RATE_ROW_HEIGHT: style::Length = style::Length::points(11.0);

fn spawn_baud_row<M: Component>(col: &mut ChildSpawnerCommands, prefix: &str, value_marker: M) {
    col.spawn(Node {
        height: RATE_ROW_HEIGHT.val(),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: pt(3.0),
        ..default()
    })
    .with_children(|row| {
        style::spawn_outlined(
            row,
            Node::default(),
            NetRatePrefix,
            prefix,
            11.0,
            theme::MUTED,
        );
        row.spawn(Node {
            width: pt(BAUD_BOX_W),
            justify_content: JustifyContent::FlexStart,
            ..default()
        })
        .with_children(|b| {
            style::spawn_outlined(b, Node::default(), value_marker, "0", 11.0, theme::TEXT);
        });
    });
}

#[allow(clippy::type_complexity)]
fn update_network_status(
    time: Res<Time>,
    state: Res<SceneState>,
    mut send_arrow: Query<
        &mut TextColor,
        (
            With<NetSendArrow>,
            Without<NetRecvArrow>,
            Without<NetPercentLabel>,
        ),
    >,
    mut recv_arrow: Query<
        &mut TextColor,
        (
            With<NetRecvArrow>,
            Without<NetSendArrow>,
            Without<NetPercentLabel>,
        ),
    >,
    mut percent: Query<
        (&mut Text, &mut TextColor),
        (
            With<NetPercentLabel>,
            Without<NetSendArrow>,
            Without<NetRecvArrow>,
        ),
    >,
    mut send_label: Query<
        &mut Text,
        (
            With<NetSendLabel>,
            Without<NetPercentLabel>,
            Without<NetRecvLabel>,
        ),
    >,
    mut recv_label: Query<
        &mut Text,
        (
            With<NetRecvLabel>,
            Without<NetPercentLabel>,
            Without<NetSendLabel>,
        ),
    >,
) {
    let net = state.snapshot.net_stats;
    let send_health = shown_health(net.send_health);
    let recv_health = shown_health(net.recv_health);
    let overall = send_health.min(recv_health);

    let t = time.elapsed_secs();

    if let Ok(mut tc) = send_arrow.single_mut() {
        tc.0 = animated_arrow_color(send_health, t);
    }
    if let Ok(mut tc) = recv_arrow.single_mut() {
        tc.0 = animated_arrow_color(recv_health, t);
    }
    if let Ok((mut text, _)) = percent.single_mut() {
        let want = format!("{overall}%");
        if **text != want {
            **text = want;
        }
    }
    if let Ok(mut text) = send_label.single_mut() {
        let want = net.send_bps.to_string();
        if **text != want {
            **text = want;
        }
    }
    if let Ok(mut text) = recv_label.single_mut() {
        let want = net.recv_bps.to_string();
        if **text != want {
            **text = want;
        }
    }
}

fn apply_net_status_visibility(
    visible: Res<NetStatusVisible>,
    spawned: Query<(), Added<NetworkStatusPanel>>,
    mut q: Query<&mut Visibility, With<NetworkStatusPanel>>,
) {
    // A panel spawned at re-entry must take the standing preference.
    if !visible.is_changed() && spawned.is_empty() {
        return;
    }
    let want = if visible.0 {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in q.iter_mut() {
        if *v != want {
            *v = want;
        }
    }
}

/// The reference draws the percentage in one grey at every health; only the arrows change.
const PERCENT_TEXT_COLOR: Color = Color::Srgba(Srgba::new(0.8, 0.8, 0.8, 1.0));

/// Health shown before the first sample of a map connection arrives. Each
/// map connection resets the meter to 100
/// (`docs/network-indicator-research-20261202.md` 1.2), so the first visible
/// frame reads 100 rather than a placeholder zero.
const NO_SAMPLE_HEALTH: u8 = 100;

fn shown_health(health: Option<u8>) -> u8 {
    health.unwrap_or(NO_SAMPLE_HEALTH)
}

/// The reference steps the arrows through these bands, with no ramp between
/// them (docs/network-indicator-research-20261202.md 1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HealthBand {
    Good,
    Fair,
    Poor,
    Down,
}

impl HealthBand {
    fn of(pct: u8) -> Self {
        match pct {
            60.. => Self::Good,
            30..=59 => Self::Fair,
            1..=29 => Self::Poor,
            0 => Self::Down,
        }
    }
}

pub fn health_color(pct: u8) -> Color {
    match HealthBand::of(pct) {
        HealthBand::Good => theme::NETWORK_GOOD,
        HealthBand::Fair => theme::NETWORK_FAIR,
        HealthBand::Poor => theme::NETWORK_POOR,
        HealthBand::Down => theme::NETWORK_DOWN,
    }
}

/// The netmeter element drawn at `pct` in animation `phase`. At 0 the element
/// does not animate.
fn arrow_element(pct: u8, phase: usize) -> usize {
    match HealthBand::of(pct) {
        HealthBand::Good => phase,
        HealthBand::Fair => ARROW_PHASE_COUNT + phase,
        HealthBand::Poor => 2 * ARROW_PHASE_COUNT + phase,
        HealthBand::Down => NETMETER_STATIC_ELEMENT,
    }
}

fn animated_arrow_color(health: u8, t: f32) -> Color {
    let base = health_color(health);
    if HealthBand::of(health) == HealthBand::Down {
        return base;
    }
    let speed = 1.5 + (health as f32 / 100.0) * 4.5;
    let pulse = 0.5 + 0.5 * (t * speed).sin();
    let alpha = 0.45 + 0.55 * pulse;
    base.with_alpha(alpha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    fn indicator_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<Assets<Image>>()
            .init_schedule(EnterGame)
            .add_plugins(NetworkStatusPlugin::new(EnterGame));
        app
    }

    fn panel_visibility(app: &mut App) -> Vec<Visibility> {
        let world = app.world_mut();
        let mut panels = world.query_filtered::<&Visibility, With<NetworkStatusPanel>>();
        panels.iter(world).copied().collect()
    }

    #[test]
    fn the_panel_takes_the_chrome_that_follows_the_help_bar() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_network_status);
        app.update();
        let world = app.world_mut();
        let mut panels = world.query_filtered::<(
            &crate::hud::chrome::PanelChrome,
            &BackgroundColor,
        ), With<NetworkStatusPanel>>();
        let (chrome, fill) = panels.single(world).unwrap();
        assert!(chrome.follows_help_bar);
        assert_eq!(fill.0, Color::NONE);
    }

    #[test]
    fn the_indicator_spawns_only_on_its_spawn_schedule() {
        let mut app = indicator_app();
        app.update();
        assert!(panel_visibility(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(panel_visibility(&mut app), [Visibility::Inherited]);
    }

    #[test]
    fn owned_provider_spawns_geometric_arrows_without_dat() {
        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::Owned);
        app.world_mut().run_schedule(EnterGame);
        app.update();
        let world = app.world_mut();
        let mut notches = world.query::<&OwnedArrowNotch>();
        assert_eq!(notches.iter(world).count(), 4);
        let mut heads = world.query::<&OwnedArrowHeadFill>();
        assert_eq!(heads.iter(world).count(), 2);
        let mut sprites = world.query::<&ArrowArtLayer>();
        assert_eq!(sprites.iter(world).count(), 0);
    }

    #[test]
    fn dat_provider_does_not_spawn_owned_geometry() {
        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::ClientDat);
        app.world_mut().run_schedule(EnterGame);
        app.update();
        let world = app.world_mut();
        let mut arrows = world.query::<&OwnedArrowShaft>();
        assert_eq!(arrows.iter(world).count(), 0);
    }

    #[test]
    #[ignore = "requires an installed game via FFXI_DAT_PATH"]
    fn dat_provider_loads_installed_network_arrow_art() {
        let path = std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH explicitly");
        let root = ffxi_dat::DatRoot::open(path).unwrap();
        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::ClientDat)
            .insert_resource(kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>();
        app.world_mut().run_schedule(EnterGame);
        app.update();
        let world = app.world_mut();
        let mut layers = world.query::<&ArrowArtLayer>();
        assert!(layers.iter(world).count() > 0);
        let mut owned = world.query::<&OwnedArrowShaft>();
        assert_eq!(owned.iter(world).count(), 0);
    }

    #[test]
    fn changing_provider_removes_owned_art_and_restores_fallback_until_dat_loads() {
        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::Owned);
        app.world_mut().run_schedule(EnterGame);
        app.update();
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        let world = app.world_mut();
        let mut arrows = world.query::<&OwnedArrowShaft>();
        assert_eq!(arrows.iter(world).count(), 0);
        let mut fallback = world.query_filtered::<&Visibility, With<NetSendArrow>>();
        assert!(fallback
            .iter(world)
            .all(|visibility| *visibility == Visibility::Inherited));
        *world.resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
        app.update();
        let world = app.world_mut();
        let mut arrows = world.query::<&OwnedArrowShaft>();
        assert_eq!(arrows.iter(world).count(), 2);
    }

    #[test]
    fn a_respawned_indicator_keeps_the_hidden_preference() {
        let mut app = indicator_app();
        app.world_mut().run_schedule(EnterGame);
        app.update();
        app.world_mut().resource_mut::<NetStatusVisible>().0 = false;
        app.update();
        assert_eq!(panel_visibility(&mut app), [Visibility::Hidden]);

        let panels: Vec<Entity> = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<Entity, With<NetworkStatusPanel>>();
            q.iter(world).collect()
        };
        for panel in panels {
            app.world_mut().entity_mut(panel).despawn();
        }
        // Clear the change tick of the preference before the re-entry.
        app.update();
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(panel_visibility(&mut app), [Visibility::Hidden]);
    }

    fn percent_text(app: &mut App) -> String {
        let world = app.world_mut();
        world
            .query_filtered::<&Text, With<NetPercentLabel>>()
            .single(world)
            .unwrap()
            .0
            .clone()
    }

    #[test]
    fn percentage_shows_reset_health_until_the_first_sample_and_keeps_a_measured_zero() {
        let mut app = indicator_app();
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(percent_text(&mut app), "100%");

        let stats = &mut app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .net_stats;
        stats.send_health = Some(0);
        stats.recv_health = Some(0);
        app.update();
        assert_eq!(percent_text(&mut app), "0%");

        let stats = &mut app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .net_stats;
        stats.send_health = Some(88);
        stats.recv_health = Some(88);
        app.update();
        assert_eq!(percent_text(&mut app), "88%");
    }

    #[test]
    fn dat_phase_clock_is_independent_of_render_rate() {
        let cases: &[(f64, &[usize])] = &[
            (30.0, &[0, 1, 2, 3, 0, 1, 2, 3]),
            (60.0, &[0, 0, 1, 1, 2, 2, 3, 3, 0, 0, 1, 1]),
            (
                144.0,
                &[0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 3, 0],
            ),
        ];
        for &(fps, expected) in cases {
            for (frame, &phase) in expected.iter().enumerate() {
                assert_eq!(arrow_phase((frame as f64 + 0.5) / fps, 100), phase);
            }
        }
        assert_eq!(arrow_phase(36000.0, 100), 0);
        assert_eq!(arrow_phase(36000.0 + 1.5 / 30.0, 100), 1);
    }

    /// The frames per step read at each percentage
    /// (docs/network-arrow-step-rate-implement-084c-w528-20261225.json).
    #[test]
    fn the_phase_step_lengthens_as_health_falls() {
        for (health, frames) in [
            (100, 1),
            (94, 2),
            (88, 3),
            (82, 3),
            (76, 4),
            (70, 4),
            (64, 5),
            (58, 6),
            (52, 6),
            (46, 7),
            (40, 7),
            (34, 8),
            (28, 9),
            (22, 9),
            (16, 10),
            (10, 10),
            (4, 11),
        ] {
            assert_eq!(arrow_step_frames(health), frames, "{health}%");
            for step in 0..8u64 {
                let first = (step * frames) as f64;
                let last = first + frames as f64 - 1.0;
                for frame in [first, last] {
                    assert_eq!(
                        arrow_phase((frame + 0.5) / 30.0, health),
                        step as usize % 4,
                        "{health}% frame {frame}"
                    );
                }
            }
        }
    }

    #[test]
    fn dat_layers_and_outlines_step_through_their_health_family() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, update_network_arrow_art);
        let elements: Vec<ArrowSprite> = (0..NETMETER_ELEMENT_COUNT)
            .map(|element| ArrowSprite {
                image: app
                    .world_mut()
                    .resource_mut::<Assets<Image>>()
                    .add(Image::default()),
                rect: Rect::new(element as f32, 10.0, element as f32 + 5.0, 14.0),
            })
            .collect();
        let entities = [true, false]
            .into_iter()
            .flat_map(|send| [true, false].map(|stroke| (send, stroke)))
            .map(|(send, stroke)| {
                app.world_mut()
                    .spawn((
                        ArrowArtLayer {
                            send,
                            stroke,
                            elements: elements.clone(),
                        },
                        ImageNode::default(),
                        Node::default(),
                    ))
                    .id()
            })
            .collect::<Vec<_>>();
        for (health, base) in [(100, Some(0)), (58, Some(4)), (16, Some(8)), (0, None)] {
            let stats = &mut app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .net_stats;
            stats.send_health = Some(health);
            stats.recv_health = Some(health);
            for tick in 0..8 {
                let mut time = Time::<()>::default();
                time.advance_by(std::time::Duration::from_secs_f64(mid_step_seconds(
                    health, tick,
                )));
                app.world_mut().insert_resource(time);
                app.update();
                let element = base.map_or(NETMETER_STATIC_ELEMENT, |base| base + tick % 4);
                for &entity in &entities {
                    let world = app.world();
                    let layer = world.get::<ArrowArtLayer>(entity).unwrap();
                    let image = world.get::<ImageNode>(entity).unwrap();
                    assert_eq!(image.image, elements[element].image);
                    assert_eq!(image.color, arrow_layer_color(layer.stroke));
                    let node = world.get::<Node>(entity).unwrap();
                    assert_eq!(node.left, pt(element as f32));
                    assert_eq!(node.top, pt(10.0 - arrow_row_y(layer.send)));
                }
            }
        }
    }

    #[test]
    fn arrow_colour_steps_at_the_band_edges() {
        for (pct, color) in [
            (100, theme::NETWORK_GOOD),
            (60, theme::NETWORK_GOOD),
            (59, theme::NETWORK_FAIR),
            (30, theme::NETWORK_FAIR),
            (29, theme::NETWORK_POOR),
            (1, theme::NETWORK_POOR),
            (0, theme::NETWORK_DOWN),
        ] {
            assert_eq!(health_color(pct), color, "{pct}%");
        }
    }

    #[test]
    fn each_band_selects_its_netmeter_family() {
        for (pct, phase, element) in [
            (100, 0, 0),
            (60, 3, 3),
            (59, 0, 4),
            (30, 3, 7),
            (29, 1, 9),
            (1, 3, 11),
            (0, 0, 12),
            (0, 2, 12),
        ] {
            assert_eq!(arrow_element(pct, phase), element, "{pct}% phase {phase}");
        }
    }

    /// A time inside the `tick`th phase step at `health`.
    fn mid_step_seconds(health: u8, tick: usize) -> f64 {
        (tick as f64 * arrow_step_frames(health) as f64 + 0.5) / 30.0
    }

    fn show_health_at_tick(app: &mut App, pct: u8, tick: usize) {
        let stats = &mut app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .net_stats;
        stats.send_health = Some(pct);
        stats.recv_health = Some(pct);
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(mid_step_seconds(
            pct, tick,
        )));
        app.world_mut().insert_resource(time);
        app.update();
    }

    /// The shown notches of one arrow as percentages of its shaft, measured
    /// from the tail, in order.
    fn shown_notches(app: &mut App, send: bool) -> Vec<f32> {
        let world = app.world_mut();
        let mut q = world.query::<(&OwnedArrowNotch, &Node, &Visibility)>();
        let mut found: Vec<f32> = q
            .iter(world)
            .filter(|(notch, _, visibility)| {
                notch.send == send && **visibility != Visibility::Hidden
            })
            .map(|(_, node, _)| {
                let (from_tail, from_head) = if send {
                    (node.left, node.right)
                } else {
                    (node.right, node.left)
                };
                assert_eq!(from_head, Val::Auto);
                let Val::Percent(at) = from_tail else {
                    panic!("notch not placed: {from_tail:?}");
                };
                at
            })
            .collect();
        found.sort_by(f32::total_cmp);
        found
    }

    fn fills<M: Component>(app: &mut App) -> Vec<Color> {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&BackgroundColor, With<M>>();
        q.iter(world).map(|fill| fill.0).collect()
    }

    fn assert_close(got: &[f32], want: &[f32], context: &str) {
        assert_eq!(got.len(), want.len(), "{context}: {got:?}");
        for (got, want) in got.iter().zip(want) {
            assert!((got - want).abs() < 0.01, "{context}: {got} != {want}");
        }
    }

    fn owned_app() -> App {
        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::Owned);
        app.world_mut().run_schedule(EnterGame);
        app.update();
        app
    }

    #[test]
    fn owned_notches_step_toward_the_head_and_the_head_alternates() {
        let mut app = owned_app();
        // One tenth of the arrow length, as a percentage of the shaft.
        let tenth = 100.0 * 8.8 / 72.0;
        let phases: [&[f32]; 4] = [&[3.0], &[0.0, 4.0], &[1.0], &[2.0]];
        for tick in 0..8 {
            show_health_at_tick(&mut app, 100, tick);
            let want: Vec<f32> = phases[tick % 4].iter().map(|at| at * tenth).collect();
            for send in [true, false] {
                assert_close(
                    &shown_notches(&mut app, send),
                    &want,
                    &format!("tick {tick} send {send}"),
                );
            }
            let head = if tick % 2 == 0 {
                scaled(theme::NETWORK_GOOD, HEAD_BRIGHT)
            } else {
                scaled(theme::NETWORK_GOOD, HEAD_DIM)
            };
            assert_eq!(fills::<OwnedArrowHeadFill>(&mut app), [head; 2], "{tick}");
        }
    }

    #[test]
    fn owned_shafts_keep_the_band_colour_and_only_darken_their_notches() {
        let mut app = owned_app();
        for (pct, base) in [
            (100, theme::NETWORK_GOOD),
            (58, theme::NETWORK_FAIR),
            (16, theme::NETWORK_POOR),
        ] {
            for tick in 0..4 {
                show_health_at_tick(&mut app, pct, tick);
                assert_eq!(fills::<OwnedArrowShaft>(&mut app), [base; 2], "{pct}%");
                assert_eq!(
                    fills::<OwnedArrowNotch>(&mut app),
                    [scaled(base, NOTCH_SHADE); 4],
                    "{pct}%"
                );
            }
        }
        let good = theme::NETWORK_GOOD.to_srgba();
        assert!(scaled(theme::NETWORK_GOOD, NOTCH_SHADE).to_srgba().green < good.green);
        assert!(scaled(theme::NETWORK_GOOD, HEAD_DIM).to_srgba().green < good.green);
        assert!(scaled(theme::NETWORK_GOOD, HEAD_BRIGHT).to_srgba().green > good.green);
    }

    /// The stop colours of each part's gradient; a plain part has none.
    fn gradient_colors<M: Component>(app: &mut App) -> Vec<Vec<Color>> {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&BackgroundGradient, With<M>>();
        q.iter(world)
            .map(|gradient| {
                gradient
                    .0
                    .iter()
                    .flat_map(|layer| match layer {
                        Gradient::Linear(linear) => {
                            linear.stops.iter().map(|s| s.color).collect::<Vec<_>>()
                        }
                        _ => Vec::new(),
                    })
                    .collect()
            })
            .collect()
    }

    /// The recorded reference colours
    /// (docs/network-arrow-bands-paired-implement-084c-w526-20261225.json).
    #[test]
    fn the_poor_band_draws_two_of_its_four_phases_crimson() {
        let rgb = |top: (u8, u8, u8), bottom: (u8, u8, u8)| {
            vec![
                Color::srgb_u8(top.0, top.1, top.2),
                Color::srgb_u8(bottom.0, bottom.1, bottom.2),
            ]
        };
        let shaft = rgb((166, 73, 84), (166, 16, 84));
        let notch = rgb((95, 43, 48), (78, 17, 40));
        let bright = rgb((190, 67, 96), (157, 29, 80));
        let dim = rgb((133, 48, 67), (133, 33, 67));
        // Phase order: notch at 6-7, 0-1 with 8-9, 2-3, then 4-5 px.
        let phases = [None, Some(&dim), Some(&bright), None];
        let mut app = owned_app();
        for tick in 0..8 {
            show_health_at_tick(&mut app, 16, tick);
            let (want_shaft, want_notch, want_head) = match phases[tick % 4] {
                Some(head) => (shaft.clone(), notch.clone(), head.clone()),
                None => Default::default(),
            };
            assert_eq!(
                gradient_colors::<OwnedArrowShaft>(&mut app),
                vec![want_shaft; 2],
                "tick {tick}"
            );
            assert_eq!(
                gradient_colors::<OwnedArrowNotch>(&mut app),
                vec![want_notch; 4],
                "tick {tick}"
            );
            assert_eq!(
                gradient_colors::<OwnedArrowHeadFill>(&mut app),
                vec![want_head; 2],
                "tick {tick}"
            );
        }
    }

    #[test]
    fn only_the_poor_band_draws_crimson() {
        let mut app = owned_app();
        let plain: Vec<Vec<Color>> = vec![Vec::new(); 2];
        for pct in [100, 58, 0] {
            // Leave a crimson phase so the change of band has to clear it.
            show_health_at_tick(&mut app, 16, 1);
            assert_ne!(gradient_colors::<OwnedArrowShaft>(&mut app), plain);
            for tick in 0..4 {
                show_health_at_tick(&mut app, pct, tick);
                assert_eq!(
                    gradient_colors::<OwnedArrowShaft>(&mut app),
                    plain,
                    "{pct}%"
                );
                assert_eq!(
                    gradient_colors::<OwnedArrowHeadFill>(&mut app),
                    plain,
                    "{pct}%"
                );
            }
        }
    }

    #[test]
    fn owned_arrows_hold_still_at_zero() {
        let mut app = owned_app();
        for tick in 0..4 {
            show_health_at_tick(&mut app, 0, tick);
            assert_eq!(fills::<OwnedArrowShaft>(&mut app), [theme::NETWORK_DOWN; 2]);
            assert!(shown_notches(&mut app, true).is_empty());
            assert!(shown_notches(&mut app, false).is_empty());
        }
    }

    #[test]
    fn owned_arrows_become_headless_dashes_at_zero_and_return() {
        fn visibilities<M: Component>(app: &mut App) -> Vec<Visibility> {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Visibility, With<M>>();
            q.iter(world).copied().collect()
        }
        fn shafts(app: &mut App) -> Vec<(bool, Val, Val, UiRect)> {
            let world = app.world_mut();
            let mut q = world.query::<(&OwnedArrowShaft, &Node)>();
            let mut found: Vec<_> = q
                .iter(world)
                .map(|(shaft, node)| (shaft.send, node.left, node.width, node.border))
                .collect();
            found.sort_by_key(|(send, ..)| !*send);
            found
        }
        let set_health = |app: &mut App, pct: u8| {
            let stats = &mut app
                .world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .net_stats;
            stats.send_health = Some(pct);
            stats.recv_health = Some(pct);
            app.update();
        };
        let border = UiRect::all(Val::Rem(0.5 / style::ROOT_SIZE));

        let mut app = indicator_app();
        app.insert_resource(HudCursorArt::Owned);
        app.world_mut().run_schedule(EnterGame);
        app.update();

        set_health(&mut app, 0);
        assert_eq!(
            visibilities::<OwnedArrowHead>(&mut app),
            [Visibility::Hidden; 2]
        );
        assert_eq!(
            visibilities::<OwnedArrowGap>(&mut app),
            [Visibility::Inherited; 4]
        );
        assert_eq!(
            shafts(&mut app),
            [
                (true, Val::Percent(4.0), Val::Percent(88.0), UiRect::ZERO),
                (false, Val::Percent(7.0), Val::Percent(89.0), UiRect::ZERO),
            ]
        );

        set_health(&mut app, 12);
        assert_eq!(
            visibilities::<OwnedArrowHead>(&mut app),
            [Visibility::Inherited; 2]
        );
        assert_eq!(
            visibilities::<OwnedArrowGap>(&mut app),
            [Visibility::Hidden; 4]
        );
        assert_eq!(
            shafts(&mut app),
            [
                (true, Val::Percent(4.0), Val::Percent(72.0), border),
                (false, Val::Percent(24.0), Val::Percent(72.0), border),
            ]
        );
    }

    #[test]
    fn arrow_pulse_stays_within_alpha_band() {
        for i in 0..64 {
            let t = i as f32 * 0.1;
            let a = animated_arrow_color(100, t).to_srgba().alpha;
            assert!((0.44..=1.01).contains(&a), "alpha out of band: {a}");
        }
    }

    /// Help and Network share the top row: the help bar fills it and Network
    /// ends it at the column width (docs/hud-reference-baseline.md).
    #[test]
    fn help_bar_and_network_share_the_top_row_without_overlap() {
        use crate::hud::layout::{HudLayoutPlugin, HudPlace, HudRegion};

        let mut app = App::new();
        app.add_plugins(HudLayoutPlugin::new(Startup));
        app.add_systems(
            Startup,
            (
                spawn_network_status,
                crate::hud::menu_help_bar::spawn_menu_help_bar,
            ),
        );
        app.update();
        app.update();
        let world = app.world_mut();
        let (net, net_node) = world
            .query_filtered::<(Entity, &Node), With<NetworkStatusPanel>>()
            .single(world)
            .map(|(entity, node)| (entity, node.clone()))
            .unwrap();
        let (help, help_node) = world
            .query_filtered::<(Entity, &Node), With<crate::hud::menu_help_bar::MenuHelpBar>>()
            .single(world)
            .map(|(entity, node)| (entity, node.clone()))
            .unwrap();
        let (top_bar, row) = world
            .query::<(Entity, &HudRegion, &Children)>()
            .iter(world)
            .find(|(_, region, _)| **region == HudRegion::TopBar)
            .map(|(entity, _, children)| (entity, children.iter().collect::<Vec<_>>()))
            .expect("top bar has surfaces");
        assert_eq!(row, vec![help, net], "the help bar comes first");
        assert_eq!(
            world.get::<HudPlace>(net).map(|p| p.region),
            Some(HudRegion::TopBar)
        );
        assert_eq!(help_node.flex_grow, 1.0, "the help bar fills the row");
        assert_eq!(net_node.width, style::space::PANEL_WIDTH.val());
        assert_eq!(net_node.flex_shrink, 0.0);
        assert_eq!(
            world.get::<Node>(top_bar).map(|node| node.column_gap),
            Some(style::space::GUTTER.val()),
            "one gutter separates them"
        );
    }
}

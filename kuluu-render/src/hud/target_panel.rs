use crate::hud::style::pt;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::LineHeight;
use kuluu_snapshot::{Entity as WireEntity, EntityKind, ReactorGoal};

use crate::hud::gauge::{Gauge, GaugeKind, GaugePaint};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, theme};
use crate::lock_on::LockOn;
use crate::scene::Target;
use crate::snapshot::SceneState;

#[derive(Component)]
pub struct TargetPanel;

#[derive(Component)]
pub struct TargetHeader;

#[derive(Component)]
pub struct TargetHpFill;

#[derive(Component)]
pub struct TargetHpText;

#[derive(Component)]
pub struct TargetDistText;

/// The "Engaged" text row. The reference marks engagement with the frame
/// colour and the Locked tag only, so the row shows with the optional
/// target details and never in the baseline.
#[derive(Component)]
pub struct TargetEngagedBadge;

fn engaged_row_text(engaged: bool, details: bool) -> &'static str {
    if engaged && details {
        "⚔ Engaged"
    } else {
        ""
    }
}

#[derive(Component)]
pub struct TargetLockBadge;

/// Ordering label for the target panel's presentation systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetPanelSet;

/// Owns the target panel: its entities, its name, HP and lock rows, the New
/// Adventurer marker, the lock art and the engaged badge pulse.
///
/// It reads [`Target`], [`LockOn`] and the scene snapshot and submits no
/// command, so omitting it leaves targeting unchanged.
pub struct TargetPanelPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl TargetPanelPlugin {
    /// `schedule` spawns the panel; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for TargetPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SwingPulse>()
            .add_systems(self.spawn_schedule, spawn_target_panel)
            .add_systems(
                Update,
                (
                    update_target_panel_system,
                    // The party frame loads its art from the same atlas first.
                    (update_target_marker_system, update_target_lock_art_system)
                        .after(crate::hud::party_frame::update_party_frame_system),
                    (detect_swing_pulse_system, pulse_engaged_badge_color_system).chain(),
                )
                    .in_set(TargetPanelSet),
            );
    }
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SwingPulse {
    pub last_swing_secs: f32,
    pub prev_battle_count: usize,
}

const PULSE_DECAY_SECS: f32 = 0.25;

// Reference target panel at 1:1 UI pixels (docs/hud-reference-baseline.md):
// a title on the top rule, the name, and the HP gauge right-aligned.
/// Puts the gauge's right end over the Solo HP gauge's right end, as on the
/// reference.
const HP_BAR_RIGHT_INSET_PX: f32 = 11.0;
/// "Target" title straddling the top rule, as on the reference.
#[derive(Component)]
pub struct TargetTitle;

/// Target HP gauge root; hidden for targets whose HP the reference hides.
#[derive(Component)]
pub struct TargetHpGauge;

/// Target HP gauge body; its color follows the HP colors selection.
#[derive(Component)]
pub struct TargetHpTrack;

/// Measured per-row shading on the target bar; hidden under the ramp
/// selection.
#[derive(Component)]
pub struct TargetBarBands;

/// Line holding the optional target details.
#[derive(Component)]
pub struct TargetDetailsRow;

/// The New Adventurer '?' on the frame's top edge (reference draw log,
/// artifacts/kuluu-5gx-20261101 drawlog/self-draws.txt). Other nameplate
/// markers have not been observed here.
#[derive(Component)]
pub struct TargetMarkerIcon;

#[derive(Component)]
pub(super) struct TargetLockRow;

#[derive(Component)]
pub(super) struct TargetLockArrow(usize);

#[derive(Component)]
pub(super) struct TargetLockArt;

/// The owned label holder between the two lock arrows; it has no border.
#[derive(Component)]
pub(super) struct TargetLockTag;

/// The owned danger-colour frame around the whole panel while locked.
#[derive(Component)]
pub(super) struct TargetLockFrame;

#[derive(Component)]
pub(super) struct TargetLockArtLoaded;

/// The owned arrow glyph inside a lock arrow node; the comparison provider's
/// sprite replaces it.
#[derive(Component)]
pub(super) struct TargetLockGlyph;

const LOCK_COLOR: Color = theme::DANGER;
/// The locked frame's salmon edge and pointed tips.
const LOCK_FRAME: Color = Color::Srgba(bevy::color::Srgba::new(1.0, 0.5, 0.42, 1.0));
/// The translucent side points, lighter than the edge so the panel text stays
/// readable where a point overlaps it.
const LOCK_FRAME_TIP: Color = Color::Srgba(bevy::color::Srgba::new(1.0, 0.5, 0.4, 0.55));
/// Side of the turned square that forms a tip.
const LOCK_TIP_SIDE: f32 = 16.0;
/// How far a tip's centre stands outside the frame edge, so less of the tip
/// overlaps the panel text.
const LOCK_TIP_OUTSET: f32 = 3.0;
/// The dark-red arrow heads flanking the Locked text.
const LOCK_ARROW: Color = Color::Srgba(bevy::color::palettes::css::DARK_RED);
/// The Locked text, a saturated red.
const LOCK_TEXT: Color = Color::Srgba(bevy::color::palettes::css::RED);
/// Arrow node and glyph sizes, close to the tag text height.
const LOCK_ARROW_BOX: f32 = 12.0;
const LOCK_ARROW_GLYPH: f32 = 18.0;
/// How far the tag row's bottom may stand below the panel's padding edge. The
/// tag rests on the frame's bottom edge and stays clear of the caption of the
/// panel below.
const LOCK_ROW_BOTTOM_PX: f32 = 0.0;
const LOCK_LABEL: &str = "Locked";

fn load_lock_art(
    atlas: &mut crate::ui_element_atlas::UiElementAtlas,
    dat_root: &crate::ui_element_atlas::UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Option<Vec<crate::ui_element_atlas::UiElementQuad>> {
    let mut quads = Vec::new();
    for (texture, count) in [
        ("menu    gauge", 4),
        ("menu    menu2fon", 6),
        ("menu    keytop", 2),
        ("menu    colorbal", 2),
    ] {
        let part = if matches!(texture, "menu    menu2fon" | "menu    keytop") {
            atlas.ensure_element_texture_cutout("menu    windowps", 212, texture, dat_root, images)
        } else {
            atlas.ensure_element_texture_gradient(
                "menu    windowps",
                212,
                texture,
                dat_root,
                images,
            )
        }?;
        if part.len() != count {
            return None;
        }
        quads.extend(part);
    }
    Some(quads)
}

fn lock_quad_node(index: usize, rect: Rect) -> Node {
    // The DAT orders four corners, six glyphs, two arrows, and two side glows.
    // Stretch the frame while keeping the label's original pixel size.
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: pt(rect.width()),
        height: pt(rect.height()),
        ..default()
    };
    match index {
        0..=3 => {
            if rect.min.x == 0.0 {
                node.left = pt(0.0);
            } else {
                node.right = pt(0.0);
            }
            if rect.min.y == 0.0 {
                node.top = pt(0.0);
            } else {
                node.top = Val::Percent(50.0);
            }
            node.height = Val::Percent(50.0);
        }
        4..=11 => {
            node.left = Val::Percent(50.0);
            node.margin.left = pt(rect.min.x - 56.0);
            node.bottom = pt(44.0 - rect.max.y);
        }
        _ => {
            if rect.min.x < 0.0 {
                node.left = pt(rect.min.x);
            } else {
                node.right = pt(112.0 - rect.max.x);
            }
            node.top = pt(0.0);
            node.height = Val::Percent(100.0);
        }
    }
    node
}

/// The numctrl sprites 1 and 2 point right and left, so the owned glyph
/// follows the same index to point toward the tag.
fn lock_arrow_glyph(index: usize) -> &'static str {
    if index == 1 {
        "\u{25ba}"
    } else {
        "\u{25c4}"
    }
}

fn spawn_lock_glyph(arrow: &mut ChildSpawnerCommands, index: usize) {
    arrow.spawn((
        TargetLockGlyph,
        Text::new(lock_arrow_glyph(index)),
        style::text_font(LOCK_ARROW_GLYPH),
        TextColor(LOCK_ARROW),
        Pickable::IGNORE,
    ));
}

fn spawn_lock_arrow(parent: &mut ChildSpawnerCommands, index: usize) {
    parent
        .spawn((
            TargetLockArrow(index),
            Node {
                width: style::Length::points(LOCK_ARROW_BOX).val(),
                height: style::Length::points(LOCK_ARROW_BOX).val(),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|arrow| spawn_lock_glyph(arrow, index));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn update_target_lock_art_system(
    mut commands: Commands,
    target: Res<Target>,
    lock_on: Res<LockOn>,
    mode: Res<crate::InputMode>,
    state: Res<SceneState>,
    art_selection: Option<Res<crate::hud::HudCursorArt>>,
    atlas: Option<ResMut<crate::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<crate::ui_element_atlas::UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<crate::ui_element_atlas::UiAdditiveMaterial>>>,
    mut rows: Query<&mut Node, (With<TargetLockRow>, Without<TargetLockArt>)>,
    mut frames: Query<
        &mut Node,
        (
            With<TargetLockFrame>,
            Without<TargetLockRow>,
            Without<TargetLockArt>,
        ),
    >,
    arrows: Query<(Entity, &TargetLockArrow, Has<ImageNode>)>,
    glyphs: Query<(Entity, &ChildOf), With<TargetLockGlyph>>,
    mut art: Query<
        (Entity, &mut Node, Has<TargetLockArtLoaded>),
        (With<TargetLockArt>, Without<TargetLockRow>),
    >,
) {
    let shown_target = match &*mode {
        crate::InputMode::SubTarget(st) => st.candidate.or(target.id),
        _ => target.id,
    };
    let locked = state.snapshot.stage == kuluu_snapshot::Stage::InZone
        && shown_target.is_some_and(|id| {
            lock_on.target_id == Some(id) && state.snapshot.entities.iter().any(|e| e.id == id)
        });
    let comparison = art_selection.as_deref().copied().unwrap_or_default()
        == crate::hud::HudCursorArt::ClientDat;
    let mut dat = match (atlas, dat_root, images) {
        (Some(atlas), Some(dat_root), Some(images)) => Some((atlas, dat_root, images)),
        _ => None,
    };
    // Only the owned provider draws the frame; the comparison art has its own.
    let frame_display = if locked && !comparison {
        Display::Flex
    } else {
        Display::None
    };
    for mut frame in &mut frames {
        if frame.display != frame_display {
            frame.display = frame_display;
        }
    }
    let mut use_art = false;
    for (entity, mut node, loaded) in &mut art {
        if !comparison {
            // The owned tag draws no frame sprites; drop a previous provider's.
            if loaded {
                commands
                    .entity(entity)
                    .despawn_related::<Children>()
                    .remove::<TargetLockArtLoaded>();
            }
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        }
        let mut ready = loaded;
        if locked && !ready {
            if let (Some(materials), Some((atlas, dat_root, images))) =
                (materials.as_deref_mut(), dat.as_mut())
            {
                if let Some(quads) = load_lock_art(atlas, dat_root, images) {
                    commands
                        .entity(entity)
                        .insert(TargetLockArtLoaded)
                        .with_children(|parent| {
                            for (index, quad) in quads.into_iter().enumerate() {
                                let mut child = parent.spawn((
                                    lock_quad_node(index, quad.rect),
                                    quad.transform(),
                                    Pickable::IGNORE,
                                ));
                                if quad.additive {
                                    child.insert(MaterialNode(materials.add(
                                        crate::ui_element_atlas::UiAdditiveMaterial::for_quad(
                                            &quad,
                                        ),
                                    )));
                                } else {
                                    child.insert(ImageNode {
                                        color: quad.color,
                                        ..ImageNode::new(quad.image)
                                    });
                                }
                            }
                        });
                    ready = true;
                }
            }
        }
        let display = if locked && ready {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        use_art |= ready;
    }
    for mut row in &mut rows {
        let display = if locked && !use_art {
            Display::Flex
        } else {
            Display::None
        };
        if row.display != display {
            row.display = display;
        }
    }
    if !comparison {
        for (entity, arrow, sprite) in &arrows {
            if sprite {
                commands.entity(entity).remove::<ImageNode>();
            }
            if !glyphs.iter().any(|(_, parent)| parent.parent() == entity) {
                commands
                    .entity(entity)
                    .with_children(|arrow_node| spawn_lock_glyph(arrow_node, arrow.0));
            }
        }
        return;
    }
    if !locked || use_art {
        return;
    }
    let Some((atlas, dat_root, images)) = dat.as_mut() else {
        return;
    };
    for (entity, arrow, loaded) in &arrows {
        if loaded {
            continue;
        }
        if let Some(quad) = atlas
            .ensure_element("menu    numctrl", arrow.0, dat_root, images)
            .and_then(|quads| quads.into_iter().next())
        {
            for (glyph, parent) in &glyphs {
                if parent.parent() == entity {
                    commands.entity(glyph).despawn();
                }
            }
            commands.entity(entity).insert(ImageNode {
                color: LOCK_COLOR,
                ..ImageNode::new(quad.image)
            });
        }
    }
}

const MARKER_ICON_GROUP: &str = "font    fontshp ";
const MARKER_ICON_PX: f32 = 16.0;
/// In from the frame's right edge and up from its top, inside the border.
const MARKER_ICON_RIGHT_PX: f32 = 7.0;
const MARKER_ICON_TOP_PX: f32 = -11.0;

/// The glyph code currently loaded into a [`TargetMarkerIcon`]'s image.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct TargetMarkerGlyph(u8);

/// Shows the header marker the shared resolver picks for the current target
/// (`nameplate_marker::header_marker`). The glyph is recomputed from the
/// snapshot each frame, so it follows despawn and zone change with the entity.
/// Without the UI DATs it stays hidden.
pub fn update_target_marker_system(
    mut commands: Commands,
    target: Res<Target>,
    state: Res<SceneState>,
    mut atlas: ResMut<crate::ui_element_atlas::UiElementAtlas>,
    dat_root: Res<crate::ui_element_atlas::UiElementDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Query<(Entity, Option<&TargetMarkerGlyph>, &mut Visibility), With<TargetMarkerIcon>>,
) {
    let wanted = target.id.and_then(|id| {
        state
            .snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| crate::nameplate_marker::header_marker(e, 0))
    });
    for (entity, loaded, mut visibility) in &mut icons {
        let mut loaded_glyph = loaded.map(|g| g.0);
        if let Some(code) = wanted.filter(|code| loaded_glyph != Some(*code)) {
            let index = usize::from(code - crate::nameplate_marker::FIRST_GLYPH_CODE);
            if let Some(quad) = atlas
                .ensure_element(MARKER_ICON_GROUP, index, &dat_root, &mut images)
                .and_then(|quads| quads.into_iter().next())
            {
                commands.entity(entity).insert((
                    ImageNode {
                        color: quad.color,
                        ..ImageNode::new(quad.image)
                    },
                    TargetMarkerGlyph(code),
                ));
                loaded_glyph = Some(code);
            }
        }
        let shown = wanted.is_some() && loaded_glyph == wanted;
        let want = if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

pub fn spawn_target_panel(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            TargetPanel,
            crate::hud::window_effect::WindowEffectSurface,
            HudPlace::at(HudRegion::RightColumn),
            crate::hud::chrome::PanelChrome::PLAIN,
            Node {
                // The title stands above the frame; the margin keeps it clear
                // of the panel above.
                margin: UiRect::top(style::space::TITLE_PROTRUSION.val()),
                min_height: pt(42.0),
                padding: UiRect {
                    left: pt(4.0),
                    right: pt(4.0),
                    top: pt(4.0),
                    bottom: pt(12.0),
                },
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: pt(3.0),
                overflow: Overflow::visible(),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
        ))
        .with_children(|p| {
            p.spawn((
                TargetLockArt,
                ZIndex(2),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(-1.0),
                    right: pt(-1.0),
                    top: pt(-2.0),
                    bottom: pt(-2.0),
                    display: Display::None,
                    ..default()
                },
            ));
            p.spawn((
                TargetLockFrame,
                // Below the title and name so the frame edge runs behind the
                // title text instead of striking through it.
                ZIndex(-1),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: style::Length::points(-2.0).val(),
                    right: style::Length::points(-2.0).val(),
                    top: style::Length::points(-2.0).val(),
                    bottom: style::Length::points(-2.0).val(),
                    border: UiRect::all(style::Length::points(2.0).val()),
                    display: Display::None,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
                BorderColor::all(LOCK_FRAME),
            ))
            .with_children(|frame| {
                // A wide translucent point on each side edge, as tall as the
                // panel; half of it stands outside the frame.
                for side in [-1.0_f32, 1.0] {
                    let inset = style::Length::points(-LOCK_TIP_OUTSET - LOCK_TIP_SIDE / 2.0).val();
                    frame.spawn((
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: if side < 0.0 { inset } else { Val::Auto },
                            right: if side > 0.0 { inset } else { Val::Auto },
                            top: Val::Percent(50.0),
                            margin: UiRect::top(style::Length::points(-LOCK_TIP_SIDE / 2.0).val()),
                            width: style::Length::points(LOCK_TIP_SIDE).val(),
                            height: style::Length::points(LOCK_TIP_SIDE).val(),
                            ..default()
                        },
                        UiTransform::from_rotation(Rot2::degrees(45.0)),
                        BackgroundColor(LOCK_FRAME_TIP),
                    ));
                }
            });
            crate::hud::chrome::spawn_title_row(p, |holder| {
                style::spawn_outlined(
                    holder,
                    Node::default(),
                    TargetTitle,
                    "Target",
                    9.0,
                    theme::TEXT,
                );
            });
            p.spawn((
                TargetMarkerIcon,
                Node {
                    position_type: PositionType::Absolute,
                    right: pt(MARKER_ICON_RIGHT_PX),
                    top: pt(MARKER_ICON_TOP_PX),
                    width: pt(MARKER_ICON_PX),
                    height: pt(MARKER_ICON_PX),
                    ..default()
                },
                Visibility::Hidden,
                ZIndex(2),
            ));
            style::spawn_outlined_entity_name(
                p,
                Node {
                    min_height: pt(24.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                TargetHeader,
                "",
                11.0,
                theme::TEXT,
                LineHeight::Px(12.0),
            );

            p.spawn((
                TargetLockRow,
                ZIndex(2),
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(0.0),
                    right: pt(0.0),
                    // On the bottom frame edge, below the HP bar.
                    bottom: style::Length::points(LOCK_ROW_BOTTOM_PX).val(),
                    display: Display::None,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    min_width: pt(0.0),
                    ..default()
                },
            ))
            .with_children(|row| {
                spawn_lock_arrow(row, 1);
                row.spawn((
                    TargetLockTag,
                    Node {
                        padding: UiRect::horizontal(style::Length::points(3.0).val()),
                        ..default()
                    },
                ))
                .with_children(|tag| {
                    style::spawn_outlined(
                        tag,
                        Node::default(),
                        TargetLockBadge,
                        "",
                        9.0,
                        LOCK_TEXT,
                    );
                });
                spawn_lock_arrow(row, 2);
            });

            p.spawn((
                TargetEngagedBadge,
                Node {
                    display: Display::None,
                    ..default()
                },
                Text::new(""),
                style::text_font(style::text_size::SMALL),
                TextColor(theme::DANGER),
            ));

            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::FlexEnd,
                column_gap: pt(4.0),
                position_type: PositionType::Absolute,
                left: pt(0.0),
                right: pt(0.0),
                bottom: pt(5.0),
                padding: UiRect::right(pt(HP_BAR_RIGHT_INSET_PX)),
                ..default()
            })
            .with_children(|row| {
                let gauge = Gauge::new(GaugeKind::Hp, 1.0, 0.0).spawn(row);
                let mut commands = row.commands();
                commands.entity(gauge.root).insert(TargetHpGauge);
                commands.entity(gauge.track).insert(TargetHpTrack);
                commands.entity(gauge.fill).insert(TargetHpFill);
                for band in gauge.bands {
                    commands.entity(band).insert(TargetBarBands);
                }
            });

            // Target details (kind, HP percent, distance) on their own line,
            // so the reference-width panel never overflows. Hidden in the
            // baseline, which shows only the name and bar.
            p.spawn((
                TargetDetailsRow,
                Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::FlexEnd,
                    column_gap: pt(4.0),
                    padding: UiRect::right(pt(HP_BAR_RIGHT_INSET_PX)),
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|row| {
                row.spawn((
                    TargetHpText,
                    Text::new("—"),
                    style::text_font(style::text_size::SMALL),
                    TextColor(theme::MUTED),
                ));
                row.spawn((
                    TargetDistText,
                    Text::new(""),
                    style::text_font(style::text_size::SMALL),
                    TextColor(theme::MUTED),
                ));
            });
        });
}

/// The Target HP gauge's parts, painted together.
#[derive(SystemParam)]
pub struct TargetGauge<'w, 's> {
    root: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<TargetHpGauge>,
            Without<TargetHpFill>,
            Without<TargetBarBands>,
            Without<TargetPanel>,
            Without<TargetDetailsRow>,
            Without<TargetEngagedBadge>,
        ),
    >,
    track:
        Query<'w, 's, &'static mut BackgroundColor, (With<TargetHpTrack>, Without<TargetHpFill>)>,
    bands: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<TargetBarBands>,
            Without<TargetHpFill>,
            Without<TargetPanel>,
            Without<TargetDetailsRow>,
            Without<TargetEngagedBadge>,
        ),
    >,
    fill: Query<
        'w,
        's,
        (&'static mut Node, &'static mut BackgroundColor),
        (
            With<TargetHpFill>,
            Without<TargetPanel>,
            Without<TargetDetailsRow>,
            Without<TargetEngagedBadge>,
        ),
    >,
}

impl TargetGauge<'_, '_> {
    fn apply(&mut self, shown: bool, pct: u8, paint: GaugePaint) {
        let (track_bg, fill_bg) = paint.backgrounds();
        if let Ok(mut node) = self.root.single_mut() {
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        for mut node in self.bands.iter_mut() {
            if node.display != paint.bands_display() {
                node.display = paint.bands_display();
            }
        }
        if let Ok(mut track) = self.track.single_mut() {
            track.set_if_neq(BackgroundColor(track_bg));
        }
        if let Ok((mut fill, mut bg)) = self.fill.single_mut() {
            let width = Val::Percent((pct as f32).clamp(0.0, 100.0));
            if fill.width != width {
                fill.width = width;
            }
            bg.set_if_neq(BackgroundColor(fill_bg));
        }
    }
}

/// While the sub-target picker is up the frame tracks the live cursor
/// candidate, so the swap shows before the commit.
pub fn update_target_panel_system(
    target: Res<Target>,
    mode: Res<crate::InputMode>,
    state: Res<SceneState>,
    lock_on: Res<LockOn>,
    settings: Res<crate::hud::party_frame::PartyFrameSettings>,
    name_colors: Res<crate::nameplate_color::NameColorTable>,
    layout: Option<Res<crate::mog_layout_view::MogLayoutView>>,
    mut panel_q: Query<(&mut Node, &mut BorderColor), (With<TargetPanel>, Without<TargetHpFill>)>,
    mut details_row_q: Query<
        &mut Node,
        (
            With<TargetDetailsRow>,
            Without<TargetPanel>,
            Without<TargetHpFill>,
        ),
    >,
    mut header_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<TargetHeader>,
            Without<TargetHpText>,
            Without<TargetDistText>,
            Without<TargetEngagedBadge>,
            Without<TargetLockBadge>,
        ),
    >,
    mut gauge: TargetGauge,
    mut hp_text_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<TargetHpText>,
            Without<TargetHeader>,
            Without<TargetDistText>,
            Without<TargetEngagedBadge>,
            Without<TargetLockBadge>,
        ),
    >,
    mut dist_q: Query<
        &mut Text,
        (
            With<TargetDistText>,
            Without<TargetHeader>,
            Without<TargetHpText>,
            Without<TargetEngagedBadge>,
            Without<TargetLockBadge>,
        ),
    >,
    mut engaged_q: Query<
        (&mut Text, &mut Node),
        (
            With<TargetEngagedBadge>,
            Without<TargetPanel>,
            Without<TargetHpFill>,
            Without<TargetDetailsRow>,
            Without<TargetBarBands>,
            Without<TargetHeader>,
            Without<TargetHpText>,
            Without<TargetDistText>,
            Without<TargetLockBadge>,
        ),
    >,
    mut lock_q: Query<
        &mut Text,
        (
            With<TargetLockBadge>,
            Without<TargetHeader>,
            Without<TargetHpText>,
            Without<TargetDistText>,
            Without<TargetEngagedBadge>,
        ),
    >,
) {
    if !state.is_changed()
        && !target.is_changed()
        && !mode.is_changed()
        && !lock_on.is_changed()
        && !settings.is_changed()
        && !name_colors.is_changed()
        && !layout.as_ref().is_some_and(|layout| layout.is_changed())
    {
        return;
    }

    let Ok((mut panel_node, mut panel_border)) = panel_q.single_mut() else {
        return;
    };

    let target_id = match &*mode {
        crate::InputMode::SubTarget(st) => st.candidate.or(target.id),
        // The reference hides the target window while the trade window is open.
        crate::InputMode::Trade => None,
        // The reference Mog House Layout view drew no target window
        // (docs/mog-layout-reference-observations-20261216.json).
        _ if layout.as_deref().is_some_and(|layout| layout.active) => None,
        _ => target.id,
    };
    let Some(target_id) = target_id else {
        if panel_node.display != Display::None {
            panel_node.display = Display::None;
        }
        return;
    };

    let snap = &state.snapshot;
    let Some(ent) = snap.entities.iter().find(|e| e.id == target_id) else {
        if panel_node.display != Display::None {
            panel_node.display = Display::None;
        }
        return;
    };

    if panel_node.display == Display::None {
        panel_node.display = Display::Flex;
    }

    let self_engaged_on_target = snap
        .self_char_id
        .and_then(|sid| snap.entities.iter().find(|e| e.id == sid))
        .map(|self_pc| self_pc.bt_target_id == target_id)
        .unwrap_or(false);
    let goal_engaged_on_target = matches!(
        snap.current_goal,
        Some(ReactorGoal::Engaged { target_id: g, .. }) if g == target_id
    );
    let engaged_on_this = self_engaged_on_target || goal_engaged_on_target;
    let want_border = if engaged_on_this {
        theme::DANGER
    } else {
        crate::hud::chrome::panel_edge(&settings)
    };
    if panel_border.left != want_border {
        *panel_border = BorderColor::all(want_border);
    }
    if let Ok((mut text, mut node)) = engaged_q.single_mut() {
        let want = engaged_row_text(engaged_on_this, settings.show_target_details);
        let display = if want.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        if text.as_str() != want {
            **text = want.to_string();
        }
    }

    if let Ok(mut text) = lock_q.single_mut() {
        let want = if lock_on.target_id == Some(target_id) {
            LOCK_LABEL
        } else {
            ""
        };
        if text.as_str() != want {
            **text = want.to_string();
        }
    }

    if let Ok((mut text, mut color)) = header_q.single_mut() {
        let want_color = crate::nameplate_color::name_color_choice(
            ent,
            crate::nameplate_color::SelfContext {
                self_id: snap.self_char_id,
                party: &snap.party,
            },
        )
        .resolve(&name_colors);
        if color.0 != want_color {
            color.0 = want_color;
        }
        let want = format_header(ent, master_name(snap, ent));
        if **text != want {
            **text = want;
        }
    }

    let pct = ent.hp_pct.unwrap_or(0);
    let paint = if settings.hp_ramp_colors {
        GaugePaint::Flat {
            fill: hp_color(pct),
            track: theme::CELL_BG,
        }
    } else {
        GaugePaint::Reference
    };
    let hidden = ent.target_hp_hidden_by_flags()
        || ent.is_door()
        || crate::nameplate::model_suppresses_name(ent.look.as_ref());
    gauge.apply(!hidden, pct, paint);

    let details = settings.show_target_details;
    if let Ok(mut row) = details_row_q.single_mut() {
        let want = if details {
            Display::Flex
        } else {
            Display::None
        };
        if row.display != want {
            row.display = want;
        }
    }
    if let Ok((mut text, _tc)) = hp_text_q.single_mut() {
        let want = match ent.hp_pct {
            _ if !details => String::new(),
            Some(p) => format!("[{}] {p}%", ent.kind.tag()),
            None => format!("[{}] —", ent.kind.tag()),
        };
        if **text != want {
            **text = want;
        }
    }

    if let Ok(mut text) = dist_q.single_mut() {
        let dx = snap.self_pos.pos.x - ent.pos.x;
        let dy = snap.self_pos.pos.y - ent.pos.y;
        let dz = snap.self_pos.pos.z - ent.pos.z;
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        let want = if details {
            format!("d={d:.1}y")
        } else {
            String::new()
        };
        if **text != want {
            **text = want;
        }
    }
}

pub fn detect_swing_pulse_system(
    time: Res<Time>,
    state: Res<crate::snapshot::SceneState>,
    mut pulse: ResMut<SwingPulse>,
) {
    let count = crate::snapshot::rendered_chat(&state)
        .iter()
        .filter(|l| l.channel.is_battle_action())
        .count();
    if count > pulse.prev_battle_count {
        pulse.last_swing_secs = time.elapsed_secs();
    }
    pulse.prev_battle_count = count;
}

pub fn pulse_engaged_badge_color_system(
    time: Res<Time>,
    pulse: Res<SwingPulse>,
    mut q: Query<&mut TextColor, With<TargetEngagedBadge>>,
) {
    let Ok(mut tc) = q.single_mut() else {
        return;
    };
    let elapsed = (time.elapsed_secs() - pulse.last_swing_secs).max(0.0);
    let t = (elapsed / PULSE_DECAY_SECS).clamp(0.0, 1.0);

    let base = theme::DANGER.to_srgba();
    let flash = bevy::prelude::Color::WHITE.to_srgba();
    let r = flash.red + (base.red - flash.red) * t;
    let g = flash.green + (base.green - flash.green) * t;
    let b = flash.blue + (base.blue - flash.blue) * t;
    let want = bevy::prelude::Color::srgb(r, g, b);
    if tc.0 != want {
        tc.0 = want;
    }
}

/// The header is the name, as on the reference, with the master's name in
/// parentheses on a second line for a pet or charmed monster. The kind tag
/// moves to the optional details line.
fn format_header(ent: &WireEntity, master: Option<&str>) -> String {
    let raw = ent.name.as_deref().unwrap_or("?");
    let name = if ent.is_door() {
        door_name_lines(raw)
    } else {
        break_after_colon(raw)
    };
    match master {
        Some(master) => format!("{name}\n({master})"),
        None => name.to_string(),
    }
}

/// A door's name takes two lines in the reference: the prefix and its colon,
/// then the place (`Door:` / `Back to Town`).
fn door_name_lines(name: &str) -> String {
    match name.split_once(':') {
        Some((prefix, place)) if !place.trim().is_empty() => {
            format!("{prefix}:\n{}", place.trim_start())
        }
        _ => name.to_string(),
    }
}

/// Door names run a prefix into the place name (`Door:Blacksmiths' Guild`).
/// The reference wraps after the colon, so a break opportunity follows it.
fn break_after_colon(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    let mut chars = name.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == ':' && chars.peek().is_some_and(|n| !n.is_whitespace()) {
            out.push('\u{200B}');
        }
    }
    out
}

/// The name of the entity that controls `ent`: the player for the own pet,
/// otherwise its known master. A released monster must not retain a stale owner line.
fn master_name<'a>(snap: &'a kuluu_snapshot::SceneSnapshot, ent: &WireEntity) -> Option<&'a str> {
    if snap.self_pet_targid == Some(ent.act_index) {
        return snap.char_name.as_deref();
    }
    if ent.kind != EntityKind::Pet {
        return None;
    }
    let master = snap
        .entity_masters
        .iter()
        .find(|m| m.act_index == ent.act_index)?
        .master_act_index;
    snap.entities
        .iter()
        .find(|e| e.act_index == master)
        .and_then(|e| e.name.as_deref())
}

fn hp_color(pct: u8) -> Color {
    match pct {
        76..=100 => theme::HEALTH_HIGH,
        26..=75 => theme::HEALTH_MID,
        _ => theme::HEALTH_LOW,
    }
}

#[cfg(test)]
mod header_tests {
    use super::*;

    #[test]
    fn a_door_name_breaks_after_its_colon_into_two_lines() {
        assert_eq!(door_name_lines("Door: Back to Town"), "Door:\nBack to Town");
        assert_eq!(door_name_lines("Door:Mage Guild"), "Door:\nMage Guild");
        assert_eq!(door_name_lines("Door"), "Door");
    }

    #[test]
    fn a_colon_run_into_a_word_gets_a_break_opportunity() {
        assert_eq!(
            break_after_colon("Door:Blacksmiths' Guild"),
            "Door:\u{200B}Blacksmiths' Guild"
        );
        assert_eq!(break_after_colon("Door: Wooden"), "Door: Wooden");
        assert_eq!(break_after_colon("Mandy"), "Mandy");
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    /// The panel waits for the host schedule and then exists once, hidden
    /// until a target is selected.
    #[test]
    fn the_plugin_spawns_one_hidden_panel_on_its_schedule() {
        let mut app = App::new();
        app.init_schedule(EnterGame);
        app.add_plugins(TargetPanelPlugin::new(EnterGame));
        let panels = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<TargetPanel>>();
            q.iter(world).map(|node| node.display).collect::<Vec<_>>()
        };
        assert!(panels(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        assert_eq!(panels(&mut app), [Display::None]);
        assert!(app.world().contains_resource::<SwingPulse>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn target_hp_visibility_follows_flags_models_and_selection_lifecycle() {
        use crate::input_mode::{InputMode, SubTargetAction, SubTargetState};
        use kuluu_snapshot::{EntityLook, SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<crate::hud::party_frame::PartyFrameSettings>()
            .init_resource::<crate::nameplate_color::NameColorTable>()
            .add_systems(Startup, spawn_target_panel)
            .add_systems(Update, update_target_panel_system);
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot {
            stage: Stage::InZone,
            entities: vec![ent("Fixture", EntityKind::Npc, Some(100), 0.0)],
            ..default()
        };
        app.world_mut().resource_mut::<Target>().id = Some(1);
        app.update();
        let world = app.world_mut();
        let track = world
            .query_filtered::<Entity, With<TargetHpGauge>>()
            .single(world)
            .unwrap();
        let panel = world
            .query_filtered::<Entity, With<TargetPanel>>()
            .single(world)
            .unwrap();
        let header = world
            .query_filtered::<Entity, With<TargetHeader>>()
            .single(world)
            .unwrap();
        let fill = world
            .query_filtered::<Entity, With<TargetHpFill>>()
            .single(world)
            .unwrap();
        for (flags, force_visible, model, display) in [
            (None, false, None, Display::Flex),
            (Some(0x20), false, None, Display::None),
            (Some(0), false, None, Display::Flex),
            (Some(0), true, None, Display::None),
            (Some(0), false, Some(51), Display::None),
            (Some(0), false, Some(255), Display::Flex),
        ] {
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                let entity = &mut state.snapshot.entities[0];
                entity.name_vis = flags;
                entity.char_flags.play_online = force_visible;
                entity.look = model.map(|modelid| EntityLook::Standard { modelid });
            }
            app.update();
            assert_eq!(app.world().get::<Node>(track).unwrap().display, display);
            assert_eq!(
                app.world().get::<Node>(panel).unwrap().display,
                Display::Flex
            );
            assert_eq!(app.world().get::<Text>(header).unwrap().as_str(), "Fixture");
        }
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            let entity = &mut state.snapshot.entities[0];
            entity.kind = EntityKind::Pc;
            entity.name_vis = Some(0x20);
            entity.char_flags.play_online = true;
            entity.hp_pct = Some(0);
            let mut object = ent("Object", EntityKind::Npc, Some(100), 0.0);
            object.id = 2;
            object.look = Some(EntityLook::Standard { modelid: 51 });
            state.snapshot.entities.push(object);
        }
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::Flex
        );
        assert_eq!(
            app.world().get::<Node>(fill).unwrap().width,
            Val::Percent(0.0)
        );
        let mut subtarget = SubTargetState::open(SubTargetAction::PickSub, 0, InputMode::World);
        subtarget.candidate = Some(2);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::SubTarget(subtarget);
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::None
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::Flex
        );
        app.world_mut().resource_mut::<Target>().id = None;
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::None
        );
        app.world_mut().resource_mut::<Target>().id = Some(1);
        app.update();
        assert_eq!(
            app.world().get::<Node>(track).unwrap().display,
            Display::Flex
        );
        for stage in [Stage::Zoning, Stage::Disconnected] {
            app.world_mut().resource_mut::<SceneState>().snapshot =
                SceneSnapshot { stage, ..default() };
            app.update();
            assert_eq!(
                app.world().get::<Node>(panel).unwrap().display,
                Display::None
            );
        }
    }

    fn owned_lock_world(locked: bool) -> World {
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::Owned);
        world.init_resource::<crate::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn {
            target_id: locked.then_some(1),
        });
        world.insert_resource(SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                stage: kuluu_snapshot::Stage::InZone,
                entities: vec![ent("Ordinary", EntityKind::Npc, Some(100), 0.0)],
                ..default()
            },
            ..default()
        });
        world.run_system_once(spawn_target_panel).unwrap();
        world
    }

    #[test]
    fn the_trade_window_hides_the_target_window() {
        use crate::input_mode::InputMode;
        use kuluu_snapshot::{SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<crate::hud::party_frame::PartyFrameSettings>()
            .init_resource::<crate::nameplate_color::NameColorTable>()
            .add_systems(Startup, spawn_target_panel)
            .add_systems(Update, update_target_panel_system);
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot {
            stage: Stage::InZone,
            entities: vec![ent("Fixture", EntityKind::Npc, Some(100), 0.0)],
            ..default()
        };
        app.world_mut().resource_mut::<Target>().id = Some(1);
        app.update();
        let world = app.world_mut();
        let panel = world
            .query_filtered::<Entity, With<TargetPanel>>()
            .single(world)
            .unwrap();
        assert_eq!(world.get::<Node>(panel).unwrap().display, Display::Flex);
        *world.resource_mut::<InputMode>() = InputMode::Trade;
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::None
        );
    }

    #[test]
    fn owned_tag_shows_only_when_locked_and_loads_no_atlas() {
        // No atlas, DAT root or image resources exist: the system must not need them.
        let mut world = owned_lock_world(false);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        let row = world
            .query_filtered::<Entity, With<TargetLockRow>>()
            .single(&world)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
        world.resource_mut::<LockOn>().target_id = Some(1);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::Flex);
        let art = world
            .query_filtered::<&Node, With<TargetLockArt>>()
            .single(&world)
            .unwrap();
        assert_eq!(art.display, Display::None);
        assert_eq!(world.query::<&ImageNode>().iter(&world).count(), 0);
        let glyphs: Vec<_> = world
            .query_filtered::<&Text, With<TargetLockGlyph>>()
            .iter(&world)
            .map(|t| t.0.clone())
            .collect();
        assert_eq!(glyphs, ["\u{25ba}", "\u{25c4}"]);
        assert_eq!(world.query::<&TargetLockTag>().iter(&world).count(), 1);
        let frame = world
            .query_filtered::<&Node, With<TargetLockFrame>>()
            .single(&world)
            .unwrap();
        assert_eq!(frame.display, Display::Flex);
        world.resource_mut::<LockOn>().target_id = None;
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
    }

    #[test]
    fn lock_tag_and_tips_stay_near_the_panel() {
        // The tag may dip only slightly past the padding edge, so it never
        // reaches the caption of the panel below.
        const { assert!(LOCK_ROW_BOTTOM_PX >= -LOCK_ARROW_BOX / 4.0) };
        // A tip stands out by under half of the 42 px panel height.
        const REACH: f32 = LOCK_TIP_SIDE * std::f32::consts::FRAC_1_SQRT_2 + LOCK_TIP_OUTSET;
        const { assert!(REACH <= 15.0, "tip reach") };
        // Its diagonal does not exceed the panel height.
        const { assert!(LOCK_TIP_SIDE * std::f32::consts::SQRT_2 <= 42.0) };
        // The arrows stay close to the 9 px tag text height.
        const { assert!(LOCK_ARROW_BOX <= 14.0) };
    }

    #[test]
    fn lock_glyphs_are_in_the_bundled_font() {
        use ab_glyph::Font as _;
        let font = ab_glyph::FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO)
            .expect("bundled font");
        assert!([1, 2]
            .iter()
            .flat_map(|&i| lock_arrow_glyph(i).chars())
            .all(|c| font.glyph_id(c).0 != 0));
    }

    #[test]
    fn selecting_owned_tears_down_the_comparison_sprites() {
        let mut world = owned_lock_world(true);
        let art = world
            .query_filtered::<Entity, With<TargetLockArt>>()
            .single(&world)
            .unwrap();
        let sprite = world
            .spawn((Node::default(), ImageNode::default(), ChildOf(art)))
            .id();
        world.entity_mut(art).insert(TargetLockArtLoaded);
        let arrows: Vec<_> = world
            .query_filtered::<Entity, With<TargetLockArrow>>()
            .iter(&world)
            .collect();
        for arrow in &arrows {
            world.entity_mut(*arrow).insert(ImageNode::default());
            let glyphs: Vec<_> = world
                .query_filtered::<(Entity, &ChildOf), With<TargetLockGlyph>>()
                .iter(&world)
                .filter(|(_, p)| p.parent() == *arrow)
                .map(|(e, _)| e)
                .collect();
            for glyph in glyphs {
                world.despawn(glyph);
            }
        }
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert!(world.get_entity(sprite).is_err());
        assert!(world.get::<TargetLockArtLoaded>(art).is_none());
        assert_eq!(world.query::<&ImageNode>().iter(&world).count(), 0);
        assert_eq!(world.query::<&TargetLockGlyph>().iter(&world).count(), 2);
        // A second pass adds nothing.
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.query::<&TargetLockGlyph>().iter(&world).count(), 2);
    }

    #[test]
    fn lock_label_has_glyphs_in_the_bundled_font() {
        use ab_glyph::Font as _;
        let font = ab_glyph::FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO)
            .expect("bundled font");
        assert!(LOCK_LABEL.chars().all(|c| font.glyph_id(c).0 != 0));
    }

    #[test]
    fn real_dat_lock_arrows_follow_the_locked_target_without_reloading() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(
            std::sync::Arc::new(root),
        )));
        world.init_resource::<crate::ui_element_atlas::UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.insert_resource(Target { id: Some(1) });
        world.init_resource::<LockOn>();
        world.init_resource::<crate::InputMode>();
        world.insert_resource(SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                stage: kuluu_snapshot::Stage::InZone,
                entities: vec![
                    ent("First", EntityKind::Npc, Some(100), 0.0),
                    WireEntity {
                        id: 2,
                        ..ent("Second", EntityKind::Npc, Some(100), 0.0)
                    },
                ],
                ..default()
            },
            ..default()
        });
        world.run_system_once(spawn_target_panel).unwrap();
        let row = world
            .query_filtered::<Entity, With<TargetLockRow>>()
            .single(&world)
            .unwrap();
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
        assert_eq!(world.resource::<Assets<Image>>().len(), 0);

        world.resource_mut::<LockOn>().target_id = Some(1);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::Flex);
        assert_eq!(
            world
                .query_filtered::<&ImageNode, With<TargetLockArrow>>()
                .iter(&world)
                .count(),
            2
        );
        let images = world.resource::<Assets<Image>>().len();
        world.resource_mut::<LockOn>().target_id = Some(2);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
        world.resource_mut::<Target>().id = Some(2);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::Flex);
        assert_eq!(world.resource::<Assets<Image>>().len(), images);
        world.resource_mut::<Target>().id = None;
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
    }

    #[test]
    fn real_dat_lock_shape_has_one_owner_and_cleans_up_across_session_boundaries() {
        use crate::ui_element_atlas::{UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot};
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<UiAdditiveMaterial>>();
        world.init_resource::<crate::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn { target_id: Some(1) });
        world.insert_resource(SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                stage: kuluu_snapshot::Stage::InZone,
                entities: vec![ent("Ordinary", EntityKind::Npc, Some(100), 0.0)],
                ..default()
            },
            ..default()
        });
        world.run_system_once(spawn_target_panel).unwrap();
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        let art = world
            .query_filtered::<Entity, With<TargetLockArt>>()
            .single(&world)
            .unwrap();
        let row = world
            .query_filtered::<Entity, With<TargetLockRow>>()
            .single(&world)
            .unwrap();
        assert_eq!(world.get::<Node>(art).unwrap().display, Display::Flex);
        assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
        assert!(world.get::<TargetLockArtLoaded>(art).is_some());
        assert_eq!(world.get::<Children>(art).unwrap().len(), 14);
        assert_eq!(
            world
                .query::<&MaterialNode<UiAdditiveMaterial>>()
                .iter(&world)
                .count(),
            6
        );
        let images = world.resource::<Assets<Image>>().len();
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Children>(art).unwrap().len(), 14);
        let mut sub = crate::input_mode::SubTargetState::open(
            crate::input_mode::SubTargetAction::PickSub,
            0,
            crate::InputMode::World,
        );
        sub.candidate = Some(2);
        *world.resource_mut::<crate::InputMode>() = crate::InputMode::SubTarget(sub);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(art).unwrap().display, Display::None);
        *world.resource_mut::<crate::InputMode>() = crate::InputMode::World;
        world.resource_mut::<LockOn>().target_id = None;
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(art).unwrap().display, Display::None);
        world.resource_mut::<LockOn>().target_id = Some(1);
        for stage in [
            kuluu_snapshot::Stage::Zoning,
            kuluu_snapshot::Stage::Disconnected,
        ] {
            world.resource_mut::<SceneState>().snapshot.stage = stage;
            world
                .run_system_once(update_target_lock_art_system)
                .unwrap();
            assert_eq!(world.get::<Node>(art).unwrap().display, Display::None);
            assert_eq!(world.get::<Node>(row).unwrap().display, Display::None);
        }
        world.resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        world.resource_mut::<Target>().id = None;
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(art).unwrap().display, Display::None);
        world.resource_mut::<Target>().id = Some(1);
        let panel = world
            .query_filtered::<Entity, With<TargetPanel>>()
            .single(&world)
            .unwrap();
        world.despawn(panel);
        world.run_system_once(spawn_target_panel).unwrap();
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        let new_art = world
            .query_filtered::<Entity, With<TargetLockArt>>()
            .single(&world)
            .unwrap();
        assert_ne!(new_art, art);
        assert_eq!(world.get::<Node>(new_art).unwrap().display, Display::Flex);
        assert_eq!(world.get::<Children>(new_art).unwrap().len(), 14);
        assert_eq!(world.resource::<Assets<Image>>().len(), images);
    }

    #[test]
    fn lock_shape_missing_dat_keeps_the_native_label_fallback() {
        use crate::ui_element_atlas::{UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot};
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.init_resource::<UiElementDatRoot>();
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<UiAdditiveMaterial>>();
        world.init_resource::<crate::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn { target_id: Some(1) });
        world.insert_resource(SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                stage: kuluu_snapshot::Stage::InZone,
                entities: vec![ent("Ordinary", EntityKind::Npc, Some(100), 0.0)],
                ..default()
            },
            ..default()
        });
        world.run_system_once(spawn_target_panel).unwrap();
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        let row = world
            .query_filtered::<&Node, With<TargetLockRow>>()
            .single(&world)
            .unwrap();
        assert_eq!(row.display, Display::Flex);
        let art = world
            .query_filtered::<&Node, With<TargetLockArt>>()
            .single(&world)
            .unwrap();
        assert_eq!(art.display, Display::None);
        assert_eq!(world.resource::<Assets<Image>>().len(), 0);
    }
    use kuluu_snapshot::Vec3;

    fn ent(name: &str, kind: EntityKind, hp: Option<u8>, x: f32) -> WireEntity {
        WireEntity {
            id: 1,
            act_index: 0,
            kind,
            name: Some(name.into()),
            pos: Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: hp,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    /// Gated on an identified retail-2026 install (self-skips): the '?' shows only while the
    /// target has the New Adventurer flag.
    #[test]
    fn real_dat_marker_follows_the_new_adventurer_flag() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(
            std::sync::Arc::new(root),
        )));
        world.init_resource::<crate::ui_element_atlas::UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.insert_resource(Target { id: Some(1) });
        let mut flagged = ent("Readability", EntityKind::Pc, Some(100), 0.0);
        flagged.char_flags.new_character = true;
        let mut state = SceneState::default();
        state.snapshot.entities = vec![flagged];
        world.insert_resource(state);
        let icon = world.spawn((TargetMarkerIcon, Visibility::Hidden)).id();
        let shown = |world: &mut World| {
            world.run_system_once(update_target_marker_system).unwrap();
            *world.get::<Visibility>(icon).unwrap() == Visibility::Inherited
        };
        assert!(shown(&mut world));
        assert!(world.get::<ImageNode>(icon).is_some(), "the '?' art loaded");
        assert_eq!(
            world.get::<TargetMarkerGlyph>(icon).unwrap().0,
            crate::nameplate_marker::glyph::NEW_PLAYER
        );
        world.resource_mut::<SceneState>().snapshot.entities[0]
            .char_flags
            .mentor = true;
        assert!(shown(&mut world));
        assert_eq!(
            world.get::<TargetMarkerGlyph>(icon).unwrap().0,
            crate::nameplate_marker::glyph::MENTOR,
            "mentor replaces the '?' in the header"
        );
        world.resource_mut::<SceneState>().snapshot.entities[0]
            .char_flags
            .mentor = false;
        world.resource_mut::<SceneState>().snapshot.entities[0]
            .char_flags
            .new_character = false;
        assert!(!shown(&mut world));
        world.resource_mut::<Target>().id = None;
        assert!(!shown(&mut world));
    }

    #[test]
    fn the_engaged_row_needs_the_optional_target_details() {
        assert_eq!(engaged_row_text(true, false), "");
        assert_eq!(engaged_row_text(false, true), "");
        assert_eq!(engaged_row_text(true, true), "⚔ Engaged");
    }

    #[test]
    fn header_is_the_name_alone() {
        assert_eq!(
            format_header(&ent("Mandy", EntityKind::Mob, Some(50), 0.0), None),
            "Mandy"
        );
        assert_eq!(EntityKind::Npc.tag(), "npc");
    }

    #[test]
    fn a_controlled_target_names_its_master_on_a_second_line() {
        let mut hare = ent("Forest Hare", EntityKind::Pet, Some(90), 0.0);
        hare.act_index = 0x0111;
        let mut owner = ent("Surveyref", EntityKind::Pc, Some(100), 1.0);
        owner.act_index = 0x0400;
        let mut snap = kuluu_snapshot::SceneSnapshot {
            entities: vec![hare.clone(), owner],
            ..Default::default()
        };
        assert_eq!(master_name(&snap, &hare), None);

        snap.entity_masters.push(kuluu_snapshot::EntityMaster {
            act_index: 0x0111,
            master_act_index: 0x0400,
        });
        let master = master_name(&snap, &hare);
        assert_eq!(format_header(&hare, master), "Forest Hare\n(Surveyref)");

        hare.kind = EntityKind::Mob;
        assert_eq!(master_name(&snap, &hare), None);
        hare.kind = EntityKind::Pet;
        snap.entity_masters.clear();
        snap.char_name = Some("Shadenative".into());
        snap.self_pet_targid = Some(0x0111);
        assert_eq!(master_name(&snap, &hare), Some("Shadenative"));
    }

    #[test]
    fn hp_bands() {
        assert_eq!(hp_color(100), theme::HEALTH_HIGH);
        assert_eq!(hp_color(50), theme::HEALTH_MID);
        assert_eq!(hp_color(10), theme::HEALTH_LOW);
    }

    #[test]
    fn swing_pulse_default_starts_at_zero() {
        let p = SwingPulse::default();
        assert_eq!(p.last_swing_secs, 0.0);
        assert_eq!(p.prev_battle_count, 0);
    }

    fn step_pulse(pulse: &mut SwingPulse, count: usize, now: f32) {
        if count > pulse.prev_battle_count {
            pulse.last_swing_secs = now;
        }
        pulse.prev_battle_count = count;
    }

    #[test]
    fn swing_pulse_latches_on_battle_line_growth() {
        let mut p = SwingPulse::default();

        step_pulse(&mut p, 0, 1.0);
        assert_eq!(p.last_swing_secs, 0.0);

        step_pulse(&mut p, 1, 2.0);
        assert_eq!(p.last_swing_secs, 2.0);

        step_pulse(&mut p, 1, 2.5);
        assert_eq!(p.last_swing_secs, 2.0);

        step_pulse(&mut p, 3, 3.0);
        assert_eq!(p.last_swing_secs, 3.0);
    }

    #[test]
    fn swing_pulse_does_not_latch_on_count_shrink() {
        let mut p = SwingPulse {
            last_swing_secs: 5.0,
            prev_battle_count: 256,
        };
        step_pulse(&mut p, 200, 10.0);
        assert_eq!(p.last_swing_secs, 5.0, "shrink must not latch");
        assert_eq!(p.prev_battle_count, 200);
    }
}

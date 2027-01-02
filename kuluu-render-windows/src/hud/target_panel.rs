use crate::hud::style::pt;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::LineHeight;
use kuluu_snapshot::{Entity as WireEntity, EntityKind};

use crate::hud::gauge::{Gauge, GaugeKind};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::name_face::name_advance;
use crate::hud::style::{self, theme};
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;

#[derive(Component)]
pub struct TargetPanel;

#[derive(Component)]
pub struct TargetHeader;

#[derive(Component)]
pub struct TargetHpFill;

#[derive(Component)]
pub struct TargetLockBadge;

/// Ordering label for the target panel's presentation systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetPanelSet;

/// Owns the target panel: its entities, its name, HP and lock rows, the New
/// Adventurer marker and the lock art.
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
        app.add_systems(self.spawn_schedule, spawn_target_panel)
            .add_systems(
                Update,
                (
                    update_target_panel_system,
                    fit_target_name_system.after(update_target_panel_system),
                    // The party frame loads its art from the same atlas first.
                    (update_target_marker_system, update_target_lock_art_system)
                        .after(crate::hud::party_frame::update_party_frame_system),
                )
                    .in_set(TargetPanelSet),
            );
    }
}

// Reference target panel at 1:1 UI pixels (docs/hud-reference-baseline.md):
// a title on the top rule, the name, and the HP gauge right-aligned.
/// Puts the gauge's right end over the Solo HP gauge's right end, as on the
/// reference.
const HP_BAR_RIGHT_INSET_PX: f32 = 11.0;
const PANEL_PAD_X_PX: f32 = 4.0;
/// The gauge's bottom above the panel's padding edge.
const HP_BAR_BOTTOM_PX: f32 = 5.0;
/// The room the gauge's row takes under the name. The gauge stands on the
/// row's bottom edge and reaches above it, so this does not follow the gauge's
/// own height.
const HP_ROW_PX: f32 = 4.0;
/// "Target" title straddling the top rule, as on the reference.
#[derive(Component)]
pub struct TargetTitle;

/// Target HP gauge root; hidden for targets whose HP the reference hides.
#[derive(Component)]
pub struct TargetHpGauge;

/// Target HP gauge body.
#[derive(Component)]
pub struct TargetHpTrack;

/// The New Adventurer '?' on the frame's top edge (reference draw log). Other nameplate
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
    atlas: &mut kuluu_render_ui::ui_element_atlas::UiElementAtlas,
    dat_root: &kuluu_render_ui::ui_element_atlas::UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Option<Vec<kuluu_render_ui::ui_element_atlas::UiElementQuad>> {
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
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    state: Res<SceneState>,
    art_selection: Option<Res<crate::hud::HudCursorArt>>,
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>>,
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
    cutscene: Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
) {
    let actor =
        shown_target(Some(&mode), target.id).filter(|_| event_gauge(cutscene.as_deref()).is_none());
    let locked = state.snapshot.stage == kuluu_snapshot::Stage::InZone
        && actor.is_some_and(|id| {
            lock_on.held_target() == Some(id) && state.snapshot.entities.iter().any(|e| e.id == id)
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
                                if quad.additive() {
                                    child.insert(MaterialNode(materials.add(
                                        kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial::for_quad(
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

fn owned_marker_image(code: u8) -> Option<Image> {
    use kuluu_render_ui::owned_marker_art::{owned_marker_rgba, OWNED_MARKER_SIZE};
    Some(Image::new(
        bevy::render::render_resource::Extent3d {
            width: OWNED_MARKER_SIZE,
            height: OWNED_MARKER_SIZE,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        owned_marker_rgba(code)?,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::default(),
    ))
}

/// The actor the Target box shows: the sub-target cursor's candidate while one
/// is up, else the main target. The box's name, header marker and lock art, and
/// the party row's arrow, all read it.
pub(crate) fn shown_target(
    mode: Option<&kuluu_render_ui::input_mode::InputMode>,
    target: Option<u32>,
) -> Option<u32> {
    match mode {
        Some(kuluu_render_ui::input_mode::InputMode::SubTarget(st)) => st.candidate.or(target),
        _ => target,
    }
}

/// Shows the header marker the shared resolver picks for the shown actor
/// (`nameplate_marker::header_marker`). The glyph is recomputed from the
/// snapshot each frame, so it follows despawn and zone change with the entity.
/// Without the UI DATs it stays hidden.
pub fn update_target_marker_system(
    mut commands: Commands,
    target: Res<Target>,
    mode: Option<Res<kuluu_render_ui::input_mode::InputMode>>,
    state: Res<SceneState>,
    mut atlas: ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>,
    dat_root: Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut icons: Query<(Entity, Option<&TargetMarkerGlyph>, &mut Visibility), With<TargetMarkerIcon>>,
    cutscene: Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
) {
    let selected = shown_target(mode.as_deref(), target.id)
        .filter(|_| event_gauge(cutscene.as_deref()).is_none());
    let wanted = selected.and_then(|id| {
        state
            .snapshot
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(kuluu_render_ui::nameplate_marker::header_marker)
    });
    for (entity, loaded, mut visibility) in &mut icons {
        let mut loaded_glyph = loaded.map(|g| g.0);
        if let Some(code) = wanted.filter(|code| loaded_glyph != Some(*code)) {
            let node = match owned_marker_image(code) {
                Some(image) => Some(ImageNode::new(images.add(image))),
                None => {
                    let index =
                        usize::from(code - kuluu_render_ui::nameplate_marker::FIRST_GLYPH_CODE);
                    atlas
                        .ensure_element(MARKER_ICON_GROUP, index, &dat_root, &mut images)
                        .and_then(|quads| quads.into_iter().next())
                        .map(|quad| ImageNode {
                            color: quad.color,
                            ..ImageNode::new(quad.image)
                        })
                }
            };
            if let Some(node) = node {
                commands
                    .entity(entity)
                    .insert((node, TargetMarkerGlyph(code)));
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
            kuluu_render_core::components::InGameEntity,
            TargetPanel,
            crate::hud::window_effect::WindowEffectSurface,
            // Over the chat log, and under the command menus.
            style::target_panel_layer(),
            HudPlace::at(HudRegion::RightColumn),
            Node {
                // The title stands above the frame; the margin keeps it clear
                // of the panel above.
                margin: UiRect::top(style::space::TITLE_PROTRUSION.val()),
                min_height: pt(42.0),
                padding: UiRect {
                    left: pt(PANEL_PAD_X_PX),
                    right: pt(PANEL_PAD_X_PX),
                    top: pt(4.0),
                    bottom: pt(HP_BAR_BOTTOM_PX),
                },
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: pt(3.0),
                overflow: Overflow::visible(),
                display: Display::None,
                ..default()
            },
            crate::hud::chrome::panel_frame(crate::hud::chrome::PanelChrome::PLAIN),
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

            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::FlexEnd,
                height: pt(HP_ROW_PX),
                flex_shrink: 0.0,
                // The row runs to the frame's side edges, past the panel padding.
                margin: UiRect::horizontal(pt(-PANEL_PAD_X_PX)),
                padding: UiRect::right(pt(HP_BAR_RIGHT_INSET_PX)),
                ..default()
            })
            .with_children(|row| {
                let gauge = Gauge::new(GaugeKind::Hp, 1.0, 0.0).spawn(row);
                let mut commands = row.commands();
                commands.entity(gauge.root).insert(TargetHpGauge);
                commands.entity(gauge.track).insert(TargetHpTrack);
                commands.entity(gauge.fill).insert(TargetHpFill);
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
            Without<TargetPanel>,
        ),
    >,
    fill: Query<'w, 's, &'static mut Node, (With<TargetHpFill>, Without<TargetPanel>)>,
}

impl TargetGauge<'_, '_> {
    fn apply(&mut self, shown: bool, pct: u8) {
        if let Ok(mut node) = self.root.single_mut() {
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
        }
        if let Ok(mut fill) = self.fill.single_mut() {
            let width = Val::Percent((pct as f32).clamp(0.0, 100.0));
            if fill.width != width {
                fill.width = width;
            }
        }
    }
}

/// The name and gauge that the running event puts in the target window (opcode 0xB4 case 2).
/// The window then shows nothing of the selected target.
fn event_gauge(
    cutscene: Option<&kuluu_render_core::cutscene_mode::CutsceneMode>,
) -> Option<kuluu_snapshot::EventTargetGauge> {
    cutscene?.target_gauge
}

/// While the sub-target picker is up the frame tracks the live cursor
/// candidate, so the swap shows before the commit.
pub fn update_target_panel_system(
    target: Res<Target>,
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    state: Res<SceneState>,
    lock_on: Res<LockOn>,
    name_colors: Res<kuluu_render_ui::nameplate_color::NameColorTable>,
    layout: Option<Res<kuluu_render_core::mog_view_state::MogLayoutView>>,
    cutscene: Option<Res<kuluu_render_core::cutscene_mode::CutsceneMode>>,
    hidden: Option<Res<kuluu_render_core::target_state::TargetMarksHidden>>,
    live_dead: Option<Res<kuluu_render_core::live_dead::LiveDead>>,
    event_names: Option<Res<kuluu_render_core::cutscene_mode::EventNameOverrides>>,
    mut panel_q: Query<&mut Node, (With<TargetPanel>, Without<TargetHpFill>)>,
    mut header_q: Query<
        (&mut Text, &mut TextColor),
        (With<TargetHeader>, Without<TargetLockBadge>),
    >,
    mut gauge: TargetGauge,
    mut lock_q: Query<&mut Text, (With<TargetLockBadge>, Without<TargetHeader>)>,
) {
    if !state.is_changed()
        && !target.is_changed()
        && !mode.is_changed()
        && !lock_on.is_changed()
        && !name_colors.is_changed()
        && !layout.as_ref().is_some_and(|layout| layout.is_changed())
        && !cutscene
            .as_ref()
            .is_some_and(|cutscene| cutscene.is_changed())
        && !hidden.as_ref().is_some_and(|hidden| hidden.is_changed())
        && !live_dead.as_ref().is_some_and(|live| live.is_changed())
        && !event_names.as_ref().is_some_and(|names| names.is_changed())
    {
        return;
    }

    let Ok(mut panel_node) = panel_q.single_mut() else {
        return;
    };

    if let Some(shown) = event_gauge(cutscene.as_deref()) {
        if panel_node.display != Display::Flex {
            panel_node.display = Display::Flex;
        }
        if let Ok(mut lock) = lock_q.single_mut() {
            if !lock.is_empty() {
                lock.clear();
            }
        }
        if let Ok((mut text, mut color)) = header_q.single_mut() {
            color.set_if_neq(TextColor(Color::WHITE));
            let want = wrap_gauge_name(&shown.text());
            if **text != want {
                **text = want;
            }
        }
        gauge.apply(true, shown.percent);
        return;
    }

    let target_id = match &*mode {
        kuluu_render_ui::input_mode::InputMode::SubTarget(_) => {
            shown_target(Some(&mode), target.id)
        }
        // The reference hides the target window on the Map screen and keeps the
        // selection (docs/menu-weather-reference-check-implement-d433-w86-20261225.json).
        #[cfg(not(target_arch = "wasm32"))]
        mode if crate::hud::map_screen::map_open(mode.menu_presentation()) => None,
        // The reference hides the target window while the trade window is open.
        kuluu_render_ui::input_mode::InputMode::Trade => None,
        // The reference hides the target window while the wares list is open
        // (reference Bazaar wares frame).
        kuluu_render_ui::input_mode::InputMode::Bazaar => None,
        // The reference Mog House Layout view drew no target window
        // (docs/mog-layout-reference-observations-20261216.json).
        _ if layout.as_deref().is_some_and(|layout| layout.active) => None,
        _ if hidden.as_deref().is_some_and(|hidden| hidden.0) => None,
        // The reference draws no Target box while an event runs.
        _ if cutscene.as_deref().is_some_and(|cutscene| cutscene.active) => None,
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

    if let Ok(mut text) = lock_q.single_mut() {
        let want = if lock_on.held_target() == Some(target_id) {
            LOCK_LABEL
        } else {
            ""
        };
        if text.as_str() != want {
            **text = want.to_string();
        }
    }

    let hp_shown = !(ent.target_hp_hidden_by_flags()
        || ent.is_door()
        || kuluu_render_core::nameplate_locator::model_suppresses_name(ent.look.as_ref()));

    if let Ok((mut text, mut color)) = header_q.single_mut() {
        use kuluu_render_ui::nameplate_color::NameColorResolve;
        let want_color = kuluu_render_ui::nameplate_color::name_color_choice(
            ent,
            kuluu_render_ui::nameplate_color::SelfContext {
                self_id: snap.self_char_id,
                party: &snap.party,
                self_server_status: snap.self_server_status,
                live_dead: live_dead.as_deref(),
            },
        )
        .resolve(&name_colors);
        if color.0 != want_color {
            color.0 = want_color;
        }
        let event_name = event_names.as_deref().and_then(|names| names.get(ent.id));
        let want = format_header(ent, event_name, master_name(snap, ent), hp_shown);
        if **text != want {
            **text = want;
        }
    }

    gauge.apply(hp_shown, ent.hp_pct.unwrap_or(0));
}

const HEADER_FONT_PX: f32 = 11.0;
/// Below this size a name is hard to read, so a longer one wraps instead.
const HEADER_MIN_FONT_PX: f32 = 6.0;
/// Advance of the bundled monospaced face, in ems.
const HEADER_ADVANCE_EM: f32 = 0.602;
const HEADER_LETTER_SPACING_PX: f32 = 0.4;
/// Width the name has inside the panel: the column, less the border, the side
/// padding, the continuation indent and room for glyph rounding.
const HEADER_TEXT_WIDTH_PX: f32 = style::space::PANEL_WIDTH.pt() - 2.0 - 8.0 - 4.0 - 4.0;

/// The size that keeps the longest line of `header` on one line. The
/// reference fits its names on one line with a narrower face.
fn header_font_size(header: &str) -> f32 {
    let chars = header
        .lines()
        .map(|line| line.chars().filter(|&c| c != '\u{200B}').count())
        .max()
        .unwrap_or(0);
    if chars == 0 {
        return HEADER_FONT_PX;
    }
    let fit = (HEADER_TEXT_WIDTH_PX / chars as f32 - HEADER_LETTER_SPACING_PX) / HEADER_ADVANCE_EM;
    fit.clamp(HEADER_MIN_FONT_PX, HEADER_FONT_PX)
}

/// The reference breaks an event gauge name after one of these. It drops a
/// space at the break and keeps the others on the first line.
const GAUGE_BREAK_CHARS: [char; 5] = [' ', '-', '@', '\'', ':'];

/// Indents the second line of a wrapped gauge name, as the reference does.
const GAUGE_CONTINUATION_INDENT: char = ' ';

/// Width of the first line of the gauge name, and what the second line loses to
/// its indent, in the units of the reference name face. The reference window is
/// as wide as the panel column and keeps 13 of it for its edges.
const GAUGE_NAME_WIDTH: f32 = style::space::PANEL_WIDTH.pt() - 13.0;
const GAUGE_INDENT_WIDTH: f32 = 4.0;

/// How many characters of `chars` the reference name face draws within `width`.
fn gauge_fit(chars: &[char], width: f32) -> usize {
    let mut used = 0.0;
    chars
        .iter()
        .take_while(|&&c| {
            used += name_advance(c);
            used <= width
        })
        .count()
}

/// Where the reference window ends the first line of `chars` in a line `width`
/// wide, or `None` when the name is drawn whole.
///
/// The break follows the last break character that fits, and falls inside the
/// word when there is none. A colon breaks the name even when it fits. With
/// `rest_must_fit`, a break that leaves too much for the second line falls
/// inside the word instead.
fn name_break(chars: &[char], width: f32, rest_must_fit: bool) -> Option<usize> {
    let fit = gauge_fit(chars, width);
    let colon = chars
        .iter()
        .take(fit)
        .position(|&c| c == ':')
        .map(|at| at + 1)
        .filter(|&end| end != fit);
    if colon.is_none() && fit == chars.len() {
        return None;
    }
    let word_break = || {
        (fit / 4..=fit + 1)
            .rev()
            .find(|&at| chars.get(at).is_some_and(|c| GAUGE_BREAK_CHARS.contains(c)))
            .map(|at| (at + 1).min(fit + 1))
            .filter(|&end| {
                let rest = &chars[end..];
                !rest_must_fit || gauge_fit(rest, width - GAUGE_INDENT_WIDTH) == rest.len()
            })
    };
    Some(colon.or_else(word_break).unwrap_or(fit))
}

fn join_name_lines(first: &[char], rest: &str) -> String {
    let first: String = first.iter().collect();
    // Each further line is indented one step more than the line above it.
    let rest = rest
        .trim_start()
        .replace('\n', &format!("\n{GAUGE_CONTINUATION_INDENT}"));
    format!("{}\n{GAUGE_CONTINUATION_INDENT}{rest}", first.trim_end())
}

/// Splits a name where the reference window does when an HP gauge is under it,
/// as for the event gauge (opcode 0xB4 case 2) and a target whose HP shows: two
/// lines at most. The rule is in
/// docs/event-gauge-name-wrap-paired-implement-ae58-w13-20270102.json.
/// The width is the reference's, not that of the face Kuluu draws, so a line
/// that the reference keeps whole may shrink here.
fn wrap_gauge_name(name: &str) -> String {
    wrap_name_within(name, GAUGE_NAME_WIDTH)
}

fn wrap_name_within(name: &str, width: f32) -> String {
    let chars: Vec<char> = name.chars().collect();
    match name_break(&chars, width, true) {
        Some(end) => {
            let rest: String = chars[end..].iter().collect();
            join_name_lines(&chars[..end], &rest)
        }
        None => name.to_string(),
    }
}

/// Splits a target name with no HP gauge under it. The reference first breaks
/// it without looking at the rest, and then wraps the rest as a name of its
/// own, so a third line is possible
/// (docs/target-name-wrap-paired-implement-ae58-w31-20270102.json).
fn wrap_bare_name(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    match name_break(&chars, GAUGE_NAME_WIDTH, false) {
        Some(end) => {
            let rest: String = chars[end..].iter().collect();
            let rest = wrap_name_within(rest.trim_start(), GAUGE_NAME_WIDTH - GAUGE_INDENT_WIDTH);
            join_name_lines(&chars[..end], &rest)
        }
        None => name.to_string(),
    }
}

/// A door name wraps after its colon; every other line stays whole, so glyph
/// rounding at a UI scale cannot push a fitted name onto a second line.
fn header_line_break(header: &str) -> bevy::text::LineBreak {
    if header.contains(':') {
        bevy::text::LineBreak::WordOrCharacter
    } else {
        bevy::text::LineBreak::NoWrap
    }
}

/// Resizes the name and its outline copies when the name changes.
fn fit_target_name_system(
    headers: Query<(&Text, &ChildOf), (Changed<Text>, With<TargetHeader>)>,
    children: Query<&Children>,
    mut layers: Query<(&mut TextFont, &mut TextLayout)>,
) {
    for (text, parent) in &headers {
        let size = FontSize::from(header_font_size(text));
        let line_break = header_line_break(text);
        let Ok(siblings) = children.get(parent.parent()) else {
            continue;
        };
        for sibling in siblings.iter() {
            if let Ok((mut font, mut layout)) = layers.get_mut(sibling) {
                if font.font_size != size {
                    font.font_size = size;
                }
                if layout.linebreak != line_break {
                    layout.linebreak = line_break;
                }
            }
        }
    }
}

/// The header is the name, as on the reference, with the master's name in
/// parentheses on a second line for a pet, Trust or charmed monster. A name that
/// an event gave the actor replaces its own. A door name and a name above its
/// master keep their own lines; any other wraps at the reference width.
fn format_header(
    ent: &WireEntity,
    event_name: Option<&str>,
    master: Option<&str>,
    hp_shown: bool,
) -> String {
    let raw = event_name.or(ent.name.as_deref()).unwrap_or("?");
    if let Some(master) = master {
        let name = if ent.is_door() {
            door_name_lines(raw)
        } else {
            break_after_colon(raw)
        };
        return format!("{name}\n({master})");
    }
    if ent.is_door() {
        door_name_lines(raw)
    } else if raw.contains(':') {
        break_after_colon(raw)
    } else if hp_shown {
        wrap_gauge_name(raw)
    } else {
        wrap_bare_name(raw)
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
    // A Trust with a player-race look classifies as an NPC.
    if !matches!(ent.kind, EntityKind::Pet | EntityKind::Npc) {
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
    fn a_long_name_shrinks_to_one_line_and_a_short_one_keeps_its_size() {
        assert_eq!(header_font_size("Mandy"), HEADER_FONT_PX);
        for name in ["A.M.A.N. Liaison", "Speleological Handbook"] {
            let size = header_font_size(name);
            let width = name.len() as f32 * (size * HEADER_ADVANCE_EM + HEADER_LETTER_SPACING_PX);
            assert!(width <= HEADER_TEXT_WIDTH_PX + 0.01, "{name}: {width}");
        }
        assert_eq!(header_font_size(&"a".repeat(60)), HEADER_MIN_FONT_PX);
    }

    #[test]
    fn a_gauge_name_within_the_reference_width_stays_on_one_line() {
        for name in [
            "Mandy",
            "Goblin Smithy",
            "Sealed-Coffer",
            "Mandragora Sap",
            "Supercalifragil",
        ] {
            assert_eq!(wrap_gauge_name(name), name);
        }
    }

    #[test]
    fn a_wide_gauge_name_breaks_at_a_space_or_after_a_hyphen() {
        assert_eq!(wrap_gauge_name("Goblin Smithyyy"), "Goblin\n Smithyyy");
        assert_eq!(wrap_gauge_name("PENDING-BEFORE"), "PENDING-\n BEFORE");
    }

    #[test]
    fn a_wide_gauge_name_with_no_break_point_breaks_inside_the_word() {
        assert_eq!(wrap_gauge_name("WWWWWWWWWWWWWWW"), "WWWWWWWWWWWW\n WWW");
    }

    #[test]
    fn a_colon_breaks_a_gauge_name_that_would_fit() {
        assert_eq!(wrap_gauge_name("Illusion:Wall"), "Illusion:\n Wall");
    }

    #[test]
    fn a_wrapped_gauge_name_keeps_the_full_size() {
        for name in ["Goblin Smithyyy", "PENDING-BEFORE", "Illusion:Wall"] {
            assert_eq!(header_font_size(&wrap_gauge_name(name)), HEADER_FONT_PX);
        }
    }

    #[test]
    fn a_target_name_without_a_gauge_wraps_at_the_reference_width() {
        assert_eq!(wrap_bare_name("A.M.A.N. Liaison"), "A.M.A.N. Liaison");
        assert_eq!(
            wrap_bare_name("Maze Mongers Shopfront"),
            "Maze Mongers\n Shopfront"
        );
    }

    #[test]
    fn a_rest_too_wide_for_the_second_line_wraps_again_only_without_a_gauge() {
        let name = "Mog Bonanza Marble Vendors";
        assert_eq!(wrap_gauge_name(name), "Mog Bonanza Ma\n rble Vendors");
        assert_eq!(wrap_bare_name(name), "Mog Bonanza\n Marble\n  Vendors");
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    /// The gauge sits in the column's flow, its row ending on the panel's
    /// bottom padding.
    #[test]
    fn the_hp_gauge_row_is_a_flex_row_of_the_panel() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_target_panel);
        app.update();
        let world = app.world_mut();
        let gauge = world
            .query_filtered::<Entity, With<TargetHpGauge>>()
            .single(world)
            .unwrap();
        let row = world.get::<ChildOf>(gauge).unwrap().parent();
        let node = world.get::<Node>(row).unwrap();
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.height, pt(HP_ROW_PX));
        let panel = world.get::<ChildOf>(row).unwrap().parent();
        let panel = world.get::<Node>(panel).unwrap();
        assert_eq!(panel.padding.bottom, pt(HP_BAR_BOTTOM_PX));
    }

    #[test]
    fn the_panel_rests_on_the_plain_chrome_edge() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_target_panel);
        app.update();
        let world = app.world_mut();
        let mut panels = world
            .query_filtered::<(&crate::hud::chrome::PanelChrome, &BorderColor), With<TargetPanel>>(
            );
        let (chrome, border) = panels.single(world).unwrap();
        assert!(!chrome.follows_help_bar);
        assert_eq!(*border, BorderColor::all(crate::hud::chrome::PANEL_EDGE));
    }

    #[test]
    fn target_hp_visibility_follows_flags_models_and_selection_lifecycle() {
        use kuluu_render_ui::input_mode::{InputMode, SubTargetAction, SubTargetState};
        use kuluu_snapshot::{EntityLook, SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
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

    /// A fight alone gives the window no red edge: the reference marks only the held lock.
    #[test]
    fn a_fought_target_without_a_lock_keeps_the_plain_edge() {
        let mut world = owned_lock_world(false);
        world.init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>();
        {
            let snapshot = &mut world.resource_mut::<SceneState>().snapshot;
            let mut own = ent("Own", EntityKind::Pc, Some(100), 0.0);
            own.id = 2;
            own.bt_target_id = 1;
            snapshot.entities.push(own);
            snapshot.self_char_id = Some(2);
        }
        world.run_system_once(update_target_panel_system).unwrap();
        let mut panels = world.query_filtered::<(&Node, &BorderColor), With<TargetPanel>>();
        let (node, border) = panels.single(&world).unwrap();
        assert_eq!(node.display, Display::Flex);
        assert_eq!(*border, BorderColor::all(crate::hud::chrome::PANEL_EDGE));
    }

    fn owned_lock_world(locked: bool) -> World {
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::Owned);
        world.init_resource::<kuluu_render_ui::input_mode::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn {
            target_id: locked.then_some(1),
            ..Default::default()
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
    fn an_event_hides_the_target_window_and_keeps_it_after() {
        use kuluu_render_core::cutscene_mode::CutsceneMode;
        use kuluu_render_core::target_state::TargetMarksHidden;
        use kuluu_render_ui::input_mode::InputMode;
        use kuluu_snapshot::{SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .insert_resource(CutsceneMode::default())
            .init_resource::<TargetMarksHidden>()
            .add_systems(Startup, spawn_target_panel)
            .add_systems(Update, update_target_panel_system);
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot {
            stage: Stage::InZone,
            entities: vec![ent("Fixture", EntityKind::Npc, Some(100), 0.0)],
            ..default()
        };
        app.world_mut().resource_mut::<Target>().id = Some(1);
        let panel_display = |app: &mut App| {
            let world = app.world_mut();
            let panel = world
                .query_filtered::<Entity, With<TargetPanel>>()
                .single(world)
                .unwrap();
            world.get::<Node>(panel).unwrap().display
        };
        app.update();
        assert_eq!(panel_display(&mut app), Display::Flex);
        for (hidden, display) in [(true, Display::None), (false, Display::Flex)] {
            app.insert_resource(TargetMarksHidden(hidden));
            app.update();
            assert_eq!(panel_display(&mut app), display);
        }
        *app.world_mut().resource_mut::<CutsceneMode>() = CutsceneMode::active_locked();
        app.update();
        assert_eq!(panel_display(&mut app), Display::None);

        let gauge_text = |app: &mut App, gauge| {
            app.world_mut().resource_mut::<CutsceneMode>().target_gauge = gauge;
            app.update();
            let world = app.world_mut();
            let text = world
                .query_filtered::<&Text, With<TargetHeader>>()
                .single(world)
                .unwrap()
                .0
                .clone();
            let fill = world
                .query_filtered::<&Node, With<TargetHpFill>>()
                .single(world)
                .unwrap()
                .width;
            (text, fill)
        };
        let gauge = kuluu_snapshot::EventTargetGauge {
            name: *b"Boko\0\0\0\0\0\0\0\0\0\0\0\0",
            percent: 63,
        };
        assert_eq!(
            gauge_text(&mut app, Some(gauge)),
            ("Boko".to_string(), Val::Percent(63.0)),
            "opcode 0xB4 case 2 opens the window with its own name and gauge"
        );
        assert_eq!(panel_display(&mut app), Display::Flex);
        gauge_text(&mut app, None);
        assert_eq!(panel_display(&mut app), Display::None);

        *app.world_mut().resource_mut::<CutsceneMode>() = CutsceneMode::default();
        app.update();
        assert_eq!(panel_display(&mut app), Display::Flex);
        let world = app.world_mut();
        let header = world
            .query_filtered::<&Text, With<TargetHeader>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        assert_eq!(header, "Fixture");
    }

    #[test]
    fn the_trade_window_hides_the_target_window() {
        use kuluu_render_ui::input_mode::InputMode;
        use kuluu_snapshot::{SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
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
    fn the_map_screen_hides_the_target_window_and_keeps_the_target() {
        use kuluu_render_ui::input_mode::{ChatBuffer, InputMode, MenuKind, MenuStack};
        use kuluu_snapshot::{SceneSnapshot, Stage};

        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .add_systems(Startup, spawn_target_panel)
            .add_systems(Update, update_target_panel_system);
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot {
            stage: Stage::InZone,
            entities: vec![ent("Fixture", EntityKind::Npc, Some(100), 0.0)],
            ..default()
        };
        app.world_mut().resource_mut::<Target>().id = Some(1);
        let panel_display = |app: &mut App| {
            let world = app.world_mut();
            let panel = world
                .query_filtered::<Entity, With<TargetPanel>>()
                .single(world)
                .unwrap();
            world.get::<Node>(panel).unwrap().display
        };
        let map = InputMode::Menu(MenuStack::direct(MenuKind::Map));
        let mut line = ChatBuffer::from_world();
        line.under_menu = Some(Box::new(map.clone()));
        for mode in [map, InputMode::Chat(line)] {
            *app.world_mut().resource_mut::<InputMode>() = mode;
            app.update();
            assert_eq!(panel_display(&mut app), Display::None);
            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            app.update();
            assert_eq!(panel_display(&mut app), Display::Flex);
            assert_eq!(app.world().resource::<Target>().id, Some(1));
        }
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
    fn lock_frame_stays_off_while_a_cursor_has_released_the_lock() {
        const OTHER: u32 = 2;
        let mut world = owned_lock_world(true);
        let shown = |world: &mut World| {
            world
                .run_system_once(update_target_lock_art_system)
                .unwrap();
            let row = world
                .query_filtered::<&Node, With<TargetLockRow>>()
                .single(world)
                .unwrap()
                .display;
            let frame = world
                .query_filtered::<&Node, With<TargetLockFrame>>()
                .single(world)
                .unwrap()
                .display;
            assert_eq!(row, frame);
            row == Display::Flex
        };
        for (open, actor, want) in [
            (true, Some(1), true),
            (true, Some(OTHER), false),
            (true, Some(1), false),
            (false, None, true),
        ] {
            world
                .resource_mut::<LockOn>()
                .follow_sub_cursor(open, actor);
            assert_eq!(shown(&mut world), want, "{open} {actor:?}");
        }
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
        let font = ab_glyph::FontArc::try_from_slice(kuluu_render_ui::ui_font::DEJAVU_SANS_MONO)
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
        let font = ab_glyph::FontArc::try_from_slice(kuluu_render_ui::ui_font::DEJAVU_SANS_MONO)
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
        world.insert_resource(kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(
            std::sync::Arc::new(root),
        )));
        world.init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.insert_resource(Target { id: Some(1) });
        world.init_resource::<LockOn>();
        world.init_resource::<kuluu_render_ui::input_mode::InputMode>();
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
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_ui::ui_element_atlas::{
            UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
        };
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<UiAdditiveMaterial>>();
        world.init_resource::<kuluu_render_ui::input_mode::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn {
            target_id: Some(1),
            ..Default::default()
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
        let mut sub = kuluu_render_ui::input_mode::SubTargetState::open(
            kuluu_render_ui::input_mode::SubTargetAction::PickSub,
            0,
            kuluu_render_ui::input_mode::InputMode::World,
        );
        sub.candidate = Some(2);
        *world.resource_mut::<kuluu_render_ui::input_mode::InputMode>() =
            kuluu_render_ui::input_mode::InputMode::SubTarget(sub);
        world
            .run_system_once(update_target_lock_art_system)
            .unwrap();
        assert_eq!(world.get::<Node>(art).unwrap().display, Display::None);
        *world.resource_mut::<kuluu_render_ui::input_mode::InputMode>() =
            kuluu_render_ui::input_mode::InputMode::World;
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
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_ui::ui_element_atlas::{
            UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
        };
        let mut world = World::new();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.init_resource::<UiElementDatRoot>();
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<UiAdditiveMaterial>>();
        world.init_resource::<kuluu_render_ui::input_mode::InputMode>();
        world.insert_resource(Target { id: Some(1) });
        world.insert_resource(LockOn {
            target_id: Some(1),
            ..Default::default()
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
            monster_name: None,
            costume: None,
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
        world.insert_resource(kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(
            std::sync::Arc::new(root),
        )));
        world.init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>();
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
            kuluu_render_ui::nameplate_marker::glyph::NEW_PLAYER
        );
        world.resource_mut::<SceneState>().snapshot.entities[0]
            .char_flags
            .mentor = true;
        assert!(shown(&mut world));
        assert_eq!(
            world.get::<TargetMarkerGlyph>(icon).unwrap().0,
            kuluu_render_ui::nameplate_marker::glyph::MENTOR,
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

    /// A menu or typed sub-target cursor hands the box to its candidate; with
    /// no candidate and without a cursor the main target keeps it.
    #[test]
    fn the_shown_actor_is_the_cursor_candidate() {
        use kuluu_render_ui::input_mode::{InputMode, SubTargetAction, SubTargetState};
        for typed_spell in [false, true] {
            let mut sub = SubTargetState::open(SubTargetAction::PickSub, 0, InputMode::World);
            sub.typed_spell = typed_spell;
            sub.candidate = Some(2);
            let mode = InputMode::SubTarget(sub.clone());
            assert_eq!(shown_target(Some(&mode), Some(1)), Some(2));
            sub.candidate = None;
            let mode = InputMode::SubTarget(sub);
            assert_eq!(shown_target(Some(&mode), Some(1)), Some(1));
        }
        assert_eq!(shown_target(Some(&InputMode::World), Some(1)), Some(1));
        assert_eq!(shown_target(None, None), None);
    }

    /// Uses the belligerent glyph, whose art is Kuluu-owned, so no install is needed.
    #[test]
    fn header_glyph_clears_on_despawn_and_zone_change() {
        let mut world = World::new();
        world.init_resource::<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>();
        world.init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        world.insert_resource(Target { id: Some(1) });
        let mut belligerent = ent("Readability", EntityKind::Pc, Some(100), 0.0);
        belligerent.char_flags.allegiance = 8;
        let mut state = SceneState::default();
        state.snapshot.entities = vec![belligerent.clone()];
        world.insert_resource(state);
        let icon = world.spawn((TargetMarkerIcon, Visibility::Hidden)).id();
        let shown = |world: &mut World| {
            world.run_system_once(update_target_marker_system).unwrap();
            *world.get::<Visibility>(icon).unwrap() == Visibility::Inherited
        };
        assert!(shown(&mut world));

        world.resource_mut::<SceneState>().snapshot.entities.clear();
        assert!(!shown(&mut world), "the target despawned");

        world.resource_mut::<SceneState>().snapshot.entities = vec![belligerent.clone()];
        assert!(shown(&mut world), "the loaded glyph shows again");

        // The next zone reuses the id for an entity without a marker.
        world.resource_mut::<SceneState>().snapshot = kuluu_snapshot::SceneSnapshot {
            entities: vec![ent("Mandy", EntityKind::Pc, Some(100), 0.0)],
            ..Default::default()
        };
        assert!(!shown(&mut world), "zone change");
    }

    #[test]
    fn header_is_the_name_alone() {
        assert_eq!(
            format_header(
                &ent("Mandy", EntityKind::Mob, Some(50), 0.0),
                None,
                None,
                true
            ),
            "Mandy"
        );
        assert_eq!(EntityKind::Npc.tag(), "npc");
    }

    #[test]
    fn a_name_from_an_event_replaces_the_header_until_it_is_removed() {
        use kuluu_render_core::cutscene_mode::EventNameOverrides;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render_ui::input_mode::InputMode>()
            .init_resource::<LockOn>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .init_resource::<EventNameOverrides>()
            .add_systems(Startup, spawn_target_panel)
            .add_systems(Update, update_target_panel_system);
        let logan = ent("Logan", EntityKind::Npc, Some(100), 0.0);
        let id = logan.id;
        app.world_mut().resource_mut::<SceneState>().snapshot = kuluu_snapshot::SceneSnapshot {
            entities: vec![logan],
            ..Default::default()
        };
        app.world_mut().resource_mut::<Target>().id = Some(id);
        let header = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut texts = world.query_filtered::<&Text, With<TargetHeader>>();
            texts.single(world).unwrap().0.clone()
        };
        assert_eq!(header(&mut app), "Logan");
        let mut names = app.world_mut().resource_mut::<EventNameOverrides>();
        names.set(id, "Chalvava".into());
        assert_eq!(header(&mut app), "Chalvava");
        let mut names = app.world_mut().resource_mut::<EventNameOverrides>();
        names.remove(id);
        assert_eq!(header(&mut app), "Logan");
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
        assert_eq!(
            format_header(&hare, None, master, true),
            "Forest Hare\n(Surveyref)"
        );

        hare.kind = EntityKind::Mob;
        assert_eq!(master_name(&snap, &hare), None);
        hare.kind = EntityKind::Pet;
        let mut trust = ent("Shantotto", EntityKind::Npc, Some(100), 0.0);
        trust.act_index = 0x0111;
        assert_eq!(master_name(&snap, &trust), Some("Surveyref"));

        snap.entity_masters.clear();
        snap.char_name = Some("Shadenative".into());
        snap.self_pet_targid = Some(0x0111);
        assert_eq!(master_name(&snap, &hare), Some("Shadenative"));
    }
}

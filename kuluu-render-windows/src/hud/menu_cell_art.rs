//! Shared exchange slot, button and pointer presentation.
//!
//! The comparison controls and remaining client-drawn buttons use the English menu DAT.
//! The definitions `menu    delivery`, `menu    stringdl`, `menu    post1` and
//! `menu    post2` name them, and `menu    trade` uses the same slot, OK,
//! Cancel and gil field groups.
//!
//! A window spawns a cell with [`MenuCellFocus`] and calls
//! [`spawn_art_layer`] as the cell's first child, so the icon and count draw
//! over the art. [`MenuCellArtLoaded`] tells the window that the layer supplies its fill and border.
//!
//! A cell with [`MenuCellCursor`] also takes the animated pointer. One
//! pointer of each kind exists; it moves to the cell that asks for it, so a
//! window must set its cells to [`MenuCellCursor::Hidden`] when it closes.

mod button;
mod owned;
mod slot_cell;

pub(crate) use slot_cell::{bare_cell, paint_bare_cells, spawn_menu_cell, BareCell, DIM_FILL};

use crate::hud::style::pt;
use bevy::prelude::*;

use super::{art::ClientDatCellArt, HudCursorArt};
use crate::hud::list_view::{POINTER_FRAMES, POINTER_FRAME_SECS, POINTER_SIDE};
use kuluu_render_ui::ui_element_atlas::{
    merge_flush_quads, spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
    UiElementQuad,
};

const KEYTOPS: &str = "menu    keytops3";
const NUMCTRL: &str = "menu    numctrl ";

/// The reference multiplies a shape's colour by this tint under the cursor
/// when the definition gives the shape no focused group.
pub(crate) const FOCUS_TINT: Color = Color::srgb(1.0, 40.0 / 65.0, 16.0 / 65.0);

/// The visual role of a cell's art layer.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuCellArt {
    Slot,
    /// OK with its own focused group (`delivery`, `trade`).
    Ok,
    /// OK with one group only (`stringdl`).
    OkPlain,
    Cancel,
    Exit,
    Take,
    Drop,
    Return,
    GilField,
}

impl MenuCellArt {
    /// Shape list, resting group, and the focused group when the definition
    /// has one.
    fn groups(self) -> (&'static str, usize, Option<usize>) {
        match self {
            Self::Slot => (KEYTOPS, 51, None),
            Self::Ok => (KEYTOPS, 53, Some(54)),
            Self::OkPlain => (KEYTOPS, 53, None),
            Self::Cancel => (KEYTOPS, 56, Some(57)),
            Self::Exit => (KEYTOPS, 59, None),
            Self::Take => (KEYTOPS, 171, None),
            Self::Drop => (KEYTOPS, 172, None),
            Self::Return => (KEYTOPS, 173, None),
            Self::GilField => (NUMCTRL, 0, None),
        }
    }
}

/// Whether the cursor is on this cell. The owning window writes it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MenuCellFocus(pub bool);

/// The pointer a cell asks for. The owning window writes it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuCellCursor {
    #[default]
    Hidden,
    /// `anc_equi`: an orange frame with an arrow at the lower right.
    Framed,
    /// `anc_s`: a hand at the cell's left.
    Side,
    /// The side pointer of an answer to a question. It wins over the pointer
    /// of every other cell, because the question takes the input.
    Answer,
}

/// Whether both pointer kinds have sprites. A window keeps its fallback
/// focus mark until both kinds are available.
#[derive(Resource, Default)]
pub(crate) struct MenuPointerReady(pub bool);

/// The child of a cell that the pointer hangs from, at the cell's outer
/// origin.
#[derive(Component)]
struct MenuPointerAnchor;

#[derive(Component)]
pub(crate) struct ListMenuPointerAnchor;

#[derive(Component)]
struct OwnedListMenuPointer;

#[derive(Component)]
struct OwnedCursorPhase(usize);

/// The tail of a pointer, with the pointer's own colour and opacity.
#[derive(Component)]
struct OwnedCursorDiamond(Color);

/// Compatibility name for the shared cursor art selection.
pub type MenuListCursorArt = HudCursorArt;

#[derive(Component)]
struct MenuPointer {
    side: bool,
}

#[derive(Component)]
struct MenuPointerFrame(usize);

pub(crate) const POINTER_FRAMED: &str = "anc     anc_equi";

/// On the cell and layer while the layer owns the face and edges.
#[derive(Component)]
pub(crate) struct MenuCellArtLoaded;

#[derive(Component)]
struct MenuCellArtVariant {
    focused: bool,
}

/// Supplies the shared owned pointer animation and art selection.
pub(crate) struct SharedCursorArtPlugin;

impl Plugin for SharedCursorArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudCursorArt>().add_systems(
            Update,
            animate_owned_list_pointer.after(update_owned_list_pointer),
        );
    }
}

/// Selects the cell face and projects the owning window's focus.
pub(crate) struct MenuCellArtPlugin;

impl Plugin for MenuCellArtPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<SharedCursorArtPlugin>() {
            app.add_plugins(SharedCursorArtPlugin);
        }
        app.init_resource::<MenuPointerReady>().add_systems(
            Update,
            (
                owned::release_previous.run_if(resource_changed_or_removed::<ClientDatCellArt>),
                owned::draw_owned.run_if(not(resource_exists::<ClientDatCellArt>)),
                load_menu_cell_art,
                apply_menu_cell_focus,
                paint_bare_cells,
                update_menu_pointer,
                update_owned_list_pointer,
            )
                .chain()
                .after(super::menu_list::MenuListSet),
        );
    }
}

/// Spawns the art layer of a cell that has a 1 px border.
pub(crate) fn spawn_art_layer(cell: &mut ChildSpawnerCommands, art: MenuCellArt) {
    cell.spawn((art, MenuPointerAnchor, outer_origin()));
}

/// Spawns a pointer anchor in a cell that has a 1 px border and no art.
pub(crate) fn spawn_pointer_anchor(cell: &mut ChildSpawnerCommands) {
    cell.spawn((MenuPointerAnchor, outer_origin()));
}

/// Spawns an anchor for a shared menu list side pointer.
pub(crate) fn spawn_list_pointer_anchor(cell: &mut ChildSpawnerCommands) {
    cell.spawn((MenuPointerAnchor, ListMenuPointerAnchor, outer_origin()));
}

/// The `left` of a list pointer anchor whose pointer stands `clearance` left of
/// its cell, past what the row draws there.
pub(crate) fn list_anchor_left(clearance: crate::hud::style::Length) -> Val {
    pt(-1.0 - clearance.pt())
}

fn outer_origin() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: list_anchor_left(crate::hud::style::Length::points(0.0)),
        top: pt(-1.0),
        ..default()
    }
}

/// The side pointer draws over every window that holds a list, the Yes | No
/// prompt included, which sits one level above the other windows. In a window
/// above this layer it takes the layer over that window.
pub(crate) const POINTER_Z: i32 = crate::hud::style::WINDOW_Z + 2;

/// Multiplies each quad's shape colour by `by`, keeping its alpha.
pub(crate) fn tint(quads: &mut [UiElementQuad], by: Color) {
    for quad in quads {
        quad.color = tinted(quad.color, by);
    }
}

/// Multiplies each sRGB channel of `color` by `by`, keeping its alpha.
pub(crate) fn tinted(color: Color, by: Color) -> Color {
    let (c, by) = (color.to_srgba(), by.to_srgba());
    Color::srgba(
        c.red * by.red,
        c.green * by.green,
        c.blue * by.blue,
        c.alpha,
    )
}

fn mark_cell_ready(commands: &mut Commands, cell: Entity) {
    commands.entity(cell).insert((
        MenuCellArtLoaded,
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    ));
}

fn load_menu_cell_art(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    client_art: Option<Res<ClientDatCellArt>>,
    layers: Query<(Entity, &MenuCellArt, &ChildOf), Without<MenuCellArtLoaded>>,
) {
    if layers.is_empty() {
        return;
    }
    // A host without the game's art, such as a headless test, keeps the
    // fallback cells.
    let (Some(mut atlas), Some(dat_root), Some(mut images)) = (atlas, dat_root, images) else {
        return;
    };
    if dat_root.0.is_none() {
        return;
    }
    for (layer, art, parent) in &layers {
        // The baseline draws every supported face itself. A role the owned provider does not
        // draw, such as the gil field, keeps its Bevy fallback instead of reading client art.
        if client_art.is_none() && !owned::supports(*art) {
            continue;
        }
        let (list, resting, focused) = art.groups();
        let Some(rest_quads) = atlas.ensure_element(list, resting, &dat_root, &mut images) else {
            continue;
        };
        let focus_quads = match focused {
            Some(group) => atlas.ensure_element(list, group, &dat_root, &mut images),
            None => {
                let mut quads = rest_quads.clone();
                tint(&mut quads, FOCUS_TINT);
                Some(quads)
            }
        };
        let Some(focus_quads) = focus_quads else {
            continue;
        };
        mark_cell_ready(&mut commands, parent.parent());
        commands
            .entity(layer)
            .insert(MenuCellArtLoaded)
            .with_children(|layer| {
                for (quads, focused) in [(rest_quads, false), (focus_quads, true)] {
                    let quads = merge_flush_quads(quads, &mut images);
                    layer
                        .spawn((
                            MenuCellArtVariant { focused },
                            Node {
                                position_type: PositionType::Absolute,
                                ..default()
                            },
                            if focused {
                                Visibility::Hidden
                            } else {
                                Visibility::Inherited
                            },
                        ))
                        .with_children(|variant| {
                            spawn_element_quads(variant, quads, additive.as_deref_mut())
                        });
                }
            });
    }
}

fn apply_menu_cell_focus(
    cells: Query<&MenuCellFocus>,
    layers: Query<&ChildOf, With<MenuCellArt>>,
    mut variants: Query<(&MenuCellArtVariant, &ChildOf, &mut Visibility)>,
) {
    for (variant, parent, mut visibility) in &mut variants {
        let focused = layers
            .get(parent.parent())
            .ok()
            .and_then(|layer| cells.get(layer.parent()).ok())
            .is_some_and(|focus| focus.0);
        let want = if variant.focused == focused {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

/// Moves each pointer under the cell that asks for its kind, hides the
/// other, and steps the animation. The sprites spawn on first use.
#[allow(clippy::too_many_arguments)]
fn update_menu_pointer(
    mut commands: Commands,
    time: Option<Res<Time>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut ready: ResMut<MenuPointerReady>,
    cells: Query<&MenuCellCursor>,
    anchors: Query<(Entity, &ChildOf, Has<ListMenuPointerAnchor>), With<MenuPointerAnchor>>,
    layers: Query<PointerLayerData>,
    art: Option<Res<MenuListCursorArt>>,
    mut pointers: Query<(Entity, &MenuPointer, &ChildOf, &mut Visibility)>,
    mut frames: Query<(&MenuPointerFrame, &mut Visibility), Without<MenuPointer>>,
) {
    let target =
        selected_pointer_anchor(&cells, &anchors, &layers).and_then(|(anchor, side, list)| {
            (!(side && list && art.as_deref() != Some(&MenuListCursorArt::ClientDat)))
                .then_some((anchor, side))
        });
    let mut present = [false; 2];
    for (_, pointer, _, _) in &pointers {
        present[usize::from(pointer.side)] = true;
    }
    let complete = present.into_iter().all(|kind| kind);
    if ready.0 != complete {
        ready.0 = complete;
    }
    // Pointer children disappear with temporary menu cells. Recreate each
    // missing kind on demand, preserving the survivor.
    if let (Some((anchor, _)), Some(mut atlas), Some(dat_root), Some(mut images)) = (
        target.filter(|_| !complete),
        atlas,
        dat_root.filter(|root| root.0.is_some()),
        images,
    ) {
        for (list, side) in [(POINTER_FRAMED, false), (POINTER_SIDE, true)] {
            if present[usize::from(side)] {
                continue;
            }
            let groups: Option<Vec<_>> = (0..POINTER_FRAMES)
                .map(|i| atlas.ensure_element(list, i, &dat_root, &mut images))
                .collect();
            let Some(groups) = groups else {
                continue;
            };
            commands
                .spawn((
                    MenuPointer { side },
                    kuluu_render_ui::pointer_marks::FocusedRowPointer,
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    // The arrow overhangs the next cell, which draws later.
                    pointer_layer(window_layer(anchor, &layers)),
                    Visibility::Hidden,
                    ChildOf(anchor),
                ))
                .with_children(|pointer| {
                    for (i, quads) in groups.into_iter().enumerate() {
                        pointer
                            .spawn((
                                MenuPointerFrame(i),
                                Node {
                                    position_type: PositionType::Absolute,
                                    ..default()
                                },
                                Visibility::Hidden,
                            ))
                            .with_children(|frame| {
                                spawn_element_quads(frame, quads, additive.as_deref_mut())
                            });
                    }
                });
        }
    }
    for (pointer, kind, parent, mut visibility) in &mut pointers {
        let want = match target {
            Some((anchor, side)) if side == kind.side => {
                if parent.parent() != anchor {
                    commands.entity(pointer).insert(ChildOf(anchor));
                }
                set_pointer_layer(&mut commands, pointer, anchor, &layers);
                Visibility::Inherited
            }
            _ => Visibility::Hidden,
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let step = time.as_deref().map_or(0, |time| {
        (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES
    });
    for (frame, mut visibility) in &mut frames {
        let want = if frame.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

type PointerLayerData = (
    Option<&'static GlobalZIndex>,
    Option<&'static ZIndex>,
    Option<&'static ChildOf>,
);

/// The layer of the window or panel that holds `anchor`: that of its nearest
/// [`GlobalZIndex`] ancestor.
fn window_layer(anchor: Entity, layers: &Query<PointerLayerData>) -> Option<(i32, ZIndex)> {
    let mut at = anchor;
    loop {
        let (global, local, parent) = layers.get(at).ok()?;
        if let Some(global) = global {
            return Some((global.0, local.copied().unwrap_or_default()));
        }
        at = parent?.parent();
    }
}

/// The pointer draws just over a HUD panel it points into. Elsewhere it takes
/// [`POINTER_Z`], or one above a window that sits higher, such as the
/// connection-lost and idle-disconnect dialogs.
fn pointer_layer(window: Option<(i32, ZIndex)>) -> (GlobalZIndex, ZIndex) {
    match window {
        Some((crate::hud::style::HUD_PANEL_Z, panel)) => {
            crate::hud::style::hud_pointer_layer(panel)
        }
        Some((global, _)) => (
            GlobalZIndex(POINTER_Z.max(global.saturating_add(1))),
            ZIndex::default(),
        ),
        None => (GlobalZIndex(POINTER_Z), ZIndex::default()),
    }
}

fn set_pointer_layer(
    commands: &mut Commands,
    pointer: Entity,
    anchor: Entity,
    layers: &Query<PointerLayerData>,
) {
    let (global, local) = pointer_layer(window_layer(anchor, layers));
    if layers.get(pointer).is_ok_and(|(current, z, _)| {
        current.is_some_and(|current| current.0 == global.0) && z.is_some_and(|z| z.0 == local.0)
    }) {
        return;
    }
    commands.entity(pointer).insert((global, local));
}

/// The anchor that takes the pointer. A window above [`POINTER_Z`] covers the
/// others and takes the input, so its cell wins. An answer to a question comes
/// next, and then any other cell.
fn selected_pointer_anchor(
    cells: &Query<&MenuCellCursor>,
    anchors: &Query<(Entity, &ChildOf, Has<ListMenuPointerAnchor>), With<MenuPointerAnchor>>,
    layers: &Query<PointerLayerData>,
) -> Option<(Entity, bool, bool)> {
    anchors
        .iter()
        .filter_map(|(anchor, parent, list)| {
            let cursor = *cells.get(parent.parent()).ok()?;
            let side = match cursor {
                MenuCellCursor::Hidden => return None,
                MenuCellCursor::Framed => false,
                MenuCellCursor::Side | MenuCellCursor::Answer => true,
            };
            let covers = window_layer(anchor, layers).is_some_and(|(z, _)| z > POINTER_Z);
            let rank = (covers, cursor == MenuCellCursor::Answer);
            Some((std::cmp::Reverse(rank), (anchor, side, list)))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, target)| target)
}

fn update_owned_list_pointer(
    mut commands: Commands,
    art: Res<MenuListCursorArt>,
    cells: Query<&MenuCellCursor>,
    anchors: Query<(Entity, &ChildOf, Has<ListMenuPointerAnchor>), With<MenuPointerAnchor>>,
    layers: Query<PointerLayerData>,
    mut pointers: Query<(Entity, &ChildOf, &mut Visibility), With<OwnedListMenuPointer>>,
) {
    use crate::hud::style::Length;
    let target =
        selected_pointer_anchor(&cells, &anchors, &layers).and_then(|(anchor, side, list)| {
            (*art == MenuListCursorArt::Owned && side && list).then_some(anchor)
        });
    if pointers.is_empty() {
        if let Some(anchor) = target {
            let pointer = commands
                .spawn((
                    OwnedListMenuPointer,
                    kuluu_render_ui::pointer_marks::FocusedRowPointer,
                    Node {
                        position_type: PositionType::Absolute,
                        // The anchor sits a point up and left of the row's cell: the tip
                        // meets the cell, and the pointer is centred on it.
                        left: Length::points(1.0 - OWNED_POINTER_SIZE.x).val(),
                        top: Length::points(-1.0).val(),
                        width: Length::points(OWNED_POINTER_SIZE.x).val(),
                        height: Length::points(OWNED_POINTER_SIZE.y).val(),
                        ..default()
                    },
                    GlobalZIndex(POINTER_Z),
                    Visibility::Inherited,
                    ChildOf(anchor),
                ))
                .with_children(spawn_owned_pointer_graphic)
                .id();
            set_pointer_layer(&mut commands, pointer, anchor, &layers);
        }
        return;
    }
    for (pointer, parent, mut visibility) in &mut pointers {
        if let Some(anchor) = target {
            if parent.parent() != anchor {
                commands.entity(pointer).insert(ChildOf(anchor));
            }
            set_pointer_layer(&mut commands, pointer, anchor, &layers);
            *visibility = Visibility::Inherited;
        } else {
            *visibility = Visibility::Hidden;
        }
    }
}

/// The box of the shared scalable pointer geometry, in points. Its tip is the right edge.
/// The height leaves the drawn pointer near the reference's 16 rows, since its translucent
/// corners fade out.
pub(crate) const OWNED_POINTER_SIZE: Vec2 = Vec2::new(30.0, 18.0);

/// The row inset that keeps a side pointer inside its window, left of the
/// cell it points at.
pub(crate) const POINTER_COLUMN: crate::hud::style::Length =
    crate::hud::style::Length::points(OWNED_POINTER_SIZE.x).plus(crate::hud::style::space::GUTTER);

/// Spawns the shared scalable pointer geometry.
pub(crate) fn spawn_owned_pointer_graphic(pointer: &mut ChildSpawnerCommands) {
    spawn_tinted_pointer_graphic(pointer, crate::hud::style::theme::TEXT);
}

/// Spawns the shared scalable pointer geometry with its light parts in `light`.
pub(crate) fn spawn_tinted_pointer_graphic(pointer: &mut ChildSpawnerCommands, light: Color) {
    spawn_pointer_graphic(pointer, light, 1.0);
}

/// Spawns a half-size, translucent pointer, hidden, whose tip meets the left edge of a cell with a
/// border of `bevel`. The owner shows it through `mark`. Its centre is `below_top` under the cell's
/// top edge.
pub(crate) fn spawn_small_pointer(
    cell: &mut ChildSpawnerCommands,
    mark: impl Bundle,
    bevel: crate::hud::style::Length,
    below_top: crate::hud::style::Length,
) {
    use crate::hud::style::Length;
    const SCALE: f32 = 0.5;
    const ALPHA: f32 = 0.5;
    // The node scales about its centre, so the drawn tip is inside its right edge.
    let tip = OWNED_POINTER_SIZE.x * (1.0 + SCALE) / 2.0;
    let graphic = (
        kuluu_render_ui::pointer_marks::FocusedRowPointer,
        Node {
            left: Length::points(-tip).plus(-bevel).val(),
            top: below_top
                .plus(-bevel)
                .plus(Length::points(-OWNED_POINTER_SIZE.y / 2.0))
                .val(),
            width: Length::points(OWNED_POINTER_SIZE.x).val(),
            height: Length::points(OWNED_POINTER_SIZE.y).val(),
            ..outer_origin()
        },
        UiTransform::from_scale(Vec2::splat(SCALE)),
        GlobalZIndex(POINTER_Z),
    );
    let anchor = Node {
        left: Val::ZERO,
        top: Val::ZERO,
        ..outer_origin()
    };
    cell.spawn((mark, anchor, Visibility::Hidden))
        .with_children(|anchor| {
            anchor.spawn(graphic).with_children(|pointer| {
                spawn_pointer_graphic(pointer, crate::hud::style::theme::TEXT, ALPHA)
            });
        });
}

fn spawn_pointer_graphic(pointer: &mut ChildSpawnerCommands, light: Color, alpha: f32) {
    use crate::hud::style::{theme, Length};
    let glaze = if light == theme::TEXT {
        theme::CURSOR
    } else {
        light
    };
    let diamond = |size, left, top| Node {
        position_type: PositionType::Absolute,
        left: Length::points(left).val(),
        top: Length::points(top).val(),
        width: Length::points(size).val(),
        height: Length::points(size).val(),
        ..default()
    };
    let rotation = || UiTransform::from_rotation(Rot2::radians(std::f32::consts::FRAC_PI_4));
    pointer.spawn((
        diamond(7.0, 2.5, 5.5),
        BackgroundColor(light.with_alpha(alpha)),
        rotation(),
    ));
    pointer.spawn((
        diamond(5.0, 3.5, 6.5),
        BackgroundColor(theme::FRAME_BG.with_alpha(alpha)),
        rotation(),
    ));
    let mut tail = pointer.spawn((
        diamond(5.0, 3.5, 6.5),
        BackgroundColor(light.with_alpha(alpha)),
        rotation(),
    ));
    // The reference's marker under a party-row cursor keeps a filled tail; the
    // plain pointer's tail pulses.
    if light == theme::TEXT {
        tail.insert(OwnedCursorDiamond(light.with_alpha(alpha)));
    }
    let wedge_node = || Node {
        position_type: PositionType::Absolute,
        width: Val::ZERO,
        height: Val::ZERO,
        border: UiRect {
            left: Length::points(18.0).val(),
            right: Val::ZERO,
            top: Length::points(9.0).val(),
            bottom: Length::points(9.0).val(),
        },
        ..default()
    };
    let wedge_color = |left| BorderColor {
        left,
        right: Color::NONE,
        top: Color::NONE,
        bottom: Color::NONE,
    };
    pointer
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Length::points(12.0).val(),
            top: Val::ZERO,
            ..default()
        })
        .with_children(|wedge| {
            wedge.spawn((wedge_node(), wedge_color(light.with_alpha(0.7 * alpha))));
            let inner = || Node {
                left: Length::points(1.5).val(),
                top: Length::points(2.0).val(),
                border: UiRect {
                    left: Length::points(13.5).val(),
                    right: Val::ZERO,
                    top: Length::points(7.0).val(),
                    bottom: Length::points(7.0).val(),
                },
                ..wedge_node()
            };
            wedge.spawn((inner(), wedge_color(theme::FRAME_BG.with_alpha(alpha))));
            wedge.spawn((inner(), wedge_color(glaze.with_alpha(0.35 * alpha))));
            for (phase, top, height) in [
                (0, 8.0, 2.0),
                (1, 6.0, 6.0),
                (2, 3.0, 12.0),
                (3, 0.0, 18.0),
                (4, 0.0, 0.0),
                (5, 0.0, 9.0),
            ] {
                wedge
                    .spawn((
                        OwnedCursorPhase(phase),
                        Node {
                            position_type: PositionType::Absolute,
                            top: Length::points(top).val(),
                            width: Length::points(18.0).val(),
                            height: Length::points(height).val(),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        Visibility::Hidden,
                    ))
                    .with_children(|clip| {
                        clip.spawn((
                            Node {
                                top: Length::points(-top).val(),
                                ..wedge_node()
                            },
                            wedge_color(light.with_alpha(0.9 * alpha)),
                        ));
                    });
            }
        });
}

fn animate_owned_list_pointer(
    time: Option<Res<Time>>,
    mut phases: Query<(&OwnedCursorPhase, &mut Visibility)>,
    mut diamonds: Query<(&OwnedCursorDiamond, &mut BackgroundColor)>,
) {
    let step = time.as_deref().map_or(0, |time| {
        (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES
    });
    for (phase, mut visibility) in &mut phases {
        *visibility = if phase.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    let alpha = [0.25, 0.5, 0.75, 1.0, 0.0, 0.35][step];
    for (tail, mut color) in &mut diamonds {
        color.0 = tail.0.with_alpha(alpha * tail.0.alpha());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_plain_pointer_has_a_pulsing_tail() {
        use crate::hud::style::theme;
        for (light, pulsing) in [(theme::TEXT, 1), (theme::DANGER, 0)] {
            let mut world = World::new();
            world
                .commands()
                .spawn(Node::default())
                .with_children(|pointer| spawn_tinted_pointer_graphic(pointer, light));
            world.flush();
            assert_eq!(
                world.query::<&OwnedCursorDiamond>().iter(&world).count(),
                pulsing
            );
        }
    }

    #[test]
    fn the_owned_pointer_fills_its_box_to_the_tip() {
        use crate::hud::style::points_of;
        assert_eq!(OWNED_POINTER_SIZE, Vec2::new(30.0, 18.0));
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(spawn_owned_pointer_graphic);
        world.flush();
        let wedge = world
            .query::<&Node>()
            .iter(&world)
            .filter(|node| node.width == Val::ZERO)
            .filter_map(|node| {
                Some((
                    points_of(node.border.left)?,
                    points_of(node.border.top)? + points_of(node.border.bottom)?,
                ))
            })
            .fold((0.0_f32, 0.0_f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        assert!((wedge.0 - 18.0).abs() < 1e-4 && (wedge.1 - OWNED_POINTER_SIZE.y).abs() < 1e-4);
    }

    #[test]
    fn owned_list_cursor_tracks_focus_and_recovers_after_despawn() {
        let mut app = App::new();
        app.init_resource::<MenuListCursorArt>().add_systems(
            Update,
            (update_owned_list_pointer, animate_owned_list_pointer).chain(),
        );
        let cell = app.world_mut().spawn(MenuCellCursor::Side).id();
        let anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(cell)))
            .id();
        app.update();
        let pointer = app
            .world_mut()
            .query_filtered::<Entity, With<OwnedListMenuPointer>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            app.world().get::<ChildOf>(pointer).unwrap().parent(),
            anchor
        );
        *app.world_mut().get_mut::<MenuCellCursor>(cell).unwrap() = MenuCellCursor::Hidden;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(pointer),
            Some(&Visibility::Hidden)
        );
        *app.world_mut().resource_mut::<MenuListCursorArt>() = MenuListCursorArt::ClientDat;
        *app.world_mut().get_mut::<MenuCellCursor>(cell).unwrap() = MenuCellCursor::Side;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(pointer),
            Some(&Visibility::Hidden)
        );
        *app.world_mut().resource_mut::<MenuListCursorArt>() = MenuListCursorArt::Owned;
        app.world_mut().despawn(cell);
        let next = app.world_mut().spawn(MenuCellCursor::Side).id();
        let next_anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(next)))
            .id();
        app.update();
        let replacement = app
            .world_mut()
            .query_filtered::<Entity, With<OwnedListMenuPointer>>()
            .single(app.world())
            .unwrap();
        assert_ne!(pointer, replacement);
        assert_eq!(
            app.world().get::<ChildOf>(replacement).unwrap().parent(),
            next_anchor
        );
    }

    #[test]
    fn the_pointer_draws_over_a_dialog_above_its_layer() {
        let mut app = App::new();
        app.init_resource::<MenuListCursorArt>()
            .add_systems(Update, update_owned_list_pointer);
        let below = app.world_mut().spawn(MenuCellCursor::Side).id();
        app.world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(below)));
        let dialog = app.world_mut().spawn(GlobalZIndex(i32::MAX - 8)).id();
        let cell = app
            .world_mut()
            .spawn((MenuCellCursor::Side, ChildOf(dialog)))
            .id();
        let anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(cell)))
            .id();
        app.update();
        app.update();
        let (parent, layer) = app
            .world_mut()
            .query_filtered::<(&ChildOf, &GlobalZIndex), With<OwnedListMenuPointer>>()
            .single(app.world())
            .map(|(parent, layer)| (parent.parent(), layer.0))
            .unwrap();
        assert_eq!((parent, layer), (anchor, i32::MAX - 7));
        app.world_mut().despawn(dialog);
        app.update();
        let layer = app
            .world_mut()
            .query_filtered::<&GlobalZIndex, With<OwnedListMenuPointer>>()
            .single(app.world())
            .map(|layer| layer.0);
        assert_eq!(layer.unwrap(), POINTER_Z);
    }

    #[test]
    fn the_pointer_draws_just_over_the_hud_panel_it_points_into() {
        use crate::hud::style;
        let mut app = App::new();
        app.init_resource::<MenuListCursorArt>()
            .add_systems(Update, update_owned_list_pointer);
        let menu = app.world_mut().spawn(style::command_menu_layer()).id();
        let cell = app
            .world_mut()
            .spawn((MenuCellCursor::Side, ChildOf(menu)))
            .id();
        app.world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(cell)));
        app.update();
        app.update();
        let (global, local) = app
            .world_mut()
            .query_filtered::<(&GlobalZIndex, &ZIndex), With<OwnedListMenuPointer>>()
            .single(app.world())
            .map(|(global, local)| (global.0, local.0))
            .unwrap();
        let order = |(global, local): (GlobalZIndex, ZIndex)| (global.0, local.0);
        assert!(order(style::command_menu_layer()) < (global, local));
        assert!((global, local) < order(style::party_box_layer()));

        app.world_mut()
            .entity_mut(menu)
            .insert(style::macro_list_layer());
        app.update();
        app.update();
        let (global, local) = app
            .world_mut()
            .query_filtered::<(&GlobalZIndex, &ZIndex), With<OwnedListMenuPointer>>()
            .single(app.world())
            .map(|(global, local)| (global.0, local.0))
            .unwrap();
        assert!(order(style::macro_list_layer()) < (global, local));
    }

    #[test]
    fn owned_list_cursor_changes_appearance_over_time() {
        let mut app = App::new();
        app.init_resource::<MenuListCursorArt>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (update_owned_list_pointer, animate_owned_list_pointer).chain(),
            );
        let cell = app.world_mut().spawn(MenuCellCursor::Side).id();
        app.world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(cell)));
        app.update();
        app.update();
        let visible_phase = |world: &mut World| {
            world
                .query::<(&OwnedCursorPhase, &Visibility)>()
                .iter(world)
                .find_map(|(phase, visibility)| {
                    (*visibility == Visibility::Inherited).then_some(phase.0)
                })
        };
        let first = visible_phase(app.world_mut());
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(200));
        app.update();
        let next = visible_phase(app.world_mut());
        assert!(first.is_some() && next.is_some());
        assert_ne!(first, next);
    }

    #[test]
    fn list_cursor_art_selection_has_one_visible_owner() {
        let mut app = App::new();
        app.init_resource::<MenuListCursorArt>()
            .init_resource::<MenuPointerReady>()
            .add_systems(
                Update,
                (
                    update_menu_pointer,
                    update_owned_list_pointer,
                    animate_owned_list_pointer,
                )
                    .chain(),
            );
        let cell = app.world_mut().spawn(MenuCellCursor::Side).id();
        let anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ListMenuPointerAnchor, ChildOf(cell)))
            .id();
        let dat = app
            .world_mut()
            .spawn((
                MenuPointer { side: true },
                Visibility::Inherited,
                ChildOf(anchor),
            ))
            .id();
        app.update();
        let owned = app
            .world_mut()
            .query_filtered::<Entity, With<OwnedListMenuPointer>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            app.world().get::<Visibility>(dat),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(owned),
            Some(&Visibility::Inherited)
        );
        *app.world_mut().resource_mut::<MenuListCursorArt>() = MenuListCursorArt::ClientDat;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(dat),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            app.world().get::<Visibility>(owned),
            Some(&Visibility::Hidden)
        );
    }

    #[test]
    fn real_dat_pointer_recovers_after_its_temporary_owner_is_despawned() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<MenuPointerReady>()
            .insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))))
            .add_systems(Update, update_menu_pointer);
        let framed_cell = app.world_mut().spawn(MenuCellCursor::Framed).id();
        let framed_anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ChildOf(framed_cell)))
            .id();
        let temporary = app.world_mut().spawn_empty().id();
        let side_cell = app
            .world_mut()
            .spawn((MenuCellCursor::Hidden, ChildOf(temporary)))
            .id();
        let side_anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ChildOf(side_cell)))
            .id();
        app.update();
        app.update();
        let (framed, old_side) = {
            let world = app.world_mut();
            let pointers: Vec<_> = world
                .query::<(Entity, &MenuPointer)>()
                .iter(world)
                .map(|(entity, kind)| (entity, kind.side))
                .collect();
            assert_eq!(pointers.len(), 2);
            (
                pointers.iter().find(|(_, side)| !side).unwrap().0,
                pointers.iter().find(|(_, side)| *side).unwrap().0,
            )
        };
        assert_eq!(
            app.world().get::<ChildOf>(framed).unwrap().parent(),
            framed_anchor
        );
        *app.world_mut()
            .get_mut::<MenuCellCursor>(framed_cell)
            .unwrap() = MenuCellCursor::Hidden;
        *app.world_mut()
            .get_mut::<MenuCellCursor>(side_cell)
            .unwrap() = MenuCellCursor::Side;
        app.update();
        assert_eq!(
            app.world().get::<ChildOf>(old_side).unwrap().parent(),
            side_anchor
        );
        app.world_mut().despawn(temporary);
        assert!(app.world().get_entity(old_side).is_err());
        assert!(app.world().get::<MenuPointer>(framed).is_some());

        let fresh_cell = app.world_mut().spawn(MenuCellCursor::Side).id();
        let fresh_anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ChildOf(fresh_cell)))
            .id();
        app.update();
        app.update();
        let world = app.world_mut();
        assert!(world.resource::<MenuPointerReady>().0);
        let pointers: Vec<_> = world
            .query::<(Entity, &MenuPointer, &Visibility)>()
            .iter(world)
            .map(|(entity, kind, visibility)| (entity, kind.side, *visibility))
            .collect();
        assert_eq!(pointers.len(), 2);
        assert_eq!(pointers.iter().filter(|(_, side, _)| !side).count(), 1);
        assert_eq!(pointers.iter().filter(|(_, side, _)| *side).count(), 1);
        assert_eq!(
            pointers.iter().find(|(_, side, _)| !side).unwrap().0,
            framed
        );
        let visible: Vec<_> = pointers
            .iter()
            .filter(|(_, _, visibility)| *visibility == Visibility::Inherited)
            .collect();
        assert_eq!(visible.len(), 1);
        let (recovered, side, _) = *visible[0];
        assert!(side);
        assert_ne!(recovered, old_side);
        assert_eq!(
            world.get::<ChildOf>(recovered).unwrap().parent(),
            fresh_anchor
        );
        let step = (world.resource::<Time>().elapsed_secs() / POINTER_FRAME_SECS) as usize
            % POINTER_FRAMES;
        let visible_frames: Vec<_> = world
            .query::<(&MenuPointerFrame, &Visibility, &ChildOf)>()
            .iter(world)
            .filter(|(_, visibility, parent)| {
                **visibility == Visibility::Inherited && parent.parent() == recovered
            })
            .map(|(frame, _, _)| frame.0)
            .collect();
        assert_eq!(visible_frames, [step]);
    }

    #[test]
    fn unavailable_recovery_art_keeps_existing_pointer_usable_without_false_readiness() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(MenuPointerReady(true))
            .add_systems(Update, update_menu_pointer);
        let cell = app.world_mut().spawn(MenuCellCursor::Side).id();
        let anchor = app
            .world_mut()
            .spawn((MenuPointerAnchor, ChildOf(cell)))
            .id();
        let framed = app
            .world_mut()
            .spawn((
                MenuPointer { side: false },
                Visibility::Inherited,
                ChildOf(anchor),
            ))
            .id();
        app.update();
        assert!(!app.world().resource::<MenuPointerReady>().0);
        assert_eq!(
            app.world().get::<Visibility>(framed),
            Some(&Visibility::Hidden)
        );
        *app.world_mut().get_mut::<MenuCellCursor>(cell).unwrap() = MenuCellCursor::Framed;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(framed),
            Some(&Visibility::Inherited)
        );
        let world = app.world_mut();
        assert_eq!(world.query::<&MenuPointer>().iter(world).count(), 1);
        assert!(!world.resource::<MenuPointerReady>().0);
    }

    #[test]
    fn a_variant_shows_only_in_its_own_focus_state() {
        let mut app = App::new();
        app.add_systems(Update, apply_menu_cell_focus);
        let cell = app.world_mut().spawn(MenuCellFocus(false)).id();
        let layer = app
            .world_mut()
            .spawn((MenuCellArt::Slot, ChildOf(cell)))
            .id();
        let resting = app
            .world_mut()
            .spawn((
                MenuCellArtVariant { focused: false },
                Visibility::Hidden,
                ChildOf(layer),
            ))
            .id();
        let focused = app
            .world_mut()
            .spawn((
                MenuCellArtVariant { focused: true },
                Visibility::Inherited,
                ChildOf(layer),
            ))
            .id();

        app.update();
        assert_eq!(
            app.world().get::<Visibility>(resting),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            app.world().get::<Visibility>(focused),
            Some(&Visibility::Hidden)
        );

        app.world_mut().get_mut::<MenuCellFocus>(cell).unwrap().0 = true;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(resting),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(focused),
            Some(&Visibility::Inherited)
        );
    }

    /// Gated on an identified retail-2026 install (self-skips): a cell's art loads in both
    /// states, the focused one tinted, and the cell drops its flat fill.
    #[test]
    fn real_dat_slot_art_loads_both_states_and_clears_the_fill() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        world.init_resource::<UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        let cell = world
            .spawn((
                MenuCellFocus(false),
                BorderColor::all(Color::WHITE),
                BackgroundColor(Color::WHITE),
            ))
            .id();
        let layer = world.spawn((MenuCellArt::Slot, ChildOf(cell))).id();
        world.run_system_once(load_menu_cell_art).unwrap();

        assert!(world.get::<MenuCellArtLoaded>(cell).is_some());
        assert_eq!(world.get::<BackgroundColor>(cell).unwrap().0, Color::NONE);
        let variants = world.get::<Children>(layer).expect("art spawned").to_vec();
        assert_eq!(variants.len(), 2);
        let colour = |world: &World, variant: Entity| {
            let quad = world.get::<Children>(variant).expect("quads spawned")[0];
            world.get::<ImageNode>(quad).map(|image| image.color)
        };
        assert_ne!(colour(&world, variants[0]), colour(&world, variants[1]));
    }

    /// Each pointer follows the cell that asks for its kind, one animation
    /// group shows at a time, and no asking cell hides both.
    #[test]
    fn the_pointer_follows_the_asking_cell_and_steps_its_frames() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<MenuPointerReady>()
            .add_systems(Update, update_menu_pointer);
        let world = app.world_mut();
        let mut cell = |cursor| {
            let cell = world.spawn(cursor).id();
            let anchor = world.spawn((MenuPointerAnchor, ChildOf(cell))).id();
            (cell, anchor)
        };
        let (slot, slot_anchor) = cell(MenuCellCursor::Framed);
        let (gil, gil_anchor) = cell(MenuCellCursor::Hidden);
        let mut pointer = |side: bool| {
            let pointer = world
                .spawn((
                    MenuPointer { side },
                    Visibility::Hidden,
                    ChildOf(slot_anchor),
                ))
                .id();
            let frames: Vec<_> = (0..POINTER_FRAMES)
                .map(|i| {
                    world
                        .spawn((MenuPointerFrame(i), Visibility::Hidden, ChildOf(pointer)))
                        .id()
                })
                .collect();
            (pointer, frames)
        };
        let (framed, frames) = pointer(false);
        let (side, _) = pointer(true);
        app.update();
        let vis = |app: &App, e: Entity| *app.world().get::<Visibility>(e).unwrap();
        assert!(app.world().resource::<MenuPointerReady>().0);
        assert_eq!(vis(&app, framed), Visibility::Inherited);
        assert_eq!(vis(&app, side), Visibility::Hidden);
        let shown = frames
            .iter()
            .filter(|&&frame| vis(&app, frame) == Visibility::Inherited)
            .count();
        assert_eq!(shown, 1);

        *app.world_mut().get_mut::<MenuCellCursor>(slot).unwrap() = MenuCellCursor::Hidden;
        *app.world_mut().get_mut::<MenuCellCursor>(gil).unwrap() = MenuCellCursor::Side;
        app.update();
        app.update();
        assert_eq!(vis(&app, framed), Visibility::Hidden);
        assert_eq!(vis(&app, side), Visibility::Inherited);
        assert_eq!(
            app.world().get::<ChildOf>(side).unwrap().parent(),
            gil_anchor
        );

        *app.world_mut().get_mut::<MenuCellCursor>(gil).unwrap() = MenuCellCursor::Hidden;
        app.update();
        assert_eq!(vis(&app, side), Visibility::Hidden);
    }
}

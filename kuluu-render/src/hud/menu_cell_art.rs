//! Sprite art for the slot cells and icon buttons that item windows share.
//!
//! The groups come from the install's English menu DAT. The definitions
//! `menu    delivery`, `menu    stringdl`, `menu    post1` and
//! `menu    post2` name them, and `menu    trade` uses the same slot, OK,
//! Cancel and gil field groups.
//!
//! A window spawns a cell with [`MenuCellFocus`] and calls
//! [`spawn_art_layer`] as the cell's first child, so the icon and count draw
//! over the art. The cell keeps its flat fill and border until the art
//! loads; then the cell gets [`MenuCellArtLoaded`] and the window clears them.

use bevy::prelude::*;

use crate::ui_element_atlas::{
    merge_flush_quads, spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
    UiElementQuad,
};

const KEYTOPS: &str = "menu    keytops3";
const NUMCTRL: &str = "menu    numctrl ";

/// The reference multiplies a shape's colour by this tint under the cursor
/// when the definition gives the shape no focused group.
const FOCUS_TINT: Color = Color::srgb(1.0, 40.0 / 65.0, 16.0 / 65.0);

/// Which sprite a cell's art layer draws.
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

/// On a cell and its art layer once the sprites exist.
#[derive(Component)]
pub(crate) struct MenuCellArtLoaded;

#[derive(Component)]
struct MenuCellArtVariant {
    focused: bool,
}

/// Loads cell art and shows each cell's resting or focused sprite.
pub(crate) struct MenuCellArtPlugin;

impl Plugin for MenuCellArtPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (load_menu_cell_art, apply_menu_cell_focus).chain());
    }
}

/// Spawns the art layer of a cell that has a 1 px border.
pub(crate) fn spawn_art_layer(cell: &mut ChildSpawnerCommands, art: MenuCellArt) {
    cell.spawn((
        art,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(-1.0),
            top: Val::Px(-1.0),
            ..default()
        },
    ));
}

fn tint(quads: &mut [UiElementQuad], by: Color) {
    let by = by.to_srgba();
    for quad in quads {
        let c = quad.color.to_srgba();
        quad.color = Color::srgba(
            c.red * by.red,
            c.green * by.green,
            c.blue * by.blue,
            c.alpha,
        );
    }
}

fn load_menu_cell_art(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    layers: Query<(Entity, &MenuCellArt, &ChildOf), Without<MenuCellArtLoaded>>,
) {
    if layers.is_empty() {
        return;
    }
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    if dat_root.0.is_none() {
        return;
    }
    for (layer, art, parent) in &layers {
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
        commands.entity(parent.parent()).insert(MenuCellArtLoaded);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variant_shows_only_in_its_own_focus_state() {
        let mut app = App::new();
        app.add_systems(Update, apply_menu_cell_focus);
        let cell = app.world_mut().spawn(MenuCellFocus(false)).id();
        let layer = app.world_mut().spawn((MenuCellArt::Slot, ChildOf(cell))).id();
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
        assert_eq!(app.world().get::<Visibility>(resting), Some(&Visibility::Inherited));
        assert_eq!(app.world().get::<Visibility>(focused), Some(&Visibility::Hidden));

        app.world_mut().get_mut::<MenuCellFocus>(cell).unwrap().0 = true;
        app.update();
        assert_eq!(app.world().get::<Visibility>(resting), Some(&Visibility::Hidden));
        assert_eq!(app.world().get::<Visibility>(focused), Some(&Visibility::Inherited));
    }
}

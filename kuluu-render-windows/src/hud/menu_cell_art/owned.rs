use bevy::color::palettes::css;
use bevy::prelude::*;

use super::{
    button, mark_cell_ready, tinted, MenuCellArt, MenuCellArtLoaded, MenuCellArtVariant, FOCUS_TINT,
};
use crate::hud::{
    exchange_panes::CELL_PX,
    style::{theme, Length},
};

/// A pointer can live under the same anchor. Only the previous face belongs to this role.
pub(super) fn release_previous(
    mut commands: Commands,
    layers: Query<(Entity, &MenuCellArt, &ChildOf, &Children), With<MenuCellArtLoaded>>,
    variants: Query<(), With<MenuCellArtVariant>>,
) {
    for (layer, art, cell, children) in &layers {
        if !supports(*art) {
            continue;
        }
        for child in children.iter() {
            if variants.contains(child) {
                commands.entity(child).despawn();
            }
        }
        commands.entity(layer).remove::<MenuCellArtLoaded>();
        commands
            .entity(cell.parent())
            .remove::<MenuCellArtLoaded>()
            .insert((
                BackgroundColor(theme::CELL_BG),
                BorderColor::all(theme::CELL_EDGE),
            ));
    }
}

pub(super) fn draw_owned(
    mut commands: Commands,
    pending: Query<(Entity, &MenuCellArt, &ChildOf), Without<MenuCellArtLoaded>>,
) {
    for (layer, art, parent) in &pending {
        if !supports(*art) {
            continue;
        }
        mark_cell_ready(&mut commands, parent.parent());
        commands
            .entity(layer)
            .insert(MenuCellArtLoaded)
            .with_children(|plate| {
                for focused in [false, true] {
                    let button = button::ExchangeButton::for_art(*art);
                    let face = match button {
                        Some(_) => button::face(focused),
                        None => slot_face(focused),
                    };
                    let mut variant = plate.spawn((
                        MenuCellArtVariant { focused },
                        face,
                        if focused {
                            Visibility::Hidden
                        } else {
                            Visibility::Inherited
                        },
                        Pickable::IGNORE,
                    ));
                    if let Some(button) = button {
                        variant.with_children(|frame| button.draw(frame, focused));
                    }
                }
            });
    }
}

pub(super) fn supports(art: MenuCellArt) -> bool {
    art == MenuCellArt::Slot || button::ExchangeButton::for_art(art).is_some()
}

fn slot_face(focused: bool) -> (Node, BackgroundColor, BorderColor) {
    let base = Color::Srgba(css::LIGHT_STEEL_BLUE).mix(&Color::Srgba(css::DARK_SLATE_BLUE), 0.48);
    let shade = |target, amount| {
        let color = base.mix(&target, amount).with_alpha(0.88);
        if focused {
            tinted(color, FOCUS_TINT)
        } else {
            color
        }
    };
    let size = Length::points(CELL_PX);
    (
        Node {
            position_type: PositionType::Absolute,
            width: size.val(),
            height: size.val(),
            border: UiRect::all(size.times(0.1).val()),
            ..default()
        },
        BackgroundColor(shade(base, 0.0)),
        BorderColor {
            left: shade(Color::BLACK, 0.49),
            top: shade(Color::BLACK, 0.30),
            right: shade(Color::WHITE, 0.50),
            bottom: shade(Color::WHITE, 0.18),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::art::ClientDatCellArt;
    use crate::hud::menu_cell_art::{MenuCellArtPlugin, MenuCellFocus, MenuPointerAnchor};
    use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

    fn exchange_cell(app: &mut App, art: MenuCellArt) -> (Entity, Entity, Entity, Entity) {
        let world = app.world_mut();
        let cell = world.spawn(MenuCellFocus(false)).id();
        let layer = world.spawn((art, MenuPointerAnchor, ChildOf(cell))).id();
        let pointer = world.spawn(ChildOf(layer)).id();
        let item = world.spawn((ImageNode::default(), ChildOf(cell))).id();
        (cell, layer, pointer, item)
    }

    fn faces(app: &App, layer: Entity) -> Vec<(bool, Visibility, Option<Color>)> {
        app.world()
            .get::<Children>(layer)
            .unwrap()
            .iter()
            .filter_map(|id| {
                let entity = app.world().entity(id);
                Some((
                    entity.get::<MenuCellArtVariant>()?.focused,
                    *entity.get::<Visibility>()?,
                    entity.get::<BackgroundColor>().map(|color| color.0),
                ))
            })
            .collect()
    }

    #[test]
    fn owned_exchange_slot_projects_focus_without_install_art() {
        let mut app = App::new();
        app.add_plugins(MenuCellArtPlugin);
        let (cell, layer, pointer, item) = exchange_cell(&mut app, MenuCellArt::Slot);
        app.update();
        let resting = faces(&app, layer);
        assert_eq!(resting.len(), 2);
        assert_eq!(resting[0].1, Visibility::Inherited);
        assert_eq!(resting[1].1, Visibility::Hidden);
        assert_ne!(resting[0].2, resting[1].2);
        app.world_mut().get_mut::<MenuCellFocus>(cell).unwrap().0 = true;
        app.update();
        let active = faces(&app, layer);
        assert_eq!(active[0].1, Visibility::Hidden);
        assert_eq!(active[1].1, Visibility::Inherited);
        assert_eq!(app.world().get::<ChildOf>(pointer).unwrap().parent(), layer);
        assert_eq!(app.world().get::<ChildOf>(item).unwrap().parent(), cell);
    }

    #[test]
    fn exchange_buttons_keep_one_visible_caption_in_each_focus_state() {
        let mut app = App::new();
        app.add_plugins(MenuCellArtPlugin);
        for (art, expected) in [
            (MenuCellArt::Ok, "OK"),
            (MenuCellArt::OkPlain, "OK"),
            (MenuCellArt::Cancel, "Cancel"),
            (MenuCellArt::Take, "Take"),
            (MenuCellArt::Drop, "Drop"),
            (MenuCellArt::Exit, "Exit"),
            (MenuCellArt::Return, "Return"),
        ] {
            let (cell, layer, _, _) = exchange_cell(&mut app, art);
            for selected in [false, true] {
                app.world_mut().get_mut::<MenuCellFocus>(cell).unwrap().0 = selected;
                app.update();
                let world = app.world();
                let captions: Vec<_> = world
                    .get::<Children>(layer)
                    .unwrap()
                    .iter()
                    .filter(|id| {
                        world.get::<MenuCellArtVariant>(*id).is_some()
                            && world.get::<Visibility>(*id) == Some(&Visibility::Inherited)
                    })
                    .flat_map(|id| world.get::<Children>(id).unwrap().iter())
                    .filter_map(|id| world.get::<Text>(id).map(|text| text.as_str()))
                    .collect();
                assert_eq!(captions, [expected]);
            }
        }
    }

    #[test]
    fn switching_exchange_plate_sources_replaces_only_the_two_faces() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .add_plugins(MenuCellArtPlugin);
        let (cell, layer, pointer, item) = exchange_cell(&mut app, MenuCellArt::Slot);
        app.update();
        app.insert_resource(ClientDatCellArt);
        app.update();
        assert_eq!(app.world().get::<Children>(layer).unwrap().len(), 1);
        app.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        app.update();
        let world = app.world();
        let variants: Vec<_> = world
            .get::<Children>(layer)
            .unwrap()
            .iter()
            .filter(|id| world.get::<MenuCellArtVariant>(*id).is_some())
            .collect();
        assert_eq!(variants.len(), 2);
        for variant in variants {
            assert!(world
                .get::<Children>(variant)
                .unwrap()
                .iter()
                .any(|id| world.get::<ImageNode>(id).is_some()));
        }
        app.world_mut().remove_resource::<ClientDatCellArt>();
        app.update();
        assert_eq!(faces(&app, layer).len(), 2);
        assert!(faces(&app, layer).iter().all(|v| v.2.is_some()));
        assert_eq!(app.world().get::<ChildOf>(pointer).unwrap().parent(), layer);
        assert_eq!(app.world().get::<ChildOf>(item).unwrap().parent(), cell);
    }

    #[test]
    fn delivery_actions_replace_owned_faces_when_dat_arrives() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .add_plugins(MenuCellArtPlugin);
        let cells: Vec<_> = [
            MenuCellArt::OkPlain,
            MenuCellArt::Exit,
            MenuCellArt::Take,
            MenuCellArt::Drop,
            MenuCellArt::Return,
        ]
        .into_iter()
        .map(|art| exchange_cell(&mut app, art))
        .collect();
        app.update();
        app.insert_resource(ClientDatCellArt);
        app.update();
        for &(_, layer, pointer, _) in &cells {
            assert_eq!(app.world().get::<Children>(layer).unwrap().len(), 1);
            assert_eq!(app.world().get::<ChildOf>(pointer).unwrap().parent(), layer);
        }
        app.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        app.update();
        for &(_, layer, _, _) in &cells {
            let world = app.world();
            let variants: Vec<_> = world
                .get::<Children>(layer)
                .unwrap()
                .iter()
                .filter(|id| world.get::<MenuCellArtVariant>(*id).is_some())
                .collect();
            assert_eq!(variants.len(), 2);
            assert!(variants.iter().all(|variant| world
                .get::<Children>(*variant)
                .unwrap()
                .iter()
                .any(|id| world.get::<ImageNode>(id).is_some())));
        }
        app.world_mut().remove_resource::<ClientDatCellArt>();
        app.update();
        for &(_, layer, pointer, _) in &cells {
            assert_eq!(faces(&app, layer).len(), 2);
            assert_eq!(app.world().get::<ChildOf>(pointer).unwrap().parent(), layer);
        }
    }
}

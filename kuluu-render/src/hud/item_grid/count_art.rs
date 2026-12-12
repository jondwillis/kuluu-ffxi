use std::collections::{HashMap, HashSet};

use bevy::picking::Pickable;
use bevy::prelude::*;

use super::{CountOutline, StackCount};
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot, UiElementQuad};

/// Replaces compact item counts with authored digits when the atlas is available.
/// The existing text and outline provider remains the fallback when this plugin is omitted.
pub struct StackCountArtPlugin;

/// Projects quantity labels after their fallback outlines have synchronized.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum StackCountArtSet {
    Project,
}

#[derive(Component)]
pub(crate) struct CompactStackCount;

#[derive(Resource, Default)]
struct Numerals(Option<Vec<UiElementQuad>>);

#[derive(Component)]
struct CountArt {
    source: Entity,
    value: String,
}

impl Plugin for StackCountArtPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Numerals>().add_systems(
            PostUpdate,
            (
                load_numerals.run_if(crate::hud::client_dat_lettering),
                project_counts,
            )
                .chain()
                .in_set(StackCountArtSet::Project)
                .after(super::sync_count_outlines)
                .before(bevy::ui::UiSystems::Content)
                .before(bevy::ui::UiSystems::Layout)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
    }
}

fn load_numerals(
    mut numerals: ResMut<Numerals>,
    atlas: Option<ResMut<UiElementAtlas>>,
    root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
) {
    if numerals.0.is_some() {
        return;
    }
    let (Some(mut atlas), Some(root), Some(mut images)) = (atlas, root, images) else {
        return;
    };
    numerals.0 = (16..26)
        .map(|frame| {
            let quads = atlas.ensure_element("font    fontshp", frame, &root, &mut images)?;
            let quad = quads.into_iter().next()?;
            (!quad.additive).then_some(quad)
        })
        .collect();
}

fn supported(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 2
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value != "0"
}

#[allow(clippy::type_complexity)]
fn project_counts(
    mut commands: Commands,
    numerals: Res<Numerals>,
    mut counts: Query<
        (
            Entity,
            &Text,
            &Node,
            &ChildOf,
            Option<&CompactStackCount>,
            &mut Visibility,
        ),
        With<StackCount>,
    >,
    mut outlines: Query<(&CountOutline, &mut Visibility), Without<StackCount>>,
    planes: Query<(Entity, &CountArt)>,
) {
    let existing: HashMap<_, _> = planes
        .iter()
        .map(|(entity, art)| (art.source, (entity, art.value.as_str())))
        .collect();
    let mut retained = HashSet::new();
    let mut active = HashSet::new();
    for (source, text, node, parent, scoped, mut visibility) in &mut counts {
        let previous = existing.get(&source);
        if scoped.is_none() && previous.is_none() {
            continue;
        }
        let glyphs = numerals
            .0
            .as_ref()
            .filter(|_| scoped.is_some() && node.display != Display::None && supported(&text.0));
        let wanted = if glyphs.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
        let Some(glyphs) = glyphs else { continue };
        active.insert(source);
        if let Some(&(entity, value)) = previous {
            if value == text.0 {
                retained.insert(entity);
                continue;
            }
        }
        let width = 9.0 + 8.0 * (text.0.len() - 1) as f32;
        let plane = commands
            .spawn((
                CountArt {
                    source,
                    value: text.0.clone(),
                },
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(-1.0),
                    top: Val::Px(3.0),
                    width: Val::Px(width),
                    height: Val::Px(11.0),
                    ..default()
                },
                ZIndex(1),
                ChildOf(parent.parent()),
            ))
            .with_children(|plane| {
                // Original digits overlap by one pixel; paint the rightmost digit first.
                for (index, digit) in text.0.bytes().enumerate().rev() {
                    let quad = &glyphs[(digit - b'0') as usize];
                    plane.spawn((
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(index as f32 * 8.0),
                            top: Val::Px(0.0),
                            width: Val::Px(9.0),
                            height: Val::Px(11.0),
                            ..default()
                        },
                        quad.transform(),
                        ImageNode {
                            color: quad.color,
                            ..ImageNode::new(quad.image.clone())
                        },
                    ));
                }
            })
            .id();
        retained.insert(plane);
    }
    for (entity, _) in &planes {
        if !retained.contains(&entity) {
            commands.entity(entity).despawn();
        }
    }
    for (outline, mut visibility) in &mut outlines {
        if active.contains(&outline.0) {
            *visibility = Visibility::Hidden;
        } else if existing.contains_key(&outline.0) {
            *visibility = Visibility::Inherited;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_lettering_loads_no_numeral_bitmap() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = std::sync::Arc::new(root);
        let loaded = |lettering: crate::hud::HudLettering| {
            let mut app = App::new();
            app.add_plugins(StackCountArtPlugin)
                .insert_resource(lettering)
                .init_resource::<UiElementAtlas>()
                .init_resource::<Assets<Image>>()
                .insert_resource(UiElementDatRoot(Some(root.clone())));
            app.update();
            app.world().resource::<Numerals>().0.is_some()
        };
        assert!(!loaded(crate::hud::HudLettering::Owned));
        assert!(loaded(crate::hud::HudLettering::ClientDat));
    }

    fn fixture(app: &mut App, scoped: bool) -> (Entity, Entity) {
        let icon = app.world_mut().spawn(Node::default()).id();
        let count = app
            .world_mut()
            .spawn((
                StackCount,
                Text::new("2"),
                Node::default(),
                TextFont::default(),
                ChildOf(icon),
            ))
            .id();
        if scoped {
            app.world_mut().entity_mut(count).insert(CompactStackCount);
        }
        for _ in 0..8 {
            app.world_mut().spawn((
                CountOutline(count),
                Text::default(),
                Node::default(),
                TextFont::default(),
                ChildOf(icon),
            ));
        }
        (icon, count)
    }

    fn art_count(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&CountArt>().iter(world).count()
    }

    #[test]
    fn late_art_replaces_only_scoped_counts_and_restores_fallback_on_removal() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(PostUpdate, super::super::sync_count_outlines)
            .add_plugins(StackCountArtPlugin);
        let (icon, count) = fixture(&mut app, true);
        let (_, legacy) = fixture(&mut app, false);
        app.update();
        assert_eq!(art_count(&mut app), 0);
        assert_eq!(
            app.world().get::<Visibility>(count),
            Some(&Visibility::Inherited)
        );
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        app.init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        app.update();
        app.update();
        assert_eq!(art_count(&mut app), 1);
        assert_eq!(
            app.world().get::<Visibility>(count),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(legacy),
            Some(&Visibility::Inherited)
        );
        let world = app.world_mut();
        for (outline, visibility) in world.query::<(&CountOutline, &Visibility)>().iter(world) {
            assert_eq!(
                *visibility,
                if outline.0 == count {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                }
            );
        }
        world.get_mut::<Text>(count).unwrap().0 = "12".into();
        app.update();
        assert_eq!(art_count(&mut app), 1);
        let world = app.world_mut();
        let (plane, node, parent, children) = world
            .query::<(&CountArt, &Node, &ChildOf, &Children)>()
            .single(world)
            .unwrap();
        assert_eq!(plane.value, "12");
        assert_eq!(parent.parent(), icon);
        assert_eq!(
            (node.right, node.top, node.width, node.height),
            (Val::Px(-1.0), Val::Px(3.0), Val::Px(17.0), Val::Px(11.0))
        );
        assert_eq!(children.len(), 2);
        for (child, left) in children.iter().zip([8.0, 0.0]) {
            assert_eq!(world.get::<Node>(child).unwrap().left, Val::Px(left));
            assert_eq!(world.get::<Pickable>(child), Some(&Pickable::IGNORE));
        }
        world.get_mut::<Node>(count).unwrap().display = Display::None;
        app.update();
        assert_eq!(art_count(&mut app), 0);
        assert_eq!(
            app.world().get::<Visibility>(count),
            Some(&Visibility::Inherited)
        );
        app.world_mut().get_mut::<Node>(count).unwrap().display = Display::Flex;
        app.update();
        app.world_mut()
            .entity_mut(count)
            .remove::<CompactStackCount>();
        app.update();
        assert_eq!(art_count(&mut app), 0);
        assert_eq!(
            app.world().get::<Visibility>(count),
            Some(&Visibility::Inherited)
        );
        app.world_mut().entity_mut(count).insert(CompactStackCount);
        app.update();
        app.world_mut().despawn(count);
        app.update();
        assert_eq!(art_count(&mut app), 0);
        let world = app.world_mut();
        assert_eq!(world.query::<&CountOutline>().iter(world).count(), 8);
    }

    #[test]
    fn omitting_art_keeps_the_independent_outline_provider() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_systems(PostUpdate, super::super::sync_count_outlines);
        let (_, count) = fixture(&mut app, true);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.get::<Visibility>(count), Some(&Visibility::Inherited));
        for (_, text, visibility) in world
            .query::<(&CountOutline, &Text, &Visibility)>()
            .iter(world)
        {
            assert_eq!(text.0, "2");
            assert_eq!(*visibility, Visibility::Inherited);
        }
        for invalid in ["", "0", "100", "-1", "a"] {
            assert!(!supported(invalid));
        }
        for valid in ["1", "2", "12", "99"] {
            assert!(supported(valid));
        }
    }
}

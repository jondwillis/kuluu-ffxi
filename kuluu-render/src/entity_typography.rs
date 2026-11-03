use bevy::prelude::*;
use bevy::text::{Font, FontSource};

pub const OBLIQUE_FONT: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono-Oblique.ttf");

/// Scopes child text, including outline copies, to the entity font provider.
#[derive(Component)]
pub struct EntityNameScope;

#[derive(Clone, Copy, Default)]
pub enum EntityNameFace {
    Regular,
    #[default]
    Oblique,
}

#[derive(Resource, Default)]
pub struct EntityNameFont(pub Handle<Font>);

#[derive(Default)]
pub struct EntityTypographyPlugin {
    pub face: EntityNameFace,
}

impl Plugin for EntityTypographyPlugin {
    fn build(&self, app: &mut App) {
        let bytes = match self.face {
            EntityNameFace::Regular => crate::ui_font::DEJAVU_SANS_MONO,
            EntityNameFace::Oblique => OBLIQUE_FONT,
        };
        app.init_resource::<EntityNameFont>()
            .add_systems(
                Startup,
                move |mut fonts: ResMut<Assets<Font>>, mut face: ResMut<EntityNameFont>| {
                    face.0 = fonts.add(Font::from_bytes(bytes.to_vec()));
                },
            )
            .add_systems(
                Update,
                apply_entity_font.after(crate::ui_font::apply_ui_font),
            );
    }
}

fn apply_entity_font(
    face: Res<EntityNameFont>,
    scopes: Query<(), With<EntityNameScope>>,
    mut texts: Query<(&mut TextFont, &ChildOf)>,
) {
    if face.0 == Handle::default() {
        return;
    }
    let source = FontSource::Handle(face.0.clone());
    for (mut font, parent) in &mut texts {
        if scopes.contains(parent.parent()) && font.font != source {
            font.font = source.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::{Font as _, FontArc};

    #[test]
    fn oblique_face_preserves_entity_name_advances() {
        let regular = FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO).unwrap();
        let oblique = FontArc::try_from_slice(OBLIQUE_FONT).unwrap();
        assert_eq!(regular.units_per_em(), oblique.units_per_em());
        for ch in "Veridical Conflux Readability Wenzel 0123456789".chars() {
            assert_ne!(oblique.glyph_id(ch).0, 0);
            assert_eq!(
                regular.h_advance_unscaled(regular.glyph_id(ch)),
                oblique.h_advance_unscaled(oblique.glyph_id(ch))
            );
        }
    }

    #[test]
    fn provider_owns_only_scoped_text_and_can_be_omitted() {
        for enabled in [false, true] {
            let mut app = App::new();
            app.init_resource::<Assets<Font>>()
                .init_resource::<crate::ui_font::UiFont>()
                .add_systems(Startup, crate::ui_font::load_ui_font)
                .add_systems(Update, crate::ui_font::apply_ui_font);
            if enabled {
                app.add_plugins(EntityTypographyPlugin::default());
            }
            let scope = app.world_mut().spawn(EntityNameScope).id();
            let scoped = app
                .world_mut()
                .spawn((TextFont::default(), ChildOf(scope)))
                .id();
            let other = app.world_mut().spawn(TextFont::default()).id();
            app.update();
            let regular = app.world().resource::<crate::ui_font::UiFont>().0.clone();
            assert_eq!(
                app.world().get::<TextFont>(other).unwrap().font,
                FontSource::Handle(regular.clone())
            );
            let expected = if enabled {
                app.world().resource::<EntityNameFont>().0.clone()
            } else {
                regular
            };
            assert_eq!(
                app.world().get::<TextFont>(scoped).unwrap().font,
                FontSource::Handle(expected)
            );
        }
    }
}

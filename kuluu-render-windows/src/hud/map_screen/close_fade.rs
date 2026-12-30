//! The closing fade of an event map. Bevy UI gives a child no share of its
//! parent's opacity, so each colour under the map surface follows
//! [`MapScreenState::close_opacity`].

use bevy::prelude::*;

use super::{MapScreenRoot, MapScreenState};

/// The colours a node had before the fade reached it.
#[derive(Component, Clone)]
pub(super) struct Unfaded {
    background: Option<BackgroundColor>,
    image: Option<Color>,
    text: Option<TextColor>,
    shadow: Option<TextShadow>,
    border: Option<BorderColor>,
    gradient: Option<BackgroundGradient>,
}

type Paint = (
    Option<&'static mut BackgroundColor>,
    Option<&'static mut ImageNode>,
    Option<&'static mut TextColor>,
    Option<&'static mut TextShadow>,
    Option<&'static mut BorderColor>,
    Option<&'static mut BackgroundGradient>,
    Option<&'static Unfaded>,
);

fn faded(color: Color, opacity: f32) -> Color {
    color.with_alpha(color.alpha() * opacity)
}

fn faded_gradient(rest: &BackgroundGradient, opacity: f32) -> BackgroundGradient {
    let mut gradient = rest.clone();
    for layer in &mut gradient.0 {
        match layer {
            Gradient::Linear(linear) => {
                for stop in &mut linear.stops {
                    stop.color = faded(stop.color, opacity);
                }
            }
            Gradient::Radial(radial) => {
                for stop in &mut radial.stops {
                    stop.color = faded(stop.color, opacity);
                }
            }
            Gradient::Conic(conic) => {
                for stop in &mut conic.stops {
                    stop.color = faded(stop.color, opacity);
                }
            }
        }
    }
    gradient
}

/// Fades the map surface while a close runs, and gives each node its own
/// colours back when none does.
pub(super) fn fade_event_map(
    mut commands: Commands,
    map_state: Res<MapScreenState>,
    roots: Query<Entity, With<MapScreenRoot>>,
    children: Query<&Children>,
    held: Query<Entity, With<Unfaded>>,
    mut nodes: Query<Paint>,
) {
    let opacity = map_state.close_opacity;
    let targets: Vec<Entity> = match opacity {
        Some(_) => roots
            .iter()
            .flat_map(|root| std::iter::once(root).chain(children.iter_descendants(root)))
            .collect(),
        None => held.iter().collect(),
    };
    for entity in targets {
        let Ok((background, image, text, shadow, border, gradient, unfaded)) =
            nodes.get_mut(entity)
        else {
            continue;
        };
        let rest = unfaded.cloned().unwrap_or_else(|| Unfaded {
            background: background.as_deref().cloned(),
            image: image.as_deref().map(|image| image.color),
            text: text.as_deref().cloned(),
            shadow: shadow.as_deref().copied(),
            border: border.as_deref().copied(),
            gradient: gradient.as_deref().cloned(),
        });
        match opacity {
            Some(_) if unfaded.is_none() => {
                commands.entity(entity).try_insert(rest.clone());
            }
            Some(_) => {}
            None => {
                commands.entity(entity).try_remove::<Unfaded>();
            }
        }
        let opacity = opacity.unwrap_or(1.0);
        if let (Some(mut now), Some(rest)) = (background, rest.background) {
            now.0 = faded(rest.0, opacity);
        }
        if let (Some(mut now), Some(rest)) = (image, rest.image) {
            now.color = faded(rest, opacity);
        }
        if let (Some(mut now), Some(rest)) = (text, rest.text) {
            now.0 = faded(rest.0, opacity);
        }
        if let (Some(mut now), Some(rest)) = (shadow, rest.shadow) {
            now.color = faded(rest.color, opacity);
        }
        if let (Some(mut now), Some(rest)) = (border, rest.border) {
            *now = BorderColor {
                top: faded(rest.top, opacity),
                right: faded(rest.right, opacity),
                bottom: faded(rest.bottom, opacity),
                left: faded(rest.left, opacity),
            };
        }
        if let (Some(mut now), Some(rest)) = (gradient, &rest.gradient) {
            *now = faded_gradient(rest, opacity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_follows_the_close_opacity_and_takes_its_colours_back() {
        let mut app = App::new();
        app.init_resource::<MapScreenState>()
            .add_systems(Update, fade_event_map);
        let child = app
            .world_mut()
            .spawn(BackgroundColor(Color::WHITE.with_alpha(0.8)))
            .id();
        app.world_mut().spawn(MapScreenRoot).add_child(child);
        let alpha = |app: &App| {
            app.world()
                .get::<BackgroundColor>(child)
                .map(|color| color.0.alpha())
        };

        for opacity in [0.5, 0.25] {
            app.world_mut()
                .resource_mut::<MapScreenState>()
                .close_opacity = Some(opacity);
            app.update();
            assert_eq!(alpha(&app), Some(0.8 * opacity));
        }
        app.world_mut()
            .resource_mut::<MapScreenState>()
            .close_opacity = None;
        app.update();
        assert_eq!(alpha(&app), Some(0.8));
        assert!(app.world().get::<Unfaded>(child).is_none());
    }
}

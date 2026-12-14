//! The readout panel under the Merit Points and Job Points lists: counters
//! with their values, and a description box. The progression owner fills
//! [`ProgressionPanelView`]; this plugin draws it and removes it when the
//! owner clears it. The reference pages are described in
//! docs/merit-job-master-level-register-20261213.md.

use bevy::prelude::*;

use super::style::{self, space, text_size, theme, Length};
use super::{chrome, item_screen::CoversCompassClock};

const ROW_HEIGHT: Length = Length::points(16.0);
const PADDING: Length = Length::points(8.0);

/// What the panel shows. An empty view draws nothing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ProgressionPanelView {
    /// Label and value, one per row.
    pub counters: Vec<(String, String)>,
    /// A title line, then the description lines.
    pub description: Vec<String>,
}

impl ProgressionPanelView {
    pub fn is_empty(&self) -> bool {
        self.counters.is_empty() && self.description.is_empty()
    }
}

#[derive(Component)]
struct Surface(ProgressionPanelView);

pub struct ProgressionPresentationPlugin;

impl Plugin for ProgressionPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProgressionPanelView>()
            .add_systems(Update, update_surface.before(chrome::apply_panel_chrome));
    }
}

fn update_surface(
    mut commands: Commands,
    view: Res<ProgressionPanelView>,
    surfaces: Query<(Entity, &Surface)>,
    sidebars: Query<Entity, With<super::status_sidebar::StatusSidebar>>,
) {
    let wanted = (!view.is_empty()).then(|| view.clone());
    if surfaces
        .iter()
        .any(|(_, surface)| Some(&surface.0) == wanted.as_ref())
        && surfaces.iter().count() == 1
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let Some(view) = wanted else {
        return;
    };
    let Ok(sidebar) = sidebars.single() else {
        return;
    };
    let (mut node, background, border) = chrome::menu_frame();
    node.width = space::PANEL_WIDTH.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(PADDING.val());
    // The reference stacks the readouts under the Status identity panel.
    commands
        .spawn((
            Surface(view.clone()),
            CoversCompassClock,
            node,
            background,
            border,
        ))
        .insert(ChildOf(sidebar))
        .with_children(|panel| {
            for (label, value) in &view.counters {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::FlexEnd,
                        min_height: ROW_HEIGHT.times(2.0).val(),
                        ..default()
                    })
                    .with_children(|row| {
                        for (text, align) in
                            [(label, AlignSelf::FlexStart), (value, AlignSelf::FlexEnd)]
                        {
                            row.spawn((
                                Text::new(text.clone()),
                                style::text_font(text_size::BODY),
                                style::text_outline(),
                                TextColor(theme::TEXT),
                                Node {
                                    align_self: align,
                                    ..default()
                                },
                            ));
                        }
                    });
            }
            for line in &view.description {
                panel.spawn((
                    Text::new(line.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        min_height: ROW_HEIGHT.val(),
                        ..default()
                    },
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ProgressionPanelView>()
            .add_systems(Update, update_surface);
        app.world_mut()
            .spawn(super::super::status_sidebar::StatusSidebar);
        app
    }

    #[test]
    fn the_panel_draws_counters_then_description() {
        let mut app = app();
        *app.world_mut().resource_mut::<ProgressionPanelView>() = ProgressionPanelView {
            counters: vec![("Merit Points".into(), "30 P".into())],
            description: vec!["HP/MP".into()],
        };
        app.update();
        assert_eq!(texts(&mut app), ["Merit Points", "30 P", "HP/MP"]);
    }

    #[test]
    fn clearing_the_view_removes_the_panel_and_a_change_redraws_it() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<ProgressionPanelView>()
            .counters = vec![("A".into(), "1".into())];
        app.update();
        app.world_mut()
            .resource_mut::<ProgressionPanelView>()
            .counters = vec![("A".into(), "2".into())];
        app.update();
        assert_eq!(texts(&mut app), ["A", "2"]);
        *app.world_mut().resource_mut::<ProgressionPanelView>() = default();
        app.update();
        assert!(texts(&mut app).is_empty());
    }
}

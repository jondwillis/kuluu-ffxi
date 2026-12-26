//! One-way catalogue placement from a completed chat layout.

use super::chat_panel::{ChatPanel, ChatPanelGroup};
use super::layout::HudRegion;
use bevy::prelude::*;

pub const CATALOGUE_WIDTH: f32 = 182.0;
pub const CATALOGUE_HEIGHT: f32 = 200.0;

/// Catalogue surfaces cannot reserve the chat space from which their anchor is derived.
#[derive(Component)]
pub struct CataloguePanel;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatalogueChatGeometry {
    pub viewport: Vec2,
    pub exposed_top: Option<f32>,
    pub collapsed_bottom: f32,
}

impl CatalogueChatGeometry {
    pub fn top(self) -> f32 {
        self.exposed_top
            .map_or(self.collapsed_bottom - CATALOGUE_HEIGHT, |top| {
                top - CATALOGUE_HEIGHT - 2.0
            })
            .max(16.0)
    }
}

/// Update consumers use the last completed PostUpdate layout, with an explicit revision.
#[derive(Resource, Default)]
pub struct CatalogueChatAnchor {
    pub revision: u64,
    pub geometry: Option<CatalogueChatGeometry>,
}

impl CatalogueChatAnchor {
    /// Where a description card at the foot of the screen rests: on the chat
    /// log while the log shows, so no line is covered, else over the log's place
    /// at the lower margin. The reference draws it in both places
    /// (docs/storage-command-observations.json).
    pub fn foot_region(&self) -> HudRegion {
        if self.geometry.is_some_and(|chat| chat.exposed_top.is_some()) {
            HudRegion::AboveChat
        } else {
            HudRegion::OnChat
        }
    }
}

pub struct CatalogueLayoutPlugin;

impl Plugin for CatalogueLayoutPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CatalogueChatAnchor>().add_systems(
            PostUpdate,
            publish_chat_geometry.after(bevy::ui::UiSystems::Layout),
        );
    }
}

fn publish_chat_geometry(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    groups: Query<(), With<ChatPanelGroup>>,
    panels: Query<
        (&Node, &ComputedNode, &UiGlobalTransform, &Visibility),
        (With<ChatPanel>, Without<CataloguePanel>),
    >,
    mut anchor: ResMut<CatalogueChatAnchor>,
) {
    let geometry = windows
        .single()
        .ok()
        .filter(|_| !groups.is_empty())
        .map(|window| {
            let viewport = Vec2::new(window.width(), window.height()) / scale.map_or(1.0, |s| s.0);
            let exposed_top = panels
                .iter()
                .filter_map(|(node, computed, transform, visibility)| {
                    if node.display == Display::None
                        || *visibility == Visibility::Hidden
                        || computed.size().y <= 0.0
                    {
                        return None;
                    }
                    let inverse = computed.inverse_scale_factor();
                    Some((transform.translation.y - computed.size().y * 0.5) * inverse)
                })
                .reduce(f32::min);
            CatalogueChatGeometry {
                viewport,
                exposed_top,
                collapsed_bottom: viewport.y - 16.0,
            }
        });
    if anchor.geometry != geometry {
        anchor.revision = anchor
            .revision
            .checked_add(1)
            .expect("catalogue anchor revision exhausted");
        anchor.geometry = geometry;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_uses_exposure_and_keeps_authored_size() {
        let mut geometry = CatalogueChatGeometry {
            viewport: Vec2::new(1280.0, 720.0),
            exposed_top: None,
            collapsed_bottom: 704.0,
        };
        assert_eq!(geometry.top(), 504.0);
        geometry.exposed_top = Some(682.0);
        assert_eq!(geometry.top(), 480.0);
        geometry.exposed_top = Some(20.0);
        assert_eq!(geometry.top(), 16.0);
        assert_eq!((CATALOGUE_WIDTH, CATALOGUE_HEIGHT), (182.0, 200.0));
    }
    #[test]
    fn a_foot_card_rests_on_an_exposed_chat_log() {
        let mut anchor = CatalogueChatAnchor::default();
        assert_eq!(anchor.foot_region(), HudRegion::OnChat);
        anchor.geometry = Some(CatalogueChatGeometry {
            viewport: Vec2::new(1280.0, 720.0),
            exposed_top: None,
            collapsed_bottom: 704.0,
        });
        assert_eq!(anchor.foot_region(), HudRegion::OnChat);
        anchor.geometry.as_mut().unwrap().exposed_top = Some(540.0);
        assert_eq!(anchor.foot_region(), HudRegion::AboveChat);
    }
    #[test]
    fn omitted_chat_does_not_manufacture_a_collapsed_anchor() {
        let mut app = App::new();
        app.add_plugins(CatalogueLayoutPlugin);
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueChatAnchor>()
            .geometry
            .is_none());
    }
    #[test]
    fn completed_geometry_excludes_catalogue_feedback_and_clears_with_chat_owner() {
        let mut app = App::new();
        app.add_plugins(CatalogueLayoutPlugin);
        app.world_mut().spawn((
            bevy::window::PrimaryWindow,
            Window {
                resolution: bevy::window::WindowResolution::new(1280, 720),
                ..default()
            },
        ));
        let group = app.world_mut().spawn(ChatPanelGroup).id();
        let chat = app
            .world_mut()
            .spawn((
                ChatPanel {
                    kind: super::super::chat_panel::ChatKind::Social,
                },
                Node::default(),
                ComputedNode {
                    size: Vec2::new(1100.0, 20.0),
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                    570.0, 692.0,
                ))),
                Visibility::Inherited,
            ))
            .id();
        app.update();
        let first = app.world().resource::<CatalogueChatAnchor>();
        assert_eq!(first.geometry.unwrap().exposed_top, Some(682.0));
        assert_eq!(first.geometry.unwrap().top(), 480.0);
        let revision = first.revision;
        let catalogue = app
            .world_mut()
            .spawn((
                CataloguePanel,
                ChatPanel {
                    kind: super::super::chat_panel::ChatKind::Social,
                },
                Node::default(),
                ComputedNode {
                    size: Vec2::new(182.0, 200.0),
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                    107.0, 200.0,
                ))),
                Visibility::Inherited,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueChatAnchor>().revision,
            revision
        );
        app.world_mut().despawn(catalogue);
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueChatAnchor>().revision,
            revision
        );
        *app.world_mut().get_mut::<Visibility>(chat).unwrap() = Visibility::Hidden;
        app.update();
        assert_eq!(
            app.world()
                .resource::<CatalogueChatAnchor>()
                .geometry
                .unwrap()
                .top(),
            504.0
        );
        app.world_mut().despawn(group);
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueChatAnchor>()
            .geometry
            .is_none());
    }
}

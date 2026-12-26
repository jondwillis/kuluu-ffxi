//! The client's setting domains as one unit for the menus and commands that edit them.
//! Each domain is its own resource, so an edit marks only that domain changed.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::camera_preferences::CameraPreferences;
use crate::graphics_settings::{GraphicsLevers, GraphicsSettings};

/// Provides every setting domain at its default. A loaded value inserted earlier stays.
pub struct ClientSettingsPlugin;

impl Plugin for ClientSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GraphicsSettings>()
            .init_resource::<CameraPreferences>();
    }
}

/// Read access to every setting domain, for a menu that shows their values.
#[derive(SystemParam)]
pub struct SettingsReader<'w> {
    pub graphics: GraphicsLevers<'w>,
    pub camera: Res<'w, CameraPreferences>,
}

/// Write access to every setting domain, for a system that edits settings.
#[derive(SystemParam)]
pub struct SettingsWriter<'w> {
    pub graphics: ResMut<'w, GraphicsSettings>,
    pub camera: ResMut<'w, CameraPreferences>,
}

impl SettingsWriter<'_> {
    /// Lends the domains to a plain function. Lending marks nothing changed.
    pub fn edit(&mut self) -> SettingsEdit<'_> {
        SettingsEdit {
            graphics: self.graphics.reborrow(),
            camera: self.camera.reborrow(),
        }
    }
}

/// The domains lent by [`SettingsWriter::edit`]. `Mut` keeps change detection exact: only
/// the domain a caller writes counts as changed.
pub struct SettingsEdit<'a> {
    pub graphics: Mut<'a, GraphicsSettings>,
    pub camera: Mut<'a, CameraPreferences>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The domains that changed in one update.
    #[derive(Resource, Default, Debug, PartialEq)]
    struct Changed(Vec<&'static str>);

    fn changed_after(edit: fn(&mut SettingsEdit)) -> Vec<&'static str> {
        let mut app = App::new();
        app.add_plugins(ClientSettingsPlugin)
            .init_resource::<Changed>()
            .add_systems(
                Last,
                |graphics: Res<GraphicsSettings>,
                 camera: Res<CameraPreferences>,
                 mut changed: ResMut<Changed>| {
                    changed.0.clear();
                    for (name, is_changed) in [
                        ("graphics", graphics.is_changed()),
                        ("camera", camera.is_changed()),
                    ] {
                        if is_changed {
                            changed.0.push(name);
                        }
                    }
                },
            );
        app.update();
        app.add_systems(Update, move |mut settings: SettingsWriter| {
            edit(&mut settings.edit());
        });
        app.update();
        app.world().resource::<Changed>().0.clone()
    }

    #[test]
    fn an_edit_marks_only_its_own_domain() {
        assert!(changed_after(|_| {}).is_empty());
        assert_eq!(changed_after(|s| s.camera.step_leash(1)), ["camera"]);
        assert_eq!(changed_after(|s| s.graphics.vsync = false), ["graphics"]);
    }
}

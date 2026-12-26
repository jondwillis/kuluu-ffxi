//! The client's setting domains as one unit for the menus and commands that edit them.
//! Each domain is its own resource, so an edit marks only that domain changed.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::camera_preferences::CameraPreferences;
use crate::graphics_settings::{
    EnhancedGraphicsOwners, GraphicsField, GraphicsLevers, GraphicsSettings,
};
use crate::hud_settings::{HudField, HudSettings};
use crate::input_feedback_settings::{FeedbackField, InputFeedbackSettings};

/// A settings menu row that holds a value, tagged with the domain that owns the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingField {
    Graphics(GraphicsField),
    Feedback(FeedbackField),
    Hud(HudField),
}

impl SettingField {
    pub const fn label(self) -> &'static str {
        match self {
            SettingField::Graphics(field) => field.label(),
            SettingField::Feedback(field) => field.label(),
            SettingField::Hud(field) => field.label(),
        }
    }

    /// See [`GraphicsField::is_advanced`].
    pub const fn is_advanced(self) -> bool {
        matches!(self, SettingField::Graphics(field) if field.is_advanced())
    }

    pub const fn graphics(self) -> Option<GraphicsField> {
        match self {
            SettingField::Graphics(field) => Some(field),
            SettingField::Feedback(_) | SettingField::Hud(_) => None,
        }
    }
}

/// Provides every setting domain at its default. A loaded value inserted earlier stays.
pub struct ClientSettingsPlugin;

impl Plugin for ClientSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GraphicsSettings>()
            .init_resource::<CameraPreferences>()
            .init_resource::<InputFeedbackSettings>()
            .init_resource::<HudSettings>();
    }
}

/// Read access to every setting domain, for a menu that shows their values.
#[derive(SystemParam)]
pub struct SettingsReader<'w> {
    pub graphics: GraphicsLevers<'w>,
    pub camera: Res<'w, CameraPreferences>,
    pub feedback: Res<'w, InputFeedbackSettings>,
    pub hud: Res<'w, HudSettings>,
}

impl SettingsReader<'_> {
    /// The menu text for a row: the value in effect, or N/A for an unowned enhancement.
    pub fn value_label(&self, field: SettingField) -> String {
        match field {
            SettingField::Graphics(field) => {
                self.graphics.owners().value_label(&self.graphics, field)
            }
            SettingField::Feedback(field) => self.feedback.value_label(field),
            SettingField::Hud(field) => self.hud.value_label(field),
        }
    }

    /// True when a value that a menu row shows changed since this system last ran.
    pub fn is_changed(&self) -> bool {
        self.graphics.is_changed() || self.feedback.is_changed() || self.hud.is_changed()
    }
}

/// Write access to every setting domain, for a system that edits settings.
#[derive(SystemParam)]
pub struct SettingsWriter<'w> {
    pub graphics: ResMut<'w, GraphicsSettings>,
    pub camera: ResMut<'w, CameraPreferences>,
    pub feedback: ResMut<'w, InputFeedbackSettings>,
    pub hud: ResMut<'w, HudSettings>,
}

impl SettingsWriter<'_> {
    /// Lends the domains to a plain function. Lending marks nothing changed.
    pub fn edit(&mut self) -> SettingsEdit<'_> {
        SettingsEdit {
            graphics: self.graphics.reborrow(),
            camera: self.camera.reborrow(),
            feedback: self.feedback.reborrow(),
            hud: self.hud.reborrow(),
        }
    }
}

/// The domains lent by [`SettingsWriter::edit`]. `Mut` keeps change detection exact: only
/// the domain a caller writes counts as changed.
pub struct SettingsEdit<'a> {
    pub graphics: Mut<'a, GraphicsSettings>,
    pub camera: Mut<'a, CameraPreferences>,
    pub feedback: Mut<'a, InputFeedbackSettings>,
    pub hud: Mut<'a, HudSettings>,
}

impl SettingsEdit<'_> {
    /// Steps a menu row in the domain that owns it. A row whose enhancement plugin is absent
    /// from `owners` refuses the step.
    pub fn cycle(&mut self, owners: EnhancedGraphicsOwners, field: SettingField, delta: i32) {
        match field {
            SettingField::Graphics(field) => owners.cycle(&mut self.graphics, field, delta),
            SettingField::Feedback(field) => self.feedback.cycle(field, delta),
            SettingField::Hud(field) => self.hud.cycle(field, delta),
        }
    }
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
                 feedback: Res<InputFeedbackSettings>,
                 hud: Res<HudSettings>,
                 mut changed: ResMut<Changed>| {
                    changed.0.clear();
                    for (name, is_changed) in [
                        ("graphics", graphics.is_changed()),
                        ("camera", camera.is_changed()),
                        ("feedback", feedback.is_changed()),
                        ("hud", hud.is_changed()),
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
        assert_eq!(
            changed_after(|s| cycle(s, SettingField::Feedback(FeedbackField::Vibration))),
            ["feedback"]
        );
        assert_eq!(
            changed_after(|s| cycle(s, SettingField::Hud(HudField::ChatLayout))),
            ["hud"]
        );
    }

    fn cycle(settings: &mut SettingsEdit, field: SettingField) {
        settings.cycle(EnhancedGraphicsOwners::all(), field, 1);
    }

    /// The Config page mixes domains; only its render rows may touch the render settings.
    #[test]
    fn a_row_of_another_domain_leaves_the_render_settings_alone() {
        use crate::graphics_settings::config_fields;
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_plugins(ClientSettingsPlugin);
        for field in config_fields() {
            let before = app.world().resource::<GraphicsSettings>().clone();
            app.world_mut()
                .run_system_once(move |mut settings: SettingsWriter| {
                    cycle(&mut settings.edit(), field);
                })
                .unwrap();
            let same = *app.world().resource::<GraphicsSettings>() == before;
            assert_eq!(same, field.graphics().is_none(), "{field:?}");
        }
    }
}

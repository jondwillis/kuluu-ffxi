//! Registration of the selected-member panel.

use bevy::prelude::*;

use super::model::{panel_model, PanelFocus, PanelModel, PartyIconDisplay};
use super::view::{self, SelectedPartyIconsName, SelectedPartyIconsPanel, SelectedPartyIconsRow};
use crate::hud::party_frame::PartyFrameSet;
use crate::hud::status_ribbon::{StatusIconCache, StatusIconDatRoot};
use crate::hud::ChatTools;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::input_mode::InputMode;

/// Ordering label for the panel update.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelectedPartyIconsSet;

/// Owns the lower-left panel of the held party member and its
/// [`PartyIconDisplay`] switch, which the options menu writes when it is there.
pub struct SelectedPartyIconsPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl SelectedPartyIconsPlugin {
    /// `schedule` must be the one that runs `spawn_bottom_left_stack`; the
    /// panel joins its tool row.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for SelectedPartyIconsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartyIconDisplay>()
            .init_resource::<PanelFocus>()
            .init_resource::<StatusIconCache>()
            .init_resource::<StatusIconDatRoot>()
            .init_resource::<Target>()
            .add_systems(
                self.spawn_schedule,
                spawn_selected_party_icons.after(crate::hud::spawn_bottom_left_stack),
            )
            .add_systems(
                Update,
                update_selected_party_icons
                    .after(PartyFrameSet)
                    .in_set(SelectedPartyIconsSet),
            );
    }
}

fn spawn_selected_party_icons(mut commands: Commands, tools: Query<Entity, With<ChatTools>>) {
    for row in &tools {
        commands.entity(row).with_children(view::spawn_panel);
    }
}

fn update_selected_party_icons(
    mut commands: Commands,
    display: Res<PartyIconDisplay>,
    mode: Option<Res<InputMode>>,
    focus: Res<PanelFocus>,
    target: Res<Target>,
    scene: Option<Res<SceneState>>,
    mut panels: Query<&mut Node, With<SelectedPartyIconsPanel>>,
    mut names: Query<&mut Text, With<SelectedPartyIconsName>>,
    rows: Query<Entity, With<SelectedPartyIconsRow>>,
    new_rows: Query<(), Added<SelectedPartyIconsRow>>,
    mut icons: ResMut<StatusIconCache>,
    dat_root: Res<StatusIconDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut drawn: Local<Option<PanelModel>>,
) {
    let model = scene.and_then(|scene| {
        panel_model(
            *display,
            mode.as_deref(),
            *focus,
            target.id,
            &scene.snapshot,
        )
    });
    let redraw = *drawn != model || dat_root.is_changed() || !new_rows.is_empty();
    for mut panel in &mut panels {
        view::show(
            &mut commands,
            model.as_ref(),
            redraw,
            &mut panel,
            &mut names,
            &rows,
            &mut icons,
            &dat_root,
            &mut images,
        );
    }
    if *drawn != model {
        *drawn = model;
    }
}

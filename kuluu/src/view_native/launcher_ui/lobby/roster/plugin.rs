use bevy::prelude::*;
use kuluu_render::audio::AudioSet;

use super::super::LobbyInputSet;
use super::input::roster_keys_system;
use super::view::{
    despawn_roster_after_delete, despawn_roster_after_prompt, despawn_roster_unless_prompting,
    redraw_roster_counts_system, redraw_roster_help_system, redraw_roster_info_system,
    redraw_roster_names_system, redraw_roster_slots_system, spawn_roster,
};
use crate::view_native::launcher_ui::char_list::DeleteReturn;
use crate::view_native::launcher_ui::composition::{provide_step, LauncherStep};
use crate::view_native::launcher_ui::LauncherState;

/// The reference character roster in `LauncherState::CharList`: the info
/// block, the 16-slot grid, the count lines and the Settings Management
/// Options. It holds `CharCursor` while open, which switches the backdrop to
/// the roster scene and tells Settings Management which character to use.
pub(crate) struct CharacterRosterPlugin;

impl Plugin for CharacterRosterPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::CharacterList);
        app.add_systems(OnEnter(LauncherState::CharList), spawn_roster)
            .add_systems(
                OnExit(LauncherState::CharList),
                despawn_roster_unless_prompting,
            )
            .add_systems(
                OnExit(LauncherState::CharDeleteConfirm),
                despawn_roster_after_prompt,
            )
            .add_systems(
                OnExit(LauncherState::SettingsSlots),
                despawn_roster_after_prompt,
            )
            .add_systems(
                OnExit(LauncherState::SettingsConfirm),
                despawn_roster_after_prompt,
            )
            .add_systems(
                OnExit(LauncherState::SettingsNotice),
                despawn_roster_after_prompt,
            )
            .add_systems(
                OnExit(LauncherState::CharDeleteInFlight),
                despawn_roster_after_delete,
            )
            .add_systems(
                OnExit(LauncherState::AuthInFlight),
                despawn_roster_after_delete,
            )
            .add_systems(
                OnExit(LauncherState::LobbyNotice),
                despawn_roster_after_delete,
            )
            .add_systems(
                Update,
                roster_keys_system
                    .in_set(LobbyInputSet::Screen)
                    .before(AudioSet::Play)
                    .run_if(in_state(LauncherState::CharList)),
            )
            .add_systems(
                Update,
                (
                    redraw_roster_help_system,
                    redraw_roster_slots_system,
                    redraw_roster_info_system,
                    redraw_roster_names_system,
                    redraw_roster_counts_system,
                )
                    .after(LobbyInputSet::Prompt)
                    .run_if(roster_redraws),
            );
    }
}

/// The roster redraws on its own screen and behind a deletion's notice.
fn roster_redraws(
    state: Option<Res<State<LauncherState>>>,
    deleting: Option<Res<DeleteReturn>>,
) -> bool {
    state.is_some_and(|state| match state.get() {
        LauncherState::CharList => true,
        LauncherState::LobbyNotice => deleting.is_some(),
        _ => false,
    })
}

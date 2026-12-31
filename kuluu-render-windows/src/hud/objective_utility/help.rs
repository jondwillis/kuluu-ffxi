use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::menu_text::{MenuTextTable, OBJECTIVE_DESCRIPTION_BASE, OBJECTIVE_HELP_FILE_ID};
use ffxi_dat::DatRoot;

use crate::hud::death_prompt::DeathPromptHelp;
use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::macro_bar::MacroBarHelp;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// How long the objective line stays away after another owner of the strip has gone: 90 sixtieths
/// of a second with the strip free, then 90 frames at the reference's 30 a second
/// (docs/charts/hud-animation-timing.md#objective-line-return).
const RETURN_SECS: f32 = 90.0 / 60.0 + 90.0 / 30.0;

/// The objective title and description for the top Help strip, resolved from
/// the install's objective table. The strip shows it when no other world
/// line does.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct ObjectiveHelpText(pub Option<(String, String)>);

/// The wait before the objective line comes back to a strip that something else used.
#[derive(Resource, Default, Debug)]
pub struct ObjectiveHelpReturn {
    seconds_left: f32,
}

impl ObjectiveHelpReturn {
    /// `taken` is whether another owner holds the strip. A new line does not wait for its turn.
    fn step(&mut self, taken: bool, new_line: bool, dt: f32) {
        self.seconds_left = if taken {
            RETURN_SECS
        } else if new_line {
            0.0
        } else {
            (self.seconds_left - dt).max(0.0)
        };
    }

    pub fn ready(&self) -> bool {
        self.seconds_left <= 0.0
    }
}

/// The open objective table and the root it came from.
#[derive(Resource, Default)]
pub(super) struct ObjectiveHelpTable {
    root: Option<Arc<DatRoot>>,
    table: Option<MenuTextTable>,
}

pub(super) fn update_help(
    state: Option<Res<SceneState>>,
    root: Option<Res<ItemDatRoot>>,
    mut table: ResMut<ObjectiveHelpTable>,
    mut text: ResMut<ObjectiveHelpText>,
) {
    let root = root.and_then(|root| root.0.clone());
    let same_root = match (&root, &table.root) {
        (Some(now), Some(open)) => Arc::ptr_eq(now, open),
        (None, None) => true,
        _ => false,
    };
    if !same_root {
        table.table = root
            .as_deref()
            .map(|root| MenuTextTable::open_from_root(root, OBJECTIVE_HELP_FILE_ID));
        table.root = root;
    }
    let help = state.and_then(|state| state.snapshot.objective.help);
    let resolved = help.and_then(|help| {
        let table = table.table.as_ref()?;
        let title = table.get(help.title)?;
        let description = table.get(help.description.checked_add(OBJECTIVE_DESCRIPTION_BASE)?)?;
        Some((title.to_owned(), description.to_owned()))
    });
    if text.0 != resolved {
        text.0 = resolved;
    }
}

/// Starts the wait again while a window, an event, the K.O. prompt or the macro bar can use the
/// strip.
pub(super) fn wait_for_the_strip(
    time: Res<Time<Real>>,
    mode: Option<Res<InputMode>>,
    event: Option<Res<CutsceneMode>>,
    death: Option<Res<DeathPromptHelp>>,
    macro_bar: Option<Res<MacroBarHelp>>,
    text: Res<ObjectiveHelpText>,
    mut wait: ResMut<ObjectiveHelpReturn>,
) {
    let taken = mode.is_some_and(|mode| !matches!(*mode, InputMode::World | InputMode::Chat(_)))
        || event.is_some_and(|event| event.active)
        || death.is_some_and(|death| *death != DeathPromptHelp::Inactive)
        || macro_bar.is_some_and(|help| help.0.is_some());
    wait.step(taken, text.is_changed(), time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_waits_after_the_strip_was_used_at_every_frame_rate() {
        for rate in [15.0, 30.0, 60.0] {
            let dt = 1.0 / rate;
            let mut wait = ObjectiveHelpReturn::default();
            assert!(wait.ready(), "a first line shows at once");
            wait.step(true, false, dt);
            let mut waited = 0.0;
            while !wait.ready() {
                wait.step(false, false, dt);
                waited += dt;
            }
            assert!((waited - RETURN_SECS).abs() <= dt * 1.5, "{rate} fps");
        }
    }

    #[test]
    fn a_new_line_shows_at_once_on_a_free_strip_only() {
        let mut wait = ObjectiveHelpReturn::default();
        wait.step(true, true, 0.1);
        assert!(!wait.ready());
        wait.step(false, true, 0.1);
        assert!(wait.ready());
    }
}

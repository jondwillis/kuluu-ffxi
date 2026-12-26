//! Which open screen is asking its Remove All question.

use super::HelpSources;
use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

pub(super) fn open(stack: &MenuStack, sources: &HelpSources) -> bool {
    match stack.active_level().map(|level| level.kind) {
        Some(MenuKind::Automaton) => sources
            .automaton_screen
            .as_ref()
            .is_some_and(|screen| screen.0.prompt.is_some()),
        Some(MenuKind::BlueSpells) => sources.blue_spells.as_ref().is_some_and(|view| {
            view.0
                .as_ref()
                .is_some_and(|view| view.cursor.prompt.is_some())
        }),
        _ => false,
    }
}

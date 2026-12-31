//! The window key of the Faculties window, and the order it starts: the instinct is picked before
//! its slot. The rules are in docs/charts/ui-menus-window-key-panes.md, "Monster instincts".
//!
//! The list level without a chosen slot is the same menu level as the list of a slot.
//! [`InstinctOrder`] tells the two apart. [`super::monstrosity_edit::MonstrosityEditPlugin`]
//! installs this module.

use super::monstrosity_edit::{cost_limit, InstinctData, MonsterEdit, FERETORY_ZONE};
use super::monstrosity_filter::{takes_keys, InstinctFilter};
use super::monstrosity_menu::{FACULTIES_GRID_PAGE, FACULTIES_PAGE};
use super::window_cues::LevelCues;
use super::*;
use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
use kuluu_snapshot::SceneSnapshot;

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InstinctOrder {
    /// The window key opened the list, so no slot waits.
    pub instinct_first: bool,
    /// The instinct that waits for its slot.
    pub waiting: Option<u16>,
}

const fn faculties(page: MenuPageId) -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::Customization,
        page,
    }
}

const GRID: MenuKind = faculties(FACULTIES_GRID_PAGE);
const LIST: MenuKind = faculties(FACULTIES_PAGE);

/// Whether the list on top was opened from the grid that is under it.
fn list_on_grid(stack: &MenuStack) -> bool {
    matches!(
        stack.levels.as_slice(),
        [.., grid, list] if grid.kind == GRID && list.kind == LIST
    )
}

pub(super) fn build(app: &mut App) {
    use crate::view_native::{input::handle_input_system, AppPhase};
    app.init_resource::<InstinctOrder>()
        .init_resource::<WorldKeyClaims>()
        .add_systems(
            Update,
            (follow_grid, order_keys)
                .chain()
                .after(handle_input_system)
                .before(super::text_input_system)
                .before(super::mouse_nav_dispatch_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset);
}

fn reset(mut order: ResMut<InstinctOrder>) {
    order.set_if_neq(InstinctOrder::default());
}

/// Nothing waits once the grid is closed. A list that closed another way leaves the order too.
fn follow_grid(mode: Res<InputMode>, mut order: ResMut<InstinctOrder>) {
    let level = |kind| {
        matches!(&*mode, InputMode::Menu(stack)
            if stack.levels.iter().any(|level| level.kind == kind))
    };
    order.set_if_neq(InstinctOrder {
        instinct_first: order.instinct_first && level(GRID) && level(LIST),
        waiting: order.waiting.filter(|_| level(GRID)),
    });
}

/// What the keys read besides the menu.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct FacultiesData<'w> {
    scene: Option<Res<'w, SceneState>>,
    data: Res<'w, InstinctData>,
    edit: ResMut<'w, MonsterEdit>,
    filter: Res<'w, InstinctFilter>,
}

pub(super) fn order_keys(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut faculties: FacultiesData,
    mut mode: ResMut<InputMode>,
    mut order: ResMut<InstinctOrder>,
    mut claims: ResMut<WorldKeyClaims>,
    mut cues: LevelCues,
) {
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| event.state == ButtonState::Pressed)
        .map(|event| event.logical_key.clone())
        .collect();
    let Some(scene) = faculties.scene.as_deref() else {
        return;
    };
    for key in keys {
        let InputMode::Menu(stack) = &*mode else {
            return;
        };
        let on_grid = stack.current().is_some_and(|level| level.kind == GRID);
        let slot = stack.current().map(|level| level.cursor);
        if takes_keys(&faculties.filter, stack) || !(on_grid || list_on_grid(stack)) {
            continue;
        }
        if bindings.matches_logical(Action::SelectActiveWindow, &key) {
            switch(&mut mode, &mut order, on_grid);
            cues.report([MenuCue::Switch]);
            claims.claim(&key);
        } else if on_grid && bindings.matches_logical(Action::NavConfirm, &key) {
            let (Some(slot), Some(waiting)) = (slot, order.waiting.take()) else {
                continue;
            };
            let edit = &mut *faculties.edit;
            if !place(edit, &scene.snapshot, &faculties.data, slot, waiting) {
                cues.report([MenuCue::Refuse]);
            }
            claims.claim(&key);
        }
    }
}

/// Gives the keys to the other pane. The way back drops what waits; the way to the list keeps it.
fn switch(mode: &mut InputMode, order: &mut InstinctOrder, on_grid: bool) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    if on_grid {
        stack.push(LIST);
        order.instinct_first = true;
    } else {
        stack.pop();
        *order = InstinctOrder::default();
    }
}

/// Puts the waiting instinct in `slot`. False when the choice is refused.
fn place(
    edit: &mut MonsterEdit,
    snapshot: &SceneSnapshot,
    data: &InstinctData,
    slot: usize,
    instinct: u16,
) -> bool {
    let Some(roster) = snapshot
        .monster_roster
        .as_ref()
        .filter(|_| snapshot.zone_id == Some(FERETORY_ZONE))
    else {
        return false;
    };
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    edit.choose_instinct(
        instinct,
        Some(slot),
        &roster.instincts,
        cost_limit(level, roster.tier),
        |value| data.cost(value),
    )
}

/// Makes `instinct` wait for its slot and gives the keys to the grid. The grid cursor goes to the
/// slot that holds the instinct already.
pub(super) fn hold(
    mode: &mut InputMode,
    order: &mut InstinctOrder,
    instinct: u16,
    effective: &[u16],
) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    stack.pop();
    *order = InstinctOrder {
        instinct_first: false,
        waiting: Some(instinct),
    };
    let holder = effective.iter().position(|&held| held == instinct);
    if let (Some(slot), Some(level)) = (holder, stack.current_mut()) {
        level.cursor = slot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack_of(kinds: &[MenuKind]) -> InputMode {
        let mut stack = MenuStack::direct(faculties(MenuPageId::ROOT));
        for &kind in kinds {
            stack.push(kind);
        }
        InputMode::Menu(stack)
    }

    fn top(mode: &InputMode) -> (MenuKind, usize) {
        let InputMode::Menu(stack) = mode else {
            panic!("menu");
        };
        let level = stack.current().unwrap();
        (level.kind, level.cursor)
    }

    #[test]
    fn the_window_key_opens_the_list_without_a_slot_and_the_way_back_drops_the_wait() {
        let mut mode = stack_of(&[GRID]);
        let mut order = InstinctOrder {
            waiting: Some(3),
            ..Default::default()
        };
        switch(&mut mode, &mut order, true);
        assert_eq!(top(&mode).0, LIST);
        assert_eq!((order.instinct_first, order.waiting), (true, Some(3)));
        switch(&mut mode, &mut order, false);
        assert_eq!(top(&mode).0, GRID);
        assert_eq!(order, InstinctOrder::default());
    }

    #[test]
    fn a_held_instinct_takes_the_grid_to_the_slot_that_has_it() {
        let mut mode = stack_of(&[GRID, LIST]);
        let mut order = InstinctOrder {
            instinct_first: true,
            waiting: None,
        };
        hold(&mut mode, &mut order, 4, &[0, 3, 4]);
        assert_eq!(top(&mode), (GRID, 2));
        assert_eq!((order.instinct_first, order.waiting), (false, Some(4)));
        let mut mode = stack_of(&[GRID, LIST]);
        hold(&mut mode, &mut order, 9, &[0, 3, 4]);
        assert_eq!(top(&mode), (GRID, 0));
    }

    #[test]
    fn a_waiting_instinct_is_placed_only_in_the_feretory() {
        let mut snapshot = SceneSnapshot {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            zone_id: Some(FERETORY_ZONE),
            monster_roster: Some(kuluu_snapshot::MonsterRoster::default()),
            ..Default::default()
        };
        let data = InstinctData {
            records: vec![ffxi_dat::instinct::Instinct {
                value: 3,
                name: String::new(),
                log_name: String::new(),
                description: String::new(),
                cost: 2,
            }],
            ..Default::default()
        };
        let mut edit = MonsterEdit::default();
        assert!(place(&mut edit, &snapshot, &data, 5, 3));
        let stored = [0; ffxi_proto::monstrosity::INSTINCT_SLOTS];
        assert_eq!(edit.effective(&stored)[5], 3);
        assert!(!place(&mut edit, &snapshot, &data, 1, 3), "slot 5 holds it");
        snapshot.zone_id = Some(230);
        assert!(!place(&mut edit, &snapshot, &data, 5, 3));
    }
}

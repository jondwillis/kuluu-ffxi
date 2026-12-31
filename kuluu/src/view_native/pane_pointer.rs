//! The pointer moves the keys to another pane of a window
//! (docs/charts/input-window-pointer.md#windows-with-panes).
//!
//! No press is needed, and any place in the pane counts. This sends the window key, so each
//! window keeps its own rule and sound for the switch. A row of the Items or Equipment window that
//! takes the pointer switches the panes itself.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::emote_list::{EmoteListState, EmoteSort};
use kuluu_render::hud::interaction_lock::InteractionLock;
use kuluu_render::hud::item_detail::ItemMenuFocus;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::hud::macro_editor::{
    edit_window_on_top, editor_on_top, MacroEditDraft, MacroOptionsFocus,
};
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
use kuluu_render::hud::synthesis::{SynthesisPage, SynthesisScreen};
use kuluu_render::hud::trade::TradeState;
use kuluu_render::hud::view_house::{StorageOptionsFocus, StorageView, ViewHouseScreen};
use kuluu_render::hud::window_pane::{pane_holds, MacroControl, WindowPane};
use kuluu_render::input_mode::MenuKind;
use kuluu_render::{Action, Bindings, InputMode, MousePointer};

use super::gamepad_input::{emit_pad_key, PadKeyEvent};

pub struct PanePointerPlugin;

impl Plugin for PanePointerPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>().add_systems(
            PreUpdate,
            (pane_pointer_system, macro_pointer_system)
                .chain()
                .after(PickingSystems::Last)
                .after(kuluu_render::mouse::collect_mouse_system),
        );
    }
}

/// The focus that each window keeps. A window whose plugin is not installed has none.
#[derive(SystemParam)]
struct PaneFocus<'w> {
    mode: Res<'w, InputMode>,
    items: Option<Res<'w, ItemMenuFocus>>,
    storage: Option<Res<'w, ViewHouseScreen>>,
    macros: Option<Res<'w, MacroOptionsFocus>>,
    draft: Option<Res<'w, MacroEditDraft>>,
    emotes: Option<Res<'w, EmoteListState>>,
    trade: Option<Res<'w, TradeState>>,
    synthesis: Option<Res<'w, SynthesisScreen>>,
}

fn waiting_storage_pane(view: &StorageView) -> Option<WindowPane> {
    match view.options {
        None if view.manual.is_none() && view.quantity.is_none() => {
            Some(WindowPane::StorageOptions)
        }
        Some(StorageOptionsFocus::Options(_)) => Some(WindowPane::StorageList),
        _ => None,
    }
}

/// The offer without the keys in a trade with a player. The item list, the gil control and the
/// count keep the keys.
fn waiting_offer(trade: &TradeState) -> Option<WindowPane> {
    if trade.picker.is_some() || trade.selector.is_some() || trade.quantity.is_some() {
        None
    } else if trade.in_partner {
        Some(WindowPane::TradeOffer)
    } else {
        Some(WindowPane::TradePartner)
    }
}

fn waiting_history_pane(screen: &SynthesisScreen) -> Option<WindowPane> {
    match (screen.history_focus, screen.history_options) {
        (None, None) => Some(WindowPane::SynthesisOptions),
        (None, Some(_)) => Some(WindowPane::SynthesisHistory),
        (Some(_), _) => None,
    }
}

impl PaneFocus<'_> {
    /// The pane of the window on top that does not have the keys.
    fn waiting_pane(&self) -> Option<WindowPane> {
        if let Some(trade) = self.trade.as_deref().filter(|trade| trade.open) {
            return trade.player.then(|| waiting_offer(trade)).flatten();
        }
        let InputMode::Menu(stack) = &*self.mode else {
            return None;
        };
        if stack.log_focus.is_some() {
            return None;
        }
        let beside =
            |options: Option<usize>, pane, main| Some(if options.is_some() { main } else { pane });
        let macros = self.macros.as_deref();
        if editor_on_top(&self.mode).is_some() {
            let options = macros?.button;
            return beside(options, WindowPane::MacroGridOptions, WindowPane::MacroGrid);
        }
        if edit_window_on_top(&self.mode).is_some() {
            if self.draft.as_deref()?.editing.is_some() {
                return None;
            }
            let options = macros?.line;
            return beside(
                options,
                WindowPane::MacroLineOptions,
                WindowPane::MacroLines,
            );
        }
        match stack.current()?.kind {
            MenuKind::Items | MenuKind::TreasurePool => match self.items.as_deref()? {
                ItemMenuFocus::List => Some(WindowPane::ItemOptions),
                ItemMenuFocus::Sort(_) | ItemMenuFocus::PoolDone => Some(WindowPane::ItemList),
                ItemMenuFocus::SortConfirm { .. } | ItemMenuFocus::Move { .. } => None,
            },
            MenuKind::EmoteList => match self.emotes.as_deref()?.sort {
                EmoteSort::Browse => Some(WindowPane::EmoteOptions),
                EmoteSort::Option => Some(WindowPane::EmoteList),
                EmoteSort::Source | EmoteSort::Destination(_) => None,
            },
            MenuKind::Equipment if stack.equipment_pending_item.is_none() => {
                Some(WindowPane::EquipmentItems)
            }
            MenuKind::EquipInventory => Some(WindowPane::EquipmentGrid),
            // These windows are drawn anew with a mark on the pane that waits.
            MenuKind::BlueSpells
            | MenuKind::Automaton
            | MenuKind::Provided {
                route: MenuRoute::Magic | MenuRoute::Abilities | MenuRoute::TrustAscension,
                ..
            } => Some(WindowPane::Waiting),
            MenuKind::Provided {
                route: MenuRoute::ViewHouse,
                page: MenuPageId::ROOT,
            } => self
                .storage
                .as_deref()
                .and_then(|screen| screen.active.as_ref())
                .and_then(waiting_storage_pane),
            kind if SynthesisPage::of(kind) == Some(SynthesisPage::History) => {
                waiting_history_pane(self.synthesis.as_deref()?)
            }
            _ => None,
        }
    }
}

/// The panes on screen and the controls that the pointer can be on.
#[derive(SystemParam)]
struct PaneNodes<'w, 's> {
    panes: Query<
        'w,
        's,
        (
            &'static WindowPane,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static InheritedVisibility,
        ),
    >,
    controls: Query<'w, 's, &'static Hovered>,
}

/// Sends the window key once for each entry into a pane without the keys. A pointer at rest
/// leaves the keys where another key put them.
fn pane_pointer_system(
    pointer: Res<MousePointer>,
    focus: PaneFocus,
    nodes: PaneNodes,
    lock: Option<Res<InteractionLock>>,
    bars: Option<Res<ScrollGripDrag>>,
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut last_place: Local<Option<Vec2>>,
    mut answered: Local<Option<WindowPane>>,
    mut writer: MessageWriter<PadKeyEvent>,
) {
    let moved = std::mem::replace(&mut *last_place, pointer.cursor_pos) != pointer.cursor_pos;
    let entered = focus
        .waiting_pane()
        .zip(pointer.cursor_pos)
        .filter(|(waiting, at)| {
            nodes.panes.iter().any(|(pane, node, place, visible)| {
                pane == waiting && pane_holds(*at, node, place, visible)
            })
        })
        .map(|(waiting, _)| waiting);
    let Some(pane) = entered else {
        *answered = None;
        return;
    };
    let busy = lock.is_some_and(|lock| lock.locked)
        || pointer.right_dragged
        || bars.is_some_and(|bars| bars.bar_has_press());
    let own_row = matches!(
        pane,
        WindowPane::ItemList
            | WindowPane::ItemOptions
            | WindowPane::EquipmentGrid
            | WindowPane::EquipmentItems
    ) && nodes.controls.iter().any(|hovered| hovered.0);
    if !moved || busy || own_row || *answered == Some(pane) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    *answered = Some(pane);
    emit_pad_key(&mut writer, window, &bindings, Action::SelectActiveWindow);
}

/// The keys of the macro windows by the pointer: a moving pointer takes the cursor of the pane
/// that has the keys, and a release on its control is Enter
/// (docs/charts/input-window-pointer.md#config-sliders-and-macro-windows).
fn macro_pointer_system(
    pointer: Res<MousePointer>,
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    controls: Query<(&MacroControl, &Hovered)>,
    draft: Option<Res<MacroEditDraft>>,
    focus: Option<ResMut<MacroOptionsFocus>>,
    mut mode: ResMut<InputMode>,
    mut last_place: Local<Option<Vec2>>,
    mut was_down: Local<bool>,
    cues: Option<ResMut<Messages<MenuCue>>>,
    mut writer: MessageWriter<PadKeyEvent>,
) {
    let moved = std::mem::replace(&mut *last_place, pointer.cursor_pos) != pointer.cursor_pos;
    let released = std::mem::replace(&mut *was_down, pointer.left) && !pointer.left;
    if !moved && !released {
        return;
    }
    let hovered = controls.iter().find(|(_, hovered)| hovered.0);
    let (Some((control, _)), Some(mut focus)) = (hovered, focus) else {
        return;
    };
    let on_grid = editor_on_top(&mode).is_some();
    let on_lines =
        edit_window_on_top(&mode).is_some() && draft.is_none_or(|draft| draft.editing.is_none());
    let level_cursor = match *control {
        MacroControl::Button(slot) if on_grid && focus.button.is_none() => Some(slot),
        MacroControl::Field(field) if on_lines && focus.line.is_none() => Some(field),
        MacroControl::ButtonOption(_) if on_grid && focus.button.is_some() => None,
        MacroControl::LineOption(_) if on_lines && focus.line.is_some() => None,
        _ => return,
    };
    if let Some(cursor) = level_cursor {
        let there = matches!(&*mode, InputMode::Menu(stack)
            if stack.current().is_some_and(|level| level.cursor == cursor));
        if !there {
            let level = match &mut *mode {
                InputMode::Menu(stack) => stack.current_mut(),
                _ => None,
            };
            if let Some(level) = level {
                level.cursor = cursor;
            }
        }
    } else {
        let next = match *control {
            MacroControl::ButtonOption(row) => (Some(row), focus.line),
            MacroControl::LineOption(row) => (focus.button, Some(row)),
            _ => return,
        };
        if next != (focus.button, focus.line) {
            (focus.button, focus.line) = next;
            // The menu cues do not see the cursor of an Options box.
            if let Some(mut cues) = cues {
                cues.write(MenuCue::Move);
            }
        }
    }
    if let (true, Ok(window)) = (released, windows.single()) {
        emit_pad_key(&mut writer, window, &bindings, Action::NavConfirm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::MenuStack;

    const LIST: Vec2 = Vec2::new(50.0, 50.0);
    const OPTIONS: Vec2 = Vec2::new(250.0, 50.0);

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<PadKeyEvent>()
            .init_resource::<MousePointer>()
            .init_resource::<Bindings>()
            .init_resource::<EmoteListState>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::EmoteList)))
            .add_systems(Update, pane_pointer_system);
        app.world_mut().spawn(PrimaryWindow);
        for (pane, at) in [
            (WindowPane::EmoteList, LIST),
            (WindowPane::EmoteOptions, OPTIONS),
        ] {
            app.world_mut().spawn((
                pane,
                ComputedNode {
                    size: Vec2::splat(100.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
                UiGlobalTransform::from(bevy::math::Affine2::from_translation(at)),
                InheritedVisibility::VISIBLE,
            ));
        }
        app
    }

    fn keys_at(app: &mut App, at: Vec2) -> usize {
        app.world_mut().resource_mut::<MousePointer>().cursor_pos = Some(at);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .count()
    }

    fn sort(app: &mut App, sort: EmoteSort) {
        app.world_mut().resource_mut::<EmoteListState>().sort = sort;
    }

    #[test]
    fn the_pane_without_the_keys_gets_one_window_key_for_each_entry() {
        let mut app = app();
        assert_eq!(keys_at(&mut app, LIST), 0);
        assert_eq!(keys_at(&mut app, OPTIONS), 1);
        // The window refused the key: the pointer that stays does not ask again.
        assert_eq!(keys_at(&mut app, OPTIONS + Vec2::X), 0);
        sort(&mut app, EmoteSort::Option);
        assert_eq!(keys_at(&mut app, OPTIONS), 0);
        assert_eq!(keys_at(&mut app, LIST), 1);
    }

    #[test]
    fn a_pointer_at_rest_and_a_move_of_an_emote_switch_nothing() {
        let mut app = app();
        assert_eq!(keys_at(&mut app, LIST), 0);
        sort(&mut app, EmoteSort::Option);
        assert_eq!(keys_at(&mut app, LIST), 0);
        sort(&mut app, EmoteSort::Source);
        assert_eq!(keys_at(&mut app, LIST + Vec2::X), 0);
        assert_eq!(keys_at(&mut app, OPTIONS), 0);
    }

    #[test]
    fn a_menu_over_a_window_with_a_waiting_pane_gets_no_window_key() {
        let mut app = app();
        app.world_mut().spawn((
            WindowPane::Waiting,
            ComputedNode {
                size: Vec2::splat(100.0),
                inverse_scale_factor: 1.0,
                ..default()
            },
            UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                50.0, 250.0,
            ))),
            InheritedVisibility::VISIBLE,
        ));
        let mut over = |kind, x| {
            app.insert_resource(InputMode::Menu(MenuStack::direct(kind)));
            keys_at(&mut app, Vec2::new(x, 250.0))
        };
        assert_eq!(over(MenuKind::Macros, 50.0), 0);
        assert_eq!(over(MenuKind::BlueSpells, 51.0), 1);
    }

    #[test]
    fn the_pointer_takes_the_macro_cursor_and_a_release_is_enter() {
        let mut app = App::new();
        app.add_message::<PadKeyEvent>()
            .init_resource::<MousePointer>()
            .init_resource::<Bindings>()
            .init_resource::<MacroOptionsFocus>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::MacroEditor {
                book: 0,
                set: 0,
            })))
            .add_systems(Update, macro_pointer_system);
        app.world_mut().spawn(PrimaryWindow);
        app.world_mut()
            .spawn((MacroControl::Button(12), Hovered(true)));
        assert_eq!(keys_at(&mut app, LIST), 0);
        let cursor = editor_on_top(app.world().resource::<InputMode>()).map(|top| top.2);
        assert_eq!(cursor, Some(12));
        for (left, keys) in [(true, 0), (false, 1)] {
            app.world_mut().resource_mut::<MousePointer>().left = left;
            assert_eq!(keys_at(&mut app, LIST), keys);
        }
    }

    #[test]
    fn an_event_that_locks_the_player_turns_the_switch_off() {
        let mut app = app();
        app.insert_resource(InteractionLock {
            locked: true,
            ..default()
        });
        assert_eq!(keys_at(&mut app, OPTIONS), 0);
    }
}

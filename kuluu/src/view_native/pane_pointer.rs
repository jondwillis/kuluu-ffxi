//! The pointer moves the keys to another pane of a window
//! (docs/charts/input-window-pointer.md#windows-with-panes).
//!
//! No press is needed, and any place in the pane counts. This sends the window key, so each
//! window keeps its own rule and sound for the switch. A row of the Items window that takes the
//! pointer switches the panes itself.

use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use kuluu_render::hud::emote_list::{EmoteListState, EmoteSort};
use kuluu_render::hud::interaction_lock::InteractionLock;
use kuluu_render::hud::item_detail::ItemMenuFocus;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::hud::macro_editor::{
    edit_window_on_top, editor_on_top, MacroEditDraft, MacroOptionsFocus,
};
use kuluu_render::hud::view_house::{StorageOptionsFocus, StorageView, ViewHouseScreen};
use kuluu_render::hud::window_pane::{pane_holds, WindowPane};
use kuluu_render::input_mode::MenuKind;
use kuluu_render::{Action, Bindings, InputMode, MousePointer};

use super::gamepad_input::{emit_pad_key, PadKeyEvent};

pub struct PanePointerPlugin;

impl Plugin for PanePointerPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>().add_systems(
            PreUpdate,
            pane_pointer_system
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

impl PaneFocus<'_> {
    /// The pane of the window on top that does not have the keys.
    fn waiting_pane(&self) -> Option<WindowPane> {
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
            MenuKind::Items => match self.items.as_deref()? {
                ItemMenuFocus::List => Some(WindowPane::ItemOptions),
                ItemMenuFocus::Sort(_) | ItemMenuFocus::PoolDone => Some(WindowPane::ItemList),
                ItemMenuFocus::SortConfirm { .. } | ItemMenuFocus::Move { .. } => None,
            },
            MenuKind::EmoteList => match self.emotes.as_deref()?.sort {
                EmoteSort::Browse => Some(WindowPane::EmoteOptions),
                EmoteSort::Option => Some(WindowPane::EmoteList),
                EmoteSort::Source | EmoteSort::Destination(_) => None,
            },
            _ => self
                .storage
                .as_deref()
                .and_then(|screen| screen.active.as_ref())
                .map_or(Some(WindowPane::Waiting), waiting_storage_pane),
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
    let own_row = matches!(pane, WindowPane::ItemList | WindowPane::ItemOptions)
        && nodes.controls.iter().any(|hovered| hovered.0);
    if !moved || busy || own_row || *answered == Some(pane) {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    *answered = Some(pane);
    emit_pad_key(&mut writer, window, &bindings, Action::SelectActiveWindow);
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
    fn an_event_that_locks_the_player_turns_the_switch_off() {
        let mut app = app();
        app.insert_resource(InteractionLock {
            locked: true,
            ..default()
        });
        assert_eq!(keys_at(&mut app, OPTIONS), 0);
    }
}

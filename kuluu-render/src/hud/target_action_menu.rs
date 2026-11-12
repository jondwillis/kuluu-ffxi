use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::hud::action_model::{ActionEntry, ActionEntryKind};
use crate::hud::overlay::ActiveOverlay;
use crate::hud::quick_commands::{PaneView, RowView};
use crate::input_mode::{InputMode, SubAction};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetActionPointerSet;

const MAX_ROWS: usize = 7;

/// First list index the pane shows. The row entities are spawned once and fixed at `MAX_ROWS`,
/// so a longer list — a BST/THF's job abilities plus the pet commands a charmed pet adds —
/// has to scroll or its tail is unreachable. Keeps the cursor centred once the list outgrows
/// the pane, matching `hud::menu::resolve_viewport`.
fn viewport_start(total: usize, cursor: usize) -> usize {
    if total <= MAX_ROWS {
        return 0;
    }
    cursor.saturating_sub(MAX_ROWS / 2).min(total - MAX_ROWS)
}

#[derive(Component)]
pub struct TargetActionMenu;

#[derive(Component)]
pub struct TargetActionRow {
    pub slot: usize,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct TargetActionActivated {
    pub slot: usize,
}

pub fn entries_for_mode(mode: &InputMode, overlay: &ActiveOverlay) -> Option<Vec<ActionEntry>> {
    match mode {
        InputMode::TargetAction(state) => Some(overlay.0.resolve_target_actions(&state.ctx)),
        _ => None,
    }
}

pub fn entry_count(mode: &InputMode, overlay: &ActiveOverlay) -> usize {
    // The Dismount confirm replaces the rows with its two Yes/No slots, so the
    // mouse hit-test limits to those while it holds.
    if let InputMode::TargetAction(state) = mode {
        if state.dismount_confirm {
            return 2;
        }
    }
    entries_for_mode(mode, overlay)
        .map(|e| e.len())
        .unwrap_or(0)
}

fn breadcrumb_text(sub: Option<SubAction>) -> Option<String> {
    sub.map(|frame| match frame {
        SubAction::MagicCategory(cat) => format!("Magic / {}", cat.label()),
        SubAction::AbilitiesGroup(group) => format!("Abilities / {}", group.label()),
        SubAction::Items => "Items".to_string(),
        SubAction::ChatCompose => "Chat".to_string(),
    })
    .map(|s| format!("» {s}"))
}

/// Closes a mounted Commands list when the server ends the mount. Other
/// systems order themselves against this one.
pub fn update_target_action_menu(mut mode: ResMut<InputMode>, scene: Res<crate::snapshot::SceneState>) {
    if matches!(&*mode, InputMode::TargetAction(state) if state.ctx.modern_mount)
        && scene.snapshot.self_mount.is_none()
    {
        *mode = InputMode::World;
    }
}

fn plain_row(label: impl Into<String>, enabled: bool) -> RowView {
    RowView {
        label: label.into(),
        enabled,
        ..default()
    }
}

/// The target list as the quick Commands panel draws it: the entries for the
/// context, an open ability group, or the Dismount confirmation. At most
/// [`MAX_ROWS`] rows show; a longer list follows its cursor.
pub(super) fn pane(
    mode: &InputMode,
    overlay: &ActiveOverlay,
    scene: &crate::snapshot::SceneState,
) -> Option<PaneView> {
    let InputMode::TargetAction(state) = mode else {
        return None;
    };
    let sub = state.sub.as_ref().and_then(|s| s.current());
    if state.dismount_confirm && sub.is_none() {
        return Some(PaneView {
            header: Some("Dismount".into()),
            rows: vec![plain_row("Yes", true), plain_row("No", true)],
            cursor: state.cursor % 2,
            focused: true,
        });
    }
    if let Some(SubAction::AbilitiesGroup(group)) = sub {
        let rows = crate::hud::menu::ability_group_rows(&scene.snapshot, group);
        let cursor = state.sub.as_ref().map_or(0, |s| s.cursor);
        let start = viewport_start(rows.len(), cursor);
        let now = kuluu_snapshot::recast_now_unix();
        let mut shown: Vec<RowView> = rows
            .iter()
            .skip(start)
            .take(MAX_ROWS)
            .map(|leaf| {
                let recast = crate::hud::menu::action_recast_remaining(
                    &scene.snapshot.ability_recasts,
                    &leaf.action,
                    now,
                );
                RowView {
                    label: leaf.label.clone(),
                    note: recast.map(crate::hud::format_timer),
                    enabled: recast.is_none(),
                    ..default()
                }
            })
            .collect();
        if shown.is_empty() {
            shown.push(plain_row(crate::hud::menu::ability_group_empty_hint(group), false));
        }
        return Some(PaneView {
            header: breadcrumb_text(sub),
            rows: shown,
            cursor: cursor - start,
            focused: !rows.is_empty(),
        });
    }
    let entries = overlay.0.resolve_target_actions(&state.ctx);
    let start = viewport_start(entries.len(), state.cursor);
    Some(PaneView {
        header: breadcrumb_text(sub),
        rows: entries
            .iter()
            .skip(start)
            .take(MAX_ROWS)
            .map(|entry| RowView {
                label: entry.label.clone(),
                note: entry.hint.clone(),
                enabled: entry.enabled && sub.is_none(),
                sideways: matches!(entry.kind, ActionEntryKind::Select { .. }),
                selection: None,
            })
            .collect(),
        cursor: state.cursor.saturating_sub(start),
        focused: sub.is_none(),
    })
}

pub fn target_action_mouse_hover_system(
    mut mode: ResMut<InputMode>,
    overlay: Res<ActiveOverlay>,
    rows: Query<(&Hovered, &TargetActionRow), Changed<Hovered>>,
) {
    let limit = entry_count(&mode, &overlay);
    let InputMode::TargetAction(state) = &mut *mode else {
        return;
    };

    if state.sub.as_ref().and_then(|s| s.current()).is_some() {
        return;
    }
    let start = viewport_start(limit, state.cursor);
    for (interaction, row) in &rows {
        let idx = start + row.slot;
        if interaction.0 && idx < limit && state.cursor != idx {
            state.cursor = idx;
        }
    }
}

pub fn target_action_mouse_click_system(
    mode: Res<InputMode>,
    overlay: Res<ActiveOverlay>,
    rows: Query<&TargetActionRow>,
    mut out: MessageWriter<TargetActionActivated>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &rows, &parents);
    let limit = entry_count(&mode, &overlay);
    let InputMode::TargetAction(state) = &*mode else {
        return;
    };
    if state.sub.as_ref().and_then(|s| s.current()).is_some() {
        return;
    }
    let start = viewport_start(limit, state.cursor);
    for row in pressed_rows {
        let idx = start + row.slot;
        if idx < limit {
            out.write(TargetActionActivated { slot: idx });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::action_model::{
        build_target_action_entries, TargetActionContext, TargetActionId, TargetKindLite,
    };
    use crate::hud::overlay::RETAIL;
    use crate::input_mode::TargetActionState;

    fn pc_ctx(in_range: bool) -> TargetActionContext {
        TargetActionContext {
            has_target: true,
            target_kind: TargetKindLite::Pc,
            in_range,
            trusts_available: false,
            engaged: false,
            usable_items_available: true,
            can_fish: false,
            modern_mount: false,
            chocobo_mount: false,
        }
    }

    #[test]
    fn modern_mount_menu_closes_when_server_mount_disappears() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<ActiveOverlay>()
            .init_resource::<crate::hud::trade::TradeState>()
            .insert_resource(InputMode::TargetAction(TargetActionState::open(
                TargetActionContext {
                    modern_mount: true,
                    ..default()
                },
            )))
            .add_systems(Update, update_target_action_menu);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_mount = Some(kuluu_snapshot::Mount::Other { mount_id: u8::MAX });
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_mount = None;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn closed_mode_yields_no_entries() {
        let overlay = ActiveOverlay(&RETAIL);
        assert!(entries_for_mode(&InputMode::World, &overlay).is_none());
        assert_eq!(entry_count(&InputMode::World, &overlay), 0);
    }

    #[test]
    fn open_mode_yields_contextual_entries() {
        let overlay = ActiveOverlay(&RETAIL);
        let mode = InputMode::TargetAction(TargetActionState::open(pc_ctx(true)));
        let entries = entries_for_mode(&mode, &overlay).expect("menu open");
        assert!(!entries.is_empty());

        assert!(entries
            .iter()
            .any(|e| e.id == TargetActionId::Chat && e.enabled));
    }

    #[test]
    fn out_of_range_pc_disables_chat_with_hint() {
        let overlay = ActiveOverlay(&RETAIL);
        let mode = InputMode::TargetAction(TargetActionState::open(pc_ctx(false)));
        let entries = entries_for_mode(&mode, &overlay).expect("menu open");
        let chat = entries
            .iter()
            .find(|e| e.id == TargetActionId::Chat)
            .expect("chat present");
        assert!(!chat.enabled);
        assert!(chat.hint.is_some());
    }

    fn pane_for(state: TargetActionState) -> PaneView {
        pane(
            &InputMode::TargetAction(state),
            &ActiveOverlay(&RETAIL),
            &crate::snapshot::SceneState::default(),
        )
        .expect("the target list is open")
    }

    #[test]
    fn rows_carry_the_sideways_mark_and_the_hint_apart_from_the_label() {
        let entries = build_target_action_entries(&pc_ctx(false), &RETAIL);
        let view = pane_for(TargetActionState::open(pc_ctx(false)));
        assert_eq!(view.rows.len(), entries.len().min(MAX_ROWS));
        assert!(view.focused);
        let at = entries
            .iter()
            .position(|e| e.id == TargetActionId::Chat)
            .expect("chat present");
        let chat = &view.rows[at];
        assert_eq!(chat.label, "Chat");
        assert!(chat.sideways);
        assert!(!chat.enabled);
        assert_eq!(chat.note.as_deref(), Some("Target out of range."));
        let items = entries
            .iter()
            .position(|e| e.id == TargetActionId::Items)
            .expect("items present");
        assert!(!view.rows[items].sideways);
    }

    #[test]
    fn the_dismount_confirmation_replaces_the_rows() {
        let mut state = TargetActionState::open(TargetActionContext {
            modern_mount: true,
            ..default()
        });
        state.confirm_dismount();
        let view = pane_for(state);
        assert_eq!(view.header.as_deref(), Some("Dismount"));
        let labels: Vec<_> = view.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Yes", "No"]);
        assert_eq!(view.cursor, TargetActionState::DISMOUNT_NO_ROW);
    }

    #[test]
    fn no_pane_outside_the_target_list() {
        assert!(pane(
            &InputMode::World,
            &ActiveOverlay(&RETAIL),
            &crate::snapshot::SceneState::default()
        )
        .is_none());
    }

    #[test]
    fn short_list_never_scrolls() {
        for cursor in 0..MAX_ROWS {
            assert_eq!(viewport_start(MAX_ROWS, cursor), 0);
        }
    }

    #[test]
    fn long_list_keeps_the_cursor_on_screen() {
        // A BST/THF with a charmed pet: more ability rows than the pane has.
        let total = MAX_ROWS + 6;
        for cursor in 0..total {
            let start = viewport_start(total, cursor);
            assert!(
                (start..start + MAX_ROWS).contains(&cursor),
                "cursor {cursor} fell outside the window [{start}, {})",
                start + MAX_ROWS
            );
            assert!(start + MAX_ROWS <= total, "window ran past the list end");
        }
    }

    #[test]
    fn last_row_is_reachable() {
        let total = MAX_ROWS + 6;
        assert_eq!(viewport_start(total, total - 1), total - MAX_ROWS);
    }

    #[test]
    fn breadcrumb_only_for_active_sub_frame() {
        assert!(breadcrumb_text(None).is_none());
        let crumb = breadcrumb_text(Some(SubAction::Items)).expect("crumb");
        assert!(crumb.contains("Items"));
    }
}

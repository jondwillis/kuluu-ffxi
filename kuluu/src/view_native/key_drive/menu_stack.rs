//! The `menu_stack` read-only query and the `menu_cursor_reset` command: the open menu levels with
//! their cursors, and a way to put the top cursor back on row 0 before a paired navigation trial.

use kuluu_render::hud::config_submenu::{
    ColorEditor, ConfigListCursors, ConfigListId, EditorFocus,
};
use kuluu_render::hud::death_prompt::DeathPromptSelection;
use kuluu_render::hud::gm_tell::GmTellQueue;
use kuluu_render::hud::menu::{self, DynamicMenu};
use kuluu_render::input_mode::{InputMode, MenuKind, MenuLevel};
use kuluu_render::ui_font::drawable_text;
use kuluu_render::SceneState;
use kuluu_snapshot::DialogState;

use super::world_input::input_mode_name;
use super::HostControlRequests;

/// The label under a level's cursor. A dynamic list reads one shared live row model, so only the
/// top level can name its row; a lower dynamic level reports `None`.
fn row_label(
    level: &MenuLevel,
    top: bool,
    dynamic: &DynamicMenu,
    dlss_supported: bool,
) -> Option<String> {
    let kind = level.kind;
    if menu::is_dynamic(kind) && !top {
        return None;
    }
    if level.cursor >= menu::entry_count(kind, dynamic, dlss_supported) {
        return None;
    }
    if menu::is_dynamic(kind) || matches!(kind, MenuKind::Provided { .. }) {
        return Some(menu::entry_label(kind, level.cursor, dynamic).to_owned());
    }
    menu::entries_for(kind, dlss_supported, dynamic)
        .get(level.cursor)
        .map(|label| (*label).to_owned())
}

fn level_json(
    depth: usize,
    level: &MenuLevel,
    top: bool,
    dynamic: &DynamicMenu,
    dlss_supported: bool,
) -> serde_json::Value {
    serde_json::json!({
        "depth": depth,
        "kind": format!("{:?}", level.kind),
        "title": menu::menu_title(level.kind),
        "cursor": level.cursor,
        "label": row_label(level, top, dynamic, dlss_supported),
        "length": menu::entry_count(level.kind, dynamic, dlss_supported),
    })
}

/// The Font Colors editor of the top level: the focused control, whether a bar is grabbed, and the
/// working R/G/B levels. `null` when the level is not a Font Colors list or no editor is open.
fn editor_json(top: Option<&MenuLevel>, cursors: Option<&ConfigListCursors>) -> serde_json::Value {
    let (Some(level), Some(cursors)) = (top, cursors) else {
        return serde_json::Value::Null;
    };
    let MenuKind::ConfigList(ConfigListId::FontColors(_)) = level.kind else {
        return serde_json::Value::Null;
    };
    let Some(ColorEditor {
        focus,
        grabbed,
        working,
    }) = cursors.colors.editor
    else {
        return serde_json::Value::Null;
    };
    let focus = match focus {
        EditorFocus::Channel(0) => "R",
        EditorFocus::Channel(1) => "G",
        EditorFocus::Channel(_) => "B",
        EditorFocus::Ok => "OK",
        EditorFocus::Cancel => "Cancel",
    };
    serde_json::json!({ "focus": focus, "grabbed": grabbed, "rgb": working })
}

/// The log window, the full-screen log and the Link menu over it as reference-named levels, so a
/// paired trial can read the same `logwindo`, `fulllog` and `charlnk` titles, rows and lengths the
/// reference windows give.
fn full_log_levels(mode: &InputMode) -> Vec<serde_json::Value> {
    use kuluu_render::hud::link_menu::LINK_ROWS;
    use kuluu_render::hud::log_view::LogViewMode;
    let Some(state) = mode.passive_cursor() else {
        return Vec::new();
    };
    let (kind, title) = match LogViewMode::of(mode) {
        LogViewMode::Normal => return Vec::new(),
        LogViewMode::Expanded => ("LogWindow", "logwindo"),
        LogViewMode::FullScreen => ("FullLog", "fulllog"),
    };
    let mut levels = vec![serde_json::json!({
        "depth": 0, "kind": kind, "title": title, "cursor": 0, "label": null, "length": 1,
    })];
    if let Some(row) = state.link_menu {
        let row = row.min(LINK_ROWS.len() - 1);
        levels.push(serde_json::json!({
            "depth": 1, "kind": "LinkMenu", "title": "charlnk", "cursor": row,
            "label": LINK_ROWS[row].label, "length": LINK_ROWS.len(),
        }));
    }
    if matches!(mode, InputMode::Chat(_)) {
        levels.push(serde_json::json!({
            "depth": levels.len(), "kind": "Inline", "title": "inline", "cursor": 0,
            "label": null, "length": 1,
        }));
    }
    levels
}

/// The event frame that is on screen, as reference-named levels. A waiting message page is the
/// `rem4line` and `rem4li2` message windows, with `inline` above them while the chat line is
/// open. A choice menu is the `query` window level: the row under the cursor, its drawn label
/// and the row slots the window draws at once. Empty when no event frame is open.
fn event_menu_levels(mode: &InputMode, dialog: Option<&DialogState>) -> Vec<serde_json::Value> {
    let (Some(cursor), Some(dialog)) = (mode.dialog_cursor(), dialog) else {
        return Vec::new();
    };
    if dialog.choices.is_empty() {
        let mut levels = vec![
            serde_json::json!({
                "depth": 0, "kind": "EventMessage", "title": "rem4line", "cursor": null,
                "label": null, "length": null,
            }),
            serde_json::json!({
                "depth": 1, "kind": "EventMessage", "title": "rem4li2", "cursor": null,
                "label": null, "length": null,
            }),
        ];
        if matches!(mode, InputMode::Chat(_)) {
            levels.push(serde_json::json!({
                "depth": 2, "kind": "Inline", "title": "inline", "cursor": null,
                "label": null, "length": null,
            }));
        }
        return levels;
    }
    let length = kuluu_render::hud::event_query::visible_rows(dialog);
    let row = (cursor.cursor as usize).min(dialog.choices.len() - 1);
    let label = drawable_text(&dialog.choices[row]).into_owned();
    vec![serde_json::json!({
        "depth": 0, "kind": "EventQuery", "title": "query", "cursor": row,
        "label": label, "length": length,
    })]
}

/// Levels run bottom to top. `top` repeats the last level; `levels` is empty and `top` is null
/// when no menu stack owns input. Bespoke screens that keep their own cursor, such as Map, report
/// the stack level only.
pub(super) fn response(
    mode: Option<&InputMode>,
    dynamic: Option<&DynamicMenu>,
    dlss_supported: bool,
    cursors: Option<&ConfigListCursors>,
    dialog: Option<&DialogState>,
) -> serde_json::Value {
    let (Some(mode), Some(dynamic)) = (mode, dynamic) else {
        return serde_json::json!({
            "query": "menu_stack", "status": "resources_unavailable",
            "input_mode": mode.map(input_mode_name), "levels": [], "top": null,
        });
    };
    let stack = match mode {
        InputMode::Menu(stack) => Some(stack),
        _ => None,
    };
    let log_levels = full_log_levels(mode);
    let dialog_levels = event_menu_levels(mode, dialog);
    let levels: Vec<_> = stack
        .into_iter()
        .flat_map(|stack| {
            let last = stack.levels.len().saturating_sub(1);
            stack
                .levels
                .iter()
                .enumerate()
                .map(move |(depth, level)| (depth, level, depth == last))
        })
        .map(|(depth, level, top)| level_json(depth, level, top, dynamic, dlss_supported))
        .chain(dialog_levels.iter().cloned())
        .chain(log_levels.iter().cloned())
        .collect();
    let editor = editor_json(stack.and_then(|stack| stack.levels.last()), cursors);
    let open = stack.is_some() || !dialog_levels.is_empty() || !log_levels.is_empty();
    serde_json::json!({
        "query": "menu_stack",
        "editor": editor,
        "status": if open { "ok" } else { "no_menu" },
        "source": "ecs_input_mode",
        "input_mode": input_mode_name(mode),
        "top": levels.last().cloned(),
        "levels": levels,
    })
}

/// The reading for the live menu and graphics resources.
pub(super) fn reading(
    mode: Option<&InputMode>,
    controls: &HostControlRequests,
    unity: bool,
    scene: Option<&SceneState>,
) -> serde_json::Value {
    if unity {
        return super::unity_info::reading(mode, controls);
    }
    let dlss_supported = controls
        .graphics
        .as_deref()
        .is_some_and(|graphics| graphics.dlss_supported);
    let mut reading = response(
        mode,
        controls.menu.as_deref(),
        dlss_supported,
        controls.config_cursors.as_deref(),
        scene.and_then(|scene| scene.snapshot.dialog.as_ref()),
    );
    if let Some(level) = gm_tell_level(mode, controls.gm_tell.as_deref()) {
        reading["status"] = "ok".into();
        reading["top"] = level.clone();
        if let Some(levels) = reading["levels"].as_array_mut() {
            levels.push(level);
        }
    }
    push_monster_ko_level(&mut reading, mode, scene, controls.death_prompt.as_deref());
    reading
}

/// The GM tell window as the reference-named `gmtell` level.
fn gm_tell_level(
    mode: Option<&InputMode>,
    queue: Option<&GmTellQueue>,
) -> Option<serde_json::Value> {
    let (Some(InputMode::GmTell(row)), Some(prompt)) = (mode, queue?.front()) else {
        return None;
    };
    Some(serde_json::json!({
        "depth": 0, "kind": "GmTell", "title": "gmtell", "cursor": row,
        "label": prompt.choices.get(*row).map(|choice| drawable_text(choice).into_owned()),
        "length": prompt.choices.len(), "prompt": drawable_text(&prompt.title),
        "queued": queue?.len(),
    }))
}

/// Adds the monipulator's K.O. window, which is drawn in world input, as the
/// reference's `mp_dead` level under its "K.O." title.
fn push_monster_ko_level(
    reading: &mut serde_json::Value,
    mode: Option<&InputMode>,
    scene: Option<&SceneState>,
    prompt: Option<&DeathPromptSelection>,
) {
    let (Some(InputMode::World), Some(scene), Some(prompt)) = (mode, scene, prompt) else {
        return;
    };
    if prompt.offer().is_some()
        || !scene.snapshot.is_monipulator()
        || !kuluu_render::hud::death_prompt::is_dead(scene)
    {
        return;
    }
    let level = serde_json::json!({
        "depth": 0, "kind": "DeathPrompt", "title": "mp_dead", "cursor": prompt.monster_row(),
        "label": kuluu_render::hud::death_prompt::KO_TITLE,
        "length": kuluu_render::hud::death_prompt::MONSTER_KO_ITEMS.len(),
    });
    reading["status"] = "ok".into();
    reading["top"] = level.clone();
    if let Some(levels) = reading["levels"].as_array_mut() {
        levels.push(level);
    }
}

/// Sets the top level's cursor to row 0. The Equipment item list keeps a second remembered row
/// and a scroll window, so those return to the start too. Returns whether a menu was open.
pub(super) fn reset_top_cursor(mode: &mut InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    let Some(level) = stack.levels.last_mut() else {
        return false;
    };
    level.cursor = 0;
    if level.kind.is_equipment_items() {
        stack.equipment_cursor = 0;
        stack.equipment_viewport.start = 0;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_render::input_mode::MenuStack;

    #[test]
    fn query_and_reset_parse() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"menu_stack"}"#),
            Some(KeyMsg::Query(StateQuery::MenuStack))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"menu_stack","id":"x"}"#).is_none());
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"menu_cursor_reset":true}"#),
            Some(KeyMsg::MenuCursorReset)
        ));
        assert!(KeyMsg::from_json_line(r#"{"menu_cursor_reset":false}"#).is_none());
        assert!(KeyMsg::from_json_line(r#"{"menu_cursor_reset":true,"x":1}"#).is_none());
    }

    #[test]
    fn unavailable_and_no_menu() {
        assert_eq!(
            response(None, None, false, None, None)["status"],
            "resources_unavailable"
        );
        let dynamic = DynamicMenu::default();
        let world = response(Some(&InputMode::World), Some(&dynamic), false, None, None);
        assert_eq!(world["status"], "no_menu");
        assert_eq!(world["input_mode"], "world");
        assert!(world["levels"].as_array().unwrap().is_empty());
        assert!(world["top"].is_null());
    }

    #[test]
    fn stack_reports_title_cursor_label_and_length() {
        let dynamic = DynamicMenu::default();
        let mut stack = MenuStack::root();
        stack.levels[0].cursor = 2;
        stack.push(MenuKind::Status);
        let reading = response(
            Some(&InputMode::Menu(stack)),
            Some(&dynamic),
            false,
            None,
            None,
        );
        assert_eq!(reading["status"], "ok");
        let levels = reading["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 2);
        let root = &levels[0];
        assert_eq!(root["title"], "Commands");
        assert_eq!(root["cursor"], 2);
        assert_eq!(
            root["label"],
            menu::entry_label(MenuKind::Root, 2, &dynamic)
        );
        assert_eq!(
            root["length"],
            menu::entry_count(MenuKind::Root, &dynamic, false)
        );
        assert_eq!(reading["top"], levels[1]);
        assert_eq!(reading["top"]["title"], menu::menu_title(MenuKind::Status));
        assert_eq!(reading["top"]["cursor"], 0);
    }

    #[test]
    fn log_window_mode_reports_logwindo_level() {
        let dynamic = DynamicMenu::default();
        let state = kuluu_render::input_mode::PassiveCursorState::fresh_chat();
        let mode = InputMode::PassiveCursor(state);
        let reading = response(Some(&mode), Some(&dynamic), false, None, None);
        assert_eq!(reading["top"]["title"], "logwindo");
        assert_eq!(reading["status"], "ok");
    }

    #[test]
    fn link_menu_reports_fulllog_and_charlnk_levels() {
        let dynamic = DynamicMenu::default();
        let mut state = kuluu_render::input_mode::PassiveCursorState::fresh_chat();
        state.chat_expanded = true;
        let mode = InputMode::PassiveCursor(state);
        let reading = response(Some(&mode), Some(&dynamic), false, None, None);
        assert_eq!(reading["top"]["title"], "fulllog");
        let mut open = state;
        open.link_menu = Some(5);
        let reading = response(
            Some(&InputMode::PassiveCursor(open)),
            Some(&dynamic),
            false,
            None,
            None,
        );
        assert_eq!(reading["levels"].as_array().unwrap().len(), 2);
        assert_eq!(reading["top"]["title"], "charlnk");
        assert_eq!(reading["top"]["cursor"], 5);
        assert_eq!(reading["top"]["length"], 9);
    }

    #[test]
    fn event_dialog_with_options_reports_query_level() {
        let dynamic = DynamicMenu::default();
        let dialog = DialogState {
            choices: vec!["Yes. (Spend 1200 pt.)".into(), "No.".into()],
            ..Default::default()
        };
        let mode = InputMode::Dialog(kuluu_render::input_mode::DialogCursor {
            cursor: 1,
            ..Default::default()
        });
        let reading = response(Some(&mode), Some(&dynamic), false, None, Some(&dialog));
        assert_eq!(reading["status"], "ok");
        let levels = reading["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0]["title"], "query");
        assert_eq!(levels[0]["cursor"], 1);
        assert_eq!(levels[0]["label"], "No.");
        assert_eq!(levels[0]["length"], 3);
        assert_eq!(reading["top"], levels[0]);
    }

    /// The reference `query` window's `length` is its row slots, not its option count: a four-row
    /// menu reads 3, and the exit door's destination list reads 4
    /// (docs/event-query-window-length-observations-20261218.json).
    #[test]
    fn event_menu_length_is_the_window_row_slots() {
        let dynamic = DynamicMenu::default();
        let mode = InputMode::Dialog(kuluu_render::input_mode::DialogCursor::default());
        let root = DialogState {
            choices: vec![
                "Travel to another home point.".into(),
                "Set this as your home point.".into(),
                "Other settings.".into(),
                "On second thought, never mind.".into(),
            ],
            ..Default::default()
        };
        let reading = response(Some(&mode), Some(&dynamic), false, None, Some(&root));
        assert_eq!(reading["top"]["length"], 3);
        let exit = DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            prompt: Some(kuluu_snapshot::MH_EXIT_DESTINATIONS_PROMPT.into()),
            choices: vec![
                "A.".into(),
                "B.".into(),
                "C.".into(),
                "D.".into(),
                "E.".into(),
            ],
            ..Default::default()
        };
        let reading = response(Some(&mode), Some(&dynamic), false, None, Some(&exit));
        assert_eq!(reading["top"]["length"], 4);
    }

    #[test]
    fn event_message_page_reports_message_windows() {
        let dynamic = DynamicMenu::default();
        let dialog = DialogState::default();
        let mode = InputMode::Dialog(kuluu_render::input_mode::DialogCursor::default());
        let reading = response(Some(&mode), Some(&dynamic), false, None, Some(&dialog));
        assert_eq!(reading["status"], "ok");
        let levels = reading["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[0]["title"], "rem4line");
        assert_eq!(levels[1]["title"], "rem4li2");
        assert_eq!(reading["top"]["title"], "rem4li2");
        assert!(reading["top"]["row"].is_null());
    }

    #[test]
    fn chat_over_event_message_page_adds_inline_level() {
        let dynamic = DynamicMenu::default();
        let dialog = DialogState::default();
        let mut buffer = kuluu_render::input_mode::ChatBuffer::empty();
        buffer.dialog_return = Some(Box::new(kuluu_render::input_mode::DialogCursor::default()));
        let reading = response(
            Some(&InputMode::Chat(buffer)),
            Some(&dynamic),
            false,
            None,
            Some(&dialog),
        );
        let levels = reading["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 3);
        assert_eq!(levels[2]["title"], "inline");
        assert_eq!(reading["top"]["title"], "inline");
    }

    #[test]
    fn chat_over_event_choice_keeps_the_query_level() {
        let dynamic = DynamicMenu::default();
        let dialog = DialogState {
            choices: vec!["Yes.".into(), "No.".into()],
            ..Default::default()
        };
        let mut buffer = kuluu_render::input_mode::ChatBuffer::empty();
        buffer.dialog_return = Some(Box::new(kuluu_render::input_mode::DialogCursor {
            cursor: 0,
            ..Default::default()
        }));
        let reading = response(
            Some(&InputMode::Chat(buffer)),
            Some(&dynamic),
            false,
            None,
            Some(&dialog),
        );
        assert_eq!(reading["status"], "ok");
        assert_eq!(reading["top"]["title"], "query");
        assert_eq!(reading["top"]["cursor"], 0);
        assert_eq!(reading["top"]["label"], "Yes.");
    }

    #[test]
    fn lower_dynamic_level_has_no_label() {
        let dynamic = DynamicMenu::default();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Magic);
        stack.push(MenuKind::Status);
        let reading = response(
            Some(&InputMode::Menu(stack)),
            Some(&dynamic),
            false,
            None,
            None,
        );
        assert!(reading["levels"][1]["label"].is_null());
    }

    #[test]
    fn font_colors_editor_reports_focus_and_levels() {
        use kuluu_render::hud::config_submenu::{ColorListCursor, RowGroup};
        let dynamic = DynamicMenu::default();
        let group = RowGroup::Chat;
        let mut stack = MenuStack::root();
        stack.push(MenuKind::ConfigList(ConfigListId::FontColors(group)));
        let mode = InputMode::Menu(stack);
        let mut cursors = ConfigListCursors::default();
        let closed = response(Some(&mode), Some(&dynamic), false, Some(&cursors), None);
        assert!(closed["editor"].is_null());
        cursors.colors = ColorListCursor {
            editor: Some(ColorEditor {
                focus: EditorFocus::Channel(2),
                grabbed: true,
                working: [63, 0, 12],
            }),
            ..Default::default()
        };
        let open = response(Some(&mode), Some(&dynamic), false, Some(&cursors), None);
        assert_eq!(open["editor"]["focus"], "B");
        assert_eq!(open["editor"]["grabbed"], true);
        assert_eq!(open["editor"]["rgb"], serde_json::json!([63, 0, 12]));
        cursors.colors.editor.as_mut().unwrap().focus = EditorFocus::Ok;
        let ok = response(Some(&mode), Some(&dynamic), false, Some(&cursors), None);
        assert_eq!(ok["editor"]["focus"], "OK");
        let root = response(
            Some(&InputMode::Menu(MenuStack::root())),
            Some(&dynamic),
            false,
            Some(&cursors),
            None,
        );
        assert!(root["editor"].is_null());
    }

    #[test]
    fn reset_homes_only_the_top_level() {
        let mut stack = MenuStack::root();
        stack.levels[0].cursor = 3;
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = 4;
        let mut mode = InputMode::Menu(stack);
        assert!(reset_top_cursor(&mut mode));
        let InputMode::Menu(stack) = &mode else {
            unreachable!()
        };
        assert_eq!(stack.levels[0].cursor, 3);
        assert_eq!(stack.levels[1].cursor, 0);
        assert!(!reset_top_cursor(&mut InputMode::World));
    }
}

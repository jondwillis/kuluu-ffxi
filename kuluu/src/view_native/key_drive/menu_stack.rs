//! The `menu_stack` read-only query and the `menu_cursor_reset` command: the open menu levels with
//! their cursors, and a way to put the top cursor back on row 0 before a paired navigation trial.

use kuluu_render::hud::menu::{self, DynamicMenu};
use kuluu_render::input_mode::{InputMode, MenuKind, MenuLevel};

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

/// Levels run bottom to top. `top` repeats the last level; `levels` is empty and `top` is null
/// when no menu stack owns input. Bespoke screens that keep their own cursor, such as Map, report
/// the stack level only.
pub(super) fn response(
    mode: Option<&InputMode>,
    dynamic: Option<&DynamicMenu>,
    dlss_supported: bool,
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
        .collect();
    serde_json::json!({
        "query": "menu_stack",
        "status": if stack.is_some() { "ok" } else { "no_menu" },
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
) -> serde_json::Value {
    let dlss_supported = controls
        .graphics
        .as_deref()
        .is_some_and(|graphics| graphics.dlss_supported);
    response(mode, controls.menu.as_deref(), dlss_supported)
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
            response(None, None, false)["status"],
            "resources_unavailable"
        );
        let dynamic = DynamicMenu::default();
        let world = response(Some(&InputMode::World), Some(&dynamic), false);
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
        let reading = response(Some(&InputMode::Menu(stack)), Some(&dynamic), false);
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
    fn lower_dynamic_level_has_no_label() {
        let dynamic = DynamicMenu::default();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Magic);
        stack.push(MenuKind::Status);
        let reading = response(Some(&InputMode::Menu(stack)), Some(&dynamic), false);
        assert!(reading["levels"][1]["label"].is_null());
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

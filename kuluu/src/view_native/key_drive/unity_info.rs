//! The `unity_info` read-only query: the Unity Information page's rows, the value drawn beside each
//! row, the setting orb and the cursor, so a paired trial can pin the page the reference draws.

use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::MenuRoute;
use kuluu_render::hud::unity_info::{UnityInfoView, UNITY_INFO_PAGE};
use kuluu_render::input_mode::{InputMode, MenuKind};

use super::HostControlRequests;

/// Reads the page when it is the top menu level. `status` is `no_page` when another menu or none
/// is open, and `resources_unavailable` before the menu and view resources exist.
pub(super) fn response(
    mode: Option<&InputMode>,
    dynamic: Option<&DynamicMenu>,
    view: Option<&UnityInfoView>,
) -> serde_json::Value {
    let (Some(mode), Some(dynamic), Some(view)) = (mode, dynamic, view) else {
        return serde_json::json!({"query": "unity_info", "status": "resources_unavailable"});
    };
    let level = match mode {
        InputMode::Menu(stack) => stack.current().filter(|level| {
            matches!(
                level.kind,
                MenuKind::Provided { route: MenuRoute::Unity, page } if page == UNITY_INFO_PAGE
            )
        }),
        _ => None,
    };
    let Some(level) = level else {
        return serde_json::json!({"query": "unity_info", "status": "no_page"});
    };
    let rows: Vec<_> = dynamic
        .provider_projection(level.kind)
        .map(|projection| {
            projection
                .rows
                .iter()
                .map(|row| {
                    let value = view.values.iter().find(|(id, _)| *id == row.id);
                    serde_json::json!({
                        "label": row.label,
                        "value": value.map(|(_, text)| text),
                        "current": view.current_setting == Some(row.id),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let cursor_label = rows
        .get(level.cursor)
        .and_then(|row| row["label"].as_str().map(str::to_owned));
    serde_json::json!({
        "query": "unity_info",
        "status": "ok",
        "cursor": level.cursor,
        "cursor_label": cursor_label,
        "rows": rows,
    })
}

pub(super) fn reading(
    mode: Option<&InputMode>,
    controls: &HostControlRequests,
) -> serde_json::Value {
    response(
        mode,
        controls.menu.as_deref(),
        controls.unity_info.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"unity_info"}"#),
            Some(KeyMsg::Query(StateQuery::UnityInfo))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"unity_info","id":"x"}"#).is_none());
    }

    #[test]
    fn unavailable_and_no_page() {
        assert_eq!(
            response(None, None, None)["status"],
            "resources_unavailable"
        );
        let (dynamic, view) = (DynamicMenu::default(), UnityInfoView::default());
        let world = response(Some(&InputMode::World), Some(&dynamic), Some(&view));
        assert_eq!(world["status"], "no_page");
    }
}

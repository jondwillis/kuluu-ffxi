//! The auto-translate phrase picker window: a `row/total` header over seven
//! rows, above the left end of the chat input line. The keys and the list
//! belong to the native picker owner, which publishes [`PhrasePickerView`].
//! Observation: kuluu-next-3l5b.

use bevy::prelude::*;

use crate::hud::chat_input::{ChatInputBar, INPUT_HEIGHT_PX};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style::{self, pt, space, text_size, theme};

/// Rows the window shows; longer lists page by this many.
pub const PHRASE_PAGE_ROWS: usize = 7;

/// What the open picker shows. Closed when `position` is `None`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct PhrasePickerView {
    /// The cursor row (from 1) and the length of the whole list.
    pub position: Option<(usize, usize)>,
    /// The labels of the page that holds the cursor.
    pub rows: Vec<String>,
    /// The entry under the cursor, previewed on the chat line.
    pub preview: Option<String>,
}

#[derive(Component)]
struct PhrasePickerList;

#[derive(Component)]
struct PhrasePickerHeader;

/// Draws [`PhrasePickerView`]. Without it the picker keys work with no window.
pub struct PhrasePickerWindowPlugin;

impl Plugin for PhrasePickerWindowPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<PhrasePickerView>().add_systems(
            Update,
            (spawn_window, update_window.before(menu_list::MenuListSet)),
        );
    }
}

/// The window hangs off the chat input line's stack, so it stays above the line
/// wherever that stack is placed.
fn spawn_window(mut commands: Commands, bars: Query<&ChildOf, Added<ChatInputBar>>) {
    for stack in &bars {
        let (list, mut body, fill, border) = menu_list::frame();
        body.position_type = PositionType::Absolute;
        body.left = Val::ZERO;
        body.bottom = pt(INPUT_HEIGHT_PX);
        body.width = space::PANEL_WIDTH.times(1.4).val();
        commands
            .spawn((
                PhrasePickerList,
                list,
                body,
                fill,
                border,
                ChildOf(stack.parent()),
                GlobalZIndex(style::WINDOW_Z + 1),
            ))
            .with_children(|list| {
                list.spawn((
                    PhrasePickerHeader,
                    Text::new(""),
                    style::text_font(text_size::BODY.pt()),
                    style::text_outline(),
                    TextColor(theme::MUTED),
                ));
                menu_list::spawn_slots(list, PHRASE_PAGE_ROWS, |_, _| {});
            });
    }
}

fn update_window(
    view: Res<PhrasePickerView>,
    mut lists: Query<(&mut MenuList, &mut Node), With<PhrasePickerList>>,
    mut header: Query<&mut Text, With<PhrasePickerHeader>>,
) {
    let want = view.position.map(|(row, _)| MenuList {
        question: None,
        // The reference keeps the window at the page height for a short list.
        rows: (0..PHRASE_PAGE_ROWS)
            .map(|i| MenuListRow::new(view.rows.get(i).map_or(" ", String::as_str)))
            .collect(),
        cursor: Some((row - 1) % PHRASE_PAGE_ROWS),
        focused: true,
    });
    for (mut list, mut node) in &mut lists {
        menu_list::present(&mut node, &mut list, want.clone());
    }
    if let (Some((row, total)), Ok(mut text)) = (view.position, header.single_mut()) {
        let want = format!("\u{25b2}  {row}/{total}");
        if text.0 != want {
            text.0 = want;
        }
    }
}

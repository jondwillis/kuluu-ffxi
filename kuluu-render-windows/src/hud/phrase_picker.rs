//! The auto-translate phrase picker window: a `row/total` header over seven
//! rows, on the chat mode tab under the start of the message, or under the
//! macro line under edit. The keys and the list belong to the native picker owner, which
//! publishes [`PhrasePickerView`].
//! Observation: kuluu-next-3l5b.

use bevy::prelude::*;

use crate::hud::chat_input::{message_start_px, ChatInputBar, MODE_TAB_TOP_PX};
use crate::hud::macro_editor::{edit_window_on_top, EditField};
use crate::hud::menu_list::{self, MenuList, MenuListRow, RowText};
use crate::hud::style::{self, pt, space, text_size, theme};
use kuluu_render_ui::input_mode::InputMode;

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
            (
                spawn_window,
                place_window,
                update_window.before(menu_list::MenuListSet),
            ),
        );
    }
}

/// The window hangs off the chat input line's stack, so it stays above the line's
/// mode tab wherever that stack is placed.
fn spawn_window(mut commands: Commands, bars: Query<&ChildOf, Added<ChatInputBar>>) {
    for stack in &bars {
        let (list, mut body, fill, border) = menu_list::frame();
        body.position_type = PositionType::Absolute;
        body.left = pt(message_start_px());
        body.bottom = pt(MODE_TAB_TOP_PX);
        body.width = space::PHRASE_LIST_WIDTH.val();
        commands
            .spawn((
                PhrasePickerList,
                // The reference draws the phrases upright, not in the command
                // lists' oblique face.
                RowText::List,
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
                menu_list::spawn_slots_in(list, RowText::List, PHRASE_PAGE_ROWS, |_, _| {});
            });
    }
}

/// Hangs the open list under the macro line under edit, and returns it onto
/// the chat mode tab, under the start of the message, otherwise.
fn place_window(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    view: Res<PhrasePickerView>,
    fields: Query<(Entity, &EditField)>,
    bars: Query<&ChildOf, With<ChatInputBar>>,
    mut lists: Query<(Entity, &mut Node, &ChildOf), With<PhrasePickerList>>,
) {
    let line = view
        .position
        .and(mode.as_deref())
        .and_then(edit_window_on_top)
        .and_then(|(_, _, _, cursor)| fields.iter().find(|(_, field)| field.0 == cursor))
        .map(|(entity, _)| entity);
    let chat = bars.single().ok().map(ChildOf::parent);
    let (left, top, bottom) = match line {
        Some(_) => (Val::ZERO, Val::Percent(100.0), Val::Auto),
        None => (pt(message_start_px()), Val::Auto, pt(MODE_TAB_TOP_PX)),
    };
    for (list, mut node, child_of) in &mut lists {
        if node.left != left || node.top != top || node.bottom != bottom {
            node.left = left;
            node.top = top;
            node.bottom = bottom;
        }
        if let Some(anchor) = line.or(chat).filter(|&anchor| anchor != child_of.parent()) {
            commands.entity(list).insert(ChildOf(anchor));
        }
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
        // The list takes input, but the reference marks its cursor row with
        // the bar only and draws no pointer
        // (artifacts/implement-084c-w82/r2_ref.png).
        focused: false,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::macro_editor::FIELD_LINE1;
    use crate::hud::menu_cell_art::MenuCellCursor;
    use kuluu_render_ui::input_mode::{ChatBuffer, MenuKind, MenuStack};

    fn placed(app: &mut App) -> (Entity, Val, Val, Val) {
        app.update();
        app.world_mut()
            .query_filtered::<(&ChildOf, &Node), With<PhrasePickerList>>()
            .single(app.world())
            .map(|(child_of, node)| (child_of.parent(), node.left, node.top, node.bottom))
            .unwrap()
    }

    #[test]
    fn rows_draw_in_the_upright_list_text_role() {
        let mut app = App::new();
        app.insert_resource(PhrasePickerView {
            position: Some((1, 1)),
            rows: vec!["\u{3010}Greetings\u{3011}".into()],
            ..default()
        })
        .add_systems(
            Update,
            (spawn_window, update_window.before(menu_list::MenuListSet)).chain(),
        );
        menu_list::probe::add_draw(&mut app);
        let stack = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
        app.update();
        app.update();
        let list = app
            .world_mut()
            .query_filtered::<Entity, With<PhrasePickerList>>()
            .single(app.world())
            .unwrap();
        let styles = menu_list::probe::label_styles(app.world(), list);
        assert!(!styles.is_empty());
        let size = style::text_font(text_size::LIST).font_size;
        for (font_size, spacing, menu_face, proportional) in styles {
            assert_eq!(font_size, size);
            assert_eq!(spacing, text_size::LIST_ROW_TRACKING_PX);
            assert!(!menu_face);
            assert!(proportional);
        }
    }

    #[test]
    fn the_cursor_row_keeps_its_bar_and_draws_no_pointer() {
        let mut app = App::new();
        app.insert_resource(PhrasePickerView {
            position: Some((2, 2)),
            rows: vec!["Hide".into(), "Hi".into()],
            ..default()
        })
        .add_systems(
            Update,
            (spawn_window, update_window.before(menu_list::MenuListSet)).chain(),
        );
        menu_list::probe::add_draw(&mut app);
        let stack = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
        app.update();
        app.update();
        let world = app.world_mut();
        let list = world
            .query_filtered::<&MenuList, With<PhrasePickerList>>()
            .single(world)
            .unwrap();
        assert_eq!(list.cursor, Some(1));
        assert!(world
            .query::<&MenuCellCursor>()
            .iter(world)
            .all(|cursor| *cursor == MenuCellCursor::Hidden));
    }

    #[test]
    fn the_window_stands_on_the_mode_tab_at_the_list_width() {
        let mut app = App::new();
        app.add_systems(Update, spawn_window);
        let stack = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<PhrasePickerList>>()
            .single(app.world())
            .unwrap();
        assert_eq!(node.bottom, pt(MODE_TAB_TOP_PX));
        assert_eq!(node.left, pt(message_start_px()));
        assert_eq!(node.width, space::PHRASE_LIST_WIDTH.val());
    }

    #[test]
    fn the_list_hangs_under_the_edited_macro_line_and_returns_to_chat() {
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("")))
            .insert_resource(PhrasePickerView {
                position: Some((1, 1)),
                ..default()
            })
            .add_systems(Update, (spawn_window, place_window).chain());
        let stack = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((ChatInputBar, ChildOf(stack)));
        let line = app.world_mut().spawn(EditField(FIELD_LINE1)).id();
        let above_chat = (
            stack,
            pt(message_start_px()),
            Val::Auto,
            pt(MODE_TAB_TOP_PX),
        );
        assert_eq!(placed(&mut app), above_chat);

        let mut menu = MenuStack::root();
        menu.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        menu.current_mut().unwrap().cursor = FIELD_LINE1;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(menu);
        assert_eq!(
            placed(&mut app),
            (line, Val::ZERO, Val::Percent(100.0), Val::Auto)
        );

        app.world_mut().resource_mut::<PhrasePickerView>().position = None;
        assert_eq!(placed(&mut app), above_chat);
    }
}

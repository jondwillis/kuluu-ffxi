//! Search > Edit Comment: the genre list, the subtype list and the three-line
//! comment editor.
//!
//! The reference opens the Options list at the upper right, then the Search
//! subtype list in its place, then the editor box at the lower left while the
//! subtype list stays drawn unfocused. The labels come from the recorded
//! reference frames; the help lines are entries of the install's menu help
//! table (`ffxi_dat::menu_text::MENU_HELP_FILE_ID`). The menu stack carries the
//! navigator in `search_comment`; the native owner changes it and this module
//! draws it.

use bevy::prelude::*;
use bevy::text::LineHeight;
use ffxi_dat::MenuTextTable;
use ffxi_proto::map::search_comment::{Genre, Subtype};

use super::chrome::menu_frame;
use super::layout::{HudPlace, HudRegion};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::own_bazaar::{comment_line_text, COMMENT_EDIT_HELP, COMMENT_LINES};
use super::style::{self, space, text_size, theme, Length};
use crate::dat_root::SharedDatRoot;
use crate::input_mode::{InputMode, MenuKind};

/// The help bar title while the edit-comment flow is open.
pub const HELP_TITLE: &str = "Search";
/// The title of the genre list.
pub const GENRE_TITLE: &str = "Options";
/// The title of the subtype list.
pub const SUBTYPE_TITLE: &str = "Search";

/// Help-table entry of the editor line.
pub const EDITOR_HELP_INDEX: u16 = 50;
/// Help-table entries of the genre rows, in the Options list order.
pub const GENRE_HELP_INDICES: [u16; 7] = [139, 821, 822, 823, 824, 825, 618];
/// Help-table entries of the EXP Party subtype rows.
pub const SUBTYPE_HELP_INDICES: [u16; 3] = [619, 620, 625];

/// The EXP Party help line as the reference shows it.
const EXP_PARTY_HELP: &str = "Looking for party or party members to raise job levels.";
/// The Seek Party help line as the reference shows it.
const SEEK_PARTY_HELP: &str = "Looking for party.";

/// The colour of the editor's green dot, sampled from the reference frame.
pub const EDITOR_DOT_COLOR: Color = Color::srgb_u8(49, 151, 57);

/// The editor box width in panels, as the reference draws it.
const EDITOR_WIDTH_PANELS: f32 = 3.25;
/// The editor text's left inset, clear of the dot.
const EDITOR_TEXT_LEFT: Length = space::GUTTER.times(9.5);
/// The editor dot's left inset and top inset.
const EDITOR_DOT_LEFT: Length = space::GUTTER.times(4.0);
const EDITOR_DOT_TOP: Length = space::GUTTER.times(3.0);
/// The editor dot's diameter.
const EDITOR_DOT_SIZE: Length = Length::points(6.0);
/// One editor line's pitch, matching the reference three-line box.
const EDITOR_LINE_PITCH: f32 = 15.0;
/// The list title row's height.
const TITLE_ROW_HEIGHT: Length = Length::points(14.0);
/// Rows the shared list frame reserves for both lists.
const LIST_SLOTS: usize = 7;

/// One stage of the edit-comment flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchCommentStage {
    /// The Options genre list.
    #[default]
    Genres,
    /// The Search subtype list.
    Subtypes,
    /// The three-line comment editor.
    Editor,
}

/// The open edit-comment flow, carried on the Search level of the menu stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchCommentNav {
    pub stage: SearchCommentStage,
    pub genre: Genre,
    pub genre_cursor: usize,
    pub subtype_cursor: usize,
    pub draft: super::own_bazaar::CommentDraft,
}

impl Default for SearchCommentNav {
    fn default() -> Self {
        Self {
            stage: SearchCommentStage::Genres,
            genre: Genre::ExpParty,
            genre_cursor: 0,
            subtype_cursor: 0,
            draft: super::own_bazaar::CommentDraft::default(),
        }
    }
}

impl SearchCommentNav {
    pub fn selected_genre(&self) -> Genre {
        Genre::from_index(self.genre_cursor).unwrap_or(Genre::ExpParty)
    }

    pub fn selected_subtype(&self) -> Subtype {
        Subtype::from_index(self.subtype_cursor).unwrap_or(Subtype::SeekParty)
    }

    /// Moves the cursor in the list that takes input. The editor ignores it.
    pub fn step(&mut self, down: bool) {
        let (cursor, len) = match self.stage {
            SearchCommentStage::Genres => (&mut self.genre_cursor, Genre::ALL.len()),
            SearchCommentStage::Subtypes => (&mut self.subtype_cursor, Subtype::ALL.len()),
            SearchCommentStage::Editor => return,
        };
        *cursor = if down {
            (*cursor + 1).min(len - 1)
        } else {
            cursor.saturating_sub(1)
        };
    }

    /// Enter on the current stage. A genre with observed subtype rows opens
    /// the subtype list; Seek Party opens the editor on `stored`. Other rows
    /// have no observed result and stay inert.
    pub fn confirm(&mut self, stored: [String; 3]) -> bool {
        match self.stage {
            SearchCommentStage::Genres => {
                if self.selected_genre() != Genre::ExpParty {
                    return false;
                }
                self.genre = Genre::ExpParty;
                self.stage = SearchCommentStage::Subtypes;
                self.subtype_cursor = 0;
                true
            }
            SearchCommentStage::Subtypes => {
                if self.genre != Genre::ExpParty || self.selected_subtype() != Subtype::SeekParty {
                    return false;
                }
                self.draft = super::own_bazaar::CommentDraft {
                    lines: stored,
                    caret_line: 0,
                };
                self.stage = SearchCommentStage::Editor;
                true
            }
            SearchCommentStage::Editor => false,
        }
    }

    /// Escape outside the editor steps back one stage. It returns true when
    /// the flow closes.
    pub fn back(&mut self) -> bool {
        match self.stage {
            SearchCommentStage::Genres => true,
            SearchCommentStage::Subtypes => {
                self.stage = SearchCommentStage::Genres;
                self.genre_cursor = self.genre.index();
                false
            }
            SearchCommentStage::Editor => false,
        }
    }

    /// Returns from the editor to the subtype list after a submission.
    pub fn close_editor(&mut self) {
        self.stage = SearchCommentStage::Subtypes;
    }

    pub fn in_editor(&self) -> bool {
        self.stage == SearchCommentStage::Editor
    }

    /// The wire origin of a submission from the editor.
    pub fn origin(&self) -> ffxi_proto::map::search_comment::Origin {
        ffxi_proto::map::search_comment::Origin::Menu {
            genre: self.genre,
            subtype: self.selected_subtype(),
        }
    }
}

/// The open edit-comment flow on the Search level.
pub fn open(mode: &InputMode) -> Option<&SearchCommentNav> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack
        .current()
        .is_some_and(|level| level.kind == MenuKind::Search)
        .then_some(stack.search_comment.as_deref())
        .flatten()
}

/// The menu help table entries the edit-comment help lines read.
#[derive(Resource, Default)]
pub struct SearchCommentText {
    pub help: MenuTextTable,
}

impl SearchCommentText {
    fn line(&self, index: u16, fallback: &'static str) -> &str {
        self.help
            .get(index)
            .filter(|line| !line.is_empty())
            .unwrap_or(fallback)
    }

    pub fn genre_help(&self, genre: Genre) -> &str {
        self.line(
            GENRE_HELP_INDICES[genre.index()],
            fallback_genre_help(genre),
        )
    }

    pub fn subtype_help(&self, subtype: Subtype) -> &str {
        self.line(
            SUBTYPE_HELP_INDICES[subtype.index()],
            fallback_subtype_help(subtype),
        )
    }

    pub fn editor_help(&self) -> &str {
        self.line(EDITOR_HELP_INDEX, COMMENT_EDIT_HELP)
    }
}

fn fallback_genre_help(genre: Genre) -> &'static str {
    match genre {
        Genre::ExpParty => EXP_PARTY_HELP,
        _ => "",
    }
}

fn fallback_subtype_help(subtype: Subtype) -> &'static str {
    match subtype {
        Subtype::SeekParty => SEEK_PARTY_HELP,
        _ => "",
    }
}

/// The help line of the current stage, from the install when available.
pub fn help_line<'a>(nav: &SearchCommentNav, text: Option<&'a SearchCommentText>) -> &'a str {
    match nav.stage {
        SearchCommentStage::Genres => {
            let genre = nav.selected_genre();
            match text {
                Some(text) => text.genre_help(genre),
                None => fallback_genre_help(genre),
            }
        }
        SearchCommentStage::Subtypes => {
            if nav.genre != Genre::ExpParty {
                return "";
            }
            let subtype = nav.selected_subtype();
            match text {
                Some(text) => text.subtype_help(subtype),
                None => fallback_subtype_help(subtype),
            }
        }
        SearchCommentStage::Editor => match text {
            Some(text) => text.editor_help(),
            None => COMMENT_EDIT_HELP,
        },
    }
}

/// The dot colour of a genre row, sampled from the reference Options frame.
pub fn genre_color(genre: Genre) -> Color {
    match genre {
        Genre::ExpParty => Color::srgb_u8(49, 151, 57),
        Genre::BattleContent => Color::srgb_u8(213, 222, 199),
        Genre::MissionsAndQuests => Color::srgb_u8(247, 66, 54),
        Genre::Item => Color::srgb_u8(115, 113, 215),
        Genre::Linkshell => Color::srgb_u8(215, 160, 212),
        Genre::LookingForFriends => Color::srgb_u8(108, 87, 77),
        Genre::Others => Color::srgb_u8(223, 228, 41),
    }
}

/// What the right-hand list draws for the current stage.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ListModel {
    pub title: &'static str,
    pub list: MenuList,
}

pub(super) fn list_model(nav: &SearchCommentNav) -> ListModel {
    match nav.stage {
        SearchCommentStage::Genres => ListModel {
            title: GENRE_TITLE,
            list: MenuList {
                rows: Genre::ALL
                    .into_iter()
                    .map(|genre| MenuListRow {
                        pill: true,
                        leading_dot: Some(genre_color(genre)),
                        ..MenuListRow::new(genre.label())
                    })
                    .collect(),
                cursor: Some(nav.genre_cursor),
                focused: true,
                ..default()
            },
        },
        SearchCommentStage::Subtypes | SearchCommentStage::Editor => ListModel {
            title: SUBTYPE_TITLE,
            list: MenuList {
                rows: Subtype::ALL
                    .into_iter()
                    .map(|subtype| MenuListRow::pill(subtype.label()))
                    .collect(),
                cursor: Some(nav.subtype_cursor),
                focused: nav.stage == SearchCommentStage::Subtypes,
                ..default()
            },
        },
    }
}

/// Draws the genre and subtype lists and the comment editor.
pub struct SearchCommentPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl SearchCommentPresentationPlugin {
    /// `schedule` spawns both surfaces; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for SearchCommentPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<SearchCommentText>()
            .add_systems(self.spawn_schedule, (spawn_list, spawn_editor))
            .add_systems(
                Update,
                (
                    load_search_comment_text.run_if(resource_exists_and_changed::<SharedDatRoot>),
                    update_list.before(MenuListSet),
                    update_editor,
                ),
            );
    }
}

fn load_search_comment_text(root: Res<SharedDatRoot>, mut text: ResMut<SearchCommentText>) {
    text.help = match root.get() {
        Some(root) => MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_HELP_FILE_ID),
        None => MenuTextTable::default(),
    };
}

#[derive(Component)]
struct SearchCommentList;

#[derive(Component)]
struct SearchCommentListTitle;

fn spawn_list(mut commands: Commands) {
    let (list, node, fill, border) = menu_list::frame();
    commands
        .spawn((
            crate::components::InGameEntity,
            SearchCommentList,
            HudPlace::at(HudRegion::RightMenus),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            list.spawn((
                SearchCommentListTitle,
                Node {
                    width: Val::Percent(100.0),
                    min_height: TITLE_ROW_HEIGHT.val(),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Text::new(GENRE_TITLE),
                style::text_font(text_size::TITLE),
                TextColor(theme::TITLE),
                style::text_outline(),
                TextLayout {
                    justify: Justify::Center,
                    linebreak: LineBreak::NoWrap,
                },
            ));
            menu_list::spawn_slots(list, LIST_SLOTS, |_, _| {});
        });
}

fn update_list(
    mode: Option<Res<InputMode>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<SearchCommentList>>,
    mut titles: Query<&mut Text, With<SearchCommentListTitle>>,
) {
    let nav = mode.as_deref().and_then(open);
    let want = nav.map(list_model);
    if let Ok(mut title) = titles.single_mut() {
        let text = want.as_ref().map_or(GENRE_TITLE, |model| model.title);
        if title.0 != text {
            title.0 = text.to_string();
        }
    }
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    menu_list::present(&mut node, &mut list, want.map(|model| model.list));
}

#[derive(Component)]
struct SearchCommentEditor;

#[derive(Component)]
struct SearchCommentLine(usize);

fn spawn_editor(mut commands: Commands) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::new(
        EDITOR_TEXT_LEFT.val(),
        space::GUTTER.times(3.0).val(),
        space::GUTTER.times(1.5).val(),
        space::GUTTER.times(1.5).val(),
    );
    node.margin = UiRect::bottom(space::GUTTER.val());
    node.min_width = space::PANEL_WIDTH.times(EDITOR_WIDTH_PANELS).val();
    commands
        .spawn((
            crate::components::InGameEntity,
            SearchCommentEditor,
            HudPlace::at(HudRegion::AboveChat),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|editor| {
            editor.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: EDITOR_DOT_LEFT.val(),
                    top: EDITOR_DOT_TOP.val(),
                    width: EDITOR_DOT_SIZE.val(),
                    height: EDITOR_DOT_SIZE.val(),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                menu_list::note_icon_fill(EDITOR_DOT_COLOR),
            ));
            for line in 0..COMMENT_LINES {
                editor.spawn((
                    SearchCommentLine(line),
                    Text::new(""),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                    LineHeight::Px(EDITOR_LINE_PITCH),
                    Node {
                        min_height: style::Length::points(EDITOR_LINE_PITCH).val(),
                        ..default()
                    },
                ));
            }
        });
}

fn update_editor(
    mode: Option<Res<InputMode>>,
    mut editors: Query<&mut Node, With<SearchCommentEditor>>,
    mut lines: Query<(&SearchCommentLine, &mut Text)>,
) {
    let nav = mode
        .as_deref()
        .and_then(open)
        .filter(|nav| nav.stage == SearchCommentStage::Editor);
    let Ok(mut node) = editors.single_mut() else {
        return;
    };
    let display = if nav.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let Some(nav) = nav else {
        return;
    };
    for (line, mut text) in &mut lines {
        let want = comment_line_text(&nav.draft, line.0);
        if text.0 != want {
            text.0 = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: &[(u16, &str)]) -> MenuTextTable {
        let len = entries
            .iter()
            .map(|(i, _)| *i as usize + 1)
            .max()
            .unwrap_or(0);
        let mut rows = vec![String::new(); len];
        for (i, text) in entries {
            rows[*i as usize] = text.to_string();
        }
        MenuTextTable::from_entries(rows)
    }

    #[test]
    fn genre_and_subtype_rows_follow_the_reference_order() {
        assert_eq!(
            Genre::ALL.map(Genre::label),
            [
                "EXP Party",
                "Battle Content",
                "Missions & Quests",
                "Item",
                "Linkshell",
                "Looking for Friends",
                "Others",
            ]
        );
        assert_eq!(
            Subtype::ALL.map(Subtype::label),
            ["Seek Party", "Find Member", "Other"]
        );
    }

    #[test]
    fn the_genre_list_draws_pills_with_dots_and_the_subtype_list_keeps_the_search_title() {
        let mut nav = SearchCommentNav::default();
        let genres = list_model(&nav);
        assert_eq!(genres.title, "Options");
        assert_eq!(genres.list.rows.len(), 7);
        assert_eq!(genres.list.cursor, Some(0));
        assert!(genres.list.focused);
        assert!(genres
            .list
            .rows
            .iter()
            .all(|row| row.pill && row.leading_dot.is_some()));
        assert_eq!(
            genres.list.rows[0].leading_dot,
            Some(genre_color(Genre::ExpParty))
        );

        nav.confirm(Default::default());
        assert_eq!(nav.stage, SearchCommentStage::Subtypes);
        let subtypes = list_model(&nav);
        assert_eq!(subtypes.title, "Search");
        assert_eq!(
            subtypes
                .list
                .rows
                .iter()
                .map(|row| row.label.as_str())
                .collect::<Vec<_>>(),
            ["Seek Party", "Find Member", "Other"]
        );
        assert!(subtypes.list.focused);
        assert!(subtypes
            .list
            .rows
            .iter()
            .all(|row| row.pill && row.leading_dot.is_none()));

        nav.confirm(["stored".into(), String::new(), String::new()]);
        assert_eq!(nav.stage, SearchCommentStage::Editor);
        let editor = list_model(&nav);
        assert_eq!(editor.title, "Search");
        assert!(!editor.list.focused, "the editor owns the input");
        assert_eq!(editor.list.cursor, Some(0), "Seek Party stays lit");
    }

    #[test]
    fn only_the_observed_genre_and_subtype_open_the_next_stage() {
        let mut nav = SearchCommentNav::default();
        nav.step(true);
        assert_eq!(nav.selected_genre(), Genre::BattleContent);
        assert!(!nav.confirm(Default::default()));
        assert_eq!(nav.stage, SearchCommentStage::Genres);

        nav.genre_cursor = 0;
        assert!(nav.confirm(Default::default()));
        assert_eq!(nav.stage, SearchCommentStage::Subtypes);
        nav.step(true);
        assert_eq!(nav.selected_subtype(), Subtype::FindMember);
        assert!(!nav.confirm(Default::default()));
        assert_eq!(nav.stage, SearchCommentStage::Subtypes);

        nav.step(false);
        let stored = [String::new(), "second".to_owned(), "three".to_owned()];
        assert!(nav.confirm(stored.clone()));
        assert_eq!(nav.stage, SearchCommentStage::Editor);
        assert_eq!(nav.draft.lines, stored);
        assert_eq!(nav.draft.caret_line, 0, "reopening starts on line one");
    }

    #[test]
    fn the_editor_caps_lines_and_stops_the_caret_on_line_three() {
        let mut nav = SearchCommentNav::default();
        nav.confirm(Default::default());
        nav.confirm(Default::default());
        for letter in "a".repeat(45).chars() {
            nav.draft.type_letter(letter);
        }
        nav.draft.type_letter('\u{00e9}');
        assert_eq!(nav.draft.lines[0].len(), 40);
        nav.draft.erase();
        assert_eq!(nav.draft.lines[0].len(), 39);
        nav.draft.next_line();
        assert_eq!(nav.draft.caret_line, 1);
        nav.draft.next_line();
        assert_eq!(nav.draft.caret_line, 2);
        nav.draft.next_line();
        assert_eq!(nav.draft.caret_line, 2, "Enter on line three does nothing");
    }

    #[test]
    fn escape_steps_back_one_stage_and_closes_from_the_genre_list() {
        let mut nav = SearchCommentNav::default();
        assert!(nav.back(), "Escape on the genre list closes the flow");

        nav.confirm(Default::default());
        assert!(!nav.back());
        assert_eq!(nav.stage, SearchCommentStage::Genres);
        assert_eq!(nav.genre_cursor, 0);
        assert!(nav.back());

        nav.confirm(Default::default());
        nav.confirm(Default::default());
        nav.close_editor();
        assert_eq!(nav.stage, SearchCommentStage::Subtypes);
        assert_eq!(
            nav.origin(),
            ffxi_proto::map::search_comment::Origin::Menu {
                genre: Genre::ExpParty,
                subtype: Subtype::SeekParty,
            }
        );
    }

    #[test]
    fn help_lines_come_from_the_install_table_with_observed_fallbacks() {
        let mut nav = SearchCommentNav::default();
        assert_eq!(help_line(&nav, None), EXP_PARTY_HELP);

        let text = SearchCommentText {
            help: table(&[
                (EDITOR_HELP_INDEX, "DAT editor line"),
                (GENRE_HELP_INDICES[0], "DAT party line"),
                (SUBTYPE_HELP_INDICES[0], "DAT seek line"),
            ]),
        };
        assert_eq!(help_line(&nav, Some(&text)), "DAT party line");
        nav.genre_cursor = 1;
        assert_eq!(
            help_line(&nav, Some(&text)),
            "",
            "unobserved rows stay blank"
        );
        nav.genre_cursor = 0;
        nav.confirm(Default::default());
        assert_eq!(help_line(&nav, Some(&text)), "DAT seek line");
        assert_eq!(help_line(&nav, None), SEEK_PARTY_HELP);
        nav.confirm(Default::default());
        assert_eq!(help_line(&nav, Some(&text)), "DAT editor line");
        assert_eq!(help_line(&nav, None), COMMENT_EDIT_HELP);
    }
}

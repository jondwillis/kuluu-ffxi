//! Search criteria and Edit Comment state machines that the menu stack
//! carries.
//!
//! Each type here is plain data with its key handling. The
//! `hud::search_criteria`, `hud::search_comment` and `hud::own_bazaar`
//! modules draw them and re-export the types under their old paths.

use ffxi_proto::map::search_comment::{Genre, Subtype};

use crate::menu_nav::ListFocus;

/// The longest name the Name field takes.
pub const NAME_MAX_LEN: usize = 15;
/// Level range bounds.
pub const LEVEL_MIN: u8 = 1;
pub const LEVEL_MAX: u8 = 99;
/// Master level range bounds. The upper bound was not observed; 50 is the
/// current game cap.
pub const MASTER_LEVEL_MIN: u8 = 0;
pub const MASTER_LEVEL_MAX: u8 = 50;

/// The number of job rows: Warrior through Rune Fencer.
pub const JOB_COUNT: usize = 22;

/// The nation names as the reference frames show them, used without an install.
pub const COUNTRY_NAMES: [&str; 3] = ["San d'Oria", "Bastok", "Windurst"];
/// The race names as the reference frames show them.
pub const RACE_NAMES: [&str; 5] = ["Hume", "Elvaan", "Tarutaru", "Mithra", "Galka"];

/// The open criteria window kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriteriaKind {
    Name,
    Job,
    Country,
    Race,
    Level,
    MasterLevel,
    Rank,
}

impl CriteriaKind {
    /// The Search row label that opens this window.
    pub fn from_search_label(label: &str) -> Option<Self> {
        match label {
            "Name" => Some(Self::Name),
            "Job" => Some(Self::Job),
            "Country" => Some(Self::Country),
            "Race" => Some(Self::Race),
            "Level" => Some(Self::Level),
            "Master Level" => Some(Self::MasterLevel),
            "Rank" => Some(Self::Rank),
            _ => None,
        }
    }

    /// The title line of the level form.
    pub fn form_title(self) -> &'static str {
        match self {
            Self::MasterLevel => "Master Level",
            _ => "Level",
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self, Self::Job | Self::Country | Self::Race | Self::Rank)
    }
}

/// The focused control of the Name form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameFocus {
    #[default]
    Field,
    Ok,
    Cancel,
}

/// The focused control of a level form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RangeField {
    #[default]
    Min,
    Max,
    Ok,
    Cancel,
}

/// The open criteria window on the Search level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchCriteriaNav {
    pub kind: CriteriaKind,
    /// The selected row of a list window.
    pub list_cursor: usize,
    pub name_text: String,
    /// The Name field takes letters.
    pub name_editing: bool,
    pub name_focus: NameFocus,
    pub range_min: u8,
    pub range_max: u8,
    pub range_field: RangeField,
    /// A level form field takes Up and Down as number edits.
    pub range_numeric: bool,
}

impl SearchCriteriaNav {
    pub fn name(text: String, focus: NameFocus) -> Self {
        Self {
            kind: CriteriaKind::Name,
            list_cursor: 0,
            name_text: text,
            name_editing: false,
            name_focus: focus,
            range_min: LEVEL_MIN,
            range_max: LEVEL_MIN,
            range_field: RangeField::Min,
            range_numeric: false,
        }
    }

    pub fn list(kind: CriteriaKind, cursor: usize) -> Self {
        Self {
            kind,
            list_cursor: cursor.min(list_len(kind).saturating_sub(1)),
            name_text: String::new(),
            name_editing: false,
            name_focus: NameFocus::Field,
            range_min: LEVEL_MIN,
            range_max: LEVEL_MIN,
            range_field: RangeField::Min,
            range_numeric: false,
        }
    }

    pub fn range(kind: CriteriaKind, min: u8, max: u8, field: RangeField) -> Self {
        Self {
            kind,
            list_cursor: 0,
            name_text: String::new(),
            name_editing: false,
            name_focus: NameFocus::Field,
            range_min: min,
            range_max: max,
            range_field: field,
            range_numeric: false,
        }
    }

    fn range_bounds(&self) -> (u8, u8) {
        match self.kind {
            CriteriaKind::MasterLevel => (MASTER_LEVEL_MIN, MASTER_LEVEL_MAX),
            _ => (LEVEL_MIN, LEVEL_MAX),
        }
    }

    /// One Up, Down, Left, Right, Enter, Escape or letter on the open window.
    pub fn apply_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        match self.kind {
            CriteriaKind::Name => self.name_key(key),
            CriteriaKind::Job | CriteriaKind::Country | CriteriaKind::Race | CriteriaKind::Rank => {
                self.list_key(key)
            }
            CriteriaKind::Level | CriteriaKind::MasterLevel => self.range_key(key),
        }
    }

    fn list_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        let len = list_len(self.kind);
        match key {
            CriteriaKey::Up => {
                self.list_cursor = self.list_cursor.saturating_sub(1);
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                self.list_cursor = (self.list_cursor + 1).min(len.saturating_sub(1));
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.kind {
                CriteriaKind::Job => CriteriaOutcome::SubmitJob((self.list_cursor + 1) as u8),
                CriteriaKind::Country => CriteriaOutcome::SubmitCountry(self.list_cursor as u8),
                CriteriaKind::Race => CriteriaOutcome::SubmitRace(self.list_cursor as u8),
                CriteriaKind::Rank => CriteriaOutcome::SubmitRank(self.list_cursor as u8 + 1),
                _ => CriteriaOutcome::None,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }

    fn name_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        if self.name_editing {
            return match key {
                CriteriaKey::Text(letter) => {
                    if letter.is_ascii_alphabetic() && self.name_text.len() < NAME_MAX_LEN {
                        self.name_text.push(letter);
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Backspace => {
                    self.name_text.pop();
                    CriteriaOutcome::None
                }
                CriteriaKey::Confirm => {
                    self.name_editing = false;
                    self.name_focus = NameFocus::Field;
                    CriteriaOutcome::None
                }
                // Escape leaves the text field without closing the window.
                CriteriaKey::Cancel => {
                    self.name_editing = false;
                    CriteriaOutcome::None
                }
                _ => CriteriaOutcome::None,
            };
        }
        match key {
            CriteriaKey::Up => {
                if self.name_focus != NameFocus::Field {
                    self.name_focus = NameFocus::Field;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                if self.name_focus == NameFocus::Field {
                    self.name_focus = NameFocus::Ok;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Left => {
                if self.name_focus == NameFocus::Cancel {
                    self.name_focus = NameFocus::Ok;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Right => {
                if self.name_focus == NameFocus::Ok {
                    self.name_focus = NameFocus::Cancel;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.name_focus {
                NameFocus::Field => {
                    self.name_text.clear();
                    self.name_editing = true;
                    CriteriaOutcome::None
                }
                NameFocus::Ok => {
                    if self.name_text.is_empty() {
                        CriteriaOutcome::None
                    } else {
                        CriteriaOutcome::SubmitName(self.name_text.clone())
                    }
                }
                NameFocus::Cancel => CriteriaOutcome::Close,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }

    fn range_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        let (low, high) = self.range_bounds();
        if self.range_numeric {
            return match key {
                CriteriaKey::Up => {
                    match self.range_field {
                        RangeField::Min => {
                            self.range_min = self.range_min.saturating_add(1).min(high);
                            if self.range_min > self.range_max {
                                self.range_max = self.range_min;
                            }
                        }
                        RangeField::Max => {
                            self.range_max = self.range_max.saturating_add(1).min(high);
                        }
                        _ => {}
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Down => {
                    match self.range_field {
                        RangeField::Min => {
                            self.range_min = self.range_min.saturating_sub(1).max(low);
                        }
                        RangeField::Max => {
                            self.range_max = self.range_max.saturating_sub(1).max(low);
                            if self.range_max < self.range_min {
                                self.range_min = self.range_max;
                            }
                        }
                        _ => {}
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Right => {
                    if self.range_field == RangeField::Min {
                        self.range_field = RangeField::Max;
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Left => {
                    if self.range_field == RangeField::Max {
                        self.range_field = RangeField::Min;
                    }
                    CriteriaOutcome::None
                }
                // Enter exits numeric mode without submitting.
                CriteriaKey::Confirm => {
                    self.range_numeric = false;
                    CriteriaOutcome::None
                }
                // The first Escape exits numeric mode and keeps the values.
                CriteriaKey::Cancel => {
                    self.range_numeric = false;
                    CriteriaOutcome::None
                }
                _ => CriteriaOutcome::None,
            };
        }
        match key {
            CriteriaKey::Up => {
                self.range_field = match self.range_field {
                    RangeField::Cancel => RangeField::Max,
                    _ => RangeField::Min,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                self.range_field = match self.range_field {
                    RangeField::Min | RangeField::Ok => RangeField::Ok,
                    RangeField::Max | RangeField::Cancel => RangeField::Cancel,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Left => {
                self.range_field = match self.range_field {
                    RangeField::Cancel => RangeField::Ok,
                    RangeField::Max => RangeField::Min,
                    other => other,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Right => {
                self.range_field = match self.range_field {
                    RangeField::Min => RangeField::Max,
                    RangeField::Ok => RangeField::Cancel,
                    other => other,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.range_field {
                RangeField::Min | RangeField::Max => {
                    self.range_numeric = true;
                    CriteriaOutcome::None
                }
                RangeField::Ok => match self.kind {
                    CriteriaKind::Level => {
                        CriteriaOutcome::SubmitLevels(self.range_min, self.range_max)
                    }
                    CriteriaKind::MasterLevel => {
                        CriteriaOutcome::SubmitMasterLevels(self.range_min, self.range_max)
                    }
                    _ => CriteriaOutcome::None,
                },
                RangeField::Cancel => CriteriaOutcome::Close,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }
}

/// One logical key on a criteria window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriteriaKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    Backspace,
    Text(char),
}

/// What a key does to the open criteria window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CriteriaOutcome {
    None,
    /// Close the window and return to the Search rows or the refine menu.
    Close,
    SubmitName(String),
    SubmitJob(u8),
    SubmitLevels(u8, u8),
    /// The nation row index.
    SubmitCountry(u8),
    /// The race row index.
    SubmitRace(u8),
    /// The mission rank, from 1.
    SubmitRank(u8),
    SubmitMasterLevels(u8, u8),
}

/// The Unity leaders, ids 1 through 11.
pub const UNITY_LEADERS: usize = 11;
/// Unity list rows: the player's own Unity, then every leader.
pub const UNITY_PICK_ROWS: usize = UNITY_LEADERS + 1;
/// Current Area, Current Region and All Areas.
pub const MONSTROSITY_PICK_ROWS: usize = 3;

/// A Search row that opens a list and sends when a row is picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchPickKind {
    Unity,
    Monstrosity,
    Comment,
}

impl SearchPickKind {
    /// The Search row label that opens this list.
    pub fn from_search_label(label: &str) -> Option<Self> {
        match label {
            "Unity" => Some(Self::Unity),
            "Monstrosity" => Some(Self::Monstrosity),
            "Comment" => Some(Self::Comment),
            _ => None,
        }
    }

    /// The number of rows the list holds.
    pub fn rows(self) -> usize {
        match self {
            Self::Unity => UNITY_PICK_ROWS,
            Self::Monstrosity => MONSTROSITY_PICK_ROWS,
            Self::Comment => Genre::ALL.len(),
        }
    }
}

/// The open pick list on the Search level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchPickNav {
    pub kind: SearchPickKind,
    pub focus: ListFocus,
}

impl SearchPickNav {
    pub fn new(kind: SearchPickKind) -> Self {
        Self {
            kind,
            focus: ListFocus::default(),
        }
    }

    /// One Down or Up press.
    pub fn step(&mut self, down: bool) {
        self.step_of(down, self.kind.rows());
    }

    /// One Down or Up press in a list of `rows` rows.
    pub fn step_of(&mut self, down: bool, rows: usize) {
        self.focus = self.focus.step(down, rows);
    }
}

/// The number of rows a list criterion draws.
pub fn list_len(kind: CriteriaKind) -> usize {
    match kind {
        CriteriaKind::Job => JOB_COUNT,
        CriteriaKind::Country => COUNTRY_NAMES.len(),
        CriteriaKind::Race => RACE_NAMES.len(),
        CriteriaKind::Rank => 10,
        _ => 0,
    }
}

pub const COMMENT_LINES: usize = 3;
pub const COMMENT_LINE_LETTERS: usize = 40;

/// The comment box: three lines of up to forty letters and a caret line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentDraft {
    pub lines: [String; COMMENT_LINES],
    pub caret_line: usize,
}

impl CommentDraft {
    /// Adds a printable ASCII letter at the end of the caret line.
    pub fn type_letter(&mut self, letter: char) {
        let line = &mut self.lines[self.caret_line];
        if (' '..='~').contains(&letter) && line.len() < COMMENT_LINE_LETTERS {
            line.push(letter);
        }
    }

    /// Erases the last letter of the caret line. An empty line keeps the
    /// caret; Backspace does not join lines.
    pub fn erase(&mut self) {
        self.lines[self.caret_line].pop();
    }

    /// Moves the caret to the start of the next line. The last line keeps it.
    pub fn next_line(&mut self) {
        self.caret_line = (self.caret_line + 1).min(COMMENT_LINES - 1);
    }

    /// Loads the server's stored comment: three lines of forty letters with
    /// trailing padding removed, and the caret on line 1 (docs/bazaar-observations.md).
    pub fn from_stored(message: &str) -> Self {
        let mut lines = [String::new(), String::new(), String::new()];
        for (index, line) in lines.iter_mut().enumerate() {
            let start = index * COMMENT_LINE_LETTERS;
            if start >= message.len() {
                break;
            }
            let end = (start + COMMENT_LINE_LETTERS).min(message.len());
            let Some(chunk) = message.get(start..end) else {
                break;
            };
            *line = chunk.trim_end().to_string();
        }
        Self {
            lines,
            caret_line: 0,
        }
    }

    /// The text the server stores: every line padded with spaces to forty
    /// letters. The reference stored 'Survey goods' as 120 characters.
    pub fn message(&self) -> String {
        self.lines
            .iter()
            .map(|line| format!("{line:<COMMENT_LINE_LETTERS$}"))
            .collect()
    }
}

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
    pub draft: CommentDraft,
}

impl Default for SearchCommentNav {
    fn default() -> Self {
        Self {
            stage: SearchCommentStage::Genres,
            genre: Genre::ExpParty,
            genre_cursor: 0,
            subtype_cursor: 0,
            draft: CommentDraft::default(),
        }
    }
}

impl SearchCommentNav {
    pub fn selected_genre(&self) -> Genre {
        Genre::from_index(self.genre_cursor).unwrap_or(Genre::ExpParty)
    }

    pub fn selected_subtype(&self) -> Subtype {
        self.genre
            .only_subtype()
            .or_else(|| Subtype::from_index(self.subtype_cursor))
            .unwrap_or(Subtype::SeekParty)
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

    /// Enter on the current stage. A genre with subtype rows opens the subtype
    /// list; a subtype or a genre without a list opens the editor on `stored`.
    pub fn confirm(&mut self, stored: [String; 3]) -> bool {
        match self.stage {
            SearchCommentStage::Genres => {
                self.genre = self.selected_genre();
                self.subtype_cursor = 0;
                if self.genre.only_subtype().is_some() {
                    self.open_editor(stored);
                } else {
                    self.stage = SearchCommentStage::Subtypes;
                }
                true
            }
            SearchCommentStage::Subtypes => {
                self.open_editor(stored);
                true
            }
            SearchCommentStage::Editor => false,
        }
    }

    fn open_editor(&mut self, stored: [String; 3]) {
        self.draft = CommentDraft {
            lines: stored,
            caret_line: 0,
        };
        self.stage = SearchCommentStage::Editor;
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

    /// Returns from the editor to the list that opened it after a submission.
    pub fn close_editor(&mut self) {
        self.stage = self.list_stage();
    }

    /// The list the editor belongs to.
    pub fn list_stage(&self) -> SearchCommentStage {
        match self.genre.only_subtype() {
            Some(_) => SearchCommentStage::Genres,
            None => SearchCommentStage::Subtypes,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_genre_without_a_subtype_list_opens_the_editor_and_returns_to_the_genres() {
        for (genre, subtype) in [
            (Genre::LookingForFriends, Subtype::SeekParty),
            (Genre::Others, Subtype::Other),
        ] {
            let mut nav = SearchCommentNav {
                genre_cursor: genre.index(),
                ..Default::default()
            };
            assert!(nav.confirm(Default::default()));
            assert_eq!(nav.stage, SearchCommentStage::Editor);
            assert_eq!((nav.genre, nav.selected_subtype()), (genre, subtype));
            nav.close_editor();
            assert_eq!(nav.stage, SearchCommentStage::Genres);
            assert_eq!(nav.genre_cursor, genre.index());
        }
    }

    #[test]
    fn every_other_genre_opens_the_editor_from_each_subtype_row() {
        for genre in Genre::ALL {
            if genre.only_subtype().is_some() {
                continue;
            }
            for subtype in Subtype::ALL {
                let mut nav = SearchCommentNav {
                    genre_cursor: genre.index(),
                    ..Default::default()
                };
                assert!(nav.confirm(Default::default()));
                assert_eq!(nav.stage, SearchCommentStage::Subtypes);
                for _ in 0..subtype.index() {
                    nav.step(true);
                }
                assert!(nav.confirm(Default::default()));
                assert_eq!((nav.genre, nav.selected_subtype()), (genre, subtype));
                nav.close_editor();
                assert_eq!(nav.stage, SearchCommentStage::Subtypes);
            }
        }
    }

    #[test]
    fn stored_comment_loads_trimmed_with_the_caret_on_line_one() {
        let stored = format!("{:<40}{:<40}{:<40}", "Survey goods", "line two", "");
        let draft = CommentDraft::from_stored(&stored);
        assert_eq!(draft.lines, ["Survey goods", "line two", ""]);
        assert_eq!(draft.caret_line, 0);
        assert_eq!(draft.message(), stored);
    }

    #[test]
    fn an_empty_or_unpadded_comment_loads_the_lines_it_holds() {
        assert_eq!(CommentDraft::from_stored("").lines, ["", "", ""]);
        let draft = CommentDraft::from_stored("only one line");
        assert_eq!(draft.lines, ["only one line", "", ""]);
    }
}

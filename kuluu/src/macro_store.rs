//! Retail macro files. The reference reads and writes
//! them in `<install>/USER/<char id>/`: `mcr{n}.dat` per set (n = book * 10 + set, `mcr.dat` for 0),
//! `mcr.ttl`/`mcr_2.ttl` for the book names, `mcr.sys` for the active book and
//! set. Each file starts with a u32 version, a u32, and the MD5 of the rest. Text is in the game's coding
//! (`ffxi_proto::text`), and a later save writes the same bytes back.
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use bevy::prelude::{
    in_state, App, AppExit, IntoScheduleConfigs, Last, MessageReader, OnExit, Plugin, Res, ResMut,
    Resource, Update,
};
use ffxi_dat::DatRoot;
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::macro_bar::{
    Macro, MacroLibrary, BOOKS, MACROS_PER_SET, MACRO_LINES, SETS_PER_BOOK,
};
use kuluu_render::snapshot::SceneState;
use kuluu_snapshot::Stage;

use crate::view_native::AppPhase;

const HEADER_LEN: usize = 24;
const LINE_LEN: usize = 61;
const NAME_LEN: usize = 10;
const MACRO_LEN: usize = 4 + MACRO_LINES * LINE_LEN + NAME_LEN;
pub const SET_FILE_LEN: usize = HEADER_LEN + MACROS_PER_SET * MACRO_LEN;
const BOOK_NAME_LEN: usize = 16;
const BOOKS_PER_TITLE_FILE: usize = 20;

fn field_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    ffxi_proto::text::decode_stored(&bytes[..end])
}

fn body(bytes: &[u8], expected_len: usize) -> Result<&[u8]> {
    if bytes.len() != expected_len {
        bail!("expected {expected_len} bytes, found {}", bytes.len());
    }
    Ok(&bytes[HEADER_LEN..])
}

/// Decode one `mcr{n}.dat`: 20 macros, Ctrl1-0 then Alt1-0.
pub fn decode_set(bytes: &[u8]) -> Result<Vec<Macro>> {
    let body = body(bytes, SET_FILE_LEN)?;
    Ok(body
        .as_chunks::<MACRO_LEN>()
        .0
        .iter()
        .map(|m| {
            let mut lines: [String; MACRO_LINES] = Default::default();
            for (i, line) in lines.iter_mut().enumerate() {
                let at = 4 + i * LINE_LEN;
                *line = field_text(&m[at..at + LINE_LEN]);
            }
            Macro {
                name: field_text(&m[4 + MACRO_LINES * LINE_LEN..]),
                lines,
            }
        })
        .collect())
}

/// Header bytes 4..8 differ between files the reference writes, even in one
/// save. The reference loaded a set with this
/// value; their meaning is unobserved.
pub(crate) const HEADER_TAG: [u8; 4] = [0x5b, 0x84, 0xa8, 0xc4];

fn field_bytes(text: &str, field_len: usize) -> Vec<u8> {
    let mut bytes = ffxi_proto::text::encode_within(text, field_len - 1).0;
    bytes.resize(field_len, 0);
    bytes
}

pub(crate) fn md5_of(bytes: &[u8]) -> [u8; 16] {
    use md5::{Digest, Md5};
    Md5::digest(bytes).into()
}

/// Encode one set the way the reference writes `mcr{n}.dat`.
pub fn encode_set(macros: &[Macro]) -> Vec<u8> {
    let mut body = Vec::with_capacity(SET_FILE_LEN - HEADER_LEN);
    for slot in 0..MACROS_PER_SET {
        let m = macros.get(slot).cloned().unwrap_or_default();
        body.extend_from_slice(&[0; 4]);
        for line in &m.lines {
            body.extend(field_bytes(line, LINE_LEN));
        }
        body.extend(field_bytes(&m.name, NAME_LEN));
    }
    let mut bytes = Vec::with_capacity(SET_FILE_LEN);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&HEADER_TAG);
    bytes.extend_from_slice(&md5_of(&body));
    bytes.extend(body);
    bytes
}

/// Encode `mcr.ttl` or `mcr_2.ttl`: 20 book names.
pub fn encode_book_names(names: &[String]) -> Vec<u8> {
    let mut body = Vec::with_capacity(BOOKS_PER_TITLE_FILE * BOOK_NAME_LEN);
    for slot in 0..BOOKS_PER_TITLE_FILE {
        let name = names.get(slot).map(String::as_str).unwrap_or("");
        body.extend(field_bytes(name, BOOK_NAME_LEN));
    }
    let mut bytes = Vec::with_capacity(HEADER_LEN + body.len());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&HEADER_TAG);
    bytes.extend_from_slice(&md5_of(&body));
    bytes.extend(body);
    bytes
}

/// Decode `mcr.ttl` or `mcr_2.ttl`: 20 book names.
pub fn decode_book_names(bytes: &[u8]) -> Result<Vec<String>> {
    let body = body(bytes, HEADER_LEN + BOOKS_PER_TITLE_FILE * BOOK_NAME_LEN)?;
    Ok(body
        .as_chunks::<BOOK_NAME_LEN>()
        .0
        .iter()
        .map(|name| field_text(name))
        .collect())
}

pub fn set_file_name(index: u16) -> String {
    if index == 0 {
        "mcr.dat".to_string()
    } else {
        format!("mcr{index}.dat")
    }
}

/// The character's USER folder under the install, named by the character id
/// in lowercase hex as the reference names it (`USER/a` for 10, `USER/1f`
/// for 31 in the 30261102_0 install).
pub fn user_dir(install: &Path, char_id: u32) -> PathBuf {
    install.join("USER").join(format!("{char_id:x}"))
}

/// Read every saved set and the book names. Missing files are empty sets;
/// a damaged file is skipped with a warning so the rest still load.
pub fn load_library(dir: &Path, char_id: u32) -> MacroLibrary {
    let mut library = MacroLibrary {
        char_id: Some(char_id),
        ..Default::default()
    };
    let sets = u16::from(BOOKS) * u16::from(kuluu_render::hud::macro_bar::SETS_PER_BOOK);
    for index in 0..sets {
        let path = dir.join(set_file_name(index));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match decode_set(&bytes) {
            Ok(set) => {
                library.sets.insert(index, set);
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "macros: skipped set file")
            }
        }
    }
    for file in ["mcr.ttl", "mcr_2.ttl"] {
        let path = dir.join(file);
        let names = std::fs::read(&path)
            .ok()
            .map(|bytes| decode_book_names(&bytes))
            .transpose()
            .unwrap_or_else(|e| {
                tracing::warn!(path = %path.display(), error = %e, "macros: skipped book names");
                None
            })
            .unwrap_or_else(|| vec![String::new(); BOOKS_PER_TITLE_FILE]);
        library.book_names.extend(names);
    }
    library
}

/// The reset notice the reference prints when a set file is 0..24 bytes.
/// Errors table record 200 (file id 55646, ROM/165/70.DAT, d_msg XOR 0xFF;
/// survey-485f-h23, e1c4-wq). Used when no DAT root is loaded.
pub const CORRUPTION_NOTICE_FALLBACK: &str =
    "Macro Book %u Set %u contains invalid data and has been reset.";

/// The errors-table record that holds the reset notice.
const CORRUPTION_NOTICE_RECORD: u16 = 200;

/// The reset notice template from the client's errors table.
pub fn corruption_template(root: Option<&DatRoot>) -> String {
    root.and_then(|root| {
        ffxi_dat::MenuTextTable::open_from_root(root, ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID)
            .get(CORRUPTION_NOTICE_RECORD)
            .map(str::to_owned)
    })
    .unwrap_or_else(|| CORRUPTION_NOTICE_FALLBACK.to_string())
}

/// Fill the 1-based book and set into the notice template.
pub fn corruption_notice(template: &str, book: u8, set: u8) -> String {
    let book = u16::from(book) + 1;
    let set = u16::from(set) + 1;
    template
        .replacen("%u", &book.to_string(), 1)
        .replacen("%u", &set.to_string(), 1)
}

/// The reference prints the notice to the chat log mode 123.
fn notice_line(text: String) -> kuluu_snapshot::ChatLine {
    kuluu_snapshot::ChatLine {
        channel: kuluu_snapshot::ChatChannel::GameMessage {
            log_mode: Some(crate::view_native::command_surface::ERROR_MESSAGE_CHAT_MODE),
        },
        text,
        ..Default::default()
    }
}

fn print_corruption_notice(
    scene_state: &mut SceneState,
    root: Option<&DatRoot>,
    book: u8,
    set: u8,
) {
    let template = corruption_template(root);
    let text = corruption_notice(&template, book, set);
    scene_state.push_local_toast(notice_line(text));
}

/// How a set file reads, as f_101b9bc0 classifies it (survey-485f-h23).
enum SetFile {
    Missing,
    /// 0..24 bytes: status 2, the reset notice.
    Corrupt,
    /// Bad header version or an unexpected body size: silent reset.
    Invalid,
    Valid(Vec<Macro>),
}

fn read_set_file(path: &Path) -> SetFile {
    let Ok(bytes) = std::fs::read(path) else {
        return SetFile::Missing;
    };
    if bytes.len() <= HEADER_LEN {
        return SetFile::Corrupt;
    }
    let version = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if version != 1 {
        return SetFile::Invalid;
    }
    match decode_set(&bytes) {
        Ok(set) => SetFile::Valid(set),
        Err(_) => SetFile::Invalid,
    }
}

fn write_set_file(dir: &Path, index: u16, macros: &[Macro]) -> std::io::Result<()> {
    let path = dir.join(set_file_name(index));
    crate::atomic_file::write_atomically(&path, &encode_set(macros))
}

/// Load one book/set from its file into the library. A 0..24 byte file prints
/// the notice; set index 0 then holds the client default set without a write,
/// and any other index clears and saves the 7624-byte empty set at once.
/// Missing and invalid files load silently.
fn read_into_library(
    dir: &Path,
    root: Option<&DatRoot>,
    library: &mut MacroLibrary,
    scene_state: &mut SceneState,
    book: u8,
    set: u8,
    at_login: bool,
) {
    let index = MacroLibrary::set_index(book, set);
    match read_set_file(&dir.join(set_file_name(index))) {
        SetFile::Missing => {
            if at_login && index == 0 {
                library.sets.insert(0, MacroLibrary::default_set());
            } else {
                library.sets.remove(&index);
            }
        }
        SetFile::Corrupt => {
            print_corruption_notice(scene_state, root, book, set);
            if index == 0 {
                library.sets.insert(0, MacroLibrary::default_set());
            } else {
                library.sets.remove(&index);
                let reset = (!library.read_only).then(|| write_set_file(dir, index, &[]));
                if let Some(Err(e)) = reset {
                    tracing::warn!(
                        path = %dir.join(set_file_name(index)).display(),
                        error = %e,
                        "macros: reset save failed"
                    );
                }
            }
        }
        SetFile::Invalid => {
            if at_login && index == 0 {
                library.sets.insert(0, MacroLibrary::default_set());
            } else {
                library.sets.remove(&index);
            }
        }
        SetFile::Valid(set) => {
            library.sets.insert(index, set);
        }
    }
}

const ACTIVE_FILE: &str = "mcr.sys";

/// What `mcr.sys` stores for one set index: the value after the header is
/// twice `book * 10 + set`, both zero-based
/// (docs/macro-style-lock-and-active-set-save-paired-implement-084c-w231-20261224.json).
const ACTIVE_VALUE_PER_INDEX: u32 = 2;

/// Encode `mcr.sys` for the set `index`. `tag` is header bytes 4..8.
fn encode_active(tag: [u8; 4], index: u16) -> Vec<u8> {
    let body = (u32::from(index) * ACTIVE_VALUE_PER_INDEX).to_le_bytes();
    let mut bytes = Vec::with_capacity(HEADER_LEN + body.len());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&tag);
    bytes.extend_from_slice(&md5_of(&body));
    bytes.extend_from_slice(&body);
    bytes
}

/// Save the active set, keeping the header bytes 4..8 of an existing file
/// because their meaning is unobserved.
fn write_active_index(dir: &Path, index: u16) -> std::io::Result<()> {
    let path = dir.join(ACTIVE_FILE);
    let tag = std::fs::read(&path)
        .ok()
        .and_then(|bytes| bytes.get(4..8).and_then(|tag| tag.try_into().ok()))
        .unwrap_or(HEADER_TAG);
    crate::atomic_file::write_atomically(&path, &encode_active(tag, index))
}

/// The active set index from `mcr.sys`, selecting the set loaded at login.
fn read_active_index(dir: &Path) -> Option<u16> {
    let bytes = std::fs::read(dir.join(ACTIVE_FILE)).ok()?;
    if bytes.len() < HEADER_LEN + 4 {
        return None;
    }
    let version = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if version != 1 {
        return None;
    }
    let index = u32::from_le_bytes([
        bytes[HEADER_LEN],
        bytes[HEADER_LEN + 1],
        bytes[HEADER_LEN + 2],
        bytes[HEADER_LEN + 3],
    ]) / ACTIVE_VALUE_PER_INDEX;
    let max = u32::from(BOOKS) * u32::from(SETS_PER_BOOK);
    u16::try_from(index).ok().filter(|i| u32::from(*i) < max)
}

/// Switch the active book and/or set, saving the current set to its file
/// first unless the library is read-only, then reading the target file
/// (survey-485f-h23 f_101a2890).
pub fn switch_macro_set(
    dir: &Path,
    root: Option<&DatRoot>,
    library: &mut MacroLibrary,
    scene_state: &mut SceneState,
    book: Option<u8>,
    set: Option<u8>,
) {
    let current = MacroLibrary::set_index(library.book, library.set);
    let macros = library.sets.get(&current).cloned().unwrap_or_default();
    let saved = (!library.read_only).then(|| write_set_file(dir, current, &macros));
    if let Some(Err(e)) = saved {
        tracing::warn!(
            path = %dir.join(set_file_name(current)).display(),
            error = %e,
            "macros: save failed"
        );
    }
    library.book = book.unwrap_or(library.book).min(BOOKS - 1);
    library.set = set.unwrap_or(library.set).min(SETS_PER_BOOK - 1);
    let (book, set) = (library.book, library.set);
    read_into_library(dir, root, library, scene_state, book, set, false);
}

/// Load one character's library at login. The active set comes from
/// `mcr.sys`, or Book01 Set1 when that file is absent. The active set is
/// read again with login rules: a missing `mcr.dat` fills the default set
/// and a 0..24 byte active set file prints the reset notice (reference
/// observations, docs/macro-corruption-text-paired-observations-20261201.json).
fn load_at_login(
    dir: &Path,
    root: Option<&DatRoot>,
    char_id: u32,
    scene_state: &mut SceneState,
    read_only: bool,
) -> MacroLibrary {
    let mut loaded = load_library(dir, char_id);
    loaded.read_only = read_only;
    if let Some(index) = read_active_index(dir) {
        loaded.book = (index / u16::from(SETS_PER_BOOK)) as u8;
        loaded.set = (index % u16::from(SETS_PER_BOOK)) as u8;
    }
    let (book, set) = (loaded.book, loaded.set);
    read_into_library(dir, root, &mut loaded, scene_state, book, set, true);
    loaded
}

/// Load the character's macros on login or character switch.
pub fn sync_macro_library(
    mut scene_state: ResMut<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut library: ResMut<MacroLibrary>,
    writes: Option<Res<MacroWrites>>,
) {
    let read_only = writes.is_none();
    if library.read_only != read_only {
        library.read_only = read_only;
    }
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if library.char_id == Some(id) {
        return;
    }
    let Some(root) = dat_root.0.as_deref() else {
        *library = MacroLibrary {
            char_id: Some(id),
            read_only,
            ..Default::default()
        };
        return;
    };
    let dir = user_dir(root.root(), id);
    *library = load_at_login(&dir, Some(root), id, &mut scene_state, read_only);
}

fn save_book_names(dir: &Path, names: &[String]) -> std::io::Result<()> {
    for (file, offset) in [("mcr.ttl", 0usize), ("mcr_2.ttl", BOOKS_PER_TITLE_FILE)] {
        let end = (offset + BOOKS_PER_TITLE_FILE).min(names.len());
        let slice = names.get(offset..end).unwrap_or(&[]);
        let path = dir.join(file);
        crate::atomic_file::write_atomically(&path, &encode_book_names(slice))?;
    }
    Ok(())
}

/// Write the sets and book names the editor changed, atomically, to the
/// character's folder.
pub fn save_dirty_sets(dat_root: Res<ItemDatRoot>, mut library: ResMut<MacroLibrary>) {
    if library.dirty.is_empty() && !library.book_names_dirty {
        return;
    }
    let (Some(root), Some(id)) = (dat_root.0.as_deref(), library.char_id) else {
        return;
    };
    let dir = user_dir(root.root(), id);
    for index in std::mem::take(&mut library.dirty) {
        let set = library.sets.get(&index).cloned().unwrap_or_default();
        let path = dir.join(set_file_name(index));
        let written = crate::atomic_file::write_atomically(&path, &encode_set(&set));
        if let Err(e) = written {
            tracing::warn!(path = %path.display(), error = %e, "macros: save failed");
        }
    }
    if std::mem::take(&mut library.book_names_dirty) {
        if let Err(e) = save_book_names(&dir, &library.book_names) {
            tracing::warn!(dir = %dir.display(), error = %e, "macros: save names failed");
        }
    }
}

/// The reference wrote `mcr.sys` at zone change, `/logout` and `/shutdown`,
/// and not when a book or set was chosen or the macro menus closed.
fn save_active(dat_root: &ItemDatRoot, library: &MacroLibrary) {
    let (Some(root), Some(id)) = (dat_root.0.as_deref(), library.char_id) else {
        return;
    };
    let dir = user_dir(root.root(), id);
    let index = MacroLibrary::set_index(library.book, library.set);
    if let Err(e) = write_active_index(&dir, index) {
        tracing::warn!(dir = %dir.display(), error = %e, "macros: save active set failed");
    }
}

/// The character and zone generation last seen in a zone, cleared when the
/// session ends so a relog is not taken for a zone change.
#[derive(Resource, Debug, Default)]
struct ArrivedZone(Option<(u32, u64)>);

impl ArrivedZone {
    /// Records an arrival and returns true when the same character was last
    /// seen in an earlier zone.
    fn changed(&mut self, id: u32, generation: u64) -> bool {
        let before = self.0.replace((id, generation));
        before.is_some_and(|(seen, at)| seen == id && at != generation)
    }
}

fn save_active_on_zone_change(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    library: Res<MacroLibrary>,
    mut arrived: ResMut<ArrivedZone>,
) {
    let snapshot = &scene_state.snapshot;
    if snapshot.stage != Stage::InZone {
        return;
    }
    let Some(id) = library
        .char_id
        .filter(|id| snapshot.self_char_id == Some(*id))
    else {
        return;
    };
    if arrived.changed(id, snapshot.zone_generation) {
        save_active(&dat_root, &library);
    }
}

/// Leaving the game for the launcher: `/logout`, or a server that ended the
/// session.
fn save_active_on_leave(
    dat_root: Res<ItemDatRoot>,
    library: Res<MacroLibrary>,
    mut arrived: ResMut<ArrivedZone>,
) {
    arrived.0 = None;
    save_active(&dat_root, &library);
}

/// `/shutdown`, `/exit` and closing the window write `AppExit` while the game
/// phase is still current, so the state exit never runs for them.
fn save_active_on_app_exit(
    mut exit: MessageReader<AppExit>,
    dat_root: Res<ItemDatRoot>,
    library: Res<MacroLibrary>,
) {
    if exit.read().count() > 0 {
        save_active(&dat_root, &library);
    }
}

/// Present when the composition writes macro files.
#[derive(Resource)]
pub struct MacroWrites;

/// Host storage for the macro palette: the retail files in the install's
/// USER folder, shared with the reference as retail shares them. This member
/// loads them; [`MacroPersistencePlugin`] writes them. Without that member the
/// library is read-only.
pub struct MacroStorePlugin;

impl Plugin for MacroStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MacroLibrary>()
            .add_systems(Update, sync_macro_library.run_if(has_dat_root));
    }
}

/// The writer of the macro files: edited sets and book names, and the active set.
/// The set that [`switch_macro_set`] leaves is written there, when this member is
/// composed.
pub struct MacroPersistencePlugin;

impl Plugin for MacroPersistencePlugin {
    fn build(&self, app: &mut App) {
        // Save before a character switch reloads the library, so edits made
        // in the frame of the switch land in the previous character's folder.
        app.insert_resource(MacroWrites)
            .init_resource::<MacroLibrary>()
            .init_resource::<ArrivedZone>()
            .add_systems(
                Update,
                (
                    save_dirty_sets.before(sync_macro_library),
                    save_active_on_zone_change.after(sync_macro_library),
                )
                    .run_if(has_dat_root),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                save_active_on_leave.run_if(has_dat_root),
            )
            .add_systems(
                Last,
                save_active_on_app_exit
                    .in_set(bevy::app::OnAppExitSystems)
                    .run_if(in_state(AppPhase::InGame))
                    .run_if(has_dat_root),
            );
    }
}

fn has_dat_root(root: Option<Res<ItemDatRoot>>) -> bool {
    root.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_set_keeps_the_reference_line_bytes() {
        let stored: [&[u8]; 3] = [b"/s \xFD\x02\x02\x01\x11\xFD", b"/s caf\x85\xC8", b"/s ??"];
        let mut bytes = set_file(&[]);
        for (i, line) in stored.iter().enumerate() {
            let at = HEADER_LEN + 4 + i * LINE_LEN;
            bytes[at..at + line.len()].copy_from_slice(line);
        }
        let set = decode_set(&bytes).unwrap();
        assert_eq!(set[0].lines[1], "/s caf\u{e9}");
        assert_eq!(encode_set(&set)[HEADER_LEN..], bytes[HEADER_LEN..]);
    }

    fn set_file(macros: &[(usize, &str, &[&str])]) -> Vec<u8> {
        let mut bytes = vec![0u8; SET_FILE_LEN];
        bytes[0] = 1;
        for &(slot, name, lines) in macros {
            let at = HEADER_LEN + slot * MACRO_LEN;
            for (i, line) in lines.iter().enumerate() {
                let l = at + 4 + i * LINE_LEN;
                bytes[l..l + line.len()].copy_from_slice(line.as_bytes());
            }
            let n = at + 4 + MACRO_LINES * LINE_LEN;
            bytes[n..n + name.len()].copy_from_slice(name.as_bytes());
        }
        bytes
    }

    /// The layout read from USER/6/mcr.dat (findings): Ctrl1 "Find", Alt5 JoinPT lines.
    #[test]
    fn decodes_names_and_lines_by_slot() {
        let bytes = set_file(&[
            (0, "Find", &["/party <t> sighted!"]),
            (14, "JoinPT", &["/join", "/wait 3"]),
        ]);
        let set = decode_set(&bytes).unwrap();
        assert_eq!(set.len(), 20);
        assert_eq!(set[0].name, "Find");
        assert_eq!(set[0].lines[0], "/party <t> sighted!");
        assert_eq!(set[14].lines[1], "/wait 3");
        assert!(set[4].is_empty());
    }

    /// A saved set decodes to what was stored, with a valid MD5 header.
    #[test]
    fn encoded_sets_round_trip_with_md5() {
        let mut set = vec![Macro::default(); MACROS_PER_SET];
        set[14].name = "KTé".to_string();
        set[14].lines[0] = "/echo kuluu macro".to_string();
        for (i, line) in set[3].lines.iter_mut().enumerate() {
            *line = format!("/echo L{}", i + 1);
        }
        let bytes = encode_set(&set);
        assert_eq!(bytes.len(), SET_FILE_LEN);
        assert_eq!(&bytes[..8], &[1, 0, 0, 0, 0x5b, 0x84, 0xa8, 0xc4]);
        assert_eq!(&bytes[8..24], &md5_of(&bytes[24..]));
        assert_eq!(decode_set(&bytes).unwrap(), set);
    }

    #[test]
    fn rejects_a_short_file() {
        assert!(decode_set(&[0u8; 100]).is_err());
    }

    #[test]
    fn set_files_are_numbered_by_book_and_set() {
        assert_eq!(set_file_name(0), "mcr.dat");
        assert_eq!(set_file_name(9), "mcr9.dat");
        assert_eq!(set_file_name(10), "mcr10.dat");
    }

    #[test]
    fn library_loads_saved_sets_and_book_names() {
        let dir = std::env::temp_dir().join(format!("kuluu-macros-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("mcr9.dat"),
            set_file(&[(14, "KT", &["/echo kuluu macro"])]),
        )
        .unwrap();
        let mut ttl = vec![0u8; HEADER_LEN + 20 * BOOK_NAME_LEN];
        ttl[HEADER_LEN..HEADER_LEN + 6].copy_from_slice(b"Book01");
        ttl[HEADER_LEN + 16..HEADER_LEN + 21].copy_from_slice(b"Melee");
        std::fs::write(dir.join("mcr.ttl"), ttl).unwrap();

        let mut library = load_library(&dir, 6);
        assert_eq!(library.char_id, Some(6));
        assert_eq!(library.sets.len(), 1);
        assert_eq!(library.book_names.len(), 40);
        assert_eq!(library.book_name(1), "Melee");
        assert_eq!(library.book_name(25), "Book26");
        library.set = 9;
        assert_eq!(library.active_macro(14).unwrap().name, "KT");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kuluu-macros-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The notice names the 1-based book and set (survey-485f-w31 R1).
    #[test]
    fn corruption_notice_names_book_and_set_from_one() {
        assert_eq!(
            corruption_notice(CORRUPTION_NOTICE_FALLBACK, 0, 1),
            "Macro Book 1 Set 2 contains invalid data and has been reset."
        );
        assert_eq!(
            corruption_notice(CORRUPTION_NOTICE_FALLBACK, 39, 9),
            "Macro Book 40 Set 10 contains invalid data and has been reset."
        );
    }

    /// A 0..24 byte mcr.dat (index 0) prints the notice and shows the client
    /// default set without writing the file (R2).
    #[test]
    fn corrupt_index_zero_loads_the_default_set_without_writing() {
        let dir = temp_dir("corrupt-zero");
        std::fs::write(dir.join("mcr.dat"), [0u8; 10]).unwrap();
        let mut library = load_library(&dir, 6);
        let mut scene = SceneState::default();
        read_into_library(&dir, None, &mut library, &mut scene, 0, 0, false);
        let lines: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            lines,
            ["Macro Book 1 Set 1 contains invalid data and has been reset."]
        );
        assert_eq!(library.sets.get(&0), Some(&MacroLibrary::default_set()));
        assert_eq!(std::fs::read(dir.join("mcr.dat")).unwrap().len(), 10);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A 0..24 byte mcr1.dat (index 1) prints the notice, clears the set and
    /// rewrites it to the 7624-byte empty set at once (R1).
    #[test]
    fn corrupt_set_clears_and_rewrites_the_file() {
        let dir = temp_dir("corrupt-set");
        std::fs::write(dir.join("mcr1.dat"), [0u8; 10]).unwrap();
        let mut library = load_library(&dir, 6);
        let mut scene = SceneState::default();
        read_into_library(&dir, None, &mut library, &mut scene, 0, 1, false);
        let lines: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            lines,
            ["Macro Book 1 Set 2 contains invalid data and has been reset."]
        );
        assert!(!library.sets.contains_key(&1));
        let bytes = std::fs::read(dir.join("mcr1.dat")).unwrap();
        assert_eq!(bytes.len(), SET_FILE_LEN);
        assert!(decode_set(&bytes).unwrap().iter().all(Macro::is_empty));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A missing file or a file longer than 24 bytes with a bad size resets
    /// silently.
    #[test]
    fn missing_and_truncated_files_reset_silently() {
        let dir = temp_dir("silent");
        let mut library = load_library(&dir, 6);
        let mut scene = SceneState::default();
        read_into_library(&dir, None, &mut library, &mut scene, 0, 1, false);
        std::fs::write(dir.join("mcr2.dat"), vec![0u8; 3000]).unwrap();
        read_into_library(&dir, None, &mut library, &mut scene, 0, 2, false);
        assert!(scene.local_toasts.is_empty());
        assert!(!library.sets.contains_key(&1));
        assert!(!library.sets.contains_key(&2));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A character with only the book name files (no mcr.sys, no mcr.dat)
    /// logs in with the default set in Book01 Set1 and no new files written.
    #[test]
    fn login_without_mcr_files_fills_the_default_set() {
        let dir = temp_dir("no-mcr");
        std::fs::write(dir.join("mcr.ttl"), encode_book_names(&[])).unwrap();
        let mut scene = SceneState::default();
        let library = load_at_login(&dir, None, 6, &mut scene, false);
        assert_eq!(library.char_id, Some(6));
        assert_eq!((library.book, library.set), (0, 0));
        assert_eq!(library.sets.get(&0), Some(&MacroLibrary::default_set()));
        assert_eq_active(&library, 0, "Find", "/party <t> sighted!");
        assert!(scene.local_toasts.is_empty());
        assert!(!dir.join("mcr.sys").exists());
        assert!(!dir.join("mcr.dat").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    fn assert_eq_active(library: &MacroLibrary, slot: usize, name: &str, line: &str) {
        let macro_ = library.active_macro(slot).expect("default slot");
        assert_eq!(macro_.name, name);
        assert_eq!(macro_.lines[0], line);
    }

    /// mcr.sys selects the active set; a missing file for another set stays
    /// empty and does not receive the Book01 Set1 defaults.
    #[test]
    fn login_with_mcr_sys_loads_its_set_and_leaves_other_sets_empty() {
        let dir = temp_dir("sys-set");
        let mut sys = vec![0u8; HEADER_LEN + 4];
        sys[0] = 1;
        sys[HEADER_LEN] = 4;
        std::fs::write(dir.join("mcr.sys"), &sys).unwrap();
        let mut scene = SceneState::default();
        let library = load_at_login(&dir, None, 6, &mut scene, false);
        assert_eq!((library.book, library.set), (0, 2));
        assert!(!library.sets.contains_key(&2));
        assert!(!library.sets.contains_key(&0));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A set switch saves the current set to its file before reading the
    /// target (survey-485f-h23 f_101a2890).
    #[test]
    fn switch_saves_the_current_set_then_reads_the_target() {
        let dir = temp_dir("switch");
        let mut set = vec![Macro::default(); MACROS_PER_SET];
        set[0].name = "Find".into();
        set[0].lines[0] = "/party <t> sighted!".into();
        let mut library = MacroLibrary {
            char_id: Some(6),
            ..Default::default()
        };
        library.sets.insert(0, set.clone());
        let mut scene = SceneState::default();
        switch_macro_set(&dir, None, &mut library, &mut scene, None, Some(1));
        assert_eq!(library.book, 0);
        assert_eq!(library.set, 1);
        assert!(!library.sets.contains_key(&1));
        let saved = decode_set(&std::fs::read(dir.join("mcr.dat")).unwrap()).unwrap();
        assert_eq!(saved, set);
        switch_macro_set(&dir, None, &mut library, &mut scene, None, Some(0));
        assert_eq!(library.set, 0);
        std::fs::write(dir.join("mcr1.dat"), [0u8; 0]).unwrap();
        switch_macro_set(&dir, None, &mut library, &mut scene, None, Some(1));
        let lines: Vec<&str> = scene.local_toasts.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            lines,
            ["Macro Book 1 Set 2 contains invalid data and has been reset."]
        );
        assert_eq!(
            std::fs::read(dir.join("mcr1.dat")).unwrap().len(),
            SET_FILE_LEN
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// mcr.sys is a 24-byte header and twice the active set index; book names
    /// round-trip through mcr.ttl and mcr_2.ttl.
    #[test]
    fn active_index_and_book_names_round_trip() {
        let dir = temp_dir("sys-names");
        let mut sys = vec![0u8; HEADER_LEN + 4];
        sys[0] = 1;
        sys[HEADER_LEN] = 24;
        std::fs::write(dir.join("mcr.sys"), &sys).unwrap();
        assert_eq!(read_active_index(&dir), Some(12));

        let mut names = vec![String::new(); usize::from(BOOKS)];
        names[1] = "Melee".into();
        names[22] = "Craft".into();
        save_book_names(&dir, &names).unwrap();
        let first = decode_book_names(&std::fs::read(dir.join("mcr.ttl")).unwrap()).unwrap();
        let second = decode_book_names(&std::fs::read(dir.join("mcr_2.ttl")).unwrap()).unwrap();
        assert_eq!(first[1], "Melee");
        assert_eq!(second[2], "Craft");
        assert_eq!(
            encode_book_names(&first).len(),
            HEADER_LEN + 20 * BOOK_NAME_LEN
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The observed values: Book02 Set3 wrote 24, Book05 Set7 wrote 92 and
    /// Book01 Set1 wrote 0, in 28 bytes with the MD5 of the last four.
    #[test]
    fn the_active_set_is_written_as_twice_its_index_and_read_back() {
        let dir = temp_dir("active");
        for (book, set, value) in [(1, 2, 24u32), (4, 6, 92), (0, 0, 0)] {
            let index = MacroLibrary::set_index(book, set);
            write_active_index(&dir, index).unwrap();
            let bytes = std::fs::read(dir.join("mcr.sys")).unwrap();
            assert_eq!(bytes.len(), 28);
            assert_eq!(&bytes[..4], &1u32.to_le_bytes());
            assert_eq!(&bytes[8..24], &md5_of(&bytes[24..]));
            assert_eq!(&bytes[24..], &value.to_le_bytes());
            assert_eq!(read_active_index(&dir), Some(index));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_rewrite_keeps_the_existing_header_bytes() {
        let dir = temp_dir("active-tag");
        std::fs::write(dir.join("mcr.sys"), encode_active([1, 2, 3, 4], 0)).unwrap();
        write_active_index(&dir, 12).unwrap();
        let bytes = std::fs::read(dir.join("mcr.sys")).unwrap();
        assert_eq!(&bytes[4..8], &[1, 2, 3, 4]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_a_later_zone_of_the_same_character_is_a_zone_change() {
        let mut arrived = ArrivedZone::default();
        assert!(!arrived.changed(6, 1));
        assert!(!arrived.changed(6, 1));
        assert!(arrived.changed(6, 2));
        assert!(!arrived.changed(7, 3));
    }

    /// The reference wrote USER/a for character 10 and USER/1f for 31.
    #[test]
    fn the_user_folder_is_the_character_id_in_lowercase_hex() {
        let install = Path::new("/game");
        assert_eq!(user_dir(install, 6), Path::new("/game/USER/6"));
        assert_eq!(user_dir(install, 10), Path::new("/game/USER/a"));
        assert_eq!(user_dir(install, 31), Path::new("/game/USER/1f"));
        assert_eq!(user_dir(install, 32), Path::new("/game/USER/20"));
    }
}

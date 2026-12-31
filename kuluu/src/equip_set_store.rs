//! Equipment set files. The reference keeps 200 sets per character in
//! `<install>/USER/<char id>/es{page}.dat`, 20 sets to a page. Each file is a
//! u32 version 1, four unused bytes, the MD5 of the body, then 20 records of
//! a 16-byte name and 16 four-byte slots in equipment index order
//! (docs/equipment-set-file-static-research-implement-ad37-w49-r-20261216.md).
//!
//! Slot byte 0 holds the state in bits 0-1 (0 Keep, 1 item, 2 Remove) and the
//! bag in bits 2-7; byte 1 is the bag index and bytes 2-3 the item id.
//! The open page is written when the set list turns away from it or closes,
//! as the reference wrote it (docs/charts/ui-menus-equipment-set-editor.md).
//! Kuluu also writes unsaved pages at a zone change, at logout, at exit and
//! before a character switch; whether the reference lost them there is unread.

use std::path::Path;

use anyhow::{bail, Result};
use bevy::prelude::{
    in_state, App, AppExit, IntoScheduleConfigs, Last, MessageReader, OnExit, Plugin, Res, ResMut,
    Resource, Update,
};
use kuluu_render::hud::equip_set::{EquipSet, EquipmentSets, SetPiece, SET_COUNT, SLOT_COUNT};
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::macro_menu::{PAGE_ROWS, SET_PAGES};
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::SceneState;

use crate::view_native::AppPhase;

const HEADER_LEN: usize = 24;
const NAME_LEN: usize = 16;
const RECORD_LEN: usize = NAME_LEN + SLOT_COUNT * 4;
pub const PAGE_FILE_LEN: usize = HEADER_LEN + PAGE_ROWS * RECORD_LEN;

const KEEP: u8 = 0;
const ITEM: u8 = 1;
const REMOVE: u8 = 2;

pub fn page_file_name(page: u8) -> String {
    format!("es{page}.dat")
}

fn md5_of(bytes: &[u8]) -> [u8; 16] {
    use md5::{Digest, Md5};
    Md5::digest(bytes).into()
}

fn decode_piece(slot: [u8; 4]) -> SetPiece {
    match slot[0] & 0b11 {
        ITEM => SetPiece::Item {
            container: slot[0] >> 2,
            index: slot[1],
            item_no: u16::from_le_bytes([slot[2], slot[3]]),
        },
        REMOVE => SetPiece::Remove,
        _ => SetPiece::Keep,
    }
}

fn encode_piece(piece: SetPiece) -> [u8; 4] {
    match piece {
        SetPiece::Keep => [KEEP, 0, 0, 0],
        SetPiece::Remove => [REMOVE, 0, 0, 0],
        SetPiece::Item {
            item_no,
            container,
            index,
        } => {
            let [lo, hi] = item_no.to_le_bytes();
            [ITEM | (container << 2), index, lo, hi]
        }
    }
}

/// Decode one page. The reference rebuilt default sets for a file with a
/// wrong version or MD5, so this rejects both.
pub fn decode_page(bytes: &[u8]) -> Result<Vec<EquipSet>> {
    if bytes.len() != PAGE_FILE_LEN {
        bail!("expected {PAGE_FILE_LEN} bytes, found {}", bytes.len());
    }
    if bytes[..4] != 1u32.to_le_bytes() {
        bail!("unknown version");
    }
    let body = &bytes[HEADER_LEN..];
    if bytes[8..HEADER_LEN] != md5_of(body) {
        bail!("checksum mismatch");
    }
    Ok(body
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .map(|record| {
            let name_end = record[..NAME_LEN]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(NAME_LEN);
            let mut pieces = [SetPiece::Keep; SLOT_COUNT];
            for (piece, slot) in pieces.iter_mut().zip(record[NAME_LEN..].as_chunks::<4>().0) {
                *piece = decode_piece(*slot);
            }
            EquipSet {
                name: record[..name_end].iter().map(|&b| char::from(b)).collect(),
                pieces,
            }
        })
        .collect())
}

/// Encode one page the way the reference writes it, with zeros in the
/// unused header bytes.
pub fn encode_page(sets: &[EquipSet]) -> Vec<u8> {
    let mut body = Vec::with_capacity(PAGE_FILE_LEN - HEADER_LEN);
    for set in sets.iter().take(PAGE_ROWS) {
        let mut name: Vec<u8> = set
            .name
            .chars()
            .filter_map(|c| u8::try_from(u32::from(c)).ok())
            .take(NAME_LEN - 1)
            .collect();
        name.resize(NAME_LEN, 0);
        body.extend(name);
        for piece in set.pieces {
            body.extend(encode_piece(piece));
        }
    }
    let mut bytes = Vec::with_capacity(PAGE_FILE_LEN);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&md5_of(&body));
    bytes.extend(body);
    bytes
}

/// Read every page. A missing or damaged page keeps its numbered empty sets.
pub fn load_sets(dir: &Path, char_id: u32) -> EquipmentSets {
    let mut sets = EquipmentSets::for_char(char_id);
    for page in 0..SET_PAGES {
        let path = dir.join(page_file_name(page));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match decode_page(&bytes) {
            Ok(page_sets) => {
                sets.stored_pages.insert(page);
                for (row, set) in page_sets.into_iter().enumerate() {
                    sets.load(usize::from(page) * PAGE_ROWS + row, set);
                }
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "equipment sets: skipped page")
            }
        }
    }
    sets
}

/// Load the character's sets on login or character switch.
pub fn sync_equipment_sets(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut sets: ResMut<EquipmentSets>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if sets.char_id == Some(id) {
        return;
    }
    *sets = match dat_root.0.as_deref() {
        Some(root) => load_sets(&crate::macro_store::user_dir(root.root(), id), id),
        None => EquipmentSets::for_char(id),
    };
}

/// Writes the unsaved pages of the character before [`sync_equipment_sets`] replaces them.
fn save_before_switch(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut sets: ResMut<EquipmentSets>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if sets.char_id != Some(id) {
        save_dirty(&dat_root, &mut sets);
    }
}

/// The set list page last seen open, and the zone it was seen in.
#[derive(Resource, Debug, Default)]
pub struct SetListWatch {
    page: Option<u8>,
    zone: u64,
}

/// What a frame of the set list asks of the store.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SetListStep {
    /// The page the list turned away from or closed on, written even unchanged.
    left: Option<u8>,
    /// Whether to write the unsaved pages now.
    write: bool,
}

impl SetListWatch {
    fn observe(&mut self, open: Option<u8>, zone: u64) -> SetListStep {
        let zoned = std::mem::replace(&mut self.zone, zone) != zone;
        let left = std::mem::replace(&mut self.page, open).filter(|page| open != Some(*page));
        SetListStep {
            left,
            write: open.is_none() || left.is_some() || zoned,
        }
    }
}

/// The page of the set list in the menu, also under a chat line typed over it.
fn set_list_page(mode: &InputMode) -> Option<u8> {
    match mode {
        InputMode::Menu(stack) => stack.levels.iter().find_map(|level| match level.kind {
            MenuKind::EquipSets { page } => Some(page),
            _ => None,
        }),
        InputMode::Chat(buffer) => buffer.under_menu.as_deref().and_then(set_list_page),
        _ => None,
    }
}

/// Write the unsaved pages into `dir`, atomically.
fn write_dirty_pages(dir: &Path, sets: &mut EquipmentSets) {
    let all: Vec<EquipSet> = sets.iter().cloned().collect();
    for page in std::mem::take(&mut sets.dirty_pages) {
        let start = usize::from(page) * PAGE_ROWS;
        let Some(page_sets) = all.get(start..(start + PAGE_ROWS).min(SET_COUNT)) else {
            continue;
        };
        let path = dir.join(page_file_name(page));
        match crate::atomic_file::write_atomically(&path, &encode_page(page_sets)) {
            Ok(()) => {
                sets.stored_pages.insert(page);
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "equipment sets: save failed")
            }
        }
    }
}

fn save_dirty(dat_root: &ItemDatRoot, sets: &mut ResMut<EquipmentSets>) {
    if sets.dirty_pages.is_empty() {
        return;
    }
    let (Some(root), Some(id)) = (dat_root.0.as_deref(), sets.char_id) else {
        return;
    };
    write_dirty_pages(&crate::macro_store::user_dir(root.root(), id), sets);
}

/// Write the page the set list leaves, and unsaved pages whenever no list is
/// open or the zone changed.
pub fn save_left_pages(
    mode: Option<Res<InputMode>>,
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut sets: ResMut<EquipmentSets>,
    mut watch: ResMut<SetListWatch>,
) {
    let open = mode.as_deref().and_then(set_list_page);
    let step = watch.observe(open, scene_state.snapshot.zone_generation);
    if let Some(page) = step.left {
        sets.dirty_pages.insert(page);
    }
    if step.write {
        save_dirty(&dat_root, &mut sets);
    }
}

/// Leaving the game for the launcher: `/logout`, or a server that ended the
/// session.
fn save_on_leave(
    dat_root: Res<ItemDatRoot>,
    mut sets: ResMut<EquipmentSets>,
    mut watch: ResMut<SetListWatch>,
) {
    watch.page = None;
    save_dirty(&dat_root, &mut sets);
}

/// `/shutdown`, `/exit` and closing the window write `AppExit` while the game
/// phase is still current, so the state exit never runs for them.
fn save_on_app_exit(
    mut exit: MessageReader<AppExit>,
    dat_root: Res<ItemDatRoot>,
    mut sets: ResMut<EquipmentSets>,
) {
    if exit.read().count() > 0 {
        save_dirty(&dat_root, &mut sets);
    }
}

fn has_dat_root(root: Option<Res<ItemDatRoot>>) -> bool {
    root.is_some()
}

/// Host storage for equipment sets: the retail page files in the install's
/// USER folder, which the reference reads for the same character. This member
/// loads them; [`EquipmentSetPersistencePlugin`] writes them.
pub struct EquipmentSetStorePlugin;

impl Plugin for EquipmentSetStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EquipmentSets>()
            .add_systems(Update, sync_equipment_sets.run_if(has_dat_root));
    }
}

/// The one writer of the equipment set page files.
pub struct EquipmentSetPersistencePlugin;

impl Plugin for EquipmentSetPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EquipmentSets>()
            .init_resource::<SetListWatch>()
            .add_systems(
                Update,
                (save_left_pages, save_before_switch)
                    .chain()
                    .before(sync_equipment_sets)
                    .run_if(has_dat_root),
            )
            .add_systems(OnExit(AppPhase::InGame), save_on_leave.run_if(has_dat_root))
            .add_systems(
                Last,
                save_on_app_exit
                    .in_set(bevy::app::OnAppExitSystems)
                    .run_if(in_state(AppPhase::InGame))
                    .run_if(has_dat_root),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Set001 of USER/9/es0.dat after Use Current: body, hands and legs
    /// from inventory, every other slot Remove.
    #[test]
    fn decodes_a_use_current_record() {
        let mut sets: Vec<EquipSet> = (0..PAGE_ROWS).map(EquipSet::blank).collect();
        sets[0].pieces = [SetPiece::Remove; SLOT_COUNT];
        for (slot, item_no, index) in [(5, 0x3157, 3), (6, 0x31d2, 4), (7, 0x3253, 2)] {
            sets[0].pieces[slot] = SetPiece::Item {
                item_no,
                container: 0,
                index,
            };
        }
        let bytes = encode_page(&sets);
        assert_eq!(bytes.len(), 1624);
        let record = &bytes[HEADER_LEN..HEADER_LEN + RECORD_LEN];
        assert_eq!(&record[..7], b"Set001\0");
        assert_eq!(&record[NAME_LEN..NAME_LEN + 4], &[2, 0, 0, 0]);
        assert_eq!(
            &record[NAME_LEN + 5 * 4..NAME_LEN + 6 * 4],
            &[1, 3, 0x57, 0x31]
        );
        assert_eq!(decode_page(&bytes).unwrap(), sets);
    }

    #[test]
    fn wardrobe_bags_sit_above_the_state_bits() {
        let piece = SetPiece::Item {
            item_no: 0x4316,
            container: 8,
            index: 0x1b,
        };
        assert_eq!(encode_piece(piece), [0x21, 0x1b, 0x16, 0x43]);
        assert_eq!(
            decode_piece([0x29, 1, 2, 0]),
            SetPiece::Item {
                item_no: 2,
                container: 10,
                index: 1
            }
        );
        assert_eq!(decode_piece([0, 0, 0, 0]), SetPiece::Keep);
    }

    #[test]
    fn rejects_a_bad_checksum_or_version() {
        let mut bytes = encode_page(&(0..PAGE_ROWS).map(EquipSet::blank).collect::<Vec<_>>());
        bytes[HEADER_LEN] ^= 1;
        assert!(decode_page(&bytes).is_err());
        let mut bytes = encode_page(&[]);
        bytes.resize(PAGE_FILE_LEN, 0);
        bytes[0] = 2;
        assert!(decode_page(&bytes).is_err());
    }

    #[test]
    fn only_pages_with_a_file_count_as_stored() {
        let dir = tempfile::tempdir().unwrap();
        let blank: Vec<EquipSet> = (PAGE_ROWS..2 * PAGE_ROWS).map(EquipSet::blank).collect();
        std::fs::write(dir.path().join(page_file_name(1)), encode_page(&blank)).unwrap();
        let sets = load_sets(dir.path(), 8);
        assert!(sets.page_stored(20) && sets.page_stored(39));
        assert!(!sets.page_stored(0) && !sets.page_stored(40));
    }

    #[test]
    fn the_set_list_writes_the_page_it_leaves() {
        let mut watch = SetListWatch::default();
        let step = |left, write| SetListStep { left, write };
        assert_eq!(watch.observe(Some(0), 0), step(None, false));
        assert_eq!(watch.observe(Some(0), 0), step(None, false));
        assert_eq!(watch.observe(Some(1), 0), step(Some(0), true));
        assert_eq!(watch.observe(None, 0), step(Some(1), true));
        assert_eq!(watch.observe(None, 0), step(None, true));
    }

    #[test]
    fn a_zone_change_writes_unsaved_pages_with_the_list_open() {
        let mut watch = SetListWatch::default();
        watch.observe(Some(2), 4);
        assert_eq!(
            watch.observe(Some(2), 5),
            SetListStep {
                left: None,
                write: true
            }
        );
    }

    #[test]
    fn a_chat_line_over_the_set_list_keeps_it_open() {
        let mut stack = kuluu_render::input_mode::MenuStack::root();
        stack.push(MenuKind::EquipSets { page: 3 });
        stack.push(MenuKind::EquipSetOptions { set: 60 });
        let menu = InputMode::Menu(stack);
        assert_eq!(set_list_page(&menu), Some(3));
        let mut line = kuluu_render::input_mode::ChatBuffer::from_world();
        line.under_menu = Some(Box::new(menu));
        assert_eq!(set_list_page(&InputMode::Chat(line)), Some(3));
        assert_eq!(set_list_page(&InputMode::World), None);
    }

    #[test]
    fn writing_stores_only_the_unsaved_pages() {
        let dir = tempfile::tempdir().unwrap();
        let mut sets = EquipmentSets::for_char(8);
        sets.rename(20, "Fishing".into());
        write_dirty_pages(dir.path(), &mut sets);
        assert!(sets.dirty_pages.is_empty());
        assert!(!dir.path().join(page_file_name(0)).exists());
        let loaded = load_sets(dir.path(), 8);
        assert_eq!(loaded.get(20).map(|s| s.name.as_str()), Some("Fishing"));
    }

    /// Every page the reference wrote under the pinned install decodes, and
    /// re-encodes to the same body and checksum.
    #[test]
    fn decodes_the_installed_reference_pages() {
        let Ok(root) = std::env::var("FFXI_DAT_PATH") else {
            return;
        };
        let Ok(users) = std::fs::read_dir(Path::new(&root).join("USER")) else {
            return;
        };
        for user in users.flatten() {
            for page in 0..SET_PAGES {
                let path = user.path().join(page_file_name(page));
                if let Ok(bytes) = std::fs::read(&path) {
                    // Trials can leave a stand-in file of another length here.
                    if bytes.len() != PAGE_FILE_LEN {
                        continue;
                    }
                    let sets =
                        decode_page(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                    assert_eq!(encode_page(&sets)[8..], bytes[8..], "{}", path.display());
                }
            }
        }
    }
}

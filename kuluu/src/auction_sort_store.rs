//! The auction sort file, `<install>/USER/<char id>/AUCSORT.DAT`. The
//! reference reads the same file for the same character, so Kuluu writes the
//! reference's layout. It holds the CRC-32 of the keys, the CRC-32 of the
//! counts, 20 key bytes for each of 66 categories, one count byte per
//! category, and two unused bytes. A key byte has the sort key in its low half
//! (docs/auction-sort-and-tell-name-files-implement-084c-w680-20261226.md).
//!
//! The reference read the file when the auction window opened and wrote it when
//! the window closed. Kuluu also reads it at each open, but writes a changed
//! choice at once; the file contents are the same.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Update};
use kuluu_render::hud::auction::sort_memory::{AuctionSortMemory, KeptOrder, SortKey};
use kuluu_render::hud::auction::AuctionScreenState;
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::snapshot::SceneState;

pub const FILE_NAME: &str = "AUCSORT.DAT";

const CATEGORIES: usize = 66;
const KEYS_PER_CATEGORY: usize = 20;
const KEYS: Range<usize> = 8..8 + CATEGORIES * KEYS_PER_CATEGORY;
const COUNTS: Range<usize> = KEYS.end..KEYS.end + CATEGORIES;
const FILE_LEN: usize = COUNTS.end + 2;
/// The sort key is the low half of a key byte; the high half holds a parameter.
const KEY_MASK: u8 = 0x0F;
const PARAMETER_SHIFT: u32 = KEY_MASK.count_ones();

/// The common CRC-32 (polynomial 0x04C11DB7, reflected).
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

fn decode(bytes: &[u8]) -> Result<BTreeMap<u8, Vec<KeptOrder>>> {
    if bytes.len() != FILE_LEN {
        bail!("expected {FILE_LEN} bytes, found {}", bytes.len());
    }
    let (keys, counts) = (&bytes[KEYS], &bytes[COUNTS]);
    if bytes[..4] != crc32(keys).to_le_bytes() || bytes[4..8] != crc32(counts).to_le_bytes() {
        bail!("checksum mismatch");
    }
    Ok((0u8..)
        .zip(keys.as_chunks::<KEYS_PER_CATEGORY>().0.iter().zip(counts))
        .map(|(category, (keys, count))| {
            let keys = keys.iter().take(usize::from(*count));
            let keys = keys.filter_map(|byte| {
                Some(KeptOrder {
                    key: SortKey::from_id(byte & KEY_MASK)?,
                    parameter: byte >> PARAMETER_SHIFT,
                })
            });
            (category, keys.collect::<Vec<_>>())
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect())
}

fn encode(memory: &AuctionSortMemory) -> Vec<u8> {
    let mut bytes = vec![0u8; FILE_LEN];
    for (category, keys) in memory.categories() {
        let category = usize::from(category);
        if category >= CATEGORIES {
            continue;
        }
        let keys = &keys[..keys.len().min(KEYS_PER_CATEGORY)];
        let start = KEYS.start + category * KEYS_PER_CATEGORY;
        for (slot, order) in bytes[start..].iter_mut().zip(keys) {
            *slot = order.key.id() | order.parameter << PARAMETER_SHIFT;
        }
        bytes[COUNTS.start + category] = keys.len() as u8;
    }
    let keys_crc = crc32(&bytes[KEYS]).to_le_bytes();
    let counts_crc = crc32(&bytes[COUNTS]).to_le_bytes();
    bytes[..4].copy_from_slice(&keys_crc);
    bytes[4..8].copy_from_slice(&counts_crc);
    bytes
}

/// The character's kept orders. A missing or damaged file holds none, as in
/// the reference; the next choice then replaces it.
fn load(dir: &Path, char_id: u32) -> AuctionSortMemory {
    let path = dir.join(FILE_NAME);
    let keys = match std::fs::read(&path) {
        Ok(bytes) => decode(&bytes).unwrap_or_else(|e| {
            tracing::warn!(path = %path.display(), error = %e, "auction sort: file ignored");
            BTreeMap::new()
        }),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %path.display(), error = %e, "auction sort: read failed");
            }
            BTreeMap::new()
        }
    };
    AuctionSortMemory::loaded(char_id, keys)
}

/// Writes a changed choice for the character who made it. A choice that could not be written
/// stays, and the next open writes it again before it reads.
fn write_changed(
    memory: &mut AuctionSortMemory,
    open: bool,
    dir_of: impl Fn(u32) -> Option<PathBuf>,
) {
    let opening = open && memory.stale;
    if std::mem::take(&mut memory.dirty) || (opening && memory.unsaved) {
        memory.unsaved = false;
        if let Some(dir) = memory.owner.and_then(&dir_of) {
            let path = dir.join(FILE_NAME);
            if let Err(e) = crate::atomic_file::write_atomically(&path, &encode(memory)) {
                tracing::warn!(path = %path.display(), error = %e, "auction sort: save failed");
                memory.unsaved = true;
            }
        }
    }
}

/// Reads the current character's file if the window opened since the last read. Without
/// an install (`dir_of` gives `None`) the choices last for the process.
fn refresh(
    memory: &mut AuctionSortMemory,
    open: bool,
    char_id: Option<u32>,
    dir_of: impl Fn(u32) -> Option<PathBuf>,
) {
    if !(open && memory.stale) {
        return;
    }
    let Some(id) = char_id else {
        *memory = AuctionSortMemory::default();
        return;
    };
    match dir_of(id) {
        Some(_) if memory.unsaved && memory.owner == Some(id) => memory.stale = false,
        Some(dir) => *memory = load(&dir, id),
        None if memory.owner == Some(id) => memory.stale = false,
        None => *memory = AuctionSortMemory::loaded(id, BTreeMap::new()),
    }
}

fn character_dir(dat_root: &ItemDatRoot) -> impl Fn(u32) -> Option<PathBuf> + '_ {
    move |id| {
        dat_root
            .0
            .as_deref()
            .map(|root| crate::macro_store::user_dir(root.root(), id))
    }
}

fn persist_auction_sorts(dat_root: Res<ItemDatRoot>, mut screen: ResMut<AuctionScreenState>) {
    let open = screen.active;
    let memory = &screen.sort_memory;
    if !(memory.dirty || (open && memory.stale && memory.unsaved)) {
        return;
    }
    write_changed(&mut screen.sort_memory, open, character_dir(&dat_root));
}

fn sync_auction_sorts(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut screen: ResMut<AuctionScreenState>,
) {
    let open = screen.active;
    if !(open && screen.sort_memory.stale) {
        return;
    }
    refresh(
        &mut screen.sort_memory,
        open,
        scene_state.snapshot.self_char_id,
        character_dir(&dat_root),
    );
}

fn has_stores(root: Option<Res<ItemDatRoot>>, scene: Option<Res<SceneState>>) -> bool {
    root.is_some() && scene.is_some()
}

/// Host storage for the auction sort choices. This member loads them;
/// [`AuctionSortPersistencePlugin`] writes them.
pub struct AuctionSortStorePlugin;

impl Plugin for AuctionSortStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AuctionScreenState>()
            .add_systems(Update, sync_auction_sorts.run_if(has_stores));
    }
}

/// The one writer of the auction sort files.
pub struct AuctionSortPersistencePlugin;

impl Plugin for AuctionSortPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AuctionScreenState>().add_systems(
            Update,
            persist_auction_sorts
                .before(sync_auction_sorts)
                .run_if(has_stores),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: u8 = 18;
    const DAGGER: u8 = 2;

    fn opened(root: &Path, memory: &mut AuctionSortMemory, char_id: u32) {
        memory.stale = true;
        settle(root, memory, char_id);
    }

    fn settle(root: &Path, memory: &mut AuctionSortMemory, char_id: u32) {
        write_changed(memory, true, |id| {
            Some(crate::macro_store::user_dir(root, id))
        });
        refresh(memory, true, Some(char_id), |id| {
            Some(crate::macro_store::user_dir(root, id))
        });
    }

    #[test]
    fn the_checksum_is_the_common_crc32() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn the_file_has_the_reference_layout() {
        let keys = BTreeMap::from([(BODY, vec![SortKey::Resistance.into()])]);
        let bytes = encode(&AuctionSortMemory::loaded(26, keys.clone()));
        assert_eq!(bytes.len(), 0x574);
        assert_eq!(bytes[8 + 18 * 20], 8);
        assert_eq!(bytes[0x530 + 18], 1);
        assert_eq!(bytes.iter().skip(8).filter(|b| **b != 0).count(), 2);
        assert_eq!(decode(&bytes).unwrap(), keys);
    }

    #[test]
    fn a_new_choice_keeps_the_parameter_of_a_stored_one() {
        const PARAMETER: u8 = 0xA;
        let stored = KeptOrder {
            key: SortKey::Level,
            parameter: PARAMETER,
        };
        let root = tempfile::tempdir().unwrap();
        let dir = crate::macro_store::user_dir(root.path(), 26);
        std::fs::create_dir_all(&dir).unwrap();
        let file = encode(&AuctionSortMemory::loaded(
            26,
            BTreeMap::from([(BODY, vec![stored])]),
        ));
        std::fs::write(dir.join(FILE_NAME), file).unwrap();
        let mut memory = AuctionSortMemory::default();
        opened(root.path(), &mut memory, 26);
        memory.choose(BODY, SortKey::Defense);
        settle(root.path(), &mut memory, 26);

        let saved = std::fs::read(dir.join(FILE_NAME)).unwrap();
        let first = KEYS.start + usize::from(BODY) * KEYS_PER_CATEGORY;
        assert_eq!(saved[first], PARAMETER << 4 | SortKey::Level.id());
        assert_eq!(saved[first + 1], SortKey::Defense.id());
        assert_eq!(decode(&saved).unwrap()[&BODY][0], stored);
    }

    #[test]
    fn a_choice_is_read_back_at_the_next_open() {
        let root = tempfile::tempdir().unwrap();
        let mut memory = AuctionSortMemory::default();
        opened(root.path(), &mut memory, 26);
        memory.choose(BODY, SortKey::Defense);
        settle(root.path(), &mut memory, 26);

        let mut restarted = AuctionSortMemory::default();
        opened(root.path(), &mut restarted, 26);
        assert_eq!(restarted.request(BODY), [u32::from(SortKey::Defense.id())]);

        restarted.clear(BODY);
        settle(root.path(), &mut restarted, 26);
        opened(root.path(), &mut memory, 26);
        assert!(memory.request(BODY).is_empty());
    }

    #[test]
    fn a_character_change_never_carries_the_choice() {
        let root = tempfile::tempdir().unwrap();
        let mut memory = AuctionSortMemory::default();
        opened(root.path(), &mut memory, 26);
        // The choice is still unwritten when the next character opens the window.
        memory.choose(DAGGER, SortKey::Delay);
        opened(root.path(), &mut memory, 27);
        assert_eq!(memory.owner, Some(27));
        assert!(memory.request(DAGGER).is_empty());
        assert!(!crate::macro_store::user_dir(root.path(), 27)
            .join(FILE_NAME)
            .exists());

        opened(root.path(), &mut memory, 26);
        assert_eq!(memory.request(DAGGER).len(), 1);
    }

    #[test]
    fn a_choice_that_could_not_be_written_is_kept_and_written_at_the_next_open() {
        let root = tempfile::tempdir().unwrap();
        let dir = crate::macro_store::user_dir(root.path(), 26);
        let mut memory = AuctionSortMemory::default();
        opened(root.path(), &mut memory, 26);
        // A folder at the file's path fails the write.
        std::fs::create_dir_all(dir.join(FILE_NAME)).unwrap();
        memory.choose(DAGGER, SortKey::Delay);
        settle(root.path(), &mut memory, 26);
        opened(root.path(), &mut memory, 26);
        assert_eq!(memory.request(DAGGER).len(), 1);

        std::fs::remove_dir(dir.join(FILE_NAME)).unwrap();
        opened(root.path(), &mut memory, 26);
        assert_eq!(load(&dir, 26).request(DAGGER).len(), 1);
    }

    #[test]
    fn without_an_install_the_choice_stays_with_its_character() {
        let mut memory = AuctionSortMemory::default();
        refresh(&mut memory, true, Some(26), |_| None);
        memory.choose(DAGGER, SortKey::Delay);
        memory.stale = true;
        refresh(&mut memory, true, Some(26), |_| None);
        assert_eq!(memory.request(DAGGER).len(), 1);
        memory.stale = true;
        refresh(&mut memory, true, Some(27), |_| None);
        assert!(memory.request(DAGGER).is_empty());
    }

    #[test]
    fn a_damaged_file_holds_no_choice_and_the_next_choice_replaces_it() {
        let root = tempfile::tempdir().unwrap();
        let path = crate::macro_store::user_dir(root.path(), 26).join(FILE_NAME);
        let keys = BTreeMap::from([(BODY, vec![SortKey::Level.into()])]);
        let good = encode(&AuctionSortMemory::loaded(26, keys));
        let mut flipped_key = good.clone();
        flipped_key[8 + 18 * 20] ^= 1;
        let mut flipped_count = good.clone();
        flipped_count[0x530 + 18] = 2;
        for damaged in [flipped_key, flipped_count, good[..100].to_vec(), Vec::new()] {
            crate::atomic_file::write_atomically(&path, &damaged).unwrap();
            let mut memory = AuctionSortMemory::default();
            opened(root.path(), &mut memory, 26);
            assert!(memory.request(BODY).is_empty());
            assert_eq!(
                std::fs::read(&path).unwrap(),
                damaged,
                "reading writes nothing"
            );
            memory.choose(BODY, SortKey::Level);
            settle(root.path(), &mut memory, 26);
            assert_eq!(std::fs::read(&path).unwrap(), good);
        }
    }
}

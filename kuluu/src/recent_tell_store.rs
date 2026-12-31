//! The names last sent a Tell, `<install>/USER/<char id>/acq.dat`. The
//! reference reads the same file for the same character, so Kuluu writes the
//! reference's layout: a `u32` 1, four tag bytes, the MD5 of the payload, then
//! eight NUL-terminated names of 16 bytes, newest first
//! (docs/tell-names-observation-implement-084c-w692-20261226.md).
//!
//! This list is what the Chat selector's Tell row steps through. The names
//! that `/tell` replies go to come from the chat log, not from here.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use bevy::app::AppExit;
use bevy::prelude::{
    in_state, App, IntoScheduleConfigs, Last, MessageReader, OnExit, Plugin, Res, ResMut, Resource,
    Update,
};
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::snapshot::SceneState;

use crate::macro_store::{md5_of, HEADER_TAG};
use crate::view_native::AppPhase;

pub const FILE_NAME: &str = "acq.dat";

/// The longest name a Tell takes; a longer one is refused at the command.
pub const NAME_MAX_LEN: usize = 15;

const CAPACITY: usize = 8;
const HEADER_LEN: usize = 24;
const RECORD_LEN: usize = NAME_MAX_LEN + 1;
const FILE_LEN: usize = HEADER_LEN + CAPACITY * RECORD_LEN;

/// The current character's recent Tell names, and the name the Tell chat mode
/// sends to. The mode name lasts until the next zone load; the list is stored.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct RecentTells {
    owner: Option<u32>,
    zone_generation: u64,
    names: Vec<String>,
    dirty: bool,
    mode_name: Option<String>,
}

impl RecentTells {
    /// Newest first.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn mode_name(&self) -> Option<&str> {
        self.mode_name.as_deref()
    }

    pub fn set_mode_name(&mut self, name: String) {
        self.mode_name = Some(name);
    }

    /// Puts a sent Tell's recipient first, under one spelling per name.
    pub fn record(&mut self, name: &str) {
        if name.is_empty() || name.len() > NAME_MAX_LEN || !name.is_ascii() {
            return;
        }
        let mut name = name.to_owned();
        name[..1].make_ascii_uppercase();
        self.names
            .retain(|known| !known.eq_ignore_ascii_case(&name));
        self.names.insert(0, name);
        self.names.truncate(CAPACITY);
        self.dirty = true;
    }
}

fn decode(bytes: &[u8]) -> Result<Vec<String>> {
    if bytes.len() != FILE_LEN {
        bail!("expected {FILE_LEN} bytes, found {}", bytes.len());
    }
    if bytes[..4] != 1u32.to_le_bytes() {
        bail!("unknown version");
    }
    let payload = &bytes[HEADER_LEN..];
    if bytes[8..HEADER_LEN] != md5_of(payload) {
        bail!("checksum mismatch");
    }
    Ok(payload
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .filter_map(|record| {
            // Bytes after the NUL can hold the rest of an older name.
            let end = record
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(NAME_MAX_LEN)
                .min(NAME_MAX_LEN);
            let name = &record[..end];
            (!name.is_empty() && name.is_ascii())
                .then(|| name.iter().map(|&b| char::from(b)).collect::<String>())
        })
        .collect())
}

fn encode(names: &[String]) -> Vec<u8> {
    let mut payload = [0u8; CAPACITY * RECORD_LEN];
    for (record, name) in payload
        .as_chunks_mut::<RECORD_LEN>()
        .0
        .iter_mut()
        .zip(names)
    {
        let len = name.len().min(NAME_MAX_LEN);
        record[..len].copy_from_slice(&name.as_bytes()[..len]);
    }
    let mut bytes = Vec::with_capacity(FILE_LEN);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&HEADER_TAG);
    bytes.extend_from_slice(&md5_of(&payload));
    bytes.extend_from_slice(&payload);
    bytes
}

/// A missing or damaged file holds no names.
fn load(dir: &Path) -> Vec<String> {
    let path = dir.join(FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) => decode(&bytes).unwrap_or_else(|e| {
            tracing::warn!(path = %path.display(), error = %e, "recent tells: file ignored");
            Vec::new()
        }),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(path = %path.display(), error = %e, "recent tells: read failed");
            }
            Vec::new()
        }
    }
}

/// Writes a changed list for the character who owns it. A failed write runs again at the
/// next save.
fn save(tells: &mut RecentTells, dir_of: impl Fn(u32) -> Option<PathBuf>) {
    if !std::mem::take(&mut tells.dirty) {
        return;
    }
    let Some(dir) = tells.owner.and_then(dir_of) else {
        return;
    };
    let path = dir.join(FILE_NAME);
    if let Err(e) = crate::atomic_file::write_atomically(&path, &encode(&tells.names)) {
        tracing::warn!(path = %path.display(), error = %e, "recent tells: save failed");
        tells.dirty = true;
    }
}

/// Reads the list when a character enters the world. A later zone load ends the Tell mode's name.
fn follow(
    tells: &mut RecentTells,
    char_id: u32,
    zone_generation: u64,
    dir_of: impl Fn(u32) -> Option<PathBuf>,
) {
    if tells.owner != Some(char_id) {
        *tells = RecentTells {
            owner: Some(char_id),
            zone_generation,
            names: dir_of(char_id).map_or_else(Vec::new, |dir| load(&dir)),
            ..RecentTells::default()
        };
    } else if tells.zone_generation != zone_generation {
        tells.zone_generation = zone_generation;
        tells.mode_name = None;
    }
}

fn dir_in(dat_root: Option<&ItemDatRoot>) -> impl Fn(u32) -> Option<PathBuf> + '_ {
    move |id| {
        dat_root
            .and_then(|root| root.0.as_deref())
            .map(|root| crate::macro_store::user_dir(root.root(), id))
    }
}

fn follow_character(
    scene_state: Res<SceneState>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut tells: ResMut<RecentTells>,
) {
    let snapshot = &scene_state.snapshot;
    let Some(id) = snapshot.self_char_id else {
        return;
    };
    let zone_generation = snapshot.zone_generation;
    if tells.owner == Some(id) && tells.zone_generation == zone_generation {
        return;
    }
    follow(&mut tells, id, zone_generation, dir_in(dat_root.as_deref()));
}

/// Writes the list before [`follow_character`] reads the next character's or ends a zone.
fn save_before_follow(
    scene_state: Res<SceneState>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut tells: ResMut<RecentTells>,
) {
    let snapshot = &scene_state.snapshot;
    let Some(id) = snapshot.self_char_id else {
        return;
    };
    if tells.owner == Some(id) && tells.zone_generation == snapshot.zone_generation {
        return;
    }
    save(&mut tells, dir_in(dat_root.as_deref()));
}

/// Leaving the game for the launcher: `/logout`, or a server that ended the
/// session.
fn save_on_leave(dat_root: Option<Res<ItemDatRoot>>, mut tells: ResMut<RecentTells>) {
    save(&mut tells, dir_in(dat_root.as_deref()));
}

/// The list ends with the session.
fn forget_on_leave(mut tells: ResMut<RecentTells>) {
    *tells = RecentTells::default();
}

/// `/shutdown`, `/exit` and closing the window write `AppExit` while the game
/// phase is still current, so the state exit never runs for them.
fn save_on_app_exit(
    mut exit: MessageReader<AppExit>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut tells: ResMut<RecentTells>,
) {
    if exit.read().count() > 0 {
        save(&mut tells, dir_in(dat_root.as_deref()));
    }
}

/// Owns the recent Tell list: its file in the install's USER folder, shared
/// with the reference, and its reset between characters.
/// This member loads them; [`RecentTellPersistencePlugin`] writes them.
pub struct RecentTellStorePlugin;

impl Plugin for RecentTellStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RecentTells>()
            .add_systems(
                Update,
                follow_character
                    .run_if(in_state(AppPhase::InGame))
                    .run_if(|scene: Option<Res<SceneState>>| scene.is_some()),
            )
            .add_systems(OnExit(AppPhase::InGame), forget_on_leave);
    }
}

/// The one writer of the recent Tell files.
pub struct RecentTellPersistencePlugin;

impl Plugin for RecentTellPersistencePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RecentTells>()
            .add_systems(
                Update,
                save_before_follow
                    .before(follow_character)
                    .run_if(in_state(AppPhase::InGame))
                    .run_if(|scene: Option<Res<SceneState>>| scene.is_some()),
            )
            .add_systems(
                OnExit(AppPhase::InGame),
                save_on_leave.before(forget_on_leave),
            )
            .add_systems(
                Last,
                save_on_app_exit
                    .in_set(bevy::app::OnAppExitSystems)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_of(root: &Path) -> impl Fn(u32) -> Option<PathBuf> + '_ {
        move |id| Some(crate::macro_store::user_dir(root, id))
    }

    fn path(root: &Path, id: u32) -> PathBuf {
        crate::macro_store::user_dir(root, id).join(FILE_NAME)
    }

    /// One entry into a zone with both members: the write, then the read.
    fn enter(
        tells: &mut RecentTells,
        char_id: u32,
        zone_generation: u64,
        dir_of: impl Fn(u32) -> Option<PathBuf>,
    ) {
        if tells.owner != Some(char_id) || tells.zone_generation != zone_generation {
            save(tells, &dir_of);
        }
        follow(tells, char_id, zone_generation, dir_of);
    }

    fn told(names: &[&str]) -> RecentTells {
        let mut tells = RecentTells::default();
        for name in names {
            tells.record(name);
        }
        tells
    }

    #[test]
    fn the_newest_name_is_first_and_a_known_name_moves_without_case() {
        let mut tells = told(&["Surveyfivn", "trialzk"]);
        assert_eq!(tells.names(), ["Trialzk", "Surveyfivn"]);
        tells.record("surveyfivn");
        assert_eq!(tells.names(), ["Surveyfivn", "Trialzk"]);
    }

    #[test]
    fn a_ninth_name_drops_the_oldest() {
        let tells = told(&["A", "B", "C", "D", "E", "F", "G", "H", "I"]);
        assert_eq!(tells.names(), ["I", "H", "G", "F", "E", "D", "C", "B"]);
    }

    #[test]
    fn fifteen_letters_are_kept_and_sixteen_are_not() {
        let tells = told(&["Abcdefghijklmno", "Abcdefghijklmnop", ""]);
        assert_eq!(tells.names(), ["Abcdefghijklmno"]);
    }

    #[test]
    fn the_file_has_the_reference_layout() {
        let names = vec!["Surveyfivn".to_owned(), "Abcdefghijklmno".to_owned()];
        let bytes = encode(&names);
        assert_eq!(bytes.len(), 152);
        assert_eq!(bytes[..4], [1, 0, 0, 0]);
        assert_eq!(bytes[8..24], md5_of(&bytes[24..]));
        assert_eq!(&bytes[24..35], b"Surveyfivn\0");
        assert_eq!(&bytes[40..56], b"Abcdefghijklmno\0");
        assert!(bytes[35..40].iter().chain(&bytes[56..]).all(|&b| b == 0));
        assert_eq!(decode(&bytes).unwrap(), names);
    }

    #[test]
    fn another_tag_loads_and_bytes_after_a_name_are_ignored() {
        let mut bytes = encode(&["Bo".to_owned()]);
        bytes[4..8].copy_from_slice(&[0xdf, 0xa2, 0xa3, 0x42]);
        bytes[27..31].copy_from_slice(b"left");
        let sum = md5_of(&bytes[24..]);
        bytes[8..24].copy_from_slice(&sum);
        assert_eq!(decode(&bytes).unwrap(), ["Bo"]);
    }

    #[test]
    fn a_damaged_file_holds_no_names() {
        let good = encode(&["Bo".to_owned()]);
        let mut stale = good.clone();
        stale[24] ^= 1;
        let mut version = good.clone();
        version[0] = 2;
        for damaged in [stale, version, good[..100].to_vec(), Vec::new()] {
            let root = tempfile::tempdir().unwrap();
            crate::atomic_file::write_atomically(&path(root.path(), 17), &damaged).unwrap();
            let mut tells = RecentTells::default();
            enter(&mut tells, 17, 1, dir_of(root.path()));
            assert!(tells.names().is_empty());
        }
    }

    #[test]
    fn the_list_is_written_at_a_zone_load_and_read_back() {
        let root = tempfile::tempdir().unwrap();
        let mut tells = RecentTells::default();
        enter(&mut tells, 17, 1, dir_of(root.path()));
        tells.record("Bo");
        tells.record("Cid");
        tells.set_mode_name("Cid".into());
        assert!(
            !path(root.path(), 17).exists(),
            "a Tell alone writes nothing"
        );

        enter(&mut tells, 17, 2, dir_of(root.path()));
        assert_eq!(tells.mode_name(), None);
        assert_eq!(tells.names(), ["Cid", "Bo"]);

        let mut relogged = RecentTells::default();
        enter(&mut relogged, 17, 1, dir_of(root.path()));
        assert_eq!(relogged.names(), ["Cid", "Bo"]);
    }

    #[test]
    fn a_failed_write_is_tried_again_at_the_next_zone_load() {
        let root = tempfile::tempdir().unwrap();
        let mut tells = RecentTells::default();
        enter(&mut tells, 17, 1, dir_of(root.path()));
        tells.record("Bo");
        // A folder at the file's path fails the write.
        let path = path(root.path(), 17);
        std::fs::create_dir_all(&path).unwrap();
        enter(&mut tells, 17, 2, dir_of(root.path()));
        assert_eq!(tells.names(), ["Bo"]);
        std::fs::remove_dir(&path).unwrap();
        enter(&mut tells, 17, 3, dir_of(root.path()));
        assert_eq!(load(path.parent().unwrap()), ["Bo"]);
    }

    #[test]
    fn a_character_change_never_carries_the_names() {
        let root = tempfile::tempdir().unwrap();
        let mut tells = RecentTells::default();
        enter(&mut tells, 17, 1, dir_of(root.path()));
        tells.record("Bo");
        tells.set_mode_name("Bo".into());
        enter(&mut tells, 18, 2, dir_of(root.path()));
        assert!(tells.names().is_empty());
        assert_eq!(tells.mode_name(), None);
        assert!(!path(root.path(), 18).exists());
        enter(&mut tells, 17, 3, dir_of(root.path()));
        assert_eq!(tells.names(), ["Bo"]);
    }
}

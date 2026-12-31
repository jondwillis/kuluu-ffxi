//! The Synthesis History list, in the reference's own files: `<install>/USER/<char id>/cmb0.dat`
//! to `cmb9.dat`, one recipe to a file, the newest in `cmb0.dat`
//! (docs/charts/ui-menus-window-key-panes.md#synthesis-history-options).
//!
//! Kuluu writes the files at the end of the frame that changed the list.

use std::path::{Path, PathBuf};

use bevy::prelude::{in_state, App, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Update};
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::synthesis::{append_history, Recipe, SynthesisScreen, HISTORY_ROWS};
use kuluu_render::snapshot::SceneState;

use crate::deferred_write::DeferredWrite;
use crate::macro_store::md5_of;
use crate::view_native::text_input::provider_menu::NativeProviderMenuSet;
use crate::view_native::AppPhase;

const VERSION: u32 = 1;
const HEADER_LEN: usize = 24;
const RECORD_LEN: usize = 32;
const FILE_LEN: usize = HEADER_LEN + RECORD_LEN;
/// The record's leading word as the reference's files hold it. The load ignores it.
const STORED_STATE: u32 = 2;
const MARK: u16 = 0x8000;
const RECORD_IS_SET: u32 = 1;

fn file_name(index: usize) -> String {
    format!("cmb{index}.dat")
}

fn encode(recipe: &Recipe) -> Vec<u8> {
    let mut record = Vec::with_capacity(RECORD_LEN);
    record.extend_from_slice(&STORED_STATE.to_le_bytes());
    record.push(recipe.result);
    record.extend_from_slice(&recipe.grade.to_le_bytes());
    record.extend_from_slice(&recipe.product.to_le_bytes());
    let mark = if recipe.favorite { MARK } else { 0 };
    record.extend_from_slice(&((recipe.crystal & !MARK) | mark).to_le_bytes());
    for material in recipe.materials {
        record.extend_from_slice(&material.to_le_bytes());
    }
    record.extend_from_slice(&[0; 2]);
    record.extend_from_slice(&RECORD_IS_SET.to_le_bytes());

    let mut bytes = Vec::with_capacity(FILE_LEN);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&md5_of(&record));
    bytes.extend(record);
    bytes
}

/// The recipe of one file; `None` for a short file, another version, a wrong
/// checksum or an empty record.
fn decode(bytes: &[u8]) -> Option<Recipe> {
    let record = bytes.get(HEADER_LEN..FILE_LEN)?;
    if bytes[..4] != VERSION.to_le_bytes() || bytes[8..HEADER_LEN] != md5_of(record) {
        return None;
    }
    if record[RECORD_LEN - 4..] == [0; 4] {
        return None;
    }
    let word = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]);
    let mut materials = Recipe::default().materials;
    for (slot, material) in materials.iter_mut().enumerate() {
        *material = word(10 + 2 * slot);
    }
    Some(Recipe {
        result: record[4],
        grade: i8::from_le_bytes([record[5]]),
        product: word(6),
        crystal: word(8) & !MARK,
        favorite: word(8) & MARK != 0,
        materials,
    })
}

/// The saved list of the folder `dir`. A file that is missing or damaged adds no row.
pub fn load(dir: &Path) -> Vec<Recipe> {
    let mut history = Vec::new();
    for index in 0..HISTORY_ROWS {
        let path = dir.join(file_name(index));
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match decode(&bytes) {
            Some(recipe) => append_history(&mut history, recipe),
            None => tracing::warn!(path = %path.display(), "synthesis history: skipped file"),
        }
    }
    history
}

/// Writes one file for each row. Files past the end of the list are left as they are.
fn save(dir: &Path, history: &[Recipe]) {
    for (index, recipe) in history.iter().take(HISTORY_ROWS).enumerate() {
        let path = dir.join(file_name(index));
        if let Err(e) = crate::atomic_file::write_atomically(&path, &encode(recipe)) {
            tracing::warn!(path = %path.display(), error = %e, "synthesis history: save failed");
        }
    }
}

/// What the folder of the loaded character holds, and the list still to be written there.
#[derive(Resource, Debug, Default)]
pub struct SynthesisHistoryStoreRes {
    dir: PathBuf,
    stored: Vec<Recipe>,
    pending: bool,
}

impl DeferredWrite for SynthesisHistoryStoreRes {
    fn write_pending(&mut self) {
        if std::mem::take(&mut self.pending) {
            save(&self.dir, &self.stored);
        }
    }
}

/// Reads the list of a new character, and records a changed list for writing.
fn follow_history(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut store: ResMut<SynthesisHistoryStoreRes>,
    screen: Option<ResMut<SynthesisScreen>>,
) {
    let (Some(mut screen), Some(id), Some(root)) = (
        screen,
        scene_state.snapshot.self_char_id,
        dat_root.0.as_deref(),
    ) else {
        return;
    };
    if screen.history_char != Some(id) {
        store.pending = false;
        store.dir = crate::macro_store::user_dir(root.root(), id);
        store.stored = load(&store.dir);
        screen.history = store.stored.clone();
        screen.history_char = Some(id);
    } else if screen.history != store.stored {
        store.stored.clone_from(&screen.history);
        store.pending = true;
    }
}

/// Keeps the Synthesis History list of each character. This member loads it;
/// [`crate::deferred_write::StorePersistencePlugin`] writes it.
pub struct SynthesisHistoryStorePlugin;

impl Plugin for SynthesisHistoryStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SynthesisHistoryStoreRes>().add_systems(
            Update,
            follow_history
                .after(NativeProviderMenuSet::Effects)
                .run_if(in_state(AppPhase::InGame))
                .run_if(|root: Option<Res<ItemDatRoot>>| root.is_some())
                .run_if(|scene: Option<Res<SceneState>>| scene.is_some()),
        );
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{AppExtStates, NextState};

    use super::*;
    use crate::deferred_write::StorePersistencePlugin;

    const CHAR_ID: u32 = 9;
    const OTHER_CHAR_ID: u32 = 10;

    /// A Mangled Mess of a Wind Crystal and one log, marked.
    fn marked() -> Recipe {
        Recipe {
            product: 29695,
            grade: -1,
            result: 1,
            favorite: true,
            crystal: 4098,
            materials: [698, 0, 0, 0, 0, 0, 0, 0],
        }
    }

    fn lumber() -> Recipe {
        Recipe {
            product: 705,
            crystal: 4098,
            materials: [688, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        }
    }

    #[test]
    fn a_file_has_the_layout_of_the_reference() {
        let bytes = encode(&marked());
        assert_eq!(bytes.len(), 56);
        assert_eq!(&bytes[..8], &[1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bytes[8..HEADER_LEN], md5_of(&bytes[HEADER_LEN..]));
        assert_eq!(
            &bytes[HEADER_LEN..HEADER_LEN + 12],
            &[2, 0, 0, 0, 1, 0xff, 0xff, 0x73, 0x02, 0x90, 0xba, 0x02]
        );
        assert_eq!(&bytes[FILE_LEN - 6..], &[0, 0, 1, 0, 0, 0]);
        assert_eq!(decode(&bytes), Some(marked()));
    }

    #[test]
    fn the_list_comes_back_in_order_with_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &[lumber(), marked()]);
        assert_eq!(load(dir.path()), [lumber(), marked()]);
    }

    #[test]
    fn a_missing_or_damaged_file_adds_no_row() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), []);

        let good = encode(&lumber());
        let mut wrong_checksum = good.clone();
        wrong_checksum[HEADER_LEN + 6] ^= 1;
        let mut wrong_version = good.clone();
        wrong_version[0] = 2;
        let mut empty_record = good.clone();
        empty_record[FILE_LEN - 4..].fill(0);
        let sum = md5_of(&empty_record[HEADER_LEN..]);
        empty_record[8..HEADER_LEN].copy_from_slice(&sum);
        for damaged in [
            &good[..FILE_LEN - 1],
            &wrong_checksum,
            &wrong_version,
            &empty_record,
        ] {
            std::fs::write(dir.path().join(file_name(0)), damaged).unwrap();
            assert_eq!(load(dir.path()), []);
        }

        std::fs::write(dir.path().join(file_name(1)), encode(&marked())).unwrap();
        assert_eq!(load(dir.path()), [marked()]);
    }

    #[test]
    fn a_recipe_in_two_files_is_one_row() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &[marked(), lumber()]);
        std::fs::write(dir.path().join(file_name(2)), encode(&marked())).unwrap();
        assert_eq!(load(dir.path()), [lumber(), marked()]);
    }

    fn select(app: &mut App, id: u32) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
    }

    fn history(app: &App) -> Vec<Recipe> {
        app.world().resource::<SynthesisScreen>().history.clone()
    }

    #[test]
    fn each_character_gets_its_own_list() {
        let install = tempfile::tempdir().unwrap();
        std::fs::write(install.path().join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(install.path().join("FTABLE.DAT"), [0, 0]).unwrap();
        let root = ffxi_dat::DatRoot::open(install.path())
            .unwrap()
            .with_overlays(Vec::new());
        let dir = crate::macro_store::user_dir(install.path(), CHAR_ID);
        save(&dir, &[marked()]);

        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .insert_resource(SceneState::default())
            .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
            .init_resource::<SynthesisScreen>()
            .add_plugins((
                SynthesisHistoryStorePlugin,
                StorePersistencePlugin::<SynthesisHistoryStoreRes>::default(),
            ));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);

        select(&mut app, CHAR_ID);
        assert_eq!(history(&app), [marked()]);

        select(&mut app, OTHER_CHAR_ID);
        assert_eq!(history(&app), []);
        app.world_mut()
            .resource_mut::<SynthesisScreen>()
            .history
            .push(lumber());
        app.update();
        let other = crate::macro_store::user_dir(install.path(), OTHER_CHAR_ID);
        assert_eq!(load(&other), [lumber()]);
        assert_eq!(load(&dir), [marked()]);

        select(&mut app, CHAR_ID);
        assert_eq!(history(&app), [marked()]);
    }
}

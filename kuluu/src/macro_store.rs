//! Retail macro files (kuluu-next-zdd.8.1). The reference reads and writes
//! them in `<install>/USER/<char id>/` (artifacts/zdd8-macros-20261031
//! findings): `mcr{n}.dat` per set (n = book * 10 + set, `mcr.dat` for 0),
//! `mcr.ttl`/`mcr_2.ttl` for the book names. Each file starts with a u32
//! version, a u32, and the MD5 of the rest. Text bytes map to Latin-1 chars so
//! a later save writes the same bytes back (Shift-JIS and auto-translate are
//! unobserved).
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use bevy::prelude::{App, IntoScheduleConfigs, Plugin, Res, ResMut, Update};
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::macro_bar::{Macro, MacroLibrary, BOOKS, MACROS_PER_SET, MACRO_LINES};
use kuluu_render::snapshot::SceneState;

const HEADER_LEN: usize = 24;
const LINE_LEN: usize = 61;
const NAME_LEN: usize = 10;
const MACRO_LEN: usize = 4 + MACRO_LINES * LINE_LEN + NAME_LEN;
pub const SET_FILE_LEN: usize = HEADER_LEN + MACROS_PER_SET * MACRO_LEN;
const BOOK_NAME_LEN: usize = 16;
const BOOKS_PER_TITLE_FILE: usize = 20;

fn latin1(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end].iter().map(|&b| char::from(b)).collect()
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
        .chunks_exact(MACRO_LEN)
        .map(|m| {
            let mut lines: [String; MACRO_LINES] = Default::default();
            for (i, line) in lines.iter_mut().enumerate() {
                let at = 4 + i * LINE_LEN;
                *line = latin1(&m[at..at + LINE_LEN]);
            }
            Macro {
                name: latin1(&m[4 + MACRO_LINES * LINE_LEN..]),
                lines,
            }
        })
        .collect())
}

/// Decode `mcr.ttl` or `mcr_2.ttl`: 20 book names.
pub fn decode_book_names(bytes: &[u8]) -> Result<Vec<String>> {
    let body = body(bytes, HEADER_LEN + BOOKS_PER_TITLE_FILE * BOOK_NAME_LEN)?;
    Ok(body.chunks_exact(BOOK_NAME_LEN).map(latin1).collect())
}

pub fn set_file_name(index: u16) -> String {
    if index == 0 {
        "mcr.dat".to_string()
    } else {
        format!("mcr{index}.dat")
    }
}

/// The character's USER folder under the install.
pub fn user_dir(install: &Path, char_id: u32) -> PathBuf {
    install.join("USER").join(char_id.to_string())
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

/// Load the character's macros on login or character switch.
pub fn sync_macro_library(
    scene_state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut library: ResMut<MacroLibrary>,
) {
    let Some(id) = scene_state.snapshot.self_char_id else {
        return;
    };
    if library.char_id == Some(id) {
        return;
    }
    *library = match dat_root.0.as_deref() {
        Some(root) => load_library(&user_dir(root.root(), id), id),
        None => MacroLibrary {
            char_id: Some(id),
            ..Default::default()
        },
    };
}

/// Host storage for the macro palette: the retail files in the install's
/// USER folder, shared with the reference as retail shares them.
pub struct MacroStorePlugin;

impl Plugin for MacroStorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MacroLibrary>()
            .add_systems(Update, sync_macro_library.run_if(has_dat_root));
    }
}

fn has_dat_root(root: Option<Res<ItemDatRoot>>) -> bool {
    root.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

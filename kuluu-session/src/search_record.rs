//! The persisted record behind the first and fourth tail values of c2s 0x0E0:
//! the time at offset 132 and the byte at offset 139.
//!
//! The reference keeps an 8-byte record in its install (`SYS/ffxiusr.sys`): the
//! time it first needed it, then `0xFFFFFFFF`. A process that creates the record
//! sends the byte 1; a process that reads it back sends 8, the record length.
//! The byte does not follow the account's feature mask
//! (docs/lobby-login-masks-observations-implement-1462-w48-20261222.json).

use std::path::Path;
use std::sync::OnceLock;

const RECORD_FILE: &str = "search-comment.dat";
const RECORD_LEN: usize = 8;
const CREATED_BYTE: u8 = 1;
const READ_BYTE: u8 = RECORD_LEN as u8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SearchRecord {
    pub time: u32,
    pub byte: u8,
}

/// The record of this process. It is read or created once, at the first call.
pub fn for_process(now: u32) -> SearchRecord {
    static RECORD: OnceLock<SearchRecord> = OnceLock::new();
    *RECORD.get_or_init(|| match crate::config_dir::config_file(RECORD_FILE) {
        Ok(path) => load_or_create(&path, now),
        Err(error) => {
            tracing::warn!(%error, "no config directory for the search comment record");
            SearchRecord {
                time: now,
                byte: CREATED_BYTE,
            }
        }
    })
}

/// Reads the record at `path`, or writes one holding `now`.
pub fn load_or_create(path: &Path, now: u32) -> SearchRecord {
    let stored = std::fs::read(path)
        .ok()
        .and_then(|bytes| <[u8; RECORD_LEN]>::try_from(bytes).ok());
    if let Some(record) = stored {
        return SearchRecord {
            time: u32::from_le_bytes([record[0], record[1], record[2], record[3]]),
            byte: READ_BYTE,
        };
    }
    let mut record = [0xFF; RECORD_LEN];
    record[..4].copy_from_slice(&now.to_le_bytes());
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, record));
    if let Err(error) = written {
        tracing::warn!(%error, path = %path.display(), "cannot write the search comment record");
    }
    SearchRecord {
        time: now,
        byte: CREATED_BYTE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_load_creates_the_record_and_later_loads_read_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kuluu").join(RECORD_FILE);
        let created = load_or_create(&path, 0x6ad8_1341);
        assert_eq!(
            created,
            SearchRecord {
                time: 0x6ad8_1341,
                byte: 1
            }
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            [0x41, 0x13, 0xd8, 0x6a, 0xff, 0xff, 0xff, 0xff]
        );
        assert_eq!(
            load_or_create(&path, 0x7000_0000),
            SearchRecord {
                time: 0x6ad8_1341,
                byte: 8
            }
        );
    }
}

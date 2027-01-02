//! The PlayOnline messages Kuluu has received, kept in the config folder.
//!
//! The service copy is deleted once a message is saved here, so this file is
//! then the only one. As in the reference, the content is the body bytes and
//! the header lives only in the name
//! (`docs/playonline-message-wire-form-implement-ae58-w7-20270102.md`). The
//! name here is the header in hex: the wire name is case-sensitive, and many
//! volumes are not.
//!
//! Errors name the folder, never a file: a file name holds member ids.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{ensure, Context, Result};

use ffxi_pol::message::{MessageHeader, HEADER_LEN};

/// Received and not yet read.
const UNREAD_DIR: [&str; 2] = ["r", "b"];

#[derive(Clone, Debug)]
pub struct MessageStore {
    root: PathBuf,
}

impl MessageStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn default_root() -> Result<PathBuf> {
        crate::config_dir::config_file("messages")
    }

    fn unread_dir(&self) -> PathBuf {
        self.root.join(UNREAD_DIR[0]).join(UNREAD_DIR[1])
    }

    /// Keep a received message, and say whether it was not held before. The
    /// body must have the size the header gives. Returns only once the bytes
    /// are on the disk.
    pub fn save_received(&self, header: &MessageHeader, body: &[u8]) -> Result<bool> {
        ensure!(
            body.len() == header.body_len() as usize,
            "the message body is not the size its header gives"
        );
        let dir = self.unread_dir();
        fs::create_dir_all(&dir).with_context(|| format!("create dir {}", dir.display()))?;
        let name = hex::encode(header.to_wire());
        let path = dir.join(&name);
        let new = !path
            .try_exists()
            .with_context(|| format!("look in {}", dir.display()))?;

        static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
        let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!("{name}.{}.{n}.tmp", std::process::id()));
        let written = write_durably(&temp, body).and_then(|()| fs::rename(&temp, &path));
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
            .and_then(|()| sync_dir(&dir))
            .with_context(|| format!("write a message in {}", dir.display()))?;
        Ok(new)
    }

    /// The headers of the unread messages, the oldest send time first, which
    /// is the order the reference lists them in.
    pub fn unread(&self) -> Result<Vec<MessageHeader>> {
        let dir = self.unread_dir();
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("read {}", dir.display())),
        };
        let mut headers = Vec::new();
        for entry in entries {
            let name = entry
                .with_context(|| format!("read {}", dir.display()))?
                .file_name();
            let mut wire = [0u8; HEADER_LEN];
            // A temporary or foreign file is not a message.
            if hex::decode_to_slice(name.as_encoded_bytes(), &mut wire).is_ok() {
                headers.push(MessageHeader::from_wire(wire));
            }
        }
        headers.sort_by_key(|header| (header.sent_at(), header.to_wire()));
        Ok(headers)
    }
}

fn write_durably(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Make the rename itself durable.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(sent_at: u32, body_len: u32) -> MessageHeader {
        let mut wire = [0u8; HEADER_LEN];
        wire[0x34..0x38].copy_from_slice(&sent_at.to_le_bytes());
        wire[0x38..0x3C].copy_from_slice(&body_len.to_le_bytes());
        MessageHeader::from_wire(wire)
    }

    #[test]
    fn a_saved_body_is_new_once_and_the_name_gives_the_header_back() {
        let root = tempfile::tempdir().unwrap();
        let store = MessageStore::new(root.path());
        assert!(store.unread().unwrap().is_empty());
        let later = header(20, 4);
        let earlier = header(10, 4);
        assert!(store.save_received(&later, b"late").unwrap());
        assert!(store.save_received(&earlier, b"soon").unwrap());
        assert!(!store.save_received(&later, b"late").unwrap());
        assert_eq!(store.unread().unwrap(), [earlier, later]);
        let file = store.unread_dir().join(hex::encode(later.to_wire()));
        assert_eq!(fs::read(file).unwrap(), b"late");
        assert_eq!(fs::read_dir(store.unread_dir()).unwrap().count(), 2);
    }

    #[test]
    fn a_body_of_the_wrong_size_is_not_saved() {
        let root = tempfile::tempdir().unwrap();
        let store = MessageStore::new(root.path());
        assert!(store.save_received(&header(1, 5), b"four").is_err());
        assert!(store.unread().unwrap().is_empty());
    }
}

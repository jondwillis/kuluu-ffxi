//! Crash-safe file replacement shared by the settings stores.
//!
//! Several Kuluu processes share one settings directory. Each save writes a
//! temp file whose name is unique per process and per call, then renames it
//! over the target, so concurrent saves never rename each other's temp file.
//! A target marked read-only is left as it is.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

/// Returns a temp path beside `path`, unique to this process and call.
fn temp_path(path: &Path) -> PathBuf {
    let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.{n}.tmp", std::process::id()));
    path.with_file_name(name)
}

/// Replaces `path` with `bytes`. Creates the parent directory, writes and
/// syncs a unique temp file, then renames it over `path`. A read-only `path`
/// is [`std::io::ErrorKind::PermissionDenied`].
pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_atomically_with_mode(path, bytes, None)
}

/// [`write_atomically`] with a Unix file mode for the new file, such as
/// `0o600` for secrets. Other platforms ignore the mode.
pub fn write_atomically_with_mode(
    path: &Path,
    bytes: &[u8],
    mode: Option<u32>,
) -> std::io::Result<()> {
    // A Unix rename replaces a read-only file, which its owner marked to keep.
    if std::fs::metadata(path).is_ok_and(|file| file.permissions().readonly()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = temp_path(path);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let written = opts.open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&tmp, path));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    renamed
}

/// Moves a settings file that would not load out of the way of the next save, and warns once.
///
/// The file becomes `<name>.damaged`, or the first free `<name>.damaged.2`, `.3`, and so on, so
/// an earlier set-aside file is never replaced.
pub fn set_aside_damaged(path: &Path, label: &str, error: &anyhow::Error) {
    match move_aside(path) {
        Ok(kept) => tracing::warn!(
            path = %path.display(),
            kept = %kept.display(),
            error = %error,
            "{label}: settings file is damaged; kept aside, using defaults",
        ),
        Err(move_error) => tracing::warn!(
            path = %path.display(),
            error = %error,
            move_error = %move_error,
            "{label}: settings file is damaged and could not be set aside; using defaults",
        ),
    }
}

/// Renames `path` to a damaged-file name that this call reserved by creating it.
fn move_aside(path: &Path) -> std::io::Result<PathBuf> {
    let mut base = path.file_name().unwrap_or_default().to_owned();
    base.push(".damaged");
    let mut n = 1u32;
    let kept = loop {
        let mut name = base.clone();
        if n > 1 {
            name.push(format!(".{n}"));
        }
        let candidate = path.with_file_name(name);
        let reserved = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate);
        match reserved {
            Ok(_) => break candidate,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = std::fs::rename(path, &kept) {
        let _ = std::fs::remove_file(&kept);
        return Err(e);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("kuluu-atomic-{tag}-{}-{n}", std::process::id()))
    }

    #[test]
    fn writes_into_missing_directory() {
        let dir = scratch("missing");
        let path = dir.join("a").join("b.json");
        write_atomically(&path, b"hello").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaves_no_temp_file_after_success() {
        let dir = scratch("clean");
        let path = dir.join("s.json");
        write_atomically(&path, b"1").unwrap();
        write_atomically(&path, b"2").unwrap();
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from("s.json")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removes_temp_file_when_rename_fails() {
        let dir = scratch("fail");
        let path = dir.join("target");
        std::fs::create_dir_all(path.join("occupied")).unwrap();
        assert!(write_atomically(&path, b"x").is_err());
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(names.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_read_only_file_is_refused_and_kept() {
        let dir = scratch("readonly");
        let path = dir.join("s.json");
        write_atomically(&path, b"kept").unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions).unwrap();

        let error = write_atomically(&path, b"new").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_damaged_file_does_not_replace_the_first() {
        let dir = scratch("aside");
        let path = dir.join("s.json");
        let error = anyhow::anyhow!("bad");
        for bytes in [&b"one"[..], &b"two"[..]] {
            write_atomically(&path, bytes).unwrap();
            set_aside_damaged(&path, "test", &error);
            assert!(!path.exists());
        }
        assert_eq!(std::fs::read(dir.join("s.json.damaged")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.join("s.json.damaged.2")).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_saves_of_one_path_never_fail() {
        let dir = scratch("race");
        let path = dir.join("shared.json");
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..200 {
                        write_atomically(&path, format!("{t}-{i}").as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert!(std::fs::read(&path).is_ok());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

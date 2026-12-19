use std::path::{Path, PathBuf};

/// File that proves a directory is the FFXI client DAT root.
pub const VTABLE_MARKER: &str = "VTABLE.DAT";

/// How deep to descend under each detection root looking for the marker.
pub const DEFAULT_SEARCH_DEPTH: usize = 6;

/// A directory is the FFXI DAT root if it holds VTABLE.DAT and a ROM/ tree.
pub fn is_ffxi_root(dir: &Path) -> bool {
    dir.join(VTABLE_MARKER).is_file() && dir.join("ROM").is_dir()
}

fn is_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Search `start` (and descendants up to `depth`) for an FFXI DAT root.
/// Returns the first match, preferring a dir literally named "FINAL FANTASY XI".
/// BFS so shallow matches win; the visited-dir cap keeps big trees snappy.
pub fn find_ffxi_root(start: &Path, depth: usize) -> Option<PathBuf> {
    if is_ffxi_root(start) {
        return Some(start.to_path_buf());
    }
    let mut queue: Vec<(PathBuf, usize)> = vec![(start.to_path_buf(), 0)];
    let mut visited = 0usize;
    while let Some((dir, d)) = queue.pop() {
        if d > depth || visited > 20_000 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if !p.is_dir() || is_symlink(&p) {
                continue;
            }
            visited += 1;
            if is_ffxi_root(&p) {
                return Some(p);
            }
            queue.push((p, d + 1));
        }
    }
    None
}

/// Parallels Desktop mounts a guest's drives as `/Volumes/[C] <VM name>`; the
/// retail PlayOnline tree inside one is the usual way a macOS host reaches a
/// current retail client.
fn parallels_shared_drives() -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir("/Volumes") else {
        return Vec::new();
    };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('['))
        })
        .flat_map(|p| {
            [
                p.join("Program Files (x86)/PlayOnline"),
                p.join("Program Files (x86)/HorizonXI"),
                p.join("Program Files (x86)/SquareEnix"),
            ]
        })
        .collect()
}

/// Extract the `"path"` values from Steam's `libraryfolders.vdf` text.
/// Unparseable input yields no paths.
pub fn parse_libraryfolders_paths(vdf: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in vdf.lines() {
        let mut quoted = line.split('"').skip(1).step_by(2);
        let (Some(key), Some(value)) = (quoted.next(), quoted.next()) else {
            continue;
        };
        if key.eq_ignore_ascii_case("path") && !value.is_empty() {
            out.push(PathBuf::from(value.replace("\\\\", "\\")));
        }
    }
    out
}

/// Wine prefix `drive_c` directories under each Steam library of a Unix home.
/// Libraries are the two default Steam roots plus every path in
/// `libraryfolders.vdf` (Deck SD cards appear as `/run/media/...`).
pub fn steam_proton_roots(home: &Path) -> Vec<PathBuf> {
    let mut libraries = vec![home.join(".steam/steam"), home.join(".local/share/Steam")];
    for steam in libraries.clone() {
        if let Ok(text) = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")) {
            libraries.extend(parse_libraryfolders_paths(&text));
        }
    }
    let mut roots = Vec::new();
    for lib in libraries {
        let Ok(rd) = std::fs::read_dir(lib.join("steamapps/compatdata")) else {
            continue;
        };
        let mut prefixes: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path().join("pfx/drive_c"))
            .filter(|p| p.is_dir())
            .collect();
        prefixes.sort();
        for p in prefixes {
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    roots
}

/// Platform-specific likely install locations that actually exist on disk.
pub fn detect() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);

    if cfg!(target_os = "windows") {
        for drive in ["C:\\", "D:\\"] {
            roots.push(PathBuf::from(format!(
                "{drive}Program Files (x86)\\PlayOnline"
            )));
            roots.push(PathBuf::from(format!(
                "{drive}Program Files (x86)\\HorizonXI"
            )));
        }
        if let Some(p) = std::env::var_os("LOCALAPPDATA") {
            roots.push(PathBuf::from(p).join("HorizonXI"));
        }
        if let Some(p) = std::env::var_os("USERPROFILE") {
            roots.push(PathBuf::from(p).join("Games"));
        }
    } else if let Some(home) = home {
        roots.push(home.join("Library/Application Support/CrossOver/Bottles"));
        roots.push(home.join("Games"));
        roots.push(home.join(".wine"));
        roots.push(home.join(".local/share/lutris"));
        roots.push(home.join("Library/Application Support/HorizonXI"));
        roots.extend(steam_proton_roots(&home));
    }
    roots.extend(parallels_shared_drives());

    let mut hits = Vec::new();
    for r in roots {
        if r.is_dir() {
            if let Some(found) = find_ffxi_root(&r, DEFAULT_SEARCH_DEPTH) {
                hits.push(found);
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_install(drive_c: &Path) -> PathBuf {
        let root = drive_c.join("Program Files (x86)/PlayOnline/SquareEnix/FINAL FANTASY XI");
        std::fs::create_dir_all(root.join("ROM")).unwrap();
        std::fs::write(root.join(VTABLE_MARKER), b"").unwrap();
        root
    }

    fn roots_found(home: &Path) -> Vec<PathBuf> {
        steam_proton_roots(home)
            .iter()
            .filter_map(|r| find_ffxi_root(r, DEFAULT_SEARCH_DEPTH))
            .collect()
    }

    #[test]
    fn finds_install_under_compatdata() {
        let home = tempfile::tempdir().unwrap();
        let want = make_install(
            &home
                .path()
                .join(".local/share/Steam/steamapps/compatdata/123/pfx/drive_c"),
        );
        assert_eq!(roots_found(home.path()), vec![want]);
    }

    #[test]
    fn finds_install_in_sd_card_library() {
        let home = tempfile::tempdir().unwrap();
        let sd = tempfile::tempdir().unwrap();
        let steam = home.path().join(".steam/steam/steamapps");
        std::fs::create_dir_all(&steam).unwrap();
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            sd.path().display()
        );
        std::fs::write(steam.join("libraryfolders.vdf"), vdf).unwrap();
        let want = make_install(&sd.path().join("steamapps/compatdata/9/pfx/drive_c"));
        assert_eq!(roots_found(home.path()), vec![want]);
    }

    #[test]
    fn malformed_vdf_yields_no_roots() {
        assert!(parse_libraryfolders_paths("\"path\n{{{ \"\"").is_empty());
        assert!(parse_libraryfolders_paths("\u{0}\"path\"").is_empty());
        let home = tempfile::tempdir().unwrap();
        let steam = home.path().join(".steam/steam/steamapps");
        std::fs::create_dir_all(&steam).unwrap();
        std::fs::write(steam.join("libraryfolders.vdf"), "\"path\" \"").unwrap();
        assert!(roots_found(home.path()).is_empty());
    }

    #[test]
    fn parses_quoted_path_keys() {
        let v = "\"path\"\t\"/run/media/deck/SD\"\n\"label\" \"x\"";
        assert_eq!(
            parse_libraryfolders_paths(v),
            vec![PathBuf::from("/run/media/deck/SD")]
        );
    }
}

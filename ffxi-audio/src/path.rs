use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioKind {
    Bgm,
    Sfx,
}

/// The sound folders, in the order they are searched: `sound`, then `sound2` to `sound9`
/// (docs/charts/audio-missing-music-track.md#missing-track-file).
const SOUND_DIRS: [&str; 9] = [
    "sound", "sound2", "sound3", "sound4", "sound5", "sound6", "sound7", "sound8", "sound9",
];

pub fn find_audio(install_root: &Path, kind: AudioKind, id: u32) -> Option<PathBuf> {
    for dir in SOUND_DIRS {
        let sound_dir = install_root.join(dir);
        let candidate = match kind {
            AudioKind::Bgm => sound_dir
                .join("win")
                .join("music")
                .join("data")
                .join(format!("music{:03}.bgw", id)),
            AudioKind::Sfx => sound_dir
                .join("win")
                .join("se")
                .join(format!("se{:03}", id / 1000))
                .join(format!("se{:06}.spw", id)),
        };
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgm_path_layout() {
        let root = Path::new("/install");

        assert!(find_audio(root, AudioKind::Bgm, 101).is_none());
    }

    #[test]
    fn only_the_reference_sound_folders_are_searched() {
        let root = std::env::temp_dir().join(format!("kuluu-sound-dirs-{}", std::process::id()));
        let place = |dir: &str, id: u32| {
            let data = root.join(dir).join("win").join("music").join("data");
            std::fs::create_dir_all(&data).unwrap();
            std::fs::write(data.join(format!("music{id:03}.bgw")), []).unwrap();
        };
        place("sound1", 1);
        place("sound10", 10);
        place("sound2", 2);
        place("sound9", 9);
        place("sound9", 2);
        let found = |id| find_audio(&root, AudioKind::Bgm, id);
        let (unlisted_one, unlisted_ten) = (found(1), found(10));
        let (second, ninth) = (found(2), found(9));
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((unlisted_one, unlisted_ten), (None, None));
        assert!(second.unwrap().starts_with(root.join("sound2")));
        assert!(ninth.unwrap().starts_with(root.join("sound9")));
    }
}

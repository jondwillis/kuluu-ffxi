//! The player's screenshot album: where a capture lands, how it is encoded,
//! and how many entries the album may hold.
//!
//! Observed reference behaviour (sv4u, baseline profile): the album folder is
//! never created; a missing folder, a file in its place, a directory at the
//! target name or an unwritable folder all fail; a regular file at the target
//! name is overwritten. The reported count is the existing entry count plus
//! one, taken before the write, so an overwrite still counts.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy::prelude::Resource;
use chrono::NaiveDateTime;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, RgbImage};
use kuluu_render::ui_font::raster_line;

/// The album holds at most this many captures.
pub const ALBUM_CAPACITY: u32 = 200;
/// Decoded size of every album JPEG at the baseline 1280x720 launch.
pub const ALBUM_WIDTH: u32 = 512;
pub const ALBUM_HEIGHT: u32 = 382;
/// Text of the JPEG comment segment the reference writes.
pub const ALBUM_COPYRIGHT: &str = "(C) SQUARE ENIX";
const ALBUM_QUALITY: u8 = 85;
/// The mark the reference draws into the lower-right pixels of every capture. Its place and
/// size are read from a 512x382 reference capture
/// (artifacts/sv4u-album-failures-20261212/album-final-tree).
const ALBUM_MARK: &str = "\u{00A9} SQUARE ENIX";
const MARK_CAP_PX: f32 = 6.0;
const MARK_WIDTH_PX: f32 = 37.0;
const MARK_RIGHT_MARGIN_PX: u32 = 6;
const MARK_BOTTOM_MARGIN_PX: u32 = 10;
const MARK_LEVEL: f32 = 225.0;

#[derive(Debug)]
pub enum AlbumError {
    /// The folder is absent or something other than a directory.
    NoFolder,
    /// The album already holds [`ALBUM_CAPACITY`] captures.
    Full,
    Io(std::io::Error),
    Encode(image::ImageError),
}

/// Owns the album location and serializes commits to it.
#[derive(Resource, Clone, Debug)]
pub struct ScreenshotAlbumWriter {
    dir: PathBuf,
    /// Whether this client process has saved a capture. The lock also
    /// serializes commits.
    has_saved: Arc<Mutex<bool>>,
}

impl ScreenshotAlbumWriter {
    /// `dir` is the absolute album folder. The writer never creates it.
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            has_saved: Arc::default(),
        }
    }

    /// The same writer for another folder. It keeps what the process has
    /// saved.
    pub fn moved_to(&self, dir: PathBuf) -> Self {
        Self {
            dir,
            has_saved: Arc::clone(&self.has_saved),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file name of a capture: the first three characters of the
    /// character name, the local time as `yymmddHHMMSS`, and `a` for the
    /// first capture the client process saves or `b` for a later one
    /// (docs/chat-log-layout-leftovers-and-screenshot-name-observations-implement-0e8f-w84-20261225.json).
    pub fn file_name(character: &str, now: NaiveDateTime, first: bool) -> String {
        let prefix: String = character.chars().take(3).collect();
        let suffix = if first { 'a' } else { 'b' };
        format!("{prefix}{}{suffix}.jpg", now.format("%y%m%d%H%M%S"))
    }

    /// Entries already in the album; only `.jpg` names count.
    pub fn entry_count(&self) -> Result<u32, AlbumError> {
        if !self.dir.is_dir() {
            return Err(AlbumError::NoFolder);
        }
        let entries = fs::read_dir(&self.dir).map_err(AlbumError::Io)?;
        let count = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                Path::new(&entry.file_name())
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jpg"))
            })
            .count();
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Writes one capture and returns the count to report. A failure leaves
    /// no partial file under the target name and holds nothing for the next
    /// press.
    pub fn commit(
        &self,
        character: &str,
        now: NaiveDateTime,
        frame: &DynamicImage,
    ) -> Result<u32, AlbumError> {
        let mut has_saved = self
            .has_saved
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let existing = self.entry_count()?;
        if existing >= ALBUM_CAPACITY {
            return Err(AlbumError::Full);
        }
        let jpeg = encode_album_jpeg(frame)?;
        let target = self.dir.join(Self::file_name(character, now, !*has_saved));
        let written = fs::File::create(&target)
            .and_then(|mut file| file.write_all(&jpeg).and_then(|()| file.flush()));
        if let Err(error) = written {
            // A directory at the target name is not ours to remove.
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
            return Err(AlbumError::Io(error));
        }
        *has_saved = true;
        Ok(existing + 1)
    }
}

/// Resizes to the album size, encodes a JPEG and adds the copyright comment.
fn encode_album_jpeg(frame: &DynamicImage) -> Result<Vec<u8>, AlbumError> {
    let mut rgb = frame
        .resize_exact(ALBUM_WIDTH, ALBUM_HEIGHT, FilterType::Triangle)
        .to_rgb8();
    draw_mark(&mut rgb);
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, ALBUM_QUALITY)
        .encode(
            rgb.as_raw(),
            ALBUM_WIDTH,
            ALBUM_HEIGHT,
            ExtendedColorType::Rgb8,
        )
        .map_err(AlbumError::Encode)?;
    Ok(with_comment(jpeg, ALBUM_COPYRIGHT))
}

/// Blends [`ALBUM_MARK`] into the lower-right corner.
fn draw_mark(rgb: &mut RgbImage) {
    let left = (rgb.width() - MARK_RIGHT_MARGIN_PX) as i32 - MARK_WIDTH_PX as i32;
    let baseline = (rgb.height() - MARK_BOTTOM_MARGIN_PX) as i32;
    raster_line(ALBUM_MARK, MARK_CAP_PX, MARK_WIDTH_PX, |x, y, coverage| {
        let (x, y) = (left + x, baseline + y);
        let inside = |v: i32, side: u32| u32::try_from(v).ok().filter(|&v| v < side);
        let (Some(x), Some(y)) = (inside(x, rgb.width()), inside(y, rgb.height())) else {
            return;
        };
        for channel in &mut rgb.get_pixel_mut(x, y).0 {
            let under = f32::from(*channel);
            *channel = (under + (MARK_LEVEL - under) * coverage.clamp(0.0, 1.0)).round() as u8;
        }
    });
}

/// Inserts a COM segment right after the SOI marker.
fn with_comment(jpeg: Vec<u8>, comment: &str) -> Vec<u8> {
    if jpeg.len() < 2 {
        return jpeg;
    }
    let length = u16::try_from(comment.len() + 2).unwrap_or(u16::MAX);
    let mut out = Vec::with_capacity(jpeg.len() + comment.len() + 4);
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xFE]);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(comment.as_bytes());
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(second: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 12)
            .unwrap()
            .and_hms_opt(9, 9, second)
            .unwrap()
    }

    fn frame() -> DynamicImage {
        DynamicImage::new_rgb8(64, 36)
    }

    fn album() -> (tempfile::TempDir, ScreenshotAlbumWriter) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("FinalFantasyXI");
        fs::create_dir(&dir).unwrap();
        (root, ScreenshotAlbumWriter::new(dir))
    }

    #[test]
    fn names_use_three_letters_and_local_time() {
        assert_eq!(
            ScreenshotAlbumWriter::file_name("Surveyfivn", at(5), true),
            "Sur261212090905a.jpg"
        );
        assert_eq!(
            ScreenshotAlbumWriter::file_name("Surveyfivn", at(5), false),
            "Sur261212090905b.jpg"
        );
    }

    #[test]
    fn the_first_saved_capture_ends_in_a_and_later_ones_in_b() {
        let (_root, writer) = album();
        let saved = |name: &str| writer.dir().join(name).is_file();
        writer.commit("Sur", at(1), &frame()).unwrap();
        assert!(saved("Sur261212090901a.jpg"));
        writer.commit("Sur", at(2), &frame()).unwrap();
        assert!(saved("Sur261212090902b.jpg"));
        for entry in fs::read_dir(writer.dir()).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        writer.commit("Sur", at(3), &frame()).unwrap();
        assert!(saved("Sur261212090903b.jpg"), "an empty folder keeps b");
        let moved = writer.moved_to(writer.dir().to_path_buf());
        moved.commit("Sur", at(4), &frame()).unwrap();
        assert!(saved("Sur261212090904b.jpg"), "a new folder keeps b");
    }

    #[test]
    fn a_failed_first_write_does_not_use_up_the_a() {
        let (_root, writer) = album();
        let blocked = writer.dir().join("Sur261212090901a.jpg");
        fs::create_dir(&blocked).unwrap();
        assert!(writer.commit("Sur", at(1), &frame()).is_err());
        writer.commit("Sur", at(2), &frame()).unwrap();
        assert!(writer.dir().join("Sur261212090902a.jpg").is_file());
    }

    #[test]
    fn success_writes_a_sized_jpeg_with_the_comment_and_counts_it() {
        let (_root, writer) = album();
        assert_eq!(writer.commit("Surveyfivn", at(1), &frame()).unwrap(), 1);
        assert_eq!(writer.commit("Surveyfivn", at(2), &frame()).unwrap(), 2);
        let bytes = fs::read(writer.dir().join("Sur261212090901a.jpg")).unwrap();
        let decoded =
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (ALBUM_WIDTH, ALBUM_HEIGHT)
        );
        assert!(bytes
            .windows(ALBUM_COPYRIGHT.len())
            .any(|w| w == ALBUM_COPYRIGHT.as_bytes()));
    }

    #[test]
    fn the_mark_is_drawn_in_the_lower_right_pixels() {
        let mut rgb = RgbImage::new(ALBUM_WIDTH, ALBUM_HEIGHT);
        draw_mark(&mut rgb);
        let lit: Vec<(u32, u32)> = rgb
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0[0] > 0)
            .map(|(x, y, _)| (x, y))
            .collect();
        assert!(!lit.is_empty());
        let left = ALBUM_WIDTH - MARK_RIGHT_MARGIN_PX - MARK_WIDTH_PX as u32;
        assert!(lit
            .iter()
            .all(|&(x, y)| x >= left - 1 && x < ALBUM_WIDTH - 4 && y > 360 && y < 376));
    }

    #[test]
    fn a_missing_folder_fails_is_not_created_and_recovers() {
        let (_root, writer) = album();
        fs::remove_dir(writer.dir()).unwrap();
        assert!(matches!(
            writer.commit("Sur", at(1), &frame()),
            Err(AlbumError::NoFolder)
        ));
        assert!(!writer.dir().exists());
        fs::create_dir(writer.dir()).unwrap();
        assert_eq!(writer.commit("Sur", at(2), &frame()).unwrap(), 1);
    }

    #[test]
    fn a_file_in_place_of_the_folder_fails_then_recovers() {
        let (_root, writer) = album();
        fs::remove_dir(writer.dir()).unwrap();
        fs::write(writer.dir(), b"x").unwrap();
        assert!(matches!(
            writer.commit("Sur", at(1), &frame()),
            Err(AlbumError::NoFolder)
        ));
        fs::remove_file(writer.dir()).unwrap();
        fs::create_dir(writer.dir()).unwrap();
        assert_eq!(writer.commit("Sur", at(2), &frame()).unwrap(), 1);
    }

    #[test]
    fn a_directory_at_the_target_name_fails_keeps_the_count_and_recovers() {
        let (_root, writer) = album();
        writer.commit("Sur", at(1), &frame()).unwrap();
        let blocked = writer
            .dir()
            .join(ScreenshotAlbumWriter::file_name("Sur", at(2), false));
        fs::create_dir(&blocked).unwrap();
        let before = writer.entry_count().unwrap();
        assert!(matches!(
            writer.commit("Sur", at(2), &frame()),
            Err(AlbumError::Io(_))
        ));
        assert!(blocked.is_dir(), "the directory is left alone");
        assert_eq!(writer.entry_count().unwrap(), before);
        assert_eq!(writer.commit("Sur", at(3), &frame()).unwrap(), before + 1);
    }

    #[test]
    fn a_regular_file_at_the_target_name_is_overwritten_and_still_counts() {
        let (_root, writer) = album();
        let name = ScreenshotAlbumWriter::file_name("Sur", at(1), true);
        fs::write(writer.dir().join(&name), b"old").unwrap();
        fs::write(writer.dir().join("decoy.jpg"), b"old").unwrap();
        assert_eq!(writer.commit("Sur", at(1), &frame()).unwrap(), 3);
        assert_eq!(writer.entry_count().unwrap(), 2);
        assert_ne!(fs::read(writer.dir().join(&name)).unwrap(), b"old");
    }

    #[cfg(unix)]
    #[test]
    fn an_unwritable_folder_fails_and_recovers_once_writable() {
        use std::os::unix::fs::PermissionsExt;
        let (_root, writer) = album();
        let set = |mode| fs::set_permissions(writer.dir(), fs::Permissions::from_mode(mode));
        set(0o555).unwrap();
        // A privileged test user can still write; assert the failure only when it cannot.
        let result = writer.commit("Sur", at(1), &frame());
        set(0o755).unwrap();
        if let Err(error) = result {
            assert!(matches!(error, AlbumError::Io(_)));
            assert_eq!(writer.entry_count().unwrap(), 0);
        }
        assert!(writer.commit("Sur", at(2), &frame()).is_ok());
    }

    #[test]
    fn the_album_refuses_at_capacity_and_resumes_after_a_slot_frees() {
        let (_root, writer) = album();
        for n in 0..ALBUM_CAPACITY - 1 {
            fs::write(writer.dir().join(format!("old{n}.jpg")), b"x").unwrap();
        }
        assert_eq!(writer.commit("Sur", at(1), &frame()).unwrap(), 200);
        assert!(matches!(
            writer.commit("Sur", at(2), &frame()),
            Err(AlbumError::Full)
        ));
        assert_eq!(writer.entry_count().unwrap(), 200);
        fs::remove_file(writer.dir().join("old0.jpg")).unwrap();
        assert_eq!(writer.commit("Sur", at(3), &frame()).unwrap(), 200);
    }
}

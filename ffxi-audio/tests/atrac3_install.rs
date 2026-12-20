//! ATRAC3 BGW decoding against the game install's music files.
//!
//! These tests read the install that `FFXI_DAT_PATH` names and return early
//! without one. `scripts/cargo.py test` sets it to the reference baseline game.

use std::path::{Path, PathBuf};

use ffxi_audio::{atrac3, decode_file, find_audio, parse_bgw, AudioKind, SampleFormat};

fn install() -> Option<PathBuf> {
    ffxi_dat::archive::open_test_install().map(|root| root.root().to_path_buf())
}

fn music_files(install: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for n in 0..=15u32 {
        let dir = match n {
            0 => install.join("sound"),
            n => install.join(format!("sound{n}")),
        };
        let Ok(entries) = std::fs::read_dir(dir.join("win").join("music").join("data")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "bgw") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn peak_and_rms(samples: &[f32]) -> (f32, f32) {
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let energy: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (peak, (energy / samples.len().max(1) as f64).sqrt() as f32)
}

#[test]
fn einherjar_chamber_first_frames_decode() {
    let Some(install) = install() else {
        return;
    };
    let path = find_audio(&install, AudioKind::Bgm, 143).expect("music143.bgw");
    let bytes = std::fs::read(&path).unwrap();
    let header = parse_bgw(&bytes).unwrap();
    assert_eq!(header.format, SampleFormat::Atrac3);
    let layout = header.atrac3.expect("ATRAC3 layout");
    let samples = atrac3::decode_frames(&bytes[48..], layout, 200).unwrap();
    assert_eq!(samples.len(), 200 * atrac3::FRAME_LINES * 2);
    assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    let (peak, rms) = peak_and_rms(&samples);
    eprintln!("music143 first 200 frames: peak {peak:.4} rms {rms:.4}");
    assert!(rms > 0.005, "decoded audio is near silent (rms {rms})");
}

/// Decodes one file and returns a report line, or an error line.
fn check_file(path: &Path) -> Result<(bool, String), String> {
    let decoded = decode_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let header = parse_bgw(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let (peak, rms) = peak_and_rms(&decoded.samples);
    let is_atrac3 = header.format == SampleFormat::Atrac3;
    if is_atrac3 && decoded.frames() as u32 != header.total_samples_per_channel() {
        return Err(format!(
            "{}: decoded {} samples per channel, header says {}",
            path.display(),
            decoded.frames(),
            header.total_samples_per_channel()
        ));
    }
    let clipped = decoded.samples.iter().filter(|s| s.abs() >= 1.0).count();
    let line = format!(
        "{}: {:?}, {} samples per channel, loop {:?}, peak {peak:.4}, rms {rms:.4}, clipped {clipped}",
        path.display(),
        header.format,
        decoded.frames(),
        decoded.loop_start_sample,
    );
    Ok((is_atrac3, line))
}

#[test]
fn every_music_bgw_decodes() {
    let Some(install) = install() else {
        return;
    };
    let files = music_files(&install);
    assert!(!files.is_empty(), "no music BGW files in the install");
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let chunk = files.len().div_ceil(workers);
    let results: Vec<Result<(bool, String), String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(|p| check_file(p)).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("decode thread panicked"))
            .collect()
    });
    let mut atrac3_files = 0;
    let mut failures = Vec::new();
    for result in results {
        match result {
            Ok((is_atrac3, line)) => {
                atrac3_files += usize::from(is_atrac3);
                eprintln!("{line}");
            }
            Err(line) => failures.push(line),
        }
    }
    assert!(
        failures.is_empty(),
        "failed to decode:\n{}",
        failures.join("\n")
    );
    eprintln!("decoded {} music files, {atrac3_files} ATRAC3", files.len());
}

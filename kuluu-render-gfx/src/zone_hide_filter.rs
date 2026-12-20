//! Diagnostic hide list for zone placements, off unless the variable below is set.
//!
//! `KULUU_ZONE_HIDE_FILE` names a text file that the client re-reads about twice a second.
//! Each whitespace- or comma-separated token is an exact placement name (at most 16 bytes),
//! or a prefix when it ends in `*`, so a trial can bisect a zone's placements by name.
//! A token `name@X/Z` hides only the instance within one unit of world X and Z.
//! A named placement is hidden after the LOD pick, so a dark mesh in a frame can be named by
//! hiding candidates one at a time. An empty or missing file hides nothing. Without the
//! variable nothing is read, so the baseline and enhanced profiles are unaffected.

use bevy::math::Vec3;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const FILE_ENV: &str = "KULUU_ZONE_HIDE_FILE";
const REREAD: Duration = Duration::from_millis(500);

/// Parse the hide file into placement names.
fn parse(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// True when the diagnostic file names the 16-byte placement id for hiding.
pub fn hides_placement(id: &[u8; 16], world: Vec3) -> bool {
    static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static CURRENT: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
    let Some(path) = PATH.get_or_init(|| std::env::var_os(FILE_ENV).map(Into::into)) else {
        return false;
    };
    let Ok(mut current) = CURRENT.lock() else {
        return false;
    };
    if current
        .as_ref()
        .is_none_or(|(read, _)| read.elapsed() >= REREAD)
    {
        let names = std::fs::read_to_string(path)
            .map(|t| parse(&t))
            .unwrap_or_default();
        *current = Some((Instant::now(), names));
    }
    let len = id.iter().position(|&b| b == 0).unwrap_or(id.len());
    let name = id[..len].trim_ascii_end();
    current
        .as_ref()
        .is_some_and(|(_, names)| names.iter().any(|n| token_names(n, name, world)))
}

/// True when `token` is exactly `name`, or a `*`-terminated prefix of it.
/// An `@X/Z` suffix also requires the instance to sit within one unit of `world`.
fn token_names(token: &str, name: &[u8], world: Vec3) -> bool {
    let (token, at) = match token.split_once('@') {
        Some((t, at)) => (t, Some(at)),
        None => (token, None),
    };
    if let Some(at) = at {
        let near = at.split_once('/').is_some_and(|(x, z)| {
            let (Ok(x), Ok(z)) = (x.parse::<f32>(), z.parse::<f32>()) else {
                return false;
            };
            (world.x - x).abs() < 1.0 && (world.z - z).abs() < 1.0
        });
        if !near {
            return false;
        }
    }
    match token.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix.as_bytes()),
        None => token.as_bytes() == name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_splits_on_whitespace_and_commas() {
        assert_eq!(parse("a_b, c\nd"), ["a_b", "c", "d"]);
        assert!(parse("  ").is_empty());
    }

    #[test]
    fn token_matches_exact_names_and_star_prefixes() {
        let at = Vec3::new(760.9, 16.0, -348.5);
        assert!(token_names("back_4_m", b"back_4_m", at));
        assert!(!token_names("back_4", b"back_4_m", at));
        assert!(token_names("back_4*", b"back_4_m", at));
        assert!(token_names("*", b"anything", at));
        assert!(!token_names("mag*", b"back_4_m", at));
    }

    #[test]
    fn at_suffix_picks_one_instance_by_world_position() {
        let at = Vec3::new(760.9, 16.0, -348.5);
        assert!(token_names("back_4_m@760.9/-348.5", b"back_4_m", at));
        assert!(!token_names("back_4_m@731.1/-191.1", b"back_4_m", at));
        assert!(!token_names("back_4_m@bad", b"back_4_m", at));
    }

    #[test]
    fn space_padded_ids_match_exact_tokens() {
        let mut id = [b' '; 16];
        id[..8].copy_from_slice(b"back_4_m");
        let len = id.iter().position(|&b| b == 0).unwrap_or(id.len());
        assert!(token_names(
            "back_4_m",
            id[..len].trim_ascii_end(),
            Vec3::ZERO
        ));
    }
}

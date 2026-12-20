//! Diagnostic draw filter for isolating one generator's draw inside a dense effect.
//!
//! `KULUU_PARTICLE_DRAW_FILTER_FILE` names a text file that the client re-reads about twice a
//! second. Each whitespace- or comma-separated token is a four-byte generator id or directory
//! id. A leading `only` keeps the named generators' draws and hides the rest. A leading `skip`
//! hides the named ones. An empty or missing file draws everything. The simulation never
//! changes: only the draw submission is gated, as frustum culling gates it.
//!
//! The same file gates the camera-follow sky sheets that `zone_clouds` draws, by generator
//! id, so one sky layer can be hidden at a time.
//!
//! Without the variable nothing is read and every generator draws, so the baseline and
//! enhanced profiles are unaffected.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::LiveGenerator;

const FILE_ENV: &str = "KULUU_PARTICLE_DRAW_FILTER_FILE";
const REREAD: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum DrawFilter {
    #[default]
    All,
    Only(Vec<[u8; 4]>),
    Skip(Vec<[u8; 4]>),
}

impl DrawFilter {
    pub(super) fn parse(text: &str) -> Self {
        let mut tokens = text
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty());
        let mode = tokens.next();
        let ids: Vec<[u8; 4]> = tokens
            .filter_map(|t| <[u8; 4]>::try_from(t.as_bytes()).ok())
            .collect();
        match mode {
            Some("only") => Self::Only(ids),
            Some("skip") => Self::Skip(ids),
            _ => Self::All,
        }
    }

    pub(super) fn draws(&self, directory: [u8; 4], id: [u8; 4]) -> bool {
        let named = |ids: &[[u8; 4]]| ids.iter().any(|n| *n == id || *n == directory);
        match self {
            Self::All => true,
            Self::Only(ids) => named(ids),
            Self::Skip(ids) => !named(ids),
        }
    }
}

/// True unless the diagnostic filter file hides `g`'s draw.
pub(super) fn filter_draws(g: &LiveGenerator) -> bool {
    let (_, directory, id) = super::census::label(g);
    filter_allows(directory, id)
}

/// True unless the diagnostic filter file names `id` or `directory` for hiding.
pub(crate) fn filter_allows(directory: [u8; 4], id: [u8; 4]) -> bool {
    static PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    static CURRENT: Mutex<Option<(Instant, DrawFilter)>> = Mutex::new(None);
    let Some(path) = PATH.get_or_init(|| std::env::var_os(FILE_ENV).map(Into::into)) else {
        return true;
    };
    let Ok(mut current) = CURRENT.lock() else {
        return true;
    };
    let stale = current
        .as_ref()
        .is_none_or(|(read, _)| read.elapsed() >= REREAD);
    if stale {
        let filter = std::fs::read_to_string(path)
            .map(|t| DrawFilter::parse(&t))
            .unwrap_or_default();
        *current = Some((Instant::now(), filter));
    }
    current.as_ref().is_none_or(|(_, f)| f.draws(directory, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_keeps_named_ids_and_directories() {
        let f = DrawFilter::parse("only gr00, ice1\n");
        assert!(f.draws(*b"zzzz", *b"gr00"));
        assert!(f.draws(*b"ice1", *b"pk00"));
        assert!(!f.draws(*b"zzzz", *b"pk00"));
    }

    #[test]
    fn skip_hides_named_ids_and_empty_draws_all() {
        let f = DrawFilter::parse("skip pk00 how0");
        assert!(!f.draws(*b"ice1", *b"how0"));
        assert!(f.draws(*b"ice1", *b"gr00"));
        assert_eq!(DrawFilter::parse(""), DrawFilter::All);
        assert!(DrawFilter::parse("  ").draws(*b"ice1", *b"gr00"));
    }
}

//! Page data, one file per page. Help indices are entries of the menu help
//! table; each page's source is in docs/config-page-observations.md.

mod gameplay;

pub use gameplay::GAMEPLAY;

use super::*;

/// One press steps a volume slider by about 1.9 px of a 192 px bar, so the
/// range has about 100 levels.
pub(super) const VOLUME_LEVELS: u16 = 100;

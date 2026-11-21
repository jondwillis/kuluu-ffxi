//! Movement and facing restrictions from the player's active status effects.
//!
//! The contract lives in `kuluu-snapshot` so the session reactor's follow goal and the render-side
//! movement dispatch read one classification.

pub use kuluu_snapshot::movement_lock::MovementLock;

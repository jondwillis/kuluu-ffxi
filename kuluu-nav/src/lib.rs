pub use glam;
use glam::Vec3;
#[cfg(feature = "grid")]
pub mod grid;
#[cfg(feature = "grid")]
pub use grid::{GridNav, NavError};
pub trait NavMesh {
    fn path(&self, from: Vec3, to: Vec3) -> Option<Vec<Vec3>>;
}

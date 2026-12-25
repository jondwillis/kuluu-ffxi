//! The two blend alphas of an actor fade. The skinned material that draws them is native only;
//! the owners of a fade also compile for wasm.

/// The alpha of a fade in each of the two blends an actor part can draw through. A view picks
/// one when the pipeline specializes, so the record holds both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FadeAlpha {
    /// For a blend on stored bytes, as the reference blends.
    pub stored_bytes: f32,
    /// For an HDR view that blends in linear light.
    pub linear_light: f32,
}

impl FadeAlpha {
    pub const OPAQUE: Self = Self::same(1.0);

    /// A fade that draws the same alpha in both blends.
    pub const fn same(alpha: f32) -> Self {
        Self {
            stored_bytes: alpha,
            linear_light: alpha,
        }
    }
}

impl std::ops::Mul for FadeAlpha {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self {
            stored_bytes: self.stored_bytes * other.stored_bytes,
            linear_light: self.linear_light * other.linear_light,
        }
    }
}

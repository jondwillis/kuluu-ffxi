//! Per-OS graphics backend preference with a `KULUU_GFX` override.

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::render::settings::Backends;

/// One wgpu backend the user or the OS default can name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GfxBackend {
    Vulkan,
    Gl,
    Metal,
    Dx12,
}

impl GfxBackend {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vulkan" => Some(Self::Vulkan),
            "gl" => Some(Self::Gl),
            "metal" => Some(Self::Metal),
            "dx12" => Some(Self::Dx12),
            _ => None,
        }
    }

    fn mask(self) -> Backends {
        match self {
            Self::Vulkan => Backends::VULKAN,
            Self::Gl => Backends::GL,
            Self::Metal => Backends::METAL,
            Self::Dx12 => Backends::DX12,
        }
    }
}

/// Default backends for the build OS, most preferred first.
///
/// A `dlss` build allows only Vulkan: DLSS runs only on the Vulkan backend,
/// and a set with DX12 lets wgpu pick a DX12 adapter.
pub fn default_order() -> &'static [GfxBackend] {
    if cfg!(target_os = "macos") {
        &[GfxBackend::Metal]
    } else if cfg!(feature = "dlss") {
        &[GfxBackend::Vulkan]
    } else if cfg!(target_os = "windows") {
        &[GfxBackend::Dx12, GfxBackend::Vulkan]
    } else {
        &[GfxBackend::Vulkan, GfxBackend::Gl]
    }
}

/// Backend order for an override value, plus the rejected text when the value
/// is unknown (the order is then `default`).
pub fn resolve_order(
    override_value: Option<&str>,
    default: &[GfxBackend],
) -> (Vec<GfxBackend>, Option<String>) {
    match override_value.filter(|v| !v.trim().is_empty()) {
        None => (default.to_vec(), None),
        Some(v) => match GfxBackend::parse(v) {
            Some(b) => (vec![b], None),
            None => (default.to_vec(), Some(v.to_string())),
        },
    }
}

/// The wgpu backend set for an ordered preference. wgpu takes a set, not an
/// order: it ranks the adapters inside the set by device type.
pub fn backends_mask(order: &[GfxBackend]) -> Backends {
    order.iter().fold(Backends::empty(), |m, b| m | b.mask())
}

/// Backend set for this launch, honouring `KULUU_GFX`.
pub fn configured_backends() -> Backends {
    let value = std::env::var("KULUU_GFX").ok();
    let (order, rejected) = resolve_order(value.as_deref(), default_order());
    if let Some(bad) = rejected {
        tracing::warn!(value = %bad, "KULUU_GFX not one of vulkan|gl|metal|dx12; using the OS default");
    }
    backends_mask(&order)
}

fn log_adapter(info: Option<Res<RenderAdapterInfo>>) {
    match info {
        Some(info) => tracing::info!(
            adapter = %info.name,
            backend = ?info.backend,
            device_type = ?info.device_type,
            "graphics adapter"
        ),
        None => tracing::warn!("graphics adapter info unavailable at startup"),
    }
}

pub fn install(app: &mut App) {
    app.add_systems(Startup, log_adapter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_parse_is_case_insensitive() {
        let d = [GfxBackend::Vulkan, GfxBackend::Gl];
        assert_eq!(resolve_order(Some("GL"), &d).0, vec![GfxBackend::Gl]);
        assert_eq!(resolve_order(Some(" Dx12 "), &d).0, vec![GfxBackend::Dx12]);
        assert_eq!(resolve_order(Some("metal"), &d).0, vec![GfxBackend::Metal]);
    }

    #[test]
    fn unknown_or_missing_override_uses_default() {
        let d = [GfxBackend::Vulkan, GfxBackend::Gl];
        assert_eq!(resolve_order(None, &d), (d.to_vec(), None));
        assert_eq!(resolve_order(Some(""), &d).1, None);
        let (order, bad) = resolve_order(Some("opengl"), &d);
        assert_eq!(order, d.to_vec());
        assert_eq!(bad.as_deref(), Some("opengl"));
    }

    #[test]
    fn mask_unions_ordered_backends() {
        let m = backends_mask(&[GfxBackend::Vulkan, GfxBackend::Gl]);
        assert_eq!(m, Backends::VULKAN | Backends::GL);
        assert!(!default_order().is_empty());
    }
}

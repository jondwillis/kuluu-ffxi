//! The weapon-effect routines a weapon model DAT carries, read once per hand at model load.

use std::sync::Arc;

use ffxi_dat::scheduler::Scheduler;

use kuluu_render_gfx::action_assets::ActionAssets;

/// Which hand a weapon routine belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponHand {
    Main,
    Sub,
}

impl WeaponHand {
    /// The routine started when this hand's weapon is drawn.
    pub const fn draw_routine(self) -> [u8; 4] {
        match self {
            Self::Main => *b"!w01",
            Self::Sub => *b"!w11",
        }
    }

    /// The routine started when this hand's weapon is sheathed.
    pub const fn sheathe_routine(self) -> [u8; 4] {
        match self {
            Self::Main => *b"!w02",
            Self::Sub => *b"!w12",
        }
    }
}

/// The weapon-effect routines one hand's weapon DAT carries, with the assets they resolve against.
#[derive(Debug, Clone)]
pub struct HandRoutines {
    schedulers: Vec<Scheduler>,
    assets: Arc<ActionAssets>,
}

impl HandRoutines {
    /// Routines with no DAT behind them, for tests in crates layered above this one.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(schedulers: Vec<Scheduler>) -> Self {
        Self {
            schedulers,
            assets: Arc::new(ActionAssets::default()),
        }
    }

    pub fn schedulers(&self) -> &[Scheduler] {
        &self.schedulers
    }

    pub fn assets(&self) -> &Arc<ActionAssets> {
        &self.assets
    }
}

/// An actor's weapon-effect routines, one entry per hand whose weapon DAT carries any.
#[derive(Debug, Clone, Default)]
pub struct WeaponEffects {
    pub main: Option<HandRoutines>,
    pub sub: Option<HandRoutines>,
}

impl WeaponEffects {
    pub fn hand(&self, hand: WeaponHand) -> Option<&HandRoutines> {
        match hand {
            WeaponHand::Main => self.main.as_ref(),
            WeaponHand::Sub => self.sub.as_ref(),
        }
    }
}

/// Reads `hand`'s weapon-effect routines from a weapon model DAT. `None` when the DAT carries
/// neither the draw nor the sheathe routine, which is most weapons.
pub fn hand_routines(bytes: &[u8], hand: WeaponHand) -> Option<HandRoutines> {
    let wanted = [hand.draw_routine(), hand.sheathe_routine()];
    let has_routine = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes.to_vec())
        .collect_schedulers()
        .iter()
        .any(|s| wanted.contains(&s.name));
    if !has_routine {
        return None;
    }
    let (schedulers, assets, _cameras) = kuluu_render_gfx::action_assets::parse_action_bytes(bytes);
    // Weapon models load on demand, so the client keeps their authored vertex colour bytes.
    #[cfg(not(target_arch = "wasm32"))]
    let assets = {
        use kuluu_render_gfx::action_assets::EffectFileLoad;
        let mut assets = assets;
        assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
        assets
    };
    Some(HandRoutines {
        schedulers,
        assets: Arc::new(assets),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ROM/352/3.DAT, the Fermion Sword weapon model.
    const FERMION_SWORD_FILE: u32 = 81859;
    /// The authored vertex colour byte of the halo sheet `pous`.
    const HALO_VERTEX_BYTE: f32 = 128.0;

    #[test]
    fn installed_weapon_effect_meshes_keep_raw_vertex_colors() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loc = root.resolve(FERMION_SWORD_FILE).expect("weapon model id");
        let bytes = std::fs::read(loc.path_under(&root)).expect("installed weapon model");
        let routines = hand_routines(&bytes, WeaponHand::Main).expect("weapon effect routines");
        let halo = &routines.assets.d3ms[b"pous"];
        let raw = HALO_VERTEX_BYTE / ffxi_dat::d3m::RAW_VERTEX_COLOR_DIVISOR;
        for v in &halo.vertices {
            assert!(
                v.color.iter().all(|c| (c - raw).abs() < 1e-6),
                "{:?}",
                v.color
            );
        }
    }
}

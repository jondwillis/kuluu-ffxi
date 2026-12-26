//! The effect routines a weapon model DAT carries, read once per model load.

use std::sync::Arc;

use ffxi_dat::resource_dir::ResourceDir;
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

/// The routines a weapon, shield or ranged weapon shows on a drawn player, stowed or in hand. A
/// model runs the first of them that any of its equipment DATs carries.
pub const IDLE_START_ROUTINES: [[u8; 4]; 3] = [*b"!in1", *b"!in2", *b"!in3"];
/// The routines that end them. A model runs each one its equipment DATs carry.
pub const IDLE_STOP_ROUTINES: [[u8; 4]; 3] = [*b"!kl1", *b"!kl2", *b"!kl3"];

/// An actor's weapon routines.
#[derive(Debug, Clone, Default)]
pub struct WeaponEffects {
    /// The draw and sheathe routines of the main hand's DAT, when it carries any.
    pub main: Option<HandRoutines>,
    /// The draw and sheathe routines of the sub hand's DAT, when it carries any.
    pub sub: Option<HandRoutines>,
    /// The equipment DATs that carry [`IDLE_START_ROUTINES`] or [`IDLE_STOP_ROUTINES`], in slot
    /// order.
    pub idle: Vec<HandRoutines>,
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
    let dir = ResourceDir::from_bytes(bytes.to_vec());
    routines_naming(&dir, bytes, &[hand.draw_routine(), hand.sheathe_routine()])
}

/// Reads the idle routines of an equipment model DAT. `dir` is the parsed `bytes`. `None` when
/// the DAT carries none, which is most equipment.
pub fn idle_routines(dir: &ResourceDir, bytes: &[u8]) -> Option<HandRoutines> {
    let wanted = [IDLE_START_ROUTINES, IDLE_STOP_ROUTINES].concat();
    routines_naming(dir, bytes, &wanted)
}

/// Every routine of a DAT that names at least one of `wanted`.
fn routines_naming(dir: &ResourceDir, bytes: &[u8], wanted: &[[u8; 4]]) -> Option<HandRoutines> {
    let has_routine = dir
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

    /// The Mandau model (item 19840) in the main hand of a Hume male.
    const MANDAU_MODEL: u16 = 544;
    const MAIN_SLOT: u8 = 6;
    const HUME_MALE: u8 = 1;

    #[test]
    fn an_installed_relic_weapon_carries_idle_routines_and_no_draw_routine() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let read = |file: u32| {
            let loc = root.resolve(file).expect("weapon model id");
            std::fs::read(loc.path_under(&root)).expect("installed weapon model")
        };
        let dll = kuluu_render_core::dat_root::main_dll_for_root(root.root()).expect("FFXiMain");
        let file = crate::look_resolver::equipment_dat_id(&dll, MAIN_SLOT, MANDAU_MODEL, HUME_MALE)
            .expect("Mandau model file");
        let bytes = read(file);
        let dir = ResourceDir::from_bytes(bytes.clone());
        let idle = idle_routines(&dir, &bytes).expect("idle routines");
        for name in [b"!in1", b"!kl1", b"lop0"] {
            assert!(idle.schedulers().iter().any(|s| s.name == *name));
        }
        assert!(hand_routines(&bytes, WeaponHand::Main).is_none());

        let bytes = read(FERMION_SWORD_FILE);
        let dir = ResourceDir::from_bytes(bytes.clone());
        assert!(idle_routines(&dir, &bytes).is_none());
    }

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

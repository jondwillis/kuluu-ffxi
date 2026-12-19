use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use bevy::log::warn;
use bevy::prelude::Resource;
use ffxi_dat::DatRoot;

/// The one install every system reads; `None` until a first run picks one.
#[derive(Resource, Default, Clone)]
pub struct SharedDatRoot(pub Option<Arc<DatRoot>>);

impl SharedDatRoot {
    pub fn get(&self) -> Option<&Arc<DatRoot>> {
        self.0.as_ref()
    }
}

// Every PC/NPC/mount load resolves through one shared root: `DatRoot::open` re-runs overlay
// discovery and the FFXiMain.dll SHA-256 client-profile probe, so opening one per actor spawn is
// pure repeat work competing with the render task pool. Wired by kuluu's `insert_dat_roots` like
// every other `*DatRoot` (see `scheduler_runtime::ActionDatRoot`).
#[derive(Resource, Default, Clone)]
pub struct ActorDatRoot(pub Option<Arc<DatRoot>>);

pub fn resolve_actor_root(wired: Option<Arc<DatRoot>>) -> Result<Arc<DatRoot>, String> {
    wired.ok_or_else(|| "no DAT root wired".to_string())
}

/// Replace the Arc when install, build, or overlay identity changes, including replacements at the same path.
#[derive(Resource, Default, Clone)]
pub struct ItemDatRoot(pub Option<Arc<DatRoot>>);

/// The parsed FFXiMain.dll of the active install, adopted off-thread once per DAT root.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default)]
pub struct ActionMainDll(pub Option<Arc<ffxi_dat::main_dll::MainDll>>);

#[cfg(not(target_arch = "wasm32"))]
type MainDllCache = std::sync::Mutex<
    std::collections::HashMap<std::path::PathBuf, Option<Arc<ffxi_dat::main_dll::MainDll>>>,
>;

#[cfg(not(target_arch = "wasm32"))]
static MAIN_DLLS: std::sync::OnceLock<MainDllCache> = std::sync::OnceLock::new();

/// The parsed FFXiMain.dll of one install root, shared by every consumer (action
/// dispatch, the actor loader, the look resolver, the minimap calibration). One
/// load per root; a root whose dll is unreadable is remembered as `None` so a
/// broken install is not re-read per actor. A different root is a different
/// entry, which is how a launcher install switch reaches every holder.
#[cfg(not(target_arch = "wasm32"))]
pub fn main_dll_for_root(root: &std::path::Path) -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    let cache = MAIN_DLLS.get_or_init(Default::default);
    let mut guard = cache.lock().ok()?;
    if let Some(entry) = guard.get(root) {
        return entry.clone();
    }
    let loaded = ffxi_dat::main_dll::MainDll::load(root)
        .inspect_err(|e| warn!("FFXiMain.dll unreadable under {}: {e}", root.display()))
        .ok()
        .map(Arc::new);
    guard.insert(root.to_path_buf(), loaded.clone());
    loaded
}

/// Drop the cached parse of `root` and read it again: a launcher setup or patch
/// rewrites FFXiMain.dll in place under the same path.
#[cfg(not(target_arch = "wasm32"))]
pub fn reload_main_dll_for_root(
    root: &std::path::Path,
) -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    if let Some(mut guard) = MAIN_DLLS.get().and_then(|cache| cache.lock().ok()) {
        guard.remove(root);
    }
    main_dll_for_root(root)
}

/// The install [`ffxi_dat::install::resolve`] names, without opening it:
/// callers that only need the dll must not pay the VTABLE/FTABLE parse a
/// `DatRoot` costs.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_root_from_env() -> Option<std::path::PathBuf> {
    ffxi_dat::install::resolve().ok().map(|r| r.path)
}

/// [`main_dll_for_root`] for [`install_root_from_env`]; the entry point for
/// code paths that open their `DatRoot` from the environment.
#[cfg(not(target_arch = "wasm32"))]
pub fn main_dll_from_env() -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    main_dll_for_root(&install_root_from_env()?)
}

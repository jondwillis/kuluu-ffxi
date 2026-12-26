//! Baseline-profile audit: no menu chrome role reads client sprites.
//!
//! Each named window runs through the composed HUD under `HudArtPlugins` with a
//! DAT root present. The atlas records every lookup, and the test asserts that
//! only retained content families and lettering were requested.

use std::sync::Arc;

use bevy::prelude::*;

use super::{add_hud_spawners, HudArtPlugins, HudPlugins};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};
use kuluu_render_ui::ui_element_atlas::{
    AtlasAccess, UiAdditiveMaterial, UiAlphaMaterial, UiElementAtlas, UiElementDatRoot,
    UiLayeredAdditiveMaterial,
};

/// Groups and textures of content that stays client art: item, status and command pictures,
/// day and element icons, zone maps. Chrome roles never appear here.
/// `menu    frames  ` holds the day and element icons the Vana'diel clock and the
/// Equipment and monster equipment panel resistances draw; neither role is chrome.
const RETAINED_CONTENT: &[&str] = &["menu    frames  "];

/// Lettering families owned by `kuluu-next-zqlo.4`; allowed while that Bead is open.
const LETTERING: &[&str] = &[];

struct EmptyInstall(std::path::PathBuf);

impl EmptyInstall {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("kuluu-chrome-audit-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        Self(path)
    }
}

impl Drop for EmptyInstall {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn allowed(access: &AtlasAccess) -> bool {
    let named = |name: &str| RETAINED_CONTENT.iter().chain(LETTERING).any(|n| *n == name);
    named(&access.name) || access.texture.as_deref().is_some_and(named)
}

fn baseline_app(install: &EmptyInstall) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        bevy::image::ImagePlugin::default(),
        bevy::input::InputPlugin,
    ));
    // Presenters that need host plugins this harness lacks skip their frame, as in a real host.
    app.set_error_handler(bevy::ecs::error::warn);
    app.init_asset::<bevy::text::Font>()
        .init_asset::<UiAdditiveMaterial>()
        .init_asset::<UiAlphaMaterial>()
        .init_asset::<UiLayeredAdditiveMaterial>()
        .init_resource::<UiElementAtlas>()
        .init_resource::<SceneState>()
        .init_resource::<InputMode>()
        .insert_resource(UiElementDatRoot(Some(Arc::new(
            ffxi_dat::archive::DatRoot::open(&install.0)
                .unwrap()
                .with_overlays(Vec::new()),
        ))));
    app.add_plugins((HudPlugins, HudArtPlugins));
    add_hud_spawners(&mut app, Startup);
    app.add_plugins(super::mog_house_menu::MogHouseMenuPresentationPlugin::new(
        Startup,
    ));
    app
}

fn accesses_while_open(mode: impl FnOnce(&mut App) -> InputMode) -> Vec<AtlasAccess> {
    let install = EmptyInstall::new();
    let mut app = baseline_app(&install);
    app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
    app.update();
    let mode = mode(&mut app);
    app.insert_resource(mode);
    for _ in 0..4 {
        app.update();
    }
    std::mem::take(&mut app.world_mut().resource_mut::<UiElementAtlas>().accesses)
}

fn menu(kind: MenuKind) -> impl FnOnce(&mut App) -> InputMode {
    move |_| {
        let mut stack = MenuStack::root();
        if kind != MenuKind::Root {
            stack.push(kind);
        }
        InputMode::Menu(stack)
    }
}

/// The Mog House root menu is a client-local dialog frame.
fn mog_house(app: &mut App) -> InputMode {
    app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
        Some(kuluu_snapshot::DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.to_string()),
            choices: ["Storage", "Layout", "Close Mog"].map(String::from).into(),
            ..Default::default()
        });
    InputMode::Dialog(Default::default())
}

#[test]
fn baseline_windows_read_no_chrome_sprite() {
    type Open = Box<dyn FnOnce(&mut App) -> InputMode>;
    let windows: [(&str, Open); 5] = [
        ("Commands", Box::new(menu(MenuKind::Root))),
        ("Status", Box::new(menu(MenuKind::Status))),
        ("Equipment", Box::new(menu(MenuKind::Equipment))),
        ("Items", Box::new(menu(MenuKind::Items))),
        ("Mog House", Box::new(mog_house)),
    ];
    for (window, open) in windows {
        let mut chrome: Vec<_> = accesses_while_open(open)
            .into_iter()
            .filter(|access| !allowed(access))
            .collect();
        chrome.dedup();
        assert!(
            chrome.is_empty(),
            "{window} read chrome sprites: {chrome:?}"
        );
    }
}

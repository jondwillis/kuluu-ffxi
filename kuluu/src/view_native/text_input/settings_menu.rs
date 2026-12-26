use super::*;

use kuluu_render::graphics_settings::{MenuAction, MenuRow};
use kuluu_render::hud::menu::{DynamicMenu, MenuRowActivated};

/// Owns the Config category list, the native Graphics, DLSS and Advanced
/// settings lists and the Controls presets: confirm by key and row click,
/// and Left/Right on a settings row. The shared menu keeps Up/Down and
/// Escape. The Config page and list plugins own the levels a category
/// opens. Settings land in their [`kuluu_render::SettingsWriter`] domains
/// and the key tables, whose existing stores persist them. Without this plugin the
/// Config rows confirm nothing.
pub struct SettingsMenuPlugin;

impl Plugin for SettingsMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                settings_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_settings_menu);
    }
}

fn owns_settings_menu(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::ConfigCategories
            | MenuKind::Config
            | MenuKind::Graphics
            | MenuKind::GraphicsDlss
            | MenuKind::Controls
    )
}

fn is_settings_list(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Config | MenuKind::Graphics | MenuKind::GraphicsDlss
    )
}

#[derive(bevy::ecs::system::SystemParam)]
struct SettingsWriters<'w> {
    settings: kuluu_render::SettingsWriter<'w>,
    owners: Option<Res<'w, kuluu_render::EnhancedGraphicsOwners>>,
    bindings: ResMut<'w, Bindings>,
    keybinds_state: ResMut<'w, KeybindsStateRes>,
    scene_state: ResMut<'w, SceneState>,
}

/// The state a settings key or click writes.
pub(super) struct SettingsTargets<'a> {
    pub settings: kuluu_render::SettingsEdit<'a>,
    pub owners: kuluu_render::EnhancedGraphicsOwners,
    pub bindings: &'a mut Bindings,
    pub keybinds_state: &'a mut KeybindsStateRes,
    pub scene_state: &'a mut SceneState,
}

impl SettingsWriters<'_> {
    fn targets(&mut self) -> SettingsTargets<'_> {
        SettingsTargets {
            settings: self.settings.edit(),
            owners: kuluu_render::EnhancedGraphicsOwners::of(self.owners.as_deref()),
            bindings: &mut self.bindings,
            keybinds_state: &mut self.keybinds_state,
            scene_state: &mut self.scene_state,
        }
    }
}

/// What a key did on a settings level.
pub(super) enum SettingsKey {
    /// Not a settings key; the shared menu handles it.
    Unclaimed,
    /// Used; `Some` switches the input mode.
    Claimed(Option<Box<InputMode>>),
}

fn settings_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    dynamic: Res<DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut writers: SettingsWriters,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    for key in keys {
        let InputMode::Menu(stack) = &mut *mode else {
            return;
        };
        if let SettingsKey::Claimed(next) =
            settings_key(&key, stack, &dynamic, &mut writers.targets())
        {
            claims.claim(&key);
            if let Some(next) = next {
                *mode = *next;
            }
        }
    }
    for slot in clicked {
        let InputMode::Menu(stack) = &mut *mode else {
            return;
        };
        let Some(level) = stack.current_mut().filter(|l| owns_settings_menu(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        if let Some(next) = confirm_settings_row(stack, &dynamic, &mut writers.targets()) {
            *mode = next;
        }
    }
}

/// One key on a settings level: Left/Right step a settings row, confirm
/// acts on the row. Up/Down and Escape stay with the shared menu.
pub(super) fn settings_key(
    key: &Key,
    stack: &mut MenuStack,
    dynamic: &DynamicMenu,
    targets: &mut SettingsTargets,
) -> SettingsKey {
    let Some(kind) = stack.current().map(|l| l.kind) else {
        return SettingsKey::Unclaimed;
    };
    if !owns_settings_menu(kind) {
        return SettingsKey::Unclaimed;
    }
    let delta = if targets.bindings.matches_logical(Action::NavLeft, key) {
        Some(-1)
    } else if targets.bindings.matches_logical(Action::NavRight, key) {
        Some(1)
    } else {
        None
    };
    if let (Some(delta), true) = (delta, is_settings_list(kind)) {
        let cursor = stack.current().map_or(0, |l| l.cursor);
        cycle(kind, cursor, delta, targets);
        return SettingsKey::Claimed(None);
    }
    if targets.bindings.matches_logical(Action::NavConfirm, key) {
        return SettingsKey::Claimed(confirm_settings_row(stack, dynamic, targets).map(Box::new));
    }
    SettingsKey::Unclaimed
}

/// Header and action rows carry no value, so a cursor on one cycles nothing.
/// A row whose graphics enhancement plugin is absent refuses the step.
fn cycle(kind: MenuKind, cursor: usize, delta: i32, targets: &mut SettingsTargets) {
    if let Some(field) = kuluu_render::hud::menu::settings_field_at(
        kind,
        cursor,
        targets.settings.graphics.dlss_supported,
    ) {
        targets
            .owners
            .cycle(&mut targets.settings.graphics, field, delta);
    }
}

fn confirm_settings_row(
    stack: &mut MenuStack,
    dynamic: &DynamicMenu,
    writers: &mut SettingsTargets,
) -> Option<InputMode> {
    let (kind, cursor) = stack.current().map(|l| (l.kind, l.cursor))?;
    if is_settings_list(kind) {
        let dlss = writers.settings.graphics.dlss_supported;
        match kuluu_render::hud::menu::settings_row_at(kind, cursor, dlss) {
            Some(MenuRow::Action(MenuAction::ResetToMinimum)) => {
                writers.settings.graphics.reset_to_minimum();
                push_system_chat_line(
                    writers.scene_state,
                    "[menu] Graphics reset to Minimum".into(),
                );
            }
            Some(MenuRow::Action(MenuAction::ResetDlssConfig)) => {
                writers.settings.graphics.reset_dlss_config();
                push_system_chat_line(
                    writers.scene_state,
                    "[menu] DLSS config reset to defaults".into(),
                );
            }
            Some(MenuRow::Action(MenuAction::DlssConfig)) => stack.push(MenuKind::GraphicsDlss),
            Some(MenuRow::Action(MenuAction::Controls)) => stack.push(MenuKind::Controls),
            _ => cycle(kind, cursor, 1, writers),
        }
        return None;
    }
    let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic).to_string();
    match kind {
        MenuKind::ConfigCategories => {
            // The Config page and list plugins own the levels this opens.
            if let Some(next) = dynamic.config_row_opens(kind, &label) {
                stack.push(next);
                return None;
            }
            match label.as_str() {
                // The port's Advanced row holds the native settings page.
                "Graphics" => stack.push(MenuKind::Graphics),
                kuluu_render::hud::menu::CONFIG_ADVANCED => stack.push(MenuKind::Config),
                // The Gamepad page is a port addition replacing
                // FFXiPadConfig.exe (kuluu-next-g7j8.8); the in-game row
                // opened nothing in the reference (docs/config-page-observations.md).
                "Gamepad" => {}
                // Original categories without a page stay inert.
                _ => {
                    kuluu_session::unimplemented::note(&label);
                }
            }
            None
        }
        MenuKind::Controls => {
            let update = match label.as_str() {
                "Standard" => KeybindUpdate::Preset(Preset::Standard),
                "Compact 1" => KeybindUpdate::Preset(Preset::Compact1),
                "Compact 2" => KeybindUpdate::Preset(Preset::Compact2),
                "Reset to defaults" => KeybindUpdate::Reset,
                "Show current bindings" => KeybindUpdate::List,
                _ => return None,
            };
            let stay = matches!(update, KeybindUpdate::List);
            super::slash_apply::apply_keybind_update(
                update,
                writers.bindings,
                writers.keybinds_state,
                writers.scene_state,
            );
            (!stay).then_some(InputMode::World)
        }
        _ => None,
    }
}

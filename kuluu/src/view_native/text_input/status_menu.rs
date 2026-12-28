use super::*;

use super::progression::{JOB_LIST, MERIT_MENU};
use super::trust_ascension::TRUST_ASCENSION_MENU;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuProviders, MenuRoute};
use kuluu_render::hud::status_panel::{
    play_time_chat_line, status_entry_dimmed, StatusEntryKind, StatusPageOpen, STATUS_ENTRIES,
};

/// Owns confirm on the Status list and the Currencies lists, by key and by
/// row click, and the Escape that closes an open Status page first. The
/// shared menu keeps cursor movement and the Escape that pops a level.
/// `StatusUiPlugin` owns [`StatusPageOpen`]; without it the page rows open
/// nothing and the other rows still work. Without this plugin the Status
/// rows confirm nothing.
pub struct StatusMenuPlugin;

impl Plugin for StatusMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_systems(
                Update,
                status_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_status_menu);
    }
}

/// The route owners whose menus a Status row can open.
#[derive(Clone, Copy, Default)]
struct Owners {
    unity: bool,
    merit: bool,
    job_points: bool,
    trust_ascension: bool,
}

fn owns_status_menu(kind: MenuKind) -> bool {
    matches!(kind, MenuKind::Status | MenuKind::Currencies { .. })
}

fn status_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<kuluu_render::hud::menu::MenuRowActivated>,
    bindings: Res<Bindings>,
    mut mode: ResMut<InputMode>,
    mut page: Option<ResMut<StatusPageOpen>>,
    mut scene_state: ResMut<SceneState>,
    mut claims: ResMut<WorldKeyClaims>,
    providers: Option<Res<MenuProviders>>,
) {
    let owners = Owners {
        unity: providers.as_deref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::Unity, MenuPageId::ROOT)
                .is_some()
        }),
        merit: providers.as_deref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::Progression, MERIT_MENU)
                .is_some()
        }),
        job_points: providers.as_deref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::Progression, JOB_LIST)
                .is_some()
        }),
        trust_ascension: providers.as_deref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::TrustAscension, TRUST_ASCENSION_MENU)
                .is_some()
        }),
    };
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    for key in keys {
        let mut unowned = StatusPageOpen::None;
        let page = page.as_deref_mut().unwrap_or(&mut unowned);
        if status_menu_key(&key, &bindings, stack, page, &mut scene_state, owners) {
            claims.claim(&key);
        }
    }
    for slot in clicked {
        let Some(level) = stack.current_mut().filter(|l| owns_status_menu(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        let mut unowned = StatusPageOpen::None;
        let page = page.as_deref_mut().unwrap_or(&mut unowned);
        confirm_status_row(stack, page, &mut scene_state, owners);
    }
}

/// One key on the Status or Currencies list. Returns whether it was used.
fn status_menu_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    page: &mut StatusPageOpen,
    scene_state: &mut SceneState,
    owners: Owners,
) -> bool {
    let Some(kind) = stack.current().map(|l| l.kind) else {
        return false;
    };
    if !owns_status_menu(kind) {
        return false;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        confirm_status_row(stack, page, scene_state, owners);
        return true;
    }
    // Escape closes only the open page; the Status list keeps the cursor
    // (docs/status-sidebar-observations.json). Otherwise the shared menu pops.
    kind == MenuKind::Status
        && bindings.matches_logical(Action::NavCancel, key)
        && std::mem::take(page) != StatusPageOpen::None
}

/// Currency rows are read-only. A dim Status row
/// does nothing and logs nothing; the cursor stays.
///
/// `owners` says which route owners publish their menus. Without the Unity
/// owner the Unity row falls back to the undecoded stub line; without the
/// Progression owner Merit Points and Job Points do nothing.
fn confirm_status_row(
    stack: &mut MenuStack,
    page: &mut StatusPageOpen,
    scene_state: &mut SceneState,
    owners: Owners,
) {
    let Some((MenuKind::Status, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return;
    };
    let Some(entry) = STATUS_ENTRIES.get(cursor) else {
        return;
    };
    let live = scene_state.snapshot.is_monipulator();
    let monipulator = stack.window_monipulator(MenuKind::Status, live);
    if status_entry_dimmed(entry, &scene_state.snapshot, monipulator) {
        return;
    }
    match entry.kind {
        StatusEntryKind::Profile => *page = StatusPageOpen::Profile,
        // The panel opens beside the list; Status keeps the cursor.
        StatusEntryKind::JobLevels => *page = StatusPageOpen::JobLevels,
        // The skill panels open like Job Levels.
        StatusEntryKind::CombatSkill => *page = StatusPageOpen::CombatSkills,
        StatusEntryKind::CraftSkill => *page = StatusPageOpen::CraftSkills,
        StatusEntryKind::MagicSkill => *page = StatusPageOpen::MagicSkills,
        // Opens like Job Levels once 0x061 unlocks it (kuluu-next-f6s0.64).
        StatusEntryKind::MasterLevels => *page = StatusPageOpen::MasterLevels,
        // The lists open over the left panel; any Status page closes.
        StatusEntryKind::Currencies | StatusEntryKind::Currencies2 => {
            let list = if entry.kind == StatusEntryKind::Currencies2 {
                2
            } else {
                1
            };
            *page = StatusPageOpen::None;
            stack.push(MenuKind::Currencies { page: list });
        }
        StatusEntryKind::PlayTime => {
            if let Some(line) = play_time_chat_line(&scene_state.snapshot) {
                push_system_chat_line(scene_state, line);
            }
        }
        StatusEntryKind::MeritPoints if owners.merit => {
            *page = StatusPageOpen::None;
            stack.push(MenuKind::Provided {
                route: MenuRoute::Progression,
                page: MERIT_MENU,
            });
        }
        StatusEntryKind::JobPoints if owners.job_points => {
            *page = StatusPageOpen::None;
            stack.push(MenuKind::Provided {
                route: MenuRoute::Progression,
                page: JOB_LIST,
            });
        }
        StatusEntryKind::AlterEgoPoints if owners.trust_ascension => {
            *page = StatusPageOpen::None;
            stack.push(MenuKind::Provided {
                route: MenuRoute::TrustAscension,
                page: TRUST_ASCENSION_MENU,
            });
        }
        // Enabled without an owner; dim rows return above.
        StatusEntryKind::MeritPoints
        | StatusEntryKind::JobPoints
        | StatusEntryKind::AlterEgoPoints => {}
        StatusEntryKind::Unity if owners.unity => {
            *page = StatusPageOpen::None;
            stack.push(MenuKind::Provided {
                route: MenuRoute::Unity,
                page: MenuPageId::ROOT,
            });
        }
        StatusEntryKind::Unity => {
            kuluu_session::unimplemented::note(entry.label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status_at(kind: StatusEntryKind) -> MenuStack {
        let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = row;
        stack
    }

    fn press(
        key: Key,
        stack: &mut MenuStack,
        page: &mut StatusPageOpen,
        scene: &mut SceneState,
    ) -> bool {
        let bindings = kuluu_render::keybinds::presets::compact1();
        status_menu_key(&key, &bindings, stack, page, scene, Owners::default())
    }

    /// The panel rows open their page
    /// beside the list with the cursor kept; Escape closes only the page and
    /// leaves the pop to the shared menu.
    #[test]
    fn panel_rows_open_their_page_and_escape_closes_it_first() {
        for (kind, want) in [
            (StatusEntryKind::Profile, StatusPageOpen::Profile),
            (StatusEntryKind::JobLevels, StatusPageOpen::JobLevels),
            (StatusEntryKind::CombatSkill, StatusPageOpen::CombatSkills),
            (StatusEntryKind::CraftSkill, StatusPageOpen::CraftSkills),
            (StatusEntryKind::MagicSkill, StatusPageOpen::MagicSkills),
        ] {
            let mut stack = status_at(kind);
            let mut page = StatusPageOpen::None;
            let mut scene = SceneState::default();
            assert!(press(Key::Enter, &mut stack, &mut page, &mut scene));
            assert_eq!(page, want);
            assert!(press(Key::Enter, &mut stack, &mut page, &mut scene));
            assert_eq!(page, want, "no toggle");
            assert!(press(Key::Escape, &mut stack, &mut page, &mut scene));
            assert_eq!(page, StatusPageOpen::None);
            assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
            assert!(
                !press(Key::Escape, &mut stack, &mut page, &mut scene),
                "shared pop"
            );
            assert!(scene.local_toasts.is_empty(), "no chat line");
        }
    }

    /// The currency rows open their lists and close any
    /// page; Enter in a list is inert.
    #[test]
    fn currency_rows_open_their_lists_and_enter_there_is_inert() {
        for (kind, list) in [
            (StatusEntryKind::Currencies, 1),
            (StatusEntryKind::Currencies2, 2),
        ] {
            let mut stack = status_at(kind);
            let mut page = StatusPageOpen::JobLevels;
            let mut scene = SceneState::default();
            press(Key::Enter, &mut stack, &mut page, &mut scene);
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Currencies { page: list }
            );
            assert_eq!(page, StatusPageOpen::None);
            assert!(press(Key::Enter, &mut stack, &mut page, &mut scene));
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Currencies { page: list }
            );
        }
    }

    /// Enter on a dim row does nothing, with no chat line.
    #[test]
    fn dim_rows_are_inert_on_enter() {
        for kind in [
            StatusEntryKind::MasterLevels,
            StatusEntryKind::MeritPoints,
            StatusEntryKind::JobPoints,
            StatusEntryKind::AlterEgoPoints,
        ] {
            let mut stack = status_at(kind);
            let mut page = StatusPageOpen::None;
            let mut scene = SceneState::default();
            press(Key::Enter, &mut stack, &mut page, &mut scene);
            assert_eq!(stack.current().unwrap().kind, MenuKind::Status, "{kind:?}");
            assert_eq!(page, StatusPageOpen::None, "{kind:?}");
            assert!(scene.local_toasts.is_empty(), "{kind:?}");
        }
    }

    /// Play Time waits for the server time report, then prints one reference
    /// sentence and opens nothing.
    #[test]
    fn play_time_prints_one_line() {
        let mut stack = status_at(StatusEntryKind::PlayTime);
        let mut page = StatusPageOpen::None;
        let mut scene = SceneState::default();
        press(Key::Enter, &mut stack, &mut page, &mut scene);
        assert!(scene.local_toasts.is_empty(), "no report, no line");
        scene.snapshot.play_time_synced_unix = kuluu_snapshot::recast_now_unix();
        scene.snapshot.play_time_s = 0;
        assert!(press(Key::Enter, &mut stack, &mut page, &mut scene));
        assert_eq!(scene.local_toasts.len(), 1);
        assert!(
            scene.local_toasts[0]
                .text
                .starts_with("Total time played is: 0 days, 0 hours, 0 minutes and 0 seconds."),
            "{:?}",
            scene.local_toasts[0].text
        );
        assert_eq!(page, StatusPageOpen::None);
    }

    /// Enter on Unity opens the published Unity menu. Without a Unity owner
    /// the row stays on Status and its local stub line stays out of the log.
    #[test]
    fn unity_opens_the_published_unity_menu() {
        let mut stack = status_at(StatusEntryKind::Unity);
        let mut page = StatusPageOpen::Profile;
        let mut scene = SceneState::default();
        let bindings = kuluu_render::keybinds::presets::compact1();
        assert!(status_menu_key(
            &Key::Enter,
            &bindings,
            &mut stack,
            &mut page,
            &mut scene,
            Owners {
                unity: true,
                ..Owners::default()
            }
        ));
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Provided {
                route: MenuRoute::Unity,
                page: MenuPageId::ROOT
            }
        );
        assert_eq!(page, StatusPageOpen::None);
        assert!(scene.local_toasts.is_empty());

        let mut stack = status_at(StatusEntryKind::Unity);
        press(Key::Enter, &mut stack, &mut page, &mut scene);
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert!(scene.local_toasts.is_empty());
    }
}

#[cfg(test)]
mod progression_tests {
    use super::*;

    fn enter_on(kind: StatusEntryKind, owners: Owners) -> (MenuStack, SceneState) {
        let row = STATUS_ENTRIES.iter().position(|e| e.kind == kind).unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = row;
        let mut scene = SceneState::default();
        scene.snapshot.progression.merit = Some(kuluu_snapshot::MeritValues {
            can_use_merit: true,
            ..Default::default()
        });
        scene.snapshot.progression.job_points = Some(Default::default());
        scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 99,
            sub_job: 0,
            sub_level: 0,
        });
        let mut page = StatusPageOpen::None;
        let bindings = kuluu_render::keybinds::presets::compact1();
        status_menu_key(
            &Key::Enter,
            &bindings,
            &mut stack,
            &mut page,
            &mut scene,
            owners,
        );
        (stack, scene)
    }

    /// The page selection belongs to the Status page owner, not the input.
    #[test]
    fn the_status_input_registers_no_page_selection() {
        let mut app = App::new();
        app.add_plugins(StatusMenuPlugin);
        assert!(!app.world().contains_resource::<StatusPageOpen>());
    }

    #[test]
    fn merit_and_job_points_open_their_published_pages() {
        let owners = Owners {
            merit: true,
            job_points: true,
            ..Owners::default()
        };
        for (kind, page) in [
            (StatusEntryKind::MeritPoints, MERIT_MENU),
            (StatusEntryKind::JobPoints, JOB_LIST),
        ] {
            let (stack, _) = enter_on(kind, owners);
            assert_eq!(
                stack.current().unwrap().kind,
                MenuKind::Provided {
                    route: MenuRoute::Progression,
                    page
                }
            );
        }
    }

    #[test]
    fn the_trust_ascension_row_opens_only_with_its_unlock() {
        let row = STATUS_ENTRIES
            .iter()
            .position(|e| e.kind == StatusEntryKind::AlterEgoPoints)
            .unwrap();
        let owners = Owners {
            trust_ascension: true,
            ..Owners::default()
        };
        for (level, key_items, opens) in [
            (99, vec![3361], true),
            (99, vec![3375], true),
            (98, vec![3361], false),
            (99, Vec::new(), false),
        ] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Status);
            stack.current_mut().unwrap().cursor = row;
            let mut scene = SceneState::default();
            scene.snapshot.key_items = key_items;
            scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 1,
                main_level: level,
                sub_job: 0,
                sub_level: 0,
            });
            confirm_status_row(&mut stack, &mut StatusPageOpen::None, &mut scene, owners);
            let expected = if opens {
                MenuKind::Provided {
                    route: MenuRoute::TrustAscension,
                    page: TRUST_ASCENSION_MENU,
                }
            } else {
                MenuKind::Status
            };
            assert_eq!(stack.current().unwrap().kind, expected, "{level}");
        }
    }

    #[test]
    fn without_an_owner_or_unlock_enter_does_nothing() {
        let (stack, scene) = enter_on(StatusEntryKind::MeritPoints, Owners::default());
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert!(scene.local_toasts.is_empty());
        let row = STATUS_ENTRIES
            .iter()
            .position(|e| e.kind == StatusEntryKind::JobPoints)
            .unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = row;
        let mut scene = SceneState::default();
        let mut page = StatusPageOpen::None;
        let bindings = kuluu_render::keybinds::presets::compact1();
        let owners = Owners {
            job_points: true,
            ..Owners::default()
        };
        status_menu_key(
            &Key::Enter,
            &bindings,
            &mut stack,
            &mut page,
            &mut scene,
            owners,
        );
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Status,
            "dim until the Job Point balances arrive"
        );
    }
}

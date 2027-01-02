use super::*;
use kuluu_render::hud::row_options::{self, BoxKey, RowOptions};
use kuluu_render::menu_nav::OptionsAbout;

use kuluu_render::hud::menu::{DynamicMenu, MenuRowActivated};
use kuluu_render::hud::party_menu::{
    row_needs_target, LevelSyncQuestion, PartyIntent, PartyRoleRows, ALLIANCE_ROWS, INVITATION_ROWS,
};

/// Owns the keys and row clicks of the Party submenu: confirm records the
/// row's intent for `PartyMenuActionsPlugin`, and the member picker and the
/// party member list take every key while they are open. The shared menu
/// keeps cursor movement and the Escape that pops a level. Without this
/// plugin the Party rows confirm nothing.
pub struct PartyMenuInputPlugin;

impl Plugin for PartyMenuInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .add_message::<MenuRowActivated>()
            .add_systems(
                Update,
                party_menu_input_system
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_party_menu);
    }
}

fn owns_party_menu(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Party(_)
            | MenuKind::PartyDistribution
            | MenuKind::PartyAlliance
            | MenuKind::PartyInvitation
            | MenuKind::PartyAlarmType
            | MenuKind::PartyLanguages
    )
}

fn party_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    dynamic: Res<DynamicMenu>,
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut claims: ResMut<WorldKeyClaims>,
    target: Option<Res<kuluu_render::Target>>,
) {
    let has_target = target.is_some_and(|t| t.id.is_some());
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
        if party_menu_key(
            &key,
            &bindings,
            stack,
            &dynamic,
            &mut scene_state,
            has_target,
        ) {
            claims.claim(&key);
        }
    }
    for slot in clicked {
        if stack.party_window_open() || stack.search_flow_open() {
            continue;
        }
        let Some(level) = stack.current_mut().filter(|l| owns_party_menu(l.kind)) else {
            continue;
        };
        level.cursor = slot;
        confirm_party_row(stack, &dynamic, has_target);
    }
}

/// One key on the Party submenu or its open picker or member list. Returns
/// whether the key was used.
fn party_menu_key(
    key: &Key,
    bindings: &Bindings,
    stack: &mut MenuStack,
    dynamic: &DynamicMenu,
    scene_state: &mut SceneState,
    has_target: bool,
) -> bool {
    // The View Request window stands on this level and owns its keys.
    if stack.search_flow_open() {
        return false;
    }
    // The party-list member picker owns every key while it is open.
    if let Some(pick) = stack.party_pick.as_mut() {
        if bindings.matches_logical(Action::NavDown, key) {
            pick.step(true);
        } else if bindings.matches_logical(Action::NavUp, key) {
            pick.step(false);
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            pick.confirmed = true;
        } else if bindings.matches_logical(Action::NavCancel, key) {
            // Escape drops a Rearrange mark before it leaves the pick.
            if pick.mark.take().is_none() {
                stack.party_pick = None;
            }
        }
        return true;
    }
    if stack.level_sync.is_some() {
        level_sync_key(key, bindings, stack, scene_state);
        return true;
    }
    if stack.autogroup_question.is_some() {
        autogroup_question_key(key, bindings, stack);
        return true;
    }
    if stack.member_options.is_some() {
        member_options_key(key, bindings, stack, scene_state);
        return true;
    }
    if let Some(cursor) = stack.party_member_list.as_mut() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            let list = &scene_state.snapshot.party_member_list;
            stack.member_options = list
                .rows
                .get(*cursor)
                .filter(|_| *cursor < kuluu_render::hud::party_member_list::row_count(list))
                .map(|row| RowOptions {
                    // Every other row of this list is a member, in this zone or not.
                    about: match row_options::about_player(&scene_state.snapshot, &row.name) {
                        OptionsAbout::Own => OptionsAbout::Own,
                        _ => OptionsAbout::PartyMember,
                    },
                    cursor: 0,
                });
        } else if bindings.matches_logical(Action::NavCancel, key) {
            stack.party_member_list = None;
        } else if bindings.matches_logical(Action::NavDown, key) {
            let last = kuluu_render::hud::party_member_list::row_count(
                &scene_state.snapshot.party_member_list,
            )
            .saturating_sub(1);
            *cursor = (*cursor + 1).min(last);
        } else if bindings.matches_logical(Action::NavUp, key) {
            *cursor = cursor.saturating_sub(1);
        }
        return true;
    }
    if stack.current().is_some_and(|l| owns_party_menu(l.kind))
        && bindings.matches_logical(Action::NavConfirm, key)
    {
        confirm_party_row(stack, dynamic, has_target);
        return true;
    }
    false
}

/// The Member List row's Options box. Escape and a picked row return to the
/// same list row.
fn member_options_key(key: &Key, bindings: &Bindings, stack: &mut MenuStack, scene: &SceneState) {
    let Some(options) = stack.member_options.take() else {
        return;
    };
    match row_options::box_key(options, key, bindings) {
        BoxKey::Open(options) => stack.member_options = Some(options),
        BoxKey::Closed => {}
        BoxKey::Picked(action) => {
            stack.row_action = stack
                .party_member_list
                .and_then(|index| scene.snapshot.party_member_list.rows.get(index))
                .map(|member| Box::new((action, member.name.clone())));
        }
    }
}

/// The request-history question owns every key. What Escape did there was not
/// read; here it drops the question and sends nothing.
fn autogroup_question_key(key: &Key, bindings: &Bindings, stack: &mut MenuStack) {
    let Some(question) = stack.autogroup_question.as_mut() else {
        return;
    };
    if bindings.matches_logical(Action::NavCancel, key) {
        stack.autogroup_question = None;
    } else if bindings.matches_logical(Action::NavConfirm, key) {
        question.answered = true;
    } else {
        question.choice = ConfirmShape::SideBySide.after_key(question.choice, bindings, key);
    }
}

/// The Level Sync window and its question own every key. Enter on a member who
/// hides their details does nothing (docs/level-sync-party-20261222.md).
fn level_sync_key(key: &Key, bindings: &Bindings, stack: &mut MenuStack, scene: &SceneState) {
    let Some(state) = stack.level_sync.as_mut() else {
        return;
    };
    let cancel = bindings.matches_logical(Action::NavCancel, key);
    let confirm = bindings.matches_logical(Action::NavConfirm, key);
    if let Some(question) = state.question.as_mut() {
        if confirm && question.choice != LevelSyncQuestion::NO {
            state.submit = true;
        } else if confirm || cancel {
            if question.remove {
                stack.level_sync = None;
            } else {
                state.question = None;
            }
        } else {
            question.choice = ConfirmShape::SideBySide.after_key(question.choice, bindings, key);
        }
        return;
    }
    let list = &scene.snapshot.party_member_list;
    if cancel {
        stack.level_sync = None;
    } else if bindings.matches_logical(Action::NavDown, key) {
        let last = kuluu_render::hud::party_member_list::row_count(list).saturating_sub(1);
        state.cursor = (state.cursor + 1).min(last);
    } else if bindings.matches_logical(Action::NavUp, key) {
        state.cursor = state.cursor.saturating_sub(1);
    } else if confirm && kuluu_render::hud::party_member_list::row_count(list) > 0 {
        if let Some(row) = list.rows.get(state.cursor).filter(|row| !row.anonymous) {
            state.question = Some(LevelSyncQuestion::new(row.name.clone(), false));
        }
    }
}

/// A dim row does nothing, as the reference's Alliance row did. A row
/// without an implemented result sends nothing; its stub line stays out of
/// the chat log.
fn confirm_party_row(stack: &mut MenuStack, dynamic: &DynamicMenu, has_target: bool) {
    let Some((kind, cursor)) = stack.current().map(|l| (l.kind, l.cursor)) else {
        return;
    };
    match kind {
        MenuKind::Party(role) => {
            let label = kuluu_render::hud::menu::entry_label(kind, cursor, dynamic);
            match role.row(cursor) {
                Some(row) if !row.enabled => {}
                Some(row) if row_needs_target(row, has_target) => {}
                Some(row) if row.intent != PartyIntent::Unobserved => {
                    stack.party_request = Some(row.intent);
                }
                _ => {
                    kuluu_session::unimplemented::note(label);
                }
            }
        }
        MenuKind::PartyDistribution => {
            if let Some(row) = kuluu_render::hud::party_menu::DISTRIBUTION_ROWS.get(cursor) {
                stack.party_request = Some(row.intent);
            }
        }
        MenuKind::PartyLanguages => {
            if let Some(row) = kuluu_render::hud::party_menu::LANGUAGE_ROWS.get(cursor) {
                stack.party_request = Some(PartyIntent::LanguageSelect(row.mask));
            }
        }
        MenuKind::PartyAlarmType => {
            stack.party_request = Some(PartyIntent::AlarmTypeSelect(cursor as u8));
        }
        MenuKind::PartyInvitation => {
            if let Some(row) = INVITATION_ROWS.get(cursor) {
                stack.party_request = Some(row.intent);
            }
        }
        MenuKind::PartyAlliance => {
            if let Some(row) = ALLIANCE_ROWS.get(cursor) {
                stack.party_request = Some(row.intent);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::party_menu::{
        PartyMemberPick, PartyMemberPickRows, PartyPickAction, PartyRole, PartyRowOrder,
    };

    #[test]
    fn the_request_history_question_moves_with_left_and_right_only() {
        let bindings = Bindings::default();
        let mut stack = MenuStack::root();
        stack.autogroup_question = Some(kuluu_render::hud::party_menu::AutoGroupQuestion::new(0));
        for (key, want) in [
            (Key::ArrowUp, 1),
            (Key::ArrowDown, 1),
            (Key::ArrowLeft, 0),
            (Key::ArrowLeft, 1),
            (Key::ArrowRight, 0),
        ] {
            autogroup_question_key(&key, &bindings, &mut stack);
            let question = stack.autogroup_question.expect("question up");
            assert_eq!(question.choice, want, "{key:?}");
        }
    }

    #[test]
    fn the_level_sync_question_moves_with_left_and_right_only() {
        let bindings = Bindings::default();
        let scene = SceneState::default();
        for remove in [false, true] {
            let mut stack = MenuStack::root();
            stack.level_sync = Some(Box::new(kuluu_render::menu_nav::LevelSyncState {
                cursor: 0,
                question: Some(LevelSyncQuestion::new("Two".into(), remove)),
                submit: false,
                zone_generation: 0,
            }));
            for (key, want) in [
                (Key::ArrowUp, 1),
                (Key::ArrowDown, 1),
                (Key::ArrowLeft, 0),
                (Key::ArrowUp, 0),
                (Key::ArrowDown, 0),
                (Key::ArrowLeft, 1),
                (Key::ArrowRight, 0),
                (Key::ArrowRight, 1),
            ] {
                level_sync_key(&key, &bindings, &mut stack, &scene);
                let state = stack.level_sync.as_ref().expect("window open");
                let question = state.question.as_ref().expect("question up");
                assert_eq!(question.choice, want, "{key:?}");
                assert!(!state.submit);
            }
        }
    }

    fn member(id: u32, leader: bool) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    fn press(key: Key, stack: &mut MenuStack, scene: &mut SceneState) -> bool {
        let bindings = kuluu_render::keybinds::presets::compact1();
        party_menu_key(&key, &bindings, stack, &DynamicMenu::default(), scene, true)
    }

    /// The leader's Alliance row is dim without a target; with one it asks
    /// for the Alliance rows, whose Form and Dissolve rows record their intent.
    #[test]
    fn the_alliance_row_needs_a_target_and_its_rows_dispatch() {
        let bindings = kuluu_render::keybinds::presets::compact1();
        let mut scene = SceneState::default();
        let key = |stack: &mut MenuStack, scene: &mut SceneState, target: bool| {
            party_menu_key(
                &Key::Enter,
                &bindings,
                stack,
                &DynamicMenu::default(),
                scene,
                target,
            )
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        stack.current_mut().unwrap().cursor = 10;
        key(&mut stack, &mut scene, false);
        assert_eq!(stack.party_request, None);
        key(&mut stack, &mut scene, true);
        assert_eq!(stack.party_request, Some(PartyIntent::Alliance));

        for (row, intent) in [
            (0, PartyIntent::AllianceForm),
            (1, PartyIntent::AllianceDissolve),
        ] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::PartyAlliance);
            stack.current_mut().unwrap().cursor = row;
            key(&mut stack, &mut scene, true);
            assert_eq!(stack.party_request, Some(intent));
        }
    }

    /// A member's Disband row asks the party owner to leave; Remove Member
    /// asks for the picker; a dim row does nothing.
    #[test]
    fn rows_record_their_intent_and_dim_rows_do_nothing() {
        let mut scene = SceneState::default();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Member));
        stack.current_mut().unwrap().cursor = 6;
        assert!(press(Key::Enter, &mut stack, &mut scene));
        assert_eq!(stack.party_request, Some(PartyIntent::Leave));

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        stack.current_mut().unwrap().cursor = 8;
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(stack.party_request, Some(PartyIntent::RemoveMember));

        for row in [5, 8, 10] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Party(PartyRole::LeaderAlone));
            stack.current_mut().unwrap().cursor = row;
            press(Key::Enter, &mut stack, &mut scene);
            assert_eq!(stack.party_request, None, "row {row}");
        }
        assert!(scene.local_toasts.is_empty(), "no chat line");
    }

    /// The picker takes every key: arrows step, Escape closes only the
    /// picker, Enter confirms the pick and records no new intent.
    #[test]
    fn the_member_picker_owns_the_keys() {
        let mut scene = SceneState::default();
        let snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(1),
            party: vec![member(1, true), member(2, false)],
            ..Default::default()
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        stack.current_mut().unwrap().cursor = 8;
        stack.party_pick = Some(PartyMemberPick::open(
            PartyPickAction::RemoveMember,
            &snapshot,
            &PartyRowOrder::default(),
        ));
        assert!(press(Key::ArrowDown, &mut stack, &mut scene));
        assert_eq!(stack.party_pick.as_ref().unwrap().member(), Some(2));
        press(Key::ArrowDown, &mut stack, &mut scene);
        assert_eq!(stack.party_pick.as_ref().unwrap().member(), Some(1));
        press(Key::ArrowUp, &mut stack, &mut scene);
        assert_eq!(stack.party_pick.as_ref().unwrap().member(), Some(2));
        assert_eq!(
            stack.current().unwrap().cursor,
            8,
            "the Party row stays lit"
        );
        press(Key::Escape, &mut stack, &mut scene);
        assert!(stack.party_pick.is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Leader)
        );

        stack.party_pick = Some(PartyMemberPick::open(
            PartyPickAction::RemoveMember,
            &snapshot,
            &PartyRowOrder::default(),
        ));
        press(Key::Enter, &mut stack, &mut scene);
        assert!(stack.party_pick.as_ref().unwrap().confirmed);
        assert_eq!(stack.party_request, None, "Enter goes to the picker only");
    }

    #[test]
    fn escape_drops_the_rearrange_mark_before_it_leaves_the_pick() {
        let mut scene = SceneState::default();
        let snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(1),
            party: vec![member(1, true), member(2, false)],
            ..Default::default()
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        let mut pick = PartyMemberPick::open(
            PartyPickAction::Rearrange,
            &snapshot,
            &PartyRowOrder::default(),
        );
        pick.mark = Some(1);
        stack.party_pick = Some(pick);
        press(Key::Escape, &mut stack, &mut scene);
        let pick = stack.party_pick.as_ref().expect("the pick stays");
        assert_eq!(pick.mark, None);
        press(Key::Escape, &mut stack, &mut scene);
        assert!(stack.party_pick.is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Leader)
        );
    }

    /// The member list window takes every key and Escape closes only it.
    #[test]
    fn the_member_list_owns_the_keys() {
        use kuluu_snapshot::{PartyMemberListRow, PartyMemberListState};
        let mut scene = SceneState::default();
        scene.snapshot.party_member_list.state = PartyMemberListState::Rows;
        scene.snapshot.party_member_list.rows = ["First", "Second"]
            .map(|name| PartyMemberListRow {
                name: name.into(),
                ..Default::default()
            })
            .to_vec();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Member));
        stack.party_member_list = Some(0);
        press(Key::ArrowDown, &mut stack, &mut scene);
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(stack.party_member_list, Some(1));
        assert_eq!(stack.member_options.map(|o| o.cursor), Some(0));
        assert_eq!(stack.party_request, None);
        // Escape closes the box and stays on the same row.
        press(Key::Escape, &mut stack, &mut scene);
        assert_eq!(stack.member_options, None);
        assert_eq!(stack.party_member_list, Some(1));
        press(Key::Enter, &mut stack, &mut scene);
        // Invite is dim; Down wraps from it to Tell, which takes the row's name.
        for _ in 0..4 {
            press(Key::ArrowDown, &mut stack, &mut scene);
        }
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(stack.row_action, None);
        press(Key::ArrowDown, &mut stack, &mut scene);
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(
            stack.row_action,
            Some(Box::new((
                kuluu_render::menu_nav::RowAction::Tell,
                "Second".into(),
            )))
        );
        press(Key::Escape, &mut stack, &mut scene);
        assert!(stack.party_member_list.is_none());
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Party(PartyRole::Member)
        );
    }

    /// With the View Request window open, Enter belongs to it and must not
    /// confirm the Party row again.
    #[test]
    fn the_request_window_keeps_enter_from_the_party_row() {
        let mut scene = SceneState::default();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Solo));
        stack.search_results = Some(kuluu_render::menu_nav::SearchResultsFocus {
            requests: true,
            ..Default::default()
        });
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(stack.party_request, None);
    }

    /// Enter on a named member asks with the cursor on No, a hidden member is
    /// inert, and No returns to the window.
    #[test]
    fn level_sync_asks_with_no_and_skips_hidden_members() {
        use kuluu_render::hud::party_menu::LevelSyncState;
        use kuluu_snapshot::{PartyMemberListRow, PartyMemberListState};
        let mut scene = SceneState::default();
        scene.snapshot.party_member_list.state = PartyMemberListState::Rows;
        scene.snapshot.party_member_list.rows = vec![
            PartyMemberListRow {
                name: "Hidden".into(),
                anonymous: true,
                ..Default::default()
            },
            PartyMemberListRow {
                name: "Shown".into(),
                ..Default::default()
            },
        ];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(PartyRole::Leader));
        stack.level_sync = Some(Box::new(LevelSyncState {
            cursor: 0,
            question: None,
            submit: false,
            zone_generation: 0,
        }));
        let question = |stack: &MenuStack| stack.level_sync.as_ref().unwrap().question.clone();
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(question(&stack), None);
        press(Key::ArrowDown, &mut stack, &mut scene);
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(
            question(&stack),
            Some(LevelSyncQuestion::new("Shown".into(), false))
        );
        press(Key::Enter, &mut stack, &mut scene);
        assert_eq!(question(&stack), None);
        assert!(!stack.level_sync.as_ref().unwrap().submit);
        press(Key::Enter, &mut stack, &mut scene);
        press(Key::ArrowLeft, &mut stack, &mut scene);
        press(Key::Enter, &mut stack, &mut scene);
        assert!(stack.level_sync.as_ref().unwrap().submit);
    }

    /// With both flags raised both solo rows read "Play Solo"; Enter still
    /// records the intent of the row under the cursor.
    #[test]
    fn solo_rows_dispatch_by_index_when_both_read_play_solo() {
        let mut scene = SceneState::default();
        let mut dynamic = DynamicMenu::default();
        dynamic.set_party_flags(true, true);
        let bindings = kuluu_render::keybinds::presets::compact1();
        for (row, intent) in [(0, PartyIntent::SeekParty), (4, PartyIntent::AutoGroup)] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Party(PartyRole::Solo));
            stack.current_mut().unwrap().cursor = row;
            assert!(party_menu_key(
                &Key::Enter,
                &bindings,
                &mut stack,
                &dynamic,
                &mut scene,
                false,
            ));
            assert_eq!(stack.party_request, Some(intent), "row {row}");
        }
        assert!(scene.local_toasts.is_empty(), "no chat line");
    }
}

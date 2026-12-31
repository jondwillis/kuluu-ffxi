use super::*;

/// Manual sort of the Job Abil. list and its group lists. The Option box
/// offers Manual only. A group list moves its members within the Job Abil.
/// order; whether the reference keeps that order is unverified.
pub(super) fn ability_sort_actions(
    mut starts: MessageReader<CatalogueSortRequested>,
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    mut state: ResMut<AbilityState>,
    context: AbilitySortContext,
    mut navigation: MessageWriter<CatalogueSortNavigation>,
) {
    let starts: Vec<_> = starts.read().copied().collect();
    let actions: Vec<_> = actions.read().copied().collect();
    let AbilitySortContext {
        scene,
        text,
        catalogue_text,
        mode,
        art,
    } = context;
    let (Some(scene), Some(text), Some(catalogue_text), Some(InputMode::Menu(stack))) = (
        scene.as_deref(),
        text.as_deref(),
        catalogue_text.as_deref(),
        mode.as_deref(),
    ) else {
        return;
    };
    if state.context.is_none()
        || current_context(
            &scene.snapshot,
            text.generation(),
            catalogue_text.generation(),
            art.identity(),
        ) != state.context
    {
        return;
    }
    let Some(level) = stack.current() else {
        return;
    };
    let MenuKind::Provided {
        route: MenuRoute::Abilities,
        page,
    } = level.kind
    else {
        return;
    };
    let Some(projection) = providers.projection(MenuRoute::Abilities, page) else {
        return;
    };
    let sort_kind = ability_sort_page(page);
    let Some(list) = ability_sort(page)
        .map(|(list, _)| list)
        .or_else(|| ability_focus_page(page))
    else {
        return;
    };
    let list_cursor = ability_list_cursor(mode.as_deref(), list);
    let mut transition = |state: &mut AbilityState,
                          pop: usize,
                          push: Option<MagicSortPage>,
                          cursor: usize,
                          sync_list: bool| {
        let push = push.map(|kind| sort_page_of(list, kind));
        let destination = sort_destination(&providers, stack, MenuRoute::Abilities, pop, push)?;
        state.suppress_actions = true;
        navigation.write(CatalogueSortNavigation {
            origin: projection.key,
            route: MenuRoute::Abilities,
            list_page: list,
            destination,
            pop,
            push,
            cursor,
            sync_list,
            list_cursor,
        });
        Some(())
    };
    for request in starts {
        if request.projection != projection.key || state.suppress_actions {
            continue;
        }
        let _ = if request.cancel {
            match sort_kind {
                Some(MagicSortPage::Destination) => {
                    state.picked = None;
                    transition(&mut state, 1, None, list_cursor, true)
                }
                Some(MagicSortPage::Source) => transition(&mut state, 1, None, 0, true),
                Some(_) => transition(&mut state, 1, None, list_cursor, false),
                None => continue,
            }
        } else if sort_kind.is_none() && sort_available(MenuRoute::Abilities, page) {
            transition(&mut state, 0, Some(MagicSortPage::Options), 0, false)
        } else {
            continue;
        };
    }
    for request in actions {
        if state.suppress_actions
            || request.selection.projection != projection.key
            || !active_action(
                &providers,
                mode.as_deref().unwrap(),
                request.selection,
                request.action,
            )
        {
            continue;
        }
        let Some(kind) = sort_kind else {
            continue;
        };
        let Some(base) = providers.projection(MenuRoute::Abilities, list) else {
            continue;
        };
        let _ = match kind {
            MagicSortPage::Options => transition(
                &mut state,
                0,
                Some(MagicSortPage::Source),
                list_cursor,
                false,
            ),
            MagicSortPage::Source => {
                state.picked = Some(request.action.0 as u16);
                transition(
                    &mut state,
                    0,
                    Some(MagicSortPage::Destination),
                    level.cursor,
                    false,
                )
            }
            _ => {
                let Some(picked) = state.picked.take() else {
                    continue;
                };
                let ids: Vec<u16> = base.rows.iter().filter_map(row_ability).collect();
                let Some(order) = state.order.get_mut(&ABILITY_SORT_LIST.page()) else {
                    continue;
                };
                if !insert_magic_category(order, &ids, picked, request.action.0 as u16) {
                    continue;
                }
                transition(&mut state, 1, None, level.cursor, true)
            }
        };
    }
}

pub(in super::super) fn active_action(
    providers: &MenuProviders,
    mode: &InputMode,
    selection: MenuRowSelection,
    action: MenuActionId,
) -> bool {
    matches!(mode,InputMode::Menu(stack) if stack.current().is_some_and(|level|level.kind==MenuKind::Provided{route:selection.projection.route,page:selection.projection.page}))
        && providers
            .resolve(selection)
            .is_ok_and(|row| row.action == MenuRowAction::Domain(action))
}
/// After an ability the reference shows Commands on its Abilities row
/// (docs/mighty-strikes-menu-observations.json), and the engaged list stays
/// open for the whole fight. A list opened from elsewhere closes instead.
pub(super) fn ability_returns_to_commands(stack: &MenuStack) -> bool {
    stack.levels.first().map(|level| level.kind) == Some(MenuKind::Root)
        || stack.commands.is_some_and(|context| context.engaged)
}
pub(super) fn open_action(
    mode: &InputMode,
    selection: MenuRowSelection,
    action: kuluu_render::hud::menu::DynamicMenuAction,
    target: Option<u32>,
    scene: &mut SceneState,
) -> Option<InputMode> {
    let sub = sub_target_action_for(action)?;
    let mut next = open_sub_target(sub, target, scene, mode.clone())?;
    if let (InputMode::SubTarget(state), InputMode::Menu(stack)) = (&mut next, mode) {
        let mut confirm = stack.clone();
        confirm.pop();
        let confirm_to = match selection.projection.route {
            MenuRoute::Magic => Some(confirm),
            MenuRoute::Abilities if ability_returns_to_commands(stack) => {
                while confirm.levels.len() > 1 && confirm.pop() {}
                Some(confirm)
            }
            _ => None,
        };
        state.provider_origin = Some(kuluu_render::input_mode::ProviderTargetOrigin {
            selection,
            self_id: scene.snapshot.self_char_id?,
            zone_generation: scene.snapshot.zone_generation,
            confirm_to,
        });
    }
    Some(next)
}
pub(super) fn active_magic_category(mode: Option<&InputMode>) -> Option<MagicCategory> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let MenuKind::Provided {
        route: MenuRoute::Magic,
        page,
    } = stack.current()?.kind
    else {
        return None;
    };
    magic_sort_page(page)
        .map(|(category, _)| category)
        .or_else(|| {
            MagicCategory::ALL
                .into_iter()
                .find(|category| category.page() == page)
        })
}
pub(in super::super) fn magic_focus_page(page: MenuPageId) -> Option<MenuPageId> {
    match magic_sort_page(page) {
        Some((category, MagicSortPage::Source | MagicSortPage::Destination)) => {
            Some(category.page())
        }
        Some(_) => None,
        None => MagicCategory::ALL
            .into_iter()
            .find(|category| category.page() == page)
            .map(|category| category.page()),
    }
}
pub(super) fn magic_list_cursor(mode: Option<&InputMode>, category: MagicCategory) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack.levels.iter().rev().find(|level| matches!(level.kind, MenuKind::Provided { route: MenuRoute::Magic, page } if magic_focus_page(page) == Some(category.page()))).map_or(0, |level| level.cursor)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn magic_sort_actions(
    mut starts: MessageReader<CatalogueSortRequested>,
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    mut state: ResMut<MagicState>,
    scene: Option<Res<SceneState>>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    text: Option<Res<OriginalCatalogueText>>,
    mode: Option<Res<InputMode>>,
    mut navigation: MessageWriter<CatalogueSortNavigation>,
    art: CatalogueArtAccess,
) {
    let starts: Vec<_> = starts.read().copied().collect();
    let actions: Vec<_> = actions.read().copied().collect();
    let (Some(scene), Some(catalog), Some(text), Some(InputMode::Menu(stack))) = (
        scene.as_deref(),
        catalog.as_deref(),
        text.as_deref(),
        mode.as_deref(),
    ) else {
        return;
    };
    if state.context.is_none()
        || current_context(
            &scene.snapshot,
            catalog.generation(),
            text.generation(),
            art.identity(),
        ) != state.context
    {
        return;
    }
    let Some(level) = stack.current() else {
        return;
    };
    let MenuKind::Provided {
        route: MenuRoute::Magic,
        page,
    } = level.kind
    else {
        return;
    };
    let Some(projection) = providers.projection(MenuRoute::Magic, page) else {
        return;
    };
    let Some(category) = active_magic_category(mode.as_deref()) else {
        return;
    };
    let list_cursor = magic_list_cursor(mode.as_deref(), category);
    if magic_focus_page(page).is_some() {
        let marker = (category.page(), list_cursor);
        if state.sort.cost_cursor != Some(marker) {
            state.sort.cost = projection
                .rows
                .get(level.cursor)
                .and_then(|row| spell_cost(&scene.snapshot, catalog, row.id.0 as u16))
                .or_else(|| projection.rows.is_empty().then_some(0));
            state.sort.cost_cursor = Some(marker);
        }
    }
    for request in starts {
        if request.projection != projection.key || state.sort.suppress_actions {
            continue;
        }
        let (pop, push, cursor, sync_list) = if request.cancel {
            match magic_sort_page(page).map(|(_, kind)| kind) {
                Some(MagicSortPage::Destination) => {
                    state.sort.picked = None;
                    (1, None, list_cursor, true)
                }
                Some(MagicSortPage::Source) => (1, None, 1, true),
                Some(MagicSortPage::Confirm) => (1, None, 0, false),
                Some(MagicSortPage::Options) => (1, None, list_cursor, false),
                None => continue,
            }
        } else {
            if magic_sort_page(page).is_some() {
                continue;
            }
            (
                0,
                Some(sort_page(category, MagicSortPage::Options)),
                state.sort.option,
                false,
            )
        };
        let Some(destination) = sort_destination(&providers, stack, MenuRoute::Magic, pop, push)
        else {
            continue;
        };
        state.sort.suppress_actions = true;
        navigation.write(CatalogueSortNavigation {
            origin: projection.key,
            route: MenuRoute::Magic,
            list_page: category.page(),
            destination,
            pop,
            push,
            cursor,
            sync_list,
            list_cursor,
        });
    }
    for request in actions {
        if state.sort.suppress_actions
            || request.selection.projection != projection.key
            || !active_action(
                &providers,
                mode.as_deref().unwrap(),
                request.selection,
                request.action,
            )
        {
            continue;
        }
        let Some((_, kind)) = magic_sort_page(page) else {
            continue;
        };
        let base = providers
            .projection(MenuRoute::Magic, category.page())
            .expect("published sort base");
        let (pop, push, cursor, sync_list) = match kind {
            MagicSortPage::Options => {
                if request.action.0 == 0 {
                    (
                        0,
                        Some(sort_page(category, MagicSortPage::Confirm)),
                        1,
                        false,
                    )
                } else if request.action.0 != 1 {
                    // The Set Spells row belongs to the editor opener.
                    continue;
                } else {
                    (
                        0,
                        Some(sort_page(category, MagicSortPage::Source)),
                        list_cursor,
                        false,
                    )
                }
            }
            MagicSortPage::Confirm => {
                if request.action.0 == 0 {
                    let ranks: Option<Vec<_>> = base
                        .rows
                        .iter()
                        .map(|row| {
                            catalog
                                .entry(SpellId(row.id.0 as u16))
                                .ok()
                                .map(|entry| (row.id.0 as u16, entry.sort_rank))
                        })
                        .collect();
                    if !ranks.is_some_and(|ranks| auto_magic_category(&mut state.order, &ranks)) {
                        continue;
                    }
                    (2, None, 0, true)
                } else {
                    (1, None, 0, false)
                }
            }
            MagicSortPage::Source => {
                state.sort.picked = Some(request.action.0 as u16);
                (
                    0,
                    Some(sort_page(category, MagicSortPage::Destination)),
                    level.cursor,
                    false,
                )
            }
            MagicSortPage::Destination => {
                let Some(picked) = state.sort.picked.take() else {
                    continue;
                };
                let ids: Vec<_> = base.rows.iter().map(|row| row.id.0 as u16).collect();
                if !insert_magic_category(&mut state.order, &ids, picked, request.action.0 as u16) {
                    continue;
                }
                (1, None, level.cursor, true)
            }
        };
        let Some(destination) = sort_destination(&providers, stack, MenuRoute::Magic, pop, push)
        else {
            continue;
        };
        state.sort.suppress_actions = true;
        navigation.write(CatalogueSortNavigation {
            origin: projection.key,
            route: MenuRoute::Magic,
            list_page: category.page(),
            destination,
            pop,
            push,
            cursor,
            sync_list,
            list_cursor: if kind == MagicSortPage::Confirm && request.action.0 == 0 {
                0
            } else {
                list_cursor
            },
        });
    }
}

/// Only the qualified ordinary MP refusal is replaced here. Other admission remains native target/session compatibility.
#[allow(clippy::too_many_arguments)]
pub(super) fn magic_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    catalogue_text: Option<Res<OriginalCatalogueText>>,
    state: Res<MagicState>,
    mode: Option<ResMut<InputMode>>,
    scene: Option<ResMut<SceneState>>,
    target: Option<Res<Target>>,
    cmd: Option<Res<CommandTx>>,
    art: CatalogueArtAccess,
    mut feedback: MessageWriter<crate::view_native::command_feedback::CommandFeedbackEmitted>,
) {
    let (Some(mut mode), Some(mut scene)) = (mode, scene) else {
        return;
    };
    for request in actions
        .read()
        .filter(|r| r.selection.projection.route == MenuRoute::Magic)
    {
        if magic_sort_page(request.selection.projection.page).is_some()
            || (is_contextual_magic_page(request.selection.projection.page)
                && state.blue_magic_source != blue_magic_source_revision(&scene.snapshot))
            || state.sort.suppress_actions
            || !active_action(&providers, &mode, request.selection, request.action)
            || catalog
                .as_deref()
                .zip(catalogue_text.as_deref())
                .and_then(|(catalog, text)| {
                    current_context(
                        &scene.snapshot,
                        catalog.generation(),
                        text.generation(),
                        art.identity(),
                    )
                })
                != state.context
            || state.context.is_none()
        {
            continue;
        }
        let id = request.action.0 as u16;
        let job_refuses =
            super::super::spell_refused_for_job(&scene.snapshot, catalog.as_deref(), id);
        if let Some(entry) = refusals::by_spell(&scene.snapshot, id, job_refuses) {
            feedback.write(refusals::line(entry));
            continue;
        }
        let cost = catalog
            .as_deref()
            .and_then(|catalog| spell_cost(&scene.snapshot, catalog, id));
        if cost
            .zip(self_mp(&scene.snapshot))
            .is_some_and(|(cost, mp)| mp < u32::from(cost))
        {
            push_system_chat_line(&mut scene, "Not enough MP.".into());
            continue;
        }
        if let Some(entry) = refusals::by_blue_set(&scene.snapshot, id) {
            feedback.write(refusals::line(entry));
            continue;
        }
        let Some(target) = target.as_deref().filter(|_| cmd.is_some()) else {
            continue;
        };
        let cast = kuluu_render::hud::menu::DynamicMenuAction::CastSpell { spell_id: id };
        if let Some(entry) = refusals::by_target(&scene, cast, target.id) {
            feedback.write(refusals::line(entry));
            continue;
        }
        if let Some(next) = open_action(&mode, request.selection, cast, target.id, &mut scene) {
            *mode = next;
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub(super) fn ability_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    text: Option<Res<OriginalCommandText>>,
    catalogue_text: Option<Res<OriginalCatalogueText>>,
    providers: Res<MenuProviders>,
    mut state: ResMut<AbilityState>,
    mode: Option<ResMut<InputMode>>,
    scene: Option<ResMut<SceneState>>,
    target: Option<Res<Target>>,
    cmd: Option<Res<CommandTx>>,
    art: CatalogueArtAccess,
    mut feedback: MessageWriter<crate::view_native::command_feedback::CommandFeedbackEmitted>,
) {
    let (Some(mut mode), Some(mut scene)) = (mode, scene) else {
        return;
    };
    for request in actions
        .read()
        .filter(|r| r.selection.projection.route == MenuRoute::Abilities)
    {
        if ability_sort_page(request.selection.projection.page).is_some()
            || state.suppress_actions
            || !active_action(&providers, &mode, request.selection, request.action)
            || text
                .as_deref()
                .zip(catalogue_text.as_deref())
                .and_then(|(content, text)| {
                    current_context(
                        &scene.snapshot,
                        content.generation(),
                        text.generation(),
                        art.identity(),
                    )
                })
                != state.context
            || state.context.is_none()
        {
            continue;
        }
        let page = request.selection.projection.page;
        if page == AbilityCategory::Traits.page() {
            push_system_chat_line(&mut scene, "Job traits are always active.".into());
            continue;
        }
        if page == AbilityCategory::Mount.page() {
            let now = kuluu_snapshot::recast_now_unix();
            if let Some(entry) = refusals::by_state(&scene.snapshot)
                .or_else(|| refusals::by_mount_wait(&scene.snapshot, now))
            {
                feedback.write(refusals::line(entry));
                continue;
            }
            if let (Some(cmd), Ok(mount_id)) = (cmd.as_deref(), u8::try_from(request.action.0)) {
                request_mount(&mut state.mount, &mut scene, &cmd.0, mount_id);
            }
            continue;
        }
        let Some(target) = target.as_deref() else {
            continue;
        };
        let monster_skill =
            page == AbilityCategory::Weapon.page() && scene.snapshot.is_monipulator();
        if let Some(entry) = refusals::by_state(&scene.snapshot).filter(|_| !monster_skill) {
            feedback.write(refusals::line(entry));
            continue;
        }
        // A monster skill's action value is not a job ability ordinal.
        let record = (!monster_skill && page != AbilityCategory::Weapon.page())
            .then(|| u16::try_from(request.action.0).ok())
            .flatten()
            .and_then(|id| id.checked_add(JOB_ORDINAL_BASE))
            .map(CatalogueCommandMetadataId);
        let kinds = record.and_then(|record| art.command_kinds(record));
        // A group row arrives here only while a stance refuses it.
        if let Some(entry) = kinds
            .and_then(|(_, member)| member)
            .and_then(|member| refusals::by_stance(&scene.snapshot, member))
        {
            feedback.write(refusals::line(entry));
            continue;
        }
        let costs = record.and_then(|record| art.command_costs(record));
        let record_costs = kinds.map(|(kind, _)| kind).zip(costs);
        if let Some(entry) =
            record_costs.and_then(|(kind, (mp, _))| refusals::by_pact_mp(&scene.snapshot, kind, mp))
        {
            feedback.write(refusals::line(entry));
            continue;
        }
        // The reference refuses a monster skill in the Feretory with this line.
        if monster_skill
            && scene.snapshot.zone_id
                == Some(crate::view_native::text_input::monstrosity_edit::FERETORY_ZONE)
        {
            feedback.write(
                crate::view_native::command_feedback::CommandFeedbackEmitted(
                    crate::view_native::command_surface::CommandFeedback::game_message(
                        crate::view_native::command_surface::MessageResource::Errors,
                        crate::view_native::command_surface::error_message::CANNOT_USE_HERE,
                    ),
                ),
            );
            continue;
        }
        // The reference refuses a weapon skill outside battle with the
        // slash path's line; the list stays open and no target step starts.
        if page == AbilityCategory::Weapon.page()
            && !monster_skill
            && !crate::view_native::slash_commands::self_in_battle(
                match scene.snapshot.current_goal {
                    Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => Some(target_id),
                    _ => None,
                },
                scene.snapshot.self_char_id,
                &scene.snapshot.entities,
                scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK,
            )
        {
            feedback.write(
                crate::view_native::command_feedback::CommandFeedbackEmitted(
                    crate::view_native::command_surface::CommandFeedback::game_message(
                        crate::view_native::command_surface::MessageResource::Errors,
                        crate::view_native::command_surface::error_message::ONLY_DURING_BATTLE,
                    ),
                ),
            );
            continue;
        }
        if let Some(entry) = (page == AbilityCategory::Weapon.page() && !monster_skill)
            .then(|| refusals::by_weapon_skill_tp(&scene.snapshot))
            .flatten()
        {
            feedback.write(refusals::line(entry));
            continue;
        }
        // The reference refuses Ranged Atk. on the category menu when the
        // current target is missing or is the player, and starts no target
        // step (docs/abilities-target-step-category-observation-implement-e684-w40-20261215.md).
        if request.action.0 == RANGED
            && (target.id.is_none() || target.id == scene.snapshot.self_char_id)
        {
            push_system_chat_line(&mut scene, "You must specify a valid target.".into());
            continue;
        }
        let action = if request.action.0 == RANGED {
            kuluu_render::hud::menu::DynamicMenuAction::RangedAttack
        } else if monster_skill {
            kuluu_render::hud::menu::DynamicMenuAction::MonsterSkill {
                skill_id: request.action.0 as u16,
            }
        } else if page == AbilityCategory::Weapon.page() {
            kuluu_render::hud::menu::DynamicMenuAction::Weaponskill {
                skill_id: request.action.0 as u16,
            }
        } else if page == AbilityCategory::Pet.page() {
            kuluu_render::hud::menu::DynamicMenuAction::PetAbility {
                ability_id: request.action.0 as u16,
            }
        } else {
            kuluu_render::hud::menu::DynamicMenuAction::JobAbility {
                ability_id: request.action.0 as u16,
            }
        };
        if cmd.is_none() {
            continue;
        }
        // The reference refuses an ability that is still on its recast: the
        // list stays open and no target step starts
        // (docs/mighty-strikes-menu-observations.json).
        let on_recast = match action {
            kuluu_render::hud::menu::DynamicMenuAction::JobAbility { ability_id } => {
                unavailable_secs(
                    &scene.snapshot,
                    ability_id,
                    kuluu_snapshot::recast_now_unix(),
                )
                .is_some()
            }
            kuluu_render::hud::menu::DynamicMenuAction::PetAbility { .. } => {
                kuluu_render::hud::menu::action_recast_remaining(
                    &scene.snapshot.ability_recasts,
                    &action,
                    kuluu_snapshot::recast_now_unix(),
                )
                .is_some()
            }
            _ => false,
        };
        if on_recast {
            scene.push_local_toast(kuluu_snapshot::ChatLine {
                channel: kuluu_snapshot::ChatChannel::GameMessage {
                    log_mode: Some(ABILITY_RECAST_LOG_MODE),
                },
                sender: String::new(),
                ..kuluu_render::snapshot::system_chat_line(ABILITY_RECAST_REFUSAL.into())
            });
            continue;
        }
        if let Some(entry) = record_costs
            .and_then(|(kind, (_, tp))| refusals::by_dance_tp(&scene.snapshot, kind, tp))
        {
            feedback.write(refusals::line(entry));
            continue;
        }
        if let Some(entry) = refusals::by_target(&scene, action, target.id) {
            feedback.write(refusals::line(entry));
            continue;
        }
        if let Some(next) = open_action(&mode, request.selection, action, target.id, &mut scene) {
            *mode = next;
        }
    }
}

/// Sends the Mount request for `mount_id` to the player and starts waiting for
/// the server's answer. A repeat shortly after a refusal sends nothing.
pub(super) fn request_mount(
    mount: &mut MountUse,
    scene: &mut SceneState,
    cmd: &tokio::sync::mpsc::Sender<AgentCommand>,
    mount_id: u8,
) {
    let now = std::time::Instant::now();
    if mount
        .refused_at
        .is_some_and(|at| now.duration_since(at) < MOUNT_REFUSAL_REPEAT_WINDOW)
    {
        return;
    }
    let chat_seen = scene.snapshot.chat_base_seq + scene.snapshot.chat.len() as u64;
    let entities = scene.snapshot.entities.clone();
    let submitted = dispatch_dynamic_menu_action(
        kuluu_render::hud::menu::DynamicMenuAction::Mount { mount_id },
        None,
        kuluu_snapshot::Vec3::default(),
        &entities,
        cmd,
        scene,
        None,
    );
    if submitted == DynamicActionSubmission::Submitted {
        mount.sent = Some(MountSent { at: now, chat_seen });
    }
}

/// Reads the server's answer to a Mount request. A mounted status closes the
/// Mount list, which leaves the Abilities submenu on its Mount row. The
/// server's refusal line is the only text shown; it starts the repeat window.
pub(super) fn mount_outcome(
    mut state: ResMut<AbilityState>,
    scene: Option<Res<SceneState>>,
    mode: Option<ResMut<InputMode>>,
) {
    let (Some(scene), Some(mut mode)) = (scene, mode) else {
        return;
    };
    let Some(sent) = state.mount.sent.as_ref() else {
        return;
    };
    let snapshot = &scene.snapshot;
    if snapshot.self_server_status == STATUS_MOUNTED || snapshot.self_mount.is_some() {
        state.mount.sent = None;
        if let InputMode::Menu(stack) = &mut *mode {
            let on_mount_list = stack.current().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page: AbilityCategory::Mount.page(),
                    }
            });
            if on_mount_list {
                stack.pop();
            }
        }
    } else if mount_refused_since(snapshot, sent.chat_seen) {
        state.mount.refused_at = Some(std::time::Instant::now());
        state.mount.sent = None;
    } else if sent.at.elapsed() > MOUNT_REPLY_WINDOW {
        state.mount.sent = None;
    }
}

/// Whether the server's refusal line arrived after `chat_seen` chat lines.
pub(super) fn mount_refused_since(snapshot: &SceneSnapshot, chat_seen: u64) -> bool {
    let first = usize::try_from(chat_seen.saturating_sub(snapshot.chat_base_seq)).unwrap_or(0);
    snapshot.chat.iter().skip(first).any(|line| {
        matches!(
            line.channel,
            kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(MOUNT_REFUSAL_LOG_MODE)
            }
        )
    })
}

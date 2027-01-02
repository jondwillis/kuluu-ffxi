use super::*;

pub(super) fn publish_contextual_ability_categories(
    title: &str,
    rows: Vec<MenuProviderRow>,
    world_surface: &WorldCommandsSurface,
    prepared: bool,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
) {
    providers
        .publish_presented(
            MenuRoute::Abilities,
            ABILITIES,
            kuluu_render::hud::world_commands::ABILITY_CATEGORIES,
            MenuPageContent {
                title: title.into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: MenuPresentation {
                    surface: if prepared
                        && world_surface.context_ready(CataloguePageContext::WorldAbilityCategories)
                    {
                        MenuSurface::FeatureOwned
                    } else {
                        MenuSurface::Generic
                    },
                    ..default()
                },
            },
        )
        .expect("context categories retain unique ability identities");
    let mut context_model = CataloguePage::new(CataloguePhase::Categories);
    context_model.context = CataloguePageContext::WorldAbilityCategories;
    models.abilities.insert(
        kuluu_render::hud::world_commands::ABILITY_CATEGORIES,
        context_model,
    );
}

/// The reference reconciles its retained list only when an Abilities window
/// consults it, so a job change made while the menu is closed leaves survivors
/// in place (docs/ability-list-order-aix-dat-20261219.md).
fn abilities_consulted(mode: Option<&InputMode>) -> bool {
    matches!(
        mode,
        Some(InputMode::Menu(stack)) if stack.current().is_some_and(|level| matches!(
            level.kind,
            MenuKind::Provided { route: MenuRoute::Abilities, .. }
        ))
    )
}

/// The ids of one page in display order. The retained list changes only when consulted.
fn ordered_ids(
    orders: &mut std::collections::BTreeMap<MenuPageId, Vec<u16>>,
    page: MenuPageId,
    known: &[u16],
    consulted: bool,
) -> Vec<u16> {
    if consulted {
        let retained = orders.entry(page).or_default();
        reconcile_order(retained, known);
        retained.clone()
    } else {
        let mut preview = orders.get(&page).cloned().unwrap_or_default();
        reconcile_order(&mut preview, known);
        preview
    }
}

#[allow(clippy::too_many_arguments)]
/// The ability numbers the player may list under `category`, before ordering.
pub(super) fn category_ids(
    snapshot: &SceneSnapshot,
    art: &CatalogueArtAccess,
    category: AbilityCategory,
) -> Vec<u16> {
    match category {
        AbilityCategory::Traits => snapshot.job_traits_known.clone().expect("received traits"),
        AbilityCategory::Job => job_list_ids(&snapshot.job_abilities_known, |ordinal| {
            art.command_kinds(CatalogueCommandMetadataId(ordinal))
        }),
        AbilityCategory::Weapon => snapshot.weaponskills_known.clone(),
        AbilityCategory::Pet => pet_command_ordinals(
            &snapshot.job_abilities_known,
            &snapshot.pet_abilities_known,
            |ordinal| art.command_kinds(CatalogueCommandMetadataId(ordinal)),
        ),
        AbilityCategory::Mount => snapshot
            .mounts_known
            .iter()
            .flatten()
            .map(|&id| u16::from(id))
            .collect(),
        _ => Vec::new(),
    }
}

/// The counter box under one category's list.
fn page_counters(
    snapshot: &SceneSnapshot,
    mode: Option<&InputMode>,
    category: AbilityCategory,
    rows: &[MenuProviderRow],
    monster: bool,
    art: &CatalogueArtAccess,
    now: u32,
) -> Vec<CatalogueCounter> {
    let selected = rows.get(selected_cursor(mode, MenuRoute::Abilities, category.page()));
    match category {
        AbilityCategory::Traits => vec![],
        AbilityCategory::Weapon => snapshot
            .party
            .iter()
            .find(|m| Some(m.id) == snapshot.self_char_id)
            .filter(|_| snapshot.self_vitals_ready)
            .map(|m| {
                let skill = selected.and_then(row_ability).unwrap_or(u16::MAX);
                let cost = monster.then(|| monster::skill_tp_cost(art, skill));
                vec![monster::tp_counter(cost, m.tp)]
            })
            .unwrap_or_default(),
        _ => recast_counters(snapshot, selected, now),
    }
}

/// A group that is refused keeps its row, which answers with a line and opens
/// no list: the row carries its ability instead of its page.
fn refuse_group_rows(rows: &mut [MenuProviderRow], refused: &[bool]) {
    for (row, _) in rows
        .iter_mut()
        .zip(refused)
        .filter(|(_, refused)| **refused)
    {
        let MenuRowAction::OpenPage(page) = row.action else {
            continue;
        };
        let Some(ability) = group_of_page(page) else {
            continue;
        };
        row.action = MenuRowAction::Domain(MenuActionId(u64::from(ability)));
    }
}

pub(super) fn publish_abilities(
    scene: Option<Res<SceneState>>,
    text: Option<Res<OriginalCommandText>>,
    catalogue_text: Option<Res<OriginalCatalogueText>>,
    presenter: Option<Res<CataloguePresentationAvailable>>,
    cursor: Option<Res<CatalogueCursorReady>>,
    anchor: Option<Res<CatalogueChatAnchor>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    mode: Option<Res<InputMode>>,
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<AbilityState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
    mut store: ResMut<crate::ability_order_store::AbilityOrderStoreRes>,
    art: CatalogueArtAccess,
    bindings: Option<Res<Bindings>>,
    world_surface: WorldCommandsSurface,
) {
    let qualified = scene
        .as_ref()
        .zip(text.as_ref())
        .zip(catalogue_text.as_ref())
        .and_then(|((scene, text), catalogue_text)| {
            current_context(
                &scene.snapshot,
                text.generation(),
                catalogue_text.generation(),
                art.identity(),
            )
            .map(|context| (scene, text, catalogue_text, context))
        });
    let Some((scene, text, catalogue_text, context)) = qualified else {
        providers.clear_route(MenuRoute::Abilities);
        models.abilities.clear();
        *state = AbilityState::default();
        memory.clear_abilities();
        return;
    };
    if state.context != Some(context) {
        providers.clear_route(MenuRoute::Abilities);
        state.context = Some(context);
        // A character switch loads that character's stored order.
        state.order = store
            .load(context.self_id)
            .into_iter()
            .map(|(page, ids)| (MenuPageId(page), ids))
            .collect();
        memory.clear_abilities();
    }
    memory.keep_ability_category_for(context.self_id);
    let snapshot = &scene.snapshot;
    let live = snapshot.is_monipulator();
    let monster = mode.as_deref().map_or(live, |mode| {
        let window = MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: MenuPageId::ROOT,
        };
        mode.window_monipulator(window, live)
    });
    let categories = monster::categories(monster);
    let literals = categories
        .iter()
        .map(|&category| catalogue_text.help(monster::help(category, monster)))
        .collect::<Result<Vec<_>, _>>();
    let (Ok(hints), Ok(title)) = (
        literals,
        catalogue_text.header(CatalogueHeaderLiteral::Abilities),
    ) else {
        providers.clear_route(MenuRoute::Abilities);
        models.abilities.clear();
        return;
    };
    if !snapshot.command_data_received
        || snapshot.job_traits_known.is_none()
        || snapshot.mounts_known.is_none()
        || text.table().is_err()
        || !presentation_ready(
            MenuRoute::Abilities,
            presenter.as_deref(),
            cursor.as_deref(),
            anchor.as_deref(),
            input.is_some(),
        )
    {
        providers.clear_route(MenuRoute::Abilities);
        models.abilities.clear();
        return;
    }
    let art_surface = art.help_ready(title, &hints)
        && art.page_ready_with_title(
            MenuRoute::Abilities,
            &CataloguePage::new(CataloguePhase::Categories),
            title,
            &[],
        );
    let now = kuluu_snapshot::recast_now_unix();
    let consulted = abilities_consulted(mode.as_deref());
    let mut pages = Vec::new();
    // The lists that take Manual sort: Job Abil., Mount and the lists the groups open.
    let mut sort_lists = vec![AbilityCategory::Job.page(), AbilityCategory::Mount.page()];
    for category in AbilityCategory::ALL {
        if !categories.contains(&category) {
            providers.clear_page(MenuRoute::Abilities, category.page());
            models.abilities.remove(&category.page());
            continue;
        }
        if category == AbilityCategory::Ranged {
            continue;
        }
        let monster_skills = monster && category == AbilityCategory::Weapon;
        let ids = if monster_skills {
            monster::skill_ids(snapshot, text)
        } else {
            category_ids(snapshot, &art, category)
        };
        // Monster skills keep the species record order, and leave the
        // retained weapon skill order alone.
        let ids = if monster_skills {
            ids
        } else {
            ordered_ids(&mut state.order, category.page(), &ids, consulted)
        };
        let ids = if category == AbilityCategory::Pet {
            drawn_pet_ordinals(ids, snapshot.self_pet_targid.is_some(), |ordinal| {
                art.command_kinds(CatalogueCommandMetadataId(ordinal))
            })
        } else {
            ids
        };
        let built = if category == AbilityCategory::Mount {
            let owned: Vec<u8> = ids.iter().filter_map(|&id| u8::try_from(id).ok()).collect();
            Some(mount_rows(
                |id| text.mount_text(id),
                |id| text.mount_icon(id),
                &owned,
            ))
        } else if monster_skills {
            monster::skill_rows(text, &art, &ids)
        } else {
            category_rows(text, &art, category, &ids)
        };
        let Some(CategoryRows {
            mut rows,
            icons,
            groups,
        }) = built
        else {
            providers.clear_page(MenuRoute::Abilities, category.page());
            models.abilities.remove(&category.page());
            continue;
        };
        let dim = refusals::dim_ability_rows(snapshot, &rows, category, monster, &art, now);
        refuse_group_rows(&mut rows, &dim);
        let empty = if category == AbilityCategory::Mount {
            "No mounts available."
        } else {
            "No abilities available."
        };
        // Job Abil. draws only a Manual row
        // (docs/job-solo-gm-paired-observations-20261128.json, h04-ability-sort).
        // Weapon Skl. draws it when the Commands menu opens the list, empty or
        // not, and no Option box from the engaged world-command menu
        // (docs/ws-option-box-observation-implement-e684-w40-20261215.md).
        let (options, world_options) = match category {
            _ if monster => (CatalogueOptions::None, None),
            AbilityCategory::Job | AbilityCategory::Mount => (CatalogueOptions::Manual, None),
            AbilityCategory::Weapon => (CatalogueOptions::Manual, Some(CatalogueOptions::None)),
            _ => (CatalogueOptions::None, None),
        };
        let counters = page_counters(
            snapshot,
            mode.as_deref(),
            category,
            &rows,
            monster,
            &art,
            now,
        );
        let model = CataloguePage {
            context: CataloguePageContext::Ordinary,
            phase: CataloguePhase::Browse,
            sort: None,
            manual_picked: None,
            authored_options: bindings.as_deref().is_some_and(qualified_sort_binding),
            empty: empty.into(),
            dim,
            icons: Some(icons),
            options,
            world_options,
            counters,
            retain_categories: category == AbilityCategory::Traits,
        };
        for (ability, members) in groups {
            let child = group_page(ability);
            if category == AbilityCategory::Job {
                sort_lists.push(child);
            }
            let cursor = selected_cursor(mode.as_deref(), MenuRoute::Abilities, child);
            match group_child_page(snapshot, text, &art, &members, &model, cursor, now) {
                Some((member_rows, member_model)) => pages.push((child, member_rows, member_model)),
                None => {
                    providers.clear_page(MenuRoute::Abilities, child);
                    models.abilities.remove(&child);
                }
            }
        }
        pages.push((category.page(), rows, model));
    }
    retire_group_pages(&pages, &mut providers, &mut models, &mut state);
    let pages: Vec<_> = pages
        .into_iter()
        .map(|(page, rows, model)| {
            let page_art = art_surface
                && art.page_ready_with_title(MenuRoute::Abilities, &model, title, &rows);
            (page, rows, model, page_art)
        })
        .collect();
    let root: Vec<MenuProviderRow> = categories
        .iter()
        .copied()
        .enumerate()
        .map(|(index, c)| {
            let mut entry = row(
                c as u64,
                monster::label(c, monster),
                hints[index],
                if c == AbilityCategory::Ranged {
                    MenuRowAction::Domain(MenuActionId(RANGED))
                } else {
                    MenuRowAction::OpenPage(c.page())
                },
            );
            entry.enabled = c == AbilityCategory::Ranged
                || pages.iter().any(|(page, _, _, _)| *page == c.page());
            entry
        })
        .collect();
    publish_contextual_ability_categories(
        title,
        // The list without the trait row is the one the self action menu opens.
        root.iter().skip(1).cloned().collect(),
        &world_surface,
        art_surface,
        &mut providers,
        &mut models,
    );
    publish_ability_root(&mut providers, title, root, art_surface, monster);
    if art_surface {
        models.abilities.insert(
            MenuPageId::ROOT,
            CataloguePage::new(CataloguePhase::Categories),
        );
    } else {
        models.abilities.remove(&MenuPageId::ROOT);
    }
    let mut sort_bases = std::collections::BTreeMap::new();
    for (page, rows, model, page_art) in pages {
        if sort_lists.contains(&page) && page_art {
            sort_bases.insert(page, (rows.clone(), model.clone()));
        }
        publish_page_on(
            &mut providers,
            MenuRoute::Abilities,
            ABILITIES,
            page,
            title,
            rows,
            page_art,
        );
        if page_art {
            models.abilities.insert(page, model);
        } else {
            models.abilities.remove(&page);
        }
    }
    publish_ability_sort_pages(
        &mut providers,
        &mut models,
        &state,
        mode.as_deref(),
        sort_lists
            .into_iter()
            .map(|list| (list, sort_bases.remove(&list)))
            .collect(),
        title,
        &art,
    );
    let orders = state
        .order
        .iter()
        .map(|(page, ids)| (page.0, ids.clone()))
        .collect();
    store.save_if_changed(context.self_id, &orders);
    state.suppress_actions = false;
}

/// Clears the page of each group that left the lists, with its sort pages.
fn retire_group_pages(
    pages: &[(MenuPageId, Vec<MenuProviderRow>, CataloguePage)],
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &mut AbilityState,
) {
    let group_pages: Vec<MenuPageId> = pages
        .iter()
        .map(|(page, ..)| *page)
        .filter(|page| group_of_page(*page).is_some())
        .collect();
    for gone in state
        .group_pages
        .iter()
        .filter(|page| !group_pages.contains(page))
    {
        for page in
            std::iter::once(*gone).chain(ABILITY_SORT_KINDS.map(|kind| sort_page_of(*gone, kind)))
        {
            providers.clear_page(MenuRoute::Abilities, page);
            models.abilities.remove(&page);
        }
    }
    state.group_pages = group_pages;
}

/// The rows and model of a published list that takes Manual sort.
type SortBase = (Vec<MenuProviderRow>, CataloguePage);

pub(super) fn ability_list_cursor(mode: Option<&InputMode>, list: MenuPageId) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack
        .levels
        .iter()
        .rev()
        .find(|level| {
            matches!(level.kind, MenuKind::Provided { route: MenuRoute::Abilities, page }
                if ability_focus_page(page) == Some(list))
        })
        .map_or(0, |level| level.cursor)
}

/// Publishes the Manual sort pages over each sortable list: the Option box,
/// then the two row picks. A list without a base loses its sort pages.
pub(super) fn publish_ability_sort_pages(
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &AbilityState,
    mode: Option<&InputMode>,
    lists: Vec<(MenuPageId, Option<SortBase>)>,
    list_title: &str,
    art: &CatalogueArtAccess,
) {
    for (list, base) in lists {
        for kind in ABILITY_SORT_KINDS {
            let page = sort_page_of(list, kind);
            let Some((base_rows, base_model)) = &base else {
                providers.clear_page(MenuRoute::Abilities, page);
                models.abilities.remove(&page);
                continue;
            };
            let (title, rows) = match kind {
                MagicSortPage::Options => (
                    "Manual Sort",
                    vec![row(
                        1,
                        "Manual",
                        "Manually rearrange abilities.",
                        MenuRowAction::Domain(MenuActionId(0)),
                    )],
                ),
                _ => {
                    let hint = if kind == MagicSortPage::Source {
                        "Select an ability to move."
                    } else {
                        "Select an ability to switch places with."
                    };
                    let mut rows = base_rows.clone();
                    for entry in &mut rows {
                        entry.help = hint.into();
                        // Moving a group row picks it; it does not open its list.
                        if let Some(ability) = row_ability(entry) {
                            entry.action = MenuRowAction::Domain(MenuActionId(u64::from(ability)));
                        }
                    }
                    (list_title, rows)
                }
            };
            let mut model = base_model.clone();
            model.phase = match kind {
                MagicSortPage::Options => CataloguePhase::SortOptions,
                MagicSortPage::Source => CataloguePhase::ManualSource,
                _ => CataloguePhase::ManualDestination,
            };
            model.manual_picked = state
                .picked
                .filter(|_| kind == MagicSortPage::Destination)
                .and_then(|id| match manual_category(list)? {
                    // A mount row has the mount number as its id.
                    AbilityCategory::Mount => Some(u64::from(id)),
                    category => command_row_namespaces(category, id)
                        .map(|namespaces| u64::from(namespaces.text.0)),
                })
                .map(MenuRowId);
            if kind == MagicSortPage::Options {
                model.sort = Some(CatalogueSortView {
                    list_rows: base_rows.clone(),
                    list_cursor: ability_list_cursor(mode, list),
                    controls: rows.clone(),
                    control_cursor: selected_cursor(mode, MenuRoute::Abilities, page),
                    confirmation: false,
                });
            }
            if !art.page_ready_with_title(MenuRoute::Abilities, &model, title, &rows) {
                providers.clear_page(MenuRoute::Abilities, page);
                models.abilities.remove(&page);
                continue;
            }
            publish_page(
                providers,
                MenuRoute::Abilities,
                ABILITIES,
                page,
                title,
                rows,
            );
            models.abilities.insert(page, model);
        }
    }
}

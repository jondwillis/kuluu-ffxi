use super::*;

pub(super) fn publish_page(
    providers: &mut MenuProviders,
    route: MenuRoute,
    owner: MenuProviderId,
    page: MenuPageId,
    title: &str,
    rows: Vec<MenuProviderRow>,
) {
    publish_page_on(providers, route, owner, page, title, rows, true);
}
/// Publishes one page on the catalogue's DAT-art surface when `art_surface` holds.
/// Otherwise the shared menu list draws it with Kuluu-owned text and chrome.
/// Art from a Pivot overlay, such as XI-View's 39542, can fail the art checks
/// while the lists themselves stay valid.
pub(super) fn publish_page_on(
    providers: &mut MenuProviders,
    route: MenuRoute,
    owner: MenuProviderId,
    page: MenuPageId,
    title: &str,
    rows: Vec<MenuProviderRow>,
    art_surface: bool,
) {
    providers
        .publish_presented(route, owner, page, page_content(title, rows, art_surface))
        .expect("one catalogue owner and unique row identities");
}

/// Publishes the Abilities category list. The reference draws the
/// monipulator's with no title, so `untitled` names it in the help bar only
/// (artifacts/implement-084c-w437/n4_ref.png).
pub(super) fn publish_ability_root(
    providers: &mut MenuProviders,
    title: &str,
    rows: Vec<MenuProviderRow>,
    art_surface: bool,
    untitled: bool,
) {
    let mut content = page_content(title, rows, art_surface);
    content.presentation.untitled_list = untitled;
    providers
        .publish_presented(MenuRoute::Abilities, ABILITIES, MenuPageId::ROOT, content)
        .expect("one catalogue owner and unique row identities");
}

/// A page whose Left and Right keys step one list window, as the reference's
/// Magic list did (docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
fn publish_spell_list(
    providers: &mut MenuProviders,
    page: MenuPageId,
    title: &str,
    rows: Vec<MenuProviderRow>,
    art_surface: bool,
) {
    let mut content = page_content(title, rows, art_surface);
    content.vertical =
        MenuVerticalPolicy::WrapPaged(kuluu_render::hud::catalogue_menu::LIST_PAGE_ROWS as u8);
    providers
        .publish_presented(MenuRoute::Magic, MAGIC, page, content)
        .expect("one catalogue owner and unique row identities");
}

fn page_content(title: &str, rows: Vec<MenuProviderRow>, art_surface: bool) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            surface: if art_surface {
                MenuSurface::FeatureOwned
            } else {
                MenuSurface::Generic
            },
            ..default()
        },
    }
}

pub(super) fn current_blue_magic_source(
    snapshot: &SceneSnapshot,
) -> Option<&kuluu_snapshot::SelfBlueMagicSources> {
    let source = snapshot.self_blue_magic_sources.as_ref()?;
    (snapshot.stage == Stage::InZone
        && snapshot.self_char_id == Some(source.self_id)
        && source.self_id != 0
        && snapshot.zone_id == Some(source.zone_id)
        && source.zone_id != 0
        && source.epoch != 0
        && source.revision != 0)
        .then_some(source)
}

pub(super) fn blue_magic_source_revision(snapshot: &SceneSnapshot) -> Option<(u64, u64)> {
    current_blue_magic_source(snapshot).map(|source| (source.epoch, source.revision))
}

pub(super) fn invalidate_contextual_magic_sources(
    snapshot: &SceneSnapshot,
    state: &mut MagicState,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
) {
    let revision = blue_magic_source_revision(snapshot);
    if state.blue_magic_source == revision {
        return;
    }
    state.blue_magic_source = revision;
    let pages = [
        kuluu_render::hud::world_commands::MAGIC_ALL,
        kuluu_render::hud::world_commands::MAGIC_TRUST,
    ]
    .into_iter()
    .chain(
        MagicCategory::ALL
            .into_iter()
            .map(kuluu_render::hud::world_commands::magic_category_page),
    );
    for page in pages {
        providers.clear_page(MenuRoute::Magic, page);
        models.magic.remove(&page);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn publish_contextual_magic(
    snapshot: &SceneSnapshot,
    catalog: &OriginalSpellCatalog,
    text: &OriginalCatalogueText,
    art: &CatalogueArtAccess,
    world_surface: &WorldCommandsSurface,
    order: &[u16],
    mode: Option<&InputMode>,
    art_surface: bool,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
) {
    use kuluu_render::hud::world_commands::{MAGIC_ALL, MAGIC_TRUST};
    let Ok(title) = text.header(CatalogueHeaderLiteral::MagicList) else {
        return;
    };
    let mut selectors = vec![
        (
            MAGIC_ALL,
            ContextMagicSelector::AllExceptTrust,
            CataloguePageContext::WorldMagicList,
        ),
        (
            MAGIC_TRUST,
            ContextMagicSelector::Trust,
            CataloguePageContext::WorldTrustList,
        ),
    ];
    selectors.extend(
        MagicCategory::ALL
            .into_iter()
            .filter(|category| *category != MagicCategory::Trust)
            .map(|category| {
                (
                    kuluu_render::hud::world_commands::magic_category_page(category),
                    ContextMagicSelector::Category(category),
                    CataloguePageContext::WorldMagicList,
                )
            }),
    );
    for (page, selector, context) in selectors {
        let build = || -> Result<_, ContextSpellUnavailable> {
            if !snapshot.ability_recasts_received {
                return Err(ContextSpellUnavailable::AbilityReceipt);
            }
            let mut rows = Vec::new();
            let mut icons = std::collections::BTreeMap::new();
            let mut dim = Vec::new();
            let spells = order.iter().map(|&id| {
                let metadata = catalog
                    .catalog()
                    .map_err(|_| ContextSpellUnavailable::Metadata)?
                    .metadata(SpellId(id))
                    .map_err(|_| ContextSpellUnavailable::Metadata)?;
                Ok((id, metadata))
            });
            for (id, metadata) in contextual_spell_members(snapshot, spells, selector)? {
                let entry = catalog
                    .entry(SpellId(id))
                    .map_err(|_| ContextSpellUnavailable::Metadata)?;
                icons.insert(MenuRowId(u64::from(id)), metadata.icon_selectors());
                dim.push(
                    spell_cost(snapshot, catalog, id)
                        .zip(self_mp(snapshot))
                        .is_some_and(|(cost, mp)| mp < u32::from(cost))
                        || spell_next(snapshot, id).is_some_and(|next| next > 0),
                );
                rows.push(row(
                    u64::from(id),
                    entry.name,
                    entry.help,
                    MenuRowAction::Domain(MenuActionId(u64::from(id))),
                ));
            }
            Ok((rows, icons, dim))
        };
        let Ok((rows, icons, dim)) = build() else {
            providers.clear_page(MenuRoute::Magic, page);
            models.magic.remove(&page);
            continue;
        };
        let selected = rows.get(selected_cursor(mode, MenuRoute::Magic, page));
        let mut model = CataloguePage::new(CataloguePhase::Browse);
        model.context = context;
        model.empty = "No spells available.".into();
        model.icons = Some(icons);
        model.dim = dim;
        model.counters = vec![CatalogueCounter::Magic {
            cost: selected
                .and_then(|row| spell_cost(snapshot, catalog, row.id.0 as u16))
                .or_else(|| rows.is_empty().then_some(0)),
            next: selected
                .and_then(|row| spell_next(snapshot, row.id.0 as u16))
                .or_else(|| rows.is_empty().then_some(0)),
        }];
        let page_art =
            art_surface && art.page_ready_with_title(MenuRoute::Magic, &model, title, &rows);
        publish_page_on(
            providers,
            MenuRoute::Magic,
            MAGIC,
            page,
            title,
            rows,
            page_art,
        );
        if page_art {
            models.magic.insert(page, model);
        } else {
            models.magic.remove(&page);
        }
    }
    publish_contextual_magic_categories(text, title, world_surface, art_surface, providers, models);
}

pub(super) fn publish_contextual_magic_categories(
    text: &OriginalCatalogueText,
    title: &str,
    world_surface: &WorldCommandsSurface,
    prepared: bool,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
) {
    let context_page = kuluu_render::hud::world_commands::MAGIC_CATEGORIES;
    let rows = MagicCategory::ALL
        .into_iter()
        .filter(|category| *category != MagicCategory::Trust)
        .map(|category| {
            let mut entry = row(
                u64::from(category.discriminator()),
                category.label(),
                text.help(magic_help(category))
                    .expect("Magic qualified every category hint before contextual publication"),
                MenuRowAction::OpenPage(kuluu_render::hud::world_commands::magic_category_page(
                    category,
                )),
            );
            entry.enabled = providers
                .projection(
                    MenuRoute::Magic,
                    kuluu_render::hud::world_commands::magic_category_page(category),
                )
                .is_some();
            entry
        })
        .collect();
    providers
        .publish_presented(
            MenuRoute::Magic,
            MAGIC,
            context_page,
            MenuPageContent {
                title: title.into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: MenuPresentation {
                    surface: if prepared
                        && world_surface.context_ready(CataloguePageContext::WorldMagicCategories)
                    {
                        MenuSurface::FeatureOwned
                    } else {
                        MenuSurface::Generic
                    },
                    ..default()
                },
            },
        )
        .expect("context category rows have unique discriminators");
    let mut model = CataloguePage::new(CataloguePhase::Categories);
    model.context = CataloguePageContext::WorldMagicCategories;
    models.magic.insert(context_page, model);
}

pub(super) fn publish_magic(
    reads: MagicReads,
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<MagicState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
    mut memo: ResMut<MagicPublishMemo>,
    mut store: ResMut<crate::spell_order_store::SpellOrderStoreRes>,
) {
    let inputs = MagicPublishInputs::capture(&reads);
    let verifying = match memo.check(&inputs, &providers, &state, &memory) {
        MemoCheck::Skip => return,
        MemoCheck::Verify => true,
        MemoCheck::Run => false,
    };
    let revision_before = providers.route_revision(MenuRoute::Magic);
    publish_magic_pages(
        &reads,
        &mut providers,
        &mut models,
        &mut state,
        &mut memory,
        &mut store,
    );
    if verifying
        && (providers.route_revision(MenuRoute::Magic) != revision_before
            || memo.state_differs(&state))
    {
        warn!(
            target: "perf",
            "Magic publication changed on a memo verification frame; an unkeyed input changed"
        );
    }
    memo.store(inputs, &providers, &state, &memory);
}

pub(super) fn publish_magic_pages(
    reads: &MagicReads,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &mut MagicState,
    memory: &mut CatalogueCategoryMemory,
    store: &mut crate::spell_order_store::SpellOrderStoreRes,
) {
    let MagicReads {
        scene,
        catalog,
        catalogue_text,
        presenter,
        cursor,
        anchor,
        input,
        mode,
        bindings,
        art,
        world_surface,
    } = reads;
    if providers.owner(MenuRoute::Magic).is_none() {
        providers
            .register(MenuRoute::Magic, MAGIC)
            .expect("Magic owner handback");
    }
    // Known filtered mode retains legacy routing independently of ordinary catalogue providers.
    let filtered = scene.as_ref().is_some_and(|scene| {
        let snapshot = &scene.snapshot;
        snapshot.stage == Stage::InZone
            && snapshot.self_char_id.is_some_and(|id| id != 0)
            && (snapshot
                .received_self_login_form
                .is_some_and(|word| word != 0)
                || snapshot.received_clistatus_main_job == Some(23))
    });
    if filtered {
        providers
            .unregister(MenuRoute::Magic, MAGIC)
            .expect("Magic explicit legacy handback");
        models.magic.clear();
        memory.clear_magic();
        state.reset();
        return;
    }
    let qualified = scene
        .as_ref()
        .zip(catalog.as_ref())
        .zip(catalogue_text.as_ref())
        .and_then(|((scene, catalog), catalogue_text)| {
            current_context(
                &scene.snapshot,
                catalog.generation(),
                catalogue_text.generation(),
                art.identity(),
            )
            .map(|context| (scene, catalog, catalogue_text, context))
        });
    let Some((scene, catalog, catalogue_text, context)) = qualified else {
        providers.clear_route(MenuRoute::Magic);
        models.magic.clear();
        memory.clear_magic();
        state.reset();
        return;
    };
    let snapshot = &scene.snapshot;
    invalidate_contextual_magic_sources(snapshot, state, providers, models);
    if state.context != Some(context) {
        providers.clear_route(MenuRoute::Magic);
        memory.clear_magic();
        state.sort = MagicSortState::default();
        state.context = Some(context);
    }
    if state.order_owner != Some(context.self_id) {
        state.order_owner = Some(context.self_id);
        state.order = store.load(context.self_id);
    }
    let literals = MagicCategory::ALL
        .into_iter()
        .map(|category| catalogue_text.help(magic_help(category)))
        .collect::<Result<Vec<_>, _>>();
    let (Ok(hints), Ok(title)) = (
        literals,
        catalogue_text.header(CatalogueHeaderLiteral::MagicList),
    ) else {
        providers.clear_route(MenuRoute::Magic);
        models.magic.clear();
        memory.clear_magic();
        state.sort = MagicSortState::default();
        return;
    };
    if snapshot.received_self_login_form != Some(0)
        || snapshot.received_clistatus_main_job.is_none()
        || !snapshot.spells_known_received
        || catalog.catalog().is_err()
        || !presentation_ready(
            MenuRoute::Magic,
            presenter.as_deref(),
            cursor.as_deref(),
            anchor.as_deref(),
            input.is_some(),
        )
    {
        providers.clear_route(MenuRoute::Magic);
        models.magic.clear();
        memory.clear_magic();
        state.sort = MagicSortState::default();
        return;
    }
    let art_surface = art.help_ready(title, &hints)
        && art.page_ready_with_title(
            MenuRoute::Magic,
            &CataloguePage::new(CataloguePhase::Categories),
            title,
            &[],
        );
    if !art_surface {
        // Sorting is drawn only on the art surface; the owned list keeps browsing and casting.
        state.sort = MagicSortState::default();
    }
    reconcile_order(&mut state.order, &snapshot.spells_known);
    store.save_if_changed(context.self_id, &state.order);
    if active_magic_category(mode.as_deref()).is_none() {
        state.sort.picked = None;
        state.sort.previous_browse = false;
    }
    let mut pages = Vec::new();
    for category in MagicCategory::ALL {
        let mut rows = Vec::new();
        let mut dim = Vec::new();
        let mut icons = std::collections::BTreeMap::new();
        for &id in &state.order {
            let Ok(entry) = catalog.entry(SpellId(id)) else {
                providers.clear_route(MenuRoute::Magic);
                models.magic.clear();
                memory.clear_magic();
                state.sort = MagicSortState::default();
                return;
            };
            if entry.category as u8 != category.discriminator() {
                continue;
            }
            let Some(selectors) = catalog
                .catalog()
                .ok()
                .and_then(|catalog| catalog.metadata(SpellId(id)).ok())
                .map(|metadata| metadata.icon_selectors())
            else {
                providers.clear_route(MenuRoute::Magic);
                models.magic.clear();
                memory.clear_magic();
                state.sort = MagicSortState::default();
                return;
            };
            icons.insert(MenuRowId(u64::from(id)), selectors);
            let cost = spell_cost(snapshot, catalog, id);
            // With no spell set the reference dimmed every Blue Magic row
            // (docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
            let unavailable = snapshot
                .received_clistatus_jobs
                .is_some_and(|jobs| blue_spell_unavailable(snapshot, id, jobs));
            dim.push(
                unavailable
                    || cost
                        .zip(self_mp(snapshot))
                        .is_some_and(|(cost, mp)| mp < u32::from(cost))
                    || spell_next(snapshot, id).is_some_and(|v| v > 0),
            );
            rows.push(row(
                u64::from(id),
                entry.name,
                entry.help,
                MenuRowAction::Domain(MenuActionId(u64::from(id))),
            ));
        }
        let list_cursor = magic_list_cursor(mode.as_deref(), category);
        let selected = rows.get(list_cursor);
        let active = active_magic_category(mode.as_deref()) == Some(category);
        let browse = matches!(mode.as_deref(), Some(InputMode::Menu(stack)) if stack.current().is_some_and(|level| level.kind == MenuKind::Provided { route: MenuRoute::Magic, page: category.page() }));
        if active {
            let marker = (category.page(), list_cursor);
            if state.sort.cost_cursor != Some(marker) || (browse && !state.sort.previous_browse) {
                state.sort.cost = selected
                    .and_then(|row| spell_cost(snapshot, catalog, row.id.0 as u16))
                    .or_else(|| rows.is_empty().then_some(0));
                state.sort.cost_cursor = Some(marker);
            }
            state.sort.previous_browse = browse;
        }
        let counter = CatalogueCounter::Magic {
            cost: if active {
                state.sort.cost
            } else {
                selected
                    .and_then(|row| spell_cost(snapshot, catalog, row.id.0 as u16))
                    .or_else(|| rows.is_empty().then_some(0))
            },
            next: selected
                .and_then(|row| spell_next(snapshot, row.id.0 as u16))
                .or_else(|| rows.is_empty().then_some(0)),
        };
        pages.push((
            category.page(),
            rows,
            CataloguePage {
                context: CataloguePageContext::Ordinary,
                phase: CataloguePhase::Browse,
                sort: None,
                manual_picked: None,
                sort_hint: bindings
                    .as_deref()
                    .and_then(|bindings| bindings.hint_glyph(Action::SelectActiveWindow))
                    .map(|label| format!("{label} :Sort")),
                authored_options: bindings.as_deref().is_some_and(qualified_sort_binding),
                empty: "No spells learned.".into(),
                dim,
                icons: Some(icons),
                options: if category == MagicCategory::Blue {
                    CatalogueOptions::AutoManualSetSpells
                } else {
                    CatalogueOptions::AutoManual
                },
                world_options: None,
                counters: vec![counter],
                retain_categories: false,
            },
        ));
    }
    let pages: Vec<_> = pages
        .into_iter()
        .map(|(page, rows, model)| {
            let page_art =
                art_surface && art.page_ready_with_title(MenuRoute::Magic, &model, title, &rows);
            (page, rows, model, page_art)
        })
        .collect();
    memory.magic.retain(|page, row| {
        pages.iter().any(|(candidate, rows, _, _)| {
            candidate == page && rows.iter().any(|entry| entry.id == *row)
        })
    });
    publish_page_on(
        providers,
        MenuRoute::Magic,
        MAGIC,
        MenuPageId::ROOT,
        title,
        MagicCategory::ALL
            .into_iter()
            .enumerate()
            .map(|(index, c)| {
                let mut entry = row(
                    u64::from(c.discriminator()),
                    c.label(),
                    hints[index],
                    MenuRowAction::OpenPage(c.page()),
                );
                entry.enabled = pages.iter().any(|(page, _, _, _)| *page == c.page());
                entry
            })
            .collect(),
        art_surface,
    );
    if art_surface {
        models.magic.insert(
            MenuPageId::ROOT,
            CataloguePage::new(CataloguePhase::Categories),
        );
    } else {
        models.magic.remove(&MenuPageId::ROOT);
    }
    for (page, rows, model, page_art) in pages {
        publish_spell_list(providers, page, title, rows, page_art);
        if page_art {
            models.magic.insert(page, model);
        } else {
            models.magic.remove(&page);
        }
    }
    publish_magic_sort_pages(providers, models, state, snapshot, mode.as_deref(), art);
    publish_contextual_magic(
        snapshot,
        catalog,
        catalogue_text,
        art,
        world_surface,
        &state.order,
        mode.as_deref(),
        art_surface,
        providers,
        models,
    );
    state.sort.suppress_actions = false;
}
pub(super) fn publish_magic_sort_pages(
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &mut MagicState,
    snapshot: &SceneSnapshot,
    mode: Option<&InputMode>,
    art: &CatalogueArtAccess,
) {
    for category in MagicCategory::ALL {
        let base = providers
            .projection(MenuRoute::Magic, category.page())
            .filter(|_| models.magic.contains_key(&category.page()))
            .cloned();
        let Some(base) = base else {
            for kind in [
                MagicSortPage::Options,
                MagicSortPage::Confirm,
                MagicSortPage::Source,
                MagicSortPage::Destination,
            ] {
                let page = sort_page(category, kind);
                providers.clear_page(MenuRoute::Magic, page);
                models.magic.remove(&page);
            }
            continue;
        };
        let model = models.magic[&category.page()].clone();
        let list_cursor = magic_list_cursor(mode, category);
        for kind in [
            MagicSortPage::Options,
            MagicSortPage::Confirm,
            MagicSortPage::Source,
            MagicSortPage::Destination,
        ] {
            let page = sort_page(category, kind);
            let cursor = selected_cursor(mode, MenuRoute::Magic, page);
            let (title, rows) = match kind {
                MagicSortPage::Options => {
                    let last_option = if category == MagicCategory::Blue {
                        2
                    } else {
                        1
                    };
                    if matches!(mode, Some(InputMode::Menu(stack)) if stack.current().is_some_and(|level| level.kind == MenuKind::Provided {route:MenuRoute::Magic,page}))
                    {
                        state.sort.option = cursor.min(last_option);
                    }
                    let mut options = vec![
                        row(
                            1,
                            "Auto",
                            "Automatically rearrange spells and songs by type.",
                            MenuRowAction::Domain(MenuActionId(0)),
                        ),
                        row(
                            2,
                            "Manual",
                            "Manually rearrange items.",
                            MenuRowAction::Domain(MenuActionId(1)),
                        ),
                    ];
                    if category == MagicCategory::Blue {
                        let mut set_spells = row(
                            3,
                            kuluu_render::hud::catalogue_menu::SET_SPELLS_LABEL,
                            "Set blue magic spells.",
                            MenuRowAction::Domain(MenuActionId(
                                super::blue_spells_menu::SET_SPELLS_ACTION,
                            )),
                        );
                        set_spells.enabled = super::blue_spells_menu::editable(snapshot);
                        options.push(set_spells);
                    }
                    (
                        match cursor {
                            0 => "Auto-sort",
                            1 => "Manual Sort",
                            _ => "Set Spells",
                        },
                        options,
                    )
                }
                MagicSortPage::Confirm => (
                    "",
                    vec![
                        row(
                            1,
                            "Yes",
                            "Sort list?",
                            MenuRowAction::Domain(MenuActionId(0)),
                        ),
                        row(
                            2,
                            "No",
                            "Sort list?",
                            MenuRowAction::Domain(MenuActionId(1)),
                        ),
                    ],
                ),
                MagicSortPage::Source | MagicSortPage::Destination => {
                    let hint = if kind == MagicSortPage::Source {
                        "Select a spell or song to move."
                    } else {
                        "Select a spell or song to switch places with."
                    };
                    let mut rows = base.rows.clone();
                    for entry in &mut rows {
                        entry.help = hint.into();
                    }
                    ("Magic List", rows)
                }
            };
            let mut model = model.clone();
            model.phase = match kind {
                MagicSortPage::Options => CataloguePhase::SortOptions,
                MagicSortPage::Confirm => CataloguePhase::SortConfirmation,
                MagicSortPage::Source => CataloguePhase::ManualSource,
                MagicSortPage::Destination => CataloguePhase::ManualDestination,
            };
            model.manual_picked = if kind == MagicSortPage::Destination {
                state.sort.picked.map(|id| MenuRowId(u64::from(id)))
            } else {
                None
            };
            if matches!(kind, MagicSortPage::Options | MagicSortPage::Confirm) {
                model.sort = Some(CatalogueSortView {
                    list_rows: base.rows.clone(),
                    list_cursor,
                    controls: rows.clone(),
                    control_cursor: cursor,
                    confirmation: kind == MagicSortPage::Confirm,
                });
            }
            if !art.page_ready_with_title(MenuRoute::Magic, &model, title, &rows) {
                providers.clear_page(MenuRoute::Magic, page);
                models.magic.remove(&page);
                continue;
            }
            publish_page(providers, MenuRoute::Magic, MAGIC, page, title, rows);
            models.magic.insert(page, model);
        }
    }
}
pub(super) fn insert_magic_category(
    order: &mut [u16],
    category: &[u16],
    picked: u16,
    destination: u16,
) -> bool {
    let positions: Vec<_> = order
        .iter()
        .enumerate()
        .filter_map(|(index, id)| category.contains(id).then_some(index))
        .collect();
    let mut rows: Vec<_> = positions.iter().map(|&index| order[index]).collect();
    let (Some(from), Some(to)) = (
        rows.iter().position(|id| *id == picked),
        rows.iter().position(|id| *id == destination),
    ) else {
        return false;
    };
    let picked = rows.remove(from);
    rows.insert(to, picked);
    for (index, id) in positions.into_iter().zip(rows) {
        order[index] = id;
    }
    true
}
/// Orders the category's rows by rank. Rows with equal rank keep their current relative order, because
/// the reference tie order is not observed. Unresolved membership leaves the order unchanged.
/// A collision once refused the sort, which left the confirm open on a real White Magic list.
pub(super) fn auto_magic_category(order: &mut [u16], ranks: &[(u16, u16)]) -> bool {
    let mut sorted = ranks.to_vec();
    sorted.sort_by_key(|(_, rank)| *rank);
    let positions: Vec<_> = order
        .iter()
        .enumerate()
        .filter_map(|(index, id)| ranks.iter().any(|(known, _)| known == id).then_some(index))
        .collect();
    if positions.len() != sorted.len() {
        return false;
    }
    for (index, (id, _)) in positions.into_iter().zip(sorted) {
        order[index] = id;
    }
    true
}
pub(super) fn sort_destination(
    providers: &MenuProviders,
    stack: &MenuStack,
    route: MenuRoute,
    pop: usize,
    push: Option<MenuPageId>,
) -> Option<kuluu_render::hud::menu_navigation::MenuProjectionKey> {
    let retained = stack
        .levels
        .len()
        .checked_sub(pop)
        .filter(|count| *count > 0)?;
    let kind = push.map_or(stack.levels[retained - 1].kind, |page| MenuKind::Provided {
        route,
        page,
    });
    let MenuKind::Provided {
        route: kind_route,
        page,
    } = kind
    else {
        return None;
    };
    (kind_route == route).then_some(())?;
    Some(providers.projection(route, page)?.key)
}

#[cfg(test)]
mod category_list_tests {
    use super::*;

    #[test]
    fn only_the_monipulator_abilities_category_list_is_untitled() {
        for monster in [true, false] {
            let mut providers = MenuProviders::default();
            providers.register(MenuRoute::Abilities, ABILITIES).unwrap();
            publish_ability_root(&mut providers, "Abilities", vec![], true, monster);
            let root = providers
                .projection(MenuRoute::Abilities, MenuPageId::ROOT)
                .unwrap();
            assert_eq!(root.presentation.untitled_list, monster);
            assert_eq!(root.title, "Abilities", "the help bar keeps the name");
        }
    }
}

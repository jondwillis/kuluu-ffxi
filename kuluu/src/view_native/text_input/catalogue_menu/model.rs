use super::*;
use crate::view_native::spell_permission::{self, SpellPermissionUnknown};

pub(super) const MAGIC: MenuProviderId = MenuProviderId("native-root-magic");
pub(super) const ABILITIES: MenuProviderId = MenuProviderId("native-root-abilities");
pub(super) const RANGED: u64 = u64::MAX;
/// The line and chat-log message type the reference shows for Enter on an
/// ability that is on its recast.
pub(super) const ABILITY_RECAST_REFUSAL: &str = "You must wait longer to use that ability.";
pub(super) const ABILITY_RECAST_LOG_MODE: u8 = 122;
#[derive(Resource, Default)]
pub(in super::super) struct CatalogueCategoryMemory {
    /// The Abilities category row. The reference kept Weapon Skl. across a
    /// zone change, so only a new character resets it.
    pub abilities: usize,
    pub abilities_owner: Option<u32>,
    pub focus: Option<MenuRowSelection>,
    /// Child-page focus stores row identity; projection generations remain event-validation tokens.
    pub magic: std::collections::BTreeMap<MenuPageId, MenuRowId>,
    /// The row each ability list was left on. The reference reopened the Job
    /// Abil. list on the ability just used.
    pub ability_rows: std::collections::BTreeMap<MenuPageId, MenuRowId>,
}
impl CatalogueCategoryMemory {
    pub(super) fn keep_ability_category_for(&mut self, self_id: u32) {
        if self.abilities_owner != Some(self_id) {
            (self.abilities, self.abilities_owner) = (0, Some(self_id));
        }
    }
    pub(super) fn clear_magic(&mut self) {
        self.magic.clear();
        if self
            .focus
            .is_some_and(|focus| focus.projection.route == MenuRoute::Magic)
        {
            self.focus = None;
        }
    }
    pub(super) fn clear_abilities(&mut self) {
        self.ability_rows.clear();
        if self
            .focus
            .is_some_and(|focus| focus.projection.route == MenuRoute::Abilities)
        {
            self.focus = None;
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CatalogueContext {
    pub(super) self_id: u32,
    pub(super) zone_generation: u64,
    pub(super) content_generation: u64,
    pub(super) text_generation: u64,
    pub(super) art: CatalogueArtIdentity,
}
/// Every [`MagicReads`] fact that Magic publication uses, captured by value.
///
/// Values, not change ticks, key resources that other systems rewrite every frame:
/// `SceneState`, `InputMode`, and the chat anchor. Keep this list in step with the
/// reads of `publish_magic_pages` and its helpers; a verification run reports misses.
#[derive(Clone, PartialEq)]
pub(super) struct MagicPublishInputs {
    pub(super) snapshot: Option<MagicSnapshotInputs>,
    pub(super) catalog: Option<(u64, Tick)>,
    pub(super) catalogue_text: Option<(u64, Tick)>,
    pub(super) presenter: Option<bool>,
    pub(super) cursor: Option<bool>,
    pub(super) anchor: Option<Option<Vec2>>,
    pub(super) input: bool,
    pub(super) mode: MagicModeInputs,
    pub(super) bindings: Option<Tick>,
    pub(super) art: kuluu_render::hud::catalogue_menu::CatalogueArtPublicationKey,
    pub(super) world_surface: bool,
}

#[derive(Clone, PartialEq)]
pub(super) struct MagicSnapshotInputs {
    pub(super) stage: Stage,
    pub(super) self_char_id: Option<u32>,
    pub(super) zone_id: Option<u16>,
    pub(super) zone_generation: u64,
    pub(super) received_self_login_form: Option<u16>,
    pub(super) received_clistatus_main_job: Option<u8>,
    pub(super) received_clistatus_jobs: Option<kuluu_snapshot::CliStatusJobContext>,
    pub(super) received_miscdata_job_operands: Option<[u16; 24]>,
    pub(super) spells_known_received: bool,
    pub(super) spells_known: Vec<u16>,
    pub(super) spell_recasts: Option<kuluu_snapshot::SpellRecastSnapshot>,
    pub(super) received_self_status_effects: Option<[Option<u16>; 32]>,
    pub(super) self_mp: Option<u32>,
    pub(super) ability_recasts_received: bool,
    pub(super) self_blue_magic_sources: Option<kuluu_snapshot::SelfBlueMagicSources>,
}

/// The menu-stack facts the Magic pages read: the current level and every Magic level's cursor.
#[derive(Clone, PartialEq, Default)]
pub(super) struct MagicModeInputs {
    pub(super) menu: bool,
    pub(super) current: Option<(MenuKind, usize)>,
    pub(super) magic_levels: Vec<(MenuPageId, usize)>,
}

impl MagicPublishInputs {
    pub(super) fn capture(reads: &MagicReads) -> Self {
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
        let mode = match mode.as_deref() {
            Some(InputMode::Menu(stack)) => MagicModeInputs {
                menu: true,
                current: stack.current().map(|level| (level.kind, level.cursor)),
                magic_levels: stack
                    .levels
                    .iter()
                    .filter_map(|level| match level.kind {
                        MenuKind::Provided {
                            route: MenuRoute::Magic,
                            page,
                        } => Some((page, level.cursor)),
                        _ => None,
                    })
                    .collect(),
            },
            _ => MagicModeInputs::default(),
        };
        Self {
            snapshot: scene.as_deref().map(|scene| {
                let s = &scene.snapshot;
                MagicSnapshotInputs {
                    stage: s.stage,
                    self_char_id: s.self_char_id,
                    zone_id: s.zone_id,
                    zone_generation: s.zone_generation,
                    received_self_login_form: s.received_self_login_form,
                    received_clistatus_main_job: s.received_clistatus_main_job,
                    received_clistatus_jobs: s.received_clistatus_jobs,
                    received_miscdata_job_operands: s.received_miscdata_job_operands,
                    spells_known_received: s.spells_known_received,
                    spells_known: s.spells_known.clone(),
                    spell_recasts: s.spell_recasts.clone(),
                    received_self_status_effects: s.received_self_status_effects,
                    self_mp: self_mp(s),
                    ability_recasts_received: s.ability_recasts_received,
                    self_blue_magic_sources: s.self_blue_magic_sources.clone(),
                }
            }),
            catalog: catalog.as_ref().map(|c| (c.generation(), c.last_changed())),
            catalogue_text: catalogue_text
                .as_ref()
                .map(|t| (t.generation(), t.last_changed())),
            presenter: presenter.as_deref().map(|p| p.magic),
            cursor: cursor.as_deref().map(|c| c.0),
            anchor: anchor.as_deref().map(|a| a.geometry.map(|g| g.viewport)),
            input: input.is_some(),
            mode,
            bindings: bindings.as_ref().map(|b| b.last_changed()),
            art: art.publication_key(),
            world_surface: world_surface.ready(),
        }
    }
}

pub(super) enum MemoCheck {
    Run,
    Skip,
    Verify,
}

/// Lets `publish_magic` skip frames whose inputs and owned state are unchanged.
///
/// Both scheduled `publish_magic` runs share it. After any run it holds the inputs,
/// the Magic route revision, and the state that run left. A skip writes nothing,
/// so a skipped frame cannot invalidate the other run's memo.
#[derive(Resource, Default)]
pub(in super::super) struct MagicPublishMemo {
    inputs: Option<MagicPublishInputs>,
    route_revision: u64,
    state: MagicState,
    memory_focus: Option<MenuRowSelection>,
    memory_magic: std::collections::BTreeMap<MenuPageId, MenuRowId>,
    skips: u32,
}

/// Every Nth consecutive skip publishes anyway and reports any change, bounding a
/// missed input to this many frames.
pub(super) const MAGIC_MEMO_VERIFY_INTERVAL: u32 = 30;

impl MagicPublishMemo {
    pub(super) fn check(
        &mut self,
        inputs: &MagicPublishInputs,
        providers: &MenuProviders,
        state: &MagicState,
        memory: &CatalogueCategoryMemory,
    ) -> MemoCheck {
        let unchanged = self.inputs.as_ref() == Some(inputs)
            && providers.route_revision(MenuRoute::Magic) == self.route_revision
            && *state == self.state
            && memory.focus == self.memory_focus
            && memory.magic == self.memory_magic;
        if !unchanged {
            return MemoCheck::Run;
        }
        self.skips += 1;
        if self.skips < MAGIC_MEMO_VERIFY_INTERVAL {
            MemoCheck::Skip
        } else {
            MemoCheck::Verify
        }
    }

    pub(super) fn state_differs(&self, state: &MagicState) -> bool {
        *state != self.state
    }

    pub(super) fn store(
        &mut self,
        inputs: MagicPublishInputs,
        providers: &MenuProviders,
        state: &MagicState,
        memory: &CatalogueCategoryMemory,
    ) {
        self.inputs = Some(inputs);
        self.route_revision = providers.route_revision(MenuRoute::Magic);
        self.state = state.clone();
        self.memory_focus = memory.focus;
        self.memory_magic = memory.magic.clone();
        self.skips = 0;
    }
}

#[derive(Resource, Default, Clone, PartialEq)]
pub(in super::super) struct MagicState {
    pub(super) context: Option<CatalogueContext>,
    pub(super) order: Vec<u16>,
    /// The character whose spells `order` holds.
    pub(super) order_owner: Option<u32>,
    pub(super) sort: MagicSortState,
    pub(super) blue_magic_source: Option<(u64, u64)>,
}
impl MagicState {
    /// The character's Magic list order, shared with the Set Spells editor.
    pub(in super::super) fn retained_order(&self) -> &[u16] {
        &self.order
    }

    /// Drops the publication state. The spell order stays with its character:
    /// the reference still listed a learned spell last after a zone change
    /// (docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
    pub(super) fn reset(&mut self) {
        let order = std::mem::take(&mut self.order);
        let order_owner = self.order_owner;
        *self = Self {
            order,
            order_owner,
            ..Self::default()
        };
    }
}

#[derive(Default, Clone, PartialEq)]
pub(super) struct MagicSortState {
    pub(super) option: usize,
    pub(super) picked: Option<u16>,
    // Placement retains cached Cost; row changes and browse activation refresh it.
    pub(super) cost: Option<u16>,
    pub(super) cost_cursor: Option<(MenuPageId, usize)>,
    pub(super) previous_browse: bool,
    pub(super) suppress_actions: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum MagicSortPage {
    Options,
    Confirm,
    Source,
    Destination,
}
pub(in super::super) fn magic_sort_page(
    page: MenuPageId,
) -> Option<(MagicCategory, MagicSortPage)> {
    let kind = match page.0 >> 8 {
        1 => MagicSortPage::Options,
        2 => MagicSortPage::Confirm,
        3 => MagicSortPage::Source,
        4 => MagicSortPage::Destination,
        _ => return None,
    };
    MagicCategory::ALL
        .into_iter()
        .find(|category| category.page().0 == page.0 & 255)
        .map(|category| (category, kind))
}
pub(super) fn sort_page(category: MagicCategory, kind: MagicSortPage) -> MenuPageId {
    sort_page_of(category.page(), kind)
}
pub(super) fn sort_page_of(list_page: MenuPageId, kind: MagicSortPage) -> MenuPageId {
    let prefix = match kind {
        MagicSortPage::Options => 1,
        MagicSortPage::Confirm => 2,
        MagicSortPage::Source => 3,
        MagicSortPage::Destination => 4,
    };
    let shift = if group_of_page(list_page).is_some() {
        GROUP_SORT_SHIFT
    } else {
        8
    };
    MenuPageId((prefix << shift) | list_page.0)
}
/// Places a group list's sort kind above every group page number.
const GROUP_SORT_SHIFT: u32 = 24;
/// The ability list whose order takes Manual sort on `page`. Job Abil. and the lists its groups
/// open share the Job Abil. order; Mount has its own. They offer Manual only.
pub(super) fn manual_category(page: MenuPageId) -> Option<AbilityCategory> {
    if group_of_page(page).is_some() {
        return Some(AbilityCategory::Job);
    }
    [AbilityCategory::Job, AbilityCategory::Mount]
        .into_iter()
        .find(|category| category.page() == page)
}
pub(super) const ABILITY_SORT_KINDS: [MagicSortPage; 3] = [
    MagicSortPage::Options,
    MagicSortPage::Source,
    MagicSortPage::Destination,
];
/// The list a sort page sorts and the step it is, or None for other pages.
pub(super) fn ability_sort(page: MenuPageId) -> Option<(MenuPageId, MagicSortPage)> {
    let group = page.0 >> GROUP_SORT_SHIFT != 0;
    let (prefix, list) = if group {
        let list = page.0 & ((1 << GROUP_SORT_SHIFT) - 1);
        (page.0 >> GROUP_SORT_SHIFT, MenuPageId(list))
    } else {
        (page.0 >> 8, MenuPageId(page.0 & 255))
    };
    let kind = match prefix {
        1 => MagicSortPage::Options,
        3 => MagicSortPage::Source,
        4 => MagicSortPage::Destination,
        _ => return None,
    };
    let sortable = if group {
        group_of_page(list).is_some()
    } else {
        manual_category(list).is_some()
    };
    sortable.then_some((list, kind))
}
pub(super) fn ability_sort_page(page: MenuPageId) -> Option<MagicSortPage> {
    ability_sort(page).map(|(_, kind)| kind)
}
pub(super) fn ability_focus_page(page: MenuPageId) -> Option<MenuPageId> {
    match ability_sort(page) {
        Some((list, MagicSortPage::Source | MagicSortPage::Destination)) => Some(list),
        Some(_) => None,
        None if group_of_page(page).is_some() => Some(page),
        None => AbilityCategory::ALL
            .into_iter()
            .find(|category| category.page() == page)
            .map(|category| category.page()),
    }
}
/// The browse page whose row the page shares, or None for pages that keep their own cursor.
pub(in super::super) fn sort_focus_page(route: MenuRoute, page: MenuPageId) -> Option<MenuPageId> {
    match route {
        MenuRoute::Magic => magic_focus_page(page),
        MenuRoute::Abilities => ability_focus_page(page),
        _ => None,
    }
}
pub(in super::super) fn is_sort_page(route: MenuRoute, page: MenuPageId) -> bool {
    match route {
        MenuRoute::Magic => magic_sort_page(page).is_some(),
        MenuRoute::Abilities => ability_sort_page(page).is_some(),
        _ => false,
    }
}
/// What a key asks of the sort box on a Magic or Abilities page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum SortBoxKey {
    /// Back from a sort page.
    Cancel,
    /// Into the Options box.
    Open,
    /// The window key on an empty list, which does nothing.
    Ignored,
}

/// The sort box's reading of a press on `page`, whose list holds `rows` rows. The window key
/// leaves the Magic Options box as Cancel does
/// (docs/charts/input-gamepad-options-box.md).
pub(in super::super) fn sort_box_key(
    route: MenuRoute,
    page: MenuPageId,
    cancel: bool,
    window: bool,
    rows: usize,
) -> Option<SortBoxKey> {
    let is_sort = is_sort_page(route, page);
    let kind = match route {
        MenuRoute::Magic => magic_sort_page(page).map(|(_, kind)| kind),
        MenuRoute::Abilities => ability_sort_page(page),
        _ => None,
    };
    if (cancel && is_sort) || (window && kind == Some(MagicSortPage::Options)) {
        return Some(SortBoxKey::Cancel);
    }
    if !window || !sort_available(route, page) {
        return None;
    }
    if !is_sort && rows == 0 {
        return Some(SortBoxKey::Ignored);
    }
    Some(SortBoxKey::Open)
}

/// Whether the sort key acts on this kind of page. A group list also needs
/// `group_sort_published`.
pub(in super::super) fn sort_available(route: MenuRoute, page: MenuPageId) -> bool {
    match route {
        MenuRoute::Magic => true,
        MenuRoute::Abilities => {
            ability_focus_page(page).is_some_and(|list| manual_category(list).is_some())
        }
        _ => false,
    }
}
/// False for a group list without an Option box, as under Pet Command, so the
/// sort key stays free there.
pub(in super::super) fn group_sort_published(
    providers: Option<&MenuProviders>,
    route: MenuRoute,
    page: MenuPageId,
) -> bool {
    route != MenuRoute::Abilities
        || group_of_page(page).is_none()
        || providers.is_some_and(|providers| {
            providers
                .projection(route, sort_page_of(page, MagicSortPage::Options))
                .is_some()
        })
}
#[derive(Message, Clone, Copy)]
pub(in super::super) struct CatalogueSortNavigation {
    pub origin: kuluu_render::hud::menu_navigation::MenuProjectionKey,
    pub route: MenuRoute,
    /// The browse page whose cursor the sort pages share.
    pub list_page: MenuPageId,
    pub destination: kuluu_render::hud::menu_navigation::MenuProjectionKey,
    pub pop: usize,
    pub push: Option<MenuPageId>,
    /// The window key moved the focus, which has a sound of its own.
    pub window: bool,
    pub cursor: usize,
    pub sync_list: bool,
    pub list_cursor: usize,
}
#[derive(Resource, Default)]
pub(super) struct AbilityState {
    pub(super) context: Option<CatalogueContext>,
    pub(super) order: std::collections::BTreeMap<MenuPageId, Vec<u16>>,
    /// The ability picked in Manual sort; cleared on cancel and on placement.
    pub(super) picked: Option<u16>,
    pub(super) suppress_actions: bool,
    /// Group lists published last frame, so a group that left the list loses its page.
    pub(super) group_pages: Vec<MenuPageId>,
    pub(super) mount: MountUse,
}
/// The state of the last Mount request, which the server answers with a mounted
/// status or a refusal line.
#[derive(Default)]
pub(super) struct MountUse {
    /// The request awaiting its answer.
    pub(super) sent: Option<MountSent>,
    /// When the last refusal arrived. A repeat Enter shortly after is dropped.
    pub(super) refused_at: Option<std::time::Instant>,
}
pub(super) struct MountSent {
    pub(super) at: std::time::Instant,
    /// Chat lines the session had received when the request went out.
    pub(super) chat_seen: u64,
}
/// A repeat Mount request this soon after a refusal sends nothing: the
/// reference dropped it without a packet or a new line.
pub(super) const MOUNT_REFUSAL_REPEAT_WINDOW: std::time::Duration =
    std::time::Duration::from_secs(8);
/// How long a request waits for its answer before it is forgotten.
pub(super) const MOUNT_REPLY_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
/// The 0x037 status byte of a player on a mount.
pub(super) const STATUS_MOUNTED: u8 = 5;
/// The chat-log message type of the server's Mount refusal line.
pub(super) const MOUNT_REFUSAL_LOG_MODE: u8 = 123;
pub(super) fn current_context(
    snapshot: &SceneSnapshot,
    content_generation: u64,
    text_generation: u64,
    art: Option<CatalogueArtIdentity>,
) -> Option<CatalogueContext> {
    let art = art?;
    (snapshot.stage == Stage::InZone)
        .then_some(snapshot.self_char_id.filter(|id| *id != 0)?)
        .map(|self_id| CatalogueContext {
            self_id,
            zone_generation: snapshot.zone_generation,
            content_generation,
            text_generation,
            art,
        })
}
/// The monipulator's Magic keeps the legacy routing, not these catalogue lists.
pub(super) fn magic_filtered(snapshot: &SceneSnapshot) -> bool {
    snapshot.stage == Stage::InZone
        && snapshot.self_char_id.is_some_and(|id| id != 0)
        && (snapshot
            .received_self_login_form
            .is_some_and(|word| word != 0)
            || snapshot.received_clistatus_main_job == Some(MONSTROSITY_JOB))
}

/// Magic opens as soon as the zone-in login packet names an ordinary form. The
/// job report and the spell list arrive seconds later, and the reference keeps
/// Magic enabled from zone-in (docs/magic-abilities-availability-observations.json).
pub(super) fn magic_lists_publishable(snapshot: &SceneSnapshot) -> bool {
    snapshot.received_self_login_form == Some(0) && !magic_filtered(snapshot)
}

/// The spells the lists show, in display order: none until the list arrives.
pub(super) fn listed_spells<'a>(snapshot: &SceneSnapshot, order: &'a [u16]) -> &'a [u16] {
    if snapshot.spells_known_received {
        order
    } else {
        &[]
    }
}

pub(super) fn magic_help(category: MagicCategory) -> CatalogueCategoryHelp {
    match category {
        MagicCategory::White => CatalogueCategoryHelp::WhiteMagic,
        MagicCategory::Black => CatalogueCategoryHelp::BlackMagic,
        MagicCategory::Songs => CatalogueCategoryHelp::Songs,
        MagicCategory::Ninjutsu => CatalogueCategoryHelp::Ninjutsu,
        MagicCategory::Summoning => CatalogueCategoryHelp::Summoning,
        MagicCategory::Blue => CatalogueCategoryHelp::BlueMagic,
        MagicCategory::Geomancy => CatalogueCategoryHelp::Geomancy,
        MagicCategory::Trust => CatalogueCategoryHelp::Trust,
    }
}
pub(super) fn ability_help(category: AbilityCategory) -> CatalogueCategoryHelp {
    match category {
        AbilityCategory::Traits => CatalogueCategoryHelp::JobTraits,
        AbilityCategory::Job => CatalogueCategoryHelp::JobAbilities,
        AbilityCategory::Weapon => CatalogueCategoryHelp::WeaponSkills,
        AbilityCategory::Ranged => CatalogueCategoryHelp::RangedAttack,
        AbilityCategory::Mount => CatalogueCategoryHelp::Mount,
        AbilityCategory::Pet => CatalogueCategoryHelp::PetCommand,
    }
}
pub(super) fn presentation_ready(
    route: MenuRoute,
    presenter: Option<&CataloguePresentationAvailable>,
    cursor: Option<&CatalogueCursorReady>,
    anchor: Option<&CatalogueChatAnchor>,
    input: bool,
) -> bool {
    input
        && presenter.is_some_and(|p| match route {
            MenuRoute::Magic => p.magic,
            MenuRoute::Abilities => p.abilities,
            _ => false,
        })
        && cursor.is_some_and(|c| c.0)
        && anchor.is_some_and(|a| a.geometry.is_some())
}
pub(super) fn row(
    id: u64,
    label: impl Into<String>,
    help: impl Into<String>,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled: true,
        action,
    }
}
pub(super) fn selected_cursor(
    mode: Option<&InputMode>,
    route: MenuRoute,
    page: MenuPageId,
) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack
        .current()
        .filter(|level| level.kind == MenuKind::Provided { route, page })
        .map_or(0, |level| level.cursor)
}
pub(super) fn self_mp(snapshot: &SceneSnapshot) -> Option<u32> {
    snapshot
        .self_vitals_ready
        .then(|| {
            snapshot
                .party
                .iter()
                .find(|m| Some(m.id) == snapshot.self_char_id)
                .map(|m| m.mp)
        })
        .flatten()
}

/// Unsupported overflow remains unknown; no u16 clamping policy is inferred.
pub(in super::super) fn current_cost(
    base: u16,
    category: u8,
    flags: u8,
    effects: &[Option<u16>; 32],
) -> Option<u16> {
    let has = |id| effects.contains(&Some(id));
    if has(47) || has(229) {
        return Some(0);
    }
    let percent = |v: u32, p: u32| v.checked_mul(p).map(|v| v.div_ceil(100));
    let base = u32::from(base);
    let value = match category {
        1 | 2 => {
            let (primary, other, double, half, mask) = if category == 1 {
                ([358, 401], [359, 402], 366, 360, 1)
            } else {
                ([359, 402], [358, 401], 367, 361, 2)
            };
            if primary.into_iter().any(has) {
                let doubled = has(double) && flags & mask != 0;
                let value = if doubled { base.checked_mul(2)? } else { base };
                if has(half) {
                    percent(value, 50)?
                } else if !doubled {
                    percent(value, 90)?
                } else {
                    value
                }
            } else if has(377) {
                percent(base, 90)?
            } else if other.into_iter().any(has) {
                percent(base, 120)?
            } else {
                base
            }
        }
        99 if has(583) => percent(base, 150)?,
        _ => base,
    };
    u16::try_from(value).ok()
}
pub(in crate::view_native::text_input) fn spell_next(
    snapshot: &SceneSnapshot,
    id: u16,
) -> Option<u16> {
    let recasts = snapshot.spell_recasts.as_ref()?;
    if snapshot.stage != Stage::InZone
        || snapshot.self_char_id != Some(recasts.actor_id)
        || snapshot.zone_id != Some(recasts.zone_id)
    {
        return None;
    }
    recasts.state(id).next_seconds()
}

pub(super) fn spell_cost(
    snapshot: &SceneSnapshot,
    catalog: &OriginalSpellCatalog,
    id: u16,
) -> Option<u16> {
    let entry = catalog.entry(SpellId(id)).ok()?;
    current_cost(
        entry.base_mp_cost,
        entry.category as u8,
        entry.cost_restriction_flags,
        snapshot.received_self_status_effects.as_ref()?,
    )
}
/// Reconciles a retained ability order with the known ids in one pass:
/// ids no longer known leave and later entries close the gap, and newly
/// known ids join at the end in ascending id. A manual move survives.
pub(super) fn reconcile_order(order: &mut Vec<u16>, ids: &[u16]) {
    order.retain(|id| ids.contains(id));
    let mut fresh: Vec<u16> = ids
        .iter()
        .copied()
        .filter(|id| !order.contains(id))
        .collect();
    fresh.sort_unstable();
    fresh.dedup();
    order.extend(fresh);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContextSpellUnavailable {
    AbilityReceipt,
    Jobs,
    Supplementary,
    BlueMagicSelection,
    Metadata,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ContextMagicSelector {
    AllExceptTrust,
    Trust,
    Category(MagicCategory),
}
impl ContextMagicSelector {
    pub(super) fn includes_category(self, category: u8) -> bool {
        match self {
            Self::AllExceptTrust => category != 8,
            Self::Trust => category == 8,
            Self::Category(selected) => category == selected.discriminator(),
        }
    }
}

/// Whether the player has Blue Magic spell `id` set. `None` for a spell that
/// setting does not gate: another kind of spell, or a character without Blue Mage.
pub(super) fn blue_spell_set(
    snapshot: &SceneSnapshot,
    id: u16,
    jobs: kuluu_snapshot::CliStatusJobContext,
) -> Result<Option<bool>, ContextSpellUnavailable> {
    if !(512..=735).contains(&id) || (jobs.main_job != 16 && jobs.sub_job != 16) {
        return Ok(None);
    }
    let table = usize::from(jobs.main_job != 16);
    let source =
        current_blue_magic_source(snapshot).ok_or(ContextSpellUnavailable::BlueMagicSelection)?;
    let source_jobs = source
        .jobs
        .ok_or(ContextSpellUnavailable::BlueMagicSelection)?;
    if [source_jobs.main, source_jobs.sub][table] != 16 {
        return Err(ContextSpellUnavailable::BlueMagicSelection);
    }
    let relative = (id - 512) as u8;
    let mut matched = false;
    for slot in 0..20 {
        let selected = source
            .selected_index(table, slot)
            .ok_or(ContextSpellUnavailable::BlueMagicSelection)?;
        matched |= selected == relative;
    }
    Ok(Some(matched))
}

/// Blue Magic spells past the set table take no slot. The server admits them only
/// under Unbridled Learning (485) or Unbridled Wisdom (505) (server contract: LSB
/// `spell.cpp` and `data/status_effects.yaml`).
const UNBRIDLED_SPELLS: std::ops::RangeInclusive<u16> = 736..=767;
const UNBRIDLED_EFFECTS: [u16; 2] = [485, 505];

/// Whether the browse list draws spell `id` as unavailable to its Blue Mage: an
/// unset spell, or an Unbridled spell without its effect. An unknown selection
/// or effect list marks nothing.
pub(super) fn blue_spell_unavailable(
    snapshot: &SceneSnapshot,
    id: u16,
    jobs: kuluu_snapshot::CliStatusJobContext,
) -> bool {
    if UNBRIDLED_SPELLS.contains(&id) {
        return (jobs.main_job == 16 || jobs.sub_job == 16)
            && snapshot
                .received_self_status_effects
                .is_some_and(|effects| {
                    !UNBRIDLED_EFFECTS
                        .iter()
                        .any(|&effect| effects.contains(&Some(effect)))
                });
    }
    blue_spell_set(snapshot, id, jobs) == Ok(Some(false))
}

/// Context construction is separate from row styling and action admission.
pub(super) fn contextual_spell_included(
    snapshot: &SceneSnapshot,
    id: u16,
    metadata: &ffxi_dat::spell_info::SpellStatic,
    selector: ContextMagicSelector,
) -> Result<bool, ContextSpellUnavailable> {
    let category = metadata.magic_type as u8;
    if !selector.includes_category(category) {
        return Ok(false);
    }
    if !snapshot.ability_recasts_received {
        return Err(ContextSpellUnavailable::AbilityReceipt);
    }
    let jobs = snapshot
        .received_clistatus_jobs
        .ok_or(ContextSpellUnavailable::Jobs)?;
    let accepted = spell_permission::job_permits(
        metadata,
        jobs,
        snapshot.received_miscdata_job_operands.as_ref(),
    )
    .map_err(|unknown| match unknown {
        SpellPermissionUnknown::Jobs => ContextSpellUnavailable::Jobs,
        SpellPermissionUnknown::Supplementary => ContextSpellUnavailable::Supplementary,
    })?;
    if !accepted {
        return Ok(false);
    }
    if blue_spell_set(snapshot, id, jobs)? == Some(false) {
        return Ok(false);
    }
    if metadata.cost_restriction_flags & 8 != 0 && jobs.main_job != 20 {
        return Ok(false);
    }
    if metadata.cost_restriction_flags & 32 != 0 && jobs.main_job != 21 {
        return Ok(false);
    }
    Ok(true)
}

/// Missing Blue Magic sources omit only affected rows; wholly unavailable pages remain distinct from empty pages.
pub(super) fn contextual_spell_members<'a>(
    snapshot: &SceneSnapshot,
    spells: impl IntoIterator<
        Item = Result<(u16, &'a ffxi_dat::spell_info::SpellStatic), ContextSpellUnavailable>,
    >,
    selector: ContextMagicSelector,
) -> Result<Vec<(u16, &'a ffxi_dat::spell_info::SpellStatic)>, ContextSpellUnavailable> {
    let mut members = Vec::new();
    let mut blue_magic_unavailable = false;
    for spell in spells {
        let (id, metadata) = spell?;
        match contextual_spell_included(snapshot, id, metadata, selector) {
            Ok(true) => members.push((id, metadata)),
            Ok(false) => {}
            Err(ContextSpellUnavailable::BlueMagicSelection) => blue_magic_unavailable = true,
            Err(error) => return Err(error),
        }
    }
    if members.is_empty() && blue_magic_unavailable {
        return Err(ContextSpellUnavailable::BlueMagicSelection);
    }
    Ok(members)
}

pub(super) fn is_contextual_magic_page(page: MenuPageId) -> bool {
    page == kuluu_render::hud::world_commands::MAGIC_ALL
        || page == kuluu_render::hud::world_commands::MAGIC_TRUST
        || MagicCategory::ALL.into_iter().any(|category| {
            page == kuluu_render::hud::world_commands::magic_category_page(category)
        })
}

/// Resources and views that Magic publication reads but does not own.
#[derive(SystemParam)]
pub(super) struct MagicReads<'w, 's> {
    pub(super) scene: Option<Res<'w, SceneState>>,
    pub(super) catalog: Option<Res<'w, OriginalSpellCatalog>>,
    pub(super) catalogue_text: Option<Res<'w, OriginalCatalogueText>>,
    pub(super) presenter: Option<Res<'w, CataloguePresentationAvailable>>,
    pub(super) cursor: Option<Res<'w, CatalogueCursorReady>>,
    pub(super) anchor: Option<Res<'w, CatalogueChatAnchor>>,
    pub(super) input: Option<Res<'w, ProviderMenuInputAvailable>>,
    pub(super) mode: Option<Res<'w, InputMode>>,
    pub(super) bindings: Option<Res<'w, Bindings>>,
    pub(super) art: CatalogueArtAccess<'w, 's>,
    pub(super) world_surface: WorldCommandsSurface<'w>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CommandRowNamespaces {
    pub(super) text: CommandOrdinal,
    pub(super) metadata: CatalogueCommandMetadataId,
}
pub(super) fn command_row_namespaces(
    category: AbilityCategory,
    raw: u16,
) -> Option<CommandRowNamespaces> {
    let full = match category {
        AbilityCategory::Weapon if raw < 512 => raw,
        AbilityCategory::Job if raw < 512 => 512 + raw,
        AbilityCategory::Pet if raw < 512 => 1024 + raw,
        AbilityCategory::Traits if raw < 256 => 1536 + raw,
        _ => return None,
    };
    Some(CommandRowNamespaces {
        text: CommandOrdinal(full),
        metadata: CatalogueCommandMetadataId(full),
    })
}

/// The command kind the install records for a pet command.
pub(super) const KIND_PET_COMMAND: u8 = 2;
/// Command ordinals 512 to 1023 are job abilities and 1024 and up are pet
/// abilities, as in `command_row_namespaces`.
pub(super) const JOB_ORDINAL_BASE: u16 = 512;
pub(super) const PET_ORDINAL_BASE: u16 = 1024;

/// Whether a job ability's command record is a pet command, such as Fight,
/// Assault, Deploy or Dismiss. Pet Command owns those.
fn is_pet_command(job_id: u16, kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>) -> bool {
    job_id < PET_ORDINAL_BASE - JOB_ORDINAL_BASE
        && matches!(
            kinds(JOB_ORDINAL_BASE + job_id),
            Some((KIND_PET_COMMAND, _))
        )
}

/// The job abilities Job Abil. lists: all but the pet commands. The reference
/// listed none of BST75's in Job Abil.
/// (docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json).
/// The same record kind decides it for the other pet jobs, which were not
/// observed. A record without metadata stays, so the list build reports it.
pub(super) fn job_list_ids(
    job_known: &[u16],
    kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>,
) -> Vec<u16> {
    job_known
        .iter()
        .copied()
        .filter(|&id| !is_pet_command(id, &kinds))
        .collect()
}

/// The ordinals the retained Pet Command list holds, pet out or not: the job
/// abilities the player has whose command kind is a pet command, then the
/// pet's own abilities. The reference reconciles the whole known set before its
/// pet check, so Spur and Run Wild keep their place ahead of the commands a
/// charm adds
/// (docs/pet-command-row-order-static-read-implement-0e8f-w72-20261224.json).
pub(super) fn pet_command_ordinals(
    job_known: &[u16],
    pet_known: &[u16],
    kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>,
) -> Vec<u16> {
    let mut commands: Vec<u16> = job_known
        .iter()
        .copied()
        .filter(|&id| is_pet_command(id, &kinds))
        .map(|id| JOB_ORDINAL_BASE + id)
        .collect();
    commands.sort_unstable();
    commands.dedup();
    commands.extend(
        pet_known
            .iter()
            .filter_map(|bit| bit.checked_add(PET_ORDINAL_BASE)),
    );
    commands
}

/// The retained ordinals the Pet Command page draws, in list order. Without a
/// pet there are none. A pet-command group such as Blood Pact: Rage is listed
/// only when the pet has an ability of the kind it groups. The reference listed
/// Rage and Ward for Carbuncle (ref-sh63) and no Ready for a charmed pet
/// (docs/mount-petcommand-observation-implement-0013-w32-20261212.json).
pub(super) fn drawn_pet_ordinals(
    retained: Vec<u16>,
    has_pet: bool,
    kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>,
) -> Vec<u16> {
    if !has_pet {
        return Vec::new();
    }
    let member_kinds: Vec<u8> = retained
        .iter()
        .filter(|&&ordinal| ordinal >= PET_ORDINAL_BASE)
        .filter_map(|&ordinal| kinds(ordinal).map(|(kind, _)| kind))
        .collect();
    retained
        .into_iter()
        .filter(|&ordinal| match kinds(ordinal) {
            Some((KIND_PET_COMMAND, Some(member))) => member_kinds.contains(&member),
            _ => true,
        })
        .collect()
}

/// The namespace category and raw ability id a command ordinal stands for:
/// a job ability below 1024, a pet ability from 1024.
pub(super) fn pet_ordinal_origin(ordinal: u16) -> (AbilityCategory, u16) {
    if ordinal < PET_ORDINAL_BASE {
        (
            AbilityCategory::Job,
            ordinal.saturating_sub(JOB_ORDINAL_BASE),
        )
    } else {
        (AbilityCategory::Pet, ordinal - PET_ORDINAL_BASE)
    }
}

/// The ability id a Pet Command row sends for its command ordinal. A job
/// ability sends its own id and a pet ability 512 plus its bit, as `/pet`
/// does (docs/action-shorthand-observations.json).
pub(super) fn pet_ordinal_action(ordinal: u16) -> MenuRowAction {
    MenuRowAction::Domain(MenuActionId(u64::from(
        ordinal.saturating_sub(JOB_ORDINAL_BASE),
    )))
}

/// The Mount list rows, one per owned mount in mount number order. A mount
/// the install has no name or help line for gets no row. The row carries the
/// mount number as its action. `icon` gives each mount's icon frame; a row
/// without one gets no icon.
///
/// The frame is in Magico2w: the reference drew the yellow and red paws that
/// Magico2w holds at frames 86 and 87, while Magiconw holds spell art there
/// (docs/mount-petcommand-observation-implement-0013-w32-20261212.json,
/// `row_icons_identified`). The reference was observed with the alternate
/// icon option only, so the primary selector stays absent and the row keeps
/// its alternate icon under Icon Type 1 until that case is observed.
pub(super) fn mount_rows<'a>(
    text: impl Fn(u8) -> Option<(&'a str, &'a str)>,
    icon: impl Fn(u8) -> Option<u16>,
    owned: &[u8],
) -> CategoryRows {
    let (mut rows, mut icons) = (Vec::new(), std::collections::BTreeMap::new());
    for &mount_id in owned {
        let Some((name, help)) = text(mount_id) else {
            continue;
        };
        let entry_row = row(
            u64::from(mount_id),
            name,
            help,
            MenuRowAction::Domain(MenuActionId(u64::from(mount_id))),
        );
        let base = ffxi_dat::catalogue_icons::MAGICO2W_SELECTOR_BASE;
        if let Some(alternate) = icon(mount_id).and_then(|frame| base.checked_add(frame)) {
            let selectors = ffxi_dat::catalogue_icons::CatalogueIconSelectors {
                primary: ffxi_dat::catalogue_icons::NO_PRIMARY_SELECTOR,
                alternate,
            };
            icons.insert(entry_row.id, selectors);
        }
        rows.push(entry_row);
    }
    CategoryRows {
        rows,
        icons,
        groups: Vec::new(),
    }
}

pub(super) struct CategoryRows {
    pub(super) rows: Vec<MenuProviderRow>,
    pub(super) icons:
        std::collections::BTreeMap<MenuRowId, ffxi_dat::catalogue_icons::CatalogueIconSelectors>,
    pub(super) groups: Vec<(u16, Vec<u16>)>,
}

/// The rows of one ability list, their icon selectors, and the groups among
/// them with their members. Job Abil. and Pet Command have groups. A group's
/// members are command ordinals. None until every row has text and metadata.
pub(super) fn category_rows(
    text: &OriginalCommandText,
    art: &CatalogueArtAccess,
    category: AbilityCategory,
    ids: &[u16],
) -> Option<CategoryRows> {
    let tree: Vec<AbilityRow> = match category {
        AbilityCategory::Job => build_rows(ids, JOB_ABILITY_KIND, |id| {
            art.command_kinds(command_row_namespaces(category, id)?.metadata)
        })?
        .into_iter()
        .map(|entry| match entry {
            AbilityRow::Group { ability, members } => AbilityRow::Group {
                ability,
                members: members.iter().map(|id| JOB_ORDINAL_BASE + id).collect(),
            },
            action => action,
        })
        .collect(),
        AbilityCategory::Pet => build_rows(ids, KIND_PET_COMMAND, |ordinal| {
            art.command_kinds(CatalogueCommandMetadataId(ordinal))
        })?
        .into_iter()
        .map(|entry| match entry {
            AbilityRow::Group { ability, members } => AbilityRow::Group {
                ability: ability - JOB_ORDINAL_BASE,
                members,
            },
            action => action,
        })
        .collect(),
        _ => ids.iter().map(|&id| AbilityRow::Action(id)).collect(),
    };
    let (mut rows, mut icons, mut groups) =
        (Vec::new(), std::collections::BTreeMap::new(), Vec::new());
    for entry in &tree {
        // A Pet Command row is a job ability or a pet ability, told apart by ordinal.
        if let (AbilityCategory::Pet, AbilityRow::Action(ordinal)) = (category, entry) {
            let (origin, raw) = pet_ordinal_origin(*ordinal);
            let (entry_row, selectors) =
                ability_row(text, art, origin, raw, pet_ordinal_action(*ordinal))?;
            icons.insert(entry_row.id, selectors);
            rows.push(entry_row);
            continue;
        }
        let (id, action) = match entry {
            AbilityRow::Action(id) => (*id, MenuRowAction::Domain(MenuActionId(u64::from(*id)))),
            AbilityRow::Group { ability, members } => {
                groups.push((*ability, members.clone()));
                (*ability, MenuRowAction::OpenPage(group_page(*ability)))
            }
        };
        // Group rows are job abilities in both lists.
        let origin = if matches!(entry, AbilityRow::Group { .. }) {
            AbilityCategory::Job
        } else {
            category
        };
        let (entry_row, selectors) = ability_row(text, art, origin, id, action)?;
        icons.insert(entry_row.id, selectors);
        rows.push(entry_row);
    }
    Some(CategoryRows {
        rows,
        icons,
        groups,
    })
}

/// The list a group row opens: its members, given as command ordinals, as
/// rows on the model of the list that holds the group. None until every
/// member has text and metadata.
pub(super) fn group_child_page(
    snapshot: &SceneSnapshot,
    text: &OriginalCommandText,
    art: &CatalogueArtAccess,
    members: &[u16],
    parent: &CataloguePage,
    cursor: usize,
    now: u32,
) -> Option<(Vec<MenuProviderRow>, CataloguePage)> {
    let built: Vec<_> = members
        .iter()
        .map(|&ordinal| {
            let (origin, raw) = pet_ordinal_origin(ordinal);
            ability_row(text, art, origin, raw, pet_ordinal_action(ordinal))
        })
        .collect::<Option<_>>()?;
    let icons = built
        .iter()
        .map(|(entry_row, selectors)| (entry_row.id, *selectors))
        .collect();
    let rows: Vec<MenuProviderRow> = built.into_iter().map(|(entry_row, _)| entry_row).collect();
    let model = CataloguePage {
        dim: refusals::dim_ability_rows(snapshot, &rows, AbilityCategory::Job, false, art, now),
        icons: Some(icons),
        counters: recast_counters(snapshot, rows.get(cursor), now),
        ..parent.clone()
    };
    Some((rows, model))
}

/// The list row of one ability and its icon selectors, or None until its
/// text and metadata are available.
pub(super) fn ability_row(
    text: &OriginalCommandText,
    art: &CatalogueArtAccess,
    category: AbilityCategory,
    id: u16,
    action: MenuRowAction,
) -> Option<(
    MenuProviderRow,
    ffxi_dat::catalogue_icons::CatalogueIconSelectors,
)> {
    let namespaces = command_row_namespaces(category, id)?;
    let entry = text.entry(namespaces.text).ok()?;
    let selectors = art.command_selectors(namespaces.metadata)?;
    Some((
        row(u64::from(namespaces.text.0), entry.name, entry.help, action),
        selectors,
    ))
}

pub(super) fn qualified_sort_binding(bindings: &Bindings) -> bool {
    bindings.matches_keycode(Action::SelectActiveWindow, KeyCode::NumpadAdd)
}

/// Context the Job Abil. sort reads to validate its input against the published page.
#[derive(SystemParam)]
pub(super) struct AbilitySortContext<'w, 's> {
    pub(super) scene: Option<Res<'w, SceneState>>,
    pub(super) text: Option<Res<'w, OriginalCommandText>>,
    pub(super) catalogue_text: Option<Res<'w, OriginalCatalogueText>>,
    pub(super) mode: Option<Res<'w, InputMode>>,
    pub(super) art: CatalogueArtAccess<'w, 's>,
}

#[cfg(test)]
mod pet_command_tests {
    use super::*;

    // Kind 2 as the November install records it: Fight 69, Release 90, Dismiss 87,
    // Deploy 138 and Ready 251. Full Circle 345 and Call Wyvern 61 are kind 1.
    fn kinds(ordinal: u16) -> Option<(u8, Option<u8>)> {
        Some(match ordinal - JOB_ORDINAL_BASE {
            69 | 87 | 90 | 138 => (KIND_PET_COMMAND, None),
            251 => (KIND_PET_COMMAND, Some(18)),
            _ => (1, None),
        })
    }

    #[test]
    fn job_abil_and_pet_command_split_the_job_abilities_by_record_kind() {
        let known = [61, 69, 87, 90, 138, 251, 345];
        assert_eq!(job_list_ids(&known, kinds), [61, 345]);
        assert_eq!(
            pet_command_ordinals(&known, &[], kinds),
            [69, 87, 90, 138, 251].map(|id| JOB_ORDINAL_BASE + id)
        );
    }
}

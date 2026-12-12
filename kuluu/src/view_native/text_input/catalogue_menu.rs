//! Ordinary root catalogues preserve shared navigation and the existing action sender.

use super::ability_groups::{
    build_rows, group_of_page, group_page, recast_counters, recast_dim, row_ability,
    unavailable_secs, AbilityRow,
};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::*;
use crate::view_native::AppPhase;
use bevy::ecs::change_detection::Tick;
use ffxi_dat::command_text::CommandOrdinal;
use ffxi_dat::spell_catalog::SpellId;
use kuluu_render::catalogue_text::{
    CatalogueCategoryHelp, CatalogueHeaderLiteral, OriginalCatalogueText,
};
use kuluu_render::command_text::OriginalCommandText;
use kuluu_render::hud::catalogue_layout::CatalogueChatAnchor;
use kuluu_render::hud::catalogue_menu::{
    AbilityCategory, CatalogueArtAccess, CatalogueArtIdentity, CatalogueCommandMetadataId,
    CatalogueCounter, CatalogueCursorReady, CatalogueModels, CatalogueOptions, CataloguePage,
    CataloguePageContext, CataloguePhase, CataloguePresentationAvailable, CatalogueSortRequested,
    CatalogueSortView, MagicCategory,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuRowSelection,
    MenuSurface, MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::world_commands::WorldCommandsSurface;
use kuluu_render::spell_catalog::OriginalSpellCatalog;
use kuluu_snapshot::{SceneSnapshot, Stage};

const MAGIC: MenuProviderId = MenuProviderId("native-root-magic");
const ABILITIES: MenuProviderId = MenuProviderId("native-root-abilities");
const RANGED: u64 = u64::MAX;
/// The line and chat-log message type the reference shows for Enter on an
/// ability that is on its recast.
const ABILITY_RECAST_REFUSAL: &str = "You must wait longer to use that ability.";
const ABILITY_RECAST_LOG_MODE: u8 = 122;

pub struct MagicMenuPlugin;
pub struct AbilityMenuPlugin;
#[derive(Resource, Default)]
pub(super) struct CatalogueCategoryMemory {
    pub abilities: usize,
    pub focus: Option<MenuRowSelection>,
    /// Child-page focus stores row identity; projection generations remain event-validation tokens.
    pub magic: std::collections::BTreeMap<MenuPageId, MenuRowId>,
    /// The row each ability list was left on. The reference reopened the Job
    /// Abil. list on the ability just used.
    pub ability_rows: std::collections::BTreeMap<MenuPageId, MenuRowId>,
}
impl CatalogueCategoryMemory {
    fn clear_magic(&mut self) {
        self.magic.clear();
        if self
            .focus
            .is_some_and(|focus| focus.projection.route == MenuRoute::Magic)
        {
            self.focus = None;
        }
    }
    fn clear_abilities(&mut self) {
        self.abilities = 0;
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
struct CatalogueContext {
    self_id: u32,
    zone_generation: u64,
    content_generation: u64,
    text_generation: u64,
    art: CatalogueArtIdentity,
}
/// Every [`MagicReads`] fact that Magic publication uses, captured by value.
///
/// Values, not change ticks, key resources that other systems rewrite every frame:
/// `SceneState`, `InputMode`, and the chat anchor. Keep this list in step with the
/// reads of `publish_magic_pages` and its helpers; a verification run reports misses.
#[derive(Clone, PartialEq)]
struct MagicPublishInputs {
    snapshot: Option<MagicSnapshotInputs>,
    catalog: Option<(u64, Tick)>,
    catalogue_text: Option<(u64, Tick)>,
    presenter: Option<bool>,
    cursor: Option<bool>,
    anchor: Option<Option<Vec2>>,
    input: bool,
    mode: MagicModeInputs,
    bindings: Option<Tick>,
    art: kuluu_render::hud::catalogue_menu::CatalogueArtPublicationKey,
    world_surface: bool,
}

#[derive(Clone, PartialEq)]
struct MagicSnapshotInputs {
    stage: Stage,
    self_char_id: Option<u32>,
    zone_id: Option<u16>,
    zone_generation: u64,
    received_self_login_form: Option<u16>,
    received_clistatus_main_job: Option<u8>,
    received_clistatus_jobs: Option<kuluu_snapshot::CliStatusJobContext>,
    received_miscdata_job_operands: Option<[u16; 24]>,
    spells_known_received: bool,
    spells_known: Vec<u16>,
    spell_recasts: Option<kuluu_snapshot::SpellRecastSnapshot>,
    received_self_status_effects: Option<[Option<u16>; 32]>,
    self_mp: Option<u32>,
    ability_recasts_received: bool,
    self_blue_magic_sources: Option<kuluu_snapshot::SelfBlueMagicSources>,
}

/// The menu-stack facts the Magic pages read: the current level and every Magic level's cursor.
#[derive(Clone, PartialEq, Default)]
struct MagicModeInputs {
    menu: bool,
    current: Option<(MenuKind, usize)>,
    magic_levels: Vec<(MenuPageId, usize)>,
}

impl MagicPublishInputs {
    fn capture(reads: &MagicReads) -> Self {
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

enum MemoCheck {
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
pub(super) struct MagicPublishMemo {
    inputs: Option<MagicPublishInputs>,
    route_revision: u64,
    state: MagicState,
    memory_focus: Option<MenuRowSelection>,
    memory_magic: std::collections::BTreeMap<MenuPageId, MenuRowId>,
    skips: u32,
}

/// Every Nth consecutive skip publishes anyway and reports any change, bounding a
/// missed input to this many frames.
const MAGIC_MEMO_VERIFY_INTERVAL: u32 = 30;

impl MagicPublishMemo {
    fn check(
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

    fn state_differs(&self, state: &MagicState) -> bool {
        *state != self.state
    }

    fn store(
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
struct MagicState {
    context: Option<CatalogueContext>,
    order: Vec<u16>,
    sort: MagicSortState,
    blue_magic_source: Option<(u64, u64)>,
}
#[derive(Default, Clone, PartialEq)]
struct MagicSortState {
    option: usize,
    picked: Option<u16>,
    // Placement retains cached Cost; row changes and browse activation refresh it.
    cost: Option<u16>,
    cost_cursor: Option<(MenuPageId, usize)>,
    previous_browse: bool,
    suppress_actions: bool,
}
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct CatalogueSortNavigationSet;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MagicSortPage {
    Options,
    Confirm,
    Source,
    Destination,
}
pub(super) fn magic_sort_page(page: MenuPageId) -> Option<(MagicCategory, MagicSortPage)> {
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
fn sort_page(category: MagicCategory, kind: MagicSortPage) -> MenuPageId {
    sort_page_of(category.page(), kind)
}
fn sort_page_of(list_page: MenuPageId, kind: MagicSortPage) -> MenuPageId {
    let prefix = match kind {
        MagicSortPage::Options => 1,
        MagicSortPage::Confirm => 2,
        MagicSortPage::Source => 3,
        MagicSortPage::Destination => 4,
    };
    MenuPageId((prefix << 8) | list_page.0)
}
/// Job Abil. is the only ability list the reference sorts. It offers Manual only.
const ABILITY_SORT_LIST: AbilityCategory = AbilityCategory::Job;
const ABILITY_SORT_KINDS: [MagicSortPage; 3] = [
    MagicSortPage::Options,
    MagicSortPage::Source,
    MagicSortPage::Destination,
];
fn ability_sort_page(page: MenuPageId) -> Option<MagicSortPage> {
    let kind = match page.0 >> 8 {
        1 => MagicSortPage::Options,
        3 => MagicSortPage::Source,
        4 => MagicSortPage::Destination,
        _ => return None,
    };
    (page.0 & 255 == ABILITY_SORT_LIST.page().0).then_some(kind)
}
fn ability_focus_page(page: MenuPageId) -> Option<MenuPageId> {
    match ability_sort_page(page) {
        Some(MagicSortPage::Source | MagicSortPage::Destination) => Some(ABILITY_SORT_LIST.page()),
        Some(_) => None,
        None => AbilityCategory::ALL
            .into_iter()
            .find(|category| category.page() == page)
            .map(|category| category.page()),
    }
}
/// The browse page whose row the page shares, or None for pages that keep their own cursor.
pub(super) fn sort_focus_page(route: MenuRoute, page: MenuPageId) -> Option<MenuPageId> {
    match route {
        MenuRoute::Magic => magic_focus_page(page),
        MenuRoute::Abilities => ability_focus_page(page),
        _ => None,
    }
}
pub(super) fn is_sort_page(route: MenuRoute, page: MenuPageId) -> bool {
    match route {
        MenuRoute::Magic => magic_sort_page(page).is_some(),
        MenuRoute::Abilities => ability_sort_page(page).is_some(),
        _ => false,
    }
}
/// Whether the sort key acts on this page.
pub(super) fn sort_available(route: MenuRoute, page: MenuPageId) -> bool {
    match route {
        MenuRoute::Magic => true,
        MenuRoute::Abilities => ability_focus_page(page) == Some(ABILITY_SORT_LIST.page()),
        _ => false,
    }
}
#[derive(Message, Clone, Copy)]
pub(super) struct CatalogueSortNavigation {
    pub origin: kuluu_render::hud::menu_navigation::MenuProjectionKey,
    pub route: MenuRoute,
    /// The browse page whose cursor the sort pages share.
    pub list_page: MenuPageId,
    pub destination: kuluu_render::hud::menu_navigation::MenuProjectionKey,
    pub pop: usize,
    pub push: Option<MenuPageId>,
    pub cursor: usize,
    pub sync_list: bool,
    pub list_cursor: usize,
}
#[derive(Resource, Default)]
struct AbilityState {
    context: Option<CatalogueContext>,
    order: std::collections::BTreeMap<MenuPageId, Vec<u16>>,
    /// The ability picked in Manual sort; cleared on cancel and on placement.
    picked: Option<u16>,
    suppress_actions: bool,
    /// Group lists published last frame, so a group that left the list loses its page.
    group_pages: Vec<MenuPageId>,
    mount: MountUse,
}
/// The state of the last Mount request, which the server answers with a mounted
/// status or a refusal line.
#[derive(Default)]
struct MountUse {
    /// The request awaiting its answer.
    sent: Option<MountSent>,
    /// When the last refusal arrived. A repeat Enter shortly after is dropped.
    refused_at: Option<std::time::Instant>,
}
struct MountSent {
    at: std::time::Instant,
    /// Chat lines the session had received when the request went out.
    chat_seen: u64,
}
/// A repeat Mount request this soon after a refusal sends nothing: the
/// reference dropped it without a packet or a new line.
const MOUNT_REFUSAL_REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_secs(8);
/// How long a request waits for its answer before it is forgotten.
const MOUNT_REPLY_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
/// The 0x037 status byte of a player on a mount.
const STATUS_MOUNTED: u8 = 5;
/// The chat-log message type of the server's Mount refusal line.
const MOUNT_REFUSAL_LOG_MODE: u8 = 123;
/// Applies sort page transitions for every catalogue list. Magic and Abilities share one instance.
fn add_sort_navigation(app: &mut App) {
    app.add_message::<CatalogueSortNavigation>();
    if app.is_plugin_added::<SortNavigationPlugin>() {
        return;
    }
    app.add_plugins(SortNavigationPlugin);
}
struct SortNavigationPlugin;
impl Plugin for SortNavigationPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            CatalogueSortNavigationSet
                .after(NativeProviderMenuSet::Effects)
                .before(NativeProviderMenuSet::Settle),
        )
        .add_systems(
            Update,
            super::provider_menu::apply_sort_navigation
                .in_set(CatalogueSortNavigationSet)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}
impl Plugin for MagicMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<CatalogueModels>()
            .init_resource::<MagicState>()
            .init_resource::<MagicPublishMemo>()
            .init_resource::<CatalogueCategoryMemory>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CatalogueSortRequested>();
        add_sort_navigation(app);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Magic, MAGIC)
            .expect("Magic requires one route owner");
        app.add_systems(
            Update,
            publish_magic
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            (magic_sort_actions, magic_actions)
                .chain()
                .in_set(NativeProviderMenuSet::Effects)
                .after(super::world_commands::WorldCommandsSet::Effects)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            publish_magic
                .in_set(CatalogueSortNavigationSet)
                .after(super::provider_menu::apply_sort_navigation)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), clear_magic);
        super::blue_spells_menu::build(app);
    }
}
impl Plugin for AbilityMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<CatalogueModels>()
            .init_resource::<AbilityState>()
            .init_resource::<CatalogueCategoryMemory>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CatalogueSortRequested>();
        add_sort_navigation(app);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Abilities, ABILITIES)
            .expect("Abilities requires one route owner");
        // The battle-only refusal writes command feedback; the message type
        // must exist even when the feedback presenter is omitted.
        app.add_message::<crate::view_native::command_feedback::CommandFeedbackEmitted>();
        app.add_systems(
            Update,
            publish_abilities
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            (ability_sort_actions, ability_actions, mount_outcome)
                .chain()
                .in_set(NativeProviderMenuSet::Effects)
                .after(super::world_commands::WorldCommandsSet::Effects)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            publish_abilities
                .in_set(CatalogueSortNavigationSet)
                .after(super::provider_menu::apply_sort_navigation)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), clear_abilities);
    }
}
fn clear_magic(
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<MagicState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
    mut memo: ResMut<MagicPublishMemo>,
) {
    *memo = MagicPublishMemo::default();
    memory.focus = None;
    memory.clear_magic();
    providers.clear_route(MenuRoute::Magic);
    models.magic.clear();
    *state = MagicState::default();
}
fn clear_abilities(
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<AbilityState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
) {
    providers.clear_route(MenuRoute::Abilities);
    models.abilities.clear();
    *state = AbilityState::default();
    memory.clear_abilities();
}
fn current_context(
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
fn magic_help(category: MagicCategory) -> CatalogueCategoryHelp {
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
fn ability_help(category: AbilityCategory) -> CatalogueCategoryHelp {
    match category {
        AbilityCategory::Traits => CatalogueCategoryHelp::JobTraits,
        AbilityCategory::Job => CatalogueCategoryHelp::JobAbilities,
        AbilityCategory::Weapon => CatalogueCategoryHelp::WeaponSkills,
        AbilityCategory::Ranged => CatalogueCategoryHelp::RangedAttack,
        AbilityCategory::Mount => CatalogueCategoryHelp::Mount,
        AbilityCategory::Pet => CatalogueCategoryHelp::PetCommand,
    }
}
fn presentation_ready(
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
fn publish_page(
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
fn publish_page_on(
    providers: &mut MenuProviders,
    route: MenuRoute,
    owner: MenuProviderId,
    page: MenuPageId,
    title: &str,
    rows: Vec<MenuProviderRow>,
    art_surface: bool,
) {
    providers
        .publish_presented(
            route,
            owner,
            page,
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
            },
        )
        .expect("one catalogue owner and unique row identities");
}
fn row(
    id: u64,
    label: impl Into<String>,
    help: impl Into<String>,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled: true,
        action,
    }
}
fn selected_cursor(mode: Option<&InputMode>, route: MenuRoute, page: MenuPageId) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack
        .current()
        .filter(|level| level.kind == MenuKind::Provided { route, page })
        .map_or(0, |level| level.cursor)
}
fn self_mp(snapshot: &SceneSnapshot) -> Option<u32> {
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
pub(super) fn current_cost(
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
fn spell_next(snapshot: &SceneSnapshot, id: u16) -> Option<u16> {
    let recasts = snapshot.spell_recasts.as_ref()?;
    if snapshot.stage != Stage::InZone
        || snapshot.self_char_id != Some(recasts.actor_id)
        || snapshot.zone_id != Some(recasts.zone_id)
    {
        return None;
    }
    recasts.state(id).next_seconds()
}

fn spell_cost(snapshot: &SceneSnapshot, catalog: &OriginalSpellCatalog, id: u16) -> Option<u16> {
    let entry = catalog.entry(SpellId(id)).ok()?;
    current_cost(
        entry.base_mp_cost,
        entry.category as u8,
        entry.cost_restriction_flags,
        snapshot.received_self_status_effects.as_ref()?,
    )
}
fn reconcile_order(order: &mut Vec<u16>, ids: &[u16]) {
    order.retain(|id| ids.contains(id));
    for id in ids {
        if !order.contains(id) {
            order.push(*id);
        }
    }
}

/// Keeps a session order of ability ids and files each newly known id by
/// ability id: after the nearest lower id already listed, or first. A
/// manual move survives, and a late-learned row lands where a fresh build
/// of the list would put it.
fn reconcile_id_order(order: &mut Vec<u16>, ids: &[u16]) {
    order.retain(|id| ids.contains(id));
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    for (at, id) in sorted.iter().enumerate() {
        if order.contains(id) {
            continue;
        }
        let after = sorted[..at]
            .iter()
            .rev()
            .find_map(|lower| order.iter().position(|listed| listed == lower));
        order.insert(after.map_or(0, |index| index + 1), *id);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContextSpellUnavailable {
    AbilityReceipt,
    Jobs,
    Supplementary,
    BlueMagicSelection,
    Metadata,
}

#[derive(Clone, Copy, Debug)]
enum ContextMagicSelector {
    AllExceptTrust,
    Trust,
    Category(MagicCategory),
}
impl ContextMagicSelector {
    fn includes_category(self, category: u8) -> bool {
        match self {
            Self::AllExceptTrust => category != 8,
            Self::Trust => category == 8,
            Self::Category(selected) => category == selected.discriminator(),
        }
    }
}

/// Context construction is separate from row styling and action admission.
fn contextual_spell_included(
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
    let required = |job| {
        metadata
            .required_level_for_job(job)
            .ok_or(ContextSpellUnavailable::Jobs)
    };
    let main_required = required(jobs.main_job)?;
    let accepted = if metadata.job_permission_mask & (1u32 << jobs.main_job) != 0 {
        if jobs.main_level < 99 {
            false
        } else {
            let operand = snapshot
                .received_miscdata_job_operands
                .as_ref()
                .and_then(|words| words.get(usize::from(jobs.main_job)))
                .copied()
                .ok_or(ContextSpellUnavailable::Supplementary)?;
            main_required <= operand
        }
    } else {
        main_required <= u16::from(jobs.main_level)
            || required(jobs.sub_job)? <= u16::from(jobs.sub_level)
    };
    if !accepted {
        return Ok(false);
    }
    if (512..=735).contains(&id) && (jobs.main_job == 16 || jobs.sub_job == 16) {
        let table = usize::from(jobs.main_job != 16);
        let source = current_blue_magic_source(snapshot)
            .ok_or(ContextSpellUnavailable::BlueMagicSelection)?;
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
        if !matched {
            return Ok(false);
        }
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
fn contextual_spell_members<'a>(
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

fn is_contextual_magic_page(page: MenuPageId) -> bool {
    page == kuluu_render::hud::world_commands::MAGIC_ALL
        || page == kuluu_render::hud::world_commands::MAGIC_TRUST
        || MagicCategory::ALL.into_iter().any(|category| {
            page == kuluu_render::hud::world_commands::magic_category_page(category)
        })
}

fn current_blue_magic_source(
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

fn blue_magic_source_revision(snapshot: &SceneSnapshot) -> Option<(u64, u64)> {
    current_blue_magic_source(snapshot).map(|source| (source.epoch, source.revision))
}

fn invalidate_contextual_magic_sources(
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
fn publish_contextual_magic(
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

fn publish_contextual_magic_categories(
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

/// Resources and views that Magic publication reads but does not own.
#[derive(SystemParam)]
struct MagicReads<'w, 's> {
    scene: Option<Res<'w, SceneState>>,
    catalog: Option<Res<'w, OriginalSpellCatalog>>,
    catalogue_text: Option<Res<'w, OriginalCatalogueText>>,
    presenter: Option<Res<'w, CataloguePresentationAvailable>>,
    cursor: Option<Res<'w, CatalogueCursorReady>>,
    anchor: Option<Res<'w, CatalogueChatAnchor>>,
    input: Option<Res<'w, ProviderMenuInputAvailable>>,
    mode: Option<Res<'w, InputMode>>,
    bindings: Option<Res<'w, Bindings>>,
    art: CatalogueArtAccess<'w, 's>,
    world_surface: WorldCommandsSurface<'w>,
}

fn publish_magic(
    reads: MagicReads,
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<MagicState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
    mut memo: ResMut<MagicPublishMemo>,
) {
    let inputs = MagicPublishInputs::capture(&reads);
    let verifying = match memo.check(&inputs, &providers, &state, &memory) {
        MemoCheck::Skip => return,
        MemoCheck::Verify => true,
        MemoCheck::Run => false,
    };
    let revision_before = providers.route_revision(MenuRoute::Magic);
    publish_magic_pages(&reads, &mut providers, &mut models, &mut state, &mut memory);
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

fn publish_magic_pages(
    reads: &MagicReads,
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &mut MagicState,
    memory: &mut CatalogueCategoryMemory,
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
        state.sort = MagicSortState::default();
        *state = MagicState::default();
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
        state.sort = MagicSortState::default();
        *state = MagicState::default();
        return;
    };
    let snapshot = &scene.snapshot;
    invalidate_contextual_magic_sources(snapshot, state, providers, models);
    if state.context != Some(context) {
        providers.clear_route(MenuRoute::Magic);
        memory.clear_magic();
        state.sort = MagicSortState::default();
        state.context = Some(context);
        state.order.clear();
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
            dim.push(
                cost.zip(self_mp(snapshot))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CommandRowNamespaces {
    text: CommandOrdinal,
    metadata: CatalogueCommandMetadataId,
}
fn command_row_namespaces(category: AbilityCategory, raw: u16) -> Option<CommandRowNamespaces> {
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

/// The Pet Command list of a BST with a charmed pet, in the order the reference
/// drew it (docs/mount-petcommand-observation-implement-0013-w32-20261212.json).
/// Commands of other jobs are unobserved and follow in ability id order.
const PET_COMMAND_ORDER: [u16; 8] = [281, 282, 69, 70, 71, 72, 73, 225];
/// The command kind the install records for a pet command.
const KIND_PET_COMMAND: u8 = 2;
/// Command ordinals 512 to 1023 are job abilities and 1024 and up are pet
/// abilities, as in `command_row_namespaces`.
const JOB_ORDINAL_BASE: u16 = 512;
const PET_ORDINAL_BASE: u16 = 1024;

/// The ordinals of the Pet Command rows. Without a pet the list is empty. With
/// one it holds the job abilities the player has whose command kind is a pet
/// command, then the pet's own abilities. Groups such as Blood Pact are not
/// listed here.
fn pet_command_ordinals(
    has_pet: bool,
    job_known: &[u16],
    pet_known: &[u16],
    kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>,
) -> Vec<u16> {
    if !has_pet {
        return Vec::new();
    }
    let mut commands: Vec<u16> = job_known
        .iter()
        .copied()
        .filter(|&id| id < PET_ORDINAL_BASE - JOB_ORDINAL_BASE)
        .filter(|&id| kinds(JOB_ORDINAL_BASE + id) == Some((KIND_PET_COMMAND, None)))
        .collect();
    commands.sort_unstable();
    commands.dedup();
    commands.sort_by_key(|id| {
        PET_COMMAND_ORDER
            .iter()
            .position(|listed| listed == id)
            .unwrap_or(PET_COMMAND_ORDER.len())
    });
    commands
        .into_iter()
        .map(|id| JOB_ORDINAL_BASE + id)
        .chain(
            pet_known
                .iter()
                .filter_map(|bit| bit.checked_add(PET_ORDINAL_BASE)),
        )
        .collect()
}

/// The namespace category and raw ability id a Pet Command ordinal stands for.
fn pet_ordinal_origin(ordinal: u16) -> (AbilityCategory, u16) {
    if ordinal < PET_ORDINAL_BASE {
        (
            AbilityCategory::Job,
            ordinal.saturating_sub(JOB_ORDINAL_BASE),
        )
    } else {
        (AbilityCategory::Pet, ordinal - PET_ORDINAL_BASE)
    }
}

/// The Mount list rows, one per owned mount in mount number order. A mount
/// the install has no name or help line for gets no row. The row carries the
/// mount number as its action.
fn mount_rows<'a>(
    text: impl Fn(u8) -> Option<(&'a str, &'a str)>,
    owned: &[u8],
) -> Vec<MenuProviderRow> {
    let mut owned = owned.to_vec();
    owned.sort_unstable();
    owned.dedup();
    owned
        .into_iter()
        .filter_map(|mount_id| {
            let (name, help) = text(mount_id)?;
            Some(row(
                u64::from(mount_id),
                name,
                help,
                MenuRowAction::Domain(MenuActionId(u64::from(mount_id))),
            ))
        })
        .collect()
}

struct CategoryRows {
    rows: Vec<MenuProviderRow>,
    icons: std::collections::BTreeMap<MenuRowId, ffxi_dat::catalogue_icons::CatalogueIconSelectors>,
    groups: Vec<(u16, Vec<u16>)>,
}

/// The rows of one ability list, their icon selectors, and the groups among
/// them with their members. Only Job Abil. has groups. None until every row
/// has text and metadata.
fn category_rows(
    text: &OriginalCommandText,
    art: &CatalogueArtAccess,
    category: AbilityCategory,
    ids: &[u16],
) -> Option<CategoryRows> {
    let tree = if category == AbilityCategory::Job {
        build_rows(ids, |id| {
            art.command_kinds(command_row_namespaces(category, id)?.metadata)
        })?
    } else {
        ids.iter().map(|&id| AbilityRow::Action(id)).collect()
    };
    let (mut rows, mut icons, mut groups) =
        (Vec::new(), std::collections::BTreeMap::new(), Vec::new());
    for entry in &tree {
        // A Pet Command row is a job ability or a pet ability, told apart by ordinal.
        if let (AbilityCategory::Pet, AbilityRow::Action(ordinal)) = (category, entry) {
            let (origin, raw) = pet_ordinal_origin(*ordinal);
            let action = MenuRowAction::Domain(MenuActionId(u64::from(raw)));
            let (entry_row, selectors) = ability_row(text, art, origin, raw, action)?;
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
        let (entry_row, selectors) = ability_row(text, art, category, id, action)?;
        icons.insert(entry_row.id, selectors);
        rows.push(entry_row);
    }
    Some(CategoryRows {
        rows,
        icons,
        groups,
    })
}

/// The list a group row opens: its members as rows, on the model of the
/// list that holds the group. None until every member has text and metadata.
fn group_child_page(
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
        .map(|&id| {
            let action = MenuRowAction::Domain(MenuActionId(u64::from(id)));
            ability_row(text, art, AbilityCategory::Job, id, action)
        })
        .collect::<Option<_>>()?;
    let icons = built
        .iter()
        .map(|(entry_row, selectors)| (entry_row.id, *selectors))
        .collect();
    let rows: Vec<MenuProviderRow> = built.into_iter().map(|(entry_row, _)| entry_row).collect();
    let model = CataloguePage {
        dim: recast_dim(snapshot, &rows, AbilityCategory::Job, now),
        icons: Some(icons),
        counters: recast_counters(snapshot, rows.get(cursor), now),
        ..parent.clone()
    };
    Some((rows, model))
}

/// The list row of one ability and its icon selectors, or None until its
/// text and metadata are available.
fn ability_row(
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

fn qualified_sort_binding(bindings: &Bindings) -> bool {
    bindings.matches_keycode(Action::SelectActiveWindow, KeyCode::NumpadAdd)
}

fn publish_contextual_ability_categories(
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

#[allow(clippy::too_many_arguments)]
/// The ability numbers the player may list under `category`, before ordering.
fn category_ids(
    snapshot: &SceneSnapshot,
    art: &CatalogueArtAccess,
    category: AbilityCategory,
) -> Vec<u16> {
    match category {
        AbilityCategory::Traits => snapshot.job_traits_known.clone().expect("received traits"),
        AbilityCategory::Job => snapshot.job_abilities_known.clone(),
        AbilityCategory::Weapon => snapshot.weaponskills_known.clone(),
        AbilityCategory::Pet => pet_command_ordinals(
            snapshot.self_pet_targid.is_some(),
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

fn publish_abilities(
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
        state.order.clear();
        memory.clear_abilities();
    }
    let literals = AbilityCategory::ALL
        .into_iter()
        .map(|category| catalogue_text.help(ability_help(category)))
        .collect::<Result<Vec<_>, _>>();
    let (Ok(hints), Ok(title)) = (
        literals,
        catalogue_text.header(CatalogueHeaderLiteral::Abilities),
    ) else {
        providers.clear_route(MenuRoute::Abilities);
        models.abilities.clear();
        return;
    };
    let snapshot = &scene.snapshot;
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
    let mut pages = Vec::new();
    for category in AbilityCategory::ALL {
        if category == AbilityCategory::Ranged {
            continue;
        }
        let ids = category_ids(snapshot, &art, category);
        let retained = state.order.entry(category.page()).or_default();
        if category == AbilityCategory::Job {
            reconcile_id_order(retained, &ids);
        } else {
            reconcile_order(retained, &ids);
        }
        let ids = retained.clone();
        let built = if category == AbilityCategory::Mount {
            let owned: Vec<u8> = ids.iter().filter_map(|&id| u8::try_from(id).ok()).collect();
            Some(CategoryRows {
                rows: mount_rows(|id| text.mount_text(id), &owned),
                icons: Default::default(),
                groups: Vec::new(),
            })
        } else {
            category_rows(text, &art, category, &ids)
        };
        let Some(CategoryRows {
            rows,
            icons,
            groups,
        }) = built
        else {
            providers.clear_page(MenuRoute::Abilities, category.page());
            models.abilities.remove(&category.page());
            continue;
        };
        let empty = if category == AbilityCategory::Mount {
            "No mounts available."
        } else {
            "No abilities available."
        };
        let options = match category {
            // The reference draws no Option box on Weapon Skl. and only a Manual row on Job Abil.
            // (docs/job-solo-gm-paired-observations-20261128.json, h04-ability-sort).
            AbilityCategory::Job | AbilityCategory::Mount => CatalogueOptions::Manual,
            _ => CatalogueOptions::None,
        };
        let counters = match category {
            AbilityCategory::Traits => vec![],
            AbilityCategory::Weapon => snapshot
                .party
                .iter()
                .find(|m| Some(m.id) == snapshot.self_char_id)
                .filter(|_| snapshot.self_vitals_ready)
                .map(|m| vec![CatalogueCounter::Tp(m.tp)])
                .unwrap_or_default(),
            _ => recast_counters(
                snapshot,
                rows.get(selected_cursor(
                    mode.as_deref(),
                    MenuRoute::Abilities,
                    category.page(),
                )),
                now,
            ),
        };
        let dim = recast_dim(snapshot, &rows, category, now);
        let model = CataloguePage {
            context: CataloguePageContext::Ordinary,
            phase: CataloguePhase::Browse,
            sort: None,
            manual_picked: None,
            sort_hint: bindings
                .as_deref()
                .and_then(|bindings| bindings.hint_glyph(Action::SelectActiveWindow))
                .map(|label| format!("{label} :Sort")),
            authored_options: bindings.as_deref().is_some_and(qualified_sort_binding),
            empty: empty.into(),
            dim,
            icons: Some(icons),
            options,
            counters,
            retain_categories: category == AbilityCategory::Traits,
        };
        for (ability, members) in groups {
            let child = group_page(ability);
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
        providers.clear_page(MenuRoute::Abilities, *gone);
        models.abilities.remove(gone);
    }
    state.group_pages = group_pages;
    let pages: Vec<_> = pages
        .into_iter()
        .map(|(page, rows, model)| {
            let page_art = art_surface
                && art.page_ready_with_title(MenuRoute::Abilities, &model, title, &rows);
            (page, rows, model, page_art)
        })
        .collect();
    let root: Vec<MenuProviderRow> = AbilityCategory::ALL
        .into_iter()
        .enumerate()
        .map(|(index, c)| {
            let mut entry = row(
                c as u64,
                c.label(),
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
        root.iter().skip(1).cloned().collect(),
        &world_surface,
        art_surface,
        &mut providers,
        &mut models,
    );
    publish_page_on(
        &mut providers,
        MenuRoute::Abilities,
        ABILITIES,
        MenuPageId::ROOT,
        title,
        root,
        art_surface,
    );
    if art_surface {
        models.abilities.insert(
            MenuPageId::ROOT,
            CataloguePage::new(CataloguePhase::Categories),
        );
    } else {
        models.abilities.remove(&MenuPageId::ROOT);
    }
    let mut sort_base = None;
    for (page, rows, model, page_art) in pages {
        if page == ABILITY_SORT_LIST.page() && page_art {
            sort_base = Some((rows.clone(), model.clone()));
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
        sort_base,
        title,
        &art,
    );
    state.suppress_actions = false;
}

fn ability_list_cursor(mode: Option<&InputMode>) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack
        .levels
        .iter()
        .rev()
        .find(|level| {
            matches!(level.kind, MenuKind::Provided { route: MenuRoute::Abilities, page }
                if ability_focus_page(page) == Some(ABILITY_SORT_LIST.page()))
        })
        .map_or(0, |level| level.cursor)
}

/// Publishes the Manual sort pages over the Job Abil. list: the Option box, then the two row picks.
fn publish_ability_sort_pages(
    providers: &mut MenuProviders,
    models: &mut CatalogueModels,
    state: &AbilityState,
    mode: Option<&InputMode>,
    base: Option<(Vec<MenuProviderRow>, CataloguePage)>,
    list_title: &str,
    art: &CatalogueArtAccess,
) {
    let list = ABILITY_SORT_LIST.page();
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
            .and_then(|id| command_row_namespaces(ABILITY_SORT_LIST, id))
            .map(|namespaces| MenuRowId(u64::from(namespaces.text.0)));
        if kind == MagicSortPage::Options {
            model.sort = Some(CatalogueSortView {
                list_rows: base_rows.clone(),
                list_cursor: ability_list_cursor(mode),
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

/// Context the Job Abil. sort reads to validate its input against the published page.
#[derive(SystemParam)]
struct AbilitySortContext<'w, 's> {
    scene: Option<Res<'w, SceneState>>,
    text: Option<Res<'w, OriginalCommandText>>,
    catalogue_text: Option<Res<'w, OriginalCatalogueText>>,
    mode: Option<Res<'w, InputMode>>,
    art: CatalogueArtAccess<'w, 's>,
}

/// Manual sort of the Job Abil. list. The Option box offers Manual only.
fn ability_sort_actions(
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
    let list = ABILITY_SORT_LIST.page();
    let list_cursor = ability_list_cursor(mode.as_deref());
    let sort_kind = ability_sort_page(page);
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
        } else if sort_kind.is_none() && ability_focus_page(page) == Some(list) {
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
                let Some(order) = state.order.get_mut(&list) else {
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

pub(super) fn active_action(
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
fn open_action(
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
            // After an ability the reference shows Commands on its Abilities
            // row (docs/mighty-strikes-menu-observations.json). A list that
            // was not opened from Commands closes instead.
            MenuRoute::Abilities
                if stack.levels.first().map(|level| level.kind) == Some(MenuKind::Root) =>
            {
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
fn active_magic_category(mode: Option<&InputMode>) -> Option<MagicCategory> {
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
pub(super) fn magic_focus_page(page: MenuPageId) -> Option<MenuPageId> {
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
fn magic_list_cursor(mode: Option<&InputMode>, category: MagicCategory) -> usize {
    let Some(InputMode::Menu(stack)) = mode else {
        return 0;
    };
    stack.levels.iter().rev().find(|level| matches!(level.kind, MenuKind::Provided { route: MenuRoute::Magic, page } if magic_focus_page(page) == Some(category.page()))).map_or(0, |level| level.cursor)
}
fn publish_magic_sort_pages(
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
fn insert_magic_category(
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
fn auto_magic_category(order: &mut [u16], ranks: &[(u16, u16)]) -> bool {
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
fn sort_destination(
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
#[allow(clippy::too_many_arguments)]
fn magic_sort_actions(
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
fn magic_actions(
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
        let Some(target) = target.as_deref().filter(|_| cmd.is_some()) else {
            continue;
        };
        if let Some(next) = open_action(
            &mode,
            request.selection,
            kuluu_render::hud::menu::DynamicMenuAction::CastSpell { spell_id: id },
            target.id,
            &mut scene,
        ) {
            *mode = next;
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn ability_actions(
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
            if let (Some(cmd), Ok(mount_id)) = (cmd.as_deref(), u8::try_from(request.action.0)) {
                request_mount(&mut state.mount, &mut scene, &cmd.0, mount_id);
            }
            continue;
        }
        let Some(target) = target.as_deref() else {
            continue;
        };
        // The reference refuses a weapon skill outside battle with the
        // slash path's line; the list stays open and no target step starts.
        if page == AbilityCategory::Weapon.page()
            && !crate::view_native::slash_commands::self_in_battle(
                match scene.snapshot.current_goal {
                    Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => Some(target_id),
                    _ => None,
                },
                scene.snapshot.self_char_id,
                &scene.snapshot.entities,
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
        if request.action.0 == RANGED && target.id.is_none() {
            push_system_chat_line(&mut scene, "You must specify a valid target.".into());
            continue;
        }
        let action = if request.action.0 == RANGED {
            kuluu_render::hud::menu::DynamicMenuAction::RangedAttack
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
        if let Some(next) = open_action(&mode, request.selection, action, target.id, &mut scene) {
            *mode = next;
        }
    }
}

/// Sends the Mount request for `mount_id` to the player and starts waiting for
/// the server's answer. A repeat shortly after a refusal sends nothing.
fn request_mount(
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
    let self_pos = scene.snapshot.self_pos.pos;
    let submitted = dispatch_dynamic_menu_action(
        kuluu_render::hud::menu::DynamicMenuAction::Mount { mount_id },
        None,
        self_pos,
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
fn mount_outcome(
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
fn mount_refused_since(snapshot: &SceneSnapshot, chat_seen: u64) -> bool {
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

#[cfg(test)]
mod tests {
    use super::super::provider_menu::{NativeProviderMenuInputPlugin, ProviderMenuBridge};
    use super::*;
    use bevy::state::app::StatesPlugin;
    use kuluu_render::hud::catalogue_layout::CatalogueChatGeometry;
    use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;

    fn filter_metadata() -> ffxi_dat::spell_info::SpellStatic {
        use ffxi_dat::spell_info::{MagicType, SpellStatic};
        let mut levels = [65535; 24];
        levels[3] = 11;
        SpellStatic {
            magic_type: MagicType::WhiteMagic,
            base_mp_cost: 24,
            cost_restriction_flags: 1,
            required_levels_by_job: levels,
            job_permission_mask: 0,
            raw_target_specification: 63,
            sort_rank: 0,
            primary_icon_selector: 0,
            alternate_icon_selector: 65535,
            preparation_scalar: 0,
            cast_time_ms: 0,
            recast_ms: 0,
        }
    }
    fn filter_snapshot() -> SceneSnapshot {
        SceneSnapshot {
            ability_recasts_received: true,
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 3,
                main_level: 11,
                sub_job: 0,
                sub_level: 0,
            }),
            ..default()
        }
    }
    #[test]
    fn contextual_filter_separates_cost_byte_job_mask_and_demand_driven_sources() {
        let mut snapshot = filter_snapshot();
        let mut metadata = filter_metadata();
        let selector = ContextMagicSelector::AllExceptTrust;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(true)
        );
        snapshot
            .received_clistatus_jobs
            .as_mut()
            .unwrap()
            .main_level = 10;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(false)
        );
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 1,
            sub_job: 3,
            sub_level: 11,
        });
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(true)
        );
        metadata.job_permission_mask = 1 << 1;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(false)
        );
        snapshot
            .received_clistatus_jobs
            .as_mut()
            .unwrap()
            .main_level = 99;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Err(ContextSpellUnavailable::Supplementary)
        );
        metadata.required_levels_by_job[1] = 65535;
        snapshot.received_miscdata_job_operands = Some([65534; 24]);
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(false)
        );
        snapshot.received_miscdata_job_operands = Some([65535; 24]);
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Ok(true)
        );
        snapshot.ability_recasts_received = false;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, selector),
            Err(ContextSpellUnavailable::AbilityReceipt)
        );
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &metadata, ContextMagicSelector::Trust),
            Ok(false)
        );
    }
    #[test]
    fn contextual_blue_unknown_is_demanded_only_after_earlier_predicates_and_in_range() {
        let mut snapshot = filter_snapshot();
        let mut metadata = filter_metadata();
        metadata.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
        metadata.required_levels_by_job = [65535; 24];
        metadata.required_levels_by_job[16] = 42;
        let selector = ContextMagicSelector::AllExceptTrust;
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Ok(false)
        );
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 16,
            main_level: 42,
            sub_job: 0,
            sub_level: 0,
        });
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Err(ContextSpellUnavailable::BlueMagicSelection)
        );
        assert_eq!(
            contextual_spell_included(&snapshot, 736, &metadata, selector),
            Ok(true)
        );
        metadata.cost_restriction_flags = 8;
        assert_eq!(
            contextual_spell_included(&snapshot, 736, &metadata, selector),
            Ok(false)
        );
        snapshot.received_clistatus_jobs.as_mut().unwrap().main_job = 24;
        assert_eq!(
            contextual_spell_included(&snapshot, 736, &metadata, selector),
            Err(ContextSpellUnavailable::Jobs)
        );
    }

    #[test]
    fn contextual_blue_reads_qualified_main_sub_slots_without_empty_sentinels() {
        use kuluu_snapshot::{
            BlueMagicTableSource as Table, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
        };
        let mut snapshot = filter_snapshot();
        snapshot.stage = Stage::InZone;
        snapshot.self_char_id = Some(7);
        snapshot.zone_id = Some(231);
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 16,
            main_level: 99,
            sub_job: 16,
            sub_level: 99,
        });
        let mut metadata = filter_metadata();
        metadata.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
        metadata.required_levels_by_job = [65535; 24];
        metadata.required_levels_by_job[16] = 1;
        let selector = ContextMagicSelector::AllExceptTrust;
        snapshot.self_blue_magic_sources = Some(SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 3,
            revision: 1,
            jobs: Some(CurrentJobPair {
                main: 16,
                sub: 16,
                origin: CurrentJobOrigin::Login,
            }),
            tables: [
                Table::ReceivedBlue {
                    selected: [0; 20],
                    opaque_prefix: None,
                },
                Table::ReceivedBlue {
                    selected: [1; 20],
                    opaque_prefix: None,
                },
            ],
        });
        assert_eq!(
            contextual_spell_included(&snapshot, 512, &metadata, selector),
            Ok(true)
        );
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Ok(false)
        );
        snapshot.self_blue_magic_sources.as_mut().unwrap().tables[0] = Table::ReceivedBlue {
            selected: std::array::from_fn(|slot| if slot == 19 { 223 } else { 255 }),
            opaque_prefix: None,
        };
        assert_eq!(
            contextual_spell_included(&snapshot, 735, &metadata, selector),
            Ok(true)
        );
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Ok(false)
        );
        snapshot.received_clistatus_jobs.as_mut().unwrap().main_job = 1;
        snapshot
            .self_blue_magic_sources
            .as_mut()
            .unwrap()
            .jobs
            .as_mut()
            .unwrap()
            .main = 1;
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Ok(true)
        );
        snapshot.self_blue_magic_sources.as_mut().unwrap().tables[1] = Table::Unknown;
        assert_eq!(
            contextual_spell_included(&snapshot, 513, &metadata, selector),
            Err(ContextSpellUnavailable::BlueMagicSelection)
        );
        snapshot.self_blue_magic_sources.as_mut().unwrap().tables[1] = Table::InitializedMarkerZero;
        assert_eq!(
            contextual_spell_included(&snapshot, 512, &metadata, selector),
            Ok(true)
        );
        snapshot
            .self_blue_magic_sources
            .as_mut()
            .unwrap()
            .jobs
            .as_mut()
            .unwrap()
            .sub = 1;
        assert_eq!(
            contextual_spell_included(&snapshot, 512, &metadata, selector),
            Err(ContextSpellUnavailable::BlueMagicSelection)
        );
        snapshot
            .self_blue_magic_sources
            .as_mut()
            .unwrap()
            .jobs
            .as_mut()
            .unwrap()
            .sub = 16;
        snapshot.self_blue_magic_sources.as_mut().unwrap().zone_id = 232;
        assert_eq!(
            contextual_spell_included(&snapshot, 512, &metadata, selector),
            Err(ContextSpellUnavailable::BlueMagicSelection)
        );
        // Omission affects only the demand-driven Blue branch.
        snapshot.self_blue_magic_sources = None;
        snapshot.received_clistatus_jobs = filter_snapshot().received_clistatus_jobs;
        assert_eq!(
            contextual_spell_included(&snapshot, 2, &filter_metadata(), selector),
            Ok(true)
        );
    }

    #[test]
    fn blue_source_revision_retires_contextual_pages_without_clearing_root_pages() {
        use kuluu_snapshot::{BlueMagicTableSource, SelfBlueMagicSources};
        let mut snapshot = filter_snapshot();
        snapshot.stage = Stage::InZone;
        snapshot.self_char_id = Some(7);
        snapshot.zone_id = Some(231);
        snapshot.self_blue_magic_sources = Some(SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 5,
            revision: 1,
            jobs: None,
            tables: [BlueMagicTableSource::Unknown, BlueMagicTableSource::Unknown],
        });
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Magic, MAGIC).unwrap();
        let mut state = MagicState::default();
        let mut models = CatalogueModels::default();
        invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
        let root = MagicCategory::White.page();
        let contextual = kuluu_render::hud::world_commands::MAGIC_ALL;
        publish_page(
            &mut providers,
            MenuRoute::Magic,
            MAGIC,
            root,
            "Root",
            vec![],
        );
        publish_page(
            &mut providers,
            MenuRoute::Magic,
            MAGIC,
            contextual,
            "Context",
            vec![],
        );
        let before = providers
            .projection(MenuRoute::Magic, contextual)
            .unwrap()
            .key;
        invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
        assert_eq!(
            providers
                .projection(MenuRoute::Magic, contextual)
                .unwrap()
                .key,
            before
        );
        snapshot.self_blue_magic_sources.as_mut().unwrap().revision += 1;
        invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
        assert!(providers.projection(MenuRoute::Magic, contextual).is_none());
        assert!(providers.projection(MenuRoute::Magic, root).is_some());
        publish_page(
            &mut providers,
            MenuRoute::Magic,
            MAGIC,
            contextual,
            "Context",
            vec![],
        );
        assert_ne!(
            providers
                .projection(MenuRoute::Magic, contextual)
                .unwrap()
                .key,
            before
        );
        snapshot.self_blue_magic_sources = None;
        invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
        assert!(providers.projection(MenuRoute::Magic, contextual).is_none());
        assert!(providers.projection(MenuRoute::Magic, root).is_some());
    }

    #[test]
    fn blue_magic_source_omission_keeps_mixed_whm_rows_and_preserves_unavailable_blue_pages() {
        use kuluu_snapshot::{
            BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
        };
        let mut snapshot = filter_snapshot();
        snapshot.stage = Stage::InZone;
        snapshot.self_char_id = Some(7);
        snapshot.zone_id = Some(231);
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 16,
            main_level: 99,
            sub_job: 3,
            sub_level: 49,
        });
        let white = filter_metadata();
        let mut blue_magic = filter_metadata();
        blue_magic.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
        blue_magic.required_levels_by_job = [65535; 24];
        blue_magic.required_levels_by_job[16] = 1;
        for source in [
            None,
            Some(SelfBlueMagicSources {
                self_id: 7,
                zone_id: 231,
                epoch: 1,
                revision: 1,
                jobs: Some(CurrentJobPair {
                    main: 16,
                    sub: 3,
                    origin: CurrentJobOrigin::Login,
                }),
                tables: [BlueMagicTableSource::Unknown, BlueMagicTableSource::Unknown],
            }),
        ] {
            snapshot.self_blue_magic_sources = source;
            let spells = [Ok((2, &white)), Ok((513, &blue_magic))];
            let members =
                contextual_spell_members(&snapshot, spells, ContextMagicSelector::AllExceptTrust)
                    .unwrap();
            assert_eq!(members.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [2]);
            assert!(matches!(
                contextual_spell_members(
                    &snapshot,
                    spells,
                    ContextMagicSelector::Category(MagicCategory::Blue)
                ),
                Err(ContextSpellUnavailable::BlueMagicSelection)
            ));
        }
        snapshot.self_blue_magic_sources.as_mut().unwrap().tables[0] =
            BlueMagicTableSource::ReceivedBlue {
                selected: [0; 20],
                opaque_prefix: None,
            };
        let spells = [Ok((2, &white)), Ok((513, &blue_magic))];
        assert!(contextual_spell_members(
            &snapshot,
            spells,
            ContextMagicSelector::Category(MagicCategory::Blue)
        )
        .unwrap()
        .is_empty());
        snapshot.ability_recasts_received = false;
        assert!(matches!(
            contextual_spell_members(&snapshot, spells, ContextMagicSelector::AllExceptTrust),
            Err(ContextSpellUnavailable::AbilityReceipt)
        ));
    }

    #[test]
    fn blue_context_reducer_to_snapshot_preserves_main_selection_across_duplicate_zone_notice() {
        use kuluu_session::state::{AgentEvent, SessionState};
        use kuluu_snapshot::{
            BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
        };
        let mut state = SessionState {
            char_id: Some(7),
            zone_id: Some(231),
            stage: kuluu_session::state::Stage::InZone,
            ..Default::default()
        };
        state.apply_event(&AgentEvent::BlueMagicContextStarted {
            context: 42,
            self_id: 7,
        });
        let receipt = AgentEvent::SelfBlueMagicSource {
            zone_id: 231,
            source: Box::new(SelfBlueMagicSources {
                self_id: 7,
                zone_id: 231,
                epoch: 42,
                revision: 2,
                jobs: Some(CurrentJobPair {
                    main: 16,
                    sub: 1,
                    origin: CurrentJobOrigin::JobInfo,
                }),
                tables: [
                    BlueMagicTableSource::ReceivedBlue {
                        selected: [1; 20],
                        opaque_prefix: None,
                    },
                    BlueMagicTableSource::Unknown,
                ],
            }),
        };
        assert!(state.apply_event(&receipt));
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(231),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        state.stage = kuluu_session::state::Stage::InZone;
        let mut snapshot = kuluu_session::wire_translate::state_to_snapshot(&state);
        snapshot.ability_recasts_received = true;
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 16,
            main_level: 99,
            sub_job: 1,
            sub_level: 1,
        });
        let mut metadata = filter_metadata();
        metadata.required_levels_by_job[16] = 1;
        assert_eq!(
            contextual_spell_included(
                &snapshot,
                513,
                &metadata,
                ContextMagicSelector::AllExceptTrust
            ),
            Ok(true)
        );
        state.apply_event(&AgentEvent::StageChanged {
            stage: kuluu_session::state::Stage::Zoning,
        });
        assert!(!state.apply_event(&receipt));
        assert!(kuluu_session::wire_translate::state_to_snapshot(&state)
            .self_blue_magic_sources
            .is_none());
    }

    #[derive(Resource, Default)]
    struct Probe {
        key: Option<Key>,
        pointer: Option<MenuRowSelection>,
        consumed: bool,
    }
    fn drive(
        mut probe: ResMut<Probe>,
        mut bridge: ProviderMenuBridge,
        mut mode: ResMut<InputMode>,
        dynamic: Res<kuluu_render::hud::menu::DynamicMenu>,
        mut scene: ResMut<SceneState>,
        cmd: Res<CommandTx>,
    ) {
        probe.consumed = false;
        if let InputMode::Menu(stack) = &mut *mode {
            if let Some(selection) = probe.pointer.take() {
                probe.consumed = bridge.pointer(stack, Some(selection));
            }
            if let Some(key) = probe.key.take() {
                let result = bridge.key(&key, &Bindings::default(), stack, &dynamic);
                probe.consumed = result.is_some();
                if let Some(Some(next)) = result {
                    *mode = next;
                }
            }
        } else if let InputMode::SubTarget(state) = &mut *mode {
            if let Some(key) = probe.key.take() {
                assert!(bridge.target_origin_valid(state.provider_origin.as_ref(), &scene.snapshot));
                let entities = scene.snapshot.entities.clone();
                if let Some(next) = handle_sub_target_key(
                    &key,
                    &Bindings::default(),
                    state,
                    &mut scene,
                    &entities,
                    &cmd.0,
                    None,
                ) {
                    *mode = next;
                }
            }
        }
    }
    fn catalogue_app(
        input: bool,
        magic: bool,
        abilities: bool,
    ) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<AppPhase>()
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<Target>()
            .insert_resource(CommandTx(tx))
            .init_resource::<Probe>()
            .add_plugins(MenuNavigationPlugin);
        if input {
            app.add_plugins(NativeProviderMenuInputPlugin);
        }
        if magic {
            app.add_plugins(MagicMenuPlugin);
        }
        if abilities {
            app.add_plugins(AbilityMenuPlugin);
        }
        app.add_systems(
            Update,
            drive
                .in_set(NativeProviderMenuSet::Dispatch)
                .after(MenuNavigationSet::Input),
        );
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, rx)
    }
    fn root(app: &mut App, label: &str) {
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = kuluu_render::hud::menu::root_entries()
            .iter()
            .position(|entry| *entry == label)
            .unwrap();
        app.insert_resource(InputMode::Menu(stack));
    }
    fn press(app: &mut App, key: Key) {
        app.world_mut().resource_mut::<Probe>().key = Some(key);
        app.update();
    }
    fn kind(app: &App) -> Option<MenuKind> {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().map(|level| level.kind),
            _ => None,
        }
    }
    fn selection(app: &App) -> MenuRowSelection {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu expected");
        };
        let level = stack.current().unwrap();
        let MenuKind::Provided { route, page } = level.kind else {
            panic!("provided page expected");
        };
        let projection = app
            .world()
            .resource::<MenuProviders>()
            .projection(route, page)
            .unwrap();
        MenuRowSelection {
            projection: projection.key,
            row: projection.rows[level.cursor].id,
        }
    }
    #[test]
    fn packet_family_joins_are_bounded_and_keep_text_and_metadata_types_distinct() {
        let mut count = 0;
        for (category, limit, base) in [
            (AbilityCategory::Weapon, 512, 0),
            (AbilityCategory::Job, 512, 512),
            (AbilityCategory::Pet, 512, 1024),
            (AbilityCategory::Traits, 256, 1536),
        ] {
            for raw in 0..limit {
                let joined = command_row_namespaces(category, raw).unwrap();
                assert_eq!(joined.text, CommandOrdinal(base + raw));
                assert_eq!(joined.metadata, CatalogueCommandMetadataId(base + raw));
                count += 1;
            }
            assert!(command_row_namespaces(category, limit).is_none());
            assert!(command_row_namespaces(category, u16::MAX).is_none());
        }
        assert_eq!(count, 1792);
        assert!(command_row_namespaces(AbilityCategory::Mount, 0).is_none());
        assert!(command_row_namespaces(AbilityCategory::Ranged, 0).is_none());
    }
    /// The job abilities of a level 99 White Mage. Asylum has an icon in a
    /// material this client cannot draw; its row must not remove the page.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_a_row_with_an_undrawable_icon_keeps_the_job_abilities_page() {
        let (mut app, _rx) = canonical_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![18, 74, 245, 246, 270, 271, 325];
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let labels: Vec<&str> = providers
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .expect("the Job Abilities page")
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Benediction",
                "Divine Seal",
                "Afflatus Solace",
                "Afflatus Misery",
                "Divine Caress",
                "Sacrosanctity",
                "Asylum"
            ]
        );
        let root = providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .expect("the category list");
        assert!(
            root.rows
                .iter()
                .find(|row| row.label == AbilityCategory::Job.label())
                .expect("the Job Abil. row")
                .enabled
        );
    }

    /// Phantom Roll and Quick Draw are group rows; their members nest in the
    /// list each opens, and a group with no members opens an empty list
    /// (reference pairs in kuluu-next-zdd.29.64).
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
    fn canonical_group_rows_open_child_lists_and_an_empty_group_stays_a_group() {
        let (mut app, _rx) = canonical_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![97, 105, 114, 123, 124, 125, 126, 127];
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let job = providers
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .expect("the Job Abilities page");
        let labels: Vec<&str> = job.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Phantom Roll", "Double-Up", "Quick Draw"]);
        assert_eq!(job.rows[0].action, MenuRowAction::OpenPage(group_page(97)));
        assert_eq!(job.rows[1].action, MenuRowAction::Domain(MenuActionId(123)));
        let members = |page| -> Vec<String> {
            providers
                .projection(MenuRoute::Abilities, page)
                .expect("the group list")
                .rows
                .iter()
                .map(|row| row.label.clone())
                .collect()
        };
        assert_eq!(members(group_page(97)), ["Chaos Roll", "Corsair's Roll"]);
        assert_eq!(
            members(group_page(124)),
            ["Fire Shot", "Ice Shot", "Wind Shot"]
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![97, 123];
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers
            .projection(MenuRoute::Abilities, group_page(97))
            .expect("the empty group list")
            .rows
            .is_empty());
        let models = app.world().resource::<CatalogueModels>();
        assert_eq!(
            models.abilities[&group_page(97)].empty,
            "No abilities available."
        );
        assert!(providers
            .projection(MenuRoute::Abilities, group_page(124))
            .is_none());
    }

    /// A stratagem shows Charge and Next from the group timer; a plain job
    /// ability shows Next alone (reference pairs in kuluu-next-zdd.29.65, SCH99).
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
    fn canonical_stratagems_show_a_charge_row_and_other_abilities_do_not() {
        let (mut app, _rx) = canonical_app();
        let now = kuluu_snapshot::recast_now_unix();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.job_abilities_known = vec![210, 223, 215, 216];
            scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 20,
                main_level: 99,
                sub_job: 3,
                sub_level: 49,
            });
        }
        app.update();
        let counters = |app: &App, page| {
            app.world().resource::<CatalogueModels>().abilities[&page]
                .counters
                .clone()
        };
        assert_eq!(
            counters(&app, group_page(223)),
            [CatalogueCounter::Charge(5), CatalogueCounter::Next(0)]
        );
        assert_eq!(
            counters(&app, AbilityCategory::Job.page()),
            [CatalogueCounter::Next(0)]
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .ability_recasts = vec![(231, now + 100)];
        app.update();
        let state = counters(&app, group_page(223));
        assert!(matches!(
            state[..],
            [CatalogueCounter::Charge(2), CatalogueCounter::Next(3..=4)]
        ));
        // A job change drops the Charge row without a new recast packet.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 3,
            main_level: 99,
            sub_job: 20,
            sub_level: 49,
        });
        app.update();
        assert!(counters(&app, group_page(223))
            .iter()
            .all(|counter| !matches!(counter, CatalogueCounter::Charge(_))));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_command_icons_use_real_namespaces_without_changing_raw_actions_or_sibling_pages() {
        use ffxi_dat::catalogue_icons::{CatalogueIconFamily, CatalogueIconOption};
        let (mut app, mut rx) = canonical_app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.job_traits_known = Some(vec![23]);
            scene.snapshot.weaponskills_known = vec![32];
            scene.snapshot.pet_abilities_known = vec![0, 16];
            // The Pet Command list shows only while a pet is out.
            scene.snapshot.self_pet_targid = Some(0x0111);
        }
        app.update();
        let art = app
            .world()
            .resource::<kuluu_render::catalogue_art::CatalogueArt>();
        for (category, raw, full, label) in [
            (AbilityCategory::Job, 16, 528, "Mighty Strikes"),
            (AbilityCategory::Weapon, 32, 32, "Fast Blade"),
            (AbilityCategory::Pet, 0, 1024, "Healing Ruby"),
            (AbilityCategory::Pet, 16, 1040, "Moonlit Charge"),
        ] {
            let row = app
                .world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, category.page())
                .unwrap()
                .rows
                .iter()
                .find(|row| row.id == MenuRowId(full))
                .unwrap();
            assert_eq!(row.label, label);
            assert_eq!(row.action, MenuRowAction::Domain(MenuActionId(raw)));
            let selectors = app.world().resource::<CatalogueModels>().abilities[&category.page()]
                .icons
                .as_ref()
                .unwrap()[&row.id];
            assert_eq!(
                selectors,
                art.command_selectors(CommandOrdinal(full as u16)).unwrap()
            );
        }
        let mighty = art.command_selectors(CommandOrdinal(528)).unwrap();
        assert_eq!((mighty.primary, mighty.alternate), (40, 66));
        assert_eq!(
            mighty
                .resolve(Some(CatalogueIconOption::Alternate))
                .unwrap()
                .family,
            CatalogueIconFamily::Magiconw
        );
        assert_eq!(
            art.command_icon(CommandOrdinal(528), Some(CatalogueIconOption::Alternate))
                .unwrap()
                .parts()
                .len(),
            1
        );
        assert_eq!(
            app.world().resource::<CatalogueModels>().abilities[&AbilityCategory::Traits.page()]
                .icons
                .as_ref()
                .unwrap()[&MenuRowId(1559)],
            art.command_selectors(CommandOrdinal(1559)).unwrap()
        );
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
                .icons
                .as_ref()
                .unwrap()[&MenuRowId(1)],
            app.world()
                .resource::<OriginalSpellCatalog>()
                .catalog()
                .unwrap()
                .metadata(SpellId(1))
                .unwrap()
                .icon_selectors()
        );
        let before = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .unwrap()
            .key;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![512];
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .is_none());
        assert!(providers
            .resolve(MenuRowSelection {
                projection: before,
                row: MenuRowId(528)
            })
            .is_err());
        for category in [
            AbilityCategory::Traits,
            AbilityCategory::Pet,
            AbilityCategory::Weapon,
        ] {
            assert!(providers
                .projection(MenuRoute::Abilities, category.page())
                .is_some());
        }
        assert!(providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .is_some());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![16];
        app.update();
        assert_ne!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
                .unwrap()
                .key,
            before
        );
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_missing_magic_icon_falls_back_for_its_child_and_restoration_retires_old_keys() {
        use ffxi_dat::catalogue_icons::CatalogueIconOption;
        let (mut app, mut rx) = canonical_app();
        let before = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap()
            .key;
        let selectors = app
            .world()
            .resource::<OriginalSpellCatalog>()
            .catalog()
            .unwrap()
            .metadata(SpellId(1))
            .unwrap()
            .icon_selectors();
        let image = app
            .world()
            .resource::<kuluu_render::catalogue_art::CatalogueArt>()
            .icon(selectors, Some(CatalogueIconOption::Alternate))
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let fallback = providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap();
        assert_eq!(fallback.presentation.surface, MenuSurface::Generic);
        let fallback = fallback.key;
        assert!(providers
            .projection(
                MenuRoute::Magic,
                sort_page(MagicCategory::White, MagicSortPage::Options)
            )
            .is_none());
        let root = providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .unwrap();
        assert_eq!(root.presentation.surface, MenuSurface::FeatureOwned);
        assert!(root.rows.iter().all(|row| row.enabled));
        assert!(providers
            .projection(MenuRoute::Magic, MagicCategory::Trust.page())
            .is_some());
        assert!(providers
            .resolve(MenuRowSelection {
                projection: before,
                row: MenuRowId(1)
            })
            .is_err());
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let after = providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap();
        assert_eq!(after.presentation.surface, MenuSurface::FeatureOwned);
        let after = after.key;
        assert_ne!(before, after);
        assert_ne!(fallback, after);
        assert!(
            providers
                .projection(MenuRoute::Magic, MenuPageId::ROOT)
                .unwrap()
                .rows[0]
                .enabled
        );
        assert!(providers
            .resolve(MenuRowSelection {
                projection: before,
                row: MenuRowId(1)
            })
            .is_err());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_required_counter_glyph_image_loss_falls_back_and_restore_rejects_stale_input() {
        let (mut app, mut rx) = canonical_app();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let stale = selection(&app);
        let image = app
            .world()
            .resource::<kuluu_render::catalogue_art::CatalogueArt>()
            .glyph('8')
            .unwrap()
            .element
            .parts()[0]
            .prepared
            .image
            .clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        app.update();
        let white = MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page(),
        };
        assert_eq!(kind(&app), Some(white));
        let providers = app.world().resource::<MenuProviders>();
        assert_eq!(providers.owner(MenuRoute::Magic), Some(MAGIC));
        assert_eq!(
            providers
                .projection(MenuRoute::Magic, MagicCategory::White.page())
                .unwrap()
                .presentation
                .surface,
            MenuSurface::Generic
        );
        assert!(
            providers
                .projection(MenuRoute::Magic, MenuPageId::ROOT)
                .unwrap()
                .rows[0]
                .enabled
        );
        assert!(providers.resolve(stale).is_err());
        assert!(rx.try_recv().is_err());
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        app.update();
        assert_eq!(kind(&app), Some(white));
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Magic, MagicCategory::White.page())
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        assert_ne!(selection(&app).projection, stale.projection);
        app.world_mut().resource_mut::<Probe>().pointer = Some(stale);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn authored_options_require_the_actual_qualified_binding_without_remapping_inputs() {
        use kuluu_render::keybinds::{KeyBind, Modifiers, Preset};
        assert!(qualified_sort_binding(&Preset::Standard.bindings()));
        assert!(!qualified_sort_binding(&Preset::Compact2.bindings()));
        let mut custom =
            Bindings::from_pairs([(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyG))]);
        assert!(!qualified_sort_binding(&custom));
        assert_eq!(custom.key_label(Action::SelectActiveWindow), Some("G"));
        custom.insert(
            Action::SelectActiveWindow,
            KeyBind {
                key: KeyCode::NumpadAdd,
                mods: Modifiers::CTRL,
            },
        );
        assert!(!qualified_sort_binding(&custom));
        assert!(!qualified_sort_binding(&Bindings::empty()));
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_art_capability_loss_invalidates_origins_with_qualified_icon_mappings() {
        let (mut app, mut rx) = canonical_app();
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .is_some());
        assert!(
            app.world().resource::<CatalogueModels>().abilities[&AbilityCategory::Job.page()]
                .icons
                .as_ref()
                .unwrap()
                .contains_key(&MenuRowId(528))
        );
        assert!(
            app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
                .icons
                .as_ref()
                .unwrap()
                .contains_key(&MenuRowId(1))
        );
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let old = selection(&app);
        app.world_mut()
            .resource_mut::<kuluu_render::hud::catalogue_menu::CatalogueAppearance>()
            .icon_option = None;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .owner(MenuRoute::Magic)
            .is_some());
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(old)
            .is_err());
        assert!(rx.try_recv().is_err());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::catalogue_menu::CatalogueAppearance>()
            .icon_option = Some(ffxi_dat::catalogue_icons::CatalogueIconOption::Alternate);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_some());
        app.world_mut()
            .remove_resource::<kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable>();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_none());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn installed_unready_catalogues_consume_enter_and_omission_preserves_legacy_roots() {
        let (mut app, mut rx) = catalogue_app(true, true, true);
        for (route, label) in [
            (MenuRoute::Magic, "Magic"),
            (MenuRoute::Abilities, "Abilities"),
        ] {
            root(&mut app, label);
            press(&mut app, Key::Enter);
            assert_eq!(
                app.world().resource::<MenuProviders>().owner(route),
                Some(if route == MenuRoute::Magic {
                    MAGIC
                } else {
                    ABILITIES
                })
            );
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(route, MenuPageId::ROOT)
                .is_none());
            assert_eq!(kind(&app), Some(MenuKind::Root));
            assert!(app.world().resource::<Probe>().consumed);
            assert!(rx.try_recv().is_err());
        }
        let (mut omitted, _) = catalogue_app(false, true, true);
        root(&mut omitted, "Magic");
        press(&mut omitted, Key::Enter);
        assert!(!omitted.world().resource::<Probe>().consumed);
        let (mut omitted, _) = catalogue_app(true, false, false);
        root(&mut omitted, "Abilities");
        press(&mut omitted, Key::Enter);
        assert!(!omitted.world().resource::<Probe>().consumed);
    }
    #[test]
    fn capabilities_and_retained_membership_do_not_synthesize_readiness() {
        let presenter = CataloguePresentationAvailable {
            magic: true,
            abilities: false,
        };
        let cursor = CatalogueCursorReady(true);
        let anchor = CatalogueChatAnchor {
            revision: 1,
            geometry: Some(CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
        };
        assert!(presentation_ready(
            MenuRoute::Magic,
            Some(&presenter),
            Some(&cursor),
            Some(&anchor),
            true
        ));
        for (p, c, a, input) in [
            (None, Some(&cursor), Some(&anchor), true),
            (Some(&presenter), None, Some(&anchor), true),
            (Some(&presenter), Some(&cursor), None, true),
            (Some(&presenter), Some(&cursor), Some(&anchor), false),
        ] {
            assert!(!presentation_ready(MenuRoute::Magic, p, c, a, input));
        }
        assert!(!presentation_ready(
            MenuRoute::Abilities,
            Some(&presenter),
            Some(&cursor),
            Some(&anchor),
            true
        ));
        let mut order = vec![2, 1];
        reconcile_order(&mut order, &[1, 2, 3]);
        assert_eq!(order, [2, 1, 3]);
        reconcile_order(&mut order, &[1, 3]);
        assert_eq!(order, [1, 3]);
    }
    /// Abilities learned after the Job Abil. list was built take the place a
    /// fresh build gives them, and a manual move stays (kuluu-next-zdd.97).
    #[test]
    fn late_learned_job_abilities_keep_ability_id_order() {
        let fresh = |ids: &[u16]| {
            let mut order = Vec::new();
            reconcile_id_order(&mut order, ids);
            order
        };
        assert_eq!(fresh(&[270, 215, 123, 97]), [97, 123, 215, 270]);
        let mut order = fresh(&[97, 270]);
        reconcile_id_order(&mut order, &[97, 270, 217, 215, 218, 216]);
        assert_eq!(order, fresh(&[97, 270, 217, 215, 218, 216]));
        let mut moved = vec![270, 97];
        reconcile_id_order(&mut moved, &[97, 270, 215, 50]);
        assert_eq!(moved, [50, 270, 97, 215]);
    }
    #[test]
    fn current_cost_uses_recorded_order_rounding_and_full_effect_ids() {
        for (base, category, flags, ids, expected) in [
            (8, 1, 0, vec![], Some(8)),
            (8, 1, 0, vec![47], Some(0)),
            (8, 1, 0, vec![229], Some(0)),
            (8, 1, 0, vec![358], Some(8)),
            (8, 1, 0, vec![359], Some(10)),
            (9, 1, 1, vec![358, 366], Some(18)),
            (9, 1, 1, vec![358, 366, 360], Some(9)),
            (9, 2, 2, vec![359, 367, 361], Some(9)),
            (9, 2, 0, vec![359], Some(9)),
            (9, 6, 0, vec![358], Some(9)),
            (9, 99, 0, vec![583], Some(14)),
            (9, 1, 0, vec![377], Some(9)),
            (8, 1, 0, vec![401], Some(8)),
            (u16::MAX, 1, 1, vec![358, 366], None),
        ] {
            let mut effects = [None; 32];
            for (slot, id) in ids.iter().enumerate() {
                effects[slot] = Some(*id);
            }
            assert_eq!(
                current_cost(base, category, flags, &effects),
                expected,
                "{ids:?}"
            );
        }
    }

    fn canonical_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (mut app, rx) = catalogue_app(true, true, true);
        install_canonical_fixture(&mut app);
        (app, rx)
    }

    fn install_canonical_fixture(app: &mut App) {
        install_canonical_fixture_with_text(app, true);
    }
    fn install_canonical_fixture_with_text(app: &mut App, text: bool) {
        install_canonical_fixture_sources(app, text, true);
    }
    fn install_canonical_fixture_sources(app: &mut App, text: bool, commands: bool) {
        if commands {
            app.add_plugins(kuluu_render::command_text::OriginalCommandTextPlugin);
        }
        if text {
            app.add_plugins(kuluu_render::catalogue_text::OriginalCatalogueTextPlugin);
        }
        let root =
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new());
        let root = std::sync::Arc::new(root);
        app.init_resource::<Assets<Image>>()
            .init_resource::<kuluu_render::ui_element_atlas::UiElementAtlas>()
            .insert_resource(kuluu_render::ui_element_atlas::UiElementDatRoot(Some(
                root.clone(),
            )))
            .insert_resource(kuluu_render::byte_space_ui::ByteSpaceUiAvailable {
                core_2d: true,
                core_3d: false,
            })
            .insert_resource(kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable)
            .add_plugins((
                kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin::matched_october(),
                kuluu_render::catalogue_art::CatalogueArtPlugin,
            ))
            .insert_resource(kuluu_render::hud::item_dat_root::ItemDatRoot(Some(root)))
            .insert_resource(CataloguePresentationAvailable {
                magic: true,
                abilities: true,
            })
            .insert_resource(CatalogueCursorReady(true))
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .add_plugins(kuluu_render::spell_catalog::OriginalSpellCatalogPlugin);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let snapshot = &mut scene.snapshot;
            snapshot.stage = Stage::InZone;
            snapshot.self_char_id = Some(7);
            snapshot.zone_id = Some(231);
            snapshot.self_vitals_ready = true;
            snapshot.received_self_login_form = Some(0);
            snapshot.received_clistatus_main_job = Some(3);
            snapshot.received_self_status_effects = Some([None; 32]);
            snapshot.spell_recasts = Some(kuluu_snapshot::SpellRecastSnapshot {
                actor_id: 7,
                zone_id: 231,
                epoch: 1,
                revision: 1,
                source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
                entries: vec![],
            });
            snapshot.spells_known_received = true;
            snapshot.command_data_received = true;
            snapshot.spells_known = vec![1, 2];
            snapshot.job_traits_known = Some(vec![]);
            snapshot.mounts_known = Some(vec![]);
            snapshot.job_abilities_known = vec![16];
            snapshot.party = vec![kuluu_snapshot::PartyMember {
                id: 7,
                act_index: 0,
                name: Some("Self".into()),
                hp: 12,
                mp: 12,
                tp: 0,
                hp_pct: 100,
                mp_pct: 100,
                zone_no: 231,
                main_job: 3,
                main_job_lv: 11,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: true,
                is_alliance_leader: false,
                party_no: 0,
                in_mog_house: false,
            }];
            snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
                7,
                kuluu_snapshot::EntityKind::Pc,
                0.0,
            )];
        }
        app.update();
    }
    #[test]
    fn known_filtered_magic_hands_back_without_text_but_unknown_context_stays_owned() {
        for case in 0..7 {
            let (mut app, mut rx) = catalogue_app(true, true, false);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                let snapshot = &mut scene.snapshot;
                snapshot.stage = Stage::InZone;
                snapshot.self_char_id = Some(7);
                match case {
                    0 => snapshot.received_self_login_form = Some(1),
                    1 => snapshot.received_clistatus_main_job = Some(23),
                    2 => snapshot.received_self_login_form = Some(0),
                    3 => {}
                    4 => {
                        snapshot.received_self_login_form = Some(1);
                        snapshot.self_char_id = None;
                    }
                    5 => {
                        snapshot.received_clistatus_main_job = Some(23);
                        snapshot.self_char_id = Some(0);
                    }
                    _ => {
                        snapshot.received_self_login_form = Some(1);
                        snapshot.stage = Stage::Disconnected;
                    }
                }
            }
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            root(&mut app, "Magic");
            press(&mut app, Key::Enter);
            let providers = app.world().resource::<MenuProviders>();
            assert_eq!(providers.owner(MenuRoute::Magic).is_none(), case < 2);
            assert!(providers
                .projection(MenuRoute::Magic, MenuPageId::ROOT)
                .is_none());
            assert_eq!(app.world().resource::<Probe>().consumed, case >= 2);
            assert_eq!(kind(&app), Some(MenuKind::Root));
            assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
            assert!(app.world().resource::<MagicState>().context.is_none());
            assert!(rx.try_recv().is_err());
        }
    }
    #[test]
    fn manual_insertion_and_auto_rank_sort_preserve_other_categories() {
        let mut order = vec![12, 99, 13, 93];
        assert!(auto_magic_category(
            &mut order,
            &[(12, 16), (13, 17), (93, 12)]
        ));
        assert_eq!(order, [93, 99, 12, 13]);
        assert!(insert_magic_category(&mut order, &[93, 12, 13], 93, 13));
        assert_eq!(order, [12, 99, 13, 93]);
        assert!(insert_magic_category(&mut order, &[93, 12, 13], 93, 12));
        assert_eq!(order, [93, 99, 12, 13]);
        assert!(insert_magic_category(&mut order, &[93, 12, 13], 12, 12));
        assert_eq!(order, [93, 99, 12, 13]);
        // Equal ranks keep their current relative order and still sort.
        let mut tied = vec![99, 13, 12, 93];
        assert!(auto_magic_category(
            &mut tied,
            &[(13, 16), (12, 16), (93, 12)]
        ));
        assert_eq!(tied, [99, 93, 13, 12]);
        let before = order.clone();
        assert!(!auto_magic_category(&mut order, &[(12, 16), (777, 17)]));
        assert_eq!(order, before);
        assert!(!insert_magic_category(&mut order, &[93, 12, 13], 777, 12));
        assert_eq!(order, before);
    }
    fn sort_dispatch_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        use super::super::provider_menu::tests::dispatch_app;
        let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        app.insert_resource(kuluu_render::keybinds::Preset::Standard.bindings());
        app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
            .add_systems(
                Update,
                mouse_nav_dispatch_system
                    .in_set(NativeProviderMenuSet::Dispatch)
                    .after(text_input_system),
            );
        install_canonical_fixture(&mut app);
        (app, rx)
    }
    fn sort_key(app: &mut App, key: Key, code: KeyCode) {
        super::super::provider_menu::tests::enter(app, key, code);
        app.update();
    }
    fn visible_magic_counter(app: &App) -> CatalogueCounter {
        let Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page,
        }) = kind(app)
        else {
            panic!("expected Magic page");
        };
        app.world().resource::<CatalogueModels>().magic[&page].counters[0]
    }
    fn assert_magic_phase(app: &App, expected: CataloguePhase) {
        let Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page,
        }) = kind(app)
        else {
            panic!("expected Magic page");
        };
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic[&page].phase,
            expected
        );
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_compact_sort_binding_and_hint_use_configured_f_and_preserve_unbound_controls() {
        let (mut app, mut rx) = sort_dispatch_app();
        app.insert_resource(kuluu_render::keybinds::Preset::Compact2.bindings());
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
                .sort_hint
                .as_deref(),
            Some("F :Sort")
        );
        assert!(
            !app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
                .authored_options
        );
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        sort_key(&mut app, Key::Character("f".into()), KeyCode::KeyF);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: sort_page(MagicCategory::White, MagicSortPage::Options)
            })
        );
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        app.world_mut()
            .resource_mut::<Bindings>()
            .remove(Action::SelectActiveWindow);
        app.update();
        assert!(
            app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
                .sort_hint
                .is_none()
        );
        sort_key(&mut app, Key::Character("f".into()), KeyCode::KeyF);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_sort_cost_retains_destination_but_next_uses_moved_spell_and_never_casts() {
        let (mut app, mut rx) = sort_dispatch_app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.spell_recasts.as_mut().unwrap().entries = [(1, 11), (2, 22)]
                .into_iter()
                .map(
                    |(spell_id, next_seconds)| kuluu_snapshot::SpellRecastEntry {
                        spell_id,
                        state: kuluu_snapshot::SpellRecastState::Received {
                            next_seconds,
                            basis: kuluu_snapshot::SpellRecastBasis::ReceivedDuration,
                        },
                    },
                )
                .collect();
        }
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_magic_phase(&app, CataloguePhase::Browse);
        assert_eq!(
            visible_magic_counter(&app),
            CatalogueCounter::Magic {
                cost: Some(8),
                next: Some(11)
            }
        );
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: sort_page(MagicCategory::White, MagicSortPage::Options)
            })
        );
        assert_magic_phase(&app, CataloguePhase::SortOptions);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_magic_phase(&app, CataloguePhase::ManualSource);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_magic_phase(&app, CataloguePhase::ManualDestination);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(
            visible_magic_counter(&app),
            CatalogueCounter::Magic {
                cost: Some(24),
                next: Some(22)
            }
        );
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert_magic_phase(&app, CataloguePhase::ManualSource);
        assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
        assert_eq!(
            visible_magic_counter(&app),
            CatalogueCounter::Magic {
                cost: Some(24),
                next: Some(11)
            }
        );
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        assert_magic_phase(&app, CataloguePhase::SortOptions);
        assert_eq!(
            visible_magic_counter(&app),
            CatalogueCounter::Magic {
                cost: Some(24),
                next: Some(11)
            }
        );
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        assert_magic_phase(&app, CataloguePhase::Browse);
        assert_eq!(
            visible_magic_counter(&app),
            CatalogueCounter::Magic {
                cost: Some(8),
                next: Some(11)
            }
        );
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        assert_eq!(selection(&app).row, MenuRowId(2));
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(selection(&app).row, MenuRowId(2));
        {
            let providers = app.world().resource::<MenuProviders>();
            let confirmation = providers
                .projection(
                    MenuRoute::Magic,
                    sort_page(MagicCategory::White, MagicSortPage::Confirm),
                )
                .unwrap();
            assert_magic_phase(&app, CataloguePhase::SortConfirmation);
            assert_eq!(confirmation.title, "");
            assert!(confirmation.rows.iter().all(|row| row.help == "Sort list?"));
        }
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        assert_eq!(app.world().resource::<MagicState>().order, [1, 2]);
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_auto_sort_yes_orders_a_wide_white_list_and_returns_to_it() {
        let (mut app, mut rx) = sort_dispatch_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = vec![12, 1, 7, 2, 9, 13, 3, 93, 5];
        app.update();
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        // The confirm opens on No, as in the reference.
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let white = MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page(),
        };
        assert_eq!(kind(&app), Some(white), "Yes returns to the Magic List");
        let order = app.world().resource::<MagicState>().order.clone();
        let catalog = app.world().resource::<OriginalSpellCatalog>();
        let ranks: Vec<_> = order
            .iter()
            .map(|id| catalog.entry(SpellId(*id)).unwrap().sort_rank)
            .collect();
        assert!(
            ranks.windows(2).all(|pair| pair[0] <= pair[1]),
            "{order:?} {ranks:?}"
        );
        assert!(rx.try_recv().is_err());
    }
    /// Reference frame ws3: a chosen weapon skill takes the sub-target step like
    /// a job ability, and Enter on the target sends it.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_a_weapon_skill_takes_the_target_step_and_confirm_sends_it() {
        use kuluu_snapshot::EntityKind;
        let (mut app, mut rx) = canonical_app();
        {
            let ent = super::super::sub_target_pick_tests::ent;
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.weaponskills_known = vec![32];
            scene.snapshot.entities =
                vec![ent(7, EntityKind::Pc, 0.0), ent(9, EntityKind::Mob, 2.0)];
            scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
                target_id: 9,
                attack_issued: true,
            });
        }
        app.world_mut().resource_mut::<Target>().id = Some(9);
        app.update();
        root(&mut app, "Abilities");
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page: AbilityCategory::Weapon.page()
            })
        );
        press(&mut app, Key::Enter);
        let InputMode::SubTarget(state) = app.world().resource::<InputMode>() else {
            panic!("the weapon skill opens the target step");
        };
        assert_eq!(
            state.action,
            kuluu_render::input_mode::SubTargetAction::WeaponSkill(32)
        );
        assert_eq!(state.candidate, Some(9));
        assert!(state.provider_origin.is_some());
        assert!(rx.try_recv().is_err());
        press(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                target_id: 9,
                kind: ActionKind::Weaponskill { .. },
                ..
            }
        ));
    }
    /// Out of battle the reference prints the battle-only refusal on Enter
    /// and keeps the Weapon Skl. list open; no target step starts.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_a_weapon_skill_out_of_battle_is_refused_and_keeps_the_list() {
        use kuluu_snapshot::EntityKind;
        let (mut app, mut rx) = canonical_app();
        {
            let ent = super::super::sub_target_pick_tests::ent;
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.weaponskills_known = vec![32];
            scene.snapshot.entities =
                vec![ent(7, EntityKind::Pc, 0.0), ent(9, EntityKind::Mob, 2.0)];
        }
        app.world_mut().resource_mut::<Target>().id = Some(9);
        app.update();
        root(&mut app, "Abilities");
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        let list = Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: AbilityCategory::Weapon.page(),
        });
        assert_eq!(kind(&app), list);
        press(&mut app, Key::Enter);
        assert_eq!(kind(&app), list, "the list stays open");
        assert!(!matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_auto_sort_yes_with_tied_ranks_on_the_full_white_list_returns_to_it() {
        // The WHM99 White Magic list has spells of equal rank, which once refused the sort.
        let (mut app, mut rx) = sort_dispatch_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = {
            let cat = app.world().resource::<OriginalSpellCatalog>();
            (1..=1024u16)
                .rev()
                .filter(|id| {
                    cat.catalog()
                        .unwrap()
                        .metadata(SpellId(*id))
                        .is_ok_and(|m| {
                            m.magic_type == ffxi_dat::spell_info::MagicType::WhiteMagic
                                && m.required_levels_by_job[3] <= 99
                        })
                })
                .collect()
        };
        app.update();
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        // The confirm opens on No, as in the reference.
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let white = MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page(),
        };
        assert_eq!(kind(&app), Some(white), "Yes returns to the Magic List");
        let order = app.world().resource::<MagicState>().order.clone();
        let catalog = app.world().resource::<OriginalSpellCatalog>();
        let ranks: Vec<_> = order
            .iter()
            .map(|id| catalog.entry(SpellId(*id)).unwrap().sort_rank)
            .collect();
        assert!(
            ranks.windows(2).all(|pair| pair[0] <= pair[1]),
            "{order:?} {ranks:?}"
        );
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn ability_sort_pages_map_to_the_job_list_and_leave_other_lists_alone() {
        let job = AbilityCategory::Job.page();
        for kind in ABILITY_SORT_KINDS {
            let page = sort_page_of(job, kind);
            assert_eq!(ability_sort_page(page), Some(kind));
            assert!(is_sort_page(MenuRoute::Abilities, page));
        }
        assert_eq!(
            ability_focus_page(sort_page_of(job, MagicSortPage::Source)),
            Some(job)
        );
        assert_eq!(
            ability_focus_page(sort_page_of(job, MagicSortPage::Options)),
            None
        );
        assert!(sort_available(MenuRoute::Abilities, job));
        for other in [
            AbilityCategory::Weapon,
            AbilityCategory::Pet,
            AbilityCategory::Traits,
        ] {
            assert!(!sort_available(MenuRoute::Abilities, other.page()));
            assert_eq!(
                ability_sort_page(sort_page_of(other.page(), MagicSortPage::Source)),
                None
            );
        }
        assert!(!sort_available(MenuRoute::Abilities, MenuPageId::ROOT));
    }
    /// A command-data update (the server resends it after an equipment change)
    /// rebuilds the Weapon Skl. page without a relog.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_weapon_skill_page_rebuilds_when_the_known_set_changes() {
        let (mut app, _rx) = sort_dispatch_app();
        let rows = |app: &App| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, AbilityCategory::Weapon.page())
                .map(|page| page.rows.len())
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .weaponskills_known = vec![1];
        app.update();
        let before = rows(&app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .weaponskills_known = vec![1, 2, 3, 4];
        app.update();
        assert_eq!(rows(&app), Some(4));
        assert_ne!(before, rows(&app));
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_job_ability_options_open_on_the_sort_key_and_manual_move_persists() {
        let (mut app, mut rx) = sort_dispatch_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![16, 18];
        app.update();
        root(&mut app, "Abilities");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let job = AbilityCategory::Job.page();
        let at = |page| {
            Some(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page,
            })
        };
        assert_eq!(kind(&app), at(job));
        let first = selection(&app).row;
        // Weapon Skl. draws no Option box; Job Abil. draws the Manual row only.
        let models = app.world().resource::<CatalogueModels>();
        assert_eq!(
            models.abilities[&AbilityCategory::Weapon.page()].options,
            CatalogueOptions::None
        );
        assert_eq!(models.abilities[&job].options, CatalogueOptions::Manual);
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        let options = sort_page_of(job, MagicSortPage::Options);
        assert_eq!(kind(&app), at(options));
        let page = |app: &App, page| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, page)
                .unwrap()
                .clone()
        };
        assert_eq!(page(&app, options).title, "Manual Sort");
        assert_eq!(page(&app, options).rows[0].label, "Manual");
        assert_eq!(
            page(&app, options).rows[0].help,
            "Manually rearrange abilities."
        );
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let source = sort_page_of(job, MagicSortPage::Source);
        assert_eq!(kind(&app), at(source));
        assert_eq!(
            page(&app, source).rows[0].help,
            "Select an ability to move."
        );
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let destination = sort_page_of(job, MagicSortPage::Destination);
        assert_eq!(kind(&app), at(destination));
        assert_eq!(
            page(&app, destination).rows[0].help,
            "Select an ability to switch places with."
        );
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(app.world().resource::<AbilityState>().order[&job], [18, 16]);
        assert_eq!(kind(&app), at(source));
        assert_ne!(selection(&app).row, first);
        // Cancel returns through the Option box to the list, which keeps the order.
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(kind(&app), at(job));
        assert_eq!(app.world().resource::<AbilityState>().order[&job], [18, 16]);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_three_row_rank_and_manual_insertions_use_real_keyboard_without_actions() {
        let (mut app, mut rx) = sort_dispatch_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = vec![12, 13, 93];
        app.update();
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
        assert_eq!(selection(&app).row, MenuRowId(93));
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(app.world().resource::<MagicState>().order, [12, 13, 93]);
        assert_eq!(selection(&app).row, MenuRowId(93));
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
        assert_eq!(selection(&app).row, MenuRowId(93));
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        for _ in 0..3 {
            sort_key(&mut app, Key::Escape, KeyCode::Escape);
        }
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
        sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
        assert_eq!(selection(&app).row, MenuRowId(2));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
    fn canonical_sort_pointer_pickup_cancel_stale_request_and_source_loss_never_cast() {
        use kuluu_render::hud::menu::MenuRowActivated;
        let (mut app, mut rx) = sort_dispatch_app();
        root(&mut app, "Magic");
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        sort_key(&mut app, Key::Enter, KeyCode::Enter);
        let origin = selection(&app).projection;
        let simultaneous_spell = selection(&app);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(simultaneous_spell),
            });
        app.world_mut()
            .resource_mut::<Messages<CatalogueSortRequested>>()
            .write(CatalogueSortRequested {
                projection: origin,
                cancel: false,
            });
        app.update();
        let manual = {
            let providers = app.world().resource::<MenuProviders>();
            let page = providers
                .projection(
                    MenuRoute::Magic,
                    sort_page(MagicCategory::White, MagicSortPage::Options),
                )
                .unwrap();
            MenuRowSelection {
                projection: page.key,
                row: MenuRowId(2),
            }
        };
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 1,
                provider: Some(manual),
            });
        app.update();
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: sort_page(MagicCategory::White, MagicSortPage::Source)
            })
        );
        let picked = selection(&app);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(picked),
            });
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic
                [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
                .manual_picked,
            Some(MenuRowId(1))
        );
        sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(selection(&app).row, MenuRowId(2));
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic
                [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
                .manual_picked,
            Some(MenuRowId(1))
        );
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
        assert_eq!(
            app.world().resource::<CatalogueModels>().magic
                [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
                .manual_picked,
            None
        );
        assert!(app.world().resource::<MagicState>().sort.picked.is_none());
        assert_eq!(app.world().resource::<MagicState>().order, [1, 2]);
        assert_eq!(selection(&app).row, MenuRowId(2));
        app.world_mut()
            .resource_mut::<Messages<CatalogueSortRequested>>()
            .write(CatalogueSortRequested {
                projection: origin,
                cancel: false,
            });
        app.update();
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: sort_page(MagicCategory::White, MagicSortPage::Source)
            })
        );
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = None;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<MagicState>().sort.picked.is_none());
        assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn context_distinguishes_text_and_content_epochs_without_changing_actor_or_zone() {
        let mut snapshot = SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            ..Default::default()
        };
        let initial =
            current_context(&snapshot, 1, 2, Some(CatalogueArtIdentity::default())).unwrap();
        assert_ne!(
            Some(initial),
            current_context(&snapshot, 1, 3, Some(CatalogueArtIdentity::default()))
        );
        assert_ne!(
            Some(initial),
            current_context(&snapshot, 2, 2, Some(CatalogueArtIdentity::default()))
        );
        assert!(current_context(&snapshot, 1, 2, None).is_none());
        assert_ne!(
            Some(initial),
            current_context(
                &snapshot,
                1,
                2,
                Some(CatalogueArtIdentity {
                    generation: 1,
                    ..Default::default()
                })
            )
        );
        snapshot.stage = Stage::Disconnected;
        assert!(current_context(&snapshot, 1, 2, Some(CatalogueArtIdentity::default())).is_none());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
    fn canonical_text_omission_keeps_routes_owned_unready_without_poisoning_content() {
        let (mut app, mut rx) = catalogue_app(true, true, true);
        install_canonical_fixture_with_text(&mut app, false);
        app.update();
        assert!(app
            .world()
            .resource::<OriginalSpellCatalog>()
            .catalog()
            .is_ok());
        assert!(app
            .world()
            .resource::<OriginalCommandText>()
            .table()
            .is_ok());
        for (route, label) in [
            (MenuRoute::Magic, "Magic"),
            (MenuRoute::Abilities, "Abilities"),
        ] {
            root(&mut app, label);
            press(&mut app, Key::Enter);
            assert_eq!(kind(&app), Some(MenuKind::Root));
            let providers = app.world().resource::<MenuProviders>();
            assert!(providers.owner(route).is_some());
            assert!(providers.projection(route, MenuPageId::ROOT).is_none());
        }
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
    fn canonical_text_projection_and_source_loss_retire_target_origins() {
        let (mut app, mut rx) = canonical_app();
        app.update();
        for (route, title, hints) in [
            (
                MenuRoute::Magic,
                CatalogueHeaderLiteral::MagicList,
                MagicCategory::ALL
                    .into_iter()
                    .map(magic_help)
                    .collect::<Vec<_>>(),
            ),
            (
                MenuRoute::Abilities,
                CatalogueHeaderLiteral::Abilities,
                AbilityCategory::ALL
                    .into_iter()
                    .map(ability_help)
                    .collect::<Vec<_>>(),
            ),
        ] {
            let providers = app.world().resource::<MenuProviders>();
            let text = app.world().resource::<OriginalCatalogueText>();
            let page = providers.projection(route, MenuPageId::ROOT).unwrap();
            let models = app.world().resource::<CatalogueModels>();
            assert_eq!(
                models.page(route, MenuPageId::ROOT).unwrap().phase,
                CataloguePhase::Categories
            );
            assert_eq!(page.title, text.header(title).unwrap());
            assert_eq!(page.rows.len(), hints.len());
            for (row, hint) in page.rows.iter().zip(hints) {
                assert_eq!(row.help, text.help(hint).unwrap());
            }
        }
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let old_selection = selection(&app);
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        let replacement = ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
            .unwrap()
            .with_overlays(Vec::new());
        let source = std::sync::Arc::new(replacement);
        app.world_mut()
            .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
            .0 = Some(source.clone());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(source);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(old_selection)
            .is_err());
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let replacement_selection = selection(&app);
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        let source = app
            .world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0
            .take()
            .unwrap();
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(old_selection)
            .is_err());
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(replacement_selection)
            .is_err());
        assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(source);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(old_selection)
            .is_err());
        assert_eq!(
            app.world()
                .resource::<MagicState>()
                .context
                .unwrap()
                .text_generation,
            4
        );
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_catalogues_project_real_rows_refuse_mp_and_preserve_target_continuations() {
        let (mut app, mut rx) = canonical_app();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        let selected = selection(&app);
        assert_eq!(selected.row, MenuRowId(1));
        let page = app
            .world()
            .resource::<CatalogueModels>()
            .magic
            .get(&MagicCategory::White.page())
            .unwrap();
        assert_eq!(page.dim, [false, true]);
        press(&mut app, Key::ArrowDown);
        assert_eq!(selection(&app).row, MenuRowId(2));
        press(&mut app, Key::Enter);
        assert_eq!(selection(&app).row, MenuRowId(2));
        assert_eq!(
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .last()
                .unwrap()
                .text,
            "Not enough MP."
        );
        assert!(rx.try_recv().is_err());
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        press(&mut app, Key::Escape);
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert!(rx.try_recv().is_err());
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                target_id: 7,
                kind: ActionKind::CastMagic { spell_id: 1, .. },
                ..
            }
        ));
        assert!(rx.try_recv().is_err());
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MenuPageId::ROOT
            })
        );
        root(&mut app, "Abilities");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Traits.page())
            .unwrap()
            .rows
            .is_empty());
        press(&mut app, Key::Escape);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        let entry = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .unwrap();
        assert_eq!(entry.rows[0].label, "Mighty Strikes");
        press(&mut app, Key::Escape);
        press(&mut app, Key::Escape);
        press(&mut app, Key::Enter);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!()
        };
        assert_eq!(stack.current().unwrap().cursor, 1);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_traits_known = Some(vec![23]);
        app.update();
        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        assert_eq!(selection(&app).row, MenuRowId(1559));
        press(&mut app, Key::Enter);
        assert_eq!(selection(&app).row, MenuRowId(1559));
        assert_eq!(
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .last()
                .unwrap()
                .text,
            "Job traits are always active."
        );
        assert!(rx.try_recv().is_err());
    }
    /// The return to Commands, the remembered row and the recast refusal the
    /// reference showed (docs/mighty-strikes-menu-observations.json).
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_an_ability_returns_to_commands_and_refuses_while_on_recast() {
        let (mut app, mut rx) = canonical_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![18, 16];
        app.update();
        root(&mut app, "Abilities");
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        let used = selection(&app).row;
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        press(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                kind: ActionKind::JobAbility { .. },
                ..
            }
        ));
        assert_eq!(kind(&app), Some(MenuKind::Root));

        let MenuRowAction::Domain(ability) = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .unwrap()
            .rows
            .iter()
            .find(|row| row.id == used)
            .unwrap()
            .action
        else {
            panic!("an ability row")
        };
        let recast = ffxi_vocab::recast::ability_recast_id(ability.0 as u16).unwrap();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .ability_recasts = vec![(recast, kuluu_snapshot::recast_now_unix() + 60)];
        app.update();
        // Abilities reopens on Job Abil., and the list on the ability used.
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert_eq!(selection(&app).row, used);
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        assert_eq!(
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .last()
                .unwrap()
                .text,
            ABILITY_RECAST_REFUSAL
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_source_loss_stale_pointer_membership_and_provider_omission_are_qualified() {
        let (mut app, mut rx) = canonical_app();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        let stale = selection(&app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = vec![2];
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(2));
        app.world_mut().resource_mut::<Probe>().pointer = Some(stale);
        app.update();
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(_)
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known_received = false;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .owner(MenuRoute::Magic)
            .is_some());
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .is_none());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known_received = true;
        app.update();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        let before = selection(&app);
        let replacement =
            ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
                .unwrap()
                .with_overlays(Vec::new());
        let source = std::sync::Arc::new(replacement);
        app.world_mut()
            .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
            .0 = Some(source.clone());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(source);
        app.update();
        assert_ne!(selection(&app).projection, before.projection);
        app.world_mut()
            .resource_mut::<CataloguePresentationAvailable>()
            .magic = false;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_none());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn existing_sender_receipt_distinguishes_enqueue_and_channel_failure() {
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(7);
        scene.snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
            7,
            kuluu_snapshot::EntityKind::Pc,
            0.0,
        )];
        let entities = scene.snapshot.entities.clone();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let send = |scene: &mut SceneState, tx: &tokio::sync::mpsc::Sender<AgentCommand>| {
            dispatch_dynamic_menu_action(
                kuluu_render::hud::menu::DynamicMenuAction::CastSpell { spell_id: 1 },
                Some(7),
                scene.snapshot.self_pos.pos,
                &entities,
                tx,
                scene,
                None,
            )
        };
        assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::Submitted);
        assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::NotSubmitted);
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                target_id: 7,
                kind: ActionKind::CastMagic { spell_id: 1, .. },
                ..
            }
        ));
        assert!(rx.try_recv().is_err());
        drop(rx);
        assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::NotSubmitted);
    }
    #[test]
    fn shared_coordinator_clears_only_owned_stale_target_checkpoints() {
        for loss in 0..5 {
            let (mut app, mut rx) = catalogue_app(true, false, false);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.stage = Stage::InZone;
                scene.snapshot.self_char_id = Some(7);
            }
            app.update();
            let key = {
                let mut providers = app.world_mut().resource_mut::<MenuProviders>();
                providers.register(MenuRoute::Magic, MAGIC).unwrap();
                providers
                    .publish(
                        MenuRoute::Magic,
                        MAGIC,
                        MagicCategory::White.page(),
                        MenuVerticalPolicy::Wrap,
                        "Magic List".into(),
                        vec![row(
                            1,
                            "Cure",
                            "Help",
                            MenuRowAction::Domain(MenuActionId(1)),
                        )],
                    )
                    .unwrap()
            };
            let mut picker = kuluu_render::input_mode::SubTargetState::open(
                kuluu_render::input_mode::SubTargetAction::Spell(1),
                0,
                InputMode::World,
            );
            picker.provider_origin = Some(kuluu_render::input_mode::ProviderTargetOrigin {
                selection: MenuRowSelection {
                    projection: key,
                    row: MenuRowId(1),
                },
                self_id: 7,
                zone_generation: 0,
                confirm_to: Some(MenuStack::root()),
            });
            app.insert_resource(InputMode::SubTarget(picker.clone()));
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::SubTarget(_)
            ));
            match loss {
                0 => {
                    app.world_mut()
                        .resource_mut::<MenuProviders>()
                        .clear_page(MenuRoute::Magic, MagicCategory::White.page());
                }
                1 => {
                    app.world_mut()
                        .remove_resource::<ProviderMenuInputAvailable>();
                }
                2 => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .zone_generation += 1;
                }
                3 => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_char_id = Some(8);
                }
                _ => {
                    app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                        Stage::Disconnected;
                }
            }
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(rx.try_recv().is_err());
            picker.provider_origin = None;
            app.insert_resource(InputMode::SubTarget(picker));
            app.update();
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::SubTarget(_)
            ));
        }
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
    fn canonical_magic_focus_survives_real_keyboard_and_pointer_category_and_world_roundtrips() {
        use super::super::provider_menu::tests::{dispatch_app, enter};
        use kuluu_render::hud::menu::MenuRowActivated;
        use kuluu_render::hud::menu_navigation::MenuProviderHovered;
        let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
            .add_message::<MenuRowActivated>()
            .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
            .add_systems(
                Update,
                mouse_nav_dispatch_system
                    .in_set(NativeProviderMenuSet::Dispatch)
                    .after(text_input_system),
            );
        install_canonical_fixture(&mut app);
        let key = |app: &mut App, logical, physical| {
            enter(app, logical, physical);
            app.update();
        };
        root(&mut app, "Magic");
        key(&mut app, Key::Enter, KeyCode::Enter);
        key(&mut app, Key::Enter, KeyCode::Enter);
        key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        assert_eq!(selection(&app).row, MenuRowId(2));
        key(&mut app, Key::Escape, KeyCode::Escape);
        key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
        key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::Black.page()
            })
        );
        key(&mut app, Key::Escape, KeyCode::Escape);
        key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
        key(&mut app, Key::Enter, KeyCode::Enter);
        assert_eq!(selection(&app).row, MenuRowId(2));
        for _ in 0..3 {
            key(&mut app, Key::Escape, KeyCode::Escape);
        }
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        root(&mut app, "Magic");
        key(&mut app, Key::Enter, KeyCode::Enter);
        let white = selection(&app);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(white),
            });
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(2));
        let first = {
            let providers = app.world().resource::<MenuProviders>();
            let page = providers
                .projection(MenuRoute::Magic, MagicCategory::White.page())
                .unwrap();
            MenuRowSelection {
                projection: page.key,
                row: MenuRowId(1),
            }
        };
        app.world_mut()
            .resource_mut::<Messages<MenuProviderHovered>>()
            .write(MenuProviderHovered(first));
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(1));
        key(&mut app, Key::Escape, KeyCode::Escape);
        let white = selection(&app);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(white),
            });
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
    fn missing_ability_source_preserves_magic_memory_and_active_stable_focus() {
        let (mut app, mut rx) = catalogue_app(true, true, true);
        install_canonical_fixture_sources(&mut app, true, false);
        assert!(!app.world().contains_resource::<OriginalCommandText>());
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        let focused = selection(&app);
        assert_eq!(focused.row, MenuRowId(2));
        app.update();
        assert_eq!(
            app.world().resource::<CatalogueCategoryMemory>().focus,
            Some(focused)
        );
        assert_eq!(
            app.world()
                .resource::<CatalogueCategoryMemory>()
                .magic
                .get(&MagicCategory::White.page()),
            Some(&MenuRowId(2))
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = vec![2];
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(2));
        assert_ne!(selection(&app).projection, focused.projection);
        assert_eq!(
            app.world().resource::<CatalogueCategoryMemory>().focus,
            Some(selection(&app))
        );
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("Magic menu closed");
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .is_none());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
    fn canonical_magic_focus_prunes_removed_members_and_clears_on_qualification_and_source_loss() {
        let (mut app, mut rx) = canonical_app();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::ArrowDown);
        assert_eq!(selection(&app).row, MenuRowId(2));
        press(&mut app, Key::Escape);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known = vec![1];
        app.update();
        assert!(!app
            .world()
            .resource::<CatalogueCategoryMemory>()
            .magic
            .contains_key(&MagicCategory::White.page()));
        press(&mut app, Key::Enter);
        assert_eq!(selection(&app).row, MenuRowId(1));
        press(&mut app, Key::Escape);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known_received = false;
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueCategoryMemory>()
            .magic
            .is_empty());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .spells_known_received = true;
        app.update();
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Escape);
        assert!(!app
            .world()
            .resource::<CatalogueCategoryMemory>()
            .magic
            .is_empty());
        let root = ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
            .unwrap()
            .with_overlays(Vec::new());
        let source = std::sync::Arc::new(root);
        app.world_mut()
            .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
            .0 = Some(source.clone());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(source);
        app.update();
        assert!(app
            .world()
            .resource::<CatalogueCategoryMemory>()
            .magic
            .is_empty());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn canonical_real_keyboard_and_mouse_dispatch_do_not_reuse_catalogue_confirmation() {
        use super::super::provider_menu::tests::{dispatch_app, enter};
        use kuluu_render::hud::menu::MenuRowActivated;
        let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
            .add_message::<MenuRowActivated>()
            .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
            .add_systems(
                Update,
                mouse_nav_dispatch_system
                    .in_set(NativeProviderMenuSet::Dispatch)
                    .after(text_input_system),
            );
        install_canonical_fixture(&mut app);
        root(&mut app, "Magic");
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.update();
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MenuPageId::ROOT
            })
        );
        assert!(rx.try_recv().is_err());
        let category_press = selection(&app);
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(category_press),
            });
        app.update();
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        assert!(rx.try_recv().is_err());
        let stale = selection(&app);
        let old_context = app.world().resource::<MagicState>().context.unwrap();
        let replacement = ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
            .unwrap()
            .with_overlays(Vec::new());
        let source = std::sync::Arc::new(replacement);
        app.world_mut()
            .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
            .0 = Some(source.clone());
        app.world_mut()
            .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
            .0 = Some(source);
        app.update();
        let new_context = app.world().resource::<MagicState>().context.unwrap();
        assert_ne!(old_context.text_generation, new_context.text_generation);
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .resolve(stale)
            .is_err());
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(stale),
            });
        app.update();
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        assert!(rx.try_recv().is_err());
        let selected = selection(&app);
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(selected),
            });
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        assert!(rx.try_recv().is_err());
        enter(&mut app, Key::Escape, KeyCode::Escape);
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert!(app.world().resource::<Target>().id.is_none());
        assert!(rx.try_recv().is_err());
        app.world_mut().resource_mut::<Target>().id = Some(7);
        let selected = selection(&app);
        app.world_mut()
            .resource_mut::<Messages<MenuRowActivated>>()
            .write(MenuRowActivated {
                slot: 0,
                provider: Some(selected),
            });
        app.update();
        enter(&mut app, Key::Escape, KeyCode::Escape);
        app.update();
        assert_eq!(selection(&app).row, MenuRowId(1));
        assert_eq!(app.world().resource::<Target>().id, Some(7));
        assert!(rx.try_recv().is_err());
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        assert!(rx.try_recv().is_err());
        enter(&mut app, Key::Enter, KeyCode::Enter);
        app.update();
        assert!(matches!(
            rx.try_recv().unwrap(),
            AgentCommand::Action {
                kind: ActionKind::CastMagic { spell_id: 1, .. },
                ..
            }
        ));
        assert!(rx.try_recv().is_err());
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MenuPageId::ROOT
            })
        );
    }
    #[test]
    fn group_constituents_can_omit_each_native_or_render_catalogue_independently() {
        use super::super::provider_menu::NativeCommandMenuPlugins;
        use bevy::app::PluginGroup;
        use kuluu_render::hud::catalogue_menu::{
            AbilityMenuPresentationPlugin, MagicMenuPresentationPlugin,
        };
        for omitted in 0..7 {
            let mut app = App::new();
            app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
                .init_state::<AppPhase>()
                .init_resource::<InputMode>()
                .init_resource::<Assets<Image>>();
            let mut group = NativeCommandMenuPlugins.build();
            match omitted {
                0 => group = group.disable::<MagicMenuPlugin>(),
                1 => group = group.disable::<AbilityMenuPlugin>(),
                2 => group = group.disable::<MagicMenuPresentationPlugin>(),
                3 => group = group.disable::<AbilityMenuPresentationPlugin>(),
                4 => {
                    group = group
                        .disable::<kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin>()
                }
                5 => group = group.disable::<kuluu_render::catalogue_art::CatalogueArtPlugin>(),
                _ => {
                    group = group
                        .disable::<kuluu_render::catalogue_panel_gate::CataloguePanelGatePlugin>()
                }
            };
            app.add_plugins(group);
            app.update();
            let providers = app.world().resource::<MenuProviders>();
            assert_eq!(providers.owner(MenuRoute::Magic).is_some(), omitted != 0);
            assert_eq!(
                providers.owner(MenuRoute::Abilities).is_some(),
                omitted != 1
            );
            let available = app.world().resource::<CataloguePresentationAvailable>();
            assert_eq!(available.magic, omitted != 2);
            assert_eq!(available.abilities, omitted != 3);
            assert!(providers
                .projection(MenuRoute::Magic, MenuPageId::ROOT)
                .is_none());
            assert!(providers
                .projection(MenuRoute::Abilities, MenuPageId::ROOT)
                .is_none());
        }
    }
    #[test]
    fn sampled_next_requires_current_actor_zone_and_source_without_a_second_clock() {
        let mut snapshot = SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_id: Some(231),
            ..default()
        };
        assert_eq!(spell_next(&snapshot, 1), None);
        snapshot.spell_recasts = Some(kuluu_snapshot::SpellRecastSnapshot {
            actor_id: 7,
            zone_id: 231,
            epoch: 1,
            revision: 1,
            source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
            entries: vec![],
        });
        assert_eq!(spell_next(&snapshot, 1), Some(0));
        snapshot
            .spell_recasts
            .as_mut()
            .unwrap()
            .entries
            .push(kuluu_snapshot::SpellRecastEntry {
                spell_id: 1,
                state: kuluu_snapshot::SpellRecastState::Received {
                    next_seconds: 5,
                    basis: kuluu_snapshot::SpellRecastBasis::ReceivedDuration,
                },
            });
        assert_eq!(spell_next(&snapshot, 1), Some(5));
        snapshot.self_char_id = Some(8);
        assert_eq!(spell_next(&snapshot, 1), None);
        snapshot.self_char_id = Some(7);
        snapshot.zone_id = Some(232);
        assert_eq!(spell_next(&snapshot, 1), None);
        snapshot.zone_id = Some(231);
        snapshot.spell_recasts.as_mut().unwrap().source =
            kuluu_snapshot::SpellRecastSource::MissingSource;
        assert_eq!(spell_next(&snapshot, 1), None);
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and ordinary font assets"]
    fn canonical_ordinary_glyph_loss_falls_back_to_owned_lists_and_restoration_retires_origins() {
        use kuluu_render::catalogue_art::{
            CatalogueArt, CatalogueOrdinaryFace, CatalogueOrdinaryFaceSelection,
        };
        let (mut app, mut rx) = canonical_app();
        app.add_plugins(kuluu_render::hud::catalogue_menu::CatalogueOrdinaryTypographyPlugin);
        app.update();
        let before = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap()
            .key;
        let image = app
            .world()
            .resource::<CatalogueArt>()
            .ordinary_glyph(Some(CatalogueOrdinaryFace::OctoberEnglish), 'C')
            .unwrap()
            .element
            .parts()[0]
            .prepared
            .image
            .clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        app.update();
        // An overlay font that fails its content check leaves the same state:
        // the lists stay published and the shared menu list draws them.
        let providers = app.world().resource::<MenuProviders>();
        for (route, page) in [
            (MenuRoute::Magic, MenuPageId::ROOT),
            (MenuRoute::Magic, MagicCategory::White.page()),
            (MenuRoute::Abilities, MenuPageId::ROOT),
            (MenuRoute::Abilities, AbilityCategory::Job.page()),
        ] {
            assert_eq!(
                providers
                    .projection(route, page)
                    .map(|projection| projection.presentation.surface),
                Some(MenuSurface::Generic),
                "{route:?} {page:?}"
            );
        }
        let models = app.world().resource::<CatalogueModels>();
        assert!(!models.magic.contains_key(&MenuPageId::ROOT));
        assert!(!models.magic.contains_key(&MagicCategory::White.page()));
        assert!(!models.abilities.contains_key(&AbilityCategory::Job.page()));
        assert!(providers
            .resolve(MenuRowSelection {
                projection: before,
                row: MenuRowId(1)
            })
            .is_err());
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        press(&mut app, Key::Enter);
        assert_eq!(
            kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page()
            })
        );
        app.insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        app.update();
        let after = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap();
        assert_eq!(after.presentation.surface, MenuSurface::FeatureOwned);
        assert_ne!(before, after.key);
        app.world_mut()
            .remove_resource::<CatalogueOrdinaryFaceSelection>();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .is_some());
        assert!(rx.try_recv().is_err());
    }

    fn observed_pet_kinds(ordinal: u16) -> Option<(u8, Option<u8>)> {
        Some(match ordinal - JOB_ORDINAL_BASE {
            69..=73 | 225 | 281 | 282 => (KIND_PET_COMMAND, None),
            // Ready groups ready moves; Reward and Call Beast are plain job abilities.
            251 => (KIND_PET_COMMAND, Some(18)),
            _ => (1, None),
        })
    }

    #[test]
    fn pet_command_rows_need_a_pet_and_follow_the_observed_order() {
        let known = [16, 281, 73, 69, 85, 225, 251, 72, 282, 70, 71, 78];
        assert!(pet_command_ordinals(false, &known, &[3], observed_pet_kinds).is_empty());
        let names: Vec<_> = pet_command_ordinals(true, &known, &[], observed_pet_kinds)
            .into_iter()
            .map(|ordinal| ordinal - JOB_ORDINAL_BASE)
            .collect();
        // Spur, Run Wild, Fight, Heel, Leave, Sic, Stay, Snarl.
        assert_eq!(names, [281, 282, 69, 70, 71, 72, 73, 225]);
        assert_eq!(
            pet_command_ordinals(true, &[70, 69], &[3], observed_pet_kinds),
            [
                JOB_ORDINAL_BASE + 69,
                JOB_ORDINAL_BASE + 70,
                PET_ORDINAL_BASE + 3
            ]
        );
    }

    #[test]
    fn pet_command_rows_act_on_the_job_ability_id() {
        assert_eq!(
            pet_ordinal_origin(JOB_ORDINAL_BASE + 73),
            (AbilityCategory::Job, 73)
        );
        assert_eq!(
            pet_ordinal_origin(PET_ORDINAL_BASE + 3),
            (AbilityCategory::Pet, 3)
        );
        assert_eq!(
            command_row_namespaces(AbilityCategory::Job, 73)
                .unwrap()
                .text,
            CommandOrdinal(JOB_ORDINAL_BASE + 73)
        );
    }

    #[test]
    fn mount_rows_follow_mount_number_order_with_help() {
        let names = ["Chocobo", "Raptor", "Tiger"];
        let help = [
            "Calls forth your personal chocobo.",
            "Calls forth a raptor.",
            "Calls forth a tiger.",
        ];
        let text = |id: u8| {
            let at = usize::from(id);
            Some((*names.get(at)?, *help.get(at)?))
        };
        // Unsorted, repeated and uninstalled mount numbers.
        let rows = mount_rows(text, &[2, 0, 1, 0, 60]);
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.label.as_str(), r.help.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Chocobo", "Calls forth your personal chocobo."),
                ("Raptor", "Calls forth a raptor."),
                ("Tiger", "Calls forth a tiger."),
            ]
        );
        assert_eq!(
            rows.iter().map(|r| r.action).collect::<Vec<_>>(),
            [0, 1, 2].map(|id| MenuRowAction::Domain(MenuActionId(id)))
        );
        assert!(rows.iter().all(|r| r.enabled));
        assert!(mount_rows(text, &[]).is_empty());
    }

    fn mount_scene() -> SceneState {
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(17);
        scene.snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
            17,
            kuluu_snapshot::EntityKind::Pc,
            0.0,
        )];
        scene
    }

    #[test]
    fn mount_enter_sends_the_self_targeted_mount_action_once_per_refusal_window() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = mount_scene();
        let mut mount = MountUse::default();
        request_mount(&mut mount, &mut scene, &tx, 9);
        let Ok(AgentCommand::Action {
            target_id,
            kind: ActionKind::Mount { mount_id },
            ..
        }) = rx.try_recv()
        else {
            panic!("no mount action")
        };
        assert_eq!((target_id, mount_id), (17, 9));
        assert!(mount.sent.is_some());
        assert!(rx.try_recv().is_err());
        // A refusal inside the window drops the repeat without a packet.
        mount.refused_at = Some(std::time::Instant::now());
        request_mount(&mut mount, &mut scene, &tx, 9);
        assert!(rx.try_recv().is_err());
        // After the window the request goes out again.
        mount.refused_at = std::time::Instant::now()
            .checked_sub(MOUNT_REFUSAL_REPEAT_WINDOW + std::time::Duration::from_secs(1));
        request_mount(&mut mount, &mut scene, &tx, 0);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                kind: ActionKind::Mount { mount_id: 0 },
                ..
            })
        ));
    }

    fn mount_outcome_app(levels: usize) -> App {
        let mut app = App::new();
        let mut stack = kuluu_render::input_mode::MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: MenuPageId::ROOT,
        });
        // The Mount row of the submenu.
        stack.current_mut().unwrap().cursor = 4;
        if levels > 2 {
            stack.push(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page: AbilityCategory::Mount.page(),
            });
        }
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(mount_scene())
            .init_resource::<AbilityState>()
            .add_systems(Update, mount_outcome);
        app.world_mut().resource_mut::<AbilityState>().mount.sent = Some(MountSent {
            at: std::time::Instant::now(),
            chat_seen: 0,
        });
        app
    }

    fn submenu_focus(app: &App) -> (Option<MenuKind>, usize) {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu closed")
        };
        (
            stack.current().map(|level| level.kind),
            stack.current().unwrap().cursor,
        )
    }

    #[test]
    fn mounted_status_closes_the_list_with_focus_on_the_mount_row() {
        let mut app = mount_outcome_app(3);
        app.update();
        assert!(matches!(
            submenu_focus(&app).0,
            Some(MenuKind::Provided { page, .. }) if page == AbilityCategory::Mount.page()
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = STATUS_MOUNTED;
        app.update();
        assert_eq!(
            submenu_focus(&app),
            (
                Some(MenuKind::Provided {
                    route: MenuRoute::Abilities,
                    page: MenuPageId::ROOT
                }),
                4
            )
        );
        assert!(app.world().resource::<AbilityState>().mount.sent.is_none());
    }

    #[test]
    fn server_refusal_keeps_the_list_and_starts_the_repeat_window() {
        let mut app = mount_outcome_app(3);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.chat.push(kuluu_snapshot::ChatLine {
                channel: kuluu_snapshot::ChatChannel::GameMessage {
                    log_mode: Some(MOUNT_REFUSAL_LOG_MODE),
                },
                ..kuluu_render::snapshot::system_chat_line(
                    "That action cannot be used in this area.".into(),
                )
            });
        }
        app.update();
        let state = app.world().resource::<AbilityState>();
        assert!(state.mount.sent.is_none());
        assert!(state.mount.refused_at.is_some());
        assert!(matches!(
            submenu_focus(&app).0,
            Some(MenuKind::Provided { page, .. }) if page == AbilityCategory::Mount.page()
        ));
    }

    #[test]
    fn earlier_chat_lines_are_not_a_refusal() {
        let mut snapshot = SceneSnapshot {
            chat_base_seq: 10,
            ..Default::default()
        };
        snapshot.chat.push(kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(MOUNT_REFUSAL_LOG_MODE),
            },
            ..kuluu_render::snapshot::system_chat_line("old".into())
        });
        assert!(mount_refused_since(&snapshot, 10));
        assert!(!mount_refused_since(&snapshot, 11));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
    fn canonical_mount_and_pet_command_lists_use_the_install_text() {
        let (mut app, _rx) = canonical_app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.mounts_known = Some(vec![1, 0]);
            scene.snapshot.job_abilities_known = vec![73, 281, 16, 69];
            scene.snapshot.self_pet_targid = Some(0x0111);
        }
        app.update();
        let rows = |app: &App, category: AbilityCategory| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, category.page())
                .unwrap()
                .rows
                .iter()
                .map(|r| (r.label.clone(), r.help.clone()))
                .collect::<Vec<_>>()
        };
        let mounts = rows(&app, AbilityCategory::Mount);
        assert_eq!(mounts[0].0, "Chocobo");
        assert_eq!(mounts[0].1, "Calls forth your personal chocobo.");
        assert_eq!(mounts[1].0, "Raptor");
        let pet = rows(&app, AbilityCategory::Pet);
        assert_eq!(
            pet.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
            ["Spur", "Fight", "Stay"]
        );
        assert_eq!(pet[0].1, "Grants \"Store TP\" effect to pets.");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pet_targid = None;
        app.update();
        assert!(rows(&app, AbilityCategory::Pet).is_empty());
    }
}

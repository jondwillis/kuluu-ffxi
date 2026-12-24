//! The Customization row a monipulator's main menu has in place of Equipment,
//! its submenu and the Species list. Rows, help lines and the request rules
//! are in docs/monstrosity-research-20261202.md and Bead
//! kuluu-next-f6s0.27.23.
//!
//! Species is built here. Faculties and Naming only emit a
//! `ProviderMenuAction` with [`FACULTIES_ACTION`] or [`NAMING_ACTION`]; their
//! owners (kuluu-next-f6s0.27.23.3 and .7) read it.

use bevy::prelude::*;
use ffxi_dat::monipulator::{open_species_order, MonipulatorTable, VARIANT_BASE};
use ffxi_proto::monstrosity::MonstrosityEdit;
use kuluu_render::hud::command_menu::CommandMenuContextSet;
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuVerticalPolicy,
    ProviderMenuInputAvailable,
};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{MonsterRoster, SceneSnapshot, Stage};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::input::CommandTx;
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-monstrosity-customization");

pub const SPECIES_PAGE: MenuPageId = MenuPageId(1);

const SPECIES_ROW: MenuRowId = MenuRowId(1);
const FACULTIES_ROW: MenuRowId = MenuRowId(2);
const NAMING_ROW: MenuRowId = MenuRowId(3);
pub const FACULTIES_ACTION: MenuActionId = MenuActionId(1);
pub const NAMING_ACTION: MenuActionId = MenuActionId(2);

/// DAT 55651 entries: the help of Species, Faculties and Naming, and of the
/// family filter row.
const SPECIES_HELP: u16 = 701;
const FACULTIES_HELP: u16 = 702;
const NAMING_HELP: u16 = 703;
const FILTER_HELP: u16 = 707;
/// DAT 55652 entry taken for the filter row's label; the binding is not proven.
const FILTER_LABEL: u16 = 105;
/// Species code 0 is never listed, so the filter row can use its id.
const FILTER_ROW: MenuRowId = MenuRowId(0);

/// The Feretory, the only zone where the reference sends a request.
const FERETORY_ZONE: u16 = 285;
/// The reference holds the next request for 30 ticks, taken as 30 per second.
const SEND_DEBOUNCE_SECS: f32 = 1.0;

pub struct MonstrosityCustomizationPlugin;

impl Plugin for MonstrosityCustomizationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Customization, OWNER)
            .expect("Customization requires one route owner");
        app.init_resource::<SpeciesData>()
            .init_resource::<SpeciesRequest>()
            .add_message::<ProviderMenuAction>()
            .add_systems(
                Update,
                load_species.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    project_root_rows.in_set(CommandMenuContextSet),
                    publish.in_set(MenuNavigationSet::Providers),
                    request_species.in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

/// The install's species records and list order. Empty without an install.
#[derive(Resource, Default)]
struct SpeciesData {
    table: MonipulatorTable,
    order: Vec<u16>,
}

/// The chosen species not yet sent, and the time left before the next send.
#[derive(Resource, Default)]
struct SpeciesRequest {
    pending: Option<u16>,
    cooldown: f32,
    zone_generation: u64,
}

fn load_species(root: Res<DatRootRes>, mut data: ResMut<SpeciesData>) {
    let root = root.get();
    data.table = root.and_then(MonipulatorTable::open).unwrap_or_default();
    data.order = root.and_then(open_species_order).unwrap_or_default();
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut request: ResMut<SpeciesRequest>,
    dynamic: Option<ResMut<DynamicMenu>>,
) {
    providers.clear_route(MenuRoute::Customization);
    *request = SpeciesRequest::default();
    if let Some(mut dynamic) = dynamic {
        dynamic.set_monipulator_root(false);
    }
}

fn project_root_rows(scene: Option<Res<SceneState>>, mut dynamic: ResMut<DynamicMenu>) {
    let monipulator = scene.is_some_and(|scene| scene.snapshot.is_monipulator());
    if dynamic.has_monipulator_root() != monipulator {
        dynamic.set_monipulator_root(monipulator);
    }
}

fn row(
    id: MenuRowId,
    label: String,
    help: String,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id,
        label,
        help,
        enabled,
        action,
    }
}

fn page(title: &str, rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation::default(),
    }
}

/// The submenu. `help` reads an entry of DAT 55651.
fn root_page(help: impl Fn(u16) -> String) -> MenuPageContent {
    let entry = |id, label: &str, line, action| row(id, label.into(), help(line), true, action);
    page(
        "Customization",
        vec![
            entry(
                SPECIES_ROW,
                "Species",
                SPECIES_HELP,
                MenuRowAction::OpenPage(SPECIES_PAGE),
            ),
            entry(
                FACULTIES_ROW,
                "Faculties",
                FACULTIES_HELP,
                MenuRowAction::Domain(FACULTIES_ACTION),
            ),
            entry(
                NAMING_ROW,
                "Naming",
                NAMING_HELP,
                MenuRowAction::Domain(NAMING_ACTION),
            ),
        ],
    )
}

/// The owned species in list order as `(code, level)`. A variant takes the
/// level of the base species it follows in `order`.
fn owned_species(order: &[u16], roster: &MonsterRoster) -> Vec<(u16, u8)> {
    let mut family_level = 0;
    order
        .iter()
        .filter_map(|&code| {
            let Some(variant) = code.checked_sub(VARIANT_BASE) else {
                family_level = roster.levels.get(usize::from(code)).copied().unwrap_or(0);
                return (family_level > 0).then_some((code, family_level));
            };
            roster.owns_variant(variant).then_some((code, family_level))
        })
        .collect()
}

/// The Species list: the family filter row, then one row per owned species.
/// The rows are dim outside the Feretory.
fn species_page(
    species: &[(u16, u8)],
    name: impl Fn(u16) -> Option<String>,
    filter: (String, String),
    in_feretory: bool,
) -> MenuPageContent {
    let mut rows = vec![row(
        FILTER_ROW,
        filter.0,
        filter.1,
        true,
        MenuRowAction::ReadOnly,
    )];
    rows.extend(species.iter().filter_map(|&(code, level)| {
        let mut entry = row(
            MenuRowId(u64::from(code)),
            name(code)?,
            String::new(),
            in_feretory,
            MenuRowAction::Domain(MenuActionId(u64::from(code))),
        );
        entry.note = Some(format!("Lv{level}"));
        Some(entry)
    }));
    page("Species", rows)
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    data: Res<SpeciesData>,
    text: Option<Res<StatusText>>,
    mode: Option<ResMut<InputMode>>,
    mut providers: ResMut<MenuProviders>,
) {
    let snapshot = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            input.is_some() && snapshot.stage == Stage::InZone && snapshot.is_monipulator()
        });
    let Some(snapshot) = snapshot else {
        providers.clear_route(MenuRoute::Customization);
        if let Some(mut mode) = mode {
            if customization_on_stack(&mode) {
                *mode = InputMode::World;
            }
        }
        return;
    };
    let help = |index| {
        text.as_deref()
            .and_then(|text| text.help.get(index))
            .unwrap_or_default()
            .to_owned()
    };
    let species = snapshot
        .monster_roster
        .as_ref()
        .map(|roster| owned_species(&data.order, roster))
        .unwrap_or_default();
    let filter_label = text
        .as_deref()
        .and_then(|text| text.labels.get(FILTER_LABEL))
        .unwrap_or_default()
        .to_owned();
    let pages = [
        (MenuPageId::ROOT, root_page(help)),
        (
            SPECIES_PAGE,
            species_page(
                &species,
                |code| data.table.species(code).map(|species| species.name),
                (filter_label, help(FILTER_HELP)),
                snapshot.zone_id == Some(FERETORY_ZONE),
            ),
        ),
    ];
    for (page, content) in pages {
        providers
            .publish_presented(MenuRoute::Customization, OWNER, page, content)
            .expect("Customization owns its pages");
    }
}

fn customization_on_stack(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.levels.iter().any(|level| {
        matches!(
            level.kind,
            MenuKind::Provided {
                route: MenuRoute::Customization,
                ..
            }
        )
    })
}

/// The c2s 0x102 species request, or `None` outside the Feretory or before the
/// record has arrived. It echoes the record's sub-job flag and tier.
fn species_request(snapshot: &SceneSnapshot, species: u16) -> Option<MonstrosityEdit> {
    if snapshot.zone_id != Some(FERETORY_ZONE) || !snapshot.is_monipulator() {
        return None;
    }
    let roster = snapshot.monster_roster.as_ref()?;
    Some(MonstrosityEdit {
        sub: roster.sub,
        tier: roster.tier,
        species,
        change_species: true,
        ..Default::default()
    })
}

fn request_species(
    time: Res<Time>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut actions: MessageReader<ProviderMenuAction>,
    mut request: ResMut<SpeciesRequest>,
) {
    request.cooldown = (request.cooldown - time.delta_secs()).max(0.0);
    let chosen = actions
        .read()
        .filter(|action| {
            let projection = action.selection.projection;
            projection.route == MenuRoute::Customization && projection.page == SPECIES_PAGE
        })
        .last()
        .and_then(|action| u16::try_from(action.action.0).ok());
    let Some(scene) = scene else {
        request.pending = None;
        return;
    };
    if request.zone_generation != scene.snapshot.zone_generation {
        request.zone_generation = scene.snapshot.zone_generation;
        request.pending = None;
    }
    request.pending = chosen.or(request.pending);
    if request.cooldown > 0.0 {
        return;
    }
    let Some(species) = request.pending.take() else {
        return;
    };
    let (Some(edit), Some(command)) = (species_request(&scene.snapshot, species), command) else {
        return;
    };
    if command
        .0
        .try_send(AgentCommand::EditMonstrosity { edit })
        .is_ok()
    {
        request.cooldown = SEND_DEBOUNCE_SECS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster() -> MonsterRoster {
        let mut levels = vec![0; 256];
        levels[1] = 99;
        levels[3] = 7;
        MonsterRoster {
            sub: false,
            tier: 2,
            species: 1,
            levels,
            variants: vec![0b101],
        }
    }

    fn monipulator(zone: u16) -> SceneSnapshot {
        SceneSnapshot {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            zone_id: Some(zone),
            monster_roster: Some(roster()),
            ..Default::default()
        }
    }

    #[test]
    fn the_root_swaps_equipment_only_for_job_23() {
        let mut app = App::new();
        app.init_resource::<DynamicMenu>()
            .init_resource::<SceneState>()
            .add_systems(Update, project_root_rows);
        app.update();
        let entry = |app: &App, row| app.world().resource::<DynamicMenu>().root_entry_at(row);
        assert_eq!(entry(&app, 1), Some("Equipment"));
        app.world_mut().resource_mut::<SceneState>().snapshot = monipulator(FERETORY_ZONE);
        app.update();
        assert_eq!(entry(&app, 1), Some("Customization"));
        let dynamic = app.world().resource::<DynamicMenu>();
        let dim = |label| {
            (0..24).any(|row| {
                dynamic.root_entry_at(row) == Some(label) && dynamic.root_entry_disabled_at(row)
            })
        };
        assert!(dim("Synthesis"));
        assert!(dim("Party"));
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot::default();
        app.update();
        assert_eq!(entry(&app, 1), Some("Equipment"));
    }

    #[test]
    fn the_submenu_has_three_rows_with_their_help_entries() {
        let page = root_page(|index| index.to_string());
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.help.as_str()))
            .collect();
        assert_eq!(
            rows,
            [("Species", "701"), ("Faculties", "702"), ("Naming", "703")]
        );
        assert_eq!(page.rows[0].action, MenuRowAction::OpenPage(SPECIES_PAGE));
    }

    #[test]
    fn species_follow_the_order_table_and_read_their_record_names() {
        const RECORD_BYTES: usize = 0x1400;
        const SHIFT: u32 = ffxi_dat::client_profile::ITEM_BYTE_SHIFT;
        let mut bytes = vec![0u8; RECORD_BYTES * 2];
        let record = &mut bytes[RECORD_BYTES..];
        record[..4].copy_from_slice(&0xF001u32.to_le_bytes());
        record[8..14].copy_from_slice(b"Rabbit");
        for byte in &mut bytes {
            *byte = byte.rotate_left(SHIFT);
        }
        let table = MonipulatorTable::parse(bytes);
        let species = owned_species(&[1, 0x100, 0x101, 0x102, 2, 3], &roster());
        assert_eq!(species, [(1, 99), (0x100, 99), (0x102, 99), (3, 7)]);
        let page = species_page(
            &species,
            |code| table.species(code).map(|species| species.name),
            ("filter".into(), "help".into()),
            false,
        );
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.note.as_deref(), row.enabled))
            .collect();
        assert_eq!(
            rows,
            [("filter", None, true), ("Rabbit", Some("Lv99"), false)]
        );
    }

    #[test]
    fn a_species_request_is_built_only_in_the_feretory() {
        assert_eq!(species_request(&monipulator(230), 0x102), None);
        let edit = species_request(&monipulator(FERETORY_ZONE), 0x102).expect("request");
        assert_eq!((edit.species, edit.tier, edit.mask()), (0x102, 2, 1));
        let body = edit.encode().expect("encodes");
        assert_eq!(body.body()[4..11], [23, 0, 1, 0, 0x02, 0x01, 2]);
    }
}

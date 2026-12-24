//! The Customization row a monipulator's main menu has in place of Equipment,
//! its submenu, the Species and Faculties lists and the instinct grid model.
//! Rows, help lines and order are in docs/monstrosity-research-20261202.md and
//! Bead kuluu-next-f6s0.27.23. The choices are applied by
//! [`super::monstrosity_edit`].
//!
//! Naming and the two Faculties filters only emit a `ProviderMenuAction`, with
//! [`NAMING_ACTION`], [`TYPE_FILTER_ACTION`] or [`COST_FILTER_ACTION`].

use bevy::prelude::*;
use ffxi_dat::monipulator::{open_species_order, MonipulatorTable, VARIANT_BASE};
use ffxi_proto::monstrosity::INSTINCT_ITEM_BASE;
use kuluu_render::hud::command_menu::CommandMenuContextSet;
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuVerticalPolicy,
    ProviderMenuInputAvailable,
};
use kuluu_render::hud::monster_grid::{MonsterGrid, MonsterGridModel};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_snapshot::{MonsterRoster, SceneSnapshot, Stage};

use super::monstrosity_edit::{
    cost_limit, InstinctData, MonsterEdit, FERETORY_ZONE, REMOVE_ALL_ACTION,
};
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-monstrosity-customization");

pub const SPECIES_PAGE: MenuPageId = MenuPageId(1);
pub const FACULTIES_PAGE: MenuPageId = MenuPageId(2);
/// The "Remove all?" question of the Faculties list.
pub const REMOVE_ALL_PAGE: MenuPageId = MenuPageId(3);

const SPECIES_ROW: MenuRowId = MenuRowId(1);
const FACULTIES_ROW: MenuRowId = MenuRowId(2);
const NAMING_ROW: MenuRowId = MenuRowId(3);
pub const NAMING_ACTION: MenuActionId = MenuActionId(2);
/// Instinct rows use their value as row and action id, so the other rows of
/// the Faculties list are above every value.
pub const TYPE_FILTER_ACTION: MenuActionId = MenuActionId(0x1000);
pub const COST_FILTER_ACTION: MenuActionId = MenuActionId(0x1001);
const TYPE_ROW: MenuRowId = MenuRowId(0x1000);
const COST_ROW: MenuRowId = MenuRowId(0x1001);
const REMOVE_ALL_ROW: MenuRowId = MenuRowId(0x1002);
const YES_ROW: MenuRowId = MenuRowId(1);
const NO_ROW: MenuRowId = MenuRowId(2);

/// DAT 55651 entries: the help of Species, Faculties and Naming, and of the
/// family filter row.
const SPECIES_HELP: u16 = 701;
const FACULTIES_HELP: u16 = 702;
const NAMING_HELP: u16 = 703;
const FILTER_HELP: u16 = 707;
const COST_FILTER_HELP: u16 = 808;
/// DAT 55652 entry taken for the filter row's label; the binding is not proven.
const FILTER_LABEL: u16 = 105;
/// Species code 0 is never listed, so the filter row can use its id.
const FILTER_ROW: MenuRowId = MenuRowId(0);

pub struct MonstrosityCustomizationPlugin;

impl Plugin for MonstrosityCustomizationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Customization, OWNER)
            .expect("Customization requires one route owner");
        app.init_resource::<SpeciesData>()
            .init_resource::<InstinctData>()
            .init_resource::<MonsterEdit>()
            .init_resource::<MonsterGrid>()
            .add_systems(
                Update,
                load_species.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    project_root_rows.in_set(CommandMenuContextSet),
                    publish.in_set(MenuNavigationSet::Providers),
                    project_grid.after(super::provider_menu::NativeProviderMenuSet::Effects),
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

fn load_species(root: Res<DatRootRes>, mut data: ResMut<SpeciesData>) {
    let root = root.get();
    data.table = root.and_then(MonipulatorTable::open).unwrap_or_default();
    data.order = root.and_then(open_species_order).unwrap_or_default();
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut grid: ResMut<MonsterGrid>,
    dynamic: Option<ResMut<DynamicMenu>>,
) {
    providers.clear_route(MenuRoute::Customization);
    grid.0 = None;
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
                MenuRowAction::OpenPage(FACULTIES_PAGE),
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

/// The Faculties list: the two filters, Remove All, then the owned instincts
/// in value order. Remove All and the instincts are dim outside the Feretory.
fn faculties_page(
    roster: Option<&MonsterRoster>,
    data: &InstinctData,
    cost_help: String,
    in_feretory: bool,
) -> MenuPageContent {
    let filter = |id, label: &str, help, action| {
        row(id, label.into(), help, true, MenuRowAction::Domain(action))
    };
    let mut rows = vec![
        filter(TYPE_ROW, "Type", String::new(), TYPE_FILTER_ACTION),
        filter(COST_ROW, "Refine by cost", cost_help, COST_FILTER_ACTION),
        row(
            REMOVE_ALL_ROW,
            data.remove_all_label
                .clone()
                .unwrap_or_else(|| "(Remove All)".into()),
            String::new(),
            in_feretory,
            MenuRowAction::OpenPage(REMOVE_ALL_PAGE),
        ),
    ];
    rows.extend(
        data.records
            .iter()
            .filter(|record| roster.is_some_and(|roster| roster.owns_instinct(record.value)))
            .map(|record| {
                row(
                    MenuRowId(u64::from(record.value)),
                    record.name.clone(),
                    record.panel_text(),
                    in_feretory,
                    MenuRowAction::Domain(MenuActionId(u64::from(record.value))),
                )
            }),
    );
    page("Faculties", rows)
}

fn remove_all_question() -> MenuPageContent {
    let answer = |id, label: &str, action| row(id, label.into(), String::new(), true, action);
    page(
        "Remove all?",
        vec![
            answer(YES_ROW, "Yes", MenuRowAction::Domain(REMOVE_ALL_ACTION)),
            answer(NO_ROW, "No", MenuRowAction::ClosePage),
        ],
    )
}

/// The grid and cost line of the monster status panel, unsent choices included.
fn grid_model(
    snapshot: &SceneSnapshot,
    edit: &MonsterEdit,
    data: &InstinctData,
) -> Option<MonsterGridModel> {
    let roster = snapshot
        .monster_roster
        .as_ref()
        .filter(|_| snapshot.is_monipulator())?;
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    Some(MonsterGridModel {
        items: edit
            .effective(&roster.instincts)
            .map(|value| (value != 0).then(|| INSTINCT_ITEM_BASE.wrapping_add(value))),
        cost: edit.total_cost(&roster.instincts, |value| data.cost(value)),
        limit: cost_limit(level, roster.tier),
    })
}

fn project_grid(
    scene: Option<Res<SceneState>>,
    edit: Res<MonsterEdit>,
    data: Res<InstinctData>,
    mut grid: ResMut<MonsterGrid>,
) {
    let model = scene.and_then(|scene| grid_model(&scene.snapshot, &edit, &data));
    if grid.0 != model {
        grid.0 = model;
    }
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    data: Res<SpeciesData>,
    instincts: Res<InstinctData>,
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
        (
            FACULTIES_PAGE,
            faculties_page(
                snapshot.monster_roster.as_ref(),
                &instincts,
                help(COST_FILTER_HELP),
                snapshot.zone_id == Some(FERETORY_ZONE),
            ),
        ),
        (REMOVE_ALL_PAGE, remove_all_question()),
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
            // Species 1 owns tiers I and II; special instinct 0x301 is owned.
            instinct_tiers: vec![0b1000],
            special_instincts: vec![0b10],
            ..Default::default()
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
    fn faculties_lists_the_fixed_rows_then_the_owned_instincts() {
        let instinct = |value, name: &str| ffxi_dat::instinct::Instinct {
            value,
            name: name.into(),
            log_name: name.to_lowercase(),
            description: "Cost:2".into(),
            cost: 2,
        };
        let data = InstinctData {
            records: vec![
                instinct(3, "I"),
                instinct(4, "II"),
                instinct(5, "III"),
                instinct(0x300, "Unowned"),
                instinct(0x301, "Special"),
            ],
            remove_all_label: None,
        };
        let page = faculties_page(Some(&roster()), &data, "808".into(), false);
        let rows: Vec<_> = page
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.enabled))
            .collect();
        assert_eq!(
            rows,
            [
                ("Type", true),
                ("Refine by cost", true),
                ("(Remove All)", false),
                ("I", false),
                ("II", false),
                ("Special", false),
            ]
        );
        assert_eq!(page.rows[3].help, "I\nCost:2");
    }

    #[test]
    fn the_grid_shows_the_equipped_items_and_the_cost_line() {
        let mut snapshot = monipulator(FERETORY_ZONE);
        snapshot.monster_roster.as_mut().unwrap().instincts[0] = 3;
        let model =
            grid_model(&snapshot, &MonsterEdit::default(), &InstinctData::default()).expect("grid");
        assert_eq!(model.items[..2], [Some(0x7403), None]);
        assert_eq!(model.cost_line(), "Cost 255/50");
        assert_eq!(
            grid_model(
                &SceneSnapshot::default(),
                &MonsterEdit::default(),
                &InstinctData::default()
            ),
            None
        );
    }
}

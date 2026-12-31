//! The monipulator's species, instinct and name choices: the cost limit, the
//! slot rules and the c2s 0x102 requests. Rules are on Bead
//! kuluu-next-f6s0.27.23 and in docs/monstrosity-research-20261202.md.

use bevy::prelude::*;
use ffxi_dat::instinct::{open_instincts, Instinct};
use ffxi_dat::menu_text::{MenuTextTable, NOTICE_MESSAGE_FILE_ID};
use ffxi_dat::monipulator::open_species_families;
use ffxi_proto::monstrosity::{MonstrosityEdit, SlotEdit, INSTINCT_SLOTS};
use kuluu_render::hud::menu_navigation::{MenuActionId, MenuProviders, MenuRoute};
use kuluu_render::{InputMode, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::SceneSnapshot;

use super::monstrosity_filter::{follow_menus, InstinctFilter};
use super::monstrosity_menu::{
    level_cursor, COST_FILTER_ACTION, DESCRIPTOR_PAGES, FACULTIES_GRID_PAGE, FACULTIES_PAGE,
    REMOVE_ALL_PAGE, SPECIES_CONFIRM_PAGE, SPECIES_PAGE, TYPE_FILTER_ACTION,
};
use super::monstrosity_order::{hold, InstinctOrder};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::window_cues::LevelCues;
use crate::view_native::input::CommandTx;
use crate::view_native::{AppPhase, DatRootRes};
use kuluu_render::audio_state::{CursorRowState, MenuCue};

/// The "Yes" of the Remove All question. Instinct rows use their value as the
/// action, so this is above every value.
pub const REMOVE_ALL_ACTION: MenuActionId = MenuActionId(0x1002);
/// The "Yes" of the species question.
pub const SPECIES_CONFIRM_ACTION: MenuActionId = MenuActionId(0x1003);

/// The Feretory, the only zone where the reference sends a request.
pub const FERETORY_ZONE: u16 = 285;
/// The reference holds the next request for 30 ticks, taken as 30 per second.
const SEND_DEBOUNCE_SECS: f32 = 1.0;
/// Added to the level for cost tiers 0, 1 and 2; a higher tier adds nothing.
const TIER_BONUS: [u32; 3] = [10, 30, 50];
/// The cost the reference counts for an instinct it has no record of.
const MISSING_COST: u32 = 0xFF;
/// DAT 55648 entry of the "(Remove All)" row.
const REMOVE_ALL_LABEL: u16 = 227;

pub struct MonstrosityEditPlugin;

impl Plugin for MonstrosityEditPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InstinctData>()
            .init_resource::<MonsterEdit>()
            .init_resource::<InstinctFilter>()
            .add_message::<ProviderMenuAction>()
            .add_systems(
                Update,
                load_instincts.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (apply_choices, follow_menus, send_edit)
                    .chain()
                    .in_set(NativeProviderMenuSet::Effects)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
        super::monstrosity_order::build(app);
    }
}

/// The install's instinct records in value order. Empty without an install.
#[derive(Resource, Default)]
pub struct InstinctData {
    pub records: Vec<Instinct>,
    pub remove_all_label: Option<String>,
    /// Instinct family by species code.
    pub families: Vec<u8>,
}

impl InstinctData {
    pub fn cost(&self, value: u16) -> u32 {
        self.records
            .binary_search_by_key(&value, |record| record.value)
            .map_or(MISSING_COST, |index| u32::from(self.records[index].cost))
    }
}

pub fn cost_limit(level: u8, tier: u8) -> u32 {
    u32::from(level) + TIER_BONUS.get(usize::from(tier)).copied().unwrap_or(0)
}

/// The choices not yet sent, and the time left before the next send.
#[derive(Resource, Default)]
pub struct MonsterEdit {
    species: Option<u16>,
    slots: [SlotEdit; INSTINCT_SLOTS],
    cooldown: f32,
    zone_generation: u64,
}

impl MonsterEdit {
    #[cfg(test)]
    pub fn species(&self) -> Option<u16> {
        self.species
    }

    /// The instinct value of each slot with the unsent choices applied.
    pub fn effective(&self, stored: &[u16; INSTINCT_SLOTS]) -> [u16; INSTINCT_SLOTS] {
        std::array::from_fn(|slot| match self.slots[slot] {
            SlotEdit::Keep => stored[slot],
            SlotEdit::Clear => 0,
            SlotEdit::Equip(value) => value,
        })
    }

    pub fn total_cost(&self, stored: &[u16; INSTINCT_SLOTS], cost_of: impl Fn(u16) -> u32) -> u32 {
        self.effective(stored)
            .into_iter()
            .filter(|&value| value != 0)
            .map(cost_of)
            .sum()
    }

    /// Picks an instinct row for `target`, the grid slot under the cursor, or
    /// the first empty slot without one. The instinct `target` holds is removed.
    /// `false` when nothing changed: another slot holds it, no slot takes it, or
    /// the total would pass `limit`.
    pub fn choose_instinct(
        &mut self,
        value: u16,
        target: Option<usize>,
        stored: &[u16; INSTINCT_SLOTS],
        limit: u32,
        cost_of: impl Fn(u16) -> u32,
    ) -> bool {
        let effective = self.effective(stored);
        if let Some(slot) = effective.iter().position(|&held| held == value) {
            if target != Some(slot) {
                return false;
            }
            // An equip not yet sent over an empty slot is only dropped.
            self.slots[slot] = match stored[slot] {
                0 => SlotEdit::Keep,
                _ => SlotEdit::Clear,
            };
            return true;
        }
        let Some(slot) = taking_slot(&effective, target) else {
            return false;
        };
        if !self.affords(value, target, stored, limit, cost_of) {
            return false;
        }
        self.slots[slot] = SlotEdit::Equip(value);
        true
    }

    /// Whether `value` fits the cost limit in the slot `target` gives it. The
    /// cost that slot holds now counts as free. An equipped instinct, or one no
    /// slot takes, is not refused for its cost.
    pub fn affords(
        &self,
        value: u16,
        target: Option<usize>,
        stored: &[u16; INSTINCT_SLOTS],
        limit: u32,
        cost_of: impl Fn(u16) -> u32,
    ) -> bool {
        let effective = self.effective(stored);
        if effective.contains(&value) {
            return true;
        }
        taking_slot(&effective, target).is_none_or(|slot| {
            let others: u32 = effective
                .iter()
                .enumerate()
                .filter(|&(at, &held)| at != slot && held != 0)
                .map(|(_, &held)| cost_of(held))
                .sum();
            others + cost_of(value) <= limit
        })
    }

    /// Empties every occupied stored slot and drops the unsent equips.
    pub fn remove_all(&mut self, stored: &[u16; INSTINCT_SLOTS]) {
        self.slots = std::array::from_fn(|slot| match stored[slot] {
            0 => SlotEdit::Keep,
            _ => SlotEdit::Clear,
        });
    }

    fn is_empty(&self) -> bool {
        self.species.is_none() && self.slots == [SlotEdit::Keep; INSTINCT_SLOTS]
    }

    /// Takes the choices as one c2s 0x102 request, which echoes the record's
    /// sub-job flag and tier. Outside the Feretory, or before the record has
    /// arrived, the choices are dropped.
    fn take_request(&mut self, snapshot: &SceneSnapshot) -> Option<MonstrosityEdit> {
        let species = self.species.take();
        let instincts = std::mem::take(&mut self.slots);
        if snapshot.zone_id != Some(FERETORY_ZONE) || !snapshot.is_monipulator() {
            return None;
        }
        let roster = snapshot.monster_roster.as_ref()?;
        let edit = MonstrosityEdit {
            sub: roster.sub,
            tier: roster.tier,
            species: species.unwrap_or(roster.species),
            change_species: species.is_some(),
            instincts,
            ..Default::default()
        };
        (edit.mask() != 0).then_some(edit)
    }
}

/// The slot a new instinct goes into: `target`, else the first empty one.
fn taking_slot(effective: &[u16; INSTINCT_SLOTS], target: Option<usize>) -> Option<usize> {
    target
        .filter(|&slot| slot < INSTINCT_SLOTS)
        .or_else(|| effective.iter().position(|&held| held == 0))
}

/// The request that sets one descriptor. It goes at once, apart from the
/// debounced choices, and carries both words. `None` outside the Feretory.
fn name_request(snapshot: &SceneSnapshot, slot: usize, word: u8) -> Option<MonstrosityEdit> {
    if snapshot.zone_id != Some(FERETORY_ZONE) || !snapshot.is_monipulator() {
        return None;
    }
    let roster = snapshot.monster_roster.as_ref()?;
    Some(MonstrosityEdit {
        sub: roster.sub,
        tier: roster.tier,
        species: roster.species,
        token_1: (slot == 0).then_some(word),
        token_2: (slot == 1).then_some(word),
        worn_tokens: snapshot
            .self_monster
            .map_or([0; 2], |monster| monster.name_tokens),
        ..Default::default()
    })
}

fn load_instincts(root: Res<DatRootRes>, mut data: ResMut<InstinctData>) {
    let root = root.get().map(|root| &**root);
    data.records = root.and_then(open_instincts).unwrap_or_default();
    data.families = root.and_then(open_species_families).unwrap_or_default();
    data.remove_all_label = root.and_then(|root| {
        MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID)
            .get(REMOVE_ALL_LABEL)
            .map(str::to_owned)
    });
}

fn reset(mut edit: ResMut<MonsterEdit>, mut filter: ResMut<InstinctFilter>) {
    *edit = MonsterEdit::default();
    *filter = InstinctFilter::default();
}

pub(super) fn apply_choices(
    scene: Option<Res<SceneState>>,
    data: Res<InstinctData>,
    mut mode: Option<ResMut<InputMode>>,
    providers: Option<Res<MenuProviders>>,
    command: Option<Res<CommandTx>>,
    mut actions: MessageReader<ProviderMenuAction>,
    mut edit: ResMut<MonsterEdit>,
    mut filter: ResMut<InstinctFilter>,
    mut order: Option<ResMut<InstinctOrder>>,
    mut cues: LevelCues,
) {
    let Some(scene) = scene else {
        actions.clear();
        return;
    };
    let snapshot = &scene.snapshot;
    if edit.zone_generation != snapshot.zone_generation || !snapshot.is_monipulator() {
        edit.species = None;
        edit.slots = Default::default();
        edit.zone_generation = snapshot.zone_generation;
    }
    let level = kuluu_render::snapshot::self_jobs(snapshot).map_or(0, |jobs| jobs.main_level);
    let mut pops = 0;
    for action in actions.read() {
        let projection = action.selection.projection;
        if projection.route != MenuRoute::Customization {
            continue;
        }
        let Some(roster) = snapshot.monster_roster.as_ref() else {
            continue;
        };
        let value = u16::try_from(action.action.0).ok();
        match projection.page {
            // The species worn now keeps the list
            // (docs/charts/audio-system-sound-triggers.md, "Monster species and instincts").
            SPECIES_PAGE if value == Some(roster.species) => {
                cues.report([MenuCue::Refuse]);
            }
            SPECIES_PAGE => {
                edit.species = value;
                pops = 1;
            }
            FACULTIES_PAGE if action.action == TYPE_FILTER_ACTION => {
                filter.open_type(&data.records, &data.families);
            }
            FACULTIES_PAGE if action.action == COST_FILTER_ACTION => filter.open_cost(),
            FACULTIES_PAGE => {
                let Some(record) = data
                    .records
                    .iter()
                    .find(|record| Some(record.value) == value)
                else {
                    continue;
                };
                if let (Some(mode), Some(order)) = (
                    mode.as_deref_mut(),
                    order.as_deref_mut().filter(|order| order.instinct_first),
                ) {
                    // A dim row waits too; the slot it is put in refuses it.
                    let effective = edit.effective(&roster.instincts);
                    hold(mode, order, record.value, &effective);
                    cues.report([MenuCue::Confirm]);
                    continue;
                }
                let slot = mode.as_deref().and_then(grid_slot);
                let taken = edit.choose_instinct(
                    record.value,
                    slot,
                    &roster.instincts,
                    cost_limit(level, roster.tier),
                    |value| data.cost(value),
                );
                cues.report([MenuCue::of_row(CursorRowState::of(taken))]);
                // Back to the grid the list was opened from, a refused pick
                // too.
                pops += usize::from(slot.is_some());
            }
            SPECIES_CONFIRM_PAGE if action.action == SPECIES_CONFIRM_ACTION => {
                let picked = mode
                    .as_deref()
                    .zip(providers.as_deref())
                    .and_then(|(mode, providers)| picked_species(mode, providers));
                if picked.is_some() {
                    edit.species = picked;
                    // The question and the list both close.
                    pops = 2;
                }
            }
            REMOVE_ALL_PAGE if action.action == REMOVE_ALL_ACTION => {
                edit.remove_all(&roster.instincts);
                // The question closes, and the list with it back to the grid.
                pops = 1 + usize::from(mode.as_deref().and_then(grid_slot).is_some());
            }
            page => {
                let Some(slot) = DESCRIPTOR_PAGES.iter().position(|&list| list == page) else {
                    continue;
                };
                let request = u8::try_from(action.action.0)
                    .ok()
                    .and_then(|word| name_request(snapshot, slot, word));
                if let (Some(edit), Some(command)) = (request, command.as_deref()) {
                    if let Err(error) = command.0.try_send(AgentCommand::EditMonstrosity { edit }) {
                        warn!("naming request not sent: {error}");
                    }
                    pops = 1;
                }
            }
        }
    }
    if pops > 0 {
        if let Some(mut mode) = mode {
            if let InputMode::Menu(stack) = &mut *mode {
                for _ in 0..pops {
                    stack.pop();
                }
            }
        }
    }
}

fn grid_slot(mode: &InputMode) -> Option<usize> {
    level_cursor(mode, FACULTIES_GRID_PAGE)
}

/// The species under the list cursor that the question asks about.
fn picked_species(mode: &InputMode, providers: &MenuProviders) -> Option<u16> {
    let projection = providers.projection(MenuRoute::Customization, SPECIES_PAGE)?;
    let row = projection.rows.get(level_cursor(mode, SPECIES_PAGE)?)?;
    u16::try_from(row.id.0).ok()
}

fn send_edit(
    time: Res<Time>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut edit: ResMut<MonsterEdit>,
) {
    edit.cooldown = (edit.cooldown - time.delta_secs()).max(0.0);
    if edit.cooldown > 0.0 || edit.is_empty() {
        return;
    }
    let (Some(scene), Some(command)) = (scene, command) else {
        return;
    };
    let Some(request) = edit.take_request(&scene.snapshot) else {
        return;
    };
    if command
        .0
        .try_send(AgentCommand::EditMonstrosity { edit: request })
        .is_ok()
    {
        edit.cooldown = SEND_DEBOUNCE_SECS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_proto::monstrosity::MASK_INSTINCTS;

    const EMPTY: [u16; INSTINCT_SLOTS] = [0; INSTINCT_SLOTS];

    fn monipulator(zone: u16) -> SceneSnapshot {
        SceneSnapshot {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            zone_id: Some(zone),
            monster_roster: Some(kuluu_snapshot::MonsterRoster {
                tier: 2,
                species: 0x102,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn the_cost_limit_adds_the_tier_bonus_to_the_level() {
        assert_eq!(
            [0, 1, 2, 3].map(|tier| cost_limit(99, tier)),
            [109, 129, 149, 99]
        );
    }

    #[test]
    fn an_equip_over_the_limit_changes_nothing() {
        let cost = |value: u16| u32::from(value);
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(6, None, &EMPTY, 11, cost));
        assert!(!edit.choose_instinct(7, None, &EMPTY, 11, cost));
        assert_eq!(edit.effective(&EMPTY)[..2], [6, 0]);
        assert!(edit.choose_instinct(5, None, &EMPTY, 11, cost));
        assert_eq!(edit.total_cost(&EMPTY, cost), 11);
    }

    #[test]
    fn only_the_slot_under_the_cursor_removes_and_remove_all_clears_the_rest() {
        let cost = |_| 1;
        let mut stored = EMPTY;
        stored[0] = 3;
        stored[2] = 4;
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(5, None, &stored, 100, cost));
        assert!(!edit.choose_instinct(5, None, &stored, 100, cost));
        assert_eq!(edit.effective(&stored)[..3], [3, 5, 4]);
        assert!(!edit.choose_instinct(3, Some(1), &stored, 100, cost));
        assert_eq!(edit.effective(&stored)[..3], [3, 5, 4]);
        assert!(edit.choose_instinct(3, Some(0), &stored, 100, cost));
        assert_eq!(edit.effective(&stored)[..3], [0, 5, 4]);
        edit.remove_all(&stored);
        assert_eq!(
            edit.slots[..3],
            [SlotEdit::Clear, SlotEdit::Keep, SlotEdit::Clear]
        );
        assert_eq!(edit.effective(&stored), EMPTY);
    }

    #[test]
    fn an_instinct_another_slot_holds_sends_nothing() {
        let mut stored = EMPTY;
        stored[0] = 3;
        let mut edit = MonsterEdit::default();
        for target in [1, 7] {
            assert!(!edit.choose_instinct(3, Some(target), &stored, 100, |_| 1));
        }
        assert!(edit.is_empty());
    }

    #[test]
    fn the_cost_of_the_slot_being_replaced_counts_as_free() {
        let mut stored = EMPTY;
        stored[0] = 3;
        let edit = MonsterEdit::default();
        let affords = |slot| edit.affords(4, Some(slot), &stored, 50, |_| 30);
        assert_eq!([affords(0), affords(1)], [true, false]);
        assert!(edit.affords(3, Some(1), &stored, 0, |_| 30));
    }

    #[test]
    fn an_instinct_request_sets_mask_four_only_in_the_feretory() {
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(3, None, &EMPTY, 100, |_| 2));
        assert_eq!(edit.take_request(&monipulator(230)), None);
        assert!(edit.is_empty());
        assert!(edit.choose_instinct(3, None, &EMPTY, 100, |_| 2));
        let request = edit
            .take_request(&monipulator(FERETORY_ZONE))
            .expect("request");
        assert_eq!((request.mask(), request.species), (MASK_INSTINCTS, 0x102));
        let body = request.encode().expect("encodes");
        assert_eq!(body.body()[4..14], [23, 0, 4, 0, 0x02, 0x01, 2, 0, 3, 0]);
        assert!(edit.is_empty());
    }

    #[test]
    fn a_name_request_sets_one_mask_and_carries_both_words() {
        let mut snapshot = monipulator(FERETORY_ZONE);
        snapshot.self_monster = Some(kuluu_snapshot::SelfMonster {
            species: 0x102,
            level: 99,
            rank: 0,
            infamy: 0,
            name_tokens: [248, 1],
            party_name: None,
        });
        for (slot, mask, tokens) in [(0, 0x08, [2, 1]), (1, 0x10, [248, 2])] {
            let request = name_request(&snapshot, slot, 2).expect("request");
            assert_eq!(request.mask(), mask);
            let body = request.encode().expect("encodes");
            assert_eq!(body.body()[36..38], tokens);
        }
        assert_eq!(name_request(&monipulator(230), 0, 2), None);
    }

    #[test]
    fn a_species_request_sets_mask_one() {
        let mut edit = MonsterEdit {
            species: Some(0x103),
            ..Default::default()
        };
        let request = edit
            .take_request(&monipulator(FERETORY_ZONE))
            .expect("request");
        assert_eq!(
            (request.species, request.tier, request.mask()),
            (0x103, 2, 1)
        );
    }

    #[test]
    fn an_equip_goes_into_the_grid_slot_under_the_cursor() {
        let cost = |_| 1;
        let mut stored = EMPTY;
        stored[7] = 3;
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(5, Some(7), &stored, 1, cost));
        assert_eq!(edit.effective(&stored)[7], 5);
        assert_eq!(edit.effective(&stored)[0], 0);
    }
}

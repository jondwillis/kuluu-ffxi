//! The monipulator's species, instinct and name choices: the cost limit, the
//! slot rules and the c2s 0x102 requests. Rules are on Bead
//! kuluu-next-f6s0.27.23 and in docs/monstrosity-research-20261202.md.

use bevy::prelude::*;
use ffxi_dat::instinct::{open_instincts, Instinct};
use ffxi_dat::menu_text::{MenuTextTable, NOTICE_MESSAGE_FILE_ID};
use ffxi_dat::monipulator::open_species_families;
use ffxi_proto::monstrosity::{MonstrosityEdit, SlotEdit, INSTINCT_SLOTS};
use kuluu_render::hud::menu_navigation::{MenuActionId, MenuRoute};
use kuluu_render::{InputMode, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::SceneSnapshot;

use super::monstrosity_filter::{follow_menus, InstinctFilter};
use super::monstrosity_menu::{
    COST_FILTER_ACTION, DESCRIPTOR_PAGES, FACULTIES_PAGE, REMOVE_ALL_PAGE, SPECIES_PAGE,
    TYPE_FILTER_ACTION,
};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::input::CommandTx;
use crate::view_native::{AppPhase, DatRootRes};

/// The "Yes" of the Remove All question. Instinct rows use their value as the
/// action, so this is above every value.
pub const REMOVE_ALL_ACTION: MenuActionId = MenuActionId(0x1002);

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

    /// Picks an instinct row. An equipped instinct is removed; another goes into
    /// the first empty slot. `false` when nothing changed: it is already chosen,
    /// no slot is empty, or the total would pass `limit`.
    pub fn choose_instinct(
        &mut self,
        value: u16,
        stored: &[u16; INSTINCT_SLOTS],
        limit: u32,
        cost_of: impl Fn(u16) -> u32,
    ) -> bool {
        if let Some(slot) = stored.iter().position(|&held| held == value) {
            self.slots[slot] = SlotEdit::Clear;
            return true;
        }
        let effective = self.effective(stored);
        if effective.contains(&value) {
            return false;
        }
        let Some(slot) = effective.iter().position(|&held| held == 0) else {
            return false;
        };
        let before = self.slots[slot];
        self.slots[slot] = SlotEdit::Equip(value);
        if self.total_cost(stored, cost_of) > limit {
            self.slots[slot] = before;
            return false;
        }
        true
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

fn apply_choices(
    scene: Option<Res<SceneState>>,
    data: Res<InstinctData>,
    mode: Option<ResMut<InputMode>>,
    command: Option<Res<CommandTx>>,
    mut actions: MessageReader<ProviderMenuAction>,
    mut edit: ResMut<MonsterEdit>,
    mut filter: ResMut<InstinctFilter>,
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
    let mut close_page = false;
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
            SPECIES_PAGE => {
                edit.species = value;
                close_page = true;
            }
            FACULTIES_PAGE if action.action == TYPE_FILTER_ACTION => {
                let owned = data
                    .records
                    .iter()
                    .filter(|record| roster.owns_instinct(record.value));
                filter.open_type(owned, &data.families);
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
                edit.choose_instinct(
                    record.value,
                    &roster.instincts,
                    cost_limit(level, roster.tier),
                    |value| data.cost(value),
                );
            }
            REMOVE_ALL_PAGE if action.action == REMOVE_ALL_ACTION => {
                edit.remove_all(&roster.instincts);
                close_page = true;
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
                    close_page = true;
                }
            }
        }
    }
    if close_page {
        if let Some(mut mode) = mode {
            if let InputMode::Menu(stack) = &mut *mode {
                stack.pop();
            }
        }
    }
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
        assert!(edit.choose_instinct(6, &EMPTY, 11, cost));
        assert!(!edit.choose_instinct(7, &EMPTY, 11, cost));
        assert_eq!(edit.effective(&EMPTY)[..2], [6, 0]);
        assert!(edit.choose_instinct(5, &EMPTY, 11, cost));
        assert_eq!(edit.total_cost(&EMPTY, cost), 11);
    }

    #[test]
    fn a_chosen_slot_toggles_off_and_remove_all_clears_the_occupied_slots() {
        let cost = |_| 1;
        let mut stored = EMPTY;
        stored[0] = 3;
        stored[2] = 4;
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(5, &stored, 100, cost));
        assert!(!edit.choose_instinct(5, &stored, 100, cost));
        assert_eq!(edit.effective(&stored)[..3], [3, 5, 4]);
        assert!(edit.choose_instinct(3, &stored, 100, cost));
        assert_eq!(edit.effective(&stored)[..3], [0, 5, 4]);
        edit.remove_all(&stored);
        assert_eq!(
            edit.slots[..3],
            [SlotEdit::Clear, SlotEdit::Keep, SlotEdit::Clear]
        );
        assert_eq!(edit.effective(&stored), EMPTY);
    }

    #[test]
    fn an_instinct_request_sets_mask_four_only_in_the_feretory() {
        let mut edit = MonsterEdit::default();
        assert!(edit.choose_instinct(3, &EMPTY, 100, |_| 2));
        assert_eq!(edit.take_request(&monipulator(230)), None);
        assert!(edit.is_empty());
        assert!(edit.choose_instinct(3, &EMPTY, 100, |_| 2));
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
}

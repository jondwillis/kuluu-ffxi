//! The range a spell, ability or weapon skill puts on its sub-target cursor,
//! read from the install's record for it.

use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::catalogue_icons::OriginalCommandIconTable;
use ffxi_dat::command_text::CommandOrdinal;
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::input_mode::{CommandRange, SubTargetAction};
use kuluu_render::spell_catalog::OriginalSpellCatalog;
use kuluu_render::InputMode;

/// Job and pet abilities follow the weapon skills in the command records.
const ABILITY_ORDINAL_BASE: u16 = 512;
/// Blood pacts carry a second record for the pet, so their range is another
/// command's (docs/sub-target-range-colour-research-implement-d433-w345-20261228.md).
const PET_RECORD_KINDS: [u8; 2] = [6, 10];

/// The command records of one install, or none when they do not load.
#[derive(Default)]
pub(crate) struct CommandRecords(
    Option<(Arc<ffxi_dat::DatRoot>, Option<OriginalCommandIconTable>)>,
);

impl CommandRecords {
    fn of(&mut self, root: &Arc<ffxi_dat::DatRoot>) -> Option<&OriginalCommandIconTable> {
        if !matches!(&self.0, Some((held, _)) if Arc::ptr_eq(held, root)) {
            let table = OriginalCommandIconTable::open(root)
                .map_err(|e| tracing::warn!(error = %e, "no command ranges for the cursor"))
                .ok();
            self.0 = Some((root.clone(), table));
        }
        self.0.as_ref()?.1.as_ref()
    }
}

fn record_range(table: &OriginalCommandIconTable, ordinal: u16) -> Option<CommandRange> {
    let ordinal = CommandOrdinal(ordinal);
    if PET_RECORD_KINDS.contains(&table.kind(ordinal)?) {
        return None;
    }
    CommandRange::of_record_code(table.range_code(ordinal)?)
}

pub(crate) fn pick_range_system(
    catalog: Option<Res<OriginalSpellCatalog>>,
    root: Option<Res<ItemDatRoot>>,
    mut records: Local<CommandRecords>,
    mut mode: ResMut<InputMode>,
) {
    let InputMode::SubTarget(state) = &*mode else {
        return;
    };
    let mut command = |ordinal: u16| -> Option<CommandRange> {
        let root = root.as_deref()?.0.as_ref()?;
        record_range(records.of(root)?, ordinal)
    };
    let range = match state.action {
        SubTargetAction::Spell(spell) => catalog
            .as_deref()
            .and_then(|c| c.catalog().ok())
            .and_then(|c| c.metadata(ffxi_dat::spell_catalog::SpellId(spell)).ok())
            .and_then(|record| CommandRange::of_record_code(record.range_code)),
        SubTargetAction::WeaponSkill(skill) => command(skill),
        SubTargetAction::Ability(ability) => {
            ability.checked_add(ABILITY_ORDINAL_BASE).and_then(command)
        }
        _ => return,
    };
    if state.pick_range != range {
        if let InputMode::SubTarget(state) = &mut *mode {
            state.pick_range = range;
        }
    }
}

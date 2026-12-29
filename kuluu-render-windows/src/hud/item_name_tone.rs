//! The colour state of a single-item name cell in an item list.
//!
//! The reference colours such a cell by how the character relates to the item:
//! - Equipped (green): the item has a nonzero equip level and an item with the
//!   same id is worn now.
//! - Equippable (yellow): the item has a nonzero equip level and the character
//!   could equip it now. See [`can_equip`].
//! - Plain (white): everything else, including every level-0 item.
//!
//! The auction Bid list uses it for its single rows. Its stack rows keep their
//! own colour and never take these tones. The rule was observed in the pinned
//! reference with WHM and WAR characters in Bid > Armor > Body; the race,
//! superior-level and locked-slot terms come from code reading only.

use bevy::prelude::Color;
use kuluu_snapshot::SceneSnapshot;

use crate::hud::item_ui;
use crate::hud::style::theme;

/// How an item-list name cell reads for the current character.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ItemNameTone {
    #[default]
    Plain,
    Equippable,
    Equipped,
}

impl ItemNameTone {
    /// The name colour. The game draws equippable names with 0x80909040 (a
    /// pale yellow, sampled about (255, 255, 176-199)), which the Items
    /// window's yellow token matches, and worn names with 0x80509050.
    pub fn color(self) -> Color {
        match self {
            ItemNameTone::Plain => theme::LIST_TEXT,
            ItemNameTone::Equippable => item_ui::USABLE,
            ItemNameTone::Equipped => WORN_NAME,
        }
    }
}

/// The worn-item name colour, a mint green: glyph cores sampled at about
/// (183, 255, 228) in the reference Bid list. The Items window's green token
/// (150, 245, 170) read visibly greener beside it.
pub const WORN_NAME: Color = Color::srgb_u8(183, 255, 228);

/// The item DAT requirements the tone reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquipNeeds {
    /// Equip level; 0 for items that are not equipment.
    pub level: u8,
    /// Superior level (Su1..Su5); 0 when the item requires none.
    pub superior_level: u8,
    /// Equipment slots, bit N for slot N (Main = 0 .. Back = 15).
    pub slot_mask: u16,
    /// Races, bit N for race id N (Hume male = 1 .. Galka = 8).
    pub races_mask: u16,
    /// Jobs, bit N for job id N (WAR = 1).
    pub jobs_mask: u32,
}

impl EquipNeeds {
    pub fn from_dat(item: &ffxi_dat::item_dat::ItemStatic) -> Self {
        EquipNeeds {
            level: item.level,
            superior_level: item.superior_level,
            slot_mask: item.slot_mask,
            races_mask: item.races_mask,
            jobs_mask: item.jobs_mask,
        }
    }
}

/// What the character brings to the test. Unknown values (race `None`, main
/// job 0) make nothing equippable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wearer {
    /// The race id of the character's look.
    pub race: Option<u8>,
    pub main_job: u8,
    pub main_level: u8,
    pub superior_level: u8,
    /// Equipment slots the server has locked, in [`EquipNeeds::slot_mask`] order.
    pub locked_slots: u16,
    /// The item ids worn now, in any slot.
    pub worn: Vec<u16>,
}

impl Wearer {
    /// The local character as the snapshot knows it. The sub job plays no part.
    pub fn from_snapshot(snap: &SceneSnapshot) -> Self {
        let jobs = kuluu_render_core::snapshot::self_jobs(snap);
        Wearer {
            race: crate::hud::auction::self_race(snap),
            main_job: jobs.map_or(0, |j| j.main),
            main_level: jobs.map_or(0, |j| j.main_level),
            superior_level: snap.stats.map_or(0, |s| s.su_level),
            locked_slots: snap.equip_lock_slots,
            worn: snap.equipped.iter().flatten().copied().collect(),
        }
    }
}

/// Whether the character could equip the item now: its race and current main
/// job are in the item's masks, its main-job level is at least the item level,
/// its superior level is at least the item's, and no slot of the item is locked.
pub fn can_equip(needs: &EquipNeeds, wearer: &Wearer) -> bool {
    let has_bit = |mask: u32, id: u8| id < 32 && mask & (1 << id) != 0;
    wearer
        .race
        .is_some_and(|race| has_bit(u32::from(needs.races_mask), race))
        && wearer.main_job != 0
        && has_bit(needs.jobs_mask, wearer.main_job)
        && needs.level <= wearer.main_level
        && needs.superior_level <= wearer.superior_level
        && needs.slot_mask & wearer.locked_slots == 0
}

/// The tone of a single-item name cell for item `item_id`.
pub fn tone(item_id: u16, needs: &EquipNeeds, wearer: &Wearer) -> ItemNameTone {
    if needs.level == 0 {
        ItemNameTone::Plain
    } else if wearer.worn.contains(&item_id) {
        ItemNameTone::Equipped
    } else if can_equip(needs, wearer) {
        ItemNameTone::Equippable
    } else {
        ItemNameTone::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAR: u8 = 1;
    const WHM: u8 = 3;
    const HUME_MALE: u8 = 1;
    const BODY: u16 = 1 << 5;

    /// A Lv.51 WHM body piece for every race.
    fn robe() -> EquipNeeds {
        EquipNeeds {
            level: 51,
            superior_level: 0,
            slot_mask: BODY,
            races_mask: 0x01FE,
            jobs_mask: 1 << WHM,
        }
    }

    fn whm(level: u8) -> Wearer {
        Wearer {
            race: Some(HUME_MALE),
            main_job: WHM,
            main_level: level,
            ..Wearer::default()
        }
    }

    #[test]
    fn the_main_job_bit_decides() {
        assert_eq!(tone(1, &robe(), &whm(99)), ItemNameTone::Equippable);
        let war = Wearer {
            main_job: WAR,
            ..whm(99)
        };
        assert_eq!(tone(1, &robe(), &war), ItemNameTone::Plain);
    }

    #[test]
    fn an_equal_level_passes_and_a_lower_one_fails() {
        assert!(can_equip(&robe(), &whm(51)));
        assert!(!can_equip(&robe(), &whm(50)));
    }

    #[test]
    fn the_sub_job_is_ignored() {
        // A WAR99/WHM49 sees WHM gear white.
        let snap = SceneSnapshot {
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: WAR,
                main_level: 99,
                sub_job: WHM,
                sub_level: 49,
            }),
            ..Default::default()
        };
        let war_whm = Wearer {
            race: Some(HUME_MALE),
            ..Wearer::from_snapshot(&snap)
        };
        assert_eq!((war_whm.main_job, war_whm.main_level), (WAR, 99));
        let lv1_robe = EquipNeeds { level: 1, ..robe() };
        assert!(!can_equip(&lv1_robe, &war_whm));
    }

    #[test]
    fn the_race_bit_decides() {
        let galka_only = EquipNeeds {
            races_mask: 1 << 8,
            ..robe()
        };
        assert!(!can_equip(&galka_only, &whm(99)));
        let galka = Wearer {
            race: Some(8),
            ..whm(99)
        };
        assert!(can_equip(&galka_only, &galka));
        let unknown = Wearer {
            race: None,
            ..whm(99)
        };
        assert!(!can_equip(&robe(), &unknown));
    }

    #[test]
    fn a_locked_slot_blocks_the_item() {
        let locked = Wearer {
            locked_slots: BODY,
            ..whm(99)
        };
        assert!(!can_equip(&robe(), &locked));
        let hands_locked = Wearer {
            locked_slots: 1 << 6,
            ..whm(99)
        };
        assert!(can_equip(&robe(), &hands_locked));
    }

    #[test]
    fn a_superior_requirement_needs_that_superior_level() {
        let su3 = EquipNeeds {
            level: 99,
            superior_level: 3,
            ..robe()
        };
        assert!(!can_equip(&su3, &whm(99)));
        let su3_wearer = Wearer {
            superior_level: 3,
            ..whm(99)
        };
        assert!(can_equip(&su3, &su3_wearer));
    }

    #[test]
    fn a_worn_item_is_green_even_when_the_job_cannot_equip_it() {
        let war = Wearer {
            main_job: WAR,
            worn: vec![7],
            ..whm(99)
        };
        assert_eq!(tone(7, &robe(), &war), ItemNameTone::Equipped);
        assert_eq!(tone(8, &robe(), &war), ItemNameTone::Plain);
    }

    #[test]
    fn a_level_zero_item_stays_white_even_when_worn() {
        let bait = EquipNeeds {
            level: 0,
            jobs_mask: u32::MAX,
            ..robe()
        };
        let wearer = Wearer {
            worn: vec![17],
            ..whm(99)
        };
        assert_eq!(tone(17, &bait, &wearer), ItemNameTone::Plain);
    }

    #[test]
    fn the_snapshot_supplies_jobs_superior_level_locks_and_worn_ids() {
        let mut job_levels = vec![0; 24];
        job_levels[usize::from(WHM)] = 75;
        let mut snap = SceneSnapshot {
            main_job: WHM,
            job_levels,
            equip_lock_slots: BODY,
            stats: Some(kuluu_snapshot::CharStats {
                su_level: 2,
                ..Default::default()
            }),
            ..Default::default()
        };
        snap.equipped[5] = Some(12345);
        let wearer = Wearer::from_snapshot(&snap);
        assert_eq!(
            (
                wearer.main_job,
                wearer.main_level,
                wearer.superior_level,
                wearer.locked_slots,
                wearer.worn,
            ),
            (WHM, 75, 2, BODY, vec![12345])
        );
    }

    #[test]
    fn tones_map_to_white_yellow_and_green() {
        assert_eq!(ItemNameTone::Plain.color(), theme::LIST_TEXT);
        assert_eq!(ItemNameTone::Equippable.color(), item_ui::USABLE);
        assert_eq!(ItemNameTone::Equipped.color(), WORN_NAME);
    }
}

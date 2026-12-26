//! Records of Eminence category tree, read from the install.
//!
//! Provenance: file id 55673 is `ROM/307/24.DAT` on game 30261102_0. The
//! layout and the condition types are recorded in
//! docs/roe-data-sources-20261215.md section 1, "Category record".
//!
//! The file holds 0x1400-byte records with every byte rotated left by 5
//! bits. Record `n` has key `0xF200 + n`. A record holds a child count, up to
//! 27 twenty-byte children, and a name block at 0x238. A child is a key and
//! four conditions; the child shows only when all four pass.

use std::collections::{HashMap, HashSet};

use crate::archive::DatRoot;
use crate::key_item_text::{read_u32_le, text};
use crate::roe_objective::{unrotate, RECORD_LEN, ROE_OBJECTIVE_CLIENTS};

/// File id of the English category tree (`ROM/307/24.DAT` on game
/// 30261102_0).
pub const ROE_CATEGORY_FILE_ID: u32 = 55673;

/// Key of the root category.
pub const ROE_ROOT_KEY: u16 = 0xF200;

const CATEGORY_KEY_END: u16 = 0xF600;
const OBJECTIVE_KEY_BASE: u16 = 0xE000;
const OBJECTIVE_KEY_END: u16 = 0xEFF8;
const CHILD_COUNT_OFFSET: usize = 4;
const CHILDREN_OFFSET: usize = 8;
const CHILD_LEN: usize = 20;
const CONDITIONS_PER_CHILD: usize = 4;
const NAME_BLOCK_OFFSET: usize = 0x238;
/// The child slots end where the name block starts, so a record holds at most 27.
const MAX_CHILDREN: usize = (NAME_BLOCK_OFFSET - CHILDREN_OFFSET) / CHILD_LEN;
const NAME_FIELD: usize = 0;
const COMPLETED_SET_BYTES: usize = 512;
const JOB_COUNT: usize = 22;
const JOB_MASK_BITS: u32 = 0x3F_FFFF;
const UNITY_LEADER_MASK: u8 = 0x1F;

/// What a child key names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoeChildKey {
    /// A subcategory; the value is the full key, `0xF200 + number`.
    Category(u16),
    /// An objective; the value is the objective id (`key - 0xE000`).
    Objective(u16),
    /// A key in a range whose file was not researched (0xEFF8, 0xF000,
    /// 0xF600 and above).
    Unresearched(u16),
}

impl RoeChildKey {
    fn from_key(key: u16) -> Option<Self> {
        match key {
            0 | OBJECTIVE_KEY_BASE => None,
            ROE_ROOT_KEY..CATEGORY_KEY_END => Some(Self::Category(key)),
            OBJECTIVE_KEY_BASE..OBJECTIVE_KEY_END => {
                Some(Self::Objective(key - OBJECTIVE_KEY_BASE))
            }
            _ => Some(Self::Unresearched(key)),
        }
    }
}

/// One visibility condition of a child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoeCondition {
    /// Type 0.
    Always,
    /// Type 1: the objective is in the completed set.
    ObjectiveCompleted(u16),
    /// Type 2: every job in the mask (bits 0-21) has a level above 0.
    JobsUnlocked { mask: u32 },
    /// Type 3: the job has at least the level.
    JobLevel { job: u8, level: u8 },
    /// Type 4: a player flag bit is set. The flag source is not identified.
    PlayerFlag(u16),
    /// Type 5: the skill is at least the value.
    Skill { skill: u8, level: u16 },
    /// Type 6: byte `index` of the Unity data in packet 0x110 equals `value`.
    UnityByte { index: u8, value: u8 },
    /// Type 7: the Unity leader equals the value.
    UnityLeader(u8),
    /// Type 8: any job from 1 to 22 has at least the level.
    AnyJobLevel(u8),
    /// A type outside 0 to 8; kept so a later build does not misread it.
    Unknown { kind: u8, value: u16, aux: u8 },
}

impl RoeCondition {
    fn decode(raw: &[u8]) -> Self {
        let value = u16::from_le_bytes([raw[0], raw[1]]);
        let aux = raw[2];
        let (byte0, byte1) = (raw[0], raw[1]);
        match raw[3] {
            0 => Self::Always,
            1 => Self::ObjectiveCompleted(value),
            2 => Self::JobsUnlocked {
                mask: (u32::from(value) | u32::from(aux) << 16) & JOB_MASK_BITS,
            },
            3 => Self::JobLevel {
                job: byte1,
                level: byte0,
            },
            4 => Self::PlayerFlag(value),
            5 => Self::Skill {
                skill: aux,
                level: value,
            },
            6 => Self::UnityByte {
                index: byte1,
                value: byte0,
            },
            7 => Self::UnityLeader(byte0),
            8 => Self::AnyJobLevel(byte0),
            kind => Self::Unknown { kind, value, aux },
        }
    }

    /// Whether the condition passes. [`RoeCondition::Unknown`] never passes.
    pub fn passes(&self, state: &RoeState) -> bool {
        match *self {
            Self::Always => true,
            Self::ObjectiveCompleted(id) => state.is_completed(id),
            Self::JobsUnlocked { mask } => {
                (1..=JOB_COUNT).all(|job| mask >> (job - 1) & 1 == 0 || state.job_level(job) > 0)
            }
            Self::JobLevel { job, level } => state.job_level(usize::from(job)) >= level,
            Self::PlayerFlag(bit) => state.flags.contains(&bit),
            Self::Skill { skill, level } => state.skills.get(&skill).copied().unwrap_or(0) >= level,
            Self::UnityByte { index, value } => {
                state.unity_bytes.get(usize::from(index)).copied() == Some(value)
            }
            Self::UnityLeader(leader) => state.unity_leader & UNITY_LEADER_MASK == leader,
            Self::AnyJobLevel(level) => (1..=JOB_COUNT).any(|job| state.job_level(job) >= level),
            Self::Unknown { .. } => false,
        }
    }
}

/// Player state the conditions read. The default is a new character with
/// nothing completed.
#[derive(Debug, Clone, Default)]
pub struct RoeState {
    /// The completed set: bit `id & 7` of byte `id >> 3`, as packet 0x112
    /// carries it.
    pub completed: Vec<u8>,
    /// Job levels; index 0 is unused, jobs 1 to 22 follow.
    pub job_levels: Vec<u8>,
    pub skills: HashMap<u8, u16>,
    pub flags: HashSet<u16>,
    /// The eight Unity bytes at offset 0x0C of packet 0x110.
    pub unity_bytes: Vec<u8>,
    pub unity_leader: u8,
}

impl RoeState {
    /// State whose only content is the completed objectives.
    pub fn with_completed(ids: impl IntoIterator<Item = u16>) -> Self {
        let mut completed = vec![0u8; COMPLETED_SET_BYTES];
        for id in ids {
            if let Some(byte) = completed.get_mut(usize::from(id >> 3)) {
                *byte |= 1 << (id & 7);
            }
        }
        Self {
            completed,
            ..Self::default()
        }
    }

    pub fn is_completed(&self, id: u16) -> bool {
        self.completed
            .get(usize::from(id >> 3))
            .is_some_and(|byte| byte >> (id & 7) & 1 != 0)
    }

    fn job_level(&self, job: usize) -> u8 {
        self.job_levels.get(job).copied().unwrap_or(0)
    }
}

/// One child entry: a key and its four conditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoeChild {
    pub key: RoeChildKey,
    pub conditions: [RoeCondition; CONDITIONS_PER_CHILD],
}

impl RoeChild {
    pub fn is_visible(&self, state: &RoeState) -> bool {
        self.conditions.iter().all(|c| c.passes(state))
    }
}

/// One category record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoeCategory {
    pub key: u16,
    pub name: String,
    pub children: Vec<RoeChild>,
}

impl RoeCategory {
    /// The children that pass all their conditions, in file order.
    pub fn visible_children(&self, state: &RoeState) -> Vec<RoeChild> {
        self.children
            .iter()
            .filter(|child| child.is_visible(state))
            .copied()
            .collect()
    }
}

/// The category tree, by category key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoeCategoryTree {
    categories: HashMap<u16, RoeCategory>,
}

impl RoeCategoryTree {
    /// `None` when the bytes are not a whole number of records. Records
    /// without the expected key are skipped.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(RECORD_LEN) {
            return None;
        }
        let mut categories = HashMap::new();
        for (index, stored) in bytes.as_chunks::<RECORD_LEN>().0.iter().enumerate() {
            let expected = u16::try_from(usize::from(ROE_ROOT_KEY) + index).ok()?;
            if expected >= CATEGORY_KEY_END {
                break;
            }
            if let Some(category) = parse_record(&unrotate(stored), expected) {
                categories.insert(category.key, category);
            }
        }
        Some(Self { categories })
    }

    /// Empty for an unsupported build, unresolved file id, or rejected table.
    pub fn open_from_root(root: &DatRoot) -> Self {
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!(
                "roe categories: client {} was not read; expected a supported client",
                root.profile().name()
            );
            return Self::default();
        }
        let path = match root.resolve(ROE_CATEGORY_FILE_ID) {
            Ok(loc) => loc.path_under(root),
            Err(e) => {
                eprintln!("roe categories: file id {ROE_CATEGORY_FILE_ID} unresolved ({e})");
                return Self::default();
            }
        };
        let tree = std::fs::read(&path).ok().and_then(|b| Self::parse(&b));
        tree.unwrap_or_else(|| {
            eprintln!("roe categories: {} rejected", path.display());
            Self::default()
        })
    }

    /// A tree of the given categories, for callers that build one without
    /// an install.
    pub fn from_categories(categories: impl IntoIterator<Item = RoeCategory>) -> Self {
        Self {
            categories: categories
                .into_iter()
                .map(|category| (category.key, category))
                .collect(),
        }
    }

    pub fn get(&self, key: u16) -> Option<&RoeCategory> {
        self.categories.get(&key)
    }

    pub fn root(&self) -> Option<&RoeCategory> {
        self.get(ROE_ROOT_KEY)
    }

    pub fn len(&self) -> usize {
        self.categories.len()
    }

    pub fn is_empty(&self) -> bool {
        self.categories.is_empty()
    }

    /// The visible children of a category; empty for an unknown key.
    pub fn visible_children(&self, key: u16, state: &RoeState) -> Vec<RoeChild> {
        self.get(key)
            .map(|category| category.visible_children(state))
            .unwrap_or_default()
    }
}

fn parse_record(record: &[u8], expected_key: u16) -> Option<RoeCategory> {
    if read_u32_le(record, 0)? != u32::from(expected_key) {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([
        *record.get(CHILD_COUNT_OFFSET)?,
        *record.get(CHILD_COUNT_OFFSET + 1)?,
    ]));
    if count > MAX_CHILDREN {
        return None;
    }
    let mut children = Vec::new();
    for index in 0..count {
        let start = CHILDREN_OFFSET + index * CHILD_LEN;
        let entry = record.get(start..start + CHILD_LEN)?;
        let key = u16::from_le_bytes([entry[0], entry[1]]);
        let Some(key) = RoeChildKey::from_key(key) else {
            continue;
        };
        let mut conditions = [RoeCondition::Always; CONDITIONS_PER_CHILD];
        for (slot, raw) in conditions.iter_mut().zip(entry[4..].as_chunks::<4>().0) {
            *slot = RoeCondition::decode(raw);
        }
        children.push(RoeChild { key, conditions });
    }
    let name = text(record.get(NAME_BLOCK_OFFSET..)?, NAME_FIELD).unwrap_or_default();
    Some(RoeCategory {
        key: expected_key,
        name,
        children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roe_objective::{RoeObjectiveTable, ROE_OBJECTIVE_CLIENTS};

    fn child(key: u16, conditions: [[u8; 4]; 4]) -> Vec<u8> {
        let mut out = key.to_le_bytes().to_vec();
        out.extend([0, 0]);
        out.extend(conditions.concat());
        out
    }

    fn stored(key: u32, name: &str, children: &[Vec<u8>]) -> Vec<u8> {
        let mut plain = vec![0u8; RECORD_LEN];
        plain[..4].copy_from_slice(&key.to_le_bytes());
        plain[CHILD_COUNT_OFFSET] = children.len() as u8;
        for (i, c) in children.iter().enumerate() {
            let at = CHILDREN_OFFSET + i * CHILD_LEN;
            plain[at..at + CHILD_LEN].copy_from_slice(c);
        }
        let block = &mut plain[NAME_BLOCK_OFFSET..];
        block[..4].copy_from_slice(&1u32.to_le_bytes());
        block[4..8].copy_from_slice(&12u32.to_le_bytes());
        block[12 + 28..12 + 28 + name.len()].copy_from_slice(name.as_bytes());
        plain.iter().map(|b| b.rotate_left(5)).collect()
    }

    const ALWAYS: [u8; 4] = [0; 4];

    #[test]
    fn conditions_decode_and_gate_children() {
        let done_1 = [1, 0, 0, 1];
        let kids = [
            child(0xF201, [ALWAYS; 4]),
            child(0xE001, [done_1, ALWAYS, ALWAYS, ALWAYS]),
            child(0, [ALWAYS; 4]),
            child(0xE000, [ALWAYS; 4]),
            child(0xF000, [ALWAYS; 4]),
            child(0xE002, [[9, 0, 0, 9], ALWAYS, ALWAYS, ALWAYS]),
        ];
        let mut bytes = stored(0xF200, "Root", &kids);
        bytes.extend(stored(0xF201, "Sub", &[]));
        let tree = RoeCategoryTree::parse(&bytes).unwrap();
        let root = tree.root().unwrap();
        assert_eq!(root.name, "Root");
        assert_eq!(root.children.len(), 4, "keys 0 and 0xE000 are skipped");
        assert_eq!(tree.get(0xF201).unwrap().name, "Sub");
        assert_eq!(
            root.children[3].conditions[0],
            RoeCondition::Unknown {
                kind: 9,
                value: 9,
                aux: 0
            }
        );
        let keys = |state: &RoeState| -> Vec<RoeChildKey> {
            tree.visible_children(ROE_ROOT_KEY, state)
                .iter()
                .map(|c| c.key)
                .collect()
        };
        assert_eq!(
            keys(&RoeState::default()),
            [
                RoeChildKey::Category(0xF201),
                RoeChildKey::Unresearched(0xF000)
            ]
        );
        assert_eq!(keys(&RoeState::with_completed([1])).len(), 3);
    }

    #[test]
    fn a_child_count_past_the_name_block_rejects_the_record() {
        let mut plain: Vec<u8> = stored(0xF200, "Root", &[])
            .iter()
            .map(|b| b.rotate_right(5))
            .collect();
        plain[CHILD_COUNT_OFFSET] = MAX_CHILDREN as u8;
        assert!(parse_record(&plain, 0xF200).is_some());
        plain[CHILD_COUNT_OFFSET] = MAX_CHILDREN as u8 + 1;
        assert!(parse_record(&plain, 0xF200).is_none());
    }

    #[test]
    fn typed_conditions_read_their_state() {
        let mut state = RoeState::with_completed([]);
        state.job_levels = vec![0, 0, 12];
        assert!(RoeCondition::decode(&[12, 2, 0, 3]).passes(&state));
        assert!(!RoeCondition::decode(&[13, 2, 0, 3]).passes(&state));
        assert!(RoeCondition::decode(&[1, 0, 0, 8]).passes(&state));
        assert!(RoeCondition::decode(&[0b110, 0, 0, 2]).passes(&RoeState {
            job_levels: vec![0, 0, 1, 1],
            ..RoeState::default()
        }));
        assert!(!RoeCondition::decode(&[0b110, 0, 0, 2]).passes(&state));
        state.unity_bytes = vec![0, 4];
        assert!(RoeCondition::decode(&[4, 1, 0, 6]).passes(&state));
        state.unity_leader = 0x23;
        assert!(RoeCondition::decode(&[3, 0, 0, 7]).passes(&state));
    }

    /// The tree of docs/roe-data-sources-20261215.md for a new character.
    /// Self-skips without an install.
    #[test]
    fn installed_tree_shows_the_new_character_path() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let tree = RoeCategoryTree::open_from_root(&root);
        let objectives = RoeObjectiveTable::open_from_root(&root);
        let state = RoeState::default();
        let names = |key: u16| -> Vec<String> {
            tree.visible_children(key, &state)
                .iter()
                .filter_map(|c| match c.key {
                    RoeChildKey::Category(k) => tree.get(k).map(|c| c.name.clone()),
                    RoeChildKey::Objective(id) => objectives.get(id).map(|o| o.name.clone()),
                    RoeChildKey::Unresearched(_) => None,
                })
                .collect()
        };
        assert_eq!(tree.root().unwrap().key, ROE_ROOT_KEY);
        assert_eq!(names(ROE_ROOT_KEY), ["Tutorial", "Other"]);
        let tutorial = tree.visible_children(ROE_ROOT_KEY, &state)[0];
        let RoeChildKey::Category(tutorial) = tutorial.key else {
            panic!("Tutorial is a category");
        };
        assert_eq!(names(tutorial), ["Basics"]);
        let RoeChildKey::Category(basics) = tree.visible_children(tutorial, &state)[0].key else {
            panic!("Basics is a category");
        };
        assert_eq!(names(basics), ["First Step Forward"]);
        let after = RoeState::with_completed([1]);
        assert!(tree.visible_children(ROE_ROOT_KEY, &after).len() > 2);
    }

    /// The Trust Ascension branch of docs/trust-ascension-research-20261202.md,
    /// F7. Self-skips without an install.
    #[test]
    fn installed_trust_ascension_branch_holds_the_slot_objectives() {
        const TRUST_ASCENSION: u16 = 0xF21A;
        const UNLOCK_RECORD: u16 = 4044;
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let tree = RoeCategoryTree::open_from_root(&root);
        let objectives = RoeObjectiveTable::open_from_root(&root);
        let subcategories: Vec<Vec<u16>> = tree
            .get(TRUST_ASCENSION)
            .expect("Trust Ascension category")
            .children
            .iter()
            .map(|child| {
                let RoeChildKey::Category(key) = child.key else {
                    panic!("a Trust Ascension child is a category");
                };
                tree.get(key)
                    .expect("subcategory")
                    .children
                    .iter()
                    .map(|c| match c.key {
                        RoeChildKey::Objective(id) => id,
                        other => panic!("not an objective: {other:?}"),
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            subcategories,
            [vec![1093, 1094], vec![1102, 1103], vec![1109]]
        );
        assert!(subcategories
            .concat()
            .iter()
            .all(|&id| objectives.get(id).is_some()));
        let shows = |state: &RoeState| {
            tree.visible_children(ROE_ROOT_KEY, state)
                .iter()
                .any(|c| c.key == RoeChildKey::Category(TRUST_ASCENSION))
        };
        assert!(shows(&RoeState::with_completed([1, UNLOCK_RECORD])));
        assert!(!shows(&RoeState::with_completed([1])));
    }
}

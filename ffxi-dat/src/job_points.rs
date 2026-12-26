//! The Job Points menu tables: each job's help line, category names and
//! descriptions, and its gifts. The pages they feed are in
//! docs/job-points-observations-20261223.md and
//! docs/job-points-gifts-observations-20261223.md.

use crate::menu_text::MenuTextTable;
use crate::DatRoot;

/// English Job Point category table (logical text file 55694).
pub const JOB_POINT_TEXT_FILE_ID: u32 = 55694;
/// Categories each job carries.
pub const JOB_POINT_CATEGORIES: u8 = 10;
/// Entries of one job's category block; a category takes a name and a
/// description entry.
const ENTRIES_PER_JOB: u16 = 64;
/// The bits of a category id below the job id.
const CATEGORY_BITS: u16 = 5;
/// English gift names and effects (`ROM/324/59.DAT`).
pub const JOB_GIFT_TEXT_FILE_ID: u32 = 55674;
/// The points each gift needs: job `j` reads file `base + j`, one `u16` per
/// gift slot, 0 in a slot that is not listed.
pub const JOB_GIFT_POINTS_FILE_BASE: u32 = 100407;
/// Gift slots of one job; a slot takes a name and an effect entry.
const GIFT_SLOTS: u16 = 256;
/// Jobs the gift tables cover, from job 1.
const GIFT_JOBS: u8 = 22;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobGift<'a> {
    pub name: &'a str,
    pub effect: Vec<&'a str>,
    /// Spent job points that reach the gift.
    pub points: u16,
}

/// The id of one category on the wire: `job << 5 | category`.
pub fn category_id(job: u8, category: u8) -> u16 {
    u16::from(job) << CATEGORY_BITS | u16::from(category)
}

/// The job and category of a wire id.
pub fn split_category_id(id: u16) -> (u16, u16) {
    (id >> CATEGORY_BITS, id & ((1 << CATEGORY_BITS) - 1))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobPointCategory<'a> {
    pub name: &'a str,
    /// The description lines: the effect, then the increase per level.
    pub description: Vec<&'a str>,
}

#[derive(Debug, Clone, Default)]
pub struct JobPointTable {
    table: MenuTextTable,
    gift_text: MenuTextTable,
    /// Indexed by job id minus one.
    gift_points: Vec<Vec<u16>>,
}

impl JobPointTable {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            table: MenuTextTable::open_from_root(root, JOB_POINT_TEXT_FILE_ID),
            gift_text: MenuTextTable::open_from_root(root, JOB_GIFT_TEXT_FILE_ID),
            gift_points: (1..=GIFT_JOBS)
                .map(|job| read_gift_points(root, job))
                .collect(),
        }
    }

    pub fn from_entries(entries: Vec<String>) -> Self {
        Self {
            table: MenuTextTable::from_entries(entries),
            ..Self::default()
        }
    }

    /// Adds gift tables: the text entries and, from job 1, each job's points.
    pub fn with_gifts(mut self, entries: Vec<String>, points: Vec<Vec<u16>>) -> Self {
        self.gift_text = MenuTextTable::from_entries(entries);
        self.gift_points = points;
        self
    }

    /// The gifts of a job in table order, which rises by points.
    pub fn gifts(&self, job: u8) -> Vec<JobGift<'_>> {
        let Some(block) = job.checked_sub(1) else {
            return Vec::new();
        };
        let Some(points) = self.gift_points.get(usize::from(block)) else {
            return Vec::new();
        };
        let first = u16::from(block) * GIFT_SLOTS * 2;
        (0..GIFT_SLOTS)
            .zip(points)
            .filter(|(_, points)| **points != 0)
            .filter_map(|(slot, points)| {
                let name = self.gift_text.get(first + slot * 2)?.trim_end();
                let effect = self.gift_text.get(first + slot * 2 + 1)?;
                (!name.is_empty()).then(|| JobGift {
                    name,
                    effect: effect
                        .lines()
                        .map(str::trim_end)
                        .filter(|line| !line.is_empty())
                        .collect(),
                    points: *points,
                })
            })
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// The line the job list shows under a job.
    pub fn job_help(&self, job: u8) -> Option<&str> {
        (job != 0)
            .then(|| self.text(u16::from(job) * 2 + 1))
            .flatten()
    }

    pub fn category(&self, job: u8, category: u8) -> Option<JobPointCategory<'_>> {
        if job == 0 || category >= JOB_POINT_CATEGORIES {
            return None;
        }
        let first = u16::from(job) * ENTRIES_PER_JOB + u16::from(category) * 2;
        let name = self.text(first)?;
        let description = self
            .table
            .get(first + 1)
            .map(|text| {
                text.lines()
                    .map(str::trim_end)
                    .filter(|line| !line.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Some(JobPointCategory { name, description })
    }

    /// The category a wire id names.
    pub fn category_by_id(&self, id: u16) -> Option<JobPointCategory<'_>> {
        let (job, category) = split_category_id(id);
        self.category(u8::try_from(job).ok()?, u8::try_from(category).ok()?)
    }

    /// Unused slots hold Japanese placeholders in the English table.
    fn text(&self, index: u16) -> Option<&str> {
        self.table
            .get(index)
            .map(str::trim_end)
            .filter(|text| !text.is_empty() && text.is_ascii())
    }
}

/// Empty when the file is missing.
fn read_gift_points(root: &DatRoot, job: u8) -> Vec<u16> {
    let bytes = root
        .resolve(JOB_GIFT_POINTS_FILE_BASE + u32::from(job))
        .map_err(|e| e.to_string())
        .and_then(|loc| std::fs::read(loc.path_under(root)).map_err(|e| e.to_string()));
    match bytes {
        Ok(bytes) => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect(),
        Err(e) => {
            eprintln!("job gifts: job {job} points unread ({e})");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> JobPointTable {
        let mut entries = vec![String::new(); 64 * 3];
        entries[3] = "Help for job 1.".into();
        entries[64] = "First".into();
        entries[65] = "Does a thing.\nIncrease it by 2.".into();
        entries[64 + 18] = "Tenth".into();
        entries[64 + 20] = "ダミー".into();
        JobPointTable::from_entries(entries)
    }

    #[test]
    fn category_entries_follow_the_job_block() {
        let table = table();
        assert_eq!(table.job_help(1), Some("Help for job 1."));
        let first = table.category(1, 0).unwrap();
        assert_eq!(first.name, "First");
        assert_eq!(first.description, ["Does a thing.", "Increase it by 2."]);
        assert_eq!(table.category(1, 9).unwrap().name, "Tenth");
        assert_eq!(table.category_by_id(category_id(1, 0)), Some(first));
    }

    #[test]
    fn missing_placeholder_and_out_of_range_entries_are_none() {
        let table = table();
        assert_eq!(table.job_help(0), None);
        assert_eq!(table.category(0, 0), None);
        assert_eq!(table.category(1, 1), None);
        assert_eq!(table.category(1, JOB_POINT_CATEGORIES), None);
        assert_eq!(table.category(2, 0), None);
        assert_eq!(table.category(9, 0), None);
    }

    #[test]
    fn ids_split_into_job_and_category() {
        assert_eq!(category_id(1, 0), 32);
        assert_eq!(split_category_id(category_id(22, 9)), (22, 9));
    }

    #[test]
    fn gifts_skip_unlisted_slots_and_follow_the_job_block() {
        let mut entries = vec![String::new(); 1024];
        entries[512] = "Gift A".into();
        entries[513] = "Does A.".into();
        entries[516] = "Gift C".into();
        entries[517] = "Does C.".into();
        let table = JobPointTable::default().with_gifts(entries, vec![vec![], vec![5, 0, 10]]);
        let gifts = table.gifts(2);
        assert_eq!(
            gifts.iter().map(|g| (g.name, g.points)).collect::<Vec<_>>(),
            [("Gift A", 5), ("Gift C", 10)]
        );
        assert_eq!(gifts[1].effect, ["Does C."]);
        assert!(table.gifts(0).is_empty());
        assert!(table.gifts(1).is_empty());
        assert!(table.gifts(3).is_empty());
    }

    #[test]
    fn the_install_table_names_every_category() {
        let Some(path) = std::env::var_os("FFXI_DAT_PATH") else {
            eprintln!("skipping: FFXI_DAT_PATH unset");
            return;
        };
        let table = JobPointTable::open(&DatRoot::open(path).expect("install"));
        for job in 1..=22 {
            assert!(table.job_help(job).is_some(), "job {job}");
            for category in 0..JOB_POINT_CATEGORIES {
                let entry = table.category(job, category);
                assert!(
                    entry.is_some_and(|entry| !entry.description.is_empty()),
                    "job {job} category {category}"
                );
            }
            let gifts = table.gifts(job);
            assert!(!gifts.is_empty(), "job {job} gifts");
            assert!(gifts
                .windows(2)
                .all(|pair| pair[0].points <= pair[1].points));
            assert!(
                gifts.iter().all(|gift| !gift.effect.is_empty()),
                "job {job}"
            );
        }
    }
}

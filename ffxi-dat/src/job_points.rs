//! The Job Points menu table: each job's help line and category names and
//! descriptions. The pages it feeds are in
//! docs/job-points-observations-20261223.md.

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
}

impl JobPointTable {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            table: MenuTextTable::open_from_root(root, JOB_POINT_TEXT_FILE_ID),
        }
    }

    pub fn from_entries(entries: Vec<String>) -> Self {
        Self {
            table: MenuTextTable::from_entries(entries),
        }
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
        }
    }
}

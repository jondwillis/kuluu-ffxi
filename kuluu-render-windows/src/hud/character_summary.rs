//! The identity block shared by the Status and Equipment sidebars: the own
//! character's name, main and support job lines, item level and superior
//! level. Both views derive it from the latest snapshot, so they format the
//! same fields the same way.

use kuluu_snapshot::SceneSnapshot;

use super::status_panel::job_abbrev;
use super::status_text::StatusText;
use kuluu_render_core::snapshot::{resolve_self, self_jobs, SelfJobs};

/// Name, job lines and item level lines of the own character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSummary {
    pub name: String,
    /// The main job line, for example "Lv99 White Mage".
    pub job: String,
    /// The support job line, for example "Lv49 White Mage"; empty without a
    /// support job.
    pub sub_job: String,
    /// The item level number, or "---" when none is set.
    pub item_level: String,
    /// The superior equipment level.
    pub su_level: u8,
}

impl CharacterSummary {
    /// The item level value after the "ILv" label: "---/ Su 0" or "119/ Su 0".
    pub fn item_level_value(&self) -> String {
        format!("{}/ Su {}", self.item_level, self.su_level)
    }

    /// The whole item level line the Equipment sidebar draws: "ILv ---/ Su 0".
    pub fn item_level_line(&self) -> String {
        format!("ILv {}", self.item_level_value())
    }
}

/// The main and support job lines, each "Lv99 White Mage", with the level
/// right-aligned in two places so a level below 10 reads "Lv 2 Monk". Job
/// names come from the game's job table when it is available.
pub fn job_lines(jobs: Option<SelfJobs>, text: &StatusText) -> (String, String) {
    let Some(jobs) = jobs else {
        return ("Lv —".to_string(), String::new());
    };
    let line = |job: u8, level: u8| {
        let abbrev = job_abbrev(job);
        let name = text.job_name(job).unwrap_or(&abbrev);
        format!("Lv{level:>2} {name}")
    };
    let main = line(jobs.main, jobs.main_level);
    let sub = if jobs.sub == 0 {
        String::new()
    } else {
        line(jobs.sub, jobs.sub_level)
    };
    (main, sub)
}

/// Derives the identity block from the latest snapshot. Nothing is retained:
/// a job change or a new character is visible on the next draw.
pub fn character_summary(snap: &SceneSnapshot, text: &StatusText) -> CharacterSummary {
    let me = resolve_self(&snap.party, snap.self_char_id);
    let (job, sub_job) = job_lines(self_jobs(snap), text);
    let stats = snap.stats.as_ref();
    let name = me
        .and_then(|me| me.name.clone())
        .or_else(|| snap.char_name.clone())
        .unwrap_or_else(|| "—".to_string());
    let item_level = match stats.map(|stats| stats.item_level) {
        Some(level) if level > 0 => level.to_string(),
        _ => "---".to_string(),
    };
    let su_level = stats.map_or(0, |stats| stats.su_level);
    CharacterSummary {
        name,
        job,
        sub_job,
        item_level,
        su_level,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{CharStats, CliStatusJobContext, PartyMember};

    fn snapshot() -> SceneSnapshot {
        SceneSnapshot {
            self_char_id: Some(7),
            party: vec![PartyMember {
                id: 7,
                act_index: 0,
                name: Some("Surveyref".into()),
                hp: 52,
                mp: 0,
                tp: 0,
                hp_pct: 100,
                mp_pct: 0,
                zone_no: 0,
                main_job: 0,
                main_job_lv: 0,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }],
            stats: Some(CharStats::default()),
            ..Default::default()
        }
    }

    #[test]
    fn a_support_job_gets_its_own_line_and_level() {
        let mut snap = snapshot();
        snap.received_clistatus_jobs = Some(CliStatusJobContext {
            main_job: 17,
            main_level: 99,
            sub_job: 3,
            sub_level: 49,
        });
        let summary = character_summary(&snap, &StatusText::default());
        assert_eq!(summary.name, "Surveyref");
        assert_eq!(summary.job, "Lv99 Corsair");
        assert_eq!(summary.sub_job, "Lv49 White Mage");
        assert_eq!(summary.item_level_line(), "ILv ---/ Su 0");
    }

    #[test]
    fn a_solo_job_has_no_support_line_and_low_levels_are_padded() {
        let mut snap = snapshot();
        snap.received_clistatus_jobs = Some(CliStatusJobContext {
            main_job: 2,
            main_level: 2,
            sub_job: 0,
            sub_level: 0,
        });
        let summary = character_summary(&snap, &StatusText::default());
        assert_eq!(summary.job, "Lv 2 Monk");
        assert_eq!(summary.sub_job, "");
    }

    #[test]
    fn item_level_and_superior_level_come_from_the_stats() {
        let mut snap = snapshot();
        snap.stats = Some(CharStats {
            item_level: 119,
            su_level: 5,
            ..Default::default()
        });
        let summary = character_summary(&snap, &StatusText::default());
        assert_eq!(summary.item_level, "119");
        assert_eq!(summary.item_level_line(), "ILv 119/ Su 5");
    }

    #[test]
    fn missing_jobs_and_stats_keep_the_placeholders() {
        let mut snap = snapshot();
        snap.stats = None;
        let summary = character_summary(&snap, &StatusText::default());
        assert_eq!(summary.job, "Lv —");
        assert_eq!(summary.sub_job, "");
        assert_eq!(summary.item_level_line(), "ILv ---/ Su 0");
    }
}

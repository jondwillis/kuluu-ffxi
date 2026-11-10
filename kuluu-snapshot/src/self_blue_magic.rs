//! Optional current Blue Magic selection sources, independent from learned spells and readiness.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurrentJobOrigin {
    Login,
    JobInfo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
/// Current jobs from the shared LOGIN/JOB_INFO cache, independent from CLISTATUS.
pub struct CurrentJobPair {
    pub main: u8,
    pub sub: u8,
    pub origin: CurrentJobOrigin,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlueMagicTableSource {
    Unknown,
    InitializedMarkerZero,
    /// Unmodified relative selection bytes, including zero; these are not full spell identifiers.
    ReceivedBlue {
        selected: [u8; 20],
        /// Opaque received prefix bytes, unavailable for legacy publications.
        #[serde(default)]
        opaque_prefix: Option<[u8; 2]>,
    },
    ReceivedOtherJob {
        job: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfBlueMagicSources {
    pub self_id: u32,
    pub zone_id: u16,
    pub epoch: u64,
    pub revision: u64,
    pub jobs: Option<CurrentJobPair>,
    pub tables: [BlueMagicTableSource; 2],
}

impl SelfBlueMagicSources {
    /// Reads the Blue Magic collection's variant zero without interpreting raw zero as an empty slot.
    /// Unknown native sources remain unavailable; known original getter fallbacks retain zero.
    pub fn selected_index(&self, table: usize, slot: usize) -> Option<u8> {
        self.jobs?;
        if slot >= 20 {
            return None;
        }
        match self.tables.get(table)? {
            BlueMagicTableSource::Unknown => None,
            BlueMagicTableSource::InitializedMarkerZero => Some(0),
            BlueMagicTableSource::ReceivedBlue { selected, .. } => Some(selected[slot]),
            BlueMagicTableSource::ReceivedOtherJob { .. } => Some(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blue_getter_distinguishes_unknown_initialized_and_received_zero() {
        let mut source = SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 1,
            revision: 2,
            jobs: Some(CurrentJobPair {
                main: 16,
                sub: 1,
                origin: CurrentJobOrigin::Login,
            }),
            tables: [
                BlueMagicTableSource::Unknown,
                BlueMagicTableSource::InitializedMarkerZero,
            ],
        };
        assert_eq!(source.selected_index(0, 0), None);
        assert_eq!(source.selected_index(1, 0), Some(0));
        source.tables[0] = BlueMagicTableSource::ReceivedBlue {
            selected: [0; 20],
            opaque_prefix: None,
        };
        assert_eq!(source.selected_index(0, 19), Some(0));
        assert_ne!(source.tables[0], source.tables[1]);
        assert_eq!(source.selected_index(0, 20), None);
        assert_eq!(source.selected_index(2, 0), None);
        source.tables[0] = BlueMagicTableSource::ReceivedOtherJob { job: 1 };
        assert_eq!(source.selected_index(0, 0), Some(0));
        let other = serde_json::to_value(&source.tables[0]).unwrap();
        assert_eq!(other, serde_json::json!({"ReceivedOtherJob": {"job": 1}}));
        assert_eq!(
            serde_json::from_value::<BlueMagicTableSource>(other).unwrap(),
            source.tables[0]
        );
        source.jobs = None;
        assert_eq!(source.selected_index(1, 0), None);
    }

    #[test]
    fn optional_blue_source_roundtrips_and_legacy_json_omission_is_unknown() {
        let source = SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 1,
            revision: 2,
            jobs: Some(CurrentJobPair {
                main: 16,
                sub: 16,
                origin: CurrentJobOrigin::JobInfo,
            }),
            tables: [
                BlueMagicTableSource::ReceivedBlue {
                    selected: [255; 20],
                    opaque_prefix: Some([0xa5, 0x5a]),
                },
                BlueMagicTableSource::Unknown,
            ],
        };
        let snapshot = crate::SceneSnapshot {
            self_blue_magic_sources: Some(source),
            ..Default::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        assert_eq!(
            postcard::from_bytes::<crate::SceneSnapshot>(&bytes)
                .unwrap()
                .self_blue_magic_sources,
            snapshot.self_blue_magic_sources
        );
        let mut json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            serde_json::from_value::<crate::SceneSnapshot>(json.clone())
                .unwrap()
                .self_blue_magic_sources,
            snapshot.self_blue_magic_sources
        );
        json["self_blue_magic_sources"]["tables"][0]["ReceivedBlue"]
            .as_object_mut()
            .unwrap()
            .remove("opaque_prefix");
        let legacy: crate::SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
        let legacy_source = legacy.self_blue_magic_sources.unwrap();
        assert_eq!(legacy_source.selected_index(0, 19), Some(255));
        assert!(matches!(
            legacy_source.tables[0],
            BlueMagicTableSource::ReceivedBlue {
                opaque_prefix: None,
                ..
            }
        ));
        json.as_object_mut()
            .unwrap()
            .remove("self_blue_magic_sources");
        assert!(
            serde_json::from_value::<crate::SceneSnapshot>(json)
                .unwrap()
                .self_blue_magic_sources
                .is_none()
        );
    }
}

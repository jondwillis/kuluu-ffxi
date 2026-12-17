use serde::{Deserialize, Serialize};

use super::DecodeError;

/// The progress block of one s2c 0x075, laid out by the packet's mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveProgress {
    /// Mode 0xFFFF: every row with a name draws a name and a bar.
    Rows(Vec<ObjectiveRow>),
    /// Mode 0xFFFE: every row draws its name, and a bar only when its
    /// progress is not negative.
    RowsOptionalBar(Vec<ObjectiveRow>),
    /// Mode 0x1000: the score line and two faction bars.
    Scoreboard(ObjectiveScoreboard),
    /// Any other mode draws no progress block.
    None,
}

/// One named progress row. `progress` is a percentage; a negative value in
/// mode 0xFFFE hides the bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveRow {
    pub progress: i32,
    pub name: String,
}

/// The mode 0x1000 score block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveScoreboard {
    pub marchland_score: i32,
    pub stronghold_score: i32,
    pub marchland_progress: u32,
    pub marchland_max: u32,
    pub stronghold_progress: u32,
    pub stronghold_max: u32,
    pub marchland_override: u32,
    pub stronghold_override: u32,
}

/// The fence circle. Every packet carries it; a zero radius removes it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveFence {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub render_distance: f32,
    pub blue: bool,
}

/// One s2c 0x075 objective utility update (172 bytes with the header).
///
/// Offsets below are body offsets, four less than the packet offsets that
/// docs/objective-utility-0x075-observations-20261201.json `wire_contract`
/// records from the reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveUtility {
    pub mode: u32,
    /// Server seconds since 2002-01-01 00:00 JST, the countdown's start.
    pub timestamp: u32,
    pub duration: u32,
    /// The red-warning threshold in seconds; the wire value 0 means 60.
    pub duration_warn: u32,
    pub fence: ObjectiveFence,
    pub countdown: bool,
    pub progress_present: bool,
    pub help_present: bool,
    pub gate_present: bool,
    pub gate_id: u8,
    pub progress: ObjectiveProgress,
    pub help_title: u16,
    pub help_description: u16,
}

impl ObjectiveUtility {
    pub(crate) const SIZE: usize = 168;
    pub const MODE_ROWS: u32 = 0xFFFF;
    pub const MODE_ROWS_OPTIONAL_BAR: u32 = 0xFFFE;
    pub const MODE_SCOREBOARD: u32 = 0x1000;
    const DEFAULT_WARN: u32 = 60;
    const FLAG_COUNTDOWN: u8 = 0x01;
    const FLAG_PROGRESS: u8 = 0x02;
    const FLAG_HELP: u8 = 0x04;
    const FLAG_GATE: u8 = 0x08;
    const UNION: usize = 36;
    const ROWS: usize = 6;
    const ROW_SIZE: usize = 20;
    const NAME_SIZE: usize = 16;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let u32_at = |at: usize| u32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        let i32_at = |at: usize| u32_at(at) as i32;
        let fixed = |at: usize| i32_at(at) as f32 / 1000.0;
        let mode = u32_at(0);
        let flags = body[32];
        let progress = match mode {
            Self::MODE_ROWS => ObjectiveProgress::Rows(Self::rows(body)),
            Self::MODE_ROWS_OPTIONAL_BAR => ObjectiveProgress::RowsOptionalBar(Self::rows(body)),
            Self::MODE_SCOREBOARD => {
                let at = |n: usize| Self::UNION + 4 * n;
                ObjectiveProgress::Scoreboard(ObjectiveScoreboard {
                    marchland_score: i32_at(at(0)),
                    stronghold_score: i32_at(at(1)),
                    marchland_progress: u32_at(at(2)),
                    marchland_max: u32_at(at(3)),
                    stronghold_progress: u32_at(at(4)),
                    stronghold_max: u32_at(at(5)),
                    marchland_override: u32_at(at(6)),
                    stronghold_override: u32_at(at(7)),
                })
            }
            _ => ObjectiveProgress::None,
        };
        Ok(Self {
            mode,
            timestamp: u32_at(4),
            duration: u32_at(8),
            duration_warn: match u32_at(12) {
                0 => Self::DEFAULT_WARN,
                warn => warn,
            },
            fence: ObjectiveFence {
                x: fixed(16),
                z: fixed(20),
                radius: u32_at(24) as f32 / 1000.0,
                render_distance: u32_at(28) as f32 / 1000.0,
                blue: body[33] == 1,
            },
            countdown: flags & Self::FLAG_COUNTDOWN != 0,
            progress_present: flags & Self::FLAG_PROGRESS != 0,
            help_present: flags & Self::FLAG_HELP != 0,
            gate_present: flags & Self::FLAG_GATE != 0,
            gate_id: body[34],
            progress,
            help_title: u16::from_le_bytes([body[164], body[165]]),
            help_description: u16::from_le_bytes([body[166], body[167]]),
        })
    }

    /// The six name rows. A name fills all 16 bytes when it has no NUL.
    fn rows(body: &[u8]) -> Vec<ObjectiveRow> {
        (0..Self::ROWS)
            .map(|n| {
                let at = Self::UNION + n * Self::ROW_SIZE;
                let name = &body[at + 4..at + 4 + Self::NAME_SIZE];
                let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
                ObjectiveRow {
                    progress: i32::from_le_bytes(body[at..at + 4].try_into().unwrap()),
                    name: String::from_utf8_lossy(&name[..end]).into_owned(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packet hex from docs/objective-utility-0x075-observations-20261201.json,
    /// header included.
    const ROWS_FFFF: &str = "75560000ffff000000000000000000000000000000000000000000000000000000000000020000004b0000004d6f7469766174696f6e0000000000001e0000005065700000000000000000000000000064000000526f772054687265650000000000000000000000526f7720466f7572000000000000000032000000526f77204669766500000000000000000a000000526f7720536978205369787465656e21000000000000000000000000";
    const ZONE_CHANGE: &str = "75560000ffff0000d3c3de2e580200003c000000045402006b540200b80b000050c300000f010d004b0000004d6f7469766174696f6e0000000000001e000000506570000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001001100";

    fn body(hex: &str) -> Vec<u8> {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        bytes[4..].to_vec()
    }

    fn packet(mode: u32, flags: u8, fill: impl FnOnce(&mut [u8])) -> Vec<u8> {
        let mut body = vec![0u8; ObjectiveUtility::SIZE];
        body[0..4].copy_from_slice(&mode.to_le_bytes());
        body[32] = flags;
        fill(&mut body);
        body
    }

    #[test]
    fn decodes_all_fields_of_the_zone_change_case() {
        let packet = ObjectiveUtility::decode(&body(ZONE_CHANGE)).unwrap();
        assert_eq!(packet.mode, ObjectiveUtility::MODE_ROWS);
        assert_eq!(packet.timestamp, 0x2EDE_C3D3);
        assert_eq!(packet.duration, 600);
        assert_eq!(packet.duration_warn, 60);
        assert_eq!(packet.fence.x, 152.58);
        assert_eq!(packet.fence.z, 152.683);
        assert_eq!(packet.fence.radius, 3.0);
        assert_eq!(packet.fence.render_distance, 50.0);
        assert!(packet.fence.blue);
        assert!(packet.countdown && packet.progress_present);
        assert!(packet.help_present && packet.gate_present);
        assert_eq!(packet.gate_id, 13);
        assert_eq!((packet.help_title, packet.help_description), (1, 17));
        let ObjectiveProgress::Rows(rows) = packet.progress else {
            panic!("rows mode");
        };
        assert_eq!(rows[0].name, "Motivation");
        assert_eq!(rows[0].progress, 75);
        assert_eq!(rows[1].name, "Pep");
        assert_eq!(rows[1].progress, 30);
        assert!(rows[2..].iter().all(|row| row.name.is_empty()));
    }

    #[test]
    fn an_unterminated_name_fills_all_sixteen_bytes() {
        let packet = ObjectiveUtility::decode(&body(ROWS_FFFF)).unwrap();
        let ObjectiveProgress::Rows(rows) = packet.progress else {
            panic!("rows mode");
        };
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[5].name, "Row Six Sixteen!");
        assert_eq!(rows[5].progress, 10);
        assert!(!packet.countdown && packet.progress_present);
    }

    #[test]
    fn mode_fffe_keeps_negative_progress() {
        let packet = packet(ObjectiveUtility::MODE_ROWS_OPTIONAL_BAR, 0x02, |b| {
            b[36..40].copy_from_slice(&(-1i32).to_le_bytes());
            b[40..43].copy_from_slice(b"Pep");
        });
        let ObjectiveProgress::RowsOptionalBar(rows) =
            ObjectiveUtility::decode(&packet).unwrap().progress
        else {
            panic!("optional-bar mode");
        };
        assert_eq!((rows[0].name.as_str(), rows[0].progress), ("Pep", -1));
    }

    #[test]
    fn decodes_the_scoreboard_union() {
        let values: [u32; 8] = [3, 15, 50, 100, 25, 100, 0, 1];
        let packet = packet(ObjectiveUtility::MODE_SCOREBOARD, 0x02, |b| {
            for (n, value) in values.iter().enumerate() {
                b[36 + 4 * n..40 + 4 * n].copy_from_slice(&value.to_le_bytes());
            }
        });
        assert_eq!(
            ObjectiveUtility::decode(&packet).unwrap().progress,
            ObjectiveProgress::Scoreboard(ObjectiveScoreboard {
                marchland_score: 3,
                stronghold_score: 15,
                marchland_progress: 50,
                marchland_max: 100,
                stronghold_progress: 25,
                stronghold_max: 100,
                marchland_override: 0,
                stronghold_override: 1,
            })
        );
    }

    #[test]
    fn other_modes_carry_no_progress_and_a_negative_fence_centre_decodes() {
        let packet = packet(1, 0x01, |b| {
            b[12..16].copy_from_slice(&45u32.to_le_bytes());
            b[16..20].copy_from_slice(&(-161_509i32).to_le_bytes());
        });
        let packet = ObjectiveUtility::decode(&packet).unwrap();
        assert_eq!(packet.progress, ObjectiveProgress::None);
        assert_eq!(packet.duration_warn, 45);
        assert_eq!(packet.fence.x, -161.509);
        assert!(!packet.fence.blue);
    }

    #[test]
    fn rejects_a_truncated_body() {
        assert!(matches!(
            ObjectiveUtility::decode(&[0; 100]),
            Err(DecodeError::Truncated(ObjectiveUtility::SIZE, 100))
        ));
    }
}

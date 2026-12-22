use kuluu_snapshot::SelfConflict;

/// The zone where allegiance 8 and 9 show the scoreboard
/// (docs/ballista-zone286-shim-zonein-survey-131d-w160-20261206.json).
const ALLEGIANCE_8_9_ZONE: u16 = 286;

/// Burner bits of a Brenner match: one burner for each set bit of these in the
/// Flammes word, at most five.
const BURNER_BITS: [u32; 5] = [2, 5, 8, 11, 14];

/// The crest beside a score: a nation, or a Brenner team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crest {
    SanDoria,
    Bastok,
    Windurst,
    Wyverns,
    Griffons,
    /// The third Brenner column, seen only with an own-column value of 2.
    Third,
}

impl Crest {
    /// The crest of glyph index `i`, counted from the first nation glyph.
    fn of(i: u16) -> Self {
        match i {
            0 => Self::SanDoria,
            1 => Self::Bastok,
            2 => Self::Windurst,
            5 => Self::Wyverns,
            6 => Self::Griffons,
            _ => Self::Third,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub crest: Crest,
    pub score: i32,
    /// Match points drawn as stacked marks, at most two.
    pub marks: u8,
}

/// Lit flags of the burners in screen order, left to right. Burner 0 is the one
/// nearest the centre on both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flammes {
    pub own: Vec<bool>,
    pub other: Vec<bool>,
}

/// Everything the scoreboard draws: the own team on the left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictView {
    pub set: Option<u32>,
    pub own: Side,
    pub other: Side,
    pub flammes: Option<Flammes>,
    pub petra_count: i32,
    pub gate_breach: bool,
}

/// Whether the allegiance shows the scoreboard. The bounds come from the
/// reference trials: 2 to 0x64 except 0x28 to 0x2B
/// (docs/ballista-results-texts-and-scoreboard-allegiance-edges-paired-observations-survey-67d9-p92-20261205.json).
fn allegiance_shows(allegiance: u8, zone: Option<u16>) -> bool {
    match allegiance {
        8 | 9 => zone == Some(ALLEGIANCE_8_9_ZONE),
        0x28..=0x2B => false,
        2..=0x64 => true,
        _ => false,
    }
}

impl ConflictView {
    /// `None` when the player's allegiance shows no scoreboard.
    pub fn new(allegiance: u8, zone: Option<u16>, conflict: &SelfConflict) -> Option<Self> {
        if !allegiance_shows(allegiance, zone) {
            return None;
        }
        let board = &conflict.board;
        let own = board.scoreboard[0].min(2);
        let other = u16::from(own == 0);
        let nations = board.scoreboard[1];
        let (own_crest, other_crest) = if nations & 7 != 0 {
            // A nation match: the own crest is the player's, the other one the
            // remaining nation bit. Allegiances outside the three draw nothing.
            let nation = u16::from(allegiance.checked_sub(2).filter(|n| *n <= 2)?);
            let rival = match nations & !(1 << nation) {
                2 => 1,
                4 => 2,
                _ => 0,
            };
            (Crest::of(nation), Crest::of(rival))
        } else {
            (Crest::of(own + 5), Crest::of(other + 5))
        };
        let side = |column: u16, crest| Side {
            crest,
            score: board.score[usize::from(column)],
            marks: board.match_points[usize::from(column)].min(2),
        };
        let flammes = matches!(allegiance, 5 | 6).then(|| {
            let count = BURNER_BITS
                .iter()
                .filter(|&&bit| board.flammes & (1 << bit) != 0)
                .count() as u32;
            let half = |column: u16| (board.flammes >> (16 * u32::from(column) % 32)) as u16;
            let lit = |column: u16, burner: u32| half(column) & (1 << (3 * burner)) != 0;
            Flammes {
                own: (0..count).rev().map(|i| lit(own, i)).collect(),
                other: (0..count).map(|i| lit(other, i)).collect(),
            }
        });
        let set = u32::from(board.match_set).div_ceil(2);
        Some(Self {
            set: (set != 0).then_some(set),
            own: side(own, own_crest),
            other: side(other, other_crest),
            flammes,
            petra_count: conflict.petra_count,
            gate_breach: conflict.gate_breach,
        })
    }

    /// The text between the two crests.
    pub fn score_line(&self) -> String {
        format!("{} -{}", self.own.score, self.other.score)
    }
}

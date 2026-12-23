//! Baseline presentation of the Fish Ranking list window opened by event
//! opcode 0xB3 case 2.
//!
//! The window sits in the upper-left stack and draws one row per ranked entry
//! in four columns: rank, fishing rank title, name and the bracketed score.
//! A rank of 0 takes no row; a zero score omits the bracket and the score
//! reads as signed. The
//! snapshot's `fish_ranking` field is the single owner of the open window and
//! its rows (docs/fish-ranking-row-layout-observations-implement-1462-w87-20261223.json).

use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::status_panel::craft_rank_name;
use crate::hud::style::{self, pt, theme};
use bevy::prelude::*;
use bevy::text::LineHeight;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_snapshot::FishRankingView;

/// Reference window size at 1280x720.
const WINDOW_SIZE: Vec2 = Vec2::new(366.0, 244.0);
const ROWS: usize = 13;
const ROW_LEFT_PX: f32 = 8.0;
const ROW_TOP_PX: f32 = 8.0;
const ROW_PITCH_PX: f32 = 16.0;
const TEXT_PX: f32 = style::text_size::BODY.pt();
const LINE_PX: f32 = 16.0;
/// Column offsets from the row's left edge, from the reference frame.
const TITLE_AT_PX: f32 = 32.0;
const NAME_AT_PX: f32 = 127.0;
/// Gap between the right edge of the score column and the window's.
const SCORE_RIGHT_PX: f32 = 47.0;

#[derive(Component)]
pub struct FishRankingWindow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FishRankingColumn {
    Rank,
    Title,
    Name,
    Score,
}

impl FishRankingColumn {
    const ALL: [Self; 4] = [Self::Rank, Self::Title, Self::Name, Self::Score];

    fn node(self, slot: usize) -> Node {
        let top = pt(ROW_TOP_PX + slot as f32 * ROW_PITCH_PX);
        let (left, right) = match self {
            Self::Rank => (pt(ROW_LEFT_PX), Val::Auto),
            Self::Title => (pt(ROW_LEFT_PX + TITLE_AT_PX), Val::Auto),
            Self::Name => (pt(ROW_LEFT_PX + NAME_AT_PX), Val::Auto),
            Self::Score => (Val::Auto, pt(SCORE_RIGHT_PX)),
        };
        Node {
            position_type: PositionType::Absolute,
            left,
            right,
            top,
            ..default()
        }
    }
}

#[derive(Component)]
pub struct FishRankingCell {
    pub slot: usize,
    pub column: FishRankingColumn,
}

/// Spawns the hidden ranking list window. The host despawns `InGameEntity`
/// roots on leaving the game.
pub fn spawn_fish_ranking_window(mut commands: Commands) {
    let (mut node, fill, chrome) = chrome::menu_frame();
    node.width = pt(WINDOW_SIZE.x);
    node.height = pt(WINDOW_SIZE.y);
    node.padding = UiRect::ZERO;
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FishRankingWindow,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for slot in 0..ROWS {
                for column in FishRankingColumn::ALL {
                    window.spawn((
                        FishRankingCell { slot, column },
                        Text::new(String::new()),
                        style::text_font(TEXT_PX),
                        LineHeight::Px(LINE_PX),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                        column.node(slot),
                        Visibility::Hidden,
                        ZIndex(1),
                    ));
                }
            }
        });
}

/// Shows the window while the snapshot carries a ranking view and fills its
/// rows. A closed view or a hidden HUD hides the window.
pub fn update_fish_ranking_window(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    mut windows: Query<&mut Node, With<FishRankingWindow>>,
    mut cells: Query<(&FishRankingCell, &mut Text, &mut Visibility)>,
) {
    let view = state
        .snapshot
        .fish_ranking
        .as_ref()
        .filter(|_| !hud_hidden.is_some_and(|hidden| hidden.any()));
    let display = if view.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut window in &mut windows {
        if window.display != display {
            window.display = display;
        }
    }
    for (cell, mut text, mut visibility) in &mut cells {
        let line = view.and_then(|view| cell_text(view, cell.slot, cell.column));
        match line {
            Some(line) => {
                if text.0 != line {
                    text.0 = line;
                }
                if *visibility != Visibility::Inherited {
                    *visibility = Visibility::Inherited;
                }
            }
            None => {
                if *visibility != Visibility::Hidden {
                    *visibility = Visibility::Hidden;
                }
            }
        }
    }
}

fn cell_text(view: &FishRankingView, slot: usize, column: FishRankingColumn) -> Option<String> {
    let row = view.rows.iter().filter(|row| row.rank != 0).nth(slot)?;
    match column {
        FishRankingColumn::Rank => Some(row.rank.to_string()),
        FishRankingColumn::Title => craft_rank_name(row.fish_rank).map(str::to_string),
        FishRankingColumn::Name => Some(row.name.trim().to_string()),
        FishRankingColumn::Score => (row.score != 0).then(|| format!("[{}]", row.score as i32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::FishRankingRow;

    fn view(rows: Vec<FishRankingRow>) -> FishRankingView {
        FishRankingView { title: 4, rows }
    }

    fn cells(view: &FishRankingView, slot: usize) -> [Option<String>; 4] {
        FishRankingColumn::ALL.map(|column| cell_text(view, slot, column))
    }

    #[test]
    fn a_row_fills_rank_title_name_and_score_columns() {
        let row = |rank, fish_rank, name: &str, score| FishRankingRow {
            rank,
            fish_rank,
            name: name.into(),
            score,
        };
        let view = view(vec![
            row(1, 0, "Angler", 1200),
            row(0, 0, "Unranked", 5),
            row(2, 1, "Nibble", 0),
            row(11, 10, "Wrap", u32::MAX),
        ]);
        let text = |value: &str| Some(value.to_string());
        assert_eq!(
            cells(&view, 0),
            [text("1"), text("Amateur"), text("Angler"), text("[1200]")]
        );
        assert_eq!(
            cells(&view, 1),
            [text("2"), text("Recruit"), text("Nibble"), None]
        );
        assert_eq!(
            cells(&view, 2),
            [text("11"), text("Expert"), text("Wrap"), text("[-1]")]
        );
        assert_eq!(cells(&view, 3), [None, None, None, None]);
    }
}

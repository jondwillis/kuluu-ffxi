//! Baseline presentation of the Fish Ranking list window opened by event
//! opcode 0xB3 case 2.
//!
//! The window sits in the upper-left stack and draws one row per ranked entry
//! as `rank name [score]`; a zero score omits the bracket. The snapshot's
//! `fish_ranking` field is the single owner of the open window and its rows.

use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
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

#[derive(Component)]
pub struct FishRankingWindow;

#[derive(Component)]
pub struct FishRankingRow {
    pub slot: usize,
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
                window.spawn((
                    FishRankingRow { slot },
                    Text::new(String::new()),
                    style::text_font(TEXT_PX),
                    LineHeight::Px(LINE_PX),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                    Node {
                        position_type: PositionType::Absolute,
                        left: pt(ROW_LEFT_PX),
                        top: pt(ROW_TOP_PX + slot as f32 * ROW_PITCH_PX),
                        ..default()
                    },
                    Visibility::Hidden,
                    ZIndex(1),
                ));
            }
        });
}

/// Shows the window while the snapshot carries a ranking view and fills its
/// rows. A closed view or a hidden HUD hides the window.
pub fn update_fish_ranking_window(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    mut windows: Query<&mut Node, With<FishRankingWindow>>,
    mut rows: Query<(&FishRankingRow, &mut Text, &mut Visibility)>,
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
    for (row, mut text, mut visibility) in &mut rows {
        let line = view.and_then(|view| row_text(view, row.slot));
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

fn row_text(view: &FishRankingView, slot: usize) -> Option<String> {
    let row = view.rows.get(slot)?;
    let name = row.name.trim();
    Some(if row.score == 0 {
        format!("{} {}", row.rank, name)
    } else {
        format!("{} {} [{}]", row.rank, name, row.score)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::FishRankingRow;

    fn view(rows: Vec<FishRankingRow>) -> FishRankingView {
        FishRankingView { title: 4, rows }
    }

    #[test]
    fn row_text_prints_rank_name_and_score_bracket() {
        let view = view(vec![
            FishRankingRow {
                rank: 1,
                name: "Angler".into(),
                score: 1200,
            },
            FishRankingRow {
                rank: 2,
                name: "Nibble".into(),
                score: 0,
            },
        ]);
        assert_eq!(row_text(&view, 0).as_deref(), Some("1 Angler [1200]"));
        assert_eq!(row_text(&view, 1).as_deref(), Some("2 Nibble"));
        assert_eq!(row_text(&view, 2), None);
    }
}

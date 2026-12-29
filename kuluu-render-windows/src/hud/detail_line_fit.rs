//! Keeps an authored item description line on one row of its card.
//!
//! The DAT text holds its own line breaks, written for the reference's narrower
//! lettering. The reference card is as wide as the Kuluu card, so a line that
//! is too wide in the Kuluu face takes tighter tracking, then a smaller size.

use bevy::prelude::*;
use bevy::text::{LetterSpacing, RemSize};

use crate::hud::style::{self, text_size};
use crate::hud::tinted_text::{sync_tinted_text, TintedText};
use kuluu_render_ui::ui_font::{drawable_text, fit_list_font_size, list_text_width_px};

/// A card's body rows. The entity's parent is the column that gives the rows
/// their width.
#[derive(Component, Default)]
pub(crate) struct FitDetailLines;

/// A card's title. The entity's parent is the node that gives it its width.
#[derive(Component, Default)]
pub(crate) struct FitDetailTitle;

/// The smallest size a title shrinks to before its row clips it.
const TITLE_FIT_MIN: style::Length = style::Length::points(10.0);

/// Room left free so shaping never rounds a fitted line onto a second row.
const SLACK_PX: f32 = 0.5;

/// The size on the HUD scale and the tracking at which every line of `text`
/// that can fit `room` logical pixels does. A line too long even at the
/// smallest size wraps as running text, and does not shrink its neighbours.
pub(crate) fn fit_lines(text: &str, room: f32, scale: f32) -> (f32, f32) {
    let full = text_size::LIST.pt();
    let smallest = text_size::LIST_FIT_MIN.pt();
    let narrow = text_size::NARROW_TRACKING_PX;
    let drawn = drawable_text(text);
    let room = room - SLACK_PX;
    let fitting: Vec<(f32, f32)> = drawn
        .lines()
        .map(|line| (list_text_width_px(line, scale), line.chars().count() as f32))
        .filter(|&(per_point, count)| {
            per_point > 0.0 && per_point * smallest + narrow * count <= room
        })
        .collect();
    let tracking = fitting
        .iter()
        .map(|&(per_point, count)| (room - per_point * full) / count)
        .fold(text_size::LIST_ROW_TRACKING_PX, f32::min)
        .max(narrow);
    let size = fitting
        .iter()
        .map(|&(per_point, count)| (room - tracking * count) / per_point)
        .fold(full, f32::min);
    (size, tracking)
}

type FittedRow = (
    &'static ChildOf,
    &'static Text,
    Option<&'static mut TintedText>,
    &'static mut TextFont,
    &'static mut LetterSpacing,
);

/// Sets each card row's size and tracking from the width of its column.
fn fit_detail_lines(
    rem: Option<Res<RemSize>>,
    columns: Query<&ComputedNode>,
    mut rows: Query<FittedRow, With<FitDetailLines>>,
) {
    let scale = rem.map_or(1.0, |rem| rem.0 / style::ROOT_SIZE);
    for (parent, text, mut tinted, mut font, mut spacing) in &mut rows {
        let Ok(column) = columns.get(parent.parent()) else {
            continue;
        };
        let room = column.size().x * column.inverse_scale_factor();
        if room <= 0.0 {
            continue;
        }
        let source = tinted.as_ref().map_or(&text.0, |tinted| &tinted.0);
        let (size, tracking) = fit_lines(source, room, scale);
        let size = bevy::text::FontSize::from(style::Length::points(size));
        let tracking = LetterSpacing::Px(tracking);
        if font.font_size == size && *spacing == tracking {
            continue;
        }
        font.font_size = size;
        *spacing = tracking;
        // The later runs of a tinted row copy the root's style when it syncs.
        if let Some(tinted) = tinted.as_mut() {
            tinted.set_changed();
        }
    }
}

type FittedTitle = (
    &'static ChildOf,
    &'static Text,
    Option<&'static mut TintedText>,
    &'static mut TextFont,
);

/// Sizes each card title to the room its row leaves it.
fn fit_detail_titles(
    rem: Option<Res<RemSize>>,
    slots: Query<&ComputedNode>,
    mut titles: Query<FittedTitle, With<FitDetailTitle>>,
) {
    let scale = rem.map_or(1.0, |rem| rem.0 / style::ROOT_SIZE);
    for (parent, text, mut tinted, mut font) in &mut titles {
        let Ok(slot) = slots.get(parent.parent()) else {
            continue;
        };
        let room = slot.size().x * slot.inverse_scale_factor();
        if room <= 0.0 {
            continue;
        }
        let source = tinted.as_ref().map_or(&text.0, |tinted| &tinted.0);
        let size = fit_list_font_size(
            source,
            text_size::LIST.pt() * scale,
            TITLE_FIT_MIN.pt() * scale,
            room,
            text_size::LIST_ROW_TRACKING_PX,
        ) / scale;
        let size = bevy::text::FontSize::from(style::Length::points(size));
        if font.font_size == size {
            continue;
        }
        font.font_size = size;
        if let Some(tinted) = tinted.as_mut() {
            tinted.set_changed();
        }
    }
}

struct DetailLineFitPlugin;

impl Plugin for DetailLineFitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (fit_detail_lines, fit_detail_titles)
                .before(sync_tinted_text)
                .before(bevy::ui::UiSystems::Content),
        );
    }
}

/// Adds [`DetailLineFitPlugin`] unless another card already did.
pub(crate) fn add_detail_line_fit(app: &mut App) {
    if !app.is_plugin_added::<DetailLineFitPlugin>() {
        app.add_plugins(DetailLineFitPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::item_screen::{add_detail_icon_plates, detail_body_text};

    /// The text column of a 366 point card, between its icon and its frame.
    const COLUMN_PX: f32 = 307.0;

    fn drawn_width(line: &str, size: f32, tracking: f32) -> f32 {
        list_text_width_px(line, size) + tracking * line.chars().count() as f32
    }

    #[test]
    fn a_card_row_holds_each_authored_line_on_one_row() {
        const HELP: &str = "294. The engraving commemorates the\n\
                            joining of the Tarutaru tribes and the";
        let full = text_size::LIST.pt();
        assert!(HELP
            .lines()
            .any(|line| drawn_width(line, full, text_size::LIST_ROW_TRACKING_PX) > COLUMN_PX));

        let mut app = App::new();
        add_detail_icon_plates(&mut app);
        let column = app
            .world_mut()
            .spawn(ComputedNode {
                size: Vec2::new(COLUMN_PX, 80.0),
                inverse_scale_factor: 1.0,
                ..default()
            })
            .id();
        let row = app
            .world_mut()
            .spawn((detail_body_text(()), ChildOf(column)))
            .id();
        app.world_mut().get_mut::<Text>(row).unwrap().0 = HELP.to_string();
        app.update();

        let size = match app.world().get::<TextFont>(row).unwrap().font_size {
            bevy::text::FontSize::Rem(rem) => rem * style::ROOT_SIZE,
            other => panic!("{other:?}"),
        };
        let LetterSpacing::Px(tracking) = *app.world().get::<LetterSpacing>(row).unwrap() else {
            panic!("tracking in logical pixels");
        };
        assert_eq!(size, full, "tighter tracking alone holds these lines");
        for line in HELP.lines() {
            assert!(drawn_width(line, size, tracking) <= COLUMN_PX, "{line}");
        }
    }

    #[test]
    fn a_long_line_shrinks_and_running_text_keeps_the_card_style() {
        let full = text_size::LIST.pt();
        let authored = "DEF:51 HP+7 MP+45 DEX+8 AGI+17 CHR+12";
        let (size, tracking) = fit_lines(authored, COLUMN_PX, 1.0);
        assert!(size < full && size >= text_size::LIST_FIT_MIN.pt());
        assert_eq!(tracking, text_size::NARROW_TRACKING_PX);
        assert!(drawn_width(authored, size, tracking) <= COLUMN_PX);

        let running = "A diary written by Ferreous Coffin that describes his encounters.";
        assert_eq!(
            fit_lines(running, COLUMN_PX, 1.0),
            (full, text_size::LIST_ROW_TRACKING_PX)
        );
    }
}

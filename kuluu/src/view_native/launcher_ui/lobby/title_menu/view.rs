//! Title menu view: the brand mark and the five rows in a column left of
//! centre, and the help bar.

use bevy::picking::events::{PointerClick, PointerOver};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_size, Length};

use super::super::cursor_row::{self, AnswerLabel, AnswerPointer, AnswerRow};
use super::super::feature_icons::spawn_feature_icons;
use super::super::help_bar;
use super::super::text::{lobby_entry, proportional_at};
use super::super::title_config::TitleConfigOpen;
use super::banners::{spawn_banners, spawn_version};
use super::input::perform;
use super::model::{TitleCursor, TitleRow};
use crate::view_native::launcher_ui::brand::{spawn_brand_mark, BrandMark};
use crate::view_native::launcher_ui::client_era_check::active_install;
use crate::view_native::launcher_ui::composition::LauncherWorkflows;
use crate::view_native::launcher_ui::{LauncherState, OpenedLobby};
use crate::view_native::DatRootRes;

#[derive(Component)]
pub(super) struct TitleMenuRoot;

/// A title row, by its index in [`TitleRow::ALL`].
#[derive(Component)]
pub(super) struct TitleRowNode(usize);

/// A row's width, the reference's title pill (178 points at 1280x720). It holds
/// the longest entry on one line.
const ROW_WIDTH: Length = Length::points(178.0);
/// A row's height; with the gap it gives the reference's 27 point pitch.
const ROW_HEIGHT: Length = Length::points(23.0);
/// The reference's Config and Back letters are larger and wider than the other
/// entries'. These bring them to its ink width
/// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
const SHORT_ENTRY_SIZE: Length = text_size::BODY.times(1.2);
const SHORT_ENTRY_TRACKING_PX: f32 = 1.8;
/// The menu column's share of the screen width, which centres it where the
/// reference centres its logo and menu.
const COLUMN_WIDTH_PERCENT: f32 = 83.0;
/// The free height above and below the column's content, which puts the first
/// row at the reference's height.
const SPACE_ABOVE: f32 = 3.5;
const SPACE_BELOW: f32 = 1.0;

pub(super) fn spawn_title_menu(
    mut commands: Commands,
    cursor: Res<TitleCursor>,
    workflows: Res<LauncherWorkflows>,
    mark: Option<Res<BrandMark>>,
    dat: Option<Res<DatRootRes>>,
    opened: Res<OpenedLobby>,
) {
    let help = lobby_entry(dat.as_deref(), cursor.row().help());
    let stamp = active_install(dat.as_ref().and_then(|r| r.0.as_deref()))
        .and_then(|install| install.patch_version);
    commands
        .spawn((TitleMenuRoot, super::super::screen_root()))
        .with_children(|root| {
            root.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|area| {
                spawn_menu_column(area, mark.as_deref(), cursor.0, &workflows);
                spawn_version(area, stamp.as_deref());
            });
            spawn_banners(root, &opened);
            spawn_feature_icons(root, &opened);
            help_bar::spawn(root, &help);
        });
}

/// The brand mark and the rows, left of centre and low on the screen.
fn spawn_menu_column(
    area: &mut ChildSpawnerCommands,
    mark: Option<&BrandMark>,
    cursor: usize,
    workflows: &LauncherWorkflows,
) {
    area.spawn(Node {
        flex_grow: 1.0,
        width: Val::Percent(COLUMN_WIDTH_PERCENT),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: space::GUTTER.times(2.0).val(),
        ..default()
    })
    .with_children(|column| {
        spawn_spacer(column, SPACE_ABOVE);
        if let Some(mark) = mark {
            spawn_brand_mark(column, mark);
        }
        for (index, row) in TitleRow::ALL.into_iter().enumerate() {
            if row.offered(workflows) {
                spawn_row(column, index, row, index == cursor);
            }
        }
        spawn_spacer(column, SPACE_BELOW);
    });
}

/// A share `grow` of a column's free height.
fn spawn_spacer(column: &mut ChildSpawnerCommands, grow: f32) {
    column.spawn(Node {
        flex_grow: grow,
        flex_basis: Val::ZERO,
        ..default()
    });
}

fn spawn_row(column: &mut ChildSpawnerCommands, index: usize, row: TitleRow, lit: bool) {
    let pill = Node {
        width: ROW_WIDTH.val(),
        height: ROW_HEIGHT.val(),
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        padding: UiRect::horizontal(space::MARGIN.val()),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let (size, tracking) = match row {
        TitleRow::Config | TitleRow::Back => (SHORT_ENTRY_SIZE, SHORT_ENTRY_TRACKING_PX),
        _ => (text_size::BODY, text_size::LIST_ROW_TRACKING_PX),
    };
    let lettering = (
        proportional_at(row.label(), size, tracking),
        TextLayout::no_wrap(),
    );
    cursor_row::spawn_sized(column, pill, lettering, lit)
        // The game pointer rings over hovered UI.
        .insert((TitleRowNode(index), Hovered::default()))
        // The open Config window owns the pointer, as it owns the keys.
        .observe(
            move |_: On<PointerOver>,
                  config: Option<Res<TitleConfigOpen>>,
                  mut cursor: ResMut<TitleCursor>| {
                if config.is_some() {
                    return;
                }
                cursor.set_if_neq(TitleCursor(index));
            },
        )
        .observe(
            move |_: On<PointerClick>,
                  config: Option<Res<TitleConfigOpen>>,
                  mut cursor: ResMut<TitleCursor>,
                  mut commands: Commands,
                  mut next: ResMut<NextState<LauncherState>>,
                  mut exit: MessageWriter<AppExit>| {
                if config.is_some() {
                    return;
                }
                cursor.set_if_neq(TitleCursor(index));
                perform(row.action(), &mut commands, &mut next, &mut exit);
            },
        );
}

/// Moves the cursor pill and the help line to the cursor row.
pub(super) fn redraw_title_menu_system(
    cursor: Res<TitleCursor>,
    dat: Option<Res<DatRootRes>>,
    mut rows: Query<(&TitleRowNode, &mut BackgroundColor, &Children), With<AnswerRow>>,
    mut pointers: Query<&mut Visibility, With<AnswerPointer>>,
    mut labels: Query<&mut TextColor, With<AnswerLabel>>,
    mut help: Query<&mut Text, With<help_bar::LobbyHelpText>>,
    added: Query<(), Added<TitleMenuRoot>>,
) {
    if !cursor.is_changed() && added.is_empty() {
        return;
    }
    for (row, fill, children) in &mut rows {
        cursor_row::paint(
            row.0 == cursor.0,
            fill,
            children,
            &mut pointers,
            &mut labels,
        );
    }
    help_bar::show(&mut help, &lobby_entry(dat.as_deref(), cursor.row().help()));
}

pub(super) fn despawn_title_menu(
    mut commands: Commands,
    roots: Query<Entity, With<TitleMenuRoot>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::typography::ProportionalFace;

    /// An entry stays on one line in a pill-wide row, with the dark shadow
    /// of the reference's title pills
    /// (docs/lobby-roster-observations-20261122.json).
    #[test]
    fn each_title_entry_stays_on_one_line_with_the_pill_shadow() {
        let mut app = App::new();
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|column| {
                    for (index, row) in TitleRow::ALL.into_iter().enumerate() {
                        spawn_row(column, index, row, false);
                    }
                });
            })
            .unwrap();
        app.world_mut().flush();
        let world = app.world_mut();
        let entries: Vec<(TextLayout, TextShadow)> = world
            .query_filtered::<(&TextLayout, &TextShadow), With<ProportionalFace>>()
            .iter(world)
            .map(|(layout, shadow)| (*layout, *shadow))
            .collect();
        assert_eq!(entries.len(), TitleRow::ALL.len());
        for (layout, shadow) in entries {
            assert_eq!(layout.linebreak, bevy::text::LineBreak::NoWrap);
            assert_eq!(shadow.offset, Vec2::splat(2.0));
        }
        let widths: Vec<Val> = world
            .query_filtered::<&Node, With<TitleRowNode>>()
            .iter(world)
            .map(|node| node.width)
            .collect();
        assert_eq!(widths, [ROW_WIDTH.val(); 5]);
    }

    /// The reference draws a pill behind every entry and the cursor entry in
    /// orange (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn every_title_entry_is_a_pill_and_the_cursor_entry_is_lit() {
        use super::super::super::cursor_row::AnswerRow;
        use kuluu_render::hud::style::theme;

        let mut app = App::new();
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|column| {
                    for (index, row) in TitleRow::ALL.into_iter().enumerate() {
                        spawn_row(column, index, row, index == 1);
                    }
                });
            })
            .unwrap();
        app.world_mut().flush();
        let world = app.world_mut();
        let mut fills: Vec<(usize, Color)> = world
            .query_filtered::<(&TitleRowNode, &BackgroundColor), With<AnswerRow>>()
            .iter(world)
            .map(|(row, fill)| (row.0, fill.0))
            .collect();
        fills.sort_by_key(|(index, _)| *index);
        let expected: Vec<(usize, Color)> = (0..TitleRow::ALL.len())
            .map(|index| {
                let fill = if index == 1 {
                    theme::PILL_CURSOR_FILL
                } else {
                    theme::PILL_FILL
                };
                (index, fill)
            })
            .collect();
        assert_eq!(fills, expected);
    }

    /// The reference's Config and Back are wider than the other entries: ink
    /// 67 and 49 at 1280x720
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn config_and_back_lay_out_near_the_reference_width() {
        use bevy::text::{FontSize, LetterSpacing};
        use kuluu_render::hud::style::text_size;
        use kuluu_render::ui_font::list_text_width_px;

        let mut app = App::new();
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|column| {
                    for (index, row) in TitleRow::ALL.into_iter().enumerate() {
                        spawn_row(column, index, row, false);
                    }
                });
            })
            .unwrap();
        app.world_mut().flush();
        let world = app.world_mut();
        let entries: Vec<(String, FontSize, LetterSpacing)> = world
            .query::<(&Text, &TextFont, &LetterSpacing)>()
            .iter(world)
            .map(|(text, font, spacing)| (text.0.clone(), font.font_size, *spacing))
            .collect();
        for (label, reference) in [("Config", 67.0), ("Back", 49.0)] {
            let (_, size, spacing) = entries
                .iter()
                .find(|(text, ..)| text == label)
                .expect(label);
            let points = text_size::BODY.pt() * 1.2;
            assert_eq!(
                *size,
                FontSize::from(kuluu_render::hud::style::Length::points(points))
            );
            let LetterSpacing::Px(tracking) = *spacing else {
                panic!("pixel tracking, got {spacing:?}");
            };
            let ink = list_text_width_px(label, points) + tracking * (label.len() - 1) as f32;
            assert!((0.9..=1.1).contains(&(ink / reference)), "{label}: {ink}");
        }
        let others = entries
            .iter()
            .filter(|(text, size, _)| {
                text != "Config" && text != "Back" && *size == FontSize::from(text_size::BODY)
            })
            .count();
        assert_eq!(others, 3);
    }

    /// The reference hangs its menu under the logo, centred near 0.415 of the
    /// width, with the first row near 0.58 of the height
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json). The column
    /// takes that share of the screen, with the free height split above and
    /// below it.
    #[test]
    fn the_menu_has_no_create_row_when_the_composition_cannot_create() {
        for (workflows, rows) in [
            (LauncherWorkflows::every(), vec![0, 1, 2, 3, 4]),
            (LauncherWorkflows::default(), vec![0, 2, 3, 4]),
        ] {
            let mut app = App::new();
            app.world_mut()
                .run_system_once(move |mut commands: Commands| {
                    commands.spawn(Node::default()).with_children(|area| {
                        spawn_menu_column(area, None, 0, &workflows);
                    });
                })
                .unwrap();
            app.world_mut().flush();
            let world = app.world_mut();
            let mut drawn: Vec<usize> = world
                .query::<&TitleRowNode>()
                .iter(world)
                .map(|row| row.0)
                .collect();
            drawn.sort_unstable();
            assert_eq!(drawn, rows);
        }
    }

    #[test]
    fn the_menu_column_sits_left_of_centre_and_low() {
        let mut app = App::new();
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|area| {
                    spawn_menu_column(area, None, 0, &LauncherWorkflows::every());
                });
            })
            .unwrap();
        app.world_mut().flush();
        let world = app.world_mut();
        let row = world
            .query_filtered::<&ChildOf, With<TitleRowNode>>()
            .iter(world)
            .next()
            .expect("a row")
            .parent();
        let column = world.get::<Node>(row).unwrap();
        assert_eq!(column.width, Val::Percent(83.0));
        assert_eq!(column.align_items, AlignItems::Center);
        let grows: Vec<f32> = world
            .get::<Children>(row)
            .unwrap()
            .iter()
            .filter(|child| world.get::<TitleRowNode>(*child).is_none())
            .map(|child| world.get::<Node>(child).unwrap().flex_grow)
            .collect();
        assert_eq!(grows, [3.5, 1.0], "space above and below");
    }
}

//! Title menu view: the brand mark, the five rows centred under it and the
//! help bar.

use bevy::picking::events::{PointerClick, PointerOver};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_render::hud::style::{space, Length};

use super::super::feature_icons::spawn_feature_icons;
use super::super::help_bar;
use super::super::text::{lobby_entry, proportional};
use super::super::title_config::TitleConfigOpen;
use super::banners::{spawn_banners, spawn_version};
use super::input::perform;
use super::model::{TitleCursor, TitleRow};
use crate::view_native::launcher_ui::brand::{spawn_brand_mark, BrandMark};
use crate::view_native::launcher_ui::client_era_check::active_install;
use crate::view_native::launcher_ui::{LauncherState, OpenedLobby};
use crate::view_native::DatRootRes;

#[derive(Component)]
pub(super) struct TitleMenuRoot;

/// A title row, by its index in [`TitleRow::ALL`].
#[derive(Component)]
pub(super) struct TitleRowNode(usize);

#[derive(Component)]
pub(super) struct TitleRowPointer;

/// The soft bar behind the cursor row.
const FOCUS_BAR: Color = kuluu_render::hud::style::theme::CURSOR_BG;
const POINTER_COLOR: Color = kuluu_render::hud::style::theme::CURSOR;
/// A row's width, the reference's title pill (178 points at 1280x720). It holds
/// the longest entry on one line.
const ROW_WIDTH: Length = Length::points(178.0);

pub(super) fn spawn_title_menu(
    mut commands: Commands,
    cursor: Res<TitleCursor>,
    mark: Option<Res<BrandMark>>,
    dat: Option<Res<DatRootRes>>,
    opened: Res<OpenedLobby>,
) {
    let help = lobby_entry(dat.as_deref(), cursor.row().help());
    let stamp = active_install(
        &crate::launcher_store::load().settings,
        dat.as_ref().and_then(|r| r.0.as_deref()),
    )
    .and_then(|install| install.patch_version);
    commands
        .spawn((TitleMenuRoot, super::super::screen_root()))
        .with_children(|root| {
            root.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: space::GUTTER.times(2.0).val(),
                ..default()
            })
            .with_children(|column| {
                if let Some(mark) = mark.as_deref() {
                    spawn_brand_mark(column, mark);
                }
                for (index, row) in TitleRow::ALL.into_iter().enumerate() {
                    spawn_row(column, index, row);
                }
                spawn_version(column, stamp.as_deref());
            });
            spawn_banners(root, &opened);
            spawn_feature_icons(root, &opened);
            help_bar::spawn(root, &help);
        });
}

fn spawn_row(column: &mut ChildSpawnerCommands, index: usize, row: TitleRow) {
    column
        .spawn((
            TitleRowNode(index),
            // The game pointer rings over hovered UI.
            Hovered::default(),
            Node {
                width: ROW_WIDTH.val(),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(Color::NONE),
        ))
        .with_children(|cell| {
            cell.spawn((
                TitleRowPointer,
                Node {
                    position_type: PositionType::Absolute,
                    left: -space::MARGIN.val(),
                    width: space::GUTTER.times(5.0).val(),
                    height: space::GUTTER.times(3.0).val(),
                    border_radius: BorderRadius::right(Val::Percent(50.0)),
                    ..default()
                },
                BackgroundColor(POINTER_COLOR),
                Visibility::Hidden,
                Pickable::IGNORE,
            ));
            cell.spawn((
                proportional(row.label()),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
            ));
        })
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

/// Moves the focus bar, the pointer and the help line to the cursor row.
pub(super) fn redraw_title_menu_system(
    cursor: Res<TitleCursor>,
    dat: Option<Res<DatRootRes>>,
    mut rows: Query<(&TitleRowNode, &mut BackgroundColor, &Children)>,
    mut pointers: Query<&mut Visibility, With<TitleRowPointer>>,
    mut help: Query<&mut Text, With<help_bar::LobbyHelpText>>,
    added: Query<(), Added<TitleMenuRoot>>,
) {
    if !cursor.is_changed() && added.is_empty() {
        return;
    }
    for (row, mut fill, children) in &mut rows {
        let on = row.0 == cursor.0;
        fill.set_if_neq(BackgroundColor(if on { FOCUS_BAR } else { Color::NONE }));
        for child in children {
            if let Ok(mut visibility) = pointers.get_mut(*child) {
                visibility.set_if_neq(if on {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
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
    use kuluu_render::hud::style::text_outline;
    use kuluu_render::hud::typography::ProportionalFace;

    /// An entry stays on one line in a pill-wide row, with the thin dark
    /// shadow of the reference's title pills
    /// (artifacts/survey-568a-lobby-title/title-start-ref.png, recorded in
    /// docs/lobby-roster-observations-20261122.json).
    #[test]
    fn each_title_entry_stays_on_one_line_with_a_thin_shadow() {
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
            assert_eq!(shadow.offset, text_outline().offset);
        }
        let widths: Vec<Val> = world
            .query_filtered::<&Node, With<TitleRowNode>>()
            .iter(world)
            .map(|node| node.width)
            .collect();
        assert_eq!(widths, [ROW_WIDTH.val(); 5]);
    }

    /// The reference draws a pill behind every entry and the cursor entry in
    /// orange (artifacts/survey-568a-lobby-title/title-start-ref.png).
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
}

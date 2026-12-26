//! Title Config view: a window at the upper left of the title menu with the
//! six rows, and the help line of the cursor row.

use bevy::prelude::*;
use kuluu_render::hud::style::{self, space, text_size, theme, Length};
use kuluu_render::hud::typography::MenuLabelFace;
use kuluu_render::ui_font::menu_text_width_px;

use super::super::cursor_row;
use super::super::help_bar::{self, LobbyHelpText};
use super::super::text::{entry, label, lobby_entry};
use super::model::{ConfigCursor, ConfigRow, TitleSettings, MUSIC_CHOICES};
use super::TitleConfigOpen;
use crate::config_store::BACKGROUND_ASPECT_RATIO;
use crate::launcher_store::TitleConfig;
use crate::view_native::config_pages::background_aspect::{fill_percent, level_label, shown_level};
use crate::view_native::config_pages::ConfigStoreRes;
use crate::view_native::launcher_ui::{GraphicsReturn, LauncherState};
use crate::view_native::DatRootRes;

#[derive(Component)]
pub(super) struct TitleConfigRoot;

/// A pill choice or button of the window.
#[derive(Component)]
struct ChoicePill;

/// The line under the chosen pill.
#[derive(Component)]
struct ChosenMark;

const POINTER_COLOR: Color = theme::CURSOR;
const CHOICE_FILL: Color = theme::CURSOR_BG;
const TRACK_FILL: Color = theme::FRAME_EDGE;
const TRACK_BACK: Color = theme::CELL_BG;
/// The window's share of the screen width.
const WINDOW_WIDTH_PERCENT: f32 = 29.0;
/// The Title Music icons sit close, so that all of them fit inside the window
/// as in the reference.
const ICON_PAD: Length = space::GUTTER.times(3.0);
const ICON_GAP: Length = space::GUTTER.times(2.0);
/// The ring of the pointed choice. It and the choice add no vertical padding,
/// so that a row of choices is no taller than the reference's.
const CHOICE_EDGE: Length = space::GUTTER.times(0.5);
/// The room of a pill label: the small pill less its inset at each side.
const PILL_LABEL_WIDTH: Length = cursor_row::SMALL_PILL_WIDTH.plus(space::GUTTER.times(-4.0));
/// The ends of the chosen pill's line, inside the pill's round ends.
const CHOSEN_MARK_INSET: Length = space::GUTTER.times(3.0);

/// Opens, redraws and closes the window as the open marker, the cursor and
/// the values change, and keeps the help bar on the cursor row.
pub(super) fn sync_title_config_view(
    mut commands: Commands,
    open: Option<Res<TitleConfigOpen>>,
    cursor: Res<ConfigCursor>,
    settings: Res<TitleSettings>,
    config: Option<Res<ConfigStoreRes>>,
    dat: Option<Res<DatRootRes>>,
    roots: Query<Entity, With<TitleConfigRoot>>,
    mut help: Query<&mut Text, With<LobbyHelpText>>,
    was_open: Local<bool>,
) {
    let mut was_open = was_open;
    let is_open = open.is_some();
    let changed = open.as_ref().is_some_and(|open| open.is_changed())
        || cursor.is_changed()
        || settings.is_changed()
        || config.as_ref().is_some_and(|config| config.is_changed());
    // A trip to the graphics screen despawns an open window.
    let missing = is_open && roots.is_empty();
    if is_open == *was_open && !(is_open && changed) && !missing {
        return;
    }
    *was_open = is_open;
    for root in &roots {
        commands.entity(root).despawn();
    }
    if !is_open {
        help_bar::show(&mut help, &lobby_entry(dat.as_deref(), entry::CONFIG_HELP));
        return;
    }
    let line = lobby_entry(dat.as_deref(), cursor.row().help(&settings.0, cursor.music));
    help_bar::show(&mut help, &line);
    let aspect = shown_level(
        config
            .as_deref()
            .and_then(|config| config.shared(BACKGROUND_ASPECT_RATIO)),
    );
    commands
        .spawn((
            TitleConfigRoot,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(8.0),
                top: Val::Percent(14.0),
                width: Val::Percent(WINDOW_WIDTH_PERCENT),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                padding: UiRect {
                    top: space::GUTTER.times(2.0).val(),
                    ..UiRect::all(space::MARGIN.val())
                },
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            Pickable::IGNORE,
        ))
        .with_children(|window| {
            window.spawn(label("Config"));
            for (index, row) in ConfigRow::ALL.into_iter().enumerate() {
                spawn_row(
                    window,
                    row,
                    index == cursor.row,
                    *cursor,
                    &settings.0,
                    aspect,
                );
            }
        });
}

fn spawn_row(
    window: &mut ChildSpawnerCommands,
    row: ConfigRow,
    on_cursor: bool,
    cursor: ConfigCursor,
    settings: &TitleConfig,
    aspect: u16,
) {
    window
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|column| {
            column.spawn(label(row.label()));
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: if row == ConfigRow::TitleMusic {
                        ICON_GAP.val()
                    } else {
                        space::MARGIN.times(1.5).val()
                    },
                    padding: UiRect {
                        left: space::MARGIN.times(2.0).val(),
                        // Room under a pill for the line that marks it chosen.
                        bottom: match row {
                            ConfigRow::LogoutDestination
                            | ConfigRow::Gamepad
                            | ConfigRow::Display => space::GUTTER.times(2.0).val(),
                            _ => Val::ZERO,
                        },
                        ..default()
                    },
                    ..default()
                })
                .with_children(|controls| {
                    // Inside a slider and on the icons, the row pointer is not drawn.
                    if on_cursor && !cursor.editing && row != ConfigRow::TitleMusic {
                        controls.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: space::GUTTER.val(),
                                width: space::GUTTER.times(5.0).val(),
                                height: space::GUTTER.times(3.0).val(),
                                border_radius: BorderRadius::right(Val::Percent(50.0)),
                                ..default()
                            },
                            BackgroundColor(POINTER_COLOR),
                            Pickable::IGNORE,
                        ));
                    }
                    spawn_controls(controls, row, on_cursor, cursor, settings, aspect);
                });
        });
}

fn spawn_controls(
    controls: &mut ChildSpawnerCommands,
    row: ConfigRow,
    on_cursor: bool,
    cursor: ConfigCursor,
    settings: &TitleConfig,
    aspect: u16,
) {
    match row {
        ConfigRow::TitleMusic => {
            for choice in 0..MUSIC_CHOICES {
                let text = match choice {
                    0 => "*".to_owned(),
                    7 => "?".to_owned(),
                    n => n.to_string(),
                };
                let pointed = on_cursor && choice == usize::from(cursor.music);
                spawn_choice(
                    controls,
                    &text,
                    choice == usize::from(settings.music),
                    pointed,
                );
            }
        }
        ConfigRow::Volume => spawn_slider(controls, settings.volume, None),
        ConfigRow::AspectRatio => {
            spawn_slider(controls, fill_percent(aspect), Some(level_label(aspect)))
        }
        ConfigRow::LogoutDestination => {
            spawn_pill(controls, "Title Screen", !settings.logout_to_roster);
            spawn_pill(controls, "Select Character", settings.logout_to_roster);
        }
        ConfigRow::Gamepad => spawn_pill(controls, "Gamepad", false),
        ConfigRow::Display => spawn_pill(controls, "Display", false),
    }
}

/// One title music icon.
fn spawn_choice(controls: &mut ChildSpawnerCommands, text: &str, selected: bool, pointed: bool) {
    controls
        .spawn((
            Node {
                padding: UiRect::horizontal(ICON_PAD.val()),
                border: UiRect::all(CHOICE_EDGE.val()),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(if selected { CHOICE_FILL } else { Color::NONE }),
            BorderColor::all(if pointed { POINTER_COLOR } else { Color::NONE }),
        ))
        .with_children(|choice| {
            choice.spawn((label(text), TextLayout::no_wrap()));
        });
}

/// The pill lettering size, smaller for a label too long for its pill, as the
/// reference condenses "Select Character".
fn pill_text_size(text: &str) -> Length {
    let width = menu_text_width_px(text, text_size::PILL.pt());
    text_size::PILL.times((PILL_LABEL_WIDTH.pt() / width).min(1.0))
}

/// One pill, with a line under it while `chosen`.
fn spawn_pill(controls: &mut ChildSpawnerCommands, text: &str, chosen: bool) {
    controls
        .spawn((
            ChoicePill,
            cursor_row::small_pill(),
            BackgroundColor(theme::PILL_FILL),
        ))
        .with_children(|pill| {
            pill.spawn((
                Text::new(text),
                style::text_font(pill_text_size(text)),
                MenuLabelFace,
                TextColor(theme::TEXT),
                cursor_row::pill_shadow(),
                TextLayout::no_wrap(),
            ));
            if chosen {
                pill.spawn((
                    ChosenMark,
                    Node {
                        position_type: PositionType::Absolute,
                        left: CHOSEN_MARK_INSET.val(),
                        right: CHOSEN_MARK_INSET.val(),
                        bottom: (-space::GUTTER.times(2.0)).val(),
                        height: space::GUTTER.val(),
                        ..default()
                    },
                    BackgroundColor(theme::CHOSEN_MARK),
                ));
            }
        });
}

/// A Min to Max track filled to `percent`, with an optional note under it.
/// The note hangs beside the next row's label, as in the reference, and takes
/// no height.
fn spawn_slider(controls: &mut ChildSpawnerCommands, percent: u8, note: Option<&str>) {
    controls
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            ..default()
        })
        .with_children(|column| {
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::GUTTER.times(2.0).val(),
                    ..default()
                })
                .with_children(|bar| {
                    bar.spawn(label("Min"));
                    bar.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: text_size::BODY.val(),
                            ..default()
                        },
                        BackgroundColor(TRACK_BACK),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                width: Val::Percent(f32::from(percent)),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(TRACK_FILL),
                        ));
                    });
                    bar.spawn(label("Max"));
                });
            if let Some(note) = note {
                column.spawn((
                    label(note),
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Percent(100.0),
                        right: Val::ZERO,
                        ..default()
                    },
                ));
            }
        });
}

/// Leaving the title menu closes the window, except for a screen that returns
/// to it.
pub(super) fn despawn_title_config(
    mut commands: Commands,
    display_return: Option<Res<GraphicsReturn>>,
    roots: Query<Entity, With<TitleConfigRoot>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    let returns = display_return.is_some_and(|back| back.0 == Some(LauncherState::TitleMenu));
    if !returns {
        commands.remove_resource::<TitleConfigOpen>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The narrowest baseline window the lobby lays out for.
    const BASE_SCREEN_WIDTH: f32 = 1280.0;

    #[test]
    fn the_title_music_icons_fit_inside_the_window() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|window| {
                spawn_row(
                    window,
                    ConfigRow::TitleMusic,
                    false,
                    ConfigCursor::default(),
                    &TitleConfig::default(),
                    shown_level(None),
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let labels: Vec<String> = world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .map(|(text, _)| text.0.clone())
            .collect();
        for icon in ["*", "1", "2", "3", "4", "5", "6", "?"] {
            assert!(labels.iter().any(|label| label == icon), "{icon}");
        }
        // Each icon is at most a text size wide inside its padding and border.
        let icon = text_size::BODY.pt() + 2.0 * (ICON_PAD.pt() + CHOICE_EDGE.pt());
        let count = MUSIC_CHOICES as f32;
        let row = space::MARGIN.pt() * 2.0 + count * icon + (count - 1.0) * ICON_GAP.pt();
        let inside = BASE_SCREEN_WIDTH * WINDOW_WIDTH_PERCENT / 100.0 - 2.0 * space::MARGIN.pt();
        assert!(row <= inside, "{row} > {inside}");
    }

    /// The pixels of a length on the HUD scale; every other value is unset
    /// or a share of the parent.
    fn declared_px(val: Val) -> Option<f32> {
        match val {
            Val::Rem(rem) => Some(rem * bevy::text::DEFAULT_REM_SIZE_PX),
            _ => None,
        }
    }

    /// The height flexbox gives `entity` from its declared lengths: a text is
    /// one line, a row its tallest child, a column its children and gaps.
    fn laid_out_height(world: &World, entity: Entity) -> f32 {
        if world.get::<Text>(entity).is_some() {
            return text_size::BODY.pt() * 1.2;
        }
        let node = world.get::<Node>(entity).expect("a UI node");
        if let Some(height) = declared_px(node.height) {
            return height;
        }
        let children: Vec<f32> = world
            .get::<Children>(entity)
            .into_iter()
            .flat_map(|children| children.iter())
            .filter(|child| {
                world
                    .get::<Node>(*child)
                    .is_some_and(|node| node.position_type != PositionType::Absolute)
            })
            .map(|child| laid_out_height(world, child))
            .collect();
        let inside = if node.flex_direction == FlexDirection::Column {
            let gaps = children.len().saturating_sub(1) as f32;
            children.iter().sum::<f32>() + gaps * declared_px(node.row_gap).unwrap_or(0.0)
        } else {
            children.iter().copied().fold(0.0, f32::max)
        };
        let edges = [
            node.padding.top,
            node.padding.bottom,
            node.border.top,
            node.border.bottom,
        ];
        inside + edges.into_iter().filter_map(declared_px).sum::<f32>()
    }

    /// The reference window is 284 of its 720 rows tall and ends above the
    /// title pills, which start near row 407
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_window_is_reference_tall_and_ends_above_the_title_pills() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.insert_resource(TitleConfigOpen);
        world.init_resource::<ConfigCursor>();
        world.init_resource::<TitleSettings>();
        world.run_system_once(sync_title_config_view).unwrap();
        world.flush();
        let window = world
            .query_filtered::<Entity, With<TitleConfigRoot>>()
            .single(&world)
            .expect("one window");
        let height = laid_out_height(&world, window);
        assert!((0.9..=1.1).contains(&(height / 284.0)), "{height}");
        let Val::Percent(top) = world.get::<Node>(window).unwrap().top else {
            panic!("a proportional top");
        };
        assert!(top / 100.0 * 720.0 + height < 407.0, "{height}");
    }

    #[test]
    fn the_logout_choices_fit_on_one_line() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LineBreak;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|window| {
                    spawn_row(
                        window,
                        ConfigRow::LogoutDestination,
                        false,
                        ConfigCursor::default(),
                        &TitleConfig::default(),
                        shown_level(None),
                    );
                });
            })
            .unwrap();
        world.flush();
        let choices: Vec<(String, LineBreak, Entity)> = world
            .query::<(&Text, &TextLayout, &ChildOf)>()
            .iter(&world)
            .filter(|(text, ..)| text.0 != ConfigRow::LogoutDestination.label())
            .map(|(text, layout, parent)| (text.0.clone(), layout.linebreak, parent.parent()))
            .collect();
        assert_eq!(choices.len(), 2);
        // The row's indent and the gap between the two choices.
        let mut width = space::MARGIN.times(3.5).pt();
        for (text, linebreak, pill) in choices {
            assert_eq!(linebreak, LineBreak::NoWrap, "{text}");
            let node = world.get::<Node>(pill).unwrap();
            width += declared_px(node.width).expect("a fixed pill");
        }
        let inside = BASE_SCREEN_WIDTH * WINDOW_WIDTH_PERCENT / 100.0 - 2.0 * space::MARGIN.pt();
        assert!(width <= inside, "{width} > {inside}");
    }

    /// The reference draws both Logout Destination choices, Gamepad and Display
    /// as small pills, each label inside its pill, and marks the chosen
    /// destination with a line under it.
    #[test]
    fn the_choices_and_the_setting_buttons_are_pills() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::FontSize;
        use kuluu_render::hud::typography::MenuLabelFace;
        use kuluu_render::ui_font::menu_text_width_px;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|window| {
                    for row in [
                        ConfigRow::LogoutDestination,
                        ConfigRow::Gamepad,
                        ConfigRow::Display,
                    ] {
                        spawn_row(
                            window,
                            row,
                            false,
                            ConfigCursor::default(),
                            &TitleConfig::default(),
                            shown_level(None),
                        );
                    }
                });
            })
            .unwrap();
        world.flush();

        let pills: Vec<(Entity, Val, Val, Color)> = world
            .query_filtered::<(Entity, &Node, &BackgroundColor), With<ChoicePill>>()
            .iter(&world)
            .map(|(pill, node, fill)| (pill, node.width, node.height, fill.0))
            .collect();
        let mut labels = Vec::new();
        let mut chosen = Vec::new();
        for (pill, width, height, fill) in pills {
            assert_eq!(width, Length::points(88.0).val());
            assert_eq!(height, Length::points(15.0).val());
            assert_eq!(fill, theme::PILL_FILL);
            let children: Vec<Entity> = world.get::<Children>(pill).unwrap().iter().collect();
            let (text, font) = children
                .iter()
                .find_map(|&child| {
                    world
                        .get::<MenuLabelFace>(child)
                        .and(world.get::<Text>(child))
                        .zip(world.get::<TextFont>(child))
                })
                .expect("the pill's label");
            let FontSize::Rem(rem) = font.font_size else {
                panic!("a scalable size");
            };
            let ink = menu_text_width_px(&text.0, rem * bevy::text::DEFAULT_REM_SIZE_PX);
            // The pill less its label inset at each side.
            assert!(ink <= 88.0 - 8.0 + 0.01, "{}: {ink}", text.0);
            if children
                .iter()
                .any(|&child| world.get::<ChosenMark>(child).is_some())
            {
                chosen.push(text.0.clone());
            }
            labels.push(text.0.clone());
        }
        labels.sort();
        assert_eq!(
            labels,
            ["Display", "Gamepad", "Select Character", "Title Screen"]
        );
        assert_eq!(chosen, ["Title Screen"]);
    }
}

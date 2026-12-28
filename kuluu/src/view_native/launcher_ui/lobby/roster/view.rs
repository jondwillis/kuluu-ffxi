//! Roster view. The count lines and the Options box sit at the top right,
//! the info block at the left, the slot grid at the lower right and the help
//! bar across the bottom, as in the reference roster.

use bevy::input_focus::InputFocus;
use bevy::picking::events::{PointerClick, PointerOver};
use bevy::prelude::*;
use kuluu_render::hud::chrome;
use kuluu_render::hud::style::{self, space, text_size};
use kuluu_render::input_hints::HintText;
use kuluu_session::lobby_client::CharSlot;

use super::super::help_bar::{self, LobbyHelpText};
use super::super::text::{entry, label, lobby_entry, proportional_at, RosterNames};
use super::super::RosterMode;
use super::input::ChosenSlot;
use super::model::{
    character_at, count_lines, list_cursor, InfoBlock, RosterCursor, SLOTS_PER_COLUMN, SLOT_COUNT,
};
use crate::view_native::launcher_ui::char_list::CharCursor;
use crate::view_native::launcher_ui::char_preview::{entering_over_roster, over_roster};
use crate::view_native::launcher_ui::common::OwnsPadDirections;
use crate::view_native::launcher_ui::settings_mgmt::{
    focused_button_help, spawn_list_button_pills, ListButton, RosterOptions,
};
use crate::view_native::launcher_ui::{CharListData, DefaultCharName, LauncherState, OpenedLobby};
use crate::view_native::DatRootRes;

#[derive(Component)]
#[require(OwnsPadDirections)]
pub(super) struct RosterRoot;

#[derive(Component)]
pub(super) struct RosterInfo;

#[derive(Component)]
pub(super) struct RosterSlot(usize);

#[derive(Component)]
pub(super) struct RosterSlotPointer;

#[derive(Component)]
pub(super) struct RosterSlotName;

#[derive(Component)]
pub(super) struct RaceChangeMark;

/// One of the count lines, by its place from the top.
#[derive(Component)]
pub(super) struct RosterCount(usize);

/// Install names, read once per roster visit.
#[derive(Resource, Default)]
pub(super) struct RosterNameCache(RosterNames);

const SLOT_FILL: Color = kuluu_render::hud::style::theme::CELL_BG;
const SLOT_CURSOR_FILL: Color = kuluu_render::hud::style::theme::CURSOR_BG;
const POINTER_COLOR: Color = kuluu_render::hud::style::theme::CURSOR;
const RENAME_NAME_COLOR: Color = kuluu_render::hud::style::theme::ROSTER_RENAME_NAME;
const MARK_COLOR: Color = kuluu_render::hud::style::theme::ROSTER_RACE_CHANGE_MARK;
const RACE_CHANGE_MARK: &str = "\u{2605}";
/// The line under the Options title, condensed to the box as the reference's.
const SETTINGS_HINT: HintText = HintText::LauncherSecond("Settings Management");

/// A roster entry's name colour: yellow while it must be renamed.
pub(super) fn name_color(character: Option<&CharSlot>) -> Color {
    if character.is_some_and(|c| c.rename_required) {
        RENAME_NAME_COLOR
    } else {
        Color::WHITE
    }
}

pub(super) fn spawn_roster(
    mut commands: Commands,
    existing: Query<(), With<RosterRoot>>,
    chars: Res<CharListData>,
    default_name: Res<DefaultCharName>,
    opened: Res<OpenedLobby>,
    mode: Res<RosterMode>,
    dat: Option<Res<DatRootRes>>,
) {
    // A screen over the roster returns to a roster that stayed drawn.
    if !existing.is_empty() {
        return;
    }
    let cursor = RosterCursor::initial(&chars.0, default_name.0.as_deref());
    commands.insert_resource(cursor);
    commands.insert_resource(CharCursor(list_cursor(&chars.0, cursor.0)));
    commands.insert_resource(RosterNameCache(RosterNames::load(dat.as_deref())));
    let content_ids = content_ids(&opened).unwrap_or(SLOT_COUNT);
    let counts = count_lines(content_ids, chars.0.len());

    commands
        .spawn((RosterRoot, super::super::screen_root()))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                padding: UiRect::all(space::MARGIN.val()),
                row_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|top| {
                for (place, line) in counts.into_iter().enumerate() {
                    top.spawn((RosterCount(place), label(line), Pickable::IGNORE));
                }
                // The reference Delete Character list has no Options panel.
                if *mode == RosterMode::Play {
                    spawn_options(top);
                }
            });
            root.spawn(Node {
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexEnd,
                padding: UiRect::all(space::MARGIN.val()),
                ..default()
            })
            .with_children(|middle| {
                middle.spawn((
                    RosterInfo,
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_self: AlignSelf::Center,
                        row_gap: space::GUTTER.val(),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                spawn_grid(middle, &chars);
            });
            help_bar::spawn(root, "");
        });
}

/// The content IDs of the open lobby, or `None` while it is signing in again.
fn content_ids(opened: &OpenedLobby) -> Option<usize> {
    opened
        .0
        .lock()
        .ok()
        .and_then(|slot| slot.handle.as_ref().map(|h| h.content_ids()))
}

/// Rewrites the count lines when the roster changes under an open screen, as
/// a deletion does.
pub(super) fn redraw_roster_counts_system(
    chars: Res<CharListData>,
    opened: Res<OpenedLobby>,
    mut lines: Query<(&RosterCount, &mut Text)>,
) {
    if !chars.is_changed() {
        return;
    }
    let Some(content_ids) = content_ids(&opened) else {
        return;
    };
    let counts = count_lines(content_ids, chars.0.len());
    for (line, mut text) in &mut lines {
        if let Some(count) = counts.get(line.0) {
            if text.0 != *count {
                text.0.clone_from(count);
            }
        }
    }
}

fn spawn_options(top: &mut ChildSpawnerCommands) {
    let (mut node, fill, edge) = chrome::menu_frame();
    node.width = space::PANEL_WIDTH.val();
    node.align_items = AlignItems::Center;
    node.padding = UiRect {
        top: space::GUTTER.times(3.0).val(),
        bottom: space::GUTTER.val(),
        ..default()
    };
    // The reference box stands in from the edge further than the count lines.
    node.margin.right = space::MARGIN.val();
    chrome::clear_title(&mut node);
    top.spawn((RosterOptions, node, fill, edge))
        .with_children(|options| {
            chrome::spawn_title_row(options, |row| {
                style::spawn_title(row, (), "Options");
            });
            options.spawn((
                SETTINGS_HINT,
                proportional_at(
                    SETTINGS_HINT.fixed(),
                    text_size::SMALL,
                    text_size::NARROW_TRACKING_PX,
                ),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
            ));
            // Load above Save, as the reference stacks them.
            spawn_list_button_pills(options);
        });
}

fn spawn_grid(middle: &mut ChildSpawnerCommands, chars: &CharListData) {
    middle
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: space::MARGIN.times(2.0).val(),
            ..default()
        })
        .with_children(|grid| {
            for column in 0..SLOT_COUNT / SLOTS_PER_COLUMN {
                grid.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: space::GUTTER.val(),
                    ..default()
                })
                .with_children(|cells| {
                    for row in 0..SLOTS_PER_COLUMN {
                        let slot = column * SLOTS_PER_COLUMN + row;
                        let character = character_at(&chars.0, slot).map(|i| &chars.0[i]);
                        spawn_slot(cells, slot, character);
                    }
                });
            }
        });
}

fn spawn_slot(cells: &mut ChildSpawnerCommands, slot: usize, character: Option<&CharSlot>) {
    let name = character.map(|c| c.name.clone()).unwrap_or_default();
    let marked = character.is_some_and(|c| c.race_change);
    cells
        .spawn((
            RosterSlot(slot),
            Node {
                width: space::PANEL_WIDTH.times(1.25).val(),
                min_height: text_size::BODY.plus(space::GUTTER.times(2.0)).val(),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(space::GUTTER.times(2.0).val()),
                border_radius: BorderRadius::all(space::GUTTER.val()),
                ..default()
            },
            BackgroundColor(SLOT_FILL),
        ))
        .with_children(|cell| {
            cell.spawn((
                RosterSlotPointer,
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
            // The mark hangs left of the name and leaves the names aligned.
            cell.spawn((
                RaceChangeMark,
                Node {
                    position_type: PositionType::Absolute,
                    left: space::GUTTER.val(),
                    ..default()
                },
                Text::new(RACE_CHANGE_MARK),
                TextFont {
                    font_size: text_size::BODY.into(),
                    ..default()
                },
                TextColor(MARK_COLOR),
                if marked {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Pickable::IGNORE,
            ));
            cell.spawn((
                RosterSlotName,
                Node {
                    margin: UiRect::left(text_size::BODY.val()),
                    ..default()
                },
                label(name),
                Pickable::IGNORE,
            ))
            .insert(TextColor(name_color(character)));
        })
        .observe(
            move |_: On<PointerOver>,
                  prompt: Res<super::super::LobbyPromptOpen>,
                  state: Option<Res<State<LauncherState>>>,
                  mut cursor: ResMut<RosterCursor>| {
                if prompt.0 || behind_another_screen(state.as_deref()) {
                    return;
                }
                cursor.set_if_neq(RosterCursor(slot));
            },
        )
        .observe(
            move |_: On<PointerClick>,
                  mut cursor: ResMut<RosterCursor>,
                  prompt: Res<super::super::LobbyPromptOpen>,
                  state: Option<Res<State<LauncherState>>>,
                  mut chosen: ChosenSlot| {
                if prompt.0 || behind_another_screen(state.as_deref()) {
                    return;
                }
                cursor.set_if_neq(RosterCursor(slot));
                chosen.choose(slot);
            },
        );
}

/// Whether the roster is only drawn behind another screen, whose pointer
/// events reach it.
fn behind_another_screen(state: Option<&State<LauncherState>>) -> bool {
    state.is_some_and(|state| *state.get() != LauncherState::CharList)
}

/// Shows the focused Load or Save hint, else the roster mode's help line.
pub(super) fn redraw_roster_help_system(
    mode: Res<RosterMode>,
    focus: Res<InputFocus>,
    list_buttons: Query<&ListButton>,
    dat: Option<Res<DatRootRes>>,
    mut help: Query<&mut Text, With<LobbyHelpText>>,
    added: Query<(), Added<RosterRoot>>,
) {
    if added.is_empty() && !focus.is_changed() && !mode.is_changed() {
        return;
    }
    let line = focused_button_help(&focus, &list_buttons, dat.as_deref()).unwrap_or_else(|| {
        let help = match *mode {
            RosterMode::Play => entry::PLAY_ROSTER_HELP,
            RosterMode::Delete => entry::DELETE_ROSTER_HELP,
        };
        lobby_entry(dat.as_deref(), help)
    });
    help_bar::show(&mut help, &line);
}

/// The reference hides the slot pointer while a prompt is open over the
/// roster; the cursor fill stays.
pub(super) fn pointer_shown(on_cursor: bool, prompt_open: bool) -> bool {
    on_cursor && !prompt_open
}

/// Moves the cursor fill and pointer, and keeps the character list cursor in
/// step for the backdrop scene and Settings Management.
pub(super) fn redraw_roster_slots_system(
    cursor: Res<RosterCursor>,
    chars: Res<CharListData>,
    mut list_cursor_res: ResMut<CharCursor>,
    mut slots: Query<(&RosterSlot, &mut BackgroundColor, &Children)>,
    mut pointers: Query<&mut Visibility, With<RosterSlotPointer>>,
    prompt: Res<super::super::LobbyPromptOpen>,
    added: Query<(), Added<RosterRoot>>,
) {
    if added.is_empty() && !cursor.is_changed() && !prompt.is_changed() && !chars.is_changed() {
        return;
    }
    list_cursor_res.set_if_neq(CharCursor(list_cursor(&chars.0, cursor.0)));
    for (slot, mut fill, children) in &mut slots {
        let on = slot.0 == cursor.0;
        fill.set_if_neq(BackgroundColor(if on {
            SLOT_CURSOR_FILL
        } else {
            SLOT_FILL
        }));
        for child in children {
            if let Ok(mut visibility) = pointers.get_mut(*child) {
                visibility.set_if_neq(if pointer_shown(on, prompt.0) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

/// Rewrites the names and marks when the roster changes under an open screen,
/// as a rename does.
pub(super) fn redraw_roster_names_system(
    chars: Res<CharListData>,
    slots: Query<(&RosterSlot, &Children)>,
    mut names: Query<(&mut Text, &mut TextColor), With<RosterSlotName>>,
    mut marks: Query<&mut Visibility, With<RaceChangeMark>>,
) {
    if !chars.is_changed() {
        return;
    }
    for (slot, children) in &slots {
        let character = character_at(&chars.0, slot.0).map(|i| &chars.0[i]);
        for child in children {
            if let Ok((mut text, mut color)) = names.get_mut(*child) {
                let name = character.map(|c| c.name.clone()).unwrap_or_default();
                if text.0 != name {
                    text.0 = name;
                }
                color.set_if_neq(TextColor(name_color(character)));
            }
            if let Ok(mut visibility) = marks.get_mut(*child) {
                visibility.set_if_neq(if character.is_some_and(|c| c.race_change) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

/// Refills the info block with the character under the cursor, or empties
/// it on an unoccupied slot.
pub(super) fn redraw_roster_info_system(
    cursor: Res<RosterCursor>,
    chars: Res<CharListData>,
    names: Res<RosterNameCache>,
    info: Query<Entity, With<RosterInfo>>,
    added: Query<(), Added<RosterRoot>>,
    mut commands: Commands,
) {
    if added.is_empty() && !cursor.is_changed() && !chars.is_changed() {
        return;
    }
    let block = character_at(&chars.0, cursor.0).map(|i| InfoBlock::of(&chars.0[i], &names.0));
    for info in &info {
        commands.entity(info).despawn_related::<Children>();
        if let Some(block) = &block {
            commands.entity(info).with_children(|column| {
                spawn_info(column, block);
            });
        }
    }
}

/// The name, a blank line, then label and value rows.
fn spawn_info(column: &mut ChildSpawnerCommands, block: &InfoBlock) {
    column.spawn((
        label(block.name.clone()),
        Node {
            margin: UiRect::bottom(text_size::BODY.val()),
            ..default()
        },
    ));
    column
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: vec![GridTrack::auto(), GridTrack::auto()],
            column_gap: space::MARGIN.val(),
            row_gap: space::GUTTER.val(),
            ..default()
        })
        .with_children(|grid| {
            for (name, value) in &block.rows {
                grid.spawn(label(*name));
                grid.spawn(label(value.clone()));
            }
        });
}

/// Leaves the roster drawn behind a screen over it.
pub(super) fn despawn_roster_unless_prompting(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<RosterRoot>>,
) {
    if entering_over_roster(&mut transitions) {
        return;
    }
    despawn_roster(commands, roots);
}

/// Removes the roster such a screen left drawn, unless it returns to the
/// roster or opens another over it.
pub(super) fn despawn_roster_after_prompt(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<RosterRoot>>,
) {
    // Read once: a deletion keeps the roster as well as the screens over it.
    let entered = transitions.read().last().and_then(|e| e.entered.clone());
    if entered.is_some_and(|state| {
        matches!(
            state,
            LauncherState::CharList | LauncherState::CharDeleteInFlight
        ) || over_roster(&state)
    }) {
        return;
    }
    despawn_roster(commands, roots);
}

/// A deletion signs in again and shows its notice over the roster. Removes
/// the roster when one of those steps leads anywhere else.
pub(super) fn despawn_roster_after_delete(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<RosterRoot>>,
) {
    if roots.is_empty() {
        return;
    }
    let entered = transitions.read().last().and_then(|e| e.entered.clone());
    if matches!(
        entered,
        Some(LauncherState::CharList | LauncherState::AuthInFlight | LauncherState::LobbyNotice)
    ) {
        return;
    }
    despawn_roster(commands, roots);
}

pub(super) fn despawn_roster(mut commands: Commands, roots: Query<Entity, With<RosterRoot>>) {
    for root in &roots {
        commands.entity(root).despawn();
    }
    commands.remove_resource::<CharCursor>();
    commands.remove_resource::<RosterNameCache>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roster_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<LauncherState>();
        app.add_systems(
            OnExit(LauncherState::CharList),
            despawn_roster_unless_prompting,
        );
        for state in [
            LauncherState::CharDeleteConfirm,
            LauncherState::SettingsSlots,
            LauncherState::SettingsConfirm,
            LauncherState::SettingsNotice,
        ] {
            app.add_systems(OnExit(state), despawn_roster_after_prompt);
        }
        for state in [
            LauncherState::CharDeleteInFlight,
            LauncherState::AuthInFlight,
            LauncherState::LobbyNotice,
        ] {
            app.add_systems(OnExit(state), despawn_roster_after_delete);
        }
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharList);
        app.update();
        app.world_mut().spawn(RosterRoot);
        app
    }

    fn goto(app: &mut App, state: LauncherState) {
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(state);
        app.update();
    }

    fn roster_count(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<RosterRoot>>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn roster_stays_through_the_delete_prompt_and_returns_with_it() {
        let mut app = roster_app();
        goto(&mut app, LauncherState::CharDeleteConfirm);
        assert_eq!(roster_count(&mut app), 1);
        goto(&mut app, LauncherState::CharList);
        assert_eq!(roster_count(&mut app), 1);
    }

    /// The reference keeps the roster grid and character info behind the File
    /// Slot picker and its confirm
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn roster_stays_through_the_file_slot_picker_and_confirm() {
        let mut app = roster_app();
        for state in [
            LauncherState::SettingsSlots,
            LauncherState::SettingsConfirm,
            LauncherState::SettingsSlots,
            LauncherState::SettingsNotice,
            LauncherState::CharList,
        ] {
            goto(&mut app, state.clone());
            assert_eq!(roster_count(&mut app), 1, "{state:?}");
        }
    }

    /// The reference kept the list behind the deletion's notice.
    #[test]
    fn roster_stays_through_a_deletion_and_its_notice() {
        let mut app = roster_app();
        for state in [
            LauncherState::CharDeleteConfirm,
            LauncherState::CharDeleteInFlight,
            LauncherState::AuthInFlight,
            LauncherState::LobbyNotice,
            LauncherState::CharList,
        ] {
            goto(&mut app, state.clone());
            assert_eq!(roster_count(&mut app), 1, "{state:?}");
        }
    }

    #[test]
    fn roster_goes_when_a_deletion_fails() {
        let mut app = roster_app();
        goto(&mut app, LauncherState::CharDeleteConfirm);
        goto(&mut app, LauncherState::CharDeleteInFlight);
        goto(&mut app, LauncherState::LoginError);
        assert_eq!(roster_count(&mut app), 0);
    }

    /// The reference draws Load and Save as the File Slot window's pills, the
    /// focused one orange.
    #[test]
    fn load_and_save_are_pills_lit_while_focused() {
        use super::super::super::cursor_row::AnswerRow;
        use crate::view_native::launcher_ui::settings_mgmt::SettingsManagementPlugin;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::input::keyboard::KeyboardInput;
        use bevy::input_focus::{FocusCause, InputFocusVisible};
        use bevy::ui_widgets::Button;
        use kuluu_render::hud::style::{theme, Length};

        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<DefaultCharName>()
            .init_resource::<CharListData>()
            .init_resource::<super::super::super::LobbyPromptOpen>()
            .add_plugins(SettingsManagementPlugin);
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharList);
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(spawn_options);
            })
            .unwrap();
        app.update();

        let world = app.world_mut();
        let pills: Vec<(Entity, Val, Val, JustifyContent)> = world
            .query_filtered::<(Entity, &Node), (With<AnswerRow>, With<Button>, With<ListButton>)>()
            .iter(world)
            .map(|(pill, node)| (pill, node.width, node.height, node.justify_content))
            .collect();
        assert_eq!(pills.len(), 2, "Load and Save");
        for (_, width, height, justify) in &pills {
            assert_eq!(*width, Length::points(88.0).val());
            assert_eq!(*height, Length::points(15.0).val());
            assert_eq!(*justify, JustifyContent::FlexStart);
        }
        let fills = |world: &World| -> Vec<Color> {
            pills
                .iter()
                .map(|(pill, ..)| world.get::<BackgroundColor>(*pill).unwrap().0)
                .collect()
        };
        assert_eq!(fills(app.world()), [theme::PILL_FILL; 2]);

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(pills[0].0, FocusCause::Navigated);
        app.update();
        assert_eq!(
            fills(app.world()),
            [theme::PILL_CURSOR_FILL, theme::PILL_FILL]
        );
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.update();
        assert_eq!(fills(app.world()), [theme::PILL_FILL; 2]);
    }

    /// The reference Options box is 112 wide and 54 tall at 1280x720, its
    /// "Settings Management" line 102 wide and its title on the top rule.
    #[test]
    fn the_options_box_takes_the_reference_size() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LetterSpacing;
        use kuluu_render::hud::chrome::PanelChrome;
        use kuluu_render::hud::style::{text_size, Length, PanelTitle};
        use kuluu_render::ui_font::list_text_width_px;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(spawn_options);
            })
            .unwrap();
        world.flush();
        let panel = world
            .query_filtered::<Entity, (With<RosterOptions>, With<PanelChrome>)>()
            .single(&world)
            .expect("one box under the shared chrome");
        assert!(world
            .query_filtered::<&Text, With<PanelTitle>>()
            .iter(&world)
            .any(|text| text.0 == "Options"));
        let node = world.get::<Node>(panel).unwrap();
        assert_eq!(node.width, Length::points(112.0).val());

        let (hint, tracking, size) = world
            .query::<(&Text, &LetterSpacing, &TextFont)>()
            .iter(&world)
            .find(|(text, ..)| text.0 == SETTINGS_HINT.fixed())
            .map(|(text, tracking, font)| (text.0.clone(), *tracking, font.font_size))
            .expect("the hint line");
        assert_eq!(size, text_size::SMALL.into());
        let LetterSpacing::Px(tracking) = tracking else {
            panic!("pixel tracking");
        };
        let width = list_text_width_px(&hint, text_size::SMALL.pt())
            + tracking * hint.chars().count() as f32;
        assert!((0.9..=1.1).contains(&(width / 102.0)), "{width}");

        // The shared frame's 1 px border adds a row above and below.
        let height = laid_out_height(&world, panel) + 2.0;
        assert!((0.9..=1.1).contains(&(height / 54.0)), "{height}");
    }

    /// The pixels of a length on the HUD scale; other values take no room.
    fn declared_px(val: Val) -> Option<f32> {
        match val {
            Val::Rem(rem) => Some(rem * bevy::text::DEFAULT_REM_SIZE_PX),
            _ => None,
        }
    }

    /// The height flexbox gives a column from its declared lengths: a text is
    /// one line and an absolute child takes no room.
    fn laid_out_height(world: &World, entity: Entity) -> f32 {
        if world.get::<Text>(entity).is_some() {
            let font = world.get::<TextFont>(entity).unwrap();
            let bevy::text::FontSize::Rem(rem) = font.font_size else {
                panic!("a scalable size");
            };
            return rem * bevy::text::DEFAULT_REM_SIZE_PX * 1.2;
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
        let gaps = children.len().saturating_sub(1) as f32;
        let edges = [node.padding.top, node.padding.bottom];
        children.iter().sum::<f32>()
            + gaps * declared_px(node.row_gap).unwrap_or(0.0)
            + edges.into_iter().filter_map(declared_px).sum::<f32>()
    }
}

use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ValueChange};

use super::async_work;
use super::common::{
    form_hint, row, screen_root, spawn_breadcrumb, spawn_panel, title, Crumb, DefaultFocusTarget,
};
use super::composition::{offer_workflow, LauncherWorkflow};
use crate::view_native::widgets::text_field::text_field;
use crate::view_native::widgets::{TextField, TextFieldDisplay, TextFieldProps};

use super::{
    CharCreateError, CharCreateField, CharCreateForm, LauncherState, OpenedLobby, ServerInfo,
};

// The create screen reserves the right MODEL_AREA_PCT of the width for the 3D
// character preview (char_create_preview.rs frames the model into it), centring
// the form panel in the remaining left space so the model sits beside the panel
// rather than behind it. Tune alongside MODEL_SCREEN_SHIFT in char_create_preview.
const MODEL_AREA_PCT: f32 = 40.0;

fn char_create_root() -> impl Bundle {
    Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        padding: UiRect::right(Val::Percent(MODEL_AREA_PCT)),
        ..default()
    }
}

pub(super) const RACES: &[(u8, &str)] = &[
    (1, "Hume M"),
    (2, "Hume F"),
    (3, "Elv M"),
    (4, "Elv F"),
    (5, "Tar M"),
    (6, "Tar F"),
    (7, "Mithra"),
    (8, "Galka"),
];

pub(super) const JOBS: &[(u8, &str)] = &[
    (1, "WAR"),
    (2, "MNK"),
    (3, "WHM"),
    (4, "BLM"),
    (5, "RDM"),
    (6, "THF"),
];

pub(super) const NATIONS: &[(u8, &str)] = &[(0, "San d'Oria"), (1, "Bastok"), (2, "Windurst")];

pub(super) const SIZES: &[(u8, &str)] = &[(0, "Small"), (1, "Medium"), (2, "Large")];

// Retail picks Face (1-8) and Hair (A-B) as two separate menus; the wire `face`
// byte packs them as `face_index * 2 + hair`. Values here are the face index and
// hair bit; `CharCreateForm::set_field`/`field_selection` do the packing.
// The retail menu split is unverified here.
pub(super) const FACES: &[(u8, &str)] = &[
    (0, "1"),
    (1, "2"),
    (2, "3"),
    (3, "4"),
    (4, "5"),
    (5, "6"),
    (6, "7"),
    (7, "8"),
];

pub(super) const HAIRS: &[(u8, &str)] = &[(0, "A"), (1, "B")];

/// The "Skip Intro CS" toggle row. 1 = skip the opening new-character
/// cutscene (default), 0 = play it.
pub(super) const SKIP_OPTIONS: &[(u8, &str)] = &[(1, "On"), (0, "Off")];

/// The enhanced profile's creation screen: every choice on one form beside a
/// turning preview.
pub(super) struct CompactCharCreatePlugin;

impl Plugin for CompactCharCreatePlugin {
    fn build(&self, app: &mut App) {
        offer_workflow(app, LauncherWorkflow::CreateCharacter);
        app.add_systems(OnEnter(LauncherState::CharCreate), spawn_ui)
            .add_systems(OnExit(LauncherState::CharCreate), despawn_ui)
            .add_systems(
                Update,
                (keyboard_input_system, redraw_form_system)
                    .run_if(in_state(LauncherState::CharCreate)),
            );
        super::char_create_preview::register(app, super::char_create_preview::PreviewStyle::FORM);
    }
}

/// The creation form's choices, its request and its error box. The baseline stages and the one-page
/// form both send through it; without either it is idle.
pub(crate) struct CharacterCreationRequestsPlugin;

impl Plugin for CharacterCreationRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CharCreateForm>()
            .init_resource::<CharCreateError>();

        app.add_systems(
            OnEnter(LauncherState::CharCreateInFlight),
            (
                async_work::spawn_char_create_task,
                async_work::spawn_char_create_ui,
            ),
        )
        .add_systems(
            OnExit(LauncherState::CharCreateInFlight),
            async_work::despawn_char_create_ui,
        )
        .add_systems(
            Update,
            (
                async_work::drive_char_create_ui,
                async_work::poll_char_create_system,
            )
                .chain()
                .run_if(in_state(LauncherState::CharCreateInFlight)),
        );

        app.add_systems(OnEnter(LauncherState::CharCreateError), spawn_error_ui)
            .add_systems(OnExit(LauncherState::CharCreateError), despawn_error_ui)
            .add_systems(
                Update,
                error_keyboard_system.run_if(in_state(LauncherState::CharCreateError)),
            );
    }
}

#[derive(Component)]
pub(super) struct CharCreateRoot;

#[derive(Component)]
pub(super) struct StatusText;

#[derive(Component, Clone, Copy)]
pub(super) struct EnumChoice {
    field: CharCreateField,
    value: u8,
}

/// Spawns the create-character screen. The skip-intro row only exists when
/// this lobby connection's char-list reply advertised CAP_SKIP_INTRO_CS;
/// vanilla servers leave the cap slot zero.
pub(super) fn spawn_ui(
    mut commands: Commands,
    form: Res<CharCreateForm>,
    server: Res<ServerInfo>,
    lobby: Res<OpenedLobby>,
) {
    let skip_cs_supported = lobby
        .0
        .lock()
        .unwrap()
        .handle
        .as_ref()
        .is_some_and(|h| h.supports_skip_intro_cs());
    let snap = (
        form.name.clone(),
        form.race,
        form.job,
        form.nation,
        form.face,
        form.size,
        u8::from(form.skip_intro_cs),
    );
    let initial_msg = form.validation_msg().unwrap_or_default();

    commands
        .spawn((CharCreateRoot, char_create_root()))
        .with_children(|root| {
            spawn_breadcrumb(
                root,
                &server,
                &[Crumb::Characters, Crumb::Other("New character".to_string())],
            );
            spawn_panel(root, 560.0, |panel| {
                panel.spawn(title("Create character"));
                panel.spawn(form_hint(
                    "Tab cycles fields. Click a value to set it. Esc returns to char list.",
                    "returns to the character list.",
                ));

                panel
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(32.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            Node {
                                width: Val::Px(80.0),
                                ..default()
                            },
                            Text::new("Name"),
                            ThemedText,
                        ));
                        row.spawn(text_field(TextFieldProps {
                            initial: snap.0.clone(),
                            submit_on_enter: false,
                            ..default()
                        }))
                        .with_children(|tf| {
                            tf.spawn((
                                Node {
                                    flex_grow: 1.0,
                                    ..default()
                                },
                                Text::new(String::new()),
                                TextColor(crate::view_native::widgets::BODY_TEXT),
                                TextFieldDisplay {
                                    owner: Entity::PLACEHOLDER,
                                },
                                ThemedText,
                            ));
                        })
                        .observe(
                            |ev: On<ValueChange<String>>,
                             mut form: ResMut<CharCreateForm>,
                             mut fields: Query<&mut TextField>| {
                                let filtered = name_entry(&ev.value);
                                // The reference drops other characters at entry,
                                // so the field never shows them.
                                if filtered != ev.value {
                                    if let Ok(mut field) = fields.get_mut(ev.source) {
                                        field.cursor = filtered.len();
                                        field.value = filtered.clone();
                                    }
                                }
                                form.name = filtered;
                            },
                        );
                    });

                spawn_enum_row(panel, "Race", CharCreateField::Race, RACES, snap.1);
                spawn_enum_row(panel, "Job", CharCreateField::Job, JOBS, snap.2);
                spawn_enum_row(panel, "Nation", CharCreateField::Nation, NATIONS, snap.3);
                spawn_enum_row(panel, "Build", CharCreateField::Size, SIZES, snap.5);
                spawn_enum_row(panel, "Face", CharCreateField::Face, FACES, snap.4 / 2);
                spawn_enum_row(panel, "Hair", CharCreateField::Hair, HAIRS, snap.4 % 2);
                if skip_cs_supported {
                    spawn_enum_row(
                        panel,
                        "Skip Intro CS",
                        CharCreateField::SkipIntroCs,
                        SKIP_OPTIONS,
                        snap.6,
                    );
                }

                panel.spawn((
                    StatusText,
                    Text::new(initial_msg),
                    TextFont {
                        font_size: 13.0.into(),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.55, 0.30)),
                    ThemedText,
                ));

                panel.spawn(row()).with_children(|r| {
                    r.spawn_empty().apply_scene(bsn! {
                        @FeathersButton {
                            @variant: ButtonVariant::Primary,
                            @caption: bsn! {
                                Text::new("Create")
                                ThemedText
                            },
                        }
                        Node { flex_grow: 1.0 }
                        InheritableFont { font: {Handle::<Font>::default()} }
                    }).insert(DefaultFocusTarget)
                    .observe(
                        |_ev: On<Activate>,
                         form: Res<CharCreateForm>,
                         mut err: ResMut<CharCreateError>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            if form.validation_msg().is_none() {
                                err.0.clear();
                                next.set(LauncherState::CharCreateConfirm);
                            }
                        },
                    );

                    r.spawn_empty().apply_scene(bsn! {
                        @FeathersButton {
                            @caption: bsn! {
                                Text::new("Cancel")
                                ThemedText
                            },
                        }
                        Node { flex_grow: 1.0 }
                        InheritableFont { font: {Handle::<Font>::default()} }
                    })
                    .observe(
                        |_ev: On<Activate>,
                         mut err: ResMut<CharCreateError>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            err.0.clear();
                            next.set(LauncherState::CharList);
                        },
                    );
                });
            });
        });
}

const ENUM_ROW_GAP: Val = Val::Px(6.0);

fn spawn_enum_row(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    field: CharCreateField,
    table: &'static [(u8, &'static str)],
    current: u8,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: ENUM_ROW_GAP,
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: Val::Px(80.0),
                    ..default()
                },
                Text::new(label.to_string()),
                ThemedText,
            ));
            row.spawn(Node {
                flex_grow: 1.0,
                flex_basis: Val::ZERO,
                min_width: Val::ZERO,
                flex_wrap: FlexWrap::Wrap,
                column_gap: ENUM_ROW_GAP,
                row_gap: ENUM_ROW_GAP,
                ..default()
            })
            .with_children(|choices| {
                for (val, name) in table.iter() {
                    let val = *val;
                    let variant = if val == current {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Normal
                    };
                    choices
                        .spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: variant,
                                @caption: bsn! {
                                    Text::new((*name).to_string())
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .insert(EnumChoice { field, value: val })
                        .observe(move |_ev: On<Activate>, mut form: ResMut<CharCreateForm>| {
                            form.set_field(field, val);
                        });
                }
            });
        });
}

pub(super) fn despawn_ui(mut commands: Commands, q: Query<Entity, With<CharCreateRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

pub(super) fn keyboard_input_system(
    mut events: MessageReader<KeyboardInput>,
    mut err: ResMut<CharCreateError>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            err.0.clear();
            next.set(LauncherState::CharList);
            return;
        }
    }
}

pub(super) fn redraw_form_system(
    form: Res<CharCreateForm>,
    q_choices: Query<(Entity, &EnumChoice)>,
    mut q_status: Query<&mut Text, With<StatusText>>,
    mut commands: Commands,
) {
    if !form.is_changed() {
        return;
    }
    for (e, choice) in q_choices.iter() {
        let v = if choice.value == form.field_selection(choice.field) {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Normal
        };
        commands.entity(e).insert(v);
    }
    for mut t in q_status.iter_mut() {
        **t = form.validation_msg().unwrap_or_default();
    }
}

/// The longest character name.
pub(super) const NAME_MAX_LETTERS: usize = 15;

/// The name as entry keeps it: ASCII letters only, at most
/// [`NAME_MAX_LETTERS`]. The reference drops other characters as they are
/// typed.
pub(super) fn name_entry(typed: &str) -> String {
    typed
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(NAME_MAX_LETTERS)
        .collect()
}

#[derive(Component)]
pub(super) struct CharCreateErrorRoot;

pub(super) fn spawn_error_ui(mut commands: Commands, err: Res<CharCreateError>) {
    let body = err.0.clone();
    commands
        .spawn((CharCreateErrorRoot, screen_root()))
        .with_children(|root| {
            spawn_panel(root, 520.0, |panel| {
                panel.spawn((
                    Text::new("Character creation failed"),
                    TextFont {
                        font_size: 22.0.into(),
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.30, 0.30)),
                    ThemedText,
                ));
                panel.spawn((
                    Text::new(body),
                    TextFont {
                        font_size: 13.0.into(),
                        ..default()
                    },
                    TextColor(Color::srgb(0.85, 0.85, 0.85)),
                    ThemedText,
                ));
                panel.spawn(row()).with_children(|r| {
                    r.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: ButtonVariant::Primary,
                                @caption: bsn! {
                                    Text::new("Try again")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .insert(DefaultFocusTarget)
                        .observe(
                            |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(LauncherState::CharCreateInFlight);
                            },
                        );
                    r.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @caption: bsn! {
                                    Text::new("Back to form")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .observe(
                            |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(LauncherState::CharCreate);
                            },
                        );
                });
            });
        });
}

pub(super) fn despawn_error_ui(
    mut commands: Commands,
    q: Query<Entity, With<CharCreateErrorRoot>>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

pub(super) fn error_keyboard_system(
    mut events: MessageReader<KeyboardInput>,
    mut next_state: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            next_state.set(LauncherState::CharCreate);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_entry_keeps_only_letters_up_to_fifteen() {
        assert_eq!(name_entry("Ab1"), "Ab");
        assert_eq!(name_entry("Kuluu refuse-2"), "Kuluurefuse");
        assert_eq!(name_entry("Abcdefghijklmnopq"), "Abcdefghijklmno");
    }
}

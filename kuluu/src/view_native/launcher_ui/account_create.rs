use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, ValueChange};

use super::async_work;
use super::common::{
    form_hint, row, screen_root, spawn_breadcrumb, spawn_labeled_text_field, spawn_panel, title,
    Crumb, DefaultFocusTarget,
};
use super::composition::{offer_workflow, LauncherWorkflow};
use crate::view_native::widgets::text_field::TextFieldSubmitted;
use crate::view_native::widgets::TextFieldProps;

use super::{
    CreateAccountErrorMsg, CreateAccountField, CreateAccountForm, LauncherState, ServerInfo,
};

/// Account creation: the form, its request and its error box.
pub(crate) struct AccountCreationPlugin;

impl Plugin for AccountCreationPlugin {
    fn build(&self, app: &mut App) {
        offer_workflow(app, LauncherWorkflow::CreateAccount);
        app.init_resource::<CreateAccountForm>()
            .init_resource::<CreateAccountErrorMsg>();

        app.add_systems(OnEnter(LauncherState::CreateAccount), spawn_ui)
            .add_systems(OnExit(LauncherState::CreateAccount), despawn_ui)
            .add_systems(
                Update,
                (keyboard_input_system, redraw_form_system)
                    .run_if(in_state(LauncherState::CreateAccount)),
            );

        app.add_systems(
            OnEnter(LauncherState::CreateAccountInFlight),
            (
                async_work::spawn_account_create_task,
                async_work::spawn_account_create_ui,
            ),
        )
        .add_systems(
            OnExit(LauncherState::CreateAccountInFlight),
            async_work::despawn_account_create_ui,
        )
        .add_systems(
            Update,
            async_work::poll_account_create_system
                .run_if(in_state(LauncherState::CreateAccountInFlight)),
        );

        app.add_systems(OnEnter(LauncherState::CreateAccountError), spawn_error_ui)
            .add_systems(OnExit(LauncherState::CreateAccountError), despawn_error_ui)
            .add_systems(
                Update,
                error_keyboard_system.run_if(in_state(LauncherState::CreateAccountError)),
            );
    }
}

#[derive(Component)]
pub(super) struct CreateAccountRoot;

#[derive(Component)]
pub(super) struct StatusText;

pub(super) fn spawn_ui(
    mut commands: Commands,
    form: Res<CreateAccountForm>,
    server: Res<ServerInfo>,
) {
    let u0 = form.user.clone();
    let p0 = form.pass.clone();
    let c0 = form.pass_confirm.clone();
    let initial_msg = form.validation_msg().unwrap_or_default();

    commands
        .spawn((CreateAccountRoot, screen_root()))
        .with_children(|root| {
            spawn_breadcrumb(
                root,
                &server,
                &[Crumb::Sign(None), Crumb::Other("New account".to_string())],
            );
            spawn_panel(root, 480.0, |panel| {
                panel.spawn(title("Create account"));
                panel.spawn(form_hint(
                    "Tab cycles fields. Esc cancels back to login.",
                    "cancels back to login.",
                ));

                spawn_field(panel, "Username", false, &u0, CreateAccountField::User);
                spawn_field(panel, "Password", true, &p0, CreateAccountField::Password);
                spawn_field(
                    panel,
                    "Confirm",
                    true,
                    &c0,
                    CreateAccountField::PasswordConfirm,
                );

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
                         form: Res<CreateAccountForm>,
                         mut err: ResMut<CreateAccountErrorMsg>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            if form.validation_msg().is_none() {
                                err.0.clear();
                                next.set(LauncherState::CreateAccountInFlight);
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
                         mut err: ResMut<CreateAccountErrorMsg>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            err.0.clear();
                            next.set(LauncherState::Login);
                        },
                    );
                });
            });
        });
}

fn spawn_field(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    mask: bool,
    initial: &str,
    binding: CreateAccountField,
) {
    spawn_labeled_text_field(
        parent,
        label,
        110.0,
        TextFieldProps {
            initial: initial.to_string(),
            mask,
            submit_on_enter: true,
            ..default()
        },
        |field| {
            field
                .observe(
                    move |ev: On<ValueChange<String>>, mut form: ResMut<CreateAccountForm>| {
                        match binding {
                            CreateAccountField::User => form.user = ev.value.clone(),
                            CreateAccountField::Password => form.pass = ev.value.clone(),
                            CreateAccountField::PasswordConfirm => {
                                form.pass_confirm = ev.value.clone()
                            }
                        }
                    },
                )
                .observe(
                    |_ev: On<TextFieldSubmitted>,
                     form: Res<CreateAccountForm>,
                     mut err: ResMut<CreateAccountErrorMsg>,
                     mut next: ResMut<NextState<LauncherState>>| {
                        if form.validation_msg().is_none() {
                            err.0.clear();
                            next.set(LauncherState::CreateAccountInFlight);
                        }
                    },
                );
        },
    );
}

pub(super) fn despawn_ui(
    mut commands: Commands,
    q: Query<Entity, With<CreateAccountRoot>>,
    mut form: ResMut<CreateAccountForm>,
) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
    form.pass_confirm.clear();
}

pub(super) fn keyboard_input_system(
    mut events: MessageReader<KeyboardInput>,
    mut err: ResMut<CreateAccountErrorMsg>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            err.0.clear();
            next.set(LauncherState::Login);
            return;
        }
    }
}

pub(super) fn redraw_form_system(
    form: Res<CreateAccountForm>,
    mut q_status: Query<&mut Text, With<StatusText>>,
) {
    if !form.is_changed() {
        return;
    }
    for mut t in q_status.iter_mut() {
        **t = form.validation_msg().unwrap_or_default();
    }
}

#[derive(Component)]
pub(super) struct CreateAccountErrorRoot;

pub(super) fn spawn_error_ui(mut commands: Commands, msg: Res<CreateAccountErrorMsg>) {
    let body = msg.0.clone();
    commands
        .spawn((CreateAccountErrorRoot, screen_root()))
        .with_children(|root| {
            spawn_panel(root, 520.0, |panel| {
                panel.spawn((
                    Text::new("Account creation failed"),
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
                                next.set(LauncherState::CreateAccountInFlight);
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
                                next.set(LauncherState::CreateAccount);
                            },
                        );
                });
            });
        });
}

pub(super) fn despawn_error_ui(
    mut commands: Commands,
    q: Query<Entity, With<CreateAccountErrorRoot>>,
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
            next_state.set(LauncherState::CreateAccount);
            return;
        }
    }
}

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
use crate::view_native::widgets::TextFieldProps;

use super::{ChangePasswordField, ChangePasswordForm, LauncherState, ServerInfo};

/// The password change form and its request.
pub(crate) struct PasswordChangePlugin;

impl Plugin for PasswordChangePlugin {
    fn build(&self, app: &mut App) {
        offer_workflow(app, LauncherWorkflow::ChangePassword);
        app.init_resource::<ChangePasswordForm>();

        app.add_systems(OnEnter(LauncherState::ChangePassword), spawn_ui)
            .add_systems(OnExit(LauncherState::ChangePassword), despawn_ui)
            .add_systems(
                Update,
                (keyboard_input_system, redraw_system)
                    .run_if(in_state(LauncherState::ChangePassword)),
            );

        app.add_systems(
            OnEnter(LauncherState::ChangePasswordInFlight),
            (
                async_work::spawn_change_password_task,
                async_work::spawn_change_password_ui,
            ),
        )
        .add_systems(
            OnExit(LauncherState::ChangePasswordInFlight),
            async_work::despawn_change_password_ui,
        )
        .add_systems(
            Update,
            async_work::poll_change_password_system
                .run_if(in_state(LauncherState::ChangePasswordInFlight)),
        );
    }
}

#[derive(Component)]
pub(super) struct ChangePasswordRoot;

#[derive(Component)]
pub(super) struct ChangePasswordBody;

pub(super) fn spawn_ui(
    mut commands: Commands,
    form: Res<ChangePasswordForm>,
    server: Res<ServerInfo>,
) {
    let o0 = form.old.clone();
    let n0 = form.new_pw.clone();
    let c0 = form.confirm.clone();
    let err0 = form.error.clone();

    commands
        .spawn((ChangePasswordRoot, screen_root()))
        .with_children(|root| {
            spawn_breadcrumb(
                root,
                &server,
                &[
                    Crumb::Sign(None),
                    Crumb::Other("Change password".to_string()),
                ],
            );
            spawn_panel(root, 480.0, |panel| {
                panel.spawn(title("Change password"));
                panel.spawn(form_hint("Tab cycles fields. Esc cancels.", "cancels."));

                spawn_field(panel, "Old", &o0, ChangePasswordField::Old);
                spawn_field(panel, "New", &n0, ChangePasswordField::New);
                spawn_field(panel, "Confirm", &c0, ChangePasswordField::Confirm);

                panel.spawn((
                    ChangePasswordBody,
                    Text::new(err0),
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
                                Text::new("Change")
                                ThemedText
                            },
                        }
                        Node { flex_grow: 1.0 }
                        InheritableFont { font: {Handle::<Font>::default()} }
                    }).insert(DefaultFocusTarget)
                    .observe(
                        |_ev: On<Activate>,
                         mut form: ResMut<ChangePasswordForm>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            submit(&mut form, &mut next);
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
                         mut form: ResMut<ChangePasswordForm>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            form.old.clear();
                            form.new_pw.clear();
                            form.confirm.clear();
                            form.error.clear();
                            next.set(LauncherState::Login);
                        },
                    );
                });
            });
        });
}

fn submit(form: &mut ChangePasswordForm, next: &mut NextState<LauncherState>) {
    if form.new_pw.is_empty() || form.old.is_empty() {
        form.error = "Fill all fields.".into();
        return;
    }
    if form.new_pw != form.confirm {
        form.error = "Confirmation doesn't match.".into();
        return;
    }
    form.error.clear();
    next.set(LauncherState::ChangePasswordInFlight);
}

fn spawn_field(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    initial: &str,
    binding: ChangePasswordField,
) {
    spawn_labeled_text_field(
        parent,
        label,
        110.0,
        TextFieldProps {
            initial: initial.to_string(),
            mask: true,
            submit_on_enter: false,
            ..default()
        },
        |field| {
            field.observe(
                move |ev: On<ValueChange<String>>, mut form: ResMut<ChangePasswordForm>| {
                    match binding {
                        ChangePasswordField::Old => form.old = ev.value.clone(),
                        ChangePasswordField::New => form.new_pw = ev.value.clone(),
                        ChangePasswordField::Confirm => form.confirm = ev.value.clone(),
                    }
                },
            );
        },
    );
}

pub(super) fn despawn_ui(mut commands: Commands, q: Query<Entity, With<ChangePasswordRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

pub(super) fn keyboard_input_system(
    mut events: MessageReader<KeyboardInput>,
    mut form: ResMut<ChangePasswordForm>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            form.old.clear();
            form.new_pw.clear();
            form.confirm.clear();
            form.error.clear();
            next.set(LauncherState::Login);
            return;
        }
    }
}

pub(super) fn redraw_system(
    form: Res<ChangePasswordForm>,
    mut q: Query<&mut Text, With<ChangePasswordBody>>,
) {
    if !form.is_changed() {
        return;
    }
    for mut t in q.iter_mut() {
        **t = form.error.clone();
    }
}

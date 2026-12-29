mod movie_actor;
mod studio;

use std::time::{Duration, Instant};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use kuluu_render::ffxi_actor_render::pc_size_scale;

use super::char_preview::{entering, spawn_preview_pc};
use super::{CharCreateForm, LauncherState};
use crate::view_native::launcher_backdrop::creation_movie::{CreationShotView, CreationView};
use crate::view_native::launcher_backdrop::{overlay_camera, PREVIEW_RENDER_LAYER};

#[derive(Component)]
struct CharCreatePreviewRoot;

#[derive(Component)]
struct CharCreatePreviewParent;

#[derive(Component)]
struct CharCreatePreviewTurntable;

#[derive(Component)]
struct CharCreatePreviewCamera;

#[derive(Resource)]
struct PreviewRebakeState {
    last_change: Instant,
    dirty: bool,
    last_race: u8,
    last_face: u8,
    last_size: Option<(u8, u8)>,
}

const DEBOUNCE: Duration = Duration::from_millis(150);
const TURNTABLE_RAD_PER_SEC: f32 = 0.3;

const PREVIEW_PARENT_POS: Vec3 = Vec3::new(0.0, 0.0, 0.0);
// Slide the camera (and its look-at) left of the model by the same amount so the
// view axis stays parallel to -Z and the model sits off-centre to the RIGHT of
// the full-screen preview render, beside the left-aligned create panel rather
// than behind it. Tune alongside MODEL_AREA_PCT in char_create.rs.
const MODEL_SCREEN_SHIFT: f32 = 1.05;
const PREVIEW_CAMERA_OFFSET: Vec3 = Vec3::new(0.0, 1.3, 3.0);
const PREVIEW_LOOK_AT_OFFSET: Vec3 = Vec3::new(0.0, 1.0, 0.0);

/// How a creation screen frames its preview.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(super) struct PreviewStyle {
    /// Metres the view moves left of the model, which sets the model right of
    /// centre.
    screen_shift: f32,
    turntable: bool,
    /// Puts the model on the race movie's mark and views it from the movie's
    /// camera.
    follows_movie: bool,
    hidden: bool,
}

impl PreviewStyle {
    /// The one-page form: the model turns beside the panel.
    pub(super) const FORM: Self = Self {
        screen_shift: MODEL_SCREEN_SHIFT,
        turntable: true,
        follows_movie: false,
        hidden: false,
    };
    /// The staged screens: the model plays in the race movie, and stands
    /// centred without one.
    pub(super) const STAGED: Self = Self {
        screen_shift: 0.0,
        turntable: false,
        follows_movie: true,
        hidden: false,
    };

    /// Hides the model, for a stage that shows none.
    pub(super) fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }
}

pub(super) fn register(app: &mut App, style: PreviewStyle) {
    studio::register(app);
    app.insert_resource(style)
        .init_resource::<CreationView>()
        .init_resource::<movie_actor::ActorLoad>()
        .add_observer(tag_create_preview_meshes)
        .add_systems(OnEnter(LauncherState::CharCreate), spawn_preview)
        .add_systems(OnExit(LauncherState::CharCreate), despawn_unless_confirming)
        .add_systems(
            OnExit(LauncherState::CharCreateConfirm),
            despawn_unless_returning,
        )
        .add_systems(
            Update,
            (
                mark_dirty_on_form_change,
                rebake_if_debounced,
                apply_size,
                turntable,
                apply_hidden,
                movie_actor::load,
                movie_actor::hide_player_model,
            )
                .chain()
                .run_if(in_state(LauncherState::CharCreate)),
        )
        .add_systems(
            PostUpdate,
            (follow_movie, movie_actor::pose)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate)
                // The movie also plays behind the confirm.
                .run_if(
                    in_state(LauncherState::CharCreate)
                        .or_else(in_state(LauncherState::CharCreateConfirm)),
                ),
        );
}

/// Runs after the backdrop has moved its camera, so the model and the field
/// behind it show one moment.
fn follow_movie(
    style: Res<PreviewStyle>,
    view: Res<CreationView>,
    mut models: Query<&mut Transform, With<CharCreatePreviewParent>>,
    mut cameras: Query<
        (&mut Transform, &mut Projection),
        (
            With<CharCreatePreviewCamera>,
            Without<CharCreatePreviewParent>,
        ),
    >,
) {
    let CreationView::Playing(CreationShotView {
        camera,
        fov,
        mark,
        heading,
        ..
    }) = *view
    else {
        return;
    };
    if !style.follows_movie {
        return;
    }
    for mut model in &mut models {
        model.translation = mark;
        model.rotation = heading;
    }
    for (mut transform, mut projection) in &mut cameras {
        *transform = camera;
        if let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = fov;
        }
    }
}

fn tag_create_preview_meshes(
    trigger: On<Add<Mesh3d>>,
    parents: Query<&ChildOf>,
    preview_parents: Query<(), With<CharCreatePreviewParent>>,
    mut commands: Commands,
) {
    let entity = trigger.event().event_target();
    let mut cur = entity;
    loop {
        let Ok(child_of) = parents.get(cur) else {
            return;
        };
        let parent = child_of.parent();
        if preview_parents.contains(parent) {
            commands
                .entity(entity)
                .insert(RenderLayers::layer(PREVIEW_RENDER_LAYER));
            return;
        }
        cur = parent;
    }
}

fn spawn_preview(
    mut commands: Commands,
    form: Res<CharCreateForm>,
    style: Res<PreviewStyle>,
    existing: Query<(), With<CharCreatePreviewRoot>>,
    dat_root: Res<crate::view_native::DatRootRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // The confirm keeps the preview, so its return needs no new one.
    if !existing.is_empty() {
        return;
    }
    let shift = Vec3::new(-style.screen_shift, 0.0, 0.0);
    let root = commands
        .spawn((
            CharCreatePreviewRoot,
            Transform::default(),
            Visibility::default(),
        ))
        .id();

    let mut camera = commands.spawn((
        CharCreatePreviewCamera,
        Camera3d::default(),
        overlay_camera(-1),
        RenderLayers::layer(PREVIEW_RENDER_LAYER),
        Transform::from_translation(PREVIEW_PARENT_POS + PREVIEW_CAMERA_OFFSET + shift)
            .looking_at(PREVIEW_PARENT_POS + PREVIEW_LOOK_AT_OFFSET + shift, Vec3::Y),
        AmbientLight {
            color: Color::srgb(0.88, 0.90, 1.0),
            brightness: 2_500.0,
            ..default()
        },
        ChildOf(root),
    ));
    if style.follows_movie {
        camera.insert(studio::camera_colours());
    }

    // These light the player model; the movie's actor has its own.
    commands.spawn((
        DirectionalLight {
            illuminance: 15_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        RenderLayers::layer(PREVIEW_RENDER_LAYER),
        Transform::from_translation(PREVIEW_PARENT_POS + Vec3::new(1.5, 3.0, 5.0))
            .looking_at(PREVIEW_PARENT_POS + Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
        ChildOf(root),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 7_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        RenderLayers::layer(PREVIEW_RENDER_LAYER),
        Transform::from_translation(PREVIEW_PARENT_POS + Vec3::new(-2.5, 2.0, 3.0))
            .looking_at(PREVIEW_PARENT_POS + Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
        ChildOf(root),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 4_000.0,
            shadow_maps_enabled: false,
            ..default()
        },
        RenderLayers::layer(PREVIEW_RENDER_LAYER),
        Transform::from_translation(PREVIEW_PARENT_POS + Vec3::new(0.0, 2.5, -3.0))
            .looking_at(PREVIEW_PARENT_POS + Vec3::new(0.0, 1.0, 0.0), Vec3::Y),
        ChildOf(root),
    ));

    let parent = commands
        .spawn((
            CharCreatePreviewParent,
            CharCreatePreviewTurntable,
            Transform {
                translation: PREVIEW_PARENT_POS,
                rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            },
            Visibility::default(),
            ChildOf(root),
        ))
        .id();

    if let Some(dat) = dat_root.0.as_deref() {
        spawn_preview_pc(
            dat,
            &mut commands,
            parent,
            form.race,
            form.face,
            &mut meshes,
            &mut materials,
            &mut images,
        );
    }

    commands.insert_resource(PreviewRebakeState {
        last_change: Instant::now(),
        dirty: false,
        last_race: form.race,
        last_face: form.face,
        last_size: None,
    });
}

fn despawn_unless_confirming(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<CharCreatePreviewRoot>>,
) {
    if !entering(&mut transitions, LauncherState::CharCreateConfirm) {
        despawn_preview(commands, roots);
    }
}

fn despawn_unless_returning(
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    commands: Commands,
    roots: Query<Entity, With<CharCreatePreviewRoot>>,
) {
    if !entering(&mut transitions, LauncherState::CharCreate) {
        despawn_preview(commands, roots);
    }
}

fn despawn_preview(mut commands: Commands, q_root: Query<Entity, With<CharCreatePreviewRoot>>) {
    for e in q_root.iter() {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<PreviewRebakeState>();
}

fn mark_dirty_on_form_change(form: Res<CharCreateForm>, mut state: ResMut<PreviewRebakeState>) {
    if !form.is_changed() {
        return;
    }

    if form.race == state.last_race && form.face == state.last_face {
        return;
    }
    state.last_change = Instant::now();
    state.dirty = true;
}

fn rebake_if_debounced(
    mut commands: Commands,
    form: Res<CharCreateForm>,
    mut state: ResMut<PreviewRebakeState>,
    q_parent: Query<(Entity, Option<&Children>), With<CharCreatePreviewParent>>,
    dat_root: Res<crate::view_native::DatRootRes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !state.dirty {
        return;
    }
    if state.last_change.elapsed() < DEBOUNCE {
        return;
    }
    let Ok((parent, kids)) = q_parent.single() else {
        return;
    };
    if let Some(kids) = kids {
        for child in kids.iter() {
            commands.entity(child).despawn();
        }
    }
    if let Some(dat) = dat_root.0.as_deref() {
        spawn_preview_pc(
            dat,
            &mut commands,
            parent,
            form.race,
            form.face,
            &mut meshes,
            &mut materials,
            &mut images,
        );
    }
    state.dirty = false;
    state.last_race = form.race;
    state.last_face = form.face;
}

/// Scales the model to the chosen size class of its race.
fn apply_size(
    form: Res<CharCreateForm>,
    state: Option<ResMut<PreviewRebakeState>>,
    dat_root: Res<crate::view_native::DatRootRes>,
    mut parents: Query<&mut Transform, With<CharCreatePreviewParent>>,
) {
    // The model and its scale change together, once the debounce has passed.
    let Some(mut state) = state.filter(|state| !state.dirty) else {
        return;
    };
    let chosen = (form.race, form.size);
    if state.last_size == Some(chosen) {
        return;
    }
    let (Some(dat), Ok(mut transform)) = (dat_root.0.as_deref(), parents.single_mut()) else {
        return;
    };
    transform.scale = Vec3::splat(pc_size_scale(dat, form.race, form.size));
    state.last_size = Some(chosen);
}

fn apply_hidden(
    style: Res<PreviewStyle>,
    view: Res<CreationView>,
    mut roots: Query<&mut Visibility, With<CharCreatePreviewRoot>>,
) {
    for mut visibility in &mut roots {
        let waiting = style.follows_movie && *view == CreationView::Loading;
        visibility.set_if_neq(if style.hidden || waiting {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

fn turntable(
    time: Res<Time>,
    style: Res<PreviewStyle>,
    mut q: Query<&mut Transform, With<CharCreatePreviewTurntable>>,
) {
    if !style.turntable {
        return;
    }
    let delta = TURNTABLE_RAD_PER_SEC * time.delta_secs();
    for mut t in q.iter_mut() {
        t.rotation = Quat::from_rotation_y(delta) * t.rotation;
    }
}

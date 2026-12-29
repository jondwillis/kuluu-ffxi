//! The screen between a login and the world, on the reference's order: the
//! screen darkens, the title backdrop fades in with the lobby's progress text
//! and bar over it, and it fades out before the world
//! (docs/lobby-world-entry-backdrop-paired-observations-survey-67d9-p47-20261205.json).
//!
//! A refused or failed login removes it on leaving
//! `LauncherState::ConnectInFlight`. After a fade-out it stays, black, until the
//! launcher ends, so the scene behind never flashes. Escape does nothing
//! during the wait, as the reference entered the world with it pressed. The
//! lobby's own reply timeouts end a wait with no answer.

use bevy::prelude::*;
use ffxi_dat::xistring::lobby_text as entry;
use kuluu_render::hud::style::{space, theme};

use super::text::label;
use super::title_art::{spawn_title_art, TitleLogo};
use crate::view_native::launcher_backdrop::BackdropVisibility;
use crate::view_native::launcher_ui::lobby_dialog::lobby_text;
use crate::view_native::launcher_ui::{DirectModeAutostart, LauncherState};
use crate::view_native::{AppPhase, DatRootRes};

use super::{OwnsConnectScreen, WorldEntryHold};

const ENTRY_Z: i32 = 500;
const DARKEN_SECS: f32 = 0.3;
const FADE_SECS: f32 = 0.7;
/// How long the backdrop stays fully shown, so a fast login still shows it.
const MIN_SHOWN_SECS: f32 = 0.5;
/// The longest wait in the dark for the title scene to load.
const SCENE_WAIT_SECS: f32 = 3.0;
/// The bar's ceiling while the login is unanswered.
const WAITING_CEILING: f32 = 0.9;

const RESOLVING_FALLBACK: &str = "Resolving PlayOnline handle associations. (4)";
const SETTING_UP_FALLBACK: &str = "Setting up PlayOnline active character. (2)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The roster goes dark while the title scene loads behind.
    Darken,
    FadeIn,
    Shown,
    FadeOut,
}

#[derive(Resource, Debug)]
pub(super) struct WorldEntry {
    phase: Phase,
    /// Seconds in the phase.
    in_phase: f32,
    total: f32,
}

impl WorldEntry {
    fn new() -> Self {
        Self {
            phase: Phase::Darken,
            in_phase: 0.0,
            total: 0.0,
        }
    }

    /// Advances by `dt`; true once the backdrop has faded out.
    fn advance(&mut self, dt: f32, scene_ready: bool, connected: bool) -> bool {
        self.in_phase += dt;
        self.total += dt;
        let next = match self.phase {
            Phase::Darken
                if self.in_phase >= DARKEN_SECS
                    && (scene_ready || self.in_phase >= SCENE_WAIT_SECS) =>
            {
                Some(Phase::FadeIn)
            }
            Phase::FadeIn if self.in_phase >= FADE_SECS => Some(Phase::Shown),
            Phase::Shown if connected && self.in_phase >= MIN_SHOWN_SECS => Some(Phase::FadeOut),
            _ => None,
        };
        if let Some(next) = next {
            self.phase = next;
            self.in_phase = 0.0;
        }
        self.phase == Phase::FadeOut && self.in_phase >= FADE_SECS
    }

    /// The black cover's opacity.
    fn darkness(&self) -> f32 {
        match self.phase {
            Phase::Darken => (self.in_phase / DARKEN_SECS).min(1.0),
            Phase::FadeIn => 1.0 - (self.in_phase / FADE_SECS).min(1.0),
            Phase::Shown => 0.0,
            Phase::FadeOut => (self.in_phase / FADE_SECS).min(1.0),
        }
    }

    fn art_shown(&self) -> bool {
        self.phase != Phase::Darken
    }

    fn progress(&self, connected: bool) -> f32 {
        if connected {
            1.0
        } else {
            WAITING_CEILING * (1.0 - (-self.total).exp())
        }
    }
}

#[derive(Component)]
pub(super) struct WorldEntryRoot;

#[derive(Component)]
struct WorldEntryArt;

#[derive(Component)]
struct WorldEntryCover;

#[derive(Component)]
struct WorldEntryText;

#[derive(Component)]
struct WorldEntryBar;

/// The progress lines, read from the lobby text table at the start.
#[derive(Resource)]
struct WorldEntryLines {
    resolving: String,
    setting_up: String,
}

pub(crate) struct WorldEntryPlugin;

impl Plugin for WorldEntryPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(OwnsConnectScreen)
            .init_resource::<TitleLogo>()
            .add_systems(
                OnEnter(LauncherState::ConnectInFlight),
                start.run_if(not(resource_exists::<DirectModeAutostart>)),
            )
            .add_systems(OnExit(LauncherState::ConnectInFlight), stop)
            .add_systems(OnExit(AppPhase::Launcher), despawn_screen)
            .add_systems(
                Update,
                drive
                    .run_if(in_state(LauncherState::ConnectInFlight))
                    .run_if(resource_exists::<WorldEntry>),
            );
    }
}

fn start(
    mut commands: Commands,
    mut logo: ResMut<TitleLogo>,
    mut images: ResMut<Assets<Image>>,
    dat: Option<Res<DatRootRes>>,
) {
    let lines = WorldEntryLines {
        resolving: lobby_text(dat.as_deref(), entry::RESOLVING_HANDLE, RESOLVING_FALLBACK),
        setting_up: lobby_text(
            dat.as_deref(),
            entry::SETTING_UP_CHARACTER,
            SETTING_UP_FALLBACK,
        ),
    };
    let logo = logo.load(dat.as_deref(), &mut images);
    spawn_screen(&mut commands, &lines.resolving, logo);
    commands.insert_resource(lines);
    commands.insert_resource(WorldEntry::new());
    commands.insert_resource(WorldEntryHold::default());
}

fn spawn_screen(commands: &mut Commands, line: &str, logo: Option<Handle<Image>>) {
    let full = Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    commands
        .spawn((WorldEntryRoot, full.clone(), GlobalZIndex(ENTRY_Z)))
        .with_children(|root| {
            root.spawn((WorldEntryArt, full.clone(), Visibility::Hidden))
                .with_children(|art| {
                    spawn_title_art(art, logo);
                    spawn_progress(art, line);
                });
            root.spawn((
                WorldEntryCover,
                full,
                BackgroundColor(Color::BLACK.with_alpha(0.0)),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_progress(art: &mut ChildSpawnerCommands, line: &str) {
    art.spawn(Node {
        position_type: PositionType::Absolute,
        bottom: Val::Percent(12.0),
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: space::GUTTER.times(2.0).val(),
        ..default()
    })
    .with_children(|column| {
        column.spawn((WorldEntryText, label(line), Pickable::IGNORE));
        column
            .spawn((
                Node {
                    width: Val::Percent(30.0),
                    height: space::GUTTER.times(3.0).val(),
                    border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
                    border_radius: BorderRadius::MAX,
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|track| {
                track.spawn((
                    WorldEntryBar,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(theme::CURSOR),
                ));
            });
    });
}

fn drive(
    time: Res<Time<Real>>,
    mut entry: ResMut<WorldEntry>,
    hold: Res<WorldEntryHold>,
    lines: Res<WorldEntryLines>,
    backdrop: BackdropVisibility,
    mut art: Query<&mut Visibility, With<WorldEntryArt>>,
    mut cover: Query<&mut BackgroundColor, With<WorldEntryCover>>,
    mut bar: Query<&mut Node, With<WorldEntryBar>>,
    mut text: Query<&mut Text, With<WorldEntryText>>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    let scene_ready = backdrop.visible();
    let finished = entry.advance(time.delta_secs(), scene_ready, hold.connected);
    for mut visibility in &mut art {
        visibility.set_if_neq(if entry.art_shown() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for mut color in &mut cover {
        color.set_if_neq(BackgroundColor(Color::BLACK.with_alpha(entry.darkness())));
    }
    for mut node in &mut bar {
        node.width = Val::Percent(entry.progress(hold.connected) * 100.0);
    }
    let line = if hold.connected {
        &lines.setting_up
    } else {
        &lines.resolving
    };
    for mut shown in &mut text {
        if shown.0 != *line {
            shown.0.clone_from(line);
        }
    }
    if finished && hold.connected {
        next.set(LauncherState::Done);
    }
}

fn stop(
    mut commands: Commands,
    state: Res<State<LauncherState>>,
    roots: Query<Entity, With<WorldEntryRoot>>,
) {
    if *state.get() != LauncherState::Done {
        despawn(&mut commands, &roots);
    }
    commands.remove_resource::<WorldEntry>();
    commands.remove_resource::<WorldEntryLines>();
    commands.remove_resource::<WorldEntryHold>();
}

fn despawn_screen(mut commands: Commands, roots: Query<Entity, With<WorldEntryRoot>>) {
    despawn(&mut commands, &roots);
}

fn despawn(commands: &mut Commands, roots: &Query<Entity, With<WorldEntryRoot>>) {
    for root in roots {
        commands.entity(root).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::launcher_ui::LoginErrorReturn;
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::input::ButtonState;
    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    const STEP: Duration = Duration::from_millis(100);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(STEP))
            .init_state::<LauncherState>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_message::<KeyboardInput>()
            .add_plugins(WorldEntryPlugin);
        app.update();
        go(&mut app, LauncherState::ConnectInFlight);
        app
    }

    fn go(app: &mut App, state: LauncherState) {
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(state);
        app.update();
    }

    fn state(app: &App) -> LauncherState {
        app.world().resource::<State<LauncherState>>().get().clone()
    }

    fn screens(app: &mut App) -> usize {
        let world = app.world_mut();
        world
            .query_filtered::<(), With<WorldEntryRoot>>()
            .iter(world)
            .count()
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds / STEP.as_secs_f32()).ceil() as usize {
            app.update();
        }
    }

    fn assert_cleared(app: &mut App) {
        assert_eq!(screens(app), 0);
        assert!(!app.world().contains_resource::<WorldEntry>());
        assert!(!app.world().contains_resource::<WorldEntryHold>());
    }

    #[test]
    fn the_screen_waits_for_the_login_then_fades_out_into_the_world() {
        let mut app = app();
        assert_eq!(screens(&mut app), 1);
        run(&mut app, SCENE_WAIT_SECS + FADE_SECS + 2.0);
        assert_eq!(state(&app), LauncherState::ConnectInFlight);
        assert_eq!(app.world().resource::<WorldEntry>().phase, Phase::Shown);
        app.world_mut().resource_mut::<WorldEntryHold>().connected = true;
        run(&mut app, FADE_SECS / 2.0);
        assert_eq!(app.world().resource::<WorldEntry>().phase, Phase::FadeOut);
        assert_eq!(state(&app), LauncherState::ConnectInFlight);
        run(&mut app, FADE_SECS + 0.2);
        assert_eq!(state(&app), LauncherState::Done);
        assert_eq!(screens(&mut app), 1, "stays black until the launcher ends");
        app.world_mut().run_schedule(OnExit(AppPhase::Launcher));
        assert_cleared(&mut app);
    }

    #[test]
    fn a_fast_login_still_shows_the_backdrop() {
        let mut entry = WorldEntry::new();
        let mut shown = 0.0;
        while !entry.advance(0.05, true, true) {
            if entry.phase == Phase::Shown {
                shown += 0.05;
            }
        }
        assert!(shown >= MIN_SHOWN_SECS - 0.1);
        assert_eq!(entry.darkness(), 1.0);
    }

    #[test]
    fn a_refused_or_failed_login_removes_the_screen_at_once() {
        let mut app = app();
        app.init_resource::<LoginErrorReturn>();
        go(&mut app, LauncherState::LoginError);
        assert_cleared(&mut app);
    }

    #[test]
    fn escape_neither_cancels_nor_strands_the_screen() {
        let mut app = app();
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Escape,
            logical_key: Key::Escape,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert_eq!(state(&app), LauncherState::ConnectInFlight);
        assert_eq!(screens(&mut app), 1);
        go(&mut app, LauncherState::CharList);
        assert_cleared(&mut app);
    }

    /// The connect task's channel is gone once it has answered, while this
    /// screen still holds the state.
    #[test]
    fn the_connect_poll_tolerates_the_wait_after_its_answer() {
        use crate::view_native::launcher_ui::{
            async_work, flow::LauncherFlow, Credentials, LoginErrorHeading, LoginErrorMsg,
            PendingConnect, SelectedChar,
        };
        let mut app = app();
        app.init_resource::<LauncherFlow>()
            .init_resource::<LoginErrorMsg>()
            .init_resource::<LoginErrorReturn>()
            .init_resource::<LoginErrorHeading>()
            .init_resource::<SelectedChar>()
            .init_resource::<Credentials>()
            .init_resource::<PendingConnect>()
            .add_systems(
                Update,
                async_work::poll_connect_system.run_if(in_state(LauncherState::ConnectInFlight)),
            );
        app.world_mut().resource_mut::<WorldEntryHold>().connected = true;
        run(&mut app, SCENE_WAIT_SECS + 2.0 * FADE_SECS + 2.0);
        assert_eq!(state(&app), LauncherState::Done);
    }

    #[test]
    fn a_direct_character_launch_shows_no_screen() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<LauncherState>()
            .init_resource::<Assets<Image>>()
            .insert_resource(DirectModeAutostart)
            .add_plugins(WorldEntryPlugin);
        app.update();
        go(&mut app, LauncherState::ConnectInFlight);
        assert_cleared(&mut app);
    }
}

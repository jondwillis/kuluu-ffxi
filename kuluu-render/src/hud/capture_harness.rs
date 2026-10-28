//! Offscreen HUD captures for reference comparison (kuluu-next-q7y).
//!
//! Renders the reported HUD panels from a synthetic snapshot into a 1280x720
//! image at UiScale 1.0. The reference keeps fixed pixel geometry when its UI
//! resolution matches the window, so these frames compare directly with its
//! 1280x720 captures (docs/hud-reference-baseline.md). No window, server, or
//! display is needed, so locked or occluded displays do not blank the frames.
//!
//! ```sh
//! HUD_CAPTURE_DIR=/tmp/hud cargo test -p kuluu-render --lib \
//!     hud::capture_harness -- --ignored --nocapture
//! ```
//!
//! `HUD_CAPTURE_SIZE=WxH` changes the viewport (default 1280x720).
//! `HUD_CAPTURE_PROFILE=enhanced` turns on Target details, the XIUI L1
//! Party A layout, and box chrome, to verify the enhanced selections
//! separately.
//! `HUD_CAPTURE_PARTY=N` adds N-1 synthetic party members (long names, zero
//! and full values) to check party growth without a second account.

use std::time::Duration;

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot};
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy::winit::WinitPlugin;
use kuluu_snapshot::{ChatChannel, ChatLine, PartyMember, SceneSnapshot};

use crate::hud::{
    chat_input, chat_panel, menu, menu_help_bar, network_status, panel_column, party_frame,
    target_panel,
};
use crate::input_mode::{ChatBuffer, InputMode, MenuStack};
use crate::scene::Target;
use crate::snapshot::SceneState;

fn capture_size() -> (u32, u32) {
    std::env::var("HUD_CAPTURE_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((1280, 720))
}

fn enhanced_profile() -> bool {
    std::env::var("HUD_CAPTURE_PROFILE").as_deref() == Ok("enhanced")
}
const SELF_ID: u32 = 5;
const TARGET_ID: u32 = 17_000_100;

/// Frames between scenario changes; long enough for layout to settle.
const SETTLE_FRAMES: u32 = 30;

#[derive(Clone, Copy, Debug)]
enum Scenario {
    SoloIdle,
    TargetOverSolo,
    ChatEditing,
    MenuHelp,
}

impl Scenario {
    const ALL: [Scenario; 4] = [
        Scenario::SoloIdle,
        Scenario::TargetOverSolo,
        Scenario::ChatEditing,
        Scenario::MenuHelp,
    ];

    fn file(self) -> &'static str {
        match self {
            Scenario::SoloIdle => "nat-01-solo-idle.png",
            Scenario::TargetOverSolo => "nat-03-target-over-solo.png",
            Scenario::ChatEditing => "nat-02-chat-editing.png",
            Scenario::MenuHelp => "nat-05-menu-help.png",
        }
    }
}

#[derive(Resource)]
struct CaptureTarget(Handle<Image>);

#[derive(Resource)]
struct CaptureDir(std::path::PathBuf);

fn entity(json: serde_json::Value) -> kuluu_snapshot::Entity {
    serde_json::from_value(json).expect("valid test entity")
}

/// Launchtwo in Southern San d'Oria, matching the reference baseline run.
fn snapshot() -> SceneSnapshot {
    let mut snap = SceneSnapshot {
        char_name: Some("Launchtwo".into()),
        zone_id: Some(230),
        self_char_id: Some(SELF_ID),
        ..default()
    };
    snap.party = vec![PartyMember {
        id: SELF_ID,
        act_index: 1024,
        name: Some("Launchtwo".into()),
        hp: 34,
        mp: 0,
        tp: 0,
        hp_pct: 100,
        mp_pct: 0,
        zone_no: 230,
        main_job: 1,
        main_job_lv: 1,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: false,
        is_alliance_leader: false,
        party_no: 0,
        in_mog_house: false,
    }];
    let extra: usize = std::env::var("HUD_CAPTURE_PARTY")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .saturating_sub(1);
    let names = ["Abcdefghijklmnop", "Mo", "Zeroeshp", "Fullvalues", "Qq"];
    for (i, name) in names.iter().enumerate().take(extra) {
        let template = snap.party[0].clone();
        snap.party.push(PartyMember {
            id: 100 + i as u32,
            act_index: 1100 + i as u16,
            name: Some((*name).into()),
            hp: if i == 2 { 0 } else { 1234 },
            mp: if i == 3 { 999 } else { 0 },
            tp: if i == 3 { 3000 } else { 0 },
            hp_pct: if i == 2 { 0 } else { 100 },
            mp_pct: if i == 3 { 100 } else { 0 },
            ..template
        });
    }
    for member in &mut snap.party {
        if extra > 0 {
            member.party_no = 0;
            member.is_party_leader = member.id == SELF_ID;
        }
    }
    snap.entities = vec![
        entity(serde_json::json!({
            "id": SELF_ID, "act_index": 1024, "kind": "pc", "name": "Launchtwo",
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": 100,
            "bt_target_id": 0
        })),
        entity(serde_json::json!({
            "id": TARGET_ID, "act_index": 100, "kind": "npc", "name": "Blendare",
            "pos": {"x": 3.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": 100,
            "bt_target_id": 0
        })),
    ];
    snap.chat = [
        "=== Area: Southern San d'Oria ===",
        "<<< Welcome to Nameless! >>>",
        "Please visit https://github.com/LandSandBoat/server for the latest information on the project.",
        "Thank you, and we hope you enjoy sailing the sands!",
    ]
    .into_iter()
    .map(|text| ChatLine {
        channel: ChatChannel::System,
        text: text.into(),
        ..default()
    })
    .collect();
    snap
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let (width, height) = capture_size();
    let mut image = Image::new_fill(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        // Mid-gray scene stand-in, close to the reference street tiles.
        &[110, 106, 96, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT;
    let image = images.add(image);
    commands.spawn((
        Camera2d,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(110, 106, 96)),
            ..default()
        },
        IsDefaultUiCamera,
        RenderTarget::Image(image.clone().into()),
    ));
    // apply_chat_layout reads the primary window size; no OS window is made.
    commands.spawn((
        Window {
            resolution: WindowResolution::new(width, height).with_scale_factor_override(1.0),
            ..default()
        },
        PrimaryWindow,
    ));
    commands.insert_resource(CaptureTarget(image));
}

fn show_help_bar(
    show: bool,
    bar: &mut Query<&mut Node, With<menu_help_bar::MenuHelpBar>>,
    texts: &mut Query<
        (
            &mut Text,
            Has<menu_help_bar::MenuHelpTitle>,
            Has<menu_help_bar::MenuHelpHint>,
        ),
        Or<(
            With<menu_help_bar::MenuHelpTitle>,
            With<menu_help_bar::MenuHelpHint>,
        )>,
    >,
) {
    for mut node in bar.iter_mut() {
        node.display = if show { Display::Flex } else { Display::None };
    }
    for (mut text, title, hint) in texts.iter_mut() {
        if title {
            **text = "Status".into();
        } else if hint {
            **text = "View status.".into();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn drive(
    mut commands: Commands,
    mut frame: Local<u32>,
    target_image: Res<CaptureTarget>,
    dir: Res<CaptureDir>,
    mut target: ResMut<Target>,
    mut mode: ResMut<InputMode>,
    mut bar: Query<&mut Node, With<menu_help_bar::MenuHelpBar>>,
    mut texts: Query<
        (
            &mut Text,
            Has<menu_help_bar::MenuHelpTitle>,
            Has<menu_help_bar::MenuHelpHint>,
        ),
        Or<(
            With<menu_help_bar::MenuHelpTitle>,
            With<menu_help_bar::MenuHelpHint>,
        )>,
    >,
    capturing: Query<(), With<Capturing>>,
    mut exit: MessageWriter<AppExit>,
) {
    *frame += 1;
    let step = (*frame / SETTLE_FRAMES) as usize;
    let phase = *frame % SETTLE_FRAMES;
    if step >= Scenario::ALL.len() {
        if capturing.is_empty() {
            exit.write(AppExit::Success);
        }
        return;
    }
    let scenario = Scenario::ALL[step];
    if phase == 1 {
        target.id = matches!(scenario, Scenario::TargetOverSolo).then_some(TARGET_ID);
        *mode = match scenario {
            Scenario::ChatEditing => InputMode::Chat(ChatBuffer::with_prefix("/abxcd")),
            Scenario::MenuHelp => InputMode::Menu(MenuStack::root()),
            _ => InputMode::World,
        };
        show_help_bar(matches!(scenario, Scenario::MenuHelp), &mut bar, &mut texts);
    }
    if phase == SETTLE_FRAMES - 1 {
        std::fs::create_dir_all(&dir.0).unwrap();
        commands
            .spawn(Screenshot::image(target_image.0.clone()))
            .observe(save_to_disk(dir.0.join(scenario.file())));
    }
}

#[test]
#[ignore = "Requires GPU access; writes HUD frames to HUD_CAPTURE_DIR"]
fn capture_reference_scenarios() {
    let dir = std::path::PathBuf::from(
        std::env::var("HUD_CAPTURE_DIR").unwrap_or_else(|_| "/tmp/kuluu-hud-capture".into()),
    );
    let state = SceneState {
        snapshot: snapshot(),
        ..default()
    };
    let party_settings = if enhanced_profile() {
        party_frame::PartyFrameSettings {
            show_target_details: true,
            layout_a: 1,
            box_chrome: true,
            ..default()
        }
    } else {
        default()
    };
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .insert_resource(UiScale(1.0))
        .insert_resource(state)
        .insert_resource(CaptureDir(dir.clone()))
        .insert_resource(InputMode::World)
        .init_resource::<Target>()
        .init_resource::<crate::lock_on::LockOn>()
        .init_resource::<crate::graphics_settings::GraphicsSettings>()
        .init_resource::<crate::nameplate_color::NameColorTable>()
        .insert_resource(party_settings)
        .init_resource::<crate::hud::chrome::ScanlineTexture>()
        .init_resource::<chat_panel::ActiveChatTab>()
        .init_resource::<chat_panel::ChatScroll>()
        .init_resource::<chat_panel::BattleScroll>()
        .init_resource::<chat_panel::DebugScroll>()
        .init_resource::<crate::hud::HudPanels>()
        .init_resource::<network_status::NetStatusVisible>()
        .init_resource::<menu::DynamicMenu>()
        .init_resource::<crate::audio::AudioMuteState>()
        .add_systems(
            Startup,
            (
                setup,
                crate::hud::spawn_bottom_left_stack,
                party_frame::spawn_party_frames,
                target_panel::spawn_target_panel,
                network_status::spawn_network_status,
                menu_help_bar::spawn_menu_help_bar,
                menu::spawn_main_menu,
            ),
        )
        .add_systems(
            Update,
            (
                drive,
                party_frame::update_party_frame_system,
                party_frame::update_party_dist_text_system,
                target_panel::update_target_panel_system,
                network_status::update_network_status,
                chat_panel::update_chat_panel,
                chat_input::update_chat_input,
                menu::update_main_menu,
                chat_panel::apply_chat_layout,
                crate::hud::chrome::apply_panel_chrome,
                panel_column::layout_panel_column_system,
            )
                .chain(),
        )
        .run();
    for scenario in Scenario::ALL {
        assert!(dir.join(scenario.file()).exists(), "{scenario:?} captured");
    }
}

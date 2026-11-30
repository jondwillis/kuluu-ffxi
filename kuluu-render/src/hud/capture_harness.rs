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
//! `HUD_CAPTURE_SCALE=F` emulates display scale factor F: the image is F
//! times larger and UiScale is F, so layout and text rasterize as on a
//! scale-F display. (An image target scale factor other than 1 renders black
//! in Bevy 0.20 here.) `HUD_CAPTURE_BG=bright|dark|R,G,B`
//! sets the scene stand-in color for readability checks.
//! `HUD_CAPTURE_MENU_PAGE=2` captures the second Commands page.
//! `HUD_CAPTURE_CONTENT=refb` matches the baseline-profile reference captures
//! (Launchtwo HP 49, target Gondebaud) for image-similarity comparison.
//! `HUD_CAPTURE_HP_PCT=N` sets the self HP percent (HP value scales from 49
//! with `HUD_CAPTURE_CONTENT=refb`, else 34).
//! `HUD_CAPTURE_PARTY=N` adds N-1 synthetic party members (long names, zero
//! and full values) to check party growth without a second account.
//! `HUD_CAPTURE_NAME=Name` sets the synthetic self name for truncation checks.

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
    chat_input, chat_panel, layout, menu, menu_help_bar, network_status, party_frame,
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

fn scale_factor() -> f32 {
    std::env::var("HUD_CAPTURE_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.0)
}

/// Scene stand-in color. The default is close to the reference street tiles.
fn background() -> [u8; 3] {
    match std::env::var("HUD_CAPTURE_BG").as_deref() {
        Ok("bright") => [235, 232, 220],
        Ok("dark") => [8, 8, 12],
        Ok(rgb) => {
            let v: Vec<u8> = rgb.split(',').filter_map(|c| c.parse().ok()).collect();
            if v.len() == 3 {
                [v[0], v[1], v[2]]
            } else {
                [110, 106, 96]
            }
        }
        Err(_) => [110, 106, 96],
    }
}

fn max_hp() -> u32 {
    if reference_content() {
        49
    } else {
        34
    }
}

fn hp_pct() -> u8 {
    std::env::var("HUD_CAPTURE_HP_PCT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
}

fn reference_content() -> bool {
    std::env::var("HUD_CAPTURE_CONTENT").as_deref() == Ok("refb")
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
    let self_name = std::env::var("HUD_CAPTURE_NAME").unwrap_or_else(|_| "Launchtwo".into());
    let mut snap = SceneSnapshot {
        char_name: Some(self_name.clone()),
        zone_id: Some(230),
        self_char_id: Some(SELF_ID),
        ..default()
    };
    snap.party = vec![PartyMember {
        id: SELF_ID,
        act_index: 1024,
        name: Some(self_name.clone()),
        hp: (max_hp() * u32::from(hp_pct()) + 50) / 100,
        mp: 0,
        tp: 0,
        hp_pct: hp_pct(),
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
            "id": SELF_ID, "act_index": 1024, "kind": "pc", "name": self_name,
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": 100,
            "bt_target_id": 0
        })),
        entity(serde_json::json!({
            "id": TARGET_ID, "act_index": 100, "kind": "npc",
            "name": if reference_content() { "Gondebaud" } else { "Blendare" },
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
    let scale = scale_factor();
    let [r, g, b] = background();
    let mut image = Image::new_fill(
        Extent3d {
            width: (width as f32 * scale) as u32,
            height: (height as f32 * scale) as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[r, g, b, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT;
    let image = images.add(image);
    commands.spawn((
        Camera2d,
        Camera {
            clear_color: ClearColorConfig::Custom(Color::srgb_u8(r, g, b)),
            ..default()
        },
        IsDefaultUiCamera,
        RenderTarget::Image(image.clone().into()),
    ));
    // apply_chat_layout reads the primary window size; no OS window is made.
    commands.spawn((
        Window {
            resolution: WindowResolution::new(
                (width as f32 * scale) as u32,
                (height as f32 * scale) as u32,
            )
            .with_scale_factor_override(1.0),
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

/// Layout rectangle in logical pixels, inclusive border box like the
/// hand-measured reference boxes: [x0, y0, x1, y1].
fn logical_rect(node: &ComputedNode, transform: &UiGlobalTransform, scale: f32) -> [f32; 4] {
    let size = node.size();
    let center = transform.translation;
    let min = (center - size / 2.0) / scale;
    let max = (center + size / 2.0) / scale - Vec2::ONE;
    [min.x, min.y, max.x, max.y]
}

/// Writes the computed layout of the compared panels and texts next to each
/// frame, so candidate geometry comes from the layout itself, not from hand
/// measurement (kuluu-next-q7y.1 measure, scripts/hud_fidelity.py).
#[allow(clippy::type_complexity)]
fn export_geometry(
    mut frame: Local<u32>,
    dir: Res<CaptureDir>,
    nodes: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
        &Node,
        Option<&party_frame::PartyFrameRoot>,
        Option<&chat_panel::ChatPanel>,
        Has<target_panel::TargetPanel>,
        Has<network_status::NetworkStatusPanel>,
        Has<menu_help_bar::MenuHelpBar>,
        Has<menu::MainMenuPane>,
    )>,
    texts: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
        &Text,
        &TextColor,
        Option<&party_frame::RefRowText>,
        Option<&party_frame::PartyTitle>,
        Has<target_panel::TargetHeader>,
        Has<target_panel::TargetTitle>,
    )>,
) {
    *frame += 1;
    let step = (*frame / SETTLE_FRAMES) as usize;
    if *frame % SETTLE_FRAMES != SETTLE_FRAMES - 1 || step >= Scenario::ALL.len() {
        return;
    }
    let scale = scale_factor();
    let (width, height) = capture_size();
    let mut panels = serde_json::Map::new();
    for (node, transform, visible, style, party, chat, target, net, help, pane) in &nodes {
        if style.display == Display::None || !visible.get() || node.size().min_element() <= 0.0 {
            continue;
        }
        let name = match (party, chat) {
            (Some(root), _) if root.party_no == 0 => "solo",
            (_, Some(panel)) if panel.kind == chat_panel::ChatKind::Social => "chat",
            _ if target => "target",
            _ if net => "network",
            _ if help => "help",
            _ if pane => "menu",
            _ => continue,
        };
        panels.insert(
            name.into(),
            serde_json::json!(logical_rect(node, transform, scale)),
        );
    }
    let mut boxes = serde_json::Map::new();
    for (node, transform, visible, text, color, role, title, header, target_title) in &texts {
        if !visible.get() || text.0.is_empty() || node.size().min_element() <= 0.0 {
            continue;
        }
        let (name, panel) = match (role, title) {
            (Some(party_frame::RefRowText::Name), _) => ("solo-name", "solo"),
            (Some(party_frame::RefRowText::Hp), _) => ("solo-hp", "solo"),
            (Some(party_frame::RefRowText::Mp), _) => ("solo-mp", "solo"),
            (Some(party_frame::RefRowText::Tp), _) => ("solo-tp", "solo"),
            (_, Some(t)) if t.party_no == 0 => ("solo-title", "solo"),
            _ if header => ("target-name", "target"),
            _ if target_title => ("target-title", "target"),
            _ => continue,
        };
        boxes.insert(
            name.into(),
            serde_json::json!({"panel": panel, "box": logical_rect(node, transform, scale),
                "foreground": color.0.to_srgba().to_u8_array()[..3]}),
        );
    }
    let capture = serde_json::json!({
        "viewport": [width, height],
        "pixel_scale": scale,
        "source": "capture_harness computed layout",
        "panels": panels,
        "texts": boxes,
    });
    let path = dir
        .0
        .join(Scenario::ALL[step].file())
        .with_extension("json");
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(path, serde_json::to_string_pretty(&capture).unwrap()).unwrap();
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
            Scenario::MenuHelp => {
                let mut stack = MenuStack::root();
                if std::env::var("HUD_CAPTURE_MENU_PAGE").as_deref() == Ok("2") {
                    stack.current_mut().unwrap().cursor = menu::root_other_page_cursor(0);
                }
                InputMode::Menu(stack)
            }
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
        .insert_resource(UiScale(scale_factor()))
        .insert_resource(state)
        .insert_resource(CaptureDir(dir.clone()))
        .insert_resource(InputMode::World)
        .init_resource::<Target>()
        .init_resource::<crate::lock_on::LockOn>()
        .init_resource::<crate::graphics_settings::GraphicsSettings>()
        .init_resource::<crate::nameplate_color::NameColorTable>()
        .init_resource::<crate::ui_font::UiFont>()
        .add_systems(Startup, crate::ui_font::load_ui_font)
        .add_systems(Update, crate::ui_font::apply_ui_font)
        .insert_resource(party_settings)
        .init_resource::<crate::hud::chrome::ScanlineTexture>()
        .init_resource::<chat_panel::ActiveChatTab>()
        .init_resource::<chat_panel::ChatScroll>()
        .init_resource::<chat_panel::BattleScroll>()
        .init_resource::<chat_panel::DebugScroll>()
        .init_resource::<crate::hud::HudPanels>()
        .init_resource::<network_status::NetStatusVisible>()
        .add_plugins(
            super::command_menu::CommandMenuPlugins.build().set(
                super::command_menu::CommandMenuModelPlugin {
                    profile: std::env::var("HUD_CAPTURE_MENU_PROFILE")
                        .unwrap_or_else(|_| "baseline".into())
                        .parse()
                        .expect("valid menu profile"),
                },
            ),
        )
        .init_resource::<crate::audio::AudioMuteState>()
        .add_plugins(layout::HudLayoutPlugin::new(Startup))
        .add_plugins(crate::hud::menu_list::MenuListPlugin)
        .add_plugins(network_status::NetworkStatusPlugin::new(Startup))
        .add_systems(
            Startup,
            (
                setup,
                crate::hud::spawn_bottom_left_stack,
                crate::hud::navigation_hud::fill_compass_clock_cluster
                    .after(crate::hud::spawn_bottom_left_stack),
                chat_panel::fill_chat_stack.after(crate::hud::spawn_bottom_left_stack),
                party_frame::spawn_party_frames,
                target_panel::spawn_target_panel,
                menu_help_bar::spawn_menu_help_bar,
                menu::spawn_main_menu,
            ),
        )
        .add_systems(
            Update,
            (
                drive,
                export_geometry,
                party_frame::update_party_frame_system,
                party_frame::update_party_dist_text_system,
                target_panel::update_target_panel_system,
                chat_panel::update_chat_panel,
                chat_input::update_chat_input,
                menu::update_main_menu,
                chat_panel::apply_chat_layout,
                crate::hud::chrome::apply_panel_chrome,
                crate::hud::style::sync_title_strokes,
            )
                .chain(),
        )
        .run();
    for scenario in Scenario::ALL {
        assert!(dir.join(scenario.file()).exists(), "{scenario:?} captured");
    }
}

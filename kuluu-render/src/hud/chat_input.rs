use bevy::prelude::*;

use crate::hud::style::{self, theme};
use crate::input_mode::InputMode;

#[derive(Component)]
pub struct ChatInputBar;

#[derive(Component)]
pub struct ChatInputText;

/// The input line is the bottom row of the chat stack, as the reference draws
/// input inside the chat frame (kuluu-next-q7y.4). Its top border overlaps the
/// chat frame's bottom border, so one rule separates log and input.
fn chat_input_bar() -> (
    ChatInputBar,
    crate::hud::chrome::PanelChrome,
    Node,
    BackgroundColor,
    BorderColor,
) {
    (
        ChatInputBar,
        crate::hud::chrome::PanelChrome::PLAIN,
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(INPUT_HEIGHT_PX),
            margin: UiRect::top(Val::Px(-(super::BOTTOM_LEFT_ROW_GAP_PX + 1.0))),
            padding: UiRect::axes(Val::Px(4.0), Val::Px(4.0)),
            border: UiRect::all(Val::Px(1.0)),
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        BackgroundColor(theme::FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
    )
}

pub const INPUT_HEIGHT_PX: f32 = 24.0;

fn spawn_input_text(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ChatInputText,
        Text::new("> _"),
        style::text_font(style::text_size::BODY),
        TextColor(theme::TEXT),
    ));
}

/// Spawns the input line as the first (bottom) child of the chat stack.
pub fn spawn_chat_input_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn(chat_input_bar()).with_children(spawn_input_text);
}

/// Standalone input line for tests that render it without the chat stack.
#[cfg(test)]
pub fn spawn_chat_input(mut commands: Commands) {
    commands
        .spawn((crate::components::InGameEntity, chat_input_bar()))
        .with_children(spawn_input_text);
}

pub fn update_chat_input(
    mode: Res<InputMode>,
    mut bar_q: Query<&mut Node, With<ChatInputBar>>,
    mut text_q: Query<&mut Text, With<ChatInputText>>,
) {
    let Ok(mut node) = bar_q.single_mut() else {
        return;
    };
    let Ok(mut text) = text_q.single_mut() else {
        return;
    };

    match &*mode {
        InputMode::Chat(buffer) => {
            node.display = Display::Flex;

            let (before, after) = buffer.text.split_at(buffer.cursor());
            let want = match buffer.channel {
                Some(channel) => format!("{}> {before}_{after}", channel.label()),
                None => format!("> {before}_{after}"),
            };
            if **text != want {
                **text = want;
            }
        }
        _ => {
            if node.display != Display::None {
                node.display = Display::None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_mode::ChatBuffer;

    #[test]
    fn explicit_channel_label_does_not_change_editable_text() {
        let mut app = App::new();
        let mut buffer = ChatBuffer::with_prefix("hello");
        buffer.channel = Some(crate::input_mode::ChatComposeChannel::Party);
        app.insert_resource(InputMode::Chat(buffer))
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let text = app
            .world_mut()
            .query_filtered::<&Text, With<ChatInputText>>()
            .single(app.world())
            .unwrap();
        assert_eq!(text.0, "Party> hello_");
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("chat editor");
        };
        assert_eq!(buffer.text, "hello");
    }

    #[test]
    fn moving_only_the_caret_updates_the_visible_input() {
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("abcd")))
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let text = app
            .world_mut()
            .query_filtered::<Entity, With<ChatInputText>>()
            .single(app.world())
            .unwrap();
        assert_eq!(app.world().get::<Text>(text).unwrap().0, "> abcd_");
        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            buffer.move_left();
            buffer.move_left();
        }
        app.update();
        assert_eq!(app.world().get::<Text>(text).unwrap().0, "> ab_cd");
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let mut bars = app
            .world_mut()
            .query_filtered::<&Node, With<ChatInputBar>>();
        assert_eq!(bars.single(app.world()).unwrap().display, Display::None);
    }

    #[test]
    fn input_row_is_the_bottom_row_of_the_chat_stack() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.init_resource::<Assets<bevy::image::Image>>();
        app.world_mut()
            .run_system_once(crate::hud::spawn_bottom_left_stack)
            .unwrap();
        let world = app.world_mut();
        let stack = world
            .query_filtered::<&Children, With<crate::hud::BottomLeftStack>>()
            .single(world)
            .unwrap();
        let first = stack[0];
        assert!(
            world.get::<ChatInputBar>(first).is_some(),
            "ColumnReverse puts the first child at the bottom"
        );
        let node = world.get::<Node>(first).unwrap();
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(
            node.margin.top,
            Val::Px(-(crate::hud::BOTTOM_LEFT_ROW_GAP_PX + 1.0)),
            "the input top border overlaps the chat frame bottom border"
        );
    }

    /// Render the real HUD without a server or desktop input driver.
    #[test]
    #[ignore = "Requires GPU access; saves caret verification images under /tmp"]
    fn capture_chat_caret_rendering() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::asset::RenderAssetUsages;
        use bevy::camera::RenderTarget;
        use bevy::render::render_resource::{
            Extent3d, TextureDimension, TextureFormat, TextureUsages,
        };
        use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot};
        use bevy::winit::WinitPlugin;
        use std::time::Duration;

        #[derive(Resource)]
        struct CaptureTarget(Handle<Image>);

        fn capture_directory() -> std::path::PathBuf {
            std::path::Path::new("/tmp/kuluu-chat-caret-render")
                .join(std::process::id().to_string())
        }

        fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let mut image = Image::new_fill(
                Extent3d {
                    width: 640,
                    height: 160,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC
                | TextureUsages::RENDER_ATTACHMENT;
            let image = images.add(image);
            commands.spawn((
                Camera2d,
                IsDefaultUiCamera,
                RenderTarget::Image(image.clone().into()),
            ));
            commands.insert_resource(CaptureTarget(image));
        }

        fn capture(
            mut commands: Commands,
            mut frame: Local<u32>,
            target: Res<CaptureTarget>,
            mut mode: ResMut<InputMode>,
            capturing: Query<(), With<Capturing>>,
            mut exit: MessageWriter<AppExit>,
        ) {
            *frame += 1;
            if let InputMode::Chat(buffer) = &mut *mode {
                match *frame {
                    60 => {
                        buffer.move_left();
                        buffer.move_left();
                    }
                    90 => buffer.insert_text("x"),
                    _ => {}
                }
            }
            let name = match *frame {
                45 => Some("end"),
                75 => Some("middle"),
                105 => Some("inserted"),
                _ => None,
            };
            if let Some(name) = name {
                let directory = capture_directory();
                std::fs::create_dir_all(&directory).unwrap();
                commands
                    .spawn(Screenshot::image(target.0.clone()))
                    .observe(save_to_disk(directory.join(format!("{name}.png"))));
            }
            if *frame >= 130 && capturing.is_empty() {
                exit.write(AppExit::Success);
            }
        }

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
            .insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/abcd")))
            .add_systems(Startup, (setup, spawn_chat_input))
            .add_systems(Update, (capture, update_chat_input).chain())
            .run();
        for name in ["end", "middle", "inserted"] {
            assert!(capture_directory().join(format!("{name}.png")).exists());
        }
    }
}

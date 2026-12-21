//! A small Yes | No window above the chat log: the wrapped question over a
//! horizontal button row. Any feature shows it by writing [`YesNoPrompt`];
//! the window hides again when the resource holds no question. The reference
//! draws its Wide Scan stop-tracking question this way, bottom left, with the
//! default choice highlighted.

use bevy::prelude::*;

use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, theme};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_ui::hud_hide::HudHideExempt;

/// Width of the window. The question wraps inside it.
const WINDOW_WIDTH_PX: f32 = 250.0;

/// The question on show and the highlighted choice (0 = Yes, 1 = No).
/// `None` hides the window. The owner of the prompt sets and clears it.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct YesNoPrompt(pub Option<(String, usize)>);

#[derive(Component)]
struct YesNoPromptRoot;

#[derive(Component)]
struct YesNoPromptQuestion;

#[derive(Component)]
struct YesNoPromptChoice(usize);

fn spawn_yes_no_prompt(mut commands: Commands) {
    let (mut node, bg, border) = chrome::menu_frame();
    node.width = style::Length::points(WINDOW_WIDTH_PX).val();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.row_gap = style::space::GUTTER.val();
    commands
        .spawn((
            InGameEntity,
            YesNoPromptRoot,
            // Like the map it asks about, the prompt is not HUD chrome.
            HudHideExempt,
            HudPlace::at(HudRegion::AboveChat),
            node,
            bg,
            border,
            ZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window.spawn((
                YesNoPromptQuestion,
                Text::new(""),
                style::text_font(13.0),
                TextColor(theme::TEXT),
            ));
            window
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceEvenly,
                    ..default()
                })
                .with_children(|row| {
                    for (index, label) in ["Yes", "No"].into_iter().enumerate() {
                        row.spawn((
                            YesNoPromptChoice(index),
                            Text::new(label),
                            style::text_font(13.0),
                            TextColor(theme::TEXT),
                        ));
                    }
                });
        });
}

fn update_yes_no_prompt(
    prompt: Res<YesNoPrompt>,
    mut root: Query<&mut Node, With<YesNoPromptRoot>>,
    mut question: Query<&mut Text, With<YesNoPromptQuestion>>,
    mut choices: Query<(&YesNoPromptChoice, &mut TextColor)>,
) {
    let want = if prompt.0.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root {
        if node.display != want {
            node.display = want;
        }
    }
    let Some((text, cursor)) = &prompt.0 else {
        return;
    };
    for mut t in &mut question {
        if t.0 != *text {
            t.0 = text.clone();
        }
    }
    for (choice, mut color) in &mut choices {
        let want = if choice.0 == *cursor {
            theme::CURSOR
        } else {
            theme::TEXT
        };
        if color.0 != want {
            color.0 = want;
        }
    }
}

/// Registers the prompt window. `schedule` spawns it; the host despawns
/// `InGameEntity` roots.
pub struct YesNoPromptPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl YesNoPromptPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for YesNoPromptPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<YesNoPrompt>()
            .add_systems(self.spawn_schedule, spawn_yes_no_prompt)
            .add_systems(Update, update_yes_no_prompt);
    }
}

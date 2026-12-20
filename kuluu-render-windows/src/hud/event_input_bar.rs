//! The event text-input bar: one line in the lower-left HUD slot above the
//! chat log, opened by an event script's text-input request. The reference
//! shows the window type's label ('Enter number:', 'Password:') with a text
//! cursor (menu `passinpu`).
//!
//! [`BaselineEventInputBarPlugin`] owns the bar and is the only plugin that
//! draws event text-entry frames in the baseline profile. Typing, Enter and
//! Escape stay with the dialog input owner; this module reads the snapshot
//! frame and the `InputMode::Dialog` line buffer and writes presentation only.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::text::LineHeight;

use crate::hud::event_query::EventDialogPresentationSet;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, theme};
use crate::hud::tinted_text::TintedText;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::input_mode::InputMode;

const TEXT_PX: f32 = style::text_size::BODY.pt();
/// The space between the prompt and the typed line.
const PROMPT_GAP: style::Length = style::text_size::BODY.times(0.5);
const CARET: &str = "_";

/// Draws the input bar for event text-entry frames.
pub struct BaselineEventInputBarPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl BaselineEventInputBarPlugin {
    /// `schedule` spawns the bar; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BaselineEventInputBarPlugin {
    fn build(&self, app: &mut App) {
        crate::hud::tinted_text::add_tinted_text(app);
        app.init_resource::<EventInputBarOpen>()
            .add_systems(self.spawn_schedule, spawn_event_input_bar)
            .add_systems(
                Update,
                update_event_input_bar
                    .in_set(EventDialogPresentationSet)
                    .before(crate::hud::chat_panel::update_chat_panel),
            );
    }
}

/// The bar's window.
#[derive(Component)]
pub struct EventInputBar;

/// Whether the bar is open. The reference hides the chat log while its input
/// bar takes the log's place, so the chat log reads this.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EventInputBarOpen(pub bool);

#[derive(Component)]
struct EventInputPrompt;

#[derive(Component)]
struct EventInputLine;

fn line_text() -> impl Bundle {
    (
        crate::hud::tinted_text::TintedText::default(),
        style::text_font(TEXT_PX),
        LineHeight::RelativeToFont(1.2),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    )
}

fn spawn_event_input_bar(mut commands: Commands) {
    let (mut node, fill, chrome) = crate::hud::chrome::menu_frame();
    node.flex_direction = FlexDirection::Row;
    node.align_items = AlignItems::Center;
    node.column_gap = PROMPT_GAP.val();
    node.min_width = Val::Percent(30.0);
    node.margin = UiRect::bottom(style::space::GUTTER.val());
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EventInputBar,
            HudPlace::at(HudRegion::AboveChat),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|bar| {
            bar.spawn((EventInputPrompt, line_text()));
            bar.spawn((EventInputLine, line_text()));
        });
}

fn update_event_input_bar(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    hud_hidden: Option<Res<HudHidden>>,
    mut open: ResMut<EventInputBarOpen>,
    mut bars: Query<&mut Node, With<EventInputBar>>,
    mut prompts: Query<&mut TintedText, (With<EventInputPrompt>, Without<EventInputLine>)>,
    mut lines: Query<&mut TintedText, (With<EventInputLine>, Without<EventInputPrompt>)>,
) {
    let Ok(mut node) = bars.single_mut() else {
        return;
    };
    let snap = &state.snapshot;
    let hidden = hud_hidden.is_some_and(|hidden| hidden.any());
    let frame = snap
        .dialog
        .as_ref()
        .filter(|dialog| snap.delivery_box.is_none() && !hidden && dialog.event_text_entry());
    let want = if frame.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
    open.set_if_neq(EventInputBarOpen(frame.is_some()));
    let (Some(frame), Ok(mut prompt), Ok(mut line)) =
        (frame, prompts.single_mut(), lines.single_mut())
    else {
        return;
    };
    let wanted_prompt = frame
        .prompt
        .as_deref()
        .map(kuluu_render_ui::ui_font::drawable_text)
        .unwrap_or_default();
    if **prompt != *wanted_prompt {
        **prompt = wanted_prompt.into_owned();
    }
    let typed = match &*mode {
        InputMode::Dialog(cursor) => cursor.entry.as_deref().unwrap_or(""),
        _ => "",
    };
    let wanted_line = format!("{typed}{CARET}");
    if **line != wanted_line {
        **line = wanted_line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::DialogCursor;
    use kuluu_snapshot::DialogState;

    fn entry_frame() -> DialogState {
        DialogState {
            npc_id: 0x1234,
            prompt: Some("Enter number:".into()),
            text_entry: true,
            ..default()
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::default())
            .add_plugins(BaselineEventInputBarPlugin::new(Startup));
        app.update();
        app
    }

    fn show(app: &mut App, dialog: Option<DialogState>, typed: Option<&str>) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor {
            entry: typed.map(str::to_owned),
            ..default()
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = dialog;
        app.update();
    }

    fn texts(app: &mut App) -> (Display, String, String) {
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<EventInputBar>>()
            .single(world)
            .unwrap()
            .display;
        let prompt = world
            .query_filtered::<&Text, With<EventInputPrompt>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        let line = world
            .query_filtered::<&Text, With<EventInputLine>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        (display, prompt, line)
    }

    #[test]
    fn an_event_text_entry_frame_opens_the_bar_with_the_typed_line() {
        let mut app = app();
        show(&mut app, Some(entry_frame()), Some("47"));
        assert_eq!(
            texts(&mut app),
            (Display::Flex, "Enter number:".into(), "47_".into())
        );
    }

    #[test]
    fn the_open_flag_follows_the_bar_for_the_chat_log() {
        let mut app = app();
        show(&mut app, Some(entry_frame()), Some("4"));
        assert_eq!(
            *app.world().resource::<EventInputBarOpen>(),
            EventInputBarOpen(true)
        );
        show(&mut app, None, None);
        assert_eq!(
            *app.world().resource::<EventInputBarOpen>(),
            EventInputBarOpen(false)
        );
    }

    #[test]
    fn clearing_the_dialog_closes_the_bar() {
        let mut app = app();
        show(&mut app, Some(entry_frame()), Some("4"));
        show(&mut app, None, None);
        assert_eq!(texts(&mut app).0, Display::None);
    }

    #[test]
    fn the_mog_house_recipient_prompt_is_not_an_event_bar() {
        let mut app = app();
        let frame = DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            ..entry_frame()
        };
        show(&mut app, Some(frame), None);
        assert_eq!(texts(&mut app).0, Display::None);
    }

    #[test]
    fn a_string_request_shows_its_prompt_and_the_typed_line() {
        let mut app = app();
        let frame = DialogState {
            prompt: Some("Password:".into()),
            text_max_len: Some(16),
            ..entry_frame()
        };
        show(&mut app, Some(frame), Some("Surveytwon"));
        assert_eq!(
            texts(&mut app),
            (Display::Flex, "Password:".into(), "Surveytwon_".into())
        );
    }
}

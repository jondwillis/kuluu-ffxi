//! Event messages while the HUD is hidden: plain text over the scene.

use crate::hud::style::pt;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;

use crate::hud::dialog::subtitle_frame;
use crate::hud::event_query::EventDialogPresentationSet;
use crate::hud::style;
use crate::hud_hide::{HudHidden, HudHideExempt};
use crate::snapshot::SceneState;

// Measured in the reference narration (720-line frame, so the pixel figures scale with viewport height) of Bastok Mines event 1
// (docs/event-mines-opening-live-observations.json): the text starts 85 px
// from the left edge, the first line's glyphs start at y 345 for two-line and
// four-line messages alike, and lines are 16 px apart.
const LEFT_PX: f32 = 85.0;
const TOP_PX: f32 = 342.0;
const LINE_PX: f32 = 16.0;
const TEXT_PX: f32 = style::text_size::BODY.pt();

/// Draws message frames as unboxed text while the HUD is hidden. Add it with
/// the baseline event presentation; without it the centred panel draws them.
pub struct BaselineEventSubtitlePlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl BaselineEventSubtitlePlugin {
    /// `schedule` spawns the text; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BaselineEventSubtitlePlugin {
    fn build(&self, app: &mut App) {
        crate::hud::tinted_text::add_tinted_text(app);
        app.add_systems(self.spawn_schedule, spawn_event_subtitle)
            .add_systems(
                Update,
                update_event_subtitle.in_set(EventDialogPresentationSet),
            );
    }
}

#[derive(Component)]
pub struct EventSubtitle;

fn spawn_event_subtitle(mut commands: Commands) {
    commands.spawn((
        crate::components::InGameEntity,
        HudHideExempt,
        EventSubtitle,
        Node {
            position_type: PositionType::Absolute,
            left: pt(LEFT_PX),
            top: pt(TOP_PX),
            display: Display::None,
            ..default()
        },
        crate::hud::tinted_text::TintedText::default(),
        style::text_font(TEXT_PX),
        bevy::text::LineHeight::Px(LINE_PX),
        TextColor(Color::WHITE),
        style::text_outline(),
    ));
}

fn update_event_subtitle(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    mut subtitle: Query<(&mut Node, &mut crate::hud::tinted_text::TintedText), With<EventSubtitle>>,
) {
    let Ok((mut node, mut text)) = subtitle.single_mut() else {
        return;
    };
    let hidden = hud_hidden.is_some_and(|hidden| hidden.any());
    let snap = &state.snapshot;
    let line = snap
        .dialog
        .as_ref()
        .filter(|dialog| snap.delivery_box.is_none() && subtitle_frame(dialog, hidden))
        .and_then(|dialog| dialog.prompt.as_deref())
        .map(crate::ui_font::drawable_text);
    let want = if line.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != want {
        node.display = want;
    }
    let line = line.unwrap_or_default();
    if **text != *line {
        **text = line.into_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::DialogState;

    fn app_with(dialog: Option<DialogState>, cutscene_hidden: bool) -> App {
        let mut app = App::new();
        app.add_plugins(BaselineEventSubtitlePlugin::new(Startup));
        let mut state = SceneState::default();
        state.snapshot.dialog = dialog;
        app.insert_resource(state).insert_resource(HudHidden {
            manual: false,
            cutscene: cutscene_hidden,
            zoning: false,
        });
        app.update();
        app
    }

    fn shown(app: &mut App) -> Option<String> {
        let (node, text) = app
            .world_mut()
            .query_filtered::<(&Node, &Text), With<EventSubtitle>>()
            .single(app.world())
            .expect("one subtitle");
        (node.display != Display::None).then(|| text.0.clone())
    }

    fn message(prompt: &str) -> DialogState {
        DialogState {
            prompt: Some(prompt.into()),
            ..crate::hud::dialog::test_dialog()
        }
    }

    /// An icon in a subtitle is its own span in the element colour, and the
    /// words keep white.
    #[test]
    fn an_element_icon_in_a_subtitle_draws_in_its_element_colour() {
        use crate::ui_font::ElementIcon;
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let mut app = app_with(Some(message(&format!("Difficulty: {fire}9"))), true);
        let world = app.world_mut();
        let root = world
            .query_filtered::<Entity, With<EventSubtitle>>()
            .single(world)
            .unwrap();
        let spans: Vec<(String, Color)> = world
            .get::<Children>(root)
            .unwrap()
            .iter()
            .map(|k| {
                (
                    world.get::<TextSpan>(k).unwrap().0.clone(),
                    world.get::<TextColor>(k).unwrap().0,
                )
            })
            .collect();
        assert_eq!(world.get::<Text>(root).unwrap().0, "Difficulty: ");
        assert_eq!(
            spans,
            vec![
                (
                    ElementIcon::Fire.cell(),
                    style::theme::element_icon(ElementIcon::Fire)
                ),
                ("9".to_string(), Color::WHITE),
            ]
        );
    }

    #[test]
    fn a_message_under_a_hidden_hud_is_drawn_as_plain_text() {
        let mut app = app_with(Some(message("Your story begins here.")), true);
        assert_eq!(shown(&mut app).as_deref(), Some("Your story begins here."));
    }

    #[test]
    fn a_message_with_the_hud_shown_is_left_to_the_chat_log() {
        let mut app = app_with(Some(message("Excuse me...")), false);
        assert_eq!(shown(&mut app), None);
    }

    #[test]
    fn a_selection_under_a_hidden_hud_is_not_a_subtitle() {
        let mut dialog = message("First time in Bastok?");
        dialog.choices = vec!["Yes.".into(), "No.".into()];
        let mut app = app_with(Some(dialog), true);
        assert_eq!(shown(&mut app), None);
    }
}

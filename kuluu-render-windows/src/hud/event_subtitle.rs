//! Event messages while the HUD is hidden: plain text over the scene.

use crate::hud::style::pt;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::text::{Font, FontSource};

use crate::hud::dialog::subtitle_frame;
use crate::hud::event_query::EventDialogPresentationSet;
use crate::hud::style;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::{HudHidden, HudHideExempt};
use kuluu_snapshot::DialogPlacement;

// Measured in the reference narration (720-line frame, so the pixel figures scale with viewport height) of Bastok Mines event 1
// (docs/event-mines-opening-live-observations.json): the text starts 85 px
// from the left edge, the first line's glyphs start at y 345 for two-line and
// four-line messages alike, and lines are 16 px apart.
const LEFT_PX: f32 = 85.0;
const TOP_PX: f32 = 342.0;
const LINE_PX: f32 = 16.0;

// The San d'Oria narration places its lines at (80, 340) with the `0x02`/`0x03`
// codes, and the reference draws them where the unplaced Bastok lines are
// (docs/event-hud-hide-triggers-paired-20261215.json, case D5). So an unplaced
// line sits at (80, 340), and the text node is inset from the placement by the
// difference.
const DEFAULT_PLACEMENT: DialogPlacement = DialogPlacement { x: 80, y: 340 };
const INSET_LEFT_PX: f32 = LEFT_PX - DEFAULT_PLACEMENT.x as f32;
const INSET_TOP_PX: f32 = TOP_PX - DEFAULT_PLACEMENT.y as f32;
const TEXT_PX: f32 = style::text_size::BODY.pt();

// The reference's fixed message box. A negative position is a percent of the
// frame at this box's centre
// (docs/event-message-position-0x67-observation-implement-084c-w259-20261225.json).
const BOX_WIDTH_PX: f32 = 352.0;
const BOX_HEIGHT_PX: f32 = 64.0;

/// The reference draws narration in a heavier cut than the body face.
const SUBTITLE_FONT: &[u8] =
    include_bytes!("../../../kuluu-render/assets/fonts/DejaVuSansMono-Bold.ttf");

#[derive(Resource, Default)]
struct SubtitleFont(Handle<Font>);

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
        app.init_resource::<SubtitleFont>()
            .add_systems(Startup, load_subtitle_font)
            .add_systems(self.spawn_schedule, spawn_event_subtitle)
            .add_systems(
                Update,
                update_event_subtitle.in_set(EventDialogPresentationSet),
            )
            .add_systems(
                PostUpdate,
                apply_subtitle_font.before(bevy::ui::UiSystems::Prepare),
            );
    }
}

#[derive(Component)]
pub struct EventSubtitle;

/// Skips apps without font assets, such as headless test apps.
fn load_subtitle_font(fonts: Option<ResMut<Assets<Font>>>, mut face: ResMut<SubtitleFont>) {
    if let Some(mut fonts) = fonts {
        face.0 = fonts.add(Font::from_bytes(SUBTITLE_FONT.to_vec()));
    }
}

/// Keeps the bold face on the subtitle and its spans after the shared HUD
/// font reset, which writes the body face into every new `TextFont`.
fn apply_subtitle_font(
    face: Res<SubtitleFont>,
    roots: Query<(Entity, Option<&Children>), With<EventSubtitle>>,
    mut fonts: Query<&mut TextFont>,
) {
    if face.0 == Handle::default() {
        return;
    }
    let source = FontSource::Handle(face.0.clone());
    for (root, children) in &roots {
        for entity in std::iter::once(root).chain(children.into_iter().flatten().copied()) {
            if let Ok(mut font) = fonts.get_mut(entity) {
                if font.font != source {
                    font.font = source.clone();
                }
            }
        }
    }
}

fn spawn_event_subtitle(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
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
    let dialog = snap
        .dialog
        .as_ref()
        .filter(|dialog| snap.delivery_box.is_none() && subtitle_frame(dialog, hidden));
    let line = dialog
        .and_then(|dialog| dialog.prompt.as_deref())
        .map(kuluu_render_ui::ui_font::drawable_text);
    let placement = dialog
        .and_then(|dialog| dialog.placement)
        .unwrap_or(DEFAULT_PLACEMENT);
    let (left, margin_left) = placed_axis(placement.x, BOX_WIDTH_PX, INSET_LEFT_PX);
    let (top, margin_top) = placed_axis(placement.y, BOX_HEIGHT_PX, INSET_TOP_PX);
    if node.left != left || node.margin.left != margin_left {
        node.left = left;
        node.margin.left = margin_left;
    }
    if node.top != top || node.margin.top != margin_top {
        node.top = top;
        node.margin.top = margin_top;
    }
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

/// The text node's offset and margin on one axis. A position of 0 or more is
/// the offset in UI points; a negative one is a percent of the frame at the
/// centre of a box of length `box_length`, which the margin steps back from.
/// Text is left aligned `inset` points into the box.
fn placed_axis(position: i16, box_length: f32, inset: f32) -> (Val, Val) {
    if position >= 0 {
        (pt(f32::from(position) + inset), pt(0.0))
    } else {
        (
            Val::Percent(-f32::from(position)),
            pt(inset - box_length / 2.0),
        )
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
            mog_house_exit: false,
            zone_load: false,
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
        use kuluu_render_ui::ui_font::ElementIcon;
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let mut app = app_with(Some(message(&format!("Difficulty: {fire}9"))), true);
        let world = app.world_mut();
        let root = world
            .query_filtered::<Entity, With<EventSubtitle>>()
            .single(world)
            .unwrap();
        let spans = crate::hud::icon_cell::drawn_runs(world, root);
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
    fn a_subtitle_and_its_spans_draw_in_the_bold_face() {
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .init_resource::<kuluu_render_ui::ui_font::UiFont>()
            .add_plugins(BaselineEventSubtitlePlugin::new(Startup))
            .add_systems(Startup, kuluu_render_ui::ui_font::load_ui_font)
            .add_systems(Update, kuluu_render_ui::ui_font::apply_ui_font);
        let mut state = SceneState::default();
        state.snapshot.dialog = Some(message(&format!("Difficulty: {fire}9")));
        app.insert_resource(state).insert_resource(HudHidden {
            manual: false,
            cutscene: true,
            zoning: false,
            mog_house_exit: false,
            zone_load: false,
        });
        for _ in 0..3 {
            app.update();
        }
        let bold = FontSource::Handle(app.world().resource::<SubtitleFont>().0.clone());
        let body = FontSource::Handle(
            app.world()
                .resource::<kuluu_render_ui::ui_font::UiFont>()
                .0
                .clone(),
        );
        assert_ne!(bold, body);
        let world = app.world_mut();
        let root = world
            .query_filtered::<Entity, With<EventSubtitle>>()
            .single(world)
            .unwrap();
        assert_eq!(world.get::<TextFont>(root).unwrap().font, bold);
        let spans: Vec<Entity> = world.get::<Children>(root).unwrap().iter().collect();
        assert!(!spans.is_empty());
        for span in spans {
            if let Some(font) = world.get::<TextFont>(span) {
                assert_eq!(font.font, bold);
            }
        }
    }

    #[test]
    fn a_message_under_a_hidden_hud_is_drawn_as_plain_text() {
        let mut app = app_with(Some(message("Your story begins here.")), true);
        assert_eq!(shown(&mut app).as_deref(), Some("Your story begins here."));
    }

    fn offsets(app: &mut App) -> (Val, Val) {
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<EventSubtitle>>()
            .single(app.world())
            .expect("one subtitle");
        (node.left, node.top)
    }

    /// An unplaced line and a line placed at the San d'Oria (80, 340) share
    /// the measured narration position; the Windurst (135, 180) moves the
    /// text by the same inset.
    #[test]
    fn a_placed_line_is_drawn_at_its_placement() {
        let mut app = app_with(Some(message("In the Gustaberg Mountains")), true);
        assert_eq!(offsets(&mut app), (pt(LEFT_PX), pt(TOP_PX)));

        let mut placed = message("The fortress city of San d'Oria");
        placed.placement = Some(DialogPlacement { x: 80, y: 340 });
        let mut app = app_with(Some(placed), true);
        assert_eq!(offsets(&mut app), (pt(LEFT_PX), pt(TOP_PX)));

        let mut placed = message("And now, a new star of hope");
        placed.placement = Some(DialogPlacement { x: 135, y: 180 });
        let mut app = app_with(Some(placed), true);
        assert_eq!(offsets(&mut app), (pt(LEFT_PX + 55.0), pt(TOP_PX - 160.0)));
    }

    /// The subtitle node's top-left in a `frame`-sized window, margins included.
    fn node_at(app: &mut App, frame: Vec2) -> Vec2 {
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<EventSubtitle>>()
            .single(app.world())
            .expect("one subtitle");
        let axis = |offset: Val, margin: Val, length: f32| {
            let offset = match offset {
                Val::Percent(percent) => length * percent / 100.0,
                other => style::points_of(other).expect("a point or percent offset"),
            };
            offset + style::points_of(margin).unwrap_or(0.0)
        };
        Vec2::new(
            axis(node.left, node.margin.left, frame.x),
            axis(node.top, node.margin.top, frame.y),
        )
    }

    /// The reference boxes of events 36 (-50,-85), 16 (-50,-50) and 367
    /// (86, 80) in a 1280x720 frame
    /// (docs/event-message-position-0x67-observation-implement-084c-w259-20261225.json).
    #[test]
    fn a_position_places_the_node_by_percent_or_points() {
        let frame = Vec2::new(1280.0, 720.0);
        for ((x, y), want) in [
            ((-50, -85), Vec2::new(469.0, 582.0)),
            ((-50, -50), Vec2::new(469.0, 330.0)),
            ((86, 80), Vec2::new(91.0, 82.0)),
        ] {
            let mut line = message("The year is 884");
            line.placement = Some(DialogPlacement { x, y });
            let mut app = app_with(Some(line), true);
            let got = node_at(&mut app, frame);
            assert!(
                got.distance(want) < 0.01,
                "({x}, {y}) drew at {got}, not {want}"
            );
        }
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

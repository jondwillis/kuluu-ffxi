//! A small Yes | No window above the chat log: the wrapped question over two
//! pill buttons. Any feature shows it by writing [`YesNoPrompt`]; the window
//! hides again when the resource holds no question. The reference draws its
//! confirm questions this way, bottom left, with the side pointer on the
//! default choice. Over the full-screen log it sits low on the left, inside
//! the log, because the log's top edge is at the top of the window.

use bevy::prelude::*;

use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_cell_art;
use crate::hud::menu_list::{self, MenuList, MenuListRow, WrappedQuestion};
use crate::hud::style::{self, space};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_ui::hud_hide::HudHideExempt;
use kuluu_render_ui::input_mode::InputMode;

/// Width of the window. The question wraps inside it.
const WINDOW_WIDTH_PX: f32 = 250.0;
/// Height above the window bottom over the full-screen log, as a share of the
/// window height.
const OVER_LOG_BOTTOM: Val = Val::Percent(26.0);

/// Above the full-screen log, which draws with a global order, and below the
/// side pointer, which hangs inside this window.
const PROMPT_Z: i32 = style::WINDOW_Z + 1;
const _: () = assert!(PROMPT_Z < menu_cell_art::POINTER_Z);

/// The question on show and the highlighted choice (0 = Yes, 1 = No).
/// `None` hides the window. The owner of the prompt sets and clears it.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct YesNoPrompt(pub Option<(String, usize)>);

/// The question whose window stands in the list column, past the status panel,
/// in place of the screen margin. The reference asks the Customization
/// questions there
/// (docs/monstrosity-species-faculties-open-points-reference-implement-084c-w162-20261224.json,
/// frames `06-prompt` and `35-removeall-prompt`). An owner names its question,
/// so another feature's question keeps its own place.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct YesNoPromptInListColumn(pub Option<String>);

#[derive(Component)]
struct YesNoPromptRoot;

fn spawn_yes_no_prompt(mut commands: Commands) {
    let (list, mut node, fill, border) = menu_list::frame();
    node.width = style::Length::points(WINDOW_WIDTH_PX).val();
    commands
        .spawn((
            InGameEntity,
            YesNoPromptRoot,
            // Like the map it asks about, the prompt is not HUD chrome.
            HudHideExempt,
            HudPlace::at(HudRegion::AboveChat),
            list,
            node,
            fill,
            border,
            WrappedQuestion,
            GlobalZIndex(PROMPT_Z),
        ))
        .with_children(|window| menu_list::spawn_slots(window, 2, |_, _| {}));
}

fn update_yes_no_prompt(
    prompt: Res<YesNoPrompt>,
    list_column: Option<Res<YesNoPromptInListColumn>>,
    mode: Option<Res<InputMode>>,
    mut root: Query<(&mut MenuList, &mut Node, &mut HudPlace), With<YesNoPromptRoot>>,
) {
    let want = prompt.0.as_ref().map(|(question, cursor)| MenuList {
        question: Some(question.clone()),
        rows: vec![MenuListRow::pill("Yes"), MenuListRow::pill("No")],
        cursor: Some(*cursor),
        focused: true,
    });
    let over_log = mode
        .as_deref()
        .and_then(InputMode::passive_cursor)
        .is_some_and(|cursor| cursor.chat_expanded);
    let (region, position, left, bottom) = if over_log {
        (
            HudRegion::Window,
            PositionType::Absolute,
            space::MARGIN.val(),
            OVER_LOG_BOTTOM,
        )
    } else {
        (
            HudRegion::AboveChat,
            PositionType::Relative,
            Val::Auto,
            Val::Auto,
        )
    };
    let asked = prompt.0.as_ref().map(|(question, _)| question);
    let in_list_column = !over_log
        && asked.is_some()
        && list_column.is_some_and(|column| column.0.as_ref() == asked);
    let indent = if in_list_column {
        space::LIST_COLUMN_INDENT.val()
    } else {
        Val::ZERO
    };
    for (mut list, mut node, mut place) in &mut root {
        place.set_if_neq(HudPlace::at(region));
        if node.margin.left != indent {
            node.margin.left = indent;
        }
        if (node.position_type, node.left, node.bottom) != (position, left, bottom) {
            node.position_type = position;
            node.left = left;
            node.bottom = bottom;
        }
        menu_list::present_with_min_width(
            &mut node,
            &mut list,
            want.clone(),
            style::Length::points(WINDOW_WIDTH_PX).val(),
        );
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
            .init_resource::<YesNoPromptInListColumn>()
            .add_systems(self.spawn_schedule, spawn_yes_no_prompt)
            .add_systems(Update, update_yes_no_prompt.before(menu_list::MenuListSet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::PassiveCursorState;

    fn root(app: &mut App) -> (HudPlace, Node, MenuList) {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(&HudPlace, &Node, &MenuList), With<YesNoPromptRoot>>();
        let (place, node, list) = q.single(world).expect("one prompt");
        (*place, node.clone(), list.clone())
    }

    #[test]
    fn only_the_named_question_stands_in_the_list_column() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .insert_resource(YesNoPrompt(Some(("Remove all?".into(), 1))))
            .insert_resource(YesNoPromptInListColumn(Some("Remove all?".into())))
            .add_systems(Startup, spawn_yes_no_prompt)
            .add_systems(Update, update_yes_no_prompt);
        app.update();
        assert_eq!(
            root(&mut app).1.margin.left,
            space::LIST_COLUMN_INDENT.val()
        );

        app.insert_resource(YesNoPrompt(Some(("Issue a warning?".into(), 1))));
        app.update();
        assert_eq!(root(&mut app).1.margin.left, Val::ZERO);
    }

    #[test]
    fn the_prompt_is_the_shared_question_box() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .insert_resource(YesNoPrompt(Some(("Remove all?".into(), 1))))
            .add_systems(Startup, spawn_yes_no_prompt)
            .add_systems(Update, update_yes_no_prompt);
        app.update();
        let mut want = Node::default();
        menu_list::shape_question_box(&mut want);
        let node = root(&mut app).1;
        assert_eq!(
            (
                node.width,
                node.min_width,
                node.min_height,
                node.align_content
            ),
            (
                want.width,
                want.min_width,
                want.min_height,
                want.align_content
            )
        );
    }

    /// The full-screen log reaches the top of the window, so a prompt that
    /// stands on it would leave the window; it moves inside the log.
    #[test]
    fn a_prompt_over_the_full_screen_log_stays_in_the_window() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .insert_resource(YesNoPrompt(Some(("Issue a warning?".into(), 1))))
            .add_systems(Startup, spawn_yes_no_prompt)
            .add_systems(Update, update_yes_no_prompt);
        app.update();
        let (place, node, list) = root(&mut app);
        assert_eq!(place.region, HudRegion::AboveChat);
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.display, Display::Flex);
        assert_eq!(list.cursor, Some(1));

        app.insert_resource(InputMode::PassiveCursor(PassiveCursorState {
            chat_expanded: true,
            ..PassiveCursorState::fresh_chat()
        }));
        app.update();
        let (place, node, _) = root(&mut app);
        assert_eq!(place.region, HudRegion::Window);
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!(node.left, space::MARGIN.val());
        assert_eq!(node.bottom, OVER_LOG_BOTTOM);

        app.insert_resource(YesNoPrompt(None));
        app.update();
        assert_eq!(root(&mut app).1.display, Display::None);
    }
}

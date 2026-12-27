use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::{
    self, AnswerLayout, MenuList, MenuListRow, MenuListSet, WrappedQuestion,
};
use crate::hud::style::{self, theme};
use bevy::prelude::*;
pub use kuluu_render_core::snapshot::is_dead;
use kuluu_render_core::snapshot::SceneState;

#[derive(Component)]
pub struct DeathPromptPanel;
#[derive(Component)]
pub struct DeathPromptClockText;
#[derive(Component)]
pub struct DeathPromptConfirmPanel;
#[derive(Component)]
struct HomePointList;

pub struct DeathPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl DeathPresentationPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for DeathPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<DeathPromptSelection>()
            .init_resource::<DeathPromptHelp>()
            .add_systems(self.spawn_schedule, spawn_death_prompt)
            .add_systems(Update, update_death_prompt_system.before(MenuListSet));
    }
}

#[derive(Resource, Debug, Default)]
pub struct DeathPromptSelection {
    observed_offer: Option<kuluu_snapshot::DeathMenuOffer>,
    accept: bool,
    confirming: bool,
    /// The cursor of the monipulator's K.O. window is on Cancel, not Retry.
    monster_cancel: bool,
}

impl DeathPromptSelection {
    /// A new or withdrawn offer starts over on its default with the
    /// confirmation shut: Raise opens on Yes, Tractor on No.
    pub fn sync(&mut self, offer: Option<kuluu_snapshot::DeathMenuOffer>) {
        if self.observed_offer != offer {
            self.observed_offer = offer;
            self.accept = offer == Some(kuluu_snapshot::DeathMenuOffer::Raise);
            self.confirming = false;
            self.monster_cancel = false;
        }
    }

    /// The offer whose answer box the last sync saw.
    pub fn offer(&self) -> Option<kuluu_snapshot::DeathMenuOffer> {
        self.observed_offer
    }

    /// Moves the cursor to Yes or No; it does not wrap.
    pub fn choose(&mut self, accept: bool) {
        self.accept = accept;
    }

    pub fn toggle(&mut self) {
        self.accept = !self.accept;
    }

    pub fn accepts_offer(&self) -> bool {
        self.accept
    }

    /// Opens "Return to Home Point?" on No.
    pub fn open_confirm(&mut self) {
        self.confirming = true;
        self.accept = false;
    }

    pub fn close_confirm(&mut self) {
        self.confirming = false;
        self.accept = false;
    }

    pub fn confirming(&self) -> bool {
        self.confirming
    }

    /// Moves the monipulator's cursor to Retry or Cancel; it does not wrap.
    pub fn choose_retry(&mut self, retry: bool) {
        self.monster_cancel = !retry;
    }

    pub fn retries(&self) -> bool {
        !self.monster_cancel
    }

    /// The row of the monipulator's K.O. window under the cursor.
    pub fn monster_row(&self) -> usize {
        usize::from(self.monster_cancel)
    }
}

/// The top bar's title and help while KO; `menu_help_bar` shows it ahead of
/// the macro bar. A Raise offer names its choice there; the bar stays up but
/// blank while the Tractor box is open and is removed while the home-point
/// confirm is open (kuluu-next-ewrr.1).
#[derive(Resource, Debug, Default, PartialEq)]
pub enum DeathPromptHelp {
    /// The player is up, so other help providers own the bar.
    #[default]
    Inactive,
    Shown(String, String),
    /// The prompt owns the bar and shows no bar at all.
    Removed,
}

impl DeathPromptHelp {
    /// The bar's title and help: this prompt's while KO, else `fallback`'s.
    pub fn bar_or_else(
        &self,
        fallback: impl FnOnce() -> Option<(String, String)>,
    ) -> Option<(String, String)> {
        match self {
            Self::Inactive => fallback(),
            Self::Shown(title, help) => Some((title.clone(), help.clone())),
            Self::Removed => None,
        }
    }
}

pub const KO_TITLE: &str = "K.O.";
const KO_HELP: &str = "Wait for someone to revive you within the time limit, or give up and return to your current home point.";
const HOME_POINT_ITEM: &str = "Back to Home Point";
const HOME_POINT_CONFIRM: &str = "Return to Home Point?";
const RAISE_TITLE: &str = "Revival";
const RAISE_QUESTION: &str = "Allow yourself\n to be revived?";
const RAISE_ACCEPT_HELP: &str = "Accept revival.";
const RAISE_DECLINE_HELP: &str = "Decline revival.";
const TRACTOR_QUESTION: &str = "Accept Tractor?";
/// The monipulator's K.O. window
/// (docs/shared-server-menus-monstrosity-paired-observations-survey-b64a-w38-20261227.json).
const MONSTER_KO_HELP: &str = "Retry in the same area?";
const MONSTER_RETRY_ITEM: &str = "Retry";
const MONSTER_CANCEL_ITEM: &str = "Cancel";
const CLOCK_LABEL: &str = "Time Left";
const MONSTER_CLOCK_LABEL: &str = "Time Limit";
/// The rows of the longer of the two K.O. windows.
const KO_ROWS: usize = 2;
const SECS_PER_MIN: u32 = 60;

fn spawn_death_prompt(mut commands: Commands) {
    let (mut node, bg, chrome) = crate::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = style::space::BELOW_TOP_ROW
        .plus(style::space::TOP_ROW)
        .plus(style::space::MARGIN)
        .val();
    node.left = style::space::MARGIN.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(menu_list::FRAME_PADDING.val());
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            DeathPromptPanel,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                DeathPromptClockText,
                Text::new(""),
                style::text_font(menu_list::LABEL_SIZE),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
            ));
            let (list, mut node, _, _) = menu_list::frame();
            node.min_width = Val::ZERO;
            node.padding = UiRect::ZERO;
            p.spawn((HomePointList, list, node))
                .with_children(|list| menu_list::spawn_slots(list, KO_ROWS, |_, _| {}));
        });
    let (list, mut node, bg, chrome) = menu_list::frame();
    shape_confirm(&mut node, false);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            DeathPromptConfirmPanel,
            // The reference stands both questions on the chat log.
            HudPlace::at(HudRegion::AboveChat),
            AnswerLayout::Horizontal,
            WrappedQuestion,
            list,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| menu_list::spawn_slots(list, 2, |_, _| {}));
}

/// The confirm box: the in-game question box, past the status panel, for the
/// side-by-side questions. The Raise box stacks its answers in a narrow box of
/// its own.
fn shape_confirm(node: &mut Node, stacked: bool) {
    if stacked {
        menu_list::shape_stacked_question_box(node);
    } else {
        menu_list::shape_column_question_box(node);
    }
}

#[derive(Default)]
pub struct DeathClockAnchor {
    server_secs: Option<u32>,
    anchor_elapsed: f64,
}

#[allow(clippy::type_complexity)]
fn update_death_prompt_system(
    time: Res<Time>,
    state: Res<SceneState>,
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
    mut anchor: Local<DeathClockAnchor>,
    mut panels: Query<
        &mut Node,
        (
            With<DeathPromptPanel>,
            Without<HomePointList>,
            Without<DeathPromptConfirmPanel>,
        ),
    >,
    mut lists: ParamSet<(
        Query<(&mut Node, &mut MenuList), (With<HomePointList>, Without<DeathPromptConfirmPanel>)>,
        Query<
            (&mut Node, &mut MenuList, &mut AnswerLayout),
            (With<DeathPromptConfirmPanel>, Without<HomePointList>),
        >,
    )>,
    mut clocks: Query<&mut Text, With<DeathPromptClockText>>,
) {
    let snap = &state.snapshot;
    let knocked_out = is_dead(&state);
    let now = time.elapsed_secs_f64();
    // The countdown runs from the server's value while the window is held back.
    let server = snap.death_homepoint_secs;
    if anchor.server_secs != server {
        anchor.server_secs = server;
        anchor.anchor_elapsed = now;
    }
    let remaining = anchor.server_secs.map(|secs| {
        let ticked = (now - anchor.anchor_elapsed).max(0.0) as u32;
        secs.saturating_sub(ticked)
    });
    // The reference closes the K.O. window when its countdown ends, before the server moves the
    // player to the home point (kuluu-next-ewrr.3, two-client trial).
    let dead = knocked_out && remaining != Some(0);
    let offer = dead.then_some(snap.death_menu_offer).flatten();
    selection.sync(offer);
    if !dead && selection.confirming() {
        selection.close_confirm();
    }
    if !dead {
        selection.choose_retry(true);
    }
    let monster = dead && offer.is_none() && snap.is_monipulator();
    let boxed = dead && (offer.is_some() || selection.confirming());
    if let Ok(mut panel) = panels.single_mut() {
        let display = if dead { Display::Flex } else { Display::None };
        if panel.display != display {
            panel.display = display;
        }
    }
    if let Ok((mut node, mut list)) = lists.p0().single_mut() {
        menu_list::present(
            &mut node,
            &mut list,
            dead.then(|| {
                let (rows, cursor) = if monster {
                    (
                        vec![
                            MenuListRow::pill(MONSTER_RETRY_ITEM),
                            MenuListRow::pill(MONSTER_CANCEL_ITEM),
                        ],
                        selection.monster_row(),
                    )
                } else {
                    (vec![MenuListRow::new(HOME_POINT_ITEM)], 0)
                };
                MenuList {
                    rows,
                    cursor: Some(cursor),
                    focused: !boxed,
                    ..default()
                }
            }),
        );
    }
    let accept = selection.accepts_offer();
    if let Ok((mut node, mut list, mut layout)) = lists.p1().single_mut() {
        let want_layout = if offer == Some(kuluu_snapshot::DeathMenuOffer::Raise) {
            AnswerLayout::Stacked
        } else {
            AnswerLayout::Horizontal
        };
        if *layout != want_layout {
            *layout = want_layout;
        }
        let stacked = *layout == AnswerLayout::Stacked;
        let width = if stacked {
            menu_list::STACKED_QUESTION_BOX_WIDTH.val()
        } else {
            menu_list::QUESTION_BOX_WIDTH.val()
        };
        menu_list::present_with_min_width(
            &mut node,
            &mut list,
            boxed.then(|| MenuList {
                question: Some(confirm_question(offer).into()),
                rows: vec![MenuListRow::pill("Yes"), MenuListRow::pill("No")],
                cursor: Some(usize::from(!accept)),
                focused: true,
            }),
            width,
        );
        let mut shaped = node.clone();
        shape_confirm(&mut shaped, stacked);
        node.set_if_neq(shaped);
    }
    let want_help = match (dead, boxed, offer) {
        (false, _, _) => DeathPromptHelp::Inactive,
        (true, true, None) => DeathPromptHelp::Removed,
        (true, true, Some(kuluu_snapshot::DeathMenuOffer::Raise)) => DeathPromptHelp::Shown(
            RAISE_TITLE.to_string(),
            if accept {
                RAISE_ACCEPT_HELP
            } else {
                RAISE_DECLINE_HELP
            }
            .to_string(),
        ),
        (true, true, _) => DeathPromptHelp::Shown(String::new(), String::new()),
        (true, false, _) => DeathPromptHelp::Shown(
            KO_TITLE.to_string(),
            if monster { MONSTER_KO_HELP } else { KO_HELP }.to_string(),
        ),
    };
    if *help != want_help {
        *help = want_help;
    }
    let clock_label = if monster {
        MONSTER_CLOCK_LABEL
    } else {
        CLOCK_LABEL
    };
    let clock = remaining
        .map(|secs| format!("{clock_label}: {}", format_mmss(secs)))
        .unwrap_or_default();
    if let Ok(mut text) = clocks.single_mut() {
        if text.0 != clock {
            text.0 = clock;
        }
    }
}

fn format_mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / SECS_PER_MIN, secs % SECS_PER_MIN)
}
fn confirm_question(offer: Option<kuluu_snapshot::DeathMenuOffer>) -> &'static str {
    match offer {
        None => HOME_POINT_CONFIRM,
        Some(kuluu_snapshot::DeathMenuOffer::Raise) => RAISE_QUESTION,
        Some(kuluu_snapshot::DeathMenuOffer::Tractor) => TRACTOR_QUESTION,
    }
}

pub fn drain_death_prompt_selection(
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
) {
    *selection = DeathPromptSelection::default();
    *help = DeathPromptHelp::Inactive;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_list::WrappedQuestion;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_snapshot::{DeathMenuOffer, PartyMember};

    fn dead_member() -> PartyMember {
        PartyMember {
            id: 7,
            act_index: 1,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        }
    }

    #[test]
    fn prompt_preserves_focus_and_offer_layout_across_lifecycle() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![dead_member()];
        state.snapshot.death_homepoint_secs = Some(3595);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();
        let home = world
            .query_filtered::<&MenuList, With<HomePointList>>()
            .single(&world)
            .unwrap();
        assert!(home.focused);
        assert_eq!(home.rows[0].label, HOME_POINT_ITEM);
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Shown(KO_TITLE.to_string(), KO_HELP.to_string())
        );
        assert_eq!(
            world
                .query_filtered::<&Text, With<DeathPromptClockText>>()
                .single(&world)
                .unwrap()
                .0,
            "Time Left: 59:55"
        );

        world.resource_mut::<DeathPromptSelection>().open_confirm();
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(
            !world
                .query_filtered::<&MenuList, With<HomePointList>>()
                .single(&world)
                .unwrap()
                .focused
        );
        let (list, layout) = world
            .query_filtered::<(&MenuList, &AnswerLayout), With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap();
        assert_eq!(list.cursor, Some(1));
        assert!(*layout == AnswerLayout::Horizontal);
        assert_eq!(list.question.as_deref(), Some(HOME_POINT_CONFIRM));
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Removed
        );

        world.resource_mut::<SceneState>().snapshot.death_menu_offer = Some(DeathMenuOffer::Raise);
        world.run_system_once(update_death_prompt_system).unwrap();
        let (list, layout) = world
            .query_filtered::<(&MenuList, &AnswerLayout), With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap();
        assert_eq!(list.cursor, Some(0));
        assert!(*layout == AnswerLayout::Stacked);
        assert_eq!(list.question.as_deref(), Some(RAISE_QUESTION));
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Shown(RAISE_TITLE.to_string(), RAISE_ACCEPT_HELP.to_string())
        );

        world.resource_mut::<SceneState>().snapshot.death_menu_offer =
            Some(DeathMenuOffer::Tractor);
        world.run_system_once(update_death_prompt_system).unwrap();
        let (list, layout) = world
            .query_filtered::<(&MenuList, &AnswerLayout), With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap();
        assert_eq!(list.cursor, Some(1));
        assert!(*layout == AnswerLayout::Horizontal);
        world.resource_mut::<SceneState>().snapshot.party[0].hp_pct = 100;
        world.run_system_once(update_death_prompt_system).unwrap();
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Inactive
        );
        assert!(world
            .query_filtered::<&MenuList, With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap()
            .rows
            .is_empty());

        world.resource_mut::<SceneState>().snapshot.party[0].hp_pct = 0;
        world
            .resource_mut::<SceneState>()
            .snapshot
            .death_homepoint_secs = Some(0);
        world.run_system_once(update_death_prompt_system).unwrap();
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Inactive
        );
        assert!(world
            .query_filtered::<&MenuList, With<HomePointList>>()
            .single(&world)
            .unwrap()
            .rows
            .is_empty());
    }

    fn knocked_out_world(main_job: u8) -> World {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![dead_member()];
        state.snapshot.death_homepoint_secs = Some(3595);
        state.snapshot.main_job = main_job;
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();
        world
    }

    fn ko_window(world: &mut World) -> (Vec<String>, Option<usize>, String) {
        let list = world
            .query_filtered::<&MenuList, With<HomePointList>>()
            .single(world)
            .unwrap();
        let rows = list.rows.iter().map(|row| row.label.to_string()).collect();
        let cursor = list.cursor;
        let clock = world
            .query_filtered::<&Text, With<DeathPromptClockText>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        (rows, cursor, clock)
    }

    #[test]
    fn a_monipulators_ko_window_offers_retry_and_cancel() {
        let mut world = knocked_out_world(kuluu_snapshot::MONSTROSITY_JOB);
        let (rows, cursor, clock) = ko_window(&mut world);
        assert_eq!(rows, [MONSTER_RETRY_ITEM, MONSTER_CANCEL_ITEM]);
        assert_eq!(cursor, Some(0));
        assert_eq!(clock, "Time Limit: 59:55");
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Shown(KO_TITLE.to_string(), MONSTER_KO_HELP.to_string())
        );

        world
            .resource_mut::<DeathPromptSelection>()
            .choose_retry(false);
        world.run_system_once(update_death_prompt_system).unwrap();
        assert_eq!(ko_window(&mut world).1, Some(1));

        world.resource_mut::<SceneState>().snapshot.party[0].hp_pct = 100;
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(world.resource::<DeathPromptSelection>().retries());
    }

    #[test]
    fn a_job_form_ko_window_is_the_home_point_one() {
        let mut world = knocked_out_world(1);
        let (rows, cursor, clock) = ko_window(&mut world);
        assert_eq!(rows, [HOME_POINT_ITEM]);
        assert_eq!(cursor, Some(0));
        assert_eq!(clock, "Time Left: 59:55");
        assert_eq!(
            *world.resource::<DeathPromptHelp>(),
            DeathPromptHelp::Shown(KO_TITLE.to_string(), KO_HELP.to_string())
        );
    }

    /// The reference draws this question in its in-game question box, with
    /// pill answers.
    #[test]
    fn the_home_point_question_is_the_shared_question_box() {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![dead_member()];
        state.snapshot.death_homepoint_secs = Some(3595);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.resource_mut::<DeathPromptSelection>().open_confirm();
        for offer in [None, Some(DeathMenuOffer::Tractor)] {
            world.resource_mut::<SceneState>().snapshot.death_menu_offer = offer;
            if offer.is_some() {
                world.run_system_once(update_death_prompt_system).unwrap();
                world.resource_mut::<DeathPromptSelection>().open_confirm();
            }
            world.run_system_once(update_death_prompt_system).unwrap();
            let (list, node) = world
                .query_filtered::<(&MenuList, &Node), (With<DeathPromptConfirmPanel>, With<WrappedQuestion>)>()
                .single(&world)
                .unwrap();
            assert!(list.rows.iter().all(|row| row.pill), "{offer:?}");
            assert_eq!(list.cursor, Some(1), "{offer:?}");
            let mut want = Node::default();
            menu_list::shape_question_box(&mut want);
            assert_eq!(
                (
                    node.width,
                    node.min_width,
                    node.min_height,
                    node.align_content,
                    node.margin.left,
                ),
                (
                    want.width,
                    want.min_width,
                    want.min_height,
                    want.align_content,
                    style::space::LIST_COLUMN_INDENT.val(),
                ),
                "{offer:?}"
            );
        }

        // The Raise box stacks its pills in a narrow box of its own.
        world.resource_mut::<SceneState>().snapshot.death_menu_offer = Some(DeathMenuOffer::Raise);
        world.run_system_once(update_death_prompt_system).unwrap();
        let (list, node) = world
            .query_filtered::<(&MenuList, &Node), With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap();
        assert!(list.rows.iter().all(|row| row.pill));
        assert_eq!(node.align_content, Node::default().align_content);
        assert_eq!(node.margin.left, Val::ZERO);
    }

    /// The reference Raise box is 112 by 64 at 1280x720, its question lines 94
    /// and 98 wide over two stacked pills with the cursor on Yes.
    #[test]
    fn the_raise_question_stacks_its_pills_in_the_reference_box() {
        use kuluu_render_ui::ui_font::list_text_width_px;

        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![dead_member()];
        state.snapshot.death_homepoint_secs = Some(3595);
        state.snapshot.death_menu_offer = Some(DeathMenuOffer::Raise);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();
        let (list, node) = world
            .query_filtered::<(&MenuList, &Node), With<DeathPromptConfirmPanel>>()
            .single(&world)
            .unwrap();
        assert_eq!(list.cursor, Some(0));
        assert!(list.rows.iter().all(|row| row.pill));
        assert_eq!(node.width, style::Length::points(112.0).val());
        assert_eq!(node.min_width, style::Length::points(112.0).val());
        assert_eq!(node.min_height, style::Length::points(64.0).val());

        for (line, reference) in RAISE_QUESTION.lines().zip([94.0, 98.0]) {
            let line = line.trim_start();
            let width = list_text_width_px(line, style::text_size::LIST.pt())
                + style::text_size::NARROW_TRACKING_PX * line.chars().count() as f32;
            assert!(
                (0.9..=1.1).contains(&(width / reference)),
                "{line}: {width}"
            );
        }
    }

    #[test]
    fn the_prompt_keeps_other_help_off_the_bar_while_it_owns_it() {
        let other = || Some(("Objective".to_string(), "Defeat ten.".to_string()));
        assert_eq!(DeathPromptHelp::Inactive.bar_or_else(other), other());
        assert_eq!(DeathPromptHelp::Removed.bar_or_else(other), None);
        assert_eq!(
            DeathPromptHelp::Shown(String::new(), String::new()).bar_or_else(other),
            Some((String::new(), String::new()))
        );
    }
}

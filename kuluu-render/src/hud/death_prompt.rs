//! The KO prompt as the reference draws it (kuluu-next-ehv,
//! artifacts/kuluu-7m8-28-20261101): the top bar reads "K.O." with its help
//! line, a small window holds the Time Left clock and "Back to Home Point",
//! and choosing it asks "Return to Home Point?" with No selected.

use bevy::prelude::*;

use crate::hud::style::{self, theme};
use crate::snapshot::resolve_self;
use crate::snapshot::SceneState;

/// The K.O. window under the top bar.
#[derive(Component)]
pub struct DeathPromptPanel;

#[derive(Component)]
pub struct DeathPromptClockText;

#[derive(Component)]
pub struct DeathPromptHomePointText;

/// The lower-left Yes/No box: the home-point confirmation, or a Raise or
/// Tractor offer.
#[derive(Component)]
pub struct DeathPromptConfirmPanel;

#[derive(Component)]
pub struct DeathPromptConfirmText;

#[derive(Component)]
pub struct DeathPromptChoiceText(pub bool);

#[derive(Resource, Debug, Default)]
pub struct DeathPromptSelection {
    observed_offer: Option<kuluu_snapshot::DeathMenuOffer>,
    accept: bool,
    confirming: bool,
}

impl DeathPromptSelection {
    /// A new or withdrawn offer starts over on No with the confirmation shut.
    pub fn sync(&mut self, offer: Option<kuluu_snapshot::DeathMenuOffer>) {
        if self.observed_offer != offer {
            self.observed_offer = offer;
            self.accept = false;
            self.confirming = false;
        }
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
}

/// The top bar's title and help while KO; `menu_help_bar` shows it ahead of
/// the macro bar. The bar stays up but blank while a Yes/No box is open.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct DeathPromptHelp(pub Option<(String, String)>);

const KO_TITLE: &str = "K.O.";
const KO_HELP: &str =
    "Wait for someone to revive you within the time limit, or give up and return to your current home point.";
const HOME_POINT_ITEM: &str = "Back to Home Point";
const HOME_POINT_CONFIRM: &str = "Return to Home Point?";

// Window placement in reference pixels (r00: K.O. window; r01: confirm box).
const PANEL_TOP_PX: f32 = 95.0;
const CONFIRM_LEFT_PX: f32 = 130.0;
const CONFIRM_BOTTOM_PCT: f32 = 19.0;
const CONFIRM_MIN_WIDTH_PX: f32 = 250.0;

const SECS_PER_MIN: u32 = 60;

pub fn spawn_death_prompt(mut commands: Commands) {
    let (mut node, bg, chrome) = crate::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = Val::Px(PANEL_TOP_PX);
    node.left = Val::Px(style::HUD_MARGIN_PX);
    node.flex_direction = FlexDirection::Column;
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            DeathPromptPanel,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                DeathPromptClockText,
                Text::new(String::new()),
                style::text_font(12.0),
                TextColor(theme::TEXT),
            ));
            p.spawn((
                DeathPromptHomePointText,
                Text::new(String::new()),
                style::text_font(13.0),
                TextColor(theme::CURSOR),
            ));
        });

    let (mut node, bg, chrome) = crate::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = Val::Px(CONFIRM_LEFT_PX);
    node.bottom = Val::Percent(CONFIRM_BOTTOM_PCT);
    node.min_width = Val::Px(CONFIRM_MIN_WIDTH_PX);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::Px(6.0);
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            DeathPromptConfirmPanel,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                DeathPromptConfirmText,
                Text::new(String::new()),
                style::text_font(14.0),
                TextColor(theme::TEXT),
            ));
            p.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(24.0),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|row| {
                for yes in [true, false] {
                    row.spawn((
                        DeathPromptChoiceText(yes),
                        Text::new(String::new()),
                        style::text_font(14.0),
                        TextColor(theme::TEXT),
                    ));
                }
            });
        });
}

/// The server sends the homepoint timer only on status changes, so the clock
/// counts down locally from the last value.
#[derive(Default)]
pub struct DeathClockAnchor {
    server_secs: Option<u32>,
    anchor_elapsed: f64,
}

#[allow(clippy::type_complexity)]
pub fn update_death_prompt_system(
    time: Res<Time>,
    state: Res<SceneState>,
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
    mut anchor: Local<DeathClockAnchor>,
    mut panel_q: Query<&mut Node, (With<DeathPromptPanel>, Without<DeathPromptConfirmPanel>)>,
    mut confirm_q: Query<&mut Node, (With<DeathPromptConfirmPanel>, Without<DeathPromptPanel>)>,
    mut texts: ParamSet<(
        Query<&mut Text, With<DeathPromptClockText>>,
        Query<&mut Text, With<DeathPromptHomePointText>>,
        Query<&mut Text, With<DeathPromptConfirmText>>,
        Query<(&mut Text, &mut TextColor, &DeathPromptChoiceText)>,
    )>,
) {
    let snap = &state.snapshot;
    let dead = is_dead(&state);
    let offer = dead.then_some(snap.death_menu_offer).flatten();
    selection.sync(offer);
    // A revive or home-point zone-in ends the KO; the next one starts closed.
    if !dead && selection.confirming() {
        selection.close_confirm();
    }
    let boxed = dead && (offer.is_some() || selection.confirming());

    set_display(panel_q.single_mut().ok(), dead);
    set_display(confirm_q.single_mut().ok(), boxed);

    let want_help = dead.then(|| {
        if boxed {
            (String::new(), String::new())
        } else {
            (KO_TITLE.to_string(), KO_HELP.to_string())
        }
    });
    if help.0 != want_help {
        help.0 = want_help;
    }

    let now = time.elapsed_secs_f64();
    let server = dead.then_some(snap.death_homepoint_secs).flatten();
    if anchor.server_secs != server {
        anchor.server_secs = server;
        anchor.anchor_elapsed = now;
    }
    let clock = match anchor.server_secs {
        Some(secs) => {
            let ticked = (now - anchor.anchor_elapsed).max(0.0) as u32;
            format!("Time Left: {}", format_mmss(secs.saturating_sub(ticked)))
        }
        None => String::new(),
    };
    set_text(texts.p0().single_mut().ok(), &clock);
    set_text(
        texts.p1().single_mut().ok(),
        &format!("{}{HOME_POINT_ITEM}", style::cursor_prefix(!boxed)),
    );
    set_text(texts.p2().single_mut().ok(), confirm_question(offer));
    let accept = selection.accepts_offer();
    for (mut text, mut color, choice) in &mut texts.p3() {
        let is_cursor = choice.0 == accept;
        let label = format!(
            "{}{}",
            style::cursor_prefix(is_cursor),
            if choice.0 { "Yes" } else { "No" }
        );
        if **text != label {
            **text = label;
        }
        let want = if is_cursor {
            theme::CURSOR
        } else {
            theme::TEXT
        };
        if color.0 != want {
            color.0 = want;
        }
    }
}

fn set_display(node: Option<Mut<Node>>, shown: bool) {
    let want = if shown { Display::Flex } else { Display::None };
    if let Some(mut node) = node {
        if node.display != want {
            node.display = want;
        }
    }
}

fn set_text(text: Option<Mut<Text>>, label: &str) {
    if let Some(mut text) = text {
        if text.0 != label {
            text.0 = label.to_string();
        }
    }
}

fn format_mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / SECS_PER_MIN, secs % SECS_PER_MIN)
}

/// Raise and Tractor offer texts are unobserved in the reference.
fn confirm_question(offer: Option<kuluu_snapshot::DeathMenuOffer>) -> &'static str {
    match offer {
        None => HOME_POINT_CONFIRM,
        Some(kuluu_snapshot::DeathMenuOffer::Raise) => "Accept Raise or Reraise?",
        Some(kuluu_snapshot::DeathMenuOffer::Tractor) => "Accept Tractor?",
    }
}

pub fn drain_death_prompt_selection(
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
) {
    *selection = DeathPromptSelection::default();
    help.0 = None;
}

pub fn is_dead(state: &SceneState) -> bool {
    let snap = &state.snapshot;
    resolve_self(&snap.party, snap.self_char_id)
        .map(|m| m.hp_pct == 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::PartyMember;

    fn member(id: u32, hp_pct: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: 1,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            in_mog_house: false,
            party_no: 0,
        }
    }

    #[test]
    fn is_dead_true_when_self_party_row_at_zero() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 0)];
        assert!(is_dead(&state));
    }

    #[test]
    fn is_dead_false_when_self_alive() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 50)];
        assert!(!is_dead(&state));
    }

    #[test]
    fn is_dead_false_when_party_empty() {
        let state = SceneState::default();
        assert!(!is_dead(&state));
    }

    #[test]
    fn is_dead_falls_back_to_first_member_when_self_id_unknown() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = None;
        state.snapshot.party = vec![member(99, 0)];
        assert!(is_dead(&state));
    }

    #[test]
    fn offers_and_the_home_point_ask_their_own_question() {
        use kuluu_snapshot::DeathMenuOffer;

        assert_eq!(confirm_question(None), "Return to Home Point?");
        assert_eq!(
            confirm_question(Some(DeathMenuOffer::Raise)),
            "Accept Raise or Reraise?"
        );
        assert_eq!(
            confirm_question(Some(DeathMenuOffer::Tractor)),
            "Accept Tractor?"
        );
    }

    #[test]
    fn mmss_zero_pads_the_seconds_field() {
        assert_eq!(format_mmss(0), "0:00");
        assert_eq!(format_mmss(9), "0:09");
        assert_eq!(format_mmss(3595), "59:55");
    }

    #[test]
    fn the_confirmation_opens_on_no_and_an_offer_closes_it() {
        use kuluu_snapshot::DeathMenuOffer;

        let mut selection = DeathPromptSelection::default();
        selection.open_confirm();
        assert!(selection.confirming());
        assert!(!selection.accepts_offer());
        selection.toggle();
        assert!(selection.accepts_offer());
        selection.sync(Some(DeathMenuOffer::Raise));
        assert!(!selection.confirming());
        assert!(!selection.accepts_offer());
    }

    /// KO in world input: the K.O. help and clock show; opening the
    /// confirmation blanks the bar and shows the Yes/No box.
    #[test]
    fn the_prompt_follows_the_ko_and_the_confirmation() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 0)];
        state.snapshot.death_homepoint_secs = Some(3595);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();

        let help = &world.resource::<DeathPromptHelp>().0;
        assert_eq!(help.as_ref().map(|h| h.0.as_str()), Some("K.O."));
        let clock = world
            .query_filtered::<&Text, With<DeathPromptClockText>>()
            .single(&world)
            .unwrap();
        assert_eq!(clock.0, "Time Left: 59:55");
        let confirm_shown = |world: &mut World| {
            world
                .query_filtered::<&Node, With<DeathPromptConfirmPanel>>()
                .single(world)
                .unwrap()
                .display
                == Display::Flex
        };
        assert!(!confirm_shown(&mut world));

        world.resource_mut::<DeathPromptSelection>().open_confirm();
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(confirm_shown(&mut world));
        assert_eq!(
            world.resource::<DeathPromptHelp>().0,
            Some((String::new(), String::new()))
        );

        world.resource_mut::<SceneState>().snapshot.party = vec![member(7, 100)];
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(!world.resource::<DeathPromptSelection>().confirming());
        assert_eq!(world.resource::<DeathPromptHelp>().0, None);
    }

    #[test]
    fn selection_resets_to_no_when_the_server_offer_changes() {
        use kuluu_snapshot::DeathMenuOffer;

        let mut selection = DeathPromptSelection::default();
        selection.sync(Some(DeathMenuOffer::Raise));
        assert!(!selection.accepts_offer());
        selection.toggle();
        assert!(selection.accepts_offer());

        selection.sync(Some(DeathMenuOffer::Raise));
        assert!(selection.accepts_offer());
        selection.sync(Some(DeathMenuOffer::Tractor));
        assert!(!selection.accepts_offer());
    }
}

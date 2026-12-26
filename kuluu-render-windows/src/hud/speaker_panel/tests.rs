use super::*;
use crate::hud::chat_log_settings::{row_hide_secs, LogWindowSettings};
use crate::hud::chat_panel::ChatKind;
use crate::hud::config_page::STATE_CHIME;
use kuluu_render_ui::input_mode::PassiveCursorState;

fn say(text: &str) -> ChatLine {
    ChatLine {
        channel: ChatChannel::Say,
        sender: "Sender".into(),
        text: text.into(),
        server_ts: 0,
        local_seq: 0,
        spans: vec![],
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    }
}

const LIFETIME: f32 = 30.0;

fn texts(log: &SpeakerLog) -> Vec<&str> {
    log.rows().map(|l| l.text.as_str()).collect()
}

fn flood(log: &mut SpeakerLog, lines: usize, now: f32) {
    for i in 0..lines {
        log.arrive(&say(&format!("filler{i}")), false, now, LIFETIME);
    }
}

#[test]
fn pinned_speaker_rows_take_the_proportional_list_face() {
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(spawn_frame);
    });
    app.update();
    let mut rows = app
        .world_mut()
        .query_filtered::<Has<crate::hud::typography::ProportionalFace>, With<SpeakerRowBody>>();
    let faces: Vec<bool> = rows.iter(app.world()).collect();
    assert!(!faces.is_empty() && faces.iter().all(|face| *face));
}

#[test]
fn a_held_line_in_the_log_does_not_promote() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("held"), true, 0.0, LIFETIME);
    flood(&mut log, 9, 1.0);
    log.tick(1.0, 10);
    assert!(!log.is_live());
}

#[test]
fn a_held_line_promotes_when_it_scrolls_out_of_a_full_log() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("held"), true, 0.0, LIFETIME);
    flood(&mut log, 10, 1.0);
    log.tick(1.0, 10);
    assert_eq!(texts(&log), ["held"]);
}

#[test]
fn a_line_that_is_not_held_never_promotes() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("plain"), false, 0.0, LIFETIME);
    flood(&mut log, 30, 1.0);
    log.tick(1.0, 10);
    assert!(!log.is_live());
}

#[test]
fn a_line_promotes_once() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("held"), true, 0.0, LIFETIME);
    flood(&mut log, 12, 1.0);
    log.tick(1.0, 10);
    log.tick(2.0, 10);
    assert_eq!(texts(&log), ["held"]);
}

#[test]
fn the_panel_takes_rows_from_the_log() {
    // With one pinned row the log shows 9 rows, so the next held line scrolls
    // out one line sooner.
    let mut log = SpeakerLog::default();
    log.arrive(&say("first"), true, 0.0, LIFETIME);
    flood(&mut log, 10, 0.5);
    log.tick(0.5, 10);
    log.arrive(&say("second"), true, 1.0, LIFETIME);
    flood(&mut log, 8, 1.5);
    log.tick(1.5, 10);
    assert_eq!(texts(&log), ["first"]);
    flood(&mut log, 1, 2.0);
    log.tick(2.0, 10);
    assert_eq!(texts(&log), ["first", "second"]);
}

#[test]
fn the_panel_keeps_four_rows_and_drops_the_oldest() {
    let mut log = SpeakerLog::default();
    for i in 0..6 {
        log.arrive(&say(&format!("held{i}")), true, 0.0, LIFETIME);
    }
    flood(&mut log, 20, 1.0);
    log.tick(1.0, 10);
    assert_eq!(texts(&log), ["held2", "held3", "held4", "held5"]);
}

#[test]
fn a_line_expires_after_its_lifetime_whether_pending_or_pinned() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("pinned"), true, 0.0, 10.0);
    flood(&mut log, 10, 1.0);
    log.tick(1.0, 10);
    assert!(log.is_live());
    log.tick(10.5, 10);
    assert!(!log.is_live());

    log.arrive(&say("late"), true, 20.0, 5.0);
    flood(&mut log, 10, 26.0);
    log.tick(26.0, 10);
    assert!(!log.is_live(), "a line that outlived its time never pins");
}

#[test]
fn the_lifetime_follows_resize_time_between_the_floor_and_the_maximum() {
    let secs = |resize_level| {
        LogWindowSettings {
            resize_level,
            ..LogWindowSettings::default()
        }
        .secs_per_row()
    };
    assert!((3.0..4.0).contains(&secs(0)), "minimum is about 3-4 s");
    assert!((30.0..37.0).contains(&secs(27)), "maximum is about 30-37 s");
    assert_eq!(secs(10), row_hide_secs(10));
}

#[test]
fn clear_drops_pinned_and_pending_lines() {
    let mut log = SpeakerLog::default();
    log.arrive(&say("pinned"), true, 0.0, LIFETIME);
    flood(&mut log, 10, 1.0);
    log.tick(1.0, 10);
    log.arrive(&say("pending"), true, 2.0, LIFETIME);
    log.clear();
    flood(&mut log, 12, 3.0);
    log.tick(3.0, 10);
    assert!(!log.is_live());
}

#[test]
fn hold_follows_the_chat_filter_rows() {
    let mut values = ConfigFieldValues::default();
    let fresh = SpeakerHolds::from_values(&values);
    assert_eq!(
        fresh,
        SpeakerHolds::default(),
        "a fresh character holds nothing"
    );
    values.set(ConfigKey::new("chat_filter_tell"), STATE_HOLD | STATE_CHIME);
    assert!(SpeakerHolds::from_values(&values).holds(ChatChannel::Tell));
    values.set(ConfigKey::new("chat_filter_tell"), 0);
    assert!(!SpeakerHolds::from_values(&values).holds(ChatChannel::Tell));
    values.set(ConfigKey::new("chat_filter_tell"), STATE_HOLD);
    values.set(ConfigKey::new("chat_filter_say"), 1);
    let holds = SpeakerHolds::from_values(&values);
    assert!(holds.holds(ChatChannel::Tell));
    assert!(!holds.holds(ChatChannel::Say), "ON is not Hold");
    assert!(!holds.holds(ChatChannel::Yell), "Yell has no Hold state");
}

fn app_with_panel() -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<SceneState>()
        .init_resource::<InputMode>()
        .init_resource::<ActiveChatTab>()
        .init_resource::<SpeakerHolds>()
        .init_resource::<GraphicsSettings>()
        .add_systems(Update, update_speaker_panel);
    let panel = app
        .world_mut()
        .spawn((
            ChatPanel {
                kind: ChatKind::Social,
            },
            SpeakerPanel::default(),
            ChatPanelDecay::default(),
        ))
        .id();
    (app, panel)
}

fn push(app: &mut App, text: &str) {
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .chat
        .push(say(text));
}

fn pin_a_held_say(app: &mut App) {
    app.world_mut()
        .resource_mut::<SpeakerHolds>()
        .0
        .push(ChatChannel::Say);
    app.update();
    push(app, "held");
    app.update();
    for i in 0..10 {
        let mut filler = say(&format!("filler{i}"));
        filler.channel = ChatChannel::Shout;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chat
            .push(filler);
    }
    app.update();
}

#[test]
fn the_system_pins_a_held_line_and_suspends_the_idle_shrink() {
    let (mut app, panel) = app_with_panel();
    pin_a_held_say(&mut app);
    let speaker = app.world().get::<SpeakerPanel>(panel).unwrap();
    assert_eq!(texts(&speaker.log), ["held"]);
    let decay = *app.world().get::<ChatPanelDecay>(panel).unwrap();
    assert!(decay.next_drop_secs > 0.0, "the idle timer is restarted");
}

#[test]
fn the_full_log_closes_the_panel() {
    let (mut app, panel) = app_with_panel();
    pin_a_held_say(&mut app);
    assert!(app
        .world()
        .get::<SpeakerPanel>(panel)
        .unwrap()
        .log
        .is_live());

    let mut full = PassiveCursorState::fresh_chat();
    full.chat_expanded = true;
    app.insert_resource(InputMode::PassiveCursor(full));
    app.update();
    assert!(!app
        .world()
        .get::<SpeakerPanel>(panel)
        .unwrap()
        .log
        .is_live());
}

#[test]
fn the_pinned_frame_is_ruled_below_with_no_box() {
    let mut app = App::new();
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(spawn_frame);
    app.world_mut().flush();
    let world = app.world_mut();
    let (node, edge, fill) = world
        .query_filtered::<(&Node, &BorderColor, Option<&BackgroundColor>), With<SpeakerFrame>>()
        .single(world)
        .unwrap();
    let rule = style::space::LOG_DIVIDER.val();
    assert_eq!(node.border, UiRect::bottom(rule));
    assert_eq!(*edge, BorderColor::all(theme::LOG_DIVIDER));
    assert!(fill.is_none_or(|fill| fill.0 == Color::NONE));
}

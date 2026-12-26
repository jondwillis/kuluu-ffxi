use super::*;
use crate::hud::chat_panel::{panel_width_percent, ChatPanelDecay, ROW_HIDE_SECS};
use crate::hud::config_submenu::RowGroupExt;

fn settings(reactive: bool, min_lines: u16, max_lines: u16) -> LogWindowSettings {
    LogWindowSettings {
        reactive,
        min_lines,
        max_lines,
        ..default()
    }
}

/// A decay that follows `window` from its first view, without a redraw.
fn decay_for(window: LogWindowSettings) -> ChatPanelDecay {
    let mut decay = ChatPanelDecay::default();
    decay.view(view(window), cap(window), 0.0);
    decay
}

fn view(settings: LogWindowSettings) -> PanelView {
    PanelView {
        window: Some(LogWindow::One),
        settings,
        route: None,
        multi_window: MultiWindow::Off,
    }
}

#[test]
fn every_multi_window_switch_redraws_the_window() {
    let window = LogWindowSettings::default();
    let rows = cap(window);
    let mut decay = decay_for(window);
    assert_eq!(decay.shown_rows, 0);
    let mut now = 1.0;
    for multi_window in [
        MultiWindow::Vertical,
        MultiWindow::Horizontal,
        MultiWindow::Off,
    ] {
        decay.shown_rows = 0;
        decay.view(
            PanelView {
                multi_window,
                ..view(window)
            },
            rows,
            now,
        );
        assert_eq!(decay.shown_rows, rows, "{multi_window:?}");
        now += 1.0;
    }
    assert_eq!(MultiWindow::of(ChatLayout::Tabbed), MultiWindow::Off);
}

/// The row cap when the screen has room: Maximum lines.
fn cap(window: LogWindowSettings) -> usize {
    usize::from(window.max_lines)
}

/// Steps a decay at 30 Hz from `from` to `to` seconds.
fn run(decay: &mut ChatPanelDecay, cap: usize, from: f32, to: f32) {
    let dt = 1.0 / 30.0;
    let mut now = from;
    while now < to {
        now += dt;
        decay.tick(cap, now, dt, |_| 1);
    }
}

#[test]
fn seconds_per_row_follow_the_measured_resize_levels() {
    for (level, measured) in [(0, 3.07), (2, 5.13), (10, 13.3), (27, 30.8)] {
        let secs = row_hide_secs(level);
        assert!((secs - measured).abs() < 0.1, "level {level}: {secs}");
    }
    assert_eq!(ROW_HIDE_SECS, row_hide_secs(DEFAULT_RESIZE_LEVEL));
    assert_eq!(LogWindowSettings::default().secs_per_row(), ROW_HIDE_SECS);
}

#[test]
fn window_width_is_a_share_of_the_hud_width_from_a_fixed_left_edge() {
    assert_eq!(width_fraction(0), 351.0 / 1280.0);
    assert_eq!(width_fraction(10), 1116.0 / 1280.0);
    assert_eq!(width_fraction(99), width_fraction(10), "clamped");
    // At 1280 x 720 the frame's right edge moved about 77 px a level.
    let step = (width_fraction(5) - width_fraction(4)) * 1280.0;
    assert!((step - 76.5).abs() < 0.01);
    // The full level keeps the whole stack; lower levels are a share of it.
    assert_eq!(panel_width_percent(WIDTH_LEVELS, 1280.0, 1248.0), 100.0);
    let level0 = panel_width_percent(0, 1280.0, 1116.0);
    assert!((level0 - 351.0 / 1116.0 * 100.0).abs() < 1e-3, "{level0}");
    assert_eq!(panel_width_percent(9, 1280.0, 300.0), 100.0, "never wider");
}

/// The idle and busy row counts of the reference's Minimum and Maximum
/// combinations: one line short of a burst, then long idle.
#[test]
fn line_limits_give_the_observed_idle_and_busy_rows() {
    for (min, max, idle, busy) in [
        (0, 10, 0, 10),
        (3, 10, 3, 10),
        (0, 4, 0, 4),
        (3, 4, 3, 4),
        (10, 20, 10, 20),
    ] {
        let window = settings(true, min, max);
        let mut decay = decay_for(window);
        decay.lines_arrived(25, false, cap(window), 0.0);
        run(&mut decay, cap(window), 0.0, 0.1);
        assert_eq!(decay.shown_rows, busy, "min {min} max {max} busy");
        run(&mut decay, cap(window), 0.1, 120.0);
        assert_eq!(decay.shown_rows, idle, "min {min} max {max} idle");
        assert_eq!(decay.drawn_lines, idle as f32);
    }
}

#[test]
fn reactive_off_always_shows_maximum_rows() {
    for (min, max) in [(0, 10), (0, 4), (3, 4)] {
        let window = settings(false, min, max);
        let mut decay = decay_for(window);
        run(&mut decay, cap(window), 0.0, 1.0);
        assert_eq!(decay.shown_rows, usize::from(max), "idle from empty");
        decay.lines_arrived(2, false, cap(window), 1.0);
        run(&mut decay, cap(window), 1.0, 60.0);
        assert_eq!(decay.shown_rows, usize::from(max), "no shrink, no hide");
    }
}

#[test]
fn new_lines_add_rows_above_the_floor_up_to_maximum() {
    let window = settings(true, 3, 10);
    let mut decay = decay_for(window);
    run(&mut decay, 10, 0.0, 1.0);
    assert_eq!(decay.shown_rows, 3, "at the floor");
    decay.lines_arrived(1, false, 10, 1.0);
    run(&mut decay, 10, 1.0, 1.1);
    assert_eq!(decay.shown_rows, 4, "3 + 1");
    run(&mut decay, 10, 1.1, 1.0 + ROW_HIDE_SECS + 0.1);
    assert_eq!(decay.shown_rows, 3, "back to the floor one interval later");
    decay.lines_arrived(14, false, 10, 10.0);
    assert_eq!(decay.shown_rows, 10, "capped at Maximum");
}

#[test]
fn a_settings_change_redraws_at_maximum_and_restarts_the_timer() {
    let window = settings(true, 0, 10);
    let mut decay = decay_for(window);
    run(&mut decay, 10, 0.0, 1.0);
    assert_eq!(decay.shown_rows, 0, "hidden while idle");
    decay.view(view(window), 10, 1.0);
    assert_eq!(decay.shown_rows, 0, "the same view does not redraw");

    let slower = LogWindowSettings {
        resize_level: 0,
        ..window
    };
    decay.view(view(slower), 10, 1.0);
    run(&mut decay, 10, 1.0, 1.1);
    assert_eq!(decay.shown_rows, 10, "redrawn at Maximum");
    run(&mut decay, 10, 1.1, 1.0 + row_hide_secs(0) + 0.05);
    assert_eq!(decay.shown_rows, 9, "the new Resize Time applies");

    let mut other = view(slower);
    other.window = Some(LogWindow::Two);
    other.settings.max_lines = 4;
    let shown = decay.shown_rows;
    decay.view(other, 4, 10.0);
    assert_eq!(decay.shown_rows, shown, "a new window identity is no edit");
}

/// The reference's next line after a Config redraw left a one-row window.
#[test]
fn a_line_after_a_settings_redraw_shows_one_row() {
    let window = settings(true, 0, 10);
    let mut decay = decay_for(window);
    let edited = LogWindowSettings {
        resize_level: 0,
        ..window
    };
    decay.view(view(edited), 10, 1.0);
    run(&mut decay, 10, 1.0, 1.1);
    assert_eq!(decay.shown_rows, 10);
    decay.lines_arrived(1, false, 10, 2.0);
    run(&mut decay, 10, 2.0, 2.1);
    assert_eq!(decay.shown_rows, 1);
    decay.lines_arrived(1, false, 10, 3.0);
    assert_eq!(decay.shown_rows, 2, "later lines add rows again");
}

/// Interaction holds rows that lines have filled, so a line after it keeps the window open.
#[test]
fn a_line_after_an_interaction_hold_keeps_the_window_open() {
    let window = settings(true, 0, 10);
    let mut decay = decay_for(window);
    decay.view(view(settings(true, 0, 9)), 9, 1.0);
    decay.hold(9, 2.0);
    decay.lines_arrived(1, false, 9, 3.0);
    assert_eq!(decay.shown_rows, 9);
}

#[test]
fn each_layout_switch_redraws_both_panels() {
    let one = ChatLogSettings::default();
    for kind in [ChatKind::Battle, ChatKind::Social] {
        let mut decay = ChatPanelDecay::default();
        decay.view(one.panel_view(kind, ChatLayout::Unified), 10, 0.0);
        run(&mut decay, 10, 0.0, 1.0);
        assert_eq!(decay.shown_rows, 0);
        let mut now = 1.0;
        for layout in [
            ChatLayout::Vertical,
            ChatLayout::SideBySide,
            ChatLayout::Unified,
        ] {
            decay.view(one.panel_view(kind, layout), 10, now);
            assert_eq!(decay.shown_rows, 10, "{kind:?} redrawn on {layout:?}");
            run(&mut decay, 10, now, now + 60.0);
            assert_eq!(decay.shown_rows, 0);
            now += 60.0;
        }
    }
}

#[test]
fn switching_reactive_on_starts_the_shrink_timer() {
    let off = settings(false, 3, 4);
    let mut decay = decay_for(off);
    run(&mut decay, 4, 0.0, 20.0);
    assert_eq!(decay.shown_rows, 4);
    decay.view(view(settings(true, 3, 4)), 4, 20.0);
    run(&mut decay, 4, 20.0, 20.0 + ROW_HIDE_SECS - 0.1);
    assert_eq!(decay.shown_rows, 4);
    run(&mut decay, 4, 20.0 + ROW_HIDE_SECS - 0.1, 60.0);
    assert_eq!(decay.shown_rows, 3, "shrinks to Minimum and stays");
}

const CHAT: [ChatChannel; 11] = ROUTED_CHAT_CHANNELS;
const UNROWED: [ChatChannel; 8] = [
    ChatChannel::Battle,
    ChatChannel::System,
    ChatChannel::GameMessage { log_mode: None },
    ChatChannel::GameMessage {
        log_mode: Some(0xA1),
    },
    ChatChannel::Echo,
    ChatChannel::Area,
    ChatChannel::ServerMessage,
    ChatChannel::Other,
];

#[test]
fn default_routing_keeps_the_battle_and_social_split() {
    let log = ChatLogSettings::default();
    for layout in [ChatLayout::Vertical, ChatLayout::SideBySide] {
        for channel in CHAT {
            assert!(log.panel_accepts(ChatKind::Social, channel, layout));
            assert!(!log.panel_accepts(ChatKind::Battle, channel, layout));
            assert_eq!(
                log.panel_accepts(ChatKind::Social, channel, layout),
                ChatKind::Social.accepts(channel)
            );
        }
        for channel in [
            ChatChannel::Battle,
            ChatChannel::System,
            ChatChannel::GameMessage { log_mode: None },
        ] {
            assert!(log.panel_accepts(ChatKind::Battle, channel, layout));
            assert!(!log.panel_accepts(ChatKind::Social, channel, layout));
        }
        // The reference sends /echo, area and login lines to Window 1.
        for channel in [
            ChatChannel::Echo,
            ChatChannel::Area,
            ChatChannel::ServerMessage,
        ] {
            assert!(log.panel_accepts(ChatKind::Battle, channel, layout));
            assert!(!log.panel_accepts(ChatKind::Social, channel, layout));
        }
        assert!(log.panel_accepts(ChatKind::Debug, ChatChannel::Debug, layout));
        assert!(!log.panel_accepts(ChatKind::Debug, ChatChannel::Say, layout));
    }
}

#[test]
fn one_window_layouts_ignore_routing() {
    let log = ChatLogSettings {
        routes: [LogRoute::new(|_| false, false); 2],
        ..default()
    };
    for channel in CHAT.into_iter().chain(UNROWED) {
        assert!(log.panel_accepts(ChatKind::Social, channel, ChatLayout::Unified));
        assert_eq!(
            log.panel_accepts(ChatKind::Battle, channel, ChatLayout::Tabbed),
            ChatKind::Battle.accepts(channel)
        );
    }
}

#[test]
fn a_row_on_in_both_windows_shows_the_line_in_both() {
    let mut log = ChatLogSettings::default();
    log.routes[LogWindow::One.index()] = LogRoute::new(|channel| channel == ChatChannel::Say, true);
    let layout = ChatLayout::Vertical;
    assert!(log.panel_accepts(ChatKind::Battle, ChatChannel::Say, layout));
    assert!(log.panel_accepts(ChatKind::Social, ChatChannel::Say, layout));
    assert!(!log.panel_accepts(ChatKind::Battle, ChatChannel::Tell, layout));
}

#[test]
fn lines_without_a_chat_row_follow_the_other_groups() {
    let log = ChatLogSettings {
        routes: [
            LogRoute::new(|_| true, false),
            LogRoute::new(|_| false, true),
        ],
        ..default()
    };
    for channel in UNROWED {
        assert!(!log.panel_accepts(ChatKind::Battle, channel, ChatLayout::Vertical));
        assert!(log.panel_accepts(ChatKind::Social, channel, ChatLayout::Vertical));
    }
    for channel in CHAT {
        assert!(log.panel_accepts(ChatKind::Battle, channel, ChatLayout::Vertical));
        assert!(!log.panel_accepts(ChatKind::Social, channel, ChatLayout::Vertical));
    }
}

#[test]
fn a_routed_log_mode_follows_its_own_switch() {
    let game = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    let one = LogRoute::initial(LogWindow::One);
    let two = LogRoute::initial(LogWindow::Two);
    for mode in ROUTED_LOG_MODES {
        assert!(one.shows(game(mode)) && !two.shows(game(mode)), "{mode}");
    }
    let only_help = LogRoute::new(|channel| channel == game(16), true);
    assert!(only_help.shows(game(16)));
    assert!(
        !only_help.shows(game(122)),
        "a routed mode ignores `others`"
    );
    assert!(
        only_help.shows(game(123)),
        "an unrouted mode follows `others`"
    );
    assert!(only_help.shows(ChatChannel::GameMessage { log_mode: None }));
}

#[test]
fn the_routed_channels_are_the_log_chat_rows_with_a_channel() {
    let rows: Vec<ChatChannel> = crate::hud::config_submenu::RowGroup::Chat
        .rows()
        .iter()
        .flat_map(|row| row.channels.iter().copied())
        .collect();
    assert_eq!(rows.len(), CHAT.len());
    for channel in CHAT {
        assert!(rows.contains(&channel), "{channel:?}");
    }
}

#[test]
fn panels_take_their_window_and_debug_keeps_the_defaults() {
    let mut log = ChatLogSettings::default();
    log.windows[0].max_lines = 7;
    log.windows[1].max_lines = 15;
    let max = |kind, layout| log.panel_view(kind, layout).settings.max_lines;
    assert_eq!(
        max(ChatKind::Social, ChatLayout::Unified),
        7,
        "one window = Window 1"
    );
    assert_eq!(max(ChatKind::Battle, ChatLayout::Vertical), 7);
    assert_eq!(max(ChatKind::Social, ChatLayout::Vertical), 15);
    assert_eq!(max(ChatKind::Social, ChatLayout::SideBySide), 15);
    assert_eq!(max(ChatKind::Debug, ChatLayout::Vertical), 10);
}

/// Without the Config plugins the chat log keeps its built-in behaviour.
#[test]
fn the_chat_log_plugin_starts_from_the_built_in_settings() {
    let mut app = App::new();
    app.add_plugins(crate::hud::chat_panel::ChatPanelPlugin::new(Startup));
    let log = app.world().resource::<ChatLogSettings>();
    assert_eq!(*log, ChatLogSettings::default());
    let window = log.window(LogWindow::One);
    assert!(window.reactive);
    assert_eq!(
        usize::from(window.max_lines),
        crate::hud::chat_panel::COMPACT_ROWS
    );
    assert_eq!(window.min_lines, 0);
    assert_eq!(window.width_level, WIDTH_LEVELS);
    assert_eq!(window.secs_per_row(), ROW_HIDE_SECS);
}

/// Fresh reference character, no Window page edited: Window 2 lost its rows at
/// the level 2 rate (kuluu-next-p8cd).
#[test]
fn both_windows_shrink_at_the_level_rate_by_default() {
    for id in LogWindow::ALL {
        let mut decay = ChatPanelDecay::default();
        let default = PanelView {
            window: Some(id),
            ..view(LogWindowSettings::default())
        };
        decay.view(default, 10, 0.0);
        decay.lines_arrived(12, false, 10, 0.0);
        run(&mut decay, 10, 0.0, 6.0);
        assert_eq!(decay.shown_rows, 9, "{id:?}");
        run(&mut decay, 10, 6.0, 60.0);
        assert_eq!(decay.shown_rows, 0, "{id:?}");
    }
}

#[test]
fn a_linkshell_message_follows_its_linkshell_row() {
    let message = |log_mode| ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    };
    for (mode, row) in [
        (205, ChatChannel::Linkshell),
        (217, ChatChannel::Linkshell2),
    ] {
        assert!(LogRoute::initial(LogWindow::Two).shows(message(mode)));
        assert!(!LogRoute::initial(LogWindow::One).shows(message(mode)));
        assert!(!LogRoute::new(|channel| channel != row, true).shows(message(mode)));
    }
}

#[test]
fn the_examine_notice_follows_the_emotes_row() {
    let examine = ChatChannel::GameMessage {
        log_mode: Some(EXAMINE_LOG_MODE),
    };
    assert!(LogRoute::initial(LogWindow::Two).shows(examine));
    assert!(!LogRoute::initial(LogWindow::One).shows(examine));
    assert!(!LogRoute::new(|channel| channel != ChatChannel::Emote, true).shows(examine));
}

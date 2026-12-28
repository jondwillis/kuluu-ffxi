use crate::hud::style::pt;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use crate::hud::chat_panel::chat_letter_spacing;
use crate::hud::style::{self, theme};
use crate::hud::typography::ProportionalFace;
use crate::hud::world_commands::{ChatModeDetail, ChatModeDetails, WorldChatMode};
use kuluu_render_ui::input_mode::InputMode;

use crate::hud::phrase_picker::PhrasePickerView;

#[derive(Component)]
pub struct ChatInputBar;

#[derive(Component)]
#[require(kuluu_render_ui::ui_font::TypedText)]
pub struct ChatInputText;

/// The flex row that carries the composer text and scrolls under the bar's
/// clip when the draft is longer than the bar.
#[derive(Component)]
pub struct ChatInputLine;

/// The composer's mode label, a tab above the input line so that a scrolled
/// draft never takes it out of view: the channel, a Linkshell pearl and the
/// shell or Unity name.
#[derive(Component)]
pub struct ChatInputTab;

/// One part of [`ChatInputTab`].
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum TabPart {
    Channel,
    Pearl,
    Name,
}

/// The reference tab is 12 pixels tall and 63 pixels wide at 1280x720, with one
/// width for "Say" and for "Linkshell 2".
const TAB_HEIGHT: style::Length = style::Length::points(12.0);
const TAB_MIN_WIDTH: style::Length = style::Length::points(63.0);
const TAB_ICON: style::Length = style::Length::points(11.0);
const TAB_RADIUS: style::Length = style::Length::points(3.0);
/// The reference draws the tab as a grey filled plate with dark lettering.
const TAB_FILL: Color = theme::CHAT_TAB_FILL;
const TAB_TEXT: Color = theme::CHAT_TAB_TEXT;

/// The text caret, a thin bar as the reference draws it.
pub(super) const CARET: char = '|';

/// The draft as coloured runs, with the input-method composition, the caret
/// and the preview at `cursor`.
fn draft_runs(
    prefix: &str,
    text: &str,
    cursor: usize,
    composition: &str,
    preview: Option<&str>,
) -> Vec<(String, Color)> {
    fn push(runs: &mut Vec<(String, Color)>, text: &str, colour: Color) {
        match runs.last_mut() {
            Some((run, last)) if *last == colour => run.push_str(text),
            _ => runs.push((text.to_owned(), colour)),
        }
    }
    fn flush_raw(runs: &mut Vec<(String, Color)>, raw: &mut String) {
        if !raw.is_empty() {
            push(runs, &ffxi_proto::text::display(raw), theme::TEXT);
            raw.clear();
        }
    }
    // Stored byte pairs read as their characters only when decoded together.
    fn draft(runs: &mut Vec<(String, Color)>, text: &str) {
        let mut raw = String::new();
        for c in text.chars() {
            if ffxi_proto::text::is_raw_byte(c) {
                raw.push(c);
                continue;
            }
            flush_raw(runs, &mut raw);
            match ffxi_proto::autotranslate::draft_token_text(c) {
                Some(phrase) => push(runs, &phrase, theme::CHAT_DRAFT_PHRASE),
                None => push(runs, c.encode_utf8(&mut [0; 4]), theme::TEXT),
            }
        }
        flush_raw(runs, &mut raw);
    }
    let mut runs = vec![(prefix.to_owned(), theme::TEXT)];
    draft(&mut runs, &text[..cursor]);
    // The reference's clause colours are not read; the preview colour marks
    // the text as not yet entered.
    if !composition.is_empty() {
        push(&mut runs, composition, theme::CHAT_DRAFT_PREVIEW);
    }
    push(&mut runs, CARET.encode_utf8(&mut [0; 4]), theme::TEXT);
    if let Some(preview) = preview {
        push(&mut runs, preview, theme::CHAT_DRAFT_PREVIEW);
    }
    draft(&mut runs, &text[cursor..]);
    runs
}

/// The draft as drawn up to and including the caret, without the prefix.
fn drawn_to_caret(buffer: &kuluu_render_ui::input_mode::ChatBuffer) -> String {
    let cursor = buffer.cursor();
    draft_runs(
        "",
        &buffer.text[..cursor],
        cursor,
        &buffer.composition,
        None,
    )
    .into_iter()
    .map(|(run, _)| run)
    .collect()
}

/// The root text and the spans that follow it. The root has the draft colour,
/// so a prompt leaves it empty and leads the spans.
fn line_runs(
    prompt: Option<&str>,
    mut runs: Vec<(String, Color)>,
) -> (String, Vec<(String, Color)>) {
    if let Some(prompt) = prompt {
        runs.insert(0, (prompt.to_owned(), theme::CHAT_PROMPT));
        return (String::new(), runs);
    }
    let spans = runs.split_off(1);
    (runs.pop().map_or_else(String::new, |(run, _)| run), spans)
}

/// The channel word the reference tab reads. The selector pill keeps
/// `ChatComposeChannel::label`.
fn tab_channel_label(channel: kuluu_render_ui::input_mode::ChatComposeChannel) -> &'static str {
    use kuluu_render_ui::input_mode::ChatComposeChannel as Channel;
    match channel {
        Channel::Linkshell1 => "Linkshell",
        other => other.label(),
    }
}

type TabNodes<'w, 's> =
    Query<'w, 's, &'static mut Node, (With<ChatInputTab>, Without<ChatInputBar>, Without<TabPart>)>;
type TabParts<'w, 's> = Query<
    'w,
    's,
    (
        &'static TabPart,
        &'static mut Node,
        Option<&'static mut Text>,
        Option<&'static mut TextColor>,
        Option<&'static mut BackgroundGradient>,
    ),
>;

/// The input line is the bottom row of the chat stack, as the reference draws
/// input inside the chat frame (kuluu-next-q7y.4). Its top border overlaps the
/// chat frame's bottom border, so one rule separates log and input.
fn chat_input_bar() -> (
    ChatInputBar,
    Node,
    (
        crate::hud::chrome::PanelChrome,
        BackgroundColor,
        BorderColor,
    ),
) {
    (
        ChatInputBar,
        Node {
            width: Val::Percent(100.0),
            height: pt(INPUT_HEIGHT_PX),
            margin: UiRect::top(bar_margin_top(false)),
            // No vertical padding: the content box must hold a whole text line,
            // or the clip cuts the foot of the caret and of descenders.
            padding: UiRect::horizontal(pt(INPUT_PADDING_PX)),
            border: UiRect::all(pt(INPUT_BORDER_PX)),
            align_items: AlignItems::Center,
            overflow: Overflow::clip(),
            // A scrolled draft cuts at the padding's inner edge, on a glyph boundary.
            overflow_clip_margin: OverflowClipMargin::content_box(),
            display: Display::None,
            ..default()
        },
        crate::hud::chrome::panel_frame(crate::hud::chrome::PanelChrome::PLAIN),
    )
}

pub const INPUT_HEIGHT_PX: f32 = 24.0;
const INPUT_BORDER_PX: f32 = 1.0;
const INPUT_PADDING_PX: f32 = 4.0;
/// Characters of a short chat command and its space, such as `/s `.
const COMMAND_PREFIX_CELLS: f32 = 3.0;
/// From the bar's lower edge up to the top of the mode tab, which stands on the
/// inner edge of the bar's top border.
pub(super) const MODE_TAB_TOP_PX: f32 = INPUT_HEIGHT_PX - INPUT_BORDER_PX + TAB_HEIGHT.pt();

/// The bar's top margin in pixels. Without a tab it overlaps the chat frame's
/// bottom border. With one, the gap holds the tab, which covers the frame's
/// bottom edge: the bar and its margin take two log rows, as in the reference.
fn bar_margin_top_px(tabbed: bool) -> f32 {
    if tabbed {
        TAB_HEIGHT.pt() - 2.0 * super::BOTTOM_LEFT_ROW_GAP_PX
    } else {
        -(super::BOTTOM_LEFT_ROW_GAP_PX + 1.0)
    }
}

fn bar_margin_top(tabbed: bool) -> Val {
    pt(bar_margin_top_px(tabbed))
}

/// The height the open input line takes from the stack's log window, or zero
/// while no line is open.
pub(super) fn input_line_height_px(mode: &InputMode, details: Option<&ChatModeDetails>) -> f32 {
    let InputMode::Chat(buffer) = mode else {
        return 0.0;
    };
    let tabbed = tab_content(buffer, details).is_some();
    INPUT_HEIGHT_PX + bar_margin_top_px(tabbed) + super::BOTTOM_LEFT_ROW_GAP_PX
}

fn spawn_input_text(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ChatInputTab,
        // The tab sits above the bar, whose clip is only for a long draft.
        OverrideClip,
        // It covers the bottom edge of the log window above it.
        GlobalZIndex(super::chat_panel::CHAT_LOG_Z + 1),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            bottom: Val::Percent(100.0),
            left: pt(0.0),
            height: TAB_HEIGHT.val(),
            min_width: TAB_MIN_WIDTH.val(),
            align_items: AlignItems::Center,
            column_gap: style::space::GUTTER.val(),
            padding: UiRect::horizontal(style::space::GUTTER.times(2.0).val()),
            border_radius: BorderRadius::top(TAB_RADIUS.val()),
            ..default()
        },
        BackgroundColor(TAB_FILL),
    ))
    .with_children(|tab| {
        tab.spawn((
            TabPart::Channel,
            super::typography::CatalogueItalic,
            Text::new(""),
            style::text_font(style::text_size::TITLE),
            TextColor(TAB_TEXT),
        ));
        tab.spawn((
            TabPart::Pearl,
            Node {
                display: Display::None,
                width: TAB_ICON.val(),
                height: TAB_ICON.val(),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundGradient::default(),
        ));
        tab.spawn((
            TabPart::Name,
            super::typography::CatalogueItalic,
            Text::new(""),
            style::text_font(style::text_size::TITLE),
            TextColor(theme::TEXT),
        ));
    });
    p.spawn((
        ChatInputLine,
        Node {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            position_type: PositionType::Relative,
            left: pt(0.0),
            ..default()
        },
    ))
    .with_children(|line| {
        line.spawn((
            ChatInputText,
            Text::new("> _"),
            composer_text_style(),
            TextLayout {
                linebreak: bevy::text::LineBreak::NoWrap,
                ..default()
            },
            TextColor(theme::TEXT),
        ));
    });
}

/// The face, size and spacing of every chat input text, root and span.
fn composer_text_style() -> impl Bundle {
    (
        style::text_font(style::text_size::BODY),
        ProportionalFace,
        chat_letter_spacing(),
    )
}

/// Laid-out width of composer text, from the face's glyph advances and the
/// prose tracking. It omits kerning.
fn composer_width_px(text: &str) -> f32 {
    kuluu_render_ui::ui_font::list_text_width_px(text, style::text_size::BODY.pt())
        + style::text_size::PROSE_TRACKING_PX * text.chars().count() as f32
}

/// From the bar's left edge to where a message starts after a short chat
/// command, where the reference phrase list starts.
pub(super) fn message_start_px() -> f32 {
    INPUT_BORDER_PX + INPUT_PADDING_PX + COMMAND_PREFIX_CELLS * style::text_size::CHAT_CELL_PX
}

/// Left shift that keeps the caret visible in a clipped composer row.
/// `through_caret` is the drawn line up to and including the caret. A wider
/// line scrolls left by whole glyphs, so no glyph is cut in two.
fn caret_follow_offset(through_caret: &str, visible_width: f32) -> f32 {
    let overflow = composer_width_px(through_caret) - visible_width;
    // The slack absorbs float error when the overflow ends on a glyph edge.
    if overflow <= 1e-3 {
        return 0.0;
    }
    let mut edge = 0.0;
    for glyph in through_caret.chars() {
        edge += composer_width_px(glyph.encode_utf8(&mut [0; 4]));
        if edge >= overflow - 1e-3 {
            break;
        }
    }
    edge
}

/// Spawns the input line as the first (bottom) child of the chat stack.
pub fn spawn_chat_input_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn(chat_input_bar()).with_children(spawn_input_text);
}

/// Standalone input line for tests that render it without the chat stack.
#[cfg(test)]
pub fn spawn_chat_input(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            chat_input_bar(),
        ))
        .with_children(spawn_input_text);
}

/// What the composer's label tab shows: the mode word and, for a shell or
/// Unity, its name or the note ("No Linkshell", "No Unity").
struct TabContent<'a> {
    label: &'static str,
    detail: Option<&'a ChatModeDetail>,
}

/// The detail a chat mode's tab shows, if the mode has one.
fn mode_detail(mode: WorldChatMode, details: Option<&ChatModeDetails>) -> Option<&ChatModeDetail> {
    if !matches!(
        mode,
        WorldChatMode::Linkshell1 | WorldChatMode::Linkshell2 | WorldChatMode::Unity
    ) {
        return None;
    }
    details?.get(mode)
}

/// The chat mode and tab word of a drafted command prefix such as `/linkshell2 `.
/// The reference reads the prefix as the line is typed, so a typed prefix and a
/// chord-opened one share this path. The Assist channels have a tab word but
/// no mode row (docs/assist-channel-research-20261202.md, F1).
fn prefix_mode(text: &str) -> Option<(&'static str, Option<WorldChatMode>)> {
    let (word, _) = text.strip_prefix('/')?.split_once(' ')?;
    Some(match word.to_ascii_lowercase().as_str() {
        "say" | "s" => ("Say", Some(WorldChatMode::Say)),
        "party" | "p" => ("Party", Some(WorldChatMode::Party)),
        "tell" | "t" => ("Tell", Some(WorldChatMode::Tell)),
        "shout" | "sh" => ("Shout", Some(WorldChatMode::Shout)),
        "linkshell" | "l" => ("Linkshell", Some(WorldChatMode::Linkshell1)),
        "linkshell2" | "l2" => ("Linkshell 2", Some(WorldChatMode::Linkshell2)),
        "unity" | "u" => ("Unity", Some(WorldChatMode::Unity)),
        "assistj" | "aj" => ("Assist J", None),
        "assiste" | "ae" => ("Assist E", None),
        _ => return None,
    })
}

fn tab_content<'a>(
    buffer: &kuluu_render_ui::input_mode::ChatBuffer,
    details: Option<&'a ChatModeDetails>,
) -> Option<TabContent<'a>> {
    if buffer.prompt.is_some() {
        return None;
    }
    if let Some((label, mode)) = prefix_mode(&buffer.text) {
        return Some(TabContent {
            label,
            detail: mode.and_then(|mode| mode_detail(mode, details)),
        });
    }
    let channel = buffer.channel?;
    Some(TabContent {
        label: tab_channel_label(channel),
        detail: mode_detail(WorldChatMode::for_channel(channel), details),
    })
}

pub fn update_chat_input(
    mode: Res<InputMode>,
    details: Option<Res<ChatModeDetails>>,
    mut bar_q: Query<
        (&mut Node, Option<&ComputedNode>),
        (With<ChatInputBar>, Without<ChatInputTab>, Without<TabPart>),
    >,
    mut line_q: Query<
        &mut Node,
        (
            With<ChatInputLine>,
            Without<ChatInputBar>,
            Without<ChatInputTab>,
            Without<TabPart>,
        ),
    >,
    mut text_q: Query<(Entity, &mut Text), (With<ChatInputText>, Without<TabPart>)>,
    mut tab_q: TabNodes,
    mut parts: TabParts,
    picker: Option<Res<PhrasePickerView>>,
    mut shown_spans: Local<Vec<(String, Color)>>,
    mut commands: Commands,
) {
    let Ok((mut node, computed)) = bar_q.single_mut() else {
        return;
    };
    let Ok((text_entity, mut text)) = text_q.single_mut() else {
        return;
    };

    match &*mode {
        InputMode::Chat(buffer) => {
            node.display = Display::Flex;

            let tab = tab_content(buffer, details.as_deref());
            let margin = bar_margin_top(tab.is_some());
            if node.margin.top != margin {
                node.margin.top = margin;
            }
            // Only a line with no mode and no question draws an inline prompt.
            let prefix = if buffer.prompt.is_some() || tab.is_some() {
                ""
            } else {
                "> "
            };
            let preview = picker.as_ref().and_then(|view| view.preview.as_deref());
            let runs = draft_runs(
                prefix,
                &buffer.text,
                buffer.cursor(),
                &buffer.composition,
                preview,
            );
            let (want, spans) = line_runs(buffer.prompt.map(|prompt| prompt.label()), runs);
            if **text != want {
                **text = want;
            }
            if *shown_spans != spans {
                respawn_spans(&mut commands, text_entity, &spans);
                *shown_spans = spans;
                // Losing the last span removes `Children`, which Bevy's text
                // change detection does not see.
                text.set_changed();
            }
            if let Ok(mut line) = line_q.single_mut() {
                let offset = computed.map_or(0.0, |computed| {
                    let scale = computed.inverse_scale_factor;
                    let chrome = computed.border.min_inset.x
                        + computed.border.max_inset.x
                        + computed.padding.min_inset.x
                        + computed.padding.max_inset.x;
                    let visible_width = (computed.size.x - chrome) * scale;
                    let mut through_caret = buffer
                        .prompt
                        .map_or_else(String::new, |prompt| prompt.label().to_owned());
                    through_caret.push_str(prefix);
                    through_caret.push_str(&drawn_to_caret(buffer));
                    caret_follow_offset(&through_caret, visible_width)
                });
                let left = pt(-offset);
                if line.left != left {
                    line.left = left;
                }
            }
            show_tab(&mut tab_q, &mut parts, tab);
        }
        _ => {
            if node.display != Display::None {
                node.display = Display::None;
            }
            show_tab(&mut tab_q, &mut parts, None);
        }
    }
}

/// Puts the system's candidate list under the caret. The reference draws its
/// own list; the system list is Kuluu's choice.
pub fn place_ime_candidates(
    mode: Res<InputMode>,
    text_q: Query<(&ComputedNode, &UiGlobalTransform), With<ChatInputText>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let InputMode::Chat(buffer) = &*mode else {
        return;
    };
    let (Ok((computed, transform)), Ok(mut window)) = (text_q.single(), windows.single_mut())
    else {
        return;
    };
    let prefix = buffer.prompt.map_or("", |prompt| prompt.label());
    let through_caret = format!("{prefix}{}", drawn_to_caret(buffer));
    let size = computed.size();
    let physical = Vec2::new(
        transform.translation.x - size.x / 2.0
            + composer_width_px(&through_caret) / computed.inverse_scale_factor(),
        transform.translation.y + size.y / 2.0,
    );
    let position = physical / window.resolution.scale_factor();
    if window.ime_position != position {
        window.ime_position = position;
    }
}

fn respawn_spans(commands: &mut Commands, text: Entity, spans: &[(String, Color)]) {
    commands
        .entity(text)
        .despawn_related::<Children>()
        .with_children(|line| {
            for (run, colour) in spans {
                line.spawn((
                    TextSpan::new(run.clone()),
                    composer_text_style(),
                    TextColor(*colour),
                ));
            }
        });
}

fn show_tab(tab_q: &mut TabNodes, parts: &mut TabParts, tab: Option<TabContent>) {
    let display = if tab.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in tab_q.iter_mut() {
        if node.display != display {
            node.display = display;
        }
    }
    let Some(tab) = tab else {
        return;
    };
    for (part, mut node, text, color, fill) in parts.iter_mut() {
        match part {
            TabPart::Channel | TabPart::Name => {
                let (want, tint) = match (*part, tab.detail) {
                    (TabPart::Channel, _) => (tab.label, TAB_TEXT),
                    (_, Some(detail)) => (detail.text.as_str(), detail.tint.colour()),
                    (_, None) => ("", TAB_TEXT),
                };
                if *part == TabPart::Name {
                    let shown = if tab.detail.is_some() {
                        Display::Flex
                    } else {
                        Display::None
                    };
                    if node.display != shown {
                        node.display = shown;
                    }
                }
                if let Some(mut text) = text {
                    if text.0 != want {
                        text.0 = want.into();
                    }
                }
                if let Some(mut color) = color {
                    if color.0 != tint {
                        color.0 = tint;
                    }
                }
            }
            TabPart::Pearl => {
                let pearl = tab.detail.and_then(|detail| detail.pearl);
                let shown = if pearl.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != shown {
                    node.display = shown;
                }
                if let (Some(pearl), Some(mut fill)) = (pearl, fill) {
                    let want = super::menu_list::note_icon_fill(pearl);
                    if *fill != want {
                        *fill = want;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::ChatBuffer;

    #[test]
    fn the_input_bar_takes_the_shared_hud_chrome() {
        let mut world = World::new();
        let bar = world.spawn(chat_input_bar()).id();
        let chrome = world.get::<crate::hud::chrome::PanelChrome>(bar).unwrap();
        assert!(!chrome.is_menu_window());
        assert_eq!(world.get::<BackgroundColor>(bar).unwrap().0, Color::NONE);
    }

    #[test]
    fn a_prompt_leads_the_draft_in_its_own_colour() {
        let (root, spans) = line_runs(Some("Friend's Name:"), draft_runs("", "Ace", 3, "", None));
        assert_eq!(root, "");
        assert_eq!(
            spans,
            [
                ("Friend's Name:".to_owned(), theme::CHAT_PROMPT),
                ("Ace|".to_owned(), theme::TEXT)
            ]
        );
        let (root, spans) = line_runs(None, draft_runs("> ", "Ace", 3, "", None));
        assert_eq!((root.as_str(), spans.len()), ("> Ace|", 0));
    }

    #[test]
    fn committed_and_composing_text_draw_before_the_caret() {
        let draft = ffxi_proto::text::compose_ime("\u{304b}");
        let runs = draft_runs("", &draft, draft.len(), "\u{306a}", None);
        assert_eq!(
            runs,
            [
                ("\u{304b}".to_owned(), theme::TEXT),
                ("\u{306a}".to_owned(), theme::CHAT_DRAFT_PREVIEW),
                (CARET.to_string(), theme::TEXT)
            ]
        );
    }

    #[test]
    fn an_empty_or_short_draft_draws_the_whole_caret() {
        for draft in ["", "hi"] {
            let mut buffer = ChatBuffer::with_prefix(draft);
            buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Say);
            let mut app = App::new();
            app.insert_resource(InputMode::Chat(buffer))
                .add_systems(Startup, spawn_chat_input)
                .add_systems(Update, update_chat_input);
            app.update();
            let world = app.world_mut();
            let (text, node) = world
                .query_filtered::<(&Text, &Node), With<ChatInputText>>()
                .single(world)
                .unwrap();
            assert_eq!(text.0, format!("{draft}{CARET}"));
            assert_ne!(node.display, Display::None);
            let bar = world
                .query_filtered::<&Node, With<ChatInputBar>>()
                .single(world)
                .unwrap();
            assert_eq!(bar.display, Display::Flex);
            assert_eq!(bar.padding.top, Val::ZERO);
            assert_eq!(bar.padding.bottom, Val::ZERO);
            // Bevy's default line height is 1.2 times the font size.
            let line_height = style::text_size::BODY.pt() * 1.2;
            assert!(INPUT_HEIGHT_PX - 2.0 * INPUT_BORDER_PX >= line_height);
        }
    }

    #[test]
    fn explicit_channel_label_does_not_change_editable_text() {
        let mut app = App::new();
        let mut buffer = ChatBuffer::with_prefix("hello");
        buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Party);
        app.insert_resource(InputMode::Chat(buffer))
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let text = app
            .world_mut()
            .query_filtered::<&Text, With<ChatInputText>>()
            .single(app.world())
            .unwrap();
        assert_eq!(text.0, "hello|");
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("chat editor");
        };
        assert_eq!(buffer.text, "hello");
    }

    #[test]
    fn the_bar_clips_the_draft_but_not_the_tab_above_it() {
        let mut app = App::new();
        fn show_all(mut nodes: Query<&mut Node>) {
            for mut node in &mut nodes {
                node.display = Display::Flex;
            }
        }
        app.add_systems(Startup, (spawn_chat_input, show_all).chain())
            .add_systems(Update, bevy::ui::update::update_clipping_system);
        app.update();
        let world = app.world_mut();
        let line = world
            .query_filtered::<Entity, With<ChatInputLine>>()
            .single(world)
            .unwrap();
        assert!(world.get::<CalculatedClip>(line).is_some());
        let tab = world
            .query_filtered::<Entity, With<ChatInputTab>>()
            .single(world)
            .unwrap();
        assert!(world.get::<CalculatedClip>(tab).is_none());
        let parts: Vec<Entity> = world
            .query_filtered::<Entity, With<TabPart>>()
            .iter(world)
            .collect();
        assert_eq!(parts.len(), 3);
        for part in parts {
            assert!(world.get::<CalculatedClip>(part).is_none());
        }
    }

    /// Closing the phrase picker removes the preview span without touching the
    /// leading run, so the line must still be laid out again.
    #[test]
    fn removing_the_picker_preview_marks_the_line_changed() {
        #[derive(Resource, Default)]
        struct Changed(bool);
        fn watch(text: Query<Ref<Text>, With<ChatInputText>>, mut changed: ResMut<Changed>) {
            changed.0 = text.single().is_ok_and(|text| text.is_changed());
        }
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/p ")))
            .init_resource::<Changed>()
            .insert_resource(PhrasePickerView {
                preview: Some("Hello!".into()),
                ..default()
            })
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, (update_chat_input, watch).chain());
        app.update();
        app.update();
        assert!(!app.world().resource::<Changed>().0);
        app.world_mut().resource_mut::<PhrasePickerView>().preview = None;
        app.update();
        assert!(app.world().resource::<Changed>().0);
    }

    /// Every mode draws its label as a tab outside the scrolled line, so a long
    /// draft cannot push it out of view.
    #[test]
    fn a_long_draft_keeps_the_mode_tab_out_of_the_scrolled_line() {
        use kuluu_render_ui::input_mode::ChatComposeChannel as Channel;
        for channel in [
            Channel::Say,
            Channel::Party,
            Channel::Linkshell1,
            Channel::Linkshell2,
            Channel::Unity,
            Channel::Shout,
        ] {
            let mut buffer = ChatBuffer::with_prefix(&"long draft ".repeat(20));
            buffer.channel = Some(channel);
            let mut app = App::new();
            app.insert_resource(InputMode::Chat(buffer))
                .add_systems(Startup, spawn_chat_input)
                .add_systems(Update, update_chat_input);
            app.update();
            let world = app.world_mut();
            let text = world
                .query_filtered::<&Text, With<ChatInputText>>()
                .single(world)
                .unwrap();
            assert!(text.0.starts_with("long draft"), "{channel:?}: {}", text.0);
            let bar = world
                .query_filtered::<Entity, With<ChatInputBar>>()
                .single(world)
                .unwrap();
            let (tab, node, parent) = world
                .query_filtered::<(Entity, &Node, &ChildOf), With<ChatInputTab>>()
                .single(world)
                .map(|(tab, node, parent)| (tab, node.clone(), parent.parent()))
                .unwrap();
            assert_eq!(parent, bar, "the tab is not part of the scrolled line");
            assert_eq!(node.display, Display::Flex);
            assert_eq!(node.height, TAB_HEIGHT.val());
            assert_eq!(node.min_width, TAB_MIN_WIDTH.val());
            assert!(world.get::<OverrideClip>(tab).is_some());
            assert_eq!(
                world.get::<Node>(bar).unwrap().margin.top,
                bar_margin_top(true),
                "the tab has a strip of its own"
            );
            let label = world
                .query::<(&TabPart, &Text)>()
                .iter(world)
                .find(|(part, _)| **part == TabPart::Channel)
                .map(|(_, text)| text.0.clone());
            assert_eq!(label.as_deref(), Some(tab_channel_label(channel)));
        }
    }

    #[test]
    fn a_question_prompt_draws_no_mode_tab() {
        let mut buffer = ChatBuffer::empty();
        buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Say);
        buffer.prompt = Some(kuluu_render_ui::input_mode::ChatPrompt::FriendName);
        assert!(tab_content(&buffer, None).is_none());
    }

    #[test]
    fn linkshell_and_unity_composers_name_the_shell_beside_the_mode() {
        let pearl = theme::CURSOR;
        let mut buffer = ChatBuffer::with_prefix("");
        buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Linkshell1);
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(buffer))
            .insert_resource(ChatModeDetails(vec![(
                WorldChatMode::Linkshell1,
                ChatModeDetail {
                    text: "Surveyls".into(),
                    tint: crate::hud::world_commands::chat_detail_tint::LINKSHELL,
                    pearl: Some(pearl),
                },
            )]))
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let world = app.world_mut();
        let text = world
            .query_filtered::<&Text, With<ChatInputText>>()
            .single(world)
            .unwrap();
        assert_eq!(text.0, "|");
        let tab = world
            .query_filtered::<&Node, With<ChatInputTab>>()
            .single(world)
            .unwrap();
        assert_eq!(tab.display, Display::Flex);
        assert_eq!(tab.position_type, PositionType::Absolute);
        assert_eq!(
            tab.bottom,
            Val::Percent(100.0),
            "the tab sits above the input line"
        );
        let fill = world
            .query_filtered::<&BackgroundColor, With<ChatInputTab>>()
            .single(world)
            .unwrap();
        assert_eq!(fill.0, TAB_FILL);
        let italic = world
            .query_filtered::<&TabPart, With<crate::hud::typography::CatalogueItalic>>()
            .iter(world)
            .count();
        assert_eq!(italic, 2, "channel word and name are italic");
        let mut parts = world.query::<(&TabPart, &Node, Option<&Text>, Option<&TextColor>)>();
        for (part, node, text, color) in parts.iter(world) {
            match part {
                TabPart::Channel => assert_eq!(text.unwrap().0, "Linkshell"),
                TabPart::Pearl => assert_eq!(node.display, Display::Flex),
                TabPart::Name => {
                    assert_eq!(text.unwrap().0, "Surveyls");
                    assert_eq!(
                        color.unwrap().0,
                        crate::hud::world_commands::chat_detail_tint::LINKSHELL.colour()
                    );
                }
            }
        }

        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Say);
        }
        app.update();
        let world = app.world_mut();
        let text = world
            .query_filtered::<&Text, With<ChatInputText>>()
            .single(world)
            .unwrap();
        assert_eq!(text.0, "|");
        let tab = world
            .query_filtered::<&Node, With<ChatInputTab>>()
            .single(world)
            .unwrap();
        assert_eq!(tab.display, Display::Flex);
        let mut parts = world.query::<(&TabPart, &Node, Option<&Text>)>();
        for (part, node, text) in parts.iter(world) {
            match part {
                TabPart::Channel => assert_eq!(text.unwrap().0, "Say"),
                TabPart::Pearl | TabPart::Name => assert_eq!(node.display, Display::None),
            }
        }
    }

    /// A typed or chord-opened command prefix draws the reference tab and note.
    #[test]
    fn a_drafted_prefix_shows_the_mode_tab_and_note() {
        use crate::hud::world_commands::chat_detail_tint::NAME;
        let details = ChatModeDetails(vec![(
            WorldChatMode::Linkshell1,
            ChatModeDetail {
                text: "No Linkshell".into(),
                tint: NAME,
                pearl: None,
            },
        )]);
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/linkshell ")))
            .insert_resource(details)
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let read = |app: &mut App| {
            let world = app.world_mut();
            let mut parts = world.query::<(&TabPart, &Node, Option<&Text>)>();
            let found: Vec<_> = parts
                .iter(world)
                .map(|(part, node, text)| (*part, node.display, text.map(|text| text.0.clone())))
                .collect();
            found
        };
        let parts = read(&mut app);
        assert!(parts.contains(&(TabPart::Channel, Display::Flex, Some("Linkshell".into()))));
        assert!(parts.contains(&(TabPart::Name, Display::Flex, Some("No Linkshell".into()))));
        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            *buffer = ChatBuffer::with_prefix("/assiste ");
        }
        app.update();
        let parts = read(&mut app);
        assert!(parts.contains(&(TabPart::Channel, Display::Flex, Some("Assist E".into()))));
        assert!(parts
            .iter()
            .any(|(part, display, _)| *part == TabPart::Name && *display == Display::None));
        assert_eq!(prefix_mode("/unknown "), None);
        assert_eq!(prefix_mode("/tell"), None);
    }

    #[test]
    fn each_assist_prefix_and_alias_names_its_assist_channel() {
        for text in ["/assistj ", "/aj hello", "/AJ "] {
            assert_eq!(prefix_mode(text), Some(("Assist J", None)), "{text}");
        }
        for text in ["/assiste ", "/ae hello", "/AE "] {
            assert_eq!(prefix_mode(text), Some(("Assist E", None)), "{text}");
        }
        assert_eq!(prefix_mode("/aj"), None);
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
        assert_eq!(app.world().get::<Text>(text).unwrap().0, "> abcd|");
        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            buffer.move_left();
            buffer.move_left();
        }
        app.update();
        assert_eq!(app.world().get::<Text>(text).unwrap().0, "> ab|cd");
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let mut bars = app
            .world_mut()
            .query_filtered::<&Node, With<ChatInputBar>>();
        assert_eq!(bars.single(app.world()).unwrap().display, Display::None);
    }

    #[test]
    fn the_composer_and_its_runs_take_the_proportional_face_and_the_prose_tracking() {
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("abcd")))
            .insert_resource(PhrasePickerView {
                preview: Some("Hello!".into()),
                ..default()
            })
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let mut texts = app.world_mut().query_filtered::<(
            &bevy::text::LetterSpacing,
            Has<crate::hud::typography::ProportionalFace>,
        ), Or<(With<ChatInputText>, With<TextSpan>)>>();
        let texts: Vec<_> = texts.iter(app.world()).collect();
        assert!(texts.len() > 1, "the preview span is drawn");
        for (spacing, proportional) in texts {
            assert_eq!(*spacing, crate::hud::chat_panel::chat_letter_spacing());
            assert!(proportional);
        }
    }

    /// The reference line spans 959 px at 1280x720.
    #[test]
    fn a_long_composer_line_lays_out_near_the_reference_width() {
        let line = "two three four five six seven eight nine ten eleven twelve thirteen \
                    fourteen fifteen sixteen seventeen eighteen nineteen|";
        let width = composer_width_px(line);
        assert!((0.9..=1.1).contains(&(width / 959.0)), "{width}");
    }

    #[test]
    fn caret_follow_offset_scrolls_the_overflow_left_by_whole_glyphs() {
        let line = "> wide WWW narrow iii|";
        let width = composer_width_px(line);
        // A draft that fits never scrolls.
        assert_eq!(caret_follow_offset(line, width), 0.0);
        assert_eq!(caret_follow_offset(line, width + 50.0), 0.0);
        // The first glyph is the smallest scroll step.
        let first = composer_width_px(">");
        assert!((caret_follow_offset(line, width - 1.0) - first).abs() < 1e-3);
        // A larger overflow scrolls to the next glyph edge at or past it.
        let two = composer_width_px("> ");
        let offset = caret_follow_offset(line, width - first - 1.0);
        assert!((offset - two).abs() < 1e-3, "{offset}");
    }

    #[test]
    fn the_input_bar_clips_a_long_draft_and_follows_the_caret() {
        let mut app = App::new();
        app.insert_resource(InputMode::Chat(ChatBuffer::empty()))
            .add_systems(Startup, spawn_chat_input)
            .add_systems(Update, update_chat_input);
        app.update();
        let bar = app
            .world_mut()
            .query_filtered::<Entity, With<ChatInputBar>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            app.world().get::<Node>(bar).unwrap().overflow,
            Overflow::clip(),
            "the bar clips the row it scrolls"
        );
        let visible = 100.0;
        app.world_mut().entity_mut(bar).insert(ComputedNode {
            size: Vec2::new(visible, 24.0),
            inverse_scale_factor: 1.0,
            ..default()
        });
        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            buffer.insert_text(&"0123456789".repeat(12));
        }
        app.update();
        let line = app
            .world_mut()
            .query_filtered::<Entity, With<ChatInputLine>>()
            .single(app.world())
            .unwrap();
        // The caret ends inside the bar, less than one glyph short of its edge.
        let follows = |app: &App, through_caret: String| {
            let left = style::points_of(app.world().get::<Node>(line).unwrap().left)
                .expect("the line shifts by a layout length");
            let caret_right = composer_width_px(&through_caret) + left;
            assert!(
                (visible - style::text_size::BODY.pt()..=visible + 1e-2).contains(&caret_right),
                "{caret_right}"
            );
        };
        follows(&app, format!("> {}|", "0123456789".repeat(12)));
        let text = app
            .world_mut()
            .query_filtered::<&Text, With<ChatInputText>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            text.0,
            format!("> {}|", "0123456789".repeat(12)),
            "overflow characters stay out of the draft"
        );

        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            buffer.move_home();
        }
        app.update();
        assert_eq!(app.world().get::<Node>(line).unwrap().left, pt(0.0));

        if let InputMode::Chat(buffer) = &mut *app.world_mut().resource_mut::<InputMode>() {
            for _ in 0..20 {
                buffer.move_right();
            }
        }
        app.update();
        follows(&app, format!("> {}|", "0123456789".repeat(2)));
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
            bar_margin_top(false),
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

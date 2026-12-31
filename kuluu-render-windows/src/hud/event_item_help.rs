//! The item rows of an item-aware event query, from the pinned reference
//! (docs/event-item-row-descriptors-dremi-survey-131d-w340-20261208.json).
//!
//! The event script gives a query row an item with opcode 0xD4 case 3, and an
//! item with its data, such as augments, with cases 4 and 5. The
//! reference then draws the item's name in the item colour. While the cursor
//! rests on that row, a help window stands directly above the query window.
//! It holds the item's icon, name, description and flag badges. A row
//! without an item, such as "Nothing." or "Next page.", has no help window.
//!
//! [`crate::hud::event_query::BaselineEventDialogPlugin`] owns these
//! presentations. The help window is a child of the query window, so it
//! closes with the query, the event, the zone and the session.

use crate::hud::detail_line_fit::FitDetailLines;
use std::ops::Range;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::{ChatSpanKind, DialogState};

use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::event_query::BORDER_PX;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_detail::{DetailCard, InstanceDetail, ItemDetailPage};
use crate::hud::item_screen::{detail_columns_frame, detail_text_style};
use crate::hud::item_ui::{self, set_icon};
use crate::hud::style::{self, theme};
use crate::hud::tinted_text::{write_game_text, TintedText};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

const ICON: style::Length = style::Length::points(32.0);
/// How far the icon sits below the first text line, as on the item card.
const ICON_DROP: style::Length = style::Length::points(8.0);
/// The reference card here shows the Items window's card rows, through the
/// item-level row and its page arrow (Smithy Moogle reforge preview,
/// docs/parity-scorecard/npc.json): the first page of
/// [`crate::hud::item_detail::DetailCard`].
const CARD_ROWS: usize = style::DETAIL_ROWS;

/// The help window's root, a child of the query window.
#[derive(Component)]
pub struct EventItemHelp;

#[derive(Component)]
pub struct EventItemHelpIcon;

#[derive(Component)]
pub struct EventItemHelpName;

#[derive(Component)]
pub struct EventItemHelpBody;

/// The right-aligned last row: `<Item Level:N>` or the page arrow.
#[derive(Component)]
pub struct EventItemHelpFooter;

/// The right-aligned pale-blue usage line, shown when the card carries one.
#[derive(Component)]
pub struct EventItemHelpCharge;

#[derive(Component)]
struct EventItemHelpBadges;

/// A line under the body with its own colour, in the order the window draws them.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum HelpLine {
    Augments,
    Charge,
    Summary,
    Footer,
}

/// What the help window describes. The reference opens the card anew for another item or
/// other item data, and closes it with the query, so a move between two rows of one item
/// without data keeps the page (docs/charts/npc-event-opcodes-stepped-over.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HelpSource {
    event_id: u32,
    query_serial: u32,
    item: u16,
    /// The row that holds the item data, if any.
    data_row: Option<usize>,
}

/// The page of the help window. The page key turns it
/// ([`Self::request_turn`]).
#[derive(Resource, Default, Debug)]
pub struct EventItemHelpPage {
    page: ItemDetailPage,
    source: Option<HelpSource>,
}

impl EventItemHelpPage {
    pub fn request_turn(&mut self) {
        self.page.request_turn();
    }

    /// Whether a turn waits for the next draw.
    pub fn turn_requested(&self) -> bool {
        self.page.turn_requested()
    }

    /// Resets the page when the window describes something else or closes. A turn asked for
    /// without a window is dropped.
    fn follow(&mut self, source: Option<HelpSource>) {
        if source.is_none() || self.source != source {
            self.source = source;
            self.page.reset();
        }
    }
}

/// The item tables and image store that fill the help window.
#[derive(SystemParam)]
pub(super) struct ItemArt<'w> {
    dat_root: Option<Res<'w, ItemDatRoot>>,
    cache: Option<ResMut<'w, ItemIconCache>>,
    images: ResMut<'w, Assets<Image>>,
}

type HelpLineItem = (
    &'static HelpLine,
    &'static mut Text,
    Option<&'static mut TintedText>,
    &'static mut Node,
    &'static mut TextColor,
);

/// The help window's parts that the update writes.
#[derive(SystemParam)]
pub(super) struct HelpParts<'w, 's> {
    cards: Query<'w, 's, &'static mut Node, With<EventItemHelp>>,
    names: Query<'w, 's, &'static mut Text, (With<EventItemHelpName>, Without<EventItemHelpBody>)>,
    bodies: Query<
        'w,
        's,
        &'static mut TintedText,
        (With<EventItemHelpBody>, Without<EventItemHelpName>),
    >,
    lines: Query<
        'w,
        's,
        HelpLineItem,
        (
            Without<EventItemHelpBody>,
            Without<EventItemHelpName>,
            Without<EventItemHelp>,
        ),
    >,
    icons: Query<'w, 's, &'static mut ImageNode, With<EventItemHelpIcon>>,
    badges: Query<'w, 's, &'static mut DetailBadges, With<EventItemHelpBadges>>,
}

/// The item colour of the reference's item names, shared with the chat log.
pub fn item_name_color() -> Color {
    crate::hud::chat_panel::span_color(ChatSpanKind::Item, theme::TEXT)
}

/// The item of choice `choice`, if its row has one.
pub fn row_item(dialog: &DialogState, choice: usize) -> Option<u16> {
    dialog.item_rows.get(choice).copied().flatten()
}

/// The item data the event gives choice `choice`, if any.
fn row_item_data(dialog: &DialogState, choice: usize) -> Option<kuluu_snapshot::EventItemData> {
    dialog.item_row_data.get(choice).copied().flatten()
}

/// The item a choice row names through an item tag in its label, if any. Its
/// name draws in the item colour, without the item card.
pub fn row_tag_item(dialog: &DialogState, choice: usize) -> Option<u16> {
    dialog.choice_item_tags.get(choice).copied().flatten()
}

/// The byte range of the item's name in a row label. The row prints the
/// name as the item tag gives it, so the search tries the plural and singular
/// log names, the list name and the built-in name, with ASCII case folded.
pub fn item_name_run(
    label: &str,
    item: u16,
    dat_root: Option<&ItemDatRoot>,
    cache: Option<&mut ItemIconCache>,
) -> Option<Range<usize>> {
    let entry = dat_root
        .zip(cache)
        .and_then(|(root, cache)| cache.table(root))
        .and_then(|table| table.lookup(item));
    let built_in = ffxi_vocab::item_names::lookup(item).map(str::to_string);
    let names = entry
        .map(|e| [e.log_name_plural, e.log_name, e.name])
        .into_iter()
        .flatten()
        .chain(built_in);
    longest_name_run(label, names)
}

/// The longest of `names` found in `label`, with ASCII case folded. In a plural
/// row such as "Pieces of ash lumber." the reference colours the whole plural
/// log name, not only the list name inside it (reference observation on
/// kuluu-next-f6s0.102, Ramua recipe advice).
fn longest_name_run(label: &str, names: impl IntoIterator<Item = String>) -> Option<Range<usize>> {
    let folded = label.to_ascii_lowercase();
    names
        .into_iter()
        .map(|name| kuluu_render_ui::ui_font::drawable_text(&name).to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .filter_map(|name| folded.find(&name).map(|at| at..at + name.len()))
        .max_by_key(|run| run.len())
}

/// Spawns the hidden help window inside the query window `window`. Its insets are the item card's,
/// and its outer edges stand on the query window's, so a description breaks its lines alike in
/// both.
pub fn spawn_item_help(window: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut node, fill, chrome) = detail_columns_frame();
    node.position_type = PositionType::Absolute;
    // An absolute child is placed inside the parent's border.
    node.left = style::Length::points(-BORDER_PX).val();
    node.right = style::Length::points(-BORDER_PX).val();
    node.bottom = Val::Percent(100.0);
    node.width = Val::Auto;
    node.margin = UiRect::bottom(style::space::GUTTER.val());
    node.align_items = AlignItems::FlexStart;
    window
        .spawn((EventItemHelp, node, fill, chrome))
        .with_children(|card| {
            card.spawn((
                EventItemHelpIcon,
                Node {
                    width: ICON.val(),
                    height: ICON.val(),
                    margin: UiRect::top(ICON_DROP.val()),
                    flex_shrink: 0.0,
                    ..default()
                },
                ImageNode::new(placeholder),
            ));
            card.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: Val::ZERO,
                min_width: Val::ZERO,
                ..default()
            })
            .with_children(|text| {
                spawn_title_row(text, TitleInset::CARD, EventItemHelpBadges, |title| {
                    title.spawn((
                        EventItemHelpName,
                        Text::new(String::new()),
                        detail_text_style(),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                    ));
                });
                text.spawn((
                    EventItemHelpBody,
                    FitDetailLines,
                    TintedText::default(),
                    detail_text_style(),
                    TextColor(theme::TEXT),
                ));
                text.spawn((
                    HelpLine::Augments,
                    FitDetailLines,
                    TintedText::default(),
                    detail_text_style(),
                    TextColor(theme::TEXT),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ));
                text.spawn((EventItemHelpCharge, right_line(HelpLine::Charge)));
                text.spawn(right_line(HelpLine::Summary));
                text.spawn((EventItemHelpFooter, right_line(HelpLine::Footer)));
            });
        });
}

fn right_line(line: HelpLine) -> impl Bundle {
    (
        line,
        Text::new(String::new()),
        detail_text_style(),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
        Node {
            align_self: AlignSelf::FlexEnd,
            display: Display::None,
            ..default()
        },
    )
}

/// The text of one card page: the plain rows, and the lines with their own colour.
#[derive(Debug, Default, PartialEq)]
struct HelpText {
    body: String,
    lines: Vec<(HelpLine, String, Color)>,
}

impl HelpText {
    fn new(
        card: &DetailCard,
        turn: &mut ItemDetailPage,
        item: u16,
        instance: InstanceDetail,
        at_augments: bool,
    ) -> Self {
        let page = card.event_page(turn, Some((0, 0, item)), CARD_ROWS, instance, at_augments);
        let rows = page.rows_with_arrow();
        let placed = |line, row: Option<usize>| Some((line, row?..row? + 1));
        let runs: Vec<(HelpLine, Range<usize>)> = [
            Some((HelpLine::Augments, page.extra.clone())).filter(|(_, run)| !run.is_empty()),
            placed(HelpLine::Charge, page.charge),
            placed(HelpLine::Summary, page.summary),
            placed(
                HelpLine::Footer,
                page.right_aligned_with_arrow()
                    .filter(|row| page.charge != Some(*row) && page.summary != Some(*row)),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        let plain: Vec<&str> = (0..rows.len())
            .filter(|row| !runs.iter().any(|(_, run)| run.contains(row)))
            .map(|row| rows[row].as_str())
            .collect();
        Self {
            body: plain.join("\n"),
            lines: runs
                .into_iter()
                .map(|(line, run)| {
                    let color = page.row_color(run.start).unwrap_or(theme::TEXT);
                    (line, rows[run].join("\n"), color)
                })
                .collect(),
        }
    }
}

/// Shows the help window for the item under the dialog cursor, and hides it
/// on a row without an item.
pub(super) fn update_event_item_help(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    hud_hidden: Option<Res<kuluu_render_ui::hud_hide::HudHidden>>,
    house_menu: Option<Res<crate::hud::dialog::MogHouseMenuOwned>>,
    mut art: ItemArt,
    mut parts: HelpParts,
    mut page: ResMut<EventItemHelpPage>,
) {
    let item =
        crate::hud::event_query::presented(&state, hud_hidden.as_deref(), house_menu.as_deref())
            .filter(|dialog| !dialog.choices.is_empty())
            .and_then(|dialog| {
                let cursor = mode.dialog_cursor()?;
                let choice = (cursor.cursor as usize).min(dialog.choices.len() - 1);
                let item = row_item(dialog, choice)?;
                let data = row_item_data(dialog, choice);
                let source = HelpSource {
                    event_id: dialog.event_id,
                    query_serial: dialog.query_serial,
                    item,
                    data_row: data.map(|_| choice),
                };
                Some((source, data))
            });
    let source = item.map(|(source, _)| source);
    page.follow(source);
    let want = if item.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut parts.cards {
        if node.display != want {
            node.display = want;
        }
    }
    let Some((HelpSource { item, .. }, data)) = item else {
        return;
    };

    let (name, text, badge_input, icon) = match (art.dat_root.as_deref(), art.cache.as_deref_mut())
    {
        (Some(root), Some(cache)) => {
            let (name, card, _) = item_ui::focus_event_card(item, root, cache);
            let instance = data
                .map(|data| item_ui::event_item_detail(item, &data.extdata, root, cache))
                .unwrap_or_default();
            let at_augments = data.is_some_and(|data| data.opens_at_augments);
            let text = HelpText::new(&card, &mut page.page, item, instance, at_augments);
            let mut badge_input = item_ui::badge_input(Some(item), root, cache);
            if let Some(data) = data {
                badge_input.augment = [data.extdata[0], data.extdata[1]];
            }
            (
                name,
                text,
                badge_input,
                cache.ensure(item, root, &mut art.images),
            )
        }
        _ => (
            ffxi_vocab::item_names::lookup(item)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Item #{item}")),
            HelpText::default(),
            Default::default(),
            None,
        ),
    };
    let name = kuluu_render_ui::ui_font::drawable_text(&name).into_owned();
    for mut text in &mut parts.names {
        if text.0 != name {
            text.0.clone_from(&name);
        }
    }
    for mut body in &mut parts.bodies {
        if body.0 != text.body {
            body.0.clone_from(&text.body);
        }
    }
    for (line, mut shown, mut tinted, mut node, mut color) in &mut parts.lines {
        let want = text.lines.iter().find(|(want, ..)| want == line);
        let display = if want.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let Some((_, want, want_color)) = want else {
            continue;
        };
        write_game_text(&mut shown, tinted.as_mut(), want.clone());
        if color.0 != *want_color {
            color.0 = *want_color;
        }
    }
    for mut image in &mut parts.icons {
        set_icon(&mut image, icon.clone());
    }
    for mut row in &mut parts.badges {
        if row.input != badge_input {
            row.input = badge_input;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_run_folds_case_and_falls_back_to_the_built_in_name() {
        let item = 1; // "Pile of Chocobo Bedding" in the built-in table
        let name = ffxi_vocab::item_names::lookup(item).expect("built-in name");
        let label = format!("{}: 30 silt.", name.to_ascii_uppercase());
        assert_eq!(item_name_run(&label, item, None, None), Some(0..name.len()));
        assert_eq!(item_name_run("Nothing.", item, None, None), None);
    }

    #[test]
    fn a_plural_row_colours_the_whole_plural_log_name() {
        let label = "Pieces of ash lumber.";
        let names = ["pieces of ash lumber", "piece of ash lumber", "ash lumber"].map(String::from);
        assert_eq!(longest_name_run(label, names), Some(0..20));
        let singular =
            ["pieces of ash lumber", "piece of ash lumber", "ash lumber"].map(String::from);
        assert_eq!(
            longest_name_run("A piece of ash lumber.", singular),
            Some(2..21)
        );
    }

    fn card_display(app: &mut App) -> Display {
        app.update();
        let mut cards = app
            .world_mut()
            .query_filtered::<&Node, With<EventItemHelp>>();
        cards.single(app.world()).expect("one card").display
    }

    fn set_cursor(app: &mut App, cursor: u32) {
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Dialog(kuluu_render_ui::input_mode::DialogCursor {
                cursor,
                ..default()
            });
    }

    #[test]
    fn the_card_follows_the_cursor_and_clears_with_the_dialog() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<EventItemHelpPage>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, update_event_item_help);
        app.world_mut().spawn((
            EventItemHelp,
            Node {
                display: Display::None,
                ..default()
            },
        ));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Retrieve an item?".into()),
            choices: vec!["An Ares' mask.".into(), "Cancel.".into()],
            item_rows: vec![Some(16084), None],
            ..default()
        });

        set_cursor(&mut app, 0);
        assert_eq!(card_display(&mut app), Display::Flex);
        set_cursor(&mut app, 1);
        assert_eq!(card_display(&mut app), Display::None, "Cancel has no card");
        set_cursor(&mut app, 0);
        assert_eq!(card_display(&mut app), Display::Flex);

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        assert_eq!(card_display(&mut app), Display::None, "the event ended");
    }

    #[test]
    fn the_help_window_is_as_wide_as_the_query_window_with_its_border() {
        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|window| {
                spawn_item_help(window, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn);
        app.update();
        let node = app
            .world_mut()
            .query_filtered::<&Node, With<EventItemHelp>>()
            .single(app.world())
            .expect("one help window");
        let edge = style::Length::points(-BORDER_PX).val();
        assert_eq!((node.left, node.right, node.width), (edge, edge, Val::Auto));
    }

    #[test]
    fn the_help_name_draws_in_the_white_text_colour() {
        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|window| {
                spawn_item_help(window, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn);
        app.update();
        let name = app
            .world_mut()
            .query_filtered::<&TextColor, With<EventItemHelpName>>()
            .single(app.world())
            .expect("one help name");
        assert_eq!(name.0, theme::TEXT, "the reference name is white");
        assert_ne!(name.0, item_name_color(), "not the chat item colour");
    }

    /// The help window letters its lines as the item description cards do.
    #[test]
    fn the_help_lines_take_the_item_card_lettering() {
        use crate::hud::item_screen::detail_card_text;
        use crate::hud::typography::ProportionalFace;
        use bevy::text::{LetterSpacing, LineHeight};

        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|window| {
                spawn_item_help(window, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn);
        app.update();
        let world = app.world_mut();
        let card = world.spawn(detail_card_text(())).id();
        let lettering = |world: &World, text: Entity| {
            (
                world.get::<TextFont>(text).unwrap().font_size,
                *world.get::<LineHeight>(text).unwrap(),
                *world.get::<LetterSpacing>(text).unwrap(),
                world.get::<ProportionalFace>(text).is_some(),
            )
        };
        let want = lettering(world, card);
        let lines: Vec<Entity> = world
            .query_filtered::<Entity, Or<(
                With<EventItemHelpName>,
                With<EventItemHelpBody>,
                With<EventItemHelpCharge>,
                With<EventItemHelpFooter>,
            )>>()
            .iter(world)
            .collect();
        assert_eq!(lines.len(), 4);
        for line in lines {
            assert_eq!(lettering(world, line), want);
        }
    }

    /// The help window leaves its text the width that the item card leaves it.
    #[test]
    fn the_help_text_has_the_item_card_width() {
        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|window| {
                spawn_item_help(window, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn);
        app.update();
        let help = app
            .world_mut()
            .query_filtered::<&Node, With<EventItemHelp>>()
            .single(app.world())
            .expect("one help window");
        let (card, ..) = detail_columns_frame();
        assert_eq!(help.padding, card.padding);
        assert_eq!(help.column_gap, card.column_gap);
        assert_eq!(help.border, card.border);
        assert_eq!(help.display, Display::None);
    }

    /// The Hretha earring card lists every equipment stat row the reference
    /// shows, including the description's second line and the level line.
    #[test]
    fn an_equipment_item_card_lists_its_stat_lines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = ItemDatRoot(Some(std::sync::Arc::new(root)));
        let mut cache = ItemIconCache::default();
        let snap = kuluu_snapshot::SceneSnapshot::default();
        let (name, card, _) = item_ui::focus_card(
            Some(26092),
            item_ui::ItemInstance::InventoryItem,
            &snap,
            &root,
            &mut cache,
        );
        assert_eq!(name, "Hretha earring");
        let page = card.page(0, CARD_ROWS, Vec::new());
        assert_eq!(
            page.rows_with_arrow(),
            [
                "[Ear]All Races",
                "DEF:20",
                "Guarding skill +10",
                "Lv.99 All Jobs"
            ]
        );
    }

    #[test]
    fn the_charge_line_sits_in_the_right_aligned_timer_footer() {
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|window| {
                spawn_item_help(window, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<EventItemHelpPage>()
            .init_resource::<Assets<Image>>()
            .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
            .init_resource::<ItemIconCache>()
            .add_systems(Startup, spawn)
            .add_systems(Update, update_event_item_help);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Purchase which? (100 pt.)".into()),
            choices: vec!["Shaded moogle rod +1: 50 pt.".into(), "Cancel.".into()],
            item_rows: vec![Some(21951), None],
            ..default()
        });
        set_cursor(&mut app, 0);
        app.update();
        let (charge, node) = app
            .world_mut()
            .query_filtered::<(&Text, &Node), With<EventItemHelpCharge>>()
            .single(app.world())
            .expect("one charge footer");
        assert_eq!(node.display, Display::Flex);
        assert!(
            charge.0.starts_with("<1/1 ") && charge.0.ends_with('>'),
            "the usage line shows: {:?}",
            charge.0
        );
        let color = app
            .world_mut()
            .query_filtered::<&TextColor, With<EventItemHelpCharge>>()
            .single(app.world())
            .expect("charge colour");
        assert_eq!(color.0, theme::TIMER);
        let body = app
            .world_mut()
            .query_filtered::<&TintedText, With<EventItemHelpBody>>()
            .single(app.world())
            .expect("one body");
        assert!(
            !body.0.contains("<1/1 "),
            "the usage line leaves the body rows: {:?}",
            body.0
        );
    }

    /// The page key turns the card, and another row's data opens the card anew.
    #[test]
    fn the_page_key_turns_the_card_until_its_source_changes() {
        let card = DetailCard {
            rows: vec!["DMG:1".into(), "<Item Level:119>".into()],
            description: 0..1,
            footer: Some(1),
            ..default()
        };
        let source = |data_row| HelpSource {
            event_id: 3530,
            query_serial: 1,
            item: 4181,
            data_row,
        };
        let mut page = EventItemHelpPage::default();
        let show = |page: &mut EventItemHelpPage, source: HelpSource| {
            page.follow(Some(source));
            let instance = InstanceDetail {
                summary: Some("Rank:15".into()),
                summary_capped: true,
                page: vec!["[1]Attack+5".into()],
            };
            HelpText::new(&card, &mut page.page, source.item, instance, false)
        };
        let first = show(&mut page, source(Some(0)));
        assert_eq!(first.body, "DMG:1");
        assert_eq!(
            first.lines[0],
            (HelpLine::Summary, "<Rank:15>".into(), theme::RANK_CAP)
        );
        assert_eq!(first.lines[1].0, HelpLine::Footer);

        page.request_turn();
        let augments = show(&mut page, source(Some(0)));
        assert_eq!(augments.body, "");
        assert_eq!(augments.lines[0].0, HelpLine::Augments);
        assert_eq!(augments.lines[0].1, "[1]Attack+5");
        assert_ne!(augments.lines[0].2, theme::TEXT);

        assert_eq!(show(&mut page, source(Some(1))), first, "another row");
        page.request_turn();
        assert_eq!(show(&mut page, source(Some(1))), augments);
        page.follow(None);
        assert_eq!(show(&mut page, source(Some(1))), first, "reopened");
        page.request_turn();
        assert_eq!(show(&mut page, source(Some(1))), augments);
        page.request_turn();
        assert_eq!(show(&mut page, source(Some(1))), first, "it wraps");
    }

    #[test]
    fn row_item_reads_the_row_under_the_cursor() {
        let data = kuluu_snapshot::EventItemData {
            extdata: [2; 12],
            opens_at_augments: false,
        };
        let dialog = DialogState {
            choices: vec!["Nothing.".into(), "Potion: 30 silt.".into()],
            item_rows: vec![None, Some(4112)],
            item_row_data: vec![None, Some(data)],
            ..default()
        };
        assert_eq!(row_item_data(&dialog, 0), None);
        assert_eq!(row_item_data(&dialog, 1), Some(data));
        assert_eq!(row_item_data(&DialogState::default(), 0), None);
        assert_eq!(row_item(&dialog, 0), None);
        assert_eq!(row_item(&dialog, 1), Some(4112));
        assert_eq!(row_item(&dialog, 2), None);
        assert_eq!(row_item(&DialogState::default(), 0), None);
    }
}
